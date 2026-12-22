//! The firmware's simulator (MF17) as a controller's port, for tests here
//! and in the program, once `cargo xtask simulator` or `pio run -e native`
//! has built it.

use std::io::{self, BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use crate::{Controller, Transport};

/// The firmware's simulator as a controller's port.
pub struct Simulator {
    child: Child,
    input: ChildStdin,
    lines: mpsc::Receiver<String>,
}

impl Simulator {
    /// The simulator, once it has been built (MF17). Where
    /// `BRICK_MOCO_SIMULATOR` is `required`, as in CI, one not built fails
    /// the test rather than leaving it to pass with nothing checked.
    fn path() -> Option<PathBuf> {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../firmware/brick-moco/.pio/build/native/program");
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
