//! What a move asks of the rig, worked out before it is run (MC28): which
//! frames the keys put a motor past its soft limits on, where its controller
//! would refuse to go, and about how long the rig takes through its frames.

use std::ops::RangeInclusive;
use std::time::Duration;

use brick_camera::{Cameras, focus_travel};
use brick_project::{Axis, AxisKind, ShotMoco};

use crate::protocol::AxisConfig;
use crate::rig::{choice_focus, focus_choices};
use crate::{Link, Rig};

/// About how long a frame takes besides getting there: the controller's and
/// the camera's answers, and live view showing one frame more.
const TAKE: f64 = 0.1;

/// The segments a controller's moves run in, in seconds (MF7).
const SEGMENT: f64 = 0.005;

/// What moves an axis, as far as it says how.
#[derive(Debug, Clone, PartialEq)]
enum Drive {
    /// The camera, the choices of focus it has, in percent, and how long
    /// its lens takes for each step where it counts them (C22).
    Focus(Vec<f32>, Option<Duration>),
    Motor(Pace),
}

/// How a motor moves.
#[derive(Debug, Clone, PartialEq)]
struct Pace {
    controller: String,
    /// Its soft limits, in steps.
    limits: RangeInclusive<i64>,
    /// In steps a second, and steps a second squared.
    speed: f64,
    acceleration: f64,
    /// How long its controller waits once it arrived, in seconds.
    rest: f64,
}

impl Pace {
    fn of(controller: &str, config: &AxisConfig) -> Self {
        Self {
            controller: controller.to_owned(),
            limits: config.min..=config.max,
            speed: config.top_speed() as f64,
            acceleration: config.acceleration() as f64,
            rest: config.setting("settle").unwrap_or(0).max(0) as f64 / 1000.0,
        }
    }
}

/// An axis the shot keys and that can be moved now.
#[derive(Debug, Clone, PartialEq)]
struct Driven {
    axis: Axis,
    drive: Drive,
}

impl Driven {
    /// `axis`, unless what moves it is not connected.
    fn of(axis: &Axis, rig: &Rig, cameras: &Cameras) -> Option<Self> {
        let drive = match axis.kind {
            AxisKind::Focus => Drive::Focus(
                focus_choices(cameras)?
                    .iter()
                    .filter_map(|label| choice_focus(label))
                    .collect(),
                cameras.focus_pace(),
            ),
            AxisKind::Motor => {
                let motor = axis.motor.as_ref()?;
                let snapshot = rig.snapshot(motor)?;
                if snapshot.link != Link::Connected {
                    return None;
                }
                Drive::Motor(Pace::of(&motor.controller, snapshot.axes.get(&motor.axis)?))
            }
        };
        Some(Self {
            axis: axis.clone(),
            drive,
        })
    }

    /// Where `value` puts it: a motor's steps, or the place of the camera's
    /// choice among the others.
    fn place(&self, value: f32) -> i64 {
        match &self.drive {
            Drive::Motor(_) => self.axis.clamp(value) as i64,
            Drive::Focus(choices, _) => choices
                .iter()
                .enumerate()
                .min_by(|(_, a), (_, b)| (*a - value).abs().total_cmp(&(*b - value).abs()))
                .map_or(0, |(at, _)| at as i64),
        }
    }
}

/// Which way a motor is past its soft limits, and the limit it is past, in
/// steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Past {
    Min(i64),
    Max(i64),
}

/// A shot's move, frame by frame, as the rig would run it.
#[derive(Debug, Default)]
pub struct Plan {
    moco: ShotMoco,
    driven: Vec<Driven>,
    /// Where each axis driven goes on every frame, a frame after another.
    places: Vec<i64>,
    frames: usize,
}

impl Plan {
    /// Works out the first `frames` frames of `moco`, unless it is what was
    /// last worked out.
    pub fn prepare(
        &mut self,
        axes: &[Axis],
        moco: &ShotMoco,
        frames: usize,
        rig: &Rig,
        cameras: &Cameras,
    ) {
        let driven: Vec<Driven> = axes
            .iter()
            .filter(|axis| !moco.keys(axis.id).is_empty())
            .filter_map(|axis| Driven::of(axis, rig, cameras))
            .collect();
        if self.frames == frames && self.driven == driven && self.moco == *moco {
            return;
        }
        self.places = (0..frames)
            .flat_map(|index| {
                let frame = u32::try_from(index + 1).unwrap_or(u32::MAX);
                (driven.iter()).map(move |of| {
                    let value = moco.value(of.axis.id, frame).unwrap_or_default();
                    of.place(value)
                })
            })
            .collect();
        self.driven = driven;
        self.frames = frames;
        self.moco = moco.clone();
    }

    /// How many frames it is worked out for.
    pub fn frames(&self) -> usize {
        self.frames
    }

    /// Where the axes driven go at timeline position `index`.
    fn at(&self, index: usize) -> &[i64] {
        let of = self.driven.len();
        self.places
            .get(index * of..(index + 1) * of)
            .unwrap_or_default()
    }

    /// The axes past their soft limits at timeline position `index`, and
    /// which limit each is past.
    pub fn past(&self, index: usize) -> impl Iterator<Item = (&Axis, Past)> {
        self.driven
            .iter()
            .zip(self.at(index))
            .filter_map(|(of, &at)| {
                let Drive::Motor(pace) = &of.drive else {
                    return None;
                };
                let (min, max) = (*pace.limits.start(), *pace.limits.end());
                if at < min {
                    Some((&of.axis, Past::Min(min)))
                } else if at > max {
                    Some((&of.axis, Past::Max(max)))
                } else {
                    None
                }
            })
    }

    /// About how long the rig takes from where it is now through the
    /// timeline positions `queue`, one after another, with a frame of live
    /// view taken at each.
    pub fn time(
        &self,
        queue: impl IntoIterator<Item = usize>,
        rig: &Rig,
        cameras: &Cameras,
    ) -> Duration {
        self.time_under_way(queue, Duration::ZERO, rig, cameras)
    }

    /// [`Self::time`] for a rig already on its way to the first of `queue`,
    /// which it takes at least `left` more to get to and settle at. Motors
    /// already there may still be settling, which where they are cannot say.
    pub fn time_under_way(
        &self,
        queue: impl IntoIterator<Item = usize>,
        left: Duration,
        rig: &Rig,
        cameras: &Cameras,
    ) -> Duration {
        let mut from: Vec<Option<i64>> = self
            .driven
            .iter()
            .map(|of| rig.current(&of.axis, cameras).map(|now| of.place(now)))
            .collect();
        let mut seconds = 0.0;
        let mut least = left.as_secs_f64();
        for index in queue {
            let to = self.at(index);
            seconds += self.leg(&from, to).max(least) + TAKE;
            least = 0.0;
            for (from, to) in from.iter_mut().zip(to) {
                *from = Some(*to);
            }
        }
        Duration::from_secs_f64(seconds)
    }

    /// How long the rig takes to get from one place to another and settle
    /// there, in seconds: as long as its slowest controller or the camera
    /// does (MC5).
    fn leg(&self, from: &[Option<i64>], to: &[i64]) -> f64 {
        let moves = |i: usize| from[i] != to.get(i).copied();
        let settle = |of: &Driven| f64::from(of.axis.settle.max(0.0));
        let mut longest = 0.0_f64;
        for (i, of) in self.driven.iter().enumerate().filter(|(i, _)| moves(*i)) {
            let time = match &of.drive {
                Drive::Focus(choices, pace) => {
                    let percent = |at: i64| {
                        let at = usize::try_from(at).ok()?;
                        choices.get(at).copied()
                    };
                    let stepped = pace.zip(to.get(i).copied().and_then(percent));
                    let travel = stepped.map_or(Duration::ZERO, |(pace, to)| {
                        focus_travel(from[i].and_then(percent), to, pace)
                    });
                    travel.as_secs_f64() + settle(of)
                }
                Drive::Motor(pace) => {
                    // Its controller's motors arrive together (MC9).
                    let together = || {
                        self.driven.iter().enumerate().filter_map(|(i, of)| {
                            let Drive::Motor(other) = &of.drive else {
                                return None;
                            };
                            (other.controller == pace.controller).then_some((i, of, other))
                        })
                    };
                    let travel = together().filter(|(i, ..)| moves(*i)).map(|(i, _, pace)| {
                        let steps = from[i].map_or(0, |from| from.abs_diff(to[i]));
                        (steps as f64, pace)
                    });
                    travel_time(travel)
                        + together().map(|(_, of, _)| settle(of)).fold(0.0, f64::max)
                }
            };
            longest = longest.max(time);
        }
        longest
    }
}

/// How long a controller takes to move its motors as many steps each as
/// given, in seconds: as fast as every one of them allows, speeding up and
/// slowing down as MF7 says, in whole segments, and then its time to rest.
fn travel_time<'a>(motors: impl Iterator<Item = (f64, &'a Pace)>) -> f64 {
    // In shares of the whole move.
    let (mut cruise, mut acceleration) = (f64::INFINITY, f64::INFINITY);
    let mut rest = 0.0_f64;
    for (steps, pace) in motors.filter(|(steps, _)| *steps > 0.0) {
        cruise = cruise.min(pace.speed / steps);
        acceleration = acceleration.min(pace.acceleration / steps);
        rest = rest.max(pace.rest);
    }
    if cruise.is_infinite() {
        return 0.0;
    }
    let ramp = cruise / acceleration;
    let total = if cruise * ramp >= 1.0 {
        // Too short to reach the top speed.
        2.0 * acceleration.recip().sqrt()
    } else {
        ramp + cruise.recip()
    };
    (total / SEGMENT).ceil() * SEGMENT + rest
}

#[cfg(test)]
mod tests {
    use super::*;
    use brick_project::{Fade, MocoKey, Motor};

    fn pace(controller: &str, speed: f64, acceleration: f64) -> Pace {
        Pace {
            controller: controller.into(),
            limits: -1000..=1000,
            speed,
            acceleration,
            rest: 0.0,
        }
    }

    fn motor(id: u32, settle: f32, pace: Pace) -> Driven {
        let motor = Motor::new(&pace.controller, 1);
        Driven {
            axis: Axis {
                id,
                settle,
                motor: Some(motor),
                ..Axis::new(AxisKind::Motor, format!("Motor {id}"))
            },
            drive: Drive::Motor(pace),
        }
    }

    fn plan(driven: Vec<Driven>) -> Plan {
        Plan {
            driven,
            ..Plan::default()
        }
    }

    fn close(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-6, "{a} is not {b}");
    }

    /// MF7: a long move cruises between speeding up and slowing down, and a
    /// short one never gets to its top speed.
    #[test]
    fn a_move_takes_as_long_as_the_controller_says() {
        let pace = pace("rig", 2000.0, 4000.0);
        // Half a second to speed up over 500 steps, the same to slow down,
        // and 1000 at 2000 a second.
        close(travel_time([(2000.0, &pace)].into_iter()), 1.5);
        // Speeding up for half of 1000 steps takes half a second.
        close(travel_time([(1000.0, &pace)].into_iter()), 1.0);
        close(travel_time([(0.0, &pace)].into_iter()), 0.0);
        let resting = Pace { rest: 0.2, ..pace };
        close(travel_time([(1000.0, &resting)].into_iter()), 1.2);
    }

    /// MC5, MC9: motors of one controller arrive together and settle as
    /// long as the slowest, while another controller's take their own time.
    #[test]
    fn the_rig_takes_as_long_as_its_slowest_axis() {
        let fast = pace("pan", 2000.0, 4000.0);
        let plan = plan(vec![
            motor(1, 0.5, fast.clone()),
            motor(2, 1.0, fast.clone()),
            motor(3, 0.0, pace("slide", 100.0, 1_000_000.0)),
        ]);
        let from = [Some(0), Some(0), Some(0)];
        close(plan.leg(&from, &[1000, 0, 0]), 2.0);
        // Where nothing moves, nothing has to settle.
        close(plan.leg(&from, &[0, 0, 0]), 0.0);
        assert!(plan.leg(&from, &[1000, 0, 500]) > 5.0);
    }

    /// C22: a lens that is stepped takes as long as its steps, either way,
    /// and the first time goes to the far end.
    #[test]
    fn a_stepped_lens_takes_its_time() {
        let choices = (0..=100).map(|percent| percent as f32).collect();
        let axis = Axis {
            settle: 0.5,
            ..Axis::new(AxisKind::Focus, "Focus".into())
        };
        let drive = Drive::Focus(choices, Some(Duration::from_millis(100)));
        let plan = plan(vec![Driven { axis, drive }]);
        close(plan.leg(&[Some(90)], &[90]), 0.0);
        close(plan.leg(&[Some(90)], &[80]), 1.5);
        close(plan.leg(&[Some(80)], &[90]), 1.5);
        assert!(plan.leg(&[None], &[90]) > 1.5);
    }

    #[test]
    fn frames_past_a_limit_are_found() {
        let mut plan = plan(vec![motor(1, 0.0, pace("rig", 1.0, 1.0))]);
        plan.frames = 4;
        plan.places = vec![-1001, -1000, 1000, 1001];
        let past = |index| plan.past(index).map(|(_, past)| past).next();
        assert_eq!(past(0), Some(Past::Min(-1000)));
        assert_eq!(past(1), None);
        assert_eq!(past(2), None);
        assert_eq!(past(3), Some(Past::Max(1000)));
        assert_eq!(past(4), None, "past the end of the shot");
    }

    /// Without its controller nothing is known of a motor, so nothing is
    /// said of it.
    #[test]
    fn a_motor_that_is_not_connected_is_left_out() {
        let axis = motor(1, 0.0, pace("rig", 1.0, 1.0)).axis;
        let mut moco = ShotMoco::default();
        moco.set_key(
            1,
            MocoKey {
                frame: 1,
                value: 5000.0,
                fade: Fade::Linear,
            },
        );
        let cameras = Cameras::new(std::sync::Arc::new(|| {}), None, Vec::new());
        let mut plan = Plan::default();
        plan.prepare(&[axis], &moco, 3, &Rig::default(), &cameras);
        assert_eq!(plan.frames(), 3);
        assert_eq!(plan.past(0).count(), 0);
    }

    /// MC28: the time the rig still needs to settle for the first frame
    /// counts, though it is already where the frame puts it.
    #[test]
    fn settling_under_way_is_counted() {
        let cameras = Cameras::new(std::sync::Arc::new(|| {}), None, Vec::new());
        let left = |queue: &[usize]| {
            let queue = queue.iter().copied();
            let left = Duration::from_secs(2);
            let plan = Plan::default();
            let time = plan.time_under_way(queue, left, &Rig::default(), &cameras);
            time.as_secs_f64()
        };
        close(left(&[4, 5]), 2.0 + 2.0 * TAKE);
        close(left(&[]), 0.0);
    }

    /// MF7: the time worked out is the one the firmware replies with, for
    /// long, short, and shared moves.
    #[test]
    fn the_time_is_what_the_firmware_says() {
        use crate::{MoveState, SetupState};
        let Some(mut controller) = crate::simulator::controller() else {
            return;
        };
        let wait = |controller: &crate::Controller, done: &dyn Fn(&crate::Controller) -> bool| {
            let started = std::time::Instant::now();
            while !done(controller) {
                assert!(started.elapsed() < Duration::from_secs(10), "waited");
                std::thread::sleep(Duration::from_millis(2));
            }
        };
        wait(&controller, &crate::Controller::connected);
        let id = controller.setup(vec![
            "config 1 speed=2000 accel=8000 settle=40".into(),
            "config 2 speed=900 accel=20000".into(),
        ]);
        wait(&controller, &|c| {
            c.setup_state(id) == Some(SetupState::Done)
        });
        let mut at = [0_i64; 2];
        for to in [[7, 0], [900, 0], [900, 333], [100, 350], [95, 1200]] {
            let snapshot = controller.snapshot();
            let paces = [1, 2].map(|n| Pace::of("rig", &snapshot.axes[&n]));
            let steps = [0, 1].map(|i| at[i].abs_diff(to[i]) as f64);
            let expected = travel_time(steps.into_iter().zip(&paces));
            let id = controller.move_to([(1, to[0]), (2, to[1])].into());
            let took = std::cell::Cell::new(None);
            wait(&controller, &|c| match c.move_state(id) {
                Some(MoveState::Running { took: time, .. }) => {
                    took.set(Some(time));
                    false
                }
                Some(MoveState::Done(_)) => true,
                other => {
                    assert!(matches!(other, Some(MoveState::Waiting)), "{other:?}");
                    false
                }
            });
            let took = took.get().expect("seen running").as_secs_f64();
            // A segment more or less, as a float rounds it.
            assert!(
                (took - expected).abs() < 0.0051,
                "{at:?} to {to:?}: {took}, not {expected}"
            );
            at = to;
        }
    }
}
