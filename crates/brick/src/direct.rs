//! The Direct tab: break the film into scenes, shots, and takes and choose
//! the active take (W3, DT1-DT15).

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use eframe::egui::{self, Align, Align2, FontId, Layout, Rect, RichText, Sense, Stroke, Vec2};

use crate::file_dialog;
use crate::markdown;
use crate::project::{self, Project, ShotId, TakeId};
use crate::script::{self, Change, Estimate, Plan, ScriptScene};
use crate::script_view::{self, FilmLength, Length, Lookup, ScriptCopy};
use crate::take_preview::TakePreview;
use crate::theme;

/// Width of a take card in the take grid.
const CARD_WIDTH: f32 = 220.0;
/// Height of the text area below a take card's thumbnail.
const CARD_TEXT_HEIGHT: f32 = 54.0;
/// Fewest lines of notes the notes field shows when the details panel has
/// no room to spare (DT3).
const NOTES_MIN_ROWS: usize = 4;
/// Space above the remove button at the bottom of the details panel.
const REMOVE_GAP: f32 = 16.0;
/// Height of the remove button at the bottom of the details panel.
const REMOVE_HEIGHT: f32 = 28.0;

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
    MoveShot {
        shot: ShotId,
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

/// A film script being imported (DT10).
enum Import {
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
            .default_size(300.0)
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
            Selection::Take(take) => (None, project.take(take).map(|t| t.notes())),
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
            Action::MoveShot { shot, to } => project.move_shot(shot, to).map(|()| {
                self.selection = Selection::Shot(ShotId {
                    scene: shot.scene,
                    shot: to,
                });
            }),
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

    /// Asks for a script file, which is read once it is chosen (DT10).
    fn start_import(&mut self, ctx: &egui::Context) {
        if self.picking.is_some() || self.import.is_some() {
            return;
        }
        let picker = rfd::AsyncFileDialog::new()
            .set_title(t!("script-import-pick"))
            .add_filter(t!("script-filter"), script::EXTENSIONS);
        self.picking = Some(file_dialog::pick_file(ctx, picker));
    }

    /// Starts reading the script file at `path` (DT10).
    fn read_script(&mut self, path: PathBuf) {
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
    fn poll_import(&mut self, ctx: &egui::Context, project: &Project, errors: &mut Vec<String>) {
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
        self.name = name.to_owned();
        self.notes = notes.to_owned();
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
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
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
                    let row = egui::Button::selectable(
                        selected,
                        RichText::new(format!("{}   {}", scene_index + 1, scene.name())).strong(),
                    )
                    .right_text(right)
                    .truncate()
                    .min_size(Vec2::new(width, 30.0));
                    let response = ui.add(row);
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
                        let label = format!(
                            "      {}.{}   {}",
                            scene_index + 1,
                            shot_index + 1,
                            shot.name()
                        );
                        let row = egui::Button::selectable(selected, label)
                            .right_text(right)
                            .truncate()
                            .min_size(Vec2::new(width, 28.0))
                            .sense(Sense::click_and_drag());
                        let response = ui.add(row);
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

    fn takes(&mut self, ui: &mut egui::Ui, project: &Project, actions: &mut Vec<Action>) {
        if let Selection::Scene(scene) = self.selection
            && self.scene_script(ui, project, scene)
        {
            return;
        }
        let Some(shot_id) = self.selection.shot() else {
            self.takes_placeholder(ui, project, actions);
            return;
        };
        let (Some(scene), Some(shot)) = (project.scene(shot_id.scene), project.shot(shot_id))
        else {
            return;
        };

        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(section_title(&t!("direct-takes")));
                ui.label(
                    RichText::new(format!("{}  /  {}", scene.name(), shot.name()))
                        .size(18.0)
                        .strong(),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button(t!("direct-new-take")).clicked() {
                    actions.push(Action::AddTake(shot_id));
                }
            });
        });
        ui.add_space(12.0);

        if shot.takes().is_empty() {
            ui.label(dim(t!("direct-no-takes")));
            return;
        }

        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(12.0);
                    for take in shot.takes().iter().rev() {
                        self.take_card(ui, project, shot_id.take(take.number()), actions);
                    }
                });
            });
    }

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

    fn takes_placeholder(&self, ui: &mut egui::Ui, project: &Project, actions: &mut Vec<Action>) {
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.35);
            match self.selection.scene() {
                None if project.scenes().is_empty() => {
                    ui.label(RichText::new(t!("direct-no-scenes")).size(16.0));
                    ui.add_space(8.0);
                    if ui.button(t!("direct-add-scene")).clicked() {
                        actions.push(Action::AddScene);
                    }
                    ui.add_space(4.0);
                    if ui
                        .button(t!("direct-import-script"))
                        .on_hover_text(t!("direct-import-script-hint"))
                        .clicked()
                    {
                        actions.push(Action::ImportScript);
                    }
                }
                Some(scene) if project.scene(scene).is_some_and(|s| s.shots().is_empty()) => {
                    ui.label(RichText::new(t!("direct-no-shots")).size(16.0));
                    ui.add_space(8.0);
                    if ui.button(t!("direct-add-shot")).clicked() {
                        actions.push(Action::AddShot(scene));
                    }
                    self.script_note(ui, project, scene);
                }
                Some(scene) if self.selection == Selection::Scene(scene) => {
                    ui.label(dim(t!("direct-select-shot")).size(16.0));
                    self.script_note(ui, project, scene);
                }
                _ => {
                    ui.label(dim(t!("direct-select-shot")).size(16.0));
                }
            }
        });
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

    /// A card showing a take's thumbnail, frame count, and duration (DT5).
    /// Hovering it plays the take (DT8).
    fn take_card(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        id: TakeId,
        actions: &mut Vec<Action>,
    ) {
        let Some(take) = project.take(id) else {
            return;
        };
        let thumb_height = (CARD_WIDTH * 9.0 / 16.0).round();
        let (rect, response) = ui.allocate_exact_size(
            Vec2::new(CARD_WIDTH, thumb_height + CARD_TEXT_HEIGHT),
            Sense::click(),
        );
        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
        let selected = self.selection == Selection::Take(id);
        let is_active = project.active() == Some(id);
        let is_chosen = project.shot(id.shot_id()).and_then(|s| s.chosen_take()) == Some(id.take);

        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, theme::surface());

        let thumb_rect = Rect::from_min_size(rect.min, Vec2::new(CARD_WIDTH, thumb_height));
        painter.rect_filled(thumb_rect, 0.0, theme::background());
        match project.take_thumbnail(id) {
            Some(path) => {
                let image = egui::Image::new(file_uri(&path)).show_loading_spinner(true);
                let size = image
                    .load_and_calc_size(ui, thumb_rect.size())
                    .unwrap_or(thumb_rect.size());
                image.paint_at(ui, Rect::from_center_size(thumb_rect.center(), size));
            }
            None => {
                painter.text(
                    thumb_rect.center(),
                    Align2::CENTER_CENTER,
                    t!("direct-no-frames"),
                    FontId::proportional(13.0),
                    theme::text_dim(),
                );
            }
        }
        if response.hovered() {
            self.preview.show(ui, project, id, thumb_rect);
        }

        let text_top = thumb_rect.bottom() + 10.0;
        let left = rect.left() + 10.0;
        painter.text(
            egui::pos2(left, text_top),
            Align2::LEFT_TOP,
            t!("take-name", number = id.take),
            FontId::proportional(15.0),
            theme::text(),
        );
        let frames = take.frames().len();
        painter.text(
            egui::pos2(left, text_top + 22.0),
            Align2::LEFT_TOP,
            format!(
                "{}  ·  {}",
                t!("count-frames", count = frames),
                format_duration(frames, project.frame_rate().fps())
            ),
            FontId::proportional(13.0),
            theme::text_dim(),
        );

        let mut badge_right = rect.right() - 10.0;
        if is_chosen {
            badge_right = badge(
                &painter,
                badge_right,
                text_top,
                &t!("direct-badge-chosen"),
                false,
            ) - 6.0;
        }
        if is_active {
            badge(
                &painter,
                badge_right,
                text_top,
                &t!("direct-badge-active"),
                true,
            );
        }

        let stroke = if selected {
            Stroke::new(2.0, theme::brick_hover())
        } else if response.hovered() {
            Stroke::new(1.0, theme::text_dim())
        } else {
            Stroke::new(1.0, theme::border())
        };
        painter.rect_stroke(rect, 0.0, stroke, egui::StrokeKind::Inside);

        if response.clicked() {
            actions.push(Action::Select(Selection::Take(id)));
        }
        if response.double_clicked() {
            actions.push(Action::SetActive(id));
        }
        response.context_menu(|ui| {
            if ui
                .add_enabled(!is_active, egui::Button::new(t!("direct-make-active")))
                .clicked()
            {
                actions.push(Action::SetActive(id));
            }
            let chosen_label = if is_chosen {
                t!("direct-clear-chosen")
            } else {
                t!("direct-mark-chosen")
            };
            if ui.button(chosen_label).clicked() {
                actions.push(Action::SetChosen(
                    id.shot_id(),
                    (!is_chosen).then_some(id.take),
                ));
            }
            ui.separator();
            if ui.button(t!("direct-remove-take")).clicked() {
                actions.push(Action::AskRemove(Selection::Take(id)));
            }
        });
    }

    // Details panel

    fn details(&mut self, ui: &mut egui::Ui, project: &Project, actions: &mut Vec<Action>) {
        match self.selection {
            Selection::None => {
                ui.label(section_title(&t!("direct-project")));
                ui.label(RichText::new(project.name()).size(18.0).strong());
                ui.add_space(12.0);
                stat(
                    ui,
                    &t!("direct-frame-rate"),
                    &t!("fps", fps = project.frame_rate().fps()),
                );
                stat(
                    ui,
                    &t!("direct-scenes"),
                    &project.scenes().len().to_string(),
                );
                ui.add_space(8.0);
                ui.label(dim(t!("direct-location")));
                ui.label(project.root().display().to_string());
                ui.add_space(16.0);
                ui.label(dim(t!("direct-select-something")));
            }
            Selection::Scene(index) => {
                let Some(scene) = project.scene(index) else {
                    return;
                };
                ui.label(section_title(&t!(
                    "direct-scene-number",
                    number = index + 1
                )));
                self.name_field(ui, actions);
                stat(ui, &t!("direct-shots"), &scene.shots().len().to_string());
                if let Some(link) = scene.script() {
                    let number = link.number.as_deref().unwrap_or("–");
                    stat(ui, &t!("direct-script-scene"), number);
                    if link.heading != scene.name() {
                        ui.add(egui::Label::new(dim(&link.heading)).wrap());
                    }
                }
                self.scene_length(ui, project, index, actions);
                ui.add_space(8.0);
                reorder_buttons(ui, index, project.scenes().len(), |to| {
                    actions.push(Action::MoveScene { from: index, to });
                });
                self.notes_field(ui, actions);
                remove_button(
                    ui,
                    &t!("direct-remove-scene"),
                    Selection::Scene(index),
                    actions,
                );
            }
            Selection::Shot(id) => {
                let Some(shot) = project.shot(id) else {
                    return;
                };
                let shot_count = project.scene(id.scene).map_or(0, |s| s.shots().len());
                ui.label(section_title(&t!(
                    "direct-shot-number",
                    scene = id.scene + 1,
                    shot = id.shot + 1
                )));
                self.name_field(ui, actions);
                stat(ui, &t!("direct-takes"), &shot.takes().len().to_string());
                let chosen = shot
                    .chosen_take()
                    .map_or_else(|| t!("direct-none"), |n| t!("take-name", number = n));
                stat(ui, &t!("direct-chosen-take"), &chosen);
                ui.add_space(8.0);
                scene_picker(ui, project, id, actions);
                ui.add_space(8.0);
                reorder_buttons(ui, id.shot, shot_count, |to| {
                    actions.push(Action::MoveShot { shot: id, to });
                });
                self.notes_field(ui, actions);
                remove_button(ui, &t!("direct-remove-shot"), Selection::Shot(id), actions);
            }
            Selection::Take(id) => {
                let (Some(scene), Some(shot), Some(take)) = (
                    project.scene(id.scene),
                    project.shot(id.shot_id()),
                    project.take(id),
                ) else {
                    return;
                };
                ui.label(section_title(&t!("take-name", number = id.take)));
                ui.label(
                    RichText::new(format!("{}  /  {}", scene.name(), shot.name()))
                        .size(16.0)
                        .strong(),
                );
                ui.add_space(12.0);
                let frames = take.frames().len();
                stat(ui, &t!("direct-frames"), &frames.to_string());
                stat(
                    ui,
                    &t!("direct-duration"),
                    &format_duration(frames, project.frame_rate().fps()),
                );
                ui.add_space(12.0);

                let is_active = project.active() == Some(id);
                let is_chosen = shot.chosen_take() == Some(id.take);
                let full = Vec2::new(ui.available_width(), 32.0);
                let activate = if is_active {
                    egui::Button::new(t!("direct-active-take"))
                } else {
                    egui::Button::new(
                        RichText::new(t!("direct-make-active"))
                            .strong()
                            .color(theme::on_brick()),
                    )
                    .fill(theme::brick())
                };
                if ui
                    .add_enabled(!is_active, activate.min_size(full))
                    .on_hover_text(t!("direct-make-active-hint"))
                    .clicked()
                {
                    actions.push(Action::SetActive(id));
                }
                let chosen_label = if is_chosen {
                    t!("direct-clear-chosen")
                } else {
                    t!("direct-mark-chosen")
                };
                if ui
                    .add(egui::Button::new(chosen_label).min_size(full))
                    .on_hover_text(t!("direct-chosen-hint"))
                    .clicked()
                {
                    actions.push(Action::SetChosen(
                        id.shot_id(),
                        (!is_chosen).then_some(id.take),
                    ));
                }
                self.notes_field(ui, actions);
                remove_button(ui, &t!("direct-remove-take"), Selection::Take(id), actions);
            }
        }
    }

    /// A scene's estimated and recorded length, and whether it is done
    /// (DT13, DT14).
    fn scene_length(
        &self,
        ui: &mut egui::Ui,
        project: &Project,
        index: usize,
        actions: &mut Vec<Action>,
    ) {
        let Some(scene) = project.scene(index) else {
            return;
        };
        if let Lookup::Found { lines, .. } = self.script.lookup(project, index) {
            let eighths = self.estimate.eighths(lines);
            stat(
                ui,
                &t!("direct-estimate"),
                &script_view::estimate_text(eighths, self.estimate.seconds(eighths)),
            );
        }
        let shots = scene.shots().len();
        let chosen = scene
            .shots()
            .iter()
            .filter(|s| s.chosen_take().is_some())
            .count();
        stat(
            ui,
            &t!("direct-chosen-takes"),
            &t!("direct-chosen-of", chosen = chosen, shots = shots),
        );
        if chosen > 0 {
            let fps = f64::from(project.frame_rate().fps());
            let seconds = scene.chosen_frames() as f64 / fps;
            stat(
                ui,
                &t!("direct-recorded"),
                &script_view::format_length(seconds),
            );
        }
        if let Length::Recorded(_) = self.script.length(project, index, self.estimate) {
            ui.label(dim(t!("direct-done-note")).size(12.0));
        }

        ui.add_space(8.0);
        let full = Vec2::new(ui.available_width(), 32.0);
        if scene.done() {
            if ui
                .add(egui::Button::new(t!("direct-mark-not-done")).min_size(full))
                .on_hover_text(t!("direct-mark-not-done-hint"))
                .clicked()
            {
                actions.push(Action::SetDone(index, false));
            }
        } else {
            let button = egui::Button::new(
                RichText::new(t!("direct-mark-done"))
                    .strong()
                    .color(theme::on_brick()),
            )
            .fill(theme::brick())
            .min_size(full);
            if ui
                .add_enabled(scene.complete(), button)
                .on_hover_text(t!("direct-mark-done-hint"))
                .on_disabled_hover_text(t!("direct-mark-done-disabled"))
                .clicked()
            {
                actions.push(Action::SetDone(index, true));
            }
        }
    }

    fn name_field(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        ui.add_space(4.0);
        let response = ui.add(
            egui::TextEdit::singleline(&mut self.name)
                .char_limit(project::MAX_NAME_LEN)
                .font(FontId::proportional(18.0))
                .desired_width(f32::INFINITY),
        );
        if response.lost_focus() {
            actions.push(Action::CommitEdits);
        }
        ui.add_space(12.0);
    }

    /// The notes field (DT3). It fills the details panel down to the remove
    /// button below it, and at least [`NOTES_MIN_ROWS`] lines, and scrolls
    /// when the notes run longer, so long notes never push the rest of the
    /// details out of the panel. Their Markdown is styled as it is typed.
    fn notes_field(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        ui.add_space(16.0);
        ui.label(section_title(&t!("direct-notes")));
        let id = ui.make_persistent_id("direct_notes");
        let focused = ui.memory(|m| m.has_focus(id));
        let visuals = ui.visuals();
        // The same width focused or not, so focusing never shifts the layout.
        let stroke = Stroke::new(
            1.0,
            if focused {
                visuals.selection.stroke.color
            } else {
                theme::border()
            },
        );
        let frame = egui::Frame::new()
            .fill(visuals.text_edit_bg_color())
            .stroke(stroke)
            .inner_margin(egui::Margin::symmetric(6, 4));
        let min_height = NOTES_MIN_ROWS as f32 * ui.text_style_height(&egui::TextStyle::Body);
        // The room left above the remove button and the spacing before it.
        let below = ui.spacing().item_spacing.y + REMOVE_GAP + REMOVE_HEIGHT;
        let height = (ui.available_height() - frame.total_margin().sum().y - below)
            .floor()
            .max(min_height);
        let mut layouter = |ui: &egui::Ui, text: &dyn egui::TextBuffer, wrap_width: f32| {
            let body = egui::TextStyle::Body.resolve(ui.style());
            let mut job = markdown::layout_job(text.as_str(), &body);
            job.wrap.max_width = wrap_width;
            ui.fonts_mut(|f| f.layout_job(job))
        };
        let response = frame
            .show(ui, |ui| {
                theme::scroll_bars(ui);
                egui::ScrollArea::vertical()
                    .id_salt("direct_notes_scroll")
                    .min_scrolled_height(height)
                    .max_height(height)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::multiline(&mut self.notes)
                                .id(id)
                                .frame(egui::Frame::NONE)
                                .layouter(&mut layouter)
                                .desired_width(f32::INFINITY)
                                .min_size(Vec2::new(0.0, height)),
                        )
                    })
                    .inner
            })
            .inner;
        if response.lost_focus() {
            actions.push(Action::CommitEdits);
        }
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
            let remove = egui::Button::new(
                RichText::new(t!("remove-confirm"))
                    .strong()
                    .color(theme::on_brick()),
            )
            .fill(theme::brick())
            .min_size(Vec2::new(120.0, 30.0));
            if ui.add(remove).clicked() {
                actions.push(Action::Remove(target));
            }
            if ui
                .add(egui::Button::new(t!("cancel")).min_size(Vec2::new(90.0, 30.0)))
                .clicked()
            {
                actions.push(Action::CancelRemove);
            }
        });
    });
    if modal.should_close() && !actions.iter().any(|a| matches!(a, Action::Remove(_))) {
        actions.push(Action::CancelRemove);
    }
}

/// Picks the scene a shot is in, moving it to the end of the scene picked
/// (DT9).
fn scene_picker(ui: &mut egui::Ui, project: &Project, id: ShotId, actions: &mut Vec<Action>) {
    let label = |index: usize, scene: &project::Scene| format!("{}   {}", index + 1, scene.name());
    let Some(current) = project.scene(id.scene) else {
        return;
    };
    ui.label(dim(t!("direct-shot-scene")));
    ui.add_space(2.0);
    egui::ComboBox::from_id_salt("direct_shot_scene")
        .width(ui.available_width())
        .truncate()
        .selected_text(label(id.scene, current))
        .show_ui(ui, |ui| {
            for (index, scene) in project.scenes().iter().enumerate() {
                let picked = ui
                    .selectable_label(index == id.scene, label(index, scene))
                    .clicked();
                if picked && index != id.scene {
                    actions.push(Action::MoveShotTo {
                        shot: id,
                        scene: index,
                        position: usize::MAX,
                    });
                }
            }
        })
        .response
        .on_hover_text(t!("direct-shot-scene-hint"));
}

/// Shows a script being read, then the changes importing it makes to the
/// scene list, for the user to confirm (DT10, DT11).
fn import_dialog(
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

fn reorder_buttons(ui: &mut egui::Ui, index: usize, len: usize, mut move_to: impl FnMut(usize)) {
    ui.horizontal(|ui| {
        let half = Vec2::new(
            (ui.available_width() - ui.spacing().item_spacing.x) / 2.0,
            28.0,
        );
        if ui
            .add_enabled(
                index > 0,
                egui::Button::new(t!("direct-move-up")).min_size(half),
            )
            .clicked()
        {
            move_to(index - 1);
        }
        if ui
            .add_enabled(
                index + 1 < len,
                egui::Button::new(t!("direct-move-down")).min_size(half),
            )
            .clicked()
        {
            move_to(index + 1);
        }
    });
}

fn remove_button(ui: &mut egui::Ui, label: &str, target: Selection, actions: &mut Vec<Action>) {
    ui.add_space(REMOVE_GAP);
    let size = Vec2::new(ui.available_width(), REMOVE_HEIGHT);
    if theme::destructive_button(ui, label, size, true).clicked() {
        actions.push(Action::AskRemove(target));
    }
}

/// Paints a small label ending at `right` and returns its left edge.
fn badge(painter: &egui::Painter, right: f32, top: f32, text: &str, filled: bool) -> f32 {
    let galley = painter.layout_no_wrap(
        text.to_owned(),
        FontId::proportional(10.0),
        if filled {
            theme::on_brick()
        } else {
            theme::brick_hover()
        },
    );
    let size = galley.size() + Vec2::new(10.0, 4.0);
    let rect = Rect::from_min_size(egui::pos2(right - size.x, top + 1.0), size);
    if filled {
        painter.rect_filled(rect, 0.0, theme::brick());
    } else {
        painter.rect_stroke(
            rect,
            0.0,
            Stroke::new(1.0, theme::brick_hover()),
            egui::StrokeKind::Inside,
        );
    }
    painter.galley(rect.min + Vec2::new(5.0, 2.0), galley, theme::on_brick());
    rect.left()
}

fn stat(ui: &mut egui::Ui, label: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(dim(label));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(value));
    });
}

pub(crate) fn section_title(text: &str) -> RichText {
    RichText::new(text.to_uppercase())
        .size(11.0)
        .color(theme::text_dim())
        .strong()
}

pub(crate) fn dim(text: impl Into<String>) -> RichText {
    RichText::new(text).color(theme::text_dim())
}

pub(crate) fn panel_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(theme::background())
        .inner_margin(egui::Margin::same(14))
}

/// A take's running time at the project frame rate (DT5).
pub(crate) fn format_duration(frames: usize, fps: u32) -> String {
    let seconds = frames as f64 / f64::from(fps);
    if seconds < 60.0 {
        t!("duration-seconds", seconds = format!("{seconds:.1}"))
    } else {
        let minutes = (seconds / 60.0).floor();
        format!("{minutes}:{:04.1}", seconds - minutes * 60.0)
    }
}

/// A `file://` URI the egui image loader can read.
fn file_uri(path: &Path) -> String {
    if cfg!(windows) {
        format!("file:///{}", path.display())
    } else {
        format!("file://{}", path.display())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reviewing_a_script_keeps_footage_on_cancel_and_import() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Film");
        let mut project =
            Project::create(&root, "Film", crate::project::FrameRate::default()).unwrap();
        let scene = project.add_scene("Opening").unwrap();
        let shot = project.add_shot(scene, "Wide").unwrap();
        let take = project.add_take(shot).unwrap();
        project.set_active(Some(take)).unwrap();
        let capture = crate::camera::Capture::from_rgba(16, 16, vec![128; 16 * 16 * 4]).unwrap();
        project.add_frame_now(take, 0, &capture, None).unwrap();
        let path = dir.path().join("film.fountain");
        let script = b"EXT. GARDEN - DAY\n\nA bird lands.\n";
        std::fs::write(&path, script).unwrap();
        let ctx = egui::Context::default();
        let mut tab = DirectTab::default();
        let mut errors = vec![];
        for confirm in [false, true] {
            tab.read_script(path.clone());
            let start = std::time::Instant::now();
            while matches!(tab.import, Some(Import::Reading { .. })) {
                tab.poll_import(&ctx, &project, &mut errors);
                assert!(start.elapsed() < Duration::from_secs(10));
                std::thread::sleep(Duration::from_millis(2));
            }
            assert!(
                matches!(tab.import, Some(Import::Review { .. })),
                "{errors:?}"
            );
            let action = if confirm {
                Action::ApplyImport
            } else {
                Action::CancelImport
            };
            tab.apply(&ctx, action, &mut project, &mut errors);
            assert!(errors.is_empty(), "{errors:?}");
            assert!(tab.import.is_none());
            assert_eq!(project.scenes().len(), if confirm { 2 } else { 1 });
            assert_eq!(project.has_script("film.fountain", script), confirm);
            let active = project.active().unwrap();
            assert_eq!(project.shot(active.shot_id()).unwrap().name(), "Wide");
            assert_eq!(
                std::fs::read(project.full_path(active, 1).unwrap()).unwrap(),
                capture.full.data
            );
        }
    }

    #[test]
    fn edits_are_saved_to_what_is_selected() {
        let dir = tempfile::tempdir().unwrap();
        let mut project = Project::create(
            &dir.path().join("Film"),
            "Film",
            crate::project::FrameRate::default(),
        )
        .unwrap();
        let scene = project.add_scene("Scene").unwrap();
        let shot = project.add_shot(scene, "Shot").unwrap();
        let take = project.add_take(shot).unwrap();
        let mut tab = DirectTab::default();
        let mut errors = Vec::new();
        let mut edit = |tab: &mut DirectTab, selection, name: &str, notes: &str| {
            tab.selection = selection;
            tab.name = name.to_owned();
            tab.notes = notes.to_owned();
            tab.commit_edits(&mut project, &mut errors);
        };

        edit(&mut tab, Selection::Scene(scene), " Opening ", "Dawn");
        edit(&mut tab, Selection::Shot(shot), "Wide", "Dolly in");
        // A take has notes but no name.
        edit(&mut tab, Selection::Take(take), "", "Good");
        // A name the project refuses keeps both as saved, and the fields
        // show them again.
        edit(&mut tab, Selection::Shot(shot), "  ", "Changed");
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(
            (tab.name.as_str(), tab.notes.as_str()),
            ("Wide", "Dolly in")
        );

        let scene = project.scene(scene).unwrap();
        assert_eq!((scene.name(), scene.notes()), ("Opening", "Dawn"));
        let shot = project.shot(shot).unwrap();
        assert_eq!((shot.name(), shot.notes()), ("Wide", "Dolly in"));
        assert_eq!(project.take(take).unwrap().notes(), "Good");
    }

    #[test]
    fn durations() {
        assert_eq!(format_duration(0, 12), "0.0 s");
        assert_eq!(format_duration(24, 12), "2.0 s");
        assert_eq!(format_duration(1000, 12), "1:23.3");
        assert_eq!(format_duration(30 * 125, 30), "2:05.0");
    }

    /// Runs a UI frame of the notes field and the remove button below it in
    /// a panel `panel` points tall, and returns how far below the panel's
    /// bottom the button ends and the field's height.
    fn notes_layout(tab: &mut DirectTab, panel: f32) -> (f32, f32) {
        let ctx = egui::Context::default();
        let mut layout = (0.0, 0.0);
        // Twice, so the scroll area has measured its contents.
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(340.0, panel),
                )),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                let bottom = ui.max_rect().bottom();
                let top = ui.cursor().top();
                tab.notes_field(ui, &mut Vec::new());
                let field = ui.cursor().top() - top;
                remove_button(ui, "", Selection::None, &mut Vec::new());
                layout = (
                    ui.cursor().top() - ui.spacing().item_spacing.y - bottom,
                    field,
                );
            });
            // No renderer takes the font texture.
            output.textures_delta.clear();
        }
        layout
    }

    #[test]
    fn notes_fill_the_panel_and_scroll_when_longer() {
        let mut tab = DirectTab::default();
        let (overflow, empty) = notes_layout(&mut tab, 600.0);
        assert!(overflow.abs() <= 1.0, "ends {overflow} past the panel");
        // Notes longer than the panel scroll instead of growing the field.
        tab.notes = "A line of notes\n".repeat(200);
        assert_eq!(notes_layout(&mut tab, 600.0), (overflow, empty));
        // A taller panel gives the notes its room.
        let (overflow, taller) = notes_layout(&mut tab, 800.0);
        assert!(overflow.abs() <= 1.0, "ends {overflow} past the panel");
        assert!((taller - empty - 200.0).abs() <= 1.0);
    }

    #[test]
    fn notes_keep_a_few_lines_in_a_short_panel() {
        let mut tab = DirectTab::default();
        let (overflow, field) = notes_layout(&mut tab, 60.0);
        // The panel has no room for them, so the button ends past it.
        assert!(overflow > 0.0);
        let line = egui::Context::default().global_style().text_styles[&egui::TextStyle::Body].size;
        assert!(field >= NOTES_MIN_ROWS as f32 * line, "{field} points");
    }
}
