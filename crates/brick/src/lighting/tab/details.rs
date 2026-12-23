//! The Lighting tab's details at the right: the live view, and under it the
//! selected light and its look at the playhead, the selected key, or the keys
//! selected together (LT7, LT8, LT14).

use super::*;

/// The most of the details' height the live view takes.
pub(super) const PREVIEW_SHARE: f32 = 0.42;

/// What every light of `lights` can show between them: dimming or a color
/// where any can, and every color temperature any takes.
pub(super) fn combined(lights: impl Iterator<Item = Abilities>) -> Abilities {
    lights.fold(
        Abilities {
            dims: false,
            color: false,
            kelvin: None,
        },
        |all, one| Abilities {
            dims: all.dims || one.dims,
            color: all.color || one.color,
            kelvin: match (all.kelvin, one.kelvin) {
                (Some([a, b]), Some([c, d])) => Some([a.min(c), b.max(d)]),
                (a, b) => a.or(b),
            },
        },
    )
}

impl LightingTab {
    /// Live view above the selected light and its key at the playhead, or
    /// the selected keys (LT7, LT8, LT14).
    pub(super) fn details(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        cameras: &mut Cameras,
        server: &HomeAssistantSettings,
        lighting: &ShotLighting,
        changes: &mut Vec<Change>,
    ) {
        self.preview(ui, cameras);
        ui.add_space(10.0);
        ui.separator();
        ui.add_space(6.0);

        let Some(light) = self.selected.and_then(|id| project.light(id)).cloned() else {
            ui.label(dim(if project.lights().is_empty() {
                t!("lighting-add-hint")
            } else {
                t!("lighting-select-hint")
            }));
            return;
        };
        theme::scroll_panel(ui, |ui| {
            if self.locked.contains(&light.id) {
                ui.label(dim(t!("lighting-locked")));
                ui.disable();
            }
            self.light_details(ui, project, &light, lighting, server, changes);
            ui.add_space(18.0);
            if self.picked.len() > 1 {
                self.keys_details(ui, project, lighting, changes);
            } else {
                self.key_details(ui, &light, lighting, changes);
            }
        });
    }

    /// Live view, so the set can be watched as the lights change (LT8).
    pub(super) fn preview(&self, ui: &mut egui::Ui, cameras: &mut Cameras) {
        let ctx = ui.ctx().clone();
        let texture = cameras.live_texture(&ctx).cloned();
        let aspect = texture
            .as_ref()
            .map_or(3.0 / 2.0, eframe::egui::TextureHandle::aspect_ratio);
        let size = preview_size(
            ui.available_width(),
            aspect,
            ui.available_height() * PREVIEW_SHARE,
        );
        let (area, _) = ui.allocate_exact_size(size, Sense::hover());
        let painter = ui.painter_at(area);
        painter.rect_filled(area, 0.0, theme::surface());
        match &texture {
            Some(texture) => {
                let frame = fit(area, texture.aspect_ratio());
                painter.image(
                    texture.id(),
                    frame,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
                theme::live_border(&painter, frame);
            }
            None => {
                let text = match cameras.connection() {
                    Connection::None => t!("no-camera-connected"),
                    Connection::Lost(info, _) => t!("cine-live-lost", name = info.name.as_str()),
                    Connection::Connecting(_) | Connection::Connected(_) => {
                        t!("lighting-camera-starting")
                    }
                };
                painter.text(
                    area.center(),
                    Align2::CENTER_CENTER,
                    text,
                    FontId::proportional(13.0),
                    theme::text_dim(),
                );
            }
        }
    }

    /// The selected light: a swatch glowing as it looks at the playhead, its
    /// name, how it is reached and what it can do, with buttons to key it
    /// at the playhead, change it, and remove it (LT2, LT7).
    pub(super) fn light_details(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        light: &Light,
        lighting: &ShotLighting,
        server: &HomeAssistantSettings,
        changes: &mut Vec<Change>,
    ) {
        let frame = u32::try_from(self.timeline.playhead + 1).unwrap_or(1);
        let look = lighting.look(light.id, frame).or(light.rest);
        let buttons = 3.0 * BUTTON_HEIGHT + 2.0 * ui.spacing().item_spacing.x;
        ui.horizontal_top(|ui| {
            glow_swatch(ui, look.as_ref(), HEADER_SWATCH);
            ui.add_space(4.0);
            let width = (ui.available_width() - buttons - 8.0).max(80.0);
            ui.allocate_ui_with_layout(
                Vec2::new(width, HEADER_SWATCH),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_width(width);
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.add(
                        egui::Label::new(RichText::new(&light.name).strong().size(19.0)).truncate(),
                    );
                    let (protocol, place) = output_parts(light, project.dmx_devices());
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        badge(ui, &protocol);
                        ui.add(egui::Label::new(dim(place).size(12.0)).truncate());
                    })
                    .response
                    .on_hover_text(output_summary(light, project.dmx_devices()));
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                        for (part, dot) in abilities_parts(light.abilities(), look.as_ref()) {
                            chip(ui, &part, dot);
                        }
                    });
                },
            );
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                let remove = t!("lighting-remove-light");
                if ui
                    .add(ToolButton::icon(Icon::Trash, remove))
                    .on_hover_text(t!("lighting-remove-light-hint"))
                    .clicked()
                {
                    self.removing = Some(light.id);
                }
                let edit = t!("lighting-edit-light");
                if ui
                    .add(ToolButton::icon(Icon::Pencil, edit.clone()))
                    .on_hover_text(format!("{edit}\n{}", t!("lighting-edit-light-hint")))
                    .clicked()
                {
                    self.dialog = Some(LightDialog::edit(light, server.clone()));
                }
                let add = t!("add-key");
                if ui
                    .add_enabled(
                        lighting.key(light.id, frame).is_none(),
                        ToolButton::icon(Icon::Keyframe, add.clone()),
                    )
                    .on_hover_text(keymap::hint(
                        ui.ctx(),
                        Command::LightingAddKey,
                        format!("{add}\n{}", t!("lighting-add-key-hint")),
                    ))
                    .on_disabled_hover_text(t!("lighting-add-key-keyed"))
                    .clicked()
                {
                    changes.push(self.new_key(light, lighting));
                }
            });
        });
    }

    /// A toggle beside a key's heading that shows or hides the stops,
    /// whites, and gels in its card.
    pub(super) fn presets_button(&mut self, ui: &mut egui::Ui) {
        let shown = !self.presets_hidden;
        let (name, hint) = if shown {
            (
                t!("lighting-presets-hide"),
                t!("lighting-presets-hide-hint"),
            )
        } else {
            (
                t!("lighting-presets-show"),
                t!("lighting-presets-show-hint"),
            )
        };
        if ui
            .add(ToolButton::icon(Icon::Tiles, name.clone()).toggle(shown))
            .on_hover_text(format!("{name}\n{hint}"))
            .clicked()
        {
            self.presets_hidden = shown;
        }
    }

    /// The selected key’s frame, intensity and color, or the light at
    /// the playhead when no key is selected (LT6, LT7).
    pub(super) fn key_details(
        &mut self,
        ui: &mut egui::Ui,
        light: &Light,
        lighting: &ShotLighting,
        changes: &mut Vec<Change>,
    ) {
        let abilities = light.abilities();
        let selected = self
            .key
            .and_then(|frame| lighting.key(light.id, frame))
            .copied();
        let Some(key) = selected else {
            self.playhead_details(ui, light, lighting);
            return;
        };

        // The key's frame sits beside its heading, as what names the key.
        let mut edited = key;
        ui.horizontal(|ui| {
            ui.set_min_height(BUTTON_HEIGHT);
            ui.label(section_title(&t!("key-section")));
            ui.add_space(4.0);
            ui.add_sized(
                [VALUE_WIDTH + 20.0, VALUE_HEIGHT],
                egui::DragValue::new(&mut edited.frame)
                    .range(FRAMES)
                    .speed(0.2)
                    .prefix(format!("{} ", t!("lighting-frame"))),
            )
            .on_hover_text(t!("lighting-frame-hint"));
            self.presets_button(ui);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.remove_button(ui, vec![(light.id, key.frame)], changes);
            });
        });
        ui.add_space(4.0);
        look_card(ui, |ui| {
            look_fields(ui, &mut edited.look, abilities, !self.presets_hidden);
        });

        self.edit_key(lighting, light.id, key, edited);
    }

    /// Holds a light's selected `key` as `edited` in its details, keeping
    /// it selected. It stays on its frame rather than land on another of
    /// the light's keys (LT7).
    pub(super) fn edit_key(
        &mut self,
        lighting: &ShotLighting,
        light: u32,
        key: Key,
        mut edited: Key,
    ) {
        if edited.frame != key.frame && lighting.key(light, edited.frame).is_some() {
            edited.frame = key.frame;
        }
        if edited != key {
            self.hold(light, key.frame, edited);
            self.picked.remove(&(light, key.frame));
            self.picked.insert((light, edited.frame));
            self.key = Some(edited.frame);
        }
    }

    /// The selected light as it looks at the playhead, without a key
    /// selected: the same intensity and color as a key's, so they are
    /// always at hand, and changing them keys the light on the playhead's
    /// frame, or changes its key there (LT7).
    pub(super) fn playhead_details(
        &mut self,
        ui: &mut egui::Ui,
        light: &Light,
        lighting: &ShotLighting,
    ) {
        let abilities = light.abilities();
        let frame = self.playhead_frame();
        let keyed = lighting.key(light.id, frame).copied();
        let look = keyed
            .map(|key| key.look)
            .or_else(|| lighting.look(light.id, frame))
            .unwrap_or_else(|| light.first_look())
            .fitted(abilities);
        ui.horizontal(|ui| {
            ui.set_min_height(BUTTON_HEIGHT);
            ui.label(section_title(&t!("lighting-playhead-section")));
            ui.add_space(4.0);
            ui.label(dim(format!("{} {frame}", t!("lighting-frame"))));
            self.presets_button(ui);
        });
        ui.add_space(4.0);
        let mut edited = look;
        look_card(ui, |ui| {
            look_fields(ui, &mut edited, abilities, !self.presets_hidden);
        });
        // A change keys the frame, held until let go as a key's change is,
        // and selects the key so its card shows from now on.
        if edited != look {
            self.held = vec![Held {
                light: light.id,
                from: frame,
                key: Key {
                    frame,
                    look: edited,
                    fade: keyed.map_or(Fade::default(), |key| key.fade),
                },
            }];
            self.select_only(light.id, frame);
        }
    }

    /// Several keys selected (LT14): how many, of how many lights, with an
    /// action to remove them, and a look that changes every one
    /// of them. Only what is changed is given to each, so changing the
    /// intensity keeps each key's color, as each key's light can show it.
    pub(super) fn keys_details(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        lighting: &ShotLighting,
        changes: &mut Vec<Change>,
    ) {
        let keys = self.picked_keys(lighting);
        let Some(template) = self.template_key(&keys) else {
            return;
        };
        let lights: BTreeSet<u32> = keys.iter().map(|(l, _)| *l).collect();
        let abilities = combined(
            lights
                .iter()
                .filter_map(|id| project.light(*id))
                .map(Light::abilities),
        );
        ui.horizontal(|ui| {
            ui.set_min_height(BUTTON_HEIGHT);
            ui.label(section_title(&t!(
                "lighting-keys-section",
                count = keys.len(),
                lights = lights.len()
            )));
            ui.add_space(4.0);
            self.presets_button(ui);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let ids = keys.iter().map(|(l, k)| (*l, k.frame)).collect();
                self.remove_button(ui, ids, changes);
            });
        });
        ui.add_space(4.0);
        let base = Look {
            color: template
                .look
                .color
                .or_else(|| brick_project::default_look(abilities).color),
            ..template.look
        }
        .fitted(abilities);
        let mut look = base;
        details_card(ui, |ui| {
            ui.label(dim(t!("lighting-keys-hint")).size(12.0));
            ui.add_space(FIELD_GAP);
            look_fields(ui, &mut look, abilities, !self.presets_hidden);
        });
        let intensity = look.intensity != base.intensity;
        let color = look.color != base.color;
        if !(intensity || color) {
            return;
        }
        self.held = keys
            .iter()
            .map(|&(light, key)| {
                let mut edited = key;
                if intensity {
                    edited.look.intensity = look.intensity;
                }
                if color {
                    edited.look.color = look.color;
                }
                if let Some(light) = project.light(light) {
                    edited.look = edited.look.fitted(light.abilities());
                }
                let from = self
                    .held
                    .iter()
                    .find(|held| held.light == light && held.key.frame == key.frame)
                    .map_or(key.frame, |held| held.from);
                Held {
                    light,
                    from,
                    key: edited,
                }
            })
            .collect();
    }

    /// The button removing `keys`, naming its shortcut.
    pub(super) fn remove_button(
        &self,
        ui: &mut egui::Ui,
        keys: Vec<KeyId>,
        changes: &mut Vec<Change>,
    ) {
        let remove = if keys.len() > 1 {
            t!("lighting-remove-keys")
        } else {
            t!("remove-key")
        };
        let hint = keymap::hint(
            ui.ctx(),
            Command::LightingRemove,
            t!("lighting-remove-key-hint"),
        );
        if ui
            .add(ToolButton::icon(Icon::Trash, remove.clone()))
            .on_hover_text(format!("{remove}\n{hint}"))
            .clicked()
        {
            changes.push(Change::Keys {
                remove: keys,
                put: Vec::new(),
            });
        }
    }
}
/// The device a fixture is on, or `None` when it has none.
fn device_of<'a>(fixture: &Fixture, devices: &'a [DmxDevice]) -> Option<&'a DmxDevice> {
    devices.iter().find(|d| Some(d.id) == fixture.device)
}

/// The name of a fixture's device, or that it has none, and its universe
/// there.
fn device_place(fixture: &Fixture, devices: &[DmxDevice]) -> (String, u16) {
    match device_of(fixture, devices) {
        Some(device) => (device.name.clone(), device.connection.universe(fixture)),
        None => (t!("lighting-no-device"), fixture.universe),
    }
}

/// How a light is reached, in full (LT3, LT4).
pub fn output_summary(light: &Light, devices: &[DmxDevice]) -> String {
    match &light.output {
        Output::Dmx(fixture) => {
            let (device, universe) = device_place(fixture, devices);
            t!(
                "lighting-dmx-summary",
                device = device,
                universe = universe,
                first = fixture.address,
                last = fixture.last_address()
            )
        }
        Output::HomeAssistant(entity) => {
            t!("lighting-ha-summary", entity = entity.entity.as_str())
        }
    }
}

/// How a light is reached, as a badge naming the protocol and where on it
/// the light is.
pub(super) fn output_parts(light: &Light, devices: &[DmxDevice]) -> (String, String) {
    match &light.output {
        Output::Dmx(fixture) => {
            let (device, universe) = device_place(fixture, devices);
            (
                t!("dmx"),
                t!(
                    "lighting-dmx-place",
                    device = device,
                    universe = universe,
                    first = fixture.address,
                    last = fixture.last_address()
                ),
            )
        }
        Output::HomeAssistant(entity) => (t!("lighting-ha-badge"), entity.entity.clone()),
    }
}

/// How a light is reached, short enough for its lane's header.
pub(super) fn output_short(light: &Light, devices: &[DmxDevice]) -> String {
    match &light.output {
        Output::Dmx(fixture) if device_of(fixture, devices).is_none() => t!("lighting-no-device"),
        Output::Dmx(fixture) => t!(
            "lighting-dmx-short",
            universe = device_place(fixture, devices).1,
            first = fixture.address,
            last = fixture.last_address()
        ),
        Output::HomeAssistant(entity) => entity.entity.clone(),
    }
}

/// What a light can show, in words (LT6).
pub fn abilities_summary(abilities: Abilities) -> String {
    let parts: Vec<String> = abilities_parts(abilities, None)
        .into_iter()
        .map(|(part, _)| part)
        .collect();
    parts.join(" · ")
}

/// What a light can show, a few words for each thing (LT6), each with the
/// colors of the dot its chip leads with: the color `look` has for Color,
/// and the ends of the range for color temperature.
pub(super) fn abilities_parts(
    abilities: Abilities,
    look: Option<&Look>,
) -> Vec<(String, [Color32; 2])> {
    let white = color32(Color::Kelvin(3_200).rgb());
    let mut parts = vec![if abilities.dims {
        (t!("lighting-dims"), [white; 2])
    } else {
        (t!("lighting-on-off"), [white; 2])
    }];
    if abilities.color {
        let color = match look.and_then(|look| look.color) {
            Some(color @ Color::Rgb(_)) => color32(color.rgb()),
            _ => white,
        };
        parts.push((t!("lighting-color"), [color; 2]));
    }
    if let Some([warm, cool]) = abilities.kelvin {
        let ends = [warm, cool].map(|kelvin| color32(Color::Kelvin(kelvin).rgb()));
        parts.push((t!("lighting-kelvin-range", warm = warm, cool = cool), ends));
    }
    parts
}

/// Size of the glowing swatch beside the selected light's name.
pub(super) const HEADER_SWATCH: f32 = 44.0;

/// A flat bordered card around a group of the details' fields.
pub(crate) fn details_card(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(theme::background())
        .stroke(Stroke::new(1.0, theme::border()))
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            content(ui);
        });
}

/// The card of a key's or the playhead's intensity and color, under one id
/// whichever it is, so a slider dragged on the playhead keeps being dragged
/// once its change has keyed the frame.
pub(super) fn look_card(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui)) {
    let id = ui.make_persistent_id("look_card");
    ui.scope_builder(egui::UiBuilder::new().scope_id(id), |ui| {
        details_card(ui, content);
    });
}

/// The fades offered by name, `current` marked where there is one, and
/// Reverse, as a menu's buttons. Returns the one picked.
pub(super) fn fade_picks(ui: &mut egui::Ui, current: Option<Fade>) -> Option<FadePick> {
    let mut picked = None;
    for fade in Fade::NAMED {
        let (name, hint) = fade_label(fade);
        let button = egui::Button::selectable(current == Some(fade), name);
        if ui.add(button).on_hover_text(hint).clicked() {
            picked = Some(FadePick::To(fade));
        }
    }
    ui.separator();
    if ui
        .button(t!("lighting-fade-reverse"))
        .on_hover_text(t!("lighting-fade-reverse-hint"))
        .clicked()
    {
        picked = Some(FadePick::Reverse);
    }
    if picked.is_some() {
        ui.close();
    }
    picked
}

/// A small heading in capitals, as the other tabs' panels have.
pub(super) fn section_title(text: &str) -> RichText {
    crate::direct::section_title(text)
}

/// A small bordered tag, for something a light can do, led by a dot of
/// `dot`'s colors, its left half the first and its right the second. In a
/// wrapped row it starts another when it does not fit, never breaking its
/// text.
pub(super) fn chip(ui: &mut egui::Ui, text: &str, dot: [Color32; 2]) {
    let label = egui::WidgetText::from(dim(text).size(11.0)).into_galley(
        ui,
        Some(egui::TextWrapMode::Extend),
        f32::INFINITY,
        egui::TextStyle::Body,
    );
    // The label, the dot and the gap after it, and the margins and border.
    let width = label.size().x + CHIP_DOT + 5.0 + 2.0 * 7.0;
    if ui.layout().main_wrap() && width > ui.available_size_before_wrap().x {
        ui.end_row();
    }
    egui::Frame::new()
        .stroke(Stroke::new(1.0, theme::border()))
        .inner_margin(egui::Margin::symmetric(6, 1))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            let (rect, _) =
                ui.allocate_exact_size(Vec2::new(CHIP_DOT, label.size().y), Sense::hover());
            let center = rect.center();
            let radius = CHIP_DOT / 2.0;
            if dot[0] == dot[1] {
                ui.painter().circle_filled(center, radius, dot[0]);
            } else {
                for (color, side) in dot.into_iter().zip([-1.0, 1.0]) {
                    let half: Vec<Pos2> = (0..=12)
                        .map(|i| {
                            let turn = i as f32 / 12.0 * std::f32::consts::PI;
                            center + Vec2::new(side * turn.sin(), -turn.cos()) * radius
                        })
                        .collect();
                    ui.painter()
                        .add(Shape::convex_polygon(half, color, Stroke::NONE));
                }
            }
            ui.add(egui::Label::new(label).extend());
        });
}

/// Width of the dot leading an ability's chip.
pub(super) const CHIP_DOT: f32 = 7.0;

/// A small bordered tag naming the protocol a light is reached by.
pub(crate) fn badge(ui: &mut egui::Ui, text: &str) {
    egui::Frame::new()
        .stroke(Stroke::new(1.0, theme::border()))
        .inner_margin(egui::Margin::symmetric(4, 0))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(10.0).strong().color(theme::text()));
        });
}
