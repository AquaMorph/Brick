//! Importing a film script to build or update the scene list, reviewed
//! before anything changes (DT10-DT12).

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use eframe::egui::{self, Align, Layout, RichText, Vec2};

use crate::file_dialog;
use crate::project::Project;
use crate::script::{self, Change, Plan, ScriptScene};
use crate::theme;

use super::{Action, DirectTab, dim};

/// A film script being imported (DT10).
pub(super) enum Import {
    /// Read on a background thread, so a long PDF does not stop the window
    /// drawing.
    Reading {
        path: PathBuf,
        done: mpsc::Receiver<script::Result<(Vec<ScriptScene>, Vec<u8>)>>,
    },
    /// Waiting for the user to look over the changes and confirm them.
    Review {
        file: String,
        plan: Plan,
        scenes: Vec<ScriptScene>,
        /// The script file, kept in the project once imported (DT12).
        contents: Vec<u8>,
        /// Whether the script differs from the copy the project keeps.
        new_draft: bool,
    },
}

/// Shows a script being read, then the changes importing it makes to the
/// scene list, for the user to confirm (DT10, DT11).
pub(super) fn import_dialog(
    ctx: &egui::Context,
    project: &Project,
    import: &Import,
    actions: &mut Vec<Action>,
) {
    let modal =
        egui::Modal::new(egui::Id::unique("direct_import_script")).show(ctx, |ui| match import {
            Import::Reading { path, .. } => {
                ui.set_width(420.0);
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new(t!("script-reading")).size(17.0).strong());
                });
                ui.add_space(6.0);
                ui.label(dim(file_name(path)));
                ui.add_space(16.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add(egui::Button::new(t!("cancel")).min_size(Vec2::new(90.0, 30.0)))
                        .clicked()
                    {
                        actions.push(Action::CancelImport);
                    }
                });
            }
            Import::Review {
                file,
                plan,
                scenes,
                new_draft,
                ..
            } => {
                ui.set_width(520.0);
                ui.label(RichText::new(t!("script-import-title")).size(17.0).strong());
                ui.add_space(2.0);
                ui.add(egui::Label::new(dim(file.as_str())).truncate());
                ui.add_space(10.0);
                ui.label(t!("script-found", count = scenes.len()));
                let same_scenes = plan.is_empty(project);
                let unchanged = same_scenes && !new_draft;
                if unchanged {
                    ui.label(dim(t!("script-up-to-date")));
                } else if same_scenes {
                    ui.label(dim(t!("script-new-draft")));
                } else {
                    ui.label(dim(t!(
                        "script-summary",
                        new = plan.count(|c| matches!(c, Change::New)),
                        renamed = plan.count(|c| matches!(c, Change::Renamed { .. })),
                        kept = plan.count(|c| matches!(c, Change::NotInScript))
                    )));
                }
                ui.add_space(10.0);
                egui::Frame::new()
                    .fill(theme::surface())
                    .inner_margin(egui::Margin::same(8))
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .max_height(320.0)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                for (index, planned) in plan.scenes.iter().enumerate() {
                                    planned_row(ui, index, planned);
                                }
                            });
                    });
                ui.add_space(8.0);
                ui.label(dim(t!("script-import-note")));
                ui.add_space(16.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let import = egui::Button::new(
                        RichText::new(t!("script-import-confirm"))
                            .strong()
                            .color(theme::on_brick()),
                    )
                    .fill(theme::brick())
                    .min_size(Vec2::new(120.0, 30.0));
                    if ui.add_enabled(!unchanged, import).clicked() {
                        actions.push(Action::ApplyImport);
                    }
                    if ui
                        .add(egui::Button::new(t!("cancel")).min_size(Vec2::new(90.0, 30.0)))
                        .clicked()
                    {
                        actions.push(Action::CancelImport);
                    }
                });
            }
        });
    if modal.should_close() && !actions.iter().any(|a| matches!(a, Action::ApplyImport)) {
        actions.push(Action::CancelImport);
    }
}

/// One scene of the scene list an import gives, with what happens to it.
fn planned_row(ui: &mut egui::Ui, index: usize, planned: &script::PlannedScene) {
    ui.horizontal(|ui| {
        ui.add_sized(
            Vec2::new(28.0, 22.0),
            egui::Label::new(dim((index + 1).to_string())),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let (text, color) = match &planned.change {
                Change::New => (t!("script-change-new"), theme::brick_hover()),
                Change::Renamed { .. } => (t!("script-change-renamed"), theme::text()),
                Change::Unchanged => (String::new(), theme::text_dim()),
                Change::NotInScript => (t!("script-change-not-in-script"), theme::text_dim()),
            };
            let badge = ui.label(RichText::new(text).size(11.0).strong().color(color));
            if let Change::Renamed { from } = &planned.change {
                badge.on_hover_text(t!("script-renamed-from", name = from.as_str()));
            }
            if let Some(number) = planned.script.as_ref().and_then(|s| s.number.as_deref()) {
                ui.label(dim(t!("script-scene-number", number = number)).size(11.0));
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add(egui::Label::new(planned.name.as_str()).truncate());
            });
        });
    });
}

/// A file's name, for showing which script is imported.
fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

impl DirectTab {
    /// Asks for a script file, which is read once it is chosen (DT10).
    pub(super) fn start_import(&mut self, ctx: &egui::Context) {
        if self.picking.is_some() || self.import.is_some() {
            return;
        }
        let picker = rfd::AsyncFileDialog::new()
            .set_title(t!("script-import-pick"))
            .add_filter(t!("script-filter"), script::EXTENSIONS);
        self.picking = Some(file_dialog::pick_file(ctx, picker));
    }

    /// Starts reading the script file at `path` (DT10).
    pub(super) fn read_script(&mut self, path: PathBuf) {
        let (sender, done) = mpsc::channel();
        let job = path.clone();
        thread::spawn(move || {
            let read = std::fs::read(&job)
                .map_err(|source| script::Error::Io {
                    path: job.clone(),
                    source,
                })
                .and_then(|contents| Ok((script::read_bytes(&job, &contents)?, contents)));
            let _ = sender.send(read);
        });
        self.import = Some(Import::Reading { path, done });
    }

    /// Shows the changes a script makes once it has been read.
    pub(super) fn poll_import(
        &mut self,
        ctx: &egui::Context,
        project: &Project,
        errors: &mut Vec<String>,
    ) {
        if let Some(path) = file_dialog::take(&mut self.picking) {
            self.read_script(path);
        }
        let Some(Import::Reading { path, done }) = &self.import else {
            return;
        };
        let result = match done.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(100));
                return;
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                Err(script::Error::Unreadable(t!("script-read-stopped")))
            }
        };
        let file = file_name(path);
        self.import = match result {
            Ok((scenes, contents)) => Some(Import::Review {
                plan: script::plan(project, &scenes),
                new_draft: !project.has_script(&file, &contents),
                file,
                scenes,
                contents,
            }),
            Err(e) => {
                errors.push(t!("error-read-script", file = file, error = e.to_string()));
                None
            }
        };
    }
}
