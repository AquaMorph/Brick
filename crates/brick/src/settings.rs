//! Application settings that are not project data, stored in the operating
//! system's config directory (P11).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::animation::{FRAME_WIDTHS, Overlay, Remembered};
use crate::project::{self, disk};
use crate::theme::ThemeChoice;
use crate::ui_scale::UiScale;

/// How many projects Open Recent and the project picker remember (F5, P2).
const MAX_RECENT: usize = 10;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentProject {
    pub path: PathBuf,
    pub name: String,
}

impl RecentProject {
    /// Whether the project is still on disk.
    pub fn exists(&self) -> bool {
        project::Project::exists(&self.path)
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct SettingsFile {
    /// Most recently opened first.
    #[serde(default)]
    recent: Vec<RecentProject>,
    /// The id of the last used camera, reconnected to automatically (C5).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_camera: Option<String>,
    /// The theme picked from View > Theme (U9).
    #[serde(default)]
    theme: ThemeChoice,
    /// The scale picked from View > UI Scale (U10).
    #[serde(default)]
    ui_scale: UiScale,
    /// Whether the Animation tab's timeline is collapsed (AT17).
    #[serde(default)]
    timeline_collapsed: bool,
    /// The live view overlay last picked on the Animation tab (AT18).
    #[serde(default)]
    overlay: Overlay,
    /// The width of the Animation tab's timeline frames (AT21).
    #[serde(default = "default_frame_width")]
    frame_width: u16,
}

impl Default for SettingsFile {
    fn default() -> Self {
        Self {
            recent: Vec::new(),
            last_camera: None,
            theme: ThemeChoice::default(),
            ui_scale: UiScale::default(),
            timeline_collapsed: false,
            overlay: Overlay::default(),
            frame_width: default_frame_width(),
        }
    }
}

fn default_frame_width() -> u16 {
    Remembered::default().frame_width
}

pub struct Settings {
    /// Where the settings are saved, or `None` when the platform has no
    /// config directory.
    path: Option<PathBuf>,
    file: SettingsFile,
}

impl Settings {
    /// Loads the settings from the config directory. A missing file gives the
    /// defaults. A file that cannot be read gives the defaults and the error.
    pub fn load() -> (Self, Option<project::Error>) {
        let path = directories::ProjectDirs::from("", "", "Brick")
            .map(|dirs| dirs.config_dir().join("settings.toml"));
        Self::load_from(path)
    }

    fn load_from(path: Option<PathBuf>) -> (Self, Option<project::Error>) {
        let (file, error) = match &path {
            Some(p) if p.exists() => match disk::read_config(p) {
                Ok(file) => (file, None),
                Err(e) => (SettingsFile::default(), Some(e)),
            },
            _ => (SettingsFile::default(), None),
        };
        (Self { path, file }, error)
    }

    /// Recently opened projects, most recent first.
    pub fn recent(&self) -> &[RecentProject] {
        &self.file.recent
    }

    /// Moves `path` to the front of the recent projects.
    pub fn add_recent(&mut self, path: &Path, name: &str) -> project::Result<()> {
        self.file.recent.retain(|r| r.path != path);
        self.file.recent.insert(
            0,
            RecentProject {
                path: path.to_owned(),
                name: name.to_owned(),
            },
        );
        self.file.recent.truncate(MAX_RECENT);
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

    /// What the Animation tab keeps here: whether its timeline is
    /// collapsed (AT17), the overlay last picked (AT18), and the width of
    /// its frames (AT21), kept within the widths offered.
    pub fn animation(&self) -> Remembered {
        Remembered {
            timeline_collapsed: self.file.timeline_collapsed,
            overlay: self.file.overlay,
            frame_width: self
                .file
                .frame_width
                .clamp(*FRAME_WIDTHS.start(), *FRAME_WIDTHS.end()),
        }
    }

    pub fn set_animation(&mut self, remembered: Remembered) -> project::Result<()> {
        if self.animation() == remembered {
            return Ok(());
        }
        self.file.timeline_collapsed = remembered.timeline_collapsed;
        self.file.overlay = remembered.overlay;
        self.file.frame_width = remembered.frame_width;
        self.save()
    }

    /// Forgets every recent project. Project data is not touched (F5).
    pub fn clear_recent(&mut self) -> project::Result<()> {
        self.file.recent.clear();
        self.save()
    }

    fn save(&self) -> project::Result<()> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        if let Some(parent) = path.parent() {
            disk::create_dir(parent)?;
        }
        disk::write_config(path, &self.file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
