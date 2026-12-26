//! The log and crash reports, written to the log directory (B4, B20) for
//! the user to attach to bug reports (F14, F15). Nothing is sent anywhere
//! (R12).
//!
//! Each run of the program writes `brick.log`, the logs of the runs before
//! it kept as `brick.1.log` to `brick.4.log`. A panic, on any thread, writes
//! a crash report beside them. When the program closes on a panic, the next
//! run says so and names the report.
//!
//! Also Brick's own folders for its settings and logs, and dates in UTC.

pub mod folders;
pub mod utc;

use std::cell::Cell;
use std::fmt::Write as _;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write as _};
use std::panic::{self, PanicHookInfo};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const LOG: &str = "brick.log";
/// How many runs' logs are kept, this one's among them.
const KEPT_LOGS: usize = 5;
/// How many crash reports are kept, the newest.
const KEPT_CRASHES: usize = 10;
/// Written when the program starts and removed when it closes, so the next
/// run knows whether it closed.
const RUNNING: &str = "running";
const CRASH_PREFIX: &str = "crash-";
const CRASH_SUFFIX: &str = ".txt";

/// The log directory, once logging has started.
static DIR: OnceLock<PathBuf> = OnceLock::new();
/// This run's log file.
static FILE: Mutex<Option<File>> = Mutex::new(None);
/// The program's version, as crash reports give it.
static VERSION: OnceLock<String> = OnceLock::new();
/// The operating system, found in the background as the program starts.
static SYSTEM: OnceLock<String> = OnceLock::new();
/// The crash report of the run before, when it closed on a panic.
static LAST_CRASH: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Starts this run's log and has panics write crash reports. The log
/// directory is not shown to the user until it has something in it, so a
/// log that cannot be written goes unmentioned.
///
/// `version` is the program's, and `system` finds the operating system's name
/// and version, on a thread of its own.
pub fn start(version: String, system: impl FnOnce() -> String + Send + 'static) {
    install_panic_hook();
    let Some(dir) = folders::log_dir() else {
        return;
    };
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    *lock(&LAST_CRASH) = crash_of_last_run(&dir);
    let _ = fs::write(dir.join(RUNNING), "");
    rotate(&dir);
    prune_crashes(&dir);
    *lock(&FILE) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join(LOG))
        .ok();
    info(&format!("Brick {version} started"));
    let _ = VERSION.set(version);
    let _ = DIR.set(dir);
    // Asking the system for its version takes too long to wait for (R14).
    thread::spawn(move || {
        let system = format!("{} ({})", system(), std::env::consts::ARCH);
        info(&format!("Running on {system}"));
        let _ = SYSTEM.set(system);
    });
}

/// Notes that the program closed rather than crashed.
pub fn closed() {
    info("Brick closed");
    if let Some(dir) = DIR.get() {
        let _ = fs::remove_file(dir.join(RUNNING));
    }
}

/// The crash report of the run before, once, when it closed on a panic.
pub fn take_last_crash() -> Option<PathBuf> {
    lock(&LAST_CRASH).take()
}

/// Logs something that happened.
pub fn info(message: &str) {
    write("INFO", message);
}

/// Logs an error the user was shown (U5).
pub fn error(message: &str) {
    write("ERROR", message);
}

fn write(level: &str, message: &str) {
    write_to(&mut lock(&FILE), level, message);
}

fn write_to(file: &mut Option<File>, level: &str, message: &str) {
    if let Some(file) = file {
        let _ = writeln!(file, "{} {level:<5} {message}", utc::utc(now()));
    }
}

/// Locks `mutex`, also one a thread panicked while it held.
fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// Moves the earlier runs' logs along, `brick.log` to `brick.1.log` and so
/// on, dropping the oldest.
fn rotate(dir: &Path) {
    let name = |run: usize| match run {
        0 => LOG.to_owned(),
        run => format!("brick.{run}.log"),
    };
    for run in (1..KEPT_LOGS).rev() {
        let _ = fs::rename(dir.join(name(run - 1)), dir.join(name(run)));
    }
}

/// The crash reports in `dir`, oldest first, as their names hold the time.
fn crash_reports(dir: &Path) -> Vec<PathBuf> {
    let mut reports: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(CRASH_PREFIX) && n.ends_with(CRASH_SUFFIX))
        })
        .collect();
    reports.sort();
    reports
}

fn prune_crashes(dir: &Path) {
    let reports = crash_reports(dir);
    let extra = reports.len().saturating_sub(KEPT_CRASHES);
    for report in &reports[..extra] {
        let _ = fs::remove_file(report);
    }
}

/// The newest crash report written since the run before started, when that
/// run did not close.
fn crash_of_last_run(dir: &Path) -> Option<PathBuf> {
    let modified = |path: &Path| fs::metadata(path).and_then(|m| m.modified()).ok();
    let started = modified(&dir.join(RUNNING))?;
    crash_reports(dir)
        .into_iter()
        .rev()
        .find(|report| modified(report).is_some_and(|written| written >= started))
}

fn install_panic_hook() {
    let default = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        report_panic(info);
        // Still printed where a development build shows it.
        default(info);
    }));
}

/// Writes a crash report for a panic and notes it in the log.
fn report_panic(info: &PanicHookInfo<'_>) {
    if let (Some(dir), Some(version)) = (DIR.get(), VERSION.get()) {
        report_panic_to(dir, version, &FILE, info);
    }
}

fn report_panic_to(dir: &Path, version: &str, log: &Mutex<Option<File>>, info: &PanicHookInfo<'_>) {
    let thread = thread::current();
    let thread = thread.name().unwrap_or("unnamed");
    let message = info.payload_as_str().unwrap_or("(no message)");
    let location = info
        .location()
        .map_or_else(|| "unknown".to_owned(), ToString::to_string);
    // A panic soon after another on the same thread, such as the one when
    // the first leaves the window's event loop on macOS, which cannot
    // unwind, comes of the first, whose report says more.
    thread_local! {
        static LAST_REPORT: Cell<Option<Instant>> = const { Cell::new(None) };
    }
    let follows = LAST_REPORT
        .replace(Some(Instant::now()))
        .is_some_and(|last| last.elapsed() < Duration::from_secs(1));
    let written = if follows {
        None
    } else {
        let seconds = now();
        let report = crash_report(
            version,
            seconds,
            thread,
            message,
            &location,
            &std::backtrace::Backtrace::force_capture().to_string(),
        );
        Some(write_crash_report(dir, seconds, &report))
    };
    // The panic may have come while the log was being written to.
    if let Ok(mut file) = log.try_lock() {
        let saved = match &written {
            Some(Ok(path)) => format!("; crash report {}", path.display()),
            Some(Err(e)) => format!("; crash report not written: {e}"),
            None => " after another".to_owned(),
        };
        write_to(
            &mut file,
            "PANIC",
            &format!("thread '{thread}' panicked at {location}: {message}{saved}"),
        );
    }
}

fn crash_report(
    version: &str,
    seconds: u64,
    thread: &str,
    message: &str,
    location: &str,
    backtrace: &str,
) -> String {
    let mut report = String::new();
    let _ = writeln!(report, "Brick {version}");
    let _ = writeln!(report, "Time: {}", utc::utc(seconds));
    let system = SYSTEM.get().map_or_else(
        || format!("{} ({})", std::env::consts::OS, std::env::consts::ARCH),
        Clone::clone,
    );
    let _ = writeln!(report, "System: {system}");
    let _ = writeln!(report, "Thread: {thread}");
    let _ = writeln!(report, "Location: {location}");
    let _ = writeln!(report, "Message: {message}");
    let _ = writeln!(report, "\nBacktrace:\n{backtrace}");
    report
}

/// Writes `report` to a new file named for when it was written.
fn write_crash_report(dir: &Path, seconds: u64, report: &str) -> io::Result<PathBuf> {
    let (year, month, day, hour, minute, second) = utc::civil(seconds);
    let stem =
        format!("{CRASH_PREFIX}{year:04}-{month:02}-{day:02}-{hour:02}{minute:02}{second:02}");
    for attempt in 1.. {
        let path = match attempt {
            1 => dir.join(format!("{stem}{CRASH_SUFFIX}")),
            n => dir.join(format!("{stem}-{n}{CRASH_SUFFIX}")),
        };
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => return file.write_all(report.as_bytes()).map(|()| path),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && attempt < 100 => {}
            Err(e) => return Err(e),
        }
    }
    unreachable!("the loop returns")
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    #[test]
    fn formats_times_in_utc() {
        assert_eq!(utc::utc(0), "1970-01-01 00:00:00 UTC");
        assert_eq!(utc::utc(951_782_400), "2000-02-29 00:00:00 UTC");
        assert_eq!(utc::utc(1_796_819_045), "2026-12-09 12:24:05 UTC");
    }

    #[test]
    fn rotation_keeps_the_last_runs_logs() {
        let dir = tempfile::tempdir().unwrap();
        for run in 0..7 {
            rotate(dir.path());
            fs::write(dir.path().join(LOG), run.to_string()).unwrap();
        }
        let read = |name: &str| fs::read_to_string(dir.path().join(name)).unwrap();
        assert_eq!(read("brick.log"), "6");
        assert_eq!(read("brick.1.log"), "5");
        assert_eq!(read("brick.4.log"), "2");
        assert!(!dir.path().join("brick.5.log").exists());
    }

    /// B20: a panic on any thread leaves a report with what a person needs
    /// to find it, and one that comes of another says no more than that.
    #[test]
    fn a_panic_writes_a_report_and_notes_it_in_the_log() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join(LOG);
        let file = Arc::new(Mutex::new(Some(File::create(&log).unwrap())));
        let to = dir.path().to_owned();
        // Other tests may panic meanwhile, where they share a process.
        let before: Arc<dyn Fn(&PanicHookInfo<'_>) + Send + Sync> = Arc::from(panic::take_hook());
        let others = Arc::clone(&before);
        panic::set_hook(Box::new(move |info| {
            if thread::current().name() == Some("camera") {
                report_panic_to(&to, "1.2.3", &file, info);
            } else {
                others(info);
            }
        }));
        let fail = |times: usize| {
            let camera = thread::Builder::new().name("camera".into());
            let run = move || {
                for time in 0..times {
                    let _ = panic::catch_unwind(|| panic!("the lens fell off ({time})"));
                }
            };
            camera.spawn(run).unwrap().join().unwrap();
        };
        fail(2);
        let reports = crash_reports(dir.path());
        assert_eq!(reports.len(), 1, "{reports:?}");
        let report = fs::read_to_string(&reports[0]).unwrap();
        for part in [
            "Thread: camera",
            "Message: the lens fell off (0)",
            "lib.rs",
            "Backtrace:",
        ] {
            assert!(report.contains(part), "no {part:?} in {report}");
        }
        let lines = fs::read_to_string(&log).unwrap();
        let lines: Vec<&str> = lines.lines().collect();
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(lines[0].contains("PANIC"));
        assert!(lines[0].contains(&reports[0].display().to_string()));
        assert!(lines[1].ends_with("the lens fell off (1) after another"));
        // One on another thread has a report of its own.
        fail(1);
        assert_eq!(crash_reports(dir.path()).len(), 2);
        panic::set_hook(Box::new(move |info| before(info)));
    }

    #[test]
    fn crash_reports_get_their_own_files() {
        let dir = tempfile::tempdir().unwrap();
        let first = write_crash_report(dir.path(), 0, "one").unwrap();
        let second = write_crash_report(dir.path(), 0, "two").unwrap();
        assert_eq!(first.file_name().unwrap(), "crash-1970-01-01-000000.txt");
        assert_eq!(second.file_name().unwrap(), "crash-1970-01-01-000000-2.txt");
        assert_eq!(fs::read_to_string(first).unwrap(), "one");
        assert_eq!(fs::read_to_string(second).unwrap(), "two");
    }

    #[test]
    fn only_the_newest_crash_reports_are_kept() {
        let dir = tempfile::tempdir().unwrap();
        for second in 0..(KEPT_CRASHES as u64 + 3) {
            write_crash_report(dir.path(), second, "").unwrap();
        }
        fs::write(dir.path().join(LOG), "").unwrap();
        prune_crashes(dir.path());
        let reports = crash_reports(dir.path());
        assert_eq!(reports.len(), KEPT_CRASHES);
        assert!(reports[0].ends_with("crash-1970-01-01-000003.txt"));
        assert!(dir.path().join(LOG).exists());
    }

    #[test]
    fn a_crash_is_reported_only_when_the_last_run_did_not_close() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(crash_of_last_run(dir.path()), None);
        fs::write(dir.path().join(RUNNING), "").unwrap();
        assert_eq!(crash_of_last_run(dir.path()), None);
        let report = write_crash_report(dir.path(), now(), "").unwrap();
        assert_eq!(crash_of_last_run(dir.path()), Some(report));
        fs::remove_file(dir.path().join(RUNNING)).unwrap();
        assert_eq!(crash_of_last_run(dir.path()), None);
    }

    #[test]
    fn crash_report_names_where_and_why() {
        let report = crash_report(
            "1.2.3",
            0,
            "main",
            "index out of bounds",
            "src/x.rs:1:2",
            "0: main",
        );
        assert!(report.starts_with("Brick 1.2.3\n"));
        assert!(report.contains("Time: 1970-01-01 00:00:00 UTC\n"));
        assert!(report.contains("Thread: main\n"));
        assert!(report.contains("Location: src/x.rs:1:2\n"));
        assert!(report.contains("Message: index out of bounds\n"));
        assert!(report.ends_with("Backtrace:\n0: main\n"));
    }
}
