//! Moving the MOCO rig to where a shot keys it on a frame, and knowing when
//! it is there (MC2, MC5, MC10). An axis is sent its position once, and is
//! in position once the camera, or the controller's motors, got there and
//! the axis's time to settle has passed.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use crate::camera::{Cameras, Setting};
use brick_moco::{Controller, Link, MoveState, Snapshot};
use brick_project::{Axis, AxisKind, ShotMoco};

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

/// Where the rig last sent its motors, all in one move of the controller
/// (MC10).
#[derive(Debug, Clone, PartialEq)]
struct Motors {
    /// Each motor's position, in steps, by its axis of the controller.
    targets: BTreeMap<u8, i64>,
    /// How long the slowest of them takes to settle once there.
    settle: Duration,
    sent: Sent,
}

#[derive(Debug, Clone, PartialEq)]
enum Sent {
    /// The controller's move.
    Move(u64),
    /// There already, so nothing was sent.
    There,
    /// The controller is not connected, so nothing could be sent yet.
    Unreachable,
    /// The move did not get there, for the reason given, and is not sent
    /// again until asked (MC9).
    Failed(String),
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
    /// It cannot get there, as [`Rig::blocked`] says.
    Blocked,
}

/// The rig as the program last sent it (MC5, MC8), and the Brick MOCO
/// controller its motors are on (MC9).
#[derive(Default)]
pub struct Rig {
    /// Each focus axis's last position, by id.
    targets: BTreeMap<u32, Target>,
    /// Where the motors were last sent.
    motors: Option<Motors>,
    /// The frame the rig was last sent to, one based.
    frame: Option<u32>,
    controller: Option<Controller>,
}

impl Rig {
    /// Talks to the controller on the serial port `port`, or none, as the
    /// MOCO tab picks it (MC9).
    pub fn configure(&mut self, port: Option<&str>) {
        if self.controller.as_ref().map(Controller::port) == port {
            return;
        }
        self.controller = port.map(Controller::open);
        self.motors = None;
    }

    /// A rig whose motors are on `controller`, as a test's simulated one.
    #[cfg(test)]
    pub fn with_controller(controller: Controller) -> Rig {
        Rig {
            controller: Some(controller),
            ..Rig::default()
        }
    }

    /// The controller the motors are on, if one is picked.
    pub fn controller(&self) -> Option<&Controller> {
        self.controller.as_ref()
    }

    /// What is known of the controller now, if one is picked.
    pub fn snapshot(&self) -> Option<Snapshot> {
        self.controller.as_ref().map(Controller::snapshot)
    }

    /// Errors from the controller not taken yet.
    pub fn errors(&self) -> Vec<String> {
        self.controller
            .as_ref()
            .map(Controller::errors)
            .unwrap_or_default()
    }

    /// Whether the rig can move `axis` now: a camera that sets its focus,
    /// or a connected controller with the motor ready (MC2, MC10).
    pub fn reachable(&self, axis: &Axis, cameras: &Cameras) -> bool {
        match axis.kind {
            AxisKind::Focus => focus_choices(cameras).is_some(),
            AxisKind::Motor => self.snapshot().is_some_and(|snapshot| {
                snapshot.link == Link::Connected
                    && axis
                        .motor
                        .and_then(|motor| snapshot.axes.get(&motor.axis))
                        .is_some_and(|config| config.ready)
            }),
        }
    }

    /// Where `axis` is now, if it says.
    pub fn current(&self, axis: &Axis, cameras: &Cameras) -> Option<f32> {
        match axis.kind {
            AxisKind::Focus => {
                let choices = focus_choices(cameras)?;
                choice_focus(choices, cameras.settings().get(Setting::Focus)?)
            }
            AxisKind::Motor => {
                let snapshot = self.snapshot()?;
                let at = snapshot.positions.get(&axis.motor?.axis)?;
                // Within a float's whole steps (MC10).
                Some(*at as f32)
            }
        }
    }

    /// Lets a move that failed be sent again, as when the user asks for one
    /// (MC9).
    pub fn retry(&mut self) {
        if self
            .motors
            .as_ref()
            .is_some_and(|m| matches!(m.sent, Sent::Failed(_)))
        {
            self.motors = None;
        }
    }

    /// Why the rig cannot get where it was last sent, if it cannot: the
    /// controller is not connected, or refused or stopped the move (MC9).
    pub fn blocked(&self) -> Option<String> {
        match &self.motors.as_ref()?.sent {
            Sent::Unreachable => Some(t!("moco-error-not-connected")),
            Sent::Failed(why) => Some(why.clone()),
            Sent::Move(id) => match self.controller.as_ref()?.move_state(*id)? {
                MoveState::Failed(why) => Some(why),
                _ => None,
            },
            Sent::There => None,
        }
    }

    /// Sends the motors to `targets` in one move, unless they are there or
    /// on their way already (MC10).
    fn move_motors(&mut self, targets: BTreeMap<u8, i64>, settle: Duration) {
        if targets.is_empty() {
            self.motors = None;
            return;
        }
        let snapshot = self.snapshot();
        let connected = snapshot.as_ref().is_some_and(|s| s.link == Link::Connected);
        let there = connected
            && snapshot.as_ref().is_some_and(|s| {
                targets
                    .iter()
                    .all(|(axis, at)| s.positions.get(axis) == Some(at))
            });
        if let Some(motors) = &mut self.motors
            && motors.targets == targets
        {
            motors.settle = settle;
            let keep = match &motors.sent {
                // Still going, or there and not moved since.
                Sent::Move(id) => match self.controller.as_ref().and_then(|c| c.move_state(*id)) {
                    Some(MoveState::Waiting | MoveState::Running { .. }) => true,
                    Some(MoveState::Done(_)) => there,
                    Some(MoveState::Failed(why)) => {
                        motors.sent = Sent::Failed(why);
                        true
                    }
                    None => false,
                },
                Sent::There => there,
                Sent::Failed(_) => true,
                Sent::Unreachable => !connected,
            };
            if keep {
                return;
            }
        }
        let sent = if there {
            Sent::There
        } else if let Some(controller) = self.controller.as_mut().filter(|_| connected) {
            Sent::Move(controller.move_to(targets.clone()))
        } else {
            Sent::Unreachable
        };
        self.motors = Some(Motors {
            targets,
            settle,
            sent,
        });
    }

    /// Sends every axis of `axes` that `moco` keys and the camera can move
    /// to its position on `frame`, one based; an axis already there is not
    /// sent again. Axes without keys are left where they are (MC4).
    pub fn move_to(&mut self, cameras: &mut Cameras, axes: &[Axis], moco: &ShotMoco, frame: u32) {
        self.frame = Some(frame);
        self.targets
            .retain(|id, _| axes.iter().any(|a| a.id == *id));
        let mut motors = BTreeMap::new();
        let mut motors_settle = Duration::ZERO;
        for axis in axes {
            let Some(value) = moco.value(axis.id, frame) else {
                self.targets.remove(&axis.id);
                continue;
            };
            let settle = Duration::from_secs_f32(axis.settle.max(0.0));
            match axis.kind {
                AxisKind::Motor => {
                    if let Some(motor) = axis.motor {
                        // Keys are whole steps within a float's (MC10).
                        motors.insert(motor.axis, axis.clamp(value) as i64);
                        motors_settle = motors_settle.max(settle);
                    }
                }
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
        self.move_motors(motors, motors_settle);
    }

    /// The frame the rig was last sent to, one based.
    pub fn frame(&self) -> Option<u32> {
        self.frame
    }

    /// Whether every axis sent is in position: the camera or the
    /// controller got it there, and the axis has had its time to settle
    /// (MC5).
    pub fn settled(&self, cameras: &Cameras) -> bool {
        !matches!(
            self.status(cameras),
            Status::Moving { .. } | Status::Blocked
        )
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
        if let Some(motors) = &self.motors {
            if self.blocked().is_some() {
                return Status::Blocked;
            }
            if let Sent::Move(id) = motors.sent {
                let state = self.controller.as_ref().and_then(|c| c.move_state(id));
                let now = Instant::now();
                let (motor_left, motor_total) = match state {
                    // Not under way yet: about its time to settle.
                    Some(MoveState::Waiting) => (motors.settle, motors.settle),
                    Some(MoveState::Running { until, took }) => (
                        until.saturating_duration_since(now) + motors.settle,
                        took + motors.settle,
                    ),
                    Some(MoveState::Done(at)) => {
                        (motors.settle.saturating_sub(at.elapsed()), motors.settle)
                    }
                    Some(MoveState::Failed(_)) | None => (Duration::ZERO, Duration::ZERO),
                };
                if !motor_left.is_zero() {
                    moving = true;
                    left = left.max(motor_left);
                    total = total.max(motor_total);
                }
            }
        }
        if moving {
            Status::Moving { left, total }
        } else {
            Status::InPosition
        }
    }

    /// Forgets where the rig was sent, as when the camera changes. The
    /// motors are found where they are when next sent.
    pub fn forget(&mut self) {
        self.targets.clear();
        self.motors = None;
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

    fn motor(id: u32, number: u8) -> Axis {
        Axis {
            id,
            motor: Some(brick_project::Motor::new(number)),
            ..Axis::new(AxisKind::Motor, "Slider".into())
        }
    }

    fn keyed(axis: u32, keys: &[(u32, f32)]) -> ShotMoco {
        let mut moco = ShotMoco::default();
        for (frame, value) in keys {
            moco.set_key(
                axis,
                brick_project::MocoKey {
                    frame: *frame,
                    value: *value,
                    fade: brick_project::Fade::Linear,
                },
            );
        }
        moco
    }

    fn wait(rig: &Rig, cameras: &Cameras, what: &str, done: impl Fn(&Rig) -> bool) {
        let started = Instant::now();
        while !done(rig) {
            assert!(
                started.elapsed() < Duration::from_secs(10),
                "waited for {what}: {:?}",
                rig.status(cameras)
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn motors_go_where_the_keys_put_them_and_settle() {
        let Some(controller) = brick_moco::simulator::controller() else {
            return;
        };
        let ctx = eframe::egui::Context::default();
        let mut cameras = Cameras::with_backends(&ctx, None, Vec::new());
        let mut rig = Rig::with_controller(controller);
        wait(&rig, &cameras, "the controller", |r| {
            r.controller().is_some_and(Controller::connected)
        });
        let mut axes = vec![motor(1, 2)];
        axes[0].settle = 0.2;
        assert!(rig.reachable(&axes[0], &cameras));
        let moco = keyed(1, &[(1, 0.0), (11, 1000.0)]);
        rig.move_to(&mut cameras, &axes, &moco, 6);
        assert!(matches!(rig.status(&cameras), Status::Moving { .. }));
        wait(&rig, &cameras, "the rig to settle", |r| r.settled(&cameras));
        assert_eq!(rig.current(&axes[0], &cameras), Some(500.0));
        // Sent there again, it is there already: nothing moves.
        rig.move_to(&mut cameras, &axes, &moco, 6);
        assert_eq!(rig.status(&cameras), Status::InPosition);
        // Past its limit, the controller refuses it, and the rig says so
        // rather than wait.
        let far = keyed(1, &[(1, 15_000_000.0)]);
        axes[0].motor = Some(brick_project::Motor {
            axis: 2,
            min: 0.0,
            max: 15_000_000.0,
        });
        rig.controller()
            .unwrap()
            .set_positions(BTreeMap::from([(2, 0)]));
        rig.move_to(&mut cameras, &axes, &far, 1);
        wait(&rig, &cameras, "the refusal", |r| r.blocked().is_some());
        assert_eq!(rig.status(&cameras), Status::Blocked);
        assert!(!rig.settled(&cameras));
    }

    #[test]
    fn motors_without_a_controller_cannot_get_there() {
        let ctx = eframe::egui::Context::default();
        let mut cameras = Cameras::with_backends(&ctx, None, Vec::new());
        let mut rig = Rig::default();
        let axes = [motor(1, 1)];
        assert!(!rig.reachable(&axes[0], &cameras));
        rig.move_to(&mut cameras, &axes, &keyed(1, &[(1, 10.0)]), 1);
        assert_eq!(rig.status(&cameras), Status::Blocked);
        assert!(rig.blocked().is_some());
        // Without keys, the motor is left where it is.
        rig.move_to(&mut cameras, &axes, &ShotMoco::default(), 1);
        assert_eq!(rig.status(&cameras), Status::InPosition);
    }
}
