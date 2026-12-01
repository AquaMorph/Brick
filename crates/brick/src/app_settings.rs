//! The Settings dialog (F21) for application settings that are not project
//! data (P11), such as where new projects are saved (F22) and the
//! assumptions behind script length estimates (F23).

use std::path::{Path, PathBuf};

use eframe::egui::{self, Align, Key, Layout, Margin, RichText, Vec2};

use crate::project_settings::{card, divider, primary, row, secondary, section};
use crate::script::Estimate;
use crate::settings::default_project_location;
use crate::theme;

/// Width of the dialog's content.
const WIDTH: f32 = 520.0;

/// What the user asked the dialog to do.
pub enum AppSettingsAction {
    /// Save the folder for new projects, or `None` for the default (F22),
    /// and the estimate assumptions (F23).
    Save {
        project_location: Option<PathBuf>,
        estimate: Estimate,
    },
    Cancel,
}

pub struct AppSettingsDialog {
    /// The folder picked when the dialog opened.
    current: Option<PathBuf>,
    /// The folder as edited in the dialog. Empty means the default.
    location: String,
    /// The estimate assumptions when the dialog opened.
    current_estimate: Estimate,
    /// The estimate assumptions as edited in the dialog.
    estimate: Estimate,
    error: Option<String>,
}

impl AppSettingsDialog {
    pub fn new(project_location: Option<&Path>, estimate: Estimate) -> Self {
        Self {
            current: project_location.map(Path::to_owned),
            location: project_location.map_or_else(String::new, |p| p.display().to_string()),
            current_estimate: estimate,
            estimate,
            error: None,
        }
    }

    /// Shows an error inside the dialog, for example when saving failed.
    pub fn set_error(&mut self, error: String) {
        self.error = Some(error);
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Option<AppSettingsAction> {
        let mut action = None;
        let frame = egui::Frame::window(&ctx.global_style()).inner_margin(Margin::same(22));
        let modal = egui::Modal::new(egui::Id::unique("app_settings"))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width(WIDTH);
                ui.spacing_mut().item_spacing.y = 0.0;

                ui.label(RichText::new(t!("app-settings-title")).size(17.0).strong());
                ui.add_space(14.0);
                ui.separator();

                section(ui, &t!("app-settings-projects"));
                card(ui, |ui| self.location_row(ui));
                ui.add_space(6.0);
                ui.label(
                    RichText::new(t!("app-settings-project-location-explanation"))
                        .size(12.0)
                        .color(theme::text_dim()),
                );

                section(ui, &t!("app-settings-estimates"));
                card(ui, |ui| self.estimate_rows(ui));
                ui.add_space(6.0);
                ui.label(
                    RichText::new(t!("app-settings-estimates-explanation"))
                        .size(12.0)
                        .color(theme::text_dim()),
                );

                if let Some(error) = &self.error {
                    ui.add_space(10.0);
                    ui.label(RichText::new(error).color(theme::brick_hover()));
                }

                ui.add_space(20.0);
                if let Some(picked) = self.footer(ui) {
                    action = Some(picked);
                }
            });
        if action.is_none() && modal.should_close() {
            action = Some(AppSettingsAction::Cancel);
        }
        action
    }

    /// The folder for new projects, with Browse and a reset to the default.
    /// While it is empty the default is shown greyed out in its place.
    fn location_row(&mut self, ui: &mut egui::Ui) {
        let default = default_project_location()
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        row(ui, &t!("app-settings-project-location"), |ui| {
            let browse_width = 90.0;
            let reset_width = 70.0;
            let gaps = 2.0 * ui.spacing().item_spacing.x;
            ui.add(
                egui::TextEdit::singleline(&mut self.location)
                    .hint_text(&default)
                    .desired_width(ui.available_width() - browse_width - reset_width - gaps),
            );
            let browse =
                egui::Button::new(t!("dialog-browse")).min_size(Vec2::new(browse_width, 0.0));
            if ui.add(browse).clicked() {
                let mut picker = rfd::FileDialog::new().set_title(t!("dialog-choose-location"));
                let start = match self.location.trim() {
                    "" => default.as_str(),
                    location => location,
                };
                if Path::new(start).is_dir() {
                    picker = picker.set_directory(start);
                }
                if let Some(folder) = picker.pick_folder() {
                    self.location = folder.display().to_string();
                }
            }
            let reset =
                egui::Button::new(t!("app-settings-reset")).min_size(Vec2::new(reset_width, 0.0));
            if ui
                .add_enabled(!self.location.trim().is_empty(), reset)
                .on_hover_text(t!("app-settings-reset-tooltip", path = default.as_str()))
                .clicked()
            {
                self.location.clear();
            }
        });
    }

    /// The assumptions behind script length estimates (F23), with a reset to
    /// the industry standard.
    fn estimate_rows(&mut self, ui: &mut egui::Ui) {
        let reset_width = 70.0;
        let default = Estimate::default();
        row(ui, &t!("app-settings-seconds-per-page"), |ui| {
            ui.add(
                egui::DragValue::new(&mut self.estimate.seconds_per_page)
                    .range(Estimate::SECONDS_PER_PAGE)
                    .speed(0.5)
                    .suffix(t!("app-settings-seconds-suffix")),
            )
            .on_hover_text(t!("app-settings-seconds-per-page-tooltip"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let reset = egui::Button::new(t!("app-settings-reset"))
                    .min_size(Vec2::new(reset_width, 0.0));
                if ui
                    .add_enabled(self.estimate != default, reset)
                    .on_hover_text(t!("app-settings-estimates-reset-tooltip"))
                    .clicked()
                {
                    self.estimate = default;
                }
            });
        });
        divider(ui);
        row(ui, &t!("app-settings-lines-per-page"), |ui| {
            ui.add(
                egui::DragValue::new(&mut self.estimate.lines_per_page)
                    .range(Estimate::LINES_PER_PAGE)
                    .speed(0.2),
            )
            .on_hover_text(t!("app-settings-lines-per-page-tooltip"));
        });
    }

    /// Cancel and Save. Save is offered once a setting changed.
    fn footer(&mut self, ui: &mut egui::Ui) -> Option<AppSettingsAction> {
        let location = parse_location(&self.location);
        let changed = self.estimate != self.current_estimate
            || match &location {
                Ok(location) => *location != self.current,
                Err(_) => true,
            };
        let mut action = None;
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let enter = ui.input(|i| i.key_pressed(Key::Enter));
            let save = ui.add_enabled(changed, primary(&t!("project-settings-save")));
            if save.clicked() || (enter && changed) {
                match &location {
                    Ok(location) => {
                        action = Some(AppSettingsAction::Save {
                            project_location: location.clone(),
                            estimate: self.estimate,
                        });
                    }
                    Err(e) => self.error = Some(e.clone()),
                }
            }
            if ui.add(secondary(&t!("cancel"))).clicked() {
                action = Some(AppSettingsAction::Cancel);
            }
        });
        action
    }
}

/// The folder typed in the dialog: `None` when empty, for the default, and
/// otherwise a full path to an existing folder (F22).
fn parse_location(text: &str) -> Result<Option<PathBuf>, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let path = Path::new(text);
    if !path.is_absolute() {
        return Err(t!("dialog-error-relative-location"));
    }
    if !path.is_dir() {
        return Err(t!(
            "app-settings-error-no-folder",
            path = path.display().to_string()
        ));
    }
    Ok(Some(path.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn location_must_be_an_existing_full_path() {
        assert_eq!(parse_location("  "), Ok(None));
        assert!(parse_location("relative/films").is_err());

        let dir = tempfile::tempdir().unwrap();
        let text = dir.path().display().to_string();
        assert_eq!(parse_location(&text), Ok(Some(dir.path().to_owned())));
        let missing = dir.path().join("missing").display().to_string();
        assert!(parse_location(&missing).is_err());
    }
}
