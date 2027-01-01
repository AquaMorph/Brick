//! Setting a lens's focus to a position by counting steps (C22).
//!
//! A DSLR only drives its lens nearer or farther, and does not say where it
//! is (C13). The far end of the lens's travel is a place it can always be
//! driven to, and medium steps are all of one size when each is given time to
//! finish. So the lens is driven to the far end once, and from then on a
//! position is a number of medium steps nearer than it, counted both ways.
//! Steps out and back drift by about a twelfth of a step each time the lens
//! turns around. Going to the far end itself starts the count afresh.

use std::time::{Duration, Instant};

use crate::{FocusDrive, FocusStep, Result};

/// The position nearest the camera, in steps from the far end. The travel of
/// the lens it was measured on, a Canon RF 24-70mm, is about as long.
const NEAREST: u32 = 100;

/// Large steps that reach the far end from anywhere. The lens measured takes
/// 18, and one already there stays there.
const WHOLE_TRAVEL: u32 = 30;

/// Medium steps a large one is at least as long as. The lens measured takes
/// 6.
const MEDIUM_IN_LARGE: u32 = 4;

/// Large steps taken beyond those that should reach the far end.
const MARGIN: u32 = 3;

/// The positions offered, nearest first, as the share of the way to the far
/// end they are at, named as a webcam's focus is (CT1).
pub(crate) fn positions() -> Vec<String> {
    (0..=NEAREST).map(|far| format!("{far}%")).collect()
}

/// Large steps to the far end from `steps` nearer than it, if that is known.
fn way_back(steps: Option<u32>) -> u32 {
    steps.map_or(WHOLE_TRAVEL, |steps| {
        (steps.div_ceil(MEDIUM_IN_LARGE) + MARGIN).min(WHOLE_TRAVEL)
    })
}

/// Steps nearer than the far end of a position in percent.
fn steps_to(percent: f32) -> u32 {
    NEAREST - percent.round().clamp(0.0, NEAREST as f32) as u32
}

/// About how long the lens takes from one position to another, in percent,
/// with `pace` for each step. `from` is `None` when it is not known where the
/// lens is.
pub fn travel(from: Option<f32>, to: f32, pace: Duration) -> Duration {
    let (from, to) = (from.map(steps_to), steps_to(to));
    let steps = match from {
        Some(from) if from == to || to > 0 => from.abs_diff(to),
        _ => way_back(from) + to,
    };
    pace * steps
}

/// Where a lens driven in steps is, and is on its way to.
#[derive(Debug, Clone, Copy)]
pub struct CountedFocus {
    /// How long each step is given to finish. Steps sent sooner are lost
    /// without the camera saying so.
    pace: Duration,
    /// Steps nearer than the far end, or `None` while that is not known.
    at: Option<u32>,
    /// Large steps still to take to be sure of the far end.
    homing: u32,
    target: Option<u32>,
    /// When the last step has finished.
    done_at: Option<Instant>,
}

impl CountedFocus {
    pub fn new(pace: Duration) -> Self {
        Self {
            pace,
            at: None,
            homing: 0,
            target: None,
            done_at: None,
        }
    }

    pub fn pace(&self) -> Duration {
        self.pace
    }

    /// The position the lens is at or on its way to, if it is known.
    pub fn label(&self) -> Option<String> {
        let steps = self.target.or(self.at)?;
        Some(format!("{}%", NEAREST - steps))
    }

    /// Sends the lens to the position named `label`, in place of where it
    /// was on its way to. [`Self::follow`] takes the steps. False if there
    /// is no such position.
    pub fn go_to(&mut self, label: &str) -> bool {
        let Some(percent) = label
            .strip_suffix('%')
            .and_then(|share| share.parse::<u32>().ok())
            .filter(|percent| *percent <= NEAREST)
        else {
            return false;
        };
        let target = NEAREST - percent;
        self.target = Some(target);
        // One on its way to the far end keeps going there first.
        // The far end is driven to past any doubt, which costs little and
        // starts the count afresh.
        if self.homing == 0 && self.at.is_none_or(|at| at > 0 && target == 0) {
            self.homing = way_back(self.at);
            self.at = None;
        }
        true
    }

    /// Takes the next step with `drive` if the one before has finished.
    /// Returns whether the lens is still on its way.
    pub fn follow(&mut self, mut drive: impl FnMut(FocusDrive) -> Result<()>) -> Result<bool> {
        let Some(target) = self.target else {
            return Ok(false);
        };
        if self.done_at.is_some_and(|at| Instant::now() < at) {
            return Ok(true);
        }
        let step = if self.homing > 0 {
            FocusDrive::Far(FocusStep::Large)
        } else if self.at.is_some_and(|at| at < target) {
            FocusDrive::Near(FocusStep::Medium)
        } else if self.at.is_some_and(|at| at > target) {
            FocusDrive::Far(FocusStep::Medium)
        } else {
            self.target = None;
            return Ok(false);
        };
        if let Err(e) = drive(step) {
            // The step may have been taken all the same.
            self.lose();
            return Err(e);
        }
        self.done_at = Some(Instant::now() + self.pace);
        if self.homing > 0 {
            self.homing -= 1;
            if self.homing == 0 {
                self.at = Some(0);
            }
        } else {
            self.at = self.at.map(|at| if at < target { at + 1 } else { at - 1 });
        }
        Ok(true)
    }

    /// Notes that the lens was moved some other way, so it is not known
    /// where it is, and no longer goes where it was sent.
    pub fn lose(&mut self) {
        *self = Self {
            done_at: self.done_at,
            ..Self::new(self.pace)
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Error;

    /// Large steps to the far end, and medium steps either way after them,
    /// taken to get to `label`.
    fn go(focus: &mut CountedFocus, label: &str) -> (u32, u32) {
        assert!(focus.go_to(label));
        let mut taken = (0, 0);
        while focus
            .follow(|drive| {
                match drive {
                    FocusDrive::Far(FocusStep::Large) => {
                        assert_eq!(taken.1, 0, "the far end comes first");
                        taken.0 += 1;
                    }
                    FocusDrive::Near(FocusStep::Medium) | FocusDrive::Far(FocusStep::Medium) => {
                        taken.1 += 1;
                    }
                    other => panic!("{other:?}"),
                }
                Ok(())
            })
            .unwrap()
        {}
        assert_eq!(focus.label().as_deref(), Some(label));
        taken
    }

    /// C22: the lens goes to the far end once, and is counted both ways from
    /// then on.
    #[test]
    fn positions_are_counted_from_the_far_end() {
        let mut focus = CountedFocus::new(Duration::ZERO);
        assert_eq!(focus.label(), None);
        assert_eq!(go(&mut focus, "90%"), (WHOLE_TRAVEL, 10));
        assert_eq!(go(&mut focus, "85%"), (0, 5), "nearer goes on");
        assert_eq!(go(&mut focus, "85%"), (0, 0));
        assert_eq!(go(&mut focus, "95%"), (0, 10), "so does farther");
        assert_eq!(go(&mut focus, "100%"), (2 + MARGIN, 0));
        assert_eq!(go(&mut focus, "0%"), (0, NEAREST));
        for wrong in ["101%", "-1%", "50", "near"] {
            assert!(!focus.go_to(wrong), "{wrong}");
        }
    }

    #[test]
    fn a_new_position_replaces_the_one_on_its_way() {
        let mut focus = CountedFocus::new(Duration::ZERO);
        assert!(focus.go_to("95%"));
        assert!(focus.follow(|_| Ok(())).unwrap());
        // It still has to get to the far end, and no more than that.
        assert_eq!(go(&mut focus, "80%"), (WHOLE_TRAVEL - 1, 20));
        assert!(focus.go_to("70%"));
        assert!(focus.follow(|_| Ok(())).unwrap());
        assert_eq!(go(&mut focus, "75%"), (0, 4));
        assert!(focus.go_to("70%"));
        assert!(focus.follow(|_| Ok(())).unwrap());
        assert_eq!(go(&mut focus, "80%"), (0, 6), "it turns around");
    }

    /// C22: a lens moved by hand, or that failed to move, starts over.
    #[test]
    fn a_lost_lens_starts_over() {
        let mut focus = CountedFocus::new(Duration::ZERO);
        go(&mut focus, "90%");
        focus.lose();
        assert_eq!(focus.label(), None);
        assert_eq!(go(&mut focus, "90%"), (WHOLE_TRAVEL, 10));
        assert!(focus.go_to("80%"));
        let failed = focus.follow(|_| Err(Error::Failed("stuck".into())));
        assert!(failed.is_err());
        assert_eq!(focus.label(), None);
        assert!(!focus.follow(|_| panic!("it goes nowhere")).unwrap());
    }

    #[test]
    fn each_step_is_given_its_time() {
        let mut focus = CountedFocus::new(Duration::from_secs(60));
        assert!(focus.go_to("100%"));
        let mut steps = 0;
        for _ in 0..3 {
            let moving = focus.follow(|_| {
                steps += 1;
                Ok(())
            });
            assert!(moving.unwrap());
        }
        assert_eq!(steps, 1);
    }

    #[test]
    fn travel_is_as_long_as_its_steps() {
        let pace = Duration::from_millis(100);
        let seconds = |from, to| travel(from, to, pace).as_secs_f32();
        assert_eq!(seconds(Some(90.0), 85.0), 0.5);
        assert_eq!(seconds(Some(90.0), 90.0), 0.0);
        assert_eq!(seconds(Some(90.0), 95.0), 0.5);
        assert_eq!(seconds(Some(90.0), 100.0), 0.6);
        assert_eq!(seconds(Some(100.0), 100.0), 0.0);
        assert_eq!(seconds(None, 90.0), 4.0);
    }
}
