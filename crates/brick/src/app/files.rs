//! Opening, creating, copying, and closing projects (F3-F9).

use super::*;

/// How long quitting waits for a copy to stop.
const COPY_CLOSE: Duration = Duration::from_secs(10);

/// A Save Project As copy running on a background thread (F6).
pub(super) struct CopyJob {
    pub(super) dest: PathBuf,
    pub(super) state: CopyState,
    /// Set to stop the copy, which then removes what it wrote.
    pub(super) cancel: Arc<AtomicBool>,
}

pub(super) enum CopyState {
    Preparing { name: String, since: Instant },
    Writing(mpsc::Receiver<project::Result<()>>),
}

impl BrickApp {
    pub(super) fn file_action(&mut self, ctx: &egui::Context, action: FileAction) {
        // The theme is not project data, so it can change at any time.
        if let FileAction::Theme(choice) = action {
            if let Err(e) = self.settings.set_theme(choice) {
                self.errors
                    .push(t!("error-save-theme", error = e.to_string()));
            }
            theme::apply(ctx, choice);
            return;
        }
        // Neither is the UI scale (U10).
        if let FileAction::UiScale(scale) = action {
            if let Err(e) = self.settings.set_ui_scale(scale) {
                self.errors
                    .push(t!("error-save-ui-scale", error = e.to_string()));
            }
            ui_scale::apply(ctx, scale);
            return;
        }
        // Switching tabs changes no project data, so it works during an
        // export, but not behind a dialog or while copying (F18).
        if let FileAction::Tab(tab) = action {
            if self.project.is_some() && !self.dialog_open() && self.copy.is_none() {
                self.show_tab(tab);
            }
            return;
        }
        // Application settings are not project data, so they can be changed
        // during an export, but not behind another dialog or while copying
        // (F21).
        if action == FileAction::Settings {
            if !self.dialog_open() && self.copy.is_none() {
                let dialog = AppSettingsDialog::new(
                    self.settings.project_location(),
                    self.settings.frame_rate(),
                    self.settings.keep_awake(),
                    self.settings.scrub_audio(),
                    self.settings.reopen_last_project(),
                    self.settings.remember_window(),
                    CaptureSettings {
                        delay: self.settings.capture_delay(),
                        frame_averaging: self.settings.frame_averaging(),
                        anti_flicker: self.settings.anti_flicker(),
                        activity_led: self.settings.activity_led(),
                        black_while_capturing: self.settings.black_while_capturing(),
                        camera_screen: self.settings.camera_screen(),
                        turn_off_stabilizer: self.settings.turn_off_stabilizer(),
                        stabilizer_warning: self.settings.stabilizer_warning(),
                        low_disk_minutes: self.settings.low_disk_minutes(),
                    },
                    self.settings.estimate(),
                    self.settings.xsheet_titles(),
                    self.settings.lighting().clone(),
                    self.settings.sounds().clone(),
                    self.settings.playback_volume(),
                    self.settings.play_side(),
                    self.settings.keymap(),
                );
                self.app_settings = Some(dialog.with_backup_folder(self.settings.backup_folder()));
            }
            return;
        }
        // Nothing may change the open project while it is being copied or
        // exported.
        if self.busy() && action != FileAction::Quit {
            return;
        }
        match action {
            FileAction::New => {
                let location = self.settings.new_project_location();
                self.dialog = Some(ProjectDialog::new(
                    DialogKind::New,
                    "",
                    location.as_deref(),
                    self.settings.frame_rate(),
                ));
            }
            FileAction::Open => {
                if self.open_picker.is_some() {
                    return;
                }
                let mut picker = rfd::AsyncFileDialog::new().set_title(t!("open-project-title"));
                if let Some(parent) = self.project.as_ref().and_then(|p| p.root().parent()) {
                    picker = picker.set_directory(parent);
                }
                self.open_picker = Some(file_dialog::pick_folder(ctx, picker));
            }
            FileAction::OpenRecent(path) => self.open_project(&path),
            FileAction::OpenRecentFolder(path) => {
                if let Err(e) = help::open_external(&path.to_string_lossy()) {
                    self.errors.push(t!(
                        "error-open-folder",
                        path = path.display().to_string(),
                        error = e.to_string()
                    ));
                }
            }
            FileAction::RemoveRecent(path) => {
                if let Err(e) = self.settings.remove_recent(&path) {
                    self.errors
                        .push(t!("error-save-recent", error = e.to_string()));
                }
            }
            FileAction::ClearRecent => {
                if let Err(e) = self.settings.clear_recent() {
                    self.errors
                        .push(t!("error-save-recent", error = e.to_string()));
                }
            }
            FileAction::SaveAs => {
                let Some(project) = &self.project else {
                    return;
                };
                self.dialog = Some(ProjectDialog::new(
                    DialogKind::SaveAs,
                    &t!("project-copy-name", name = project.name()),
                    project.root().parent(),
                    project.frame_rate(),
                ));
            }
            FileAction::ProjectSettings => {
                if let Some(project) = &self.project {
                    self.project_settings = Some(ProjectSettingsDialog::new(project));
                }
            }
            FileAction::Close => {
                self.close_project();
                if let Err(e) = self.settings.set_project_closed() {
                    self.errors
                        .push(t!("error-save-recent", error = e.to_string()));
                }
            }
            FileAction::Quit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            FileAction::Help(action) => self.help_action(action),
            // Only on the Animation tab, and not behind a dialog (F40).
            FileAction::Capture(count) => {
                if file_menu::can_capture(self.project.is_some(), self.tab) && !self.dialog_open() {
                    self.animation.capture_frames(count);
                }
            }
            FileAction::CaptureCustom => {
                if file_menu::can_capture(self.project.is_some(), self.tab) && !self.dialog_open() {
                    self.animation.ask_frames();
                }
            }
            FileAction::Theme(_)
            | FileAction::UiScale(_)
            | FileAction::Tab(_)
            | FileAction::Settings => {
                unreachable!("handled above")
            }
        }
    }

    /// Opens the project in `path` in place of the open one (F4, F9). The
    /// open project stays open if the new one cannot be opened.
    pub(super) fn open_project(&mut self, path: &Path) {
        let same = |root: &Path| match (path.canonicalize(), root.canonicalize()) {
            (Ok(a), Ok(b)) => a == b,
            _ => path == root,
        };
        if self.project.as_ref().is_some_and(|p| same(p.root())) {
            return;
        }
        if !Project::exists(path) {
            self.errors
                .push(t!("error-not-a-project", path = path.display().to_string()));
            return;
        }
        match Project::open(path) {
            Ok(project) => {
                self.close_project();
                self.set_project(project);
            }
            Err(e) => self
                .errors
                .push(t!("error-open-project", error = e.to_string())),
        }
    }

    /// Makes `project` the open project and remembers it as the most recent
    /// one (R9, P11).
    pub(super) fn set_project(&mut self, mut project: Project) {
        self.errors
            .extend(project.recovery_errors().map(|e| e.to_string()));
        logging::info(&format!("Opened project {}", project.root().display()));
        folder_icon::apply(project.root());
        let ctx = self.ctx.clone();
        project.set_waker(Arc::new(move || ctx.request_repaint()));
        if let Err(e) = self.settings.add_recent(project.root(), project.name()) {
            self.errors
                .push(t!("error-save-recent", error = e.to_string()));
        }
        self.project = Some(project);
        self.direct = DirectTab::default();
        self.audio = AudioTab::default();
        self.lighting = LightingTab::default();
        self.lights.forget();
        self.moco = MocoTab::default();
        self.rig.forget();
        self.frame_replaces.clear();
        self.held_capture = None;
        self.media = ShotMedia::default();
        self.cinematography = CinematographyTab::default();
        self.animation = AnimationTab::default();
        self.export = ExportTab::default();
        self.applied_shot = None;
        // The tab last shown, even in another project or before the
        // program was closed (W10).
        self.tab = self.settings.tab();
    }

    /// Closes the open project and returns to the project picker (F8, F9).
    /// Every change is already on disk (P6), so there is nothing to ask.
    pub(super) fn close_project(&mut self) {
        self.finish_capture();
        if let Some(project) = &mut self.project {
            self.direct.commit_edits(project, &mut self.errors);
            self.notes.commit(project, &mut self.errors);
            self.audio.commit(project, &mut self.errors);
        }
        self.summarize_project();
        self.project = None;
        // They were about the project closed (F20).
        self.dialog = None;
        self.project_settings = None;
        self.direct = DirectTab::default();
        self.notes.forget();
        self.audio = AudioTab::default();
        self.lighting = LightingTab::default();
        self.lights.forget();
        self.moco = MocoTab::default();
        self.rig.forget();
        self.frame_replaces.clear();
        self.held_capture = None;
        self.media = ShotMedia::default();
        self.cinematography = CinematographyTab::default();
        self.animation = AnimationTab::default();
        self.export = ExportTab::default();
        self.pending.settings.clear();
        self.applied_shot = None;
        self.tab = Tab::Direct;
    }

    /// Copies the open project on a background thread so the window keeps
    /// drawing while large RAW files are copied (F6).
    pub(super) fn start_copy(&mut self, dest: PathBuf, name: String) {
        let Some(project) = &mut self.project else {
            return;
        };
        let errors = self.errors.len();
        self.direct.commit_edits(project, &mut self.errors);
        self.notes.commit(project, &mut self.errors);
        self.audio.commit(project, &mut self.errors);
        if self.errors.len() == errors {
            self.copy = Some(CopyJob {
                dest,
                state: CopyState::Preparing {
                    name,
                    since: Instant::now(),
                },
                cancel: Arc::default(),
            });
            self.ctx.request_repaint();
        }
    }

    /// Stops a copy under way as the program ends, so no half of one is
    /// left beside the project (F7). A disk that does not answer is not
    /// waited for longer than [`COPY_CLOSE`].
    pub(super) fn cancel_copy(&mut self) {
        if let Some(copy) = self.copy.take()
            && let CopyState::Writing(done) = copy.state
        {
            copy.cancel.store(true, Ordering::Relaxed);
            let _ = done.recv_timeout(COPY_CLOSE);
        }
    }

    // Poll after delivering camera replies, writer results and imports. No
    // new edits can begin between this barrier and opening the copy.
    pub(super) fn poll_copy(&mut self, ctx: &egui::Context, failed: bool) {
        let Some(copy) = &mut self.copy else {
            return;
        };
        let result = match &copy.state {
            CopyState::Preparing { name, since } => {
                if failed {
                    self.copy = None;
                    return;
                }
                let Some(project) = &self.project else {
                    self.copy = None;
                    return;
                };
                if self.held_capture.is_some()
                    || self.cameras.is_capturing()
                    || !self.pending.settings.is_empty()
                {
                    if since.elapsed() >= CAPTURE_TIMEOUT {
                        self.errors.push(t!("camera-reply-timeout"));
                        self.copy = None;
                        return;
                    }
                } else if !project.is_saving() && !self.media.is_importing() {
                    let source = project.root().to_owned();
                    let dest = copy.dest.clone();
                    let name = name.clone();
                    let cancel = Arc::clone(&copy.cancel);
                    let (sender, done) = mpsc::channel();
                    copy.state = CopyState::Writing(done);
                    thread::spawn(move || {
                        let _ = sender.send(project::copy_project(&source, &dest, &name, &cancel));
                    });
                }
                ctx.request_repaint_after(Duration::from_millis(50));
                return;
            }
            CopyState::Writing(done) => done.try_recv(),
        };
        let result = match result {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
                return;
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                Err(project::Error::Invalid(t!("error-copy-stopped")))
            }
        };
        let dest = copy.dest.clone();
        self.copy = None;
        match result {
            Ok(()) => match Project::open(&dest) {
                Ok(project) => {
                    self.close_project();
                    self.set_project(project);
                }
                Err(e) => self
                    .errors
                    .push(t!("error-open-copied-project", error = e.to_string())),
            },
            Err(e) => self
                .errors
                .push(t!("error-save-copy", error = e.to_string())),
        }
    }

    pub(super) fn update_title(&mut self, ctx: &egui::Context) {
        let title = match &self.project {
            Some(project) => t!("window-title-project", name = project.name()),
            None => t!("app-name"),
        };
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }
}
/// Shown while Save Project As copies the project (F6).
pub(super) fn copying(ctx: &egui::Context, dest: &Path) {
    egui::Modal::new(egui::Id::unique("copying_project")).show(ctx, |ui| {
        ui.set_width(420.0);
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(RichText::new(t!("copying-project")).size(17.0).strong());
        });
        ui.add_space(6.0);
        ui.label(RichText::new(dest.display().to_string()).color(theme::text_dim()));
    });
}

impl BrickApp {
    /// Remembers what the open project holds, for the project picker to show
    /// once it is closed (P2).
    pub(super) fn summarize_project(&mut self) {
        let Some(project) = &self.project else {
            return;
        };
        let film = self.direct.film_length(project, self.settings.estimate());
        let summary = summarize(project, &film);
        if let Err(e) = self.settings.summarize_recent(project.root(), summary) {
            self.errors
                .push(t!("error-save-recent", error = e.to_string()));
        }
    }
}

/// What `project` holds, for the project picker (P2). Its cover is the last
/// frame of the active take, or else of the last take with frames.
fn summarize(project: &Project, film: &FilmLength) -> ProjectSummary {
    let takes = || {
        project.scenes().iter().enumerate().flat_map(|(scene, s)| {
            s.shots().iter().enumerate().flat_map(move |(shot, sh)| {
                sh.takes().iter().map(move |take| {
                    let id = project::TakeId {
                        scene,
                        shot,
                        take: take.number(),
                    };
                    (id, take)
                })
            })
        })
    };
    let last_frame = |id: project::TakeId| {
        let image = *project.take(id)?.frames().last()?;
        Some(project.frame_path(id, image, project::Preview::Low))
    };
    let cover = project
        .active()
        .and_then(last_frame)
        .or_else(|| takes().rev().find_map(|(id, _)| last_frame(id)));
    ProjectSummary {
        cover,
        frames: takes().map(|(_, take)| take.frames().len()).sum(),
        recorded: film.recorded,
        total: film.total,
    }
}
