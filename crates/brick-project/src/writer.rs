//! Writes captured images on a thread of their own, so saving a capture,
//! large RAW files and every flush to disk included, never blocks the UI
//! (AT12, P7).

use std::path::PathBuf;
use std::sync::{Arc, mpsc};
use std::thread::{self, JoinHandle};

use super::{Error, Result, TakeConf, disk};

/// Called from the writer's thread when a job is done, so the UI can pick up
/// the result without waiting for its next frame.
pub type Waker = Arc<dyn Fn() + Send + Sync>;

/// One step of a job, run in order.
pub(super) enum Step {
    /// Makes sure a directory exists.
    Dir(PathBuf),
    /// Writes a captured image, which must not exist yet (P5).
    Image(PathBuf, Vec<u8>),
    /// Writes a file atomically, replacing any file with its name.
    File(PathBuf, Vec<u8>),
    /// Publish the new order only after every image is durable.
    Take(PathBuf, TakeConf),
}

struct Job {
    steps: Vec<Step>,
    wake: Option<Waker>,
}

/// Runs jobs one at a time, in the order they were sent, and reports each
/// result in the same order.
#[derive(Default)]
pub(super) struct Writer {
    jobs: Option<mpsc::Sender<Job>>,
    done: Option<mpsc::Receiver<Result<()>>>,
    thread: Option<JoinHandle<()>>,
}

impl Writer {
    /// Starts `steps` in the background. Their result is read with
    /// [`Writer::try_result`] or [`Writer::result`].
    pub fn send(&mut self, steps: Vec<Step>, wake: Option<Waker>) {
        if self.jobs.is_none() {
            let (jobs, receive_jobs) = mpsc::channel::<Job>();
            let (send_done, done) = mpsc::channel();
            self.thread = Some(thread::spawn(move || {
                for job in receive_jobs {
                    let result = job.steps.into_iter().try_for_each(run);
                    if send_done.send(result).is_err() {
                        return;
                    }
                    if let Some(wake) = job.wake {
                        wake();
                    }
                }
            }));
            self.jobs = Some(jobs);
            self.done = Some(done);
        }
        let job = Job { steps, wake };
        if let Some(jobs) = &self.jobs {
            // The thread only stops when the writer is dropped, so the send
            // cannot fail while the writer is alive.
            let _ = jobs.send(job);
        }
    }

    /// The result of the oldest job not yet reported, if it is done.
    pub fn try_result(&self) -> Option<Result<()>> {
        match self.done.as_ref()?.try_recv() {
            Ok(result) => Some(result),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Err(stopped())),
        }
    }

    /// The result of the oldest job not yet reported, waiting for it.
    pub fn result(&self) -> Result<()> {
        self.done
            .as_ref()
            .and_then(|rx| rx.recv().ok())
            .unwrap_or_else(|| Err(stopped()))
    }
}

impl Drop for Writer {
    /// Finishes every job sent before the writer goes, so no capture is cut
    /// off half written.
    fn drop(&mut self) {
        self.jobs = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn stopped() -> Error {
    Error::Invalid(t!("project-writer-stopped"))
}

fn run(step: Step) -> Result<()> {
    match step {
        Step::Dir(path) => disk::create_dir(&path),
        Step::Image(path, data) => disk::write_image(&path, &data),
        Step::File(path, data) => disk::write_file(&path, &data),
        Step::Take(path, conf) => disk::write_config(&path, &conf),
    }
}
