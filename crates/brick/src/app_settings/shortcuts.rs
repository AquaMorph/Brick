//! The Shortcuts page of the Settings dialog: each command's shortcuts as
//! chips, and recording a new one as it is pressed (K3).

use eframe::egui::{
    self, Align, CornerRadius, FontId, Key, Layout, Margin, Pos2, Rect, RichText, Sense, Stroke,
    Vec2,
};

use crate::keymap::{Command, Group, Keymap, MAX_SHORTCUTS, Shortcut, is_modifier};
use crate::project_settings::{CARD_MARGIN, card, divider};
use crate::theme;

use super::{AppSettingsDialog, RESET_WIDTH, ROW_HEIGHT, explanation};

/// Width of a command's name in the shortcut list.
const COMMAND_WIDTH: f32 = 220.0;
/// Height of a shortcut chip.
const CHIP_HEIGHT: f32 = 24.0;

/// A command waiting for a shortcut to be pressed (K3).
#[derive(Debug, Clone)]
pub(super) struct Recording {
    command: Command,
    /// Every key pressed so far, with the modifiers held at the last press.
    pressed: Option<Shortcut>,
    /// The keys still held down, by their place on the keyboard.
    down: Vec<Key>,
}

/// A small flat button in the shortcut list (U1).
enum Chip {
    /// A shortcut, with a mark that removes it, lit while hovered.
    Shortcut(String),
    /// The action that records another shortcut.
    Add(String),
    /// Waiting for keys, filled brick red (U2).
    Recording(String),
}

impl Chip {
    fn show(self, ui: &mut egui::Ui) -> egui::Response {
        let font = FontId::proportional(13.0);
        let (text, remove) = match &self {
            Chip::Shortcut(text) => (text.as_str(), true),
            Chip::Add(text) | Chip::Recording(text) => (text.as_str(), false),
        };
        let galley = ui
            .painter()
            .layout_no_wrap(text.to_owned(), font, theme::text());
        let padding = 9.0;
        let mark = if remove { 14.0 } else { 0.0 };
        let size = Vec2::new(galley.size().x + 2.0 * padding + mark, CHIP_HEIGHT);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        let hovered = response.hovered();
        let (fill, stroke, color) = match self {
            Chip::Shortcut(_) => (
                theme::surface(),
                if hovered {
                    theme::brick_hover()
                } else {
                    theme::border()
                },
                theme::text(),
            ),
            Chip::Add(_) => (
                if hovered {
                    theme::surface()
                } else {
                    egui::Color32::TRANSPARENT
                },
                theme::border(),
                if hovered {
                    theme::text()
                } else {
                    theme::text_dim()
                },
            ),
            Chip::Recording(_) => (theme::brick(), theme::brick(), theme::on_brick()),
        };
        let painter = ui.painter();
        let radius = CornerRadius::same(3);
        painter.rect(
            rect,
            radius,
            fill,
            Stroke::new(1.0, stroke),
            egui::StrokeKind::Inside,
        );
        let text_pos = Pos2::new(
            rect.left() + padding,
            rect.center().y - galley.size().y / 2.0,
        );
        painter.galley_with_override_text_color(text_pos, galley, color);
        if remove {
            // A small cross at the right, lit while hovered.
            let center = Pos2::new(rect.right() - padding - 3.0, rect.center().y);
            let arm = 3.0;
            let mark_color = if hovered {
                theme::brick_hover()
            } else {
                theme::text_dim()
            };
            let mark = Stroke::new(1.2, mark_color);
            painter.line_segment([center - Vec2::splat(arm), center + Vec2::splat(arm)], mark);
            painter.line_segment(
                [center + Vec2::new(-arm, arm), center + Vec2::new(arm, -arm)],
                mark,
            );
        }
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    }
}

impl AppSettingsDialog {
    /// Waits for a shortcut for `command`.
    pub(super) fn start_recording(&mut self, command: Command) {
        self.recording = Some(Recording {
            command,
            pressed: None,
            down: Vec::new(),
        });
        self.keymap_error = None;
    }

    fn is_recording(&self, command: Command) -> bool {
        self.recording
            .as_ref()
            .is_some_and(|r| r.command == command)
    }

    /// Takes the keys pressed for the command waiting for a shortcut, before
    /// anything else can react to them. Every key held together counts, and
    /// the shortcut is given once they are all let go. Every key is taken
    /// meanwhile, so Escape or Enter is recorded instead of closing the
    /// dialog.
    pub(super) fn record(&mut self, ctx: &egui::Context) {
        let Some(recording) = &mut self.recording else {
            return;
        };
        let done = ctx.input_mut(|input| {
            input.events.retain(|event| match event {
                egui::Event::Key {
                    key,
                    physical_key,
                    pressed,
                    modifiers,
                    ..
                } => {
                    let place = physical_key.unwrap_or(*key);
                    if is_modifier(*key) {
                        // Held with keys, never one of them.
                    } else if !*pressed {
                        recording.down.retain(|down| *down != place);
                    } else if !recording.down.contains(&place) {
                        recording.down.push(place);
                        let one = Shortcut::from_event(*key, *physical_key, *modifiers);
                        recording.pressed = Some(match recording.pressed {
                            None => one,
                            Some(held) => one
                                .keys()
                                .try_fold(held, crate::keymap::Shortcut::with_key)
                                .map_or(held, |mut together| {
                                    together.command = one.command;
                                    together.ctrl = one.ctrl;
                                    together.alt = one.alt;
                                    together.shift = one.shift;
                                    together
                                }),
                        });
                    }
                    false
                }
                egui::Event::Text(_) => false,
                _ => true,
            });
            recording.pressed.is_some() && recording.down.is_empty()
        });
        if !done {
            return;
        }
        let Some(Recording {
            command,
            pressed: Some(shortcut),
            ..
        }) = self.recording.take()
        else {
            return;
        };
        self.keymap_error = self
            .keymap
            .add(command, shortcut)
            .err()
            .map(|refusal| refusal.message(ctx, shortcut));
    }

    /// Every command with its shortcuts, grouped by where they work, with a
    /// search to find one by name or keys (K3).
    pub(super) fn shortcuts(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let reset_width = 110.0;
            let gap = ui.spacing().item_spacing.x;
            let width = ui.available_width() - reset_width - gap;
            // An outlined field, so it reads as one on the dialog's
            // background.
            egui::Frame::new()
                .fill(theme::background())
                .stroke(Stroke::new(1.0, theme::border()))
                .corner_radius(CornerRadius::same(3))
                .inner_margin(Margin::symmetric(8, 5))
                .show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.search)
                            .hint_text(t!("app-settings-shortcuts-search"))
                            .frame(egui::Frame::NONE)
                            .desired_width(width - 18.0),
                    );
                });
            let reset = egui::Button::new(t!("app-settings-shortcuts-reset-all"))
                .min_size(Vec2::new(reset_width, 30.0));
            if ui
                .add_enabled(!self.keymap.all_default(), reset)
                .on_hover_text(t!("app-settings-shortcuts-reset-all-tooltip"))
                .clicked()
            {
                self.keymap = Keymap::default();
                self.recording = None;
                self.keymap_error = None;
            }
        });
        ui.add_space(8.0);
        explanation(ui, &t!("app-settings-shortcuts-explanation"));
        if let Some(error) = &self.keymap_error {
            ui.add_space(8.0);
            ui.label(RichText::new(error).color(theme::brick_hover()));
        }

        let search = self.search.trim().to_lowercase();
        let ctx = ui.ctx().clone();
        let matches = |command: Command, keymap: &Keymap| {
            search.is_empty()
                || command.label().to_lowercase().contains(&search)
                || keymap
                    .get(command)
                    .iter()
                    .any(|s| s.format(&ctx).to_lowercase().contains(&search))
        };
        let mut shown = false;
        for group in Group::ALL {
            let commands: Vec<Command> = Command::ALL
                .into_iter()
                .filter(|c| c.group() == group && matches(*c, &self.keymap))
                .collect();
            if commands.is_empty() {
                continue;
            }
            shown = true;
            ui.add_space(18.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.label(
                    RichText::new(group.title().to_uppercase())
                        .size(11.0)
                        .strong()
                        .color(theme::text_dim()),
                );
                ui.label(
                    RichText::new(group.scope())
                        .size(11.0)
                        .color(theme::text_dim()),
                );
            });
            ui.add_space(6.0);
            card(ui, |ui| {
                for (index, command) in commands.into_iter().enumerate() {
                    if index > 0 {
                        divider(ui);
                    }
                    self.shortcut_row(ui, command);
                }
            });
        }
        if !shown {
            ui.add_space(18.0);
            ui.label(RichText::new(t!("app-settings-shortcuts-no-match")).color(theme::text_dim()));
        }
    }

    /// A command's name and its shortcuts, each removed with a click, with
    /// actions to record another and, once changed, to return it to its
    /// defaults (K3). Shortcuts that do not fit wrap onto another line.
    fn shortcut_row(&mut self, ui: &mut egui::Ui, command: Command) {
        // The row under the pointer is lit and offers to add a shortcut, so
        // the list stays quiet otherwise.
        let top = ui.cursor().min;
        let row = Rect::from_min_size(top, Vec2::new(ui.available_width(), ROW_HEIGHT))
            .expand2(Vec2::new(f32::from(CARD_MARGIN), 0.0));
        let hovered = ui.rect_contains_pointer(row);
        if hovered {
            ui.painter()
                .rect_filled(row, CornerRadius::ZERO, theme::surface());
        }
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.allocate_ui_with_layout(
                Vec2::new(COMMAND_WIDTH, ROW_HEIGHT),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.set_min_size(Vec2::new(COMMAND_WIDTH, ROW_HEIGHT));
                    ui.add(egui::Label::new(RichText::new(command.label())).truncate());
                },
            );
            let keys_width = ui.available_width() - RESET_WIDTH;
            ui.allocate_ui_with_layout(
                Vec2::new(keys_width, ROW_HEIGHT),
                Layout::left_to_right(Align::Center).with_main_wrap(true),
                |ui| {
                    ui.set_width(keys_width);
                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                    // Each line of chips as tall as a row.
                    ui.set_row_height(ROW_HEIGHT);
                    self.keys(ui, command, hovered);
                },
            );
            ui.allocate_ui_with_layout(
                Vec2::new(RESET_WIDTH, ROW_HEIGHT),
                Layout::right_to_left(Align::Center),
                |ui| {
                    ui.set_min_size(Vec2::new(RESET_WIDTH, ROW_HEIGHT));
                    if self.keymap.is_default(command) {
                        return;
                    }
                    let reset = egui::Button::new(
                        RichText::new(t!("app-settings-reset"))
                            .size(12.0)
                            .color(theme::text_dim()),
                    )
                    .frame(false);
                    if ui
                        .add(reset)
                        .on_hover_text(t!("app-settings-shortcut-reset-tooltip"))
                        .clicked()
                    {
                        let refused = self.keymap.reset(command).err();
                        if self.is_recording(command) {
                            self.recording = None;
                        }
                        self.keymap_error =
                            refused.map(|(shortcut, why)| why.message(ui.ctx(), shortcut));
                    }
                },
            );
        });
    }

    /// A command's shortcuts as chips, then the action that records another
    /// or, while recording, the keys held so far.
    fn keys(&mut self, ui: &mut egui::Ui, command: Command, hovered: bool) {
        for shortcut in self.keymap.get(command).to_vec() {
            let chip = Chip::Shortcut(shortcut.format(ui.ctx()));
            if chip
                .show(ui)
                .on_hover_text(t!("app-settings-shortcut-remove-tooltip"))
                .clicked()
            {
                self.keymap.remove(command, shortcut);
                self.keymap_error = None;
            }
        }
        if let Some(recording) = self.recording.as_ref().filter(|r| r.command == command) {
            let text = match recording.pressed {
                Some(held) => t!(
                    "app-settings-shortcut-pressing",
                    shortcut = held.format(ui.ctx())
                ),
                None => t!("app-settings-shortcut-press"),
            };
            if Chip::Recording(text)
                .show(ui)
                .on_hover_text(t!("app-settings-shortcut-press-tooltip"))
                .clicked()
            {
                self.recording = None;
            }
        } else if (hovered || self.keymap.get(command).is_empty())
            && self.keymap.get(command).len() < MAX_SHORTCUTS
            && Chip::Add(t!("app-settings-shortcut-add"))
                .show(ui)
                .on_hover_text(t!("app-settings-shortcut-add-tooltip"))
                .clicked()
        {
            self.start_recording(command);
        }
    }
}
