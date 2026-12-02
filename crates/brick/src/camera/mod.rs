//! The camera abstraction shared by DSLRs and webcams (C1).
//!
//! A [`Backend`] finds cameras of one kind and opens them. An opened
//! [`Camera`] gives live view frames, captures images, and reads and writes
//! settings. Cameras are only ever driven from their own worker thread
//! ([`worker`]), so a slow camera never blocks the UI (AT12).

#[cfg(target_os = "macos")]
mod avfoundation;
mod canon;
pub mod exposure;
pub mod manager;
#[cfg(target_os = "windows")]
mod mediafoundation;
#[cfg(debug_assertions)]
mod simulated;
#[cfg(target_os = "macos")]
mod uvc;
#[cfg(target_os = "linux")]
mod v4l2;
#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
mod webcam;
mod worker;

use std::fmt;

use serde::{Deserialize, Serialize};

pub use manager::{CameraEvent, Cameras, Connection};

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
    /// A webcam's color temperature, or a DSLR's white balance preset or
    /// color temperature (CT1).
    WhiteBalance,
    /// A DSLR's picture style, such as Standard (CT1).
    PictureStyle,
    /// A DSLR's drive mode. Only the ones that take one picture are offered
    /// (CT1, C12).
    DriveMode,
    Focus,
    /// How many frames a webcam averages for each capture (C11).
    FrameAveraging,
}

impl Setting {
    pub const ALL: [Setting; 10] = [
        Setting::Resolution,
        Setting::ShutterSpeed,
        Setting::Aperture,
        Setting::Iso,
        Setting::Gain,
        Setting::WhiteBalance,
        Setting::PictureStyle,
        Setting::DriveMode,
        Setting::Focus,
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
            Setting::WhiteBalance => t!("setting-white-balance"),
            Setting::PictureStyle => t!("setting-picture-style"),
            Setting::DriveMode => t!("setting-drive-mode"),
            Setting::Focus => t!("setting-focus"),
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
            Setting::WhiteBalance => t!("setting-white-balance-in-sentence"),
            Setting::PictureStyle => t!("setting-picture-style-in-sentence"),
            Setting::DriveMode => t!("setting-drive-mode-in-sentence"),
            Setting::Focus => t!("setting-focus-in-sentence"),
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
    pub white_balance: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture_style: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drive_mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus: Option<String>,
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
            Setting::WhiteBalance => &self.white_balance,
            Setting::PictureStyle => &self.picture_style,
            Setting::DriveMode => &self.drive_mode,
            Setting::Focus => &self.focus,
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
            Setting::WhiteBalance => &mut self.white_balance,
            Setting::PictureStyle => &mut self.picture_style,
            Setting::DriveMode => &mut self.drive_mode,
            Setting::Focus => &mut self.focus,
            Setting::FrameAveraging => &mut self.frame_averaging,
        }
    }
}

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

/// The files produced by one capture.
pub struct Capture {
    pub jpeg: Vec<u8>,
    /// The RAW file and its extension without the dot, when the camera
    /// captures RAW (C4).
    pub raw: Option<(String, Vec<u8>)>,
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

    /// Starts or stops the live view stream.
    fn set_live_view(&mut self, on: bool) -> Result<()>;

    /// Whether live view is shown on the camera's own screen too while it
    /// runs (C15). Cameras without a screen ignore it.
    fn set_camera_screen(&mut self, _on: bool) -> Result<()> {
        Ok(())
    }

    /// Waits for the next live view frame.
    fn live_view(&mut self) -> Result<Frame>;

    /// Takes a picture and transfers it to the computer (C3).
    fn capture(&mut self) -> Result<Capture>;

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

/// Every backend compiled into this build.
// Each backend is compiled in conditionally, so a `vec![]` literal cannot list
// them.
#[allow(unused_mut, clippy::vec_init_then_push)]
pub fn backends() -> Vec<Box<dyn Backend>> {
    let mut backends: Vec<Box<dyn Backend>> = Vec::new();
    #[cfg(target_os = "linux")]
    backends.push(Box::new(v4l2::V4l2Backend));
    #[cfg(target_os = "macos")]
    backends.push(Box::new(avfoundation::AvFoundationBackend));
    #[cfg(target_os = "windows")]
    backends.push(Box::new(mediafoundation::MediaFoundationBackend));
    // R11: without the EDSDK, DSLR support is left out.
    if brick_edsdk::AVAILABLE {
        backends.push(Box::new(canon::CanonBackend));
    }
    #[cfg(debug_assertions)]
    backends.push(Box::new(simulated::SimulatedBackend));
    backends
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

    #[test]
    fn kelvin_labels_read_back() {
        assert_eq!(kelvin_label(5600), "5600 K");
        assert_eq!(kelvin("5600 K"), Some(5600));
        assert_eq!(kelvin("Daylight"), None);
    }
}
