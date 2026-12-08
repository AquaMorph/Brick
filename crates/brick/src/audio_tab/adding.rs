//! Adding audio files and the reference video to the Audio tab's shot,
//! chosen in the system's dialog or dropped on the tab (AU2, AU4).

use super::*;

/// Audio file extensions offered when adding audio (AU2).
pub(super) const AUDIO_EXTENSIONS: [&str; 12] = [
    "wav", "wave", "mp3", "flac", "ogg", "oga", "m4a", "aac", "aif", "aiff", "aifc", "caf",
];

/// Video file extensions offered for a reference video (AU4).
pub(super) const VIDEO_EXTENSIONS: [&str; 3] = ["mp4", "mov", "m4v"];

/// What is being chosen in the system's dialog, and the shot it is for.
pub(super) enum Picking {
    /// Sounds, placed from `frame` (AU2).
    Sounds {
        shot: ShotKey,
        frame: i32,
        dialog: file_dialog::Pending<Vec<PathBuf>>,
    },
    /// The reference video (AU9).
    Reference {
        shot: ShotKey,
        dialog: file_dialog::Pending<PathBuf>,
    },
}

impl AudioTab {
    /// Adds what was chosen in the system's dialog once it is closed, to the
    /// shot it was opened for.
    pub(super) fn poll_picking(
        &mut self,
        project: &Project,
        media: &mut ShotMedia,
        current: ShotKey,
    ) {
        match &mut self.picking {
            None => {}
            Some(Picking::Sounds {
                shot,
                frame,
                dialog,
            }) => {
                let Some(answer) = dialog.poll() else {
                    return;
                };
                if let Some(paths) = answer {
                    media.import_audio(project, *shot, paths, *frame);
                }
                self.picking = None;
            }
            Some(Picking::Reference { shot, dialog }) => {
                let Some(answer) = dialog.poll() else {
                    return;
                };
                if let Some(path) = answer {
                    media.import_video(project, *shot, path);
                    if *shot == current {
                        self.selected = Some(Item::Reference);
                    }
                }
                self.picking = None;
            }
        }
    }

    /// Adds the files dropped on the tab: audio files starting on the frame
    /// of the playhead, as Add Audio does, and a video as the reference
    /// video (AU2, AU4).
    pub(super) fn take_drops(
        &mut self,
        dropped: Vec<PathBuf>,
        project: &Project,
        media: &mut ShotMedia,
        key: ShotKey,
        errors: &mut Vec<String>,
    ) {
        if dropped.is_empty() {
            return;
        }
        let drops = Drops::sort(dropped);
        for path in &drops.other {
            errors.push(t!("error-drop-not-audio", file = file_name(path)));
        }
        match drops.videos.as_slice() {
            [] => {}
            [video] => {
                media.import_video(project, key, video.clone());
                self.selected = Some(Item::Reference);
            }
            _ => errors.push(t!("error-drop-videos")),
        }
        if !drops.audio.is_empty() {
            let frame = i32::try_from(self.timeline.playhead + 1).unwrap_or(1);
            media.import_audio(project, key, drops.audio, frame);
        }
    }
}
/// Files dropped on the tab, by what they are added as (AU2, AU4).
#[derive(Debug, Default, PartialEq)]
pub(super) struct Drops {
    pub(super) audio: Vec<PathBuf>,
    pub(super) videos: Vec<PathBuf>,
    /// Neither, such as a folder or an image.
    pub(super) other: Vec<PathBuf>,
}

impl Drops {
    /// Sorts files by their extension, as the file pickers offer them.
    pub(super) fn sort(paths: Vec<PathBuf>) -> Self {
        let mut drops = Self::default();
        for path in paths {
            let extension = path
                .extension()
                .map(|e| e.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            let list = if path.is_dir() {
                &mut drops.other
            } else if AUDIO_EXTENSIONS.contains(&extension.as_str()) {
                &mut drops.audio
            } else if VIDEO_EXTENSIONS.contains(&extension.as_str()) {
                &mut drops.videos
            } else {
                &mut drops.other
            };
            list.push(path);
        }
        drops
    }
}

/// The files dropped on the window this frame.
pub(super) fn dropped_files(ctx: &egui::Context) -> Vec<PathBuf> {
    ctx.input(|i| {
        i.raw
            .dropped_files
            .iter()
            .map(|file| file.path().to_owned())
            .collect()
    })
}

pub(super) fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// While files are dragged over the window, says over the tab what
/// dropping them does (AU2).
pub(super) fn drop_overlay(ctx: &egui::Context, tab: Rect, playhead: usize) {
    if ctx.input(|i| i.raw.hovered_files.is_empty()) {
        return;
    }
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::unique("audio_drop"),
    ));
    let area = tab.shrink(8.0);
    painter.rect_filled(area, 6.0, theme::background().gamma_multiply(0.85));
    painter.rect_stroke(
        area,
        6.0,
        Stroke::new(2.0, theme::brick_hover()),
        egui::StrokeKind::Inside,
    );
    painter.text(
        area.center(),
        Align2::CENTER_CENTER,
        t!("audio-drop", frame = playhead + 1),
        FontId::proportional(16.0),
        theme::text(),
    );
}
