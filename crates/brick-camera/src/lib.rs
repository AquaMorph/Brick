//! The camera abstraction shared by DSLRs and webcams (C1).
//!
//! A [`Backend`] finds cameras of one kind and opens them. An opened
//! [`Camera`] gives live view frames, captures images, and reads and writes
//! settings. Cameras are only ever driven from their own worker thread
//! ([`worker`]), so a slow camera never blocks the UI (AT12).

#[macro_use]
extern crate brick_i18n;

pub mod exposure;
pub mod raw;
pub mod worker;

use std::fmt;

use serde::{Deserialize, Serialize};

/// How a webcam's power-line filter is set, a preference of the program
/// rather than of a shot (C21).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AntiFlicker {
    /// As the webcam had it.
    #[default]
    Camera,
    Hz50,
    Hz60,
}

/// A camera setting the user can change on the Cinematography tab (CT1).
/// Each camera offers the ones it supports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Setting {
    /// The size of captured frames, such as `1920x1080`. The camera's native
    /// resolution by default (C10).
    Resolution,
    ShutterSpeed,
    Aperture,
    Iso,
    Gain,
    /// A Logitech webcam's HDR, [`OFF`] or [`ON`], which lifts the shadows
    /// (CT1).
    Hdr,
    /// A webcam's color temperature, or a DSLR's white balance preset or
    /// color temperature (CT1).
    WhiteBalance,
    /// A Logitech webcam's tint, from green at 0% to magenta at 100%, as a
    /// share of the device's range (CT1).
    Tint,
    /// A DSLR's picture style, such as Standard (CT1).
    PictureStyle,
    /// A DSLR's drive mode. Only the ones that take one picture are offered
    /// (CT1, C12).
    DriveMode,
    Focus,
    /// A webcam's zoom, as a magnification such as `2.5×` (CT1).
    Zoom,
    /// A Logitech webcam's field of view, as the angle it takes in across
    /// its diagonal, such as `78°` (CT1).
    FieldOfView,
    /// Whether a Logitech webcam reframes and turns its picture over by
    /// itself when it is tilted down to show a desk, [`OFF`] or [`ON`]
    /// (CT1).
    ShowMode,
    /// A webcam's activity light, one of [`ACTIVITY_LED_MODES`], which no
    /// shot saves (C20).
    ActivityLed,
    /// A webcam's picture adjustments, as a share of the device's range
    /// such as `50%` (CT1).
    Brightness,
    Contrast,
    Saturation,
    /// A Logitech webcam's vibrance, which saturates the duller colors
    /// most, as a share of the device's range (CT1).
    Vibrance,
    Sharpness,
    /// How many frames a webcam averages for each capture (C11).
    FrameAveraging,
}

impl Setting {
    pub const ALL: [Setting; 21] = [
        Setting::Resolution,
        Setting::ShutterSpeed,
        Setting::Aperture,
        Setting::Iso,
        Setting::Gain,
        Setting::Hdr,
        Setting::WhiteBalance,
        Setting::Tint,
        Setting::PictureStyle,
        Setting::DriveMode,
        Setting::Focus,
        Setting::Zoom,
        Setting::FieldOfView,
        Setting::ShowMode,
        Setting::ActivityLed,
        Setting::Brightness,
        Setting::Contrast,
        Setting::Saturation,
        Setting::Vibrance,
        Setting::Sharpness,
        Setting::FrameAveraging,
    ];

    /// The setting's name on its own, as a label.
    pub fn label(self) -> String {
        match self {
            Setting::Resolution => t!("setting-resolution"),
            Setting::ShutterSpeed => t!("setting-shutter-speed"),
            Setting::Aperture => t!("setting-aperture"),
            Setting::Iso => t!("setting-iso"),
            Setting::Gain => t!("setting-gain"),
            Setting::Hdr => t!("setting-hdr"),
            Setting::WhiteBalance => t!("setting-white-balance"),
            Setting::Tint => t!("setting-tint"),
            Setting::PictureStyle => t!("setting-picture-style"),
            Setting::DriveMode => t!("setting-drive-mode"),
            Setting::Focus => t!("setting-focus"),
            Setting::Zoom => t!("setting-zoom"),
            Setting::FieldOfView => t!("setting-field-of-view"),
            Setting::ShowMode => t!("setting-show-mode"),
            Setting::ActivityLed => t!("setting-activity-led"),
            Setting::Brightness => t!("setting-brightness"),
            Setting::Contrast => t!("setting-contrast"),
            Setting::Saturation => t!("setting-saturation"),
            Setting::Vibrance => t!("setting-vibrance"),
            Setting::Sharpness => t!("setting-sharpness"),
            Setting::FrameAveraging => t!("setting-frame-averaging"),
        }
    }

    /// The setting's name inside a sentence.
    pub fn in_sentence(self) -> String {
        match self {
            Setting::Resolution => t!("setting-resolution-in-sentence"),
            Setting::ShutterSpeed => t!("setting-shutter-speed-in-sentence"),
            Setting::Aperture => t!("setting-aperture-in-sentence"),
            Setting::Iso => t!("setting-iso-in-sentence"),
            Setting::Gain => t!("setting-gain-in-sentence"),
            Setting::Hdr => t!("setting-hdr-in-sentence"),
            Setting::WhiteBalance => t!("setting-white-balance-in-sentence"),
            Setting::Tint => t!("setting-tint-in-sentence"),
            Setting::PictureStyle => t!("setting-picture-style-in-sentence"),
            Setting::DriveMode => t!("setting-drive-mode-in-sentence"),
            Setting::Focus => t!("setting-focus-in-sentence"),
            Setting::Zoom => t!("setting-zoom-in-sentence"),
            Setting::FieldOfView => t!("setting-field-of-view-in-sentence"),
            Setting::ShowMode => t!("setting-show-mode-in-sentence"),
            Setting::ActivityLed => t!("setting-activity-led-in-sentence"),
            Setting::Brightness => t!("setting-brightness-in-sentence"),
            Setting::Contrast => t!("setting-contrast-in-sentence"),
            Setting::Saturation => t!("setting-saturation-in-sentence"),
            Setting::Vibrance => t!("setting-vibrance-in-sentence"),
            Setting::Sharpness => t!("setting-sharpness-in-sentence"),
            Setting::FrameAveraging => t!("setting-frame-averaging-in-sentence"),
        }
    }
}

/// The values of a camera's settings, as the camera names them. Saved per
/// shot in `shot.conf` (CT7, P12). A setting that is `None` is left as the
/// camera has it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CameraSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolution: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shutter_speed: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aperture: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub iso: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gain: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hdr: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub white_balance: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture_style: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drive_mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zoom: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field_of_view: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_mode: Option<String>,
    #[serde(skip)]
    pub activity_led: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brightness: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contrast: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saturation: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vibrance: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sharpness: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame_averaging: Option<String>,
}

impl CameraSettings {
    pub fn get(&self, setting: Setting) -> Option<&str> {
        self.slot(setting).as_deref()
    }

    pub fn set(&mut self, setting: Setting, value: Option<String>) {
        *self.slot_mut(setting) = value;
    }

    pub fn is_empty(&self) -> bool {
        Setting::ALL.iter().all(|s| self.get(*s).is_none())
    }

    fn slot(&self, setting: Setting) -> &Option<String> {
        match setting {
            Setting::Resolution => &self.resolution,
            Setting::ShutterSpeed => &self.shutter_speed,
            Setting::Aperture => &self.aperture,
            Setting::Iso => &self.iso,
            Setting::Gain => &self.gain,
            Setting::Hdr => &self.hdr,
            Setting::WhiteBalance => &self.white_balance,
            Setting::Tint => &self.tint,
            Setting::PictureStyle => &self.picture_style,
            Setting::DriveMode => &self.drive_mode,
            Setting::Focus => &self.focus,
            Setting::Zoom => &self.zoom,
            Setting::FieldOfView => &self.field_of_view,
            Setting::ShowMode => &self.show_mode,
            Setting::ActivityLed => &self.activity_led,
            Setting::Brightness => &self.brightness,
            Setting::Contrast => &self.contrast,
            Setting::Saturation => &self.saturation,
            Setting::Vibrance => &self.vibrance,
            Setting::Sharpness => &self.sharpness,
            Setting::FrameAveraging => &self.frame_averaging,
        }
    }

    fn slot_mut(&mut self, setting: Setting) -> &mut Option<String> {
        match setting {
            Setting::Resolution => &mut self.resolution,
            Setting::ShutterSpeed => &mut self.shutter_speed,
            Setting::Aperture => &mut self.aperture,
            Setting::Iso => &mut self.iso,
            Setting::Gain => &mut self.gain,
            Setting::Hdr => &mut self.hdr,
            Setting::WhiteBalance => &mut self.white_balance,
            Setting::Tint => &mut self.tint,
            Setting::PictureStyle => &mut self.picture_style,
            Setting::DriveMode => &mut self.drive_mode,
            Setting::Focus => &mut self.focus,
            Setting::Zoom => &mut self.zoom,
            Setting::FieldOfView => &mut self.field_of_view,
            Setting::ShowMode => &mut self.show_mode,
            Setting::ActivityLed => &mut self.activity_led,
            Setting::Brightness => &mut self.brightness,
            Setting::Contrast => &mut self.contrast,
            Setting::Saturation => &mut self.saturation,
            Setting::Vibrance => &mut self.vibrance,
            Setting::Sharpness => &mut self.sharpness,
            Setting::FrameAveraging => &mut self.frame_averaging,
        }
    }
}

/// The choices of a setting that is either off or on, such as a webcam's
/// HDR, as saved in `shot.conf` (CT1).
pub const OFF: &str = "Off";
pub const ON: &str = "On";

/// The modes of a webcam's activity light, in the order Logitech's webcams
/// number them (C20).
pub const ACTIVITY_LED_MODES: [&str; 4] = [OFF, ON, "Blink", "Auto"];

/// The numbers of frames a webcam capture can average, fewest first (C11).
/// One keeps a single frame.
pub const FRAME_AVERAGING: [u16; 5] = [1, 2, 4, 8, 16];

/// The label of a number of frames averaged, as saved in `shot.conf`.
pub fn frame_averaging_label(frames: u16) -> String {
    frames.to_string()
}

/// The label of a resolution setting.
#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
pub fn resolution_label(width: u32, height: u32) -> String {
    format!("{width}x{height}")
}

/// The label of a color temperature, as webcams and DSLRs both name it.
pub fn kelvin_label(kelvin: u32) -> String {
    format!("{kelvin} K")
}

/// The color temperature a white balance label names, if it names one.
pub fn kelvin(label: &str) -> Option<u32> {
    label.strip_suffix(" K")?.parse().ok()
}

/// How far a lens's focus is driven at once, in the camera's three step
/// sizes (C13).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusStep {
    Small,
    Medium,
    Large,
}

/// A request to move a DSLR's lens focus from live view (C13).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FocusDrive {
    Near(FocusStep),
    Far(FocusStep),
    /// Focus once on a point, from 0 to 1 across and down the live view
    /// image.
    Auto(f32, f32),
}

/// A setting the camera supports and the values it accepts, in the order the
/// camera lists them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Control {
    pub setting: Setting,
    pub choices: Vec<String>,
    /// The choice a double click on the setting's slider goes back to: the
    /// one nearest the device's own default, where it has one (CT1).
    pub default: Option<String>,
}

/// A detected camera.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CameraInfo {
    /// Stays the same across runs and reconnects, so the last used camera can
    /// be found again (C5).
    pub id: String,
    pub name: String,
}

/// One live view image, 8 bit RGBA without premultiplied alpha.
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// The files produced by one capture (P14).
pub struct Capture {
    /// The final image exactly as the camera made it, at the resolution the
    /// shot captures at (C10): a RAW file or a JPEG.
    pub full: Original,
    /// The JPEG of about 2K used to show and play the frame, turned the way
    /// the camera is mounted (C19).
    pub high_res: Vec<u8>,
    /// How the camera was mounted for the picture (C19). The previews are
    /// turned by it; the final image is not.
    pub orientation: Orientation,
}

/// How the camera is mounted, which the program undoes so the picture is
/// seen the right way round (C19). Saved per shot (P12).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Orientation {
    /// The camera is mounted upside down, so its picture is turned half a
    /// turn.
    #[serde(default)]
    pub upside_down: bool,
    /// The picture is mirrored left to right, as for a camera that films
    /// the set through a mirror.
    #[serde(default)]
    pub mirrored: bool,
}

impl Orientation {
    /// Whether the picture is shown as the camera gives it.
    pub fn is_upright(self) -> bool {
        self == Self::default()
    }

    /// Whether the picture is flipped left to right and top to bottom.
    /// Turning it half a turn is both flips; mirroring it as well undoes
    /// the first.
    fn flips(self) -> (bool, bool) {
        (self.upside_down != self.mirrored, self.upside_down)
    }

    /// The orientation that, after `self`, gives `other`. Each flip undoes
    /// itself, so it is the flips the two do not share.
    pub fn to(self, other: Self) -> Self {
        Self {
            upside_down: self.upside_down != other.upside_down,
            mirrored: self.mirrored != other.mirrored,
        }
    }

    /// Turns 8 bit RGBA pixels, `width` to a row, in place.
    pub fn turn_rgba(self, width: u32, rgba: &mut [u8]) {
        let (across, down) = self.flips();
        let (pixels, _) = rgba.as_chunks_mut::<4>();
        let width = width as usize;
        if width == 0 {
            return;
        }
        match (across, down) {
            (false, false) => {}
            (true, true) => pixels.reverse(),
            (true, false) => pixels.chunks_exact_mut(width).for_each(<[_]>::reverse),
            (false, true) => {
                let rows = pixels.len() / width;
                for top in 0..rows / 2 {
                    let (above, below) = pixels.split_at_mut((rows - 1 - top) * width);
                    above[top * width..(top + 1) * width].swap_with_slice(&mut below[..width]);
                }
            }
        }
    }

    /// A point from 0 to 1 across and down the turned picture, on the
    /// picture as the camera gives it. Each flip undoes itself, so it also
    /// turns a point of the camera's picture.
    pub fn turn_point(self, (x, y): (f32, f32)) -> (f32, f32) {
        let (across, down) = self.flips();
        (
            if across { 1.0 - x } else { x },
            if down { 1.0 - y } else { y },
        )
    }

    /// The same turn as an Exif orientation, for the image crate.
    pub fn exif(self) -> image::metadata::Orientation {
        use image::metadata::Orientation as Exif;
        match self.flips() {
            (false, false) => Exif::NoTransforms,
            (true, true) => Exif::Rotate180,
            (true, false) => Exif::FlipHorizontal,
            (false, true) => Exif::FlipVertical,
        }
    }

    /// A JPEG turned and encoded again at `quality`, or the JPEG itself
    /// when nothing is turned. Its pixels are turned as they are stored,
    /// with no Exif orientation applied, as the program shows them. A
    /// baseline JPEG is decoded on every core, so a turned capture is still
    /// ready in time (R15).
    pub fn turn_jpeg(self, jpeg: Vec<u8>, quality: u8) -> Result<Vec<u8>> {
        if self.is_upright() {
            return Ok(jpeg);
        }
        let _priority = brick_background::processing_capture();
        let decoded = match brick_image::decode(&jpeg) {
            Some(rgba) => rgba,
            None => {
                let image = image::load_from_memory_with_format(&jpeg, image::ImageFormat::Jpeg)
                    .map_err(|e| {
                        Error::Failed(t!("camera-unreadable-capture", error = e.to_string()))
                    })?
                    .to_rgba8();
                brick_image::Rgba {
                    width: image.width(),
                    height: image.height(),
                    pixels: image.into_raw(),
                }
            }
        };
        let brick_image::Rgba {
            width,
            height,
            mut pixels,
        } = decoded;
        self.turn_rgba(width, &mut pixels);
        let options = brick_image::Options {
            quality,
            sampling: brick_image::Sampling::Quarter,
            restarts: true,
        };
        brick_image::encode_with(width, height, &pixels, 4, options)
            .ok_or_else(|| Error::Failed(t!("camera-turn-failed")))
    }
}

/// A file exactly as the camera made it.
pub struct Original {
    /// The file's extension, lower case and without the dot, such as `cr3`
    /// or `jpg`.
    pub extension: String,
    pub data: Vec<u8>,
}

/// The long edge of the high resolution preview a capture is scaled down to
/// (P14).
pub const HIGH_RES_EDGE: u32 = 2048;
/// The longest edge a JPEG can have and still be kept as the high
/// resolution preview without scaling it down (P14).
const HIGH_RES_LIMIT: u32 = 2560;
/// Quality of the high resolution previews the program makes.
pub const HIGH_RES_QUALITY: u8 = 90;
/// Quality of the final images the program makes of a webcam's pictures.
const WEBCAM_QUALITY: u8 = 95;

impl Capture {
    /// A capture whose final image is a JPEG, such as a DSLR's or a
    /// webcam's motion JPEG frame.
    pub fn from_jpeg(jpeg: Vec<u8>) -> Result<Self> {
        let high_res = high_res(&jpeg)?;
        Ok(Self {
            full: Original {
                extension: "jpg".to_owned(),
                data: jpeg,
            },
            high_res,
            orientation: Orientation::default(),
        })
    }

    /// A capture whose final image is a RAW file, with the JPEG the camera
    /// saved beside it, if any (C4). Without one the preview is made from
    /// the full size JPEG the RAW file holds. A RAW file that did not come
    /// whole is no capture, however good the JPEG beside it is (C7).
    pub fn from_raw(extension: &str, raw: Vec<u8>, jpeg: Option<Vec<u8>>) -> Result<Self> {
        if crate::raw::is_cut_off(&raw) {
            return Err(Error::Failed(t!("camera-raw-cut-off")));
        }
        let high_res = jpeg
            .as_deref()
            .map(high_res)
            .transpose()
            .and_then(|preview| preview.ok_or_else(|| Error::Failed(t!("camera-raw-without-jpeg"))))
            .or_else(|error| high_res(crate::raw::embedded_jpeg(&raw).ok_or(error)?))?;
        Ok(Self {
            full: Original {
                extension: extension.to_ascii_lowercase(),
                data: raw,
            },
            high_res,
            orientation: Orientation::default(),
        })
    }

    /// A capture of a picture the camera gives as pixels, which the program
    /// encodes itself, such as a webcam's frame on macOS or Windows: its
    /// final image is a JPEG of them, and its preview is shrunk from them
    /// rather than from that JPEG, which would have to be decoded again
    /// (R15).
    pub fn from_rgba(width: u32, height: u32, rgba: Vec<u8>) -> Result<Self> {
        let _priority = brick_background::processing_capture();
        let unreadable = || Error::Failed(t!("camera-webcam-unreadable-frame"));
        let jpeg =
            brick_image::encode(width, height, &rgba, 4, WEBCAM_QUALITY).ok_or_else(unreadable)?;
        let high_res = if width.max(height) <= HIGH_RES_LIMIT {
            jpeg.clone()
        } else {
            brick_image::shrink_rgba(width, height, &rgba, HIGH_RES_EDGE, HIGH_RES_QUALITY)
                .ok_or_else(unreadable)?
        };
        Ok(Self {
            full: Original {
                extension: "jpg".to_owned(),
                data: jpeg,
            },
            high_res,
            orientation: Orientation::default(),
        })
    }

    /// A capture of the average of a webcam's frames (C11): its final image
    /// is a JPEG of the average, keeping its chroma as the webcam kept it,
    /// and its preview is shrunk from the average rather than from that
    /// JPEG, which would have to be decoded again (R15).
    pub fn from_sum(mut sum: brick_image::Sum) -> Result<Self> {
        let _priority = brick_background::processing_capture();
        let unreadable = || Error::Failed(t!("camera-webcam-unreadable-frame"));
        let (width, height) = sum
            .size()
            .ok_or_else(|| Error::Failed(t!("camera-webcam-no-picture")))?;
        let jpeg = sum.encode(WEBCAM_QUALITY).ok_or_else(unreadable)?;
        let high_res = if width.max(height) <= HIGH_RES_LIMIT {
            jpeg.clone()
        } else {
            sum.shrink(HIGH_RES_EDGE, HIGH_RES_QUALITY)
                .ok_or_else(unreadable)?
        };
        Ok(Self {
            full: Original {
                extension: "jpg".to_owned(),
                data: jpeg,
            },
            high_res,
            orientation: Orientation::default(),
        })
    }
}

/// The high resolution preview of a JPEG (P14): the JPEG itself when it is
/// about 2K or smaller, and otherwise the JPEG turned upright and scaled
/// down to [`HIGH_RES_EDGE`] on its long edge. A camera's baseline JPEG is
/// shrunk as it is decoded, on every core, so it is ready in a fraction of
/// the time decoding it whole would take (R15). Other scan formats go
/// through a full decode even when no resizing is needed.
fn high_res(jpeg: &[u8]) -> Result<Vec<u8>> {
    let _priority = brick_background::processing_capture();
    if !brick_image::has_scan_end(jpeg) {
        return Err(Error::Failed(t!("camera-incomplete-jpeg")));
    }
    if let Some((width, height)) = brick_image::size(jpeg) {
        if width.max(height) <= HIGH_RES_LIMIT {
            if brick_image::readable(jpeg) {
                return Ok(jpeg.to_vec());
            }
        } else if let Some(preview) = brick_image::shrink(jpeg, HIGH_RES_EDGE, HIGH_RES_QUALITY) {
            return Ok(preview);
        }
    }
    // A tolerant decoder may fill missing scan data with blank pixels.
    // Only give it formats the fast decoder does not support.
    if brick_image::is_baseline(jpeg) {
        return Err(Error::Failed(t!("camera-incomplete-jpeg")));
    }
    decoded_high_res(jpeg)
}

/// [`high_res`] by decoding the whole JPEG, which reads any kind of JPEG.
fn decoded_high_res(jpeg: &[u8]) -> Result<Vec<u8>> {
    use image::{ImageDecoder, ImageReader};
    let unreadable = |e: &dyn fmt::Display| {
        Error::Failed(t!("camera-unreadable-capture", error = e.to_string()))
    };
    let reader = ImageReader::with_format(std::io::Cursor::new(jpeg), image::ImageFormat::Jpeg);
    let mut decoder = reader.into_decoder().map_err(|e| unreadable(&e))?;
    let (width, height) = decoder.dimensions();
    if width.max(height) <= HIGH_RES_LIMIT {
        image::DynamicImage::from_decoder(decoder).map_err(|e| unreadable(&e))?;
        return Ok(jpeg.to_vec());
    }
    let orientation = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut image = image::DynamicImage::from_decoder(decoder).map_err(|e| unreadable(&e))?;
    image.apply_orientation(orientation);
    let scale = f64::from(HIGH_RES_EDGE) / f64::from(image.width().max(image.height()));
    let size = |edge: u32| ((f64::from(edge) * scale).round() as u32).max(1);
    let image = image.resize_exact(
        size(image.width()),
        size(image.height()),
        image::imageops::FilterType::Triangle,
    );
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(
        std::io::Cursor::new(&mut out),
        HIGH_RES_QUALITY,
    )
    .encode_image(&image.to_rgb8())
    .map_err(|e| unreadable(&e))?;
    Ok(out)
}

#[derive(Debug, Clone)]
pub enum Error {
    /// The camera is gone. The worker stops and the camera must be reopened.
    Disconnected(String),
    /// A request failed but the camera is still usable.
    Failed(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Disconnected(message) | Error::Failed(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

/// An open camera (C1).
pub trait Camera: Send {
    /// The settings the camera supports and their accepted values.
    fn controls(&self) -> Vec<Control>;

    /// The camera's current settings.
    fn settings(&self) -> CameraSettings;

    /// Changes one setting to one of its [`Control::choices`].
    fn set(&mut self, setting: Setting, value: &str) -> Result<()>;

    /// The power-line filter: 0 for off, 1 for 50 Hz, 2 for 60 Hz, or 3 for
    /// automatic (C21). `None` where the camera has none, or cannot be asked
    /// until its picture comes back after a change.
    fn power_line_frequency(&self) -> Option<i32> {
        None
    }

    /// Sets the power-line filter to a value [`Self::power_line_frequency`]
    /// gives.
    fn set_power_line_frequency(&mut self, _value: i32) -> Result<()> {
        Ok(())
    }

    /// Starts or stops the live view stream.
    fn set_live_view(&mut self, on: bool) -> Result<()>;

    /// Whether live view is shown on the camera's own screen too while it
    /// runs (C15). Cameras without a screen ignore it.
    fn set_camera_screen(&mut self, _on: bool) -> Result<()> {
        Ok(())
    }

    /// Turns the lens stabilizer off whatever the lens's switch says, or
    /// back to how it was (C16). Cameras that cannot leave it as it is.
    fn turn_off_stabilizer(&mut self, _off: bool) -> Result<()> {
        Ok(())
    }

    /// Waits for the next live view frame.
    fn live_view(&mut self) -> Result<Frame>;

    /// Takes a picture and transfers it to the computer (C3).
    fn capture(&mut self) -> Result<Capture>;

    /// Whether live view can be shown at the aperture a picture is taken
    /// at (CT17).
    fn previews_depth_of_field(&self) -> bool {
        false
    }

    /// Shows live view at the aperture a picture is taken at, or with the
    /// lens wide open, as cameras show it, while live view runs (CT17).
    fn set_depth_of_field_preview(&mut self, _on: bool) -> Result<()> {
        Err(Error::Failed(t!("camera-depth-of-field-unsupported")))
    }

    /// Whether the lens stabilizer was on for the last picture taken, as
    /// the camera recorded it with the picture, or `None` if it did not
    /// (C16).
    fn stabilizer(&self) -> Option<bool> {
        None
    }

    /// Whether the program can drive the lens's focus (C13).
    fn drives_focus(&self) -> bool {
        false
    }

    /// Moves the lens's focus while live view runs (C13).
    fn drive_focus(&mut self, _drive: FocusDrive) -> Result<()> {
        Err(Error::Failed(t!("camera-focus-unsupported")))
    }
}

/// Finds and opens cameras of one kind, such as webcams on this platform or
/// Canon DSLRs.
pub trait Backend: Send {
    /// The cameras currently connected.
    fn detect(&mut self) -> Vec<CameraInfo>;

    fn open(&mut self, id: &str) -> Result<Box<dyn Camera>>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip_through_toml() {
        let mut settings = CameraSettings::default();
        assert!(settings.is_empty());
        settings.set(Setting::ShutterSpeed, Some("1/60".into()));
        settings.set(Setting::Iso, Some("200".into()));
        let text = toml::to_string(&settings).unwrap();
        assert_eq!(text, "shutter_speed = \"1/60\"\niso = \"200\"\n");
        let back: CameraSettings = toml::from_str(&text).unwrap();
        assert_eq!(back, settings);
        assert_eq!(back.get(Setting::Aperture), None);
    }

    fn jpeg(width: u32, height: u32) -> Vec<u8> {
        let image = image::RgbImage::from_pixel(width, height, image::Rgb([90, 60, 30]));
        let mut out = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(std::io::Cursor::new(&mut out))
            .encode_image(&image)
            .unwrap();
        out
    }

    fn size(jpeg: &[u8]) -> (u32, u32) {
        let image = image::load_from_memory(jpeg).unwrap();
        (image.width(), image.height())
    }

    /// P14: a large final image gets a preview of about 2K, and a small one
    /// is its own preview.
    #[test]
    fn previews_are_about_2k() {
        let large = Capture::from_jpeg(jpeg(3000, 2000)).unwrap();
        assert_eq!(large.full.extension, "jpg");
        assert_eq!(size(&large.full.data), (3000, 2000));
        assert_eq!(size(&large.high_res), (2048, 1365));

        let small = jpeg(1920, 1080);
        let capture = Capture::from_jpeg(small.clone()).unwrap();
        assert_eq!(capture.high_res, small);

        assert!(Capture::from_jpeg(b"not a jpeg".to_vec()).is_err());
    }

    /// C4: a RAW file is previewed with the camera's JPEG beside it, or the
    /// one inside it.
    #[test]
    fn raw_captures_are_previewed_by_a_jpeg() {
        let beside = jpeg(2400, 1600);
        let raw = crate::raw::cr3(&jpeg(3600, 2400), b"sensor data");
        let cut_off = raw[..raw.len() - 1].to_vec();
        let capture = Capture::from_raw("CR3", raw.clone(), Some(beside.clone())).unwrap();
        assert_eq!(capture.full.extension, "cr3");
        assert_eq!(capture.full.data, raw);
        assert_eq!(capture.high_res, beside);

        let recovered =
            Capture::from_raw("cr3", raw.clone(), Some(beside[..200].to_vec())).unwrap();
        assert_eq!(size(&recovered.high_res), (2048, 1365));
        let capture = Capture::from_raw("cr3", raw, None).unwrap();
        assert_eq!(size(&capture.high_res), (2048, 1365));

        assert!(Capture::from_raw("cr3", b"sensor data".to_vec(), None).is_err());

        // One cut off is refused even with a good JPEG beside it (C7).
        for cut in [vec![], cut_off] {
            assert!(matches!(
                Capture::from_raw("cr3", cut, Some(beside.clone())),
                Err(Error::Failed(why)) if why == t!("camera-raw-cut-off")
            ));
        }
    }

    #[test]
    fn progressive_jpeg_captures_preserve_the_original() {
        // An 8 by 8 gray ramp encoded by libjpeg with jpeg_simple_progression.
        let jpeg = include_bytes!("../testdata/progressive.jpg");
        let capture = Capture::from_jpeg(jpeg.to_vec()).unwrap();
        assert_eq!(capture.full.data, jpeg);
        assert_eq!(capture.high_res, jpeg);
        assert_eq!(size(&capture.high_res), (8, 8));
        assert!(Capture::from_jpeg(jpeg[..jpeg.len() - 2].to_vec()).is_err());
    }

    #[test]
    fn an_embedded_thumbnail_cannot_finish_a_truncated_capture() {
        let mut data = jpeg(16, 16);
        data.truncate(data.len() - 2);
        let thumb = jpeg(8, 8);
        let mut app = vec![0xff, 0xe1];
        app.extend(((thumb.len() + 2) as u16).to_be_bytes());
        app.extend(thumb);
        data.splice(2..2, app);
        assert!(Capture::from_jpeg(data).is_err());
    }

    /// C19: each orientation turns the picture as the camera's mount needs,
    /// and turning it the same way again undoes it.
    #[test]
    fn orientations_turn_pixels_and_points() {
        // A 2 by 2 picture whose pixels are numbered 1 to 4, row by row.
        let picture: Vec<u8> = (1..=4).flat_map(|n| [n; 4]).collect();
        let turned = |upside_down, mirrored| {
            let orientation = Orientation {
                upside_down,
                mirrored,
            };
            let mut pixels = picture.clone();
            orientation.turn_rgba(2, &mut pixels);
            let order: Vec<u8> = pixels.chunks(4).map(|p| p[0]).collect();
            orientation.turn_rgba(2, &mut pixels);
            assert_eq!(pixels, picture);
            (order, orientation.turn_point((0.25, 0.75)))
        };
        assert_eq!(turned(false, false), (vec![1, 2, 3, 4], (0.25, 0.75)));
        assert_eq!(turned(true, false), (vec![4, 3, 2, 1], (0.75, 0.25)));
        assert_eq!(turned(false, true), (vec![2, 1, 4, 3], (0.75, 0.75)));
        assert_eq!(turned(true, true), (vec![3, 4, 1, 2], (0.25, 0.25)));

        // A picture with an odd number of rows keeps its middle row.
        let mut tall: Vec<u8> = (1..=3).flat_map(|n| [n; 4]).collect();
        let flipped = Orientation {
            upside_down: true,
            mirrored: true,
        };
        flipped.turn_rgba(1, &mut tall);
        assert_eq!(tall.chunks(4).map(|p| p[0]).collect::<Vec<_>>(), [3, 2, 1]);

        let mirrored = Orientation {
            upside_down: false,
            mirrored: true,
        };
        assert_eq!(
            flipped.to(mirrored),
            Orientation {
                upside_down: true,
                mirrored: false,
            }
        );
        assert!(mirrored.to(mirrored).is_upright());
    }

    /// C19: a turned JPEG keeps its size, and an upright one is kept as it
    /// is.
    #[test]
    fn jpegs_are_turned() {
        let picture = jpeg(48, 32);
        let upright = Orientation::default();
        assert_eq!(upright.turn_jpeg(picture.clone(), 90).unwrap(), picture);
        let upside_down = Orientation {
            upside_down: true,
            mirrored: false,
        };
        let turned = upside_down.turn_jpeg(picture, 90).unwrap();
        assert_eq!(size(&turned), (48, 32));
        assert!(upside_down.turn_jpeg(b"not a jpeg".to_vec(), 90).is_err());
    }

    #[test]
    fn kelvin_labels_read_back() {
        assert_eq!(kelvin_label(5600), "5600 K");
        assert_eq!(kelvin("5600 K"), Some(5600));
        assert_eq!(kelvin("Daylight"), None);
    }
}
