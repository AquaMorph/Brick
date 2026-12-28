//! Every Brick MOCO controller plugged in, found by looking through the
//! USB serial ports and known by its name (MC9).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::session::Stopper;
use crate::{Controller, Link, SerialPort};

/// How often the ports are listed again, so a controller plugged in while
/// the program runs is found.
const LIST_EVERY: Duration = Duration::from_secs(2);

/// Stops every controller at once from any thread, without waiting for the
/// program to draw, as when an emergency stop comes from a pad while the
/// window is hidden (MC16, CL4). [`crate::Rig::emergency_stop`] still has to follow, to
/// give up what was moving the rig and hold controllers plugged in later.
#[derive(Clone, Default)]
pub struct RigStopper(Arc<Mutex<Vec<Stopper>>>);

impl RigStopper {
    /// Halts every controller. Returns whether there was one.
    pub fn stop(&self) -> bool {
        let stoppers = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        // Every one of them, whatever the ones before answered.
        stoppers.iter().filter(|s| s.stop()).count() > 0
    }

    fn know(&self, controller: &Controller) {
        let mut stoppers = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        stoppers.retain(|s| !s.gone());
        stoppers.push(controller.stopper());
    }
}

/// The controllers on the computer's USB serial ports (MC9).
#[derive(Default)]
pub struct Controllers {
    /// A controller for each port looked through, by its path.
    found: BTreeMap<String, Controller>,
    /// Ports where no controller answered, left alone until they are
    /// unplugged or the user looks again.
    passed: BTreeSet<String>,
    /// When the ports were last listed.
    listed: Option<Instant>,
    /// Stops each of them from other threads.
    stopper: RigStopper,
    /// Whether the virtual rig is among the ports (MC13).
    #[cfg(debug_assertions)]
    virtual_rig: bool,
}

impl Controllers {
    /// Lets go of every controller, which stops those moving, and waits
    /// `time` at most for that to be sent (MC9).
    pub fn close(&mut self, time: Duration) {
        let by = Instant::now() + time;
        // Each is told before any is waited for.
        let ending: Vec<_> = std::mem::take(&mut self.found)
            .into_values()
            .map(Controller::close)
            .collect();
        for ended in ending {
            let _ = ended.recv_timeout(by.saturating_duration_since(Instant::now()));
        }
    }

    /// Lists the USB serial ports every few seconds, when `looking`, and
    /// asks each new one `skip` does not pass over whether a controller is on it, letting
    /// go of the ports unplugged and of those where none answered. When
    /// not looking, every controller is let go.
    pub fn scan(&mut self, looking: bool, skip: impl Fn(&SerialPort) -> bool) {
        if !looking {
            self.found.clear();
            self.passed.clear();
            self.listed = None;
            return;
        }
        // Ports where none answered are passed over.
        let absent: Vec<String> = self
            .found
            .iter()
            .filter(|(_, c)| c.snapshot().link == Link::Absent)
            .map(|(port, _)| port.clone())
            .collect();
        for port in absent {
            self.found.remove(&port);
            self.passed.insert(port);
        }
        if self.listed.is_some_and(|at| at.elapsed() < LIST_EVERY) {
            return;
        }
        self.listed = Some(Instant::now());
        #[cfg_attr(not(debug_assertions), expect(unused_mut))]
        let mut ports: BTreeSet<String> = crate::serial_ports_with_usb()
            .into_iter()
            .filter(|(usb, port)| *usb && !skip(port))
            .map(|(_, port)| port.path)
            .collect();
        #[cfg(debug_assertions)]
        if self.virtual_rig {
            ports.insert(crate::simulator::VIRTUAL.to_owned());
            if !self.found.contains_key(crate::simulator::VIRTUAL) {
                self.take_in(crate::simulator::VIRTUAL, crate::simulator::virtual_rig());
            }
        }
        self.found.retain(|port, _| ports.contains(port));
        self.passed.retain(|port| ports.contains(port));
        for port in ports {
            if !self.found.contains_key(&port) && !self.passed.contains(&port) {
                self.take_in(&port, Controller::probe(&port));
            }
        }
    }

    /// Looks through every port again, also those where no controller
    /// answered before.
    pub fn look_again(&mut self) {
        self.passed.clear();
        self.listed = None;
    }

    /// Whether the virtual rig was added (MC13).
    #[cfg(debug_assertions)]
    pub fn has_virtual_rig(&self) -> bool {
        self.virtual_rig
    }

    /// Adds the virtual rig, found by the next [`Controllers::scan`] as if
    /// it was plugged in, or takes it away as if it was unplugged (MC13).
    #[cfg(debug_assertions)]
    pub fn set_virtual_rig(&mut self, added: bool) {
        self.virtual_rig = added;
        self.listed = None;
        if !added {
            self.found.remove(crate::simulator::VIRTUAL);
        }
    }

    /// Takes `controller` in, as a test's simulated one.
    pub fn adopt(&mut self, controller: Controller) {
        let port = controller.port().to_owned();
        self.take_in(&port, controller);
    }

    fn take_in(&mut self, port: &str, controller: Controller) {
        self.stopper.know(&controller);
        self.found.insert(port.to_owned(), controller);
    }

    /// Stops every controller, those found later too, from any thread.
    pub fn stopper(&self) -> RigStopper {
        self.stopper.clone()
    }

    /// Every controller on a port looked through, but those where none
    /// answered, by port.
    pub fn all(&self) -> impl Iterator<Item = &Controller> {
        self.found
            .values()
            .filter(|c| c.snapshot().link != Link::Absent)
    }

    pub fn all_mut(&mut self) -> impl Iterator<Item = &mut Controller> {
        self.found
            .values_mut()
            .filter(|c| c.snapshot().link != Link::Absent)
    }

    pub fn on_port(&self, port: &str) -> Option<&Controller> {
        self.found.get(port)
    }

    pub fn on_port_mut(&mut self, port: &str) -> Option<&mut Controller> {
        self.found.get_mut(port)
    }

    /// The port of the one connected controller named `name`, or `None`
    /// when none is, or more than one is, as they cannot be told apart.
    pub fn port_of(&self, name: &str) -> Option<String> {
        let mut named = self
            .found
            .iter()
            .filter(|(_, c)| c.name().as_deref() == Some(name));
        let (port, _) = named.next()?;
        named.next().is_none().then(|| port.clone())
    }

    /// How many connected controllers are named `name`.
    pub fn count_named(&self, name: &str) -> usize {
        self.found
            .values()
            .filter(|c| c.name().as_deref() == Some(name))
            .count()
    }

    /// The one connected controller named `name`.
    pub fn named(&self, name: &str) -> Option<&Controller> {
        self.found.get(&self.port_of(name)?)
    }

    pub fn named_mut(&mut self, name: &str) -> Option<&mut Controller> {
        let port = self.port_of(name)?;
        self.found.get_mut(&port)
    }

    /// Errors from every controller not taken yet.
    pub fn errors(&self) -> Vec<String> {
        self.found.values().flat_map(Controller::errors).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The virtual rig is found while it is added, set up and named, and
    /// comes back when controllers are looked for again (MC13).
    #[cfg(debug_assertions)]
    #[test]
    fn the_virtual_rig_is_found_while_it_is_added() {
        use crate::simulator::{self, VIRTUAL};
        if !simulator::built() {
            return;
        }
        let find = |controllers: &mut Controllers| {
            let started = Instant::now();
            while controllers.named(VIRTUAL).is_none() {
                assert!(started.elapsed() < Duration::from_secs(10), "not found");
                controllers.scan(true, |_| true);
                std::thread::sleep(Duration::from_millis(20));
            }
        };
        let mut controllers = Controllers::default();
        controllers.scan(true, |_| true);
        assert!(controllers.on_port(VIRTUAL).is_none());

        controllers.set_virtual_rig(true);
        find(&mut controllers);
        let axes = controllers.named(VIRTUAL).unwrap().snapshot().axes;
        let named: Vec<_> = axes.values().filter_map(|a| a.name.as_deref()).collect();
        assert_eq!(named, ["slide", "pan", "tilt"]);
        assert!(axes.values().all(|a| a.ready));

        controllers.scan(false, |_| true);
        assert!(controllers.on_port(VIRTUAL).is_none());
        find(&mut controllers);

        controllers.set_virtual_rig(false);
        controllers.scan(true, |_| true);
        assert!(controllers.on_port(VIRTUAL).is_none());
    }

    /// Every USB serial port is looked through, and the controller on the
    /// port `BRICK_MOCO_PORT` names is found there, but not on a port
    /// passed over.
    #[test]
    #[ignore = "needs a controller on BRICK_MOCO_PORT"]
    fn a_real_controller_is_found_among_the_ports() {
        let port = std::env::var("BRICK_MOCO_PORT").expect("BRICK_MOCO_PORT");
        let mut controllers = Controllers::default();
        let started = Instant::now();
        while !controllers
            .on_port(&port)
            .is_some_and(Controller::connected)
        {
            assert!(started.elapsed() < Duration::from_secs(10), "not found");
            controllers.scan(true, |_| false);
            std::thread::sleep(Duration::from_millis(50));
        }
        let mut skipping = Controllers::default();
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(1) {
            skipping.scan(true, |p| p.path == port);
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(skipping.on_port(&port).is_none());
        // Not looking lets every port go.
        controllers.scan(false, |_| false);
        assert!(controllers.all().next().is_none());
        // The port is free again soon after, for the tests that follow.
        let started = Instant::now();
        while serialport::new(&port, 115_200).open().is_err() {
            assert!(started.elapsed() < Duration::from_secs(10), "still held");
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}
