//! The dialog that adds a light to the project or changes one (LT2-LT4):
//! its name, how it is reached, and how it looks in a shot with no keys for
//! it.

use std::sync::mpsc;
use std::thread;

use eframe::egui::{
    self, Align, Key as KeyPress, Layout, Margin, Pos2, RichText, Sense, Stroke, TextWrapMode, Vec2,
};

use crate::controls::{Icon, ToolButton, segmented};
use crate::project_settings::{card, divider, primary, row, secondary, section};
use crate::theme;
use brick_project::{
    ADDRESSES, Abilities, Channel, DmxDevice, Entity, Fixture, KELVINS, Light, Look, MAX_CHANNELS,
    MAX_NAME_LEN, Output, Preset, UNIVERSES, default_look,
};

use super::home_assistant::{Found, HomeAssistantSettings, Server};
use super::look::{glow_swatch, look_fields};
use super::tab::abilities_summary;

/// Width of the dialog.
const WIDTH: f32 = 560.0;
/// The tallest the dialog's page gets before it scrolls.
const MAX_HEIGHT: f32 = 680.0;
/// Height of a light in the list of the server's lights.
const FOUND_HEIGHT: f32 = 42.0;
/// The most of the server's lights the list shows before it scrolls.
const FOUND_SHOWN: f32 = 4.5;
/// The fewest of the server's lights that get a search field.
const SEARCH_FROM: usize = 7;
/// Size of the swatch of how the light looks without keys.
const REST_SWATCH: f32 = 44.0;

/// What the user asked the dialog to do.
pub enum DialogAction {
    /// Add the light, or save the one changed, by its id.
    Save(Light),
    /// Show the project's DMX devices, over this dialog (LT18).
    Devices,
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
    /// Whether the name was typed, rather than taken from the light picked
    /// on the server, which a light picked later replaces.
    named: bool,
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
    /// What the list of the server's lights is narrowed to.
    search: String,
    /// Whether the entity ID is typed rather than picked from the list.
    typed: bool,
    error: Option<String>,
}

impl LightDialog {
    /// A dialog adding a new light, at full intensity without keys: one in
    /// Home Assistant once a server is set up, or else a DMX fixture.
    pub fn add(server: HomeAssistantSettings) -> Self {
        let output = if server.is_set() {
            Output::HomeAssistant(Entity::default())
        } else {
            Output::Dmx(Fixture::default())
        };
        let light = Light {
            id: 0,
            name: String::new(),
            rest: None,
            output,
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
            named: !light.name.is_empty(),
            kind,
            fixture,
            entity,
            rest_set: light.rest.is_some(),
            rest: light
                .rest
                .unwrap_or_else(|| default_look(light.abilities())),
            server,
            reading: None,
            search: String::new(),
            typed: false,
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
    pub(super) fn light(&self) -> Light {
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
        light.rest = self.rest_set.then(|| self.rest.fitted(light.abilities()));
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
        self.search.clear();
        let (send, receive) = mpsc::channel();
        thread::spawn(move || {
            let _ = send.send(server.lights());
        });
        self.reading = Some(Reading::Waiting(receive));
    }

    /// Why the light as edited can't be saved, if it can't.
    fn check(&self, devices: &[DmxDevice]) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err(t!("lighting-dialog-error-name"));
        }
        match self.kind {
            Kind::Dmx => {
                if self.device(devices).is_none() {
                    return Err(t!("lighting-dialog-error-device"));
                }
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

    /// The DMX device the fixture is on, if it has one that is there.
    fn device<'a>(&self, devices: &'a [DmxDevice]) -> Option<&'a DmxDevice> {
        devices.iter().find(|d| Some(d.id) == self.fixture.device)
    }

    /// Draws the dialog. `devices` are the project's DMX devices, and
    /// `covered` whether another dialog is over this one and has the
    /// keyboard.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        devices: &[DmxDevice],
        covered: bool,
    ) -> Option<DialogAction> {
        // A new fixture starts on the first device.
        if self.id == 0 && self.device(devices).is_none() {
            self.fixture.device = devices.first().map(|device| device.id);
        }
        if let Some(Reading::Waiting(receive)) = &self.reading {
            match receive.try_recv() {
                Ok(Ok(found)) => {
                    // A light the server no longer lists keeps its ID in sight.
                    let entity = self.entity.entity.trim();
                    if !entity.is_empty() && !found.iter().any(|f| f.entity.entity == entity) {
                        self.typed = true;
                    }
                    self.reading = Some(Reading::Read(found));
                }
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
        let mut manage = false;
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
                        manage = self.page(ui, devices);
                    });
                if let Some(error) = &self.error {
                    ui.add_space(10.0);
                    ui.label(RichText::new(error).color(theme::brick_hover()));
                }
                ui.add_space(20.0);
                action = self.footer(ui, devices, covered);
            });
        if action.is_none() && modal.should_close() {
            action = Some(DialogAction::Cancel);
        }
        if manage {
            action = Some(DialogAction::Devices);
        }
        action
    }

    /// The dialog's settings. Returns whether the DMX devices were asked
    /// for.
    fn page(&mut self, ui: &mut egui::Ui, devices: &[DmxDevice]) -> bool {
        let mut manage = false;
        ui.add_space(16.0);
        let options = [
            (Kind::HomeAssistant, t!("home-assistant")),
            (Kind::Dmx, t!("dmx")),
        ];
        if segmented(ui, ui.available_width(), &mut self.kind, &options)
            && self.kind == Kind::HomeAssistant
            && self.reading.is_none()
        {
            self.read_lights();
        }
        match self.kind {
            Kind::Dmx => manage = self.dmx(ui, devices),
            Kind::HomeAssistant => self.home_assistant(ui),
        }
        self.details(ui);
        self.rest_section(ui);
        manage
    }

    /// The light's name, and what a Home Assistant light can show (LT2,
    /// LT4).
    fn details(&mut self, ui: &mut egui::Ui) {
        section(ui, &t!("lighting-dialog-light"));
        card(ui, |ui| {
            row(ui, &t!("name"), |ui| {
                let response = ui.add(
                    egui::TextEdit::singleline(&mut self.name)
                        .char_limit(MAX_NAME_LEN)
                        .hint_text(t!("lighting-dialog-name-hint"))
                        .desired_width(f32::INFINITY),
                );
                if response.changed() {
                    self.named = !self.name.trim().is_empty();
                }
            });
            if self.kind == Kind::HomeAssistant {
                divider(ui);
                row(ui, &t!("lighting-dialog-abilities"), |ui| {
                    let mut white = self.entity.kelvin.is_some();
                    feature(ui, &mut self.entity.dims, &t!("lighting-dialog-can-dim"));
                    feature(ui, &mut self.entity.color, &t!("lighting-dialog-can-color"));
                    feature(ui, &mut white, &t!("lighting-dialog-can-white"));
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
            }
        });
        if self.kind == Kind::HomeAssistant {
            ui.add_space(6.0);
            explanation(ui, &t!("lighting-dialog-ha-explanation"));
        }
    }

    /// The DMX device the fixture is on, with an action for the devices
    /// (LT18). Returns whether that was clicked.
    fn device_row(&mut self, ui: &mut egui::Ui, devices: &[DmxDevice]) -> bool {
        let mut manage = false;
        row(ui, &t!("lighting-dialog-device"), |ui| {
            let current = self.device(devices).map_or_else(
                || t!("lighting-dialog-pick-device"),
                |device| device.name.clone(),
            );
            ui.add_enabled_ui(!devices.is_empty(), |ui| {
                egui::ComboBox::from_id_salt("light_device")
                    .width(240.0)
                    .truncate()
                    .selected_text(current)
                    .show_ui(ui, |ui| {
                        for device in devices {
                            let on = self.fixture.device == Some(device.id);
                            if ui.selectable_label(on, &device.name).clicked() {
                                self.fixture.device = Some(device.id);
                                self.error = None;
                            }
                        }
                    });
            });
            let label = if devices.is_empty() {
                t!("lighting-dialog-add-device")
            } else {
                t!("lighting-dialog-devices")
            };
            manage = ui
                .add(ToolButton::text(label))
                .on_hover_text(t!("lighting-devices-hint"))
                .clicked();
        });
        manage
    }

    /// The fixture's device, universe, address, and channels (LT3). Returns
    /// whether the DMX devices were asked for.
    fn dmx(&mut self, ui: &mut egui::Ui, devices: &[DmxDevice]) -> bool {
        let mut manage = false;
        section(ui, &t!("lighting-dialog-fixture"));
        card(ui, |ui| {
            manage = self.device_row(ui, devices);
            divider(ui);
            // A USB interface has one universe, so there is none to pick.
            if !self
                .device(devices)
                .is_some_and(|device| device.connection.one_universe())
            {
                row(ui, &t!("lighting-dialog-universe"), |ui| {
                    ui.add(
                        egui::DragValue::new(&mut self.fixture.universe)
                            .range(UNIVERSES)
                            .speed(0.1),
                    )
                    .on_hover_text(t!("lighting-dialog-universe-hint"));
                });
                divider(ui);
            }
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
        manage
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
                        let remove = t!("lighting-dialog-remove-channel");
                        if ui
                            .add_enabled(count > 1, ToolButton::icon(Icon::Cross, remove.clone()))
                            .on_hover_text(remove)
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

    /// The light of the Home Assistant server, picked from a list of those
    /// it has or typed as its entity ID (LT4).
    fn home_assistant(&mut self, ui: &mut egui::Ui) {
        ui.add_space(16.0);
        egui::Sides::new().height(18.0).show(
            ui,
            |ui| {
                ui.label(
                    RichText::new(t!("lighting-dialog-pick").to_uppercase())
                        .size(11.0)
                        .color(theme::text_dim())
                        .strong(),
                );
            },
            |ui| {
                if !self.server.is_set() || matches!(self.reading, Some(Reading::Waiting(_))) {
                    return;
                }
                if link(ui, &t!("lighting-dialog-refresh"))
                    .on_hover_text(t!("lighting-dialog-refresh-hint"))
                    .clicked()
                {
                    self.read_lights();
                }
            },
        );
        ui.add_space(6.0);
        let listed = matches!(&self.reading, Some(Reading::Read(found)) if !found.is_empty());
        let typed = self.typed || !listed;
        // Flush, so the list of lights runs edge to edge with its scroll bar
        // against the card's border; the rest is padded as in other cards.
        let frame = egui::Frame::new()
            .fill(theme::background())
            .stroke(Stroke::new(1.0, theme::border()));
        frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            match &self.reading {
                Some(Reading::Read(found)) if found.is_empty() => {
                    padded(ui, |ui| note_row(ui, &t!("lighting-dialog-none-found")));
                }
                Some(Reading::Read(found)) if !self.typed => {
                    let found = found.clone();
                    self.found_list(ui, &found);
                }
                Some(Reading::Read(_)) | None => {}
                Some(Reading::Waiting(_)) => padded(ui, |ui| {
                    ui.add_space(14.0);
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(
                            RichText::new(t!("lighting-dialog-reading")).color(theme::text_dim()),
                        );
                    });
                    ui.add_space(14.0);
                }),
                Some(Reading::Failed(e)) => {
                    let e = e.clone();
                    padded(ui, |ui| note_row(ui, &e));
                }
            }
            if typed {
                if self.reading.is_some() && !(listed && self.typed) {
                    found_divider(ui);
                }
                padded(ui, |ui| {
                    row(ui, &t!("lighting-dialog-entity"), |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.entity.entity)
                                .hint_text("light.key_light")
                                .desired_width(f32::INFINITY),
                        )
                        .on_hover_text(t!("lighting-dialog-entity-hint"));
                    });
                });
            }
        });
        if listed {
            ui.add_space(6.0);
            let label = if self.typed {
                t!("lighting-dialog-pick-instead")
            } else {
                t!("lighting-dialog-type-instead")
            };
            if link(ui, &label).clicked() {
                self.typed = !self.typed;
            }
        }
    }

    /// The server's lights to pick from, narrowed by a search field when
    /// there are many, the one picked marked.
    fn found_list(&mut self, ui: &mut egui::Ui, found: &[Found]) {
        if found.len() >= SEARCH_FROM {
            padded(ui, |ui| {
                ui.add_space(10.0);
                ui.add(
                    egui::TextEdit::singleline(&mut self.search)
                        .hint_text(t!("lighting-dialog-search-hint"))
                        .desired_width(f32::INFINITY),
                );
                ui.add_space(10.0);
            });
            found_divider(ui);
        }
        let search = self.search.trim().to_lowercase();
        let matching: Vec<&Found> = found
            .iter()
            .filter(|f| {
                search.is_empty()
                    || f.name.to_lowercase().contains(&search)
                    || f.entity.entity.to_lowercase().contains(&search)
            })
            .collect();
        if matching.is_empty() {
            padded(ui, |ui| note_row(ui, &t!("lighting-dialog-no-match")));
            return;
        }
        let mut picked = None;
        ui.scope(|ui| {
            // The list's own scroll bar, solid in the theme's colors so it
            // shows that more lights are below.
            theme::scroll_bars(ui);
            ui.spacing_mut().scroll.bar_inner_margin = 0.0;
            ui.spacing_mut().scroll.bar_outer_margin = 0.0;
            // A handle that shows against the black of the card.
            ui.visuals_mut().widgets.inactive.bg_fill = theme::text_dim().gamma_multiply(0.6);
            egui::ScrollArea::vertical()
                .id_salt("light_found")
                .max_height(FOUND_HEIGHT * FOUND_SHOWN)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for (index, light) in matching.iter().enumerate() {
                        if index > 0 {
                            found_divider(ui);
                        }
                        let on = light.entity.entity == self.entity.entity.trim();
                        if found_row(ui, light, on).clicked() {
                            picked = Some((*light).clone());
                        }
                    }
                });
        });
        if let Some(light) = picked {
            if !self.named {
                self.name = light.name.chars().take(MAX_NAME_LEN).collect();
            }
            self.entity = light.entity;
            self.rest = self.rest.fitted(self.light().abilities());
            self.error = None;
        }
    }

    /// How the light looks in a shot with no keys for it, or whether it is
    /// left as it is (LT6).
    fn rest_section(&mut self, ui: &mut egui::Ui) {
        let abilities = self.light().abilities();
        self.rest = self.rest.fitted(abilities);
        section(ui, &t!("lighting-dialog-without-keys"));
        segmented(
            ui,
            ui.available_width(),
            &mut self.rest_set,
            &[
                (true, t!("lighting-dialog-rest-set")),
                (false, t!("lighting-dialog-rest-leave")),
            ],
        );
        if self.rest_set {
            ui.add_space(8.0);
            card(ui, |ui| {
                ui.add_space(12.0);
                ui.horizontal_top(|ui| {
                    let width = ui.available_width() - REST_SWATCH - 16.0;
                    ui.allocate_ui_with_layout(
                        Vec2::new(width, 0.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(width);
                            look_fields(ui, &mut self.rest, abilities, true);
                        },
                    );
                    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                        glow_swatch(ui, Some(&self.rest), REST_SWATCH);
                    });
                });
                ui.add_space(12.0);
            });
        }
        ui.add_space(6.0);
        let note = if self.rest_set {
            t!("lighting-dialog-rest-set-explanation")
        } else {
            t!("lighting-dialog-rest-leave-explanation")
        };
        explanation(ui, &note);
    }

    /// Cancel and Add, or Save.
    fn footer(
        &mut self,
        ui: &mut egui::Ui,
        devices: &[DmxDevice],
        covered: bool,
    ) -> Option<DialogAction> {
        let mut action = None;
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let label = if self.id == 0 {
                t!("lighting-dialog-add")
            } else {
                t!("project-settings-save")
            };
            let enter = !covered
                && ui.input(|i| i.key_pressed(KeyPress::Enter))
                && !ui.ctx().text_edit_focused();
            if ui.add(primary(&label)).clicked() || enter {
                match self.check(devices) {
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
        Channel::Intensity => t!("lighting-intensity"),
        Channel::IntensityFine => t!("lighting-channel-intensity-fine"),
        Channel::Red => t!("lighting-channel-red"),
        Channel::Green => t!("lighting-channel-green"),
        Channel::Blue => t!("lighting-channel-blue"),
        Channel::White => t!("lighting-channel-white"),
        Channel::Temperature => t!("color-temperature"),
        Channel::Fixed(_) => t!("lighting-channel-fixed"),
    }
}

/// One of the server's lights in the list to pick from: a radio mark, its
/// name over its entity ID, and what it can show at the right.
fn found_row(ui: &mut egui::Ui, light: &Found, on: bool) -> egui::Response {
    let margin = f32::from(crate::project_settings::CARD_MARGIN);
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), FOUND_HEIGHT),
        Sense::click(),
    );
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    response
        .widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, &light.name));
    let painter = ui.painter();
    // From the card's left edge, but clear of the scroll bar at the right.
    let full = rect;
    let rect = rect.shrink2(Vec2::new(margin, 0.0));
    if response.hovered() {
        painter.rect_filled(full, 0.0, ui.visuals().widgets.hovered.weak_bg_fill);
    }
    if on {
        let bar = egui::Rect::from_min_size(full.min, Vec2::new(3.0, full.height()));
        painter.rect_filled(bar, 0.0, theme::brick());
    }
    let mark = Pos2::new(rect.left() + 8.0, rect.center().y);
    let ring = if on {
        theme::brick_hover()
    } else {
        theme::text_dim()
    };
    painter.circle_stroke(mark, 7.0, Stroke::new(1.5, ring));
    if on {
        painter.circle_filled(mark, 3.5, theme::brick_hover());
    }
    let abilities = egui::WidgetText::from(
        RichText::new(abilities_summary(Abilities {
            dims: light.entity.dims,
            color: light.entity.color,
            kelvin: light.entity.kelvin,
        }))
        .size(12.0)
        .color(theme::text_dim()),
    )
    .into_galley(
        ui,
        Some(TextWrapMode::Truncate),
        200.0,
        egui::TextStyle::Body,
    );
    let left = rect.left() + 26.0;
    let text_width = (rect.right() - abilities.size().x - 16.0 - left).max(40.0);
    let name = egui::WidgetText::from(RichText::new(&light.name).color(theme::text())).into_galley(
        ui,
        Some(TextWrapMode::Truncate),
        text_width,
        egui::TextStyle::Body,
    );
    let entity = egui::WidgetText::from(
        RichText::new(&light.entity.entity)
            .size(12.0)
            .color(theme::text_dim()),
    )
    .into_galley(
        ui,
        Some(TextWrapMode::Truncate),
        text_width,
        egui::TextStyle::Body,
    );
    let top = rect.center().y - (name.size().y + entity.size().y + 1.0) / 2.0;
    let below = top + name.size().y + 1.0;
    let painter = ui.painter();
    painter.galley(Pos2::new(left, top), name, theme::text());
    painter.galley(Pos2::new(left, below), entity, theme::text_dim());
    painter.galley(
        Pos2::new(
            rect.right() - abilities.size().x,
            rect.center().y - abilities.size().y / 2.0,
        ),
        abilities,
        theme::text_dim(),
    );
    response
}

/// Size of the box that is checked in a feature's toggle.
const CHECK_SIZE: f32 = 12.0;

/// A feature of a light that is turned on and off: a box that is checked and
/// its name, in a field like the others in its card, so the box starts where
/// the text of those fields does.
fn feature(ui: &mut egui::Ui, on: &mut bool, label: &str) -> egui::Response {
    let padding = ui.spacing().button_padding.x;
    let gap = 6.0;
    let galley = ui.painter().layout_no_wrap(
        label.to_owned(),
        egui::TextStyle::Body.resolve(ui.style()),
        theme::text(),
    );
    let size = Vec2::new(
        padding + CHECK_SIZE + gap + galley.size().x + padding,
        ui.spacing().interact_size.y,
    );
    let (rect, mut response) = ui.allocate_exact_size(size, Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), *on, label)
    });
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let visuals = ui.visuals();
    let fill = if response.hovered() {
        visuals.widgets.hovered.weak_bg_fill
    } else {
        visuals.text_edit_bg_color()
    };
    let painter = ui.painter();
    painter.rect_filled(rect, visuals.widgets.inactive.corner_radius, fill);
    let check = egui::Rect::from_min_size(
        Pos2::new(rect.left() + padding, rect.center().y - CHECK_SIZE / 2.0),
        Vec2::splat(CHECK_SIZE),
    );
    if *on {
        painter.rect_filled(check, 2.0, theme::brick());
        let p = |x: f32, y: f32| check.min + Vec2::new(x, y) * CHECK_SIZE;
        painter.line(
            vec![p(0.22, 0.52), p(0.42, 0.72), p(0.78, 0.3)],
            Stroke::new(1.6, theme::on_brick()),
        );
    } else {
        painter.rect_stroke(
            check,
            2.0,
            Stroke::new(1.0, theme::text_dim()),
            egui::StrokeKind::Inside,
        );
    }
    let text = Pos2::new(check.right() + gap, rect.center().y - galley.size().y / 2.0);
    painter.galley(text, galley, theme::text());
    response
}

/// A line across a flush card, between the server's lights, from the
/// card's left edge to the scroll bar.
fn found_divider(ui: &mut egui::Ui) {
    let rect = ui.available_rect_before_wrap();
    ui.painter().hline(
        rect.left()..=rect.right(),
        rect.top(),
        Stroke::new(1.0, theme::border()),
    );
    ui.add_space(1.0);
}

/// Content of a flush card, padded as the rows of other cards are.
fn padded(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .inner_margin(Margin::symmetric(crate::project_settings::CARD_MARGIN, 0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            content(ui);
        });
}

/// A note in a card where its rows would be, such as why there are none.
fn note_row(ui: &mut egui::Ui, text: &str) {
    ui.add_space(14.0);
    ui.add(egui::Label::new(RichText::new(text).color(theme::text_dim())).wrap());
    ui.add_space(14.0);
}

/// A small action in words, dim until the pointer is over it.
fn link(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let id = ui.next_auto_id();
    let hovered = ui.ctx().read_response(id).is_some_and(|r| r.hovered());
    let color = if hovered {
        theme::text()
    } else {
        theme::text_dim()
    };
    let text = RichText::new(text).size(12.0).color(color).underline();
    ui.add(egui::Label::new(text).sense(Sense::click()))
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A note under a group of settings.
fn explanation(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).size(12.0).color(theme::text_dim()));
}

#[cfg(test)]
mod tests {
    use super::*;
    use brick_project::{Color, MAX_INTENSITY, Rgb};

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
        assert_eq!(red.fitted(dimmer).color, None);
        let bicolor = Abilities {
            dims: true,
            color: false,
            kelvin: Some([2_700, 5_600]),
        };
        let cold = Look {
            intensity: 40.0,
            color: Some(Color::Kelvin(9_000)),
        };
        assert_eq!(cold.fitted(bicolor).color, Some(Color::Kelvin(5_600)));
        let switch = Abilities {
            dims: false,
            color: false,
            kelvin: None,
        };
        assert_eq!(red.fitted(switch).intensity, MAX_INTENSITY);
    }

    #[test]
    fn lights_are_checked_before_they_are_saved() {
        let mut dialog = LightDialog::add(HomeAssistantSettings::default());
        let devices = [DmxDevice {
            id: 1,
            name: "Grid".into(),
            ..DmxDevice::default()
        }];
        dialog.fixture.device = Some(1);
        assert!(dialog.check(&devices).is_err(), "a name is needed");
        dialog.name = "Key".into();
        assert!(dialog.check(&[]).is_err(), "its device is gone");
        assert!(dialog.check(&devices).is_ok());
        dialog.fixture.address = 510;
        assert!(
            dialog.check(&devices).is_err(),
            "four channels from 510 pass 512"
        );
        dialog.kind = Kind::HomeAssistant;
        dialog.entity.entity = "switch.lamp".into();
        assert!(dialog.check(&devices).is_err());
        dialog.entity.entity = "light.lamp".into();
        assert!(dialog.check(&devices).is_ok());
        let light = dialog.light();
        assert!(matches!(light.output, Output::HomeAssistant(_)));
        assert!(light.rest.is_some());
    }
}
