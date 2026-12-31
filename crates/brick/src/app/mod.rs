//! The main window: menu bar, tab bar, active tab, and status bar (U3, W2),
//! and opening, creating, copying, and closing projects (F1-F10).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui::{self, Align, AtomExt as _, Layout, RichText};

use crate::animation::{self, AnimationTab, Sidebar};
use crate::app_settings::{AppSettingsAction, AppSettingsDialog};
use crate::audio_tab::AudioTab;
use crate::camera::{CameraEvent, CameraSettings, Cameras, Capture, Connection, Control, Setting};
use crate::cinematography::{self, CinematographyTab};
use crate::controls::{BUTTON_HEIGHT, Icon, PICK_WIDTH, ToolButton};
use crate::direct::{self, DirectTab};
use crate::disk_space::{self, DiskSpace};
use crate::export::{self, ExportTab};
use crate::file_dialog;
use crate::file_menu::{self, FileAction};
use crate::firmware_keys;
use crate::folder_icon;
use crate::full_screen_viewer::{self, FullScreenViewer};
use crate::help::{self, HelpAction, HelpDialog, HelpOutcome};
use crate::keymap::{self, Command, Shortcut};
use crate::lighting::{self, LightingTab, Lights};
use crate::media::Media;
use crate::moco::{self, MocoTab, Rig};
use crate::notes_panel::NotesPanel;
use crate::number_field;
use crate::pad::Pad;
use crate::picker;
use crate::project_dialog::{DialogKind, DialogResult, ProjectDialog};
use crate::project_settings::{ProjectSettingsDialog, SettingsAction};
use crate::script_view::{FilmLength, format_length};
use crate::settings::{ProjectSummary, Settings};
use crate::theme;
use crate::ui_scale;
use crate::window;
use brick_awake::KeepAwake;
use brick_edit::Replaces;
use brick_log as logging;
use brick_media::sound_effects::{Effect, SoundEffects};
use brick_moco::protocol::Motion;
use brick_project::backup::Backup;
use brick_project::{self as project, Project, ShotKey};
use brick_ui::motion::{TabMotion, paint_lit};

mod capture;
mod files;
#[cfg(all(feature = "screenshots", debug_assertions))]
pub mod icons;
mod leaving;
#[cfg(all(feature = "screenshots", debug_assertions))]
pub mod screenshots;
#[cfg(any(test, all(feature = "screenshots", debug_assertions)))]
mod staging;

use capture::*;
use files::*;
use leaving::Leaving;

/// How often the program is drawn while a sound effect is heard, to see it
/// has ended.
const SOUND_REDRAW: Duration = Duration::from_millis(50);

/// How often a hidden window is drawn while it has work to do or a linked
/// pad controls it, and for how long after a key of the pad (MC6, AT45, CL4).
const HIDDEN_REDRAW: Duration = Duration::from_millis(33);
const HIDDEN_AFTER_KEY: Duration = Duration::from_secs(10);

/// Size of each tab's title.
const TAB_TEXT: f32 = 15.0;
/// Side of the icon before each tab's title.
const TAB_ICON: f32 = 16.0;
/// Space between each tab's icon and its title.
const TAB_ICON_GAP: f32 = 8.0;

/// Size of the emergency stop, which reaches into the status bar's margins
/// so the bar is as high with it as without.
const ESTOP_SIZE: egui::Vec2 = egui::vec2(88.0, 24.0);
/// Height of the band along its bottom edge that empties as a move ends.
const ESTOP_BAND: f32 = 3.0;

/// The button in the tab bar that shows and hides the notes in the panel
/// beside the tab's details or viewer, with `command`, its shortcut (DT16).
/// The highlight that slides between the panels' buttons fills it.
fn notes_button(ui: &mut egui::Ui, shown: bool, command: Command) -> egui::Response {
    let (name, hint) = if shown {
        (t!("notes-hide"), t!("notes-hide-hint"))
    } else {
        (t!("notes-show"), t!("notes-show-hint"))
    };
    let hint = keymap::hint(ui.ctx(), command, hint);
    let button = ToolButton::icon(Icon::Notes, name)
        .min_width(BUTTON_HEIGHT)
        .toggle(shown)
        .on_fill(false);
    ui.add(button).on_hover_text(hint)
}

/// The stages of a project, in the order the user moves through them (W2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tab {
    Direct,
    Audio,
    Lighting,
    Cinematography,
    Moco,
    Animation,
    Export,
}

impl Tab {
    pub const ALL: [Tab; 7] = [
        Tab::Direct,
        Tab::Audio,
        Tab::Lighting,
        Tab::Cinematography,
        Tab::Moco,
        Tab::Animation,
        Tab::Export,
    ];

    /// The tab `by` places on in the tab bar, around its ends (F19).
    pub fn step(self, by: isize) -> Tab {
        let count = Tab::ALL.len();
        let at = self as usize + count;
        Tab::ALL[at.saturating_add_signed(by) % count]
    }

    /// The name the tab is remembered by in the settings (W10).
    pub fn key(self) -> &'static str {
        match self {
            Tab::Direct => "direct",
            Tab::Audio => "audio",
            Tab::Lighting => "lighting",
            Tab::Cinematography => "cinematography",
            Tab::Moco => "moco",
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
            Tab::Moco => t!("tab-moco"),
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
            Tab::Moco => Icon::MocoRig,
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
    moco: MocoTab,
    animation: AnimationTab,
    export: ExportTab,
    /// The viewer filling a monitor of its own (U15).
    full_screen_viewer: FullScreenViewer,
    /// The notes of the active take's scene, shot, and take, beside the
    /// tabs that show them (DT16).
    notes: NotesPanel,
    /// The lights on the set, set as the Lighting tab keys them (LT3, LT4).
    lights: Lights,
    /// The MOCO rig, as the program last sent it (MC5, MC8).
    rig: Rig,
    /// The controller pad linked to the program (CL1).
    pad: Pad,
    /// When the hidden window last asked to be drawn (MC6, AT45, CL4).
    ran_hidden: Option<Instant>,
    /// Whether the program ran since the window was last drawn.
    undrawn: bool,
    /// Where the status bar keeps room for the emergency stop (MC16).
    estop_place: Option<egui::Rect>,
    /// What each frame being written replaces, in the order they are
    /// written (AT47).
    frame_replaces: std::collections::VecDeque<Option<Replaces>>,
    /// A capture waiting for the lights to be set for its frame (LT11).
    held_capture: Option<HeldCapture>,
    /// The active shot's audio and reference video, shared by the Audio
    /// and Animation tabs (AU1-AU12).
    media: Media,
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
    /// Closing the program while the MOCO rig is away from Home (MC21).
    leaving: Option<Leaving>,
    startup: Option<Startup>,
    /// The window title last sent to the window.
    title: String,
    #[cfg(target_os = "macos")]
    native_menu: Option<file_menu::NativeMenu>,
    /// Errors shown at the top of the window until dismissed (U5).
    errors: Vec<String>,
    /// The errors as last written to the log (B4), so each is logged once.
    logged_errors: Vec<String>,
    /// The minimum window size last sent to the window (U4, U10).
    min_window_size: Option<egui::Vec2>,
    /// The size the window was last closed at, in points of the UI scale,
    /// set again on the first frame (U11).
    restore_window_size: Option<egui::Vec2>,
    /// Keeps the computer awake while a project is open (F25).
    keep_awake: KeepAwake,
    /// The sounds heard when a capture starts and is done (C17).
    sound_effects: SoundEffects,
    /// The covers of the recent projects in the project picker (P2).
    covers: crate::images::Images,
    /// How the last tab switch eases in (U12).
    motion: TabMotion<Tab>,
    /// How the highlight of the buttons that pick the panel beside the
    /// Animation tab's viewer slides between them (U12).
    sidebar_motion: TabMotion<Sidebar>,
    /// The room left for captures on the project's disk (P18).
    disk_space: DiskSpace,
    /// The copy of the open project kept in another folder (P22).
    backup: Backup,
}

impl BrickApp {
    /// `from_args` is the project given on the command line. Without one the
    /// last opened project is opened (R9).
    pub fn new(ctx: &egui::Context, from_args: Option<PathBuf>) -> Self {
        let (settings, settings_error) = Settings::load();
        let cameras = Cameras::new(ctx, settings.last_camera().map(str::to_owned));
        let mut app = Self::with(ctx, settings, cameras);
        if let Some(e) = settings_error {
            app.errors
                .push(t!("error-read-settings", error = e.to_string()));
        }
        if let Some(report) = logging::take_last_crash() {
            let file = report.file_name().unwrap_or(report.as_os_str());
            app.errors.push(t!(
                "error-crashed-last-time",
                file = file.to_string_lossy().into_owned()
            ));
        }
        #[cfg(target_os = "macos")]
        match file_menu::NativeMenu::install(ctx) {
            Ok(menu) => app.native_menu = Some(menu),
            Err(e) => app
                .errors
                .push(t!("error-create-menu-bar", error = e.to_string())),
        }

        if let Some(path) = from_args {
            app.startup = Some(Startup::Queued(LaunchProject::Argument(path)));
        } else {
            app.open_last_project();
        }
        app
    }

    /// Sets the window to `size`, in points of the UI scale, on the first
    /// frame (U11).
    pub fn restore_window_size(&mut self, size: Option<egui::Vec2>) {
        self.restore_window_size = size;
    }

    /// The program with `settings` and `cameras`, and no project open.
    fn with(ctx: &egui::Context, settings: Settings, cameras: Cameras) -> Self {
        theme::apply(ctx, settings.theme());
        ui_scale::apply(ctx, settings.ui_scale());
        keymap::install(ctx, settings.keymap());
        egui_winit::set_key_filter(ctx, crate::controllers::filter);
        let rig = Rig::default();
        let pad = Pad::new(
            rig.controllers().stopper(),
            {
                let ctx = ctx.clone();
                move || ctx.request_repaint()
            },
            // Tests and the program's own screenshots leave the pads of the
            // computer they run on alone.
            cfg!(any(test, feature = "screenshots")),
        );
        Self {
            ctx: ctx.clone(),
            tab: Tab::Direct,
            project: None,
            direct: DirectTab::default(),
            notes: NotesPanel::with_split(settings.notes_split()),
            audio: AudioTab::default(),
            lighting: LightingTab::default(),
            cinematography: CinematographyTab::default(),
            moco: MocoTab::default(),
            animation: AnimationTab::default(),
            export: ExportTab::default(),
            full_screen_viewer: FullScreenViewer::default(),
            lights: Lights::default(),
            rig,
            pad,
            ran_hidden: None,
            undrawn: false,
            estop_place: None,
            frame_replaces: Default::default(),
            held_capture: None,
            media: Media::new(ctx),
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
            leaving: None,
            startup: None,
            title: String::new(),
            #[cfg(target_os = "macos")]
            native_menu: None,
            errors: Vec::new(),
            logged_errors: Vec::new(),
            min_window_size: None,
            restore_window_size: None,
            keep_awake: KeepAwake::new(t!("keep-awake-reason")),
            sound_effects: SoundEffects::new(
                {
                    let ctx = ctx.clone();
                    Arc::new(move || ctx.request_repaint())
                },
                // The tests make no noise and open no output.
                cfg!(test),
            ),
            covers: crate::images::Images::default(),
            motion: TabMotion::default(),
            sidebar_motion: TabMotion::default(),
            disk_space: DiskSpace::default(),
            backup: Backup::default(),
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
        if let Some(last) = self.settings.recent().first() {
            self.startup = Some(Startup::Queued(LaunchProject::Recent(last.path.clone())));
        }
    }

    fn poll_startup(&mut self, ctx: &egui::Context) {
        match self.startup.take() {
            None => {}
            // Let the first window paint before starting filesystem work.
            Some(Startup::Queued(request)) => {
                self.startup = Some(Startup::Ready(request));
                ctx.request_repaint();
            }
            Some(Startup::Ready(request)) => {
                let (send, recv) = mpsc::channel();
                self.startup = Some(Startup::Opening(recv));
                let ctx = ctx.clone();
                thread::spawn(move || {
                    let _ = send.send(request.open());
                    ctx.request_repaint();
                });
            }
            Some(Startup::Opening(recv)) => match recv.try_recv() {
                Ok(Ok(project)) => self.set_project(project),
                Ok(Err(e)) => self.errors.push(e),
                Err(mpsc::TryRecvError::Empty) => self.startup = Some(Startup::Opening(recv)),
                Err(mpsc::TryRecvError::Disconnected) => self.errors.push(t!("error-open-stopped")),
            },
        }
    }
}

enum Startup {
    Queued(LaunchProject),
    Ready(LaunchProject),
    Opening(mpsc::Receiver<Result<Project, String>>),
}

enum LaunchProject {
    Recent(PathBuf),
    Argument(PathBuf),
}

impl LaunchProject {
    fn open(self) -> Result<Project, String> {
        match self {
            Self::Recent(path) if !Project::exists(&path) => Err(t!(
                "error-last-project-missing",
                path = path.display().to_string()
            )),
            Self::Recent(path) => Project::open(&path).map_err(|e| {
                t!(
                    "error-open-last-project",
                    path = path.display().to_string(),
                    error = e.to_string()
                )
            }),
            Self::Argument(path) => {
                let result = if Project::exists(&path) {
                    Project::open(&path)
                } else {
                    let name = path.file_name().map_or_else(
                        || t!("untitled-project"),
                        |n| n.to_string_lossy().into_owned(),
                    );
                    Project::create(&path, &name, Default::default())
                };
                result.map_err(|e| t!("error-open-project", error = e.to_string()))
            }
        }
    }
}

impl eframe::App for BrickApp {
    /// A hidden window is not drawn, and most of the program only runs as it
    /// is, so one with work to do, or that a linked pad controls, asks to be
    /// drawn anyway (MC6, AT45, CL4). Wayland does not say that a window is
    /// hidden, and never draws it, so there the work goes on without.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.ask_before_closing(ctx);
        let hidden = ctx.input(|i| i.viewport().visible() == Some(false));
        let undrawn = std::mem::replace(&mut self.undrawn, true);
        let works = self.works_unseen();
        if !hidden {
            if works {
                if undrawn {
                    self.run_unseen(ctx);
                }
                ctx.request_repaint_after(HIDDEN_REDRAW);
            }
            return;
        }
        let now = Instant::now();
        if !works && !self.pad_drives_hidden(now) {
            return;
        }
        // Asking draws at once, so it is not asked for faster than live view
        // needs.
        let wait = self.ran_hidden.map_or(Duration::ZERO, |at| {
            HIDDEN_REDRAW.saturating_sub(now.saturating_duration_since(at))
        });
        if wait.is_zero() {
            self.ran_hidden = Some(now);
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaintWhileHidden);
        } else {
            ctx.request_repaint_after(wait);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.undrawn = false;
        self.pad.keys_read();
        let ctx = ui.ctx().clone();
        theme::apply(&ctx, self.settings.theme());
        self.update_min_window_size(&ctx);
        if let Some(size) = self.restore_window_size.take() {
            window::restore_size(&ctx, size);
        }
        if self.startup.is_some() {
            self.poll_startup(&ctx);
            if self.startup.is_some() {
                egui::CentralPanel::no_frame().show(ui, |ui| {
                    ui.centered_and_justified(eframe::egui::Ui::spinner);
                });
                return;
            }
        }
        self.read_emergency_stop(&ctx);
        self.update_title(&ctx);
        if let Some(window) = frame.winit_window() {
            self.full_screen_viewer.look(window);
        }
        self.export.poll(&ctx, &mut self.errors);
        // Nothing may change the open project while it is being copied or
        // exported, so a project chosen meanwhile waits for that to end.
        if !self.busy()
            && let Some(path) = file_dialog::take(&mut self.open_picker)
        {
            self.open_project(&path);
        }
        let repaint = ctx.clone();
        self.backup.update(
            move || repaint.request_repaint(),
            self.project.as_ref().map(Project::root),
            self.settings.backup_folder(),
            &mut self.errors,
        );
        self.keep_awake
            .set(self.project.is_some() && self.settings.keep_awake());
        if let Some(e) = self.keep_awake.error() {
            self.errors.push(t!("error-keep-awake", error = e));
        }
        let live_tab = matches!(
            self.tab,
            Tab::Lighting | Tab::Cinematography | Tab::Moco | Tab::Animation
        );
        // The viewer on a monitor of its own shows live view on every tab
        // (U15).
        let full_screen = self
            .full_screen_viewer
            .is_shown(self.settings.viewer_monitor());
        self.cameras
            .set_live_view(self.project.is_some() && (live_tab || full_screen));
        self.cameras.set_anti_flicker(self.settings.anti_flicker());
        self.cameras.set_activity_led(self.settings.activity_led());
        self.cameras
            .set_camera_screen(self.settings.camera_screen());
        self.cameras
            .set_black_while_capturing(self.settings.black_while_capturing());
        self.cameras
            .set_turn_off_stabilizer(self.settings.turn_off_stabilizer());
        // Only the Cinematography tab previews the depth of field (CT17).
        self.cameras.set_depth_of_field_preview(
            self.project.is_some()
                && self.tab == Tab::Cinematography
                && self.cinematography.depth_of_field_preview(),
        );
        let keys_open = self.project.is_some() && !self.dialog_open() && !self.busy();
        // Another tab showing the X-sheet takes the keys its selection
        // needs first (AT48).
        let xsheet_keys = self.xsheet_keys().filter(|_| keys_open);
        if keys_open && self.tab == Tab::Animation {
            self.animation.read_keys(&ctx);
        } else if let Some((remove, deselect)) = xsheet_keys {
            self.animation.stop_playing();
            self.animation.read_xsheet_keys(&ctx, remove, deselect);
        } else {
            self.animation.stop();
        }
        // While a cell of the X-sheet is edited the keys are its, as on the
        // Animation tab (AT25, AT48).
        let xsheet_editing = self.animation.editing_xsheet();
        if self.project.is_some()
            && self.tab == Tab::Cinematography
            && !self.dialog_open()
            && !self.busy()
        {
            self.cinematography.read_keys(&ctx);
        } else {
            self.cinematography.cancel_countdown();
        }
        if keys_open && self.tab == Tab::Audio {
            if !xsheet_editing {
                self.audio.read_keys(&ctx);
            }
        } else {
            self.audio.stop();
        }
        if self.tab != Tab::Audio {
            if let Some(project) = &mut self.project {
                self.audio.commit(project, &mut self.errors);
            }
            // Every sound is heard off the Audio tab (AU15).
            self.media.set_solo(Vec::new());
        }
        if keys_open && self.tab == Tab::Lighting {
            if !xsheet_editing {
                self.lighting.read_keys(&ctx);
            }
        } else {
            self.lighting.stop();
        }
        if keys_open && self.tab == Tab::Moco {
            if !xsheet_editing {
                self.moco.read_keys(&ctx);
            }
        } else {
            self.moco.stop();
        }
        // The Home Assistant server set up in Settings (F31), and the
        // project's DMX devices (LT18), which go on being sent to once it is
        // closed, so the lights stay as they are.
        self.lights.configure(self.settings.lighting());
        if let Some(project) = &self.project {
            self.lights.set_devices(project.dmx_devices());
        }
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
        // The sound effects picked in Settings (F35).
        self.sound_effects.configure(self.settings.sounds());
        // How loud the project's audio plays, picked in Settings (F36).
        let gain = self.settings.playback_gain();
        self.media.set_playback_gain(gain);
        self.export.set_playback_gain(gain);
        // The playback resolution picked in Settings (F38).
        let side = self.settings.play_side();
        self.animation.set_play_side(side);
        self.export.set_play_side(side);
        let events = self.cameras.poll();
        let mut failed = self.camera_events(events);
        if self.copy.is_none() && !self.capturing_elsewhere() {
            self.apply_shot_camera();
            self.follow_shot_orientation();
        }
        if let Some(project) = &mut self.project {
            failed |= self.media.update(&ctx, project, &mut self.errors);
        }

        self.poll_copy(&ctx, failed);
        let mut actions = Vec::new();
        #[cfg(target_os = "macos")]
        if let Some(menu) = &mut self.native_menu {
            // A shortcut being recorded in Settings must reach the dialog,
            // not the menu (K3).
            let recording = self
                .app_settings
                .as_ref()
                .is_some_and(AppSettingsDialog::recording);
            let keymap = keymap::current(&ctx);
            menu.update(
                self.project.is_some(),
                self.settings.recent(),
                self.settings.theme(),
                self.settings.ui_scale(),
                self.tab,
                (!recording).then_some(&*keymap),
            );
            let monitor = self.settings.viewer_monitor();
            menu.update_viewer(self.full_screen_viewer.choices(monitor));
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
        number_field::take_plus(&ctx);
        // Keyboard Shortcuts finds what a controller's key runs (F13), and
        // Settings refuses it as a shortcut (K4).
        let recording = self
            .app_settings
            .as_ref()
            .is_some_and(AppSettingsDialog::recording);
        if self.help.is_none() && !recording {
            let dialog = self.dialog_open();
            ctx.input_mut(|input| firmware_keys::take_unused(input, dialog));
        }
        #[cfg(not(target_os = "macos"))]
        {
            egui::Panel::top("menu_bar")
                .frame(menu_bar_frame())
                .show(ui, |ui| {
                    let has_project = self.project.is_some();
                    let monitor = self.settings.viewer_monitor();
                    actions.extend(file_menu::menu_bar(
                        ui,
                        has_project,
                        self.settings.recent(),
                        self.settings.theme(),
                        self.settings.ui_scale(),
                        self.tab,
                        &self.full_screen_viewer.choices(monitor),
                    ));
                });
        }

        if self.project.is_some() {
            egui::Panel::top("tab_bar")
                .frame(bar_frame())
                .show(ui, |ui| self.tab_bar(ui));
        }
        self.emergency_notice(ui);

        let film = self.project.as_ref().map(|project| {
            self.direct.update_script(&ctx, project);
            self.direct.film_length(project, self.settings.estimate())
        });
        // The status bar describes the open project, so the project picker
        // goes without it.
        if let (Some(project), Some(film)) = (&self.project, &film) {
            let low_minutes = self.settings.low_disk_minutes();
            let rig = self.rig_connected();
            let pad = self.pad.low_battery();
            let disk = self.disk_space.poll(&ctx, project, low_minutes);
            self.disk_space.update_warning(&mut self.errors);
            egui::Panel::bottom("status_bar")
                .frame(bar_frame())
                .show(ui, |ui| {
                    let camera = self.cameras.connection();
                    self.estop_place = status_bar(ui, project, film, camera, disk, pad, rig);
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

        // The tab shown fades in as it is switched to (U12).
        let now = ctx.input(|i| i.time);
        let shown = (self.project.is_some() && self.copy.is_none()).then_some(self.tab);
        self.motion.show(shown, now);
        egui::CentralPanel::no_frame().show(ui, |ui| {
            if self.project.is_some() {
                if self.copy.is_none() {
                    // The tab fades in as it is switched to.
                    ui.multiply_opacity(self.motion.progress(now));
                    self.tab_content(ui);
                }
            } else {
                actions.extend(picker::ui(ui, self.settings.recent(), &mut self.covers));
            }
        });
        self.show_full_screen_viewer(&ctx);
        // The shot's audio plays with the animation, unless muted, and on
        // the Audio tab (AU8, AU12, AU13).
        let cue = match self.tab {
            Tab::Animation if !self.settings.animation().muted => self.animation.cue(),
            Tab::Audio => self.audio.cue(),
            _ => None,
        };
        self.media.follow(cue.filter(|_| self.project.is_some()));
        self.drive_set();
        // Drawn again to close the output of a sound once it has ended.
        if self.sound_effects.playing() {
            ctx.request_repaint_after(SOUND_REDRAW);
        }

        self.log_errors();
        self.show_dialog(&ctx);
        self.show_help(&ctx);
        self.show_project_settings(&ctx);
        self.show_app_settings(&ctx);
        self.show_leaving(&ctx);
        if let Some(copy) = &self.copy {
            copying(&ctx, &copy.dest);
        }

        self.emergency_button(&ctx);

        for action in actions {
            self.file_action(&ctx, action);
        }
        self.follow_pad_brightness();
        self.pad.show(
            self.project.is_some().then_some(self.tab),
            self.lights_out(),
            self.rig.emergency(),
            number_field::has_keyboard(&ctx) && ctx.input(|i| i.focused),
            // Seen as it is dragged in Settings, before it is saved.
            self.app_settings.as_ref().map_or_else(
                || self.settings.pad_brightness(),
                AppSettingsDialog::pad_brightness,
            ),
        );
        let available = !ctx.text_edit_focused() && !egui::Popup::is_any_open(&ctx);
        crate::controllers::listen(
            &ctx,
            available
                && self.project.is_some()
                && self.tab == Tab::Animation
                && !self.dialog_open()
                && !self.busy()
                && !self.animation.editing_xsheet(),
            self.app_settings
                .as_ref()
                .filter(|_| available)
                .and_then(AppSettingsDialog::controller_preview),
        );
    }

    /// Keys pressed while the viewer's own monitor has the keyboard are the
    /// main window's (U15), as are those of the pad linked to the program
    /// (CL4).
    fn raw_input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        input.events.extend(self.full_screen_viewer.take_keys());
        let focused = input.focused || input.viewports.values().any(|v| v.focused == Some(true));
        let now = Instant::now();
        self.pad.drop_stale(&mut input.events, now);
        let keys = self.pad.take_keys(focused, now);
        input.events.extend(keys);
        if let Some(wait) = self.pad.repeats_in(now) {
            ctx.request_repaint_after(wait);
        }
    }

    /// Only the window's place and size are saved by eframe (U11). The
    /// rest is in the application settings (P11).
    fn persist_egui_memory(&self) -> bool {
        false
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        if self.settings.remember_window() {
            window::save(&self.ctx, storage);
        } else {
            // Nothing is left for eframe to restore at the next launch.
            window::forget(storage);
        }
    }

    fn on_exit(&mut self) {
        self.export.cancel_and_wait(&mut self.errors);
        self.cancel_copy();
        self.finish_capture();
        // A rig still moving is told to stop before the program ends (MC9).
        self.rig.controllers_mut().close(RIG_CLOSE);
        if let Some(project) = &mut self.project {
            self.direct.commit_edits(project, &mut self.errors);
            self.notes.commit(project, &mut self.errors);
            self.audio.commit(project, &mut self.errors);
        }
        self.cameras.close_and_wait(CAMERA_CLOSE);
        self.summarize_project();
        self.log_errors();
        logging::closed();
    }
}

// The MOCO rig's emergency stop (MC16).
impl BrickApp {
    fn rig_connected(&self) -> bool {
        self.rig
            .controllers()
            .all()
            .any(brick_moco::Controller::connected)
    }

    /// Stops every rig at once, and gives up whatever was moving it.
    fn emergency_stop(&mut self) {
        // The motors first, before anything else is seen to.
        self.rig.emergency_stop();
        self.moco.stop();
        self.held_capture = None;
        self.animation.stop_series();
        self.ctx.request_repaint();
    }

    /// Reads the emergency stop's shortcut before anything else can take
    /// it: a dialog, a text field, or work under way.
    fn read_emergency_stop(&mut self, ctx: &egui::Context) {
        // Also for a controller lost or still being found, which is stopped
        // once it answers.
        let stopped = self.pad.take_stop();
        if self.rig.controllers().all().next().is_none() {
            return;
        }
        // The motors stopped as the pad's key was pressed (CL4). The rest
        // stops here.
        if stopped {
            self.emergency_stop();
        }
        let keymap = keymap::current(ctx);
        let wanted = |command, _| command == Command::EmergencyStop;
        // A shortcut being recorded in Settings reaches the dialog too (K3).
        let recording = self
            .app_settings
            .as_ref()
            .is_some_and(AppSettingsDialog::recording);
        let pressed = if recording {
            keymap.consume(&mut ctx.input(Clone::clone), wanted)
        } else {
            ctx.input_mut(|input| keymap.consume(input, wanted))
        };
        if pressed.iter().any(|(_, repeat)| !repeat) {
            self.emergency_stop();
        }
    }

    /// The share of its move the rig has left, or 1 when it is not known,
    /// while a motor moves or the rig settles.
    fn rig_move_left(&self) -> Option<f32> {
        let turning = self
            .rig
            .controllers()
            .all()
            .any(|c| c.snapshot().motion != Motion::Idle);
        match (self.rig.status(), self.rig.frame()) {
            (moco::RigStatus::Moving { left, total }, Some(_)) => {
                Some((left.as_secs_f32() / total.as_secs_f32().max(f32::EPSILON)).clamp(0.0, 1.0))
            }
            // Moved by hand, or sent to its home or zero.
            _ => turning.then_some(1.0),
        }
    }

    /// The emergency stop, over the room the status bar keeps for it and
    /// above every dialog, so none is in its way. It stops as it is pressed
    /// rather than once let go.
    fn emergency_button(&mut self, ctx: &egui::Context) {
        let Some(place) = self.estop_place.filter(|_| self.project.is_some()) else {
            return;
        };
        let left = self.rig_move_left();
        if left.is_some() {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
        let pressed = egui::Area::new(egui::Id::unique("moco_emergency_stop"))
            // The only order above dialogs that can be clicked.
            .order(egui::Order::Debug)
            .fixed_pos(place.min)
            .constrain(false)
            .show(ctx, |ui| {
                let hint = keymap::hint(ctx, Command::EmergencyStop, t!("moco-estop-hint"));
                let response = estop(ui, left).on_hover_text(hint);
                response.clicked()
                    || response.is_pointer_button_down_on()
                        && ui.input(|i| i.pointer.primary_pressed())
            })
            .inner;
        if pressed {
            self.emergency_stop();
        }
    }

    /// Says that an emergency stop holds the rig, with the way to resume.
    fn emergency_notice(&mut self, ui: &mut egui::Ui) {
        if !self.rig.emergency() {
            return;
        }
        egui::Panel::top("moco_emergency")
            .frame(
                egui::Frame::new()
                    .fill(theme::error_background())
                    .inner_margin(egui::Margin::symmetric(12, 8)),
            )
            .show(ui, |ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let resume = ToolButton::text(t!("moco-estop-resume")).framed();
                    if ui
                        .add(resume)
                        .on_hover_text(t!("moco-estop-resume-hint"))
                        .clicked()
                    {
                        self.rig.resume();
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.add(egui::Label::new(t!("moco-estop-stopped")).wrap());
                    });
                });
            });
    }
}

// The dialogs, the settings and help windows, and the tab shown.
impl BrickApp {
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

    /// Shows the viewer on the monitor picked from View > Full Screen
    /// Viewer while a project is open (U15).
    fn show_full_screen_viewer(&mut self, ctx: &egui::Context) {
        let Some(project) = &self.project else {
            self.full_screen_viewer.close();
            return;
        };
        // The Animation tab is not drawn during a copy.
        let mut animation =
            (self.tab == Tab::Animation && self.copy.is_none()).then_some(&mut self.animation);
        let cameras = &mut self.cameras;
        let picked = self.settings.viewer_monitor();
        let open = self.full_screen_viewer.show(ctx, picked, |ui| {
            full_screen_viewer::contents(ui, project, animation.as_deref_mut(), cameras);
        });
        if !open {
            self.file_action(ctx, FileAction::FullScreenViewer(None));
        }
    }

    /// Whether a dialog is open, which takes the keyboard from the tabs.
    fn dialog_open(&self) -> bool {
        self.dialog.is_some()
            || self.leaving.is_some()
            || self.help.is_some()
            || self.project_settings.is_some()
            || self.app_settings.is_some()
            || self.lighting.dialog_open()
            || self.moco.dialog_open()
            || self.animation.dialog_open()
    }

    /// Whether the open project is being copied (F6) or exported (EX9).
    fn busy(&self) -> bool {
        self.copy.is_some() || self.export.is_running()
    }

    /// Runs an entry of the Help menu (F12-F16, F39, F41).
    fn help_action(&mut self, action: HelpAction) {
        match action {
            HelpAction::Documentation => {
                if let Err(e) = help::open_external(help::DOCUMENTATION) {
                    self.errors.push(t!(
                        "error-open-in-browser",
                        url = help::DOCUMENTATION,
                        error = e.to_string()
                    ));
                }
            }
            HelpAction::Shortcuts => {
                let tab = self.project.is_some().then_some(self.tab);
                self.help = Some(HelpDialog::shortcuts(tab));
            }
            HelpAction::About => self.help = Some(HelpDialog::About),
            HelpAction::ReportBug => {
                if let Err(e) = help::report_bug() {
                    self.errors
                        .push(t!("error-open-bug-report", error = e.to_string()));
                }
            }
            HelpAction::RequestFeature => {
                if let Err(e) = help::request_feature() {
                    self.errors
                        .push(t!("error-open-feature-request", error = e.to_string()));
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
        dialog.set_backup_status(self.backup.status().text());
        dialog.set_pad_battery(self.pad.battery_text());
        match dialog.show(ctx) {
            None => {}
            Some(AppSettingsAction::Cancel) => return,
            Some(AppSettingsAction::Preview(effect, file, gain)) => {
                self.sound_effects.preview(effect, file.as_deref(), gain);
            }
            Some(AppSettingsAction::Save(saved)) => {
                let (preferences, keymap) = *saved;
                let saved = self.settings.set_preferences(preferences, &keymap);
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

    /// Sets the lights and the MOCO rig as the tab shown asks, and takes a
    /// capture waiting for them.
    fn drive_set(&mut self) {
        // The lights follow the Lighting tab's playhead, and the Animation
        // tab's capture point, and a capture waits for them (LT8, LT11).
        self.drive_lights();
        // The MOCO rig follows the Animation tab's capture point, and a
        // capture waits for it (MC8).
        // Controllers are looked for while the project has motors or the
        // MOCO tab shows, on every USB serial port but the DMX
        // devices' (MC9).
        let looking = self.tab == Tab::Moco
            || self.project.as_ref().is_some_and(|project| {
                project
                    .axes()
                    .iter()
                    .any(|axis| axis.kind == brick_project::AxisKind::Motor)
            });
        let devices = self.project.as_ref().map_or(&[][..], Project::dmx_devices);
        // Tests and the program's own screenshots never open the ports of
        // the computer they run on: what is plugged in there may move, and
        // opening a port can start its board again.
        if !cfg!(any(test, feature = "screenshots")) {
            self.rig.scan(looking, |port| {
                devices
                    .iter()
                    .any(|d| d.connection.is_on(&port.path, port.serial.as_deref()))
            });
        }
        self.rig.follow(&self.cameras);
        self.drop_stopped_capture();
        self.drive_moco();
        self.release_capture();
        let errors = self.lights.errors().into_iter().chain(self.rig.errors());
        for error in errors.chain(self.sound_effects.poll()) {
            if !self.errors.contains(&error) {
                self.errors.push(error);
            }
        }
    }

    /// Whether something the user started has to go on while the window is
    /// not in view: a preview of a move (MC6), or a capture, the delay before
    /// it, and the rest of its series (AT45).
    fn works_unseen(&self) -> bool {
        self.moco.previewing()
            || self.held_capture.is_some()
            || self.pending.capture.is_some()
            || self.animation.capturing()
            || self.cinematography.counting_down()
    }

    /// Goes on with [that](Self::works_unseen) without drawing anything, as
    /// Wayland does not let a window it does not show be drawn.
    fn run_unseen(&mut self, ctx: &egui::Context) {
        // A copy waits for the captures, and is told of those that fail as
        // the window is drawn.
        if self.copy.is_some() {
            return;
        }
        let events = self.cameras.poll();
        self.camera_events(events);
        match self.tab {
            // Twice, so the rig leaves for the next frame at once: it can be
            // a quarter of a second before the program runs again.
            Tab::Moco => {
                // Drawing live view takes its frames in otherwise.
                self.cameras.new_live_frame();
                for _ in 0..2 {
                    self.moco
                        .record_next(&mut self.cameras, &mut self.rig, &mut self.errors);
                }
            }
            Tab::Animation => self.capture_next(ctx),
            Tab::Cinematography if self.cinematography.countdown_done(ctx) => {
                self.cinematography_action(cinematography::Action::TestShot);
            }
            _ => {}
        }
        self.drive_set();
        self.log_errors();
    }

    /// Goes on with the Animation tab's captures.
    fn capture_next(&mut self, ctx: &egui::Context) {
        let Some(project) = &self.project else {
            return;
        };
        let Some(take) = project.active() else {
            return;
        };
        let mut actions = Vec::new();
        self.animation.set_capture_ready(self.capture_ready());
        self.animation.capture_next(
            ctx,
            project,
            take,
            &self.cameras,
            &mut self.errors,
            &mut actions,
        );
        for action in actions {
            self.animation_action(action);
        }
    }

    /// Whether the next frame of a series can be taken: it waits for the
    /// last (AT45).
    fn capture_ready(&self) -> bool {
        self.held_capture.is_none()
            && self.pending.capture.is_none()
            && !self.cameras.is_capturing()
    }

    /// Whether the window has to run while it is hidden: for a key of the
    /// pad, a little after it, and until what it started is done (CL4).
    fn pad_drives_hidden(&self, now: Instant) -> bool {
        self.pad.is_linked()
            && (self.pad.ran_in_background(HIDDEN_AFTER_KEY, now)
                || self.lights_out()
                || self.animation.counting_down()
                || self.cinematography.counting_down()
                || self.rig_move_left().is_some())
    }

    /// Remembers how bright the user set the pad's lights on the pad itself
    /// (F44).
    fn follow_pad_brightness(&mut self) {
        let Some(percent) = self.pad.take_brightness() else {
            return;
        };
        if let Some(dialog) = &mut self.app_settings {
            dialog.set_pad_brightness(percent);
        }
        if let Err(e) = self.settings.set_pad_brightness(percent) {
            self.errors
                .push(t!("error-save-settings", error = e.to_string()));
        }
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
            Some(SettingsAction::Restore(removed)) => {
                if let Err(e) = project.restore(&removed) {
                    dialog.set_error(t!("error-restore", error = e.to_string()));
                }
                self.errors
                    .extend(project.recovery_errors().map(|e| e.to_string()));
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
        let Some(dialog) = &mut self.help else {
            return;
        };
        match dialog.show(ctx) {
            Ok(HelpOutcome::Open) => {}
            Ok(HelpOutcome::Close) => self.help = None,
            // Settings takes over from Keyboard Shortcuts at its page of
            // them, searching for what was searched for (F13, K3).
            Ok(HelpOutcome::ChangeShortcuts(search)) => {
                self.help = None;
                self.file_action(ctx, FileAction::Settings);
                if let Some(settings) = &mut self.app_settings {
                    settings.show_shortcuts(search);
                }
            }
            Err(e) => self.errors.push(e),
        }
    }

    /// Shows `tab` and remembers it for the next time a project is opened
    /// (W10).
    fn show_tab(&mut self, tab: Tab) {
        // The notes being edited are written first, so the tab shown next
        // shows them as they are (DT3, DT16).
        if let Some(project) = &mut self.project {
            if self.tab == Tab::Direct && tab != Tab::Direct {
                self.direct.commit_edits(project, &mut self.errors);
            }
            self.notes.commit(project, &mut self.errors);
            if tab == Tab::Direct && self.tab != Tab::Direct {
                self.direct.reload_edits(project);
            }
        }
        self.tab = tab;
        self.export.look_again();
        if let Err(e) = self.settings.set_tab(tab) {
            self.errors
                .push(t!("error-save-tab", error = e.to_string()));
        }
    }

    /// Waits for a running capture and writes it before the project closes
    /// (F9, P7).
    fn finish_capture(&mut self) {
        if self.cameras.is_capturing() {
            let events = self.cameras.finish_capture(CAPTURE_TIMEOUT);
            self.camera_events(events);
        }
        // One still waiting for the lights or the rig is not taken either.
        let held = self.held_capture.take().is_some();
        if self.pending.capture.take().is_some() || held {
            self.errors.push(t!("error-capture-unfinished"));
        }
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
}

impl BrickApp {
    fn tab_bar(&mut self, ui: &mut egui::Ui) {
        // The highlight slides to the tab switched to, and each title is lit
        // where it passes under it (U12).
        let now = ui.input(|i| i.time);
        self.motion.show(Some(self.tab), now);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            // The buttons' fills and the highlight go under the buttons, and
            // their icons and titles over them, once they are laid out.
            let under = ui.painter().add(egui::Shape::Noop);
            let mut buttons = Vec::new();
            let mut labels = Vec::new();
            for tab in Tab::ALL {
                let icon = egui::IdSalt::new(("tab_icon", tab));
                let title = egui::IdSalt::new(("tab_title", tab));
                // The title is laid out, and named, by the button.
                let text = RichText::new(tab.title())
                    .size(TAB_TEXT)
                    .color(egui::Color32::TRANSPARENT)
                    .atom_id(title);
                let atoms = (egui::Atom::custom(icon, egui::Vec2::splat(TAB_ICON)), text);
                let button = egui::Button::new(atoms)
                    .gap(TAB_ICON_GAP)
                    .min_size(egui::vec2(140.0, 32.0))
                    .fill(egui::Color32::TRANSPARENT);
                let response = button.atom_ui(ui);
                buttons.push((tab, response.rect));
                labels.push((tab, response.rect(icon), response.rect(title)));
                if response.clicked() {
                    self.show_tab(tab);
                }
            }
            self.motion.show(Some(self.tab), now);
            let mut fills: Vec<egui::Shape> = buttons
                .iter()
                .map(|&(_, rect)| egui::Shape::rect_filled(rect, 0.0, theme::surface()))
                .collect();
            let highlight = self.motion.highlight(&buttons, now);
            if let Some(rect) = highlight {
                fills.push(egui::Shape::rect_filled(rect, 0.0, theme::brick()));
            }
            ui.painter().set(under, egui::Shape::Vec(fills));
            for (tab, icon, title) in labels {
                let galley = ui.painter().layout_no_wrap(
                    tab.title(),
                    egui::FontId::proportional(TAB_TEXT),
                    theme::text(),
                );
                paint_lit(ui.painter(), highlight, theme::text(), |painter, color| {
                    if let Some(rect) = icon {
                        tab.icon().paint(painter, rect, color);
                    }
                    if let Some(rect) = title {
                        let at =
                            egui::Align2::LEFT_CENTER.align_size_within_rect(galley.size(), rect);
                        painter.galley_with_override_text_color(at.min, galley.clone(), color);
                    }
                });
            }
            if self.motion.moving(now) {
                ui.ctx().request_repaint();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.tab == Tab::Animation {
                    self.sidebar_buttons(ui, now);
                } else if self.side().is_some() {
                    self.side_buttons(ui, now);
                }
            });
        });
    }

    /// The buttons at the right of the tab bar that pick the panel beside
    /// the Animation tab's viewer (AT26, AT28, AU10, DT16).
    fn sidebar_buttons(&mut self, ui: &mut egui::Ui, now: f64) {
        // The highlight of the panel beside the viewer goes under the
        // buttons, and slides between them as the tabs' does (U12).
        let under = ui.painter().add(egui::Shape::Noop);
        // The notes' button at the far right, where it is on every tab
        // (DT16).
        let mut remembered = self.settings.animation();
        let shown = remembered.sidebar() == Sidebar::Notes;
        let notes = notes_button(ui, shown, Command::Notes);
        if notes.clicked() {
            remembered.toggle(Sidebar::Notes);
            self.save_animation(remembered);
        }
        ui.add_space(4.0);
        let xsheet = self.xsheet_button(ui);
        ui.add_space(4.0);
        let drawing = self.drawing_button(ui);
        ui.add_space(4.0);
        let reference = self.reference_button(ui);
        let buttons = [
            (Sidebar::XSheet, xsheet),
            (Sidebar::Drawing, drawing),
            (Sidebar::Reference, reference),
            (Sidebar::Notes, notes.rect),
        ];
        let sidebar = self.settings.animation().sidebar();
        self.slide_highlight(ui, under, sidebar, &buttons, now);
    }

    /// Paints the highlight under the button of the panel shown, `under`
    /// them, sliding between them as the tabs' does (U12).
    fn slide_highlight(
        &mut self,
        ui: &egui::Ui,
        under: egui::layers::ShapeIdx,
        shown: Sidebar,
        buttons: &[(Sidebar, egui::Rect)],
        now: f64,
    ) {
        self.sidebar_motion
            .show(Some(shown).filter(|s| *s != Sidebar::None), now);
        if let Some(rect) = self.sidebar_motion.highlight(buttons, now) {
            let fill = ui.visuals().selection.bg_fill;
            ui.painter()
                .set(under, egui::Shape::rect_filled(rect, 0.0, fill));
        }
        if self.sidebar_motion.moving(now) {
            ui.ctx().request_repaint();
        }
    }

    /// What the panel beside the details of the tab shown shows: the
    /// X-sheet (AT48) or the notes (DT16), or `None` on a tab that has no
    /// such panel. The Cinematography tab's shows only the notes.
    fn side(&self) -> Option<Sidebar> {
        match self.tab {
            Tab::Audio => Some(self.settings.audio().side),
            Tab::Lighting => Some(self.settings.lighting_tab().side),
            Tab::Moco => Some(self.settings.moco().side),
            Tab::Cinematography => Some(if self.settings.cinematography().notes_shown {
                Sidebar::Notes
            } else {
                Sidebar::None
            }),
            _ => None,
        }
    }

    /// Shows `side` beside the details of the tab shown (AT48, DT16).
    fn set_side(&mut self, side: Sidebar) {
        let error = match self.tab {
            Tab::Audio => {
                let mut remembered = self.settings.audio();
                remembered.side = side;
                self.settings
                    .set_audio(remembered)
                    .map_err(|e| t!("error-save-audio-layout", error = e.to_string()))
            }
            Tab::Lighting => {
                let mut remembered = self.settings.lighting_tab();
                remembered.side = side;
                self.settings
                    .set_lighting_tab(remembered)
                    .map_err(|e| t!("error-save-lighting-layout", error = e.to_string()))
            }
            Tab::Moco => {
                let mut remembered = self.settings.moco();
                remembered.side = side;
                self.settings
                    .set_moco(remembered)
                    .map_err(|e| t!("error-save-moco-layout", error = e.to_string()))
            }
            Tab::Cinematography => {
                let mut remembered = self.settings.cinematography();
                remembered.notes_shown = side == Sidebar::Notes;
                self.settings
                    .set_cinematography(remembered)
                    .map_err(|e| t!("error-save-cinematography", error = e.to_string()))
            }
            _ => Ok(()),
        };
        if let Err(e) = error {
            self.errors.push(e);
        }
    }

    /// The shortcuts that clear and let go of the X-sheet's selection on
    /// the tab shown, while it shows the X-sheet beside its details (AT48).
    fn xsheet_keys(&self) -> Option<(Command, Command)> {
        self.side().filter(|side| *side == Sidebar::XSheet)?;
        match self.tab {
            Tab::Audio => Some((Command::AudioRemove, Command::AudioDeselect)),
            Tab::Lighting => Some((Command::LightingRemove, Command::LightingDeselect)),
            Tab::Moco => Some((Command::MocoRemove, Command::MocoDeselect)),
            _ => None,
        }
    }

    /// The buttons at the right of the tab bar that pick the panel beside
    /// the details of the Audio, Lighting, MOCO, or Cinematography tab
    /// (AT48, DT16).
    fn side_buttons(&mut self, ui: &mut egui::Ui, now: f64) {
        let Some(mut side) = self.side() else {
            return;
        };
        let (xsheet, notes) = match self.tab {
            Tab::Audio => (Some(Command::AudioXSheet), Command::AudioNotes),
            Tab::Lighting => (Some(Command::LightingXSheet), Command::LightingNotes),
            Tab::Moco => (Some(Command::MocoXSheet), Command::MocoNotes),
            _ => (None, Command::CinematographyNotes),
        };
        let under = ui.painter().add(egui::Shape::Noop);
        let mut buttons = Vec::new();
        let before = side;
        // The notes' button at the far right, where it is on every tab
        // (DT16).
        let response = notes_button(ui, side == Sidebar::Notes, notes);
        if response.clicked() {
            side.toggle(Sidebar::Notes);
        }
        buttons.push((Sidebar::Notes, response.rect));
        if let Some(command) = xsheet {
            ui.add_space(4.0);
            let shown = side == Sidebar::XSheet;
            let (name, hint) = if shown {
                (t!("xsheet-hide"), t!("xsheet-hide-hint"))
            } else {
                (t!("xsheet-show"), t!("xsheet-show-hint"))
            };
            let hint = keymap::hint(ui.ctx(), command, hint);
            let button = ToolButton::icon(Icon::XSheet, name)
                .min_width(BUTTON_HEIGHT)
                .toggle(shown)
                .on_fill(false);
            let response = ui.add(button).on_hover_text(hint);
            if response.clicked() {
                side.toggle(Sidebar::XSheet);
            }
            buttons.push((Sidebar::XSheet, response.rect));
        }
        if side != before {
            self.set_side(side);
        }
        self.slide_highlight(ui, under, side, &buttons, now);
    }

    /// The button at the right of the tab bar that shows and hides the
    /// Animation tab's X-sheet (AT26).
    fn xsheet_button(&mut self, ui: &mut egui::Ui) -> egui::Rect {
        let mut remembered = self.settings.animation();
        let shown = remembered.sidebar() == Sidebar::XSheet;
        let (name, hint) = if shown {
            (t!("xsheet-hide"), t!("anim-hide-xsheet-hint"))
        } else {
            (t!("xsheet-show"), t!("anim-show-xsheet-hint"))
        };
        let hint = keymap::hint(ui.ctx(), Command::XSheet, hint);
        let button = ToolButton::icon(Icon::XSheet, name)
            .min_width(BUTTON_HEIGHT)
            .toggle(shown)
            .on_fill(false);
        let response = ui.add(button).on_hover_text(hint);
        if response.clicked() {
            remembered.toggle(Sidebar::XSheet);
            self.save_animation(remembered);
        }
        response.rect
    }

    /// The button beside the X-sheet's that shows and hides the Animation
    /// tab's drawing panel (AT28).
    fn drawing_button(&mut self, ui: &mut egui::Ui) -> egui::Rect {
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
            .toggle(shown)
            .on_fill(false);
        let response = ui.add(button).on_hover_text(hint);
        if response.clicked() {
            remembered.toggle(Sidebar::Drawing);
            self.save_animation(remembered);
        }
        response.rect
    }

    /// The button beside the drawing panel's that shows and hides the
    /// reference video, with the arrow beside it opening a menu that picks whether it
    /// shows in the X-sheet's place or in a window of its own (AU10, AU11).
    /// Returns where it is, arrow and all.
    fn reference_button(&mut self, ui: &mut egui::Ui) -> egui::Rect {
        let mut remembered = self.settings.animation();
        let shown = remembered.reference_shown;
        // Beside the viewer, the highlight that slides between the panels'
        // buttons fills it.
        let own_fill = remembered.reference_window;
        // The right to left layout puts the arrow first.
        ui.spacing_mut().item_spacing.x = 0.0;
        let pick = ToolButton::icon(Icon::Collapse, t!("anim-reference-pick"))
            .min_width(PICK_WIDTH)
            .toggle(shown)
            .on_fill(own_fill);
        let pick = ui.add(pick).on_hover_text(t!("anim-reference-pick"));
        let (name, hint) = if shown {
            (t!("anim-hide-reference"), t!("anim-hide-reference-hint"))
        } else {
            (t!("anim-show-reference"), t!("anim-show-reference-hint"))
        };
        let hint = keymap::hint(ui.ctx(), Command::Reference, hint);
        let toggle = ToolButton::icon(Icon::Film, name)
            .min_width(BUTTON_HEIGHT)
            .toggle(shown)
            .on_fill(own_fill);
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
        button
    }

    /// Saves what the Animation tab keeps in the application settings
    /// (P11).
    fn save_animation(&mut self, remembered: animation::Remembered) {
        if let Err(e) = self.settings.set_animation(remembered) {
            self.errors
                .push(t!("error-save-animation", error = e.to_string()));
        }
    }

    /// Writes the errors shown since the last frame to the log (B4).
    fn log_errors(&mut self) {
        if self.errors == self.logged_errors {
            return;
        }
        for error in &self.errors {
            if !self.logged_errors.contains(error) {
                logging::error(error);
            }
        }
        self.logged_errors.clone_from(&self.errors);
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
        self.tab_ui(ui);
        // A tab that needs an active take leads to the Direct tab without
        // one.
        if direct::open_direct_requested(ui.ctx()) {
            self.show_tab(Tab::Direct);
        }
    }

    fn tab_ui(&mut self, ui: &mut egui::Ui) {
        self.tab_contents(ui);
        // Where the lines between the notes are dragged to, saved once let
        // go (DT16).
        let split = self.notes.split();
        if split != self.settings.notes_split()
            && !ui.input(|i| i.pointer.any_down())
            && let Err(e) = self.settings.set_notes_split(split)
        {
            self.errors
                .push(t!("error-save-notes-layout", error = e.to_string()));
        }
    }

    fn tab_contents(&mut self, ui: &mut egui::Ui) {
        let capture_ready = self.capture_ready();
        let Some(project) = &mut self.project else {
            return;
        };
        // Notes whose field lost its focus while not drawn are written
        // (DT16).
        self.notes.settle(ui.ctx(), project, &mut self.errors);
        // An export reads the project's files as it goes, so the tabs can be
        // looked at but nothing in them changed (EX9).
        if self.export.is_running() && self.tab != Tab::Export {
            ui.disable();
        }
        match self.tab {
            Tab::Direct => {
                let estimate = self.settings.estimate();
                self.direct.ui(ui, project, estimate, &mut self.errors);
            }
            Tab::Audio => {
                // Its layout, saved with the application settings (P11).
                let mut remembered = self.settings.audio();
                // The X-sheet beside its details, as wide as the Animation
                // tab's (AT48).
                let mut animation = self.settings.animation();
                let mut xsheet = animation::Beside::new(
                    &mut self.animation,
                    &mut animation.xsheet_width,
                    &mut self.notes,
                );
                self.audio.ui(
                    ui,
                    project,
                    &mut self.media,
                    &mut xsheet,
                    &mut self.errors,
                    &mut remembered,
                );
                self.save_animation(animation);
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
                let mut animation = self.settings.animation();
                let mut xsheet = animation::Beside::new(
                    &mut self.animation,
                    &mut animation.xsheet_width,
                    &mut self.notes,
                );
                self.lighting.ui(
                    ui,
                    project,
                    &mut self.cameras,
                    &server,
                    &mut xsheet,
                    &mut self.errors,
                    &mut remembered,
                );
                self.save_animation(animation);
                if let Err(e) = self.settings.set_lighting_tab(remembered) {
                    self.errors
                        .push(t!("error-save-lighting-layout", error = e.to_string()));
                }
            }
            Tab::Cinematography => {
                let mut actions = Vec::new();
                // Monitor settings and layout follow the user across projects (P11).
                let mut remembered = self.settings.cinematography();
                // The notes beside the viewer, as wide as the Animation
                // tab's X-sheet (DT16).
                let mut animation = self.settings.animation();
                let mut beside = animation::Beside::new(
                    &mut self.animation,
                    &mut animation.xsheet_width,
                    &mut self.notes,
                );
                self.cinematography.ui(
                    ui,
                    project,
                    &mut self.cameras,
                    &mut beside,
                    &mut remembered,
                    &mut self.errors,
                    &mut actions,
                );
                self.save_animation(animation);
                if let Err(e) = self.settings.set_cinematography(remembered) {
                    self.errors
                        .push(t!("error-save-cinematography", error = e.to_string()));
                }
                for action in actions {
                    self.cinematography_action(action);
                }
            }
            Tab::Moco => {
                // Its layout and whether the camera follows it, saved with
                // the application settings (P11).
                let mut remembered = self.settings.moco();
                let mut animation = self.settings.animation();
                let mut xsheet = animation::Beside::new(
                    &mut self.animation,
                    &mut animation.xsheet_width,
                    &mut self.notes,
                );
                self.moco
                    .set_capturing(self.held_capture.is_some() || self.pending.capture.is_some());
                self.moco.ui(
                    ui,
                    project,
                    &mut self.cameras,
                    &mut self.rig,
                    &mut xsheet,
                    &mut self.errors,
                    &mut remembered,
                );
                self.save_animation(animation);
                if let Err(e) = self.settings.set_moco(remembered) {
                    self.errors
                        .push(t!("error-save-moco-layout", error = e.to_string()));
                }
            }
            Tab::Animation => {
                let mut actions = Vec::new();
                // Window layout, saved with the application settings (P11).
                let mut remembered = self.settings.animation();
                // How long the MOCO rig has left to settle (MC8).
                let rig = match self.rig.status() {
                    moco::RigStatus::Moving { left, total } => Some(animation::RigMove {
                        left,
                        total,
                        holding: self.held_capture.is_some(),
                    }),
                    _ => None,
                };
                if rig.is_some() {
                    ui.ctx().request_repaint_after(Duration::from_millis(50));
                }
                self.animation.set_rig(rig);
                self.animation.set_capture_ready(capture_ready);
                self.animation.ui(
                    ui,
                    project,
                    &mut self.cameras,
                    &mut self.media,
                    &mut self.notes,
                    &mut self.errors,
                    &mut actions,
                    &mut remembered,
                );
                if self.animation.take_frame_removed() {
                    self.sound_effects.play(Effect::FrameRemoved);
                }
                self.save_animation(remembered);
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

/// The status bar (U3). `pad` is how full a linked pad's battery is, in
/// percent, once it is low (CL7). `rig` says whether a MOCO controller is
/// connected.
/// Returns the room kept for its emergency stop (MC16).
fn status_bar(
    ui: &mut egui::Ui,
    project: &Project,
    film: &FilmLength,
    camera: &Connection,
    disk: Option<disk_space::Reading>,
    pad: Option<u8>,
    rig: bool,
) -> Option<egui::Rect> {
    let mut estop_place = None;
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
        status_item(ui, &t!("camera"), &camera);
        ui.separator();
        match &take {
            Some((label, _)) => status_item(ui, &t!("status-active"), label),
            None => status_item(ui, &t!("status-active"), &t!("status-no-take")),
        }
        // Right-to-left layouts place widgets in reverse, so add them last first.
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if rig {
                // In the corner on every tab, so it is found without looking.
                let room = egui::vec2(ESTOP_SIZE.x, ui.available_height());
                let (room, _) = ui.allocate_exact_size(room, egui::Sense::hover());
                estop_place = Some(egui::Rect::from_center_size(room.center(), ESTOP_SIZE));
                ui.add_space(4.0);
            }
            let frames = take.as_ref().map_or(0, |(_, frames)| *frames);
            status_item_reversed(ui, &t!("frames"), &frames.to_string());
            ui.separator();
            let fps = t!("fps", fps = project.frame_rate().fps());
            status_item_reversed(ui, &t!("frame-rate"), &fps);
            ui.separator();
            status_item_reversed(
                ui,
                &t!("status-film-recorded"),
                &format_length(film.recorded),
            )
            .on_hover_text(t!("status-film-recorded-hint"));
            ui.separator();
            let percent = match film.percent() {
                Some(percent) => t!("percent", percent = percent),
                None => t!("status-film-percent-unknown"),
            };
            status_item_reversed(ui, &t!("status-film-complete"), &percent)
                .on_hover_text(t!("status-film-complete-hint"));
            // The warnings come last, so nothing else moves as they come and
            // go.
            if let Some(percent) = pad {
                let percent = t!("percent", percent = percent);
                status_warning_reversed(ui, &t!("status-pad-battery"), &percent)
                    .on_hover_text(t!("status-pad-battery-hint"));
            }
            // How many more frames fit, only once it runs low (P18).
            if let Some(disk) = disk.filter(|d| d.level() != disk_space::Level::Plenty) {
                status_warning_reversed(ui, &t!("disk"), &disk.text()).on_hover_text(disk.hint());
            }
        });
    });
    estop_place
}

/// The emergency stop's button: an outline at rest, and solid brick red
/// while the rig moves, over a band with the share of the move `left`
/// (MC16).
fn estop(ui: &mut egui::Ui, left: Option<f32>) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(ESTOP_SIZE, egui::Sense::click());
    let name = t!("moco-estop");
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::Button, ui.is_enabled(), &name)
    });
    let lit = response.hovered() || response.has_focus();
    let painter = ui.painter();
    let color = if left.is_some() || lit {
        let fill = if lit {
            theme::brick_hover()
        } else {
            theme::brick()
        };
        painter.rect_filled(rect, 0.0, fill);
        theme::on_brick()
    } else {
        painter.rect(
            rect,
            0.0,
            theme::surface(),
            egui::Stroke::new(1.0, theme::brick_hover()),
            egui::StrokeKind::Inside,
        );
        theme::text()
    };
    let text = painter.layout_no_wrap(name, egui::FontId::proportional(14.0), color);
    let (icon, gap) = (14.0, 6.0);
    let start = rect.center().x - (icon + gap + text.size().x) / 2.0;
    let middle = rect.center().y;
    let square = egui::Rect::from_center_size(
        egui::pos2(start + icon / 2.0, middle),
        egui::Vec2::splat(icon),
    );
    Icon::Stop.paint(painter, square, color);
    let at = egui::pos2(start + icon + gap, middle - text.size().y / 2.0);
    painter.galley(at, text, color);
    if let Some(left) = left {
        let size = egui::vec2(rect.width() * left, ESTOP_BAND);
        let band = egui::Align2::LEFT_BOTTOM.align_size_within_rect(size, rect);
        painter.rect_filled(band, 0.0, color);
    }
    response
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

/// A status item in a right-to-left layout that warns, with its value in
/// brick red (U2), and the line between it and the item to its right.
fn status_warning_reversed(ui: &mut egui::Ui, label: &str, value: &str) -> egui::Response {
    ui.separator();
    let value = ui.label(RichText::new(value).color(theme::brick_hover()));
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
mod tests;
