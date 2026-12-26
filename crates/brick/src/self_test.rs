//! `brick --self-test REPORT` (B30): checks, without opening a window, that
//! an installed copy of the program can do what it needs to start: that the
//! system loaded every library it links, that the EDSDK it was built with
//! loads and starts (R10), that its sound effects decode (C17), and that it
//! can create a project and open it again (P1). Finding cameras is not
//! checked: on macOS the SDK finds them through the main thread's run loop,
//! which only the program's window runs. Each check is written to
//! REPORT, a line each, and the program exits with 0 when all passed. CI
//! runs it on every package it builds, as installed (B5, B6, B7).

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use brick_audio as audio;
use brick_media::sound_effects::Effect;
use brick_project::{FrameRate, Project};

/// The argument that asks for the self-test.
pub const ARG: &str = "--self-test";

/// How long the checks may take before they are taken to hang.
const PATIENCE: Duration = Duration::from_secs(120);

/// Runs the self-test and exits when the program was started with [`ARG`],
/// or returns.
pub fn run_if_asked() {
    let mut args = std::env::args_os().skip(1);
    if args.next().is_none_or(|arg| arg != ARG) {
        return;
    }
    let Some(report) = args.next().map(PathBuf::from) else {
        eprintln!("usage: brick {ARG} REPORT");
        std::process::exit(2);
    };
    let (lines, passed) = run();
    let mut text = lines.join("\n");
    text.push('\n');
    if let Err(e) = std::fs::write(&report, text) {
        eprintln!("cannot write {}: {e}", report.display());
        std::process::exit(1);
    }
    std::process::exit(i32::from(!passed));
}

/// The report's lines, and whether every check passed. The checks run on a
/// thread of their own, so one that hangs fails the test rather than
/// holding it.
fn run() -> (Vec<String>, bool) {
    let mut lines = vec![format!("brick {}", env!("CARGO_PKG_VERSION"))];
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        for (name, check) in CHECKS {
            let _ = sender.send((name, check()));
        }
    });
    let mut passed = true;
    for (name, _) in CHECKS {
        match receiver.recv_timeout(PATIENCE) {
            Ok((name, Ok(detail))) => lines.push(format!("ok {name}: {detail}")),
            Ok((name, Err(error))) => {
                passed = false;
                lines.push(format!("FAILED {name}: {error}"));
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                passed = false;
                lines.push(format!(
                    "FAILED {name}: took longer than {} seconds",
                    PATIENCE.as_secs()
                ));
                break;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                passed = false;
                lines.push(format!("FAILED {name}: panicked"));
                break;
            }
        }
    }
    (lines, passed)
}

type Check = fn() -> Result<String, String>;

const CHECKS: [(&str, Check); 3] = [
    ("edsdk", edsdk),
    ("sound effects", sound_effects),
    ("project", project),
];

/// Starts the EDSDK, when the program was built with it, and asks it for
/// its list of cameras, which shows it loaded and started.
fn edsdk() -> Result<String, String> {
    if !brick_edsdk::AVAILABLE {
        return Ok("not built in".to_owned());
    }
    brick_edsdk::cameras().map_err(|e| e.to_string())?;
    Ok("started".to_owned())
}

/// Decodes each sound effect the program holds.
fn sound_effects() -> Result<String, String> {
    for effect in Effect::ALL {
        audio::decode_bytes(effect.builtin(), "wav").map_err(|e| format!("{effect:?}: {e}"))?;
    }
    Ok(format!("{} decoded", Effect::ALL.len()))
}

/// Creates a project in a folder of its own, opens it again, and removes the
/// folder. The folder is made here, and fails to be made if anything is
/// there already, so only what the self-test made is ever removed.
fn project() -> Result<String, String> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos());
    let root = std::env::temp_dir().join(format!("brick-self-test-{}-{nanos}", std::process::id()));
    std::fs::create_dir(&root).map_err(|e| format!("cannot make {}: {e}", root.display()))?;
    let result = create_and_open(&root);
    let _ = std::fs::remove_dir_all(&root);
    result
}

fn create_and_open(root: &Path) -> Result<String, String> {
    let created = Project::create(root, "Self test", FrameRate::default())
        .map_err(|e| format!("cannot create one: {e}"))?;
    drop(created);
    Project::open(root).map_err(|e| format!("cannot open one again: {e}"))?;
    Ok("created and opened".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_check_passes_here() {
        let (lines, passed) = run();
        assert!(passed, "{lines:#?}");
        assert_eq!(lines.len(), CHECKS.len() + 1);
    }
}
