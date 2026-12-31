//! Brick MOCO controllers, the firmware in `firmware/brick-moco` that drives
//! a do-it-yourself motion control rig's stepper motors (MF1), driven from
//! the MOCO tab (MC9). A controller is talked to over its serial port from a
//! thread of its own, as MF18 says a host does. [`Rig`] moves their motors
//! and the lens's focus to where a shot keys them (MC5).

#[macro_use]
extern crate brick_i18n;

mod plan;
pub mod protocol;
mod rig;
mod scan;
mod session;
pub mod settings;
#[cfg(any(test, feature = "simulator", debug_assertions))]
pub mod simulator;

pub use plan::{Past, Plan};
pub use rig::{Rig, Status as RigStatus, choice_focus, focus_choice, focus_choices, focus_step};
pub use scan::{Controllers, RigStopper};
pub use session::{Controller, Link, MoveState, SetupState, Snapshot, Transport};

/// A serial port a controller may be on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SerialPort {
    pub path: String,
    /// A USB port's serial number, if it says.
    pub serial: Option<String>,
}

/// The serial ports found, each with whether it is a USB one.
pub(crate) fn serial_ports_with_usb() -> Vec<(bool, SerialPort)> {
    // Without libudev, ports are read from sysfs, which a sandbox may hide.
    if cfg!(target_os = "linux") && !std::path::Path::new("/sys/class/tty").is_dir() {
        return Vec::new();
    }
    let mut ports: Vec<(bool, SerialPort)> = serialport::available_ports()
        .unwrap_or_default()
        .into_iter()
        // macOS lists each port twice; the `tty` one waits for a modem's
        // carrier, so only the `cu` one is offered.
        .filter(|port| !(cfg!(target_os = "macos") && port.port_name.starts_with("/dev/tty.")))
        .map(|port| {
            let (usb, serial) = match port.port_type {
                serialport::SerialPortType::UsbPort(usb) => (true, usb.serial_number),
                _ => (false, None),
            };
            (
                usb,
                SerialPort {
                    path: port.port_name,
                    serial,
                },
            )
        })
        .collect();
    ports.sort_by(|(a_usb, a), (b_usb, b)| b_usb.cmp(a_usb).then_with(|| a.path.cmp(&b.path)));
    ports
}
