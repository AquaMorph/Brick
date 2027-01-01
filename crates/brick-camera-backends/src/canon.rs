//! Canon DSLRs through the EDSDK (C3).
//!
//! The camera's shutter speed, aperture, ISO, white balance, picture style,
//! and drive mode are offered as the camera lists them, which depends on the
//! mode dial and the lens: in Manual all of them can be set (CT1). The
//! resolution is the size of the JPEG the camera saves (C10). Whether it also
//! saves a RAW file is left as it is set on the camera (C4), but a camera set
//! to save no JPEG at all is switched to one when it is opened, since every
//! capture needs a JPEG to show (P14). Settings that would change the picture
//! from frame to frame are switched off when it is opened (C12), and the
//! lens's focus is driven from live view (C13), and set to a position by
//! counting its steps (C22).

use std::thread;
use std::time::{Duration, Instant};

use brick_edsdk::{self as edsdk, Property};

use super::{
    Backend, Camera, CameraInfo, CameraSettings, Capture, Control, CountedFocus, Error, FocusDrive,
    FocusStep, Frame, Result, Setting, kelvin, kelvin_label,
};

const ID_PREFIX: &str = "canon:";
const FRAME_TIMEOUT: Duration = Duration::from_secs(2);
/// The camera sends live view at about 30 frames a second, so asking more
/// often only keeps it busy.
const LIVE_INTERVAL: Duration = Duration::from_millis(33);
const FRAME_RETRY: Duration = Duration::from_millis(10);
/// Long enough for a 30 second exposure and the transfer after it.
const CAPTURE_TIMEOUT: Duration = Duration::from_secs(60);
/// The white balance code that uses the color temperature property.
const COLOR_TEMPERATURE: u32 = 9;
/// The color temperatures Canon cameras offer, in Kelvin.
pub(super) const KELVINS: std::ops::RangeInclusive<u32> = 2800..=10000;
pub(super) const KELVIN_STEP: usize = 100;
/// The color temperature a white balance the camera works out itself is
/// switched to (C12).
pub(super) const STEADY_KELVIN: u32 = 5600;
/// The AF mode the camera reports while the lens's focus switch is on MF.
const MANUAL_FOCUS: u32 = 3;

/// How long the lens is given for each step as they are counted (C22). Steps
/// sent one after another are lost without an error.
pub(super) const FOCUS_PACE: Duration = Duration::from_millis(350);

pub struct CanonBackend;

impl Backend for CanonBackend {
    fn detect(&mut self) -> Vec<CameraInfo> {
        let devices = edsdk::cameras().unwrap_or_default();
        camera_infos(&devices)
            .into_iter()
            .map(|(info, _)| info)
            .collect()
    }

    fn open(&mut self, id: &str) -> Result<Box<dyn Camera>> {
        let devices = edsdk::cameras().map_err(error)?;
        let port = camera_infos(&devices)
            .into_iter()
            .find(|(info, _)| info.id == id)
            .map(|(_, port)| port)
            .ok_or_else(|| Error::Failed(t!("camera-not-connected")))?;
        let camera = edsdk::Camera::open(&port).map_err(error)?;
        Ok(Box::new(Dslr::open(camera)?))
    }
}

/// Detected cameras with the port each is connected to. The port changes when
/// a camera is plugged in again, so cameras are known by their model name
/// instead (C5), numbered when several of the same model are connected.
fn camera_infos(devices: &[edsdk::DeviceInfo]) -> Vec<(CameraInfo, String)> {
    let mut infos: Vec<(CameraInfo, String)> = Vec::new();
    for device in devices {
        let same = devices
            .iter()
            .take(infos.len())
            .filter(|earlier| earlier.description == device.description)
            .count();
        let name = if same == 0 {
            device.description.clone()
        } else {
            format!("{} ({})", device.description, same + 1)
        };
        let info = CameraInfo {
            id: format!("{ID_PREFIX}{name}"),
            name,
        };
        infos.push((info, device.port.clone()));
    }
    infos
}

/// A setting backed by a camera property, with the values the camera offered
/// when it was opened.
struct DslrControl {
    setting: Setting,
    property: Property,
    choices: Vec<(String, u32)>,
}

struct Dslr {
    camera: edsdk::Camera,
    controls: Vec<DslrControl>,
    /// The white balance presets the camera offers, and whether it offers
    /// a color temperature.
    white_balances: Vec<(String, u32)>,
    color_temperature: bool,
    /// Every image quality the camera offers.
    qualities: Vec<u32>,
    live_view: bool,
    /// Whether live view shows on the camera's own screen too (C15).
    screen: bool,
    last_frame: Instant,
    /// Whether the lens stabilizer was on for the last picture (C16).
    stabilizer: Option<bool>,
    /// Whether live view previews the depth of field (CT17).
    depth_of_field: bool,
    /// Where the lens is, in steps (C22).
    steps: CountedFocus,
}

impl Dslr {
    fn open(camera: edsdk::Camera) -> Result<Self> {
        let qualities = camera.choices(Property::ImageQuality).unwrap_or_default();
        // C4: the final image starts as the default RAW, saved with a JPEG
        // of about 2K beside it. A camera that refuses keeps its own, and a
        // capture says so if that saves neither RAW nor JPEG.
        if let Some((_, default)) = finals(&qualities).first() {
            let _ = camera.set(Property::ImageQuality, *default);
        }

        let mut controls = Vec::new();
        for (setting, property) in [
            (Setting::ShutterSpeed, Property::Tv),
            (Setting::Aperture, Property::Av),
            (Setting::Iso, Property::Iso),
            (Setting::PictureStyle, Property::PictureStyle),
            (Setting::DriveMode, Property::DriveMode),
        ] {
            let codes = camera.choices(property).unwrap_or_default();
            let mut choices = labeled(setting, &codes);
            if setting == Setting::DriveMode {
                // Every capture is one picture (C12).
                choices.retain(|(label, _)| one_picture(label));
            }
            if !choices.is_empty() {
                controls.push(DslrControl {
                    setting,
                    property,
                    choices,
                });
            }
        }
        let white_codes = camera.choices(Property::WhiteBalance).unwrap_or_default();
        let mut dslr = Self {
            camera,
            controls,
            white_balances: labeled(Setting::WhiteBalance, &white_codes),
            color_temperature: white_codes.contains(&COLOR_TEMPERATURE),
            qualities,
            live_view: false,
            screen: false,
            last_frame: Instant::now(),
            stabilizer: None,
            depth_of_field: false,
            steps: CountedFocus::new(FOCUS_PACE),
        };

        // C12: nothing the camera works out for itself changes the picture
        // between frames. A setting the camera refuses is left as it is.
        for (setting, value) in steady(&dslr.settings(), &dslr.controls()) {
            let _ = dslr.set(setting, &value);
        }
        Ok(dslr)
    }

    /// Why the lens cannot be driven now, if it cannot (C13).
    fn check_lens(&self) -> Result<()> {
        if !self.live_view {
            return Err(Error::Failed(t!("camera-live-view-off")));
        }
        // The camera only drives a lens whose focus switch is on AF.
        if self.camera.get(Property::AfMode) == Ok(MANUAL_FOCUS) {
            return Err(Error::Failed(t!("canon-lens-manual-focus")));
        }
        Ok(())
    }

    fn move_lens(&self, drive: FocusDrive) -> Result<()> {
        self.check_lens()?;
        let step = |step| match step {
            FocusStep::Small => edsdk::Step::Small,
            FocusStep::Medium => edsdk::Step::Medium,
            FocusStep::Large => edsdk::Step::Large,
        };
        let result = match drive {
            FocusDrive::Near(s) => self.camera.drive_lens(edsdk::LensDrive::Near(step(s))),
            FocusDrive::Far(s) => self.camera.drive_lens(edsdk::LensDrive::Far(step(s))),
            FocusDrive::Auto(x, y) => self.camera.autofocus((x, y)),
        };
        result.map_err(error)
    }

    fn quality(&self) -> Result<u32> {
        self.camera.get(Property::ImageQuality).map_err(error)
    }
}

impl Camera for Dslr {
    fn controls(&self) -> Vec<Control> {
        let mut controls = Vec::new();
        let finals = finals(&self.qualities);
        if !finals.is_empty() {
            controls.push(Control {
                setting: Setting::Resolution,
                choices: finals.into_iter().map(|(label, _)| label).collect(),
                default: None,
            });
        }
        controls.extend(self.controls.iter().map(|c| Control {
            setting: c.setting,
            choices: c.choices.iter().map(|(label, _)| label.clone()).collect(),
            default: None,
        }));
        let mut white: Vec<String> = self
            .white_balances
            .iter()
            .map(|(label, _)| label.clone())
            .collect();
        if self.color_temperature {
            white.extend(KELVINS.step_by(KELVIN_STEP).map(kelvin_label));
        }
        if !white.is_empty() {
            controls.push(Control {
                setting: Setting::WhiteBalance,
                choices: white,
                default: None,
            });
        }
        controls
    }

    fn settings(&self) -> CameraSettings {
        let mut settings = CameraSettings::default();
        if let Ok(quality) = self.quality() {
            settings.set(Setting::Resolution, final_label(quality));
        }
        for control in &self.controls {
            let value = self.camera.get(control.property).ok();
            let label = value.and_then(|code| label(control.setting, code));
            settings.set(control.setting, label.map(str::to_owned));
        }
        if !self.white_balances.is_empty() || self.color_temperature {
            let white = match self.camera.get(Property::WhiteBalance) {
                Ok(COLOR_TEMPERATURE) => self
                    .camera
                    .get(Property::ColorTemperature)
                    .ok()
                    .map(kelvin_label),
                Ok(code) => label(Setting::WhiteBalance, code).map(str::to_owned),
                Err(_) => None,
            };
            settings.set(Setting::WhiteBalance, white);
        }
        settings.set(Setting::Focus, self.steps.label());
        settings
    }

    fn set(&mut self, setting: Setting, value: &str) -> Result<()> {
        let unsupported = || {
            Error::Failed(t!(
                "camera-unsupported-setting",
                setting = setting.in_sentence(),
                value = value
            ))
        };
        if setting == Setting::Focus {
            self.check_lens()?;
            return self
                .steps
                .go_to(value)
                .then_some(())
                .ok_or_else(unsupported);
        }
        if setting == Setting::Resolution {
            let code = finals(&self.qualities)
                .into_iter()
                .find(|(label, _)| label == value)
                .map(|(_, code)| code)
                .ok_or_else(unsupported)?;
            return self.camera.set(Property::ImageQuality, code).map_err(error);
        }
        if setting == Setting::WhiteBalance {
            // The color temperature only counts while the white balance is
            // set to use it, so that is set first.
            if let Some(kelvin) = kelvin(value)
                && self.color_temperature
                && KELVINS.contains(&kelvin)
            {
                self.camera
                    .set(Property::WhiteBalance, COLOR_TEMPERATURE)
                    .map_err(error)?;
                return self
                    .camera
                    .set(Property::ColorTemperature, kelvin)
                    .map_err(error);
            }
            let code = self
                .white_balances
                .iter()
                .find(|(label, _)| label == value)
                .map(|(_, code)| *code)
                .ok_or_else(unsupported)?;
            return self.camera.set(Property::WhiteBalance, code).map_err(error);
        }
        let (property, code) = self
            .controls
            .iter()
            .filter(|c| c.setting == setting)
            .find_map(|c| {
                let (_, code) = c.choices.iter().find(|(label, _)| label == value)?;
                Some((c.property, *code))
            })
            .ok_or_else(unsupported)?;
        self.camera.set(property, code).map_err(error)
    }

    fn set_live_view(&mut self, on: bool) -> Result<()> {
        self.camera.set_live_view(on, self.screen).map_err(error)?;
        self.live_view = on;
        // The camera forgets the depth of field preview when live view
        // stops.
        if on && self.depth_of_field {
            self.camera
                .set(Property::DepthOfFieldPreview, 1)
                .map_err(error)?;
        }
        Ok(())
    }

    fn previews_depth_of_field(&self) -> bool {
        true
    }

    fn set_depth_of_field_preview(&mut self, on: bool) -> Result<()> {
        if self.live_view {
            self.camera
                .set(Property::DepthOfFieldPreview, u32::from(on))
                .map_err(error)?;
        }
        self.depth_of_field = on;
        Ok(())
    }

    fn set_camera_screen(&mut self, on: bool) -> Result<()> {
        if self.screen == on {
            return Ok(());
        }
        self.screen = on;
        if self.live_view {
            self.camera.set_live_view(true, on).map_err(error)?;
        }
        Ok(())
    }

    fn turn_off_stabilizer(&mut self, off: bool) -> Result<()> {
        match self.camera.turn_off_stabilizer(off) {
            Err(edsdk::Error::Disconnected) => Err(error(edsdk::Error::Disconnected)),
            // A camera or lens that cannot keeps it as the user set it.
            _ => Ok(()),
        }
    }

    fn stabilizer(&self) -> Option<bool> {
        self.stabilizer
    }

    fn live_view(&mut self) -> Result<Frame> {
        if !self.live_view {
            return Err(Error::Failed(t!("camera-live-view-off")));
        }
        thread::sleep(LIVE_INTERVAL.saturating_sub(self.last_frame.elapsed()));
        let deadline = Instant::now() + FRAME_TIMEOUT;
        let jpeg = loop {
            if let Some(jpeg) = self.camera.live_view_frame().map_err(error)? {
                break jpeg;
            }
            if Instant::now() >= deadline {
                return Err(Error::Failed(t!("camera-no-live-view-frame")));
            }
            thread::sleep(FRAME_RETRY);
        };
        self.last_frame = Instant::now();
        let image = image::load_from_memory_with_format(&jpeg, image::ImageFormat::Jpeg)
            .map_err(|e| Error::Failed(t!("camera-unreadable-live-view", error = e.to_string())))?
            .into_rgba8();
        Ok(Frame {
            width: image.width(),
            height: image.height(),
            rgba: image.into_raw(),
        })
    }

    fn capture(&mut self) -> Result<Capture> {
        let quality = self.quality()?;
        if final_label(quality).is_none() {
            return Err(Error::Failed(t!("camera-no-final-quality")));
        }
        let count = images(quality).iter().flatten().count();
        let files = self.camera.capture(count, CAPTURE_TIMEOUT).map_err(error)?;
        // C16: Canon records the stabilizer with the picture.
        self.stabilizer = files
            .iter()
            .find_map(|file| brick_camera::raw::stabilizer(&file.data));
        split_capture(files)
    }

    fn drives_focus(&self) -> bool {
        true
    }

    fn drive_focus(&mut self, drive: FocusDrive) -> Result<()> {
        self.steps.lose();
        self.move_lens(drive)
    }

    fn focus_pace(&self) -> Option<Duration> {
        Some(self.steps.pace())
    }

    fn follow_focus(&mut self) -> Result<bool> {
        let mut steps = self.steps;
        let moving = steps.follow(|drive| self.move_lens(drive));
        self.steps = steps;
        moving
    }
}

/// The settings to change on a Canon camera just opened, so that nothing the
/// camera works out for itself changes the picture from frame to frame
/// (C12): a white balance it works out is switched to a color temperature,
/// the Auto picture style to Standard, and a drive mode that can take more
/// than one picture, or waits for a self-timer, to single shooting, silent
/// when it was silent. Only values the camera offers are picked.
pub(super) fn steady(current: &CameraSettings, controls: &[Control]) -> Vec<(Setting, String)> {
    let offered = |setting: Setting, value: &str| {
        controls
            .iter()
            .any(|c| c.setting == setting && c.choices.iter().any(|v| v == value))
    };
    let mut changes = Vec::new();
    if let Some(white) = current.get(Setting::WhiteBalance)
        && AUTO_WHITE_BALANCES.contains(&white)
    {
        let steady = kelvin_label(STEADY_KELVIN);
        if offered(Setting::WhiteBalance, &steady) {
            changes.push((Setting::WhiteBalance, steady));
        }
    }
    if current.get(Setting::PictureStyle) == Some(AUTO_PICTURE_STYLE)
        && offered(Setting::PictureStyle, STANDARD_PICTURE_STYLE)
    {
        changes.push((Setting::PictureStyle, STANDARD_PICTURE_STYLE.to_owned()));
    }
    if let Some(drive) = current.get(Setting::DriveMode)
        && !one_picture(drive)
    {
        let choices = controls
            .iter()
            .filter(|c| c.setting == Setting::DriveMode)
            .flat_map(|c| c.choices.iter());
        let mut single = None;
        for choice in choices {
            if silent(choice) == silent(drive) {
                single = Some(choice);
                break;
            }
            single.get_or_insert(choice);
        }
        if let Some(single) = single {
            changes.push((Setting::DriveMode, single.clone()));
        }
    }
    changes
}

/// Whether a drive mode takes one picture for each press of the shutter
/// button, at once.
pub(super) fn one_picture(drive_mode: &str) -> bool {
    ONE_PICTURE_DRIVE_MODES.contains(&drive_mode)
}

fn silent(drive_mode: &str) -> bool {
    drive_mode.starts_with("Silent")
}

/// Sorts the files of a capture into its final image and the JPEG beside a
/// RAW file (C4).
pub(super) fn split_capture(files: Vec<edsdk::File>) -> Result<Capture> {
    let mut jpeg = None;
    let mut raw = None;
    for file in files {
        let extension = file
            .name
            .rsplit_once('.')
            .map(|(_, ext)| ext.to_ascii_lowercase())
            .unwrap_or_default();
        if extension == "jpg" || extension == "jpeg" {
            jpeg = Some(file.data);
        } else if !extension.is_empty() {
            raw = Some((extension, file.data));
        }
    }
    match (raw, jpeg) {
        (Some((extension, raw)), jpeg) => Capture::from_raw(&extension, raw, jpeg),
        (None, Some(jpeg)) => Capture::from_jpeg(jpeg),
        (None, None) => Err(Error::Failed(t!("camera-no-image"))),
    }
}

fn error(e: edsdk::Error) -> Error {
    let message = match e {
        edsdk::Error::Disconnected => return Error::Disconnected(t!("camera-disconnected")),
        edsdk::Error::NotInstalled => t!("canon-not-installed"),
        edsdk::Error::Stopped(reason) => t!("canon-stopped", reason = reason),
        edsdk::Error::Timeout => t!("camera-reply-timeout"),
        edsdk::Error::CutOff => t!("camera-file-cut-off"),
        edsdk::Error::Sdk(code) => sdk_message(code),
    };
    Error::Failed(message)
}

/// A readable message for the SDK errors a user can do something about.
fn sdk_message(code: u32) -> String {
    match code {
        0x0000_0081 => t!("canon-busy"),
        0x0000_00C0 => t!("canon-in-use"),
        0x0000_8D01 => t!("canon-focus-failed"),
        0x0000_8D03 => t!("canon-mirror-locked"),
        0x0000_8D04 => t!("canon-cleaning-sensor"),
        0x0000_8D06 => t!("canon-no-card"),
        0x0000_8D07 => t!("canon-card-problem"),
        0x0000_8D08 => t!("canon-card-locked"),
        0x0000_8D0B => t!("canon-no-lens"),
        _ => t!("canon-sdk-error", code = format!("0x{code:08X}")),
    }
}

/// The camera's values for a setting with their labels, in the camera's
/// order. Codes without a label are left out, and so are codes that repeat a
/// label, such as the half stop and third stop values that are both 1/10.
fn labeled(setting: Setting, codes: &[u32]) -> Vec<(String, u32)> {
    let mut choices: Vec<(String, u32)> = Vec::new();
    for code in codes {
        if let Some(label) = label(setting, *code)
            && !choices.iter().any(|(l, _)| l == label)
        {
            choices.push((label.to_owned(), *code));
        }
    }
    choices
}

fn label(setting: Setting, code: u32) -> Option<&'static str> {
    let table: &[(u32, &str)] = match setting {
        Setting::ShutterSpeed => &SHUTTER_SPEEDS,
        Setting::Aperture => &APERTURES,
        Setting::Iso => &ISOS,
        Setting::WhiteBalance => &WHITE_BALANCES,
        Setting::PictureStyle => &PICTURE_STYLES,
        Setting::DriveMode => &DRIVE_MODES,
        Setting::Resolution
        | Setting::Gain
        | Setting::Focus
        | Setting::Zoom
        | Setting::Hdr
        | Setting::Tint
        | Setting::FieldOfView
        | Setting::ShowMode
        | Setting::ActivityLed
        | Setting::Brightness
        | Setting::Contrast
        | Setting::Saturation
        | Setting::Vibrance
        | Setting::Sharpness
        | Setting::FrameAveraging => &[],
    };
    table.iter().find(|(c, _)| *c == code).map(|(_, l)| *l)
}

/// One image saved by a capture, as encoded in an image quality code: the
/// image size, the file format, and the compression.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Image {
    size: u32,
    format: u32,
    compression: u32,
}

const FORMAT_JPEG: u32 = 1;
const FORMATS_RAW: [u32; 3] = [2, 4, 6];

/// The one or two images an image quality code saves. The high 16 bits
/// describe the first image and the low 16 bits the second, which has format
/// 0 when there is none.
fn images(quality: u32) -> [Option<Image>; 2] {
    let image = |bits: u32| {
        let image = Image {
            size: bits >> 8,
            format: (bits >> 4) & 0xF,
            compression: bits & 0xF,
        };
        (image.format != 0).then_some(image)
    };
    [image(quality >> 16), image(quality & 0xFFFF)]
}

fn jpeg(quality: u32) -> Option<Image> {
    images(quality)
        .into_iter()
        .flatten()
        .find(|image| image.format == FORMAT_JPEG)
}

/// The RAW image an image quality code saves, if any.
fn raw(quality: u32) -> Option<Image> {
    images(quality)
        .into_iter()
        .flatten()
        .find(|image| FORMATS_RAW.contains(&image.format))
}

pub(super) fn size_label(size: u32) -> Option<&'static str> {
    Some(match size {
        0 => "Large",
        1 => "Medium",
        2 => "Small",
        5 => "Medium 1",
        6 => "Medium 2",
        14 => "Small 1",
        15 => "Small 2",
        16 => "Small 3",
        _ => return None,
    })
}

/// The label of a RAW image, as Canon names its RAW image qualities (C10).
fn raw_label(image: Image) -> Option<&'static str> {
    Some(match (image.size, image.compression) {
        (0, COMPRESSION_COMPACT) => "C-RAW",
        (0, _) => "RAW",
        (1, _) => "M-RAW",
        (2, _) => "S-RAW",
        _ => return None,
    })
}

/// The label of the final image an image quality code saves (C10): its RAW
/// image, or its JPEG when it saves no RAW. A code that saves neither, such
/// as HEIF, has none.
fn final_label(quality: u32) -> Option<String> {
    match raw(quality) {
        Some(image) => raw_label(image).map(str::to_owned),
        None => jpeg(quality)
            .and_then(|image| size_label(image.size))
            .map(|size| format!("JPEG {size}")),
    }
}

/// How well a JPEG size suits the preview beside a RAW image: the sizes
/// that are usually about 2K come first (C4).
fn preview_rank(size: u32) -> usize {
    PREVIEW_SIZES
        .iter()
        .position(|s| *s == size)
        .unwrap_or(PREVIEW_SIZES.len())
}

/// JPEG sizes by their Canon size code in the order they are picked for the
/// preview beside a RAW image: Small 2, Small, Small 1, Medium 2, Medium,
/// Medium 1, Large, and Small 3, which is far smaller than 2K (C4).
const PREVIEW_SIZES: [u32; 8] = [15, 2, 14, 6, 1, 5, 0, 16];

/// The compression of a compact RAW image, C-RAW.
const COMPRESSION_COMPACT: u32 = 3;

/// The final images the camera can save, each with the image quality code
/// to set for it (C10): the RAW images, largest and least compressed first,
/// then the JPEG sizes in the camera's order. A RAW image is set with the
/// JPEG beside it best suited to the preview, or alone when the camera
/// saves no JPEG with it (C4). A JPEG size is set alone, at its finest
/// compression.
fn finals(available: &[u32]) -> Vec<(String, u32)> {
    let mut raws: Vec<(Image, String, u32)> = Vec::new();
    let mut jpegs: Vec<(String, u32)> = Vec::new();
    for &code in available {
        let [first, second] = images(code);
        let Some(label) = final_label(code) else {
            continue;
        };
        if let Some(image) = raw(code) {
            // A RAW with anything but a JPEG beside it is never picked.
            let beside = jpeg(code);
            if first.is_some() && second.is_some() && beside.is_none() {
                continue;
            }
            // The JPEG beside it: better suited first, then finer.
            let key = |code: u32| {
                jpeg(code).map_or((PREVIEW_SIZES.len() + 1, 0), |j| {
                    (preview_rank(j.size), u32::MAX - j.compression)
                })
            };
            match raws.iter_mut().find(|(i, _, _)| *i == image) {
                Some(existing) => {
                    if key(code) < key(existing.2) {
                        existing.2 = code;
                    }
                }
                None => raws.push((image, label, code)),
            }
        } else if second.is_none() {
            let compression = first.map_or(0, |i| i.compression);
            match jpegs.iter_mut().find(|(l, _)| *l == label) {
                Some(existing) => {
                    if jpeg(existing.1).is_none_or(|e| compression > e.compression) {
                        existing.1 = code;
                    }
                }
                None => jpegs.push((label, code)),
            }
        }
    }
    raws.sort_by_key(|(image, _, _)| (image.size, u32::MAX - image.compression));
    raws.into_iter()
        .map(|(_, label, code)| (label, code))
        .chain(jpegs)
        .collect()
}

/// White balance presets, named as the camera names them. The color
/// temperature (code 9) is offered as its values instead (CT1).
pub(super) const WHITE_BALANCES: [(u32, &str); 19] = [
    (0, "Auto"),
    (23, "Auto: White priority"),
    (1, "Daylight"),
    (8, "Shade"),
    (2, "Cloudy"),
    (3, "Tungsten"),
    (4, "Fluorescent"),
    (5, "Flash"),
    (6, "Custom"),
    (15, "Custom 2"),
    (16, "Custom 3"),
    (18, "Custom 4"),
    (19, "Custom 5"),
    (10, "PC-1"),
    (11, "PC-2"),
    (12, "PC-3"),
    (20, "PC-4"),
    (21, "PC-5"),
    (0xFFFF_FFFF, "Click"),
];

/// The white balances the camera works out for itself from the picture
/// (C12).
const AUTO_WHITE_BALANCES: [&str; 2] = ["Auto", "Auto: White priority"];

pub(super) const PICTURE_STYLES: [(u32, &str); 14] = [
    (0x87, "Auto"),
    (0x81, "Standard"),
    (0x82, "Portrait"),
    (0x83, "Landscape"),
    (0x88, "Fine Detail"),
    (0x84, "Neutral"),
    (0x85, "Faithful"),
    (0x86, "Monochrome"),
    (0x21, "User Def. 1"),
    (0x22, "User Def. 2"),
    (0x23, "User Def. 3"),
    (0x41, "PC-1"),
    (0x42, "PC-2"),
    (0x43, "PC-3"),
];

/// The picture style that changes with what the camera sees, and the one it
/// is switched to (C12).
const AUTO_PICTURE_STYLE: &str = "Auto";
const STANDARD_PICTURE_STYLE: &str = "Standard";

pub(super) const DRIVE_MODES: [(u32, &str); 14] = [
    (0x00, "Single shooting"),
    (0x06, "Silent single shooting"),
    (0x13, "Silent shutter: single shooting"),
    (0x01, "Continuous shooting"),
    (0x04, "High speed continuous"),
    (0x05, "Low speed continuous"),
    (0x12, "Super high speed continuous"),
    (0x14, "Silent shutter: continuous"),
    (0x15, "Silent shutter: high speed continuous"),
    (0x16, "Silent shutter: low speed continuous"),
    (0x10, "Self-timer: 10 sec"),
    (0x11, "Self-timer: 2 sec"),
    (0x07, "Self-timer: continuous"),
    (0x02, "Video"),
];

/// The drive modes that take one picture for each capture, at once (C12).
const ONE_PICTURE_DRIVE_MODES: [&str; 3] = [
    "Single shooting",
    "Silent single shooting",
    "Silent shutter: single shooting",
];

/// Shutter speed codes. Each stop is 8, with thirds at 3 and 5 and half stops
/// at 4.
pub(super) const SHUTTER_SPEEDS: [(u32, &str); 75] = [
    (0x0C, "Bulb"),
    (0x10, "30\""),
    (0x13, "25\""),
    (0x14, "20\""),
    (0x15, "20\""),
    (0x18, "15\""),
    (0x1B, "13\""),
    (0x1C, "10\""),
    (0x1D, "10\""),
    (0x20, "8\""),
    (0x23, "6\""),
    (0x24, "6\""),
    (0x25, "5\""),
    (0x28, "4\""),
    (0x2B, "3\"2"),
    (0x2C, "3\""),
    (0x2D, "2\"5"),
    (0x30, "2\""),
    (0x33, "1\"6"),
    (0x34, "1\"5"),
    (0x35, "1\"3"),
    (0x38, "1\""),
    (0x3B, "0\"8"),
    (0x3C, "0\"7"),
    (0x3D, "0\"6"),
    (0x40, "0\"5"),
    (0x43, "0\"4"),
    (0x44, "0\"3"),
    (0x45, "0\"3"),
    (0x48, "1/4"),
    (0x4B, "1/5"),
    (0x4C, "1/6"),
    (0x4D, "1/6"),
    (0x50, "1/8"),
    (0x53, "1/10"),
    (0x54, "1/10"),
    (0x55, "1/13"),
    (0x58, "1/15"),
    (0x5B, "1/20"),
    (0x5C, "1/20"),
    (0x5D, "1/25"),
    (0x60, "1/30"),
    (0x63, "1/40"),
    (0x64, "1/45"),
    (0x65, "1/50"),
    (0x68, "1/60"),
    (0x6B, "1/80"),
    (0x6C, "1/90"),
    (0x6D, "1/100"),
    (0x70, "1/125"),
    (0x73, "1/160"),
    (0x74, "1/180"),
    (0x75, "1/200"),
    (0x78, "1/250"),
    (0x7B, "1/320"),
    (0x7C, "1/350"),
    (0x7D, "1/400"),
    (0x80, "1/500"),
    (0x83, "1/640"),
    (0x84, "1/750"),
    (0x85, "1/800"),
    (0x88, "1/1000"),
    (0x8B, "1/1250"),
    (0x8C, "1/1500"),
    (0x8D, "1/1600"),
    (0x90, "1/2000"),
    (0x93, "1/2500"),
    (0x94, "1/3000"),
    (0x95, "1/3200"),
    (0x98, "1/4000"),
    (0x9B, "1/5000"),
    (0x9C, "1/6000"),
    (0x9D, "1/6400"),
    (0xA0, "1/8000"),
    (0xA3, "1/10000"),
];

/// Aperture codes, laid out like the shutter speeds.
pub(super) const APERTURES: [(u32, &str); 53] = [
    (0x08, "f/1"),
    (0x0B, "f/1.1"),
    (0x0C, "f/1.2"),
    (0x0D, "f/1.2"),
    (0x10, "f/1.4"),
    (0x13, "f/1.6"),
    (0x14, "f/1.8"),
    (0x15, "f/1.8"),
    (0x18, "f/2"),
    (0x1B, "f/2.2"),
    (0x1C, "f/2.5"),
    (0x1D, "f/2.5"),
    (0x20, "f/2.8"),
    (0x23, "f/3.2"),
    (0x24, "f/3.5"),
    (0x25, "f/3.5"),
    (0x28, "f/4"),
    (0x2B, "f/4.5"),
    (0x2C, "f/4.5"),
    (0x2D, "f/5"),
    (0x30, "f/5.6"),
    (0x33, "f/6.3"),
    (0x34, "f/6.7"),
    (0x35, "f/7.1"),
    (0x38, "f/8"),
    (0x3B, "f/9"),
    (0x3C, "f/9.5"),
    (0x3D, "f/10"),
    (0x40, "f/11"),
    (0x43, "f/13"),
    (0x44, "f/13"),
    (0x45, "f/14"),
    (0x48, "f/16"),
    (0x4B, "f/18"),
    (0x4C, "f/19"),
    (0x4D, "f/20"),
    (0x50, "f/22"),
    (0x53, "f/25"),
    (0x54, "f/27"),
    (0x55, "f/29"),
    (0x58, "f/32"),
    (0x5B, "f/36"),
    (0x5C, "f/38"),
    (0x5D, "f/40"),
    (0x60, "f/45"),
    (0x63, "f/51"),
    (0x64, "f/54"),
    (0x65, "f/57"),
    (0x68, "f/64"),
    (0x6B, "f/72"),
    (0x6C, "f/76"),
    (0x6D, "f/80"),
    (0x70, "f/91"),
];

/// ISO codes in thirds of a stop.
pub(super) const ISOS: [(u32, &str); 38] = [
    (0x00, "Auto"),
    (0x28, "6"),
    (0x30, "12"),
    (0x38, "25"),
    (0x40, "50"),
    (0x48, "100"),
    (0x4B, "125"),
    (0x4D, "160"),
    (0x50, "200"),
    (0x53, "250"),
    (0x55, "320"),
    (0x58, "400"),
    (0x5B, "500"),
    (0x5D, "640"),
    (0x60, "800"),
    (0x63, "1000"),
    (0x65, "1250"),
    (0x68, "1600"),
    (0x6B, "2000"),
    (0x6D, "2500"),
    (0x70, "3200"),
    (0x73, "4000"),
    (0x75, "5000"),
    (0x78, "6400"),
    (0x7B, "8000"),
    (0x7D, "10000"),
    (0x80, "12800"),
    (0x83, "16000"),
    (0x85, "20000"),
    (0x88, "25600"),
    (0x8B, "32000"),
    (0x8D, "40000"),
    (0x90, "51200"),
    (0x93, "64000"),
    (0x95, "80000"),
    (0x98, "102400"),
    (0xA0, "204800"),
    (0xA8, "409600"),
];

#[cfg(test)]
mod tests {
    use super::*;
    use brick_camera::exposure;

    /// C5: a camera keeps its name whatever other models are plugged in, so
    /// it is found again, and only those of one model are numbered.
    #[test]
    fn cameras_are_named_by_model_and_numbered_within_it() {
        let devices = [
            "Canon EOS R6 Mark II",
            "Canon EOS R6",
            "Canon EOS R6 Mark II",
            "Canon EOS R6",
        ]
        .into_iter()
        .zip(1..)
        .map(|(description, n)| edsdk::DeviceInfo {
            description: description.into(),
            port: format!("usb:{n}"),
        })
        .collect::<Vec<_>>();
        let named: Vec<(String, String)> = camera_infos(&devices)
            .into_iter()
            .map(|(info, port)| {
                assert_eq!(info.id, format!("canon:{}", info.name));
                (info.name, port)
            })
            .collect();
        assert_eq!(
            named,
            [
                ("Canon EOS R6 Mark II", "usb:1"),
                ("Canon EOS R6", "usb:2"),
                ("Canon EOS R6 Mark II (2)", "usb:3"),
                ("Canon EOS R6 (2)", "usb:4"),
            ]
            .map(|(name, port)| (name.to_owned(), port.to_owned()))
        );
    }

    #[test]
    fn sdk_errors_explain_themselves() {
        let message = |e| match error(e) {
            Error::Failed(message) | Error::Disconnected(message) => message,
        };
        assert_eq!(
            message(edsdk::Error::Sdk(0x8D0B)),
            "No lens is attached to the camera."
        );
        assert_eq!(
            message(edsdk::Error::Sdk(0x1234)),
            "Canon SDK error 0x00001234."
        );
        assert!(matches!(
            error(edsdk::Error::Disconnected),
            Error::Disconnected(_)
        ));
    }

    /// The exposure a code stands for in thirds of a stop from `zero`, or
    /// `None` for half stops.
    fn code_thirds(code: u32, zero: u32) -> Option<i32> {
        let steps = i32::try_from(code).ok()? - i32::try_from(zero).ok()?;
        let third = match steps.rem_euclid(8) {
            0 => 0,
            3 => 1,
            5 => 2,
            _ => return None,
        };
        Some(steps.div_euclid(8) * 3 + third)
    }

    /// Every label reads back as the exposure its code stands for, so the
    /// exposure rulers line up with the camera (CT9).
    #[test]
    fn labels_match_their_codes() {
        type Table<'a> = (Setting, &'a [(u32, &'a str)], u32, i32);
        let tables: [Table; 3] = [
            (Setting::ShutterSpeed, &SHUTTER_SPEEDS, 0x38, -1),
            (Setting::Aperture, &APERTURES, 0x08, -1),
            (Setting::Iso, &ISOS, 0x48, 1),
        ];
        for (setting, table, zero, sign) in tables {
            for (code, label) in table {
                let Some(expected) = code_thirds(*code, zero) else {
                    continue;
                };
                let read = exposure::thirds(setting, label);
                if *label == "Bulb" || *label == "Auto" {
                    assert_eq!(read, None);
                } else {
                    assert_eq!(read, Some(sign * expected), "{label} ({code:#x})");
                }
            }
        }
    }

    #[test]
    fn repeated_labels_are_offered_once() {
        let choices = labeled(Setting::ShutterSpeed, &[0x50, 0x53, 0x54, 0x58, 0x01]);
        let labels: Vec<&str> = choices.iter().map(|(l, _)| l.as_str()).collect();
        assert_eq!(labels, ["1/8", "1/10", "1/15"]);
        assert_eq!(choices[1].1, 0x53);
    }

    const LARGE_FINE: u32 = 0x0013_FF0F;
    const LARGE_NORMAL: u32 = 0x0012_FF0F;
    const MEDIUM_FINE: u32 = 0x0113_FF0F;
    const SMALL_1_FINE: u32 = 0x0E13_FF0F;
    const RAW: u32 = 0x0064_FF0F;
    const RAW_LARGE_FINE: u32 = 0x0064_0013;
    const RAW_MEDIUM_FINE: u32 = 0x0064_0113;
    const CRAW_LARGE_FINE: u32 = 0x0063_0013;
    const HEIF_LARGE: u32 = 0x0080_FF0F;

    #[test]
    fn image_quality_names_its_images() {
        assert_eq!(images(LARGE_FINE).iter().flatten().count(), 1);
        assert_eq!(images(RAW_LARGE_FINE).iter().flatten().count(), 2);
        assert_eq!(jpeg(RAW_MEDIUM_FINE).map(|i| i.size), Some(1));
        assert!(raw(RAW_MEDIUM_FINE).is_some());
        assert!(jpeg(RAW).is_none());
        assert!(jpeg(HEIF_LARGE).is_none());
        assert!(raw(LARGE_FINE).is_none());
        assert_ne!(raw(RAW_LARGE_FINE), raw(CRAW_LARGE_FINE));
    }

    const RAW_SMALL_2_FINE: u32 = 0x0064_0F13;
    const RAW_SMALL_2_NORMAL: u32 = 0x0064_0F12;
    const CRAW: u32 = 0x0063_FF0F;
    const MRAW: u32 = 0x0164_FF0F;
    const RAW_HEIF: u32 = 0x0064_0080;

    /// C10: RAW images come first, largest and least compressed first, then
    /// the JPEG sizes, each once.
    #[test]
    fn finals_offer_raw_then_jpeg() {
        let available = [
            LARGE_NORMAL,
            LARGE_FINE,
            MEDIUM_FINE,
            SMALL_1_FINE,
            MRAW,
            CRAW_LARGE_FINE,
            RAW,
            RAW_LARGE_FINE,
            RAW_MEDIUM_FINE,
            HEIF_LARGE,
        ];
        let labels: Vec<String> = finals(&available).into_iter().map(|(l, _)| l).collect();
        assert_eq!(
            labels,
            [
                "RAW",
                "C-RAW",
                "M-RAW",
                "JPEG Large",
                "JPEG Medium",
                "JPEG Small 1"
            ]
        );
        let code = |label: &str| {
            finals(&available)
                .into_iter()
                .find(|(l, _)| l == label)
                .map(|(_, code)| code)
        };
        assert_eq!(code("JPEG Large"), Some(LARGE_FINE));
        assert_eq!(code("M-RAW"), Some(MRAW));
        assert_eq!(final_label(HEIF_LARGE), None);
        assert_eq!(final_label(RAW_MEDIUM_FINE).as_deref(), Some("RAW"));
        assert_eq!(final_label(MEDIUM_FINE).as_deref(), Some("JPEG Medium"));
    }

    /// C4: a RAW image is saved with the JPEG best suited to the preview,
    /// and alone when the camera saves none with it.
    #[test]
    fn raw_finals_save_a_preview_jpeg() {
        let available = [
            RAW,
            RAW_LARGE_FINE,
            RAW_SMALL_2_NORMAL,
            RAW_MEDIUM_FINE,
            RAW_SMALL_2_FINE,
            RAW_HEIF,
            CRAW,
        ];
        let finals = finals(&available);
        assert_eq!(finals[0], ("RAW".to_owned(), RAW_SMALL_2_FINE));
        assert_eq!(finals[1], ("C-RAW".to_owned(), CRAW));
        assert_eq!(super::finals(&[RAW, RAW_HEIF]), [("RAW".to_owned(), RAW)]);
        assert_eq!(
            super::finals(&[RAW_LARGE_FINE, RAW_MEDIUM_FINE]),
            [("RAW".to_owned(), RAW_MEDIUM_FINE)]
        );
    }

    fn jpeg_file(width: u32, height: u32) -> Vec<u8> {
        let image = image::RgbImage::new(width, height);
        let mut out = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(std::io::Cursor::new(&mut out))
            .encode_image(&image)
            .unwrap();
        out
    }

    #[test]
    fn captures_split_into_final_image_and_preview() {
        let file = |name: &str, data: Vec<u8>| edsdk::File {
            name: name.into(),
            data,
        };
        let preview = jpeg_file(32, 24);
        let raw = brick_camera::raw::cr3(&jpeg_file(64, 48), b"sensor");
        let capture = split_capture(vec![
            file("IMG_0001.CR3", raw.clone()),
            file("IMG_0001.JPG", preview.clone()),
        ])
        .unwrap();
        assert_eq!(capture.full.extension, "cr3");
        assert_eq!(capture.full.data, raw);
        assert_eq!(capture.high_res, preview);

        let capture = split_capture(vec![file("IMG_0001.JPG", preview.clone())]).unwrap();
        assert_eq!(capture.full.extension, "jpg");
        assert_eq!(capture.full.data, preview);

        // A RAW file alone is previewed by the JPEG it holds.
        let capture = split_capture(vec![file("IMG_0001.CR3", raw)]).unwrap();
        assert_eq!(capture.high_res, jpeg_file(64, 48));
        assert!(split_capture(Vec::new()).is_err());
    }

    fn control(setting: Setting, choices: &[&str]) -> Control {
        Control {
            setting,
            choices: choices.iter().map(|c| (*c).to_owned()).collect(),
            default: None,
        }
    }

    fn current(values: &[(Setting, &str)]) -> CameraSettings {
        let mut settings = CameraSettings::default();
        for (setting, value) in values {
            settings.set(*setting, Some((*value).to_owned()));
        }
        settings
    }

    /// C12: what the camera works out for itself is switched off.
    #[test]
    fn opened_cameras_hold_their_picture_steady() {
        let controls = [
            control(
                Setting::WhiteBalance,
                &["Auto", "Daylight", "5500 K", "5600 K"],
            ),
            control(Setting::PictureStyle, &["Auto", "Standard", "Neutral"]),
            control(
                Setting::DriveMode,
                &["Single shooting", "Silent shutter: single shooting"],
            ),
        ];
        let changes = steady(
            &current(&[
                (Setting::WhiteBalance, "Auto"),
                (Setting::PictureStyle, "Auto"),
                (Setting::DriveMode, "Silent shutter: continuous"),
            ]),
            &controls,
        );
        assert_eq!(
            changes,
            [
                (Setting::WhiteBalance, "5600 K".to_owned()),
                (Setting::PictureStyle, "Standard".to_owned()),
                (
                    Setting::DriveMode,
                    "Silent shutter: single shooting".to_owned()
                ),
            ]
        );
        let changes = steady(
            &current(&[(Setting::DriveMode, "Self-timer: 2 sec")]),
            &controls,
        );
        assert_eq!(
            changes,
            [(Setting::DriveMode, "Single shooting".to_owned())]
        );
        // Settings the user picked are kept.
        let kept = current(&[
            (Setting::WhiteBalance, "Daylight"),
            (Setting::PictureStyle, "Neutral"),
            (Setting::DriveMode, "Single shooting"),
        ]);
        assert!(steady(&kept, &controls).is_empty());
        // A color temperature the camera lacks is not picked.
        let no_kelvin = [control(Setting::WhiteBalance, &["Auto", "Daylight"])];
        let auto = current(&[(Setting::WhiteBalance, "Auto: White priority")]);
        assert!(steady(&auto, &no_kelvin).is_empty());
    }

    #[test]
    fn only_one_picture_drive_modes_are_offered() {
        let choices = labeled(Setting::DriveMode, &[0x00, 0x01, 0x13, 0x11, 0x14]);
        let offered: Vec<&str> = choices
            .iter()
            .map(|(l, _)| l.as_str())
            .filter(|l| one_picture(l))
            .collect();
        assert_eq!(
            offered,
            ["Single shooting", "Silent shutter: single shooting"]
        );
    }

    #[test]
    fn white_balance_codes_are_named() {
        assert_eq!(label(Setting::WhiteBalance, 1), Some("Daylight"));
        assert_eq!(label(Setting::WhiteBalance, COLOR_TEMPERATURE), None);
        assert_eq!(label(Setting::PictureStyle, 0x87), Some("Auto"));
        let kelvins: Vec<u32> = KELVINS.step_by(KELVIN_STEP).collect();
        assert_eq!(kelvins.first(), Some(&2800));
        assert_eq!(kelvins.last(), Some(&10000));
        assert!(kelvins.contains(&STEADY_KELVIN));
    }
}
