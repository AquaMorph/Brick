//! Talking to one controller from a thread of its own (MF18, MC9): finding
//! it on its port, learning its axes, sending moves and jogs one request at
//! a time, and following where its axes are. The program asks for things
//! through a [`Controller`] and reads what is known from it, never waiting
//! on the port.

use std::collections::BTreeMap;
use std::io::{self, Read, Write};
use std::sync::{Arc, Mutex, MutexGuard, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use crate::protocol::{self, AxisConfig, Info, Line, Motion, PROTOCOL, Refusal};

/// How long a port that could not be used waits before it is tried again,
/// so a controller can be plugged in while the program runs.
const REOPEN: Duration = Duration::from_secs(2);
/// How long a controller is given to say who it is: opening the port
/// resets an Uno or a Mega, which takes a second or two (MF18).
const FIND: Duration = Duration::from_millis(3500);
/// How often `info` is asked while finding it, as a board starting up
/// drops what it is sent.
const ASK_EVERY: Duration = Duration::from_millis(500);
/// How long a reply may take before the controller is taken as lost. Its
/// requests wait at most 100 milliseconds (MF15).
const REPLY: Duration = Duration::from_secs(3);
/// How often where the axes are is read, while they move and at rest.
const POLL_MOVING: Duration = Duration::from_millis(100);
const POLL_IDLE: Duration = Duration::from_millis(500);
/// A jog the program stops asking for for this long is stopped, as when a
/// button is let go without a word.
const JOG_HELD: Duration = Duration::from_millis(300);

/// A line connection to a controller: its serial port, or a simulated
/// board in tests.
pub trait Transport: Send {
    fn write_line(&mut self, line: &str) -> io::Result<()>;
    /// The next line sent, waiting at most `wait`, or `None` if none came.
    fn read_line(&mut self, wait: Duration) -> io::Result<Option<String>>;
}

/// A controller's serial port (MF3).
struct Serial {
    port: Box<dyn serialport::SerialPort>,
    /// What was read past the last whole line.
    buffer: Vec<u8>,
}

impl Serial {
    fn open(path: &str) -> Result<Serial, String> {
        let port = serialport::new(path, 115_200)
            .timeout(Duration::from_millis(5))
            .open()
            .map_err(|e| t!("moco-error-open", port = path, error = e.to_string()))?;
        Ok(Serial {
            port,
            buffer: Vec::new(),
        })
    }
}

impl Transport for Serial {
    fn write_line(&mut self, line: &str) -> io::Result<()> {
        self.port.write_all(format!("{line}\n").as_bytes())?;
        self.port.flush()
    }

    fn read_line(&mut self, wait: Duration) -> io::Result<Option<String>> {
        let until = Instant::now() + wait;
        let mut chunk = [0u8; 256];
        loop {
            if let Some(end) = self.buffer.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = self.buffer.drain(..=end).collect();
                return Ok(Some(String::from_utf8_lossy(&line).trim().to_owned()));
            }
            // A line is never this long; what is there is noise.
            if self.buffer.len() > 4096 {
                self.buffer.clear();
            }
            match self.port.read(&mut chunk) {
                Ok(read) => self.buffer.extend_from_slice(&chunk[..read]),
                Err(e) if e.kind() == io::ErrorKind::TimedOut => {}
                Err(e) => return Err(e),
            }
            if Instant::now() >= until {
                return Ok(None);
            }
        }
    }
}

/// Whether the program is talking to the controller (MC9).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Link {
    /// Looking for it on its port.
    #[default]
    Finding,
    /// Talking to it.
    Connected,
    /// It could not be found or was lost, for the reason given; it is
    /// looked for again every few seconds.
    Failed(String),
}

/// What is known of the controller, as last read.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot {
    pub link: Link,
    /// Who it is, once found.
    pub info: Option<Info>,
    /// Its axes' settings, by number from 1.
    pub axes: BTreeMap<u8, AxisConfig>,
    /// Where each ready axis is, in steps, as last read (MF5).
    pub positions: BTreeMap<u8, i64>,
    pub motion: Motion,
}

/// How a move the program asked for is going (MC5).
#[derive(Debug, Clone, PartialEq)]
pub enum MoveState {
    /// Waiting to be sent, as while the rig stops what it was doing.
    Waiting,
    /// Under way, to arrive about at `until`, `took` after it started.
    Running { until: Instant, took: Duration },
    /// Arrived at its targets at this moment.
    Done(Instant),
    /// It did not arrive, for the reason given.
    Failed(String),
}

/// What the program asks of the controller.
enum Order {
    Move { id: u64, targets: BTreeMap<u8, i64> },
    Jog(BTreeMap<u8, i32>),
    Stop,
    Halt,
    Position(BTreeMap<u8, i64>),
}

#[derive(Default)]
struct Shared {
    snapshot: Snapshot,
    /// The moves asked for that are still followed, by id.
    moves: BTreeMap<u64, MoveState>,
    errors: Vec<String>,
}

impl Shared {
    fn set_move(&mut self, id: u64, state: MoveState) {
        self.moves.insert(id, state);
        // Only the latest few are ever asked about.
        while self.moves.len() > 8 {
            self.moves.pop_first();
        }
    }

    /// Fails every move not yet ended, as when the controller is lost.
    fn fail_moves(&mut self, why: &str) {
        for state in self.moves.values_mut() {
            if matches!(state, MoveState::Waiting | MoveState::Running { .. }) {
                *state = MoveState::Failed(why.to_owned());
            }
        }
    }
}

fn lock(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// A controller on a serial port, talked to from a thread of its own
/// until this is dropped (MC9).
pub struct Controller {
    port: String,
    orders: mpsc::Sender<Order>,
    shared: Arc<Mutex<Shared>>,
    next_move: u64,
}

impl Controller {
    /// Starts looking for a controller on the serial port at `path`.
    pub fn open(path: &str) -> Controller {
        let owned = path.to_owned();
        Controller::start(path, move || {
            Serial::open(&owned).map(|serial| Box::new(serial) as Box<dyn Transport>)
        })
    }

    /// Starts talking to a controller through whatever `connect` opens,
    /// as a test opens a simulated board; it is called again whenever the
    /// controller is lost.
    pub fn start(
        port: &str,
        connect: impl FnMut() -> Result<Box<dyn Transport>, String> + Send + 'static,
    ) -> Controller {
        let (orders, received) = mpsc::channel();
        let shared = Arc::new(Mutex::new(Shared::default()));
        let theirs = Arc::clone(&shared);
        let spawned = thread::Builder::new()
            .name("moco controller".into())
            .spawn(move || run(connect, &received, &theirs));
        if let Err(e) = spawned {
            let mut shared = lock(&shared);
            shared.snapshot.link = Link::Failed(e.to_string());
        }
        Controller {
            port: port.to_owned(),
            orders,
            shared,
            next_move: 0,
        }
    }

    /// The port it is on.
    pub fn port(&self) -> &str {
        &self.port
    }

    /// What is known of it now.
    pub fn snapshot(&self) -> Snapshot {
        lock(&self.shared).snapshot.clone()
    }

    pub fn connected(&self) -> bool {
        lock(&self.shared).snapshot.link == Link::Connected
    }

    /// Moves the axes given to their positions in steps, arriving together
    /// (MF7), stopping first whatever the rig was doing. A move asked for
    /// before an earlier one was sent replaces it. Returns the move's id,
    /// to follow it with [`Controller::move_state`].
    pub fn move_to(&mut self, targets: BTreeMap<u8, i64>) -> u64 {
        self.next_move += 1;
        let id = self.next_move;
        let mut shared = lock(&self.shared);
        if shared.snapshot.link == Link::Connected {
            shared.set_move(id, MoveState::Waiting);
            drop(shared);
            let _ = self.orders.send(Order::Move { id, targets });
        } else {
            shared.set_move(id, MoveState::Failed(t!("moco-error-not-connected")));
        }
        id
    }

    /// How the move with `id` is going, while it is followed.
    pub fn move_state(&self, id: u64) -> Option<MoveState> {
        lock(&self.shared).moves.get(&id).cloned()
    }

    /// Runs axes at speeds in steps a second, for as long as this is
    /// called again within a few tenths of a second, as while a button is
    /// held, then slows them to a stop (MF8).
    pub fn jog(&self, speeds: BTreeMap<u8, i32>) {
        let _ = self.orders.send(Order::Jog(speeds));
    }

    /// Slows everything to a stop (MF9).
    pub fn stop(&self) {
        let _ = self.orders.send(Order::Stop);
    }

    /// Stops everything at once (MF9).
    pub fn halt(&self) {
        let _ = self.orders.send(Order::Halt);
    }

    /// Says where axes are, in steps, without moving them, as once the rig
    /// is lined up (MF5).
    pub fn set_positions(&self, positions: BTreeMap<u8, i64>) {
        let _ = self.orders.send(Order::Position(positions));
    }

    /// Errors not taken yet, each said once each time it starts.
    pub fn errors(&self) -> Vec<String> {
        std::mem::take(&mut lock(&self.shared).errors)
    }
}

/// How talking to a controller ended.
enum Ended {
    /// The program let go of it.
    Closed,
    /// It was lost, for the reason given, or empty when it simply started
    /// again and is to be found again at once.
    Lost(String),
}

fn run(
    mut connect: impl FnMut() -> Result<Box<dyn Transport>, String>,
    orders: &mpsc::Receiver<Order>,
    shared: &Mutex<Shared>,
) {
    // The reason last told, so a failure is said once until it changes.
    let mut told: Option<String> = None;
    loop {
        let ended = match connect() {
            Ok(transport) => {
                lock(shared).snapshot.link = Link::Finding;
                let mut session = Session::new(transport, shared);
                match session.find() {
                    Ok(()) => {
                        told = None;
                        session.run(orders)
                    }
                    Err(why) => Ended::Lost(why),
                }
            }
            Err(why) => Ended::Lost(why),
        };
        let why = match ended {
            Ended::Closed => return,
            Ended::Lost(why) => why,
        };
        {
            let mut shared = lock(shared);
            let reason = if why.is_empty() {
                t!("moco-error-restarted")
            } else {
                why.clone()
            };
            shared.fail_moves(&reason);
            shared.snapshot = Snapshot {
                link: if why.is_empty() {
                    Link::Finding
                } else {
                    Link::Failed(why.clone())
                },
                ..Snapshot::default()
            };
            if !why.is_empty() && told.as_ref() != Some(&why) {
                shared.errors.push(why.clone());
                told = Some(why.clone());
            }
        }
        if !why.is_empty() && !wait(REOPEN, orders, shared) {
            return;
        }
    }
}

/// Waits `time` while no controller is there, failing the moves asked for
/// meanwhile. Returns false once the program has let go of it.
fn wait(time: Duration, orders: &mpsc::Receiver<Order>, shared: &Mutex<Shared>) -> bool {
    let until = Instant::now() + time;
    loop {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return true;
        }
        match orders.recv_timeout(left) {
            Ok(Order::Move { id, .. }) => {
                lock(shared).set_move(id, MoveState::Failed(t!("moco-error-not-connected")));
            }
            Ok(_) => {}
            Err(mpsc::RecvTimeoutError::Timeout) => return true,
            Err(mpsc::RecvTimeoutError::Disconnected) => return false,
        }
    }
}

/// What a request waiting for its reply was.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Asked {
    Status,
    Move(u64),
    Jog,
    Position,
}

struct Session<'a> {
    port: Box<dyn Transport>,
    shared: &'a Mutex<Shared>,
    next_id: u32,
    /// The one request waiting for its reply (MF18), with when it went.
    pending: Option<(u32, Asked, Instant)>,
    /// The moves sent, with their targets, by the request that sent them,
    /// until they end.
    sent: BTreeMap<u32, (u64, BTreeMap<u8, i64>)>,
    /// The move to send once the rig is at rest.
    wanted: Option<(u64, BTreeMap<u8, i64>)>,
    /// Whether the rig was asked to stop so `wanted` could go.
    stopping: bool,
    /// The jog the program asks for, and when it last asked.
    jog: BTreeMap<u8, i32>,
    jog_asked: Instant,
    /// The jog last sent, and when.
    jogging: BTreeMap<u8, i32>,
    jog_sent: Instant,
    /// How long a jog runs unless renewed (MF8).
    jog_time: Duration,
    /// Positions to set once the rig is at rest (MF5).
    positions: Option<BTreeMap<u8, i64>>,
    last_poll: Instant,
}

impl<'a> Session<'a> {
    fn new(port: Box<dyn Transport>, shared: &'a Mutex<Shared>) -> Session<'a> {
        let now = Instant::now();
        Session {
            port,
            shared,
            next_id: 0,
            pending: None,
            sent: BTreeMap::new(),
            wanted: None,
            stopping: false,
            jog: BTreeMap::new(),
            jog_asked: now,
            jogging: BTreeMap::new(),
            jog_sent: now,
            jog_time: Duration::from_secs(1),
            positions: None,
            last_poll: now,
        }
    }

    fn lost(e: &io::Error) -> String {
        t!("moco-error-lost", error = e.to_string())
    }

    /// Sends `command` with `values` under a new id, returning the id.
    fn send(&mut self, command: &str, values: &BTreeMap<u8, i64>) -> Result<u32, String> {
        self.next_id = self.next_id.wrapping_add(1) % 2_000_000_000;
        let id = self.next_id;
        self.port
            .write_line(&protocol::request(id, command, values))
            .map_err(|e| Session::lost(&e))?;
        Ok(id)
    }

    /// Asks `command` and waits for its reply, as while finding the
    /// controller, setting aside events meanwhile.
    fn ask(&mut self, command: &str) -> Result<Vec<String>, String> {
        let id = self.send(command, &BTreeMap::new())?;
        let until = Instant::now() + REPLY;
        while Instant::now() < until {
            let Some(line) = self
                .port
                .read_line(Duration::from_millis(50))
                .map_err(|e| Session::lost(&e))?
            else {
                continue;
            };
            if let Some(Line::Reply {
                id: Some(got),
                answer,
            }) = protocol::parse(&line)
                && got == id
            {
                return answer.map_err(|refusal| refused(&refusal));
            }
        }
        Err(t!("moco-error-no-reply"))
    }

    /// Finds the controller and learns its axes (MF18).
    fn find(&mut self) -> Result<(), String> {
        let started = Instant::now();
        let mut asked: Option<(u32, Instant)> = None;
        let info = loop {
            if started.elapsed() > FIND {
                return Err(t!("moco-error-not-found"));
            }
            if asked.is_none_or(|(_, at)| at.elapsed() >= ASK_EVERY) {
                let id = self.send("info", &BTreeMap::new())?;
                asked = Some((id, Instant::now()));
            }
            let Some(line) = self
                .port
                .read_line(Duration::from_millis(50))
                .map_err(|e| Session::lost(&e))?
            else {
                continue;
            };
            match protocol::parse(&line) {
                // It just started, so it takes requests now.
                Some(Line::Event { name, .. }) if name == "ready" => asked = None,
                Some(Line::Reply {
                    id: Some(id),
                    answer,
                }) if asked.is_some_and(|(asked, _)| asked == id) => match answer {
                    Ok(words) => match Info::parse(&words) {
                        Some(info) => break info,
                        None => return Err(t!("moco-error-not-found")),
                    },
                    Err(_) => return Err(t!("moco-error-not-found")),
                },
                _ => {}
            }
        };
        if info.proto > PROTOCOL {
            return Err(t!("moco-error-newer", proto = info.proto));
        }
        let controller = self.ask("config")?;
        if let Some(jog) = protocol::field(&controller, "jog").and_then(|j| j.parse().ok()) {
            self.jog_time = Duration::from_millis(jog);
        }
        let mut axes = BTreeMap::new();
        for axis in 1..=info.axes {
            let words = self.ask(&format!("config {axis}"))?;
            if let Some(config) = AxisConfig::parse(&words) {
                axes.insert(axis, config);
            }
        }
        let status = self.ask("status")?;
        let mut shared = lock(self.shared);
        shared.snapshot = Snapshot {
            link: Link::Connected,
            info: Some(info),
            axes,
            positions: protocol::by_axis(&status),
            motion: protocol::field(&status, "state")
                .and_then(Motion::parse)
                .unwrap_or_default(),
        };
        Ok(())
    }

    fn motion(&self) -> Motion {
        lock(self.shared).snapshot.motion
    }

    /// Talks to the controller until the program lets go of it or it is
    /// lost.
    fn run(&mut self, orders: &mpsc::Receiver<Order>) -> Ended {
        loop {
            match self.take_orders(orders) {
                Ok(true) => {}
                Ok(false) => return Ended::Closed,
                Err(why) => return Ended::Lost(why),
            }
            if self.pending.is_none()
                && let Err(why) = self.next_request()
            {
                return Ended::Lost(why);
            }
            match self.port.read_line(Duration::from_millis(10)) {
                Ok(Some(line)) => {
                    if let Some(line) = protocol::parse(&line)
                        && let Some(ended) = self.take(line)
                    {
                        return ended;
                    }
                }
                Ok(None) => {}
                Err(e) => return Ended::Lost(Session::lost(&e)),
            }
            if self
                .pending
                .is_some_and(|(_, _, sent)| sent.elapsed() > REPLY)
            {
                return Ended::Lost(t!("moco-error-no-reply"));
            }
        }
    }

    /// Takes what the program asked for. Returns false once it has let go.
    fn take_orders(&mut self, orders: &mpsc::Receiver<Order>) -> Result<bool, String> {
        loop {
            match orders.try_recv() {
                Ok(Order::Move { id, targets }) => self.wanted = Some((id, targets)),
                Ok(Order::Jog(speeds)) => {
                    self.jog = speeds;
                    self.jog_asked = Instant::now();
                }
                // Stopping and halting go at once, whatever waits (MF9).
                Ok(order @ (Order::Stop | Order::Halt)) => {
                    let command = if matches!(order, Order::Halt) {
                        "halt"
                    } else {
                        "stop"
                    };
                    self.wanted = None;
                    self.jog.clear();
                    self.send(command, &BTreeMap::new())?;
                }
                Ok(Order::Position(positions)) => self.positions = Some(positions),
                Err(mpsc::TryRecvError::Empty) => return Ok(true),
                Err(mpsc::TryRecvError::Disconnected) => {
                    // A rig left moving would run on with no one watching.
                    if self.motion() != Motion::Idle {
                        let _ = self.send("stop", &BTreeMap::new());
                    }
                    return Ok(false);
                }
            }
        }
    }

    /// Sends the next request, if one is due: the move waiting, the jog,
    /// positions to set, or reading where the axes are.
    fn next_request(&mut self) -> Result<(), String> {
        let motion = self.motion();
        let none = BTreeMap::new();
        if let Some((move_id, targets)) = &self.wanted {
            if motion == Motion::Idle {
                let (move_id, targets) = (*move_id, targets.clone());
                self.wanted = None;
                self.stopping = false;
                let id = self.send("move", &targets)?;
                self.sent.insert(id, (move_id, targets));
                self.pending = Some((id, Asked::Move(move_id), Instant::now()));
                return Ok(());
            }
            if !self.stopping {
                self.stopping = true;
                self.send("stop", &none)?;
            }
        }
        // A jog the program stopped asking for comes to a stop.
        let held = self.jog_asked.elapsed() < JOG_HELD;
        let jog: BTreeMap<u8, i32> = self
            .jog
            .iter()
            .filter(|(_, speed)| held && **speed != 0)
            .map(|(axis, speed)| (*axis, *speed))
            .collect();
        let renew = !jog.is_empty() && self.jog_sent.elapsed() >= self.jog_time / 3;
        if self.wanted.is_none() && motion != Motion::Moving && (jog != self.jogging || renew) {
            let mut values: BTreeMap<u8, i64> =
                self.jogging.keys().map(|axis| (*axis, 0)).collect();
            values.extend(jog.iter().map(|(axis, speed)| (*axis, i64::from(*speed))));
            self.jogging = jog;
            self.jog_sent = Instant::now();
            if !values.is_empty() {
                let id = self.send("jog", &values)?;
                self.pending = Some((id, Asked::Jog, Instant::now()));
                return Ok(());
            }
        }
        if motion == Motion::Idle
            && let Some(positions) = self.positions.take()
        {
            let id = self.send("pos", &positions)?;
            self.pending = Some((id, Asked::Position, Instant::now()));
            return Ok(());
        }
        let every = if motion == Motion::Idle {
            POLL_IDLE
        } else {
            POLL_MOVING
        };
        if self.last_poll.elapsed() >= every {
            self.last_poll = Instant::now();
            let id = self.send("status", &none)?;
            self.pending = Some((id, Asked::Status, Instant::now()));
        }
        Ok(())
    }

    /// Takes a line the controller sent. Returns how talking to it ended,
    /// if it did.
    fn take(&mut self, line: Line) -> Option<Ended> {
        match line {
            Line::Reply { id, answer } => {
                let (pending, asked, _) = self.pending?;
                if id != Some(pending) {
                    // A reply to `stop` or `halt`, sent at any time.
                    return None;
                }
                self.pending = None;
                self.answered(asked, answer);
            }
            Line::Event { name, id, words } => match name.as_str() {
                "idle" => self.ended(id, &words),
                // It started again, so its positions are 0 and what it was
                // doing is gone: it is found again.
                "ready" => return Some(Ended::Lost(String::new())),
                _ => {}
            },
        }
        None
    }

    fn answered(&mut self, asked: Asked, answer: Result<Vec<String>, Refusal>) {
        let mut shared = lock(self.shared);
        match (asked, answer) {
            (Asked::Status, Ok(words)) => {
                if let Some(motion) = protocol::field(&words, "state").and_then(Motion::parse) {
                    shared.snapshot.motion = motion;
                }
                shared.snapshot.positions = protocol::by_axis(&words);
            }
            (Asked::Move(id), Ok(words)) => {
                let took = Duration::from_millis(
                    protocol::field(&words, "ms")
                        .and_then(|ms| ms.parse().ok())
                        .unwrap_or(0),
                );
                // Its end may have come first, for a move with nothing to do.
                if shared.moves.get(&id) == Some(&MoveState::Waiting) {
                    shared.set_move(
                        id,
                        MoveState::Running {
                            until: Instant::now() + took,
                            took,
                        },
                    );
                    shared.snapshot.motion = Motion::Moving;
                }
            }
            (Asked::Move(id), Err(refusal)) => {
                let targets = self
                    .sent
                    .iter()
                    .find(|(_, (m, _))| *m == id)
                    .map(|(request, (_, targets))| (*request, targets.clone()));
                if let Some((request, targets)) = targets {
                    self.sent.remove(&request);
                    // The rig was doing something else, such as a jog
                    // timing out: it stops, and the move goes once it has.
                    if refusal.code == "busy" && self.wanted.is_none() {
                        shared.snapshot.motion = Motion::Stopping;
                        self.wanted = Some((id, targets));
                        self.stopping = false;
                        return;
                    }
                }
                let why = refused(&refusal);
                shared.set_move(id, MoveState::Failed(why.clone()));
                shared.errors.push(why);
            }
            (Asked::Jog, Ok(_)) => {
                if !self.jogging.is_empty() {
                    shared.snapshot.motion = Motion::Jogging;
                }
            }
            (Asked::Position, Ok(words)) => shared.snapshot.positions = protocol::by_axis(&words),
            (Asked::Jog | Asked::Position, Err(refusal)) => {
                if refusal.code == "busy" && asked == Asked::Jog {
                    // Sent again once the rig is free.
                    self.jogging.clear();
                } else {
                    shared.errors.push(refused(&refusal));
                }
            }
            (Asked::Status, Err(_)) => {}
        }
    }

    /// A motion ended (MF5).
    fn ended(&mut self, id: Option<u32>, words: &[String]) {
        let mut shared = lock(self.shared);
        shared.snapshot.motion = Motion::Idle;
        shared.snapshot.positions.extend(protocol::by_axis(words));
        self.jogging.clear();
        let Some((move_id, _)) = id.and_then(|id| self.sent.remove(&id)) else {
            return;
        };
        let state = if protocol::field(words, "why") == Some("done") {
            MoveState::Done(Instant::now())
        } else {
            MoveState::Failed(t!("moco-error-stopped"))
        };
        shared.set_move(move_id, state);
    }
}

/// What a person is told of a refused request (MF6).
fn refused(refusal: &Refusal) -> String {
    t!(
        "moco-error-refused",
        code = refusal.code.as_str(),
        message = refusal.message.as_str()
    )
}

#[cfg(test)]
mod tests;
