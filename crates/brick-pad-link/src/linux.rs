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
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use zbus::blocking::Connection;
use zbus::blocking::connection::Builder;
use zbus::blocking::fdo::DBusProxy;
use zbus::zvariant::{OwnedFd, OwnedObjectPath, OwnedValue, Value};

use crate::protocol::{self, FromPad, State};
use crate::{Event, Listener, Order};

const BLUEZ: &str = "org.bluez";
const ADAPTER_DEVICE: &str = "org.bluez.Device1";
const CHARACTERISTIC: &str = "org.bluez.GattCharacteristic1";
/// Where the program writes to the pad, and where it hears from it (CL5).
const TO_PAD: &str = "73445e21-f475-47b7-a344-f757c673e848";
const FROM_PAD: &str = "73445e22-f475-47b7-a344-f757c673e848";

/// How often a pad is looked for.
const LOOK_EVERY: Duration = Duration::from_secs(2);
/// How long a pad that did not answer is left alone, such as one with
/// firmware from before the messages.
const PASS_OVER: Duration = Duration::from_secs(30);
/// How long a pad has to say hello.
const HELLO: Duration = Duration::from_secs(3);
/// How often the pad is told the state again, which tells it the program is
/// still there (CL3).
const STATE_EVERY: Duration = Duration::from_secs(2);
/// How long BlueZ may take to answer.
const REPLY: Duration = Duration::from_secs(5);

type Interfaces = HashMap<String, HashMap<String, OwnedValue>>;

/// The two characteristics of a pad's service.
#[derive(Debug, Clone, PartialEq)]
struct Pad {
    to_pad: OwnedObjectPath,
    from_pad: OwnedObjectPath,
}

/// Why the thread stopped talking to a pad.
enum Ended {
    Closed,
    /// The pad is gone, or went quiet.
    Lost,
    /// It never answered.
    Unanswered(String),
}

/// Looks for a pad and talks to it until the program closes the link.
pub(crate) fn run(orders: &mpsc::Receiver<Order>, own: &mpsc::Sender<Order>, listener: &Listener) {
    let mut state = State::default();
    let mut bus: Option<Connection> = None;
    let mut passed: Option<(Pad, Instant)> = None;
    let mut session = 0;
    loop {
        if bus.is_none() {
            bus = Builder::system()
                .and_then(|b| b.method_timeout(REPLY).build())
                .ok();
        }
        let found = match bus.as_ref().map(find) {
            Some(Ok(found)) => found,
            // Connected to again the next time.
            Some(Err(_)) => {
                bus = None;
                None
            }
            None => None,
        };
        if passed
            .as_ref()
            .is_some_and(|(_, at)| at.elapsed() >= PASS_OVER)
        {
            passed = None;
        }
        if let (Some(bus), Some(pad)) = (&bus, found)
            && passed.as_ref().is_none_or(|(p, _)| *p != pad)
        {
            session += 1;
            match talk(bus, &pad, session, &mut state, orders, own, listener) {
                Ended::Closed => return,
                Ended::Lost => brick_log::info("The controller pad is gone"),
                Ended::Unanswered(why) => {
                    brick_log::info(&format!("Could not talk to the controller pad: {why}"));
                    passed = Some((pad, Instant::now()));
                }
            }
        }
        if !wait(orders, &mut state) {
            return;
        }
    }
}

/// Waits before looking for a pad again, keeping the state up to date.
/// Returns false once the program closed the link.
fn wait(orders: &mpsc::Receiver<Order>, state: &mut State) -> bool {
    let until = Instant::now() + LOOK_EVERY;
    loop {
        match orders.recv_timeout(until.saturating_duration_since(Instant::now())) {
            Ok(Order::Show(new)) => *state = new,
            Ok(Order::Lost(_)) => {}
            Ok(Order::Close) | Err(RecvTimeoutError::Disconnected) => return false,
            Err(RecvTimeoutError::Timeout) => return true,
        }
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

/// Closes the socket when dropped, also for the thread reading it.
struct Open(UnixStream);

impl Drop for Open {
    fn drop(&mut self) {
        let _ = self.0.shutdown(Shutdown::Both);
    }
}

/// Talks to `pad` until it is gone or the program closes the link.
fn talk(
    bus: &Connection,
    pad: &Pad,
    session: u64,
    state: &mut State,
    orders: &mpsc::Receiver<Order>,
    own: &mpsc::Sender<Order>,
    listener: &Listener,
) -> Ended {
    let socket = match listen(bus, pad) {
        Ok(socket) => socket,
        Err(e) => return Ended::Unanswered(e),
    };
    let theirs = match socket.try_clone() {
        Ok(theirs) => theirs,
        Err(e) => return Ended::Unanswered(e.to_string()),
    };
    let _open = Open(socket);
    // Read on a thread of its own: writing waits for the pad's answer, and a
    // key, above all the emergency stop, never waits for that.
    let (greeted, hello) = mpsc::channel();
    let (own, listener) = (own.clone(), listener.clone());
    let spawned = thread::Builder::new()
        .name("pad keys".to_owned())
        .spawn(move || {
            hear(theirs, &greeted, &listener);
            let _ = own.send(Order::Lost(session));
        });
    if let Err(e) = spawned {
        return Ended::Unanswered(e.to_string());
    }
    if let Err(e) = write(bus, pad, &protocol::hello()) {
        return Ended::Unanswered(e.to_string());
    }
    let Ok(version) = hello.recv_timeout(HELLO) else {
        return Ended::Unanswered("it did not say hello".to_owned());
    };
    brick_log::info(&format!(
        "Linked to a controller pad, which speaks version {version}"
    ));
    let mut sent: Option<(State, Instant)> = None;
    loop {
        // Only the newest of the states waiting, as writing one can take a
        // while.
        let due = sent.map_or(Duration::ZERO, |(_, at)| {
            STATE_EVERY.saturating_sub(at.elapsed())
        });
        let mut order = orders.recv_timeout(due);
        loop {
            match order {
                Ok(Order::Show(new)) => *state = new,
                Ok(Order::Lost(ended)) if ended == session => return Ended::Lost,
                Ok(Order::Lost(_)) => {}
                Ok(Order::Close) | Err(RecvTimeoutError::Disconnected) => return Ended::Closed,
                Err(RecvTimeoutError::Timeout) => break,
            }
            order = orders.recv_timeout(Duration::ZERO);
        }
        if sent.is_none_or(|(last, at)| last != *state || at.elapsed() >= STATE_EVERY) {
            let at = Instant::now();
            if write(bus, pad, &state.message()).is_err() {
                return Ended::Lost;
            }
            sent = Some((*state, at));
        }
    }
}

/// Passes on what the pad says until it is gone.
fn hear(mut socket: UnixStream, greeted: &mpsc::Sender<u8>, listener: &Listener) {
    let mut message = [0; protocol::MAX];
    loop {
        match socket.read(&mut message) {
            Ok(0) => break,
            Ok(length) => match FromPad::read(&message[..length]) {
                Some(FromPad::Hello(version)) => {
                    let _ = greeted.send(version);
                }
                Some(FromPad::Action(action)) => listener(Event::Action(action)),
                None => {}
            },
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
    listener(Event::Lost);
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::Action;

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

    /// CL4: keys are passed on as they come, and the pad going is said once
    /// after them.
    #[test]
    fn what_the_pad_says_is_passed_on() {
        let (mut pad, socket) = UnixStream::pair().unwrap();
        let events = Arc::new(Mutex::new(Vec::new()));
        let heard = Arc::clone(&events);
        let listener: Listener = Arc::new(move |event| heard.lock().unwrap().push(event));
        let (greeted, hello) = mpsc::channel();
        let reader = thread::spawn(move || hear(socket, &greeted, &listener));
        pad.write_all(&[0x81, 1]).unwrap();
        assert_eq!(hello.recv_timeout(Duration::from_secs(10)), Ok(1));
        pad.write_all(&[0x82, 0x28, 0, 1]).unwrap();
        while events.lock().unwrap().is_empty() {
            thread::sleep(Duration::from_millis(1));
        }
        drop(pad);
        reader.join().unwrap();
        let action = Action {
            number: 0x28,
            pressed: true,
        };
        assert_eq!(
            *events.lock().unwrap(),
            [Event::Action(action), Event::Lost]
        );
    }
}
