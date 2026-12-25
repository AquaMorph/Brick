//! Application settings that are not project data, stored in the operating
//! system's config directory (P11).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::animation::{FRAME_WIDTHS, Overlay, Remembered, SidePanel, WAVE_HEIGHTS, XSHEET_WIDTHS};
use crate::app::Tab;
use crate::audio_tab::{self, DETAILS_WIDTHS, LANE_HEIGHTS};
use crate::camera::{CameraSettings, FRAME_AVERAGING, Setting, frame_averaging_label};
use crate::cinematography::{self, CONTROLS_WIDTHS};
use crate::countdown::MAX_DELAY;
use crate::folders;
use crate::frame_cache::{DEFAULT_PLAY_SIDE, PLAY_SIDES};
use crate::keymap::Keymap;
use crate::lighting::{self, LightingSettings};
use crate::moco;
use crate::notes_panel::{DEFAULT_SPLIT, valid_split};
use crate::scopes::{SCOPE_HEIGHTS, Scope};
use crate::script::Estimate;
use crate::sound_effects::SoundSettings;
use crate::theme::ThemeChoice;
use crate::ui_scale::UiScale;
use brick_project::{self as project, FrameRate, Titles, disk};

/// How many projects Open Recent and the project picker remember (F5, P2).
const MAX_RECENT: usize = 10;

/// The loudest the project's audio can be set to play, in percent: as it
/// is mixed (F36).
pub const MAX_PLAYBACK_VOLUME: u8 = 100;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecentProject {
    pub path: PathBuf,
    pub name: String,
    /// When the project was last opened or closed, in seconds since the
    /// Unix epoch (P2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opened: Option<u64>,
    /// What the project held when it was last closed, shown by the project
    /// picker without opening it (P2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<ProjectSummary>,
}

impl RecentProject {
    /// Whether the project is still on disk.
    pub fn exists(&self) -> bool {
        project::Project::exists(&self.path)
    }
}

/// What a recent project held when it was last closed (P2). It is read
/// while the project is open, as a closed project may be open in another
/// instance (P10).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ProjectSummary {
    /// The low resolution preview of the last frame of the take last worked
    /// on, the project's cover.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<PathBuf>,
    /// The frames captured in every take.
    #[serde(default)]
    pub frames: usize,
    /// The recorded length of the done scenes, in seconds (DT15).
    #[serde(default)]
    pub recorded: f64,
    /// The film's length in seconds, done scenes as recorded and the others
    /// as estimated from the script (DT15).
    #[serde(default)]
    pub total: f64,
}

/// Seconds since the Unix epoch.
pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[derive(Debug, Serialize, Deserialize)]
struct SettingsFile {
    /// Most recently opened first.
    #[serde(default)]
    recent: Vec<RecentProject>,
    /// Whether the last project was closed with Close Project (F8), so the
    /// next launch shows the project picker instead of reopening it (R9).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    project_closed: bool,
    /// The id of the last used camera, reconnected to automatically (C5).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_camera: Option<String>,
    /// The theme picked from View > Theme (U9).
    #[serde(default)]
    theme: ThemeChoice,
    /// The scale picked from View > UI Scale (U10).
    #[serde(default)]
    ui_scale: UiScale,
    /// The tab last shown, opened again with the next project (W10). A name
    /// not recognized gives the first tab.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tab: Option<String>,
    /// Whether the Animation tab's timeline is collapsed (AT17).
    #[serde(default)]
    timeline_collapsed: bool,
    /// The live view overlay last picked on the Animation tab (AT18).
    #[serde(default)]
    overlay: Overlay,
    /// The width of the Animation tab's timeline frames (AT21).
    #[serde(default = "default_frame_width")]
    frame_width: u16,
    /// Whether the Animation tab's X-sheet is shown (AT26).
    #[serde(default)]
    xsheet_shown: bool,
    /// The width of the Animation tab's X-sheet (AT26).
    #[serde(default = "default_xsheet_width")]
    xsheet_width: u16,
    /// Whether the Animation tab shows the reference video (AU10).
    #[serde(default)]
    reference_shown: bool,
    /// Whether the reference video is in a window of its own (AU11).
    #[serde(default)]
    reference_window: bool,
    /// Whether the Animation tab's playback is muted (AU8).
    #[serde(default)]
    muted: bool,
    /// Whether the waveform under the Animation tab's timeline is shown
    /// (AU9).
    #[serde(default = "default_waveform_shown")]
    waveform_shown: bool,
    /// The height of the waveform under the Animation tab's timeline (AU9).
    #[serde(default = "default_waveform_height")]
    waveform_height: u16,
    /// Whether the Animation tab's drawing panel is shown (AT28).
    #[serde(default)]
    drawing_shown: bool,
    /// The scope shown on the Cinematography tab (CT13).
    #[serde(default)]
    scope: Scope,
    /// The last monitoring aids and their visibility (CT18).
    #[serde(default)]
    monitor: cinematography::Monitor,
    /// Whether the Cinematography tab's scopes are collapsed (CT16).
    #[serde(default)]
    scopes_collapsed: bool,
    /// The height of the Cinematography tab's scopes (CT21).
    #[serde(default = "default_scopes_height")]
    scopes_height: u16,
    /// The width of the Cinematography tab's camera controls (CT14).
    #[serde(default = "default_controls_width")]
    controls_width: u16,
    /// The width of the Audio tab's details (AU17).
    #[serde(default = "default_audio_details_width")]
    audio_details_width: u16,
    /// The height of the Audio tab's lanes (AU17).
    #[serde(default = "default_audio_lane_height")]
    audio_lane_height: u16,
    /// Whether the Audio tab shows the X-sheet (AT48).
    #[serde(default)]
    audio_xsheet_shown: bool,
    /// The width of the Lighting tab's details (LT8).
    #[serde(default = "default_lighting_details_width")]
    lighting_details_width: u16,
    /// The height of the Lighting tab's lanes (LT8).
    #[serde(default = "default_lighting_lane_height")]
    lighting_lane_height: u16,
    /// Whether the lights follow the Lighting tab's playhead (LT8).
    #[serde(default = "default_lights_follow")]
    lights_follow: bool,
    /// Whether the Lighting tab shows the stops, whites, and gels.
    #[serde(default = "default_lighting_presets_shown")]
    lighting_presets_shown: bool,
    /// Whether the Lighting tab shows the X-sheet (AT48).
    #[serde(default)]
    lighting_xsheet_shown: bool,
    /// The width of the MOCO tab's details (MC3).
    #[serde(default = "default_moco_details_width")]
    moco_details_width: u16,
    /// Whether the MOCO tab shows the X-sheet (AT48).
    #[serde(default)]
    moco_xsheet_shown: bool,
    /// Whether the Audio, Lighting, Cinematography, MOCO, and Animation
    /// tabs show the notes (DT16).
    #[serde(default)]
    audio_notes_shown: bool,
    #[serde(default)]
    lighting_notes_shown: bool,
    #[serde(default)]
    cinematography_notes_shown: bool,
    #[serde(default)]
    moco_notes_shown: bool,
    #[serde(default)]
    notes_shown: bool,
    /// Where the lines between the notes of the scene, shot, and take are,
    /// as shares of their height (DT16).
    #[serde(default = "default_notes_split")]
    notes_split: [f32; 2],
    /// The folder New Project offers to save projects in, picked in
    /// Settings (P3, F22). `None` uses the default (P3).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    project_location: Option<PathBuf>,
    /// The folder the open project is backed up in, picked in Settings
    /// (P22, F43). `None` keeps no backup.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    backup_folder: Option<PathBuf>,
    /// The frame rate New Project starts at, picked in Settings (P3, F24).
    /// A rate that is not supported (W1) gives the default.
    #[serde(default = "default_frame_rate")]
    frame_rate: u32,
    /// Whether the computer is kept awake while a project is open (F25).
    #[serde(default = "default_keep_awake")]
    keep_awake: bool,
    /// Whether the Audio tab plays each frame the playhead is stepped or
    /// dragged to (AU13, F30).
    #[serde(default = "default_scrub_audio")]
    scrub_audio: bool,
    /// How loud the project's audio plays, in percent of its mix (F36).
    /// Sound effects keep their own volume (F35).
    #[serde(default = "default_playback_volume")]
    playback_volume: u8,
    /// The longest side, in pixels, of a frame decoded for playback (F38).
    /// A side not offered gives the default.
    #[serde(default = "default_play_side")]
    play_side: u32,
    /// Whether the last project is opened again at launch (R9, F33).
    #[serde(default = "default_reopen_last_project")]
    reopen_last_project: bool,
    /// Whether the window opens where it was last closed (U11, F34).
    #[serde(default = "default_remember_window")]
    remember_window: bool,
    /// The seconds a capture waits, counting down, before it is taken
    /// (F26). A longer delay than allowed gives the longest.
    #[serde(default)]
    capture_delay: u8,
    /// The minutes of frames left on the project's disk below which the
    /// status bar shows the room left (P18, F42). More than allowed gives
    /// the most.
    #[serde(default = "default_low_disk_minutes")]
    low_disk_minutes: u8,
    /// The frames a webcam averages for each capture in a shot that has not
    /// saved its own (C11, F27). A number not offered gives one.
    #[serde(default = "default_frame_averaging")]
    frame_averaging: u16,
    /// How a webcam's power-line filter is set (C21, F27).
    #[serde(default)]
    anti_flicker: brick_camera::AntiFlicker,
    #[serde(default)]
    activity_led: Option<String>,
    /// Whether a DSLR shows live view on its own screen too (C15, F28).
    #[serde(default)]
    camera_screen: bool,
    /// Whether live view is shown black while a capture runs (C18, F37).
    #[serde(default = "default_black_while_capturing")]
    black_while_capturing: bool,
    /// Whether a DSLR's lens stabilizer is turned off (C16, F32).
    #[serde(default = "default_turn_off_stabilizer")]
    turn_off_stabilizer: bool,
    /// Whether a picture taken with the lens stabilizer on is warned about
    /// (C16, F32).
    #[serde(default = "default_stabilizer_warning")]
    stabilizer_warning: bool,
    /// The assumptions behind script length estimates (DT13, F23). After
    /// the plain values, as a TOML table.
    #[serde(default)]
    estimate: Estimate,
    /// The default titles of the X-sheet's columns, each empty where the
    /// program's own is used (AT27, F29). A TOML table.
    #[serde(default, skip_serializing_if = "Titles::is_empty")]
    xsheet_titles: Titles,
    /// The Home Assistant server lights are set through (F31). A TOML
    /// table.
    #[serde(default)]
    lighting: LightingSettings,
    /// Whether the sound effects are heard and the sound each plays (C17,
    /// F35). A TOML table.
    #[serde(default)]
    sounds: SoundSettings,
    /// The keyboard shortcuts of the commands the user changed, by command
    /// (K3). A TOML table.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    shortcuts: BTreeMap<String, Vec<String>>,
    #[serde(
        default,
        skip_serializing_if = "crate::controllers::Controllers::is_default"
    )]
    controllers: crate::controllers::Controllers,
}

impl Default for SettingsFile {
    fn default() -> Self {
        Self {
            recent: Vec::new(),
            project_closed: false,
            last_camera: None,
            theme: ThemeChoice::default(),
            ui_scale: UiScale::default(),
            tab: None,
            timeline_collapsed: false,
            overlay: Overlay::default(),
            frame_width: default_frame_width(),
            xsheet_shown: false,
            xsheet_width: default_xsheet_width(),
            reference_shown: false,
            reference_window: false,
            muted: false,
            waveform_shown: default_waveform_shown(),
            waveform_height: default_waveform_height(),
            drawing_shown: false,
            monitor: cinematography::Monitor::default(),
            scope: Scope::default(),
            scopes_collapsed: false,
            scopes_height: default_scopes_height(),
            controls_width: default_controls_width(),
            audio_details_width: default_audio_details_width(),
            audio_lane_height: default_audio_lane_height(),
            audio_xsheet_shown: false,
            lighting_details_width: default_lighting_details_width(),
            lighting_lane_height: default_lighting_lane_height(),
            lights_follow: default_lights_follow(),
            lighting_presets_shown: default_lighting_presets_shown(),
            lighting_xsheet_shown: false,
            moco_details_width: default_moco_details_width(),
            moco_xsheet_shown: false,
            audio_notes_shown: false,
            lighting_notes_shown: false,
            cinematography_notes_shown: false,
            moco_notes_shown: false,
            notes_shown: false,
            notes_split: DEFAULT_SPLIT,
            project_location: None,
            backup_folder: None,
            frame_rate: default_frame_rate(),
            keep_awake: default_keep_awake(),
            scrub_audio: default_scrub_audio(),
            playback_volume: default_playback_volume(),
            play_side: default_play_side(),
            reopen_last_project: default_reopen_last_project(),
            remember_window: default_remember_window(),
            capture_delay: 0,
            low_disk_minutes: default_low_disk_minutes(),
            frame_averaging: default_frame_averaging(),
            anti_flicker: Default::default(),
            activity_led: None,
            camera_screen: false,
            black_while_capturing: default_black_while_capturing(),
            turn_off_stabilizer: default_turn_off_stabilizer(),
            stabilizer_warning: default_stabilizer_warning(),
            estimate: Estimate::default(),
            xsheet_titles: Titles::default(),
            lighting: LightingSettings::default(),
            sounds: SoundSettings::default(),
            shortcuts: BTreeMap::new(),
            controllers: Default::default(),
        }
    }
}

fn default_turn_off_stabilizer() -> bool {
    true
}

fn default_stabilizer_warning() -> bool {
    true
}

/// What the panel beside a tab's details shows, saved as whether it shows
/// the X-sheet (AT48) and whether it shows the notes (DT16) in its place.
fn side(xsheet: bool, notes: bool) -> SidePanel {
    if notes {
        SidePanel::Notes
    } else if xsheet {
        SidePanel::XSheet
    } else {
        SidePanel::None
    }
}

fn default_notes_split() -> [f32; 2] {
    DEFAULT_SPLIT
}

fn default_xsheet_width() -> u16 {
    Remembered::default().xsheet_width
}

fn default_waveform_shown() -> bool {
    Remembered::default().waveform_shown
}

fn default_waveform_height() -> u16 {
    Remembered::default().waveform_height
}

fn default_frame_width() -> u16 {
    Remembered::default().frame_width
}

fn default_frame_rate() -> u32 {
    FrameRate::default().fps()
}

fn default_frame_averaging() -> u16 {
    1
}

fn default_low_disk_minutes() -> u8 {
    5
}

/// The most minutes of frames the low disk warning can be set to (F42).
pub const MAX_LOW_DISK_MINUTES: u8 = 60;

fn default_keep_awake() -> bool {
    true
}

fn default_scrub_audio() -> bool {
    true
}

fn default_playback_volume() -> u8 {
    MAX_PLAYBACK_VOLUME
}

fn default_play_side() -> u32 {
    DEFAULT_PLAY_SIDE
}

fn default_black_while_capturing() -> bool {
    true
}

fn default_remember_window() -> bool {
    true
}

fn default_reopen_last_project() -> bool {
    true
}

fn default_scopes_height() -> u16 {
    cinematography::Remembered::default().scopes_height
}

fn default_controls_width() -> u16 {
    cinematography::Remembered::default().controls_width
}

fn default_audio_details_width() -> u16 {
    audio_tab::Remembered::default().details_width
}

fn default_audio_lane_height() -> u16 {
    audio_tab::Remembered::default().lane_height
}

fn default_lighting_details_width() -> u16 {
    lighting::Remembered::default().details_width
}

fn default_lighting_lane_height() -> u16 {
    lighting::Remembered::default().lane_height
}

fn default_moco_details_width() -> u16 {
    moco::Remembered::default().details_width
}

fn default_lights_follow() -> bool {
    lighting::Remembered::default().follow
}

fn default_lighting_presets_shown() -> bool {
    lighting::Remembered::default().presets_shown
}

/// The operating system's folder for videos (Movies on macOS, Videos on
/// Windows, `XDG_VIDEOS_DIR` on Linux), or the home folder where there is
/// none (P3).
pub fn default_project_location() -> Option<PathBuf> {
    dirs::video_dir()
        .filter(|path| path.is_dir())
        .or_else(dirs::home_dir)
}

pub struct Settings {
    /// Where the settings are saved, or `None` when the platform has no
    /// config directory.
    path: Option<PathBuf>,
    file: SettingsFile,
    /// Whether the last change could not be written.
    unsaved: bool,
}

/// Whether nothing is at `path`, rather than something that cannot be looked
/// at now.
fn is_missing(path: &Path) -> bool {
    use std::io::ErrorKind::{NotADirectory, NotFound};
    std::fs::metadata(path).is_err_and(|e| matches!(e.kind(), NotFound | NotADirectory))
}

impl Settings {
    /// Loads the settings from the config directory. A missing file gives the
    /// defaults. A file that cannot be read gives the defaults and the error,
    /// and is copied aside first.
    pub fn load() -> (Self, Option<project::Error>) {
        let path = folders::config_dir().map(|dir| dir.join("settings.toml"));
        Self::load_from(path)
    }

    fn load_from(mut path: Option<PathBuf>) -> (Self, Option<project::Error>) {
        let (file, error) = match &path {
            Some(p) if !is_missing(p) => match disk::read_config(p) {
                Ok(file) => (file, None),
                Err(e) => {
                    // The next change saved would write over it. Where no
                    // copy is made, nothing is saved instead.
                    if !matches!(disk::keep_damaged(p), Ok(Some(_))) {
                        path = None;
                    }
                    (SettingsFile::default(), Some(e))
                }
            },
            _ => (SettingsFile::default(), None),
        };
        let settings = Self {
            path,
            file,
            unsaved: false,
        };
        (settings, error)
    }

    /// Recently opened projects, most recent first.
    pub fn recent(&self) -> &[RecentProject] {
        &self.file.recent
    }

    /// Moves `path` to the front of the recent projects. The project is open,
    /// so the next launch reopens it (R9).
    /// What the picker last showed of it is kept until it is closed (P2).
    pub fn add_recent(&mut self, path: &Path, name: &str) -> project::Result<()> {
        self.file.project_closed = false;
        let summary = self
            .file
            .recent
            .iter()
            .find(|r| r.path == path)
            .and_then(|r| r.summary.clone());
        self.file.recent.retain(|r| r.path != path);
        self.file.recent.insert(
            0,
            RecentProject {
                path: path.to_owned(),
                name: name.to_owned(),
                opened: Some(now()),
                summary,
            },
        );
        self.file.recent.truncate(MAX_RECENT);
        self.save()
    }

    /// Remembers what the recent project in `path` holds as it is closed,
    /// for the project picker to show (P2). A project no longer among the
    /// recent ones is left out.
    pub fn summarize_recent(
        &mut self,
        path: &Path,
        summary: ProjectSummary,
    ) -> project::Result<()> {
        let Some(recent) = self.file.recent.iter_mut().find(|r| r.path == path) else {
            return Ok(());
        };
        recent.opened = Some(now());
        recent.summary = Some(summary);
        self.save()
    }

    /// Whether the last project was closed with Close Project (F8) rather
    /// than left open when the program quit (R9).
    pub fn project_closed(&self) -> bool {
        self.file.project_closed
    }

    /// Remembers that the project was closed with Close Project (F8), so the
    /// next launch shows the project picker (R9).
    pub fn set_project_closed(&mut self) -> project::Result<()> {
        if self.file.project_closed {
            return Ok(());
        }
        self.file.project_closed = true;
        self.save()
    }

    pub fn last_camera(&self) -> Option<&str> {
        self.file.last_camera.as_deref()
    }

    /// Remembers the camera the user picked (C5).
    pub fn set_last_camera(&mut self, id: &str) -> project::Result<()> {
        if self.file.last_camera.as_deref() == Some(id) {
            return Ok(());
        }
        self.file.last_camera = Some(id.to_owned());
        self.save()
    }

    pub fn theme(&self) -> ThemeChoice {
        self.file.theme
    }

    /// Remembers the theme the user picked (U9).
    pub fn set_theme(&mut self, theme: ThemeChoice) -> project::Result<()> {
        if self.file.theme == theme {
            return Ok(());
        }
        self.file.theme = theme;
        self.save()
    }

    pub fn ui_scale(&self) -> UiScale {
        self.file.ui_scale
    }

    /// Remembers the UI scale the user picked (U10).
    pub fn set_ui_scale(&mut self, scale: UiScale) -> project::Result<()> {
        if self.file.ui_scale == scale {
            return Ok(());
        }
        self.file.ui_scale = scale;
        self.save()
    }

    /// The tab last shown (W10).
    pub fn tab(&self) -> Tab {
        self.file
            .tab
            .as_deref()
            .and_then(Tab::from_key)
            .unwrap_or(Tab::Direct)
    }

    /// Remembers the tab shown, to open it again next time (W10).
    pub fn set_tab(&mut self, tab: Tab) -> project::Result<()> {
        if self.file.tab.as_deref() == Some(tab.key()) {
            return Ok(());
        }
        self.file.tab = Some(tab.key().to_owned());
        self.save()
    }

    /// What the Animation tab keeps here: whether its timeline is
    /// collapsed (AT17), the overlay last picked (AT18), the width of its
    /// frames (AT21), whether its X-sheet is shown and how wide it is
    /// (AT26), the widths kept within those offered, whether and where the
    /// reference video is shown (AU10, AU11), whether playback is muted
    /// (AU8), whether the waveform is shown and how tall it is (AU9), and
    /// whether the drawing panel is shown (AT28).
    pub fn animation(&self) -> Remembered {
        Remembered {
            timeline_collapsed: self.file.timeline_collapsed,
            overlay: self.file.overlay,
            frame_width: self
                .file
                .frame_width
                .clamp(*FRAME_WIDTHS.start(), *FRAME_WIDTHS.end()),
            xsheet_shown: self.file.xsheet_shown,
            xsheet_width: self
                .file
                .xsheet_width
                .clamp(*XSHEET_WIDTHS.start(), *XSHEET_WIDTHS.end()),
            reference_shown: self.file.reference_shown,
            reference_window: self.file.reference_window,
            muted: self.file.muted,
            waveform_shown: self.file.waveform_shown,
            waveform_height: self
                .file
                .waveform_height
                .clamp(*WAVE_HEIGHTS.start(), *WAVE_HEIGHTS.end()),
            drawing_shown: self.file.drawing_shown,
            notes_shown: self.file.notes_shown,
        }
    }

    pub fn set_animation(&mut self, remembered: Remembered) -> project::Result<()> {
        if self.animation() == remembered {
            return Ok(());
        }
        self.file.timeline_collapsed = remembered.timeline_collapsed;
        self.file.overlay = remembered.overlay;
        self.file.frame_width = remembered.frame_width;
        self.file.xsheet_shown = remembered.xsheet_shown;
        self.file.xsheet_width = remembered.xsheet_width;
        self.file.reference_shown = remembered.reference_shown;
        self.file.reference_window = remembered.reference_window;
        self.file.muted = remembered.muted;
        self.file.waveform_shown = remembered.waveform_shown;
        self.file.waveform_height = remembered.waveform_height;
        self.file.drawing_shown = remembered.drawing_shown;
        self.file.notes_shown = remembered.notes_shown;
        self.save()
    }

    /// Where the lines between the notes of the scene, shot, and take are,
    /// as shares of their height, the default for a split that cannot be
    /// drawn (DT16).
    pub fn notes_split(&self) -> [f32; 2] {
        valid_split(self.file.notes_split)
    }

    pub fn set_notes_split(&mut self, split: [f32; 2]) -> project::Result<()> {
        if self.notes_split() == split {
            return Ok(());
        }
        self.file.notes_split = split;
        self.save()
    }

    /// Monitoring aids, scopes, their height, and camera panel width (CT13,
    /// CT14, CT16, CT18, CT21).
    pub fn cinematography(&self) -> cinematography::Remembered {
        cinematography::Remembered {
            monitor: self.file.monitor.clamped(),
            scope: self.file.scope,
            scopes_collapsed: self.file.scopes_collapsed,
            scopes_height: self
                .file
                .scopes_height
                .clamp(*SCOPE_HEIGHTS.start(), *SCOPE_HEIGHTS.end()),
            controls_width: self
                .file
                .controls_width
                .clamp(*CONTROLS_WIDTHS.start(), *CONTROLS_WIDTHS.end()),
            notes_shown: self.file.cinematography_notes_shown,
        }
    }

    pub fn set_cinematography(
        &mut self,
        remembered: cinematography::Remembered,
    ) -> project::Result<()> {
        if self.cinematography() == remembered {
            return Ok(());
        }
        self.file.monitor = remembered.monitor;
        self.file.scope = remembered.scope;
        self.file.scopes_collapsed = remembered.scopes_collapsed;
        self.file.scopes_height = remembered.scopes_height;
        self.file.controls_width = remembered.controls_width;
        self.file.cinematography_notes_shown = remembered.notes_shown;
        self.save()
    }

    /// What the Audio tab keeps here: the width of its details and the
    /// height of its lanes, kept within those offered (AU17), and whether
    /// it shows the X-sheet (AT48) or the notes (DT16).
    pub fn audio(&self) -> audio_tab::Remembered {
        audio_tab::Remembered {
            details_width: self
                .file
                .audio_details_width
                .clamp(*DETAILS_WIDTHS.start(), *DETAILS_WIDTHS.end()),
            lane_height: self
                .file
                .audio_lane_height
                .clamp(*LANE_HEIGHTS.start(), *LANE_HEIGHTS.end()),
            side: side(self.file.audio_xsheet_shown, self.file.audio_notes_shown),
        }
    }

    pub fn set_audio(&mut self, remembered: audio_tab::Remembered) -> project::Result<()> {
        if self.audio() == remembered {
            return Ok(());
        }
        self.file.audio_details_width = remembered.details_width;
        self.file.audio_lane_height = remembered.lane_height;
        self.file.audio_xsheet_shown = remembered.side == SidePanel::XSheet;
        self.file.audio_notes_shown = remembered.side == SidePanel::Notes;
        self.save()
    }

    /// What the Lighting tab keeps here: the width of its details and the
    /// height of its lanes, kept within those offered, and whether the
    /// lights follow its playhead (LT8), whether a key's card shows the
    /// stops, whites, and gels, and whether it shows the X-sheet (AT48) or
    /// the notes (DT16).
    pub fn lighting_tab(&self) -> lighting::Remembered {
        lighting::Remembered {
            details_width: self.file.lighting_details_width.clamp(
                *lighting::DETAILS_WIDTHS.start(),
                *lighting::DETAILS_WIDTHS.end(),
            ),
            lane_height: self.file.lighting_lane_height.clamp(
                *lighting::LANE_HEIGHTS.start(),
                *lighting::LANE_HEIGHTS.end(),
            ),
            follow: self.file.lights_follow,
            presets_shown: self.file.lighting_presets_shown,
            side: side(
                self.file.lighting_xsheet_shown,
                self.file.lighting_notes_shown,
            ),
        }
    }

    pub fn set_lighting_tab(&mut self, remembered: lighting::Remembered) -> project::Result<()> {
        if self.lighting_tab() == remembered {
            return Ok(());
        }
        self.file.lighting_details_width = remembered.details_width;
        self.file.lighting_lane_height = remembered.lane_height;
        self.file.lights_follow = remembered.follow;
        self.file.lighting_presets_shown = remembered.presets_shown;
        self.file.lighting_xsheet_shown = remembered.side == SidePanel::XSheet;
        self.file.lighting_notes_shown = remembered.side == SidePanel::Notes;
        self.save()
    }

    /// What the MOCO tab keeps here: the width of its details, kept within
    /// those offered (MC3), and whether it shows the X-sheet (AT48) or the
    /// notes (DT16).
    pub fn moco(&self) -> moco::Remembered {
        moco::Remembered {
            details_width: self
                .file
                .moco_details_width
                .clamp(*moco::DETAILS_WIDTHS.start(), *moco::DETAILS_WIDTHS.end()),
            side: side(self.file.moco_xsheet_shown, self.file.moco_notes_shown),
        }
    }

    pub fn set_moco(&mut self, remembered: moco::Remembered) -> project::Result<()> {
        if self.moco() == remembered {
            return Ok(());
        }
        self.file.moco_details_width = remembered.details_width;
        self.file.moco_xsheet_shown = remembered.side == SidePanel::XSheet;
        self.file.moco_notes_shown = remembered.side == SidePanel::Notes;
        self.save()
    }

    /// The Home Assistant server (F31).
    pub fn lighting(&self) -> &LightingSettings {
        &self.file.lighting
    }

    pub fn set_lighting(&mut self, lighting: LightingSettings) -> project::Result<()> {
        if self.file.lighting == lighting {
            return Ok(());
        }
        self.file.lighting = lighting;
        self.save()
    }

    /// Whether the sound effects are heard and the sound each plays (C17,
    /// F35).
    pub fn sounds(&self) -> &SoundSettings {
        &self.file.sounds
    }

    pub fn set_sounds(&mut self, sounds: SoundSettings) -> project::Result<()> {
        if self.file.sounds == sounds {
            return Ok(());
        }
        self.file.sounds = sounds;
        self.save()
    }

    /// The folder the user picked for new projects, if any (F22).
    pub fn project_location(&self) -> Option<&Path> {
        self.file.project_location.as_deref()
    }

    /// Remembers the folder for new projects, or the default with `None`
    /// (F22).
    pub fn set_project_location(&mut self, location: Option<PathBuf>) -> project::Result<()> {
        if self.file.project_location == location {
            return Ok(());
        }
        self.file.project_location = location;
        self.save()
    }

    /// The folder the open project is backed up in, if any (P22, F43).
    pub fn backup_folder(&self) -> Option<&Path> {
        self.file.backup_folder.as_deref()
    }

    pub fn set_backup_folder(&mut self, folder: Option<PathBuf>) -> project::Result<()> {
        if self.file.backup_folder == folder {
            return Ok(());
        }
        self.file.backup_folder = folder;
        self.save()
    }

    /// Where New Project offers to save the project (P3): the folder picked
    /// in Settings while it is still there, otherwise the default.
    pub fn new_project_location(&self) -> Option<PathBuf> {
        self.project_location()
            .filter(|path| path.is_dir())
            .map(Path::to_owned)
            .or_else(default_project_location)
    }

    /// The frame rate New Project starts at (P3, F24).
    pub fn frame_rate(&self) -> FrameRate {
        FrameRate::try_from(self.file.frame_rate).unwrap_or_default()
    }

    pub fn set_frame_rate(&mut self, rate: FrameRate) -> project::Result<()> {
        if self.file.frame_rate == rate.fps() {
            return Ok(());
        }
        self.file.frame_rate = rate.fps();
        self.save()
    }

    /// Whether the computer is kept awake while a project is open (F25).
    pub fn keep_awake(&self) -> bool {
        self.file.keep_awake
    }

    pub fn set_keep_awake(&mut self, keep_awake: bool) -> project::Result<()> {
        if self.file.keep_awake == keep_awake {
            return Ok(());
        }
        self.file.keep_awake = keep_awake;
        self.save()
    }

    /// Whether the Audio tab plays each frame the playhead is stepped or
    /// dragged to (AU13, F30).
    pub fn scrub_audio(&self) -> bool {
        self.file.scrub_audio
    }

    pub fn set_scrub_audio(&mut self, on: bool) -> project::Result<()> {
        if self.file.scrub_audio == on {
            return Ok(());
        }
        self.file.scrub_audio = on;
        self.save()
    }

    /// How loud the project's audio plays, in percent of its mix (F36).
    pub fn playback_volume(&self) -> u8 {
        self.file.playback_volume.min(MAX_PLAYBACK_VOLUME)
    }

    /// How loud the project's audio plays, 1 being as mixed (F36).
    pub fn playback_gain(&self) -> f32 {
        f32::from(self.playback_volume()) / 100.0
    }

    pub fn set_playback_volume(&mut self, volume: u8) -> project::Result<()> {
        let volume = volume.min(MAX_PLAYBACK_VOLUME);
        if self.file.playback_volume == volume {
            return Ok(());
        }
        self.file.playback_volume = volume;
        self.save()
    }

    /// The longest side, in pixels, of a frame decoded for playback (F38).
    pub fn play_side(&self) -> u32 {
        if PLAY_SIDES.contains(&self.file.play_side) {
            self.file.play_side
        } else {
            DEFAULT_PLAY_SIDE
        }
    }

    pub fn set_play_side(&mut self, side: u32) -> project::Result<()> {
        let side = if PLAY_SIDES.contains(&side) {
            side
        } else {
            DEFAULT_PLAY_SIDE
        };
        if self.file.play_side == side {
            return Ok(());
        }
        self.file.play_side = side;
        self.save()
    }

    /// Whether the last project is opened again at launch (R9, F33).
    pub fn reopen_last_project(&self) -> bool {
        self.file.reopen_last_project
    }

    pub fn set_reopen_last_project(&mut self, on: bool) -> project::Result<()> {
        if self.file.reopen_last_project == on {
            return Ok(());
        }
        self.file.reopen_last_project = on;
        self.save()
    }

    /// Whether the window opens where it was last closed (U11, F34).
    pub fn remember_window(&self) -> bool {
        self.file.remember_window
    }

    pub fn set_remember_window(&mut self, on: bool) -> project::Result<()> {
        if self.file.remember_window == on {
            return Ok(());
        }
        self.file.remember_window = on;
        self.save()
    }

    /// The seconds a capture waits before it is taken (F26).
    pub fn capture_delay(&self) -> u8 {
        self.file.capture_delay.min(MAX_DELAY)
    }

    pub fn set_capture_delay(&mut self, seconds: u8) -> project::Result<()> {
        if self.file.capture_delay == seconds {
            return Ok(());
        }
        self.file.capture_delay = seconds;
        self.save()
    }

    /// The minutes of frames left below which the room on the project's
    /// disk is shown (P18, F42). 0 shows it only once the disk is almost
    /// full.
    pub fn low_disk_minutes(&self) -> u8 {
        self.file.low_disk_minutes.min(MAX_LOW_DISK_MINUTES)
    }

    pub fn set_low_disk_minutes(&mut self, minutes: u8) -> project::Result<()> {
        if self.file.low_disk_minutes == minutes {
            return Ok(());
        }
        self.file.low_disk_minutes = minutes;
        self.save()
    }

    /// The frames a webcam averages for each capture in a shot that has not
    /// saved its own (C11, F27).
    pub fn frame_averaging(&self) -> u16 {
        if FRAME_AVERAGING.contains(&self.file.frame_averaging) {
            self.file.frame_averaging
        } else {
            default_frame_averaging()
        }
    }

    pub fn anti_flicker(&self) -> brick_camera::AntiFlicker {
        self.file.anti_flicker
    }

    pub fn set_anti_flicker(&mut self, mode: brick_camera::AntiFlicker) -> project::Result<()> {
        if self.file.anti_flicker == mode {
            return Ok(());
        }
        self.file.anti_flicker = mode;
        self.save()
    }

    pub fn activity_led(&self) -> &'static str {
        brick_camera::ACTIVITY_LED_MODES
            .into_iter()
            .find(|mode| Some(*mode) == self.file.activity_led.as_deref())
            .unwrap_or(brick_camera::OFF)
    }

    pub fn set_activity_led(&mut self, mode: &str) -> project::Result<()> {
        if self.activity_led() == mode {
            return Ok(());
        }
        self.file.activity_led = Some(mode.to_owned());
        self.save()
    }

    pub fn set_frame_averaging(&mut self, frames: u16) -> project::Result<()> {
        if self.file.frame_averaging == frames {
            return Ok(());
        }
        self.file.frame_averaging = frames;
        self.save()
    }

    /// Whether a DSLR shows live view on its own screen too (C15, F28).
    pub fn camera_screen(&self) -> bool {
        self.file.camera_screen
    }

    pub fn set_camera_screen(&mut self, on: bool) -> project::Result<()> {
        if self.file.camera_screen == on {
            return Ok(());
        }
        self.file.camera_screen = on;
        self.save()
    }

    /// Whether live view is shown black while a capture runs (C18, F37).
    pub fn black_while_capturing(&self) -> bool {
        self.file.black_while_capturing
    }

    pub fn set_black_while_capturing(&mut self, on: bool) -> project::Result<()> {
        if self.file.black_while_capturing == on {
            return Ok(());
        }
        self.file.black_while_capturing = on;
        self.save()
    }

    /// Whether a DSLR's lens stabilizer is turned off (C16, F32).
    pub fn turn_off_stabilizer(&self) -> bool {
        self.file.turn_off_stabilizer
    }

    pub fn set_turn_off_stabilizer(&mut self, on: bool) -> project::Result<()> {
        if self.file.turn_off_stabilizer == on {
            return Ok(());
        }
        self.file.turn_off_stabilizer = on;
        self.save()
    }

    /// Whether a picture taken with the lens stabilizer on is warned about
    /// (C16, F32).
    pub fn stabilizer_warning(&self) -> bool {
        self.file.stabilizer_warning
    }

    pub fn set_stabilizer_warning(&mut self, on: bool) -> project::Result<()> {
        if self.file.stabilizer_warning == on {
            return Ok(());
        }
        self.file.stabilizer_warning = on;
        self.save()
    }

    /// The camera settings a shot starts with where it has saved none
    /// (CT7): the frames averaged picked in Settings (F27).
    pub fn camera_defaults(&self) -> CameraSettings {
        let mut defaults = CameraSettings::default();
        defaults.set(
            Setting::FrameAveraging,
            Some(frame_averaging_label(self.frame_averaging())),
        );
        defaults
    }

    /// The assumptions behind script length estimates (DT13, F23), kept
    /// within the values offered.
    pub fn estimate(&self) -> Estimate {
        self.file.estimate.clamped()
    }

    pub fn set_estimate(&mut self, estimate: Estimate) -> project::Result<()> {
        let estimate = estimate.clamped();
        if self.file.estimate == estimate {
            return Ok(());
        }
        self.file.estimate = estimate;
        self.save()
    }

    /// The default titles of the X-sheet's columns, each empty where the
    /// program's own is used (AT27, F29).
    pub fn xsheet_titles(&self) -> Titles {
        self.file.xsheet_titles.clone().trimmed()
    }

    pub fn set_xsheet_titles(&mut self, titles: Titles) -> project::Result<()> {
        let titles = titles.trimmed();
        if self.file.xsheet_titles == titles {
            return Ok(());
        }
        self.file.xsheet_titles = titles;
        self.save()
    }

    /// Forgets the recent project in `path`, leaving the project itself
    /// untouched (P2). When it was the one the next launch would reopen,
    /// that launch shows the project picker instead of reopening the one
    /// after it, which was not the last opened (R9).
    pub fn remove_recent(&mut self, path: &Path) -> project::Result<()> {
        let Some(index) = self.file.recent.iter().position(|r| r.path == path) else {
            return Ok(());
        };
        self.file.recent.remove(index);
        if index == 0 {
            self.file.project_closed = true;
        }
        self.save()
    }

    /// Forgets every recent project. Project data is not touched (F5).
    pub fn clear_recent(&mut self) -> project::Result<()> {
        self.file.recent.clear();
        self.save()
    }

    /// The keyboard shortcuts (K3).
    pub fn keymap(&self) -> Keymap {
        let mut map = Keymap::from_config(&self.file.shortcuts);
        map.controllers.clone_from(&self.file.controllers);
        map
    }

    /// Remembers the keyboard shortcuts the user set in Settings (K3).
    pub fn set_keymap(&mut self, keymap: &Keymap) -> project::Result<()> {
        let shortcuts = keymap.to_config();
        if self.file.shortcuts == shortcuts && self.file.controllers == keymap.controllers {
            return Ok(());
        }
        self.file.shortcuts = shortcuts;
        self.file.controllers.clone_from(&keymap.controllers);
        self.save()
    }

    /// Writes again what the last change could not, as when the user asks
    /// for the same settings a second time (F21).
    pub fn save_again(&mut self) -> project::Result<()> {
        if self.unsaved { self.save() } else { Ok(()) }
    }

    fn save(&mut self) -> project::Result<()> {
        self.unsaved = true;
        self.write()?;
        self.unsaved = false;
        Ok(())
    }

    fn write(&self) -> project::Result<()> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        if let Some(parent) = path.parent() {
            disk::create_dir(parent)?;
        }
        disk::write_config(path, &self.file)
    }
}

#[cfg(any(test, feature = "screenshots"))]
impl Settings {
    /// The default settings, which are never saved.
    pub fn unsaved() -> Self {
        Self::load_from(None).0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use brick_project::Column;

    #[test]
    fn a_file_that_cannot_be_read_is_kept_beside_the_next() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        std::fs::write(&path, "theme = 3 # mine").unwrap();
        let (mut settings, error) = Settings::load_from(Some(path.clone()));
        assert!(error.is_some());
        settings.add_recent(Path::new("/a"), "A").unwrap();
        assert!(Settings::load_from(Some(path)).1.is_none());
        let kept = std::fs::read_to_string(dir.path().join("settings.toml.damaged"));
        assert_eq!(kept.unwrap(), "theme = 3 # mine");
    }

    #[test]
    fn recent_projects_are_most_recent_first_and_unique() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("brick/settings.toml");
        let (mut settings, error) = Settings::load_from(Some(path.clone()));
        assert!(error.is_none());

        settings.add_recent(Path::new("/a"), "A").unwrap();
        settings.add_recent(Path::new("/b"), "B").unwrap();
        settings.add_recent(Path::new("/a"), "A2").unwrap();

        let (reloaded, _) = Settings::load_from(Some(path.clone()));
        let names: Vec<_> = reloaded.recent().iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["A2", "B"]);

        settings.clear_recent().unwrap();
        let (reloaded, _) = Settings::load_from(Some(path));
        assert!(reloaded.recent().is_empty());
    }

    #[test]
    fn a_removed_recent_project_is_forgotten_and_not_reopened_after_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("brick/settings.toml");
        let (mut settings, _) = Settings::load_from(Some(path.clone()));
        settings.add_recent(Path::new("/a"), "A").unwrap();
        settings.add_recent(Path::new("/b"), "B").unwrap();

        settings.remove_recent(Path::new("/a")).unwrap();
        let (reloaded, _) = Settings::load_from(Some(path.clone()));
        let names: Vec<_> = reloaded.recent().iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["B"]);
        // Removing one further down leaves the last project to reopen.
        assert!(!reloaded.project_closed());

        settings.add_recent(Path::new("/a"), "A").unwrap();
        settings.remove_recent(Path::new("/a")).unwrap();
        let (reloaded, _) = Settings::load_from(Some(path.clone()));
        assert_eq!(reloaded.recent().len(), 1);
        // B was not the last opened, so it is not reopened in A's place.
        assert!(reloaded.project_closed());

        // A project not listed changes nothing.
        settings.remove_recent(Path::new("/c")).unwrap();
        assert_eq!(settings.recent().len(), 1);
    }

    #[test]
    fn what_a_recent_project_holds_is_kept_until_it_is_closed_again() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("brick/settings.toml");
        let (mut settings, _) = Settings::load_from(Some(path.clone()));
        settings.add_recent(Path::new("/a"), "A").unwrap();
        settings.add_recent(Path::new("/b"), "B").unwrap();
        assert!(settings.recent().iter().all(|r| r.opened.is_some()));
        assert!(settings.recent().iter().all(|r| r.summary.is_none()));

        let summary = ProjectSummary {
            cover: Some(PathBuf::from("/a/cover.jpg")),
            frames: 12,
            recorded: 0.5,
            total: 30.0,
        };
        settings
            .summarize_recent(Path::new("/a"), summary.clone())
            .unwrap();
        // A project no longer among the recent ones is not added back.
        settings
            .summarize_recent(Path::new("/gone"), summary.clone())
            .unwrap();
        // Opening it again moves it to the front without forgetting it.
        settings.add_recent(Path::new("/a"), "A").unwrap();

        let (reloaded, error) = Settings::load_from(Some(path));
        assert!(error.is_none());
        let recent = reloaded.recent();
        assert_eq!(recent.len(), 2);
        assert_eq!(recent[0].path, Path::new("/a"));
        assert_eq!(recent[0].summary.as_ref(), Some(&summary));
        assert_eq!(recent[1].summary, None);
    }

    #[test]
    fn closing_a_project_is_remembered_until_one_is_opened() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("brick/settings.toml");
        let (mut settings, _) = Settings::load_from(Some(path.clone()));
        assert!(!settings.project_closed());

        settings.add_recent(Path::new("/a"), "A").unwrap();
        settings.set_project_closed().unwrap();
        let (mut reloaded, _) = Settings::load_from(Some(path.clone()));
        assert!(reloaded.project_closed());

        reloaded.add_recent(Path::new("/a"), "A").unwrap();
        let (reloaded, _) = Settings::load_from(Some(path));
        assert!(!reloaded.project_closed());
    }

    #[test]
    fn theme_is_remembered() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("brick/settings.toml");
        let (mut settings, _) = Settings::load_from(Some(path.clone()));
        assert_eq!(settings.theme(), ThemeChoice::Black);

        settings.set_theme(ThemeChoice::Light).unwrap();
        let (reloaded, _) = Settings::load_from(Some(path));
        assert_eq!(reloaded.theme(), ThemeChoice::Light);
    }

    #[test]
    fn ui_scale_is_remembered() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("brick/settings.toml");
        let (mut settings, _) = Settings::load_from(Some(path.clone()));
        assert_eq!(settings.ui_scale(), UiScale::default());

        let scale = UiScale::from(150);
        settings.set_ui_scale(scale).unwrap();
        assert!(
            std::fs::read_to_string(&path)
                .unwrap()
                .contains("ui_scale = 150")
        );
        let (reloaded, _) = Settings::load_from(Some(path));
        assert_eq!(reloaded.ui_scale(), scale);
    }

    /// F21: settings asked for again after they could not be written are
    /// written, not taken as saved because nothing changed since.
    #[test]
    fn settings_that_could_not_be_written_are_written_again() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("brick");
        let path = folder.join("settings.toml");
        // A file where the folder goes keeps anything from being written.
        std::fs::write(&folder, "in the way").unwrap();
        let (mut settings, _) = Settings::load_from(Some(path.clone()));
        let save = |settings: &mut Settings| {
            settings
                .set_ui_scale(UiScale::from(150))
                .and_then(|()| settings.save_again())
        };
        assert!(save(&mut settings).is_err());
        assert!(save(&mut settings).is_err());
        std::fs::remove_file(&folder).unwrap();
        assert!(save(&mut settings).is_ok());
        let (reloaded, error) = Settings::load_from(Some(path));
        assert!(error.is_none());
        assert_eq!(reloaded.ui_scale(), UiScale::from(150));
    }

    #[test]
    fn tab_is_remembered() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("brick/settings.toml");
        let (mut settings, _) = Settings::load_from(Some(path.clone()));
        assert_eq!(settings.tab(), Tab::Direct);

        for tab in Tab::ALL {
            settings.set_tab(tab).unwrap();
            let (reloaded, _) = Settings::load_from(Some(path.clone()));
            assert_eq!(reloaded.tab(), tab);
        }
        // A tab name not recognized gives the first tab.
        std::fs::write(&path, "tab = \"storyboard\"\n").unwrap();
        let (reloaded, error) = Settings::load_from(Some(path));
        assert!(error.is_none());
        assert_eq!(reloaded.tab(), Tab::Direct);
    }

    #[test]
    fn animation_layout_is_remembered() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("brick/settings.toml");
        let (mut settings, _) = Settings::load_from(Some(path.clone()));
        assert_eq!(settings.animation(), Remembered::default());
        assert_eq!(settings.animation().overlay, Overlay::Onion);

        let changed = Remembered {
            timeline_collapsed: true,
            overlay: Overlay::Difference,
            frame_width: 48,
            xsheet_shown: true,
            xsheet_width: 560,
            reference_shown: true,
            reference_window: true,
            muted: true,
            waveform_shown: false,
            waveform_height: 96,
            drawing_shown: true,
            notes_shown: true,
        };
        settings.set_animation(changed).unwrap();
        assert!(
            std::fs::read_to_string(&path)
                .unwrap()
                .contains("overlay = \"difference\"")
        );
        let (mut reloaded, _) = Settings::load_from(Some(path.clone()));
        assert_eq!(reloaded.animation(), changed);

        reloaded.set_animation(Remembered::default()).unwrap();
        let (reloaded, _) = Settings::load_from(Some(path));
        assert_eq!(reloaded.animation(), Remembered::default());
    }

    #[test]
    fn audio_layout_is_remembered_within_range() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("brick/settings.toml");
        let (mut settings, _) = Settings::load_from(Some(path.clone()));
        assert_eq!(settings.audio(), audio_tab::Remembered::default());
        let changed = audio_tab::Remembered {
            details_width: 520,
            lane_height: 120,
            side: SidePanel::XSheet,
        };
        settings.set_audio(changed).unwrap();
        let (mut reloaded, _) = Settings::load_from(Some(path.clone()));
        assert_eq!(reloaded.audio(), changed);
        // The notes take the X-sheet's place.
        let notes = audio_tab::Remembered {
            side: SidePanel::Notes,
            ..changed
        };
        reloaded.set_audio(notes).unwrap();
        let (reloaded, _) = Settings::load_from(Some(path.clone()));
        assert_eq!(reloaded.audio(), notes);
        // Sizes edited by hand are kept within those offered.
        std::fs::write(&path, "audio_details_width = 1\naudio_lane_height = 9000\n").unwrap();
        let (reloaded, _) = Settings::load_from(Some(path));
        assert_eq!(reloaded.audio().details_width, *DETAILS_WIDTHS.start());
        assert_eq!(reloaded.audio().lane_height, *LANE_HEIGHTS.end());
    }

    #[test]
    fn moco_layout_is_remembered_within_range() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("brick/settings.toml");
        let (mut settings, _) = Settings::load_from(Some(path.clone()));
        assert_eq!(settings.moco(), moco::Remembered::default());
        let changed = moco::Remembered {
            details_width: 480,
            side: SidePanel::Notes,
        };
        settings.set_moco(changed).unwrap();
        let (reloaded, _) = Settings::load_from(Some(path.clone()));
        assert_eq!(reloaded.moco(), changed);
        // A width edited by hand is kept within those offered.
        std::fs::write(&path, "moco_details_width = 9000\n").unwrap();
        let (reloaded, _) = Settings::load_from(Some(path));
        assert_eq!(reloaded.moco().details_width, *moco::DETAILS_WIDTHS.end());
    }

    #[test]
    fn notes_split_is_remembered() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("brick/settings.toml");
        let (mut settings, _) = Settings::load_from(Some(path.clone()));
        assert_eq!(settings.notes_split(), DEFAULT_SPLIT);
        settings.set_notes_split([0.5, 0.75]).unwrap();
        let (reloaded, _) = Settings::load_from(Some(path.clone()));
        assert_eq!(reloaded.notes_split(), [0.5, 0.75]);
        // One edited by hand that cannot be drawn gives the default.
        std::fs::write(&path, "notes_split = [0.9, 0.1]\n").unwrap();
        let (reloaded, _) = Settings::load_from(Some(path));
        assert_eq!(reloaded.notes_split(), DEFAULT_SPLIT);
    }

    #[test]
    fn lighting_is_remembered() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("brick/settings.toml");
        let (mut settings, _) = Settings::load_from(Some(path.clone()));
        assert_eq!(settings.lighting_tab(), lighting::Remembered::default());
        assert!(settings.lighting_tab().follow);
        assert_eq!(settings.lighting(), &LightingSettings::default());
        settings.set_theme(ThemeChoice::Light).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            !text.contains("lighting."),
            "nothing set up is left out: {text}"
        );
        let tab = lighting::Remembered {
            details_width: 500,
            lane_height: 120,
            follow: false,
            presets_shown: false,
            side: SidePanel::XSheet,
        };
        settings.set_lighting_tab(tab).unwrap();
        let mut lighting = LightingSettings::default();
        lighting.home_assistant.url = "http://homeassistant.local:8123".into();
        lighting.home_assistant.token = "token".into();
        settings.set_lighting(lighting.clone()).unwrap();
        // Saved with the other settings, after the tables before it.
        settings.set_theme(ThemeChoice::Black).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("[lighting.home_assistant]"), "{text}");
        let (reloaded, error) = Settings::load_from(Some(path.clone()));
        assert!(error.is_none());
        assert_eq!(reloaded.lighting_tab(), tab);
        assert_eq!(reloaded.lighting(), &lighting);
        std::fs::write(
            &path,
            "lighting_details_width = 9000\nlighting_lane_height = 1\n",
        )
        .unwrap();
        let (reloaded, _) = Settings::load_from(Some(path));
        assert_eq!(
            reloaded.lighting_tab().details_width,
            *lighting::DETAILS_WIDTHS.end()
        );
        assert_eq!(
            reloaded.lighting_tab().lane_height,
            *lighting::LANE_HEIGHTS.start()
        );
    }

    #[test]
    fn monitor_preferences_load_from_older_or_hand_edited_settings() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        std::fs::write(&path, "controls_width = 400").unwrap();
        let (settings, error) = Settings::load_from(Some(path.clone()));
        assert!(error.is_none());
        assert_eq!(
            settings.cinematography().monitor,
            cinematography::Monitor::default()
        );

        std::fs::write(
            &path,
            "[monitor]\npeaking = true\nzebra = true\nsensitivity = 500\npercent = 500",
        )
        .unwrap();
        let (settings, error) = Settings::load_from(Some(path));
        assert!(error.is_none());
        let aids = settings.cinematography().monitor.aids().unwrap();
        assert_eq!(aids.peaking.unwrap().0, 2);
        assert_eq!(aids.zebra, Some(255));
    }

    #[test]
    fn cinematography_preferences_are_remembered() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("brick/settings.toml");
        let (mut settings, _) = Settings::load_from(Some(path.clone()));
        let default = settings.cinematography();
        assert!(default.monitor.aids().is_none());
        assert_eq!(default.scope, Scope::Histogram);
        assert!(!default.scopes_collapsed);
        assert_eq!(default.scopes_height, crate::scopes::DEFAULT_SCOPE_HEIGHT);
        assert_eq!(default.controls_width, *CONTROLS_WIDTHS.start());
        let changed = cinematography::Remembered {
            monitor: toml::from_str(
                "peaking = true
                 sensitivity = 84
                 color = [12, 44, 180]
                 zebra = true
                 percent = 90
                 hidden = true",
            )
            .unwrap(),
            scope: Scope::Parade,
            scopes_collapsed: true,
            scopes_height: 260,
            controls_width: 420,
            notes_shown: true,
        };
        settings.set_cinematography(changed).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("scope = \"parade\""));
        assert!(text.contains("scopes_collapsed = true"));
        assert!(text.contains("scopes_height = 260"));
        assert!(text.contains("controls_width = 420"));
        let (reloaded, _) = Settings::load_from(Some(path.clone()));
        assert_eq!(reloaded.cinematography(), changed);

        std::fs::write(&path, "controls_width = 5000\n").unwrap();
        let (reloaded, _) = Settings::load_from(Some(path.clone()));
        assert_eq!(
            reloaded.cinematography().controls_width,
            *CONTROLS_WIDTHS.end()
        );
        std::fs::write(&path, "controls_width = 1\n").unwrap();
        let (reloaded, _) = Settings::load_from(Some(path.clone()));
        assert_eq!(
            reloaded.cinematography().controls_width,
            *CONTROLS_WIDTHS.start()
        );
        std::fs::write(&path, "scopes_height = 5000\n").unwrap();
        let (reloaded, _) = Settings::load_from(Some(path.clone()));
        assert_eq!(
            reloaded.cinematography().scopes_height,
            *SCOPE_HEIGHTS.end()
        );
        std::fs::write(&path, "scopes_height = 1\n").unwrap();
        let (reloaded, _) = Settings::load_from(Some(path));
        assert_eq!(
            reloaded.cinematography().scopes_height,
            *SCOPE_HEIGHTS.start()
        );
    }

    #[test]
    fn waveform_is_shown_by_default_and_its_height_stays_in_range() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("brick/settings.toml");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "muted = true\n").unwrap();
        let (settings, _) = Settings::load_from(Some(path.clone()));
        assert!(settings.animation().waveform_shown);
        assert_eq!(
            settings.animation().waveform_height,
            crate::animation::DEFAULT_WAVE_HEIGHT
        );

        std::fs::write(&path, "waveform_height = 1\n").unwrap();
        let (settings, _) = Settings::load_from(Some(path.clone()));
        assert_eq!(settings.animation().waveform_height, *WAVE_HEIGHTS.start());

        std::fs::write(&path, "waveform_height = 5000\n").unwrap();
        let (settings, _) = Settings::load_from(Some(path));
        assert_eq!(settings.animation().waveform_height, *WAVE_HEIGHTS.end());
    }

    #[test]
    fn frame_width_defaults_to_the_widest_and_stays_in_range() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("brick/settings.toml");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "timeline_collapsed = true\n").unwrap();
        let (settings, error) = Settings::load_from(Some(path.clone()));
        assert!(error.is_none());
        assert_eq!(settings.animation().frame_width, *FRAME_WIDTHS.end());

        std::fs::write(&path, "frame_width = 1\n").unwrap();
        let (settings, _) = Settings::load_from(Some(path.clone()));
        assert_eq!(settings.animation().frame_width, *FRAME_WIDTHS.start());

        std::fs::write(&path, "frame_width = 5000\n").unwrap();
        let (settings, _) = Settings::load_from(Some(path));
        assert_eq!(settings.animation().frame_width, *FRAME_WIDTHS.end());
    }

    #[test]
    fn xsheet_width_defaults_to_the_narrowest_and_stays_in_range() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("brick/settings.toml");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "xsheet_shown = true\n").unwrap();
        let (settings, _) = Settings::load_from(Some(path.clone()));
        assert_eq!(settings.animation().xsheet_width, *XSHEET_WIDTHS.start());

        std::fs::write(&path, "xsheet_width = 1\n").unwrap();
        let (settings, _) = Settings::load_from(Some(path.clone()));
        assert_eq!(settings.animation().xsheet_width, *XSHEET_WIDTHS.start());

        std::fs::write(&path, "xsheet_width = 5000\n").unwrap();
        let (settings, _) = Settings::load_from(Some(path));
        assert_eq!(settings.animation().xsheet_width, *XSHEET_WIDTHS.end());
    }

    #[test]
    fn project_location_is_remembered_and_falls_back_to_the_default() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("brick/settings.toml");
        let (mut settings, _) = Settings::load_from(Some(path.clone()));
        assert_eq!(settings.project_location(), None);
        assert_eq!(settings.new_project_location(), default_project_location());

        let projects = dir.path().join("films");
        std::fs::create_dir(&projects).unwrap();
        settings
            .set_project_location(Some(projects.clone()))
            .unwrap();
        let (mut reloaded, _) = Settings::load_from(Some(path.clone()));
        assert_eq!(reloaded.project_location(), Some(projects.as_path()));
        assert_eq!(reloaded.new_project_location(), Some(projects.clone()));

        // A folder that has gone is still remembered, but not offered.
        std::fs::remove_dir(&projects).unwrap();
        assert_eq!(reloaded.project_location(), Some(projects.as_path()));
        assert_eq!(reloaded.new_project_location(), default_project_location());

        reloaded.set_project_location(None).unwrap();
        assert!(
            !std::fs::read_to_string(&path)
                .unwrap()
                .contains("project_location")
        );
    }

    #[test]
    fn the_backup_folder_is_remembered_while_its_drive_is_away() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("brick/settings.toml");
        let (mut settings, _) = Settings::load_from(Some(path.clone()));
        assert_eq!(settings.backup_folder(), None);
        let drive = dir.path().join("unplugged");
        settings.set_backup_folder(Some(drive.clone())).unwrap();
        let (mut reloaded, _) = Settings::load_from(Some(path.clone()));
        assert_eq!(reloaded.backup_folder(), Some(drive.as_path()));
        reloaded.set_backup_folder(None).unwrap();
        assert_eq!(Settings::load_from(Some(path)).0.backup_folder(), None);
    }

    #[test]
    fn frame_rate_is_remembered_and_falls_back_to_the_default() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        let (mut settings, _) = Settings::load_from(Some(path.clone()));
        assert_eq!(settings.frame_rate(), FrameRate::default());

        let twelve = FrameRate::try_from(12).unwrap();
        settings.set_frame_rate(twelve).unwrap();
        let (reloaded, _) = Settings::load_from(Some(path.clone()));
        assert_eq!(reloaded.frame_rate(), twelve);

        // A rate that is not supported (W1) gives the default, and the
        // other settings are still read.
        std::fs::write(&path, "frame_rate = 25\ntheme = \"light\"\n").unwrap();
        let (reloaded, error) = Settings::load_from(Some(path));
        assert!(error.is_none());
        assert_eq!(reloaded.frame_rate(), FrameRate::default());
        assert_eq!(reloaded.theme(), ThemeChoice::Light);
    }

    #[test]
    fn keep_awake_is_on_by_default_and_remembered() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        let (mut settings, _) = Settings::load_from(Some(path.clone()));
        assert!(settings.keep_awake());

        settings.set_keep_awake(false).unwrap();
        let (reloaded, _) = Settings::load_from(Some(path.clone()));
        assert!(!reloaded.keep_awake());

        // Settings saved before it existed keep the computer awake.
        std::fs::write(&path, "theme = \"light\"\n").unwrap();
        let (reloaded, _) = Settings::load_from(Some(path));
        assert!(reloaded.keep_awake());
    }

    #[test]
    fn scrub_audio_is_on_by_default_and_remembered() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        let (mut settings, _) = Settings::load_from(Some(path.clone()));
        assert!(settings.scrub_audio());

        settings.set_scrub_audio(false).unwrap();
        let (reloaded, _) = Settings::load_from(Some(path.clone()));
        assert!(!reloaded.scrub_audio());

        // Settings saved before it existed play frames while scrubbing.
        std::fs::write(&path, "theme = \"light\"\n").unwrap();
        let (reloaded, _) = Settings::load_from(Some(path));
        assert!(reloaded.scrub_audio());
    }

    #[test]
    fn reopen_last_project_is_on_by_default_and_remembered() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        let (mut settings, _) = Settings::load_from(Some(path.clone()));
        assert!(settings.reopen_last_project());

        settings.set_reopen_last_project(false).unwrap();
        let (reloaded, _) = Settings::load_from(Some(path.clone()));
        assert!(!reloaded.reopen_last_project());

        // Settings saved before it existed reopen the last project.
        std::fs::write(&path, "theme = \"light\"\n").unwrap();
        let (reloaded, _) = Settings::load_from(Some(path));
        assert!(reloaded.reopen_last_project());
    }

    #[test]
    fn play_side_is_1280_by_default_and_remembered() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        let (mut settings, _) = Settings::load_from(Some(path.clone()));
        assert_eq!(settings.play_side(), 1280);

        settings.set_play_side(1920).unwrap();
        let (reloaded, _) = Settings::load_from(Some(path.clone()));
        assert_eq!(reloaded.play_side(), 1920);

        // A side not offered gives the default.
        std::fs::write(&path, "play_side = 1000\n").unwrap();
        let (reloaded, _) = Settings::load_from(Some(path));
        assert_eq!(reloaded.play_side(), 1280);
    }

    #[test]
    fn playback_volume_is_full_by_default_and_remembered() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        let (mut settings, _) = Settings::load_from(Some(path.clone()));
        assert_eq!(settings.playback_volume(), 100);
        assert!((settings.playback_gain() - 1.0).abs() < 1e-6);

        settings.set_playback_volume(40).unwrap();
        let (reloaded, error) = Settings::load_from(Some(path.clone()));
        assert!(error.is_none());
        assert_eq!(reloaded.playback_volume(), 40);
        assert!((reloaded.playback_gain() - 0.4).abs() < 1e-6);

        // More than the most offered plays at the most.
        std::fs::write(&path, "playback_volume = 250\n").unwrap();
        let (reloaded, _) = Settings::load_from(Some(path.clone()));
        assert_eq!(reloaded.playback_volume(), 100);

        // Settings saved before it existed play at full volume.
        std::fs::write(&path, "theme = \"light\"\n").unwrap();
        let (reloaded, _) = Settings::load_from(Some(path));
        assert_eq!(reloaded.playback_volume(), 100);
    }

    #[test]
    fn sounds_are_on_by_default_and_remembered() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        let (mut settings, _) = Settings::load_from(Some(path.clone()));
        assert_eq!(*settings.sounds(), SoundSettings::default());

        let mut sounds = SoundSettings::default();
        sounds.capture_start.enabled = false;
        sounds.capture_done.file = Some(dir.path().join("done.wav"));
        settings.set_sounds(sounds.clone()).unwrap();
        // Saved along with the other tables.
        settings.set_keep_awake(false).unwrap();
        let (reloaded, error) = Settings::load_from(Some(path.clone()));
        assert!(error.is_none());
        assert_eq!(*reloaded.sounds(), sounds);

        // Settings saved before they existed hear Brick's own sounds.
        std::fs::write(&path, "theme = \"light\"\n").unwrap();
        let (reloaded, _) = Settings::load_from(Some(path));
        assert_eq!(*reloaded.sounds(), SoundSettings::default());
    }

    #[test]
    fn remember_window_is_on_by_default_and_remembered() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        let (mut settings, _) = Settings::load_from(Some(path.clone()));
        assert!(settings.remember_window());

        settings.set_remember_window(false).unwrap();
        let (reloaded, _) = Settings::load_from(Some(path.clone()));
        assert!(!reloaded.remember_window());

        // Settings saved before it existed remember the window.
        std::fs::write(&path, "theme = \"light\"\n").unwrap();
        let (reloaded, _) = Settings::load_from(Some(path));
        assert!(reloaded.remember_window());
    }

    #[test]
    fn low_disk_minutes_are_remembered_and_kept_in_range() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        let (mut settings, _) = Settings::load_from(Some(path.clone()));
        assert_eq!(settings.low_disk_minutes(), 5);

        settings.set_low_disk_minutes(0).unwrap();
        let (reloaded, _) = Settings::load_from(Some(path.clone()));
        assert_eq!(reloaded.low_disk_minutes(), 0);

        std::fs::write(&path, "low_disk_minutes = 200\n").unwrap();
        let (reloaded, error) = Settings::load_from(Some(path));
        assert!(error.is_none());
        assert_eq!(reloaded.low_disk_minutes(), MAX_LOW_DISK_MINUTES);
    }

    #[test]
    fn capture_delay_is_remembered_and_kept_in_range() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        let (mut settings, _) = Settings::load_from(Some(path.clone()));
        assert_eq!(settings.capture_delay(), 0);

        settings.set_capture_delay(7).unwrap();
        let (reloaded, _) = Settings::load_from(Some(path.clone()));
        assert_eq!(reloaded.capture_delay(), 7);

        std::fs::write(&path, "capture_delay = 200\n").unwrap();
        let (reloaded, error) = Settings::load_from(Some(path));
        assert!(error.is_none());
        assert_eq!(reloaded.capture_delay(), MAX_DELAY);
    }

    #[test]
    fn camera_screen_is_off_by_default_and_remembered() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        let (mut settings, _) = Settings::load_from(Some(path.clone()));
        assert!(!settings.camera_screen());

        settings.set_camera_screen(true).unwrap();
        let (reloaded, _) = Settings::load_from(Some(path.clone()));
        assert!(reloaded.camera_screen());

        settings.set_camera_screen(false).unwrap();
        let (reloaded, _) = Settings::load_from(Some(path));
        assert!(!reloaded.camera_screen());
    }

    #[test]
    fn black_while_capturing_is_on_by_default_and_remembered() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        let (mut settings, _) = Settings::load_from(Some(path.clone()));
        assert!(settings.black_while_capturing());

        settings.set_black_while_capturing(false).unwrap();
        let (reloaded, _) = Settings::load_from(Some(path.clone()));
        assert!(!reloaded.black_while_capturing());

        // Settings saved before it existed keep it on.
        std::fs::write(&path, "camera_screen = true\n").unwrap();
        let (reloaded, _) = Settings::load_from(Some(path));
        assert!(reloaded.black_while_capturing());
    }

    #[test]
    fn stabilizer_settings_are_on_by_default_and_remembered() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        let (mut settings, _) = Settings::load_from(Some(path.clone()));
        assert!(settings.turn_off_stabilizer());
        assert!(settings.stabilizer_warning());

        settings.set_turn_off_stabilizer(false).unwrap();
        settings.set_stabilizer_warning(false).unwrap();
        let (reloaded, _) = Settings::load_from(Some(path.clone()));
        assert!(!reloaded.turn_off_stabilizer());
        assert!(!reloaded.stabilizer_warning());

        // Settings saved before they existed keep them on.
        std::fs::write(&path, "camera_screen = true\n").unwrap();
        let (reloaded, _) = Settings::load_from(Some(path));
        assert!(reloaded.turn_off_stabilizer());
        assert!(reloaded.stabilizer_warning());
    }

    #[test]
    fn anti_flicker_defaults_to_the_camera_and_is_remembered() {
        use brick_camera::AntiFlicker;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        let (mut settings, _) = Settings::load_from(Some(path.clone()));
        assert_eq!(settings.anti_flicker(), AntiFlicker::Camera);
        for mode in [AntiFlicker::Hz50, AntiFlicker::Hz60, AntiFlicker::Camera] {
            settings.set_anti_flicker(mode).unwrap();
            assert_eq!(
                Settings::load_from(Some(path.clone())).0.anti_flicker(),
                mode
            );
        }
    }

    #[test]
    fn activity_led_defaults_to_off_and_is_remembered() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        let (mut settings, _) = Settings::load_from(Some(path.clone()));
        assert_eq!(settings.activity_led(), "Off");
        settings.set_activity_led("Auto").unwrap();
        let (reloaded, _) = Settings::load_from(Some(path));
        assert_eq!(reloaded.activity_led(), "Auto");
    }

    #[test]
    fn frame_averaging_is_remembered_and_offered() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        let (mut settings, _) = Settings::load_from(Some(path.clone()));
        assert_eq!(settings.frame_averaging(), 1);
        assert_eq!(
            settings.camera_defaults().get(Setting::FrameAveraging),
            Some("1")
        );

        settings.set_frame_averaging(8).unwrap();
        let (reloaded, _) = Settings::load_from(Some(path.clone()));
        assert_eq!(reloaded.frame_averaging(), 8);
        assert_eq!(
            reloaded.camera_defaults().get(Setting::FrameAveraging),
            Some("8")
        );

        std::fs::write(&path, "frame_averaging = 3\n").unwrap();
        let (reloaded, error) = Settings::load_from(Some(path));
        assert!(error.is_none());
        assert_eq!(reloaded.frame_averaging(), 1);
    }

    #[test]
    fn keymap_is_remembered() {
        use crate::keymap::{Command, Shortcut};
        use eframe::egui::Key;

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("brick/settings.toml");
        let (mut settings, _) = Settings::load_from(Some(path.clone()));
        assert!(settings.keymap().all_default());

        let mut keymap = Keymap::default();
        keymap
            .add(Command::PlayStop, Shortcut::key(Key::K))
            .unwrap();
        keymap.remove(Command::Loop, Shortcut::key(Key::L));
        keymap.controllers.numpad = true;
        keymap.controllers.apply(
            crate::controllers::Pad::Macro,
            crate::controllers::Preset::Review,
        );
        keymap
            .controllers
            .learn(
                &crate::controllers::Pad::Macro.buttons()[0],
                winit::keyboard::KeyCode::KeyK,
            )
            .unwrap();
        let buttons = crate::controllers::Pad::Numpad.buttons();
        keymap.controllers.set(&buttons[0], Some(Command::Live));
        keymap.controllers.set(&buttons[1], None);
        settings.set_keymap(&keymap).unwrap();
        // Saved beside the other settings, which are still read.
        settings.set_theme(ThemeChoice::Light).unwrap();
        let (reloaded, error) = Settings::load_from(Some(path.clone()));
        assert!(error.is_none());
        assert_eq!(reloaded.keymap(), keymap);
        assert_eq!(reloaded.theme(), ThemeChoice::Light);

        settings.set_keymap(&Keymap::default()).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("shortcuts"), "{text}");
    }

    #[test]
    fn xsheet_titles_are_remembered_and_trimmed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        let (mut settings, _) = Settings::load_from(Some(path.clone()));
        assert!(settings.xsheet_titles().is_empty());

        let mut titles = Titles::default();
        titles.set(Column::Audio, "Sound");
        titles.set(Column::Camera, "Cam");
        settings.set_xsheet_titles(titles.clone()).unwrap();
        let (reloaded, _) = Settings::load_from(Some(path.clone()));
        assert_eq!(reloaded.xsheet_titles(), titles);

        std::fs::write(&path, "[xsheet_titles]\naction = \" Move \"\n").unwrap();
        let (reloaded, error) = Settings::load_from(Some(path.clone()));
        assert!(error.is_none());
        assert_eq!(reloaded.xsheet_titles().get(Column::Action), "Move");

        settings.set_xsheet_titles(Titles::default()).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("xsheet_titles"), "{text}");
    }

    #[test]
    fn estimate_is_remembered_and_kept_in_range() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        let (mut settings, _) = Settings::load_from(Some(path.clone()));
        assert_eq!(settings.estimate(), Estimate::default());

        let slower = Estimate {
            seconds_per_page: 75,
            lines_per_page: 50,
        };
        settings.set_estimate(slower).unwrap();
        let (reloaded, _) = Settings::load_from(Some(path.clone()));
        assert_eq!(reloaded.estimate(), slower);

        std::fs::write(&path, "[estimate]\nseconds_per_page = 0\n").unwrap();
        let (reloaded, error) = Settings::load_from(Some(path));
        assert!(error.is_none());
        assert_eq!(
            reloaded.estimate(),
            Estimate {
                seconds_per_page: 5,
                lines_per_page: 55,
            }
        );
    }

    #[test]
    fn recent_list_is_capped() {
        let (mut settings, _) = Settings::load_from(None);
        for i in 0..MAX_RECENT + 3 {
            settings
                .add_recent(&PathBuf::from(format!("/p{i}")), "P")
                .unwrap();
        }
        assert_eq!(settings.recent().len(), MAX_RECENT);
        assert_eq!(settings.recent()[0].path, Path::new("/p12"));
    }
}
