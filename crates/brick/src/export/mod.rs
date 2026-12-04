//! The Export tab: writes frames out of the project as a numbered image
//! sequence (W6, EX1-EX10), with a preview of what is exported and how
//! much room it takes (EX11-EX13).
//!
//! The tab only reads the project (EX5).

mod estimate;
mod preview;
mod sequence;

use std::path::PathBuf;
use std::time::Duration;

use eframe::egui::{self, Align, Layout, RichText, Vec2};

use crate::direct::{dim, format_duration, panel_frame, section_title};
use crate::project::{Project, ShotId};
use crate::theme;

use estimate::{Estimate, Size, format_bytes};
use preview::Preview;
use sequence::{Format, Job, Options, Outcome, Plan, Scope};

pub use preview::Action;

/// Heights frames can be scaled down to (EX4, EX10).
const HEIGHTS: [u32; 5] = [2160, 1440, 1080, 720, 480];

/// How the last export ended, shown until the next one.
enum Finished {
    Done { frames: usize, dest: PathBuf },
    Canceled,
}

#[derive(Default)]
pub struct ExportTab {
    scope: Scope,
    options: Options,
    /// The destination folder as typed or picked (EX1).
    dest: String,
    job: Option<Job>,
    finished: Option<Finished>,
    /// What is exported, played back (EX11, EX12).
    preview: Preview,
    /// How much room it takes (EX13).
    estimate: Estimate,
}

impl ExportTab {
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
        self.poll(ui.ctx(), errors);
        let mut action = None;

        egui::Panel::left("export_tree")
            .resizable(true)
            .default_size(300.0)
            .min_size(240.0)
            .frame(panel_frame())
            .show(ui, |ui| self.tree(ui, project));

        let plan = Plan::new(project, self.scope);
        egui::Panel::right("export_settings")
            .resizable(true)
            .default_size(360.0)
            .min_size(300.0)
            .frame(panel_frame())
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        if let Some(shot) = self.summary(ui, project, &plan) {
                            action = Some(Action::ShowShot(shot));
                        }
                        ui.add_space(24.0);
                        self.settings(ui, project);
                        ui.add_space(24.0);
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

    fn poll(&mut self, ctx: &egui::Context, errors: &mut Vec<String>) {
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

    fn tree(&mut self, ui: &mut egui::Ui, project: &Project) {
        ui.label(section_title(&t!("export-what")));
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
                    ui.add(button).clicked()
                };

                let film = RichText::new(t!("export-film")).strong();
                let scenes = dim(t!("count-scenes", count = project.scenes().len()));
                if row(ui, self.scope == Scope::Film, film, scenes) {
                    self.select(Scope::Film);
                }
                ui.add_space(6.0);

                for (scene_index, scene) in project.scenes().iter().enumerate() {
                    let label =
                        RichText::new(format!("{}   {}", scene_index + 1, scene.name())).strong();
                    let shots = dim(t!("count-shots", count = scene.shots().len()));
                    let selected = self.scope == Scope::Scene(scene_index);
                    if row(ui, selected, label, shots) {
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
                        if row(ui, self.scope == Scope::Shot(id), label, right) {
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
                            if row(ui, self.scope == Scope::Take(take_id), label, right) {
                                self.select(Scope::Take(take_id));
                            }
                        }
                    }
                    ui.add_space(6.0);
                }
            });
    }

    fn select(&mut self, scope: Scope) {
        self.scope = scope;
        self.finished = None;
    }

    /// What is exported and how long it plays. Returns a shot left out that
    /// was clicked, to choose its take (EX12).
    fn summary(&mut self, ui: &mut egui::Ui, project: &Project, plan: &Plan) -> Option<ShotId> {
        ui.label(section_title(&t!("export-title")));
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
        ui.label(RichText::new(title).size(18.0).strong());
        let explanation = match self.scope {
            Scope::Take(_) => t!("export-take-explanation"),
            Scope::Film | Scope::Scene(_) | Scope::Shot(_) => t!("export-chosen-explanation"),
        };
        ui.label(dim(explanation));
        ui.add_space(12.0);

        let frames = plan.frames.len();
        let fps = project.frame_rate().fps();
        stat(ui, &t!("export-frames"), &frames.to_string());
        stat(ui, &t!("direct-duration"), &format_duration(frames, fps));
        stat(ui, &t!("direct-frame-rate"), &t!("fps", fps = fps));
        if !matches!(self.scope, Scope::Take(_)) {
            stat(ui, &t!("direct-takes"), &plan.takes.len().to_string());
        }
        let size = self.estimate.size(ui.ctx(), &plan.frames, self.options);
        let size = match size {
            Some(Size::Exact(bytes)) => format_bytes(bytes),
            Some(Size::About(bytes)) => t!("export-size-about", size = format_bytes(bytes)),
            None if self.estimate.is_working() => t!("export-size-working"),
            None => t!("export-size-unknown"),
        };
        stat(ui, &t!("export-size"), &size);

        let mut clicked = None;
        if !plan.skipped.is_empty() {
            ui.add_space(12.0);
            ui.label(
                RichText::new(t!("export-skipped", count = plan.skipped.len()))
                    .color(theme::brick_hover()),
            );
            for &id in &plan.skipped {
                let label = format!(
                    "{}.{}   {}",
                    id.scene + 1,
                    id.shot + 1,
                    shot_name(project, id)
                );
                ui.horizontal(|ui| {
                    ui.add_space(12.0);
                    if ui
                        .link(label)
                        .on_hover_text(t!("export-skipped-link-hint"))
                        .clicked()
                    {
                        clicked = Some(id);
                    }
                });
            }
            ui.label(dim(t!("export-skipped-hint")));
        }
        clicked
    }

    // How and where frames are written (EX1, EX4, EX10)

    fn settings(&mut self, ui: &mut egui::Ui, project: &Project) {
        ui.label(section_title(&t!("export-format")));
        ui.add_space(4.0);
        let format = &mut self.options.format;
        ui.radio_value(format, Format::Original, t!("export-format-original"));
        ui.radio_value(format, Format::Jpeg, t!("export-format-jpeg"));
        ui.radio_value(format, Format::Png, t!("export-format-png"));
        ui.add_space(8.0);

        match self.options.format {
            Format::Original => {
                ui.label(dim(t!("export-original-hint")));
            }
            Format::Jpeg | Format::Png => {
                ui.horizontal(|ui| {
                    ui.label(t!("export-resolution"));
                    let label = |height: Option<u32>| match height {
                        Some(height) => t!("export-height", height = height),
                        None => t!("export-full-resolution"),
                    };
                    egui::ComboBox::from_id_salt("export_height")
                        .selected_text(label(self.options.height))
                        .width(200.0)
                        .show_ui(ui, |ui| {
                            let height = &mut self.options.height;
                            ui.selectable_value(height, None, label(None));
                            for h in HEIGHTS {
                                ui.selectable_value(height, Some(h), label(Some(h)));
                            }
                        });
                });
                ui.label(dim(t!("export-resolution-hint")));
            }
        }
        ui.add_space(24.0);

        ui.label(section_title(&t!("export-destination")));
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let browse = t!("dialog-browse");
            let button_width = 90.0;
            ui.add(
                egui::TextEdit::singleline(&mut self.dest)
                    .hint_text(t!("export-destination-hint"))
                    .desired_width(ui.available_width() - button_width - 8.0),
            );
            if ui
                .add(egui::Button::new(browse).min_size(Vec2::new(button_width, 0.0)))
                .clicked()
            {
                self.browse(project);
            }
        });
        ui.label(dim(t!("export-destination-rule")));
        let dest = PathBuf::from(self.dest.trim());
        if let Some(free) = self.estimate.free_space(&dest) {
            ui.label(dim(t!("export-free-space", size = format_bytes(free))));
        }
    }

    fn browse(&mut self, project: &Project) {
        let mut picker = rfd::FileDialog::new().set_title(t!("export-choose-destination"));
        let current = PathBuf::from(self.dest.trim());
        let start = if current.is_dir() {
            Some(current.as_path())
        } else {
            project.root().parent()
        };
        if let Some(start) = start {
            picker = picker.set_directory(start);
        }
        if let Some(path) = picker.pick_folder() {
            self.dest = path.display().to_string();
            self.finished = None;
        }
    }

    fn export_button(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        plan: &Plan,
        errors: &mut Vec<String>,
    ) {
        let dest = PathBuf::from(self.dest.trim());
        // Room is checked only once the destination is fine, so its
        // problems are told first.
        let mut room = || {
            let needed = self.estimate.size(ui.ctx(), &plan.frames, self.options)?;
            let free = self.estimate.free_space(&dest)?;
            (needed.bytes() > free).then_some((needed, free))
        };
        let mut warning = None;
        let problem = if plan.frames.is_empty() {
            Some(t!("export-error-nothing"))
        } else if let Err(e) = sequence::check_destination(project.root(), &dest) {
            Some(e)
        } else {
            match room() {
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
        let button = egui::Button::new(
            RichText::new(t!("export-start"))
                .size(15.0)
                .color(theme::on_brick()),
        )
        .fill(theme::brick())
        .min_size(Vec2::new(160.0, 34.0));
        let response = ui.add_enabled(problem.is_none(), button);
        if let Some(problem) = &problem {
            ui.label(dim(problem));
        }
        if let Some(warning) = warning {
            ui.label(RichText::new(warning).color(theme::brick_hover()));
        }
        if response.clicked() {
            let ctx = ui.ctx().clone();
            let frames = plan.frames.clone();
            match Job::start(project, frames, dest, self.options, move || {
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
                ui.add_space(12.0);
                ui.label(t!(
                    "export-done",
                    count = *frames,
                    path = dest.display().to_string()
                ));
                if ui.button(t!("export-open-folder")).clicked()
                    && let Err(e) = crate::help::open_external(&dest.to_string_lossy())
                {
                    errors.push(t!(
                        "export-error-open-folder",
                        path = dest.display().to_string(),
                        error = e.to_string()
                    ));
                }
            }
            Some(Finished::Canceled) => {
                ui.add_space(12.0);
                ui.label(dim(t!("export-canceled")));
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

fn shot_name(project: &Project, id: ShotId) -> String {
    match (project.scene(id.scene), project.shot(id)) {
        (Some(scene), Some(shot)) => format!("{}  /  {}", scene.name(), shot.name()),
        _ => String::new(),
    }
}

fn stat(ui: &mut egui::Ui, label: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(dim(label));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(value));
    });
}
