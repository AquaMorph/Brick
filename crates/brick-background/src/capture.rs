//! Captures have the cores first (R15). Running decodes are left to
//! finish, but new background decodes are held back while a capture uses
//! the cores. No wait during exposure, transfer from the camera, or disk
//! writes.

use std::cell::Cell;
use std::sync::{Condvar, Mutex};
use std::time::Duration;

static CAPTURES: Mutex<usize> = Mutex::new(0);
static IDLE: Condvar = Condvar::new();
/// Captures back to back, as in a time-lapse, must not starve the
/// decodes that are waiting. Each waits at most this long.
#[cfg(not(test))]
pub const CAPTURE_YIELD: Duration = Duration::from_secs(2);
#[cfg(test)]
pub const CAPTURE_YIELD: Duration = Duration::from_millis(200);

thread_local! {
    /// Captures this thread is processing. It must never wait for itself.
    static HELD: Cell<usize> = const { Cell::new(0) };
}

// Drop decrements the creating thread's HELD counter, so the guard must stay there.
pub struct ProcessingCapture(std::marker::PhantomData<std::rc::Rc<()>>);

pub fn processing_capture() -> ProcessingCapture {
    *CAPTURES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) += 1;
    HELD.set(HELD.get() + 1);
    ProcessingCapture(std::marker::PhantomData)
}

impl Drop for ProcessingCapture {
    fn drop(&mut self) {
        HELD.set(HELD.get() - 1);
        let mut busy = CAPTURES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *busy -= 1;
        if *busy == 0 {
            IDLE.notify_all();
        }
    }
}

/// Lets a capture being processed have the cores first, for a while.
pub fn yield_to_captures() {
    if HELD.get() > 0 {
        return;
    }
    let busy = CAPTURES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    drop(IDLE.wait_timeout_while(busy, CAPTURE_YIELD, |busy| *busy > 0));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Instant;

    #[test]
    fn a_capture_can_decode_while_it_holds_the_cores() {
        let _priority = processing_capture();
        let start = Instant::now();
        yield_to_captures();
        assert!(start.elapsed() < CAPTURE_YIELD);
    }

    #[test]
    fn back_to_back_captures_delay_a_decode_only_for_a_while() {
        let (hold, release) = mpsc::channel::<()>();
        let (held, wait) = mpsc::channel();
        let capture = std::thread::spawn(move || {
            let _priority = processing_capture();
            held.send(()).unwrap();
            let _ = release.recv();
        });
        wait.recv().unwrap();
        let start = Instant::now();
        yield_to_captures();
        assert!(start.elapsed() >= CAPTURE_YIELD);
        drop(hold);
        capture.join().unwrap();
    }
}
