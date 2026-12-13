//! Webcams on Windows through Media Foundation (C2).
//!
//! Webcams do not have a shutter speed, aperture, or ISO. They offer what
//! Windows exposes instead: exposure time (shown as a shutter speed), gain,
//! white balance, focus, zoom, brightness, contrast, saturation, and
//! sharpness, where the device has them (CT1). Automatic
//! exposure, white balance, and focus are turned off when the webcam is
//! opened, so the picture does not flicker between frames (C8). A capture
//! can average several frames to lower the noise (C11).

use std::io;
use std::time::Duration;

use brick_mediafoundation::{self as mf, Device};

use super::webcam::{self, Range};
use super::{Backend, Camera, CameraInfo, CameraSettings, Capture, Control, Error, Frame, Result};
use super::{Setting, resolution_label};

const ID_PREFIX: &str = "mediafoundation:";
const FRAME_TIMEOUT: Duration = Duration::from_secs(2);
/// Frames dropped after the camera starts for a capture, while the sensor
/// settles.
const WARM_UP_FRAMES: usize = 3;
/// Frames read before judging the exposure, so it has time to settle.
const SETTLE_FRAMES: usize = 15;
/// A mean brightness below this is a black frame.
const BLACK: f64 = 3.0;

/// The settings offered and the control behind each.
const CONTROLS: [(Setting, mf::Control); 9] = [
    (Setting::ShutterSpeed, mf::Control::Exposure),
    (Setting::Gain, mf::Control::Gain),
    (Setting::WhiteBalance, mf::Control::WhiteBalance),
    (Setting::Focus, mf::Control::Focus),
    (Setting::Zoom, mf::Control::Zoom),
    (Setting::Brightness, mf::Control::Brightness),
    (Setting::Contrast, mf::Control::Contrast),
    (Setting::Saturation, mf::Control::Saturation),
    (Setting::Sharpness, mf::Control::Sharpness),
];

pub struct MediaFoundationBackend;

impl Backend for MediaFoundationBackend {
    fn detect(&mut self) -> Vec<CameraInfo> {
        mf::devices().iter().map(camera_info).collect()
    }

    fn open(&mut self, id: &str) -> Result<Box<dyn Camera>> {
        let link = id
            .strip_prefix(ID_PREFIX)
            .ok_or_else(|| Error::Failed(t!("camera-webcam-not-connected")))?;
        let device = Device::open(link).map_err(|e| error(&e, &t!("camera-webcam-open-failed")))?;
        Ok(Box::new(Webcam::open(device)?))
    }
}

/// The symbolic link stays the same while the webcam is plugged into the
/// same port, so it is found again after it is plugged back in (C5).
fn camera_info(device: &mf::DeviceInfo) -> CameraInfo {
    CameraInfo {
        id: format!("{ID_PREFIX}{}", device.link),
        name: device.name.clone(),
    }
}

struct WebcamControl {
    setting: Setting,
    control: mf::Control,
    /// Labels and the control values they stand for, in increasing order.
    choices: Vec<(String, i32)>,
    /// The choice nearest the device's own default (CT1).
    default: Option<String>,
}

struct Webcam {
    device: Device,
    controls: Vec<WebcamControl>,
    /// How many frames a capture averages (C11).
    averaging: u16,
}

impl Webcam {
    fn open(device: Device) -> Result<Self> {
        let mut webcam = Self {
            device,
            controls: Vec::new(),
            averaging: 1,
        };
        webcam.fix_automatic();
        webcam.find_controls();
        webcam.turn_off_sharpening();
        if webcam.offers(Setting::ShutterSpeed) {
            webcam
                .device
                .set_running(true)
                .map_err(|e| error(&e, &t!("camera-webcam-start-failed")))?;
            webcam.check_manual_exposure();
            webcam
                .device
                .set_running(false)
                .map_err(|e| error(&e, &t!("camera-webcam-stop-failed")))?;
        }
        Ok(webcam)
    }

    fn offers(&self, setting: Setting) -> bool {
        self.controls.iter().any(|c| c.setting == setting)
    }

    /// Sharpening is better done when the film is finished, where it can be
    /// undone, so the webcam starts with none (CT1).
    fn turn_off_sharpening(&self) {
        for control in self
            .controls
            .iter()
            .filter(|c| c.setting == Setting::Sharpness)
        {
            if let Some((_, none)) = control.choices.first() {
                let _ = self.device.set(control.control, *none);
            }
        }
    }

    /// C8: fixed exposure, white balance, and focus. Not every webcam allows
    /// each of these, so failures are ignored.
    fn fix_automatic(&self) {
        for control in [
            mf::Control::Exposure,
            mf::Control::WhiteBalance,
            mf::Control::Focus,
        ] {
            if self.device.range(control).is_ok_and(|r| r.manual) {
                let _ = self.device.fix(control);
            }
        }
    }

    fn find_controls(&mut self) {
        for (setting, control) in CONTROLS {
            let Ok(range) = self.device.range(control) else {
                continue;
            };
            if !range.manual {
                continue;
            }
            let device_default = range.default;
            let range = Range {
                minimum: range.minimum,
                maximum: range.maximum,
                step: range.step,
            };
            let choices = match setting {
                // Windows gives exposure time as a power of two in seconds,
                // not in the 100 µs units the other platforms use.
                Setting::ShutterSpeed => webcam::log2_exposure_choices(range),
                _ => webcam::choices(setting, range),
            };
            let default = webcam::default_choice(setting, &choices, Some(device_default));
            if !choices.is_empty() {
                self.controls.push(WebcamControl {
                    setting,
                    control,
                    choices,
                    default,
                });
            }
        }
    }

    /// Some webcams send only black frames, or none, in manual exposure. If
    /// so, and automatic exposure gives a picture, automatic exposure is kept
    /// and the exposure time is not offered, since the device does not really
    /// allow fixing it (C8 and CT1). Called while running.
    fn check_manual_exposure(&mut self) {
        if self.brightness().is_some_and(|b| b > BLACK) {
            return;
        }
        if self.device.set_automatic(mf::Control::Exposure).is_err() {
            return;
        }
        if self.brightness().is_some_and(|b| b > BLACK) {
            self.controls.retain(|c| c.setting != Setting::ShutterSpeed);
        } else {
            let _ = self.device.fix(mf::Control::Exposure);
        }
    }

    /// The mean brightness (0 to 255) of a frame taken once the exposure has
    /// had time to settle, or `None` if the webcam sent no picture. Called
    /// while running.
    fn brightness(&mut self) -> Option<f64> {
        let mut last = None;
        for _ in 0..SETTLE_FRAMES {
            match self.device.next_frame(FRAME_TIMEOUT) {
                Ok(image) => last = Some(image),
                Err(_) => break,
            }
        }
        last.map(|image| webcam::mean_brightness(&image.rgba))
    }

    fn set_resolution(&mut self, value: &str) -> Result<()> {
        let (width, height) = self
            .device
            .sizes()
            .into_iter()
            .find(|(w, h)| resolution_label(*w, *h) == value)
            .ok_or_else(|| {
                Error::Failed(t!("camera-webcam-unsupported-resolution", value = value))
            })?;
        self.device
            .set_size(width, height)
            .map_err(|e| error(&e, &t!("camera-webcam-refused-resolution")))
    }

    /// The next frame after dropping `skip` frames.
    fn take(&mut self, skip: usize) -> Result<mf::Image> {
        let mut read = || {
            self.device
                .next_frame(FRAME_TIMEOUT)
                .map_err(|e| error(&e, &t!("camera-webcam-no-picture")))
        };
        for _ in 0..skip {
            read()?;
        }
        read()
    }
}

impl Camera for Webcam {
    fn controls(&self) -> Vec<Control> {
        let resolution = Control {
            setting: Setting::Resolution,
            default: None,
            choices: self
                .device
                .sizes()
                .into_iter()
                .map(|(w, h)| resolution_label(w, h))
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
        let (width, height) = self.device.size();
        let mut settings = CameraSettings::default();
        settings.set(Setting::Resolution, Some(resolution_label(width, height)));
        settings.set(
            Setting::FrameAveraging,
            Some(super::frame_averaging_label(self.averaging)),
        );
        for control in &self.controls {
            let Ok(value) = self.device.get(control.control) else {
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
        let (control, raw) = self
            .controls
            .iter()
            .filter(|c| c.setting == setting)
            .find_map(|c| {
                let raw = webcam::value(setting, &c.choices, value)?;
                Some((c.control, raw))
            })
            .ok_or_else(|| {
                Error::Failed(t!(
                    "camera-webcam-unsupported-setting",
                    setting = setting.in_sentence(),
                    value = value
                ))
            })?;
        self.device
            .set(control, raw)
            .map_err(|e| error(&e, &t!("camera-webcam-refused-setting")))
    }

    fn set_live_view(&mut self, on: bool) -> Result<()> {
        // Stopping turns the webcam's light off.
        self.device
            .set_running(on)
            .map_err(|e| error(&e, &t!("camera-webcam-start-failed")))
    }

    fn live_view(&mut self) -> Result<Frame> {
        if !self.device.is_running() {
            return Err(Error::Failed(t!("camera-live-view-off")));
        }
        // Older frames are dropped so live view never lags (CT2).
        let image = self
            .device
            .latest_frame(FRAME_TIMEOUT)
            .map_err(|e| error(&e, &t!("camera-no-live-view-frame")))?;
        Ok(Frame {
            width: image.width,
            height: image.height,
            rgba: image.rgba,
        })
    }

    /// Webcams have no shutter: a capture is the next frame the webcam sends,
    /// or the average of the next few (C11).
    /// Frames already waiting were taken before the capture was asked for,
    /// possibly with the animator's hand still in the shot, so they are
    /// skipped.
    fn capture(&mut self) -> Result<Capture> {
        let was_running = self.device.is_running();
        if !was_running {
            self.set_live_view(true)?;
        }
        // Frames after the first follow it, for averaging (C11).
        let skip = if was_running { 0 } else { WARM_UP_FRAMES };
        let result = webcam::average(self.averaging, |index| {
            let image = self.take(if index == 0 { skip } else { 0 })?;
            Ok(Frame {
                width: image.width,
                height: image.height,
                rgba: image.rgba,
            })
        });
        if !was_running {
            let _ = self.device.set_running(false);
        }
        result
    }
}

fn error(e: &io::Error, context: &str) -> Error {
    match e.kind() {
        _ if mf::is_disconnected(e) => Error::Disconnected(t!("camera-webcam-disconnected")),
        io::ErrorKind::PermissionDenied => Error::Failed(t!("camera-webcam-not-allowed-windows")),
        io::ErrorKind::ResourceBusy => Error::Failed(t!("camera-webcam-in-use")),
        _ => Error::Failed(t!(
            "camera-error-context",
            context = context,
            error = e.to_string()
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_keep_the_symbolic_link() {
        let info = camera_info(&mf::DeviceInfo {
            link: r"\\?\usb#vid_046d&pid_085e&mi_00#7&1a2b3c&0&0000#{e5323777}\global".into(),
            name: "Logitech BRIO".into(),
        });
        assert_eq!(
            info.id,
            r"mediafoundation:\\?\usb#vid_046d&pid_085e&mi_00#7&1a2b3c&0&0000#{e5323777}\global"
        );
        assert_eq!(info.name, "Logitech BRIO");
    }

    #[test]
    fn errors_are_translated() {
        let gone = io::Error::new(io::ErrorKind::NotConnected, "gone");
        assert!(matches!(error(&gone, "x"), Error::Disconnected(_)));
        let busy = io::Error::new(io::ErrorKind::ResourceBusy, "busy");
        assert!(matches!(error(&busy, "x"), Error::Failed(m) if m == t!("camera-webcam-in-use")));
    }
}
