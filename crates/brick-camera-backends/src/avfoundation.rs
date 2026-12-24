//! Webcams on macOS through AVFoundation (C2).
//!
//! AVFoundation sends the picture but does not let programs set a webcam's
//! exposure time, gain, white balance, or focus. USB Video Class webcams
//! offer them through USB control requests instead ([`uvc`]), so those are
//! used where the webcam has them, along with its zoom and picture
//! adjustments, and on a Logitech webcam its HDR, tint, field of view,
//! Show Mode, and vibrance (CT1). Automatic exposure, white balance,
//! and focus are turned off when the webcam is opened, so the picture does
//! not flicker between frames (C8), and so is Show Mode, so it does not
//! reframe the picture by itself. Webcams that are not USB Video Class
//! devices, such as built in cameras, only offer the resolution; their
//! automatic settings are locked once they have settled instead. Every
//! webcam can average several frames for a capture to lower the noise (C11).

use std::io;
use std::time::{Duration, Instant};

use brick_avfoundation::{self as avf, Device};

use super::uvc::{self, Uvc};
use super::webcam::{self, Restart};
use super::{Backend, Camera, CameraInfo, CameraSettings, Capture, Control, Error, Frame, Result};
use super::{Setting, resolution_label};

const ID_PREFIX: &str = "avfoundation:";
const FRAME_TIMEOUT: Duration = Duration::from_secs(2);
/// Frames dropped after the camera starts for a capture, while the sensor
/// settles.
const WARM_UP_FRAMES: usize = 3;
/// Frames read before judging or locking the exposure, so it has time to
/// settle.
const SETTLE_FRAMES: usize = 15;
/// A mean brightness below this is a black frame.
const BLACK: f64 = 3.0;
pub struct AvFoundationBackend;

impl Backend for AvFoundationBackend {
    fn detect(&mut self) -> Vec<CameraInfo> {
        avf::devices().iter().map(camera_info).collect()
    }

    fn open(&mut self, id: &str) -> Result<Box<dyn Camera>> {
        let unique_id = id
            .strip_prefix(ID_PREFIX)
            .ok_or_else(|| Error::Failed(t!("camera-webcam-not-connected")))?;
        let device =
            Device::open(unique_id).map_err(|e| error(&e, &t!("camera-webcam-open-failed")))?;
        Ok(Box::new(Webcam::open(device, unique_id)?))
    }
}

/// AVFoundation's unique ID stays the same across reconnects and reboots,
/// so the webcam is found again after it is plugged back in (C5).
fn camera_info(device: &avf::DeviceInfo) -> CameraInfo {
    CameraInfo {
        id: format!("{ID_PREFIX}{}", device.unique_id),
        name: device.name.clone(),
    }
}

/// A setting offered through a USB Video Class control.
struct WebcamControl {
    setting: Setting,
    control: uvc::Control,
    /// Labels and the control values they stand for, in increasing order.
    choices: Vec<(String, i32)>,
    /// The choice nearest the device's own default (CT1).
    default: Option<String>,
}

struct Webcam {
    /// Whether the activity light can be set (C20).
    led_enabled: bool,
    device: Device,
    /// Reached through [`Self::uvc`].
    uvc: Option<Uvc<uvc::Usb>>,
    controls: Vec<WebcamControl>,
    /// Whether live view is on, as asked for. The webcam may stream with
    /// it off, for a change or a capture, or while its picture has not
    /// come back after a change ([`Self::settle`]).
    live: bool,
    /// How many frames a capture averages (C11).
    averaging: u16,
    /// The restart after a change whose picture did not come back
    /// ([`Self::wait_for_restart`]), so the webcam is sent no control
    /// requests until it is seen to be over.
    unrecovered: Option<Restart>,
}

impl Webcam {
    fn open(device: Device, unique_id: &str) -> Result<Self> {
        let uvc = Uvc::open(unique_id);
        let mut webcam = Self {
            led_enabled: uvc.as_ref().is_some_and(Uvc::has_activity_led),
            device,
            uvc,
            controls: Vec::new(),
            averaging: 1,
            live: false,
            unrecovered: None,
        };
        webcam.streaming(|webcam| {
            if webcam.uvc.is_some() {
                webcam.fix_automatic();
                webcam.find_controls();
                webcam.turn_off_sharpening_and_show_mode();
                webcam.check_manual_exposure();
            } else {
                // Without USB Video Class controls, the automatic settings
                // find the scene and are then fixed where the webcam allows
                // it (C8). The webcam is still usable if it does not.
                webcam.brightness();
                let _ = webcam.device.lock_automatic();
            }
        })?;
        Ok(webcam)
    }

    /// Runs `change` while the webcam is streaming, starting it first if it
    /// is not. Some webcams send frames nothing can decode, until they are
    /// plugged in again, after their exposure mode is changed while they are
    /// not streaming, so controls are only ever changed in here. It is
    /// stopped after where live view is off ([`Self::settle`]).
    fn streaming<T>(&mut self, change: impl FnOnce(&mut Self) -> T) -> Result<T> {
        let was_running = self.device.is_running();
        if !was_running {
            self.device
                .set_running(true)
                .map_err(|e| error(&e, &t!("camera-webcam-start-failed")))?;
            // The webcam is only ready for changes once it sends pictures.
            let _ = self.device.next_frame(FRAME_TIMEOUT);
        }
        let result = change(self);
        self.settle()?;
        Ok(result)
    }

    /// Stops the webcam's stream if live view is off, unless its picture
    /// has not come back after a change: an MX Brio stopped while its
    /// picture restarts stops answering, so the stream is left running
    /// until steady frames show the restart is over, which the next control
    /// or resolution change waits for.
    fn settle(&mut self) -> Result<()> {
        if self.live || self.unrecovered.is_some() || !self.device.is_running() {
            return Ok(());
        }
        self.device
            .set_running(false)
            .map_err(|e| error(&e, &t!("camera-webcam-stop-failed")))
    }

    /// The webcam's USB Video Class controls, unless its picture has not
    /// come back after a change that restarts it, when an MX Brio sent a
    /// request stops answering until it is plugged in again
    /// ([`Self::wait_for_restart`]). Every control request goes through
    /// here. An unrecovered webcam can still be opened, show live view, and
    /// capture, which need no control requests; failing to open it instead
    /// would have it opened again, and sent requests, at once.
    fn uvc(&self) -> Option<&Uvc<uvc::Usb>> {
        self.uvc.as_ref().filter(|_| self.unrecovered.is_none())
    }

    /// C8: fixed exposure, white balance, and focus. Not every webcam allows
    /// each of these, so failures are ignored. Called while streaming.
    fn fix_automatic(&self) {
        let Some(uvc) = self.uvc() else {
            return;
        };
        if uvc.exposure_modes() & uvc::EXPOSURE_MANUAL != 0 {
            let _ = uvc.set(uvc::Control::AutoExposureMode, uvc::EXPOSURE_MANUAL);
        }
        for control in [
            uvc::Control::AutoExposurePriority,
            uvc::Control::WhiteBalanceAuto,
            uvc::Control::FocusAuto,
        ] {
            if uvc.has(control) {
                let _ = uvc.set(control, 0);
            }
        }
    }

    fn find_controls(&mut self) {
        let Some(uvc) = self.uvc() else {
            return;
        };
        // In the order they are shown in (CT1).
        let wanted = [
            (Setting::ShutterSpeed, uvc::Control::ExposureTime),
            (Setting::Gain, uvc::Control::Gain),
            (Setting::Hdr, uvc::Control::BacklightCompensation),
            (Setting::WhiteBalance, uvc::Control::WhiteBalanceTemperature),
            (Setting::Tint, uvc::Control::Tint),
            (Setting::Focus, uvc::Control::FocusAbsolute),
            (Setting::Zoom, uvc::Control::ZoomAbsolute),
            (Setting::FieldOfView, uvc::Control::FieldOfView),
            (Setting::ShowMode, uvc::Control::ShowMode),
            (Setting::Brightness, uvc::Control::Brightness),
            (Setting::Contrast, uvc::Control::Contrast),
            (Setting::Saturation, uvc::Control::Saturation),
            (Setting::Vibrance, uvc::Control::Vibrance),
            (Setting::Sharpness, uvc::Control::Sharpness),
        ];
        let mut found = Vec::new();
        for (setting, control) in wanted {
            if setting == Setting::ShutterSpeed && uvc.exposure_modes() & uvc::EXPOSURE_MANUAL == 0
            {
                continue;
            }
            // Other webcams' backlight compensation is not known to be HDR.
            if setting == Setting::Hdr && !uvc.logitech() {
                continue;
            }
            let Ok(range) = uvc.range(control) else {
                continue;
            };
            let choices = webcam::choices(setting, range);
            let default = webcam::default_choice(setting, &choices, uvc.default(control).ok());
            if !choices.is_empty() {
                found.push(WebcamControl {
                    setting,
                    control,
                    choices,
                    default,
                });
            }
        }
        self.controls.extend(found);
    }

    /// Sharpening is better done when the film is finished, where it can be
    /// undone, and Show Mode reframes and turns the picture over by itself
    /// when the webcam is tilted, so the webcam starts with neither (CT1).
    /// The first choice of each is none or off. Called while streaming.
    fn turn_off_sharpening_and_show_mode(&mut self) {
        let off: Vec<(uvc::Control, i32)> = self
            .controls
            .iter()
            .filter(|c| matches!(c.setting, Setting::Sharpness | Setting::ShowMode))
            .filter_map(|c| Some((c.control, c.choices.first()?.1)))
            .collect();
        for (control, none) in off {
            let _ = self.set_control(control, none);
        }
    }

    /// Sets a control. A change that restarts the webcam's picture is only
    /// made where the control is not at the value already, and is waited
    /// out ([`Self::wait_for_restart`]) even where the webcam answered the
    /// request badly, as it may have made the change all the same, unless
    /// it is gone ([`webcam::send_restarting`]). Called while streaming.
    fn set_control(&mut self, control: uvc::Control, value: i32) -> io::Result<()> {
        let uvc = self.uvc().ok_or_else(|| {
            io::Error::new(io::ErrorKind::Unsupported, t!("camera-webcam-no-control"))
        })?;
        if !control.restarts_picture() {
            return uvc.set(control, value);
        }
        let sent = webcam::send_restarting(uvc.get(control), value, avf::is_disconnected, || {
            uvc.set(control, value)
        })?;
        match sent {
            None => Ok(()),
            // A picture that did not come back matters more than how the
            // request was answered.
            Some(answer) => self.wait_for_restart().and(answer),
        }
    }

    /// Waits for the webcam's picture to come back after a change that
    /// restarts it ([`uvc::Control::restarts_picture`]). Called while
    /// streaming.
    fn wait_for_restart(&mut self) -> io::Result<()> {
        self.wait_for_picture(Restart::new(Instant::now()))
    }

    /// The restart an unrecovered webcam's picture is waited for again
    /// with, from now ([`Restart::resume`]), or `None` if it is not
    /// unrecovered.
    fn resumed(&self) -> Option<Restart> {
        self.unrecovered
            .as_ref()
            .map(|restart| restart.resume(Instant::now()))
    }

    /// Waits until `restart` tells the webcam's picture is back. One that
    /// does not come back leaves the webcam unrecovered ([`Self::uvc`]) and
    /// is an error. Called while streaming.
    fn wait_for_picture(&mut self, mut restart: Restart) -> io::Result<()> {
        let device = &mut self.device;
        let result = webcam::wait_for_picture(&mut restart, FRAME_TIMEOUT, |timeout| {
            device.next_frame(timeout).map(|_| ())
        });
        self.unrecovered = result.is_err().then_some(restart);
        result
    }

    /// Some webcams send only black frames, or none, in manual exposure. If
    /// so, and automatic exposure gives a picture, automatic exposure is kept
    /// and the exposure time is not offered, since the device does not really
    /// allow fixing it (C8). Called while streaming.
    fn check_manual_exposure(&mut self) {
        if !self
            .controls
            .iter()
            .any(|c| c.setting == Setting::ShutterSpeed)
        {
            return;
        }
        if self.brightness().is_some_and(|b| b > BLACK) {
            return;
        }
        let Some(uvc) = self.uvc() else {
            return;
        };
        let modes = uvc.exposure_modes();
        let Some(auto) = [uvc::EXPOSURE_APERTURE_PRIORITY, uvc::EXPOSURE_AUTO]
            .into_iter()
            .find(|mode| modes & mode != 0)
        else {
            return;
        };
        if uvc.set(uvc::Control::AutoExposureMode, auto).is_err() {
            return;
        }
        if self.brightness().is_some_and(|b| b > BLACK) {
            self.controls.retain(|c| c.setting != Setting::ShutterSpeed);
        } else if let Some(uvc) = self.uvc() {
            let _ = uvc.set(uvc::Control::AutoExposureMode, uvc::EXPOSURE_MANUAL);
        }
    }

    /// The mean brightness (0 to 255) of a frame taken once the exposure has
    /// had time to settle, or `None` if the webcam sent no picture. Called
    /// while streaming.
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
}

impl Webcam {
    /// The activity light, on a webcam whose light can be set and that can
    /// be sent requests (C20).
    fn led(&self) -> Option<&Uvc<uvc::Usb>> {
        self.uvc().filter(|_| self.led_enabled)
    }
}

/// The light follows the webcam again for other programs (C20).
impl Drop for Webcam {
    fn drop(&mut self) {
        if let Some(led) = self.led() {
            let _ = led.set_led("Auto");
        }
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
        let mut settings = CameraSettings {
            activity_led: self.led().and_then(Uvc::led_mode),
            ..CameraSettings::default()
        };
        settings.set(Setting::Resolution, Some(resolution_label(width, height)));
        settings.set(
            Setting::FrameAveraging,
            Some(super::frame_averaging_label(self.averaging)),
        );
        // An unrecovered webcam's controls are unknown, as it may or may not
        // have made the change it did not come back from.
        if let Some(uvc) = self.uvc() {
            for control in &self.controls {
                let Ok(value) = uvc.get(control.control) else {
                    continue;
                };
                let nearest = webcam::nearest(&control.choices, value);
                settings.set(control.setting, nearest.map(str::to_owned));
            }
        }
        settings
    }

    fn set(&mut self, setting: Setting, value: &str) -> Result<()> {
        match setting {
            // A new size restarts the webcam's stream, so it waits for an
            // unrecovered picture to be steady as a control change does.
            Setting::Resolution => {
                if let Some(restart) = self.resumed() {
                    self.streaming(|webcam| webcam.wait_for_picture(restart))?
                        .map_err(|e| error(&e, &t!("camera-webcam-refused-resolution")))?;
                }
                return self.set_resolution(value);
            }
            Setting::ActivityLed => {
                return self
                    .led()
                    .ok_or_else(|| Error::Failed(t!("camera-webcam-no-control")))?
                    .set_led(value)
                    .map_err(|e| error(&e, &t!("camera-webcam-refused-setting")));
            }
            Setting::FrameAveraging => {
                self.averaging = webcam::averaging(value)?;
                return Ok(());
            }
            _ => {}
        }
        let unsupported = || {
            Error::Failed(t!(
                "camera-webcam-unsupported-setting",
                setting = setting.in_sentence(),
                value = value
            ))
        };
        let (control, raw) = self
            .controls
            .iter()
            .filter(|c| c.setting == setting)
            .find_map(|c| {
                let raw = webcam::value(setting, &c.choices, value)?;
                Some((c.control, raw))
            })
            .ok_or_else(unsupported)?;
        if self.uvc.is_none() {
            return Err(unsupported());
        }
        self.streaming(|webcam| {
            // Only steady frames tell an unrecovered webcam's picture is
            // back, so it is sent no request until they come.
            if let Some(restart) = webcam.resumed() {
                webcam.wait_for_picture(restart)?;
            }
            webcam.set_control(control, raw)
        })?
        .map_err(|e| error(&e, &t!("camera-webcam-refused-setting")))
    }

    fn power_line_frequency(&self) -> Option<i32> {
        self.uvc()?.get(uvc::Control::PowerLineFrequency).ok()
    }

    fn set_power_line_frequency(&mut self, value: i32) -> Result<()> {
        self.streaming(|webcam| webcam.set_control(uvc::Control::PowerLineFrequency, value))?
            .map_err(|e| error(&e, &t!("camera-webcam-refused-setting")))
    }

    fn set_live_view(&mut self, on: bool) -> Result<()> {
        if !on {
            self.live = false;
            // In Auto mode, stopping turns the webcam's light off.
            return self.settle();
        }
        self.device
            .set_running(true)
            .map_err(|e| error(&e, &t!("camera-webcam-start-failed")))?;
        self.live = true;
        Ok(())
    }

    fn live_view(&mut self) -> Result<Frame> {
        if !self.live || !self.device.is_running() {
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
            self.device
                .set_running(true)
                .map_err(|e| error(&e, &t!("camera-webcam-start-failed")))?;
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
        let _ = self.settle();
        result
    }
}

impl Webcam {
    /// The next frame after dropping `skip` frames.
    fn take(&mut self, skip: usize) -> Result<avf::Image> {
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

fn error(e: &io::Error, context: &str) -> Error {
    if e.kind() == io::ErrorKind::NotConnected {
        Error::Disconnected(t!("camera-webcam-disconnected"))
    } else if e.kind() == io::ErrorKind::PermissionDenied {
        Error::Failed(t!("camera-error", error = e.to_string()))
    } else {
        Error::Failed(t!(
            "camera-error-context",
            context = context,
            error = e.to_string()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_keep_the_unique_id() {
        let info = camera_info(&avf::DeviceInfo {
            unique_id: "0x1234".into(),
            name: "USB Camera".into(),
        });
        assert_eq!(info.id, "avfoundation:0x1234");
        assert_eq!(info.name, "USB Camera");
    }
}
