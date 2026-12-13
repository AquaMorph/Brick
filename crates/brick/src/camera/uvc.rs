//! USB Video Class controls for webcams on macOS (C8, CT1).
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
//! and measuring the picture.

use std::io;

use brick_avfoundation::usb::UsbDevice;

use super::webcam::Range;

/// The interface class and subclass of a video control interface.
const VIDEO_CONTROL: (u8, u8) = (0x0e, 0x01);
const INTERFACE: u8 = 0x04;
const CS_INTERFACE: u8 = 0x24;
const INPUT_TERMINAL: u8 = 0x02;
const PROCESSING_UNIT: u8 = 0x05;
const EXTENSION_UNIT: u8 = 0x06;
const CAMERA_TERMINAL: u16 = 0x0201;
const CONFIGURATION: u16 = 0x02;
/// A class request to an interface.
const CLASS_INTERFACE: u8 = 0x21;
const GET_DESCRIPTOR: u8 = 0x06;
const SET_CUR: u8 = 0x01;
const GET_CUR: u8 = 0x81;
const GET_MIN: u8 = 0x82;
const GET_MAX: u8 = 0x83;
const GET_RES: u8 = 0x84;
const GET_LEN: u8 = 0x85;
const GET_DEF: u8 = 0x87;
/// The GUID of Logitech's video pipe extension unit,
/// `49e40215-f434-47fe-b158-0e885023e51b`, as a descriptor holds it, with
/// its first three fields little endian.
const VIDEO_PIPE: [u8; 16] = [
    0x15, 0x02, 0xe4, 0x49, 0x34, 0xf4, 0xfe, 0x47, 0xb1, 0x58, 0x0e, 0x88, 0x50, 0x23, 0xe5, 0x1b,
];

/// Auto exposure modes, as bits of the auto exposure mode control.
pub const EXPOSURE_MANUAL: i32 = 0x01;
pub const EXPOSURE_AUTO: i32 = 0x02;
pub const EXPOSURE_APERTURE_PRIORITY: i32 = 0x08;

/// The part of the webcam a control belongs to: a terminal or a unit, which
/// the USB Video Class calls entities.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Entity {
    CameraTerminal,
    ProcessingUnit,
    /// Logitech's video pipe extension unit.
    VideoPipe,
}

/// A control this program uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
    /// One of [`super::webcam::FIELDS_OF_VIEW`].
    FieldOfView,
    /// Off (0) or on (1).
    ShowMode,
    /// 0 to 100, green to magenta.
    Tint,
    /// 0 to 255.
    Vibrance,
}

impl Control {
    /// The controls of Logitech's video pipe.
    const VIDEO_PIPE: [Control; 4] = [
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
            Control::FieldOfView => (Vp, 0x05, 1, 4),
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

    /// Whether the control's value is a signed number.
    fn signed(self) -> bool {
        self == Control::Brightness
    }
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
}

/// A USB Video Class webcam's controls.
pub struct Uvc {
    usb: UsbDevice,
    layout: Layout,
}

impl Uvc {
    /// The controls of the webcam with an AVFoundation unique ID, if it is a
    /// USB Video Class webcam.
    pub fn open(unique_id: &str) -> Option<Uvc> {
        let (location, vendor, product) = usb_address(unique_id)?;
        let usb = UsbDevice::find(location, vendor, product).ok()?;
        let header = usb
            .control_in(0x00, GET_DESCRIPTOR, CONFIGURATION << 8, 0, 9)
            .ok()?;
        let total = u16::from_le_bytes([*header.get(2)?, *header.get(3)?]);
        let descriptor = usb
            .control_in(0x00, GET_DESCRIPTOR, CONFIGURATION << 8, 0, total)
            .ok()?;
        let layout = layout(&descriptor)?;
        let mut uvc = Uvc { usb, layout };
        uvc.check_video_pipe();
        Some(uvc)
    }

    /// Whether the webcam says it has the control.
    pub fn has(&self, control: Control) -> bool {
        self.address(control).is_some()
    }

    /// Whether the webcam has Logitech's video pipe, as Logitech's webcams
    /// with its own settings do.
    pub fn logitech(&self) -> bool {
        self.layout.video_pipe.is_some()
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
            let Some(index) = self.address(control) else {
                continue;
            };
            let size = self
                .usb
                .control_in(CLASS_INTERFACE, GET_LEN, u16::from(selector) << 8, index, 2)
                .ok()
                .filter(|data| data.len() == 2)
                .map(|data| u16::from_le_bytes([data[0], data[1]]));
            if size != Some(length) {
                bits &= !(1 << bit);
            }
        }
        self.layout.video_pipe = Some((id, bits));
    }

    pub fn get(&self, control: Control) -> io::Result<i32> {
        self.read(control, GET_CUR)
    }

    pub fn set(&self, control: Control, value: i32) -> io::Result<()> {
        let (_, selector, length, _) = control.spec();
        let index = self.address(control).ok_or_else(unsupported)?;
        let bytes = value.to_le_bytes();
        self.usb.control_out(
            CLASS_INTERFACE,
            SET_CUR,
            u16::from(selector) << 8,
            index,
            &bytes[..usize::from(length)],
        )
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
    pub fn exposure_modes(&self) -> i32 {
        self.read(Control::AutoExposureMode, GET_RES).unwrap_or(0)
    }

    fn read(&self, control: Control, request: u8) -> io::Result<i32> {
        let (_, selector, length, _) = control.spec();
        let index = self.address(control).ok_or_else(unsupported)?;
        let data = self.usb.control_in(
            CLASS_INTERFACE,
            request,
            u16::from(selector) << 8,
            index,
            length,
        )?;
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

    /// The `wIndex` of requests for a control: the unit ID and interface.
    fn address(&self, control: Control) -> Option<u16> {
        let (unit, _, _, bit) = control.spec();
        let (id, controls) = match unit {
            Entity::CameraTerminal => self.layout.terminal,
            Entity::ProcessingUnit => self.layout.processing,
            Entity::VideoPipe => self.layout.video_pipe,
        }?;
        (controls & (1 << bit) != 0).then(|| u16::from(id) << 8 | u16::from(self.layout.interface))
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

/// Finds the video control interface and its camera terminal, processing
/// unit, and Logitech video pipe in a configuration descriptor.
fn layout(descriptor: &[u8]) -> Option<Layout> {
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
                in_video_control = (d[5], d[6]) == VIDEO_CONTROL && found.is_none();
                if in_video_control {
                    found = Some(Layout {
                        interface: d[2],
                        terminal: None,
                        processing: None,
                        video_pipe: None,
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
                    EXTENSION_UNIT if d.len() >= 24 && d[4..20] == VIDEO_PIPE => {
                        let size_at = 22 + usize::from(d[21]);
                        let fits = d
                            .get(size_at)
                            .is_some_and(|size| size_at + usize::from(*size) + 2 <= d.len());
                        if fits {
                            layout.video_pipe = Some((d[3], bitmap(d, size_at)));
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
fn bitmap(d: &[u8], size_at: usize) -> u32 {
    let size = usize::from(d[size_at]).min(4);
    let start = size_at + 1;
    let end = (start + size).min(d.len());
    let bits = &d[start.min(end)..end];
    let mut bytes = [0u8; 4];
    bytes[..bits.len()].copy_from_slice(bits);
    u32::from_le_bytes(bytes)
}

#[cfg(test)]
mod tests {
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
        };
        found.is_some_and(|(_, bits)| bits & (1 << bit) != 0)
    }

    #[test]
    fn layout_finds_the_terminal_and_processing_unit() {
        let layout = layout(DESCRIPTOR).unwrap();
        assert_eq!(layout.interface, 0);
        assert_eq!(layout.terminal, Some((1, 0x0e)));
        assert_eq!(layout.processing, Some((2, 0x175b)));
        assert_eq!(layout.video_pipe, None);
    }

    #[test]
    fn layout_finds_logitechs_video_pipe_by_its_guid() {
        let brio = layout(MX_BRIO).unwrap();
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
        assert_eq!(layout(&MX_BRIO[..90]).unwrap().video_pipe, None);
        let mut inputs = MX_BRIO.to_vec();
        inputs[75 + 21] = 0x10;
        assert_eq!(layout(&inputs).unwrap().video_pipe, None);
        // A bitmap that says it is four bytes would take the unit's name
        // for its last.
        let mut long = MX_BRIO.to_vec();
        long[75 + 23] = 4;
        assert_eq!(layout(&long).unwrap().video_pipe, None);
    }

    #[test]
    fn controls_follow_the_descriptor_bits() {
        let layout = layout(DESCRIPTOR).unwrap();
        let has = |control: Control| has(&layout, control);
        assert!(has(Control::AutoExposureMode));
        assert!(has(Control::ExposureTime));
        assert!(has(Control::Gain));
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
        assert_eq!(layout(&DESCRIPTOR[..9]), None);
        // A truncated descriptor stops parsing instead of reading past it.
        assert!(layout(&DESCRIPTOR[..40]).is_some());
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
