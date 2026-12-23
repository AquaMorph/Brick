//! The firmware's simulator (MF17) as a controller's port, for tests here
//! and in the program, and for the virtual rig of development builds (MC13),
//! once `cargo xtask simulator` or `pio run -e native`
//! has built it.

use std::io::{self, BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use crate::protocol::{self, Line};
use crate::{Controller, Transport};

/// The virtual rig's name, and the port it is listed on (MC13).
pub const VIRTUAL: &str = "virtual";

/// What the virtual rig is set up with each time it starts, as a board
/// keeps it: its name, and three motors named, with units and soft limits.
/// Its other motors are as a new board has them.
const VIRTUAL_SETUP: [&str; 4] = [
    "config name=virtual",
    "config 1 name=slide scale=80 unit=mm min=-32000 max=32000 speed=6000 accel=12000",
    "config 2 name=pan scale=17.7778 unit=deg min=-3200 max=3200 speed=4000 accel=8000",
    "config 3 name=tilt scale=17.7778 unit=deg min=-1600 max=1600 speed=4000 accel=8000",
];

/// How long the simulator is given to answer a request of its setup.
const REPLY: Duration = Duration::from_secs(3);

/// The firmware's simulator as a controller's port.
pub struct Simulator {
    child: Child,
    input: ChildStdin,
    lines: mpsc::Receiver<String>,
}

impl Simulator {
    /// Where the simulator is built (MF17).
    fn program() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../firmware/brick-moco/.pio/build/native/program")
    }

    /// The simulator, once it has been built (MF17). Where
    /// `BRICK_MOCO_SIMULATOR` is `required`, as in CI, one not built fails
    /// the test rather than leaving it to pass with nothing checked.
    fn path() -> Option<PathBuf> {
        let path = Simulator::program();
        let built = path.is_file();
        let required = std::env::var("BRICK_MOCO_SIMULATOR").is_ok_and(|v| v == "required");
        assert!(
            built || !required,
            "the firmware simulator is not built: run `cargo xtask simulator`"
        );
        built.then_some(path)
    }

    fn start(path: &PathBuf) -> Result<Simulator, String> {
        let mut child = Command::new(path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| e.to_string())?;
        let input = child.stdin.take().ok_or("no stdin")?;
        let output = child.stdout.take().ok_or("no stdout")?;
        let (sender, lines) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(output).lines() {
                let Ok(line) = line else { return };
                if sender.send(line).is_err() {
                    return;
                }
            }
        });
        Ok(Simulator {
            child,
            input,
            lines,
        })
    }

    /// Sends `request` and waits until it is taken, before the simulator is
    /// handed over as a controller's port.
    fn set(&mut self, request: &str) -> Result<(), String> {
        self.write_line(request).map_err(|e| e.to_string())?;
        let until = Instant::now() + REPLY;
        while Instant::now() < until {
            let line = self
                .read_line(Duration::from_millis(50))
                .map_err(|e| e.to_string())?;
            if let Some(Line::Reply { answer, .. }) = line.as_deref().and_then(protocol::parse) {
                return answer
                    .map(drop)
                    .map_err(|refusal| format!("{request}: {}", refusal.message));
            }
        }
        Err(t!("moco-error-no-reply"))
    }
}

impl Drop for Simulator {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Transport for Simulator {
    fn write_line(&mut self, line: &str) -> io::Result<()> {
        writeln!(self.input, "{line}")?;
        self.input.flush()
    }

    fn read_line(&mut self, wait: Duration) -> io::Result<Option<String>> {
        match self.lines.recv_timeout(wait) {
            Ok(line) => Ok(Some(line.trim().to_owned())),
            Err(mpsc::RecvTimeoutError::Timeout) => Ok(None),
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                Err(io::Error::new(io::ErrorKind::BrokenPipe, "simulator ended"))
            }
        }
    }
}

/// Whether the simulator is built, for tests to skip without it, or fail
/// where it is required.
pub fn built() -> bool {
    Simulator::path().is_some()
}

/// A controller on the simulator, or `None` when it is not built, as on a
/// computer without PlatformIO.
pub fn controller() -> Option<Controller> {
    let Some(path) = Simulator::path() else {
        eprintln!("the firmware simulator is not built; skipped");
        return None;
    };
    // Each on a port of its own, as controllers plugged in are.
    static STARTED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let number = STARTED.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    Some(Controller::start(
        &format!("simulator {number}"),
        move || Simulator::start(&path).map(|s| Box::new(s) as Box<dyn Transport>),
    ))
}

/// The virtual rig (MC13): a controller on a simulator of its own, set up
/// with [`VIRTUAL_SETUP`]. While the simulator is not built, it says how to
/// build it, and is found once it is.
pub fn virtual_rig() -> Controller {
    Controller::start(VIRTUAL, || {
        let path = Simulator::program();
        if !path.is_file() {
            return Err(t!("moco-error-no-simulator"));
        }
        let mut simulator = Simulator::start(&path)?;
        for request in VIRTUAL_SETUP {
            simulator.set(request)?;
        }
        Ok(Box::new(simulator) as Box<dyn Transport>)
    })
}
