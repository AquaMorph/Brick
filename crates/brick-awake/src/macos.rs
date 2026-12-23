//! Keeping the computer awake through IOKit's power assertions, which
//! `pmset -g assertions` lists.
//!
//! The one `unsafe` call here relies on these invariants:
//!
//! - The strings are valid for the call, which copies what it keeps.
//! - The pointer the assertion's ID is written to outlives the call.

use objc2_core_foundation::CFString;
use objc2_io_kit::{
    IOPMAssertionCreateWithName, IOPMAssertionID, IOPMAssertionRelease, kIOPMAssertionLevelOn,
    kIOReturnSuccess,
};

/// Keeps the display on and the computer awake until it is dropped.
pub struct Inhibitor {
    _display: Assertion,
    _system: Assertion,
}

impl Inhibitor {
    /// `reason` is shown where the system lists what keeps it awake.
    pub fn new(reason: &str) -> Result<Self, String> {
        Ok(Self {
            _display: Assertion::new("PreventUserIdleDisplaySleep", reason)?,
            _system: Assertion::new("PreventUserIdleSystemSleep", reason)?,
        })
    }
}

/// One power assertion, released when dropped.
struct Assertion(IOPMAssertionID);

impl Assertion {
    fn new(kind: &str, reason: &str) -> Result<Self, String> {
        let kind = CFString::from_str(kind);
        let reason = CFString::from_str(reason);
        let mut id = 0;
        // SAFETY: both strings and `id` outlive the call, which writes the
        // assertion's ID to `id`.
        let result = unsafe {
            IOPMAssertionCreateWithName(Some(&kind), kIOPMAssertionLevelOn, Some(&reason), &mut id)
        };
        if result == kIOReturnSuccess {
            Ok(Self(id))
        } else {
            Err(format!("IOKit error {result:#010x}"))
        }
    }
}

impl Drop for Assertion {
    fn drop(&mut self) {
        IOPMAssertionRelease(self.0);
    }
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::*;

    /// How many of the system's assertions are named `reason`.
    fn listed(kind: &str, reason: &str) -> usize {
        let output = Command::new("pmset")
            .args(["-g", "assertions"])
            .output()
            .unwrap();
        String::from_utf8_lossy(&output.stdout)
            .lines()
            .filter(|line| line.contains(kind) && line.contains(reason))
            .count()
    }

    #[test]
    fn held_until_dropped() {
        let reason = format!("brick-awake test {}", std::process::id());
        let held = Inhibitor::new(&reason).unwrap();
        assert_eq!(listed("PreventUserIdleDisplaySleep", &reason), 1);
        assert_eq!(listed("PreventUserIdleSystemSleep", &reason), 1);
        drop(held);
        assert_eq!(listed("", &reason), 0);
    }
}
