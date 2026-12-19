//! The MOCO rig and how it is keyed on each frame of a shot (MC1-MC4). The
//! rig's axes are the project's, the same in every shot, and saved in
//! `project.conf`; a shot's keys are its own, shared by its takes, and saved
//! in `moco.conf` beside `shot.conf` (P12). An axis is the lens's focus or
//! a motor of a Brick MOCO controller (MC2, MC10).

use std::io;
use std::ops::RangeInclusive;

use serde::{Deserialize, Serialize};

use super::lighting::Fade;
use super::{Error, MOCO_CONF, Project, ShotId, clean_name, disk};

/// The seconds an axis can be given to get into position (MC5).
pub const SETTLE_TIMES: RangeInclusive<f32> = 0.0..=30.0;

/// The positions a motor can be keyed to, in steps: as far as a key, a
/// float, holds every whole step (MC10).
pub const STEPS: RangeInclusive<f32> = -16_000_000.0..=16_000_000.0;

/// The axes of a controller a motor can be (MF2).
pub const MOTORS: RangeInclusive<u8> = 1..=8;

/// What an axis of the rig moves or sets (MC2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AxisKind {
    /// The lens's focus, as a share of the camera's range in percent, from
    /// nearest at 0 to farthest at 100.
    Focus,
    /// A stepper motor of a Brick MOCO controller, such as a slider's or a
    /// pan head's, keyed in steps (MC10).
    Motor,
}

impl AxisKind {
    /// Every kind of axis, as offered.
    pub const ALL: [AxisKind; 2] = [AxisKind::Focus, AxisKind::Motor];

    /// The positions a key of the axis can take, the widest a motor's
    /// lane can be set to for a motor (MC10).
    pub fn range(self) -> RangeInclusive<f32> {
        match self {
            AxisKind::Focus => 0.0..=100.0,
            AxisKind::Motor => STEPS,
        }
    }

    /// How long the axis is given to get into position until the user says
    /// otherwise, in seconds (MC5).
    pub fn default_settle(self) -> f32 {
        match self {
            AxisKind::Focus | AxisKind::Motor => 0.5,
        }
    }

    /// Whether a project can have more than one axis of the kind: one
    /// camera has one focus.
    pub fn single(self) -> bool {
        match self {
            AxisKind::Focus => true,
            AxisKind::Motor => false,
        }
    }

    /// A position within the range offered, in whole steps of it, as a file
    /// edited by hand may not keep it.
    pub fn clamp(self, value: f32) -> f32 {
        let range = self.range();
        if value.is_finite() {
            value.round().clamp(*range.start(), *range.end())
        } else {
            *range.start()
        }
    }
}

/// Which controller's motor an axis is, and the steps its lane runs
/// between (MC10).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Motor {
    /// The name of the controller it is on, which tells it apart from the
    /// others (MC9).
    #[serde(default)]
    pub controller: String,
    /// The controller's axis, numbered from 1 as it numbers them (MF2).
    pub axis: u8,
    /// The lowest and highest positions keyed, in steps, which the lane
    /// runs between.
    pub min: f32,
    pub max: f32,
}

impl Motor {
    /// The axis `axis` of the controller named `controller`, with a lane a
    /// turn of a motor at 1/16 microstepping either way of 0.
    pub fn new(controller: &str, axis: u8) -> Motor {
        Motor {
            controller: controller.to_owned(),
            axis,
            min: -3200.0,
            max: 3200.0,
        }
    }

    /// Whether it is the same motor as `other`: the same axis of the same
    /// controller.
    pub fn same(&self, other: &Motor) -> bool {
        self.axis == other.axis && self.controller == other.controller
    }

    /// Within the axes and steps a controller has, the lane at least a step
    /// tall, as a file edited by hand may not keep it.
    fn tidied(self) -> Motor {
        // A name a controller takes (MF11), or none.
        let controller: String = self
            .controller
            .trim()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
            .take(15)
            .collect();
        let step = |value: f32, or: f32| {
            if value.is_finite() {
                value.round().clamp(*STEPS.start(), *STEPS.end())
            } else {
                or
            }
        };
        let (mut min, mut max) = (step(self.min, -3200.0), step(self.max, 3200.0));
        if min > max {
            std::mem::swap(&mut min, &mut max);
        }
        if min == max {
            if max < *STEPS.end() {
                max += 1.0;
            } else {
                min -= 1.0;
            }
        }
        Motor {
            controller,
            axis: self.axis.clamp(*MOTORS.start(), *MOTORS.end()),
            min,
            max,
        }
    }
}

/// One thing of the rig the MOCO tab keys (MC2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Axis {
    /// Never reused, so a shot's keys stay with their axis when it is
    /// renamed (MC2).
    #[serde(default)]
    pub id: u32,
    pub name: String,
    pub kind: AxisKind,
    /// How long, in seconds, the axis takes to get into position after it
    /// is sent one, before a frame is taken there (MC5).
    pub settle: f32,
    /// The motor, for a motor's axis (MC10).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motor: Option<Motor>,
}

impl Axis {
    /// A new axis of `kind`, named `name`, given its usual time to settle.
    /// A motor's is the first axis of a controller not named yet.
    pub fn new(kind: AxisKind, name: String) -> Axis {
        Axis {
            id: 0,
            name,
            kind,
            settle: kind.default_settle(),
            motor: (kind == AxisKind::Motor).then(|| Motor::new("", *MOTORS.start())),
        }
    }

    /// The positions a key of the axis can take: a focus's 0% to 100%, and
    /// the steps a motor's lane runs between (MC4, MC10).
    pub fn range(&self) -> RangeInclusive<f32> {
        match (self.kind, &self.motor) {
            (AxisKind::Motor, Some(motor)) => motor.min..=motor.max,
            (kind, _) => kind.range(),
        }
    }

    /// Where a key goes when nothing says otherwise: the middle of its
    /// range, in a whole step.
    pub fn middle(&self) -> f32 {
        let range = self.range();
        f32::midpoint(*range.start(), *range.end()).round()
    }

    /// A position within the axis's range, in whole steps of it (MC4).
    pub fn clamp(&self, value: f32) -> f32 {
        let range = self.range();
        if value.is_finite() {
            value.round().clamp(*range.start(), *range.end())
        } else {
            *range.start()
        }
    }

    /// With its time to settle within those offered, and a motor exactly
    /// when it is a motor's.
    fn tidied(mut self) -> Axis {
        self.motor = match self.kind {
            AxisKind::Focus => None,
            AxisKind::Motor => Some(
                self.motor
                    .unwrap_or_else(|| Motor::new("", *MOTORS.start()))
                    .tidied(),
            ),
        };
        self.settle = if self.settle.is_finite() {
            self.settle
                .clamp(*SETTLE_TIMES.start(), *SETTLE_TIMES.end())
        } else {
            self.kind.default_settle()
        };
        self
    }
}

/// Where an axis is from a frame of a shot on (MC4).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MocoKey {
    /// The frame, one based like the X-sheet's rows (AT23).
    pub frame: u32,
    /// Where the axis is, within its kind's range.
    pub value: f32,
    /// How the axis goes from this key to the next.
    #[serde(default, skip_serializing_if = "is_default_fade")]
    pub fade: Fade,
}

fn is_default_fade(fade: &Fade) -> bool {
    *fade == Fade::default()
}

/// The keys of one axis in a shot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MocoTrack {
    /// The axis's id.
    pub axis: u32,
    /// Its keys, in frame order, one a frame at most. A TOML array of
    /// tables.
    #[serde(default)]
    pub keys: Vec<MocoKey>,
}

/// How the rig is keyed on a shot's frames (MC4), saved in `moco.conf`
/// (P12).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ShotMoco {
    /// A track for each axis the shot has keys for. A TOML array of tables.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tracks: Vec<MocoTrack>,
}

impl ShotMoco {
    /// Whether the shot has no keys, so `moco.conf` is left out.
    pub fn is_empty(&self) -> bool {
        self.tracks.iter().all(|track| track.keys.is_empty())
    }

    /// An axis's keys, in frame order.
    pub fn keys(&self, axis: u32) -> &[MocoKey] {
        self.tracks
            .iter()
            .find(|track| track.axis == axis)
            .map_or(&[], |track| &track.keys)
    }

    /// An axis's key on `frame`, if it has one.
    pub fn key(&self, axis: u32, frame: u32) -> Option<&MocoKey> {
        self.keys(axis).iter().find(|key| key.frame == frame)
    }

    /// Puts `key` on its axis's track, in place of a key on that frame.
    pub fn set_key(&mut self, axis: u32, key: MocoKey) {
        let index = self
            .tracks
            .iter()
            .position(|t| t.axis == axis)
            .unwrap_or_else(|| {
                self.tracks.push(MocoTrack {
                    axis,
                    keys: Vec::new(),
                });
                self.tracks.len() - 1
            });
        let track = &mut self.tracks[index];
        track.keys.retain(|k| k.frame != key.frame);
        let at = track.keys.partition_point(|k| k.frame < key.frame);
        track.keys.insert(at, key);
    }

    /// Takes away an axis's key on `frame`. Returns it, if there was one.
    pub fn remove_key(&mut self, axis: u32, frame: u32) -> Option<MocoKey> {
        let track = self.tracks.iter_mut().find(|t| t.axis == axis)?;
        let index = track.keys.iter().position(|k| k.frame == frame)?;
        let key = track.keys.remove(index);
        self.tracks.retain(|t| !t.keys.is_empty());
        Some(key)
    }

    /// Where an axis is on `frame`, one based, or `None` when the shot has
    /// no keys for it, which leaves it where it is (MC4).
    pub fn value(&self, axis: u32, frame: u32) -> Option<f32> {
        value_at(self.keys(axis), frame)
    }

    /// The last frame any axis has a key on, or 0 without keys.
    pub fn last_frame(&self) -> u32 {
        self.tracks
            .iter()
            .filter_map(|track| track.keys.last())
            .map(|key| key.frame)
            .max()
            .unwrap_or(0)
    }

    /// Without the keys of axes the project no longer has (MC2).
    pub fn retain_axes(&mut self, kept: impl Fn(u32) -> bool) {
        self.tracks.retain(|track| kept(track.axis));
    }

    /// Keys in frame order, one a frame and a track an axis at most, from
    /// frame 1 on, in whole steps, as a file edited by hand may not keep
    /// them. Every value is kept to the widest range an axis has; the
    /// project keeps each to its axis's (MC4).
    pub fn tidy(&mut self) {
        let mut tidied: Vec<MocoTrack> = Vec::new();
        for track in std::mem::take(&mut self.tracks) {
            let index = match tidied.iter().position(|t| t.axis == track.axis) {
                Some(index) => index,
                None => {
                    tidied.push(MocoTrack {
                        axis: track.axis,
                        keys: Vec::new(),
                    });
                    tidied.len() - 1
                }
            };
            for key in track.keys {
                if key.frame == 0 || tidied[index].keys.iter().any(|k| k.frame == key.frame) {
                    continue;
                }
                tidied[index].keys.push(MocoKey {
                    value: AxisKind::Motor.clamp(key.value),
                    ..key
                });
            }
            tidied[index].keys.sort_by_key(|key| key.frame);
        }
        tidied.retain(|track| !track.keys.is_empty());
        self.tracks = tidied;
    }
}

/// Where an axis with `keys` in frame order is on `frame`: as its first key
/// before it, as its last after it, and between two keys on the way from one
/// to the other as the first one's fade goes (MC4).
pub fn value_at(keys: &[MocoKey], frame: u32) -> Option<f32> {
    let after = keys.partition_point(|key| key.frame <= frame);
    match (after.checked_sub(1).map(|i| &keys[i]), keys.get(after)) {
        (None, None) => None,
        (None, Some(next)) => Some(next.value),
        (Some(key), None) => Some(key.value),
        (Some(key), Some(next)) => {
            let span = (next.frame - key.frame) as f32;
            let t = (frame - key.frame) as f32 / span;
            Some(key.value + (next.value - key.value) * key.fade.progress(t))
        }
    }
}

impl Project {
    /// The axes of the rig, in the order they were added (MC2).
    pub fn axes(&self) -> &[Axis] {
        &self.axes
    }

    pub fn axis(&self, id: u32) -> Option<&Axis> {
        self.axes.iter().find(|axis| axis.id == id)
    }

    /// Adds an axis to the rig, giving it the next id (MC2). Returns its
    /// id.
    pub fn add_axis(&mut self, axis: Axis) -> super::Result<u32> {
        let mut axis = axis.tidied();
        axis.name = clean_name(&axis.name)?;
        if axis.kind.single() && self.axes.iter().any(|a| a.kind == axis.kind) {
            return Err(Error::Invalid(t!("project-axis-exists")));
        }
        if self.motor_taken(&axis) {
            return Err(Error::Invalid(t!("project-motor-exists")));
        }
        let id = self.next_axis;
        // A project edited by hand may have given out the last id.
        let next = id
            .checked_add(1)
            .filter(|_| self.axes.iter().all(|a| a.id != id))
            .ok_or_else(|| Error::Invalid(t!("project-no-axis-ids")))?;
        axis.id = id;
        self.axes.push(axis);
        self.next_axis = next;
        if let Err(e) = self.save_project_conf() {
            self.axes.pop();
            self.next_axis = id;
            return Err(e);
        }
        Ok(id)
    }

    /// Changes an axis's name or how long it takes to settle (MC2, MC5).
    pub fn set_axis(&mut self, axis: Axis) -> super::Result<()> {
        let mut axis = axis.tidied();
        axis.name = clean_name(&axis.name)?;
        let Some(index) = self.axes.iter().position(|a| a.id == axis.id) else {
            return Err(Error::Invalid(t!("project-no-axis")));
        };
        axis.kind = self.axes[index].kind;
        let axis = axis.tidied();
        if self.motor_taken(&axis) {
            return Err(Error::Invalid(t!("project-motor-exists")));
        }
        if self.axes[index] == axis {
            return Ok(());
        }
        let previous = std::mem::replace(&mut self.axes[index], axis);
        if let Err(e) = self.save_project_conf() {
            self.axes[index] = previous;
            return Err(e);
        }
        Ok(())
    }

    /// Says the controller named `from` is now named `to`, so its motors'
    /// axes stay on it (MC11).
    pub fn rename_controller(&mut self, from: &str, to: &str) -> super::Result<()> {
        if from == to || from.is_empty() {
            return Ok(());
        }
        let previous = self.axes.clone();
        for axis in &mut self.axes {
            if let Some(motor) = &mut axis.motor
                && motor.controller == from
            {
                to.clone_into(&mut motor.controller);
            }
        }
        if self.axes == previous {
            return Ok(());
        }
        // Two motors cannot become one.
        let mut seen: Vec<&Motor> = Vec::new();
        for motor in self.axes.iter().filter_map(|a| a.motor.as_ref()) {
            if seen.iter().any(|m| m.same(motor)) {
                self.axes = previous;
                return Err(Error::Invalid(t!("project-motor-exists")));
            }
            seen.push(motor);
        }
        if let Err(e) = self.save_project_conf() {
            self.axes = previous;
            return Err(e);
        }
        Ok(())
    }

    /// Whether another axis is `axis`'s motor already: each of the
    /// controller's is one axis (MC10).
    fn motor_taken(&self, axis: &Axis) -> bool {
        axis.motor.as_ref().is_some_and(|motor| {
            self.axes
                .iter()
                .any(|a| a.id != axis.id && a.motor.as_ref().is_some_and(|m| m.same(motor)))
        })
    }

    /// Takes an axis off the rig, with its keys in every shot (MC2).
    pub fn remove_axis(&mut self, id: u32) -> super::Result<()> {
        let Some(index) = self.axes.iter().position(|a| a.id == id) else {
            return Ok(());
        };
        // The keys go first, so an axis is never left with keys it lost
        // only in part.
        let shots: Vec<ShotId> = self
            .scenes
            .iter()
            .enumerate()
            .flat_map(|(scene, s)| {
                s.shots
                    .iter()
                    .enumerate()
                    .filter(|(_, shot)| !shot.moco.keys(id).is_empty())
                    .map(move |(shot, _)| ShotId { scene, shot })
            })
            .collect();
        for shot in shots {
            let Some(mut moco) = self.shot(shot).map(|s| s.moco.clone()) else {
                continue;
            };
            moco.retain_axes(|axis| axis != id);
            self.set_moco(shot, moco)?;
        }
        let axis = self.axes.remove(index);
        if let Err(e) = self.save_project_conf() {
            self.axes.insert(index, axis);
            return Err(e);
        }
        Ok(())
    }

    /// Saves a shot's MOCO keys in its `moco.conf`, which is removed when
    /// there are none (MC1, P12). Keys of axes the project lacks are left
    /// out, and each is kept within its axis's range.
    pub fn set_moco(&mut self, id: ShotId, mut moco: ShotMoco) -> super::Result<()> {
        let Some(shot) = self.shot(id) else {
            return Err(Error::Invalid(t!("project-no-shot")));
        };
        moco.tidy();
        moco.retain_axes(|axis| self.axis(axis).is_some());
        for track in &mut moco.tracks {
            if let Some(axis) = self.axes.iter().find(|a| a.id == track.axis) {
                for key in &mut track.keys {
                    key.value = axis.clamp(key.value);
                }
            }
        }
        if shot.moco == moco {
            return Ok(());
        }
        let path = self.root.join(self.shot_relative(id)).join(MOCO_CONF);
        if moco.is_empty() {
            match std::fs::remove_file(&path) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(Error::io(&path, e)),
                _ => {}
            }
        } else {
            disk::write_config(&path, &moco)?;
        }
        self.scenes[id.scene].shots[id.shot].moco = moco;
        Ok(())
    }
}

/// Axes as a file edited by hand may leave them: each id once, a kind that
/// can only be added once only once, and each motor once, with times to
/// settle within those offered (MC2, MC10).
pub(super) fn tidy_axes(axes: Vec<Axis>) -> Vec<Axis> {
    let mut tidied: Vec<Axis> = Vec::new();
    for axis in axes {
        let axis = axis.tidied();
        let taken = tidied.iter().any(|a| {
            a.id == axis.id
                || (axis.kind.single() && a.kind == axis.kind)
                || axis
                    .motor
                    .as_ref()
                    .is_some_and(|motor| a.motor.as_ref().is_some_and(|m| m.same(motor)))
        });
        if !taken {
            tidied.push(axis);
        }
    }
    tidied
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(frame: u32, value: f32, fade: Fade) -> MocoKey {
        MocoKey { frame, value, fade }
    }

    #[test]
    fn an_axis_goes_from_key_to_key_as_the_fade_picks() {
        let keys = [
            key(5, 20.0, Fade::Linear),
            key(15, 70.0, Fade::Hold),
            key(25, 10.0, Fade::Smooth),
        ];
        // Before the first key, as the first; after the last, as the last.
        assert_eq!(value_at(&keys, 1), Some(20.0));
        assert_eq!(value_at(&keys, 40), Some(10.0));
        // Linear, at an even pace.
        assert_eq!(value_at(&keys, 10), Some(45.0));
        assert_eq!(value_at(&keys, 15), Some(70.0));
        // Hold, staying until the next key's frame.
        assert_eq!(value_at(&keys, 24), Some(70.0));
        assert_eq!(value_at(&keys, 25), Some(10.0));
        assert_eq!(value_at(&[], 3), None);
    }

    #[test]
    fn smooth_eases_out_and_in() {
        let keys = [key(1, 0.0, Fade::Smooth), key(11, 100.0, Fade::Smooth)];
        let early = value_at(&keys, 2).unwrap();
        let middle = value_at(&keys, 6).unwrap();
        assert!(early < 10.0, "eases out of the first key: {early}");
        assert!(
            (middle - 50.0).abs() < 1.0,
            "halfway at the middle: {middle}"
        );
    }

    #[test]
    fn keys_stay_in_order_one_a_frame_and_a_track_an_axis() {
        let mut moco = ShotMoco::default();
        moco.set_key(1, key(10, 40.0, Fade::Smooth));
        moco.set_key(1, key(2, 10.0, Fade::Smooth));
        moco.set_key(1, key(10, 60.0, Fade::Linear));
        moco.set_key(2, key(4, 30.0, Fade::Smooth));
        let frames: Vec<u32> = moco.keys(1).iter().map(|k| k.frame).collect();
        assert_eq!(frames, [2, 10]);
        assert_eq!(moco.key(1, 10).unwrap().value, 60.0);
        assert_eq!(moco.last_frame(), 10);
        assert_eq!(moco.remove_key(1, 2).unwrap().value, 10.0);
        assert!(moco.remove_key(1, 2).is_none());
        moco.remove_key(2, 4);
        assert_eq!(moco.tracks.len(), 1, "an empty track goes");
    }

    #[test]
    fn a_file_edited_by_hand_is_tidied() {
        let mut moco: ShotMoco = toml::from_str(
            "[[tracks]]\naxis = 1\n\
             [[tracks.keys]]\nframe = 9\nvalue = 250.0\n\
             [[tracks.keys]]\nframe = 0\nvalue = 10.0\n\
             [[tracks.keys]]\nframe = 3\nvalue = -4.0\nfade = \"hold\"\n\
             [[tracks.keys]]\nframe = 5\nvalue = 33.6\n\
             [[tracks.keys]]\nframe = 9\nvalue = 50.0\n",
        )
        .unwrap();
        moco.tidy();
        // Kept to the widest range an axis has; the project keeps each to
        // its own axis's.
        assert_eq!(
            moco.keys(1),
            [
                key(3, -4.0, Fade::Hold),
                key(5, 34.0, Fade::Smooth),
                key(9, 250.0, Fade::Smooth)
            ]
        );
    }

    #[test]
    fn keys_are_written_without_default_fades() {
        let mut moco = ShotMoco::default();
        moco.set_key(1, key(1, 25.0, Fade::Smooth));
        moco.set_key(1, key(12, 75.0, Fade::Linear));
        let text = toml::to_string(&moco).unwrap();
        assert_eq!(
            text,
            "[[tracks]]\naxis = 1\n\n[[tracks.keys]]\nframe = 1\nvalue = 25.0\n\n\
             [[tracks.keys]]\nframe = 12\nvalue = 75.0\nfade = \"linear\"\n"
        );
        assert_eq!(toml::from_str::<ShotMoco>(&text).unwrap(), moco);
    }

    #[test]
    fn axes_edited_by_hand_are_tidied() {
        let focus = |id, settle| Axis {
            settle,
            id,
            ..Axis::new(AxisKind::Focus, "Focus".into())
        };
        let tidied = tidy_axes(vec![focus(1, 90.0), focus(2, 1.0), focus(1, 1.0)]);
        assert_eq!(tidied, [focus(1, *SETTLE_TIMES.end())]);
        assert_eq!(tidy_axes(vec![focus(3, f32::NAN)])[0].settle, 0.5);
    }

    #[test]
    fn a_motor_is_kept_within_a_controller_and_its_lane_a_step_tall() {
        let motor = |axis, min, max| Axis {
            motor: Some(Motor {
                controller: "slider".into(),
                axis,
                min,
                max,
            }),
            ..Axis::new(AxisKind::Motor, "Slider".into())
        };
        let tidied = tidy_axes(vec![
            Axis {
                id: 1,
                ..motor(12, 500.4, -20.0)
            },
            Axis {
                id: 2,
                ..motor(3, 7.0, 7.0)
            },
            // Motor 8 is taken.
            Axis {
                id: 3,
                ..motor(8, 0.0, 10.0)
            },
        ]);
        assert_eq!(tidied.len(), 2);
        assert_eq!(
            tidied[0].motor,
            Some(Motor {
                controller: "slider".into(),
                axis: 8,
                min: -20.0,
                max: 500.0
            })
        );
        assert_eq!(
            tidied[1].motor,
            Some(Motor {
                controller: "slider".into(),
                axis: 3,
                min: 7.0,
                max: 8.0
            })
        );
        assert_eq!(tidied[0].range(), -20.0..=500.0);
        assert_eq!(tidied[0].clamp(900.6), 500.0);
        assert_eq!(tidied[0].middle(), 240.0);
        // A focus has no motor, and a motor without one is the first.
        let focus = Axis {
            motor: Some(Motor::new("pan", 3)),
            ..Axis::new(AxisKind::Focus, "Focus".into())
        };
        assert_eq!(focus.tidied().motor, None);
        let bare = Axis {
            motor: None,
            ..Axis::new(AxisKind::Motor, "Pan".into())
        };
        assert_eq!(bare.tidied().motor, Some(Motor::new("", 1)));
        // The same motor number of another controller is another motor.
        let other = Axis {
            id: 4,
            motor: Some(Motor::new("pan", 8)),
            ..Axis::new(AxisKind::Motor, "Pan".into())
        };
        let kept = tidy_axes(vec![
            Axis {
                id: 1,
                ..motor(8, 0.0, 10.0)
            },
            other,
        ]);
        assert_eq!(kept.len(), 2);
        let named = Axis {
            motor: Some(Motor::new(" my rig!", 2)),
            ..Axis::new(AxisKind::Motor, "Tilt".into())
        };
        assert_eq!(named.tidied().motor.unwrap().controller, "myrig");
    }
}
