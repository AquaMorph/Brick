//! Webcams on Windows through Media Foundation (C2).
//!
//! Webcams do not have a shutter speed, aperture, or ISO. They offer what
//! Windows exposes instead: exposure time (shown as a shutter speed), gain,
//! white balance, focus, zoom, brightness, contrast, saturation, and
//! sharpness, where the device has them (CT1). A Logitech webcam also
//! offers HDR, tint, field of view, Show Mode, and vibrance, the last four
//! from Logitech's video pipe, an extension unit Windows offers only as
//! kernel streaming properties ([`uvc`]). Automatic exposure, white
//! balance, and focus are turned off when the webcam is opened, so the
//! picture does not flicker between frames (C8), and so is Show Mode, so it
//! does not reframe the picture by itself. A capture can average several
//! frames to lower the noise (C11).

use std::io;
use std::time::{Duration, Instant};

use brick_mediafoundation::{self as mf, Device};

use super::uvc::{self, Uvc};
use super::webcam::{self, Range, Restart};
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

/// The settings offered and the control behind each, in the order they
/// are shown in (CT1).
const CONTROLS: [(Setting, Source); 14] = [
    (
        Setting::ShutterSpeed,
        Source::Windows(mf::Control::Exposure),
    ),
    (Setting::Gain, Source::Windows(mf::Control::Gain)),
    (
        Setting::Hdr,
        Source::Windows(mf::Control::BacklightCompensation),
    ),
    (
        Setting::WhiteBalance,
        Source::Windows(mf::Control::WhiteBalance),
    ),
    (Setting::Tint, Source::VideoPipe(uvc::Control::Tint)),
    (Setting::Focus, Source::Windows(mf::Control::Focus)),
    (Setting::Zoom, Source::Windows(mf::Control::Zoom)),
    (
        Setting::FieldOfView,
        Source::VideoPipe(uvc::Control::FieldOfView),
    ),
    (Setting::ShowMode, Source::VideoPipe(uvc::Control::ShowMode)),
    (
        Setting::Brightness,
        Source::Windows(mf::Control::Brightness),
    ),
    (Setting::Contrast, Source::Windows(mf::Control::Contrast)),
    (
        Setting::Saturation,
        Source::Windows(mf::Control::Saturation),
    ),
    (Setting::Vibrance, Source::VideoPipe(uvc::Control::Vibrance)),
    (Setting::Sharpness, Source::Windows(mf::Control::Sharpness)),
];

/// Where a setting's control is found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Source {
    /// A control Windows offers through DirectShow's interfaces.
    Windows(mf::Control),
    /// A control of Logitech's video pipe.
    VideoPipe(uvc::Control),
}

impl Source {
    /// Whether changing the control restarts the webcam's picture
    /// ([`uvc::Control::restarts_picture`]). Backlight compensation is only
    /// offered, as HDR, on a Logitech webcam, whose picture it restarts.
    fn restarts_picture(self) -> bool {
        match self {
            Source::Windows(control) => control == mf::Control::BacklightCompensation,
            Source::VideoPipe(control) => control.restarts_picture(),
        }
    }
}

/// The video pipe through the kernel streaming properties of Windows' USB
/// Video Class driver, which finds the unit itself, so its ID is unused.
/// The driver takes the request for each answer apart from the others.
impl uvc::Transport for mf::ExtensionUnit {
    fn get(&self, _unit: u8, selector: u8, request: u8, length: u16) -> io::Result<Vec<u8>> {
        match request {
            uvc::GET_LEN => Ok(self.length(selector)?.to_le_bytes().to_vec()),
            uvc::GET_CUR => mf::ExtensionUnit::get(self, selector, length),
            uvc::GET_DEF => self.default(selector, length),
            uvc::GET_MIN => Ok(self.range(selector, length)?.minimum),
            uvc::GET_MAX => Ok(self.range(selector, length)?.maximum),
            uvc::GET_RES => Ok(self.range(selector, length)?.step),
            _ => Err(io::Error::new(
                io::ErrorKind::Unsupported,
                t!("camera-webcam-no-control"),
            )),
        }
    }

    fn set(&self, _unit: u8, selector: u8, value: &[u8]) -> io::Result<()> {
        mf::ExtensionUnit::set(self, selector, value)
    }
}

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
    source: Source,
    /// Labels and the control values they stand for, in increasing order.
    choices: Vec<(String, i32)>,
    /// The choice nearest the device's own default (CT1).
    default: Option<String>,
}

struct Webcam {
    /// Whether the activity light can be set (C20).
    led_enabled: bool,
    device: Device,
    /// Logitech's video pipe, on a webcam that has it.
    video_pipe: Option<Uvc<mf::ExtensionUnit>>,
    /// Logitech's peripheral extension unit, on a webcam that has it.
    peripheral: Option<Uvc<mf::ExtensionUnit>>,
    controls: Vec<WebcamControl>,
    /// Whether live view is on, as asked for. The webcam may stream with
    /// it off, for a change or a capture, or while its picture has not
    /// come back after a change ([`Self::settle`]).
    live: bool,
    /// How many frames a capture averages (C11).
    averaging: u16,
    /// The restart after a change whose picture did not come back
    /// ([`Self::wait_for_picture`]), so the webcam is sent no control
    /// requests until it is seen to be over.
    unrecovered: Option<Restart>,
}

impl Webcam {
    fn open(device: Device) -> Result<Self> {
        let video_pipe = device
            .extension_unit(
                uvc::VIDEO_PIPE_GUID,
                &uvc::Control::VIDEO_PIPE.map(uvc::Control::selector),
            )
            .map(Uvc::found_video_pipe);
        let peripheral = device
            .extension_unit(
                uvc::PERIPHERAL_GUID,
                &[uvc::Control::ActivityLed.selector()],
            )
            .map(Uvc::found_peripheral);
        let mut webcam = Self {
            led_enabled: peripheral.as_ref().is_some_and(Uvc::has_activity_led),
            peripheral,
            device,
            video_pipe,
            controls: Vec::new(),
            averaging: 1,
            live: false,
            unrecovered: None,
        };
        webcam.fix_automatic();
        webcam.find_controls();
        webcam.turn_off_sharpening_and_show_mode();
        // A webcam whose picture did not come back is sent no requests.
        if webcam.offers(Setting::ShutterSpeed) && webcam.unrecovered.is_none() {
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

    /// Sharpening is better done when the film is finished, where it can
    /// be undone, and Show Mode reframes and turns the picture over by
    /// itself when the webcam is tilted, so the webcam starts with neither
    /// (CT1). The first choice of each is none or off.
    fn turn_off_sharpening_and_show_mode(&mut self) {
        let off: Vec<(Source, i32)> = self
            .controls
            .iter()
            .filter(|c| matches!(c.setting, Setting::Sharpness | Setting::ShowMode))
            .filter_map(|c| Some((c.source, c.choices.first()?.1)))
            .collect();
        for (source, none) in off {
            let _ = self.set_control(source, none);
        }
    }

    /// The control's value.
    fn read(&self, source: Source) -> io::Result<i32> {
        match source {
            Source::Windows(control) => self.device.get(control),
            Source::VideoPipe(control) => self.uvc()?.get(control),
        }
    }

    /// Sets a control by hand.
    fn write(&self, source: Source, value: i32) -> io::Result<()> {
        match source {
            Source::Windows(control) => self.device.set(control, value),
            Source::VideoPipe(control) => self.uvc()?.set(control, value),
        }
    }

    fn uvc(&self) -> io::Result<&Uvc<mf::ExtensionUnit>> {
        self.video_pipe.as_ref().ok_or_else(|| {
            io::Error::new(io::ErrorKind::Unsupported, t!("camera-webcam-no-control"))
        })
    }

    /// Sets a control. A change that restarts the webcam's picture is only
    /// made where the control is not at the value already, and is made
    /// while the webcam runs, starting it for the change if it is not, and
    /// waited out ([`Self::wait_for_picture`]) even where the webcam
    /// answered the request badly, as it may have made the change all the
    /// same, unless it is gone ([`webcam::send_restarting`]). A webcam
    /// whose picture did not come back after an earlier change is first
    /// waited for until it is steady, as it is sent no request before.
    fn set_control(&mut self, source: Source, value: i32) -> Result<()> {
        if let Some(restart) = self.resumed() {
            self.running(|webcam| webcam.wait_for_picture(restart))?
                .map_err(|e| error(&e, &t!("camera-webcam-refused-setting")))?;
        }
        let refused = |e: &io::Error| error(e, &t!("camera-webcam-refused-setting"));
        if !source.restarts_picture() {
            return self.write(source, value).map_err(|e| refused(&e));
        }
        let current = self.read(source);
        if current.as_ref().is_ok_and(|current| *current == value) {
            return Ok(());
        }
        self.running(|webcam| {
            let sent = webcam::send_restarting(current, value, mf::is_disconnected, || {
                webcam.write(source, value)
            })?;
            match sent {
                None => Ok(()),
                // A picture that did not come back matters more than how
                // the request was answered.
                Some(answer) => webcam
                    .wait_for_picture(Restart::new(Instant::now()))
                    .and(answer),
            }
        })?
        .map_err(|e| refused(&e))
    }

    /// Runs `change` while the webcam runs, starting it first if it is not
    /// and stopping it after where live view is off ([`Self::settle`]), as
    /// a webcam's picture can only be seen to restart while it sends
    /// pictures. A webcam started for the change is only ready for it once
    /// it sends a picture.
    fn running<T>(&mut self, change: impl FnOnce(&mut Self) -> T) -> Result<T> {
        let was_running = self.device.is_running();
        if !was_running {
            self.device
                .set_running(true)
                .map_err(|e| error(&e, &t!("camera-webcam-start-failed")))?;
            if let Err(e) = self.device.next_frame(FRAME_TIMEOUT) {
                let _ = self.device.set_running(false);
                return Err(error(&e, &t!("camera-webcam-no-picture")));
            }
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

    /// The restart an unrecovered webcam's picture is waited for again
    /// with, from now ([`Restart::resume`]), or `None` if it is not
    /// unrecovered.
    fn resumed(&self) -> Option<Restart> {
        self.unrecovered
            .as_ref()
            .map(|restart| restart.resume(Instant::now()))
    }

    /// Waits until `restart` tells the webcam's picture is back. One that
    /// does not come back leaves the webcam unrecovered, sent no control
    /// requests until its restart is seen to be over, and is an error. Called
    /// while running.
    fn wait_for_picture(&mut self, mut restart: Restart) -> io::Result<()> {
        let device = &mut self.device;
        let result = webcam::wait_for_picture(&mut restart, FRAME_TIMEOUT, |timeout| {
            device.next_frame(timeout).map(|_| ())
        });
        self.unrecovered = result.is_err().then_some(restart);
        result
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
        let logitech = self.video_pipe.as_ref().is_some_and(Uvc::logitech);
        for (setting, source) in CONTROLS {
            // Other webcams' backlight compensation is not known to be HDR.
            if setting == Setting::Hdr && !logitech {
                continue;
            }
            let Some((range, device_default)) = self.range(source) else {
                continue;
            };
            let choices = match setting {
                // Windows gives exposure time as a power of two in seconds,
                // not in the 100 µs units the other platforms use.
                Setting::ShutterSpeed => webcam::log2_exposure_choices(range),
                _ => webcam::choices(setting, range),
            };
            let default = webcam::default_choice(setting, &choices, device_default);
            if !choices.is_empty() {
                self.controls.push(WebcamControl {
                    setting,
                    source,
                    choices,
                    default,
                });
            }
        }
    }

    /// The values a control takes by hand and the one it starts with, or
    /// `None` if the webcam does not have it or only sets it itself.
    fn range(&self, source: Source) -> Option<(Range, Option<i32>)> {
        match source {
            Source::Windows(control) => {
                let range = self.device.range(control).ok().filter(|r| r.manual)?;
                Some((
                    Range {
                        minimum: range.minimum,
                        maximum: range.maximum,
                        step: range.step,
                    },
                    Some(range.default),
                ))
            }
            Source::VideoPipe(control) => {
                let uvc = self.video_pipe.as_ref().filter(|uvc| uvc.has(control))?;
                let range = uvc.range(control).ok()?;
                Some((range, uvc.default(control).ok()))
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

    /// Changes the frame size, which restarts the webcam's stream, so an
    /// unrecovered webcam's picture is first waited for until it is steady,
    /// as for a control change.
    fn set_resolution(&mut self, value: &str) -> Result<()> {
        let (width, height) = self
            .device
            .sizes()
            .into_iter()
            .find(|(w, h)| resolution_label(*w, *h) == value)
            .ok_or_else(|| {
                Error::Failed(t!("camera-webcam-unsupported-resolution", value = value))
            })?;
        if let Some(restart) = self.resumed() {
            self.running(|webcam| webcam.wait_for_picture(restart))?
                .map_err(|e| error(&e, &t!("camera-webcam-refused-resolution")))?;
        }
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

impl Webcam {
    /// The activity light, on a webcam whose light can be set and that can
    /// be sent requests (C20).
    fn led(&self) -> Option<&Uvc<mf::ExtensionUnit>> {
        self.peripheral
            .as_ref()
            .filter(|_| self.led_enabled && self.unrecovered.is_none())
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
        if self.unrecovered.is_some() {
            return settings;
        }
        for control in &self.controls {
            let Ok(value) = self.read(control.source) else {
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
        let (source, raw) = self
            .controls
            .iter()
            .filter(|c| c.setting == setting)
            .find_map(|c| {
                let raw = webcam::value(setting, &c.choices, value)?;
                Some((c.source, raw))
            })
            .ok_or_else(|| {
                Error::Failed(t!(
                    "camera-webcam-unsupported-setting",
                    setting = setting.in_sentence(),
                    value = value
                ))
            })?;
        self.set_control(source, raw)
    }

    fn power_line_frequency(&self) -> Option<i32> {
        if self.unrecovered.is_some() {
            return None;
        }
        self.device.power_line_frequency(None).ok()
    }

    fn set_power_line_frequency(&mut self, value: i32) -> Result<()> {
        self.device
            .power_line_frequency(Some(value))
            .map(|_| ())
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
