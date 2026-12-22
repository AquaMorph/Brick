//! Safe access to Canon DSLRs through Canon's EOS Digital SDK (EDSDK) (C3).
//!
//! This crate holds all of the unsafe code needed to talk to the EDSDK (R4).
//! The rest of Brick only sees the safe API: [`cameras`] and [`Camera`].
//!
//! The EDSDK is not part of Brick's source (R10), so the build script
//! links it only when it has been installed with `cargo xtask edsdk`. Without
//! it, [`AVAILABLE`] is `false` and every call fails with
//! [`Error::NotInstalled`] (R11).
//!
//! The SDK is not safe to call from several threads at once and delivers
//! camera events only to the thread that asks for them, so every SDK call is
//! made on one thread that this crate starts on first use. The functions here
//! send their work to that thread and wait for the answer.

#[cfg(brick_edsdk)]
mod sdk;
#[cfg(brick_edsdk)]
mod sys;

#[cfg(not(brick_edsdk))]
#[path = "missing.rs"]
mod sdk;

#[cfg(test)]
mod locate;

use std::fmt;
use std::time::Duration;

/// Whether this build was linked with the EDSDK.
pub const AVAILABLE: bool = cfg!(brick_edsdk);

/// The bit of the live view output device for the camera's own screen.
const OUTPUT_SCREEN: u32 = 1;
/// The bit of the live view output device for the computer.
const OUTPUT_COMPUTER: u32 = 2;

/// Where a camera sends live view while the computer shows it, given where it
/// sent it before: to the computer, and to its own screen only with `screen`
/// (C15). The other bits are kept as the camera had them.
#[cfg_attr(not(brick_edsdk), allow(dead_code))]
fn live_view_output(before: u32, screen: bool) -> u32 {
    let output = before | OUTPUT_COMPUTER;
    if screen {
        output | OUTPUT_SCREEN
    } else {
        output & !OUTPUT_SCREEN
    }
}

/// Where a camera sends live view once the computer stops showing it: where
/// it sent it before, without the computer.
#[cfg_attr(not(brick_edsdk), allow(dead_code))]
fn stopped_output(before: u32) -> u32 {
    before & !OUTPUT_COMPUTER
}

/// A camera property read or written as a 32 bit code. What each code means
/// is listed in Canon's EDSDK API reference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Property {
    /// The image size and format, such as RAW + Large Fine JPEG.
    ImageQuality,
    /// The white balance preset, or color temperature.
    WhiteBalance,
    /// The color temperature in Kelvin, used while the white balance is set
    /// to color temperature.
    ColorTemperature,
    PictureStyle,
    /// Single shooting, continuous shooting, the self-timer, and so on.
    DriveMode,
    /// How the lens focuses: one shot, servo, or manual focus when the
    /// lens's focus switch is on MF.
    AfMode,
    /// The shooting mode on the mode dial, such as Manual.
    AeMode,
    Iso,
    Av,
    Tv,
    /// Whether live view is shown at the aperture a picture is taken at, 1,
    /// or with the lens wide open, 0 (CT17). Only while live view runs.
    DepthOfFieldPreview,
    /// Whether the lens stabilizer follows the lens's switch, 0, or is
    /// forced off, 1 (C16). Only some cameras have it, with RF lenses.
    LensStabilizer,
}

impl Property {
    fn id(self) -> u32 {
        match self {
            Property::ImageQuality => 0x0000_0100,
            Property::WhiteBalance => 0x0000_0106,
            Property::ColorTemperature => 0x0000_0107,
            Property::PictureStyle => 0x0000_0114,
            Property::DriveMode => 0x0000_0401,
            Property::AfMode => 0x0000_0404,
            Property::AeMode => 0x0000_0400,
            Property::Iso => 0x0000_0402,
            Property::Av => 0x0000_0405,
            Property::Tv => 0x0000_0406,
            Property::DepthOfFieldPreview => 0x0000_0504,
            Property::LensStabilizer => 0x0100_04c0,
        }
    }
}

/// How far to drive the lens's focus in live view, in the camera's three step
/// sizes, from small to large.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LensDrive {
    Near(Step),
    Far(Step),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Small,
    Medium,
    Large,
}

impl LensDrive {
    fn code(self) -> i32 {
        let (far, step) = match self {
            LensDrive::Near(step) => (0, step),
            LensDrive::Far(step) => (0x8000, step),
        };
        far | match step {
            Step::Small => 1,
            Step::Medium => 2,
            Step::Large => 3,
        }
    }
}

/// A connected camera found by [`cameras`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceInfo {
    /// Where the camera is connected. Changes when it is plugged in again.
    pub port: String,
    /// The camera's model name, such as "Canon EOS R6".
    pub description: String,
}

/// A file sent by the camera after a capture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    /// The name the camera gave the file, such as `IMG_0001.JPG`.
    pub name: String,
    pub data: Vec<u8>,
}

/// A developed RAW file: 8 bit RGB, row by row from the top left, as the
/// sensor saw it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
    /// How to turn the picture upright, as an Exif orientation from 1, already
    /// upright, to 8.
    pub orientation: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// This build does not include the EDSDK (R11).
    NotInstalled,
    /// The SDK could not be started or its thread stopped.
    Stopped(String),
    /// The camera was disconnected or turned off.
    Disconnected,
    /// The camera did not answer in time.
    Timeout,
    /// The camera sent less of a file than it said it holds.
    CutOff,
    /// An SDK error code from `EDSDKErrors.h`.
    Sdk(u32),
}

impl Error {
    pub fn is_disconnected(&self) -> bool {
        matches!(self, Error::Disconnected)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::NotInstalled => f.write_str("This build of Brick has no Canon DSLR support"),
            Error::Stopped(reason) => write!(f, "The Canon SDK stopped: {reason}"),
            Error::Disconnected => f.write_str("The camera was disconnected"),
            Error::Timeout => f.write_str("The camera did not answer in time"),
            Error::CutOff => f.write_str("The camera sent only part of a file"),
            Error::Sdk(code) => write!(f, "Canon SDK error 0x{code:08X}"),
        }
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

/// The Canon cameras currently connected.
pub fn cameras() -> Result<Vec<DeviceInfo>> {
    sdk::cameras()
}

/// Develops the Canon RAW file at `path`, such as a CR3, the way the camera
/// would, with the picture style and white balance it was taken with
/// (EX10). Works without a camera connected. Only the EDSDK for RAW
/// Develop can develop RAW files; the plain EDSDK refuses.
pub fn develop(path: &std::path::Path) -> Result<Picture> {
    sdk::develop(path)
}

/// An open camera. Dropping it closes the camera's session.
#[derive(Debug)]
pub struct Camera {
    id: u64,
}

impl Camera {
    /// Opens the camera connected at `port` ([`DeviceInfo::port`]). Pictures
    /// are sent to the computer and not saved on the camera's memory card
    /// (C3).
    pub fn open(port: &str) -> Result<Self> {
        sdk::open(port).map(|id| Self { id })
    }

    pub fn get(&self, property: Property) -> Result<u32> {
        sdk::get(self.id, property.id())
    }

    pub fn set(&self, property: Property, value: u32) -> Result<()> {
        sdk::set(self.id, property.id(), value)
    }

    /// The values the camera accepts for `property` right now. These change
    /// with the mode dial and the lens.
    pub fn choices(&self, property: Property) -> Result<Vec<u32>> {
        sdk::choices(self.id, property.id())
    }

    /// Turns the lens stabilizer off whatever the lens's switch says, or
    /// back to how it was before (C16). It goes back when the camera is
    /// closed too. Only some cameras allow it, and only with RF lenses.
    pub fn turn_off_stabilizer(&self, off: bool) -> Result<()> {
        sdk::turn_off_stabilizer(self.id, off)
    }

    /// Starts or stops sending live view to the computer. While it is on,
    /// the camera's own screen shows it too only with `screen` (C15).
    /// Calling it again while live view is on switches the screen. Stopping
    /// it leaves the screen as it was before live view started.
    pub fn set_live_view(&self, on: bool, screen: bool) -> Result<()> {
        sdk::set_live_view(self.id, on, screen)
    }

    /// The newest live view image as a JPEG, or `None` if the camera has no
    /// new image ready yet.
    pub fn live_view_frame(&self) -> Result<Option<Vec<u8>>> {
        sdk::live_view_frame(self.id)
    }

    /// Drives the lens's focus nearer or farther. Only works in live view
    /// and with the lens's focus switch on AF.
    pub fn drive_lens(&self, drive: LensDrive) -> Result<()> {
        sdk::drive_lens(self.id, drive.code())
    }

    /// Focuses once in live view on `point`, from 0 to 1 across and down the
    /// live view image. The camera lets go of autofocus by itself shortly
    /// after, so it never focuses again on its own.
    pub fn autofocus(&self, point: (f32, f32)) -> Result<()> {
        sdk::autofocus(self.id, point)
    }

    /// Takes a picture without autofocus and waits up to `timeout` for the
    /// camera to send `files` files, such as two for RAW + JPEG.
    pub fn capture(&self, files: usize, timeout: Duration) -> Result<Vec<File>> {
        sdk::capture(self.id, files, timeout)
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        sdk::close(self.id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A build made where the SDK is installed has it (R10). One that looked
    /// for it where it was not, such as another checkout sharing the target
    /// directory, keeps going without it until its build script runs again.
    #[test]
    fn an_installed_sdk_is_linked() {
        let manifest_dir = std::env::var_os("CARGO_MANIFEST_DIR").map_or_else(
            || std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")),
            std::path::PathBuf::from,
        );
        let os = std::env::consts::OS;
        let sdk = locate::sdk_dir(&manifest_dir, os);
        let installed = locate::library_dir(&sdk, os, std::env::consts::ARCH).is_some();
        assert!(
            AVAILABLE || !installed,
            "the EDSDK is installed in {} but this build was made without it; \
             `touch crates/brick-edsdk/build.rs` makes the next build look for it again",
            sdk.display()
        );
    }

    #[test]
    fn errors_name_their_code() {
        assert_eq!(Error::Sdk(0x1234).to_string(), "Canon SDK error 0x00001234");
        assert!(Error::Disconnected.is_disconnected());
        assert!(!Error::Timeout.is_disconnected());
    }

    #[test]
    fn lens_drives_use_canon_codes() {
        assert_eq!(LensDrive::Near(Step::Small).code(), 0x0000_0001);
        assert_eq!(LensDrive::Near(Step::Large).code(), 0x0000_0003);
        assert_eq!(LensDrive::Far(Step::Small).code(), 0x0000_8001);
        assert_eq!(LensDrive::Far(Step::Medium).code(), 0x0000_8002);
    }

    #[test]
    fn live_view_turns_the_camera_screen_on_or_off() {
        // The camera's screen was showing live view, with another bit set.
        let before = OUTPUT_SCREEN | 0x10;
        assert_eq!(live_view_output(before, false), OUTPUT_COMPUTER | 0x10);
        assert_eq!(
            live_view_output(before, true),
            OUTPUT_SCREEN | OUTPUT_COMPUTER | 0x10
        );
        // The screen was off, and is turned on only when asked.
        assert_eq!(live_view_output(0, false), OUTPUT_COMPUTER);
        assert_eq!(live_view_output(0, true), OUTPUT_SCREEN | OUTPUT_COMPUTER);
        // Stopping leaves the screen as it was.
        assert_eq!(stopped_output(before), before);
        assert_eq!(stopped_output(before | OUTPUT_COMPUTER), before);
        assert_eq!(stopped_output(0), 0);
    }

    #[test]
    #[cfg(brick_edsdk)]
    fn the_sdk_starts() {
        // Lists whatever cameras are connected, which is none without
        // hardware.
        assert!(cameras().is_ok());
        assert_eq!(
            Camera::open("no such port").unwrap_err(),
            Error::Disconnected
        );
        assert!(develop(std::path::Path::new("no such file.cr3")).is_err());
    }

    #[test]
    #[cfg(not(brick_edsdk))]
    fn without_the_sdk_nothing_is_found() {
        assert_eq!(cameras(), Err(Error::NotInstalled));
        assert_eq!(Camera::open("usb").unwrap_err(), Error::NotInstalled);
        assert_eq!(
            develop(std::path::Path::new("a.cr3")),
            Err(Error::NotInstalled)
        );
    }
}
