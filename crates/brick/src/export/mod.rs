//! The Export tab: writes frames out of the project as a numbered image
//! sequence (W6, EX1-EX10), with a preview of what is exported and how
//! much room it takes (EX11-EX13).
//!
//! Exporting only reads the project (EX5). The one change the tab asks for
//! is which take of a shot is chosen (EX14), done by the rest of the
//! program through an [`Action`].

mod estimate;
mod preview;
mod sequence;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use eframe::egui::{self, Align, FontId, Layout, Margin, RichText, Sense, Stroke, Vec2};

use crate::direct::{dim, format_duration, panel_frame, section_title};
use crate::file_dialog;
use crate::theme;
use brick_project::{Project, Shot, ShotId, TakeId};

pub(crate) use estimate::format_bytes;
use estimate::{Estimate, Size};
use preview::Preview;
use sequence::{Format, Job, Options, Outcome, Part, Plan, Scope};

/// What the tab asks of the rest of the program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Show a shot on the Direct tab, to choose its take there (EX12).
    ShowShot(ShotId),
    /// Mark a take as the shot's chosen take, or clear it with `None`
    /// (DT6, EX14).
    SetChosen(ShotId, Option<u32>),
}

/// Heights frames can be scaled down to (EX4, EX10).
const HEIGHTS: [u32; 5] = [2160, 1440, 1080, 720, 480];

/// Room between the sections of the settings panel.
const SECTION_GAP: f32 = 28.0;
/// Height of the format choices, the destination, and similar controls.
const CONTROL_HEIGHT: f32 = 30.0;

/// How the last export ended, shown until the next one.
enum Finished {
    Done { frames: usize, dest: PathBuf },
    Canceled,
}

#[derive(Default)]
pub struct ExportTab {
    scope: Scope,
    /// The scope and sequence version used to build the current plan.
    cached_plan: Option<(Scope, u64, Arc<Plan>)>,
    options: Options,
    /// The destination folder as typed or picked (EX1).
    dest: String,
    /// The system's dialog for choosing the destination, while it is open.
    browsing: Option<file_dialog::Pending<PathBuf>>,
    job: Option<Job>,
    finished: Option<Finished>,
    /// What is exported, played back (EX11, EX12).
    preview: Preview,
    /// How much room it takes (EX13).
    estimate: Estimate,
}

impl ExportTab {
    /// Looks again at which files there are to export, as when the tab is
    /// shown, since files can go missing while the program runs (EX4).
    pub fn look_again(&mut self) {
        self.cached_plan = None;
    }

    /// Reuse the same paths throughout playback and share them with the
    /// background workers, even when the tab later switches to another plan.
    fn plan(&mut self, project: &Project) -> Arc<Plan> {
        let version = project.sequence_version();
        if let Some((scope, cached, plan)) = &self.cached_plan
            && *scope == self.scope
            && *cached == version
        {
            return Arc::clone(plan);
        }
        let plan = Arc::new(Plan::new(project, self.scope));
        self.cached_plan = Some((self.scope, version, Arc::clone(&plan)));
        plan
    }

    /// The tab: what can be exported at the left, the preview in the
    /// middle, and how and where it is written at the right. Returns what
    /// the preview asks of the rest of the program.
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        errors: &mut Vec<String>,
    ) -> Option<Action> {
        if !self.scope.exists(project) {
            self.scope = Scope::Film;
        }
        if let Some(path) = file_dialog::take(&mut self.browsing) {
            self.dest = path.display().to_string();
            self.finished = None;
        }
        let mut action = None;

        egui::Panel::left("export_tree")
            .resizable(true)
            .default_size(300.0)
            .min_size(240.0)
            .frame(panel_frame())
            .show(ui, |ui| {
                action = self.tree(ui, project);
            });

        let plan = self.plan(project);
        egui::Panel::right("export_settings")
            .resizable(true)
            .default_size(360.0)
            .min_size(300.0)
            .frame(panel_frame())
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        self.summary(ui, project, &plan);
                        ui.add_space(SECTION_GAP);
                        if let Some(asked) = self.takes(ui, project, &plan) {
                            action = Some(asked);
                        }
                        ui.add_space(SECTION_GAP);
                        self.settings(ui, project, &plan);
                        ui.add_space(SECTION_GAP);
                        self.export_button(ui, project, &plan, errors);
                    });
            });

        egui::CentralPanel::no_frame().show(ui, |ui| {
            let asked = self.preview.ui(ui, project, &plan, self.scope, errors);
            action = action.or(asked);
        });

        if let Some(job) = &self.job {
            progress(ui.ctx(), job);
        }
        action
    }

    /// Reads the preview's shortcuts (EX11).
    pub fn read_keys(&mut self, ctx: &egui::Context) {
        self.preview.read_keys(ctx);
    }

    /// How loud the preview's audio plays, 1 being as mixed (F36).
    pub fn set_playback_gain(&mut self, gain: f32) {
        self.preview.set_playback_gain(gain);
    }

    /// The longest side of a frame in the preview's viewer, picked in
    /// Settings (F38).
    pub fn set_play_side(&mut self, side: u32) {
        self.preview.set_play_side(side);
    }

    /// Stops the preview playing, for example when another tab is shown.
    pub fn stop(&mut self) {
        self.preview.stop();
    }

    /// Whether an export is running. Nothing may close the project meanwhile.
    pub fn is_running(&self) -> bool {
        self.job.is_some()
    }

    /// Stops a running export, which removes what it wrote (EX9).
    pub fn cancel(&self) {
        if let Some(job) = &self.job {
            job.cancel();
        }
    }

    /// Normal shutdown must leave the worker time to remove partial files.
    pub fn cancel_and_wait(&mut self, errors: &mut Vec<String>) {
        self.cancel();
        if let Some(job) = self.job.take()
            && let Err(e) = job.wait()
        {
            errors.push(t!("export-error-failed", error = e));
        }
    }

    pub fn poll(&mut self, ctx: &egui::Context, errors: &mut Vec<String>) {
        let Some(job) = &self.job else {
            return;
        };
        let Some(result) = job.poll() else {
            // Workers ask for a repaint as frames are written; this keeps
            // the dialog alive should one stall on a slow disk.
            ctx.request_repaint_after(Duration::from_millis(250));
            return;
        };
        self.finished = match result {
            Ok(Outcome::Finished) => Some(Finished::Done {
                frames: job.total(),
                dest: job.dest().to_owned(),
            }),
            Ok(Outcome::Canceled) => Some(Finished::Canceled),
            Err(e) => {
                errors.push(t!("export-error-failed", error = e));
                None
            }
        };
        self.job = None;
    }

    // What is exported (EX2, EX7)

    /// Returns a take chosen or cleared from a take's menu (EX14).
    fn tree(&mut self, ui: &mut egui::Ui, project: &Project) -> Option<Action> {
        let mut action = None;
        ui.label(section_title(&t!("tab-export")));
        ui.add_space(8.0);
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                let width = ui.available_width();
                let row = |ui: &mut egui::Ui, selected: bool, label: RichText, right: RichText| {
                    let button = egui::Button::selectable(selected, label)
                        .right_text(right)
                        .truncate()
                        .min_size(Vec2::new(width, 28.0));
                    ui.add(button)
                };

                let film = RichText::new(t!("export-film")).strong();
                let scenes = dim(t!("count-scenes", count = project.scenes().len()));
                if row(ui, self.scope == Scope::Film, film, scenes).clicked() {
                    self.select(Scope::Film);
                }
                ui.add_space(6.0);

                for (scene_index, scene) in project.scenes().iter().enumerate() {
                    let label =
                        RichText::new(format!("{}   {}", scene_index + 1, scene.name())).strong();
                    let shots = dim(t!("count-shots", count = scene.shots().len()));
                    let selected = self.scope == Scope::Scene(scene_index);
                    if row(ui, selected, label, shots).clicked() {
                        self.select(Scope::Scene(scene_index));
                    }
                    for (shot_index, shot) in scene.shots().iter().enumerate() {
                        let id = ShotId {
                            scene: scene_index,
                            shot: shot_index,
                        };
                        let label = RichText::new(format!(
                            "      {}.{}   {}",
                            scene_index + 1,
                            shot_index + 1,
                            shot.name()
                        ));
                        let right = match shot.chosen_take() {
                            Some(take) => dim(t!("take-name", number = take)),
                            None => RichText::new(t!("export-no-chosen"))
                                .size(11.0)
                                .color(theme::brick_hover()),
                        };
                        if row(ui, self.scope == Scope::Shot(id), label, right).clicked() {
                            self.select(Scope::Shot(id));
                        }
                        for take in shot.takes() {
                            let take_id = id.take(take.number());
                            let label = RichText::new(format!(
                                "            {}",
                                t!("take-name", number = take.number())
                            ));
                            let right = if shot.chosen_take() == Some(take.number()) {
                                RichText::new(t!("direct-badge-chosen"))
                                    .size(11.0)
                                    .color(theme::brick_hover())
                            } else {
                                dim(t!("count-frames", count = take.frames().len()))
                            };
                            let response =
                                row(ui, self.scope == Scope::Take(take_id), label, right);
                            if response.clicked() {
                                self.select(Scope::Take(take_id));
                            }
                            response.context_menu(|ui| {
                                if let Some(asked) = chosen_button(ui, shot, take_id) {
                                    action = Some(asked);
                                    ui.close();
                                }
                            });
                        }
                    }
                    ui.add_space(6.0);
                }
            });
        action
    }

    fn select(&mut self, scope: Scope) {
        self.scope = scope;
        self.finished = None;
    }

    /// What is exported and how long it plays (EX7, EX13).
    fn summary(&mut self, ui: &mut egui::Ui, project: &Project, plan: &Arc<Plan>) {
        ui.label(section_title(&t!("export-title")));
        ui.add_space(2.0);
        let title = match self.scope {
            Scope::Film => t!("export-film"),
            Scope::Scene(scene) => project
                .scene(scene)
                .map_or_else(String::new, |s| s.name().to_owned()),
            Scope::Shot(id) => shot_name(project, id),
            Scope::Take(id) => format!(
                "{}  /  {}",
                shot_name(project, id.shot_id()),
                t!("take-name", number = id.take)
            ),
        };
        ui.add(egui::Label::new(RichText::new(title).size(22.0).strong()).wrap());
        let explanation = match self.scope {
            Scope::Take(_) => t!("export-take-explanation"),
            Scope::Film | Scope::Scene(_) | Scope::Shot(_) => t!("export-chosen-explanation"),
        };
        ui.label(dim(explanation));
        ui.add_space(14.0);

        let frames = plan.frames.len();
        let fps = project.frame_rate().fps();
        let mut stats = vec![
            (t!("frames"), frames.to_string()),
            (t!("direct-duration"), format_duration(frames, fps)),
        ];
        if !matches!(self.scope, Scope::Take(_)) {
            stats.push((t!("takes"), plan.takes.len().to_string()));
        }
        let size = self.estimate.size(ui.ctx(), plan, self.options);
        let size = match size {
            Some(Size::Exact(bytes)) => format_bytes(bytes),
            Some(Size::About(bytes)) => t!("export-size-about", size = format_bytes(bytes)),
            None if self.estimate.is_working() => t!("export-size-working"),
            None => t!("export-size-unknown"),
        };
        stats.push((t!("export-size"), size));
        stat_tiles(ui, &stats);

        if !plan.skipped.is_empty() {
            ui.add_space(10.0);
            callout(ui, |ui| {
                ui.label(
                    RichText::new(t!("export-skipped", count = plan.skipped.len()))
                        .color(theme::brick_hover()),
                );
            });
        }
        let previews = plan.previews_used();
        if previews > 0 {
            ui.add_space(8.0);
            callout(ui, |ui| {
                ui.label(
                    RichText::new(t!("export-warning-previews", count = previews))
                        .color(theme::brick_hover()),
                );
            });
        }
    }

    // Which take of each shot is exported (EX14)

    /// The chosen take of each shot in what is exported, which can be
    /// changed here, or for a single take, a button to choose it. Returns a
    /// take chosen or a shot whose name was clicked.
    fn takes(&mut self, ui: &mut egui::Ui, project: &Project, plan: &Plan) -> Option<Action> {
        ui.label(section_title(&t!("takes")));
        ui.add_space(4.0);
        if let Scope::Take(id) = self.scope {
            let shot = project.shot(id.shot_id())?;
            let action = chosen_button(ui, shot, id);
            ui.label(dim(t!("direct-chosen-hint")));
            return action;
        }

        let mut action = None;
        let shots: Vec<ShotId> = plan
            .parts
            .iter()
            .map(|part| match *part {
                Part::Take { take, .. } => take.shot_id(),
                Part::Missing(id) => id,
            })
            .collect();
        egui::Frame::new()
            .stroke(Stroke::new(1.0, theme::border()))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let mut first = true;
                for id in shots {
                    let Some(shot) = project.shot(id) else {
                        continue;
                    };
                    if !first {
                        hairline(ui);
                    }
                    first = false;
                    if let Some(asked) = take_row(ui, id, shot) {
                        action = Some(asked);
                    }
                }
            });
        ui.add_space(6.0);
        ui.label(hint(t!("export-takes-hint")));
        action
    }

    // How and where frames are written (EX1, EX4, EX10)

    fn settings(&mut self, ui: &mut egui::Ui, project: &Project, plan: &Arc<Plan>) {
        ui.label(section_title(&t!("export-format")));
        ui.add_space(6.0);
        segmented(
            ui,
            &mut self.options.format,
            &[
                (Format::Original, t!("export-format-original")),
                (Format::Jpeg, t!("export-format-jpeg")),
                (Format::Png, t!("export-format-png")),
            ],
        );
        ui.add_space(8.0);

        match self.options.format {
            Format::Original => {
                ui.label(hint(t!("export-original-hint")));
            }
            Format::Jpeg | Format::Png => {
                ui.horizontal(|ui| {
                    ui.set_min_height(CONTROL_HEIGHT);
                    ui.label(t!("export-resolution"));
                    let label = |height: Option<u32>| match height {
                        Some(height) => t!("export-height", height = height),
                        None => t!("export-full-resolution"),
                    };
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        egui::ComboBox::from_id_salt("export_height")
                            .selected_text(label(self.options.height))
                            .width(ui.available_width().min(220.0))
                            .show_ui(ui, |ui| {
                                let height = &mut self.options.height;
                                ui.selectable_value(height, None, label(None));
                                for h in HEIGHTS {
                                    ui.selectable_value(height, Some(h), label(Some(h)));
                                }
                            });
                    });
                });
                ui.add_space(4.0);
                ui.label(hint(t!("export-resolution-hint")));
            }
        }
        ui.add_space(SECTION_GAP);

        ui.label(section_title(&t!("export-destination")));
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 1.0;
            let browse = t!("dialog-browse");
            let button_width = 96.0;
            ui.add(
                egui::TextEdit::singleline(&mut self.dest)
                    .hint_text(t!("export-destination-hint"))
                    .align(egui::Align2::LEFT_CENTER)
                    .margin(Margin::symmetric(10, 0))
                    .min_size(Vec2::new(0.0, CONTROL_HEIGHT))
                    .desired_width(ui.available_width() - button_width - 1.0),
            );
            if ui
                .add(egui::Button::new(browse).min_size(Vec2::new(button_width, CONTROL_HEIGHT)))
                .clicked()
            {
                self.browse(ui.ctx(), project);
            }
        });
        ui.add_space(6.0);
        ui.label(hint(t!("export-destination-rule")));
        let dest = PathBuf::from(self.dest.trim());
        if let Some(free) = self.estimate.free_space(&dest) {
            ui.add_space(10.0);
            let needed = self
                .estimate
                .size(ui.ctx(), plan, self.options)
                .map(Size::bytes);
            room_bar(ui, needed, free);
            ui.add_space(4.0);
            ui.label(hint(t!("export-free-space", size = format_bytes(free))));
        }
    }

    fn browse(&mut self, ctx: &egui::Context, project: &Project) {
        if self.browsing.is_some() {
            return;
        }
        let mut picker = rfd::AsyncFileDialog::new().set_title(t!("export-choose-destination"));
        let current = PathBuf::from(self.dest.trim());
        let start = if current.is_dir() {
            Some(current.as_path())
        } else {
            project.root().parent()
        };
        if let Some(start) = start {
            picker = picker.set_directory(start);
        }
        self.browsing = Some(file_dialog::pick_folder(ctx, picker));
    }

    fn export_button(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        plan: &Arc<Plan>,
        errors: &mut Vec<String>,
    ) {
        let dest = PathBuf::from(self.dest.trim());
        let mut warning = None;
        let problem = if plan.frames.is_empty() {
            Some(t!("export-error-nothing"))
        } else if let Err(e) = sequence::check_destination(project.root(), &dest) {
            Some(e)
        } else if self.options.format == Format::Original
            && self.estimate.size(ui.ctx(), plan, self.options).is_none()
            && self.estimate.is_working()
        {
            // Started only once it is known to fit (EX13).
            Some(t!("export-size-working"))
        } else {
            // Room is checked only once the destination is fine, so its
            // problems are told first.
            let needed = self.estimate.size(ui.ctx(), plan, self.options);
            let free = self.estimate.free_space(&dest);
            match needed.zip(free).filter(|(n, free)| n.bytes() > *free) {
                // Copied files are known to the byte, so an export that
                // cannot fit is not started (EX13).
                Some((Size::Exact(needed), free)) => Some(t!(
                    "export-error-no-room",
                    needed = format_bytes(needed),
                    free = format_bytes(free)
                )),
                Some((Size::About(needed), free)) => {
                    warning = Some(t!(
                        "export-warning-no-room",
                        needed = format_bytes(needed),
                        free = format_bytes(free)
                    ));
                    None
                }
                None => None,
            }
        };
        let ready = problem.is_none();
        let label = RichText::new(t!("export-start")).size(16.0).strong();
        let button = if ready {
            egui::Button::new(label.color(theme::on_brick())).fill(theme::brick())
        } else {
            // Disabled widgets are faded, so this starts from full text.
            egui::Button::new(label.color(theme::text())).fill(theme::surface())
        };
        let button = button.min_size(Vec2::new(ui.available_width(), 42.0));
        let response = ui
            .vertical_centered(|ui| ui.add_enabled(ready, button))
            .inner;
        if let Some(problem) = &problem {
            ui.add_space(6.0);
            ui.label(hint(problem));
        }
        if let Some(warning) = warning {
            ui.add_space(8.0);
            callout(ui, |ui| {
                ui.label(RichText::new(warning).color(theme::brick_hover()));
            });
        }
        // The files are looked at again before they are written: originals
        // gone since the tab was shown are told of first (EX4).
        let now = response
            .clicked()
            .then(|| Arc::new(Plan::new(project, self.scope)));
        if let Some(now) = &now
            && now.previews_used() != plan.previews_used()
        {
            self.look_again();
        }
        if let Some(now) = &now
            && now.previews_used() > plan.previews_used()
        {
            errors.push(t!("export-warning-previews", count = now.previews_used()));
        } else if let Some(now) = now {
            let ctx = ui.ctx().clone();
            match Job::start(project, now, dest, self.options, move || {
                ctx.request_repaint();
            }) {
                Ok(job) => {
                    self.job = Some(job);
                    self.finished = None;
                }
                Err(e) => errors.push(t!("export-error-failed", error = e)),
            }
        }

        match &self.finished {
            Some(Finished::Done { frames, dest }) => {
                ui.add_space(14.0);
                let mut open = false;
                callout(ui, |ui| {
                    ui.label(t!(
                        "export-done",
                        count = *frames,
                        path = dest.display().to_string()
                    ));
                    ui.add_space(8.0);
                    open = ui
                        .add(egui::Button::new(t!("open-folder")).min_size(Vec2::new(0.0, 26.0)))
                        .clicked();
                });
                if open && let Err(e) = crate::help::open_external(&dest.to_string_lossy()) {
                    errors.push(t!(
                        "error-open-folder",
                        path = dest.display().to_string(),
                        error = e.to_string()
                    ));
                }
            }
            Some(Finished::Canceled) => {
                ui.add_space(14.0);
                callout(ui, |ui| {
                    ui.label(dim(t!("export-canceled")));
                });
            }
            None => {}
        }
    }
}

/// Shown while an export runs, with a way to cancel it (EX9).
fn progress(ctx: &egui::Context, job: &Job) {
    egui::Modal::new(egui::Id::unique("export_progress")).show(ctx, |ui| {
        ui.set_width(420.0);
        let title = if job.is_canceling() {
            t!("export-canceling")
        } else {
            t!("export-running")
        };
        ui.label(RichText::new(title).size(17.0).strong());
        ui.add_space(6.0);
        ui.label(dim(job.dest().display().to_string()));
        ui.add_space(10.0);
        let written = job.written();
        let total = job.total();
        ui.add(
            egui::ProgressBar::new(written as f32 / total.max(1) as f32).text(t!(
                "export-progress",
                done = written,
                total = total
            )),
        );
        ui.add_space(10.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui
                .add_enabled(!job.is_canceling(), egui::Button::new(t!("cancel")))
                .clicked()
            {
                job.cancel();
            }
        });
    });
}

/// Marks `id` as its shot's chosen take, or clears it if it is (DT6).
fn chosen_button(ui: &mut egui::Ui, shot: &Shot, id: TakeId) -> Option<Action> {
    let is_chosen = shot.chosen_take() == Some(id.take);
    let label = if is_chosen {
        t!("direct-clear-chosen")
    } else {
        t!("direct-mark-chosen")
    };
    ui.button(label)
        .clicked()
        .then(|| Action::SetChosen(id.shot_id(), (!is_chosen).then_some(id.take)))
}

/// Picks the chosen take of a shot, or none. Returns the take picked when
/// it differs from the chosen one.
fn take_picker(ui: &mut egui::Ui, id: ShotId, shot: &Shot, width: f32) -> Option<Option<u32>> {
    let label = |take: Option<u32>| match take {
        Some(number) => t!("take-name", number = number),
        None => t!("export-no-chosen-option"),
    };
    let chosen = shot.chosen_take();
    if shot.takes().is_empty() {
        ui.add_enabled(
            false,
            egui::Button::new(t!("export-no-takes")).min_size(Vec2::new(width, 0.0)),
        );
        return None;
    }
    let mut picked = chosen;
    egui::ComboBox::from_id_salt(("export_take", id.scene, id.shot))
        .selected_text(label(chosen))
        .width(width)
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut picked, None, label(None));
            for take in shot.takes() {
                let text = format!(
                    "{}   {}",
                    label(Some(take.number())),
                    t!("count-frames", count = take.frames().len())
                );
                ui.selectable_value(&mut picked, Some(take.number()), text);
            }
        });
    (picked != chosen).then_some(picked)
}

fn shot_name(project: &Project, id: ShotId) -> String {
    match (project.scene(id.scene), project.shot(id)) {
        (Some(scene), Some(shot)) => format!("{}  /  {}", scene.name(), shot.name()),
        _ => String::new(),
    }
}

/// Explanatory text under a control, a step quieter than other dim text.
fn hint(text: impl Into<String>) -> RichText {
    dim(text).size(12.5)
}

/// A one pixel line across the width of `ui`.
fn hairline(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, theme::border());
}

/// A note set apart by a brick bar down its left edge.
fn callout(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    let response = egui::Frame::new()
        .fill(theme::surface())
        .inner_margin(Margin {
            left: 14,
            right: 12,
            top: 10,
            bottom: 10,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        })
        .response;
    let mut bar = response.rect;
    bar.set_width(3.0);
    ui.painter().rect_filled(bar, 0.0, theme::brick());
}

/// The figures of an export as tiles, each a large value over its name,
/// as many to a row as fit. The last row's tiles widen to fill it, and a
/// value too long for its tile, such as a size still being worked out, is
/// drawn smaller so the tiles never jump between rows.
fn stat_tiles(ui: &mut egui::Ui, stats: &[(String, String)]) {
    const GAP: f32 = 2.0;
    const PADDING: Vec2 = Vec2::new(12.0, 10.0);
    const MIN_WIDTH: f32 = 72.0;
    const MAX_WIDTH: f32 = 96.0;
    const VALUE_SIZE: f32 = 20.0;
    const LABEL_SIZE: f32 = 10.5;
    if stats.is_empty() {
        return;
    }
    let painter = ui.painter().clone();
    let labels: Vec<_> = stats
        .iter()
        .map(|(label, _)| {
            painter.layout_no_wrap(
                label.to_uppercase(),
                FontId::proportional(LABEL_SIZE),
                theme::text_dim(),
            )
        })
        .collect();
    let widest = labels
        .iter()
        .map(|label| label.size().x)
        .fold(MIN_WIDTH, f32::max)
        .min(MAX_WIDTH)
        + PADDING.x * 2.0;
    let width = ui.available_width();
    let fit = (((width + GAP) / (widest + GAP)).floor() as usize).clamp(1, stats.len());
    // As few rows as fit, with the tiles shared out evenly between them, so
    // four tiles are two rows of two rather than three and one.
    let rows = stats.len().div_ceil(fit);
    let columns = stats.len().div_ceil(rows);
    let height = PADDING.y * 2.0 + VALUE_SIZE * 1.25 + 4.0 + LABEL_SIZE * 1.3;

    ui.spacing_mut().item_spacing.y = GAP;
    let tiles: Vec<_> = stats.iter().map(|(_, value)| value).zip(labels).collect();
    for row in tiles.chunks(columns) {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
        let tile_width = (width - GAP * (row.len() - 1) as f32) / row.len() as f32;
        for (i, (value, label)) in row.iter().enumerate() {
            let left = rect.left() + i as f32 * (tile_width + GAP);
            let tile = egui::Rect::from_min_size(
                egui::pos2(left, rect.top()),
                Vec2::new(tile_width, height),
            );
            painter.rect_filled(tile, 0.0, theme::surface());
            let room = tile_width - PADDING.x * 2.0;
            let mut galley = painter.layout_no_wrap(
                (*value).clone(),
                FontId::proportional(VALUE_SIZE),
                theme::text(),
            );
            if galley.size().x > room {
                let size = (VALUE_SIZE * room / galley.size().x).max(11.0);
                galley = painter.layout_no_wrap(
                    (*value).clone(),
                    FontId::proportional(size),
                    theme::text(),
                );
            }
            let clip = tile.shrink2(Vec2::new(PADDING.x - 2.0, 0.0));
            let painter = painter.with_clip_rect(clip.intersect(painter.clip_rect()));
            let value_bottom = tile.top() + PADDING.y + VALUE_SIZE * 1.25;
            let value_top = egui::pos2(tile.left() + PADDING.x, value_bottom - galley.size().y);
            painter.galley(value_top, galley, theme::text());
            let label_top = egui::pos2(
                tile.left() + PADDING.x,
                tile.bottom() - PADDING.y - label.size().y,
            );
            painter.galley(label_top, label.clone(), theme::text_dim());
        }
    }
}

/// Buttons side by side across the width of `ui`, one per choice, the
/// chosen one filled with the brick accent.
fn segmented<T: PartialEq + Copy>(ui: &mut egui::Ui, value: &mut T, choices: &[(T, String)]) {
    const GAP: f32 = 1.0;
    let count = choices.len().max(1) as f32;
    let width = (ui.available_width() - GAP * (count - 1.0)) / count;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        for (choice, label) in choices {
            let chosen = *value == *choice;
            let button = if chosen {
                egui::Button::new(RichText::new(label).strong().color(theme::on_brick()))
                    .fill(theme::brick())
            } else {
                egui::Button::new(label.as_str())
            };
            let response = ui.add(button.truncate().min_size(Vec2::new(width, CONTROL_HEIGHT)));
            if response.clicked() {
                *value = *choice;
            }
        }
    });
}

/// A thin bar of how much of the disk's free space the export fills, in
/// brick red, or all of it when it does not fit (EX13).
fn room_bar(ui: &mut egui::Ui, needed: Option<u64>, free: u64) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 4.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, theme::border());
    let Some(needed) = needed else {
        return;
    };
    let share = if free == 0 {
        1.0
    } else {
        (needed as f64 / free as f64).min(1.0) as f32
    };
    let mut filled = rect;
    filled.set_width((rect.width() * share).max(2.0));
    let color = if share >= 1.0 {
        theme::brick_hover()
    } else {
        theme::brick()
    };
    painter.rect_filled(filled, 0.0, color);
}

/// A shot in the list of takes: its number, its name, which shows it on
/// the Direct tab, and its chosen take, which can be changed. A shot with
/// no chosen take is marked by a brick bar at its left (EX14).
fn take_row(ui: &mut egui::Ui, id: ShotId, shot: &Shot) -> Option<Action> {
    const HEIGHT: f32 = 40.0;
    const COMBO_WIDTH: f32 = 140.0;
    let mut action = None;
    let missing = shot.chosen_take().is_none();
    let response = ui
        .horizontal(|ui| {
            ui.set_min_height(HEIGHT);
            ui.add_space(12.0);
            ui.spacing_mut().item_spacing.x = 10.0;
            let number = RichText::new(format!("{}.{}", id.scene + 1, id.shot + 1))
                .size(12.0)
                .monospace()
                .color(theme::text_dim());
            ui.add_sized(Vec2::new(28.0, HEIGHT), egui::Label::new(number));
            let name = if missing {
                RichText::new(shot.name()).color(theme::brick_hover())
            } else {
                RichText::new(shot.name())
            };
            ui.scope(|ui| {
                ui.set_max_width((ui.available_width() - COMBO_WIDTH - 20.0).max(0.0));
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                if ui
                    .add(egui::Link::new(name))
                    .on_hover_text(t!("export-skipped-link-hint"))
                    .clicked()
                {
                    action = Some(Action::ShowShot(id));
                }
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(8.0);
                if let Some(take) = take_picker(ui, id, shot, COMBO_WIDTH) {
                    action = Some(Action::SetChosen(id, take));
                }
            });
        })
        .response;
    if missing {
        let mut bar = response.rect;
        bar.set_width(3.0);
        ui.painter().rect_filled(bar, 0.0, theme::brick());
    }
    action
}

#[cfg(test)]
mod tests {
    use eframe::egui::{Pos2, Rect};

    use super::*;
    use brick_project::FrameRate;

    #[test]
    fn a_take_picked_from_the_list_is_chosen() {
        let dir = tempfile::tempdir().unwrap();
        let mut project =
            Project::create(&dir.path().join("Film"), "Film", FrameRate::default()).unwrap();
        let scene = project.add_scene("Scene").unwrap();
        let id = project.add_shot(scene, "Shot").unwrap();
        project.add_take(id).unwrap();
        project.add_take(id).unwrap();
        project.set_chosen_take(id, Some(1)).unwrap();
        let shot = project.shot(id).unwrap();

        let ctx = egui::Context::default();
        let mut time = 0.0;
        let mut picked = Vec::new();
        // Runs one UI frame of the picker, keeping what it reports.
        let mut frame = |events: Vec<egui::Event>| {
            time += 0.05;
            let input = egui::RawInput {
                time: Some(time),
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0))),
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                picked.extend(take_picker(ui, id, shot, 200.0));
            });
            output.textures_delta.clear();
        };
        frame(Vec::new());
        // What can be clicked, from the top down: the picker, then the rows
        // of its list while it is open.
        let clickable = || {
            let mut rects: Vec<Rect> = ctx.viewport(|v| {
                v.prev_pass
                    .widgets
                    .layers()
                    .flat_map(|(_, w)| w.iter())
                    .filter(|w| w.sense.senses_click())
                    .map(|w| w.rect)
                    .collect()
            });
            rects.sort_by(|a, b| a.top().total_cmp(&b.top()));
            rects
        };
        let mut click = |at: Pos2| {
            let button = |pressed| egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            frame(vec![egui::Event::PointerMoved(at)]);
            frame(vec![button(true)]);
            frame(vec![button(false)]);
            frame(Vec::new());
        };
        // Opens the list and picks its row `row`: no chosen take, then the
        // takes in order.
        let mut pick = |row: usize| {
            click(clickable()[0].center());
            // The list's rows, inside the list that can be clicked too.
            let list = clickable().split_off(1);
            let rows: Vec<Rect> = list
                .iter()
                .copied()
                .filter(|r| !list.iter().any(|o| o != r && r.contains_rect(*o)))
                .collect();
            assert_eq!(rows.len(), 3, "the list shows every take: {list:?}");
            click(rows[row].center());
        };

        pick(2);
        // Picking the take already chosen changes nothing.
        pick(1);
        pick(0);
        assert_eq!(picked, [Some(2), None]);
    }
}
