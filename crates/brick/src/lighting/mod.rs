//! The lights on the set, set to how the Lighting tab keys them (LT1-LT12):
//! DMX fixtures through the output picked in Settings and lights in Home
//! Assistant, each from a thread of its own, and the Lighting tab itself.

mod dialog;
pub mod dmx;
pub mod home_assistant;
mod look;
mod tab;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::project::{Light, Look, Output, Project, ShotLighting};

pub use tab::{DETAILS_WIDTHS, LANE_HEIGHTS, LightingTab, Remembered};

// Shared with the MOCO tab, whose keys fade as a light's do (MC4).
pub(crate) use look::{VALUE_HEIGHT, VALUE_WIDTH, fade_buttons, fade_label, field_line};
pub(crate) use tab::{KEY_SIZE, paint_key};

use dmx::{DmxSender, DmxSettings, Universe};
use home_assistant::{HomeAssistantSender, HomeAssistantSettings, Server};

/// What Settings holds for the lights (F31): the Home Assistant server and
/// the DMX output.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LightingSettings {
    /// Left out of the settings file while no server is set up.
    #[serde(default, skip_serializing_if = "is_default")]
    pub home_assistant: HomeAssistantSettings,
    /// Left out of the settings file while DMX is off and nothing is typed.
    #[serde(default, skip_serializing_if = "is_default")]
    pub dmx: DmxSettings,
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

/// Sets the lights on the set (LT3, LT4), sending each only what changed.
#[derive(Default)]
pub struct Lights {
    /// The settings the outputs were started with.
    settings: Option<LightingSettings>,
    dmx: Option<DmxSender>,
    home_assistant: Option<HomeAssistantSender>,
    /// Why the Home Assistant server could not be used, while it cannot.
    server_error: Option<String>,
    /// The universes last sent, by number from 1.
    universes: BTreeMap<u16, Box<Universe>>,
    /// The request last sent to each Home Assistant light, by entity ID.
    sent: BTreeMap<String, home_assistant::Call>,
    /// Errors not taken yet.
    errors: Vec<String>,
    /// Whether the user was told the lights of a kind cannot be set, so it
    /// is said once until it can.
    told_no_dmx: bool,
    told_no_server: bool,
}

impl Lights {
    /// Starts the outputs `settings` picks, again whenever they change, so
    /// every light is sent its look again (F31).
    pub fn configure(&mut self, settings: &LightingSettings) {
        if self.settings.as_ref() == Some(settings) {
            return;
        }
        let dmx_changed = self.settings.as_ref().is_none_or(|s| s.dmx != settings.dmx);
        let server_changed = self
            .settings
            .as_ref()
            .is_none_or(|s| s.home_assistant != settings.home_assistant);
        if dmx_changed {
            self.dmx = None;
            self.dmx = DmxSender::start(&settings.dmx);
            self.universes.clear();
            self.told_no_dmx = false;
        }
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

    /// Writes the DMX fixtures' looks into their universes and sends them
    /// when they changed. A fixture with no look keeps the values last sent
    /// to its channels, 0 until any were (LT3).
    fn show_dmx(&mut self, lights: &[Light], look: &impl Fn(u32) -> Option<Look>) {
        let fixtures: Vec<(&Light, &crate::project::Fixture)> = lights
            .iter()
            .filter_map(|light| match &light.output {
                Output::Dmx(fixture) => Some((light, fixture)),
                Output::HomeAssistant(_) => None,
            })
            .collect();
        if fixtures.iter().all(|(light, _)| look(light.id).is_none()) {
            return;
        }
        let Some(sender) = &self.dmx else {
            if !self.told_no_dmx {
                self.told_no_dmx = true;
                self.errors.push(t!("error-dmx-off"));
            }
            return;
        };
        let mut universes: BTreeMap<u16, Box<Universe>> = BTreeMap::new();
        for (light, fixture) in &fixtures {
            let previous = self.universes.get(&fixture.universe);
            let lit = look(light.id);
            if lit.is_none() && previous.is_none() {
                continue;
            }
            let universe = universes
                .entry(fixture.universe)
                .or_insert_with(|| Box::new([0; dmx::UNIVERSE_SIZE]));
            match lit {
                Some(lit) => dmx::encode(fixture, &lit, universe),
                None => {
                    if let Some(previous) = previous {
                        let slots = dmx::slots(fixture);
                        universe[slots.clone()].copy_from_slice(&previous[slots]);
                    }
                }
            }
        }
        if universes != self.universes {
            sender.send(&universes);
            self.universes = universes;
        }
    }

    /// Whether every light has been sent the look last asked for, or failed
    /// to be, so a capture can be taken (LT11).
    pub fn settled(&self) -> bool {
        self.dmx.as_ref().is_none_or(DmxSender::settled)
            && self
                .home_assistant
                .as_ref()
                .is_none_or(HomeAssistantSender::settled)
    }

    /// Why lights could not be set since this was last asked (U5).
    pub fn errors(&mut self) -> Vec<String> {
        let mut errors = std::mem::take(&mut self.errors);
        if let Some(dmx) = &self.dmx {
            errors.extend(dmx.errors());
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
        self.universes.clear();
        self.told_no_dmx = false;
        self.told_no_server = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{Fixture, Preset};

    fn fixture_light(id: u32, address: u16) -> Light {
        Light {
            id,
            name: format!("Light {id}"),
            rest: None,
            output: Output::Dmx(Fixture {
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
        lights.configure(&LightingSettings {
            dmx: DmxSettings {
                protocol: dmx::Protocol::ArtNet,
                art_net_address: "127.0.0.1".into(),
                ..DmxSettings::default()
            },
            ..LightingSettings::default()
        });
        let rig = [fixture_light(1, 1), fixture_light(2, 2)];
        // Nothing to show sends nothing.
        lights.show(&rig, &[(1, None), (2, None)]);
        assert!(lights.universes.is_empty());
        lights.show(&rig, &[(1, at(100.0)), (2, at(50.0))]);
        assert_eq!(&lights.universes[&1][..3], &[255, 128, 0]);
        lights.show(&rig, &[(1, at(0.0)), (2, None)]);
        assert_eq!(&lights.universes[&1][..3], &[0, 128, 0]);
        assert!(lights.errors().is_empty());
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
                output: Output::HomeAssistant(crate::project::Entity {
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
