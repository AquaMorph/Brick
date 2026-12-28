//! Pads over Bluetooth, through BlueZ on the system's D-Bus, which any
//! program may use without further permissions (CL5).
//!
//! What the pad says comes through a socket BlueZ hands to one program at a
//! time, so two copies of Brick never share a pad, and BlueZ tells the pad as
//! soon as the program closes it, even by crashing.

use std::collections::HashMap;
use std::io::Read;
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::thread;
use std::time::Duration;

use zbus::blocking::Connection;
use zbus::blocking::connection::Builder;
use zbus::blocking::fdo::DBusProxy;
use zbus::zvariant::{OwnedFd, OwnedObjectPath, OwnedValue, Value};

use crate::protocol;
use crate::session::{Found, Hear, Heard, Talk, Way};

const BLUEZ: &str = "org.bluez";
const ADAPTER_DEVICE: &str = "org.bluez.Device1";
const CHARACTERISTIC: &str = "org.bluez.GattCharacteristic1";
/// Where the program writes to the pad, and where it hears from it (CL5).
const TO_PAD: &str = "73445e21-f475-47b7-a344-f757c673e848";
const FROM_PAD: &str = "73445e22-f475-47b7-a344-f757c673e848";

/// How long BlueZ may take to answer.
const REPLY: Duration = Duration::from_secs(5);

type Interfaces = HashMap<String, HashMap<String, OwnedValue>>;

/// The two characteristics of a pad's service.
#[derive(Debug, Clone, PartialEq)]
struct Pad {
    to_pad: OwnedObjectPath,
    from_pad: OwnedObjectPath,
}

/// Pads over Bluetooth.
#[derive(Default)]
pub(crate) struct Bluetooth {
    bus: Option<Connection>,
}

impl Way for Bluetooth {
    fn find(&mut self) -> Vec<Found> {
        if self.bus.is_none() {
            self.bus = Builder::system()
                .and_then(|b| b.method_timeout(REPLY).build())
                .ok();
        }
        let Some(bus) = &self.bus else {
            return Vec::new();
        };
        match find(bus) {
            Ok(pad) => pad
                .map(|pad| Found {
                    id: pad.to_pad.to_string(),
                    pass_over: PASS_OVER,
                    open: {
                        let bus = bus.clone();
                        Box::new(move |hear| open(bus, pad, hear))
                    },
                })
                .into_iter()
                .collect(),
            // Connected to again the next time.
            Err(_) => {
                self.bus = None;
                Vec::new()
            }
        }
    }
}

/// How long a pad that did not answer is left alone, such as one with
/// firmware from before the messages.
const PASS_OVER: Duration = Duration::from_secs(30);

/// A pad being talked to.
struct Open {
    bus: Connection,
    pad: Pad,
    socket: UnixStream,
}

fn open(bus: Connection, pad: Pad, tell: Hear) -> Result<Box<dyn Talk>, String> {
    let socket = listen(&bus, &pad)?;
    let theirs = socket.try_clone().map_err(|e| e.to_string())?;
    let open = Open { bus, pad, socket };
    // Read on a thread of its own: writing waits for the pad's answer, and a
    // key, above all the emergency stop, never waits for that.
    thread::Builder::new()
        .name("pad keys".to_owned())
        .spawn(move || hear(theirs, &tell))
        .map_err(|e| e.to_string())?;
    Ok(Box::new(open))
}

impl Talk for Open {
    fn write(&mut self, message: &[u8]) -> Result<(), String> {
        write(&self.bus, &self.pad, message).map_err(|e| e.to_string())
    }
}

/// Closes the socket, also for the thread reading it.
impl Drop for Open {
    fn drop(&mut self) {
        let _ = self.socket.shutdown(Shutdown::Both);
    }
}

/// The pad connected, if there is one. BlueZ is only asked while it runs, so
/// this never starts it.
fn find(bus: &Connection) -> zbus::Result<Option<Pad>> {
    let running = DBusProxy::new(bus)?.name_has_owner(BLUEZ.try_into()?)?;
    if !running {
        return Ok(None);
    }
    let reply = bus.call_method(
        Some(BLUEZ),
        "/",
        Some("org.freedesktop.DBus.ObjectManager"),
        "GetManagedObjects",
        &(),
    )?;
    let objects: HashMap<OwnedObjectPath, Interfaces> = reply.body().deserialize()?;
    Ok(pad_among(&objects))
}

fn flag(properties: &HashMap<String, OwnedValue>, name: &str) -> bool {
    properties
        .get(name)
        .is_some_and(|v| matches!(**v, Value::Bool(true)))
}

/// The first pad that is paired and connected, and whose services BlueZ has
/// read.
fn pad_among(objects: &HashMap<OwnedObjectPath, Interfaces>) -> Option<Pad> {
    let mut devices: Vec<&str> = objects
        .iter()
        .filter(|(_, interfaces)| {
            interfaces.get(ADAPTER_DEVICE).is_some_and(|device| {
                ["Paired", "Connected", "ServicesResolved"]
                    .iter()
                    .all(|name| flag(device, name))
            })
        })
        .map(|(path, _)| path.as_str())
        .collect();
    devices.sort_unstable();
    devices.into_iter().find_map(|device| {
        let characteristic = |uuid: &str| {
            objects
                .iter()
                .find(|(path, interfaces)| {
                    path.as_str()
                        .strip_prefix(device)
                        .is_some_and(|rest| rest.starts_with('/'))
                        && interfaces
                            .get(CHARACTERISTIC)
                            .and_then(|c| c.get("UUID"))
                            .is_some_and(|v| matches!(&**v, Value::Str(s) if s.as_str() == uuid))
                })
                .map(|(path, _)| path.clone())
        };
        Some(Pad {
            to_pad: characteristic(TO_PAD)?,
            from_pad: characteristic(FROM_PAD)?,
        })
    })
}

fn write(bus: &Connection, pad: &Pad, message: &[u8]) -> zbus::Result<()> {
    let options = HashMap::from([("type", Value::from("request"))]);
    bus.call_method(
        Some(BLUEZ),
        pad.to_pad.as_str(),
        Some(CHARACTERISTIC),
        "WriteValue",
        &(message, options),
    )
    .map(drop)
}

/// The socket the pad's messages come through, one to each read.
fn listen(bus: &Connection, pad: &Pad) -> Result<UnixStream, String> {
    let reply = bus
        .call_method(
            Some(BLUEZ),
            pad.from_pad.as_str(),
            Some(CHARACTERISTIC),
            "AcquireNotify",
            &(HashMap::<&str, Value>::new(),),
        )
        .map_err(|e| e.to_string())?;
    let (socket, _mtu): (OwnedFd, u16) = reply.body().deserialize().map_err(|e| e.to_string())?;
    let socket = UnixStream::from(std::os::fd::OwnedFd::from(socket));
    socket.set_nonblocking(false).map_err(|e| e.to_string())?;
    Ok(socket)
}

/// Passes on what the pad says until it is gone.
fn hear(mut socket: UnixStream, hear: &Hear) {
    let mut message = [0; protocol::MAX];
    loop {
        match socket.read(&mut message) {
            Ok(0) => break,
            Ok(length) => hear(Heard::Message(&message[..length])),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
    hear(Heard::Gone);
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::sync::mpsc;

    use super::*;

    fn device(connected: bool) -> Interfaces {
        let properties = [
            ("Paired", true),
            ("Connected", connected),
            ("ServicesResolved", true),
        ];
        HashMap::from([(
            ADAPTER_DEVICE.to_owned(),
            properties
                .into_iter()
                .map(|(name, on)| (name.to_owned(), OwnedValue::from(on)))
                .collect(),
        )])
    }

    fn characteristic(uuid: &str) -> Interfaces {
        let uuid = OwnedValue::try_from(Value::from(uuid)).unwrap();
        HashMap::from([(
            CHARACTERISTIC.to_owned(),
            HashMap::from([("UUID".to_owned(), uuid)]),
        )])
    }

    fn path(path: &str) -> OwnedObjectPath {
        path.try_into().unwrap()
    }

    /// CL5: a pad is known by its service, not by its name, and only while
    /// it is connected.
    #[test]
    fn a_connected_pad_is_found_by_its_service() {
        let mut objects = HashMap::from([
            (path("/a/dev_1"), device(true)),
            (path("/a/dev_1/s/c1"), characteristic("00002a19")),
            (path("/a/dev_2"), device(false)),
            (path("/a/dev_2/s/c1"), characteristic(TO_PAD)),
            (path("/a/dev_2/s/c2"), characteristic(FROM_PAD)),
            // Not one of dev_1's.
            (path("/a/dev_12"), device(false)),
            (path("/a/dev_12/s/c1"), characteristic(TO_PAD)),
            (path("/a/dev_12/s/c2"), characteristic(FROM_PAD)),
        ]);
        assert_eq!(pad_among(&objects), None);
        objects.insert(path("/a/dev_2"), device(true));
        assert_eq!(
            pad_among(&objects),
            Some(Pad {
                to_pad: path("/a/dev_2/s/c1"),
                from_pad: path("/a/dev_2/s/c2"),
            })
        );
    }

    /// CL4: what the pad says is passed on as it comes, and the pad going is
    /// said once after it.
    #[test]
    fn what_the_pad_says_is_passed_on() {
        let (mut pad, socket) = UnixStream::pair().unwrap();
        let (said, heard) = mpsc::channel();
        let tell: Hear = Box::new(move |what| {
            let message = match what {
                Heard::Message(message) => Some(message.to_vec()),
                Heard::Gone => None,
            };
            said.send(message).unwrap();
        });
        let reader = thread::spawn(move || hear(socket, &tell));
        for message in [vec![0x81, 1], vec![0x82, 0x28, 0, 1]] {
            pad.write_all(&message).unwrap();
            assert_eq!(heard.recv_timeout(REPLY), Ok(Some(message)));
        }
        drop(pad);
        reader.join().unwrap();
        assert_eq!(heard.iter().collect::<Vec<_>>(), [None]);
    }
}
