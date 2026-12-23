//! Brick MOCO controllers, the firmware in `firmware/brick-moco` that drives
//! a do-it-yourself motion control rig's stepper motors (MF1), driven from
//! the MOCO tab (MC9). A controller is talked to over its serial port from a
//! thread of its own, as MF18 says a host does.

#[macro_use]
extern crate brick_i18n;

pub mod protocol;
mod scan;
mod session;
pub mod settings;
#[cfg(any(test, feature = "simulator", debug_assertions))]
pub mod simulator;

pub use scan::Controllers;
pub use session::{Controller, Link, MoveState, SetupState, Snapshot, Transport};

/// A serial port a controller may be on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SerialPort {
    pub path: String,
    /// The path, with the maker and product of a USB port.
    pub label: String,
    /// A USB port's serial number, if it says.
    pub serial: Option<String>,
}

/// The serial ports found, USB ones first, as a controller is on one (MC9).
pub fn serial_ports() -> Vec<SerialPort> {
    serial_ports_with_usb()
        .into_iter()
        .map(|(_, port)| port)
        .collect()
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
            let (usb, label, serial) = match &port.port_type {
                serialport::SerialPortType::UsbPort(usb) => {
                    let product = [usb.manufacturer.as_deref(), usb.product.as_deref()]
                        .into_iter()
                        .flatten()
                        .collect::<Vec<_>>()
                        .join(" ");
                    let label = if product.is_empty() {
                        port.port_name.clone()
                    } else {
                        format!("{}  ({product})", port.port_name)
                    };
                    (true, label, usb.serial_number.clone())
                }
                _ => (false, port.port_name.clone(), None),
            };
            (
                usb,
                SerialPort {
                    path: port.port_name,
                    label,
                    serial,
                },
            )
        })
        .collect();
    ports.sort_by(|(a_usb, a), (b_usb, b)| b_usb.cmp(a_usb).then_with(|| a.path.cmp(&b.path)));
    ports
}
