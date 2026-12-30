//! A controller talked to as a host does: a scripted board for what the
//! host must refuse, and the firmware's own simulator (MF17), when it has
//! been built, for real moves, jogs, and positions.

use std::sync::atomic::{AtomicBool, Ordering};

use super::*;

/// A board that answers each request with what `answer` gives.
struct Scripted {
    answer: fn(&str) -> Option<String>,
    queued: Vec<String>,
}

impl Transport for Scripted {
    fn write_line(&mut self, line: &str) -> io::Result<()> {
        if let Some(reply) = (self.answer)(line) {
            self.queued.push(reply);
        }
        Ok(())
    }

    fn read_line(&mut self, wait: Duration) -> io::Result<Option<String>> {
        if self.queued.is_empty() {
            thread::sleep(wait);
            return Ok(None);
        }
        Ok(Some(self.queued.remove(0)))
    }
}

fn scripted(answer: fn(&str) -> Option<String>) -> Controller {
    Controller::start("scripted", move || {
        Ok(Box::new(Scripted {
            answer,
            queued: Vec::new(),
        }) as Box<dyn Transport>)
    })
}

/// The id a request was sent with, for its reply.
fn id(line: &str) -> &str {
    line.split(' ').next().unwrap_or_default()
}

fn until(controller: &Controller, what: &str, done: impl Fn(&Controller) -> bool) {
    let started = Instant::now();
    while !done(controller) {
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "waited for {what}: {:?}",
            controller.snapshot()
        );
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_newer_protocol_is_refused() {
    let controller = scripted(|line| {
        line.ends_with(" info").then(|| {
            format!(
                "ok {} brick-moco proto=9 fw=9.0.0 board=uno axes=4 rate=9800 line=120 name=-",
                id(line)
            )
        })
    });
    until(&controller, "a failure", |c| {
        matches!(c.snapshot().link, Link::Failed(_))
    });
    let errors = controller.errors();
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].contains('9'), "{errors:?}");
}

#[test]
fn something_else_on_the_port_is_not_a_controller() {
    let mut controller = scripted(|line| Some(format!("err {} unknown no command", id(line))));
    until(&controller, "a failure", |c| {
        matches!(c.snapshot().link, Link::Failed(_))
    });
    let id = controller.move_to(BTreeMap::from([(1, 100)]));
    assert!(matches!(
        controller.move_state(id),
        Some(MoveState::Failed(_))
    ));
}

/// A controller on the simulator, or `None` when it is not built.
fn simulated() -> Option<Controller> {
    let controller = crate::simulator::controller()?;
    until(&controller, "the simulator", Controller::connected);
    Some(controller)
}

fn ended(controller: &Controller, id: u64) -> MoveState {
    until(controller, "the move to end", |c| {
        matches!(
            c.move_state(id),
            Some(MoveState::Done(_) | MoveState::Failed(_))
        )
    });
    controller.move_state(id).unwrap()
}

#[test]
fn the_simulator_is_found_with_its_axes() {
    let Some(controller) = simulated() else {
        return;
    };
    let snapshot = controller.snapshot();
    let info = snapshot.info.unwrap();
    assert_eq!(info.board, "native");
    assert_eq!(info.axes, 8);
    assert_eq!(snapshot.axes.len(), 8);
    assert!(snapshot.axes[&1].ready);
    assert_eq!(snapshot.positions[&1], 0);
}

#[test]
fn a_move_arrives_and_says_so() {
    let Some(mut controller) = simulated() else {
        return;
    };
    let id = controller.move_to(BTreeMap::from([(1, 400), (2, -200)]));
    assert!(matches!(ended(&controller, id), MoveState::Done(_)));
    let positions = controller.snapshot().positions;
    assert_eq!((positions[&1], positions[&2]), (400, -200));
    // A move where nothing moves ends at once.
    let id = controller.move_to(BTreeMap::from([(1, 400)]));
    assert!(matches!(ended(&controller, id), MoveState::Done(_)));
}

#[test]
fn a_later_move_replaces_one_under_way() {
    let Some(mut controller) = simulated() else {
        return;
    };
    let first = controller.move_to(BTreeMap::from([(1, 20_000)]));
    until(&controller, "the first move to start", |c| {
        matches!(c.move_state(first), Some(MoveState::Running { .. }))
    });
    let second = controller.move_to(BTreeMap::from([(1, -300)]));
    assert!(matches!(ended(&controller, second), MoveState::Done(_)));
    assert!(matches!(
        controller.move_state(first),
        Some(MoveState::Failed(_))
    ));
    assert_eq!(controller.snapshot().positions[&1], -300);
}

#[test]
fn a_move_past_a_limit_fails_with_the_reason() {
    let Some(mut controller) = simulated() else {
        return;
    };
    let id = controller.move_to(BTreeMap::from([(3, 2_000_000_000)]));
    let MoveState::Failed(why) = ended(&controller, id) else {
        panic!("refused");
    };
    assert!(why.contains("range"), "{why}");
    assert_eq!(controller.errors(), [why]);
}

/// Holds a jog of axis 2 for `time`, asking for it as a button does.
fn hold(controller: &Controller, speed: i64, time: Duration) {
    let started = Instant::now();
    while started.elapsed() < time {
        controller.jog(BTreeMap::from([(2, speed)]));
        thread::sleep(Duration::from_millis(20));
    }
}

fn at_rest(controller: &Controller) -> bool {
    controller.snapshot().motion == Motion::Idle
}

#[test]
fn a_jog_runs_while_held_and_stops_when_let_go() {
    let Some(controller) = simulated() else {
        return;
    };
    // Longer than the controller runs a jog that is not renewed (MF8).
    hold(&controller, 1000, Duration::from_millis(1500));
    assert_eq!(controller.snapshot().motion, Motion::Jogging);
    controller.jog(BTreeMap::new());
    until(&controller, "the jog to stop", at_rest);
    let moved = controller.snapshot().positions[&2];
    assert!(moved > 1000, "jogged all the while: {moved}");
    // No longer asked for, without a word, it stops too.
    hold(&controller, -1000, Duration::from_millis(500));
    until(&controller, "the jog to stop by itself", at_rest);
    let back = controller.snapshot().positions[&2];
    assert!(back < moved, "jogged back: {back}");
    thread::sleep(Duration::from_millis(600));
    assert_eq!(controller.snapshot().positions[&2], back, "and stays");
    assert!(controller.errors().is_empty());
}

#[test]
fn a_jog_stopped_while_held_starts_again_only_once_let_go() {
    let Some(controller) = simulated() else {
        return;
    };
    hold(&controller, 1000, Duration::from_millis(300));
    controller.stop();
    hold(&controller, 1000, Duration::from_millis(600));
    assert_eq!(controller.snapshot().motion, Motion::Idle);
    controller.jog(BTreeMap::new());
    hold(&controller, 1000, Duration::from_millis(300));
    assert_eq!(controller.snapshot().motion, Motion::Jogging);
    controller.jog(BTreeMap::new());
    until(&controller, "the jog to stop", at_rest);
}

#[test]
fn a_move_takes_over_from_a_jog() {
    let Some(mut controller) = simulated() else {
        return;
    };
    hold(&controller, 1000, Duration::from_millis(300));
    let id = controller.move_to(BTreeMap::from([(2, 50)]));
    assert!(matches!(ended(&controller, id), MoveState::Done(_)));
    assert_eq!(controller.snapshot().positions[&2], 50);
}

#[test]
fn a_jog_refused_is_said_once() {
    let Some(controller) = simulated() else {
        return;
    };
    hold(&controller, 100_000_000, Duration::from_millis(600));
    assert_eq!(controller.errors().len(), 1);
    assert_eq!(controller.snapshot().motion, Motion::Idle);
}

#[test]
fn positions_are_set_without_moving() {
    let Some(controller) = simulated() else {
        return;
    };
    controller.set_home([4].into_iter());
    controller.set_positions(BTreeMap::from([(4, 1234)]));
    until(&controller, "the position", |c| {
        c.snapshot().positions.get(&4) == Some(&1234)
    });
    assert_eq!(controller.snapshot().home[&4], 1234);
    // Home alone is set to somewhere else (MF19).
    assert!(controller.snapshot().home_typed);
    controller.set_home_at(BTreeMap::from([(4, -500)]));
    until(&controller, "the Home", |c| c.snapshot().home[&4] == -500);
    assert_eq!(controller.snapshot().positions[&4], 1234);
    assert!(controller.errors().is_empty());
}

/// A real controller, on the port `BRICK_MOCO_PORT` names, run with
/// `cargo test -p brick-moco -- --ignored`. It moves axis 1 and back, so
/// run it with no motor wired, or one free to turn.
#[test]
#[ignore = "needs a controller on BRICK_MOCO_PORT"]
fn a_real_controller_moves() {
    let port = std::env::var("BRICK_MOCO_PORT").expect("BRICK_MOCO_PORT");
    let mut controller = Controller::open(&port);
    until(&controller, "the controller", Controller::connected);
    let snapshot = controller.snapshot();
    eprintln!("found {:?}", snapshot.info);
    let start = snapshot.positions[&1];
    let id = controller.move_to(BTreeMap::from([(1, start + 800)]));
    let MoveState::Done(_) = ended(&controller, id) else {
        panic!("{:?}", controller.move_state(id));
    };
    assert_eq!(controller.snapshot().positions[&1], start + 800);
    let id = controller.move_to(BTreeMap::from([(1, start)]));
    assert!(matches!(ended(&controller, id), MoveState::Done(_)));
    assert_eq!(controller.snapshot().positions[&1], start);
    let errors = controller.errors();
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn a_port_looked_through_with_no_controller_is_let_go() {
    let controller = Controller::begin("scripted", true, REPLY, || {
        Ok(Box::new(Scripted {
            answer: |line| Some(format!("err {} unknown no command", id(line))),
            queued: Vec::new(),
        }) as Box<dyn Transport>)
    });
    until(&controller, "it to be let go", |c| {
        c.snapshot().link == Link::Absent
    });
    assert!(controller.errors().is_empty(), "nothing is said of it");
}

/// A port held a moment longer, as by a controller just let go of, is
/// tried again rather than passed over.
#[test]
fn a_port_busy_for_a_moment_is_looked_through_again() {
    let mut tries = 0;
    let controller = Controller::begin("scripted", true, REPLY, move || {
        tries += 1;
        if tries < 4 {
            return Err("Device or resource busy".into());
        }
        Ok(Box::new(Scripted {
            // Says it is a controller of a newer protocol, so it is found
            // and refused rather than let go.
            answer: |line| {
                line.ends_with(" info").then(|| {
                    format!(
                        "ok {} brick-moco proto=9 fw=9.0.0 board=uno axes=4 rate=9800",
                        id(line)
                    )
                })
            },
            queued: Vec::new(),
        }) as Box<dyn Transport>)
    });
    until(&controller, "it to be found", |c| {
        matches!(c.snapshot().link, Link::Failed(_))
    });
}

#[test]
fn settings_change_in_turn_and_are_read_again() {
    let Some(mut controller) = simulated() else {
        return;
    };
    let id = controller.setup(vec![
        "config name=slider".into(),
        "config 2 speed=6000 accel=12000 unit=mm".into(),
    ]);
    until(&controller, "the change", |c| {
        c.setup_state(id) != Some(SetupState::Running)
    });
    assert_eq!(controller.setup_state(id), Some(SetupState::Done));
    let snapshot = controller.snapshot();
    assert_eq!(controller.name().as_deref(), Some("slider"));
    assert_eq!(snapshot.axes[&2].unit.as_deref(), Some("mm"));
    // One refused stops the rest, and says why.
    let id = controller.setup(vec![
        "config 3 speed=999999999".into(),
        "config 3 name=never".into(),
    ]);
    until(&controller, "the refusal", |c| {
        c.setup_state(id) != Some(SetupState::Running)
    });
    let Some(SetupState::Failed(why)) = controller.setup_state(id) else {
        panic!("refused: {:?}", controller.setup_state(id));
    };
    assert!(why.contains("(arg)"), "{why}");
    assert_eq!(controller.snapshot().axes[&3].name, None);
}

/// What a [`Board`] does with each request, given what it was sent before.
type Answers = Box<dyn FnMut(&str) -> Vec<String> + Send>;

/// A board with one axis named `board`, which keeps every line it is sent.
/// `answers` replies to what comes after it was found, and other requests
/// are taken as a rig at rest takes them.
struct Board {
    answers: Answers,
    sent: Arc<Mutex<Vec<String>>>,
    queued: VecDeque<String>,
}

impl Transport for Board {
    fn write_line(&mut self, line: &str) -> io::Result<()> {
        self.sent.lock().unwrap().push(line.to_owned());
        let mut replies = (self.answers)(line);
        if replies.is_empty() {
            let request = line.split_once(' ').map_or("", |(_, request)| request);
            let answer = match request {
                "info" => " brick-moco proto=1 fw=1.0.0 board=native axes=1 rate=9800 line=120",
                "config" => " name=board jog=1000",
                "config 1" => " axis=1 ready=1",
                "status" => " state=idle 1=0",
                _ => "",
            };
            replies.push(format!("ok {}{answer}", id(line)));
        }
        self.queued.extend(replies);
        Ok(())
    }

    fn read_line(&mut self, wait: Duration) -> io::Result<Option<String>> {
        if self.queued.is_empty() {
            thread::sleep(wait);
        }
        // `never` is a reply that does not come.
        Ok(self.queued.pop_front().filter(|line| line != "never"))
    }
}

fn board(
    answers: impl FnMut(&str) -> Vec<String> + Send + 'static,
) -> (Controller, Arc<Mutex<Vec<String>>>) {
    board_given(REPLY, answers)
}

/// A [`board`] taken as lost once a reply takes longer than `reply`.
fn board_given(
    reply: Duration,
    answers: impl FnMut(&str) -> Vec<String> + Send + 'static,
) -> (Controller, Arc<Mutex<Vec<String>>>) {
    let sent = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&sent);
    let mut answers: Option<Answers> = Some(Box::new(answers));
    let controller = Controller::begin("board", false, reply, move || {
        let answers = answers.take().ok_or("gone")?;
        Ok(Box::new(Board {
            answers,
            sent: Arc::clone(&log),
            queued: VecDeque::new(),
        }) as Box<dyn Transport>)
    });
    until(&controller, "the board", Controller::connected);
    (controller, sent)
}

/// How many requests of `command` the board was sent.
fn asked(sent: &Mutex<Vec<String>>, command: &str) -> usize {
    sent.lock()
        .unwrap()
        .iter()
        .filter(|line| line.split(' ').nth(1) == Some(command))
        .count()
}

/// MF9: a stop asked for while a move waits for its reply is final, also
/// when the board says it was too busy for the move and could take it later.
#[test]
fn a_stopped_move_is_never_sent_again() {
    // The board answers the move only once it was told to stop.
    let mut waiting = None;
    let (mut controller, sent) = board(move |line| match line.split(' ').nth(1) {
        Some("move") => {
            waiting = Some(id(line).to_owned());
            vec!["never".into()]
        }
        Some("stop") => {
            let mut replies = vec![format!("ok {}", id(line))];
            if let Some(id) = waiting.take() {
                replies.push(format!("err {id} busy the rig is moving"));
                replies.push("! idle why=timeout 1=0".into());
            }
            replies
        }
        _ => vec![],
    });
    let id = controller.move_to(BTreeMap::from([(1, 400)]));
    until(&controller, "the move to be sent", |_| {
        asked(&sent, "move") == 1
    });
    controller.stop();
    assert_eq!(
        ended(&controller, id),
        MoveState::Failed(t!("moco-error-stopped"))
    );
    // Long enough for the next request after the rig is at rest.
    until(&controller, "the board to be read again", |_| {
        asked(&sent, "status") >= 2
    });
    assert_eq!(asked(&sent, "move"), 1);
    assert!(controller.errors().is_empty(), "stopping is no error");
}

#[test]
fn a_move_refused_as_busy_goes_once_the_rig_is_at_rest() {
    let mut tries = 0;
    let (mut controller, sent) = board(move |line| match line.split(' ').nth(1) {
        Some("move") => {
            tries += 1;
            if tries == 1 {
                return vec![format!("err {} busy the rig is moving", id(line))];
            }
            vec![
                format!("ok {} ms=5", id(line)),
                format!("! idle {} why=done 1=400", id(line)),
            ]
        }
        Some("stop") => vec![format!("ok {}", id(line)), "! idle why=stop 1=0".into()],
        _ => vec![],
    });
    let id = controller.move_to(BTreeMap::from([(1, 400)]));
    assert!(matches!(ended(&controller, id), MoveState::Done(_)));
    assert_eq!(asked(&sent, "move"), 2);
    assert_eq!(controller.snapshot().positions[&1], 400);
}

/// A move given up before it went, for a stop or a later move, is said to
/// have been stopped rather than left waiting.
#[test]
fn a_move_given_up_before_it_went_has_ended() {
    // It is never at rest, so no move goes.
    let (mut controller, sent) = board(|line| match line.split(' ').nth(1) {
        Some("status") => vec![format!("ok {} state=jogging 1=0", id(line))],
        _ => vec![],
    });
    let first = controller.move_to(BTreeMap::from([(1, 400)]));
    let second = controller.move_to(BTreeMap::from([(1, 800)]));
    let stopped = MoveState::Failed(t!("moco-error-stopped"));
    assert_eq!(ended(&controller, first), stopped);
    assert_eq!(controller.move_state(second), Some(MoveState::Waiting));
    controller.stop();
    assert_eq!(ended(&controller, second), stopped);
    assert_eq!(asked(&sent, "move"), 0);
}

/// MC9: letting go stops a rig that was just sent somewhere, even before it
/// says it moves, and closing waits until the board was told.
#[test]
fn closing_stops_a_rig_just_sent_somewhere() {
    let (mut controller, sent) = board(|line| match line.split(' ').nth(1) {
        Some("move") => vec!["never".into()],
        _ => vec![],
    });
    controller.move_to(BTreeMap::from([(1, 400)]));
    until(&controller, "the move to be sent", |_| {
        asked(&sent, "move") == 1
    });
    let mut controllers = crate::Controllers::default();
    controllers.adopt(controller);
    controllers.close(Duration::from_secs(5));
    assert_eq!(asked(&sent, "stop"), 1);
    assert!(controllers.all().next().is_none());
}

/// MC9: a rig at rest is let go of without being told anything.
#[test]
fn closing_leaves_a_rig_at_rest_alone() {
    let (controller, sent) = board(|_| vec![]);
    let mut controllers = crate::Controllers::default();
    controllers.adopt(controller);
    controllers.close(Duration::from_secs(5));
    assert_eq!(asked(&sent, "stop"), 0);
}

/// MF18: a board that starts again by itself, or is unplugged, ends the
/// move under way and is found again.
#[test]
fn a_board_that_starts_again_ends_its_move() {
    let (mut controller, _) = board(|line| match line.split(' ').nth(1) {
        Some("move") => vec![
            format!("ok {} ms=60000", id(line)),
            "! ready brick-moco".into(),
        ],
        _ => vec![],
    });
    let id = controller.move_to(BTreeMap::from([(1, 400)]));
    assert_eq!(
        ended(&controller, id),
        MoveState::Failed(t!("moco-error-restarted"))
    );
}

/// A board unplugged once it has been asked to move.
struct Unplugged {
    board: Board,
    gone: bool,
}

impl Transport for Unplugged {
    fn write_line(&mut self, line: &str) -> io::Result<()> {
        self.gone = self.gone || line.contains(" move ");
        self.board.write_line(line)
    }

    fn read_line(&mut self, wait: Duration) -> io::Result<Option<String>> {
        if self.gone {
            return Err(io::Error::other("unplugged"));
        }
        self.board.read_line(wait)
    }
}

/// MC9: a controller unplugged during a move fails that move, and is said
/// once to be lost however often it is looked for, until it is back.
#[test]
fn a_controller_lost_in_a_move_is_said_once_and_found_again() {
    let tries = Arc::new(Mutex::new(0));
    let tried = Arc::clone(&tries);
    let plugged_in = Arc::new(AtomicBool::new(true));
    let port = Arc::clone(&plugged_in);
    let mut controller = Controller::start("board", move || {
        *tried.lock().unwrap() += 1;
        if !port.load(Ordering::SeqCst) {
            return Err("no such port".into());
        }
        Ok(Box::new(Unplugged {
            board: Board {
                answers: Box::new(|_| vec![]),
                sent: Arc::default(),
                queued: VecDeque::new(),
            },
            gone: false,
        }) as Box<dyn Transport>)
    });
    until(&controller, "the board", Controller::connected);
    plugged_in.store(false, Ordering::SeqCst);
    let id = controller.move_to(BTreeMap::from([(1, 400)]));
    let MoveState::Failed(why) = ended(&controller, id) else {
        panic!("{:?}", controller.move_state(id));
    };
    assert!(why.contains("unplugged"), "{why}");
    until(&controller, "it to be looked for", |_| {
        *tries.lock().unwrap() >= 5
    });
    assert!(!controller.connected());
    // One sent while it is away fails rather than waiting for it.
    let away = controller.move_to(BTreeMap::from([(1, 800)]));
    assert!(matches!(ended(&controller, away), MoveState::Failed(_)));
    plugged_in.store(true, Ordering::SeqCst);
    until(&controller, "the board again", Controller::connected);
    assert_eq!(controller.errors(), [why, "no such port".to_owned()]);
}

/// MC9: a controller that stops answering is taken as lost, and the move it
/// was asked for with it.
#[test]
fn a_silent_controller_is_taken_as_lost() {
    let reply = Duration::from_secs(1);
    let (mut controller, sent) = board_given(reply, |line| match line.split(' ').nth(1) {
        Some("move") => vec!["never".into()],
        _ => vec![],
    });
    let id = controller.move_to(BTreeMap::from([(1, 400)]));
    assert!(matches!(ended(&controller, id), MoveState::Failed(_)));
    assert!(!controller.connected());
    assert_eq!(controller.errors()[0], t!("moco-error-no-reply"));
    // It may be moving all the same, so it was told to stop.
    assert_eq!(asked(&sent, "stop"), 1);
}

/// MC16: an emergency stop halts a move at once, short of its target, and
/// nothing moves until the rig is released.
#[test]
fn an_emergency_stop_holds_the_rig_until_released() {
    let Some(mut controller) = simulated() else {
        return;
    };
    let id = controller.move_to(BTreeMap::from([(1, 100_000)]));
    until(&controller, "the move to get going", |c| {
        c.snapshot().positions[&1] > 200
    });
    controller.emergency_stop();
    assert_eq!(
        ended(&controller, id),
        MoveState::Failed(t!("moco-error-stopped"))
    );
    until(&controller, "the rig to rest", at_rest);
    let at = controller.snapshot().positions[&1];
    assert!(at < 100_000, "{at}");

    let refused = controller.move_to(BTreeMap::from([(1, 0)]));
    assert_eq!(
        controller.move_state(refused),
        Some(MoveState::Failed(t!("moco-error-emergency")))
    );
    hold(&controller, 2000, Duration::from_millis(400));
    assert_eq!(controller.snapshot().positions[&1], at);

    controller.release();
    let back = controller.move_to(BTreeMap::from([(1, at - 100)]));
    assert!(matches!(ended(&controller, back), MoveState::Done(_)));
}

/// CL4: a stop from another thread halts every controller at once, without
/// the program, and does not keep one the program let go of.
#[test]
fn a_stop_from_another_thread_halts_the_rig() {
    let (controller, sent) = board(|_| vec![]);
    until(&controller, "the board", Controller::connected);
    let mut controllers = crate::Controllers::default();
    let stopper = controllers.stopper();
    assert!(!stopper.stop());
    controllers.adopt(controller);
    let theirs = stopper.clone();
    assert!(thread::spawn(move || theirs.stop()).join().unwrap());
    let controller = controllers.all().next().unwrap();
    until(controller, "the halt", |_| asked(&sent, "halt") >= 1);
    assert!(controller.emergency());
    controllers.close(Duration::from_secs(5));
    assert!(!stopper.stop());
}

/// MC16: a halt that did not get through is sent again until the board says
/// it is at rest.
#[test]
fn an_emergency_stop_is_repeated_until_the_rig_rests() {
    let mut halts = 0;
    let (controller, sent) = board(move |line| match line.split(' ').nth(1) {
        Some("halt") => {
            halts += 1;
            vec![format!("ok {}", id(line))]
        }
        Some("status") if halts < 3 => vec![format!("ok {} state=moving 1=5", id(line))],
        _ => vec![],
    });
    controller.emergency_stop();
    until(&controller, "the rig to rest", |c| {
        asked(&sent, "halt") >= 3 && at_rest(c)
    });
}

/// MC16: a controller lost when the emergency stop was pressed is halted as
/// soon as it is found, before its settings are read.
#[test]
fn a_controller_found_again_is_halted_first() {
    let sent = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&sent);
    let there = Arc::new(Mutex::new(false));
    let plugged = Arc::clone(&there);
    let controller = Controller::start("board", move || {
        if !*plugged.lock().unwrap() {
            return Err("gone".into());
        }
        Ok(Box::new(Board {
            answers: Box::new(|_| vec![]),
            sent: Arc::clone(&log),
            queued: VecDeque::new(),
        }) as Box<dyn Transport>)
    });
    until(&controller, "the board to be missed", |c| {
        matches!(c.snapshot().link, Link::Failed(_))
    });
    controller.emergency_stop();
    *there.lock().unwrap() = true;
    until(&controller, "the board", Controller::connected);
    let sent = sent.lock().unwrap();
    let first = |command: &str| {
        sent.iter()
            .position(|l| l.split(' ').nth(1) == Some(command))
    };
    assert!(
        first("halt").unwrap() < first("config").unwrap(),
        "{sent:?}"
    );
}
