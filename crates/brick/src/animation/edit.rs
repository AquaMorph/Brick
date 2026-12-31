//! Showing what the edits to the take's frames change (`brick-edit`): the
//! viewer moves to it, and playback and captures under way stop (AT10, AT11,
//! AT22, AT47).

use std::ops::Range;
use std::time::Instant;

use brick_edit::{Change, Editor, Replaces, Show};
use brick_project::{Project, TakeId};

use super::{AnimationTab, View, frame_count};
use crate::nudge;

impl AnimationTab {
    /// Records a frame captured into `take` at position `at`, and shows it
    /// landing in its card (AT11, AT13, AT49).
    pub fn captured(
        &mut self,
        project: &Project,
        take: TakeId,
        at: usize,
        number: u32,
        previous: u64,
        version: u64,
    ) {
        if self
            .editor
            .captured(project, take, at, number, previous, version)
        {
            self.show_captured(number);
        }
    }

    /// Puts frame `number`, captured into `take` at `at`, in the place of
    /// the frame `replaces` (AT47), and shows it landing in its card (AT49).
    #[allow(clippy::too_many_arguments)]
    pub fn replaced(
        &mut self,
        project: &mut Project,
        take: TakeId,
        at: usize,
        number: u32,
        replaces: Replaces,
        previous: u64,
        version: u64,
        errors: &mut Vec<String>,
    ) {
        if self.editor.replaced(
            project, take, at, number, replaces, previous, version, errors,
        ) {
            self.show_captured(number);
        }
    }

    fn show_captured(&mut self, number: u32) {
        self.view = View::Live;
        self.follow = true;
        self.landing.land(number);
    }

    /// Starts replacing the frame at `index`, in live view (AT47).
    pub(super) fn start_replace(&mut self, project: &Project, take: TakeId, index: usize) {
        if self.editor.start_replace(project, take, index) {
            self.halt();
            self.stop_capturing();
            self.view = View::Live;
            self.follow = true;
        }
    }

    /// Removes the frame at `index` (P8).
    pub(super) fn remove(
        &mut self,
        project: &mut Project,
        take: TakeId,
        index: usize,
        errors: &mut Vec<String>,
    ) {
        let mut removed = false;
        self.edit(|editor| {
            let change = editor.remove(project, take, index, errors);
            removed = matches!(change, Change::Frames(_));
            change
        });
        self.frame_removed |= removed;
    }

    /// Whether the user removed a frame since last asked, for the app to
    /// play its sound effect (C17).
    pub fn take_frame_removed(&mut self) -> bool {
        std::mem::take(&mut self.frame_removed)
    }

    /// Holds the frame at `index` one frame longer (AT10).
    pub(super) fn hold(
        &mut self,
        project: &mut Project,
        take: TakeId,
        index: usize,
        errors: &mut Vec<String>,
    ) {
        self.edit(|editor| editor.hold(project, take, index, errors));
    }

    /// Makes the run of a frame and its holds at `run` `len` frames long
    /// (AT22).
    pub(super) fn resize_run(
        &mut self,
        project: &mut Project,
        take: TakeId,
        run: Range<usize>,
        len: usize,
        errors: &mut Vec<String>,
    ) {
        self.edit(|editor| editor.resize_run(project, take, run, len, errors));
    }

    /// Holds the frame in the viewer `by` frames longer, or shorter. In live
    /// view, which stays, it is the frame before the capture point (AT22).
    pub(super) fn stretch(
        &mut self,
        project: &mut Project,
        take: TakeId,
        by: isize,
        errors: &mut Vec<String>,
    ) {
        let view = self.view;
        let index = match view {
            View::Frame(index) => index,
            View::Live => match self.capture_point(frame_count(project, take)) {
                0 => return,
                point => point - 1,
            },
        };
        let goes_on = self.stretched.is_some_and(|at| at.elapsed() < nudge::PAUSE);
        self.edit(|editor| editor.stretch(project, take, index, by, goes_on, errors));
        if view == View::Live {
            self.view = View::Live;
        }
        self.stretched = Some(Instant::now());
    }

    /// Moves the frame at `from`, with its holds, into the gap before
    /// position `gap` (AT22).
    pub(super) fn move_frame(
        &mut self,
        project: &mut Project,
        take: TakeId,
        from: usize,
        gap: usize,
        errors: &mut Vec<String>,
    ) {
        self.edit(|editor| editor.move_frame(project, take, from, gap, errors));
    }

    pub(super) fn undo(&mut self, project: &mut Project, take: TakeId, errors: &mut Vec<String>) {
        if self.editor.undo_steps() > 0 {
            self.edit(|editor| editor.undo(project, take, errors));
        }
    }

    pub(super) fn redo(&mut self, project: &mut Project, take: TakeId, errors: &mut Vec<String>) {
        if self.editor.redo_steps() > 0 {
            self.edit(|editor| editor.redo(project, take, errors));
        }
    }

    /// Makes an edit, which stops the captures under way (AT45), and shows
    /// what it changed.
    fn edit(&mut self, edit: impl FnOnce(&mut Editor) -> Change) {
        self.stop_capturing();
        match edit(&mut self.editor) {
            Change::None => {}
            Change::Unsaved => self.halt(),
            Change::Frames(show) => {
                self.halt();
                self.view = match show {
                    Show::Same => return,
                    Show::Frame(index) => View::Frame(index),
                    Show::Live => View::Live,
                };
                self.follow = true;
            }
            Change::Drawings(drawings) => self.drawing.changed_to(&drawings),
            Change::XSheet { from, to } => self.xsheet_changed(&from, &to),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::animation::series::Series;
    use crate::camera::{Capture, Original};
    use brick_project::FrameRate;

    #[test]
    fn an_edit_stops_the_captures_under_way_and_shows_where_it_was() {
        let dir = tempfile::tempdir().unwrap();
        let mut project =
            Project::create(&dir.path().join("Film"), "Film", FrameRate::default()).unwrap();
        let scene = project.add_scene("Scene").unwrap();
        let shot = project.add_shot(scene, "Shot").unwrap();
        let take = project.add_take(shot).unwrap();
        for at in 0..4 {
            let capture = Capture {
                orientation: Default::default(),
                full: Original {
                    extension: "cr3".into(),
                    data: vec![1; 8],
                },
                high_res: vec![1; 4],
            };
            project.add_frame_now(take, at, &capture, None).unwrap();
        }
        let mut tab = AnimationTab::default();
        let mut errors = Vec::new();
        let series = Some(Series { total: 5, taken: 1 });

        // Removing a frame leaves the viewer where it was.
        tab.series = series;
        tab.remove(&mut project, take, 1, &mut errors);
        assert!(tab.series.is_none());
        assert_eq!(tab.view, View::Live);
        assert!(tab.take_frame_removed());
        // Nothing is heard when there is no frame to remove.
        tab.remove(&mut project, take, 99, &mut errors);
        assert!(!tab.take_frame_removed());

        tab.series = series;
        tab.undo(&mut project, take, &mut errors);
        assert!(tab.series.is_none());
        assert_eq!(tab.view, View::Frame(1));
        assert!(tab.follow);
        assert!(!tab.take_frame_removed());

        // A frame moved is shown where it landed, and one held at its hold.
        tab.move_frame(&mut project, take, 1, 4, &mut errors);
        assert_eq!(tab.view, View::Frame(3));
        tab.hold(&mut project, take, 0, &mut errors);
        assert_eq!(tab.view, View::Frame(1));
        assert_eq!(project.take(take).unwrap().frames(), [1, 1, 3, 4, 2]);

        // One replaced is captured in live view.
        tab.series = series;
        tab.start_replace(&project, take, 2);
        assert!(tab.series.is_none());
        assert_eq!(tab.view, View::Live);
        assert!(errors.is_empty(), "{errors:?}");
    }
}
