//! Small fixed worker pools for independent, potentially large media jobs.

use std::sync::{Arc, Mutex, mpsc};
use std::thread;

type Task = Box<dyn FnOnce() + Send>;

pub struct Pool(mpsc::Sender<Task>);

impl Pool {
    pub fn new(limit: usize) -> Self {
        let count = thread::available_parallelism().map_or(1, |n| n.get().min(limit));
        let (send, recv) = mpsc::channel::<Task>();
        let recv = Arc::new(Mutex::new(recv));
        for _ in 0..count {
            let queue = recv.clone();
            thread::spawn(move || {
                loop {
                    let task = queue.lock().unwrap().recv();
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
