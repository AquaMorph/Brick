//! Small fixed worker pools for independent, potentially large media jobs.

use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::thread;

type Task = Box<dyn FnOnce() + Send>;

/// The cache entry owns the queued work, including any large audio
/// buffers. Dropping its last handle frees that work immediately.
#[derive(Clone)]
pub struct Request(Arc<Mutex<Option<Task>>>);

impl std::fmt::Debug for Request {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Request")
    }
}

pub struct Pool(mpsc::Sender<Task>);

/// The result of `job`, or of `failed` if it panics. A job that reports
/// back must do so even then, or what waits for it waits forever.
pub fn guarded<R>(job: impl FnOnce() -> R, failed: impl FnOnce(String) -> R) -> R {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(job)).unwrap_or_else(|panic| {
        let reason = panic
            .downcast_ref::<&str>()
            .map(|s| (*s).to_owned())
            .or_else(|| panic.downcast_ref::<String>().cloned())
            .unwrap_or_default();
        failed(t!("error-background-failed", error = reason))
    })
}

impl Pool {
    pub fn new(limit: usize) -> Self {
        let count = thread::available_parallelism().map_or(1, |n| n.get().min(limit));
        let (send, recv) = mpsc::channel::<Task>();
        let recv = Arc::new(Mutex::new(recv));
        for _ in 0..count {
            let queue = recv.clone();
            thread::spawn(move || {
                loop {
                    let task = queue.lock().unwrap_or_else(PoisonError::into_inner).recv();
                    let Ok(task) = task else {
                        break;
                    };
                    // One failed job must not take a worker away from the pool.
                    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(task));
                }
            });
        }
        Self(send)
    }

    /// Use for previews whose cache entry may disappear before the job
    /// starts. Imports, which must finish even after a tab switch, use `submit`.
    pub fn request(&self, task: impl FnOnce() + Send + 'static) -> Request {
        let request = Request(Arc::new(Mutex::new(Some(Box::new(task)))));
        let queued = Arc::downgrade(&request.0);
        self.submit(move || {
            if let Some(task) = queued
                .upgrade()
                .and_then(|job| job.lock().unwrap_or_else(PoisonError::into_inner).take())
            {
                task();
            }
        });
        request
    }

    pub fn submit(&self, task: impl FnOnce() + Send + 'static) {
        let _ = self.0.send(Box::new(task));
    }
}

#[cfg(test)]
#[test]
fn many_jobs_use_at_most_the_requested_number_of_workers() {
    let pool = Pool::new(2);
    let (send, recv) = mpsc::channel();
    for _ in 0..40 {
        let send = send.clone();
        pool.submit(move || send.send(thread::current().id()).unwrap());
    }
    drop(send);
    let ids: Vec<_> = recv.iter().collect();
    assert_eq!(ids.len(), 40);
    assert!(
        ids.into_iter()
            .collect::<std::collections::HashSet<_>>()
            .len()
            <= 2
    );
}

#[cfg(test)]
#[test]
fn dropping_a_preview_releases_its_buffers_and_skips_the_queued_job() {
    let pool = Pool::new(1);
    let (gate, wait) = mpsc::channel();
    pool.submit(move || wait.recv().unwrap());
    let (send, results) = mpsc::channel();
    let samples = Arc::new(vec![0i16; 48_000]);
    let observer = Arc::downgrade(&samples);
    let old = send.clone();
    let request = pool.request(move || old.send(samples.len()).unwrap());
    drop(request);
    assert!(observer.upgrade().is_none());
    let _wanted = pool.request(move || send.send(7).unwrap());
    gate.send(()).unwrap();
    assert_eq!(
        results.recv_timeout(std::time::Duration::from_secs(5)),
        Ok(7)
    );
}

#[cfg(test)]
#[test]
fn a_panicking_job_still_reports_a_failure() {
    let result: Result<u8, String> = guarded(|| panic!("bad file"), Err);
    assert!(result.unwrap_err().contains("bad file"));
    assert_eq!(guarded(|| 3, |_| 0), 3);
}
