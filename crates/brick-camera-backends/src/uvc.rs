//! USB Video Class controls for webcams (C8, CT1).
//!
//! AVFoundation does not let programs set a webcam's exposure time, gain,
//! white balance, or focus. USB Video Class webcams accept them as requests
//! on their USB control endpoint instead, addressed to the webcam's camera
//! terminal (exposure, focus, and zoom) and processing unit (gain, white
//! balance, and the picture adjustments). The webcam's descriptors say which controls it has.
//!
//! Logitech webcams such as the MX Brio keep the settings only Logitech's
//! own apps offer, such as field of view, Show Mode, tint, and vibrance, in
//! an extension unit Logitech calls the video pipe, found by its GUID. Logitech
//! does not document it; what each control does was found by changing it
//! and measuring the picture. V4L2 and Windows offer the camera terminal and
//! processing unit controls themselves, but not those of an extension
//! unit, so on Linux and Windows only Logitech extension units are reached through
//! here, by the requests each system's USB Video Class driver passes on
//! ([`Transport`]).

use std::io;

#[cfg(target_os = "macos")]
use brick_avfoundation::usb::UsbDevice;

#[cfg(any(not(target_os = "windows"), test))]
use descriptor::layout;

use super::webcam::Range;

#[cfg(target_os = "macos")]
const CONFIGURATION: u16 = 0x02;
/// A class request to an interface.
#[cfg(target_os = "macos")]
const CLASS_INTERFACE: u8 = 0x21;
#[cfg(target_os = "macos")]
const GET_DESCRIPTOR: u8 = 0x06;
#[cfg(any(not(target_os = "windows"), test))]
pub const SET_CUR: u8 = 0x01;
pub const GET_CUR: u8 = 0x81;
pub const GET_MIN: u8 = 0x82;
pub const GET_MAX: u8 = 0x83;
pub const GET_RES: u8 = 0x84;
pub const GET_LEN: u8 = 0x85;
pub const GET_DEF: u8 = 0x87;
/// Bit 0 says a control can be read and bit 1 that it can be set.
#[cfg(any(not(target_os = "windows"), test))]
const GET_INFO: u8 = 0x86;
/// The GUID of Logitech's video pipe extension unit.
#[cfg(any(target_os = "windows", test))]
pub const VIDEO_PIPE_GUID: u128 = 0x49e4_0215_f434_47fe_b158_0e88_5023_e51b;

/// Logitech's peripheral extension unit, which has the activity light.
#[cfg(target_os = "windows")]
pub const PERIPHERAL_GUID: u128 = 0xffe5_2d21_8030_4e2c_82d9_f587_d005_40bd;

/// Auto exposure modes, as bits of the auto exposure mode control.
#[cfg(target_os = "macos")]
pub const EXPOSURE_MANUAL: i32 = 0x01;
#[cfg(target_os = "macos")]
pub const EXPOSURE_AUTO: i32 = 0x02;
#[cfg(target_os = "macos")]
pub const EXPOSURE_APERTURE_PRIORITY: i32 = 0x08;

/// The part of the webcam a control belongs to: a terminal or a unit, which
/// the USB Video Class calls entities.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Entity {
    CameraTerminal,
    ProcessingUnit,
    /// Logitech's video pipe extension unit.
    VideoPipe,
    /// Logitech's peripheral extension unit.
    Peripheral,
}

/// Linux and Windows use this path for Logitech extension controls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub enum Control {
    /// One of the `EXPOSURE_*` modes.
    AutoExposureMode,
    /// Whether the webcam may lower the frame rate to expose longer.
    AutoExposurePriority,
    /// In units of 100 µs.
    ExposureTime,
    FocusAbsolute,
    FocusAuto,
    Gain,
    /// In kelvin.
    WhiteBalanceTemperature,
    WhiteBalanceAuto,
    ZoomAbsolute,
    /// Signed, unlike the other controls.
    Brightness,
    Contrast,
    Saturation,
    Sharpness,
    /// Off (0) or on (1) on most webcams. Logitech calls it HDR.
    BacklightCompensation,
    /// Off (0), 50 Hz (1), 60 Hz (2), or automatic (3), which older
    /// webcams may not have.
    PowerLineFrequency,
    /// One of [`super::webcam::FIELDS_OF_VIEW`].
    FieldOfView,
    /// Off (0) or on (1).
    ShowMode,
    /// The activity light's mode, one byte of a five byte packet (C20).
    ActivityLed,
    /// 0 to 100, green to magenta.
    Tint,
    /// 0 to 255.
    Vibrance,
}

impl Control {
    /// The controls of Logitech's video pipe.
    pub const VIDEO_PIPE: [Control; 4] = [
        Control::FieldOfView,
        Control::ShowMode,
        Control::Tint,
        Control::Vibrance,
    ];

    /// The unit, control selector, value size in bytes, and bit in the
    /// unit's `bmControls`, from the USB Video Class 1.1 specification, or
    /// for the video pipe as an MX Brio has them. An extension unit's bit
    /// for a control is one below its selector.
    fn spec(self) -> (Entity, u8, u16, u32) {
        use Entity::{CameraTerminal as Ct, ProcessingUnit as Pu, VideoPipe as Vp};
        match self {
            Control::AutoExposureMode => (Ct, 0x02, 1, 1),
            Control::AutoExposurePriority => (Ct, 0x03, 1, 2),
            Control::ExposureTime => (Ct, 0x04, 4, 3),
            Control::FocusAbsolute => (Ct, 0x06, 2, 5),
            Control::FocusAuto => (Ct, 0x08, 1, 17),
            Control::Gain => (Pu, 0x04, 2, 9),
            Control::WhiteBalanceTemperature => (Pu, 0x0a, 2, 6),
            Control::WhiteBalanceAuto => (Pu, 0x0b, 1, 12),
            Control::ZoomAbsolute => (Ct, 0x0b, 2, 9),
            Control::Brightness => (Pu, 0x02, 2, 0),
            Control::Contrast => (Pu, 0x03, 2, 1),
            Control::Saturation => (Pu, 0x07, 2, 3),
            Control::Sharpness => (Pu, 0x08, 2, 4),
            Control::BacklightCompensation => (Pu, 0x01, 2, 8),
            Control::PowerLineFrequency => (Pu, 0x05, 1, 10),
            Control::FieldOfView => (Vp, 0x05, 1, 4),
            Control::ActivityLed => (Entity::Peripheral, 0x09, 5, 8),
            Control::ShowMode => (Vp, 0x0d, 1, 12),
            Control::Tint => (Vp, 0x12, 1, 17),
            Control::Vibrance => (Vp, 0x14, 1, 19),
        }
    }

    /// Whether changing the control restarts the webcam's picture, which
    /// then stops for a moment: on an MX Brio, for about 1.2 s after HDR
    /// changes, 0.5 s after Show Mode does, and 0.3 s after the field of
    /// view does. Setting the value it has already restarts nothing.
    pub fn restarts_picture(self) -> bool {
        matches!(
            self,
            Control::BacklightCompensation | Control::FieldOfView | Control::ShowMode
        )
    }

    /// The control's selector, which names it within its unit.
    #[cfg(target_os = "windows")]
    pub fn selector(self) -> u8 {
        self.spec().1
    }

    /// Whether the control's value is a signed number.
    fn signed(self) -> bool {
        self == Control::Brightness
    }
}

/// How requests reach a webcam's controls: a request such as `GET_CUR`
/// for control `selector` of the terminal or unit `unit`, whose ID the
/// webcam's descriptors give.
pub trait Transport {
    /// Sends a request that answers with `length` bytes.
    fn get(&self, unit: u8, selector: u8, request: u8, length: u16) -> io::Result<Vec<u8>>;
    /// Sets a control to `value`, as many bytes as the control takes.
    fn set(&self, unit: u8, selector: u8, value: &[u8]) -> io::Result<()>;
}

/// Where a webcam's controls are found, read from its configuration
/// descriptor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Layout {
    interface: u8,
    /// The camera terminal's ID and the controls it has.
    terminal: Option<(u8, u32)>,
    /// The processing unit's ID and the controls it has.
    processing: Option<(u8, u32)>,
    /// Logitech's video pipe's ID and the controls it has.
    video_pipe: Option<(u8, u32)>,
    /// Logitech's peripheral extension unit's ID and the controls it has.
    peripheral: Option<(u8, u32)>,
}

/// A USB Video Class webcam's controls.
pub struct Uvc<T> {
    transport: T,
    layout: Layout,
}

/// A webcam's USB control endpoint, which takes requests for its video
/// control interface.
#[cfg(target_os = "macos")]
pub struct Usb {
    usb: UsbDevice,
    interface: u8,
}

#[cfg(target_os = "macos")]
impl Usb {
    /// The `wIndex` of requests for a control: the unit ID and interface.
    fn index(&self, unit: u8) -> u16 {
        u16::from(unit) << 8 | u16::from(self.interface)
    }
}

#[cfg(target_os = "macos")]
impl Transport for Usb {
    fn get(&self, unit: u8, selector: u8, request: u8, length: u16) -> io::Result<Vec<u8>> {
        self.usb.control_in(
            CLASS_INTERFACE,
            request,
            u16::from(selector) << 8,
            self.index(unit),
            length,
        )
    }

    fn set(&self, unit: u8, selector: u8, value: &[u8]) -> io::Result<()> {
        self.usb.control_out(
            CLASS_INTERFACE,
            SET_CUR,
            u16::from(selector) << 8,
            self.index(unit),
            value,
        )
    }
}

#[cfg(target_os = "macos")]
impl Uvc<Usb> {
    /// The controls of the webcam with an AVFoundation unique ID, if it is a
    /// USB Video Class webcam.
    pub fn open(unique_id: &str) -> Option<Self> {
        let (location, vendor, product) = usb_address(unique_id)?;
        let usb = UsbDevice::find(location, vendor, product).ok()?;
        let header = usb
            .control_in(0x00, GET_DESCRIPTOR, CONFIGURATION << 8, 0, 9)
            .ok()?;
        let total = u16::from_le_bytes([*header.get(2)?, *header.get(3)?]);
        let descriptor = usb
            .control_in(0x00, GET_DESCRIPTOR, CONFIGURATION << 8, 0, total)
            .ok()?;
        let layout = layout(&descriptor, None)?;
        let interface = layout.interface;
        Some(Self::new(Usb { usb, interface }, layout))
    }
}

impl<T: Transport> Uvc<T> {
    fn new(transport: T, layout: Layout) -> Self {
        let mut uvc = Uvc { transport, layout };
        uvc.check_video_pipe();
        uvc
    }

    /// Logitech extension units of a webcam whose other controls are reached
    /// another way, as V4L2 reaches them, if its configuration descriptor
    /// (as `descriptors`, which may start with its device descriptor) says
    /// video control interface `interface` has one.
    #[cfg(target_os = "linux")]
    pub fn extensions(transport: T, descriptors: &[u8], interface: u8) -> Option<Self> {
        let layout = layout(descriptors, Some(interface))?;
        layout.video_pipe.or(layout.peripheral)?;
        Some(Self::new(
            transport,
            Layout {
                terminal: None,
                processing: None,
                ..layout
            },
        ))
    }

    /// Only the video pipe, reached through a transport that finds it
    /// itself, as Windows does, without the webcam's descriptors. Which
    /// controls it has is told by their sizes alone.
    #[cfg(target_os = "windows")]
    pub fn found_video_pipe(transport: T) -> Self {
        let bits = Control::VIDEO_PIPE
            .iter()
            .fold(0, |bits, control| bits | 1 << control.spec().3);
        Self::new(
            transport,
            Layout {
                interface: 0,
                terminal: None,
                processing: None,
                video_pipe: Some((0, bits)),
                peripheral: None,
            },
        )
    }

    #[cfg(target_os = "windows")]
    pub fn found_peripheral(transport: T) -> Self {
        Self::new(
            transport,
            Layout {
                interface: 0,
                terminal: None,
                processing: None,
                video_pipe: None,
                peripheral: Some((0, 1 << Control::ActivityLed.spec().3)),
            },
        )
    }

    /// Whether the webcam says it has the control.
    pub fn has(&self, control: Control) -> bool {
        self.address(control).is_some()
    }

    /// Whether the webcam has Logitech's video pipe with any of the
    /// controls this program knows, as Logitech's webcams with its own
    /// settings do.
    pub fn logitech(&self) -> bool {
        Control::VIDEO_PIPE.iter().any(|control| self.has(*control))
    }

    /// Leaves out the video pipe controls whose values are not the size
    /// this program knows them by, as on a webcam that uses the selector
    /// for something else. Nothing documents the video pipe, so this is
    /// the only check it can make.
    fn check_video_pipe(&mut self) {
        let Some((id, mut bits)) = self.layout.video_pipe else {
            return;
        };
        for control in Control::VIDEO_PIPE {
            let (_, selector, length, bit) = control.spec();
            let Some(unit) = self.address(control) else {
                continue;
            };
            let size = self
                .transport
                .get(unit, selector, GET_LEN, 2)
                .ok()
                .filter(|data| data.len() == 2)
                .map(|data| u16::from_le_bytes([data[0], data[1]]));
            if size != Some(length) {
                bits &= !(1 << bit);
            }
        }
        self.layout.video_pipe = Some((id, bits));
    }

    fn led_packet(&self) -> io::Result<[u8; 5]> {
        let control = Control::ActivityLed;
        let unit = self.address(control).ok_or_else(unsupported)?;
        let (_, selector, length, _) = control.spec();
        self.transport
            .get(unit, selector, GET_CUR, length)?
            .try_into()
            .map_err(|_| unsupported())
    }

    pub fn has_activity_led(&self) -> bool {
        let control = Control::ActivityLed;
        let Some(unit) = self.address(control) else {
            return false;
        };
        let (_, selector, length, _) = control.spec();
        // Windows KS exposes the property length but no UVC GET_INFO.
        #[cfg(not(target_os = "windows"))]
        if !self
            .transport
            .get(unit, selector, GET_INFO, 1)
            .is_ok_and(|v| matches!(v.as_slice(), [flags] if flags & 3 == 3))
        {
            return false;
        }
        self.transport
            .get(unit, selector, GET_LEN, 2)
            .is_ok_and(|v| v == length.to_le_bytes())
            && self.get(control).is_ok()
    }

    pub fn led_mode(&self) -> Option<String> {
        let mode = usize::try_from(self.get(Control::ActivityLed).ok()?).ok()?;
        Some(super::ACTIVITY_LED_MODES.get(mode)?.to_string())
    }

    pub fn set_led(&self, mode: &str) -> io::Result<()> {
        let index = super::ACTIVITY_LED_MODES
            .iter()
            .position(|m| *m == mode)
            .ok_or_else(unsupported)?;
        self.set(Control::ActivityLed, index as i32)
    }

    pub fn get(&self, control: Control) -> io::Result<i32> {
        if control == Control::ActivityLed {
            let mode = self.led_packet()?[1];
            return (mode <= 3)
                .then_some(i32::from(mode))
                .ok_or_else(unsupported);
        }
        self.read(control, GET_CUR)
    }

    pub fn set(&self, control: Control, value: i32) -> io::Result<()> {
        let (_, selector, length, _) = control.spec();
        let unit = self.address(control).ok_or_else(unsupported)?;
        if control == Control::ActivityLed {
            if !(0..=3).contains(&value) {
                return Err(unsupported());
            }
            // Logitech LED1 packs mode alongside blink frequency and other
            // device state. Preserve everything except the mode byte.
            let mut packet = self.led_packet()?;
            packet[1] = value as u8;
            return self.transport.set(unit, selector, &packet);
        }
        let bytes = value.to_le_bytes();
        self.transport
            .set(unit, selector, &bytes[..usize::from(length)])
    }

    pub fn range(&self, control: Control) -> io::Result<Range> {
        Ok(Range {
            minimum: self.read(control, GET_MIN)?,
            maximum: self.read(control, GET_MAX)?,
            step: self.read(control, GET_RES)?,
        })
    }

    /// The value the webcam starts with.
    pub fn default(&self, control: Control) -> io::Result<i32> {
        self.read(control, GET_DEF)
    }

    /// The `EXPOSURE_*` modes the webcam offers, as bits.
    #[cfg(target_os = "macos")]
    pub fn exposure_modes(&self) -> i32 {
        self.read(Control::AutoExposureMode, GET_RES).unwrap_or(0)
    }

    fn read(&self, control: Control, request: u8) -> io::Result<i32> {
        let (_, selector, length, _) = control.spec();
        let unit = self.address(control).ok_or_else(unsupported)?;
        let data = self.transport.get(unit, selector, request, length)?;
        if data.len() != usize::from(length) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                t!("camera-webcam-short-answer"),
            ));
        }
        Ok(if control.signed() {
            signed(&data)
        } else {
            unsigned(&data)
        })
    }

    /// The ID of the unit that has a control, if the webcam has the control.
    fn address(&self, control: Control) -> Option<u8> {
        let (unit, _, _, bit) = control.spec();
        let (id, controls) = match unit {
            Entity::CameraTerminal => self.layout.terminal,
            Entity::ProcessingUnit => self.layout.processing,
            Entity::VideoPipe => self.layout.video_pipe,
            Entity::Peripheral => self.layout.peripheral,
        }?;
        (controls & (1 << bit) != 0).then_some(id)
    }
}

fn unsupported() -> io::Error {
    io::Error::new(io::ErrorKind::Unsupported, t!("camera-webcam-no-control"))
}

/// A little endian unsigned value of up to four bytes. Values that do not
/// fit an `i32` are capped.
fn unsigned(data: &[u8]) -> i32 {
    let mut bytes = [0u8; 4];
    let n = data.len().min(4);
    bytes[..n].copy_from_slice(&data[..n]);
    i32::try_from(u32::from_le_bytes(bytes)).unwrap_or(i32::MAX)
}

/// A little endian two's complement value of up to four bytes.
fn signed(data: &[u8]) -> i32 {
    let n = data.len().min(4);
    if n == 0 {
        return 0;
    }
    let mut bytes = [0u8; 4];
    bytes[..n].copy_from_slice(&data[..n]);
    let shift = 32 - 8 * n as u32;
    // Moving the value to the top and back copies its sign bit down.
    ((u32::from_le_bytes(bytes) << shift) as i32) >> shift
}

/// The USB location ID, vendor ID, and product ID in an AVFoundation unique
/// ID. macOS names USB webcams `0x` followed by those three in hex, as in
/// `0x10340000046d0824`. The location has no leading zeros, so it can be
/// shorter than eight digits, as in `0x3200000046d0944`.
#[cfg(any(target_os = "macos", test))]
fn usb_address(unique_id: &str) -> Option<(u32, u16, u16)> {
    let hex = unique_id.strip_prefix("0x")?;
    if !(9..=16).contains(&hex.len()) || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let (location, ids) = hex.split_at(hex.len() - 8);
    Some((
        u32::from_str_radix(location, 16).ok()?,
        u16::from_str_radix(&ids[..4], 16).ok()?,
        u16::from_str_radix(&ids[4..], 16).ok()?,
    ))
}

/// Reading a webcam's configuration descriptor, which Windows does not
/// give programs, so it finds the video pipe itself.
#[cfg(any(not(target_os = "windows"), test))]
mod descriptor {
    use super::Layout;

    /// The interface class and subclass of a video control interface.
    const VIDEO_CONTROL: (u8, u8) = (0x0e, 0x01);
    const INTERFACE: u8 = 0x04;
    const CS_INTERFACE: u8 = 0x24;
    const INPUT_TERMINAL: u8 = 0x02;
    const PROCESSING_UNIT: u8 = 0x05;
    const EXTENSION_UNIT: u8 = 0x06;
    const CAMERA_TERMINAL: u16 = 0x0201;

    /// The video pipe's GUID as a descriptor holds it, with its first three
    /// fields little endian.
    pub(super) const VIDEO_PIPE: [u8; 16] = [
        0x15, 0x02, 0xe4, 0x49, 0x34, 0xf4, 0xfe, 0x47, 0xb1, 0x58, 0x0e, 0x88, 0x50, 0x23, 0xe5,
        0x1b,
    ];

    // Logitech peripheral extension unit, in USB byte order.
    const PERIPHERAL: [u8; 16] = [
        0x21, 0x2d, 0xe5, 0xff, 0x30, 0x80, 0x2c, 0x4e, 0x82, 0xd9, 0xf5, 0x87, 0xd0, 0x05, 0x40,
        0xbd,
    ];

    /// Finds the video control interface and its camera terminal, processing
    /// unit, and Logitech extension units in a configuration descriptor: the first,
    /// or the one numbered `interface`.
    pub(super) fn layout(descriptor: &[u8], interface: Option<u8>) -> Option<Layout> {
        let mut found: Option<Layout> = None;
        let mut in_video_control = false;
        let mut rest = descriptor;
        while let [length, kind, ..] = *rest {
            let length = usize::from(length);
            if length < 2 || length > rest.len() {
                break;
            }
            let d = &rest[..length];
            rest = &rest[length..];
            match kind {
                INTERFACE if d.len() >= 7 => {
                    in_video_control = (d[5], d[6]) == VIDEO_CONTROL
                        && found.is_none()
                        && interface.is_none_or(|number| number == d[2]);
                    if in_video_control {
                        found = Some(Layout {
                            interface: d[2],
                            terminal: None,
                            processing: None,
                            video_pipe: None,
                            peripheral: None,
                        });
                    }
                }
                CS_INTERFACE if in_video_control && d.len() >= 3 => {
                    let Some(layout) = found.as_mut() else {
                        continue;
                    };
                    match d[2] {
                        INPUT_TERMINAL if d.len() >= 15 => {
                            if u16::from_le_bytes([d[4], d[5]]) == CAMERA_TERMINAL {
                                layout.terminal = Some((d[3], bitmap(d, 14)));
                            }
                        }
                        PROCESSING_UNIT if d.len() >= 8 => {
                            layout.processing = Some((d[3], bitmap(d, 7)));
                        }
                        // The GUID, the number of controls, and the number of
                        // inputs, whose IDs come before the bitmap's size. The
                        // bitmap is followed by the unit's name, so a bitmap
                        // that runs into it or past the end is not trusted.
                        EXTENSION_UNIT if d.len() >= 24 => {
                            let size_at = 22 + usize::from(d[21]);
                            let fits = d
                                .get(size_at)
                                .is_some_and(|size| size_at + usize::from(*size) + 2 <= d.len());
                            if fits {
                                let unit = Some((d[3], bitmap(d, size_at)));
                                if d[4..20] == VIDEO_PIPE {
                                    layout.video_pipe = unit;
                                } else if d[4..20] == PERIPHERAL {
                                    layout.peripheral = unit;
                                }
                            }
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        found
    }

    /// A `bmControls` bitmap whose size is the byte at `size_at`, as far as
    /// its first four bytes go.
    pub(super) fn bitmap(d: &[u8], size_at: usize) -> u32 {
        let size = usize::from(d[size_at]).min(4);
        let start = size_at + 1;
        let end = (start + size).min(d.len());
        let bits = &d[start.min(end)..end];
        let mut bytes = [0u8; 4];
        bytes[..bits.len()].copy_from_slice(bits);
        u32::from_le_bytes(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::descriptor::{VIDEO_PIPE, bitmap};
    use super::*;

    /// The video control part of a real webcam's configuration descriptor.
    #[rustfmt::skip]
    const DESCRIPTOR: &[u8] = &[
        // Configuration.
        0x09, 0x02, 0x00, 0x00, 0x02, 0x01, 0x00, 0x80, 0xfa,
        // Interface association.
        0x08, 0x0b, 0x00, 0x02, 0x0e, 0x03, 0x00, 0x02,
        // Video control interface 0.
        0x09, 0x04, 0x00, 0x00, 0x01, 0x0e, 0x01, 0x00, 0x02,
        // Header.
        0x0d, 0x24, 0x01, 0x00, 0x01, 0xd9, 0x00, 0x00, 0x6c, 0xdc, 0x02, 0x01, 0x01,
        // Camera terminal 1: auto exposure mode and priority, exposure time.
        0x12, 0x24, 0x02, 0x01, 0x01, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x03, 0x0e, 0x00, 0x00,
        // Processing unit 2: gain, white balance, and more.
        0x0b, 0x24, 0x05, 0x02, 0x01, 0x00, 0x40, 0x02, 0x5b, 0x17, 0x00,
        // Output terminal.
        0x09, 0x24, 0x03, 0x05, 0x01, 0x01, 0x00, 0x04, 0x00,
        // Video streaming interface 1.
        0x09, 0x04, 0x01, 0x00, 0x00, 0x0e, 0x02, 0x00, 0x00,
        0x0e, 0x24, 0x01, 0x01, 0x00, 0x00, 0x81, 0x00, 0x05, 0x00, 0x00, 0x00, 0x01, 0x00,
    ];

    /// The video control part of an MX Brio's configuration descriptor,
    /// firmware 1.1.394, with Logitech's extension units.
    #[rustfmt::skip]
    const MX_BRIO: &[u8] = &[
        // Configuration.
        0x09, 0x02, 0xbe, 0x0d, 0x06, 0x01, 0x00, 0x80, 0x70,
        // Interface association.
        0x08, 0x0b, 0x00, 0x02, 0x0e, 0x03, 0x00, 0x00,
        // Video control interface 0.
        0x09, 0x04, 0x00, 0x00, 0x01, 0x0e, 0x01, 0x00, 0x00,
        // Header.
        0x0d, 0x24, 0x01, 0x00, 0x01, 0x0c, 0x01, 0x80, 0xc3, 0xc9, 0x01, 0x01, 0x01,
        // Output terminal.
        0x09, 0x24, 0x03, 0x04, 0x01, 0x01, 0x00, 0x02, 0x00,
        // Extension unit 6, firmware update.
        0x1b, 0x24, 0x06, 0x06, 0xd0, 0x9e, 0xe4, 0x23, 0x78, 0x11, 0x31, 0x4f, 0xae, 0x52,
        0xd2, 0xfb, 0x8a, 0x8d, 0x3b, 0x48, 0x05, 0x01, 0x03, 0x02, 0xff, 0x7f, 0x00,
        // Extension unit 10, the video pipe.
        0x1c, 0x24, 0x06, 0x0a, 0x15, 0x02, 0xe4, 0x49, 0x34, 0xf4, 0xfe, 0x47, 0xb1, 0x58,
        0x0e, 0x88, 0x50, 0x23, 0xe5, 0x1b, 0x0e, 0x01, 0x03, 0x03, 0xba, 0x1f, 0x1e, 0x00,
        // Extension unit 11, Logitech's peripheral unit.
        0x1c, 0x24, 0x06, 0x0b, 0x21, 0x2d, 0xe5, 0xff, 0x30, 0x80, 0x2c, 0x4e, 0x82, 0xd9,
        0xf5, 0x87, 0xd0, 0x05, 0x40, 0xbd, 0x07, 0x01, 0x03, 0x03, 0x64, 0xc9, 0x83, 0x00,
        // Camera terminal 1.
        0x12, 0x24, 0x02, 0x01, 0x01, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x03, 0x2e, 0x0a, 0x02,
        // Processing unit 3.
        0x0b, 0x24, 0x05, 0x03, 0x01, 0x00, 0x00, 0x02, 0x5b, 0x17, 0x00,
        // Video streaming interface 1.
        0x09, 0x04, 0x01, 0x00, 0x00, 0x0e, 0x02, 0x00, 0x00,
    ];

    /// Whether a layout says it has a control.
    fn has(layout: &Layout, control: Control) -> bool {
        let (unit, _, _, bit) = control.spec();
        let found = match unit {
            Entity::CameraTerminal => layout.terminal,
            Entity::ProcessingUnit => layout.processing,
            Entity::VideoPipe => layout.video_pipe,
            Entity::Peripheral => layout.peripheral,
        };
        found.is_some_and(|(_, bits)| bits & (1 << bit) != 0)
    }

    #[test]
    fn layout_finds_the_terminal_and_processing_unit() {
        let layout = layout(DESCRIPTOR, None).unwrap();
        assert_eq!(layout.interface, 0);
        assert_eq!(layout.terminal, Some((1, 0x0e)));
        assert_eq!(layout.processing, Some((2, 0x175b)));
        assert_eq!(layout.video_pipe, None);
    }

    #[test]
    fn layout_finds_logitechs_video_pipe_by_its_guid() {
        let brio = layout(MX_BRIO, None).unwrap();
        assert_eq!(brio.interface, 0);
        assert_eq!(brio.terminal, Some((1, 0x020a2e)));
        assert_eq!(brio.processing, Some((3, 0x175b)));
        // Not the firmware update unit or the peripheral unit before and
        // after it.
        assert_eq!(brio.video_pipe, Some((10, 0x1e1fba)));
        for control in Control::VIDEO_PIPE {
            assert!(has(&brio, control), "{control:?}");
        }
        assert!(has(&brio, Control::BacklightCompensation));
        assert!(has(&brio, Control::ZoomAbsolute));
        // A video pipe cut short, or whose inputs run past its end, is left
        // out rather than read past.
        assert_eq!(layout(&MX_BRIO[..90], None).unwrap().video_pipe, None);
        let mut inputs = MX_BRIO.to_vec();
        inputs[75 + 21] = 0x10;
        assert_eq!(layout(&inputs, None).unwrap().video_pipe, None);
        // A bitmap that says it is four bytes would take the unit's name
        // for its last.
        let mut long = MX_BRIO.to_vec();
        long[75 + 23] = 4;
        assert_eq!(layout(&long, None).unwrap().video_pipe, None);
    }

    #[test]
    fn layout_takes_the_interface_asked_for() {
        // As Linux gives the descriptors, after the device descriptor.
        let mut with_device = vec![
            0x12, 0x01, 0x20, 0x03, 0xef, 0x02, 0x01, 0x09, 0x6d, 0x04, 0x44, 0x09, 0x21, 0x00,
            0x00, 0x02, 0x03, 0x01,
        ];
        with_device.extend_from_slice(MX_BRIO);
        let brio = layout(&with_device, Some(0)).unwrap();
        assert_eq!(brio, layout(MX_BRIO, None).unwrap());
        // Interface 1 streams video; it has no controls.
        assert_eq!(layout(&with_device, Some(1)), None);
    }

    #[test]
    fn the_video_pipe_guid_is_the_one_descriptors_hold() {
        let guid = VIDEO_PIPE_GUID;
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&((guid >> 96) as u32).to_le_bytes());
        bytes.extend_from_slice(&((guid >> 80) as u16).to_le_bytes());
        bytes.extend_from_slice(&((guid >> 64) as u16).to_le_bytes());
        bytes.extend_from_slice(&(guid as u64).to_be_bytes());
        assert_eq!(bytes, VIDEO_PIPE);
    }

    /// A webcam's controls as a transport sees them: the size of each
    /// control by its selector, the same for every unit, and the requests
    /// sent.
    struct Fake {
        lengths: Vec<(u8, u16)>,
        sent: std::cell::RefCell<Vec<Request>>,
    }

    /// A request a transport was sent: the unit, the selector, the
    /// request, and the value set.
    type Request = (u8, u8, u8, Vec<u8>);

    impl Transport for Fake {
        fn get(&self, unit: u8, selector: u8, request: u8, length: u16) -> io::Result<Vec<u8>> {
            self.sent
                .borrow_mut()
                .push((unit, selector, request, Vec::new()));
            let size = self
                .lengths
                .iter()
                .find(|(s, _)| *s == selector)
                .map(|(_, size)| *size)
                .ok_or_else(|| io::Error::other("no such control"))?;
            Ok(match request {
                GET_LEN => size.to_le_bytes().to_vec(),
                GET_INFO => vec![3],
                GET_CUR if selector == 9 => vec![1, 3, 1, 20, 2],
                GET_MAX => vec![0xff; usize::from(length)],
                _ => vec![1; usize::from(length)],
            })
        }

        fn set(&self, unit: u8, selector: u8, value: &[u8]) -> io::Result<()> {
            self.sent
                .borrow_mut()
                .push((unit, selector, SET_CUR, value.to_vec()));
            Ok(())
        }
    }

    #[test]
    fn brio_led_preserves_blink_frequency_and_other_bytes() {
        let descriptor = [
            9, 4, 0, 0, 1, 14, 1, 0, 0, 28, 36, 6, 11, 0x21, 0x2d, 0xe5, 0xff, 0x30, 0x80, 0x2c,
            0x4e, 0x82, 0xd9, 0xf5, 0x87, 0xd0, 0x05, 0x40, 0xbd, 6, 1, 3, 3, 0, 0xc1, 3, 0,
        ];
        let make = |size| {
            Uvc::new(
                Fake {
                    lengths: vec![(9, size)],
                    sent: Default::default(),
                },
                layout(&descriptor, None).unwrap(),
            )
        };
        assert!(!make(3).has_activity_led());
        let uvc = make(5);
        assert!(uvc.has_activity_led());
        assert!(uvc.transport.sent.borrow().iter().all(|r| r.2 != SET_CUR));
        assert_eq!(uvc.led_mode().as_deref(), Some("Auto"));
        assert_eq!(uvc.get(Control::ActivityLed).unwrap(), 3);
        for mode in 0..=3 {
            uvc.set_led(super::super::ACTIVITY_LED_MODES[mode as usize])
                .unwrap();
            assert_eq!(
                uvc.transport.sent.borrow().last(),
                Some(&(11, 9, SET_CUR, vec![1, mode as u8, 1, 20, 2]))
            );
        }
        assert!(uvc.set(Control::ActivityLed, 4).is_err());
    }

    #[test]
    fn video_pipe_controls_of_another_size_are_left_out() {
        // Tint answers that it takes two bytes, not one.
        let fake = Fake {
            lengths: vec![(0x05, 1), (0x0d, 1), (0x12, 2), (0x14, 1)],
            sent: Default::default(),
        };
        let uvc = Uvc::new(fake, layout(MX_BRIO, None).unwrap());
        assert!(uvc.logitech());
        assert!(uvc.has(Control::FieldOfView));
        assert!(uvc.has(Control::Vibrance));
        assert!(!uvc.has(Control::Tint));
        assert!(uvc.set(Control::Tint, 50).is_err());
        // Requests go to the video pipe, unit 10, one byte each.
        uvc.transport.sent.borrow_mut().clear();
        uvc.set(Control::FieldOfView, 2).unwrap();
        assert_eq!(
            uvc.range(Control::Vibrance).unwrap(),
            Range {
                minimum: 1,
                maximum: 255,
                step: 1
            }
        );
        let sent = uvc.transport.sent.borrow();
        assert_eq!(sent[0], (10, 0x05, SET_CUR, vec![2]));
        assert!(
            sent[1..]
                .iter()
                .all(|(unit, selector, _, _)| (*unit, *selector) == (10, 0x14))
        );
    }

    #[test]
    fn a_video_pipe_without_known_controls_is_no_logitech_webcam() {
        let fake = Fake {
            lengths: Vec::new(),
            sent: Default::default(),
        };
        let uvc = Uvc::new(fake, layout(MX_BRIO, None).unwrap());
        assert!(!uvc.logitech());
        assert!(!uvc.has(Control::FieldOfView));
    }

    #[test]
    fn controls_follow_the_descriptor_bits() {
        let layout = layout(DESCRIPTOR, None).unwrap();
        let has = |control: Control| has(&layout, control);
        assert!(has(Control::AutoExposureMode));
        assert!(has(Control::ExposureTime));
        assert!(has(Control::Gain));
        assert!(has(Control::PowerLineFrequency));
        assert!(has(Control::WhiteBalanceTemperature));
        assert!(has(Control::WhiteBalanceAuto));
        assert!(!has(Control::FocusAbsolute));
        assert!(!has(Control::FocusAuto));
        assert!(has(Control::Brightness));
        assert!(has(Control::Contrast));
        assert!(has(Control::Saturation));
        assert!(has(Control::Sharpness));
        assert!(!has(Control::ZoomAbsolute));
        assert!(!has(Control::FieldOfView));
        assert!(!has(Control::Tint));
    }

    #[test]
    fn layout_needs_a_video_control_interface() {
        assert_eq!(layout(&DESCRIPTOR[..9], None), None);
        // A truncated descriptor stops parsing instead of reading past it.
        assert!(layout(&DESCRIPTOR[..40], None).is_some());
    }

    #[test]
    fn bitmaps_keep_every_bit() {
        // A four byte bitmap with its top bit set is not capped, which
        // would set every bit below it.
        assert_eq!(bitmap(&[4, 0x01, 0x00, 0x00, 0x80], 0), 0x8000_0001);
        assert_eq!(bitmap(&[3, 0xba, 0x1f, 0x1e, 0x00], 0), 0x1e_1fba);
        // Bytes past the fourth hold selectors this program does not use.
        assert_eq!(bitmap(&[5, 0xff, 0xff, 0xff, 0xff, 0xff], 0), u32::MAX);
        // A bitmap cut short is read as far as it goes.
        assert_eq!(bitmap(&[3, 0x5b], 0), 0x5b);
    }

    #[test]
    fn unique_ids_hold_the_usb_address() {
        assert_eq!(
            usb_address("0x10340000046d0824"),
            Some((0x1034_0000, 0x046d, 0x0824))
        );
        assert_eq!(
            usb_address("0x8020000005ac8514"),
            Some((0x8020_0000, 0x05ac, 0x8514))
        );
        // An MX Brio, whose location has a leading zero.
        assert_eq!(
            usb_address("0x3200000046d0944"),
            Some((0x0320_0000, 0x046d, 0x0944))
        );
        assert_eq!(usb_address("47B4B64B-7067-4B9C-AD2B-AE273A71F4B5"), None);
        assert_eq!(usb_address("0x1034"), None);
    }

    #[test]
    fn values_are_little_endian_unsigned() {
        assert_eq!(unsigned(&[0x10, 0x27]), 10_000);
        assert_eq!(unsigned(&[0xff]), 255);
        assert_eq!(unsigned(&[0x2c, 0x01, 0x00, 0x00]), 300);
        assert_eq!(unsigned(&[0xff, 0xff, 0xff, 0xff]), i32::MAX);
    }

    #[test]
    fn brightness_is_signed() {
        assert_eq!(signed(&[0xc0, 0xff]), -64);
        assert_eq!(signed(&[0x40, 0x00]), 64);
        assert_eq!(signed(&[0x80]), -128);
        assert_eq!(signed(&[0xff, 0xff, 0xff, 0xff]), -1);
        assert_eq!(signed(&[]), 0);
    }
}
