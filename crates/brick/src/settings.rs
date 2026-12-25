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

/// What the Settings dialog edits (F21).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    /// The folder New Project offers to save projects in, picked in
    /// Settings (P3, F22). `None` uses the default (P3).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_location: Option<PathBuf>,
    /// The folder the open project is backed up in, picked in Settings
    /// (P22, F43). `None` keeps no backup.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backup_folder: Option<PathBuf>,
    /// The frame rate New Project starts at, picked in Settings (P3, F24).
    /// A rate that is not supported (W1) gives the default.
    pub frame_rate: u32,
    /// Whether the computer is kept awake while a project is open (F25).
    pub keep_awake: bool,
    /// Whether the Audio tab plays each frame the playhead is stepped or
    /// dragged to (AU13, F30).
    pub scrub_audio: bool,
    /// How loud the project's audio plays, in percent of its mix (F36).
    /// Sound effects keep their own volume (F35).
    pub playback_volume: u8,
    /// The longest side, in pixels, of a frame decoded for playback (F38).
    /// A side not offered gives the default.
    pub play_side: u32,
    /// Whether the last project is opened again at launch (R9, F33).
    pub reopen_last_project: bool,
    /// Whether the window opens where it was last closed (U11, F34).
    pub remember_window: bool,
    /// The seconds a capture waits, counting down, before it is taken
    /// (F26). A longer delay than allowed gives the longest.
    pub capture_delay: u8,
    /// The minutes of frames left on the project's disk below which the
    /// status bar shows the room left (P18, F42). More than allowed gives
    /// the most.
    pub low_disk_minutes: u8,
    /// The frames a webcam averages for each capture in a shot that has not
    /// saved its own (C11, F27). A number not offered gives one.
    pub frame_averaging: u16,
    /// How a webcam's power-line filter is set (C21, F27).
    pub anti_flicker: brick_camera::AntiFlicker,
    pub activity_led: Option<String>,
    /// Whether a DSLR shows live view on its own screen too (C15, F28).
    pub camera_screen: bool,
    /// Whether live view is shown black while a capture runs (C18, F37).
    pub black_while_capturing: bool,
    /// Whether a DSLR's lens stabilizer is turned off (C16, F32).
    pub turn_off_stabilizer: bool,
    /// Whether a picture taken with the lens stabilizer on is warned about
    /// (C16, F32).
    pub stabilizer_warning: bool,
    /// The assumptions behind script length estimates (DT13, F23). After
    /// the plain values, as a TOML table.
    pub estimate: Estimate,
    /// The default titles of the X-sheet's columns, each empty where the
    /// program's own is used (AT27, F29). A TOML table.
    #[serde(skip_serializing_if = "Titles::is_empty")]
    pub xsheet_titles: Titles,
    /// The Home Assistant server lights are set through (F31). A TOML
    /// table.
    pub lighting: LightingSettings,
    /// Whether the sound effects are heard and the sound each plays (C17,
    /// F35). A TOML table.
    pub sounds: SoundSettings,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            project_location: None,
            backup_folder: None,
            frame_rate: FrameRate::default().fps(),
            keep_awake: true,
            scrub_audio: true,
            playback_volume: MAX_PLAYBACK_VOLUME,
            play_side: DEFAULT_PLAY_SIDE,
            reopen_last_project: true,
            remember_window: true,
            capture_delay: 0,
            low_disk_minutes: 5,
            frame_averaging: 1,
            anti_flicker: Default::default(),
            activity_led: None,
            camera_screen: false,
            black_while_capturing: true,
            turn_off_stabilizer: true,
            stabilizer_warning: true,
            estimate: Estimate::default(),
            xsheet_titles: Titles::default(),
            lighting: LightingSettings::default(),
            sounds: SoundSettings::default(),
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(default)]
struct SettingsFile {
    /// Most recently opened first.
    recent: Vec<RecentProject>,
    /// Whether the last project was closed with Close Project (F8), so the
    /// next launch shows the project picker instead of reopening it (R9).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    project_closed: bool,
    /// The id of the last used camera, reconnected to automatically (C5).
    #[serde(skip_serializing_if = "Option::is_none")]
    last_camera: Option<String>,
    /// The theme picked from View > Theme (U9).
    theme: ThemeChoice,
    /// The scale picked from View > UI Scale (U10).
    ui_scale: UiScale,
    /// The tab last shown, opened again with the next project (W10). A name
    /// not recognized gives the first tab.
    #[serde(skip_serializing_if = "Option::is_none")]
    tab: Option<String>,
    /// Whether the Animation tab's timeline is collapsed (AT17).
    timeline_collapsed: bool,
    /// The live view overlay last picked on the Animation tab (AT18).
    overlay: Overlay,
    /// The width of the Animation tab's timeline frames (AT21).
    frame_width: u16,
    /// Whether the Animation tab's X-sheet is shown (AT26).
    xsheet_shown: bool,
    /// The width of the Animation tab's X-sheet (AT26).
    xsheet_width: u16,
    /// Whether the Animation tab shows the reference video (AU10).
    reference_shown: bool,
    /// Whether the reference video is in a window of its own (AU11).
    reference_window: bool,
    /// Whether the Animation tab's playback is muted (AU8).
    muted: bool,
    /// Whether the waveform under the Animation tab's timeline is shown
    /// (AU9).
    waveform_shown: bool,
    /// The height of the waveform under the Animation tab's timeline (AU9).
    waveform_height: u16,
    /// Whether the Animation tab's drawing panel is shown (AT28).
    drawing_shown: bool,
    /// The scope shown on the Cinematography tab (CT13).
    scope: Scope,
    /// The last monitoring aids and their visibility (CT18).
    monitor: cinematography::Monitor,
    /// Whether the Cinematography tab's scopes are collapsed (CT16).
    scopes_collapsed: bool,
    /// The height of the Cinematography tab's scopes (CT21).
    scopes_height: u16,
    /// The width of the Cinematography tab's camera controls (CT14).
    controls_width: u16,
    /// The width of the Audio tab's details (AU17).
    audio_details_width: u16,
    /// The height of the Audio tab's lanes (AU17).
    audio_lane_height: u16,
    /// Whether the Audio tab shows the X-sheet (AT48).
    audio_xsheet_shown: bool,
    /// The width of the Lighting tab's details (LT8).
    lighting_details_width: u16,
    /// The height of the Lighting tab's lanes (LT8).
    lighting_lane_height: u16,
    /// Whether the lights follow the Lighting tab's playhead (LT8).
    lights_follow: bool,
    /// Whether the Lighting tab shows the stops, whites, and gels.
    lighting_presets_shown: bool,
    /// Whether the Lighting tab shows the X-sheet (AT48).
    lighting_xsheet_shown: bool,
    /// The width of the MOCO tab's details (MC3).
    moco_details_width: u16,
    /// Whether the MOCO tab shows the X-sheet (AT48).
    moco_xsheet_shown: bool,
    /// Whether the Audio, Lighting, Cinematography, MOCO, and Animation
    /// tabs show the notes (DT16).
    audio_notes_shown: bool,
    lighting_notes_shown: bool,
    cinematography_notes_shown: bool,
    moco_notes_shown: bool,
    notes_shown: bool,
    /// Where the lines between the notes of the scene, shot, and take are,
    /// as shares of their height (DT16).
    notes_split: [f32; 2],
    /// What the Settings dialog edits (F21).
    #[serde(flatten)]
    preferences: Preferences,
    /// The keyboard shortcuts of the commands the user changed, by command
    /// (K3). A TOML table.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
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
            frame_width: Remembered::default().frame_width,
            xsheet_shown: false,
            xsheet_width: Remembered::default().xsheet_width,
            reference_shown: false,
            reference_window: false,
            muted: false,
            waveform_shown: Remembered::default().waveform_shown,
            waveform_height: Remembered::default().waveform_height,
            drawing_shown: false,
            monitor: cinematography::Monitor::default(),
            scope: Scope::default(),
            scopes_collapsed: false,
            scopes_height: cinematography::Remembered::default().scopes_height,
            controls_width: cinematography::Remembered::default().controls_width,
            audio_details_width: audio_tab::Remembered::default().details_width,
            audio_lane_height: audio_tab::Remembered::default().lane_height,
            audio_xsheet_shown: false,
            lighting_details_width: lighting::Remembered::default().details_width,
            lighting_lane_height: lighting::Remembered::default().lane_height,
            lights_follow: lighting::Remembered::default().follow,
            lighting_presets_shown: lighting::Remembered::default().presets_shown,
            lighting_xsheet_shown: false,
            moco_details_width: moco::Remembered::default().details_width,
            moco_xsheet_shown: false,
            audio_notes_shown: false,
            lighting_notes_shown: false,
            cinematography_notes_shown: false,
            moco_notes_shown: false,
            notes_shown: false,
            notes_split: DEFAULT_SPLIT,
            preferences: Preferences::default(),
            shortcuts: BTreeMap::new(),
            controllers: Default::default(),
        }
    }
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

/// The most minutes of frames the low disk warning can be set to (F42).
pub const MAX_LOW_DISK_MINUTES: u8 = 60;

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
        &self.file.preferences.lighting
    }

    pub fn set_lighting(&mut self, lighting: LightingSettings) -> project::Result<()> {
        if self.file.preferences.lighting == lighting {
            return Ok(());
        }
        self.file.preferences.lighting = lighting;
        self.save()
    }

    /// Whether the sound effects are heard and the sound each plays (C17,
    /// F35).
    pub fn sounds(&self) -> &SoundSettings {
        &self.file.preferences.sounds
    }

    pub fn set_sounds(&mut self, sounds: SoundSettings) -> project::Result<()> {
        if self.file.preferences.sounds == sounds {
            return Ok(());
        }
        self.file.preferences.sounds = sounds;
        self.save()
    }

    /// The folder the user picked for new projects, if any (F22).
    pub fn project_location(&self) -> Option<&Path> {
        self.file.preferences.project_location.as_deref()
    }

    /// Remembers the folder for new projects, or the default with `None`
    /// (F22).
    pub fn set_project_location(&mut self, location: Option<PathBuf>) -> project::Result<()> {
        if self.file.preferences.project_location == location {
            return Ok(());
        }
        self.file.preferences.project_location = location;
        self.save()
    }

    /// The folder the open project is backed up in, if any (P22, F43).
    pub fn backup_folder(&self) -> Option<&Path> {
        self.file.preferences.backup_folder.as_deref()
    }

    pub fn set_backup_folder(&mut self, folder: Option<PathBuf>) -> project::Result<()> {
        if self.file.preferences.backup_folder == folder {
            return Ok(());
        }
        self.file.preferences.backup_folder = folder;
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
        FrameRate::try_from(self.file.preferences.frame_rate).unwrap_or_default()
    }

    pub fn set_frame_rate(&mut self, rate: FrameRate) -> project::Result<()> {
        if self.file.preferences.frame_rate == rate.fps() {
            return Ok(());
        }
        self.file.preferences.frame_rate = rate.fps();
        self.save()
    }

    /// Whether the computer is kept awake while a project is open (F25).
    pub fn keep_awake(&self) -> bool {
        self.file.preferences.keep_awake
    }

    pub fn set_keep_awake(&mut self, keep_awake: bool) -> project::Result<()> {
        if self.file.preferences.keep_awake == keep_awake {
            return Ok(());
        }
        self.file.preferences.keep_awake = keep_awake;
        self.save()
    }

    /// Whether the Audio tab plays each frame the playhead is stepped or
    /// dragged to (AU13, F30).
    pub fn scrub_audio(&self) -> bool {
        self.file.preferences.scrub_audio
    }

    pub fn set_scrub_audio(&mut self, on: bool) -> project::Result<()> {
        if self.file.preferences.scrub_audio == on {
            return Ok(());
        }
        self.file.preferences.scrub_audio = on;
        self.save()
    }

    /// How loud the project's audio plays, in percent of its mix (F36).
    pub fn playback_volume(&self) -> u8 {
        self.file
            .preferences
            .playback_volume
            .min(MAX_PLAYBACK_VOLUME)
    }

    /// How loud the project's audio plays, 1 being as mixed (F36).
    pub fn playback_gain(&self) -> f32 {
        f32::from(self.playback_volume()) / 100.0
    }

    pub fn set_playback_volume(&mut self, volume: u8) -> project::Result<()> {
        let volume = volume.min(MAX_PLAYBACK_VOLUME);
        if self.file.preferences.playback_volume == volume {
            return Ok(());
        }
        self.file.preferences.playback_volume = volume;
        self.save()
    }

    /// The longest side, in pixels, of a frame decoded for playback (F38).
    pub fn play_side(&self) -> u32 {
        if PLAY_SIDES.contains(&self.file.preferences.play_side) {
            self.file.preferences.play_side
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
        if self.file.preferences.play_side == side {
            return Ok(());
        }
        self.file.preferences.play_side = side;
        self.save()
    }

    /// Whether the last project is opened again at launch (R9, F33).
    pub fn reopen_last_project(&self) -> bool {
        self.file.preferences.reopen_last_project
    }

    pub fn set_reopen_last_project(&mut self, on: bool) -> project::Result<()> {
        if self.file.preferences.reopen_last_project == on {
            return Ok(());
        }
        self.file.preferences.reopen_last_project = on;
        self.save()
    }

    /// Whether the window opens where it was last closed (U11, F34).
    pub fn remember_window(&self) -> bool {
        self.file.preferences.remember_window
    }

    pub fn set_remember_window(&mut self, on: bool) -> project::Result<()> {
        if self.file.preferences.remember_window == on {
            return Ok(());
        }
        self.file.preferences.remember_window = on;
        self.save()
    }

    /// The seconds a capture waits before it is taken (F26).
    pub fn capture_delay(&self) -> u8 {
        self.file.preferences.capture_delay.min(MAX_DELAY)
    }

    pub fn set_capture_delay(&mut self, seconds: u8) -> project::Result<()> {
        if self.file.preferences.capture_delay == seconds {
            return Ok(());
        }
        self.file.preferences.capture_delay = seconds;
        self.save()
    }

    /// The minutes of frames left below which the room on the project's
    /// disk is shown (P18, F42). 0 shows it only once the disk is almost
    /// full.
    pub fn low_disk_minutes(&self) -> u8 {
        self.file
            .preferences
            .low_disk_minutes
            .min(MAX_LOW_DISK_MINUTES)
    }

    pub fn set_low_disk_minutes(&mut self, minutes: u8) -> project::Result<()> {
        if self.file.preferences.low_disk_minutes == minutes {
            return Ok(());
        }
        self.file.preferences.low_disk_minutes = minutes;
        self.save()
    }

    /// The frames a webcam averages for each capture in a shot that has not
    /// saved its own (C11, F27).
    pub fn frame_averaging(&self) -> u16 {
        if FRAME_AVERAGING.contains(&self.file.preferences.frame_averaging) {
            self.file.preferences.frame_averaging
        } else {
            1
        }
    }

    pub fn anti_flicker(&self) -> brick_camera::AntiFlicker {
        self.file.preferences.anti_flicker
    }

    pub fn set_anti_flicker(&mut self, mode: brick_camera::AntiFlicker) -> project::Result<()> {
        if self.file.preferences.anti_flicker == mode {
            return Ok(());
        }
        self.file.preferences.anti_flicker = mode;
        self.save()
    }

    pub fn activity_led(&self) -> &'static str {
        brick_camera::ACTIVITY_LED_MODES
            .into_iter()
            .find(|mode| Some(*mode) == self.file.preferences.activity_led.as_deref())
            .unwrap_or(brick_camera::OFF)
    }

    pub fn set_activity_led(&mut self, mode: &str) -> project::Result<()> {
        if self.activity_led() == mode {
            return Ok(());
        }
        self.file.preferences.activity_led = Some(mode.to_owned());
        self.save()
    }

    pub fn set_frame_averaging(&mut self, frames: u16) -> project::Result<()> {
        if self.file.preferences.frame_averaging == frames {
            return Ok(());
        }
        self.file.preferences.frame_averaging = frames;
        self.save()
    }

    /// Whether a DSLR shows live view on its own screen too (C15, F28).
    pub fn camera_screen(&self) -> bool {
        self.file.preferences.camera_screen
    }

    pub fn set_camera_screen(&mut self, on: bool) -> project::Result<()> {
        if self.file.preferences.camera_screen == on {
            return Ok(());
        }
        self.file.preferences.camera_screen = on;
        self.save()
    }

    /// Whether live view is shown black while a capture runs (C18, F37).
    pub fn black_while_capturing(&self) -> bool {
        self.file.preferences.black_while_capturing
    }

    pub fn set_black_while_capturing(&mut self, on: bool) -> project::Result<()> {
        if self.file.preferences.black_while_capturing == on {
            return Ok(());
        }
        self.file.preferences.black_while_capturing = on;
        self.save()
    }

    /// Whether a DSLR's lens stabilizer is turned off (C16, F32).
    pub fn turn_off_stabilizer(&self) -> bool {
        self.file.preferences.turn_off_stabilizer
    }

    pub fn set_turn_off_stabilizer(&mut self, on: bool) -> project::Result<()> {
        if self.file.preferences.turn_off_stabilizer == on {
            return Ok(());
        }
        self.file.preferences.turn_off_stabilizer = on;
        self.save()
    }

    /// Whether a picture taken with the lens stabilizer on is warned about
    /// (C16, F32).
    pub fn stabilizer_warning(&self) -> bool {
        self.file.preferences.stabilizer_warning
    }

    pub fn set_stabilizer_warning(&mut self, on: bool) -> project::Result<()> {
        if self.file.preferences.stabilizer_warning == on {
            return Ok(());
        }
        self.file.preferences.stabilizer_warning = on;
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
        self.file.preferences.estimate.clamped()
    }

    pub fn set_estimate(&mut self, estimate: Estimate) -> project::Result<()> {
        let estimate = estimate.clamped();
        if self.file.preferences.estimate == estimate {
            return Ok(());
        }
        self.file.preferences.estimate = estimate;
        self.save()
    }

    /// The default titles of the X-sheet's columns, each empty where the
    /// program's own is used (AT27, F29).
    pub fn xsheet_titles(&self) -> Titles {
        self.file.preferences.xsheet_titles.clone().trimmed()
    }

    pub fn set_xsheet_titles(&mut self, titles: Titles) -> project::Result<()> {
        let titles = titles.trimmed();
        if self.file.preferences.xsheet_titles == titles {
            return Ok(());
        }
        self.file.preferences.xsheet_titles = titles;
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
    use std::ops::RangeInclusive;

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

    /// Every setting is saved in its own place and read back: each is given
    /// a value unlike its default, so one saved over another shows.
    #[test]
    fn every_setting_is_remembered() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("brick/settings.toml");
        let (mut s, _) = Settings::load_from(Some(path.clone()));
        let animation = Remembered {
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
        let audio = audio_tab::Remembered {
            details_width: 520,
            lane_height: 120,
            side: SidePanel::XSheet,
        };
        let moco = moco::Remembered {
            details_width: 480,
            side: SidePanel::Notes,
        };
        let lights = lighting::Remembered {
            details_width: 500,
            lane_height: 110,
            follow: false,
            presets_shown: false,
            side: SidePanel::XSheet,
        };
        let cinematography = cinematography::Remembered {
            monitor: toml::from_str("peaking = true\nsensitivity = 84\nhidden = true").unwrap(),
            scope: Scope::Parade,
            scopes_collapsed: true,
            scopes_height: 260,
            controls_width: 420,
            notes_shown: true,
        };
        let mut lighting = LightingSettings::default();
        lighting.home_assistant.url = "http://homeassistant.local:8123".into();
        let mut sounds = SoundSettings::default();
        sounds.capture_start.enabled = false;
        let mut titles = Titles::default();
        titles.set(Column::Audio, "Sound");
        let estimate = Estimate {
            seconds_per_page: 75,
            lines_per_page: 50,
        };
        let rate = FrameRate::try_from(12).unwrap();
        s.set_theme(ThemeChoice::Light).unwrap();
        s.set_ui_scale(UiScale::from(150)).unwrap();
        s.set_tab(Tab::Export).unwrap();
        s.set_animation(animation).unwrap();
        s.set_audio(audio).unwrap();
        s.set_moco(moco).unwrap();
        s.set_lighting_tab(lights).unwrap();
        s.set_cinematography(cinematography).unwrap();
        s.set_notes_split([0.5, 0.75]).unwrap();
        s.set_lighting(lighting.clone()).unwrap();
        s.set_sounds(sounds.clone()).unwrap();
        s.set_xsheet_titles(titles.clone()).unwrap();
        s.set_estimate(estimate).unwrap();
        s.set_frame_rate(rate).unwrap();
        s.set_play_side(1920).unwrap();
        s.set_playback_volume(40).unwrap();
        s.set_low_disk_minutes(9).unwrap();
        s.set_capture_delay(7).unwrap();
        s.set_frame_averaging(8).unwrap();
        s.set_anti_flicker(brick_camera::AntiFlicker::Hz50).unwrap();
        s.set_activity_led("Auto").unwrap();

        let (r, error) = Settings::load_from(Some(path.clone()));
        assert!(error.is_none());
        assert_eq!(r.theme(), ThemeChoice::Light);
        assert_eq!(r.ui_scale(), UiScale::from(150));
        assert_eq!(r.tab(), Tab::Export);
        assert_eq!(r.animation(), animation);
        assert_eq!(r.audio(), audio);
        assert_eq!(r.moco(), moco);
        assert_eq!(r.lighting_tab(), lights);
        assert_eq!(r.cinematography(), cinematography);
        assert_eq!(r.notes_split(), [0.5, 0.75]);
        assert_eq!(r.lighting(), &lighting);
        assert_eq!(r.sounds(), &sounds);
        assert_eq!(r.xsheet_titles(), titles);
        assert_eq!(r.estimate(), estimate);
        assert_eq!(r.frame_rate(), rate);
        assert_eq!(r.play_side(), 1920);
        assert_eq!(r.playback_volume(), 40);
        assert!((r.playback_gain() - 0.4).abs() < 1e-6);
        assert_eq!(r.low_disk_minutes(), 9);
        assert_eq!(r.capture_delay(), 7);
        assert_eq!(r.camera_defaults().get(Setting::FrameAveraging), Some("8"));
        assert_eq!(r.anti_flicker(), brick_camera::AntiFlicker::Hz50);
        assert_eq!(r.activity_led(), "Auto");
    }

    /// The switches one at a time, as two saved in each other's place would
    /// not show if both were flipped.
    #[test]
    fn each_switch_is_remembered_by_itself() {
        type Switch = (
            fn(&Settings) -> bool,
            fn(&mut Settings, bool) -> project::Result<()>,
            bool,
        );
        let switches: [Switch; 8] = [
            (Settings::keep_awake, Settings::set_keep_awake, true),
            (Settings::scrub_audio, Settings::set_scrub_audio, true),
            (
                Settings::reopen_last_project,
                Settings::set_reopen_last_project,
                true,
            ),
            (
                Settings::remember_window,
                Settings::set_remember_window,
                true,
            ),
            (Settings::camera_screen, Settings::set_camera_screen, false),
            (
                Settings::black_while_capturing,
                Settings::set_black_while_capturing,
                true,
            ),
            (
                Settings::turn_off_stabilizer,
                Settings::set_turn_off_stabilizer,
                true,
            ),
            (
                Settings::stabilizer_warning,
                Settings::set_stabilizer_warning,
                true,
            ),
        ];
        for changed in 0..switches.len() {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("settings.toml");
            let (mut settings, _) = Settings::load_from(Some(path.clone()));
            (switches[changed].1)(&mut settings, !switches[changed].2).unwrap();
            let (reloaded, _) = Settings::load_from(Some(path));
            for (i, (get, _, default)) in switches.iter().enumerate() {
                assert_eq!(get(&reloaded), default ^ (i == changed), "{changed}, {i}");
            }
        }
    }

    /// Values edited by hand are kept within those offered, and the rest of
    /// the file is still read.
    #[test]
    fn values_out_of_range_are_brought_in() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        let load = |text: &str| {
            std::fs::write(&path, format!("theme = \"light\"\n{text}\n")).unwrap();
            let (settings, error) = Settings::load_from(Some(path.clone()));
            assert!(error.is_none(), "{text}");
            assert_eq!(settings.theme(), ThemeChoice::Light, "{text}");
            settings
        };
        type Size = (&'static str, fn(&Settings) -> u16, RangeInclusive<u16>);
        let sizes: [Size; 10] = [
            ("frame_width", |s| s.animation().frame_width, FRAME_WIDTHS),
            (
                "xsheet_width",
                |s| s.animation().xsheet_width,
                XSHEET_WIDTHS,
            ),
            (
                "waveform_height",
                |s| s.animation().waveform_height,
                WAVE_HEIGHTS,
            ),
            (
                "audio_details_width",
                |s| s.audio().details_width,
                DETAILS_WIDTHS,
            ),
            ("audio_lane_height", |s| s.audio().lane_height, LANE_HEIGHTS),
            (
                "lighting_details_width",
                |s| s.lighting_tab().details_width,
                lighting::DETAILS_WIDTHS,
            ),
            (
                "lighting_lane_height",
                |s| s.lighting_tab().lane_height,
                lighting::LANE_HEIGHTS,
            ),
            (
                "moco_details_width",
                |s| s.moco().details_width,
                moco::DETAILS_WIDTHS,
            ),
            (
                "controls_width",
                |s| s.cinematography().controls_width,
                CONTROLS_WIDTHS,
            ),
            (
                "scopes_height",
                |s| s.cinematography().scopes_height,
                SCOPE_HEIGHTS,
            ),
        ];
        for (name, get, range) in sizes {
            assert_eq!(get(&load(&format!("{name} = 1"))), *range.start(), "{name}");
            assert_eq!(
                get(&load(&format!("{name} = 9000"))),
                *range.end(),
                "{name}"
            );
        }
        assert_eq!(load("tab = \"storyboard\"").tab(), Tab::Direct);
        assert_eq!(
            load("notes_split = [0.9, 0.1]").notes_split(),
            DEFAULT_SPLIT
        );
        assert_eq!(load("frame_rate = 25").frame_rate(), FrameRate::default());
        assert_eq!(load("play_side = 1000").play_side(), 1280);
        assert_eq!(load("playback_volume = 250").playback_volume(), 100);
        assert_eq!(
            load("low_disk_minutes = 200").low_disk_minutes(),
            MAX_LOW_DISK_MINUTES
        );
        assert_eq!(load("capture_delay = 200").capture_delay(), MAX_DELAY);
        assert_eq!(load("frame_averaging = 3").frame_averaging(), 1);
        let titles = load("[xsheet_titles]\naction = \" Move \"").xsheet_titles();
        assert_eq!(titles.get(Column::Action), "Move");
        let estimate = load("[estimate]\nseconds_per_page = 0").estimate();
        assert_eq!(
            (estimate.seconds_per_page, estimate.lines_per_page),
            (5, 55)
        );
        let monitor = "[monitor]\npeaking = true\nzebra = true\nsensitivity = 500\npercent = 500";
        let aids = load(monitor).cinematography().monitor.aids().unwrap();
        assert_eq!((aids.peaking.unwrap().0, aids.zebra), (2, Some(255)));
    }

    /// Settings left alone keep these defaults, and take no place in the
    /// file where they are empty.
    #[test]
    fn settings_left_alone_keep_their_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        let (mut settings, _) = Settings::load_from(Some(path.clone()));
        settings.set_theme(ThemeChoice::Light).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            !text.contains("lighting.") && !text.contains("xsheet_titles"),
            "{text}"
        );
        std::fs::write(&path, "theme = \"light\"\n").unwrap();
        let (s, _) = Settings::load_from(Some(path));
        assert_eq!(s.animation(), Remembered::default());
        assert_eq!(s.audio(), audio_tab::Remembered::default());
        assert_eq!(s.moco(), moco::Remembered::default());
        assert_eq!(s.lighting_tab(), lighting::Remembered::default());
        assert_eq!(s.cinematography().scope, Scope::Histogram);
        assert_eq!(s.tab(), Tab::Direct);
        assert_eq!((s.play_side(), s.playback_volume()), (1280, 100));
        assert_eq!((s.low_disk_minutes(), s.capture_delay()), (5, 0));
        assert_eq!((s.frame_averaging(), s.activity_led()), (1, "Off"));
        assert_eq!(s.anti_flicker(), brick_camera::AntiFlicker::Camera);
        assert_eq!(s.sounds(), &SoundSettings::default());
    }
}
