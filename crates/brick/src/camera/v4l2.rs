//! Webcams on Linux through V4L2 (C2).
//!
//! Webcams do not have a shutter speed, aperture, or ISO. They offer what
//! V4L2 exposes instead: exposure time (shown as a shutter speed), gain,
//! white balance, focus, zoom, brightness, contrast, saturation, and
//! sharpness, where the device has them. Automatic exposure,
//! white balance, and focus are turned off when the webcam is opened, so the
//! picture does not flicker between frames (C8). A capture can average
//! several frames to lower the noise (C11).

use std::io;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use brick_v4l2::{self as v4l2, Device, FourCc, PixFormat, Stream};

use super::webcam::{self, Range};
use super::{Backend, Camera, CameraInfo, CameraSettings, Capture, Control, Error, Frame, Result};
use super::{Setting, resolution_label};

const ID_PREFIX: &str = "v4l2:";
const BUFFERS: u32 = 4;
const FRAME_TIMEOUT: Duration = Duration::from_secs(2);
/// Frames dropped after the stream starts for a capture, while the sensor
/// settles.
const WARM_UP_FRAMES: usize = 3;
/// Frames read before judging the exposure, so it has time to settle.
const SETTLE_FRAMES: usize = 12;
/// A mean brightness below this is a black frame.
const BLACK: f64 = 3.0;
/// The `CID_EXPOSURE_AUTO` menu value for aperture priority, the automatic
/// mode UVC webcams support.
const EXPOSURE_AUTO: i32 = 3;
pub struct V4l2Backend;

impl Backend for V4l2Backend {
    fn detect(&mut self) -> Vec<CameraInfo> {
        v4l2::devices().iter().map(camera_info).collect()
    }

    fn open(&mut self, id: &str) -> Result<Box<dyn Camera>> {
        let device = v4l2::devices()
            .into_iter()
            .find(|d| camera_info(d).id == id)
            .ok_or_else(|| Error::Failed(t!("camera-webcam-not-connected")))?;
        let camera =
            Webcam::open(&device).map_err(|e| error(&e, &t!("camera-webcam-open-failed")))?;
        Ok(Box::new(camera))
    }
}

/// The bus position stays the same when the `/dev/video` number changes, so
/// the webcam is found again after it is plugged back in (C5).
fn camera_info(device: &v4l2::DeviceInfo) -> CameraInfo {
    CameraInfo {
        id: format!("{ID_PREFIX}{}:{}", device.bus_info, device.card),
        name: display_name(&device.card),
    }
}

/// Many drivers repeat the name, as in "Laptop Camera: Laptop Camera".
fn display_name(card: &str) -> String {
    match card.split_once(": ") {
        Some((a, b)) if a == b => a.to_owned(),
        _ => card.to_owned(),
    }
}

struct WebcamControl {
    setting: Setting,
    id: u32,
    /// Labels and the control values they stand for, in increasing order.
    choices: Vec<(String, i32)>,
    /// The choice nearest the device's own default (CT1).
    default: Option<String>,
}

struct Webcam {
    device: Device,
    format: PixFormat,
    /// The frame sizes the webcam offers, largest (native) first (C10).
    sizes: Vec<(u32, u32)>,
    stream: Option<Stream>,
    controls: Vec<WebcamControl>,
    /// How many frames a capture averages (C11).
    averaging: u16,
}

impl Webcam {
    fn open(info: &v4l2::DeviceInfo) -> io::Result<Self> {
        let device = Device::open(&info.path)?;
        let formats = device.formats()?;
        let fourcc = [FourCc::MJPG, FourCc::YUYV]
            .into_iter()
            .find(|f| formats.contains(f))
            .ok_or_else(|| {
                io::Error::new(io::ErrorKind::Unsupported, t!("camera-webcam-no-format"))
            })?;
        let mut sizes = device.frame_sizes(fourcc)?;
        sizes.sort_by_key(|(w, h)| std::cmp::Reverse(u64::from(*w) * u64::from(*h)));
        sizes.dedup();
        let (width, height) = sizes.first().copied().unwrap_or((1280, 720));
        let format = device.set_format(fourcc, width, height)?;
        if format.fourcc != fourcc {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                t!("camera-webcam-refused-format", format = fourcc.to_string()),
            ));
        }

        // C8: fixed exposure, white balance, and focus. Not every webcam
        // allows each of these, so failures are ignored.
        for (id, value) in [
            (v4l2::CID_EXPOSURE_AUTO, v4l2::EXPOSURE_MANUAL),
            (v4l2::CID_EXPOSURE_AUTO_PRIORITY, 0),
            (v4l2::CID_AUTO_WHITE_BALANCE, 0),
            (v4l2::CID_FOCUS_AUTO, 0),
        ] {
            if device.query_control(id).ok().flatten().is_some() {
                let _ = device.set_control(id, value);
            }
        }

        let mut controls = Vec::new();
        let wanted = [
            (Setting::ShutterSpeed, v4l2::CID_EXPOSURE_ABSOLUTE),
            (Setting::Gain, v4l2::CID_GAIN),
            (Setting::WhiteBalance, v4l2::CID_WHITE_BALANCE_TEMPERATURE),
            (Setting::Focus, v4l2::CID_FOCUS_ABSOLUTE),
            (Setting::Zoom, v4l2::CID_ZOOM_ABSOLUTE),
            (Setting::Brightness, v4l2::CID_BRIGHTNESS),
            (Setting::Contrast, v4l2::CID_CONTRAST),
            (Setting::Saturation, v4l2::CID_SATURATION),
            (Setting::Sharpness, v4l2::CID_SHARPNESS),
        ];
        for (setting, id) in wanted {
            let Some(info) = device.query_control(id)? else {
                continue;
            };
            let choices = webcam::choices(
                setting,
                Range {
                    minimum: info.minimum,
                    maximum: info.maximum,
                    step: info.step,
                },
            );
            let default = webcam::default_choice(setting, &choices, Some(info.default));
            if !choices.is_empty() {
                controls.push(WebcamControl {
                    setting,
                    id,
                    choices,
                    default,
                });
            }
        }

        // Sharpening is better done when the film is finished, where it can
        // be undone, so the webcam starts with none (CT1).
        for control in controls.iter().filter(|c| c.setting == Setting::Sharpness) {
            if let Some((_, none)) = control.choices.first() {
                let _ = device.set_control(control.id, *none);
            }
        }

        let mut webcam = Self {
            device,
            format,
            sizes,
            stream: None,
            controls,
            averaging: 1,
        };
        webcam.check_manual_exposure();
        Ok(webcam)
    }

    /// Some webcams send only black frames in manual exposure. If so, and
    /// auto exposure gives a picture, auto exposure is kept and the exposure
    /// time is not offered, since the device does not really allow fixing it
    /// (C8).
    fn check_manual_exposure(&mut self) {
        if !self
            .controls
            .iter()
            .any(|c| c.setting == Setting::ShutterSpeed)
        {
            return;
        }
        let Some(manual) = self.brightness() else {
            return;
        };
        if manual > BLACK {
            return;
        }
        if self
            .device
            .set_control(v4l2::CID_EXPOSURE_AUTO, EXPOSURE_AUTO)
            .is_err()
        {
            return;
        }
        if self.brightness().is_some_and(|auto| auto > BLACK) {
            self.controls.retain(|c| c.setting != Setting::ShutterSpeed);
        } else {
            let _ = self
                .device
                .set_control(v4l2::CID_EXPOSURE_AUTO, v4l2::EXPOSURE_MANUAL);
        }
        self.stream = None;
    }

    /// The mean brightness (0 to 255) of a frame taken once the exposure has
    /// had time to settle.
    fn brightness(&mut self) -> Option<f64> {
        let format = self.format;
        let stream = self.start().ok()?;
        let mut data = Vec::new();
        for _ in 0..SETTLE_FRAMES {
            data = stream.next_frame(FRAME_TIMEOUT).ok()?;
        }
        let frame = decode(format, &data).ok()?;
        Some(webcam::mean_brightness(&frame.rgba))
    }

    fn start(&mut self) -> Result<&mut Stream> {
        if self.stream.is_none() {
            let stream = self
                .device
                .stream(BUFFERS)
                .map_err(|e| error(&e, &t!("camera-webcam-start-failed")))?;
            self.stream = Some(stream);
        }
        self.stream
            .as_mut()
            .ok_or_else(|| Error::Failed(t!("camera-webcam-not-streaming")))
    }

    /// Changes the frame size. The stream has to stop while the format
    /// changes, and is restarted if it was running.
    fn set_resolution(&mut self, value: &str) -> Result<()> {
        let (width, height) = self
            .sizes
            .iter()
            .copied()
            .find(|(w, h)| resolution_label(*w, *h) == value)
            .ok_or_else(|| {
                Error::Failed(t!("camera-webcam-unsupported-resolution", value = value))
            })?;
        let streaming = self.stream.take().is_some();
        let format = self
            .device
            .set_format(self.format.fourcc, width, height)
            .map_err(|e| error(&e, &t!("camera-webcam-refused-resolution")))?;
        self.format = format;
        if streaming {
            self.start()?;
        }
        if (format.width, format.height) != (width, height) {
            return Err(Error::Failed(t!(
                "camera-webcam-chose-resolution",
                chosen = resolution_label(format.width, format.height),
                value = value
            )));
        }
        Ok(())
    }
}

impl Camera for Webcam {
    fn controls(&self) -> Vec<Control> {
        let resolution = Control {
            setting: Setting::Resolution,
            default: None,
            choices: self
                .sizes
                .iter()
                .map(|(w, h)| resolution_label(*w, *h))
                .collect(),
        };
        let others = self.controls.iter().map(|c| Control {
            setting: c.setting,
            choices: c.choices.iter().map(|(label, _)| label.clone()).collect(),
            default: c.default.clone(),
        });
        std::iter::once(resolution)
            .chain(others)
            .chain([webcam::averaging_control()])
            .collect()
    }

    fn settings(&self) -> CameraSettings {
        let mut settings = CameraSettings::default();
        settings.set(
            Setting::Resolution,
            Some(resolution_label(self.format.width, self.format.height)),
        );
        settings.set(
            Setting::FrameAveraging,
            Some(super::frame_averaging_label(self.averaging)),
        );
        for control in &self.controls {
            let Ok(value) = self.device.control(control.id) else {
                continue;
            };
            let nearest = webcam::nearest(&control.choices, value);
            settings.set(control.setting, nearest.map(str::to_owned));
        }
        settings
    }

    fn set(&mut self, setting: Setting, value: &str) -> Result<()> {
        match setting {
            Setting::Resolution => return self.set_resolution(value),
            Setting::FrameAveraging => {
                self.averaging = webcam::averaging(value)?;
                return Ok(());
            }
            _ => {}
        }
        let (id, raw) = self
            .controls
            .iter()
            .filter(|c| c.setting == setting)
            .find_map(|c| {
                let raw = webcam::value(setting, &c.choices, value)?;
                Some((c.id, raw))
            })
            .ok_or_else(|| {
                Error::Failed(t!(
                    "camera-webcam-unsupported-setting",
                    setting = setting.in_sentence(),
                    value = value
                ))
            })?;
        self.device
            .set_control(id, raw)
            .map_err(|e| error(&e, &t!("camera-webcam-refused-setting")))
    }

    fn set_live_view(&mut self, on: bool) -> Result<()> {
        if on {
            self.start().map(|_| ())
        } else {
            // Stopping the stream turns the webcam's light off.
            self.stream = None;
            Ok(())
        }
    }

    fn live_view(&mut self) -> Result<Frame> {
        let stream = self
            .stream
            .as_mut()
            .ok_or_else(|| Error::Failed(t!("camera-live-view-off")))?;
        // Older queued frames are dropped so live view never lags (CT2).
        let data = stream
            .latest_frame(FRAME_TIMEOUT)
            .map_err(|e| error(&e, &t!("camera-no-live-view-frame")))?;
        decode(self.format, &data)
    }

    /// Webcams have no shutter: a capture is the next frame from the stream,
    /// or the average of the next few (C11).
    fn capture(&mut self) -> Result<Capture> {
        let was_streaming = self.stream.is_some();
        let format = self.format;
        let frames = self.averaging.max(1);
        let stream = self.start()?;
        if was_streaming {
            // Frames already waiting were taken before the capture was asked
            // for, possibly with the animator's hand still in the shot.
            while stream
                .ready()
                .map_err(|e| error(&e, &t!("camera-webcam-stopped")))?
            {
                read(stream)?;
            }
        } else {
            for _ in 0..WARM_UP_FRAMES {
                read(stream)?;
            }
        }
        let capture = if frames > 1 {
            average(format, frames, || read(stream))
        } else {
            read(stream).and_then(|data| single(format, data))
        };
        if !was_streaming {
            self.stream = None;
        }
        capture
    }
}

/// The next frame the webcam sends.
fn read(stream: &mut Stream) -> Result<Vec<u8>> {
    stream
        .next_frame(FRAME_TIMEOUT)
        .map_err(|e| error(&e, &t!("camera-webcam-no-picture")))
}

/// A capture of the average of `frames` frames, each from `read` (C11). Each
/// frame is decoded and added on other threads while the next is read, so
/// the frames follow each other as closely as the webcam sends them, and
/// once the last has come only it is left to add (R15).
pub(super) fn average(
    format: PixFormat,
    frames: u16,
    mut read: impl FnMut() -> Result<Vec<u8>>,
) -> Result<Capture> {
    let (sender, receiver) = mpsc::channel::<Vec<u8>>();
    let sum = thread::scope(|scope| {
        let summing = scope.spawn(move || {
            let mut sum = brick_image::Sum::new();
            for _ in 0..frames {
                let data = receiver
                    .recv()
                    .map_err(|_| Error::Failed(t!("camera-webcam-no-picture")))?;
                add(&mut sum, format, &data)?;
            }
            Ok(sum)
        });
        let mut failed = None;
        for _ in 0..frames {
            match read() {
                // Sending fails once a frame could not be added, which the
                // sum reports.
                Ok(data) => {
                    if sender.send(data).is_err() {
                        break;
                    }
                }
                Err(e) => {
                    failed = Some(e);
                    break;
                }
            }
        }
        drop(sender);
        let sum = summing
            .join()
            .unwrap_or_else(|_| Err(Error::Failed(t!("camera-webcam-no-picture"))));
        // A webcam gone while the frames were read is reported as gone.
        match failed {
            Some(e) => Err(e),
            None => sum,
        }
    })?;
    Capture::from_sum(sum)
}

/// Adds a frame to `sum`. A motion JPEG frame is decoded straight into it,
/// on every core.
fn add(sum: &mut brick_image::Sum, format: PixFormat, data: &[u8]) -> Result<()> {
    let size_changed = || Error::Failed(t!("camera-webcam-averaging-size-changed"));
    if format.fourcc == FourCc::MJPG {
        match sum.add_jpeg(data) {
            Some(true) => return Ok(()),
            Some(false) => return Err(size_changed()),
            // A kind of JPEG only a decoder of every kind reads.
            None => {}
        }
    }
    let frame = decode(format, data)?;
    if sum.add(frame.width, frame.height, &frame.rgba) {
        Ok(())
    } else {
        Err(size_changed())
    }
}

/// A capture of one frame. A motion JPEG frame that carries its Huffman
/// tables is a complete JPEG, so it is kept as the webcam sent it; any
/// other frame is encoded.
pub(super) fn single(format: PixFormat, data: Vec<u8>) -> Result<Capture> {
    if format.fourcc == FourCc::MJPG && has_huffman_tables(&data) {
        return Capture::from_jpeg(data);
    }
    let frame = decode_capture(format, &data)?;
    Capture::from_rgba(frame.width, frame.height, frame.rgba)
}

/// A frame as RGBA pixels, as live view shows it.
fn decode(format: PixFormat, data: &[u8]) -> Result<Frame> {
    if format.fourcc != FourCc::MJPG {
        let rgba = v4l2::yuyv_to_rgba(data, format)
            .ok_or_else(|| Error::Failed(t!("camera-webcam-unreadable-frame")))?;
        return Ok(Frame {
            width: format.width,
            height: format.height,
            rgba,
        });
    }
    let rgba = image::load_from_memory_with_format(data, image::ImageFormat::Jpeg)
        .map_err(|e| {
            Error::Failed(t!(
                "camera-webcam-unreadable-frame-error",
                error = e.to_string()
            ))
        })?
        .into_rgba8();
    Ok(Frame {
        width: rgba.width(),
        height: rgba.height(),
        rgba: rgba.into_raw(),
    })
}

/// A frame as RGBA pixels for a capture: a motion JPEG frame is decoded on
/// every core (R15), unless it is a kind of JPEG only a decoder of every
/// kind reads.
fn decode_capture(format: PixFormat, data: &[u8]) -> Result<Frame> {
    if format.fourcc == FourCc::MJPG
        && let Some(image) = brick_image::decode(data)
    {
        return Ok(Frame {
            width: image.width,
            height: image.height,
            rgba: image.pixels,
        });
    }
    decode(format, data)
}

fn error(e: &io::Error, context: &str) -> Error {
    if v4l2::is_disconnected(e) {
        Error::Disconnected(t!("camera-webcam-disconnected"))
    } else {
        Error::Failed(t!(
            "camera-error-context",
            context = context,
            error = e.to_string()
        ))
    }
}

fn has_huffman_tables(jpeg: &[u8]) -> bool {
    jpeg.windows(2).any(|w| w == [0xff, 0xc4])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_not_repeated() {
        assert_eq!(
            display_name("Laptop Camera: Laptop Camera"),
            "Laptop Camera"
        );
        assert_eq!(display_name("C920: HD Pro"), "C920: HD Pro");
    }
}
