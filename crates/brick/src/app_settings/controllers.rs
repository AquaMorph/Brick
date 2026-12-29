//! Preview physical buttons, learn their inputs and assign Animation commands.
use super::*;
use crate::controllers::{self, Button, Controllers, Pad, Preset};
use crate::keymap::{Command, Group};
use egui::{Stroke, StrokeKind};
use winit::keyboard::KeyCode;

#[derive(Debug, Clone, Default)]
pub(super) struct Editor {
    pad: Pad,
    selected: Option<usize>,
    search: String,
    pub(super) learning: bool,
    error: Option<String>,
    flash: Option<(usize, f64)>,
    reveal: bool,
    pending: Option<Preset>,
}

fn preset_name(preset: Preset) -> String {
    match preset {
        Preset::Capture => t!("controller-capture"),
        Preset::Review => t!("controller-review"),
        Preset::Blank => t!("controller-blank"),
    }
}

fn input_name(config: &Controllers, b: &Button) -> String {
    let code = config.code(b);
    if code == b.code {
        return b.name.into();
    }
    egui_winit::key_from_key_code(code).map_or_else(
        || format!("{code:?}"),
        |k| crate::keymap::key_label(k).into(),
    )
}

impl AppSettingsDialog {
    pub fn controller_preview(&self) -> Option<(&Controllers, bool)> {
        (self.page == Page::Controllers)
            .then_some((&self.keymap.controllers, self.controller.learning))
    }

    /// The battery (F45) and how bright the lights are (F44) of a pad with
    /// Brick's firmware.
    fn linked_pad(&mut self, ui: &mut egui::Ui) {
        // As the pad leaves the factory, until one says.
        let mut percent = self.edited.pad_brightness.unwrap_or(100);
        let title = t!("app-settings-pad-brightness");
        card(ui, |ui| {
            let battery = t!("app-settings-pad-battery");
            let detail = t!("app-settings-pad-battery-detail");
            setting_row(ui, &battery, &detail, BRIGHTNESS_WIDTH, |ui| {
                ui.label(&self.pad_battery);
            });
            ui.separator();
            let detail = t!("app-settings-pad-brightness-detail");
            setting_row(ui, &title, &detail, BRIGHTNESS_WIDTH, |ui| {
                ui.add_sized(
                    [42., 20.],
                    egui::Label::new(RichText::new(format!("{percent}%")).color(theme::text_dim())),
                );
                theme::slider_rail(ui);
                ui.spacing_mut().slider_width = ui.available_width();
                let slider = egui::Slider::new(&mut percent, 0..=100)
                    .show_value(false)
                    .trailing_fill(true);
                let response = ui.add(slider);
                response.widget_info(|| WidgetInfo::slider(true, f64::from(percent), &title));
                if response.changed() {
                    self.edited.pad_brightness = Some(percent);
                }
            });
        });
        ui.add_space(10.);
    }

    pub(super) fn controllers(&mut self, ui: &mut egui::Ui) {
        self.linked_pad(ui);
        let editor = &mut self.controller;
        let config = &mut self.keymap.controllers;
        if let Some((pad, index)) = controllers::preview(ui.ctx()) {
            editor.choose(pad, Some(index));
            editor.flash = Some((index, ui.input(|i| i.time)));
        }
        if let Some(code) = controllers::learned(ui.ctx()) {
            editor.learning = false;
            if code != KeyCode::Escape
                && let Some(index) = editor.selected
            {
                let b = &editor.pad.buttons()[index];
                if let Err(name) = config.learn(b, code) {
                    editor.error = Some(t!("controller-taken", key = name));
                } else {
                    editor.flash = Some((index, ui.input(|i| i.time)));
                }
            }
        }
        let mut pad = editor.pad;
        ui.horizontal(|ui| {
            let status = |on| {
                if on {
                    t!("controller-on")
                } else {
                    t!("controller-off")
                }
            };
            if segmented(
                ui,
                316.,
                &mut pad,
                &[
                    (
                        Pad::Numpad,
                        format!("{}  ·  {}", t!("controller-numpad"), status(config.numpad)),
                    ),
                    (
                        Pad::Macro,
                        format!(
                            "{}  ·  {}",
                            t!("controller-macro"),
                            status(config.macro_pad)
                        ),
                    ),
                ],
            ) {
                editor.choose(pad, None);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let changed = pad.buttons().iter().any(|b| config.changed(b));
                if ui
                    .add_enabled(changed, ToolButton::text(t!("controller-reset-layout")))
                    .on_hover_text(t!("controller-reset"))
                    .clicked()
                {
                    for b in pad.buttons() {
                        config.reset(b);
                    }
                    editor.choose(pad, editor.selected);
                }
                let preset = config.preset(pad);
                egui::ComboBox::from_id_salt("pad_preset")
                    .width(105.)
                    .selected_text(preset_name(preset))
                    .show_ui(ui, |ui| {
                        for option in [Preset::Capture, Preset::Review, Preset::Blank] {
                            if ui
                                .selectable_label(preset == option, preset_name(option))
                                .clicked()
                                && option != preset
                            {
                                editor.choose(pad, editor.selected);
                                if changed {
                                    editor.pending = Some(option);
                                } else {
                                    config.apply(pad, option);
                                }
                            }
                        }
                    });
                explanation(ui, &t!("controller-layout"));
            });
        });
        ui.add_space(10.);
        card(ui, |ui| {
            let (name, detail, enabled) = match pad {
                Pad::Numpad => (
                    t!("controller-numpad"),
                    t!("controller-numpad-detail"),
                    &mut config.numpad,
                ),
                Pad::Macro => (
                    t!("controller-macro"),
                    t!("controller-macro-detail"),
                    &mut config.macro_pad,
                ),
            };
            named_switch_row(
                ui,
                &t!("controller-enable"),
                &format!("{}, {name}", t!("controller-enable")),
                &detail,
                enabled,
            );
        });
        ui.add_space(8.);
        let buttons = pad.buttons();
        let index = *editor.selected.get_or_insert_with(|| {
            buttons
                .iter()
                .position(|b| b.default == Command::Capture)
                .unwrap_or_default()
        });
        let enabled = if pad == Pad::Numpad {
            config.numpad
        } else {
            config.macro_pad
        };
        ui.horizontal(|ui| {
            ui.set_min_height(26.);
            if let Some(preset) = editor.pending {
                explanation(ui, &t!("controller-replace", layout = preset_name(preset)));
                if ui.button(t!("controller-apply")).clicked() {
                    config.apply(pad, preset);
                    editor.choose(pad, Some(index));
                }
                if ui.button(t!("controller-cancel")).clicked() {
                    editor.pending = None;
                }
            } else if editor.learning {
                ui.label(RichText::new(t!("controller-listen")).color(theme::brick_hover()));
                if ui.button(t!("controller-cancel")).clicked() {
                    editor.learning = false;
                }
            } else if let Some(error) = &editor.error {
                explanation(ui, error);
            } else if !enabled
                && (buttons.iter().any(|b| config.changed(b))
                    || editor.flash.is_some()
                    || config.preset(pad) != Preset::Capture)
            {
                explanation(ui, &t!("controller-disabled"));
                if ui.button(t!("controller-turn-on")).clicked() {
                    match pad {
                        Pad::Numpad => config.numpad = true,
                        Pad::Macro => config.macro_pad = true,
                    }
                }
            } else {
                explanation(ui, &t!("controller-select"));
            }
        });
        ui.add_space(6.);
        ui.horizontal_top(|ui| {
            editor.diagram(ui, config, index);
            ui.add_space(8.);
            ui.vertical(|ui| {
                let b = &buttons[editor.selected.unwrap_or(index)];
                editor.picker(ui, config, b);
            });
        });
        let b = &buttons[editor.selected.unwrap_or(index)];
        let conflicts: Vec<_> = buttons
            .iter()
            .filter_map(|key| Some((key, controllers::conflict(&self.keymap, key)?)))
            .collect();
        if !conflicts.is_empty() {
            ui.add_space(6.);
            let describe = |(key, cmd): &(&Button, Command)| {
                t!(
                    "controller-conflict",
                    key = if pad == Pad::Numpad && self.keymap.controllers.code(key) == key.code {
                        format!("{} {}", t!("controller-numpad"), key.name)
                    } else {
                        input_name(&self.keymap.controllers, key)
                    },
                    command = cmd.label()
                )
            };
            let text = conflicts
                .iter()
                .find(|(key, _)| key.code == b.code)
                .map_or_else(
                    || t!("controller-conflicts", count = conflicts.len()),
                    describe,
                );
            ui.label(RichText::new(text).size(12.).color(theme::text_dim()))
                .on_hover_text(
                    conflicts
                        .iter()
                        .map(describe)
                        .collect::<Vec<_>>()
                        .join("\n"),
                );
        }
    }
}

impl Editor {
    fn choose(&mut self, pad: Pad, index: Option<usize>) {
        *self = Self {
            pad,
            selected: index,
            reveal: true,
            ..Default::default()
        };
    }

    fn diagram(&mut self, ui: &mut egui::Ui, config: &Controllers, selected: usize) {
        let buttons = self.pad.buttons();
        let now = ui.input(|i| i.time);
        let (area, _) = ui.allocate_exact_size(Vec2::new(366., 324.), Sense::hover());
        let numpad = self.pad == Pad::Numpad;
        if numpad {
            ui.painter().text(
                area.min + Vec2::new(43.5, 30.),
                Align2::CENTER_CENTER,
                t!("controller-num-lock"),
                FontId::proportional(12.),
                theme::text_dim(),
            );
        }
        for (index, b) in buttons.iter().enumerate() {
            // The plus and Enter keys span two rows, zero spans two columns.
            let slot = if numpad {
                [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 12, 13, 14, 15, 16, 18][index]
            } else {
                index
            };
            let pos = area.min + Vec2::new((slot % 4) as f32 * 93., (slot / 4) as f32 * 66.);
            let size = Vec2::new(
                if numpad && slot == 16 { 180. } else { 87. },
                if numpad && matches!(slot, 7 | 15) {
                    126.
                } else {
                    60.
                },
            );
            let rect = Rect::from_min_size(pos, size);
            let response = ui.interact(rect, ui.scope_id().with(b.name), Sense::click());
            if response.clicked() {
                self.choose(self.pad, Some(index));
            }
            let name = input_name(config, b);
            let command = config.get(b);
            let full = command.map_or_else(|| t!("controller-unassigned"), Command::label);
            let active = index == selected;
            response.widget_info(|| {
                WidgetInfo::selected(Role::Button, true, active, format!("{name}  {full}"))
            });
            let down =
                controllers::held(ui.ctx(), config.code(b)) || response.is_pointer_button_down_on();
            let glow = self
                .flash
                .filter(|(i, _)| *i == index)
                .map_or(0., |(_, at)| (1. - (now - at) / 0.55).clamp(0., 1.) as f32);
            if glow > 0. {
                ui.ctx().request_repaint();
            }
            let face = rect.translate(Vec2::new(0., if down { 2. } else { 0. }));
            paint_key(ui, face, &name, command, active, response.hovered());
            let painter = ui.painter();
            if response.has_focus() || down || glow > 0. {
                let strength = if response.has_focus() || down {
                    1.
                } else {
                    glow
                };
                painter.rect_stroke(
                    face.expand(1.),
                    6.,
                    Stroke::new(2., theme::text().gamma_multiply(strength)),
                    StrokeKind::Outside,
                );
            }
            if config.changed(b) {
                painter.circle_filled(
                    face.right_top() + Vec2::new(-8., 8.),
                    3.,
                    if active {
                        theme::on_brick()
                    } else {
                        theme::brick_hover()
                    },
                );
            }
            if matches!(
                command,
                Some(Command::Capture | Command::CaptureFrames(_) | Command::CaptureCustom)
            ) {
                painter.rect_filled(
                    Rect::from_center_size(
                        face.center_bottom() - Vec2::new(0., 5.),
                        Vec2::new(22., 2.),
                    ),
                    1.,
                    if active {
                        theme::on_brick()
                    } else {
                        theme::brick_hover()
                    },
                );
            }
            response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(full);
        }
    }

    fn picker(&mut self, ui: &mut egui::Ui, config: &mut Controllers, b: &Button) {
        let mut selected = config.get(b);
        card(ui, |ui| {
            ui.add_space(6.);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(t!("controller-assignment", key = input_name(config, b)))
                        .strong()
                        .size(15.),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add_enabled(
                            config.changed(b),
                            ToolButton::text(t!("controller-reset-key")),
                        )
                        .clicked()
                    {
                        config.reset(b);
                        selected = config.get(b);
                        self.choose(self.pad, self.selected);
                    }
                });
            });
            ui.horizontal(|ui| {
                if ui
                    .add(ToolButton::text(t!("controller-learn")))
                    .on_hover_text(t!("controller-learn-help"))
                    .clicked()
                {
                    self.choose(self.pad, self.selected);
                    self.learning = true;
                }
                let label = selected.map_or_else(|| t!("controller-unassigned"), Command::label);
                let (arrow, _) = ui.allocate_exact_size(Vec2::splat(12.), Sense::hover());
                ui.painter().arrow(
                    arrow.left_center(),
                    Vec2::new(12., 0.),
                    Stroke::new(1.2, theme::text_dim()),
                );
                ui.add(egui::Label::new(RichText::new(&label).size(12.)).truncate())
                    .on_hover_text(label);
            });
            ui.add_space(6.);
            let id = ui.make_persistent_id("pad_search");
            let enter = ui.memory(|m| m.has_focus(id))
                && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Enter));
            let response = ui.add(
                egui::TextEdit::singleline(&mut self.search)
                    .id(id)
                    .hint_text(t!("controller-search"))
                    .desired_width(f32::INFINITY),
            );
            if response.gained_focus() {
                self.learning = false;
                self.error = None;
            }
            if response.changed() {
                self.reveal = self.search.is_empty();
            }
            ui.add_space(6.);
            let query = self.search.trim().to_lowercase();
            let mut options: Vec<_> = Command::ALL
                .into_iter()
                .filter(|c| c.group() == Group::Animation)
                .map(Some)
                .collect();
            options.sort_by_key(|c| category(*c));
            options.insert(0, None);
            let mut assign = None;
            egui::ScrollArea::vertical()
                .id_salt(("pad_commands", b.name, &query))
                .max_height(221.)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.;
                    let mut group = 0;
                    let mut found = false;
                    for command in options {
                        let label =
                            command.map_or_else(|| t!("controller-unassigned"), Command::label);
                        if !label.to_lowercase().contains(&query)
                            && !short_label(command)
                                .to_lowercase()
                                .contains(query.trim_end_matches('…'))
                        {
                            continue;
                        }
                        if enter && !found && !query.is_empty() {
                            assign = Some(command);
                        }
                        found = true;
                        let next = category(command);
                        if next != group && query.is_empty() {
                            group = next;
                            ui.add_space(4.);
                            explanation(
                                ui,
                                &match group {
                                    1 => t!("controller-capture"),
                                    2 => t!("controller-playback"),
                                    3 => t!("controller-view"),
                                    4 => t!("controller-edit"),
                                    _ => t!("controller-series"),
                                }
                                .to_uppercase(),
                            );
                        }
                        let row = ui
                            .add(
                                egui::Button::selectable(command == selected, &label)
                                    .min_size(Vec2::new(ui.available_width(), 26.))
                                    .truncate(),
                            )
                            .on_hover_text(label);
                        if self.reveal && selected == command {
                            row.scroll_to_me(Some(Align::Center));
                        }
                        if row.clicked() {
                            assign = Some(command);
                        }
                    }
                    if !found {
                        explanation(ui, &t!("controller-no-results"));
                    }
                });
            self.reveal = false;
            if let Some(command) = assign {
                selected = command;
                self.choose(self.pad, self.selected);
                response.surrender_focus();
            }
            ui.add_space(6.);
        });
        if selected != config.get(b) {
            config.set(b, selected);
        }
    }
}

fn category(command: Option<Command>) -> u8 {
    use Command::*;
    match command {
        None => 0,
        Some(Capture | CaptureCustom) => 1,
        Some(
            PlayStop | Previous | Next | First | Last | Live | Loop | LastFrames | MoreLastFrames
            | FewerLastFrames | Mute | HighRes,
        ) => 2,
        Some(Remove | RemovePrevious | Replace | LongerHold | ShorterHold | Undo | Redo) => 4,
        Some(CaptureFrames(_)) => 5,
        _ => 3,
    }
}
fn paint_key(
    ui: &egui::Ui,
    rect: Rect,
    name: &str,
    command: Option<Command>,
    selected: bool,
    lit: bool,
) {
    let painter = ui.painter();
    let (fill, ink, caption) = if selected {
        (theme::brick(), theme::on_brick(), theme::on_brick())
    } else {
        (
            if lit {
                theme::surface()
            } else {
                theme::background()
            },
            theme::text(),
            theme::text_dim(),
        )
    };
    painter.rect_filled(rect, 6., theme::border());
    let face = rect
        .shrink2(Vec2::new(0., 1.))
        .translate(Vec2::new(0., -1.));
    painter.rect(
        face,
        6.,
        fill,
        Stroke::new(
            1.,
            if lit || selected {
                theme::brick_hover()
            } else {
                theme::border()
            },
        ),
        StrokeKind::Inside,
    );
    painter.text(
        face.center() - Vec2::new(0., 10.),
        Align2::CENTER_CENTER,
        name,
        FontId::proportional(18.),
        ink,
    );
    let label = short_label(command);
    let mut job =
        egui::text::LayoutJob::simple_singleline(label, FontId::proportional(11.5), caption);
    job.wrap = egui::text::TextWrapping::truncate_at_width(face.width() - 8.);
    let galley = painter.layout_job(job);
    painter.galley(
        face.center() + Vec2::new(-galley.size().x / 2., 4.),
        galley,
        caption,
    );
}

fn short_label(command: Option<Command>) -> String {
    match command {
        None => "—".into(),
        Some(Command::Capture) => t!("controller-capture"),
        Some(Command::CaptureCustom) => t!("controller-count"),
        Some(Command::CaptureFrames(n)) => t!("controller-multi", count = n),
        Some(Command::Loop) => t!("controller-loop"),
        Some(Command::Live) => t!("controller-live"),
        Some(Command::Mute) => t!("mute"),
        Some(Command::Guides) => t!("guides"),
        Some(Command::Overlay) => t!("controller-overlay"),
        Some(Command::XSheet) => t!("controller-xsheet"),
        Some(Command::Previous) => t!("controller-previous"),
        Some(Command::Next) => t!("controller-next"),
        Some(c) => c.label(),
    }
}
