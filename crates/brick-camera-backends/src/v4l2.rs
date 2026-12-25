//! Webcams on Linux through V4L2 (C2).
//!
//! Webcams do not have a shutter speed, aperture, or ISO. They offer what
//! V4L2 exposes instead: exposure time (shown as a shutter speed), gain,
//! white balance, focus, zoom, brightness, contrast, saturation, and
//! sharpness, where the device has them. A Logitech webcam also offers HDR,
//! tint, field of view, Show Mode, and vibrance (CT1), the last four from
//! Logitech's video pipe, an extension unit V4L2 does not offer, so they
//! are reached through the uvcvideo driver's own requests ([`uvc`]).
//! Automatic exposure, white balance, and focus are turned off when the
//! webcam is opened, so the picture does not flicker between frames (C8),
//! and so is Show Mode, so it does not reframe the picture by itself. A
//! capture can average several frames to lower the noise (C11).

use std::io;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use brick_v4l2::{self as v4l2, Device, FourCc, PixFormat, Stream};

use super::uvc::{self, Uvc};
use super::webcam::{self, Range, Restart};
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

/// Where a setting's control is found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Source {
    /// A V4L2 control, by its ID.
    V4l2(u32),
    /// A control of Logitech's video pipe.
    VideoPipe(uvc::Control),
}

impl Source {
    /// Whether changing the control restarts the webcam's picture
    /// ([`uvc::Control::restarts_picture`]). Backlight compensation is only
    /// offered, as HDR, on a Logitech webcam, whose picture it restarts.
    fn restarts_picture(self) -> bool {
        match self {
            Source::V4l2(id) => id == v4l2::CID_BACKLIGHT_COMPENSATION,
            Source::VideoPipe(control) => control.restarts_picture(),
        }
    }
}

/// The requests the uvcvideo driver passes on to a webcam's extension
/// units, sent on a handle of their own.
struct ExtensionUnits(Device);

impl uvc::Transport for ExtensionUnits {
    fn get(&self, unit: u8, selector: u8, request: u8, length: u16) -> io::Result<Vec<u8>> {
        let mut data = vec![0; usize::from(length)];
        self.0.extension_unit(unit, selector, request, &mut data)?;
        Ok(data)
    }

    fn set(&self, unit: u8, selector: u8, value: &[u8]) -> io::Result<()> {
        let mut data = value.to_vec();
        self.0
            .extension_unit(unit, selector, uvc::SET_CUR, &mut data)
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
    format: PixFormat,
    /// The frame sizes the webcam offers, largest (native) first (C10).
    sizes: Vec<(u32, u32)>,
    stream: Option<Stream>,
    /// Whether live view is on, as asked for. The webcam may stream with
    /// it off, for a change or a capture, or while its picture has not
    /// come back after a change ([`Self::settle`]).
    live: bool,
    /// Logitech's video pipe and peripheral extension units, when present.
    extensions: Option<Uvc<ExtensionUnits>>,
    controls: Vec<WebcamControl>,
    /// How many frames a capture averages (C11).
    averaging: u16,
    /// The restart after a change whose picture did not come back
    /// ([`Self::wait_for_picture`]), so the webcam is sent no control
    /// requests until it is seen to be over.
    unrecovered: Option<Restart>,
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

        let extensions = device.usb_descriptors().ok().and_then(|usb| {
            let units = ExtensionUnits(device.try_clone().ok()?);
            Uvc::extensions(units, &usb.descriptors, usb.interface)
        });
        let logitech = extensions.as_ref().is_some_and(Uvc::logitech);
        let mut webcam = Self {
            device,
            format,
            sizes,
            stream: None,
            live: false,
            led_enabled: extensions.as_ref().is_some_and(Uvc::has_activity_led),
            extensions,
            controls: Vec::new(),
            averaging: 1,
            unrecovered: None,
        };
        // In the order they are shown in (CT1).
        let wanted = [
            (
                Setting::ShutterSpeed,
                Source::V4l2(v4l2::CID_EXPOSURE_ABSOLUTE),
            ),
            (Setting::Gain, Source::V4l2(v4l2::CID_GAIN)),
            (Setting::Hdr, Source::V4l2(v4l2::CID_BACKLIGHT_COMPENSATION)),
            (
                Setting::WhiteBalance,
                Source::V4l2(v4l2::CID_WHITE_BALANCE_TEMPERATURE),
            ),
            (Setting::Tint, Source::VideoPipe(uvc::Control::Tint)),
            (Setting::Focus, Source::V4l2(v4l2::CID_FOCUS_ABSOLUTE)),
            (Setting::Zoom, Source::V4l2(v4l2::CID_ZOOM_ABSOLUTE)),
            (
                Setting::FieldOfView,
                Source::VideoPipe(uvc::Control::FieldOfView),
            ),
            (Setting::ShowMode, Source::VideoPipe(uvc::Control::ShowMode)),
            (Setting::Brightness, Source::V4l2(v4l2::CID_BRIGHTNESS)),
            (Setting::Contrast, Source::V4l2(v4l2::CID_CONTRAST)),
            (Setting::Saturation, Source::V4l2(v4l2::CID_SATURATION)),
            (Setting::Vibrance, Source::VideoPipe(uvc::Control::Vibrance)),
            (Setting::Sharpness, Source::V4l2(v4l2::CID_SHARPNESS)),
        ];
        for (setting, source) in wanted {
            // Other webcams' backlight compensation is not known to be HDR.
            if setting == Setting::Hdr && !logitech {
                continue;
            }
            let Some((range, device_default)) = webcam.range(source) else {
                continue;
            };
            let choices = webcam::choices(setting, range);
            let default = webcam::default_choice(setting, &choices, device_default);
            if !choices.is_empty() {
                webcam.controls.push(WebcamControl {
                    setting,
                    source,
                    choices,
                    default,
                });
            }
        }

        webcam.turn_off_sharpening_and_show_mode();
        webcam.check_manual_exposure();
        // Judging the exposure may leave the webcam streaming, and its
        // light on, with live view off.
        webcam.settle();
        Ok(webcam)
    }

    /// The values a control takes and the one it starts with, or `None` if
    /// the webcam does not have it.
    /// One that cannot be asked about is left out, not the whole webcam.
    fn range(&self, source: Source) -> Option<(Range, Option<i32>)> {
        match source {
            Source::V4l2(id) => {
                let info = self.device.query_control(id).ok().flatten()?;
                let range = Range {
                    minimum: info.minimum,
                    maximum: info.maximum,
                    step: info.step,
                };
                Some((range, Some(info.default)))
            }
            Source::VideoPipe(control) => {
                let uvc = self.extensions.as_ref().filter(|uvc| uvc.has(control))?;
                Some((uvc.range(control).ok()?, uvc.default(control).ok()))
            }
        }
    }

    /// The control's value.
    fn read(&self, source: Source) -> io::Result<i32> {
        match source {
            Source::V4l2(id) => self.device.control(id),
            Source::VideoPipe(control) => self.uvc()?.get(control),
        }
    }

    /// Sends a control its value.
    fn write(&self, source: Source, value: i32) -> io::Result<()> {
        match source {
            Source::V4l2(id) => self.device.set_control(id, value),
            Source::VideoPipe(control) => self.uvc()?.set(control, value),
        }
    }

    fn uvc(&self) -> io::Result<&Uvc<ExtensionUnits>> {
        self.extensions.as_ref().ok_or_else(|| {
            io::Error::new(io::ErrorKind::Unsupported, t!("camera-webcam-no-control"))
        })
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

    /// Sets a control. A change that restarts the webcam's picture is only
    /// made where the control is not at the value already, and is made
    /// while the webcam streams, starting it for the change if it is not,
    /// and waited out ([`Self::wait_for_picture`]) even where the webcam
    /// answered the request badly, as it may have made the change all the
    /// same, unless it is gone ([`webcam::send_restarting`]). A webcam
    /// whose picture did not come back after an earlier change is first
    /// waited for until it is steady, as it is sent no request before.
    fn set_control(&mut self, source: Source, value: i32) -> Result<()> {
        if let Some(restart) = self.resumed() {
            self.streaming(|webcam| webcam.wait_for_picture(restart))?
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
        self.streaming(|webcam| {
            let sent = webcam::send_restarting(current, value, v4l2::is_disconnected, || {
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

    /// Runs `change` while the webcam streams, starting it first if it is
    /// not and stopping it after where live view is off ([`Self::settle`]),
    /// as a webcam's picture can only be seen to restart while it streams.
    /// A webcam started for the change is only ready for it once it sends a
    /// picture.
    fn streaming<T>(&mut self, change: impl FnOnce(&mut Self) -> T) -> Result<T> {
        let was_streaming = self.stream.is_some();
        if !was_streaming {
            let first = self.start()?.next_frame(FRAME_TIMEOUT);
            if let Err(e) = first {
                self.stream = None;
                return Err(error(&e, &t!("camera-webcam-no-picture")));
            }
        }
        let result = change(self);
        self.settle();
        Ok(result)
    }

    /// Stops the webcam's stream if live view is off, unless its picture
    /// has not come back after a change: an MX Brio stopped while its
    /// picture restarts stops answering, so the stream is left running
    /// until steady frames show the restart is over, which the next control
    /// or resolution change waits for.
    fn settle(&mut self) {
        if !self.live && self.unrecovered.is_none() {
            self.stream = None;
        }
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
    /// while streaming.
    fn wait_for_picture(&mut self, mut restart: Restart) -> io::Result<()> {
        let result = match self.stream.as_mut() {
            Some(stream) => webcam::wait_for_picture(&mut restart, FRAME_TIMEOUT, |timeout| {
                stream.next_frame(timeout).map(|_| ())
            }),
            None => Err(io::Error::other(t!("camera-webcam-not-streaming"))),
        };
        self.unrecovered = result.is_err().then_some(restart);
        result
    }

    /// Some webcams send only black frames in manual exposure. If so, and
    /// auto exposure gives a picture, auto exposure is kept and the exposure
    /// time is not offered, since the device does not really allow fixing it
    /// (C8).
    fn check_manual_exposure(&mut self) {
        // A webcam whose picture did not come back is sent no requests.
        if self.unrecovered.is_some() {
            return;
        }
        if !self
            .controls
            .iter()
            .any(|c| c.setting == Setting::ShutterSpeed)
        {
            return;
        }
        // No picture at all is as good a reason to try auto as a black one.
        if self.brightness().is_some_and(|manual| manual > BLACK) {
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
            match stream.next_frame(FRAME_TIMEOUT) {
                Ok(frame) => data = frame,
                // The last frame that came is judged.
                Err(_) => break,
            }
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
    /// changes, and is restarted if it was running. Stopping it is only
    /// safe once an unrecovered webcam's restart is seen to be over, as for a
    /// control change.
    fn set_resolution(&mut self, value: &str) -> Result<()> {
        let (width, height) = self
            .sizes
            .iter()
            .copied()
            .find(|(w, h)| resolution_label(*w, *h) == value)
            .ok_or_else(|| {
                Error::Failed(t!("camera-webcam-unsupported-resolution", value = value))
            })?;
        if let Some(restart) = self.resumed() {
            self.streaming(|webcam| webcam.wait_for_picture(restart))?
                .map_err(|e| error(&e, &t!("camera-webcam-refused-resolution")))?;
        }
        let streaming = self.stream.take().is_some();
        let format = self
            .device
            .set_format(self.format.fourcc, width, height)
            .map_err(|e| error(&e, &t!("camera-webcam-refused-resolution")));
        if let Ok(format) = format {
            self.format = format;
        }
        // Live view goes on at the size before where the new one is refused.
        let started = if streaming {
            self.start().map(|_| ())
        } else {
            Ok(())
        };
        let format = format?;
        started?;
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

impl Webcam {
    /// The activity light, on a webcam whose light can be set and that can
    /// be sent requests (C20).
    fn led(&self) -> Option<&Uvc<ExtensionUnits>> {
        self.extensions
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
        let mut settings = CameraSettings {
            activity_led: self.led().and_then(Uvc::led_mode),
            ..CameraSettings::default()
        };
        settings.set(
            Setting::Resolution,
            Some(resolution_label(self.format.width, self.format.height)),
        );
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
        self.device.control(v4l2::CID_POWER_LINE_FREQUENCY).ok()
    }

    fn set_power_line_frequency(&mut self, value: i32) -> Result<()> {
        self.device
            .set_control(v4l2::CID_POWER_LINE_FREQUENCY, value)
            .map_err(|e| error(&e, &t!("camera-webcam-refused-setting")))
    }

    fn set_live_view(&mut self, on: bool) -> Result<()> {
        if on {
            self.start()?;
            self.live = true;
            Ok(())
        } else {
            self.live = false;
            // Stopping the stream turns the webcam's light off.
            self.settle();
            Ok(())
        }
    }

    fn live_view(&mut self) -> Result<Frame> {
        let stream = self
            .stream
            .as_mut()
            .filter(|_| self.live)
            .ok_or_else(|| Error::Failed(t!("camera-live-view-off")))?;
        // Older queued frames are dropped so live view never lags (CT2).
        let data = stream
            .latest_frame(FRAME_TIMEOUT)
            .map_err(|e| error(&e, &t!("camera-no-live-view-frame")))?;
        decode(self.format, &data)
    }

    /// Webcams have no shutter: a capture is the next frame from the stream,
    /// or the average of the next few (C11). The stream is stopped after if
    /// live view is off, whether or not the capture worked.
    fn capture(&mut self) -> Result<Capture> {
        let capture = self.take_capture();
        self.settle();
        capture
    }
}

impl Webcam {
    /// A capture from the stream, which is started for it if need be.
    fn take_capture(&mut self) -> Result<Capture> {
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
        if frames > 1 {
            average(format, frames, || read(stream))
        } else {
            read(stream).and_then(|data| single(format, data))
        }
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
