//! Moving the MOCO rig to where a shot keys it on a frame, and knowing when
//! it is there (MC2, MC5, MC10). An axis is sent its position once, and is
//! in position once the camera, or the controller's motors, got there and
//! the axis's time to settle has passed.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use crate::protocol::Motion;
use crate::{Controller, Controllers, Link, MoveState, SerialPort, Snapshot};
use brick_camera::{Cameras, Setting};
use brick_project::{Axis, AxisKind, Motor, ShotMoco};

/// The camera's focus choice nearest `focus`, a share of its range in
/// percent (MC2). Only webcams set their focus to a position, and they name
/// their choices as percentages (CT1).
pub fn focus_choice(choices: &[String], focus: f32) -> Option<&str> {
    choices
        .iter()
        .filter_map(|label| Some((label.as_str(), (percent(label)? - focus).abs())))
        .min_by(|(_, a), (_, b)| a.total_cmp(b))
        .map(|(label, _)| label)
}

/// Where the camera's focus choice `label` lies in its range, in percent:
/// the reverse of [`focus_choice`].
pub fn choice_focus(label: &str) -> Option<f32> {
    percent(label).map(|share| share.clamp(0.0, 100.0))
}

/// The camera's focus choice `by` percent from `now`, or the nearest to that
/// beyond `now`, so a step smaller than the choices are apart still moves
/// (MC10). `None` with no choice farther that way.
pub fn focus_step(choices: &[String], now: f32, by: f32) -> Option<&str> {
    choices
        .iter()
        .filter_map(|label| Some((label.as_str(), percent(label)? - now)))
        .filter(|(_, away)| away * by > 0.0)
        .min_by(|(_, a), (_, b)| (a - by).abs().total_cmp(&(b - by).abs()))
        .map(|(label, _)| label)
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
    /// When the camera took it, or `None` when the axis was there already.
    sent: Option<Instant>,
    /// The camera's request, until it answers.
    request: Option<u64>,
    /// Why the camera refused it, which is not sent again until asked
    /// (MC9).
    refused: Option<String>,
    /// How long the axis takes to settle once there.
    settle: Duration,
}

/// Where the rig last sent one controller's motors, all in one move of it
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
/// controllers its motors are on, known by their names (MC9).
#[derive(Default)]
pub struct Rig {
    /// Each focus axis's last position, by id.
    targets: BTreeMap<u32, Target>,
    /// Where each controller's motors were last sent, by its name.
    motors: BTreeMap<String, Motors>,
    /// The frame the rig was last sent to, one based.
    frame: Option<u32>,
    /// Whether the user stopped it, until it is next sent somewhere.
    stopped: bool,
    /// Whether an emergency stop holds every controller still, until the
    /// user resumes (MC16).
    emergency: bool,
    /// The axes moved by hand and not keyed since, by id, which changing
    /// other keys leaves where they were put (MC18).
    by_hand: BTreeSet<u32>,
    /// The keyed axes left out of the last [`Rig::follow_keys`], by id.
    left_out: Vec<u32>,
    controllers: Controllers,
}

impl Rig {
    /// Looks through the USB serial ports for controllers while `looking`,
    /// passing over those of `skip`, the DMX devices' ports; when not looking,
    /// every controller is let go (MC9). What is plugged in may move, and
    /// opening its port can start its board again.
    pub fn scan(&mut self, looking: bool, skip: impl Fn(&SerialPort) -> bool) {
        self.controllers.scan(looking, skip);
        // One plugged in since the emergency stop is held too.
        if self.emergency {
            for controller in self.controllers.all().filter(|c| !c.emergency()) {
                controller.emergency_stop();
            }
        }
    }

    /// Stops every motor of every controller at once, without slowing, and
    /// lets nothing move them until [`Rig::resume`] (MC16).
    pub fn emergency_stop(&mut self) {
        self.emergency = true;
        for controller in self.controllers.all() {
            controller.emergency_stop();
        }
        self.forget();
        self.stopped = true;
    }

    /// Lets the rig be moved again after an emergency stop. A move given up
    /// for it goes only once the user asks for one (MC9).
    pub fn resume(&mut self) {
        self.emergency = false;
        for controller in self.controllers.all() {
            controller.release();
        }
    }

    /// Whether an emergency stop holds the rig still.
    pub fn emergency(&self) -> bool {
        self.emergency
    }

    /// Stops every controller for the user, who wants nothing to move until
    /// they ask for it: the rig is sent nowhere until then (MC9).
    pub fn stop(&mut self) {
        for controller in self.controllers.all() {
            controller.stop();
        }
        self.forget();
        self.stopped = true;
    }

    /// Whether the user stopped the rig and it was sent nowhere since.
    pub fn stopped(&self) -> bool {
        self.stopped
    }

    /// A rig with `controller`, as a test's simulated one.
    #[cfg(any(test, feature = "simulator"))]
    pub fn with_controller(controller: Controller) -> Rig {
        let mut rig = Rig::default();
        rig.controllers.adopt(controller);
        rig
    }

    pub fn controllers(&self) -> &Controllers {
        &self.controllers
    }

    pub fn controllers_mut(&mut self) -> &mut Controllers {
        &mut self.controllers
    }

    /// The connected controller named `name`, or why there is none to
    /// drive: no name is picked, none is connected by that name, or more
    /// than one is (MC9).
    pub fn controller(&self, name: &str) -> Result<&Controller, String> {
        if name.is_empty() {
            return Err(t!("moco-error-no-controller"));
        }
        match self.controllers.count_named(name) {
            0 => Err(t!("moco-error-controller-missing", name = name)),
            1 => self
                .controllers
                .named(name)
                .ok_or_else(|| t!("moco-error-controller-missing", name = name)),
            _ => Err(t!("moco-error-controller-twice", name = name)),
        }
    }

    /// What is known now of the controller `motor` is on, if it is
    /// connected.
    pub fn snapshot(&self, motor: &Motor) -> Option<Snapshot> {
        self.controller(&motor.controller)
            .ok()
            .map(Controller::snapshot)
    }

    /// Errors from the controllers not taken yet.
    pub fn errors(&self) -> Vec<String> {
        self.controllers.errors()
    }

    /// Whether the rig can move `axis` now: a camera that sets its focus,
    /// or a connected controller with the motor ready (MC2, MC10).
    pub fn reachable(&self, axis: &Axis, cameras: &Cameras) -> bool {
        match axis.kind {
            AxisKind::Focus => focus_choices(cameras).is_some(),
            AxisKind::Motor => axis.motor.as_ref().is_some_and(|motor| {
                self.snapshot(motor).is_some_and(|snapshot| {
                    snapshot.link == Link::Connected
                        && snapshot
                            .axes
                            .get(&motor.axis)
                            .is_some_and(|config| config.ready)
                })
            }),
        }
    }

    /// Where `axis` is now, if it says.
    pub fn current(&self, axis: &Axis, cameras: &Cameras) -> Option<f32> {
        match axis.kind {
            AxisKind::Focus => {
                focus_choices(cameras)?;
                choice_focus(cameras.settings().get(Setting::Focus)?)
            }
            AxisKind::Motor => {
                let motor = axis.motor.as_ref()?;
                let at = *self.snapshot(motor)?.positions.get(&motor.axis)?;
                // Within a float's whole steps (MC10).
                Some(at as f32)
            }
        }
    }

    /// Lets moves that failed, or that no controller was there for, be sent
    /// again, as when the user asks for one (MC9).
    pub fn retry(&mut self) {
        self.stopped = false;
        let failed: Vec<String> = self
            .motors
            .iter()
            .filter(|(name, motors)| self.why_blocked(name, motors).is_some())
            .map(|(name, _)| name.clone())
            .collect();
        for name in failed {
            self.motors.remove(&name);
        }
        self.targets.retain(|_, target| target.refused.is_none());
    }

    /// Notes that the camera refused the change `request`, for the reason
    /// `why`. False if the rig did not ask for it.
    pub fn refuse(&mut self, request: u64, why: &str) -> bool {
        let target = self
            .targets
            .values_mut()
            .find(|target| target.request == Some(request));
        if let Some(target) = target {
            target.request = None;
            target.refused = Some(why.to_owned());
            return true;
        }
        false
    }

    /// Notes what the camera has answered since the last frame: an axis has
    /// its time to settle from then on (MC5).
    pub fn follow(&mut self, cameras: &Cameras) {
        for target in self.targets.values_mut() {
            if target.request.is_some_and(|r| !cameras.is_set_pending(r)) {
                target.request = None;
                target.sent = Some(Instant::now());
            }
        }
    }

    /// Why the rig cannot get where it was last sent, if it cannot: the
    /// camera refused the focus, or a controller is not connected, or
    /// refused or stopped the move (MC9).
    pub fn blocked(&self) -> Option<String> {
        let refused = self.targets.values().find_map(|t| t.refused.clone());
        refused.or_else(|| {
            self.motors
                .iter()
                .find_map(|(name, motors)| self.why_blocked(name, motors))
        })
    }

    /// Why one controller's motors cannot get where they were sent.
    fn why_blocked(&self, name: &str, motors: &Motors) -> Option<String> {
        match &motors.sent {
            Sent::Unreachable => Some(match self.controller(name) {
                Ok(_) => t!("moco-error-not-connected"),
                Err(why) => why,
            }),
            Sent::Failed(why) => Some(why.clone()),
            // One found again since knows nothing of the move, so the rig is
            // not known to be there.
            Sent::Move(id) => match self.controller(name).map(|c| c.move_state(*id)) {
                Err(why) | Ok(Some(MoveState::Failed(why))) => Some(why),
                Ok(None) => Some(t!("moco-error-stopped")),
                Ok(Some(_)) => None,
            },
            Sent::There => self.controller(name).err(),
        }
    }

    /// Sends the motors of the controller named `name` to `targets` in one
    /// move, unless they are there or on their way already (MC10).
    fn move_motors(&mut self, name: &str, targets: BTreeMap<u8, i64>, settle: Duration) {
        let snapshot = self.controller(name).ok().map(Controller::snapshot);
        let connected = snapshot.as_ref().is_some_and(|s| s.link == Link::Connected);
        let there = connected
            && snapshot.as_ref().is_some_and(|s| {
                targets
                    .iter()
                    .all(|(axis, at)| s.positions.get(axis) == Some(at))
            });
        let state = |motors: &Motors| match motors.sent {
            Sent::Move(id) => self.controller(name).ok().and_then(|c| c.move_state(id)),
            _ => None,
        };
        // Kept as it is, with what it found out since, or sent again.
        let keep = self
            .motors
            .get(name)
            .filter(|motors| motors.targets == targets)
            .and_then(|motors| match &motors.sent {
                // Still going, or there and not moved since.
                Sent::Move(_) => match state(motors) {
                    Some(MoveState::Waiting | MoveState::Running { .. }) => Some(None),
                    Some(MoveState::Done(_)) => there.then_some(None),
                    Some(MoveState::Failed(why)) => Some(Some(Sent::Failed(why))),
                    None => None,
                },
                Sent::There => there.then_some(None),
                Sent::Failed(_) => Some(None),
                Sent::Unreachable => (!connected).then_some(None),
            });
        if let Some(found) = keep
            && let Some(motors) = self.motors.get_mut(name)
        {
            motors.settle = settle;
            if let Some(sent) = found {
                motors.sent = sent;
            }
            return;
        }
        let sent = if there {
            Sent::There
        } else if let Some(controller) = connected
            .then(|| self.controllers.named_mut(name))
            .flatten()
        {
            Sent::Move(controller.move_to(targets.clone()))
        } else {
            Sent::Unreachable
        };
        self.motors.insert(
            name.to_owned(),
            Motors {
                targets,
                settle,
                sent,
            },
        );
    }

    /// Sends every axis of `axes` that `moco` keys and the camera can move
    /// to its position on `frame`, one based; an axis already there is not
    /// sent again. Axes without keys, or disabled, are left where they are
    /// (MC4, MC30).
    pub fn move_to(&mut self, cameras: &mut Cameras, axes: &[Axis], moco: &ShotMoco, frame: u32) {
        self.frame = Some(frame);
        self.stopped = false;
        self.by_hand.clear();
        self.left_out.clear();
        self.targets
            .retain(|id, _| axes.iter().any(|a| a.id == *id));
        // Each controller's motors, and how long its slowest settles.
        let mut motors: BTreeMap<String, (BTreeMap<u8, i64>, Duration)> = BTreeMap::new();
        for axis in axes {
            let Some(value) = axis.sent_to(moco, frame) else {
                self.targets.remove(&axis.id);
                continue;
            };
            let settle = Duration::from_secs_f32(axis.settle.max(0.0));
            match axis.kind {
                AxisKind::Motor => {
                    if let Some(motor) = &axis.motor {
                        let (targets, slowest) =
                            motors.entry(motor.controller.clone()).or_default();
                        // Keys are whole steps within a float's (MC10).
                        targets.insert(motor.axis, axis.clamp(value) as i64);
                        *slowest = (*slowest).max(settle);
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
                        Some(target)
                            if target.label == label && (at || target.refused.is_some()) =>
                        {
                            target.settle = settle;
                        }
                        // There without being sent, as a camera opens.
                        None if at => {
                            self.targets.insert(
                                axis.id,
                                Target {
                                    label,
                                    sent: None,
                                    request: None,
                                    refused: None,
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
                                    refused: None,
                                    settle,
                                },
                            );
                        }
                    }
                }
            }
        }
        // Controllers no longer keyed are left where they are.
        self.motors.retain(|name, _| motors.contains_key(name));
        for (name, (targets, settle)) in motors {
            self.move_motors(&name, targets, settle);
        }
    }

    /// Sends the rig to `frame` as its keys are changed, as [`Rig::move_to`]
    /// does, but leaves out what the user has not asked to move or that
    /// would be refused: axes moved by hand and not keyed since, motors that
    /// cannot be moved now, and those keyed past their soft limits (MC18).
    pub fn follow_keys(
        &mut self,
        cameras: &mut Cameras,
        axes: &[Axis],
        moco: &ShotMoco,
        frame: u32,
    ) {
        let mut left_out = Vec::new();
        let mut sent = Vec::new();
        for axis in axes {
            let Some(value) = axis.sent_to(moco, frame) else {
                continue;
            };
            let by_hand = self.by_hand.contains(&axis.id);
            if !by_hand && self.takes(axis, value, cameras) {
                sent.push(axis.clone());
            } else if by_hand || axis.kind == AxisKind::Motor {
                // A focus the camera cannot set is passed over, as
                // `move_to` does.
                left_out.push(axis.id);
            }
        }
        if sent.is_empty() {
            return;
        }
        let by_hand = std::mem::take(&mut self.by_hand);
        self.move_to(cameras, &sent, moco, frame);
        self.by_hand = by_hand;
        self.left_out = left_out;
    }

    /// Whether `axis` can be sent to `value` now, within a motor's limits.
    fn takes(&self, axis: &Axis, value: f32, cameras: &Cameras) -> bool {
        let limits = axis.motor.as_ref().and_then(|motor| {
            let snapshot = self.snapshot(motor)?;
            let config = snapshot.axes.get(&motor.axis)?;
            Some(config.min..=config.max)
        });
        self.reachable(axis, cameras)
            && limits.is_none_or(|limits| limits.contains(&(axis.clamp(value) as i64)))
    }

    /// The keyed axes the rig left where they are when it last followed the
    /// keys, by id.
    pub fn left_out(&self) -> &[u32] {
        &self.left_out
    }

    /// Notes that `axis` is moved by hand, so the rig is no longer where it
    /// was sent, and the axis is left there until it is keyed or the whole
    /// rig is sent somewhere (MC18).
    pub fn moved_by_hand(&mut self, axis: u32) {
        self.forget();
        self.by_hand.insert(axis);
    }

    /// Notes that `axis` follows its keys again.
    pub fn keyed(&mut self, axis: u32) {
        self.by_hand.remove(&axis);
    }

    /// Whether the camera or a controller is still getting somewhere. Unlike
    /// [`Rig::settled`], the time to settle does not count.
    pub fn under_way(&self) -> bool {
        self.targets.values().any(|t| t.request.is_some())
            || self.motors.iter().any(|(name, motors)| {
                let Sent::Move(id) = motors.sent else {
                    return false;
                };
                let state = self.controller(name).ok().and_then(|c| c.move_state(id));
                matches!(state, Some(MoveState::Waiting | MoveState::Running { .. }))
            })
            || self
                .controllers
                .all()
                .any(|c| c.snapshot().motion != Motion::Idle)
    }

    /// The frame the rig was last sent to, one based.
    pub fn frame(&self) -> Option<u32> {
        self.frame
    }

    /// Whether every axis sent is in position: the camera or the
    /// controller got it there, and the axis has had its time to settle
    /// (MC5).
    pub fn settled(&self) -> bool {
        !matches!(self.status(), Status::Moving { .. } | Status::Blocked)
    }

    /// Where the rig is: idle, moving for about how long yet, or in
    /// position.
    pub fn status(&self) -> Status {
        if self.frame.is_none() {
            return Status::Idle;
        }
        let mut left = Duration::ZERO;
        let mut total = Duration::ZERO;
        let mut moving = false;
        for target in self.targets.values() {
            let since = target.sent.map_or(target.settle, |sent| sent.elapsed());
            // Its time to settle starts once the camera answers (MC5).
            if target.request.is_some() {
                moving = true;
                left = left.max(target.settle);
                total = total.max(target.settle);
            } else if since < target.settle {
                moving = true;
                left = left.max(target.settle.saturating_sub(since));
                total = total.max(target.settle);
            }
        }
        if self.blocked().is_some() {
            return Status::Blocked;
        }
        for (name, motors) in &self.motors {
            if let Sent::Move(id) = motors.sent {
                let state = self.controller(name).ok().and_then(|c| c.move_state(id));
                let now = Instant::now();
                // Under way until it says it arrived, however long that was
                // to take.
                moving |= matches!(state, Some(MoveState::Waiting | MoveState::Running { .. }));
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
                    // It failed since `blocked` looked.
                    Some(MoveState::Failed(_)) | None => return Status::Blocked,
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

    /// Whether a motor of any connected controller is away from its Home, or
    /// still moving (MC21). One without a Home its limits let it reach has
    /// nowhere to go, so it does not count.
    pub fn away(&self) -> bool {
        self.controllers
            .all()
            .any(|c| way_home(&c.snapshot()).is_some())
    }

    /// Sends every motor that is away to its Home (MC21). Returns the moves,
    /// each by its controller's port and its id.
    pub fn go_home(&mut self) -> Vec<(String, u64)> {
        self.forget_project();
        self.controllers
            .all_mut()
            .filter_map(|controller| {
                let homes = way_home(&controller.snapshot())?;
                let id = controller.move_to(homes);
                Some((controller.port().to_owned(), id))
            })
            .collect()
    }

    /// Whether every one of `moves` arrived, or why one cannot.
    pub fn arrived(&self, moves: &[(String, u64)]) -> Result<bool, String> {
        let mut arrived = true;
        for (port, id) in moves {
            let controller = self.controllers.on_port(port);
            match controller.and_then(|c| c.move_state(*id)) {
                Some(MoveState::Done(_)) => {}
                Some(MoveState::Waiting | MoveState::Running { .. }) => arrived = false,
                Some(MoveState::Failed(why)) => return Err(why),
                None => return Err(t!("moco-error-not-connected")),
            }
        }
        Ok(arrived)
    }

    /// Forgets where the rig was sent, as when the camera changes. The
    /// motors are found where they are when next sent.
    pub fn forget(&mut self) {
        self.targets.clear();
        self.motors.clear();
        self.left_out.clear();
        self.frame = None;
    }

    /// Forgets everything of the project closed, whose axes' ids another
    /// project uses for its own.
    pub fn forget_project(&mut self) {
        self.forget();
        self.by_hand.clear();
    }
}

/// Where a controller's motors go to be home, if any is away or moving
/// (MC21).
fn way_home(snapshot: &Snapshot) -> Option<BTreeMap<u8, i64>> {
    if snapshot.link != Link::Connected {
        return None;
    }
    let homes: BTreeMap<u8, i64> = snapshot
        .home
        .iter()
        .filter(|(axis, at)| {
            snapshot.positions.contains_key(axis)
                && snapshot
                    .axes
                    .get(axis)
                    .is_some_and(|c| c.ready && (c.min..=c.max).contains(at))
        })
        .map(|(axis, at)| (*axis, *at))
        .collect();
    let moving = snapshot.motion != Motion::Idle;
    let away = homes
        .iter()
        .any(|(axis, at)| moving || snapshot.positions.get(axis) != Some(at));
    away.then_some(homes)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    fn labels(labels: &[&str]) -> Vec<String> {
        labels.iter().map(|l| (*l).to_owned()).collect()
    }

    #[test]
    fn a_focus_step_always_reaches_another_choice() {
        let choices: Vec<String> = [0, 5, 10, 20, 100].map(|c| format!("{c}%")).into();
        assert_eq!(focus_step(&choices, 5.0, 1.0), Some("10%"));
        assert_eq!(focus_step(&choices, 5.0, 14.0), Some("20%"));
        assert_eq!(focus_step(&choices, 20.0, -10.0), Some("10%"));
        assert_eq!(focus_step(&choices, 100.0, 1.0), None);
    }

    #[test]
    fn a_keyed_focus_is_sent_as_the_cameras_nearest_choice() {
        // A webcam's focus, in steps of its range (CT1).
        let webcam = labels(&["0%", "5%", "10%", "15%", "20%"]);
        assert_eq!(focus_choice(&webcam, 0.0), Some("0%"));
        assert_eq!(focus_choice(&webcam, 7.0), Some("5%"));
        assert_eq!(focus_choice(&webcam, 8.0), Some("10%"));
        assert_eq!(focus_choice(&webcam, 90.0), Some("20%"));
        assert_eq!(choice_focus("15%"), Some(15.0));
        assert_eq!(focus_choice(&[], 50.0), None);
    }

    #[test]
    fn a_rig_sent_nowhere_is_idle() {
        let rig = Rig::default();
        assert_eq!(rig.status(), Status::Idle);
        assert!(rig.settled());
    }

    /// The name the simulated controller is given.
    const SIMULATOR: &str = "sim";

    /// A motor of the simulated controller, with no time to settle.
    fn motor(id: u32, number: u8) -> Axis {
        Axis {
            id,
            settle: 0.0,
            motor: Some(Motor::new(SIMULATOR, number)),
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

    fn wait(rig: &Rig, what: &str, done: impl Fn(&Rig) -> bool) {
        let started = Instant::now();
        while !done(rig) {
            assert!(
                started.elapsed() < Duration::from_secs(10),
                "waited for {what}: {:?}",
                rig.status()
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn motors_go_where_the_keys_put_them_and_settle() {
        let Some(controller) = crate::simulator::controller() else {
            return;
        };
        let mut cameras = Cameras::new(Arc::new(|| {}), None, Vec::new());
        let mut rig = Rig::with_controller(controller);
        wait(&rig, "the controller", |r| {
            r.controllers().all().all(Controller::connected)
        });
        // Unnamed, its motors cannot be told from another's.
        let axes = [motor(1, 2)];
        assert!(!rig.reachable(&axes[0], &cameras));
        let port = rig.controllers().all().next().unwrap().port().to_owned();
        let setup = rig
            .controllers_mut()
            .on_port_mut(&port)
            .unwrap()
            .setup(vec![format!("config name={SIMULATOR}")]);
        wait(&rig, "the name", |r| {
            r.controller(SIMULATOR).is_ok()
                && r.controllers().on_port(&port).unwrap().setup_state(setup)
                    == Some(crate::SetupState::Done)
        });
        let mut axes = vec![motor(1, 2)];
        axes[0].settle = 0.2;
        assert!(rig.reachable(&axes[0], &cameras));
        let moco = keyed(1, &[(1, 0.0), (11, 1000.0)]);
        rig.move_to(&mut cameras, &axes, &moco, 6);
        assert!(matches!(rig.status(), Status::Moving { .. }));
        wait(&rig, "the rig to settle", Rig::settled);
        assert_eq!(rig.current(&axes[0], &cameras), Some(500.0));
        // Sent there again, it is there already: nothing moves.
        rig.move_to(&mut cameras, &axes, &moco, 6);
        assert_eq!(rig.status(), Status::InPosition);
        // Past its limit, the controller refuses it, and the rig says so
        // rather than wait.
        let far = keyed(1, &[(1, 15_000_000.0)]);
        axes[0].motor = Some(Motor {
            controller: SIMULATOR.into(),
            axis: 2,
            min: 0.0,
            max: 15_000_000.0,
        });
        rig.controller(SIMULATOR)
            .unwrap()
            .set_positions(BTreeMap::from([(2, 0)]));
        rig.move_to(&mut cameras, &axes, &far, 1);
        wait(&rig, "the refusal", |r| r.blocked().is_some());
        assert_eq!(rig.status(), Status::Blocked);
        assert!(!rig.settled());
    }

    #[test]
    fn two_controllers_by_one_name_cannot_be_told_apart() {
        let (Some(first), Some(second)) = (
            crate::simulator::controller(),
            crate::simulator::controller(),
        ) else {
            return;
        };
        let cameras = Cameras::new(Arc::new(|| {}), None, Vec::new());
        let mut rig = Rig::with_controller(first);
        rig.controllers_mut().adopt(second);
        wait(&rig, "the controllers", |r| {
            r.controllers().all().filter(|c| c.connected()).count() == 2
        });
        for controller in rig.controllers_mut().all_mut() {
            controller.setup(vec![format!("config name={SIMULATOR}")]);
        }
        wait(&rig, "the names", |r| {
            r.controllers().count_named(SIMULATOR) == 2
        });
        let axis = motor(1, 1);
        assert!(!rig.reachable(&axis, &cameras));
        let why = rig.controller(SIMULATOR).err().unwrap();
        assert_eq!(why, t!("moco-error-controller-twice", name = SIMULATOR));
        // Neither is moved, as either could be the wrong one.
        let mut cameras = cameras;
        rig.move_to(&mut cameras, &[axis], &keyed(1, &[(1, 400.0)]), 1);
        assert_eq!(rig.blocked(), Some(why));
        std::thread::sleep(Duration::from_millis(300));
        for controller in rig.controllers().all() {
            assert_eq!(controller.snapshot().positions[&1], 0);
        }
    }

    /// MC10: the motors of each controller go to their own keys, and the rig
    /// is in position once the last of them is.
    #[test]
    fn each_controllers_motors_go_to_their_own_keys() {
        let (Some(first), Some(second)) = (
            crate::simulator::controller(),
            crate::simulator::controller(),
        ) else {
            return;
        };
        let mut cameras = Cameras::new(Arc::new(|| {}), None, Vec::new());
        let mut rig = Rig::with_controller(first);
        rig.controllers_mut().adopt(second);
        wait(&rig, "the controllers", |r| {
            r.controllers().all().filter(|c| c.connected()).count() == 2
        });
        for (controller, name) in rig.controllers_mut().all_mut().zip(["pan", "slide"]) {
            controller.setup(vec![format!("config name={name}")]);
        }
        wait(&rig, "the names", |r| {
            r.controller("pan").is_ok() && r.controller("slide").is_ok()
        });
        let axis = |id, controller: &str, number| Axis {
            motor: Some(Motor::new(controller, number)),
            ..motor(id, number)
        };
        let axes = [
            axis(1, "pan", 1),
            axis(2, "pan", 3),
            axis(3, "slide", 1),
            axis(4, "slide", 2),
        ];
        let mut moco = keyed(1, &[(1, 300.0)]);
        for (id, value) in [(2, -200.0), (3, 500.0)] {
            moco.set_key(id, keyed(id, &[(1, value)]).keys(id)[0]);
        }
        rig.move_to(&mut cameras, &axes, &moco, 1);
        wait(&rig, "the rig to settle", Rig::settled);
        let at: Vec<_> = axes.iter().map(|a| rig.current(a, &cameras)).collect();
        // The last has no key, so it is left where it is.
        assert_eq!(at, [Some(300.0), Some(-200.0), Some(500.0), Some(0.0)]);
    }

    #[test]
    fn motors_without_a_controller_cannot_get_there() {
        let mut cameras = Cameras::new(Arc::new(|| {}), None, Vec::new());
        let mut rig = Rig::default();
        let axes = [motor(1, 1)];
        assert!(!rig.reachable(&axes[0], &cameras));
        rig.move_to(&mut cameras, &axes, &keyed(1, &[(1, 10.0)]), 1);
        assert_eq!(rig.status(), Status::Blocked);
        assert!(rig.blocked().is_some());
        // Without keys, the motor is left where it is.
        rig.move_to(&mut cameras, &axes, &ShotMoco::default(), 1);
        assert_eq!(rig.status(), Status::InPosition);
    }

    fn named() -> Option<Rig> {
        let mut rig = Rig::with_controller(crate::simulator::controller()?);
        wait(&rig, "the controller", |r| {
            r.controllers().all().all(Controller::connected)
        });
        let controller = rig.controllers_mut().all_mut().next()?;
        controller.setup(vec![format!("config name={SIMULATOR}")]);
        wait(&rig, "the name", |r| r.controller(SIMULATOR).is_ok());
        Some(rig)
    }

    /// MC5: an axis with no time to settle is still not in position before
    /// its motor says it arrived, however short the move was to be.
    #[test]
    fn a_motor_without_settle_time_is_waited_for() {
        let Some(mut rig) = named() else {
            return;
        };
        let mut cameras = Cameras::new(Arc::new(|| {}), None, Vec::new());
        let axes = [motor(1, 2)];
        rig.move_to(&mut cameras, &axes, &keyed(1, &[(1, 300.0)]), 1);
        assert!(matches!(rig.status(), Status::Moving { .. }));
        wait(&rig, "the rig to settle", Rig::settled);
        assert_eq!(rig.current(&axes[0], &cameras), Some(300.0));
    }

    /// MC9: a rig whose controller is gone is not in position, wherever it
    /// was, and says why.
    #[test]
    fn a_rig_whose_controller_is_gone_is_not_in_position() {
        let Some(mut rig) = named() else {
            return;
        };
        let mut cameras = Cameras::new(Arc::new(|| {}), None, Vec::new());
        let axes = [motor(1, 2)];
        // There already, so nothing is sent.
        let moco = keyed(1, &[(1, 0.0), (2, 200.0)]);
        rig.move_to(&mut cameras, &axes, &moco, 1);
        assert_eq!(rig.status(), Status::InPosition);
        rig.controllers_mut().close(Duration::from_secs(5));
        let missing = t!("moco-error-controller-missing", name = SIMULATOR);
        assert_eq!(rig.status(), Status::Blocked);
        assert_eq!(rig.blocked(), Some(missing.clone()));

        // As after a move that arrived.
        let Some(mut rig) = named() else {
            return;
        };
        rig.move_to(&mut cameras, &axes, &moco, 2);
        wait(&rig, "the rig to settle", Rig::settled);
        rig.controllers_mut().close(Duration::from_secs(5));
        assert_eq!(rig.blocked(), Some(missing));

        // One found again under its name knows nothing of that move.
        let Some(again) = named() else {
            return;
        };
        rig.controllers = again.controllers;
        assert_eq!(rig.status(), Status::Blocked);
        // Asked for again, it goes.
        rig.retry();
        rig.move_to(&mut cameras, &axes, &moco, 2);
        assert!(matches!(rig.status(), Status::Moving { .. }));
        wait(&rig, "the rig to settle", Rig::settled);
        assert_eq!(rig.current(&axes[0], &cameras), Some(200.0));
    }

    /// MC18: the rig follows its keys but for an axis moved by hand, until
    /// that one is keyed, and a motor keyed past its limits, which is not
    /// asked for only to be refused.
    #[test]
    fn following_the_keys_leaves_what_was_moved_by_hand() {
        let Some(mut rig) = named() else {
            return;
        };
        let mut cameras = Cameras::new(Arc::new(|| {}), None, Vec::new());
        let axes = [motor(1, 1), motor(2, 2)];
        let mut moco = keyed(1, &[(1, 200.0)]);
        moco.set_key(2, keyed(2, &[(1, 300.0)]).keys(2)[0]);
        rig.moved_by_hand(2);
        rig.follow_keys(&mut cameras, &axes, &moco, 1);
        assert!(rig.under_way());
        wait(&rig, "the rig to settle", |r| r.settled() && !r.under_way());
        assert_eq!(rig.current(&axes[0], &cameras), Some(200.0));
        assert_eq!(rig.current(&axes[1], &cameras), Some(0.0));
        assert_eq!(rig.left_out(), [2]);

        rig.keyed(2);
        rig.follow_keys(&mut cameras, &axes, &moco, 1);
        wait(&rig, "the other axis", |r| r.settled() && !r.under_way());
        assert_eq!(rig.current(&axes[1], &cameras), Some(300.0));
        assert!(rig.left_out().is_empty());

        let port = rig.controllers().all().next().unwrap().port().to_owned();
        let controller = rig.controllers_mut().on_port_mut(&port).unwrap();
        let id = controller.setup(vec!["config 2 max=400".into()]);
        wait(&rig, "the limit", |r| {
            r.controllers().on_port(&port).unwrap().setup_state(id) == Some(crate::SetupState::Done)
        });
        moco.set_key(1, keyed(1, &[(1, 250.0)]).keys(1)[0]);
        moco.set_key(2, keyed(2, &[(1, 500.0)]).keys(2)[0]);
        rig.follow_keys(&mut cameras, &axes, &moco, 1);
        wait(&rig, "the axis within its limits", |r| {
            r.settled() && !r.under_way()
        });
        assert_eq!(rig.current(&axes[0], &cameras), Some(250.0));
        assert_eq!(rig.current(&axes[1], &cameras), Some(300.0));
        assert_eq!(rig.left_out(), [2]);
        assert!(rig.errors().is_empty());

        // Sent somewhere as a whole, nothing is left by hand.
        rig.moved_by_hand(1);
        moco.set_key(2, keyed(2, &[(1, 100.0)]).keys(2)[0]);
        rig.move_to(&mut cameras, &axes, &moco, 1);
        wait(&rig, "the whole rig", Rig::settled);
        assert_eq!(rig.current(&axes[1], &cameras), Some(100.0));
    }

    /// MC30: a disabled axis is left where it is, however the rig is sent,
    /// and one whose controller is missing holds nothing up.
    #[test]
    fn a_disabled_axis_is_left_where_it_is() {
        let Some(mut rig) = named() else {
            return;
        };
        let mut cameras = Cameras::new(Arc::new(|| {}), None, Vec::new());
        let mut axes = [motor(1, 1), motor(2, 2), motor(3, 1)];
        axes[2].motor = Some(Motor::new("gone", 1));
        axes[1].disabled = true;
        axes[2].disabled = true;
        let mut moco = keyed(1, &[(1, 200.0), (2, 300.0)]);
        moco.set_key(2, keyed(2, &[(1, 300.0)]).keys(2)[0]);
        moco.set_key(3, keyed(3, &[(1, 300.0)]).keys(3)[0]);
        rig.move_to(&mut cameras, &axes, &moco, 1);
        assert_eq!(rig.blocked(), None);
        wait(&rig, "the rig to settle", Rig::settled);
        rig.follow_keys(&mut cameras, &axes, &moco, 2);
        wait(&rig, "the rig to follow", |r| r.settled() && !r.under_way());
        assert!(rig.left_out().is_empty());
        assert_eq!(rig.current(&axes[0], &cameras), Some(300.0));
        assert_eq!(rig.current(&axes[1], &cameras), Some(0.0));

        axes[1].disabled = false;
        rig.move_to(&mut cameras, &axes, &moco, 2);
        wait(&rig, "the axis enabled", Rig::settled);
        assert_eq!(rig.current(&axes[1], &cameras), Some(300.0));
    }

    /// MC9: a controller that was not there holds nothing up once the user
    /// asks again.
    #[test]
    fn a_missing_controller_is_looked_for_again_once_asked_for() {
        let mut cameras = Cameras::new(Arc::new(|| {}), None, Vec::new());
        let mut rig = Rig::default();
        let axes = [motor(1, 2)];
        let moco = keyed(1, &[(1, 800.0)]);
        rig.move_to(&mut cameras, &axes, &moco, 1);
        assert!(rig.blocked().is_some());
        rig.retry();
        assert_eq!(rig.blocked(), None);
        // Still not there, it says so again.
        rig.move_to(&mut cameras, &axes, &moco, 1);
        assert_eq!(rig.status(), Status::Blocked);
    }

    /// MC9: a refused move is sent again the first time the user asks, even
    /// when nothing looked at the rig since it was refused.
    #[test]
    fn a_refused_move_is_sent_again_once_asked_for() {
        let Some(mut rig) = named() else {
            return;
        };
        let mut cameras = Cameras::new(Arc::new(|| {}), None, Vec::new());
        let axes = [motor(1, 2)];
        let moco = keyed(1, &[(1, 200.0)]);
        let port = rig.controllers().all().next().unwrap().port().to_owned();
        let limit = |rig: &mut Rig, max: i32| {
            let controller = rig.controllers_mut().on_port_mut(&port).unwrap();
            let id = controller.setup(vec![format!("config 2 max={max}")]);
            wait(rig, "the limit", |r| {
                r.controllers().on_port(&port).unwrap().setup_state(id)
                    == Some(crate::SetupState::Done)
            });
        };
        limit(&mut rig, 100);
        rig.move_to(&mut cameras, &axes, &moco, 1);
        wait(&rig, "the refusal", |r| r.blocked().is_some());
        limit(&mut rig, 1000);
        rig.retry();
        rig.move_to(&mut cameras, &axes, &moco, 1);
        wait(&rig, "the rig to settle", Rig::settled);
        assert_eq!(rig.current(&axes[0], &cameras), Some(200.0));
    }
}
