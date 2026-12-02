//! The values offered for webcam settings, shared by the platform backends
//! that control webcams directly (CT1). Webcams describe each setting as a
//! range of integers, which is turned into a short list of values the user
//! can pick from. It also averages frames for a capture (C11), which every
//! webcam backend does the same way.

use super::{Control, Error, FRAME_AVERAGING, Frame, Result, Setting, frame_averaging_label};

/// Most values offered for a control with a wide range.
const MAX_STEPS: i32 = 20;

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
/// the USB Video Class define it, and white balance in kelvin.
pub fn choices(setting: Setting, range: Range) -> Vec<(String, i32)> {
    match setting {
        Setting::ShutterSpeed => exposure_choices(range),
        Setting::WhiteBalance => kelvin_choices(range),
        _ => steps(range, MAX_STEPS)
            .into_iter()
            .map(|v| (v.to_string(), v))
            .collect(),
    }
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
#[cfg(any(target_os = "macos", target_os = "windows", test))]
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

/// Averages `frames` consecutive frames, each from `next`, pixel by pixel, to
/// lower the sensor noise of a still picture (C11). `next` is given the index
/// of the frame it reads, so the first can skip frames taken before the
/// capture was asked for. One frame is returned as it is.
pub fn average(frames: u16, mut next: impl FnMut(u16) -> Result<Frame>) -> Result<Frame> {
    let first = next(0)?;
    if frames <= 1 {
        return Ok(first);
    }
    // At most 16 frames of 255 fit in a `u16` with room to spare.
    let mut sums: Vec<u16> = first.rgba.iter().map(|v| u16::from(*v)).collect();
    for index in 1..frames {
        let frame = next(index)?;
        if (frame.width, frame.height) != (first.width, first.height)
            || frame.rgba.len() != sums.len()
        {
            return Err(Error::Failed(t!("camera-webcam-averaging-size-changed")));
        }
        for (sum, value) in sums.iter_mut().zip(&frame.rgba) {
            *sum += u16::from(*value);
        }
    }
    let half = frames / 2;
    Ok(Frame {
        width: first.width,
        height: first.height,
        rgba: sums
            .into_iter()
            .map(|sum| ((sum + half) / frames) as u8)
            .collect(),
    })
}

/// A webcam frame as a JPEG, for a capture.
pub fn jpeg(width: u32, height: u32, rgba: Vec<u8>) -> Result<Vec<u8>> {
    use image::codecs::jpeg::JpegEncoder;

    const QUALITY: u8 = 95;
    let rgb = image::RgbaImage::from_raw(width, height, rgba)
        .map(|rgba| image::DynamicImage::ImageRgba8(rgba).into_rgb8())
        .ok_or_else(|| Error::Failed(t!("camera-webcam-unreadable-frame")))?;
    let mut jpeg = Vec::new();
    JpegEncoder::new_with_quality(std::io::Cursor::new(&mut jpeg), QUALITY)
        .encode_image(&rgb)
        .map_err(|e| Error::Failed(t!("camera-encode-failed", error = e.to_string())))?;
    Ok(jpeg)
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
    (min + offset).clamp(min, i64::from(range.maximum)) as i32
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
        assert_eq!(averaged.rgba, [1, 15, 191, 255]);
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
        let spread = |f: &Frame| f.rgba.iter().map(|v| v.abs_diff(128) as u32).sum::<u32>();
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
        assert_eq!(nearest(&choices, 0), Some("0"));
        assert_eq!(nearest(&choices, 250), Some("255"));
        assert_eq!(nearest(&[], 3), None);
    }
}
