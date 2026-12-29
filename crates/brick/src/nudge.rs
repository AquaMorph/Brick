//! Moving something along a timeline a step at a time, with a key or a
//! controller's knob, which is one change to undo until it pauses, as a drag
//! is until it is let go (AT22, LT14, MC4, AU16).

use std::time::{Duration, Instant};

use crate::keymap::Command;

/// How long after a step the next one is a change of its own.
pub const PAUSE: Duration = Duration::from_secs(1);

/// What the last change moved, by where it left it, while the next step may
/// go on with it.
pub struct Nudged<T>(Option<(Instant, T)>);

impl<T> Default for Nudged<T> {
    fn default() -> Self {
        Self(None)
    }
}

impl<T: PartialEq> Nudged<T> {
    /// Whether moving what is at `from` goes on with the last change.
    pub fn goes_on(&self, from: &T) -> bool {
        self.0
            .as_ref()
            .is_some_and(|(at, left)| at.elapsed() < PAUSE && left == from)
    }

    /// The last change moved something to `to`.
    pub fn moved(&mut self, to: T) {
        self.0 = Some((Instant::now(), to));
    }

    /// The last change is something else.
    pub fn end(&mut self) {
        self.0 = None;
    }
}

/// `commands` in order, each run of `earlier` and `later` as one of them with
/// how many frames it moves in all, so a knob turned faster than the program
/// draws loses no step. The rest move nothing.
pub fn steps(commands: Vec<Command>, earlier: Command, later: Command) -> Vec<(Command, i64)> {
    let mut steps: Vec<(Command, i64)> = Vec::new();
    for command in commands {
        let by = i64::from(command == later) - i64::from(command == earlier);
        match steps.last_mut() {
            Some((_, sum)) if by != 0 && *sum != 0 => {
                *sum += by;
                if *sum == 0 {
                    steps.pop();
                }
            }
            _ => steps.push((command, by)),
        }
    }
    steps
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_in_a_row_are_added_up() {
        let (earlier, later) = (Command::LightingEarlier, Command::LightingLater);
        let other = Command::LightingRemove;
        assert_eq!(
            steps(
                vec![later, later, other, earlier, later, later, earlier, earlier],
                earlier,
                later
            ),
            [(later, 2), (other, 0), (earlier, -1)]
        );
    }

    #[test]
    fn only_the_same_thing_goes_on() {
        let mut nudged = Nudged::default();
        assert!(!nudged.goes_on(&4));
        nudged.moved(4);
        assert!(nudged.goes_on(&4));
        assert!(!nudged.goes_on(&5));
        nudged.end();
        assert!(!nudged.goes_on(&4));
    }
}
