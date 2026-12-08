//! The Project Settings dialog (F20): the project name, the frame rate (P3),
//! and what the project trash (P8) and cache (P9) take up on disk, with
//! actions to empty them. It is kept in the File menu with no shortcut,
//! because changing the frame rate part way through a film changes the
//! timing of everything already animated. It opens on the brick red card
//! the New Project dialog has (P3): the name is typed on it, and Buddy hops
//! at the frame rate picked.

use eframe::egui::{self, Align, CornerRadius, Key, Layout, Margin, RichText, Sense, Stroke, Vec2};

use crate::controls::{Icon, segmented};
use crate::picker::display_path;
use crate::project::{FrameRate, Project, Usage};
use crate::project_dialog::{MARGIN, NOTE_SIZE, SECTION_GAP, WIDTH, caption, name_card};
use crate::{theme, title_card};

/// Width of the label column of a settings row.
pub(crate) const LABEL_WIDTH: f32 = 110.0;
/// Height of a settings row.
const ROW_HEIGHT: f32 = 30.0;
/// Space inside a card around its rows.
pub(crate) const CARD_MARGIN: i8 = 12;
/// Size of the tile holding a storage row's icon.
const TILE: f32 = 36.0;
/// Space between a storage row's icon and its text.
const TILE_GAP: f32 = 12.0;
/// Space above and below a storage row.
const STORAGE_PADDING: f32 = 12.0;
/// Size of an action that empties a folder.
const STORAGE_BUTTON: Vec2 = Vec2::new(128.0, 30.0);
/// Size of the folder icon beside the project's location.
const LOCATION_ICON: f32 = 14.0;

/// What the user asked the dialog to do.
pub enum SettingsAction {
    /// Rename the project and set its frame rate. Either may be unchanged.
    Save {
        name: String,
        frame_rate: FrameRate,
    },
    /// Permanently delete the trash, which the user has confirmed (R3).
    EmptyTrash,
    ClearCache,
    Cancel,
}

pub struct ProjectSettingsDialog {
    /// The project's name and frame rate when the dialog opened.
    current_name: String,
    current_rate: FrameRate,
    /// The name and frame rate as edited in the dialog.
    name: String,
    frame_rate: FrameRate,
    /// The project folder, shown under the title.
    location: String,
    /// What the trash and cache hold, or why it could not be measured.
    trash: Result<Usage, String>,
    cache: Result<Usage, String>,
    /// Whether the user is being asked to confirm emptying the trash.
    confirm_empty: bool,
    error: Option<String>,
}

impl ProjectSettingsDialog {
    pub fn new(project: &Project) -> Self {
        let mut dialog = Self {
            current_name: project.name().to_owned(),
            current_rate: project.frame_rate(),
            name: project.name().to_owned(),
            frame_rate: project.frame_rate(),
            location: display_path(project.root()),
            trash: Ok(Usage::default()),
            cache: Ok(Usage::default()),
            confirm_empty: false,
            error: None,
        };
        dialog.measure(project);
        dialog
    }

    /// Measures the trash and cache again, after one of them was emptied.
    pub fn measure(&mut self, project: &Project) {
        self.trash = project.trash_usage().map_err(|e| e.to_string());
        self.cache = project.cache_usage().map_err(|e| e.to_string());
        self.confirm_empty = false;
    }

    /// Shows an error inside the dialog, for example when saving failed.
    pub fn set_error(&mut self, error: String) {
        self.error = Some(error);
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Option<SettingsAction> {
        let mut action = None;
        let modal = egui::Modal::new(egui::Id::unique("project_settings"))
            .frame(title_card::frame(ctx))
            .show(ctx, |ui| {
                ui.set_width(WIDTH);
                ui.spacing_mut().item_spacing.y = 0.0;
                let id = egui::Id::unique("project_settings_buddy");
                name_card(
                    ui,
                    &t!("project-settings-title"),
                    &mut self.name,
                    self.frame_rate,
                    id,
                    |_| false,
                );
                egui::Frame::new()
                    .inner_margin(Margin::same(MARGIN))
                    .show(ui, |ui| action = self.body(ui));
            });
        if action.is_none() && modal.should_close() {
            action = Some(SettingsAction::Cancel);
        }
        action
    }

    /// What is below the card: where the project is kept, its frame rate,
    /// its trash and cache, and the buttons. Returns what the user picked.
    fn body(&mut self, ui: &mut egui::Ui) -> Option<SettingsAction> {
        let mut action = None;
        location(ui, &self.location);

        ui.add_space(SECTION_GAP);
        caption(ui, &t!("dialog-frame-rate"));
        let rates: Vec<(FrameRate, String)> = FrameRate::SUPPORTED
            .into_iter()
            .filter_map(|fps| FrameRate::try_from(fps).ok())
            .map(|rate| (rate, fps_label(rate)))
            .collect();
        if segmented(ui, ui.available_width(), &mut self.frame_rate, &rates) {
            // Buddy, painted before this, hops at the new rate next pass.
            ui.ctx().request_repaint();
        }
        if self.frame_rate != self.current_rate {
            // What a new rate does to the film, as it is meant to be rare.
            ui.add_space(8.0);
            let (fps, was) = (self.frame_rate.fps(), self.current_rate.fps());
            let note = if fps > was {
                t!("project-settings-frame-rate-faster", fps = fps, was = was)
            } else {
                t!("project-settings-frame-rate-slower", fps = fps, was = was)
            };
            ui.label(RichText::new(note).size(NOTE_SIZE).color(theme::text_dim()));
        }

        ui.add_space(SECTION_GAP);
        caption(ui, &t!("project-settings-storage"));
        card(ui, |ui| {
            if let Some(picked) = self.trash_row(ui) {
                action = Some(picked);
            }
            divider(ui);
            let label = t!("project-settings-clear-cache");
            if storage_row(
                ui,
                Icon::HighRes,
                &t!("project-settings-cache"),
                &self.cache,
                &label,
                false,
            ) {
                action = Some(SettingsAction::ClearCache);
            }
        });

        if let Some(error) = &self.error {
            ui.add_space(14.0);
            ui.label(RichText::new(error).color(theme::brick_hover()));
        }

        ui.add_space(24.0);
        if let Some(picked) = self.footer(ui) {
            action = Some(picked);
        }
        action
    }

    /// The trash's size and the action that empties it, which asks for
    /// confirmation in place before anything is deleted (R3).
    fn trash_row(&mut self, ui: &mut egui::Ui) -> Option<SettingsAction> {
        if !self.confirm_empty {
            let label = t!("project-settings-empty-trash");
            let trash = t!("project-settings-trash");
            if storage_row(ui, Icon::Trash, &trash, &self.trash, &label, true) {
                self.confirm_empty = true;
            }
            return None;
        }
        let files = self.trash.as_ref().map_or(0, |usage| usage.files);
        let mut action = None;
        ui.add_space(STORAGE_PADDING);
        egui::Frame::new()
            .fill(theme::error_background())
            .stroke(Stroke::new(1.0, theme::brick()))
            .inner_margin(Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new(t!("project-settings-empty-trash-confirm", files = files))
                        .strong(),
                );
                ui.add_space(2.0);
                ui.label(
                    RichText::new(t!("project-settings-empty-trash-warning"))
                        .color(theme::text_dim()),
                );
                ui.add_space(10.0);
                egui::Sides::new().show(
                    ui,
                    |_| {},
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if ui.add(primary(&t!("project-settings-delete"))).clicked() {
                            action = Some(SettingsAction::EmptyTrash);
                        }
                        if ui.add(secondary(&t!("cancel"))).clicked() {
                            self.confirm_empty = false;
                        }
                    },
                );
            });
        ui.add_space(STORAGE_PADDING);
        action
    }

    /// Cancel and Save. Save is offered once the name or frame rate changed.
    fn footer(&mut self, ui: &mut egui::Ui) -> Option<SettingsAction> {
        let name = self.name.trim();
        let changed = name != self.current_name || self.frame_rate != self.current_rate;
        let valid = !name.is_empty();
        let mut action = None;
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let enter = !self.confirm_empty && ui.input(|i| i.key_pressed(Key::Enter));
            let save = ui.add_enabled(changed && valid, primary(&t!("project-settings-save")));
            if save.clicked() || (enter && changed && valid) {
                action = Some(SettingsAction::Save {
                    name: name.to_owned(),
                    frame_rate: self.frame_rate,
                });
            }
            if ui.add(secondary(&t!("cancel"))).clicked() {
                action = Some(SettingsAction::Cancel);
            }
            if !valid {
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.label(RichText::new(t!("dialog-error-no-name")).color(theme::brick_hover()));
                });
            }
        });
        action
    }
}

/// A section heading above a card.
pub(crate) fn section(ui: &mut egui::Ui, title: &str) {
    ui.add_space(16.0);
    ui.label(
        RichText::new(title.to_uppercase())
            .size(11.0)
            .color(theme::text_dim())
            .strong(),
    );
    ui.add_space(6.0);
}

/// A flat bordered panel holding settings rows.
pub(crate) fn card(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(theme::background())
        .stroke(Stroke::new(1.0, theme::border()))
        .inner_margin(Margin::symmetric(CARD_MARGIN, 0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            content(ui);
        });
}

/// A label on the left and its control filling the rest of the row.
pub(crate) fn row(ui: &mut egui::Ui, label: &str, control: impl FnOnce(&mut egui::Ui)) {
    ui.allocate_ui_with_layout(
        Vec2::new(ui.available_width(), ROW_HEIGHT + 14.0),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.set_min_height(ROW_HEIGHT + 14.0);
            ui.allocate_ui_with_layout(
                Vec2::new(LABEL_WIDTH, ROW_HEIGHT),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.set_width(LABEL_WIDTH);
                    ui.label(RichText::new(label).color(theme::text_dim()));
                },
            );
            control(ui);
        },
    );
}

/// What a folder holds beside its icon, with the action that empties it at
/// the right. Returns whether the action was clicked. The action is
/// disabled while the folder is empty, and shown in the accent color when
/// it deletes for good. The icon dims while there is nothing in the folder.
fn storage_row(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    usage: &Result<Usage, String>,
    button: &str,
    destructive: bool,
) -> bool {
    let empty = matches!(usage, Ok(usage) if usage.files == 0);
    let detail = match usage {
        Ok(_) if empty => t!("project-settings-usage-empty"),
        Ok(usage) => t!(
            "project-settings-usage",
            files = usage.files,
            size = format_size(usage.bytes)
        ),
        Err(e) => t!("project-settings-usage-unknown", error = e.as_str()),
    };
    let mut clicked = false;
    ui.add_space(STORAGE_PADDING);
    egui::Sides::new().height(TILE).show(
        ui,
        |ui| {
            ui.spacing_mut().item_spacing.x = TILE_GAP;
            let (tile, _) = ui.allocate_exact_size(Vec2::splat(TILE), Sense::hover());
            let painter = ui.painter();
            painter.rect_filled(tile, CornerRadius::same(4), theme::surface());
            let color = if empty {
                theme::text_dim()
            } else {
                theme::text()
            };
            icon.paint(painter, tile.shrink(TILE / 4.0), color);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(RichText::new(label).strong());
                ui.add_space(3.0);
                ui.label(
                    RichText::new(detail)
                        .size(NOTE_SIZE)
                        .color(theme::text_dim()),
                );
            });
        },
        |ui| {
            clicked = if destructive {
                theme::destructive_button(ui, button, STORAGE_BUTTON, !empty).clicked()
            } else {
                ui.add_enabled(!empty, egui::Button::new(button).min_size(STORAGE_BUTTON))
                    .clicked()
            };
        },
    );
    ui.add_space(STORAGE_PADDING);
    clicked
}

/// Where the project is kept, beside a folder, cut short to fit and shown
/// in full on hover.
fn location(ui: &mut egui::Ui, path: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(LOCATION_ICON), Sense::hover());
        Icon::Folder.paint(ui.painter(), rect, theme::text_dim());
        ui.add(
            egui::Label::new(RichText::new(path).size(NOTE_SIZE).color(theme::text_dim()))
                .truncate(),
        )
        .on_hover_text(path);
    });
}

/// A thin line between the rows of a card, edge to edge.
pub(crate) fn divider(ui: &mut egui::Ui) {
    let rect = ui.available_rect_before_wrap();
    let margin = f32::from(CARD_MARGIN);
    ui.painter().hline(
        (rect.left() - margin)..=(rect.right() + margin),
        rect.top(),
        Stroke::new(1.0, theme::border()),
    );
    ui.add_space(1.0);
}

/// The brick red button that confirms a dialog (U2).
pub(crate) fn primary(label: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(label).strong().color(theme::on_brick()))
        .fill(theme::brick())
        .min_size(Vec2::new(110.0, 30.0))
}

pub(crate) fn secondary(label: &str) -> egui::Button<'static> {
    egui::Button::new(label.to_owned()).min_size(Vec2::new(90.0, 30.0))
}

pub(crate) fn fps_label(rate: FrameRate) -> String {
    t!("fps", fps = rate.fps())
}

/// A size in bytes in the largest unit that keeps it at one or more, with
/// one decimal place above bytes.
fn format_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    let value = bytes as f64;
    if value < KB {
        t!("size-bytes", size = bytes)
    } else if value < KB * KB {
        t!("size-kb", size = format!("{:.1}", value / KB))
    } else if value < KB * KB * KB {
        t!("size-mb", size = format!("{:.1}", value / (KB * KB)))
    } else {
        t!("size-gb", size = format!("{:.1}", value / (KB * KB * KB)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_use_the_largest_unit() {
        assert_eq!(format_size(0), t!("size-bytes", size = 0));
        assert_eq!(format_size(1023), t!("size-bytes", size = 1023));
        assert_eq!(format_size(1536), t!("size-kb", size = "1.5"));
        assert_eq!(format_size(5 * 1024 * 1024), t!("size-mb", size = "5.0"));
        assert_eq!(
            format_size(3 * 1024 * 1024 * 1024 / 2),
            t!("size-gb", size = "1.5")
        );
    }
}
