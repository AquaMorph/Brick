//! The room left on the disk the open project is on, and about how many
//! more frames fit in it, looked at in the background so a slow disk never
//! holds up the window. It is shown only once it runs low (P18).

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use brick_project::Project;
use eframe::egui;

use crate::export::format_bytes;

/// How often the disk is looked at again, as other programs use it too.
const CHECK_EVERY: Duration = Duration::from_secs(5);
/// Less room than this is low before the active take has a capture to
/// judge frames by, unless the warning is turned off (F42).
const LOW_BYTES: u64 = 2_000_000_000;
/// Fewer frames than this left, or less room than [`CRITICAL_BYTES`], is
/// about to run out.
const CRITICAL_FRAMES: u64 = 50;
const CRITICAL_BYTES: u64 = 500_000_000;

/// The room on the disk at one look.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reading {
    /// Bytes free for the user.
    pub free: u64,
    /// The bytes the last capture into the active take took, once it has
    /// one.
    pub per_frame: Option<u64>,
    /// Fewer frames left than this is low: as many as play in the minutes
    /// Settings gives at the project's frame rate (F42).
    pub low_frames: u64,
}

/// How close the disk is to running out of room for captures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Plenty,
    Low,
    Critical,
}

impl Reading {
    /// About how many more frames like the last capture fit.
    pub fn frames_left(self) -> Option<u64> {
        self.per_frame
            .filter(|&bytes| bytes > 0)
            .map(|bytes| self.free / bytes)
    }

    pub fn level(self) -> Level {
        let frames = self.frames_left();
        if self.free < CRITICAL_BYTES || frames.is_some_and(|f| f < CRITICAL_FRAMES) {
            Level::Critical
        } else if self.low_frames > 0
            && frames.map_or(self.free < LOW_BYTES, |f| f < self.low_frames)
        {
            Level::Low
        } else {
            Level::Plenty
        }
    }

    /// What the status bar shows: the frames left, or the bytes free
    /// before the take has a capture to judge by.
    pub fn text(self) -> String {
        match self.frames_left() {
            Some(frames) => t!("status-disk-frames", frames = frames),
            None => t!("status-disk-free", size = format_bytes(self.free)),
        }
    }

    /// The status bar's tooltip, saying how the frames left are worked out.
    pub fn hint(self) -> String {
        let free = format_bytes(self.free);
        match (self.per_frame, self.frames_left()) {
            (Some(per_frame), Some(frames)) => t!(
                "status-disk-hint",
                free = free,
                frame = format_bytes(per_frame),
                frames = frames
            ),
            _ => t!("status-disk-hint-no-capture", free = free),
        }
    }
}

/// What the disk is asked about: the project's folder and the files of the
/// last capture into its active take.
type Question = (PathBuf, Vec<PathBuf>);

/// The room on the open project's disk, kept up to date in the background.
#[derive(Default)]
pub struct DiskSpace {
    reading: Option<Reading>,
    asked: Option<Question>,
    checked: Option<Instant>,
    working: Option<Receiver<Option<Reading>>>,
    /// Whether the disk running out was said, so it is said once until
    /// room is made.
    warned: bool,
    /// The warning shown in the window, taken away once room is made.
    shown: Option<String>,
    /// The warning shown of another project's disk, to be taken away.
    outdated: Option<String>,
}

impl DiskSpace {
    /// The room on the disk `project` is on, once it has been looked at.
    /// Looked at again every few seconds, and as soon as the active take
    /// gains a capture.
    /// Fewer frames than play in `low_minutes` is low (F42).
    pub fn poll(
        &mut self,
        ctx: &egui::Context,
        project: &Project,
        low_minutes: u8,
    ) -> Option<Reading> {
        if let Some(receiver) = &self.working {
            match receiver.try_recv() {
                Ok(reading) => {
                    self.reading = reading;
                    self.working = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => self.working = None,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }

        let files = project
            .active()
            .map(|take| project.last_capture_files(take))
            .unwrap_or_default();
        let question = (project.root().to_owned(), files);
        let low_frames = u64::from(low_minutes) * 60 * u64::from(project.frame_rate().fps());
        // The setting and frame rate can change without the disk being
        // looked at.
        if let Some(reading) = &mut self.reading {
            reading.low_frames = low_frames;
        }
        let changed = self.asked.as_ref() != Some(&question);
        if self
            .asked
            .as_ref()
            .is_some_and(|(root, _)| *root != question.0)
        {
            // Another project's disk says nothing of this one's.
            self.reading = None;
            self.warned = false;
            self.outdated = self.shown.take();
        }
        let due = self
            .checked
            .is_none_or(|checked| checked.elapsed() >= CHECK_EVERY);
        if self.working.is_none() && (changed || due) {
            self.asked = Some(question.clone());
            self.checked = Some(Instant::now());
            let (sender, receiver) = mpsc::channel();
            self.working = Some(receiver);
            let ctx = ctx.clone();
            thread::spawn(move || {
                let _ = sender.send(look(&question, low_frames));
                ctx.request_repaint();
            });
        }
        ctx.request_repaint_after(CHECK_EVERY);
        self.reading
    }

    /// Shows among `errors` that the disk is about to run out of room, the
    /// first time it is, and not again until room is made, when the warning
    /// is taken away (U5).
    pub fn update_warning(&mut self, errors: &mut Vec<String>) {
        if let Some(outdated) = self.outdated.take() {
            errors.retain(|error| *error != outdated);
        }
        let Some(reading) = self.reading else {
            return;
        };
        match reading.level() {
            Level::Critical if !self.warned => {
                self.warned = true;
                let warning = match reading.frames_left() {
                    Some(frames) => t!(
                        "error-disk-almost-full",
                        frames = frames,
                        free = format_bytes(reading.free)
                    ),
                    None => t!(
                        "error-disk-almost-full-no-capture",
                        free = format_bytes(reading.free)
                    ),
                };
                errors.push(warning.clone());
                self.shown = Some(warning);
            }
            Level::Plenty => {
                self.warned = false;
                if let Some(shown) = self.shown.take() {
                    errors.retain(|error| *error != shown);
                }
            }
            Level::Critical | Level::Low => {}
        }
    }
}

/// Looks at the room on the disk `root` is on and the size of the last
/// capture's `files`, or `None` when the disk cannot say.
fn look((root, files): &Question, low_frames: u64) -> Option<Reading> {
    let free = fs4::available_space(root).ok()?;
    // A file still being written, or one gone, leaves the size unknown.
    let sizes: Option<Vec<u64>> = files
        .iter()
        .map(|file| std::fs::metadata(file).ok().map(|m| m.len()))
        .collect();
    let per_frame = sizes
        .filter(|sizes| !sizes.is_empty())
        .map(|sizes| sizes.iter().sum());
    Some(Reading {
        free,
        per_frame,
        low_frames,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const GB: u64 = 1_000_000_000;
    const MB: u64 = 1_000_000;

    fn reading(free: u64, per_frame: Option<u64>) -> Reading {
        // Five minutes at 12 fps.
        Reading {
            free,
            per_frame,
            low_frames: 3600,
        }
    }

    #[test]
    fn frames_left_are_the_room_over_the_last_capture() {
        assert_eq!(reading(100 * MB, Some(30 * MB)).frames_left(), Some(3));
        assert_eq!(reading(100 * MB, None).frames_left(), None);
        // A capture with no bytes judges nothing.
        assert_eq!(reading(100 * MB, Some(0)).frames_left(), None);
    }

    #[test]
    fn the_level_follows_frames_left_and_bytes_free() {
        // 5,000 frames play for about seven minutes at 12 fps.
        assert_eq!(reading(150 * GB, Some(30 * MB)).level(), Level::Plenty);
        // RAW frames run out long before the disk is nearly full.
        assert_eq!(reading(100 * GB, Some(30 * MB)).level(), Level::Low);
        assert_eq!(reading(10 * GB, Some(30 * MB)).level(), Level::Low);
        // Five minutes is more frames at a higher frame rate.
        let fast = Reading {
            low_frames: 7200,
            ..reading(150 * GB, Some(30 * MB))
        };
        assert_eq!(fast.level(), Level::Low);
        // Turned off, it is never low, only about to run out.
        let off = |free, per_frame| Reading {
            low_frames: 0,
            ..reading(free, per_frame)
        };
        assert_eq!(off(10 * GB, Some(30 * MB)).level(), Level::Plenty);
        assert_eq!(off(GB, None).level(), Level::Plenty);
        assert_eq!(off(GB, Some(30 * MB)).level(), Level::Critical);
        assert_eq!(reading(GB, Some(30 * MB)).level(), Level::Critical);
        // Small frames last long on a small disk, until the disk itself is
        // too full.
        assert_eq!(reading(GB, Some(100_000)).level(), Level::Plenty);
        assert_eq!(reading(400 * MB, Some(100_000)).level(), Level::Critical);
        // Before a capture, only the bytes free count.
        assert_eq!(reading(10 * GB, None).level(), Level::Plenty);
        assert_eq!(reading(GB, None).level(), Level::Low);
    }

    #[test]
    fn running_out_is_said_once_and_taken_away_once_room_is_made() {
        let mut space = DiskSpace::default();
        let mut errors = vec!["another".to_owned()];
        let at = |space: &mut DiskSpace, free: u64, errors: &mut Vec<String>| {
            space.reading = Some(reading(free, Some(30 * MB)));
            space.update_warning(errors);
        };
        at(&mut space, GB, &mut errors);
        assert_eq!(errors.len(), 2);
        assert!(errors[1].contains("33"), "{}", errors[1]);
        // Said once, however long it stays about to run out, or low.
        at(&mut space, GB, &mut errors);
        at(&mut space, 10 * GB, &mut errors);
        at(&mut space, GB, &mut errors);
        assert_eq!(errors.len(), 2);
        // Room made takes it away, leaving other errors.
        at(&mut space, 1000 * GB, &mut errors);
        assert_eq!(errors, ["another"]);
        // Running out again says it again.
        at(&mut space, GB, &mut errors);
        assert_eq!(errors.len(), 2);
    }

    #[test]
    fn looks_at_the_disk_and_the_last_capture() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("000001.cr3");
        std::fs::write(&file, [0; 1000]).unwrap();
        let read = look(&(dir.path().to_owned(), vec![file.clone(), file]), 0).unwrap();
        assert!(read.free > 0);
        assert_eq!(read.per_frame, Some(2000));
        let none = look(&(dir.path().to_owned(), Vec::new()), 0).unwrap();
        assert_eq!(none.per_frame, None);
        let gone = look(&(dir.path().to_owned(), vec![dir.path().join("gone")]), 0).unwrap();
        assert_eq!(gone.per_frame, None);
    }

    #[test]
    fn each_project_opened_is_warned_about() {
        let ctx = egui::Context::default();
        let dir = tempfile::tempdir().unwrap();
        let make = |name: &str| {
            let rate = brick_project::FrameRate::default();
            Project::create(&dir.path().join(name), name, rate).unwrap()
        };
        let (first, second) = (make("First"), make("Second"));
        let mut space = DiskSpace::default();
        let mut errors = Vec::new();
        for project in [first, second] {
            space.poll(&ctx, &project, 5);
            space.update_warning(&mut errors);
            assert!(errors.is_empty(), "the other project's is gone");
            // The real disk's answer is not waited for.
            space.working = None;
            space.reading = Some(reading(400 * MB, Some(30 * MB)));
            space.update_warning(&mut errors);
            assert_eq!(errors.len(), 1);
        }
    }
}
