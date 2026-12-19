//! A controller talked to as a host does: a scripted board for what the
//! host must refuse, and the firmware's own simulator (MF17), when it has
//! been built, for real moves, jogs, and positions.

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

#[test]
fn a_jog_runs_while_held_and_stops_when_let_go() {
    let Some(controller) = simulated() else {
        return;
    };
    let started = Instant::now();
    while started.elapsed() < Duration::from_millis(500) {
        controller.jog(BTreeMap::from([(2, 1000)]));
        thread::sleep(Duration::from_millis(50));
    }
    until(&controller, "the jog to stop", |c| {
        c.snapshot().motion == Motion::Idle
    });
    let moved = controller.snapshot().positions[&2];
    assert!(moved > 100, "jogged forward: {moved}");
    thread::sleep(Duration::from_millis(600));
    assert_eq!(controller.snapshot().positions[&2], moved, "and stays");
}

#[test]
fn positions_are_set_without_moving() {
    let Some(controller) = simulated() else {
        return;
    };
    controller.set_positions(BTreeMap::from([(4, 1234)]));
    until(&controller, "the position", |c| {
        c.snapshot().positions.get(&4) == Some(&1234)
    });
}

/// A real controller, on the port `BRICK_MOCO_PORT` names, run with
/// `cargo test -p brick-moco -- --ignored`. It moves axis 1 and back, so
/// run it with no motor wired, or one free to turn.
#[test]
#[ignore = "needs a controller on BRICK_MOCO_PORT"]
fn a_real_controller_moves_and_jogs() {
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
    let started = Instant::now();
    while started.elapsed() < Duration::from_millis(400) {
        controller.jog(BTreeMap::from([(1, -500)]));
        thread::sleep(Duration::from_millis(50));
    }
    until(&controller, "the jog to stop", |c| {
        c.snapshot().motion == Motion::Idle
    });
    let id = controller.move_to(BTreeMap::from([(1, start)]));
    assert!(matches!(ended(&controller, id), MoveState::Done(_)));
    assert_eq!(controller.snapshot().positions[&1], start);
    assert!(controller.errors().is_empty());
}
