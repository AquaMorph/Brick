//! Talking to one controller from a thread of its own (MF18, MC9): finding
//! it on its port, learning its axes, sending moves and jogs one request at
//! a time, and following where its axes are. The program asks for things
//! through a [`Controller`] and reads what is known from it, never waiting
//! on the port.

use std::collections::{BTreeMap, VecDeque};
use std::io::{self, Read, Write};
use std::sync::{Arc, Mutex, MutexGuard, Weak, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use crate::protocol::{self, AxisConfig, ControllerConfig, Info, Line, Motion, PROTOCOL, Refusal};

/// How long a port that could not be used waits before it is tried again,
/// so a controller can be plugged in while the program runs.
const REOPEN: Duration = Duration::from_millis(if cfg!(test) { 50 } else { 2000 });
/// How long a controller is given to say who it is: opening the port
/// resets an Uno or a Mega, which takes a second or two (MF18).
const FIND: Duration = Duration::from_millis(3500);
/// How long a port looked through is tried before it is let go as one
/// that cannot be opened: longer than a controller let go of while it was
/// still finding the board takes to close it.
const PROBE_OPEN: Duration = Duration::from_secs(5);
/// How often `info` is asked while finding it, as a board starting up
/// drops what it is sent.
const ASK_EVERY: Duration = Duration::from_millis(500);
/// How long a reply may take before the controller is taken as lost. Its
/// requests wait at most 100 milliseconds (MF15).
const REPLY: Duration = Duration::from_secs(3);
/// How often where the axes are is read, while they move and at rest.
const POLL_MOVING: Duration = Duration::from_millis(100);
const POLL_IDLE: Duration = Duration::from_millis(500);
/// A jog the program stops asking for for this long is stopped, as when the
/// button held is no longer drawn.
const JOG_HELD: Duration = Duration::from_millis(300);

/// A line connection to a controller: its serial port, or a simulated
/// board in tests and for the virtual rig (MC13).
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
    Connected,
    /// It could not be found or was lost, for the reason given; it is
    /// looked for again every few seconds.
    Failed(String),
    /// Nothing on a port looked through answered as a controller, so it is
    /// let go (MC9).
    Absent,
}

/// What is known of the controller, as last read.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot {
    pub link: Link,
    /// Who it is, once found.
    pub info: Option<Info>,
    /// Its own settings, such as its name (MF11).
    pub controller: ControllerConfig,
    /// Its axes' settings, by number from 1.
    pub axes: BTreeMap<u8, AxisConfig>,
    /// Where each ready axis is, in steps, as last read (MF5).
    pub positions: BTreeMap<u8, i64>,
    /// Physical home targets in this connection's step coordinates.
    pub home: BTreeMap<u8, i64>,
    pub persistent_points: bool,
    /// Whether Home can be set to a position the axis is not at, which
    /// older firmware that keeps Home cannot do (MF19).
    pub home_typed: bool,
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

/// How a change to the controller's settings is going (MC11).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetupState {
    /// Waiting for the rig to be at rest, or being sent.
    Running,
    /// Every request was taken, and the settings read again.
    Done,
    /// A request was refused, for the reason given, and those after it
    /// not sent; the settings were read again.
    Failed(String),
}

/// What the program asks of the controller.
enum Order {
    Move {
        id: u64,
        targets: BTreeMap<u8, i64>,
    },
    Setup {
        id: u64,
        requests: Vec<String>,
    },
    /// Speeds in steps a second, and when they were asked for.
    Jog(BTreeMap<u8, i64>, Instant),
    Stop,
    Halt,
    Position(BTreeMap<u8, i64>),
    Home(BTreeMap<u8, i64>),
    HomeAt(BTreeMap<u8, i64>),
}

#[derive(Default)]
struct Shared {
    snapshot: Snapshot,
    /// The moves asked for that are still followed, by id.
    moves: BTreeMap<u64, MoveState>,
    /// The changes to its settings asked for, by id.
    setups: BTreeMap<u64, SetupState>,
    errors: Vec<String>,
    /// Whether an emergency stop holds the rig still (MC16).
    emergency: bool,
    /// Whether a [`Stopper`] asked for a halt that has not been sent yet.
    halt: bool,
}

/// Stops one controller from any thread (MC16). It does not keep the
/// controller, whose thread ends when the program lets go of it.
#[derive(Clone)]
pub(crate) struct Stopper(Weak<Mutex<Shared>>);

impl Stopper {
    /// Halts the controller, as [`Controller::emergency_stop`] does. Returns
    /// whether it is still there.
    pub(crate) fn stop(&self) -> bool {
        let Some(shared) = self.0.upgrade() else {
            return false;
        };
        let mut shared = lock(&shared);
        shared.emergency = true;
        shared.halt = true;
        shared.snapshot.link != Link::Absent
    }

    pub(crate) fn gone(&self) -> bool {
        self.0.strong_count() == 0
    }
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
        for state in self.setups.values_mut() {
            if *state == SetupState::Running {
                *state = SetupState::Failed(why.to_owned());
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
    /// Hangs up once its thread has ended.
    ended: mpsc::Receiver<()>,
    next_move: u64,
    next_setup: u64,
}

impl Controller {
    /// Starts looking for a controller on the serial port at `path`, and
    /// keeps looking while it is not there.
    pub fn open(path: &str) -> Controller {
        let owned = path.to_owned();
        Controller::begin(path, false, REPLY, move || {
            Serial::open(&owned).map(|serial| Box::new(serial) as Box<dyn Transport>)
        })
    }

    /// Asks whether a controller is on the serial port at `path`, as when
    /// looking through the ports (MC9): when none answers, it is let go,
    /// [`Link::Absent`], and only a controller found is looked for again
    /// once lost.
    pub fn probe(path: &str) -> Controller {
        let owned = path.to_owned();
        Controller::begin(path, true, REPLY, move || {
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
        Controller::begin(port, false, REPLY, connect)
    }

    /// `reply` is how long a reply may take, [`REPLY`] but in tests.
    fn begin(
        port: &str,
        probing: bool,
        reply: Duration,
        connect: impl FnMut() -> Result<Box<dyn Transport>, String> + Send + 'static,
    ) -> Controller {
        let (orders, received) = mpsc::channel();
        let shared = Arc::new(Mutex::new(Shared::default()));
        let theirs = Arc::clone(&shared);
        let (running, ended) = mpsc::channel();
        let spawned = thread::Builder::new()
            .name("moco controller".into())
            .spawn(move || {
                run(connect, &received, &theirs, probing, reply);
                drop(running);
            });
        if let Err(e) = spawned {
            let mut shared = lock(&shared);
            shared.snapshot.link = Link::Failed(e.to_string());
        }
        Controller {
            port: port.to_owned(),
            orders,
            shared,
            ended,
            next_move: 0,
            next_setup: 0,
        }
    }

    /// Lets go of the controller, which stops it if it is moving (MC9).
    /// What is returned hangs up once that was sent, for a program about to
    /// end to wait for, as its threads end with it.
    pub(crate) fn close(self) -> mpsc::Receiver<()> {
        self.ended
    }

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
        if shared.emergency {
            shared.set_move(id, MoveState::Failed(t!("moco-error-emergency")));
        } else if shared.snapshot.link == Link::Connected {
            shared.set_move(id, MoveState::Waiting);
            drop(shared);
            let _ = self.orders.send(Order::Move { id, targets });
        } else {
            shared.set_move(id, MoveState::Failed(t!("moco-error-not-connected")));
        }
        id
    }

    /// Its name, once found, if it has one (MC9).
    pub fn name(&self) -> Option<String> {
        let shared = lock(&self.shared);
        (shared.snapshot.link == Link::Connected)
            .then(|| shared.snapshot.controller.name.clone())
            .flatten()
    }

    /// Sends `requests`, such as `config 2 speed=6000` and `save`, in turn
    /// once the rig is at rest, stopping at one refused, then reads the
    /// settings again (MC11). Returns the change's id, to follow it with
    /// [`Controller::setup_state`].
    pub fn setup(&mut self, requests: Vec<String>) -> u64 {
        self.next_setup += 1;
        let id = self.next_setup;
        let mut shared = lock(&self.shared);
        if shared.snapshot.link == Link::Connected {
            shared.setups.insert(id, SetupState::Running);
            drop(shared);
            let _ = self.orders.send(Order::Setup { id, requests });
        } else {
            shared
                .setups
                .insert(id, SetupState::Failed(t!("moco-error-not-connected")));
        }
        id
    }

    /// How the change to its settings with `id` is going.
    pub fn setup_state(&self, id: u64) -> Option<SetupState> {
        lock(&self.shared).setups.get(&id).cloned()
    }

    /// How the move with `id` is going, while it is followed.
    pub fn move_state(&self, id: u64) -> Option<MoveState> {
        lock(&self.shared).moves.get(&id).cloned()
    }

    /// Runs axes at speeds in steps a second for as long as this is called
    /// again within a few tenths of a second, as while a button is held,
    /// then slows them to a stop, as no speeds do at once (MF8). A jog that
    /// ends otherwise, as when the rig is stopped, starts again only once
    /// it was let go of.
    pub fn jog(&self, speeds: BTreeMap<u8, i64>) {
        if self.connected() && !self.emergency() {
            let _ = self.orders.send(Order::Jog(speeds, Instant::now()));
        }
    }

    /// Slows everything to a stop (MF9).
    pub fn stop(&self) {
        let _ = self.orders.send(Order::Stop);
    }

    /// Stops everything at once (MF9) and refuses every move and jog until
    /// [`Controller::release`] (MC16). A controller lost, or still being
    /// found, is halted as soon as it answers.
    pub fn emergency_stop(&self) {
        lock(&self.shared).emergency = true;
        let _ = self.orders.send(Order::Halt);
    }

    /// What stops it from another thread.
    pub(crate) fn stopper(&self) -> Stopper {
        Stopper(Arc::downgrade(&self.shared))
    }

    /// Lets the rig be moved again after an emergency stop. Nothing moves
    /// until it is asked to.
    pub fn release(&self) {
        let mut shared = lock(&self.shared);
        shared.emergency = false;
        shared.halt = false;
    }

    /// Whether an emergency stop holds the rig still.
    pub fn emergency(&self) -> bool {
        lock(&self.shared).emergency
    }

    /// Remember the current positions without changing the coordinate system.
    pub fn set_home(&self, axes: impl Iterator<Item = u8>) {
        let snapshot = &mut lock(&self.shared).snapshot;
        if snapshot.motion != Motion::Idle {
            return;
        }
        if snapshot.persistent_points {
            let _ = self
                .orders
                .send(Order::Home(axes.map(|a| (a, 1)).collect()));
        } else {
            for axis in axes {
                if let Some(&at) = snapshot.positions.get(&axis) {
                    snapshot.home.insert(axis, at);
                }
            }
        }
    }

    /// Sets the Home of axes to positions, in steps, without moving them.
    /// Nothing happens where the snapshot's `home_typed` is false.
    pub fn set_home_at(&self, positions: BTreeMap<u8, i64>) {
        let snapshot = &mut lock(&self.shared).snapshot;
        if snapshot.motion != Motion::Idle || !snapshot.home_typed {
            return;
        }
        if snapshot.persistent_points {
            let _ = self.orders.send(Order::HomeAt(positions));
        } else {
            snapshot.home.extend(positions);
        }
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

/// Why a controller was not found.
enum Unfound {
    /// Nothing there answers as one.
    NotController,
    /// One is there but cannot be driven, or the port failed.
    Failed(String),
}

impl From<String> for Unfound {
    fn from(why: String) -> Unfound {
        Unfound::Failed(why)
    }
}

fn run(
    mut connect: impl FnMut() -> Result<Box<dyn Transport>, String>,
    orders: &mpsc::Receiver<Order>,
    shared: &Mutex<Shared>,
    probing: bool,
    reply: Duration,
) {
    // The reason last told, so a failure is said once until it changes.
    let mut told: Option<String> = None;
    // Whether a controller was found on the port, so it is looked for
    // again once lost though the port was only being looked through.
    let mut found = false;
    let opening = Instant::now();
    let absent = || {
        let mut shared = lock(shared);
        shared.fail_moves(&t!("moco-error-not-connected"));
        shared.snapshot = Snapshot {
            link: Link::Absent,
            ..Snapshot::default()
        };
    };
    loop {
        let ended = match connect() {
            Ok(transport) => {
                lock(shared).snapshot.link = Link::Finding;
                let mut session = Session::new(transport, shared, reply);
                match session.find() {
                    Ok(()) => {
                        told = None;
                        found = true;
                        session.run(orders)
                    }
                    Err(Unfound::NotController) if probing && !found => return absent(),
                    Err(Unfound::NotController) => Ended::Lost(t!("moco-error-not-found")),
                    Err(Unfound::Failed(why)) => Ended::Lost(why),
                }
            }
            // A port that cannot be opened, as one another program has, is
            // let go when only looked through, once it has stayed so a
            // while: a controller let go of just before may still hold it.
            Err(_) if probing && !found => {
                if opening.elapsed() >= PROBE_OPEN {
                    return absent();
                }
                if !wait(Duration::from_millis(100), orders, shared) {
                    return;
                }
                continue;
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
            Ok(Order::Setup { id, .. }) => {
                lock(shared)
                    .setups
                    .insert(id, SetupState::Failed(t!("moco-error-not-connected")));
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
    Home,
    /// Home set to a position (MF19).
    HomeAt,
    /// One of a change's requests, by the change's id.
    Setup(u64),
    /// Reading the controller's settings, or an axis's, again.
    Read(Option<u8>),
}

/// A step of a change to the settings (MC11).
#[derive(Debug, Clone, PartialEq)]
enum Step {
    Send(String),
    Read(Option<u8>),
}

struct Session<'a> {
    port: Box<dyn Transport>,
    shared: &'a Mutex<Shared>,
    /// How long a reply may take.
    reply: Duration,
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
    /// The move that was waiting for its reply when the rig was stopped,
    /// so it is not sent again if the reply says the rig was busy.
    canceled: Option<u64>,
    /// The jog the program asks for, and when it last asked.
    jog: BTreeMap<u8, i64>,
    jog_asked: Instant,
    /// Whether the jog asked for ended before it was let go of, so it is
    /// not started again by itself.
    jog_over: bool,
    /// The jog last sent, and when.
    jogging: BTreeMap<u8, i64>,
    jog_sent: Instant,
    /// How long a jog runs unless renewed (MF8).
    jog_time: Duration,
    /// Positions to set once the rig is at rest (MF5).
    points: VecDeque<(Asked, BTreeMap<u8, i64>)>,
    /// Changes to the settings waiting, the first under way, each with its
    /// steps left and why it failed, if it did (MC11).
    setups: VecDeque<(u64, VecDeque<Step>, Option<String>)>,
    /// How many axes it has.
    axes: u8,
    last_poll: Instant,
    /// When the rig was last halted.
    halted: Instant,
}

impl<'a> Session<'a> {
    fn new(port: Box<dyn Transport>, shared: &'a Mutex<Shared>, reply: Duration) -> Session<'a> {
        let now = Instant::now();
        Session {
            port,
            shared,
            reply,
            next_id: 0,
            pending: None,
            sent: BTreeMap::new(),
            wanted: None,
            stopping: false,
            canceled: None,
            jog: BTreeMap::new(),
            jog_asked: now,
            jog_over: false,
            jogging: BTreeMap::new(),
            jog_sent: now,
            jog_time: Duration::from_secs(1),
            points: VecDeque::new(),
            setups: VecDeque::new(),
            axes: 0,
            last_poll: now,
            halted: now,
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

    /// Sends `request`, a whole request without its id, under a new id.
    fn send_line(&mut self, request: &str) -> Result<u32, String> {
        self.next_id = self.next_id.wrapping_add(1) % 2_000_000_000;
        let id = self.next_id;
        self.port
            .write_line(&format!("#{id} {request}"))
            .map_err(|e| Session::lost(&e))?;
        Ok(id)
    }

    /// Asks `command` and waits for its reply, as while finding the
    /// controller, setting aside events meanwhile.
    fn ask(&mut self, command: &str) -> Result<Vec<String>, String> {
        let id = self.send(command, &BTreeMap::new())?;
        let until = Instant::now() + self.reply;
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
    fn find(&mut self) -> Result<(), Unfound> {
        let started = Instant::now();
        let mut asked: Option<(u32, Instant)> = None;
        let (info, persistent_points, sethome) = loop {
            if started.elapsed() > FIND {
                return Err(Unfound::NotController);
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
                        Some(info) => {
                            let has = |key| protocol::field(&words, key) == Some("1");
                            break (info, has("points"), has("sethome"));
                        }
                        None => return Err(Unfound::NotController),
                    },
                    Err(_) => return Err(Unfound::NotController),
                },
                _ => {}
            }
        };
        if info.proto > PROTOCOL {
            return Err(Unfound::Failed(t!("moco-error-newer", proto = info.proto)));
        }
        self.axes = info.axes;
        // It may still run a move from before it was lost (MC16).
        if self.emergency() {
            self.halt()?;
        }
        let controller = self.ask("config")?;
        self.read_jog_time(&controller);
        let mut axes = BTreeMap::new();
        for axis in 1..=info.axes {
            let words = self.ask(&format!("config {axis}"))?;
            if let Some(config) = AxisConfig::parse(&words) {
                axes.insert(axis, config);
            }
        }
        let home = if persistent_points {
            protocol::by_axis(&self.ask("home")?)
        } else {
            BTreeMap::new()
        };
        let status = self.ask("status")?;
        let mut shared = lock(self.shared);
        shared.snapshot = Snapshot {
            link: Link::Connected,
            info: Some(info),
            controller: ControllerConfig::parse(&controller),
            axes,
            positions: protocol::by_axis(&status),
            home,
            persistent_points,
            // Without room on the board, Home is kept here instead.
            home_typed: sethome || !persistent_points,
            motion: protocol::field(&status, "state")
                .and_then(Motion::parse)
                .unwrap_or_default(),
        };
        Ok(())
    }

    /// Takes how long a jog runs unless renewed from the controller's
    /// settings (MF11).
    fn read_jog_time(&mut self, words: &[String]) {
        if let Some(jog) = protocol::field(words, "jog").and_then(|j| j.parse().ok()) {
            self.jog_time = Duration::from_millis(jog);
        }
    }

    fn motion(&self) -> Motion {
        lock(self.shared).snapshot.motion
    }

    fn emergency(&self) -> bool {
        lock(self.shared).emergency
    }

    fn halt(&mut self) -> Result<(), String> {
        self.halted = Instant::now();
        self.send("halt", &BTreeMap::new()).map(drop)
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
                .is_some_and(|(_, _, sent)| sent.elapsed() > self.reply)
            {
                // It may still hear, and be moving.
                self.stop_moving();
                return Ended::Lost(t!("moco-error-no-reply"));
            }
        }
    }

    /// Asks a rig that is or may be moving to stop before it is let go. One
    /// left moving would run on with no one watching, also one that has not
    /// yet said it moves.
    fn stop_moving(&mut self) {
        if self.motion() != Motion::Idle || !self.sent.is_empty() || !self.jogging.is_empty() {
            let _ = self.send("stop", &BTreeMap::new());
        }
    }

    /// Takes what the program asked for. Returns false once it has let go.
    fn take_orders(&mut self, orders: &mpsc::Receiver<Order>) -> Result<bool, String> {
        if std::mem::take(&mut lock(self.shared).halt) {
            self.stop_now(true)?;
        }
        loop {
            match orders.try_recv() {
                Ok(Order::Move { id, targets }) => {
                    self.drop_wanted();
                    self.jog.clear();
                    self.wanted = Some((id, targets));
                }
                Ok(Order::Jog(speeds, asked)) => {
                    // Let go of, or held anew after a while.
                    if speeds.is_empty() || asked - self.jog_asked >= JOG_HELD {
                        self.jog_over = false;
                    }
                    self.jog = speeds;
                    self.jog_asked = asked;
                }
                // Stopping and halting go at once, whatever waits (MF9).
                Ok(Order::Stop) => self.stop_now(false)?,
                Ok(Order::Halt) => self.stop_now(true)?,
                Ok(Order::Position(positions)) => {
                    self.points.push_back((Asked::Position, positions));
                }
                Ok(Order::Home(axes)) => self.points.push_back((Asked::Home, axes)),
                Ok(Order::HomeAt(positions)) => {
                    self.points.push_back((Asked::HomeAt, positions));
                }
                Ok(Order::Setup { id, requests }) => {
                    let mut steps: VecDeque<Step> = requests.into_iter().map(Step::Send).collect();
                    steps.push_back(Step::Read(None));
                    steps.extend((1..=self.axes).map(|axis| Step::Read(Some(axis))));
                    self.setups.push_back((id, steps, None));
                }
                Err(mpsc::TryRecvError::Empty) => return Ok(true),
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.stop_moving();
                    return Ok(false);
                }
            }
        }
    }

    /// Stops the rig, at once when `halt`, and gives up whatever was to move
    /// it.
    fn stop_now(&mut self, halt: bool) -> Result<(), String> {
        // Sent before anything else is seen to.
        if halt {
            self.halt()?;
        } else {
            self.send("stop", &BTreeMap::new())?;
        }
        self.drop_wanted();
        if let Some((_, Asked::Move(id), _)) = self.pending {
            self.canceled = Some(id);
        }
        self.stopping = false;
        self.jog.clear();
        self.jog_over = true;
        Ok(())
    }

    /// Gives up the move waiting for the rig to be at rest, if there is
    /// one.
    fn drop_wanted(&mut self) {
        if let Some((id, _)) = self.wanted.take() {
            lock(self.shared).set_move(id, MoveState::Failed(t!("moco-error-stopped")));
        }
    }

    /// Sends the next request, if one is due: the move waiting, the jog,
    /// positions to set, or reading where the axes are.
    fn next_request(&mut self) -> Result<(), String> {
        let motion = self.motion();
        let none = BTreeMap::new();
        // A halt garbled on its way is sent again until the rig is at rest
        // (MC16).
        if motion != Motion::Idle && self.halted.elapsed() >= POLL_MOVING && self.emergency() {
            self.halt()?;
        }
        if motion == Motion::Idle
            && let Some((asked, values)) = self.points.pop_front()
        {
            let command = match asked {
                Asked::Home => "home",
                Asked::HomeAt => "sethome",
                _ => "pos",
            };
            let id = self.send(command, &values)?;
            self.pending = Some((id, asked, Instant::now()));
            return Ok(());
        }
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
        if self.wanted.is_none()
            && matches!(motion, Motion::Idle | Motion::Jogging)
            && self.next_jog()?
        {
            return Ok(());
        }
        // Settings change only at rest (MF11), and no jog is held then.
        if motion == Motion::Idle
            && self.wanted.is_none()
            && self.jogging.is_empty()
            && let Some((id, steps, _)) = self.setups.front_mut()
        {
            let id = *id;
            match steps.pop_front() {
                Some(Step::Send(request)) => {
                    let sent = self.send_line(&request)?;
                    self.pending = Some((sent, Asked::Setup(id), Instant::now()));
                }
                Some(Step::Read(axis)) => {
                    let request = match axis {
                        Some(axis) => format!("config {axis}"),
                        None => "config".to_owned(),
                    };
                    let sent = self.send_line(&request)?;
                    self.pending = Some((sent, Asked::Read(axis), Instant::now()));
                }
                None => {
                    if let Some((id, _, failed)) = self.setups.pop_front() {
                        let state = failed.map_or(SetupState::Done, SetupState::Failed);
                        lock(self.shared).setups.insert(id, state);
                    }
                }
            }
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

    /// Sends the jog asked for when it changed, is due to be renewed, or is
    /// no longer asked for, which brings it to a stop (MF8). Returns
    /// whether it sent one.
    fn next_jog(&mut self) -> Result<bool, String> {
        let held = !self.jog_over && self.jog_asked.elapsed() < JOG_HELD;
        let jog = if held {
            self.jog.clone()
        } else {
            BTreeMap::new()
        };
        let renew = !jog.is_empty() && self.jog_sent.elapsed() >= self.jog_time / 3;
        if jog == self.jogging && !renew {
            return Ok(false);
        }
        // An axis no longer jogged is given 0.
        let mut values: BTreeMap<u8, i64> = self.jogging.keys().map(|axis| (*axis, 0)).collect();
        values.extend(&jog);
        self.jogging = jog;
        self.jog_sent = Instant::now();
        let id = self.send("jog", &values)?;
        self.pending = Some((id, Asked::Jog, Instant::now()));
        Ok(true)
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
                // Re-read settings and restored points after a restart.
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
                    // The rig was stopped meanwhile, and stays so.
                    if refusal.code == "busy" && self.canceled == Some(id) {
                        shared.set_move(id, MoveState::Failed(t!("moco-error-stopped")));
                        return;
                    }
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
            (Asked::Jog, Err(refusal)) => {
                self.jogging.clear();
                if refusal.code == "busy" {
                    // Sent again once the rig is free, if still held.
                    shared.snapshot.motion = Motion::Stopping;
                } else {
                    self.jog_over = true;
                    shared.errors.push(refused(&refusal));
                }
            }
            (Asked::Home | Asked::HomeAt, Ok(words)) => {
                shared.snapshot.home = protocol::by_axis(&words);
            }
            (Asked::Position, Ok(words)) => {
                let snapshot = &mut shared.snapshot;
                let positions = protocol::by_axis(&words);
                // Only shift home after the board accepts the new origin.
                snapshot.home.retain(|axis, home| {
                    let Some((&old, &new)) = snapshot.positions.get(axis).zip(positions.get(axis))
                    else {
                        return false;
                    };
                    let Ok(target) =
                        i64::try_from(i128::from(*home) + i128::from(new) - i128::from(old))
                    else {
                        return false;
                    };
                    *home = target;
                    true
                });
                snapshot.positions = positions;
            }
            (Asked::Position | Asked::Home | Asked::HomeAt, Err(refusal)) => {
                shared.errors.push(refused(&refusal));
            }
            (Asked::Status, Err(_)) => {}
            (Asked::Setup(id), Err(refusal)) => {
                // The rest of its requests are not sent; its settings are
                // still read again.
                if let Some((_, steps, failed)) =
                    self.setups.iter_mut().find(|(setup, ..)| *setup == id)
                {
                    steps.retain(|step| matches!(step, Step::Read(_)));
                    *failed = Some(refused(&refusal));
                }
            }
            (Asked::Setup(_), Ok(_)) => {}
            (Asked::Read(None), Ok(words)) => {
                shared.snapshot.controller = ControllerConfig::parse(&words);
                drop(shared);
                self.read_jog_time(&words);
            }
            (Asked::Read(Some(axis)), Ok(words)) => {
                if let Some(config) = AxisConfig::parse(&words) {
                    shared.snapshot.axes.insert(axis, config);
                }
            }
            (Asked::Read(_), Err(_)) => {}
        }
    }

    /// A motion ended (MF5).
    fn ended(&mut self, id: Option<u32>, words: &[String]) {
        let mut shared = lock(self.shared);
        shared.snapshot.motion = Motion::Idle;
        shared.snapshot.positions.extend(protocol::by_axis(words));
        // One sent since the motion that ended starts anew.
        let anew = matches!(self.pending, Some((sent, Asked::Jog, _)) if id != Some(sent));
        if !anew && !self.jogging.is_empty() {
            self.jogging.clear();
            self.jog_over = true;
        }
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
