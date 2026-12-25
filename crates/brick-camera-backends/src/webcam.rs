//! The values offered for webcam settings, shared by the platform backends
//! that control webcams directly (CT1). Webcams describe each setting as a
//! range of integers, which is turned into a short list of values the user
//! can pick from. It also averages frames given as pixels for a capture
//! (C11), as the macOS and Windows backends get them, and waits out the
//! restart of a Logitech webcam's picture after some changes ([`Restart`]).

use std::io;
use std::time::{Duration, Instant};

use super::{
    CameraSettings, Control, Error, FRAME_AVERAGING, OFF, ON, Result, Setting,
    frame_averaging_label, resolution_label,
};
#[cfg(any(target_os = "macos", target_os = "windows", test))]
use super::{Capture, Frame};

/// Most values offered for a control with a wide range.
const MAX_STEPS: i32 = 20;
/// Most decimals a zoom magnification is named with, when values are too
/// close to tell apart with fewer: enough for neighboring values anywhere
/// in the positive `i32` range, which differ by at least 1 / 2³¹.
const MAX_ZOOM_DECIMALS: usize = 10;
/// Most steps between the zoom magnifications offered.
const MAX_ZOOM_STEPS: f64 = 40.0;
/// How far apart zoom magnifications may be, as these times a power of
/// ten from 0.1 up. The smallest that keeps to [`MAX_ZOOM_STEPS`] is used.
const ZOOM_STEP_MANTISSAS: [f64; 3] = [1.0, 2.5, 5.0];

/// Shutter speeds offered for the exposure time, with their length in
/// seconds. Only those within the webcam's range are offered.
const SHUTTER_SPEEDS: [(&str, f64); 13] = [
    ("1/4000", 1.0 / 4000.0),
    ("1/2000", 1.0 / 2000.0),
    ("1/1000", 1.0 / 1000.0),
    ("1/500", 1.0 / 500.0),
    ("1/250", 1.0 / 250.0),
    ("1/125", 1.0 / 125.0),
    ("1/60", 1.0 / 60.0),
    ("1/30", 1.0 / 30.0),
    ("1/15", 1.0 / 15.0),
    ("1/8", 1.0 / 8.0),
    ("1/4", 1.0 / 4.0),
    ("1/2", 1.0 / 2.0),
    ("1\"", 1.0),
];

/// The fields of view a Logitech webcam's video pipe offers, widest first,
/// as the angle each takes in across the diagonal, with the value the
/// control takes for it. The control says it takes up to 255, but only
/// these change the picture; the webcam takes any higher value as the
/// narrowest (CT1).
pub const FIELDS_OF_VIEW: [(&str, i32); 3] = [("90°", 0), ("78°", 1), ("65°", 2)];

/// The longest a frame takes after the one before while the webcam sends
/// pictures steadily: twice the longest exposure an MX Brio offers, 1/8 s.
/// A longer pause after a change means the webcam restarted its picture.
const STEADY_GAP: Duration = Duration::from_millis(250);
/// Frames in a row, each within [`STEADY_GAP`] of the one before, that
/// show the webcam's picture is back after a change that restarts it.
const STEADY_FRAMES: usize = 5;
/// How long after a change that restarts the webcam's picture a pause is
/// waited for before taking it that none is coming. An MX Brio sends
/// pictures for about 0.2 s after HDR changes before it pauses.
const RESTART_UNSEEN: Duration = Duration::from_millis(1500);
/// The longest a change that restarts the webcam's picture is waited out.
const RESTART_MOST: Duration = Duration::from_secs(5);

/// Whether a webcam's picture is back after a change that restarts it
/// ([`super::uvc::Control::restarts_picture`]), from when its frames come:
/// once it has paused and then sent [`STEADY_FRAMES`] frames in a row
/// without a pause, or sent them for [`RESTART_UNSEEN`] without one. An MX
/// Brio sends pictures for about 0.2 s after HDR changes before it pauses,
/// so frames before a pause do not show the restart is over. An MX Brio
/// that is stopped or sent another request before its picture is back
/// stops answering until it is plugged in again, on every system.
pub struct Restart {
    start: Instant,
    /// When the last frame came, or the change was made.
    last: Instant,
    /// Frames in a row without a pause.
    steady: usize,
    paused: bool,
}

impl Restart {
    pub fn new(start: Instant) -> Self {
        Self {
            start,
            last: start,
            steady: 0,
            paused: false,
        }
    }

    /// The same restart, waited for again from `now`, for a webcam whose
    /// picture did not come back before: once its pause has been seen,
    /// only steady frames are waited for, but until then the pause still
    /// is, as frames that come before it do not show the restart is over.
    pub fn resume(&self, now: Instant) -> Self {
        Self {
            paused: self.paused,
            ..Self::new(now)
        }
    }

    /// Notes a frame that came at `at`. Returns whether the picture is back.
    fn frame(&mut self, at: Instant) -> bool {
        if at.saturating_duration_since(self.last) > STEADY_GAP {
            self.paused = true;
            self.steady = 1;
        } else {
            self.steady += 1;
        }
        self.last = at;
        self.steady >= STEADY_FRAMES
            && (self.paused || at.saturating_duration_since(self.start) >= RESTART_UNSEEN)
    }

    /// How much longer the picture is waited for at `now`, or `None` once
    /// [`RESTART_MOST`] has passed.
    fn left(&self, now: Instant) -> Option<Duration> {
        RESTART_MOST
            .checked_sub(now.saturating_duration_since(self.start))
            .filter(|left| !left.is_zero())
    }
}

/// Waits until `restart` tells the webcam's picture is back, reading each
/// frame with `next_frame`, which waits up to the time it is given and
/// fails with an error of kind `TimedOut` if no frame came: a long pause
/// is the restart, not a reason to stop. A picture not back within
/// [`RESTART_MOST`], or a frame that fails otherwise, is an error, after
/// which the webcam is to be sent no control requests until the restart
/// is seen to be over: `restart` keeps what was seen, so the wait can be
/// resumed ([`Restart::resume`]).
pub fn wait_for_picture(
    restart: &mut Restart,
    frame_timeout: Duration,
    mut next_frame: impl FnMut(Duration) -> io::Result<()>,
) -> io::Result<()> {
    loop {
        let Some(left) = restart.left(Instant::now()) else {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                t!("camera-webcam-no-restart"),
            ));
        };
        match next_frame(left.min(frame_timeout)) {
            Ok(()) => {
                if restart.frame(Instant::now()) {
                    return Ok(());
                }
            }
            Err(e) if e.kind() == io::ErrorKind::TimedOut => {}
            Err(e) => return Err(e),
        }
    }
}

/// Sends a change to a control that restarts the webcam's picture, given
/// the control's `current` value, unless it has `value` already. A value
/// that cannot be read is set all the same, as setting it and waiting out
/// a restart is safe either way. Returns `None` if nothing was sent, and
/// otherwise the webcam's answer, once its restart is to be waited out
/// ([`wait_for_picture`]): even where it answered badly, as it may have
/// made the change all the same. A webcam that is `gone` is an error.
pub fn send_restarting(
    current: io::Result<i32>,
    value: i32,
    gone: impl Fn(&io::Error) -> bool,
    set: impl FnOnce() -> io::Result<()>,
) -> io::Result<Option<io::Result<()>>> {
    match current {
        Ok(current) if current == value => return Ok(None),
        Err(e) if gone(&e) => return Err(e),
        _ => {}
    }
    match set() {
        Err(e) if gone(&e) => Err(e),
        answer => Ok(Some(answer)),
    }
}

/// The longest a frame is waited for.
pub const FRAME_TIMEOUT: Duration = Duration::from_secs(2);
/// Frames dropped after the camera starts for a capture, while the sensor
/// settles.
pub const WARM_UP_FRAMES: usize = 3;
/// A mean brightness below this is a black frame.
pub const BLACK: f64 = 3.0;

/// A setting offered through the control at `source`.
struct Offered<S> {
    setting: Setting,
    source: S,
    /// Labels and the control values they stand for, in increasing order.
    choices: Vec<(String, i32)>,
    /// The choice nearest the device's own default (CT1).
    default: Option<String>,
}

/// The settings a webcam offers through its controls, in the order they
/// are shown in (CT1). `S` is where a platform finds a control.
pub struct Controls<S>(Vec<Offered<S>>);

impl<S: Copy> Controls<S> {
    pub fn new() -> Self {
        Self(Vec::new())
    }

    /// Offers `setting` with `choices`, if there are any.
    pub fn offer(
        &mut self,
        setting: Setting,
        source: S,
        choices: Vec<(String, i32)>,
        device_default: Option<i32>,
    ) {
        let default = default_choice(setting, &choices, device_default);
        if !choices.is_empty() {
            self.0.push(Offered {
                setting,
                source,
                choices,
                default,
            });
        }
    }

    pub fn offers(&self, setting: Setting) -> bool {
        self.0.iter().any(|c| c.setting == setting)
    }

    pub fn withdraw(&mut self, setting: Setting) {
        self.0.retain(|c| c.setting != setting);
    }

    /// The controls to turn off as the webcam is opened, and the value that
    /// does. Sharpening is better done when the film is finished, where it
    /// can be undone, and Show Mode reframes and turns the picture over by
    /// itself when the webcam is tilted, so the webcam starts with neither
    /// (CT1). The first choice of each is none or off.
    pub fn start_off(&self) -> Vec<(S, i32)> {
        self.0
            .iter()
            .filter(|c| matches!(c.setting, Setting::Sharpness | Setting::ShowMode))
            .filter_map(|c| Some((c.source, c.choices.first()?.1)))
            .collect()
    }

    /// The control behind `setting` and the value the choice `label` stands
    /// for.
    pub fn raw(&self, setting: Setting, label: &str) -> Result<(S, i32)> {
        self.0
            .iter()
            .filter(|c| c.setting == setting)
            .find_map(|c| Some((c.source, value(setting, &c.choices, label)?)))
            .ok_or_else(|| {
                Error::Failed(t!(
                    "camera-webcam-unsupported-setting",
                    setting = setting.in_sentence(),
                    value = label
                ))
            })
    }

    /// Every setting of a webcam with frames of `sizes`.
    pub fn list(&self, sizes: &[(u32, u32)]) -> Vec<Control> {
        let resolution = Control {
            setting: Setting::Resolution,
            default: None,
            choices: sizes
                .iter()
                .map(|(w, h)| resolution_label(*w, *h))
                .collect(),
        };
        let others = self.0.iter().map(|c| Control {
            setting: c.setting,
            choices: c.choices.iter().map(|(label, _)| label.clone()).collect(),
            default: c.default.clone(),
        });
        std::iter::once(resolution)
            .chain(others)
            .chain([averaging_control()])
            .collect()
    }

    /// What the webcam is set to, reading each control with `read`, or
    /// without the controls while it is `None`: an unrecovered webcam's are
    /// unknown, as it may or may not have made the change it did not come
    /// back from.
    pub fn settings(
        &self,
        (width, height): (u32, u32),
        averaging: u16,
        activity_led: Option<String>,
        read: Option<impl Fn(S) -> io::Result<i32>>,
    ) -> CameraSettings {
        let mut settings = CameraSettings {
            activity_led,
            ..CameraSettings::default()
        };
        settings.set(Setting::Resolution, Some(resolution_label(width, height)));
        settings.set(
            Setting::FrameAveraging,
            Some(frame_averaging_label(averaging)),
        );
        let Some(read) = read else {
            return settings;
        };
        for control in &self.0 {
            if let Ok(value) = read(control.source) {
                let nearest = nearest(&control.choices, value);
                settings.set(control.setting, nearest.map(str::to_owned));
            }
        }
        settings
    }
}

/// The values a webcam control accepts: every `step` from `minimum` to
/// `maximum`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Range {
    pub minimum: i32,
    pub maximum: i32,
    pub step: i32,
}

/// Labels for a setting and the control values they stand for, in
/// increasing order. Exposure time is in units of 100 µs, as both V4L2 and
/// the USB Video Class define it, and white balance in kelvin. Zoom is a
/// magnification, such as `2.5×`, where the device gives it as a focal
/// length. Field of view is an angle, such as `78°`, and HDR and Show Mode
/// are off or on. Every other setting is a share of the device's range,
/// such as `50%`, because its units differ from device to device and mean
/// nothing to the user (CT1).
pub fn choices(setting: Setting, range: Range) -> Vec<(String, i32)> {
    match setting {
        Setting::ShutterSpeed => exposure_choices(range),
        Setting::WhiteBalance => kelvin_choices(range),
        Setting::Zoom if range.minimum > 0 => zoom_choices(range),
        Setting::FieldOfView => field_of_view_choices(range),
        Setting::Hdr | Setting::ShowMode => switch_choices(range),
        _ => percent_choices(range),
    }
}

/// The choice a setting goes back to with a double click (CT1): the one
/// nearest the device's own default, except sharpness, which is better
/// done when the film is finished than by the webcam, so goes back to none,
/// Show Mode, which reframes the picture by itself, so goes back to off,
/// and focus, which has no default, as where it belongs depends on the set.
pub fn default_choice(
    setting: Setting,
    choices: &[(String, i32)],
    device_default: Option<i32>,
) -> Option<String> {
    let label = match setting {
        Setting::Sharpness | Setting::ShowMode => choices.first().map(|(label, _)| label.as_str()),
        Setting::Focus => None,
        _ => nearest(choices, device_default?),
    };
    label.map(str::to_owned)
}

/// The control value a choice stands for, given its label. A shot saved
/// before webcam settings were named in percentages holds the gain or
/// focus as the control value itself, which is taken to the nearest
/// choice; no other setting was saved that way.
pub fn value(setting: Setting, choices: &[(String, i32)], label: &str) -> Option<i32> {
    if let Some((_, value)) = choices.iter().find(|(l, _)| l == label) {
        return Some(*value);
    }
    if !matches!(setting, Setting::Gain | Setting::Focus) {
        return None;
    }
    let saved: i32 = label.parse().ok()?;
    choices
        .iter()
        .min_by_key(|(_, v)| (i64::from(*v) - i64::from(saved)).abs())
        .map(|(_, v)| *v)
}

/// The label of the choice closest to a control value.
pub fn nearest(choices: &[(String, i32)], value: i32) -> Option<&str> {
    choices
        .iter()
        .min_by_key(|(_, v)| (i64::from(*v) - i64::from(value)).abs())
        .map(|(label, _)| label.as_str())
}

/// Shutter speed labels for an exposure time given as a power of two in
/// seconds, as Windows webcams give it: -6 is 1/64 s, shown as 1/60. Each
/// offered shutter speed is one stop from the next, so each is one step.
#[cfg(any(target_os = "windows", test))]
pub fn log2_exposure_choices(range: Range) -> Vec<(String, i32)> {
    SHUTTER_SPEEDS
        .iter()
        .map(|(label, seconds)| ((*label).to_owned(), seconds.log2().round() as i32))
        .filter(|(_, power)| {
            (range.minimum..=range.maximum).contains(power)
                && (power - range.minimum) % range.step.max(1) == 0
        })
        .collect()
}

/// The mean of the color channels of RGBA pixels, from a sample of them;
/// plenty to tell a black frame from a picture (C8).
pub fn mean_brightness(rgba: &[u8]) -> f64 {
    let (sum, count) = rgba.as_chunks::<4>().0.iter().step_by(61).fold(
        (0u64, 0u64),
        |(sum, count), [r, g, b, _]| {
            (
                sum + u64::from(*r) + u64::from(*g) + u64::from(*b),
                count + 3,
            )
        },
    );
    sum as f64 / count.max(1) as f64
}

/// The frames averaged setting, which webcams offer on top of the controls of
/// the device (C11).
pub fn averaging_control() -> Control {
    Control {
        setting: Setting::FrameAveraging,
        choices: FRAME_AVERAGING
            .into_iter()
            .map(frame_averaging_label)
            .collect(),
        default: None,
    }
}

/// The number of frames a choice of [`averaging_control`] averages.
pub fn averaging(value: &str) -> Result<u16> {
    value
        .parse()
        .ok()
        .filter(|frames| FRAME_AVERAGING.contains(frames))
        .ok_or_else(|| {
            Error::Failed(t!(
                "camera-webcam-unsupported-setting",
                setting = Setting::FrameAveraging.in_sentence(),
                value = value
            ))
        })
}

/// A capture of the average of `frames` consecutive frames, each from
/// `next`, sample by sample, to lower the sensor noise of a still picture
/// (C11). `next` is given the index of the frame it reads, so the first can
/// skip frames taken before the capture was asked for. A capture of one
/// frame is of that frame. Each frame is added on every core as it comes,
/// so once the last has come only it is left to add (R15).
#[cfg(any(target_os = "macos", target_os = "windows", test))]
pub fn average(frames: u16, mut next: impl FnMut(u16) -> Result<Frame>) -> Result<Capture> {
    let first = next(0)?;
    if frames <= 1 {
        return Capture::from_rgba(first.width, first.height, first.rgba);
    }
    let mut sum = brick_image::Sum::new();
    let size_changed = || Error::Failed(t!("camera-webcam-averaging-size-changed"));
    if !sum.add(first.width, first.height, &first.rgba) {
        return Err(size_changed());
    }
    for index in 1..frames {
        let frame = next(index)?;
        if !sum.add(frame.width, frame.height, &frame.rgba) {
            return Err(size_changed());
        }
    }
    Capture::from_sum(sum)
}

fn exposure_choices(range: Range) -> Vec<(String, i32)> {
    let mut choices: Vec<(String, i32)> = SHUTTER_SPEEDS
        .iter()
        .filter_map(|(label, seconds)| {
            let units = snap(range, (seconds * 10_000.0).round() as i32);
            let exact = (f64::from(units) / 10_000.0 - seconds).abs() / seconds < 0.05;
            exact.then(|| ((*label).to_owned(), units))
        })
        .collect();
    choices.dedup_by_key(|(_, v)| *v);
    choices
}

/// Shares of a control's range in steps of 5%, each the value nearest it
/// the control accepts. A control with fewer values than that offers each
/// of them, named by its own share.
fn percent_choices(range: Range) -> Vec<(String, i32)> {
    let span = i64::from(range.maximum) - i64::from(range.minimum);
    let step = i64::from(range.step.max(1));
    if span / step < i64::from(MAX_STEPS) {
        return steps(range, MAX_STEPS)
            .into_iter()
            .map(|v| (percent_label(share(range, v)), v))
            .collect();
    }
    let count = i128::from(MAX_STEPS);
    let (span, step) = (i128::from(span), i128::from(step));
    let mut choices: Vec<(String, i32)> = (0..=count)
        .map(|i| {
            // The step nearest the share, rounded once, half up: rounding
            // the share to a whole value first could land a step too far.
            let steps = (2 * span * i + count * step) / (2 * count * step);
            let value = (i128::from(range.minimum) + steps * step).min(i128::from(top(range)));
            (percent_label((100 * i / count) as i64), value as i32)
        })
        .collect();
    choices.dedup_by_key(|(_, v)| *v);
    choices
}

/// Where a value lies in a control's range, from 0 to 100.
fn share(range: Range, value: i32) -> i64 {
    let span = i64::from(range.maximum) - i64::from(range.minimum);
    if span <= 0 {
        return 0;
    }
    ((i64::from(value) - i64::from(range.minimum)) * 100 + span / 2) / span
}

fn percent_label(share: i64) -> String {
    format!("{share}%")
}

/// Magnifications from none to the most the zoom allows, at the smallest
/// step that keeps to [`MAX_ZOOM_STEPS`], and the most itself. Each is
/// named by the value the control takes, so a coarse control is never
/// named for a magnification it does not give.
fn zoom_choices(range: Range) -> Vec<(String, i32)> {
    let lowest = f64::from(range.minimum);
    let most = f64::from(range.maximum) / lowest;
    let step = zoom_step(most - 1.0);
    let count = ((most - 1.0) / step + 1e-9).floor().max(0.0) as i64;
    let mut values: Vec<i32> = (0..=count)
        .map(|i| snap(range, (lowest * (1.0 + i as f64 * step)).round() as i32))
        .chain([top(range)])
        .collect();
    values.dedup();
    let mut choices: Vec<(String, i32)> = values
        .into_iter()
        .map(|value| (magnification_label(f64::from(value) / lowest, 2), value))
        .collect();
    // Values too close to tell apart at two decimals get more, so every
    // label names one value.
    for decimals in 3..=MAX_ZOOM_DECIMALS {
        let labels: Vec<String> = choices.iter().map(|(label, _)| label.clone()).collect();
        let mut unique = true;
        for (label, value) in &mut choices {
            if labels.iter().filter(|l| *l == label).count() > 1 {
                *label = magnification_label(f64::from(*value) / lowest, decimals);
                unique = false;
            }
        }
        if unique {
            break;
        }
    }
    choices
}

/// The smallest step of [`ZOOM_STEP_MANTISSAS`] times a power of ten that
/// spans `extra` magnification in at most [`MAX_ZOOM_STEPS`] steps.
fn zoom_step(extra: f64) -> f64 {
    let mut scale = 0.1;
    loop {
        for mantissa in ZOOM_STEP_MANTISSAS {
            let step = mantissa * scale;
            if extra / step <= MAX_ZOOM_STEPS {
                return step;
            }
        }
        scale *= 10.0;
    }
}

/// A magnification with at least one decimal and up to `decimals`, as
/// `1.0×` or `1.25×`.
fn magnification_label(magnification: f64, decimals: usize) -> String {
    let text = format!("{magnification:.decimals$}");
    let mut text = text.as_str();
    while text.ends_with('0') && !text.ends_with(".0") {
        text = &text[..text.len() - 1];
    }
    format!("{text}×")
}

/// The fields of view the control takes, on its steps, widest first.
fn field_of_view_choices(range: Range) -> Vec<(String, i32)> {
    let step = i64::from(range.step.max(1));
    FIELDS_OF_VIEW
        .iter()
        .filter(|(_, value)| {
            (range.minimum..=range.maximum).contains(value)
                && (i64::from(*value) - i64::from(range.minimum)) % step == 0
        })
        .map(|(label, value)| ((*label).to_owned(), *value))
        .collect()
}

/// Off and on, for a control that takes only 0 and 1. Any other control
/// is not a switch, so none are offered.
fn switch_choices(range: Range) -> Vec<(String, i32)> {
    if (range.minimum, top(range)) != (0, 1) {
        return Vec::new();
    }
    vec![(OFF.to_owned(), 0), (ON.to_owned(), 1)]
}

fn kelvin_choices(range: Range) -> Vec<(String, i32)> {
    let mut choices: Vec<(String, i32)> = (range.minimum..=range.maximum)
        .step_by(100)
        .map(|k| snap(range, (k + 99) / 100 * 100))
        .map(|k| (super::kelvin_label(k.unsigned_abs()), k))
        .collect();
    choices.dedup_by_key(|(_, v)| *v);
    choices
}

/// Up to `count + 1` evenly spaced values across a control's range.
fn steps(range: Range, count: i32) -> Vec<i32> {
    let span = i64::from(range.maximum) - i64::from(range.minimum);
    if span <= 0 {
        return vec![range.minimum];
    }
    let mut values: Vec<i32> = (0..=i64::from(count))
        .map(|i| {
            snap(
                range,
                (i64::from(range.minimum) + span * i / i64::from(count)) as i32,
            )
        })
        .collect();
    values.dedup();
    values
}

/// The closest value to `value` the control accepts.
fn snap(range: Range, value: i32) -> i32 {
    let step = i64::from(range.step.max(1));
    let min = i64::from(range.minimum);
    let offset = (i64::from(value) - min + step / 2).div_euclid(step) * step;
    (min + offset).clamp(min, i64::from(top(range))) as i32
}

/// The highest value the control accepts: the last step at or below its
/// maximum, which a device can report off its steps.
fn top(range: Range) -> i32 {
    let step = i64::from(range.step.max(1));
    let min = i64::from(range.minimum);
    let span = (i64::from(range.maximum) - min).max(0);
    (min + span / step * step) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn range(minimum: i32, maximum: i32, step: i32) -> Range {
        Range {
            minimum,
            maximum,
            step,
        }
    }

    /// A restart seen frame by frame, the frames coming after the change
    /// at `gaps` in milliseconds, each after the one before. Returns the
    /// frame the picture is back at, counting from 1.
    fn back_after(gaps: &[u64]) -> Option<usize> {
        back(Restart::new, gaps)
    }

    /// A restart whose pause was seen, resumed at `start`.
    fn seen(start: Instant) -> Restart {
        let mut restart = Restart::new(start);
        restart.frame(start + Duration::from_secs(1));
        restart.resume(start)
    }

    fn back(restart: impl FnOnce(Instant) -> Restart, gaps: &[u64]) -> Option<usize> {
        let start = Instant::now();
        let mut restart = restart(start);
        let mut at = start;
        gaps.iter()
            .position(|gap| {
                at += Duration::from_millis(*gap);
                restart.frame(at)
            })
            .map(|index| index + 1)
    }

    #[test]
    fn a_restart_is_over_once_frames_are_steady_after_the_pause() {
        // An MX Brio after HDR changes: five frames, then a pause of 1.3 s.
        let hdr = [42, 40, 82, 41, 40, 1356, 40, 80, 41, 83, 40, 41];
        assert_eq!(back_after(&hdr), Some(10));
        // Steady frames before the pause do not end it.
        assert_eq!(back_after(&hdr[..6]), None);
        // A field of view change pauses less, just past a steady gap.
        assert_eq!(back_after(&[76, 289, 40, 41, 82, 41]), Some(6));
        // Without a pause, steady frames end it once a pause would have
        // been seen: a frame every 0.1 s for 1.5 s.
        assert_eq!(back_after(&[100; 20]), Some(15));
        // Slow but steady frames, at the longest exposure, are no pause.
        assert_eq!(back_after(&[125; 6]), None);
    }

    #[test]
    fn a_resumed_restart_still_waits_for_a_pause_it_has_not_seen() {
        let start = Instant::now();
        // Steady frames before the pause ended a first wait, as a frame
        // error would.
        let mut restart = Restart::new(start);
        assert!(!restart.frame(start + Duration::from_millis(40)));
        let resumed = restart.resume(start);
        // Five steady frames are not enough, as they may come before it.
        assert_eq!(back(|_| resumed.resume(Instant::now()), &[40; 5]), None);
        assert_eq!(
            back(
                |_| restart.resume(Instant::now()),
                &[40, 1300, 40, 40, 40, 40]
            ),
            Some(6)
        );
    }

    #[test]
    fn a_picture_that_did_not_come_back_needs_only_steady_frames() {
        assert_eq!(back(seen, &[40; 5]), Some(5));
        // A pause starts the count again.
        assert_eq!(back(seen, &[40, 40, 900, 40, 40, 40, 40]), Some(7));
        assert_eq!(back(seen, &[40, 40, 900, 40]), None);
    }

    #[test]
    fn a_restart_is_waited_for_at_most_five_seconds() {
        let start = Instant::now();
        let restart = Restart::new(start);
        assert_eq!(restart.left(start), Some(RESTART_MOST));
        let late = start + Duration::from_millis(4800);
        assert_eq!(restart.left(late), Some(Duration::from_millis(200)));
        assert_eq!(restart.left(start + RESTART_MOST), None);
        assert_eq!(restart.left(start + Duration::from_secs(9)), None);
    }

    #[test]
    fn waiting_for_a_picture_reads_frames_until_it_is_back() {
        // Steady frames from a restart already seen.
        let mut read = 0;
        let waited = wait_for_picture(&mut seen(Instant::now()), Duration::from_secs(2), |_| {
            read += 1;
            Ok(())
        });
        assert!(waited.is_ok());
        assert_eq!(read, STEADY_FRAMES);
        // A pause is no reason to stop, but a webcam that is gone is.
        let mut calls = 0;
        let gone = wait_for_picture(
            &mut Restart::new(Instant::now()),
            Duration::from_secs(2),
            |_| {
                calls += 1;
                match calls {
                    1 => Err(io::Error::new(io::ErrorKind::TimedOut, "pause")),
                    _ => Err(io::Error::new(io::ErrorKind::NotConnected, "gone")),
                }
            },
        );
        assert_eq!(gone.unwrap_err().kind(), io::ErrorKind::NotConnected);
        assert_eq!(calls, 2);
        // A picture that never comes back is waited for no longer than the
        // most, each frame for no longer than what is left.
        let start = Instant::now();
        let mut restart = Restart::new(start.checked_sub(Duration::from_millis(4990)).unwrap());
        let never = wait_for_picture(&mut restart, Duration::from_secs(2), |timeout| {
            assert!(timeout <= Duration::from_millis(10));
            std::thread::sleep(timeout);
            Err(io::Error::new(io::ErrorKind::TimedOut, "pause"))
        });
        assert_eq!(never.unwrap_err().kind(), io::ErrorKind::TimedOut);
        assert!(start.elapsed() < Duration::from_secs(1));
        // It saw no pause, so resuming it still waits for one.
        assert!(!restart.paused);
    }

    #[test]
    fn changes_that_restart_the_picture_are_only_sent_when_needed() {
        let gone = |e: &io::Error| e.kind() == io::ErrorKind::NotConnected;
        let failed = || io::Error::other("stalled");
        let unplugged = || io::Error::new(io::ErrorKind::NotConnected, "gone");
        // Already at the value: nothing is sent or waited for.
        let mut sent = false;
        let unchanged = send_restarting(Ok(1), 1, gone, || {
            sent = true;
            Ok(())
        });
        assert!(matches!(unchanged, Ok(None)));
        assert!(!sent);
        // A change, or a value that cannot be read, is sent and waited out,
        // even when the webcam answers it badly.
        assert!(matches!(
            send_restarting(Ok(0), 1, gone, || Ok(())),
            Ok(Some(Ok(())))
        ));
        assert!(matches!(
            send_restarting(Err(failed()), 1, gone, || Ok(())),
            Ok(Some(Ok(())))
        ));
        assert!(matches!(
            send_restarting(Ok(0), 1, gone, || Err(failed())),
            Ok(Some(Err(_)))
        ));
        // A webcam that is gone is not waited for.
        assert!(send_restarting(Err(unplugged()), 1, gone, || Ok(())).is_err());
        assert!(send_restarting(Ok(0), 1, gone, || Err(unplugged())).is_err());
    }

    #[test]
    fn exposure_offers_shutter_speeds_in_range() {
        // 1 ms to 62.5 ms, as on a common laptop webcam.
        let labels: Vec<String> = choices(Setting::ShutterSpeed, range(10, 625, 1))
            .into_iter()
            .map(|(label, _)| label)
            .collect();
        assert_eq!(
            labels,
            ["1/1000", "1/500", "1/250", "1/125", "1/60", "1/30"]
        );
    }

    #[test]
    fn log2_exposure_offers_one_shutter_speed_per_stop() {
        // -13 to -1, as on a common Windows laptop webcam.
        let choices = log2_exposure_choices(range(-13, -1, 1));
        let labels: Vec<&str> = choices.iter().map(|(label, _)| label.as_str()).collect();
        assert_eq!(
            labels,
            [
                "1/4000", "1/2000", "1/1000", "1/500", "1/250", "1/125", "1/60", "1/30", "1/15",
                "1/8", "1/4", "1/2"
            ]
        );
        assert_eq!(choices[6], ("1/60".to_owned(), -6));
        assert_eq!(log2_exposure_choices(range(-8, -4, 2)).len(), 3);
    }

    #[test]
    fn black_frames_are_dark() {
        let black = vec![0u8; 64 * 64 * 4];
        assert_eq!(mean_brightness(&black), 0.0);
        let gray: Vec<u8> = [128, 128, 128, 255].repeat(64 * 64);
        assert_eq!(mean_brightness(&gray), 128.0);
        assert_eq!(mean_brightness(&[]), 0.0);
    }

    #[test]
    fn steps_follow_the_control_step() {
        assert_eq!(steps(range(0, 4, 1), 20), [0, 1, 2, 3, 4]);
        let wide = steps(range(0, 255, 5), 20);
        assert_eq!(wide.first(), Some(&0));
        assert_eq!(wide.last(), Some(&255));
        assert!(wide.iter().all(|v| v % 5 == 0));
        assert_eq!(snap(range(2800, 6500, 10), 4604), 4600);
    }

    #[test]
    fn white_balance_in_hundreds_of_kelvin() {
        let choices = choices(Setting::WhiteBalance, range(2800, 6500, 10));
        assert_eq!(choices.first().map(|c| c.0.as_str()), Some("2800 K"));
        assert_eq!(choices.last().map(|c| c.0.as_str()), Some("6500 K"));
        assert_eq!(choices.len(), 38);
    }

    fn frame(rgba: Vec<u8>) -> Frame {
        Frame {
            width: 1,
            height: rgba.len() as u32 / 4,
            rgba,
        }
    }

    #[test]
    fn averaging_choices_parse_back() {
        let control = averaging_control();
        assert_eq!(control.choices, ["1", "2", "4", "8", "16"]);
        for choice in &control.choices {
            assert_eq!(frame_averaging_label(averaging(choice).unwrap()), *choice);
        }
        assert!(averaging("3").is_err());
        assert!(averaging("0").is_err());
        assert!(averaging("many").is_err());
    }

    #[test]
    fn average_rounds_each_channel() {
        let frames = [
            [0, 10, 255, 255],
            [1, 20, 255, 255],
            [1, 31, 254, 255],
            [1, 0, 0, 255],
        ];
        let mut read = Vec::new();
        let averaged = average(4, |index| {
            read.push(index);
            Ok(frame(frames[usize::from(index)].to_vec()))
        })
        .unwrap();
        assert_eq!(read, [0, 1, 2, 3]);
        // As near as its JPEG keeps it.
        let pixel = pixels(&averaged.full.data);
        for (got, want) in pixel.iter().zip([1u8, 15, 191, 255]) {
            assert!(got.abs_diff(want) <= 4, "{pixel:?}");
        }
        assert_eq!(averaged.high_res, averaged.full.data);
    }

    /// The RGBA pixels of a capture's JPEG.
    fn pixels(jpeg: &[u8]) -> Vec<u8> {
        image::load_from_memory(jpeg)
            .unwrap()
            .into_rgba8()
            .into_raw()
    }

    #[test]
    fn average_of_noise_is_smoother() {
        // A gray picture with noise that changes every frame.
        let mut seed = 1u32;
        let mut noisy = |_| {
            let rgba = (0..4096)
                .map(|_| {
                    seed ^= seed << 13;
                    seed ^= seed >> 17;
                    seed ^= seed << 5;
                    (118 + seed % 21) as u8
                })
                .collect();
            Ok(frame(rgba))
        };
        let spread = |c: &Capture| {
            pixels(&c.full.data)
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|p| &p[..3])
                .map(|v| u32::from(v.abs_diff(128)))
                .sum::<u32>()
        };
        let one = average(1, &mut noisy).unwrap();
        let sixteen = average(16, &mut noisy).unwrap();
        assert!(spread(&sixteen) * 3 < spread(&one));
    }

    #[test]
    fn average_refuses_frames_of_another_size() {
        let result = average(2, |index| Ok(frame(vec![0; 4 * (usize::from(index) + 1)])));
        assert!(result.is_err());
        assert!(average(2, |_| Err(Error::Failed("gone".into()))).is_err());
    }

    #[test]
    fn nearest_choice_names_a_value_between_choices() {
        let choices = choices(Setting::Gain, range(0, 255, 1));
        assert_eq!(nearest(&choices, 0), Some("0%"));
        assert_eq!(nearest(&choices, 250), Some("100%"));
        assert_eq!(nearest(&choices, 128), Some("50%"));
        assert_eq!(nearest(&[], 3), None);
    }

    #[test]
    fn picture_settings_are_shares_of_the_range() {
        let labels = |range| -> Vec<String> {
            choices(Setting::Brightness, range)
                .into_iter()
                .map(|(label, _)| label)
                .collect()
        };
        let wide = labels(range(0, 255, 1));
        assert_eq!(wide.len(), 21);
        assert_eq!(wide[..3], ["0%", "5%", "10%"]);
        assert_eq!(wide.last().map(String::as_str), Some("100%"));
        // A signed range, as V4L2 brightness often is.
        let signed = choices(Setting::Brightness, range(-64, 64, 1));
        assert_eq!(signed.first(), Some(&("0%".to_owned(), -64)));
        assert!(signed.contains(&("50%".to_owned(), 0)));
        assert_eq!(labels(range(0, 4, 1)), ["0%", "25%", "50%", "75%", "100%"]);
        assert_eq!(labels(range(3, 3, 1)), ["0%"]);
        // The simulated webcam's focus steps by 5, so 5% is the nearest
        // value it takes, 15, but still named 5%.
        let focus = labels(range(0, 250, 5));
        assert_eq!(focus.len(), 21);
        assert!(
            focus
                .iter()
                .zip((0..=100).step_by(5))
                .all(|(l, p)| *l == format!("{p}%"))
        );
        assert_eq!(choices(Setting::Focus, range(0, 250, 5))[1].1, 15);
        // 5% of 0 to 58 is 2.9, nearest the step 2, not 4.
        assert_eq!(
            choices(Setting::Gain, range(0, 58, 2))[1],
            ("5%".to_owned(), 2)
        );
        // A maximum off the steps is never offered; the last step is.
        let off_grid = choices(Setting::Gain, range(0, 41, 2));
        assert_eq!(off_grid.last(), Some(&("100%".to_owned(), 40)));
        assert!(off_grid.iter().all(|(_, v)| v % 2 == 0));
        assert_eq!(snap(range(0, 41, 2), 41), 40);
        assert_eq!(top(range(-5, 6, 4)), 3);
        // Every label names one value.
        for range in [
            range(0, 255, 1),
            range(-64, 64, 1),
            range(0, 58, 2),
            range(0, 250, 5),
        ] {
            let offered = choices(Setting::Gain, range);
            for (label, number) in &offered {
                assert_eq!(value(Setting::Gain, &offered, label), Some(*number));
            }
        }
        // An MX Brio's 50% is its default, 128.
        assert!(choices(Setting::Contrast, range(0, 255, 1)).contains(&("50%".to_owned(), 128)));
    }

    #[test]
    fn zoom_is_a_magnification() {
        // An MX Brio's zoom, 100 to 400.
        let brio = choices(Setting::Zoom, range(100, 400, 1));
        assert_eq!(brio.len(), 31);
        assert_eq!(brio[0], ("1.0×".to_owned(), 100));
        assert_eq!(brio[15], ("2.5×".to_owned(), 250));
        assert_eq!(brio[30], ("4.0×".to_owned(), 400));
        // A focal length of 10 to 600 mm takes bigger steps, and offers
        // the most it zooms though that is not on a step.
        let long = choices(Setting::Zoom, range(10, 600, 1));
        assert!(long.len() <= 42, "{}", long.len());
        assert_eq!(long[1].0, "3.5×");
        assert_eq!(long.last(), Some(&("60.0×".to_owned(), 600)));
        // A coarse control is named for what each value gives.
        let coarse = choices(Setting::Zoom, range(100, 400, 50));
        let labels: Vec<&str> = coarse.iter().map(|(l, _)| l.as_str()).collect();
        assert_eq!(
            labels,
            ["1.0×", "1.5×", "2.0×", "2.5×", "3.0×", "3.5×", "4.0×"]
        );
        // Huge ranges stay short.
        for most in [65_535, i32::MAX] {
            let huge = choices(Setting::Zoom, range(1, most, 1));
            assert!(huge.len() <= 42, "{most}: {}", huge.len());
            assert_eq!(huge.last().map(|(_, v)| *v), Some(most));
        }
        // Zoom that starts at zero is no focal length, so it is a share.
        assert_eq!(choices(Setting::Zoom, range(0, 10, 1))[0].0, "0%");
        assert_eq!(magnification_label(1.25, 2), "1.25×");
        assert_eq!(magnification_label(2.0, 4), "2.0×");
        // 2000 and 2001 of 1000 are both 2.0× at two decimals.
        let close = choices(Setting::Zoom, range(1000, 2001, 1));
        let (last, before) = (&close[close.len() - 1], &close[close.len() - 2]);
        assert_eq!(before, &("2.0×".to_owned(), 2000));
        assert_eq!(last, &("2.001×".to_owned(), 2001));
        for (label, number) in &close {
            assert_eq!(value(Setting::Zoom, &close, label), Some(*number));
        }
        // Even at the top of the `i32` range, and with a maximum off the
        // steps.
        for range in [
            range(10_000_000, 20_000_001, 1),
            range(1_000_000_000, i32::MAX, 1),
            range(100, 451, 2),
        ] {
            let offered = choices(Setting::Zoom, range);
            let top = top(range);
            assert_eq!(offered.last().map(|(_, v)| *v), Some(top));
            for (label, number) in &offered {
                assert_eq!(
                    value(Setting::Zoom, &offered, label),
                    Some(*number),
                    "{label}"
                );
                assert_eq!((number - range.minimum) % range.step, 0);
            }
        }
    }

    #[test]
    fn defaults_follow_the_device_but_sharpness_is_none_and_focus_has_none() {
        let picture = choices(Setting::Contrast, range(0, 255, 1));
        assert_eq!(
            default_choice(Setting::Contrast, &picture, Some(128)).as_deref(),
            Some("50%")
        );
        assert_eq!(default_choice(Setting::Contrast, &picture, None), None);
        let focus = choices(Setting::Focus, range(0, 255, 1));
        assert_eq!(default_choice(Setting::Focus, &focus, Some(0)), None);
        let sharpness = choices(Setting::Sharpness, range(0, 255, 1));
        assert_eq!(
            default_choice(Setting::Sharpness, &sharpness, Some(128)).as_deref(),
            Some("0%")
        );
    }

    #[test]
    fn logitech_settings_have_their_own_choices() {
        // An MX Brio's field of view says it takes 0 to 255.
        let fields = choices(Setting::FieldOfView, range(0, 255, 1));
        assert_eq!(
            fields,
            [
                ("90°".to_owned(), 0),
                ("78°".to_owned(), 1),
                ("65°".to_owned(), 2)
            ]
        );
        assert_eq!(
            default_choice(Setting::FieldOfView, &fields, Some(0)).as_deref(),
            Some("90°")
        );
        assert_eq!(value(Setting::FieldOfView, &fields, "65°"), Some(2));
        assert_eq!(choices(Setting::FieldOfView, range(0, 1, 1)).len(), 2);
        // Only the values on the control's steps.
        let stepped = choices(Setting::FieldOfView, range(0, 2, 2));
        let labels: Vec<&str> = stepped.iter().map(|(label, _)| label.as_str()).collect();
        assert_eq!(labels, ["90°", "65°"]);

        let switch = choices(Setting::Hdr, range(0, 1, 1));
        assert_eq!(switch, [(OFF.to_owned(), 0), (ON.to_owned(), 1)]);
        assert_eq!(
            default_choice(Setting::Hdr, &switch, Some(1)).as_deref(),
            Some(ON)
        );
        // A backlight compensation with more steps than off and on is not
        // a switch.
        assert!(choices(Setting::Hdr, range(0, 2, 1)).is_empty());
        assert!(choices(Setting::ShowMode, range(1, 2, 1)).is_empty());
        // Show Mode goes back to off whatever the device says.
        let show = choices(Setting::ShowMode, range(0, 1, 1));
        assert_eq!(
            default_choice(Setting::ShowMode, &show, Some(1)).as_deref(),
            Some(OFF)
        );

        // Tint and vibrance are shares, neutral in the middle, as on an
        // MX Brio.
        let tint = choices(Setting::Tint, range(0, 100, 1));
        assert_eq!(tint.len(), 21);
        assert_eq!(
            default_choice(Setting::Tint, &tint, Some(50)).as_deref(),
            Some("50%")
        );
        let vibrance = choices(Setting::Vibrance, range(0, 255, 1));
        assert_eq!(
            default_choice(Setting::Vibrance, &vibrance, Some(128)).as_deref(),
            Some("50%")
        );
    }

    #[test]
    fn values_saved_before_percentages_still_apply() {
        let gain = choices(Setting::Gain, range(0, 255, 1));
        assert_eq!(value(Setting::Gain, &gain, "50%"), Some(128));
        // A shot saved gain as the control value, 102, a choice back then.
        assert_eq!(value(Setting::Gain, &gain, "102"), Some(102));
        assert_eq!(value(Setting::Gain, &gain, "100"), Some(102));
        assert_eq!(value(Setting::Gain, &gain, "loud"), None);
        assert_eq!(value(Setting::Gain, &[], "100"), None);
        // Only gain and focus were saved as numbers.
        let sharpness = choices(Setting::Sharpness, range(0, 255, 1));
        assert_eq!(value(Setting::Sharpness, &sharpness, "102"), None);
    }
}
