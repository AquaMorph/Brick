//! Keeps the backup of the open project up to date in the background, in
//! the folder picked in Settings (P22, F43).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use brick_background::yield_to_captures;
use brick_project::{Verified, back_up};
use eframe::egui;

/// How often the project is looked at for changes other than captures, which
/// are backed up as they are saved.
const CHECK_EVERY: Duration = Duration::from_secs(60);

/// How the open project's backup is doing, as Settings shows it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Status {
    /// No folder is picked, or no project is open.
    #[default]
    Off,
    Working,
    /// Everything is backed up, in this folder.
    Done(PathBuf),
    Failed(String),
}

impl Status {
    /// What Settings says under the folder, if anything.
    pub fn text(&self) -> Option<String> {
        match self {
            Status::Off => None,
            Status::Working => Some(t!("backup-working")),
            Status::Done(path) => Some(t!("backup-done", path = path.display().to_string())),
            Status::Failed(error) => Some(t!("backup-failed", error = error.as_str())),
        }
    }
}

/// The thread backing up one project into one folder. Dropping `changed`
/// lets it finish with one last look at the project, while `stop` ends it as
/// soon as that leaves the backup whole.
struct Worker {
    root: PathBuf,
    folder: PathBuf,
    changed: Sender<()>,
    stop: Arc<AtomicBool>,
    status: Receiver<Status>,
}

#[derive(Default)]
pub struct Backup {
    worker: Option<Worker>,
    /// The thread started last. The next waits for it, so two never write
    /// to one backup.
    thread: Option<JoinHandle<()>>,
    status: Status,
    /// The failure shown in the window, taken away once a backup succeeds.
    shown: Option<String>,
}

impl Backup {
    /// Backs up the project at `root` into `folder` from now on, or nothing
    /// without either. Failing is said among `errors` once, until a backup
    /// succeeds again (U5).
    pub fn update(
        &mut self,
        ctx: &egui::Context,
        root: Option<&Path>,
        folder: Option<&Path>,
        errors: &mut Vec<String>,
    ) {
        let wanted = root.zip(folder);
        let current = self
            .worker
            .as_ref()
            .map(|w| (w.root.as_path(), w.folder.as_path()));
        if wanted != current {
            if let Some(old) = self.worker.take() {
                // A project just closed is finished with, but a folder no
                // longer wanted is left at once.
                let same_folder = folder == Some(old.folder.as_path());
                old.stop.store(!same_folder, Ordering::Relaxed);
            }
            self.forget_failure(errors);
            self.status = Status::Off;
            if let Some((root, folder)) = wanted {
                self.status = Status::Working;
                self.start(ctx, root, folder);
            }
        }
        while let Some(status) = self.worker.as_ref().and_then(|w| w.status.try_recv().ok()) {
            match &status {
                Status::Failed(error) if self.shown.is_none() => {
                    let error = t!("error-backup", error = error.as_str());
                    errors.push(error.clone());
                    self.shown = Some(error);
                }
                Status::Done(_) => self.forget_failure(errors),
                _ => {}
            }
            self.status = status;
        }
    }

    fn forget_failure(&mut self, errors: &mut Vec<String>) {
        if let Some(shown) = self.shown.take() {
            errors.retain(|error| *error != shown);
        }
    }

    /// Backs up what was just saved without waiting for the next look.
    pub fn changed(&self) {
        if let Some(worker) = &self.worker {
            let _ = worker.changed.send(());
        }
    }

    pub fn status(&self) -> &Status {
        &self.status
    }

    fn start(&mut self, ctx: &egui::Context, root: &Path, folder: &Path) {
        let (changed, changes) = mpsc::channel();
        let (report, status) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        self.worker = Some(Worker {
            root: root.to_owned(),
            folder: folder.to_owned(),
            changed,
            stop: Arc::clone(&stop),
            status,
        });
        let (root, folder) = (root.to_owned(), folder.to_owned());
        let ctx = ctx.clone();
        let earlier = self.thread.take();
        self.thread = Some(thread::spawn(move || {
            if let Some(earlier) = earlier {
                let _ = earlier.join();
            }
            let tell = |status| {
                let _ = report.send(status);
                ctx.request_repaint();
            };
            run(&root, &folder, &changes, &stop, &tell);
        }));
    }
}

/// Backs up until told to stop, or, once the project is closed, until all
/// of it is backed up.
fn run(
    root: &Path,
    folder: &Path,
    changes: &Receiver<()>,
    stop: &AtomicBool,
    tell: &dyn Fn(Status),
) {
    let mut verified = Verified::default();
    let mut closed = false;
    loop {
        // Copying waits for a capture being processed (R15).
        let mut copying = false;
        let mut go_on = || {
            if !std::mem::replace(&mut copying, true) {
                tell(Status::Working);
            }
            yield_to_captures();
            !stop.load(Ordering::Relaxed)
        };
        match back_up(root, folder, &mut verified, &mut go_on) {
            Ok(Some(path)) => tell(Status::Done(path)),
            Ok(None) => return,
            Err(e) => tell(Status::Failed(e.to_string())),
        }
        if closed || stop.load(Ordering::Relaxed) {
            return;
        }
        match changes.recv_timeout(CHECK_EVERY) {
            Ok(()) | Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => closed = true,
        }
        // Several captures saved meanwhile are backed up together.
        while changes.try_recv().is_ok() {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use brick_project::{FrameRate, Project};
    use std::time::Instant;

    fn until(backup: &mut Backup, wanted: (&Path, &Path), errors: &mut Vec<String>, done: bool) {
        let ctx = egui::Context::default();
        let start = Instant::now();
        loop {
            backup.update(&ctx, Some(wanted.0), Some(wanted.1), errors);
            match backup.status() {
                Status::Done(_) if done => return,
                Status::Failed(_) if !done => return,
                status => assert!(start.elapsed().as_secs() < 20, "{status:?}"),
            }
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn a_missing_drive_is_said_once_until_it_is_back() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Film");
        let folder = dir.path().join("Drive");
        let mut project = Project::create(&root, "Film", FrameRate::default()).unwrap();
        let mut backup = Backup::default();
        let mut errors = vec!["another".to_owned()];
        until(&mut backup, (&root, &folder), &mut errors, false);
        assert_eq!(errors.len(), 2);
        backup.changed();
        thread::sleep(Duration::from_millis(100));
        until(&mut backup, (&root, &folder), &mut errors, false);
        assert_eq!(errors.len(), 2);

        std::fs::create_dir(&folder).unwrap();
        backup.changed();
        until(&mut backup, (&root, &folder), &mut errors, true);
        assert_eq!(errors, ["another"]);

        // What was changed last is backed up once the project is closed.
        project.add_scene("Opening").unwrap();
        drop(project);
        let ctx = egui::Context::default();
        backup.update(&ctx, None, Some(&folder), &mut errors);
        assert_eq!(*backup.status(), Status::Off);
        backup.thread.take().unwrap().join().unwrap();
        assert!(folder.join("Film/0001_OPENING/scene.conf").is_file());
    }
}
