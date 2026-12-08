//! The main window: menu bar, tab bar, active tab, and status bar (U3, W2),
//! and opening, creating, copying, and closing projects (F1-F10).

use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui::{self, Align, Layout, RichText};

use crate::animation::{self, AnimationTab, Sidebar};
use crate::app_settings::{AppSettingsAction, AppSettingsDialog, CaptureSettings};
use crate::audio_tab::AudioTab;
use crate::awake::KeepAwake;
use crate::camera::{CameraEvent, CameraSettings, Cameras, Capture, Connection, Control, Setting};
use crate::cinematography::{self, CinematographyTab};
use crate::controls::{BUTTON_HEIGHT, Icon, PICK_WIDTH, ToolButton};
use crate::direct::DirectTab;
use crate::export::{self, ExportTab};
use crate::file_dialog;
use crate::file_menu::{self, FileAction};
use crate::help::{self, HelpAction, HelpDialog};
use crate::keymap::{self, Command, Shortcut};
use crate::lighting::{self, LightingTab, Lights};
use crate::media::ShotMedia;
use crate::picker;
use crate::project::{self, Project, ShotKey};
use crate::project_dialog::{DialogKind, DialogResult, ProjectDialog};
use crate::project_settings::{ProjectSettingsDialog, SettingsAction};
use crate::script_view::{FilmLength, format_length};
use crate::settings::Settings;
use crate::theme;
use crate::ui_scale;

/// Size of each tab's title.
const TAB_TEXT: f32 = 15.0;
/// Side of the icon before each tab's title.
const TAB_ICON: f32 = 16.0;
/// Space between each tab's icon and its title.
const TAB_ICON_GAP: f32 = 8.0;

/// The stages of a project, in the order the user moves through them (W2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tab {
    Direct,
    Audio,
    Lighting,
    Cinematography,
    Animation,
    Export,
}

impl Tab {
    pub const ALL: [Tab; 6] = [
        Tab::Direct,
        Tab::Audio,
        Tab::Lighting,
        Tab::Cinematography,
        Tab::Animation,
        Tab::Export,
    ];

    /// The name the tab is remembered by in the settings (W10).
    pub fn key(self) -> &'static str {
        match self {
            Tab::Direct => "direct",
            Tab::Audio => "audio",
            Tab::Lighting => "lighting",
            Tab::Cinematography => "cinematography",
            Tab::Animation => "animation",
            Tab::Export => "export",
        }
    }

    pub fn from_key(key: &str) -> Option<Tab> {
        Tab::ALL.into_iter().find(|tab| tab.key() == key)
    }

    pub fn title(self) -> String {
        match self {
            Tab::Direct => t!("tab-direct"),
            Tab::Audio => t!("tab-audio"),
            Tab::Lighting => t!("tab-lighting"),
            Tab::Cinematography => t!("tab-cinematography"),
            Tab::Animation => t!("tab-animation"),
            Tab::Export => t!("tab-export"),
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            Tab::Direct => Icon::Clapperboard,
            Tab::Audio => Icon::Speaker,
            Tab::Lighting => Icon::FilmLight,
            Tab::Cinematography => Icon::Camera,
            Tab::Animation => Icon::BouncingBall,
            Tab::Export => Icon::Export,
        }
    }
}

pub struct BrickApp {
    /// Woken from background threads, such as when a capture is written.
    ctx: egui::Context,
    tab: Tab,
    project: Option<Project>,
    direct: DirectTab,
    audio: AudioTab,
    lighting: LightingTab,
    cinematography: CinematographyTab,
    animation: AnimationTab,
    export: ExportTab,
    /// The lights on the set, set as the Lighting tab keys them (LT3, LT4).
    lights: Lights,
    /// A capture waiting for the lights to be set for its frame (LT11).
    held_capture: Option<HeldCapture>,
    /// The active shot's audio and reference video, shared by the Audio
    /// and Animation tabs (AU1-AU12).
    media: ShotMedia,
    cameras: Cameras,
    /// What the camera was asked for and has not answered yet.
    pending: Pending,
    /// The shot whose camera settings were last applied to the open camera
    /// (CT7).
    applied_shot: Option<ShotKey>,
    settings: Settings,
    dialog: Option<ProjectDialog>,
    /// The system's dialog for choosing a project to open, while it is open.
    open_picker: Option<file_dialog::Pending<PathBuf>>,
    /// The open Help menu dialog (F13, F16).
    help: Option<HelpDialog>,
    /// The open Project Settings dialog (F20).
    project_settings: Option<ProjectSettingsDialog>,
    /// The open Settings dialog (F21).
    app_settings: Option<AppSettingsDialog>,
    copy: Option<CopyJob>,
    /// The window title last sent to the window.
    title: String,
    #[cfg(target_os = "macos")]
    native_menu: Option<file_menu::NativeMenu>,
    /// Errors shown at the top of the window until dismissed (U5).
    errors: Vec<String>,
    /// The minimum window size last sent to the window (U4, U10).
    min_window_size: Option<egui::Vec2>,
    /// Keeps the computer awake while a project is open (F25).
    keep_awake: KeepAwake,
}

/// Where a capture is saved once the camera delivers it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CaptureTarget {
    /// A test shot of a shot (CT5).
    Test(ShotKey),
    /// A frame inserted into a take at a timeline position (AT13).
    Frame { shot: ShotKey, take: u32, at: usize },
}

/// What the camera was asked for and has not answered yet, so each answer
/// reaches the shot it was asked for, wherever that shot has moved to.
#[derive(Default)]
struct Pending {
    /// Where the running capture goes.
    capture: Option<CaptureTarget>,
    /// Setting changes the user asked for that the camera has not confirmed
    /// yet, with the shot to save them to (CT7).
    settings: Vec<(ShotKey, Setting, String)>,
}

/// What to do with something the camera did.
enum Answer {
    /// Save a setting the camera confirmed to the shot it was asked for
    /// (CT7).
    Setting(ShotKey, Setting, String),
    /// Save a capture where it was asked for (CT5, AT13).
    Capture {
        target: CaptureTarget,
        capture: Capture,
        settings: Box<CameraSettings>,
        preview: Option<Vec<u8>>,
    },
    /// Warn that a picture was taken with the lens stabilizer on (C16).
    StabilizerOn,
    /// Show an error (U5).
    Error(String),
}

impl Pending {
    /// What `event` asks of the program. `capturing` is whether the camera
    /// is still taking a picture, which an error does not stop.
    fn answer(&mut self, event: CameraEvent, capturing: bool) -> Option<Answer> {
        match event {
            // Changes asked of a camera before it opened are never answered.
            CameraEvent::Connected => {
                self.settings.clear();
                None
            }
            CameraEvent::SettingChanged(setting, value) => {
                let index = self
                    .settings
                    .iter()
                    .position(|(_, s, v)| *s == setting && *v == value)?;
                let (key, _, _) = self.settings.remove(index);
                Some(Answer::Setting(key, setting, value))
            }
            CameraEvent::Captured {
                capture,
                settings,
                preview,
            } => Some(match self.capture.take() {
                Some(target) => Answer::Capture {
                    target,
                    capture,
                    settings,
                    preview,
                },
                None => Answer::Error(t!("error-unexpected-capture")),
            }),
            CameraEvent::StabilizerOn => Some(Answer::StabilizerOn),
            CameraEvent::Error(message) => {
                if !capturing {
                    self.capture = None;
                }
                Some(Answer::Error(message))
            }
        }
    }
}

/// How long closing a project waits for a running capture to be written (F9).
const CAPTURE_TIMEOUT: Duration = Duration::from_secs(30);

/// The longest a capture waits for the lights to be set for its frame
/// (LT11).
const LIGHTS_TIMEOUT: Duration = Duration::from_secs(5);

/// A frame to capture once the lights are set for it (LT11).
#[derive(Debug, Clone, Copy)]
struct HeldCapture {
    shot: ShotKey,
    take: u32,
    at: usize,
    since: Instant,
}

/// A Save Project As copy running on a background thread (F6).
struct CopyJob {
    dest: PathBuf,
    done: mpsc::Receiver<project::Result<()>>,
}

impl BrickApp {
    /// `from_args` is the project given on the command line. Without one the
    /// last opened project is opened (R9).
    pub fn new(ctx: &egui::Context, from_args: Option<project::Result<Project>>) -> Self {
        let (settings, settings_error) = Settings::load();
        let cameras = Cameras::new(ctx, settings.last_camera().map(str::to_owned));
        let mut app = Self::with(ctx, settings, cameras);
        if let Some(e) = settings_error {
            app.errors
                .push(t!("error-read-settings", error = e.to_string()));
        }
        #[cfg(target_os = "macos")]
        match file_menu::NativeMenu::install(ctx) {
            Ok(menu) => app.native_menu = Some(menu),
            Err(e) => app
                .errors
                .push(t!("error-create-menu-bar", error = e.to_string())),
        }

        match from_args {
            Some(Ok(project)) => app.set_project(project),
            Some(Err(e)) => app
                .errors
                .push(t!("error-open-project", error = e.to_string())),
            None => app.open_last_project(),
        }
        app
    }

    /// The program with `settings` and `cameras`, and no project open.
    fn with(ctx: &egui::Context, settings: Settings, cameras: Cameras) -> Self {
        theme::apply(ctx, settings.theme());
        ui_scale::apply(ctx, settings.ui_scale());
        keymap::install(ctx, settings.keymap());
        Self {
            ctx: ctx.clone(),
            tab: Tab::Direct,
            project: None,
            direct: DirectTab::default(),
            audio: AudioTab::default(),
            lighting: LightingTab::default(),
            cinematography: CinematographyTab::default(),
            animation: AnimationTab::default(),
            export: ExportTab::default(),
            lights: Lights::default(),
            held_capture: None,
            media: ShotMedia::default(),
            cameras,
            pending: Pending::default(),
            applied_shot: None,
            settings,
            dialog: None,
            open_picker: None,
            help: None,
            project_settings: None,
            app_settings: None,
            copy: None,
            title: String::new(),
            #[cfg(target_os = "macos")]
            native_menu: None,
            errors: Vec::new(),
            min_window_size: None,
            keep_awake: KeepAwake::new(t!("keep-awake-reason")),
        }
    }

    /// Opens the last opened project, or explains why it could not be opened
    /// and leaves the project picker showing (R9). A project closed with
    /// Close Project (F8) is not reopened, and none is when Settings says
    /// to start at the project picker (F33).
    fn open_last_project(&mut self) {
        if self.settings.project_closed() || !self.settings.reopen_last_project() {
            return;
        }
        let Some(last) = self.settings.recent().first().cloned() else {
            return;
        };
        if !last.exists() {
            self.errors.push(t!(
                "error-last-project-missing",
                path = last.path.display().to_string()
            ));
            return;
        }
        match Project::open(&last.path) {
            Ok(project) => self.set_project(project),
            Err(e) => self.errors.push(t!(
                "error-open-last-project",
                path = last.path.display().to_string(),
                error = e.to_string()
            )),
        }
    }
}

impl eframe::App for BrickApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        theme::apply(&ctx, self.settings.theme());
        self.update_min_window_size(&ctx);
        self.update_title(&ctx);
        self.poll_copy(&ctx);
        // Nothing may change the open project while it is being copied or
        // exported, so a project chosen meanwhile waits for that to end.
        if !self.busy()
            && let Some(path) = file_dialog::take(&mut self.open_picker)
        {
            self.open_project(&path);
        }
        self.keep_awake
            .set(self.project.is_some() && self.settings.keep_awake());
        if let Some(e) = self.keep_awake.error() {
            self.errors.push(t!("error-keep-awake", error = e));
        }
        let live_tab = matches!(
            self.tab,
            Tab::Lighting | Tab::Cinematography | Tab::Animation
        );
        self.cameras
            .set_live_view(self.project.is_some() && live_tab);
        self.cameras
            .set_camera_screen(self.settings.camera_screen());
        self.cameras
            .set_turn_off_stabilizer(self.settings.turn_off_stabilizer());
        // Only the Cinematography tab previews the depth of field (CT17).
        self.cameras.set_depth_of_field_preview(
            self.project.is_some()
                && self.tab == Tab::Cinematography
                && self.cinematography.depth_of_field_preview(),
        );
        if self.project.is_some()
            && self.tab == Tab::Animation
            && !self.dialog_open()
            && !self.busy()
        {
            self.animation.read_keys(&ctx);
        } else {
            self.animation.stop();
        }
        if self.project.is_some()
            && self.tab == Tab::Cinematography
            && !self.dialog_open()
            && !self.busy()
        {
            self.cinematography.read_keys(&ctx);
        } else {
            self.cinematography.cancel_countdown();
        }
        if self.project.is_some() && self.tab == Tab::Audio && !self.dialog_open() && !self.busy() {
            self.audio.read_keys(&ctx);
        } else {
            self.audio.stop();
            // Every sound is heard off the Audio tab (AU15).
            self.media.set_solo(Vec::new());
        }
        if self.project.is_some()
            && self.tab == Tab::Lighting
            && !self.dialog_open()
            && !self.busy()
        {
            self.lighting.read_keys(&ctx);
        } else {
            self.lighting.stop();
        }
        // The Home Assistant server and DMX output picked in Settings (F31).
        self.lights.configure(self.settings.lighting());
        if self.project.is_some() && self.tab == Tab::Export && !self.dialog_open() && !self.busy()
        {
            self.export.read_keys(&ctx);
        } else {
            self.export.stop();
        }
        // The capture delay picked in Settings (F26).
        let delay = self.settings.capture_delay();
        self.animation.set_capture_delay(delay);
        self.cinematography.set_capture_delay(delay);
        // Whether frames are heard while scrubbing audio (F30).
        self.audio.set_scrub_audio(self.settings.scrub_audio());
        // The default X-sheet column titles picked in Settings (F29).
        self.animation
            .set_xsheet_titles(self.settings.xsheet_titles());
        let events = self.cameras.poll();
        self.camera_events(events);
        self.poll_saved();
        self.apply_shot_camera();
        if let Some(project) = &mut self.project {
            self.media.update(&ctx, project, &mut self.errors);
        }

        let mut actions = Vec::new();
        #[cfg(target_os = "macos")]
        if let Some(menu) = &mut self.native_menu {
            // A shortcut being recorded in Settings must reach the dialog,
            // not the menu (K3).
            let recording = self.app_settings.as_ref().is_some_and(|d| d.recording());
            let keymap = keymap::current(&ctx);
            menu.update(
                self.project.is_some(),
                self.settings.recent(),
                self.settings.theme(),
                self.settings.ui_scale(),
                self.tab,
                (!recording).then_some(&*keymap),
            );
            actions.extend(menu.poll());
        }
        // Tabs can be switched during an export (F19), so the shortcuts are
        // read then too; file_action ignores the File menu ones.
        if !self.dialog_open() && self.copy.is_none() {
            #[cfg(target_os = "macos")]
            let menu = self.native_menu.as_ref();
            #[cfg(target_os = "macos")]
            let in_menu = |command: Command, shortcut: Shortcut| {
                menu.is_some_and(|m| m.handles(command, shortcut))
            };
            #[cfg(not(target_os = "macos"))]
            let in_menu = |_: Command, _: Shortcut| false;
            actions.extend(file_menu::shortcuts(&ctx, self.project.is_some(), in_menu));
        }
        #[cfg(not(target_os = "macos"))]
        {
            egui::Panel::top("menu_bar")
                .frame(menu_bar_frame())
                .show(ui, |ui| {
                    let has_project = self.project.is_some();
                    actions.extend(file_menu::menu_bar(
                        ui,
                        has_project,
                        self.settings.recent(),
                        self.settings.theme(),
                        self.settings.ui_scale(),
                        self.tab,
                    ));
                });
        }

        if self.project.is_some() {
            egui::Panel::top("tab_bar")
                .frame(bar_frame())
                .show(ui, |ui| self.tab_bar(ui));
        }

        let film = self.project.as_ref().map(|project| {
            self.direct.update_script(&ctx, project);
            self.direct.film_length(project, self.settings.estimate())
        });
        // The status bar describes the open project, so the project picker
        // goes without it.
        if let (Some(project), Some(film)) = (&self.project, &film) {
            egui::Panel::bottom("status_bar")
                .frame(bar_frame())
                .show(ui, |ui| {
                    status_bar(ui, project, film, self.cameras.connection());
                });
        }

        if !self.errors.is_empty() {
            egui::Panel::top("errors")
                .frame(
                    egui::Frame::new()
                        .fill(theme::error_background())
                        .inner_margin(egui::Margin::symmetric(12, 8)),
                )
                .show(ui, |ui| self.error_list(ui));
        }

        egui::CentralPanel::no_frame().show(ui, |ui| {
            if self.project.is_some() {
                self.tab_content(ui);
            } else {
                actions.extend(picker::ui(ui, self.settings.recent()));
            }
        });
        // The shot's audio plays with the animation, unless muted, and on
        // the Audio tab (AU8, AU12, AU13).
        let cue = match self.tab {
            Tab::Animation if !self.settings.animation().muted => self.animation.cue(),
            Tab::Audio => self.audio.cue(),
            _ => None,
        };
        self.media.follow(cue.filter(|_| self.project.is_some()));
        // The lights follow the Lighting tab's playhead, and the Animation
        // tab's capture point, and a capture waits for them (LT8, LT11).
        self.drive_lights();
        self.release_capture();
        for error in self.lights.errors() {
            if !self.errors.contains(&error) {
                self.errors.push(error);
            }
        }

        self.show_dialog(&ctx);
        self.show_help(&ctx);
        self.show_project_settings(&ctx);
        self.show_app_settings(&ctx);
        if let Some(copy) = &self.copy {
            copying(&ctx, &copy.dest);
        }

        for action in actions {
            self.file_action(&ctx, action);
        }
    }

    fn on_exit(&mut self) {
        self.export.cancel();
        self.finish_capture();
        if let Some(project) = &mut self.project {
            self.direct.commit_edits(project, &mut self.errors);
        }
    }
}

// Opening, creating, copying, and closing projects (F3-F9).
impl BrickApp {
    fn file_action(&mut self, ctx: &egui::Context, action: FileAction) {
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
                self.app_settings = Some(AppSettingsDialog::new(
                    self.settings.project_location(),
                    self.settings.frame_rate(),
                    self.settings.keep_awake(),
                    self.settings.scrub_audio(),
                    self.settings.reopen_last_project(),
                    CaptureSettings {
                        delay: self.settings.capture_delay(),
                        frame_averaging: self.settings.frame_averaging(),
                        camera_screen: self.settings.camera_screen(),
                        turn_off_stabilizer: self.settings.turn_off_stabilizer(),
                        stabilizer_warning: self.settings.stabilizer_warning(),
                    },
                    self.settings.estimate(),
                    self.settings.xsheet_titles(),
                    self.settings.lighting().clone(),
                    self.settings.keymap(),
                ));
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
            FileAction::Theme(_)
            | FileAction::UiScale(_)
            | FileAction::Tab(_)
            | FileAction::Settings => {
                unreachable!("handled above")
            }
        }
    }

    /// Keeps the minimum window size (U4) in step with the UI scale (U10).
    fn update_min_window_size(&mut self, ctx: &egui::Context) {
        let monitor = ctx.input(|i| i.viewport().monitor_size);
        let size =
            ui_scale::min_window_size(crate::MIN_WINDOW_SIZE, self.settings.ui_scale(), monitor);
        if self.min_window_size != Some(size) {
            ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(size));
            self.min_window_size = Some(size);
        }
    }

    /// Whether a dialog is open, which takes the keyboard from the tabs.
    fn dialog_open(&self) -> bool {
        self.dialog.is_some()
            || self.help.is_some()
            || self.project_settings.is_some()
            || self.app_settings.is_some()
            || self.lighting.dialog_open()
            || self.animation.dialog_open()
    }

    /// Whether the open project is being copied (F6) or exported (EX9).
    fn busy(&self) -> bool {
        self.copy.is_some() || self.export.is_running()
    }

    /// Runs an entry of the Help menu (F12-F16).
    fn help_action(&mut self, action: HelpAction) {
        match action {
            HelpAction::Shortcuts => self.help = Some(HelpDialog::Shortcuts),
            HelpAction::About => self.help = Some(HelpDialog::About),
            HelpAction::ReportBug => {
                if let Err(e) = help::report_bug() {
                    self.errors
                        .push(t!("error-open-bug-report", error = e.to_string()));
                }
            }
            HelpAction::OpenLogFolder => {
                if let Err(e) = help::open_log_folder() {
                    self.errors.push(e);
                }
            }
        }
    }

    /// Shows the Settings dialog (F21) and saves what it asks.
    fn show_app_settings(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.app_settings.take() else {
            return;
        };
        match dialog.show(ctx) {
            None => {}
            Some(AppSettingsAction::Cancel) => return,
            Some(AppSettingsAction::Save {
                project_location,
                frame_rate,
                keep_awake,
                scrub_audio,
                reopen_last_project,
                capture,
                estimate,
                xsheet_titles,
                lighting,
                keymap,
            }) => {
                let saved = self
                    .settings
                    .set_project_location(project_location)
                    .and_then(|()| self.settings.set_frame_rate(frame_rate))
                    .and_then(|()| self.settings.set_keep_awake(keep_awake))
                    .and_then(|()| self.settings.set_scrub_audio(scrub_audio))
                    .and_then(|()| self.settings.set_reopen_last_project(reopen_last_project))
                    .and_then(|()| self.settings.set_capture_delay(capture.delay))
                    .and_then(|()| self.settings.set_frame_averaging(capture.frame_averaging))
                    .and_then(|()| self.settings.set_camera_screen(capture.camera_screen))
                    .and_then(|()| {
                        self.settings
                            .set_turn_off_stabilizer(capture.turn_off_stabilizer)
                    })
                    .and_then(|()| {
                        self.settings
                            .set_stabilizer_warning(capture.stabilizer_warning)
                    })
                    .and_then(|()| self.settings.set_estimate(estimate))
                    .and_then(|()| self.settings.set_xsheet_titles(xsheet_titles))
                    .and_then(|()| self.settings.set_lighting(*lighting))
                    .and_then(|()| self.settings.set_keymap(&keymap));
                keymap::install(ctx, self.settings.keymap());
                match saved {
                    Ok(()) => return,
                    Err(e) => {
                        dialog.set_error(t!("error-save-settings", error = e.to_string()));
                    }
                }
            }
        }
        self.app_settings = Some(dialog);
    }

    /// Shows the Project Settings dialog (F20) and carries out what it asks.
    fn show_project_settings(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.project_settings.take() else {
            return;
        };
        let Some(project) = &mut self.project else {
            return;
        };
        match dialog.show(ctx) {
            None => {}
            Some(SettingsAction::Cancel) => return,
            Some(SettingsAction::Save { name, frame_rate }) => {
                let saved = project
                    .set_name(&name)
                    .map_err(|e| t!("error-rename-project", error = e.to_string()))
                    .and_then(|()| {
                        project
                            .set_frame_rate(frame_rate)
                            .map_err(|e| t!("error-save-frame-rate", error = e.to_string()))
                    });
                if let Err(e) = self.settings.add_recent(project.root(), project.name()) {
                    self.errors
                        .push(t!("error-save-recent", error = e.to_string()));
                }
                match saved {
                    Ok(()) => return,
                    Err(e) => dialog.set_error(e),
                }
            }
            Some(SettingsAction::EmptyTrash) => {
                match project.empty_trash() {
                    // Frame edits and audio changes whose files were in
                    // the trash can no longer be undone (AT11, AU14).
                    Ok(()) => {
                        self.animation.clear_history();
                        self.audio.clear_history();
                    }
                    Err(e) => dialog.set_error(t!("error-empty-trash", error = e.to_string())),
                }
                dialog.measure(project);
            }
            Some(SettingsAction::ClearCache) => {
                if let Err(e) = project.clear_cache() {
                    dialog.set_error(t!("error-clear-cache", error = e.to_string()));
                }
                dialog.measure(project);
            }
        }
        self.project_settings = Some(dialog);
    }

    fn show_help(&mut self, ctx: &egui::Context) {
        let Some(dialog) = self.help else {
            return;
        };
        match dialog.show(ctx) {
            Ok(open) => {
                if !open {
                    self.help = None;
                }
            }
            Err(e) => self.errors.push(e),
        }
    }

    /// Opens the project in `path` in place of the open one (F4, F9). The
    /// open project stays open if the new one cannot be opened.
    fn open_project(&mut self, path: &Path) {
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
    fn set_project(&mut self, mut project: Project) {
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

    /// Shows `tab` and remembers it for the next time a project is opened
    /// (W10).
    fn show_tab(&mut self, tab: Tab) {
        self.tab = tab;
        if let Err(e) = self.settings.set_tab(tab) {
            self.errors
                .push(t!("error-save-tab", error = e.to_string()));
        }
    }

    /// Closes the open project and returns to the project picker (F8, F9).
    /// Every change is already on disk (P6), so there is nothing to ask.
    fn close_project(&mut self) {
        self.finish_capture();
        if let Some(project) = &mut self.project {
            self.direct.commit_edits(project, &mut self.errors);
        }
        self.project = None;
        self.direct = DirectTab::default();
        self.audio = AudioTab::default();
        self.lighting = LightingTab::default();
        self.lights.forget();
        self.held_capture = None;
        self.media = ShotMedia::default();
        self.cinematography = CinematographyTab::default();
        self.animation = AnimationTab::default();
        self.export = ExportTab::default();
        self.pending.settings.clear();
        self.applied_shot = None;
        self.tab = Tab::Direct;
    }

    /// Waits for a running capture and writes it before the project closes
    /// (F9, P7).
    fn finish_capture(&mut self) {
        if self.cameras.is_capturing() {
            let events = self.cameras.finish_capture(CAPTURE_TIMEOUT);
            self.camera_events(events);
        }
        if self.pending.capture.take().is_some() {
            self.errors.push(t!("error-capture-unfinished"));
        }
        self.held_capture = None;
        if let Some(project) = &mut self.project {
            project.finish_saving();
        }
        self.poll_saved();
    }

    fn show_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        match dialog.show(ctx) {
            None => self.dialog = Some(dialog),
            Some(DialogResult::Cancel) => {}
            Some(DialogResult::Submit {
                dest,
                name,
                frame_rate,
            }) => match dialog.kind() {
                DialogKind::New => match Project::create(&dest, &name, frame_rate) {
                    Ok(project) => {
                        self.close_project();
                        self.set_project(project);
                    }
                    Err(e) => {
                        dialog.set_error(t!("error-create-project", error = e.to_string()));
                        self.dialog = Some(dialog);
                    }
                },
                DialogKind::SaveAs => self.start_copy(dest, name),
            },
        }
    }

    /// Copies the open project on a background thread so the window keeps
    /// drawing while large RAW files are copied (F6).
    fn start_copy(&mut self, dest: PathBuf, name: String) {
        let Some(project) = &mut self.project else {
            return;
        };
        self.direct.commit_edits(project, &mut self.errors);
        // The copy holds every capture already taken.
        project.finish_saving();
        self.poll_saved();
        let Some(project) = &self.project else {
            return;
        };
        let source = project.root().to_owned();
        let (sender, done) = mpsc::channel();
        let job_dest = dest.clone();
        thread::spawn(move || {
            let _ = sender.send(project::copy_project(&source, &job_dest, &name));
        });
        self.copy = Some(CopyJob { dest, done });
    }

    fn poll_copy(&mut self, ctx: &egui::Context) {
        let Some(copy) = &self.copy else {
            return;
        };
        let result = match copy.done.try_recv() {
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

    fn update_title(&mut self, ctx: &egui::Context) {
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

impl BrickApp {
    fn tab_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for tab in Tab::ALL {
                let selected = self.tab == tab;
                let color = if selected {
                    theme::on_brick()
                } else {
                    theme::text()
                };
                let text = RichText::new(tab.title()).size(TAB_TEXT).color(color);
                // Room for the tab's icon before its title, painted once
                // the button has laid it out.
                let icon = egui::IdSalt::new(("tab_icon", tab));
                let atoms = (egui::Atom::custom(icon, egui::Vec2::splat(TAB_ICON)), text);
                let button = egui::Button::new(atoms)
                    .gap(TAB_ICON_GAP)
                    .min_size(egui::vec2(140.0, 32.0))
                    .fill(if selected {
                        theme::brick()
                    } else {
                        theme::surface()
                    });
                let response = button.atom_ui(ui);
                if let Some(rect) = response.rect(icon) {
                    tab.icon().paint(ui.painter(), rect, color);
                }
                if response.clicked() {
                    self.show_tab(tab);
                }
            }
            if self.tab == Tab::Animation {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    self.xsheet_button(ui);
                    ui.add_space(4.0);
                    self.drawing_button(ui);
                    ui.add_space(4.0);
                    self.reference_button(ui);
                });
            }
        });
    }

    /// The button at the right of the tab bar that shows and hides the
    /// Animation tab's X-sheet (AT26).
    fn xsheet_button(&mut self, ui: &mut egui::Ui) {
        let mut remembered = self.settings.animation();
        let shown = remembered.sidebar() == Sidebar::XSheet;
        let (name, hint) = if shown {
            (t!("anim-hide-xsheet"), t!("anim-hide-xsheet-hint"))
        } else {
            (t!("anim-show-xsheet"), t!("anim-show-xsheet-hint"))
        };
        let hint = keymap::hint(ui.ctx(), Command::XSheet, hint);
        let button = ToolButton::icon(Icon::XSheet, name)
            .min_width(BUTTON_HEIGHT)
            .toggle(shown);
        if ui.add(button).on_hover_text(hint).clicked() {
            remembered.toggle_xsheet();
            self.save_animation(remembered);
        }
    }

    /// The button beside the X-sheet's that shows and hides the Animation
    /// tab's drawing panel (AT28).
    fn drawing_button(&mut self, ui: &mut egui::Ui) {
        let mut remembered = self.settings.animation();
        let shown = remembered.sidebar() == Sidebar::Drawing;
        let (name, hint) = if shown {
            (t!("anim-hide-drawing"), t!("anim-hide-drawing-hint"))
        } else {
            (t!("anim-show-drawing"), t!("anim-show-drawing-hint"))
        };
        let hint = keymap::hint(ui.ctx(), Command::Drawing, hint);
        let button = ToolButton::icon(Icon::Pencil, name)
            .min_width(BUTTON_HEIGHT)
            .toggle(shown);
        if ui.add(button).on_hover_text(hint).clicked() {
            remembered.toggle_drawing();
            self.save_animation(remembered);
        }
    }

    /// The button beside the drawing panel's that shows and hides the
    /// reference video, with the arrow beside it opening a menu that picks whether it
    /// shows in the X-sheet's place or in a window of its own (AU10, AU11).
    fn reference_button(&mut self, ui: &mut egui::Ui) {
        let mut remembered = self.settings.animation();
        let shown = remembered.reference_shown;
        // The right to left layout puts the arrow first.
        ui.spacing_mut().item_spacing.x = 0.0;
        let pick = ToolButton::icon(Icon::Collapse, t!("anim-reference-pick"))
            .min_width(PICK_WIDTH)
            .toggle(shown);
        let pick = ui.add(pick).on_hover_text(t!("anim-reference-pick"));
        let (name, hint) = if shown {
            (t!("anim-hide-reference"), t!("anim-hide-reference-hint"))
        } else {
            (t!("anim-show-reference"), t!("anim-show-reference-hint"))
        };
        let hint = keymap::hint(ui.ctx(), Command::Reference, hint);
        let toggle = ToolButton::icon(Icon::Film, name)
            .min_width(BUTTON_HEIGHT)
            .toggle(shown);
        let toggle = ui.add(toggle).on_hover_text(hint);
        if toggle.clicked() {
            remembered.toggle_reference();
        }
        let button = toggle.rect.union(pick.rect);
        egui::Popup::menu(&pick)
            .anchor(button)
            .align(egui::RectAlign::BOTTOM_END)
            .align_alternatives(&[egui::RectAlign::TOP_END])
            .show(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for (window, label, hint) in [
                    (
                        false,
                        t!("anim-reference-beside"),
                        t!("anim-reference-beside-hint"),
                    ),
                    (
                        true,
                        t!("anim-reference-window"),
                        t!("anim-reference-window-hint"),
                    ),
                ] {
                    let item = ToolButton::text(label)
                        .min_width(200.0)
                        .toggle(shown && remembered.reference_window == window);
                    if ui.add(item).on_hover_text(hint).clicked() {
                        remembered.show_reference_in(window);
                    }
                }
            });
        self.save_animation(remembered);
    }

    /// Saves what the Animation tab keeps in the application settings
    /// (P11).
    fn save_animation(&mut self, remembered: animation::Remembered) {
        if let Err(e) = self.settings.set_animation(remembered) {
            self.errors
                .push(t!("error-save-animation", error = e.to_string()));
        }
    }

    fn error_list(&mut self, ui: &mut egui::Ui) {
        let mut dismissed = None;
        for (index, error) in self.errors.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.label(error);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button(t!("dismiss")).clicked() {
                        dismissed = Some(index);
                    }
                });
            });
        }
        if let Some(index) = dismissed {
            self.errors.remove(index);
        }
    }

    fn tab_content(&mut self, ui: &mut egui::Ui) {
        let Some(project) = &mut self.project else {
            return;
        };
        match self.tab {
            Tab::Direct => {
                let estimate = self.settings.estimate();
                self.direct.ui(ui, project, estimate, &mut self.errors);
            }
            Tab::Audio => {
                // Its layout, saved with the application settings (P11).
                let mut remembered = self.settings.audio();
                self.audio.ui(
                    ui,
                    project,
                    &mut self.media,
                    &mut self.errors,
                    &mut remembered,
                );
                if let Err(e) = self.settings.set_audio(remembered) {
                    self.errors
                        .push(t!("error-save-audio-layout", error = e.to_string()));
                }
            }
            Tab::Lighting => {
                // Its layout and whether the lights follow it, saved with the
                // application settings (P11).
                let mut remembered = self.settings.lighting_tab();
                let server = self.settings.lighting().home_assistant.clone();
                self.lighting.ui(
                    ui,
                    project,
                    &mut self.cameras,
                    &server,
                    &mut self.errors,
                    &mut remembered,
                );
                if let Err(e) = self.settings.set_lighting_tab(remembered) {
                    self.errors
                        .push(t!("error-save-lighting-layout", error = e.to_string()));
                }
            }
            Tab::Cinematography => {
                let mut actions = Vec::new();
                // The scope shown, whether the scopes are collapsed, and the
                // controls' width, saved with the application settings (P11).
                let mut remembered = self.settings.cinematography();
                self.cinematography.ui(
                    ui,
                    project,
                    &mut self.cameras,
                    &mut remembered,
                    &mut actions,
                );
                if let Err(e) = self.settings.set_cinematography(remembered) {
                    self.errors
                        .push(t!("error-save-cinematography", error = e.to_string()));
                }
                for action in actions {
                    self.cinematography_action(action);
                }
            }
            Tab::Animation => {
                let mut actions = Vec::new();
                // Window layout, saved with the application settings (P11).
                let mut remembered = self.settings.animation();
                self.animation.ui(
                    ui,
                    project,
                    &mut self.cameras,
                    &mut self.media,
                    &mut self.errors,
                    &mut actions,
                    &mut remembered,
                );
                if let Err(e) = self.settings.set_animation(remembered) {
                    self.errors
                        .push(t!("error-save-animation", error = e.to_string()));
                }
                for action in actions {
                    self.animation_action(action);
                }
            }
            Tab::Export => match self.export.ui(ui, project, &mut self.errors) {
                // A shot left out of the export, shown on the Direct tab to
                // choose its take (EX12).
                Some(export::Action::ShowShot(shot)) => {
                    self.direct
                        .show_shot(&self.ctx, project, shot, &mut self.errors);
                    self.show_tab(Tab::Direct);
                }
                // A take chosen on the Export tab (EX14).
                Some(export::Action::SetChosen(shot, take)) => {
                    if let Err(e) = project.set_chosen_take(shot, take) {
                        self.errors.push(e.to_string());
                    }
                }
                None => {}
            },
        }
    }
}

// Cameras (C5-C7, CT5, CT7).
impl BrickApp {
    fn cinematography_action(&mut self, action: cinematography::Action) {
        let active_key = self.active_shot_key();
        match action {
            cinematography::Action::Connect(id) => {
                self.cameras.connect(&id);
                if let Err(e) = self.settings.set_last_camera(&id) {
                    self.errors
                        .push(t!("error-save-last-camera", error = e.to_string()));
                }
            }
            cinematography::Action::Set(setting, value) => {
                if let Some(key) = active_key {
                    self.cameras.set(setting, &value);
                    self.pending.settings.push((key, setting, value));
                }
            }
            cinematography::Action::TestShot => {
                if let Some(key) = active_key
                    && self.cameras.capture(false)
                {
                    self.pending.capture = Some(CaptureTarget::Test(key));
                }
            }
            cinematography::Action::Focus(drive) => {
                self.cameras.drive_focus(drive);
            }
            cinematography::Action::UseTestSettings(number) => {
                self.use_test_settings(number);
            }
            cinematography::Action::Guides(guides) => {
                if let Some(project) = &mut self.project
                    && let Err(e) = project.set_guides(guides)
                {
                    self.errors
                        .push(t!("error-save-guides", error = e.to_string()));
                }
            }
        }
    }

    fn animation_action(&mut self, action: animation::Action) {
        match action {
            animation::Action::Capture { at } => {
                let Some(project) = &self.project else {
                    return;
                };
                let Some(take) = project.active() else {
                    return;
                };
                let Some(shot) = project.shot(take.shot_id()).map(|s| s.key()) else {
                    return;
                };
                // Taken once the lights are set for its frame (LT11).
                if self.held_capture.is_none() {
                    self.held_capture = Some(HeldCapture {
                        shot,
                        take: take.take,
                        at,
                        since: Instant::now(),
                    });
                }
            }
        }
    }

    /// Sets the lights to how the active shot keys them: on the Lighting
    /// tab, at its playhead while they follow it, and on the Animation tab,
    /// on the frame the next capture takes. On other tabs they are left as
    /// they are (LT8, LT11).
    fn drive_lights(&mut self) {
        let Some(project) = &self.project else {
            return;
        };
        if project.lights().is_empty() {
            return;
        }
        let looks = match self.tab {
            Tab::Lighting => self
                .lighting
                .followed()
                .map(|(frame, keys)| lighting::looks(project, keys, frame)),
            Tab::Animation => project.active().and_then(|take| {
                let shot = project.shot(take.shot_id())?;
                let index = self.animation.capture_index(project)?;
                let frame = u32::try_from(index + 1).ok()?;
                Some(lighting::looks(project, shot.lighting(), frame))
            }),
            _ => None,
        };
        if let Some(looks) = looks {
            self.lights.show(project.lights(), &looks);
        }
    }

    /// Takes the capture held for the lights once they are set for its
    /// frame, or once they have taken too long (LT11).
    fn release_capture(&mut self) {
        let Some(held) = self.held_capture else {
            return;
        };
        if !self.lights.settled() && held.since.elapsed() < LIGHTS_TIMEOUT {
            self.ctx.request_repaint_after(Duration::from_millis(5));
            return;
        }
        self.held_capture = None;
        if self.cameras.capture(true) {
            self.pending.capture = Some(CaptureTarget::Frame {
                shot: held.shot,
                take: held.take,
                at: held.at,
            });
        }
    }

    fn camera_events(&mut self, events: Vec<CameraEvent>) {
        for event in events {
            if matches!(event, CameraEvent::Connected) {
                self.applied_shot = None;
            }
            match self.pending.answer(event, self.cameras.is_capturing()) {
                None => {}
                Some(Answer::Setting(key, setting, value)) => {
                    self.save_shot_setting(key, setting, value);
                }
                Some(Answer::Capture {
                    target: CaptureTarget::Test(key),
                    capture,
                    settings,
                    ..
                }) => self.save_test_shot(key, capture, *settings),
                Some(Answer::Capture {
                    target: CaptureTarget::Frame { shot, take, at },
                    capture,
                    preview,
                    ..
                }) => self.save_frame(shot, take, at, capture, preview),
                Some(Answer::StabilizerOn) => {
                    let warning = t!("warning-stabilizer-on");
                    if self.settings.stabilizer_warning() && !self.errors.contains(&warning) {
                        self.errors.push(warning);
                    }
                }
                Some(Answer::Error(message)) => self.errors.push(message),
            }
        }
    }

    /// Starts writing a test shot to its shot's `tests/` folder (CT5). It
    /// shows once it is written ([`BrickApp::poll_saved`]).
    fn save_test_shot(&mut self, key: ShotKey, capture: Capture, settings: CameraSettings) {
        let target = self
            .project
            .as_mut()
            .and_then(|p| Some((p.find_shot(key)?, p)));
        let Some((shot, project)) = target else {
            self.errors.push(t!("error-test-shot-orphaned"));
            return;
        };
        if let Err(e) = project.add_test_shot(shot, capture, settings) {
            self.errors
                .push(t!("error-save-test-shot", error = e.to_string()));
        }
    }

    /// Starts writing a captured frame into its take at the capture point
    /// (AT13). It joins the take once it is written (P7,
    /// [`BrickApp::poll_saved`]).
    fn save_frame(
        &mut self,
        shot: ShotKey,
        take: u32,
        at: usize,
        capture: Capture,
        preview: Option<Vec<u8>>,
    ) {
        let target = self.project.as_mut().and_then(|p| {
            let id = p.find_shot(shot)?.take(take);
            p.take(id)?;
            Some((id, p))
        });
        let Some((id, project)) = target else {
            self.errors.push(t!("error-frame-orphaned"));
            return;
        };
        if let Err(e) = project.add_frame(id, at, capture, preview) {
            self.errors
                .push(t!("error-save-frame", error = e.to_string()));
        }
    }

    /// Shows the captures that finished writing in the background (AT12).
    /// A frame that could not be saved leaves the take unchanged (C7).
    fn poll_saved(&mut self) {
        let Some(project) = &mut self.project else {
            return;
        };
        for saved in project.poll_saved() {
            match saved {
                project::Saved::Frame {
                    shot,
                    take,
                    at,
                    before,
                    after,
                } => {
                    if let Some(id) = project.find_shot(shot).map(|s| s.take(take)) {
                        self.animation.captured(project, id, at, before, after);
                    }
                }
                project::Saved::FrameFailed(e) => self
                    .errors
                    .push(t!("error-save-frame", error = e.to_string())),
                project::Saved::Test { shot, number } => {
                    if self.applied_shot == Some(shot) {
                        self.cinematography.show_test(number);
                    }
                }
                project::Saved::TestFailed(e) => self
                    .errors
                    .push(t!("error-save-test-shot", error = e.to_string())),
            }
        }
    }

    /// Makes a test shot's settings the active shot's settings and sets the
    /// camera to them (CT11).
    fn use_test_settings(&mut self, number: u32) {
        let Some(project) = &mut self.project else {
            return;
        };
        let Some(id) = project.active().map(|take| take.shot_id()) else {
            return;
        };
        let Some(key) = project.shot(id).map(|shot| shot.key()) else {
            return;
        };
        if let Err(e) = project.use_test_settings(id, number) {
            self.errors
                .push(t!("error-use-test-settings", error = e.to_string()));
            return;
        }
        // Changes still on their way to the camera must not overwrite the
        // new settings when they arrive.
        self.pending.settings.retain(|(k, _, _)| *k != key);
        self.applied_shot = None;
    }

    fn active_shot_key(&self) -> Option<ShotKey> {
        let project = self.project.as_ref()?;
        Some(project.shot(project.active()?.shot_id())?.key())
    }

    fn save_shot_setting(&mut self, key: ShotKey, setting: Setting, value: String) {
        let Some(project) = &mut self.project else {
            return;
        };
        let Some(shot) = project.find_shot(key) else {
            return;
        };
        let Some(mut camera) = project.shot(shot).map(|s| s.camera().clone()) else {
            return;
        };
        camera.set(setting, Some(value));
        if let Err(e) = project.set_shot_camera(shot, &camera) {
            self.errors
                .push(t!("error-save-camera-settings", error = e.to_string()));
        }
    }

    /// Sets the camera to the active shot's saved settings whenever the
    /// active shot or the camera changes, so every take of a shot uses the
    /// same exposure (CT7). Settings the shot has not saved yet are taken
    /// from Settings where it has a default for them (F27), and otherwise
    /// from the camera, and saved.
    fn apply_shot_camera(&mut self) {
        if !self.cameras.is_connected() {
            return;
        }
        let Some(project) = &mut self.project else {
            return;
        };
        let Some(id) = project.active().map(|take| take.shot_id()) else {
            return;
        };
        let Some(shot) = project.shot(id) else {
            return;
        };
        if self.applied_shot == Some(shot.key()) {
            return;
        }
        self.applied_shot = Some(shot.key());
        let saved = shot.camera().clone();
        let current = self.cameras.settings().clone();
        let defaults = self.settings.camera_defaults();
        let (changes, complete) = shot_camera(&saved, &current, &defaults, self.cameras.controls());
        for (setting, value) in changes {
            self.cameras.set(setting, &value);
        }
        if complete != saved
            && let Err(e) = project.set_shot_camera(id, &complete)
        {
            self.errors
                .push(t!("error-save-camera-settings", error = e.to_string()));
        }
    }
}

/// The settings a camera is set to for a shot, and the shot's settings with
/// every setting the camera offers filled in (CT7). A setting the shot saved
/// is used; one it did not is taken from `defaults` where the camera offers
/// that value (F27), and otherwise left as the camera has it.
fn shot_camera(
    saved: &CameraSettings,
    current: &CameraSettings,
    defaults: &CameraSettings,
    controls: &[Control],
) -> (Vec<(Setting, String)>, CameraSettings) {
    let mut changes = Vec::new();
    let mut complete = saved.clone();
    for control in controls {
        let setting = control.setting;
        let default = defaults
            .get(setting)
            .filter(|value| control.choices.iter().any(|c| c == value));
        match saved.get(setting).or(default) {
            Some(value) => {
                if current.get(setting) != Some(value) {
                    changes.push((setting, value.to_owned()));
                }
                complete.set(setting, Some(value.to_owned()));
            }
            None => complete.set(setting, current.get(setting).map(str::to_owned)),
        }
    }
    (changes, complete)
}

/// Shown while Save Project As copies the project (F6).
fn copying(ctx: &egui::Context, dest: &Path) {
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

fn status_bar(ui: &mut egui::Ui, project: &Project, film: &FilmLength, camera: &Connection) {
    let take = project.active().and_then(|id| {
        let scene = project.scene(id.scene)?;
        let shot = project.shot(id.shot_id())?;
        Some((
            t!(
                "status-active-take",
                scene = scene.name(),
                shot = shot.name(),
                take = id.take
            ),
            project.take(id)?.frames().len(),
        ))
    });
    ui.horizontal(|ui| {
        let camera = match camera {
            Connection::None => t!("status-camera-none"),
            Connection::Connecting(info) => {
                t!("status-camera-connecting", name = info.name.as_str())
            }
            Connection::Connected(info) => t!("status-camera-connected", name = info.name.as_str()),
            Connection::Lost(info, _) => t!("status-camera-lost", name = info.name.as_str()),
        };
        status_item(ui, &t!("status-camera"), &camera);
        ui.separator();
        match &take {
            Some((label, _)) => status_item(ui, &t!("status-active"), label),
            None => status_item(ui, &t!("status-active"), &t!("status-no-take")),
        }
        // Right-to-left layouts place widgets in reverse, so add them last first.
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let frames = take.as_ref().map_or(0, |(_, frames)| *frames);
            status_item_reversed(ui, &t!("status-frames"), &frames.to_string());
            ui.separator();
            let fps = t!("fps", fps = project.frame_rate().fps());
            status_item_reversed(ui, &t!("status-frame-rate"), &fps);
            ui.separator();
            status_item_reversed(
                ui,
                &t!("status-film-recorded"),
                &format_length(film.recorded),
            )
            .on_hover_text(t!("status-film-recorded-hint"));
            ui.separator();
            let percent = match film.percent() {
                Some(percent) => t!("status-film-percent", percent = percent),
                None => t!("status-film-percent-unknown"),
            };
            status_item_reversed(ui, &t!("status-film-complete"), &percent)
                .on_hover_text(t!("status-film-complete-hint"));
        });
    });
}

fn status_item(ui: &mut egui::Ui, label: &str, value: &str) {
    ui.label(RichText::new(label).color(theme::text_dim()));
    ui.label(value);
}

/// A status item in a right-to-left layout. Returns both labels as one, so
/// a tooltip shows over either.
fn status_item_reversed(ui: &mut egui::Ui, label: &str, value: &str) -> egui::Response {
    let value = ui.label(value);
    value | ui.label(RichText::new(label).color(theme::text_dim()))
}

#[cfg(not(target_os = "macos"))]
fn menu_bar_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(theme::background())
        .inner_margin(egui::Margin::symmetric(4, 2))
}

fn bar_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(theme::surface())
        .inner_margin(egui::Margin::symmetric(8, 6))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn control(setting: Setting, choices: &[&str]) -> Control {
        Control {
            setting,
            choices: choices.iter().map(|c| (*c).to_owned()).collect(),
        }
    }

    fn settings(values: &[(Setting, &str)]) -> CameraSettings {
        let mut settings = CameraSettings::default();
        for (setting, value) in values {
            settings.set(*setting, Some((*value).to_owned()));
        }
        settings
    }

    #[test]
    fn a_new_shot_takes_the_default_frames_averaged() {
        let controls = [
            control(Setting::Gain, &["0", "10"]),
            control(Setting::FrameAveraging, &["1", "2", "4", "8", "16"]),
        ];
        let current = settings(&[(Setting::Gain, "10"), (Setting::FrameAveraging, "1")]);
        let defaults = settings(&[(Setting::FrameAveraging, "4")]);

        // Nothing saved: the camera's gain and the default averaging.
        let (changes, complete) =
            shot_camera(&CameraSettings::default(), &current, &defaults, &controls);
        assert_eq!(changes, [(Setting::FrameAveraging, "4".to_owned())]);
        assert_eq!(
            complete,
            settings(&[(Setting::Gain, "10"), (Setting::FrameAveraging, "4")])
        );

        // A shot that saved its own keeps it.
        let saved = settings(&[(Setting::Gain, "0"), (Setting::FrameAveraging, "2")]);
        let (changes, complete) = shot_camera(&saved, &current, &defaults, &controls);
        assert_eq!(
            changes,
            [
                (Setting::Gain, "0".to_owned()),
                (Setting::FrameAveraging, "2".to_owned())
            ]
        );
        assert_eq!(complete, saved);
    }

    #[test]
    fn a_default_the_camera_does_not_offer_is_left_out() {
        let controls = [control(Setting::Iso, &["100", "200"])];
        let current = settings(&[(Setting::Iso, "100")]);
        let defaults = settings(&[(Setting::FrameAveraging, "4")]);
        let (changes, complete) =
            shot_camera(&CameraSettings::default(), &current, &defaults, &controls);
        assert!(changes.is_empty());
        assert_eq!(complete, current);

        let controls = [control(Setting::FrameAveraging, &["1", "2"])];
        let (changes, complete) =
            shot_camera(&CameraSettings::default(), &current, &defaults, &controls);
        assert!(changes.is_empty());
        assert_eq!(complete.get(Setting::FrameAveraging), None);
    }

    /// The keys of two shots of a new project.
    fn two_shots() -> (tempfile::TempDir, ShotKey, ShotKey) {
        let dir = tempfile::tempdir().unwrap();
        let mut project = Project::create(
            &dir.path().join("Film"),
            "Film",
            project::FrameRate::default(),
        )
        .unwrap();
        let scene = project.add_scene("Scene").unwrap();
        let wide = project.add_shot(scene, "Wide").unwrap();
        let close = project.add_shot(scene, "Close").unwrap();
        let key = |id| project.shot(id).unwrap().key();
        let keys = (key(wide), key(close));
        (dir, keys.0, keys.1)
    }

    fn changed(value: &str) -> CameraEvent {
        CameraEvent::SettingChanged(Setting::Iso, value.to_owned())
    }

    fn captured() -> CameraEvent {
        CameraEvent::Captured {
            capture: Capture {
                full: crate::camera::Original {
                    extension: "jpg".into(),
                    data: vec![1],
                },
                high_res: vec![1],
            },
            settings: Box::default(),
            preview: None,
        }
    }

    fn saved_to(answer: Option<Answer>) -> Option<(ShotKey, String)> {
        match answer {
            Some(Answer::Setting(key, Setting::Iso, value)) => Some((key, value)),
            _ => None,
        }
    }

    fn captured_for(answer: Option<Answer>) -> Option<CaptureTarget> {
        match answer {
            Some(Answer::Capture { target, .. }) => Some(target),
            _ => None,
        }
    }

    #[test]
    fn a_confirmed_setting_is_saved_to_the_shot_it_was_asked_for() {
        let (_dir, wide, close) = two_shots();
        let mut pending = Pending::default();
        pending.settings.push((wide, Setting::Iso, "200".into()));
        pending.settings.push((close, Setting::Iso, "400".into()));

        assert_eq!(
            saved_to(pending.answer(changed("400"), false)),
            Some((close, "400".into()))
        );
        // A change the user did not ask for is not saved to any shot.
        assert!(pending.answer(changed("800"), false).is_none());
        assert_eq!(
            saved_to(pending.answer(changed("200"), false)),
            Some((wide, "200".into()))
        );
        assert!(pending.settings.is_empty());
    }

    #[test]
    fn a_capture_is_saved_where_it_was_asked_for_once() {
        let (_dir, wide, _) = two_shots();
        let mut pending = Pending::default();
        let target = CaptureTarget::Frame {
            shot: wide,
            take: 1,
            at: 3,
        };
        pending.capture = Some(target);
        assert_eq!(
            captured_for(pending.answer(captured(), false)),
            Some(target)
        );
        // A picture nobody asked for is not saved anywhere.
        assert!(matches!(
            pending.answer(captured(), false),
            Some(Answer::Error(_))
        ));
    }

    #[test]
    fn an_error_while_the_camera_still_captures_leaves_the_capture_its_place() {
        let (_dir, wide, _) = two_shots();
        let mut pending = Pending::default();
        let target = CaptureTarget::Test(wide);
        pending.capture = Some(target);
        // A settings change failed while the camera takes the picture.
        assert!(matches!(
            pending.answer(CameraEvent::Error("busy".into()), true),
            Some(Answer::Error(_))
        ));
        assert_eq!(
            captured_for(pending.answer(captured(), false)),
            Some(target)
        );

        // Once the camera has stopped, an error means the capture failed.
        pending.capture = Some(target);
        pending.answer(CameraEvent::Error("unplugged".into()), false);
        assert_eq!(pending.capture, None);
    }

    const STILL: &str = "still";

    /// A camera whose live view and captures are small gray pictures.
    struct Still;

    impl crate::camera::Camera for Still {
        fn controls(&self) -> Vec<Control> {
            Vec::new()
        }

        fn settings(&self) -> CameraSettings {
            CameraSettings::default()
        }

        fn set(&mut self, _: Setting, _: &str) -> crate::camera::Result<()> {
            Ok(())
        }

        fn set_live_view(&mut self, _: bool) -> crate::camera::Result<()> {
            Ok(())
        }

        fn live_view(&mut self) -> crate::camera::Result<crate::camera::Frame> {
            // About as often as a camera gives them.
            thread::sleep(Duration::from_millis(10));
            Ok(crate::camera::Frame {
                width: 64,
                height: 48,
                rgba: vec![128; 64 * 48 * 4],
            })
        }

        fn capture(&mut self) -> crate::camera::Result<Capture> {
            let picture = image::RgbImage::from_pixel(96, 64, image::Rgb([128, 128, 128]));
            let mut jpeg = Vec::new();
            image::codecs::jpeg::JpegEncoder::new(std::io::Cursor::new(&mut jpeg))
                .encode_image(&picture)
                .unwrap();
            Capture::from_jpeg(jpeg)
        }
    }

    /// Always finds the one camera, [`Still`].
    struct StillPort;

    impl crate::camera::Backend for StillPort {
        fn detect(&mut self) -> Vec<crate::camera::CameraInfo> {
            vec![crate::camera::CameraInfo {
                id: STILL.into(),
                name: "Still".into(),
            }]
        }

        fn open(&mut self, _: &str) -> crate::camera::Result<Box<dyn crate::camera::Camera>> {
            Ok(Box::new(Still))
        }
    }

    /// A Home Assistant server that reads one request, and answers it only
    /// once told to.
    fn held_server() -> (String, mpsc::Sender<()>) {
        use std::io::{BufRead, BufReader, Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let (answer, told) = mpsc::channel();
        thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut length = 0;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap();
                }
                if line == "\r\n" {
                    break;
                }
            }
            reader.read_exact(&mut vec![0; length]).unwrap();
            let _ = told.recv();
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n[]"
            );
        });
        (url, answer)
    }

    /// Calls `done` until it says so, failing after ten seconds.
    fn wait_for(mut done: impl FnMut() -> bool) {
        let started = Instant::now();
        while !done() {
            assert!(started.elapsed() < Duration::from_secs(10), "timed out");
            thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn a_capture_waits_for_the_lights_and_keeps_its_live_view_preview() {
        let dir = tempfile::tempdir().unwrap();
        let mut project = Project::create(
            &dir.path().join("Film"),
            "Film",
            project::FrameRate::default(),
        )
        .unwrap();
        let scene = project.add_scene("Scene").unwrap();
        let shot = project.add_shot(scene, "Shot").unwrap();
        let take = project.add_take(shot).unwrap();
        project.set_active(Some(take)).unwrap();
        // A Home Assistant light keyed for the first frame.
        let light = project
            .add_light(project::Light {
                id: 0,
                name: "Key".into(),
                rest: None,
                output: project::Output::HomeAssistant(project::Entity {
                    entity: "light.key".into(),
                    dims: true,
                    ..project::Entity::default()
                }),
            })
            .unwrap();
        let mut lighting = project::ShotLighting::default();
        lighting.set_key(
            light,
            project::Key {
                frame: 1,
                look: project::Look {
                    intensity: 80.0,
                    color: None,
                },
                fade: project::Fade::Linear,
            },
        );
        project.set_lighting(shot, lighting).unwrap();

        let (url, answer) = held_server();
        let mut settings = Settings::unsaved();
        settings
            .set_lighting(lighting::LightingSettings {
                home_assistant: lighting::home_assistant::HomeAssistantSettings {
                    url,
                    token: "token".into(),
                },
                ..lighting::LightingSettings::default()
            })
            .unwrap();
        let ctx = egui::Context::default();
        let cameras = Cameras::with_backends(&ctx, Some(STILL.into()), vec![Box::new(StillPort)]);
        let mut app = BrickApp::with(&ctx, settings, cameras);
        app.set_project(project);
        app.tab = Tab::Animation;
        app.lights.configure(app.settings.lighting());
        wait_for(|| {
            app.cameras.set_live_view(true);
            let events = app.cameras.poll();
            app.camera_events(events);
            app.cameras.is_connected()
        });

        // Captured at the end of the take, on frame 1, whose look the light
        // is sent. The capture waits until the light is set (LT11).
        app.animation_action(animation::Action::Capture { at: 0 });
        for _ in 0..50 {
            app.drive_lights();
            app.release_capture();
            assert!(app.pending.capture.is_none() && !app.cameras.is_capturing());
            thread::sleep(Duration::from_millis(2));
        }
        answer.send(()).unwrap();
        wait_for(|| {
            app.drive_lights();
            app.release_capture();
            app.pending.capture.is_some()
        });
        wait_for(|| {
            let events = app.cameras.poll();
            app.camera_events(events);
            !app.cameras.is_capturing()
        });
        app.finish_capture();
        assert!(app.errors.is_empty(), "{:?}", app.errors);

        let project = app.project.as_ref().unwrap();
        assert_eq!(project.take(take).unwrap().frames(), [1]);
        // Kept with the live view frame of the moment as its preview (P14).
        let low = project.frame_path(take, 1, project::Preview::Low);
        assert_ne!(low, project.frame_path(take, 1, project::Preview::High));
        assert!(low.exists());
    }

    #[test]
    fn settings_open_neither_behind_a_dialog_nor_during_a_copy() {
        let ctx = egui::Context::default();
        let cameras = Cameras::with_backends(&ctx, None, Vec::new());
        let mut app = BrickApp::with(&ctx, Settings::unsaved(), cameras);
        app.file_action(&ctx, FileAction::New);
        assert!(app.dialog.is_some());
        app.file_action(&ctx, FileAction::Settings);
        assert!(app.app_settings.is_none());
        app.dialog = None;
        // While the project is copied (F21).
        let (_copied, done) = mpsc::channel();
        app.copy = Some(CopyJob {
            dest: PathBuf::new(),
            done,
        });
        app.file_action(&ctx, FileAction::Settings);
        assert!(app.app_settings.is_none());
        app.copy = None;
        app.file_action(&ctx, FileAction::Settings);
        assert!(app.app_settings.is_some());
    }

    #[test]
    fn changes_asked_of_a_camera_before_it_opened_are_forgotten() {
        let (_dir, wide, _) = two_shots();
        let mut pending = Pending::default();
        pending.settings.push((wide, Setting::Iso, "200".into()));
        assert!(pending.answer(CameraEvent::Connected, false).is_none());
        assert!(pending.answer(changed("200"), false).is_none());
    }

    /// The program must launch in under 100 ms (R14), most of which goes to
    /// opening its window and starting the graphics API. What the program
    /// does itself on the way to its first frame must take under half of
    /// that even unoptimized: its window's icon, the program made with no
    /// project open, and the first frame of the project picker (P2), Buddy
    /// and all, made ready for the graphics card. Screens of one and two
    /// pixels to the point are tried, each launched up to three times in
    /// case the other tests running beside this one hold it up.
    #[test]
    fn does_its_part_of_launching_in_half_the_time() {
        const LAUNCH: Duration = Duration::from_millis(100);
        for scale in [1.0, 2.0] {
            let mut took = Vec::new();
            while took.len() < 3 && took.last().is_none_or(|took| *took >= LAUNCH / 2) {
                took.push(launch(scale));
            }
            assert!(
                took.last().is_some_and(|took| *took < LAUNCH / 2),
                "{took:?} at {scale} pixels to the point"
            );
        }
    }

    /// How long the program takes to do its part of launching
    /// ([`does_its_part_of_launching_in_half_the_time`]) on a screen of
    /// `scale` pixels to the point.
    fn launch(scale: f32) -> Duration {
        let start = Instant::now();
        let icon = crate::window_icon();
        let ctx = egui::Context::default();
        crate::install(&ctx);
        let cameras = Cameras::with_backends(&ctx, None, Vec::new());
        let mut app = BrickApp::with(&ctx, Settings::unsaved(), cameras);
        let viewport = egui::ViewportInfo {
            native_pixels_per_point: Some(scale),
            ..Default::default()
        };
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                crate::MIN_WINDOW_SIZE,
            )),
            viewports: std::iter::once((egui::ViewportId::ROOT, viewport)).collect(),
            ..Default::default()
        };
        let mut frame = eframe::Frame::_new_kittest();
        let mut output = ctx.run_ui(input, |ui| eframe::App::ui(&mut app, ui, &mut frame));
        let meshes = ctx.tessellate(output.shapes, output.pixels_per_point);
        let took = start.elapsed();

        assert_eq!(icon.rgba.len(), (icon.width * icon.height * 4) as usize);
        assert!(app.project.is_none() && !meshes.is_empty());
        // The fonts, and Buddy, its silhouette, and the wordmark.
        let textures = output.textures_delta.set.len();
        assert!(textures >= 4, "{textures} textures");
        // No renderer takes them.
        output.textures_delta.clear();
        took
    }
}
