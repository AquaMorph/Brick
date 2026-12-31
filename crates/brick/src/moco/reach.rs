//! How far a motor's keys and its lane reach. A lane is what the timeline
//! draws, not a limit: it grows to hold wherever the motor is keyed, up to
//! the motor's soft limits (MC10).

use std::ops::RangeInclusive;

use brick_moco::protocol::AxisConfig;
use brick_project::STEPS;

use super::*;

/// How much taller a lane gets than the key it grows for needs, as a share
/// of its height, so the key can still be pulled further.
const HEADROOM: f32 = 0.25;

/// How many of the longest distance a jog offers a lane runs either way of
/// 0, for a motor with a unit but no soft limits.
const DISTANCES: f64 = 2.0;

fn within(steps: f64) -> f32 {
    (steps as f32).clamp(*STEPS.start(), *STEPS.end())
}

/// A motor's settings, while its controller is connected.
fn config(axis: &Axis, rig: &Rig) -> Option<AxisConfig> {
    let motor = axis.motor.as_ref()?;
    rig.snapshot(motor)?.axes.get(&motor.axis).cloned()
}

/// As far as the motor may go, in steps.
fn limits(config: &AxisConfig) -> RangeInclusive<f32> {
    within(config.min as f64)..=within(config.max as f64)
}

/// The positions a key of `axis` can take: its lane, and for a motor whose
/// controller is connected, as far as that lets it go.
pub(super) fn reach(axis: &Axis, rig: &Rig) -> RangeInclusive<f32> {
    let lane = axis.range();
    let Some(config) = config(axis, rig) else {
        return lane;
    };
    let limits = limits(&config);
    lane.start().min(*limits.start())..=lane.end().max(*limits.end())
}

/// `value` as a key of `axis` can take it, in whole steps.
pub(super) fn keyable(axis: &Axis, rig: &Rig, value: f32) -> f32 {
    let reach = reach(axis, rig);
    if value.is_finite() {
        value.round().clamp(*reach.start(), *reach.end())
    } else {
        axis.clamp(value)
    }
}

/// The lane that suits a motor: between its soft limits, or as far either
/// way of 0 as suits its unit. `None` when neither is known.
pub(super) fn suited(config: &AxisConfig) -> Option<RangeInclusive<f32>> {
    if config.limited() {
        return Some(limits(config));
    }
    let unit = MotorUnit::of(config)?;
    let longest = units::jogs(config, &unit.name).0.last().copied()?;
    let end = within((longest * DISTANCES * config.scale).round());
    Some(-end..=end)
}

/// `axis` with its lane from `min` to `max`, unless it is already.
fn with_lane(axis: &Axis, min: f32, max: f32) -> Option<Axis> {
    let motor = axis.motor.clone()?;
    (motor.min != min || motor.max != max).then(|| Axis {
        motor: Some(Motor { min, max, ..motor }),
        ..axis.clone()
    })
}

/// `axis` with a lane that suits its motor, when it still has the one every
/// motor is given before anything is known of it. It only grows, as keys may
/// be anywhere in it.
fn fitted(axis: &Axis, rig: &Rig) -> Option<Axis> {
    let motor = axis.motor.as_ref()?;
    let new = Motor::new("", motor.axis);
    if (motor.min, motor.max) != (new.min, new.max) {
        return None;
    }
    let suited = suited(&config(axis, rig)?)?;
    with_lane(
        axis,
        motor.min.min(*suited.start()),
        motor.max.max(*suited.end()),
    )
}

/// `axis` with its lane grown to hold a key at `value`, and some more within
/// the motor's limits, unless it holds it already.
fn grown(axis: &Axis, rig: &Rig, value: f32) -> Option<Axis> {
    let lane = axis.range();
    if !value.is_finite() || lane.contains(&value) {
        return None;
    }
    let most = config(axis, rig).map_or(STEPS, |config| limits(&config));
    let (mut min, mut max) = (*lane.start(), *lane.end());
    if value > max {
        let more = (value - min) * HEADROOM;
        max = (value + more).round().min(*most.end()).max(value);
    } else {
        let more = (max - value) * HEADROOM;
        min = (value - more).round().max(*most.start()).min(value);
    }
    with_lane(axis, min, max)
}

impl MocoTab {
    /// Makes the lanes hold what `changes` key, and suit motors nothing was
    /// known of when they were added, before the changes are carried out.
    pub(super) fn fit_lanes(
        &self,
        project: &mut Project,
        rig: &Rig,
        changes: &[Change],
        errors: &mut Vec<String>,
    ) {
        // A recording is of the axes as they were when it started.
        if self.previewing() {
            return;
        }
        let mut fits: Vec<Axis> = project
            .axes()
            .iter()
            .filter_map(|axis| fitted(axis, rig))
            .collect();
        let keys = changes.iter().flat_map(|change| match change {
            Change::Put { axis, key, .. } => vec![(*axis, key.value)],
            Change::PutAll(keys) | Change::Keys { put: keys, .. } => {
                keys.iter().map(|(axis, key)| (*axis, key.value)).collect()
            }
            _ => Vec::new(),
        });
        for (id, value) in keys {
            let fit = fits.iter().position(|axis| axis.id == id);
            let axis = fit.map(|at| &fits[at]).or_else(|| project.axis(id));
            let Some(axis) = axis.and_then(|axis| grown(axis, rig, value)) else {
                continue;
            };
            match fit {
                Some(at) => fits[at] = axis,
                None => fits.push(axis),
            }
        }
        for axis in fits {
            if let Err(e) = project.set_axis(axis) {
                errors.push(t!("error-save-axis", error = e.to_string()));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn suits(words: &str) -> Option<RangeInclusive<f32>> {
        let words: Vec<String> = words.split(' ').map(str::to_owned).collect();
        suited(&AxisConfig::parse(&words).unwrap())
    }

    #[test]
    fn a_lane_suits_what_is_known_of_its_motor() {
        assert_eq!(suits("axis=1 ready=1 min=0 max=900"), Some(0.0..=900.0));
        // 10 cm either way.
        assert_eq!(
            suits("axis=1 ready=1 scale=20000 unit=cm"),
            Some(-200_000.0..=200_000.0)
        );
        assert_eq!(suits("axis=1 ready=1"), None);
    }

    #[test]
    fn a_lane_grows_to_hold_a_key() {
        let axis = Axis::new(AxisKind::Motor, "Slider".into());
        let rig = Rig::default();
        let lane = |value| grown(&axis, &rig, value).map(|axis| axis.range());
        assert_eq!(lane(3200.0), None);
        assert_eq!(lane(100_000.0), Some(-3200.0..=125_800.0));
        assert_eq!(lane(-4800.0), Some(-6800.0..=3200.0));
        assert_eq!(lane(16_000_000.0), Some(-3200.0..=16_000_000.0));
        assert_eq!(lane(f32::NAN), None);
    }
}
