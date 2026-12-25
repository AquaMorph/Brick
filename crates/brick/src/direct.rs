//! The Direct tab: break the film into scenes, shots, and takes and choose
//! the active take (W3, DT1-DT15).

mod details;
mod import;
mod takes;

use import::{Import, import_dialog};

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::SystemTime;

use eframe::egui::{self, Align, Layout, RichText, Sense, Stroke, Vec2};

use crate::empty;
use crate::file_dialog;
use crate::project_settings::{primary, secondary};
use crate::script::{self, Estimate};
use crate::script_view::{self, FilmLength, Lookup, ScriptCopy};
use crate::take_preview::TakePreview;
use crate::theme;
use brick_project::{self as project, Project, ShotId, TakeId};

/// What the details panel is showing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Selection {
    #[default]
    None,
    Scene(usize),
    Shot(ShotId),
    Take(TakeId),
}

impl Selection {
    fn scene(self) -> Option<usize> {
        match self {
            Selection::None => None,
            Selection::Scene(scene) => Some(scene),
            Selection::Shot(shot) => Some(shot.scene),
            Selection::Take(take) => Some(take.scene),
        }
    }

    fn shot(self) -> Option<ShotId> {
        match self {
            Selection::Shot(shot) => Some(shot),
            Selection::Take(take) => Some(take.shot_id()),
            Selection::None | Selection::Scene(_) => None,
        }
    }

    fn exists(self, project: &Project) -> bool {
        match self {
            Selection::None => true,
            Selection::Scene(scene) => project.scene(scene).is_some(),
            Selection::Shot(shot) => project.shot(shot).is_some(),
            Selection::Take(take) => project.take(take).is_some(),
        }
    }
}

/// Changes requested while drawing, applied once drawing is done.
enum Action {
    Select(Selection),
    CommitEdits,
    AddScene,
    AddShot(usize),
    AddTake(ShotId),
    MoveScene {
        from: usize,
        to: usize,
    },
    /// Moves a shot into a scene, at `position` or at the end (DT9).
    MoveShotTo {
        shot: ShotId,
        scene: usize,
        position: usize,
    },
    ImportScript,
    ApplyImport,
    CancelImport,
    AskRemove(Selection),
    CancelRemove,
    Remove(Selection),
    SetActive(TakeId),
    SetChosen(ShotId, Option<u32>),
    /// Marks a scene as done or not done (DT14).
    SetDone(usize, bool),
}

#[derive(Default)]
pub struct DirectTab {
    selection: Selection,
    /// The selected scene or shot's name while it is edited. Written to the
    /// project when the field loses focus.
    name: String,
    /// The selection's notes while they are edited (DT3).
    notes: String,
    /// The item waiting for the user to confirm its removal (DT7).
    confirm_remove: Option<Selection>,
    /// Whether the selection has been set up for the open project.
    started: bool,
    /// When each thumbnail shown was written and its size, by its URI, so
    /// one that is written again is read again.
    thumbnails: HashMap<String, Option<(SystemTime, u64)>>,
    /// Plays the take under the pointer in its card (DT8).
    preview: TakePreview,
    /// The film script being imported (DT10).
    import: Option<Import>,
    /// The system's dialog for choosing a script to import, while it is
    /// open.
    picking: Option<file_dialog::Pending<PathBuf>>,
    /// The film script the project keeps (DT12).
    script: ScriptCopy,
    /// Whether the script copy has been loaded for the open project.
    script_loaded: bool,
    /// The assumptions behind script length estimates (DT13).
    estimate: Estimate,
}

impl DirectTab {
    /// Reads the script the project keeps and keeps track of which scene is
    /// which. Runs on every tab, so the status bar's film length (U3) is
    /// known without visiting this one.
    pub fn update_script(&mut self, ctx: &egui::Context, project: &Project) {
        if !self.script_loaded {
            self.script_loaded = true;
            self.script = ScriptCopy::load(project);
        }
        self.script.update(ctx, project);
    }

    /// The length of the whole film and how much of it is recorded (DT15).
    pub fn film_length(&self, project: &Project, estimate: Estimate) -> FilmLength {
        FilmLength::new(project, &self.script, estimate)
    }

    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        project: &mut Project,
        estimate: Estimate,
        errors: &mut Vec<String>,
    ) {
        if !self.started {
            self.started = true;
            self.selection = project.active().map_or(Selection::None, Selection::Take);
            self.load_edits(project);
        }
        self.estimate = estimate;
        self.update_script(ui.ctx(), project);
        if !self.selection.exists(project) {
            self.selection = Selection::None;
            self.load_edits(project);
        }

        self.poll_import(ui.ctx(), project, errors);
        let mut actions = Vec::new();
        self.preview.begin(ui.ctx());

        egui::Panel::top("direct_film")
            .frame(
                egui::Frame::new()
                    .fill(theme::background())
                    .inner_margin(egui::Margin::symmetric(14, 10)),
            )
            .show(ui, |ui| {
                let selected = self.selection.scene();
                if let Some(scene) =
                    script_view::film_bar(ui, project, &self.script, estimate, selected)
                {
                    actions.push(Action::Select(Selection::Scene(scene)));
                }
            });

        egui::Panel::left("direct_tree")
            .resizable(true)
            .default_size(340.0)
            .min_size(240.0)
            .frame(panel_frame())
            .show(ui, |ui| self.tree(ui, project, &mut actions));

        egui::Panel::right("direct_details")
            .resizable(true)
            .default_size(340.0)
            .min_size(280.0)
            .frame(panel_frame())
            .show(ui, |ui| self.details(ui, project, &mut actions));

        egui::CentralPanel::no_frame()
            .frame(panel_frame())
            .show(ui, |ui| self.takes(ui, project, &mut actions));
        self.preview.finish();

        if let Some(target) = self.confirm_remove {
            confirm_remove(ui.ctx(), project, target, &mut actions);
        }
        if let Some(import) = &self.import {
            import_dialog(ui.ctx(), project, import, &mut actions);
        }

        for action in actions {
            self.apply(ui.ctx(), action, project, errors);
        }
    }

    /// Selects a shot, as clicking it in the tree does, so its take can be
    /// chosen when the Export tab points at it (EX12).
    pub fn show_shot(
        &mut self,
        ctx: &egui::Context,
        project: &mut Project,
        id: ShotId,
        errors: &mut Vec<String>,
    ) {
        self.started = true;
        self.apply(ctx, Action::Select(Selection::Shot(id)), project, errors);
    }

    /// Writes any name or notes still being edited to the project.
    pub fn commit_edits(&mut self, project: &mut Project, errors: &mut Vec<String>) {
        let name = self.name.trim().to_owned();
        let notes = self.notes.clone();
        let (current_name, current_notes) = match self.selection {
            Selection::None => (None, None),
            Selection::Scene(scene) => project
                .scene(scene)
                .map_or((None, None), |s| (Some(s.name()), Some(s.notes()))),
            Selection::Shot(shot) => project
                .shot(shot)
                .map_or((None, None), |s| (Some(s.name()), Some(s.notes()))),
            Selection::Take(take) => (None, project.take(take).map(brick_project::Take::notes)),
        };
        let rename = current_name.is_some_and(|current| current != name);
        let renote = current_notes.is_some_and(|current| current != notes);

        let mut result = Ok(());
        if rename {
            result = match self.selection {
                Selection::Scene(scene) => project.rename_scene(scene, &name),
                Selection::Shot(shot) => project.rename_shot(shot, &name),
                Selection::None | Selection::Take(_) => Ok(()),
            };
        }
        if renote && result.is_ok() {
            result = match self.selection {
                Selection::Scene(scene) => project.set_scene_notes(scene, &notes),
                Selection::Shot(shot) => project.set_shot_notes(shot, &notes),
                Selection::Take(take) => project.set_take_notes(take, &notes),
                Selection::None => Ok(()),
            };
        }
        if let Err(e) = result {
            errors.push(t!("error-save-changes", error = e.to_string()));
            self.load_edits(project);
        }
    }

    fn apply(
        &mut self,
        ctx: &egui::Context,
        action: Action,
        project: &mut Project,
        errors: &mut Vec<String>,
    ) {
        self.commit_edits(project, errors);
        let result = match action {
            Action::CommitEdits => Ok(()),
            Action::Select(selection) => {
                self.selection = selection;
                Ok(())
            }
            Action::AddScene => {
                let name = t!("default-scene-name", number = project.scenes().len() + 1);
                project
                    .add_scene(&name)
                    .map(|scene| self.selection = Selection::Scene(scene))
            }
            Action::AddShot(scene) => {
                let count = project.scene(scene).map_or(0, |s| s.shots().len());
                let name = t!("default-shot-name", number = count + 1);
                project
                    .add_shot(scene, &name)
                    .map(|shot| self.selection = Selection::Shot(shot))
            }
            Action::AddTake(shot) => project
                .add_take(shot)
                .map(|take| self.selection = Selection::Take(take)),
            Action::MoveScene { from, to } => project
                .move_scene(from, to)
                .map(|()| self.selection = Selection::Scene(to)),
            Action::MoveShotTo {
                shot,
                scene,
                position,
            } => project
                .move_shot_to(shot, scene, position)
                .map(|id| self.selection = Selection::Shot(id)),
            Action::ImportScript => {
                self.start_import(ctx);
                Ok(())
            }
            Action::ApplyImport => match self.import.take() {
                Some(Import::Review {
                    file,
                    plan,
                    scenes,
                    contents,
                    ..
                }) => script::apply(project, &plan)
                    .and_then(|()| project.set_script(&file, &contents))
                    .map(|()| {
                        self.selection = Selection::None;
                        self.script = ScriptCopy::read(scenes);
                    })
                    .map_err(|e| {
                        project::Error::Invalid(t!("error-import-script", error = e.to_string()))
                    }),
                other => {
                    self.import = other;
                    Ok(())
                }
            },
            Action::CancelImport => {
                self.import = None;
                Ok(())
            }
            Action::AskRemove(target) => {
                self.confirm_remove = Some(target);
                Ok(())
            }
            Action::CancelRemove => {
                self.confirm_remove = None;
                Ok(())
            }
            Action::Remove(target) => {
                self.confirm_remove = None;
                let result = match target {
                    Selection::None => Ok(()),
                    Selection::Scene(scene) => project.remove_scene(scene),
                    Selection::Shot(shot) => project.remove_shot(shot),
                    Selection::Take(take) => project.remove_take(take),
                };
                result.map(|()| {
                    self.selection = match target {
                        Selection::None | Selection::Scene(_) => Selection::None,
                        Selection::Shot(shot) => Selection::Scene(shot.scene),
                        Selection::Take(take) => Selection::Shot(take.shot_id()),
                    };
                })
            }
            Action::SetActive(take) => project.set_active(Some(take)),
            Action::SetChosen(shot, take) => project.set_chosen_take(shot, take),
            Action::SetDone(scene, done) => project.set_scene_done(scene, done),
        };
        if let Err(e) = result {
            errors.push(e.to_string());
        }
        if !self.selection.exists(project) {
            self.selection = Selection::None;
        }
        self.load_edits(project);
    }

    /// Reads the name and notes being edited again from the project, as
    /// another tab may have changed the notes since (DT16).
    pub fn reload_edits(&mut self, project: &Project) {
        if self.started {
            self.load_edits(project);
        }
    }

    /// Fills the edit buffers from the current selection.
    fn load_edits(&mut self, project: &Project) {
        let (name, notes) = match self.selection {
            Selection::None => ("", ""),
            Selection::Scene(scene) => project
                .scene(scene)
                .map_or(("", ""), |s| (s.name(), s.notes())),
            Selection::Shot(shot) => project
                .shot(shot)
                .map_or(("", ""), |s| (s.name(), s.notes())),
            Selection::Take(take) => project.take(take).map_or(("", ""), |t| ("", t.notes())),
        };
        name.clone_into(&mut self.name);
        notes.clone_into(&mut self.notes);
    }

    // Scene and shot tree

    fn tree(&self, ui: &mut egui::Ui, project: &Project, actions: &mut Vec<Action>) {
        ui.horizontal(|ui| {
            ui.label(section_title(&t!("direct-scenes")));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let scene = self.selection.scene();
                let shot_button = ui
                    .add_enabled(scene.is_some(), egui::Button::new(t!("direct-add-shot")))
                    .on_disabled_hover_text(t!("direct-add-shot-disabled"));
                if shot_button.clicked()
                    && let Some(scene) = scene
                {
                    actions.push(Action::AddShot(scene));
                }
                if ui.button(t!("direct-add-scene")).clicked() {
                    actions.push(Action::AddScene);
                }
            });
        });
        ui.add_space(8.0);

        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            let import = egui::Button::new(t!("direct-import-script"))
                .min_size(Vec2::new(ui.available_width(), 28.0));
            if ui
                .add(import)
                .on_hover_text(t!("direct-import-script-hint"))
                .clicked()
            {
                actions.push(Action::ImportScript);
            }
            ui.add_space(8.0);
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                self.scene_list(ui, project, actions);
            });
        });
    }

    /// The scenes with their shots. Shots can be dragged onto another scene
    /// or between shots to move them (DT9).
    fn scene_list(&self, ui: &mut egui::Ui, project: &Project, actions: &mut Vec<Action>) {
        let active = project.active();
        let dragging = egui::DragAndDrop::has_payload_of_type::<ShotId>(ui.ctx());
        if dragging {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }
        theme::scroll_panel(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            let width = ui.available_width();
            for (scene_index, scene) in project.scenes().iter().enumerate() {
                let selected = self.selection == Selection::Scene(scene_index);
                let right = if scene.done() {
                    let color = if selected {
                        theme::text()
                    } else {
                        theme::brick_hover()
                    };
                    RichText::new(t!("direct-badge-done"))
                        .size(11.0)
                        .color(color)
                } else {
                    dim(t!("count-shots", count = scene.shots().len()))
                };
                let label =
                    RichText::new(format!("{}   {}", scene_index + 1, scene.name())).strong();
                let cut = cut_off(ui, &label, &right, width);
                let row = egui::Button::selectable(selected, label)
                    .right_text(right)
                    .truncate()
                    .min_size(Vec2::new(width, 30.0));
                let response = full_name_on_hover(ui.add(row), cut, scene.name());
                if response.clicked() {
                    actions.push(Action::Select(Selection::Scene(scene_index)));
                }
                // Dropped on a scene, a shot goes to the end of it.
                if response.dnd_hover_payload::<ShotId>().is_some() {
                    ui.painter().rect_stroke(
                        response.rect,
                        0.0,
                        Stroke::new(2.0, theme::brick_hover()),
                        egui::StrokeKind::Inside,
                    );
                }
                if let Some(shot) = response.dnd_release_payload::<ShotId>() {
                    actions.push(Action::MoveShotTo {
                        shot: *shot,
                        scene: scene_index,
                        position: usize::MAX,
                    });
                }

                for (shot_index, shot) in scene.shots().iter().enumerate() {
                    let id = ShotId {
                        scene: scene_index,
                        shot: shot_index,
                    };
                    let selected = self.selection.shot() == Some(id);
                    let is_active = active.is_some_and(|a| a.shot_id() == id);
                    let right = if is_active {
                        let color = if selected {
                            theme::text()
                        } else {
                            theme::brick_hover()
                        };
                        RichText::new(t!("direct-badge-active"))
                            .size(11.0)
                            .color(color)
                    } else {
                        dim(t!("count-takes", count = shot.takes().len()))
                    };
                    let label = RichText::new(format!(
                        "      {}.{}   {}",
                        scene_index + 1,
                        shot_index + 1,
                        shot.name()
                    ));
                    let cut = cut_off(ui, &label, &right, width);
                    let row = egui::Button::selectable(selected, label)
                        .right_text(right)
                        .truncate()
                        .min_size(Vec2::new(width, 28.0))
                        .sense(Sense::click_and_drag());
                    let response = full_name_on_hover(ui.add(row), cut, shot.name());
                    if response.clicked() {
                        actions.push(Action::Select(Selection::Shot(id)));
                    }
                    response.dnd_set_drag_payload(id);
                    if response.dnd_hover_payload::<ShotId>().is_some() {
                        let after = ui
                            .ctx()
                            .pointer_hover_pos()
                            .is_some_and(|pos| pos.y > response.rect.center().y);
                        let y = if after {
                            response.rect.bottom()
                        } else {
                            response.rect.top()
                        };
                        ui.painter().hline(
                            response.rect.x_range(),
                            y,
                            Stroke::new(2.0, theme::brick_hover()),
                        );
                    }
                    if let Some(shot) = response.dnd_release_payload::<ShotId>() {
                        let after = ui
                            .ctx()
                            .pointer_interact_pos()
                            .is_some_and(|pos| pos.y > response.rect.center().y);
                        let mut position = shot_index + usize::from(after);
                        // The shot leaves its place before it lands.
                        if shot.scene == scene_index && shot.shot < position {
                            position -= 1;
                        }
                        let unmoved = shot.scene == scene_index && shot.shot == position;
                        if !unmoved {
                            actions.push(Action::MoveShotTo {
                                shot: *shot,
                                scene: scene_index,
                                position,
                            });
                        }
                    }
                }
                ui.add_space(6.0);
            }
        });
    }

    // Take grid

    /// The selected scene's part of the script (DT12). Returns whether it
    /// was shown.
    fn scene_script(&self, ui: &mut egui::Ui, project: &Project, index: usize) -> bool {
        let (
            Some(scene),
            Lookup::Found {
                scene: script,
                lines,
            },
        ) = (project.scene(index), self.script.lookup(project, index))
        else {
            return false;
        };
        // Stacked rather than side by side so a long scene heading wraps
        // instead of running under the estimate.
        ui.label(section_title(&t!("direct-script")));
        ui.add(egui::Label::new(RichText::new(scene.name()).size(18.0).strong()).wrap());
        let eighths = self.estimate.eighths(lines);
        ui.label(dim(script_view::estimate_text(
            eighths,
            self.estimate.seconds(eighths),
        )))
        .on_hover_text(t!("direct-estimate-hint"));
        ui.add_space(12.0);
        script_view::page(ui, script);
        true
    }

    /// Why a scene imported from a script cannot show its part of it.
    fn script_note(&self, ui: &mut egui::Ui, project: &Project, scene: usize) {
        let note = match self.script.lookup(project, scene) {
            Lookup::Found { .. } | Lookup::NotImported => return,
            Lookup::Reading => t!("script-reading"),
            Lookup::NotInScript => t!("direct-script-not-in-draft"),
            Lookup::NoCopy => t!("direct-script-no-copy"),
            Lookup::Failed(error) => t!("direct-script-failed", error = error),
        };
        ui.add_space(16.0);
        ui.add(egui::Label::new(dim(note)).wrap());
    }
}

/// Asks the user to confirm moving an item to the trash (DT7, P8).
fn confirm_remove(
    ctx: &egui::Context,
    project: &Project,
    target: Selection,
    actions: &mut Vec<Action>,
) {
    let (title, body) = match target {
        Selection::None => return,
        Selection::Scene(index) => {
            let Some(scene) = project.scene(index) else {
                return;
            };
            (
                t!("remove-scene-title", name = scene.name()),
                t!("remove-scene-body", shots = scene.shots().len()),
            )
        }
        Selection::Shot(id) => {
            let Some(shot) = project.shot(id) else {
                return;
            };
            (
                t!("remove-shot-title", name = shot.name()),
                t!("remove-shot-body", takes = shot.takes().len()),
            )
        }
        Selection::Take(id) => {
            let Some(take) = project.take(id) else {
                return;
            };
            (
                t!("remove-take-title", number = id.take),
                t!("remove-take-body", frames = take.frames().len()),
            )
        }
    };

    let modal = egui::Modal::new(egui::Id::unique("direct_confirm_remove")).show(ctx, |ui| {
        ui.set_width(380.0);
        ui.label(RichText::new(title).size(17.0).strong());
        ui.add_space(8.0);
        ui.label(body);
        ui.label(dim(t!("remove-trash-note")));
        ui.add_space(16.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.add(primary(&t!("remove-confirm"))).clicked() {
                actions.push(Action::Remove(target));
            }
            if ui.add(secondary(&t!("cancel"))).clicked() {
                actions.push(Action::CancelRemove);
            }
        });
    });
    if modal.should_close() && !actions.iter().any(|a| matches!(a, Action::Remove(_))) {
        actions.push(Action::CancelRemove);
    }
}

/// Dim text explaining a setting, smaller than its label.
pub(crate) fn hint(text: impl Into<String>) -> RichText {
    dim(text).size(12.5)
}

pub(crate) fn section_title(text: &str) -> RichText {
    RichText::new(text.to_uppercase())
        .size(11.0)
        .color(theme::text_dim())
        .strong()
}

/// What a button says and sets that marks `id` as its shot's chosen take,
/// or clears it when it `is_chosen` (DT6).
pub(crate) fn toggle_chosen(is_chosen: bool, id: TakeId) -> (String, Option<u32>) {
    if is_chosen {
        (t!("direct-clear-chosen"), None)
    } else {
        (t!("direct-mark-chosen"), Some(id.take))
    }
}

pub(crate) fn dim(text: impl Into<String>) -> RichText {
    RichText::new(text).color(theme::text_dim())
}

/// What a tab that works on the active take shows while none is: why,
/// under Buddy in the middle (U13), with a button to this tab, where a take
/// is made active.
/// The button's click is picked up by [`open_direct_requested`].
pub(crate) fn no_take(ui: &mut egui::Ui, message: impl Into<String>) {
    // Nothing else fills the tab, and the window behind it is dark in every
    // theme.
    ui.painter()
        .rect_filled(ui.max_rect(), 0.0, theme::background());
    empty::show(ui, "no_take", message, "", |ui| {
        if ui.button(t!("no-take-open-direct")).clicked() {
            ui.ctx()
                .data_mut(|data| data.insert_temp(open_direct_id(), true));
        }
    });
}

/// Whether the button of [`no_take`] was clicked since this was last asked.
pub(crate) fn open_direct_requested(ctx: &egui::Context) -> bool {
    ctx.data_mut(|data| data.remove_temp::<bool>(open_direct_id()))
        .unwrap_or(false)
}

fn open_direct_id() -> egui::Id {
    egui::Id::unique("no_take_open_direct")
}

pub(crate) fn panel_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(theme::background())
        .inner_margin(egui::Margin::same(14))
}

/// A tab's panel `id` at its right, which can be dragged wider by its left
/// edge, within `widths`. `width` starts it, and takes its width once the
/// pointer is let go, so it is saved once for each drag.
pub(crate) fn details_panel(
    ui: &mut egui::Ui,
    id: &'static str,
    width: &mut u16,
    widths: std::ops::RangeInclusive<u16>,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    let (low, high) = widths.into_inner();
    let shown = egui::Panel::right(id)
        .resizable(true)
        .default_size(f32::from(*width))
        .size_range(f32::from(low)..=f32::from(high))
        .frame(panel_frame())
        .show(ui, add_contents)
        .response
        .rect
        .width();
    if !ui.input(|i| i.pointer.any_down()) {
        // In range, so the cast cannot overflow.
        *width = (shown.round() as u16).clamp(low, high);
    }
}

/// A take's running time at the project frame rate (DT5).
pub(crate) fn format_duration(frames: usize, fps: u32) -> String {
    // Rounded as it is shown first, so it is never 60 seconds of a minute.
    let seconds = (frames as f64 / f64::from(fps) * 10.0).round() / 10.0;
    if seconds < 60.0 {
        t!("duration-seconds", seconds = format!("{seconds:.1}"))
    } else {
        let minutes = (seconds / 60.0).floor();
        format!("{minutes}:{:04.1}", seconds - minutes * 60.0)
    }
}

#[cfg(test)]
mod tests;

/// Whether a scene list row `width` wide cuts its `label` off to fit it
/// beside its `right` text: the label's width beside the right text's, the
/// space between them, and the button's padding at each end.
fn cut_off(ui: &egui::Ui, label: &RichText, right: &RichText, width: f32) -> bool {
    let measure = |text: &RichText| {
        egui::WidgetText::from(text.clone())
            .into_galley(
                ui,
                Some(egui::TextWrapMode::Extend),
                f32::INFINITY,
                egui::TextStyle::Button,
            )
            .size()
            .x
    };
    let spacing = ui.spacing();
    let room = width - 2.0 * spacing.button_padding.x - spacing.icon_spacing;
    measure(label) + measure(right) > room
}

/// Shows a scene or shot's full `name` while the pointer is over its row,
/// when the row is too narrow for it.
fn full_name_on_hover(response: egui::Response, cut: bool, name: &str) -> egui::Response {
    if cut {
        response.on_hover_text(name)
    } else {
        response
    }
}
