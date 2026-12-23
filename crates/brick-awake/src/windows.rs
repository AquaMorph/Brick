//! Keeping the computer awake through the thread's execution state, which
//! `powercfg /requests` lists.
//!
//! The calls here are `unsafe` in the bindings only because they are foreign
//! functions. They take flags by value and no pointers. The state belongs to
//! the thread that set it, so `Inhibitor` cannot leave its thread.

use std::marker::PhantomData;

use windows::Win32::System::Power::{
    ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, EXECUTION_STATE,
    SetThreadExecutionState,
};

/// Keeps the display on and the computer awake until it is dropped, or its
/// thread ends. A thread holds one at a time, since dropping either of two
/// would release both.
pub struct Inhibitor {
    /// Neither `Send` nor `Sync`, as a raw pointer is neither.
    _thread: PhantomData<*const ()>,
}

impl Inhibitor {
    /// Windows has nowhere to show a reason for this kind of request.
    pub fn new(_reason: &str) -> Result<Self, String> {
        // SAFETY: the call takes only flags, and these may be combined.
        let previous = unsafe {
            SetThreadExecutionState(ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED)
        };
        // The state before, which is never zero unless the call failed.
        if previous == EXECUTION_STATE(0) {
            return Err(windows::core::Error::from_thread().to_string());
        }
        Ok(Self {
            _thread: PhantomData,
        })
    }
}

impl Drop for Inhibitor {
    fn drop(&mut self) {
        // SAFETY: the call takes only flags. This one alone clears the
        // thread's requests.
        unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn held_until_dropped() {
        let held = Inhibitor::new("test").unwrap();
        // SAFETY: the call takes only flags. It returns the state before.
        let during = unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
        assert!(during.contains(ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED));
        drop(held);
        // SAFETY: as above.
        let after = unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
        assert!(!after.contains(ES_DISPLAY_REQUIRED));
        assert!(!after.contains(ES_SYSTEM_REQUIRED));
    }
}
