//! The DMX devices fixtures are reached through (LT18): Art-Net nodes, sACN
//! receivers, and USB interfaces, saved with the project.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::{Error, Fixture, Project, clean_name};

/// How a DMX device is reached (LT18).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "protocol", rename_all = "snake_case")]
pub enum DmxConnection {
    ArtNet {
        /// A node's address, or empty to broadcast.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        address: String,
    },
    Sacn {
        /// A receiver's address, or empty for multicast.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        address: String,
    },
    /// An ENTTEC DMX USB Pro, or an interface that speaks its protocol.
    UsbPro {
        /// The serial port it was picked on, or empty until one is.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        port: String,
        /// Its USB serial number, where it has one, which finds it on
        /// whichever port it is plugged into.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        serial: String,
    },
}

impl Default for DmxConnection {
    fn default() -> Self {
        Self::ArtNet {
            address: String::new(),
        }
    }
}

impl DmxConnection {
    /// Whether the device sends one universe only, as a USB interface does,
    /// so its fixtures have none to pick (LT18).
    pub fn one_universe(&self) -> bool {
        matches!(self, Self::UsbPro { .. })
    }

    /// The universe `fixture` is in on this device.
    pub fn universe(&self, fixture: &Fixture) -> u16 {
        if self.one_universe() {
            1
        } else {
            fixture.universe
        }
    }

    /// Whether both reach the same place, where each would undo what the
    /// other sent, as one sent to the whole network does with any other of
    /// its protocol (LT18).
    pub fn same_place(&self, other: &Self) -> bool {
        let same = |a: &str, b: &str| {
            let (a, b) = (a.trim(), b.trim());
            let everywhere = |address: &str| address.is_empty() || address == "255.255.255.255";
            everywhere(a) || everywhere(b) || a.eq_ignore_ascii_case(b)
        };
        match (self, other) {
            (Self::ArtNet { address: a }, Self::ArtNet { address: b })
            | (Self::Sacn { address: a }, Self::Sacn { address: b }) => same(a, b),
            (
                Self::UsbPro { port, serial },
                Self::UsbPro {
                    port: other_port,
                    serial: other_serial,
                },
            ) => {
                if serial.is_empty() && other_serial.is_empty() {
                    !port.is_empty() && port == other_port
                } else {
                    serial == other_serial
                }
            }
            _ => false,
        }
    }

    /// Whether this is the USB interface on the port at `path`, whose USB
    /// serial number is `serial`.
    pub fn is_on(&self, path: &str, serial: Option<&str>) -> bool {
        match self {
            Self::UsbPro { serial: own, .. } if !own.is_empty() => serial == Some(own),
            Self::UsbPro { port, .. } => !port.is_empty() && port == path,
            _ => false,
        }
    }
}

/// A DMX device (LT18).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DmxDevice {
    /// Never reused within the project, so a fixture is never taken to
    /// another device than it was given. 0 until it is added.
    pub id: u32,
    pub name: String,
    #[serde(flatten)]
    pub connection: DmxConnection,
}

/// Devices as a file edited by hand may leave them: each id once, and
/// none with 0, which is a device not added yet.
pub(super) fn tidy_devices(mut devices: Vec<DmxDevice>) -> Vec<DmxDevice> {
    let mut seen = BTreeSet::new();
    devices.retain(|device| device.id != 0 && seen.insert(device.id));
    devices
}

impl Project {
    /// The DMX devices, in the order they were added (LT18).
    pub fn dmx_devices(&self) -> &[DmxDevice] {
        &self.dmx_devices
    }

    /// Replaces the DMX devices with `devices`, giving those with id 0 the
    /// next ids (LT18). A fixture on one that is gone stays without a device
    /// until it is given another.
    pub fn set_dmx_devices(&mut self, mut devices: Vec<DmxDevice>) -> super::Result<()> {
        let mut next = self.next_dmx_device;
        for device in &mut devices {
            device.name = clean_name(&device.name)?;
            if device.id == 0 {
                device.id = next;
                next = next
                    .checked_add(1)
                    .ok_or_else(|| Error::Invalid(t!("project-no-device-ids")))?;
            }
        }
        if devices == self.dmx_devices {
            return Ok(());
        }
        let previous = std::mem::replace(&mut self.dmx_devices, devices);
        let previous_next = std::mem::replace(&mut self.next_dmx_device, next);
        if let Err(e) = self.save_project_conf() {
            self.dmx_devices = previous;
            self.next_dmx_device = previous_next;
            return Err(e);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FrameRate;

    fn usb(port: &str, serial: &str) -> DmxConnection {
        DmxConnection::UsbPro {
            port: port.into(),
            serial: serial.into(),
        }
    }

    fn device(name: &str, connection: DmxConnection) -> DmxDevice {
        DmxDevice {
            id: 0,
            name: name.into(),
            connection,
        }
    }

    #[test]
    fn devices_are_kept_with_the_project_and_their_ids_never_reused() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Film");
        let mut project = Project::create(&root, "Film", FrameRate::default()).unwrap();
        let sacn = DmxConnection::Sacn {
            address: "10.0.0.9".into(),
        };
        project
            .set_dmx_devices(vec![
                device(" Grid ", sacn),
                device("Left", usb("/dev/ttyUSB0", "EN1")),
                device("Right", DmxConnection::default()),
            ])
            .unwrap();
        let devices = project.dmx_devices().to_vec();
        assert_eq!(devices.iter().map(|d| d.id).collect::<Vec<_>>(), [1, 2, 3]);
        assert_eq!(devices[0].name, "Grid");
        drop(project);

        let mut project = Project::open(&root).unwrap();
        assert_eq!(project.dmx_devices(), devices);
        // A nameless device changes nothing.
        let unnamed = vec![device(" ", DmxConnection::default())];
        assert!(project.set_dmx_devices(unnamed).is_err());
        assert_eq!(project.dmx_devices(), devices);
        // The last one removed does not leave its id to the next.
        project.set_dmx_devices(devices[..2].to_vec()).unwrap();
        drop(project);
        let mut project = Project::open(&root).unwrap();
        let mut kept = project.dmx_devices().to_vec();
        kept.push(device("New", DmxConnection::default()));
        project.set_dmx_devices(kept).unwrap();
        assert_eq!(project.dmx_devices()[2].id, 4);
    }

    #[test]
    fn devices_in_a_file_edited_by_hand_have_an_id_of_their_own() {
        let with_id = |id| DmxDevice {
            id,
            ..device("Grid", DmxConnection::default())
        };
        let tidied = tidy_devices(vec![with_id(0), with_id(2), with_id(2), with_id(1)]);
        assert_eq!(tidied, [with_id(2), with_id(1)]);
    }

    #[test]
    fn devices_sent_to_the_same_place_are_told() {
        let art_net = |address: &str| DmxConnection::ArtNet {
            address: address.into(),
        };
        let everywhere = art_net("");
        assert!(everywhere.same_place(&art_net(" ")));
        assert!(art_net("Node.local").same_place(&art_net("node.local ")));
        assert!(everywhere.same_place(&art_net("10.0.0.9")));
        assert!(art_net("255.255.255.255").same_place(&art_net("10.0.0.9")));
        assert!(!art_net("10.0.0.8").same_place(&art_net("10.0.0.9")));
        let multicast = DmxConnection::Sacn {
            address: String::new(),
        };
        assert!(!everywhere.same_place(&multicast));
        // An interface is its serial number, wherever it was picked.
        assert!(usb("COM3", "EN1").same_place(&usb("COM4", "EN1")));
        assert!(!usb("COM3", "EN1").same_place(&usb("COM3", "EN2")));
        assert!(usb("COM3", "").same_place(&usb("COM3", "")));
        assert!(!usb("", "").same_place(&usb("", "")), "neither is picked");
    }

    #[test]
    fn a_usb_interface_is_known_by_its_serial_number_before_its_port() {
        let known = usb("/dev/ttyUSB0", "EN1");
        assert!(known.is_on("/dev/ttyUSB1", Some("EN1")));
        assert!(!known.is_on("/dev/ttyUSB0", Some("EN2")));
        assert!(!known.is_on("/dev/ttyUSB0", None));
        let unmarked = usb("/dev/ttyUSB0", "");
        assert!(unmarked.is_on("/dev/ttyUSB0", Some("EN2")));
        assert!(!unmarked.is_on("/dev/ttyUSB1", None));
        assert!(!usb("", "").is_on("", None));
        assert!(!DmxConnection::default().is_on("", None));
    }
}
