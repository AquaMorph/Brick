//! The lights on the set, set to how the Lighting tab keys them (LT1-LT12):
//! DMX fixtures through the project's DMX devices (LT18) and lights in Home
//! Assistant, each from a thread of its own.

#[macro_use]
extern crate brick_i18n;

pub mod dmx;
pub mod home_assistant;

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};

use brick_project::{
    DmxConnection, DmxDevice, Fixture, Light, Look, Output, Project, ShotLighting,
};

use dmx::{DmxSender, Universe};
use home_assistant::{HomeAssistantSender, HomeAssistantSettings, Server};

/// What Settings holds for the lights (F31): the Home Assistant server.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LightingSettings {
    /// Left out of the settings file while no server is set up.
    #[serde(default, skip_serializing_if = "is_default")]
    pub home_assistant: HomeAssistantSettings,
}

/// Locks `mutex`, also one a thread panicked while it held.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

/// How each of the project's lights looks on `frame`, one based, of a shot
/// with `lighting`: as its keys have it, or else its look without keys, or
/// `None` to leave it as it is (LT6).
pub fn looks(project: &Project, lighting: &ShotLighting, frame: u32) -> Vec<(u32, Option<Look>)> {
    project
        .lights()
        .iter()
        .map(|light| (light.id, lighting.look(light.id, frame).or(light.rest)))
        .collect()
}

/// The universes a device was sent, by number from 1.
type Universes = BTreeMap<u16, Box<Universe>>;

/// A DMX device being sent to (LT18).
struct Device {
    name: String,
    connection: DmxConnection,
    sender: Option<DmxSender>,
    /// The universes last sent.
    universes: Universes,
}

/// Sets the lights on the set (LT3, LT4), sending each only what changed.
#[derive(Default)]
pub struct Lights {
    /// The settings the outputs were started with.
    settings: Option<LightingSettings>,
    devices: BTreeMap<u32, Device>,
    /// The threads of USB interfaces no longer sent to, until they end.
    ending: Vec<dmx::Ending>,
    home_assistant: Option<HomeAssistantSender>,
    /// Why the Home Assistant server could not be used, while it cannot.
    server_error: Option<String>,
    /// The request last sent to each Home Assistant light, by entity ID.
    sent: BTreeMap<String, home_assistant::Call>,
    /// Errors not taken yet.
    errors: Vec<String>,
    /// Whether the user was told the lights of a kind cannot be set, so it
    /// is said once until it can.
    told_no_device: bool,
    told_no_server: bool,
}

impl Lights {
    /// Starts the Home Assistant server `settings` has, again whenever it
    /// changes, so
    /// every light is sent its look again (F31).
    pub fn configure(&mut self, settings: &LightingSettings) {
        if self.settings.as_ref() == Some(settings) {
            return;
        }
        let server_changed = self
            .settings
            .as_ref()
            .is_none_or(|s| s.home_assistant != settings.home_assistant);
        if server_changed {
            self.home_assistant = None;
            self.server_error = None;
            self.sent.clear();
            self.told_no_server = false;
            if settings.home_assistant.is_set() {
                match Server::new(&settings.home_assistant) {
                    Ok(server) => self.home_assistant = HomeAssistantSender::start(server),
                    Err(e) => self.server_error = Some(e),
                }
            }
        }
        self.settings = Some(settings.clone());
    }

    /// Sends to `devices`, starting each again when how it is reached
    /// changes, so its fixtures are sent their looks again (LT18).
    pub fn set_devices(&mut self, devices: &[DmxDevice]) {
        self.ending.retain(|thread| !thread.is_finished());
        let gone: Vec<u32> = self
            .devices
            .iter()
            .filter(|(id, device)| {
                !devices
                    .iter()
                    .any(|d| d.id == **id && d.connection == device.connection)
            })
            .map(|(id, _)| *id)
            .collect();
        for id in gone {
            let Some(device) = self.devices.remove(&id) else {
                continue;
            };
            let Some(thread) = device.sender.and_then(DmxSender::retire) else {
                continue;
            };
            // Another may be about to open its port.
            if matches!(device.connection, DmxConnection::UsbPro { .. }) {
                self.ending.push(thread);
            }
        }
        for device in devices {
            let sending = self.devices.entry(device.id).or_insert_with(|| Device {
                name: String::new(),
                connection: device.connection.clone(),
                sender: DmxSender::start(&device.connection, &self.ending),
                universes: Universes::new(),
            });
            if sending.name != device.name {
                sending.name.clone_from(&device.name);
            }
        }
    }

    /// Sets each light to its look, leaving those with none as they are
    /// (LT6). Only what changed since is sent.
    pub fn show(&mut self, lights: &[Light], looks: &[(u32, Option<Look>)]) {
        let look = |id: u32| {
            looks
                .iter()
                .find(|(l, _)| *l == id)
                .and_then(|(_, look)| *look)
        };
        self.show_dmx(lights, &look);
        for light in lights {
            let Output::HomeAssistant(entity) = &light.output else {
                continue;
            };
            let Some(look) = look(light.id) else {
                continue;
            };
            let Some(sender) = &self.home_assistant else {
                if !self.told_no_server {
                    self.told_no_server = true;
                    self.errors.push(match &self.server_error {
                        Some(e) => t!("error-ha-settings", error = e.as_str()),
                        None => t!("error-ha-not-set-up", light = light.name.as_str()),
                    });
                }
                continue;
            };
            let call = home_assistant::call(entity, &look);
            if self.sent.get(&entity.entity) != Some(&call) {
                sender.send(&entity.entity, call.clone());
                self.sent.insert(entity.entity.clone(), call);
            }
        }
    }

    /// Sends the DMX fixtures' looks to the devices they are on (LT3, LT18).
    fn show_dmx(&mut self, lights: &[Light], look: &impl Fn(u32) -> Option<Look>) {
        let mut fixtures: BTreeMap<u32, Vec<(&Fixture, Option<Look>)>> = BTreeMap::new();
        let mut without: Option<&Light> = None;
        for light in lights {
            let Output::Dmx(fixture) = &light.output else {
                continue;
            };
            let look = look(light.id);
            match fixture.device.filter(|id| self.devices.contains_key(id)) {
                Some(id) => fixtures.entry(id).or_default().push((fixture, look)),
                None if look.is_some() => without = without.or(Some(light)),
                None => {}
            }
        }
        match without {
            Some(light) if !self.told_no_device => {
                self.told_no_device = true;
                self.errors
                    .push(t!("error-dmx-no-device", light = light.name.as_str()));
            }
            Some(_) => {}
            None => self.told_no_device = false,
        }
        // Those with no fixtures too, as their last may just have left.
        for (id, device) in &mut self.devices {
            device.show(fixtures.get(id).map_or(&[], Vec::as_slice));
        }
    }

    /// Whether every light has been sent the look last asked for, or failed
    /// to be, so a capture can be taken (LT11).
    pub fn settled(&self) -> bool {
        self.devices
            .values()
            .filter_map(|device| device.sender.as_ref())
            .all(DmxSender::settled)
            && self
                .home_assistant
                .as_ref()
                .is_none_or(HomeAssistantSender::settled)
    }

    /// Why lights could not be set since this was last asked (U5).
    pub fn errors(&mut self) -> Vec<String> {
        let mut errors = std::mem::take(&mut self.errors);
        for device in self.devices.values() {
            let Some(sender) = &device.sender else {
                continue;
            };
            errors.extend(sender.errors().into_iter().map(|error| {
                t!(
                    "error-dmx-device",
                    device = device.name.as_str(),
                    error = error
                )
            }));
        }
        if let Some(sender) = &self.home_assistant {
            errors.extend(sender.errors());
        }
        errors
    }

    /// Forgets what each light was sent, for example when another project
    /// opens, so every light is sent its look again.
    pub fn forget(&mut self) {
        self.sent.clear();
        for device in self.devices.values_mut() {
            device.universes.clear();
        }
        self.told_no_device = false;
        self.told_no_server = false;
    }
}

impl Device {
    /// Writes the looks of the device's fixtures into its universes and sends
    /// them when they changed. A fixture with no look keeps the values last
    /// sent to its channels, 0 until any were, and the channels of one that
    /// left go to 0 (LT3).
    fn show(&mut self, fixtures: &[(&Fixture, Option<Look>)]) {
        let mut universes = Universes::new();
        for (fixture, look) in fixtures {
            let number = self.connection.universe(fixture);
            let previous = self.universes.get(&number);
            if look.is_none() && previous.is_none() {
                continue;
            }
            let universe = universes
                .entry(number)
                .or_insert_with(|| Box::new([0; dmx::UNIVERSE_SIZE]));
            match look {
                Some(look) => dmx::encode(fixture, look, universe),
                None => {
                    if let Some(previous) = previous {
                        let slots = dmx::slots(fixture);
                        universe[slots.clone()].copy_from_slice(&previous[slots]);
                    }
                }
            }
        }
        if universes != self.universes {
            if let Some(sender) = &self.sender {
                sender.send(&universes);
            }
            self.universes = universes;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use brick_project::Preset;

    /// A device sending to this computer only.
    fn device(id: u32) -> DmxDevice {
        DmxDevice {
            id,
            name: format!("Device {id}"),
            connection: DmxConnection::ArtNet {
                address: "127.0.0.1".into(),
            },
        }
    }

    fn fixture_light(id: u32, address: u16) -> Light {
        Light {
            id,
            name: format!("Light {id}"),
            rest: None,
            output: Output::Dmx(Fixture {
                device: Some(1),
                universe: 1,
                address,
                channels: Preset::Dimmer.channels(),
                ..Fixture::default()
            }),
        }
    }

    fn at(intensity: f32) -> Option<Look> {
        Some(Look {
            intensity,
            color: None,
        })
    }

    #[test]
    fn fixtures_without_a_look_keep_what_they_were_sent() {
        let mut lights = Lights::default();
        lights.set_devices(&[device(1)]);
        let rig = [fixture_light(1, 1), fixture_light(2, 2)];
        // Nothing to show sends nothing.
        lights.show(&rig, &[(1, None), (2, None)]);
        assert!(lights.devices[&1].universes.is_empty());
        lights.show(&rig, &[(1, at(100.0)), (2, at(50.0))]);
        assert_eq!(&lights.devices[&1].universes[&1][..3], &[255, 128, 0]);
        lights.show(&rig, &[(1, at(0.0)), (2, None)]);
        assert_eq!(&lights.devices[&1].universes[&1][..3], &[0, 128, 0]);
        assert!(lights.errors().is_empty());
    }

    /// LT18: fixtures at the same universe and address on two devices are
    /// each their own.
    #[test]
    fn each_device_is_sent_its_own_fixtures() {
        let mut lights = Lights::default();
        let usb = DmxDevice {
            connection: DmxConnection::UsbPro {
                port: "/nonexistent/brick-dmx".into(),
                serial: String::new(),
            },
            ..device(2)
        };
        lights.set_devices(&[device(1), usb.clone()]);
        let mut rig = [fixture_light(1, 1), fixture_light(2, 1)];
        if let Output::Dmx(fixture) = &mut rig[1].output {
            fixture.device = Some(2);
            // A USB interface has one universe, whatever the fixture says.
            fixture.universe = 7;
        }
        let looks = [(1, at(100.0)), (2, at(50.0))];
        lights.show(&rig, &looks);
        assert_eq!(lights.devices[&1].universes[&1][0], 255);
        assert_eq!(lights.devices[&2].universes[&1][0], 128);
        assert_eq!(lights.devices[&2].universes.len(), 1);
        // Its port is missing, and the error names it.
        let started = std::time::Instant::now();
        let mut errors = Vec::new();
        while errors.is_empty() {
            assert!(started.elapsed() < std::time::Duration::from_secs(5));
            errors = lights.errors();
        }
        assert!(errors[0].contains("Device 2"), "{errors:?}");

        // A renamed device goes on, and one reached another way starts again.
        let renamed = DmxDevice {
            name: "Grid".into(),
            ..device(1)
        };
        let moved = DmxDevice { id: 2, ..device(2) };
        lights.set_devices(&[renamed, moved]);
        assert_eq!(lights.devices[&1].universes[&1][0], 255);
        assert!(lights.devices[&2].universes.is_empty());
        // One removed leaves its fixture without a device.
        lights.set_devices(&[device(1)]);
        lights.show(&rig, &looks);
        lights.show(&rig, &looks);
        let errors = lights.errors();
        assert_eq!(errors, [t!("error-dmx-no-device", light = "Light 2")]);
    }

    /// LT18: a fixture given another device, or removed, does not leave the
    /// one it was on lit.
    #[test]
    fn a_device_its_last_fixture_left_goes_dark() {
        let mut lights = Lights::default();
        lights.set_devices(&[device(1), device(2)]);
        let mut rig = [fixture_light(1, 1)];
        lights.show(&rig, &[(1, at(100.0))]);
        assert!(lights.devices[&2].universes.is_empty(), "nothing to send");
        if let Output::Dmx(fixture) = &mut rig[0].output {
            fixture.device = Some(2);
        }
        lights.show(&rig, &[(1, at(100.0))]);
        assert!(lights.devices[&1].universes.is_empty(), "sent dark once");
        assert_eq!(lights.devices[&2].universes[&1][0], 255);
        // In another universe of the same device.
        if let Output::Dmx(fixture) = &mut rig[0].output {
            fixture.universe = 5;
        }
        lights.show(&rig, &[(1, at(100.0))]);
        assert!(!lights.devices[&2].universes.contains_key(&1));
        assert_eq!(lights.devices[&2].universes[&5][0], 255);
        lights.show(&[], &[]);
        assert!(lights.devices[&2].universes.is_empty());
    }

    #[test]
    fn lights_that_cannot_be_set_are_said_so_once() {
        let mut lights = Lights::default();
        lights.configure(&LightingSettings::default());
        let rig = [
            fixture_light(1, 1),
            Light {
                id: 2,
                name: "Lamp".into(),
                rest: None,
                output: Output::HomeAssistant(brick_project::Entity {
                    entity: "light.lamp".into(),
                    ..Default::default()
                }),
            },
        ];
        lights.show(&rig, &[(1, at(100.0)), (2, at(100.0))]);
        lights.show(&rig, &[(1, at(50.0)), (2, at(50.0))]);
        assert_eq!(lights.errors().len(), 2);
        lights.show(&rig, &[(1, at(20.0)), (2, at(20.0))]);
        assert!(lights.errors().is_empty());
        assert!(lights.settled());
    }
}
