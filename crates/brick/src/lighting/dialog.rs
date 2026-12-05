//! The dialog that adds a light to the project or changes one (LT2-LT4):
//! its name, how it is reached, and how it looks in a shot with no keys for
//! it.

use std::sync::mpsc;
use std::thread;

use eframe::egui::{self, Align, Key as KeyPress, Layout, Margin, RichText, Vec2};

use crate::controls::ToolButton;
use crate::project::{
    ADDRESSES, Abilities, Channel, Color, Entity, Fixture, KELVINS, Light, Look, MAX_CHANNELS,
    MAX_INTENSITY, MAX_NAME_LEN, Output, Preset, UNIVERSES, default_look,
};
use crate::project_settings::{card, divider, primary, row, secondary, section};
use crate::theme;

use super::home_assistant::{Found, HomeAssistantSettings, Server};
use super::tab::{abilities_summary, color_field, intensity_field};

/// Width of the dialog.
const WIDTH: f32 = 560.0;
/// The tallest the dialog's page gets before it scrolls.
const MAX_HEIGHT: f32 = 520.0;

/// What the user asked the dialog to do.
pub enum DialogAction {
    /// Add the light, or save the one changed, by its id.
    Save(Light),
    Cancel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Dmx,
    HomeAssistant,
}

/// The server's lights, as they are read.
enum Reading {
    Waiting(mpsc::Receiver<Result<Vec<Found>, String>>),
    Read(Vec<Found>),
    Failed(String),
}

pub struct LightDialog {
    /// The light's id, or 0 for one being added.
    id: u32,
    name: String,
    kind: Kind,
    fixture: Fixture,
    entity: Entity,
    /// Whether the light is set to `rest` in shots with no keys for it,
    /// rather than left as it is (LT6).
    rest_set: bool,
    rest: Look,
    /// The server picked in Settings, to read its lights from.
    server: HomeAssistantSettings,
    reading: Option<Reading>,
    error: Option<String>,
}

impl LightDialog {
    /// A dialog adding a new DMX fixture, at full intensity without keys.
    pub fn add(server: HomeAssistantSettings) -> Self {
        let fixture = Fixture::default();
        let light = Light {
            id: 0,
            name: String::new(),
            rest: None,
            output: Output::Dmx(fixture),
        };
        Self {
            rest: default_look(light.abilities()),
            ..Self::edit(&light, server)
        }
        .with_rest(true)
    }

    /// A dialog changing `light`.
    pub fn edit(light: &Light, server: HomeAssistantSettings) -> Self {
        let (kind, fixture, entity) = match &light.output {
            Output::Dmx(fixture) => (Kind::Dmx, fixture.clone(), Entity::default()),
            Output::HomeAssistant(entity) => {
                (Kind::HomeAssistant, Fixture::default(), entity.clone())
            }
        };
        let mut dialog = Self {
            id: light.id,
            name: light.name.clone(),
            kind,
            fixture,
            entity,
            rest_set: light.rest.is_some(),
            rest: light
                .rest
                .unwrap_or_else(|| default_look(light.abilities())),
            server,
            reading: None,
            error: None,
        };
        if kind == Kind::HomeAssistant {
            dialog.read_lights();
        }
        dialog
    }

    fn with_rest(mut self, set: bool) -> Self {
        self.rest_set = set;
        self
    }

    /// The light as edited.
    fn light(&self) -> Light {
        let output = match self.kind {
            Kind::Dmx => Output::Dmx(self.fixture.clone()),
            Kind::HomeAssistant => Output::HomeAssistant(Entity {
                entity: self.entity.entity.trim().to_owned(),
                ..self.entity.clone()
            }),
        };
        let mut light = Light {
            id: self.id,
            name: self.name.trim().to_owned(),
            rest: None,
            output,
        };
        light.rest = self.rest_set.then(|| fitted(self.rest, light.abilities()));
        light
    }

    /// Reads the server's lights in the background, to pick from (LT4).
    fn read_lights(&mut self) {
        if !self.server.is_set() {
            self.reading = Some(Reading::Failed(t!("lighting-dialog-no-server")));
            return;
        }
        let server = match Server::new(&self.server) {
            Ok(server) => server,
            Err(e) => {
                self.reading = Some(Reading::Failed(e));
                return;
            }
        };
        let (send, receive) = mpsc::channel();
        thread::spawn(move || {
            let _ = send.send(server.lights());
        });
        self.reading = Some(Reading::Waiting(receive));
    }

    /// Why the light as edited can't be saved, if it can't.
    fn check(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err(t!("lighting-dialog-error-name"));
        }
        match self.kind {
            Kind::Dmx => {
                if self.fixture.channels.is_empty() {
                    return Err(t!("lighting-dialog-error-channels"));
                }
                if self.fixture.last_address() > u32::from(*ADDRESSES.end()) {
                    return Err(t!(
                        "lighting-dialog-error-past-end",
                        last = self.fixture.last_address()
                    ));
                }
            }
            Kind::HomeAssistant => {
                let entity = self.entity.entity.trim();
                if entity.len() <= "light.".len() || !entity.starts_with("light.") {
                    return Err(t!("lighting-dialog-error-entity"));
                }
            }
        }
        Ok(())
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Option<DialogAction> {
        if let Some(Reading::Waiting(receive)) = &self.reading {
            match receive.try_recv() {
                Ok(Ok(found)) => self.reading = Some(Reading::Read(found)),
                Ok(Err(e)) => self.reading = Some(Reading::Failed(e)),
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(100));
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.reading = Some(Reading::Failed(t!("lighting-dialog-read-failed")));
                }
            }
        }
        let mut action = None;
        let frame = egui::Frame::window(&ctx.global_style()).inner_margin(Margin::same(22));
        let modal = egui::Modal::new(egui::Id::unique("light_dialog"))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width(WIDTH);
                ui.spacing_mut().item_spacing.y = 0.0;
                let title = if self.id == 0 {
                    t!("lighting-dialog-add-title")
                } else {
                    t!("lighting-dialog-edit-title")
                };
                ui.label(RichText::new(title).size(17.0).strong());
                ui.add_space(14.0);
                ui.separator();
                let height = (ctx.content_rect().height() - 220.0).clamp(200.0, MAX_HEIGHT);
                egui::ScrollArea::vertical()
                    .max_height(height)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.set_width(WIDTH - theme::SCROLL_BAR_SPACE);
                        self.page(ui);
                    });
                if let Some(error) = &self.error {
                    ui.add_space(10.0);
                    ui.label(RichText::new(error).color(theme::brick_hover()));
                }
                ui.add_space(20.0);
                action = self.footer(ui);
            });
        if action.is_none() && modal.should_close() {
            action = Some(DialogAction::Cancel);
        }
        action
    }

    fn page(&mut self, ui: &mut egui::Ui) {
        section(ui, &t!("lighting-dialog-light"));
        card(ui, |ui| {
            row(ui, &t!("lighting-dialog-name"), |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.name)
                        .char_limit(MAX_NAME_LEN)
                        .hint_text(t!("lighting-dialog-name-hint"))
                        .desired_width(f32::INFINITY),
                );
            });
            divider(ui);
            row(ui, &t!("lighting-dialog-kind"), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for (kind, label) in [
                    (Kind::Dmx, t!("lighting-dialog-dmx")),
                    (Kind::HomeAssistant, t!("lighting-dialog-home-assistant")),
                ] {
                    let button = ToolButton::text(label)
                        .toggle(self.kind == kind)
                        .min_width(120.0);
                    if ui.add(button).clicked() && self.kind != kind {
                        self.kind = kind;
                        if kind == Kind::HomeAssistant && self.reading.is_none() {
                            self.read_lights();
                        }
                    }
                }
            });
        });
        match self.kind {
            Kind::Dmx => self.dmx(ui),
            Kind::HomeAssistant => self.home_assistant(ui),
        }
        self.rest_section(ui);
    }

    /// The fixture's universe, address, and channels (LT3).
    fn dmx(&mut self, ui: &mut egui::Ui) {
        section(ui, &t!("lighting-dialog-dmx"));
        card(ui, |ui| {
            row(ui, &t!("lighting-dialog-universe"), |ui| {
                ui.add(
                    egui::DragValue::new(&mut self.fixture.universe)
                        .range(UNIVERSES)
                        .speed(0.1),
                )
                .on_hover_text(t!("lighting-dialog-universe-hint"));
            });
            divider(ui);
            row(ui, &t!("lighting-dialog-address"), |ui| {
                ui.add(
                    egui::DragValue::new(&mut self.fixture.address)
                        .range(ADDRESSES)
                        .speed(0.2),
                )
                .on_hover_text(t!("lighting-dialog-address-hint"));
                ui.label(
                    RichText::new(t!(
                        "lighting-dialog-addresses",
                        first = self.fixture.address,
                        last = self.fixture.last_address()
                    ))
                    .color(theme::text_dim()),
                );
            });
            divider(ui);
            row(ui, &t!("lighting-dialog-preset"), |ui| {
                let current = Preset::ALL
                    .into_iter()
                    .find(|preset| preset.channels() == self.fixture.channels);
                egui::ComboBox::from_id_salt("light_preset")
                    .width(240.0)
                    .selected_text(
                        current.map_or_else(|| t!("lighting-preset-custom"), preset_label),
                    )
                    .show_ui(ui, |ui| {
                        for preset in Preset::ALL {
                            if ui
                                .selectable_label(current == Some(preset), preset_label(preset))
                                .clicked()
                            {
                                self.fixture.channels = preset.channels();
                            }
                        }
                    });
            });
            divider(ui);
            self.channels(ui);
            if self
                .fixture
                .channels
                .iter()
                .any(|c| c.same_kind(Channel::Temperature))
            {
                divider(ui);
                row(ui, &t!("lighting-dialog-temperature-range"), |ui| {
                    kelvin_range(ui, &mut self.fixture.kelvin);
                });
            }
        });
        ui.add_space(6.0);
        explanation(ui, &t!("lighting-dialog-dmx-explanation"));
    }

    /// Each channel of the fixture, from its address on, with what it is,
    /// a fixed one's value, and an action to take it away, then an action
    /// to add one (LT3).
    fn channels(&mut self, ui: &mut egui::Ui) {
        let mut removed = None;
        let count = self.fixture.channels.len();
        for (index, channel) in self.fixture.channels.iter_mut().enumerate() {
            let address = u32::from(self.fixture.address) + index as u32;
            row(
                ui,
                &t!("lighting-dialog-channel", address = address),
                |ui| {
                    egui::ComboBox::from_id_salt(("light_channel", index))
                        .width(180.0)
                        .selected_text(channel_label(*channel))
                        .show_ui(ui, |ui| {
                            for kind in Channel::ALL {
                                if ui
                                    .selectable_label(channel.same_kind(kind), channel_label(kind))
                                    .clicked()
                                    && !channel.same_kind(kind)
                                {
                                    *channel = kind;
                                }
                            }
                        });
                    if let Channel::Fixed(value) = channel {
                        ui.add(egui::DragValue::new(value).range(0..=255).speed(0.5))
                            .on_hover_text(t!("lighting-dialog-fixed-hint"));
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add_enabled(
                                count > 1,
                                ToolButton::text(t!("lighting-dialog-remove-channel")),
                            )
                            .clicked()
                        {
                            removed = Some(index);
                        }
                    });
                },
            );
        }
        if let Some(index) = removed {
            self.fixture.channels.remove(index);
        }
        ui.add_space(6.0);
        if ui
            .add_enabled(
                self.fixture.channels.len() < MAX_CHANNELS,
                ToolButton::text(t!("lighting-dialog-add-channel")),
            )
            .clicked()
        {
            self.fixture.channels.push(Channel::Fixed(0));
        }
        ui.add_space(8.0);
    }

    /// The light of the Home Assistant server, picked from those it has or
    /// typed, and what it can show (LT4).
    fn home_assistant(&mut self, ui: &mut egui::Ui) {
        section(ui, &t!("lighting-dialog-home-assistant"));
        card(ui, |ui| {
            row(ui, &t!("lighting-dialog-pick"), |ui| match &self.reading {
                Some(Reading::Read(found)) if found.is_empty() => {
                    ui.label(
                        RichText::new(t!("lighting-dialog-none-found")).color(theme::text_dim()),
                    );
                }
                Some(Reading::Read(found)) => {
                    let current = found.iter().find(|f| f.entity.entity == self.entity.entity);
                    let mut picked = None;
                    egui::ComboBox::from_id_salt("light_entity")
                        .width(300.0)
                        .selected_text(
                            current.map_or_else(
                                || t!("lighting-dialog-pick-hint"),
                                |f| f.name.clone(),
                            ),
                        )
                        .show_ui(ui, |ui| {
                            for light in found {
                                let label = format!("{}  ({})", light.name, light.entity.entity);
                                if ui.selectable_label(current == Some(light), label).clicked() {
                                    picked = Some(light.clone());
                                }
                            }
                        });
                    if let Some(light) = picked {
                        if self.name.trim().is_empty() {
                            self.name = light.name.chars().take(MAX_NAME_LEN).collect();
                        }
                        self.entity = light.entity;
                        self.rest = fitted(self.rest, self.light().abilities());
                    }
                }
                Some(Reading::Waiting(_)) => {
                    ui.spinner();
                    ui.label(RichText::new(t!("lighting-dialog-reading")).color(theme::text_dim()));
                }
                Some(Reading::Failed(e)) => {
                    ui.add(egui::Label::new(RichText::new(e).color(theme::text_dim())).wrap());
                }
                None => {}
            });
            divider(ui);
            row(ui, &t!("lighting-dialog-entity"), |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.entity.entity)
                        .hint_text("light.key_light")
                        .desired_width(240.0),
                )
                .on_hover_text(t!("lighting-dialog-entity-hint"));
                if ui
                    .add(ToolButton::text(t!("lighting-dialog-refresh")))
                    .on_hover_text(t!("lighting-dialog-refresh-hint"))
                    .clicked()
                {
                    self.read_lights();
                }
            });
            divider(ui);
            row(ui, &t!("lighting-dialog-abilities"), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let mut white = self.entity.kelvin.is_some();
                for (on, label) in [
                    (&mut self.entity.dims, t!("lighting-dims")),
                    (&mut self.entity.color, t!("lighting-color")),
                    (&mut white, t!("lighting-white")),
                ] {
                    if ui.add(ToolButton::text(label).toggle(*on)).clicked() {
                        *on = !*on;
                    }
                }
                match (white, self.entity.kelvin) {
                    (true, None) => self.entity.kelvin = Some([2_000, 6_500]),
                    (false, Some(_)) => self.entity.kelvin = None,
                    _ => {}
                }
            });
            if let Some(range) = &mut self.entity.kelvin {
                divider(ui);
                row(ui, &t!("lighting-dialog-temperature-range"), |ui| {
                    kelvin_range(ui, range);
                });
            }
        });
        ui.add_space(6.0);
        explanation(ui, &t!("lighting-dialog-ha-explanation"));
    }

    /// How the light looks in a shot with no keys for it, or whether it is
    /// left as it is (LT6).
    fn rest_section(&mut self, ui: &mut egui::Ui) {
        let abilities = self.light().abilities();
        section(ui, &t!("lighting-dialog-without-keys"));
        card(ui, |ui| {
            row(ui, &t!("lighting-dialog-without-keys-row"), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for (set, label) in [
                    (true, t!("lighting-dialog-rest-set")),
                    (false, t!("lighting-dialog-rest-leave")),
                ] {
                    let button = ToolButton::text(label)
                        .toggle(self.rest_set == set)
                        .min_width(120.0);
                    if ui.add(button).clicked() {
                        self.rest_set = set;
                    }
                }
            });
            if self.rest_set {
                divider(ui);
                ui.add_space(10.0);
                egui::Grid::new("light_rest")
                    .num_columns(2)
                    .spacing(Vec2::new(10.0, 8.0))
                    .min_col_width(crate::project_settings::LABEL_WIDTH - 10.0)
                    .show(ui, |ui| {
                        intensity_field(ui, &mut self.rest.intensity, abilities.dims);
                        color_field(ui, &mut self.rest.color, abilities);
                    });
                ui.add_space(10.0);
            }
        });
        ui.add_space(6.0);
        explanation(
            ui,
            &t!(
                "lighting-dialog-without-keys-explanation",
                abilities = abilities_summary(abilities)
            ),
        );
    }

    /// Cancel and Add, or Save.
    fn footer(&mut self, ui: &mut egui::Ui) -> Option<DialogAction> {
        let mut action = None;
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let label = if self.id == 0 {
                t!("lighting-dialog-add")
            } else {
                t!("project-settings-save")
            };
            let enter =
                ui.input(|i| i.key_pressed(KeyPress::Enter)) && !ui.ctx().text_edit_focused();
            if ui.add(primary(&label)).clicked() || enter {
                match self.check() {
                    Ok(()) => action = Some(DialogAction::Save(self.light())),
                    Err(e) => self.error = Some(e),
                }
            }
            if ui.add(secondary(&t!("cancel"))).clicked() {
                action = Some(DialogAction::Cancel);
            }
        });
        action
    }
}

/// `look` as a light of `abilities` can show it: a color it cannot take
/// becomes one it can, or none.
fn fitted(look: Look, abilities: Abilities) -> Look {
    let color = match look.color {
        Some(Color::Kelvin(kelvin)) => match abilities.kelvin {
            Some([warm, cool]) => Some(Color::Kelvin(kelvin.clamp(warm, cool))),
            None => default_look(abilities).color,
        },
        Some(Color::Rgb(rgb)) if abilities.color => Some(Color::Rgb(rgb)),
        _ => default_look(abilities).color,
    };
    Look {
        intensity: if abilities.dims {
            look.intensity
        } else if look.intensity > 0.0 {
            MAX_INTENSITY
        } else {
            0.0
        },
        color,
    }
}

/// The warmest and coolest of a range of color temperatures.
fn kelvin_range(ui: &mut egui::Ui, range: &mut [u32; 2]) {
    let [warm, cool] = range;
    ui.add(
        egui::DragValue::new(warm)
            .range(KELVINS)
            .speed(10.0)
            .suffix(" K"),
    );
    ui.label(RichText::new("–").color(theme::text_dim()));
    ui.add(
        egui::DragValue::new(cool)
            .range(KELVINS)
            .speed(10.0)
            .suffix(" K"),
    );
}

fn preset_label(preset: Preset) -> String {
    match preset {
        Preset::Dimmer => t!("lighting-preset-dimmer"),
        Preset::Dimmer16 => t!("lighting-preset-dimmer-16"),
        Preset::Rgb => t!("lighting-preset-rgb"),
        Preset::Rgbw => t!("lighting-preset-rgbw"),
        Preset::DimmerRgb => t!("lighting-preset-dimmer-rgb"),
        Preset::DimmerRgbw => t!("lighting-preset-dimmer-rgbw"),
        Preset::DimmerTemperature => t!("lighting-preset-dimmer-temperature"),
    }
}

fn channel_label(channel: Channel) -> String {
    match channel {
        Channel::Intensity => t!("lighting-channel-intensity"),
        Channel::IntensityFine => t!("lighting-channel-intensity-fine"),
        Channel::Red => t!("lighting-channel-red"),
        Channel::Green => t!("lighting-channel-green"),
        Channel::Blue => t!("lighting-channel-blue"),
        Channel::White => t!("lighting-channel-white"),
        Channel::Temperature => t!("lighting-channel-temperature"),
        Channel::Fixed(_) => t!("lighting-channel-fixed"),
    }
}

/// A note under a group of settings.
fn explanation(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).size(12.0).color(theme::text_dim()));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::Rgb;

    #[test]
    fn looks_without_keys_fit_what_the_light_shows() {
        let dimmer = Abilities {
            dims: true,
            color: false,
            kelvin: None,
        };
        let red = Look {
            intensity: 40.0,
            color: Some(Color::Rgb(Rgb([255, 0, 0]))),
        };
        assert_eq!(fitted(red, dimmer).color, None);
        let bicolor = Abilities {
            dims: true,
            color: false,
            kelvin: Some([2_700, 5_600]),
        };
        let cold = Look {
            intensity: 40.0,
            color: Some(Color::Kelvin(9_000)),
        };
        assert_eq!(fitted(cold, bicolor).color, Some(Color::Kelvin(5_600)));
        let switch = Abilities {
            dims: false,
            color: false,
            kelvin: None,
        };
        assert_eq!(fitted(red, switch).intensity, MAX_INTENSITY);
    }

    #[test]
    fn lights_are_checked_before_they_are_saved() {
        let mut dialog = LightDialog::add(HomeAssistantSettings::default());
        assert!(dialog.check().is_err(), "a name is needed");
        dialog.name = "Key".into();
        assert!(dialog.check().is_ok());
        dialog.fixture.address = 510;
        assert!(dialog.check().is_err(), "four channels from 510 pass 512");
        dialog.kind = Kind::HomeAssistant;
        dialog.entity.entity = "switch.lamp".into();
        assert!(dialog.check().is_err());
        dialog.entity.entity = "light.lamp".into();
        assert!(dialog.check().is_ok());
        let light = dialog.light();
        assert!(matches!(light.output, Output::HomeAssistant(_)));
        assert!(light.rest.is_some());
    }
}
