//! Moving the MOCO rig to where a shot keys it on a frame, and knowing when
//! it is there (MC2, MC5). An axis is sent its position once, and is in
//! position once the camera has taken it and the axis's time to settle has
//! passed, as a motor takes time to get there.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use crate::camera::{Cameras, Setting};
use crate::project::{Axis, AxisKind, ShotMoco};

/// The camera's focus choice nearest `focus`, a share of its range in
/// percent (MC2). Choices named as percentages, as a webcam's are (CT1),
/// are matched by their percentage, and any others by where they lie in
/// the list.
pub fn focus_choice(choices: &[String], focus: f32) -> Option<&str> {
    let shares: Option<Vec<f32>> = choices.iter().map(|c| percent(c)).collect();
    let index = match shares {
        Some(shares) => {
            shares
                .iter()
                .enumerate()
                .min_by(|(_, a), (_, b)| (*a - focus).abs().total_cmp(&(*b - focus).abs()))?
                .0
        }
        None => {
            let last = choices.len().checked_sub(1)?;
            ((focus / 100.0).clamp(0.0, 1.0) * last as f32).round() as usize
        }
    };
    choices.get(index).map(String::as_str)
}

/// Where the camera's focus choice `label` lies in its range, in percent:
/// the reverse of [`focus_choice`].
pub fn choice_focus(choices: &[String], label: &str) -> Option<f32> {
    if let Some(share) = percent(label) {
        return Some(share.clamp(0.0, 100.0));
    }
    let index = choices.iter().position(|c| c == label)?;
    let last = choices.len().saturating_sub(1).max(1);
    Some(index as f32 / last as f32 * 100.0)
}

/// The share a label such as `45%` names.
fn percent(label: &str) -> Option<f32> {
    label.strip_suffix('%')?.trim().parse().ok()
}

/// The camera's focus choices, where it sets its focus to a position (MC2).
pub fn focus_choices(cameras: &Cameras) -> Option<&[String]> {
    if !cameras.is_connected() {
        return None;
    }
    cameras
        .controls()
        .iter()
        .find(|control| control.setting == Setting::Focus)
        .map(|control| control.choices.as_slice())
        .filter(|choices| !choices.is_empty())
}

/// Whether the rig can move `kind` now.
pub fn reachable(kind: AxisKind, cameras: &Cameras) -> bool {
    match kind {
        AxisKind::Focus => focus_choices(cameras).is_some(),
    }
}

/// Where an axis of `kind` is now, if it says.
pub fn current(kind: AxisKind, cameras: &Cameras) -> Option<f32> {
    match kind {
        AxisKind::Focus => {
            let choices = focus_choices(cameras)?;
            choice_focus(choices, cameras.settings().get(Setting::Focus)?)
        }
    }
}

/// Where the rig was last sent one axis.
#[derive(Debug, Clone, PartialEq)]
struct Target {
    /// The setting sent, as the camera names it.
    label: String,
    /// When it was sent, or `None` when the axis was there already.
    sent: Option<Instant>,
    /// The camera's request, until it answers.
    request: Option<u64>,
    /// How long the axis takes to settle once there.
    settle: Duration,
}

/// Whether the rig is where it was last sent (MC5).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Status {
    /// Not sent anywhere since the camera opened.
    Idle,
    /// On its way, for about `left` again at most, of the `total` the
    /// slowest axis moving is given to settle.
    Moving { left: Duration, total: Duration },
    /// There, and settled.
    InPosition,
}

/// The rig as the program last sent it (MC5, MC8).
#[derive(Debug, Default)]
pub struct Rig {
    /// Each axis's last position, by id.
    targets: BTreeMap<u32, Target>,
    /// The frame the rig was last sent to, one based.
    frame: Option<u32>,
}

impl Rig {
    /// Sends every axis of `axes` that `moco` keys and the camera can move
    /// to its position on `frame`, one based; an axis already there is not
    /// sent again. Axes without keys are left where they are (MC4).
    pub fn move_to(&mut self, cameras: &mut Cameras, axes: &[Axis], moco: &ShotMoco, frame: u32) {
        self.frame = Some(frame);
        self.targets
            .retain(|id, _| axes.iter().any(|a| a.id == *id));
        for axis in axes {
            let Some(value) = moco.value(axis.id, frame) else {
                self.targets.remove(&axis.id);
                continue;
            };
            let settle = Duration::from_secs_f32(axis.settle.max(0.0));
            match axis.kind {
                AxisKind::Focus => {
                    let Some(label) = focus_choices(cameras).and_then(|c| focus_choice(c, value))
                    else {
                        self.targets.remove(&axis.id);
                        continue;
                    };
                    let label = label.to_owned();
                    let at = cameras.settings().get(Setting::Focus) == Some(label.as_str());
                    match self.targets.get_mut(&axis.id) {
                        // Sent there already: it keeps its time.
                        Some(target) if target.label == label && at => target.settle = settle,
                        // There without being sent, as a camera opens.
                        None if at => {
                            self.targets.insert(
                                axis.id,
                                Target {
                                    label,
                                    sent: None,
                                    request: None,
                                    settle,
                                },
                            );
                        }
                        _ => {
                            let request = cameras.set(Setting::Focus, &label);
                            self.targets.insert(
                                axis.id,
                                Target {
                                    label,
                                    sent: Some(Instant::now()),
                                    request,
                                    settle,
                                },
                            );
                        }
                    }
                }
            }
        }
    }

    /// The frame the rig was last sent to, one based.
    pub fn frame(&self) -> Option<u32> {
        self.frame
    }

    /// Whether every axis sent is in position: the camera took it, and the
    /// axis has had its time to settle (MC5).
    pub fn settled(&self, cameras: &Cameras) -> bool {
        !matches!(self.status(cameras), Status::Moving { .. })
    }

    /// Where the rig is: idle, moving for about how long yet, or in
    /// position.
    pub fn status(&self, cameras: &Cameras) -> Status {
        if self.frame.is_none() {
            return Status::Idle;
        }
        let mut left = Duration::ZERO;
        let mut total = Duration::ZERO;
        let mut moving = false;
        for target in self.targets.values() {
            let answered = target
                .request
                .is_none_or(|request| !cameras.is_set_pending(request));
            let since = target.sent.map_or(target.settle, |sent| sent.elapsed());
            if !answered {
                moving = true;
                left = left.max(target.settle);
                total = total.max(target.settle);
            } else if since < target.settle {
                moving = true;
                left = left.max(target.settle.saturating_sub(since));
                total = total.max(target.settle);
            }
        }
        if moving {
            Status::Moving { left, total }
        } else {
            Status::InPosition
        }
    }

    /// Forgets where the rig was sent, as when the camera changes.
    pub fn forget(&mut self) {
        self.targets.clear();
        self.frame = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(labels: &[&str]) -> Vec<String> {
        labels.iter().map(|l| (*l).to_owned()).collect()
    }

    #[test]
    fn a_keyed_focus_is_sent_as_the_cameras_nearest_choice() {
        // A webcam's focus, in steps of its range (CT1).
        let webcam = labels(&["0%", "5%", "10%", "15%", "20%"]);
        assert_eq!(focus_choice(&webcam, 0.0), Some("0%"));
        assert_eq!(focus_choice(&webcam, 7.0), Some("5%"));
        assert_eq!(focus_choice(&webcam, 8.0), Some("10%"));
        assert_eq!(focus_choice(&webcam, 90.0), Some("20%"));
        assert_eq!(choice_focus(&webcam, "15%"), Some(15.0));
        // Choices not named by percentage go by where they lie in the list.
        let named = labels(&["Near", "Middle", "Far"]);
        assert_eq!(focus_choice(&named, 0.0), Some("Near"));
        assert_eq!(focus_choice(&named, 40.0), Some("Middle"));
        assert_eq!(focus_choice(&named, 100.0), Some("Far"));
        assert_eq!(choice_focus(&named, "Middle"), Some(50.0));
        assert_eq!(choice_focus(&named, "Elsewhere"), None);
        assert_eq!(focus_choice(&[], 50.0), None);
    }

    #[test]
    fn a_rig_sent_nowhere_is_idle() {
        let ctx = eframe::egui::Context::default();
        let cameras = Cameras::with_backends(&ctx, None, Vec::new());
        let rig = Rig::default();
        assert_eq!(rig.status(&cameras), Status::Idle);
        assert!(rig.settled(&cameras));
    }
}
