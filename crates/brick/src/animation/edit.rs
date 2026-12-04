//! Frame edits: removing, holding, and moving frames with their holds, and
//! undoing and redoing them with the changes to the shot's drawings (AT10,
//! AT11, AT22, AT36).

use std::ops::Range;

use crate::project::{Drawings, Project, TakeId, TrashedImage};

use super::{AnimationTab, View, frame_count, frames_of, take_key};

/// One change, kept so it can be undone (AT11, AT36).
pub(super) enum Edit {
    /// A change to a take's frame order.
    Frames {
        before: Vec<u32>,
        after: Vec<u32>,
        /// Images moved to the trash by the last time this edit was done or
        /// undone, put back when it is undone or redone.
        trashed: Vec<TrashedImage>,
    },
    /// A change to the shot's drawings (AT36).
    Drawings { before: Drawings, after: Drawings },
}

/// The undo and redo history of the active take (AT11), with the changes
/// to its shot's drawings made meanwhile (AT36).
#[derive(Default)]
pub(super) struct History {
    pub(super) undo: Vec<Edit>,
    pub(super) redo: Vec<Edit>,
}

impl History {
    pub(super) fn push(&mut self, edit: Edit) {
        self.undo.push(edit);
        self.redo.clear();
    }
}

/// The timeline positions of the frame at `index` and its holds, the frames
/// right beside it that repeat its image (AT10, AT22). The capture point
/// (AT13) splits them, so live view is never inside them.
pub(super) fn run_at(frames: &[u32], index: usize, point: usize) -> Range<usize> {
    let Some(&number) = frames.get(index) else {
        return index..index;
    };
    let (low, high) = if index < point {
        (0, point.min(frames.len()))
    } else {
        (point, frames.len())
    };
    let start = frames[low..index]
        .iter()
        .rposition(|&n| n != number)
        .map_or(low, |i| low + i + 1);
    let end = frames[index..high]
        .iter()
        .position(|&n| n != number)
        .map_or(high, |i| index + i);
    start..end
}

/// The gap a move into `gap` uses: a gap between a frame and its holds is
/// taken as the gap after them (AT22).
fn run_edge(frames: &[u32], gap: usize, point: usize) -> usize {
    if gap == 0 || gap >= frames.len() || gap == point || frames[gap - 1] != frames[gap] {
        gap
    } else {
        run_at(frames, gap, point).end
    }
}

/// Makes the frame and holds at `run` `len` frames long by adding or
/// removing holds at their end (AT10). The frame itself always stays.
pub(super) fn resize_run(frames: &mut Vec<u32>, run: Range<usize>, len: usize) {
    let Some(&number) = frames.get(run.start) else {
        return;
    };
    let len = len.max(1);
    let end = run.end.min(frames.len());
    if len < run.len() {
        frames.drain(run.start + len..end);
    } else {
        frames.splice(end..end, std::iter::repeat_n(number, len - run.len()));
    }
}

/// Where the capture point (AT13) is after the frames at `run` are made
/// `len` frames long. The capture point is never inside them (`run_at`).
fn point_after_resize(point: usize, run: Range<usize>, len: usize) -> usize {
    if point >= run.end {
        point + len - run.len()
    } else {
        point
    }
}

/// Where the capture point (AT13) is after the frames at `run` move into
/// `gap`. Moved into the capture point, they go on the side of it they came
/// from.
fn point_after_move(point: usize, run: Range<usize>, gap: usize) -> usize {
    let n = run.len();
    let before = point >= run.end;
    let left = if before { point - n } else { point };
    let at = if gap >= run.end { gap - n } else { gap };
    if left > at || (left == at && before) {
        left + n
    } else {
        left
    }
}

impl AnimationTab {
    /// Records a frame captured into `take` at position `at`, so the capture
    /// can be undone, and moves the capture point after it (AT11, AT13).
    pub fn captured(
        &mut self,
        project: &Project,
        take: TakeId,
        at: usize,
        before: Vec<u32>,
        after: Vec<u32>,
    ) {
        if self.take != take_key(project, take) {
            return;
        }
        self.history.push(Edit::Frames {
            before,
            after,
            trashed: Vec::new(),
        });
        if self.capture_at.is_some() {
            self.capture_at = Some(at + 1);
        }
        self.view = View::Live;
        self.follow = true;
    }

    /// Changes the frame order and records the change so it can be undone.
    fn edit(
        &mut self,
        project: &mut Project,
        take: TakeId,
        errors: &mut Vec<String>,
        change: impl FnOnce(&mut Vec<u32>),
    ) -> bool {
        let Some(before) = project.take(take).map(|t| t.frames().to_vec()) else {
            return false;
        };
        let mut after = before.clone();
        change(&mut after);
        if after == before {
            return false;
        }
        self.halt();
        match project.set_frames(take, after.clone()) {
            Ok(trashed) => {
                self.history.push(Edit::Frames {
                    before,
                    after,
                    trashed,
                });
                true
            }
            Err(e) => {
                errors.push(t!("error-change-frames", error = e.to_string()));
                false
            }
        }
    }

    /// Removes the frame at `index`, moving its image to the trash unless a
    /// hold still shows it (P8).
    pub(super) fn remove(
        &mut self,
        project: &mut Project,
        take: TakeId,
        index: usize,
        errors: &mut Vec<String>,
    ) {
        let point = self.capture_point(frame_count(project, take));
        if self.edit(project, take, errors, |frames| {
            if index < frames.len() {
                frames.remove(index);
            }
        }) && self.capture_at.is_some()
            && index < point
        {
            self.capture_at = Some(point - 1);
        }
    }

    /// Holds the frame at `index` one frame longer by repeating its image
    /// (AT10).
    pub(super) fn hold(
        &mut self,
        project: &mut Project,
        take: TakeId,
        index: usize,
        errors: &mut Vec<String>,
    ) {
        let frames = frames_of(project, take);
        let run = run_at(&frames, index, self.capture_point(frames.len()));
        let len = run.len() + 1;
        self.resize_run(project, take, run, len, errors);
    }

    /// Makes the run of a frame and its holds at `run` `len` frames long,
    /// adding or removing holds at its end, as one edit to undo (AT22).
    pub(super) fn resize_run(
        &mut self,
        project: &mut Project,
        take: TakeId,
        run: Range<usize>,
        len: usize,
        errors: &mut Vec<String>,
    ) {
        let point = self.capture_point(frame_count(project, take));
        let (start, old) = (run.start, run.clone());
        if self.edit(project, take, errors, |frames| {
            resize_run(frames, run, len);
        }) {
            if self.capture_at.is_some() {
                self.capture_at = Some(point_after_resize(point, old, len));
            }
            self.view = View::Frame(start + len.max(1) - 1);
            self.follow = true;
        }
    }

    /// Moves the frame at `from`, with its holds (AT22), into the gap before
    /// position `gap`. A gap between two of another frame's holds is taken
    /// as the gap after them, so a move never splits a frame from its holds.
    pub(super) fn move_frame(
        &mut self,
        project: &mut Project,
        take: TakeId,
        from: usize,
        gap: usize,
        errors: &mut Vec<String>,
    ) {
        let frames = frames_of(project, take);
        let point = self.capture_point(frames.len());
        let run = run_at(&frames, from, point);
        let gap = run_edge(&frames, gap, point);
        if run.is_empty() || (run.start..=run.end).contains(&gap) || gap > frames.len() {
            return;
        }
        let start = if gap > run.start {
            gap - run.len()
        } else {
            gap
        };
        let offset = from - run.start;
        let moved = run.clone();
        if self.edit(project, take, errors, |frames| {
            let numbers: Vec<u32> = frames.drain(moved).collect();
            frames.splice(start..start, numbers);
        }) {
            if self.capture_at.is_some() {
                self.capture_at = Some(point_after_move(point, run, gap));
            }
            self.view = View::Frame(start + offset);
            self.follow = true;
        }
    }

    pub(super) fn undo(&mut self, project: &mut Project, take: TakeId, errors: &mut Vec<String>) {
        let Some(mut edit) = self.history.undo.pop() else {
            return;
        };
        match self.step(project, take, &mut edit, false) {
            Ok(()) => self.history.redo.push(edit),
            Err(e) => {
                errors.push(t!("error-undo", error = e.to_string()));
                self.history.undo.push(edit);
            }
        }
    }

    pub(super) fn redo(&mut self, project: &mut Project, take: TakeId, errors: &mut Vec<String>) {
        let Some(mut edit) = self.history.redo.pop() else {
            return;
        };
        match self.step(project, take, &mut edit, true) {
            Ok(()) => self.history.undo.push(edit),
            Err(e) => {
                errors.push(t!("error-redo", error = e.to_string()));
                self.history.redo.push(edit);
            }
        }
    }

    /// Undoes or redoes one edit: puts back the images it moved to the trash
    /// and restores the frame order from the other side of it, or the
    /// drawings (AT36).
    fn step(
        &mut self,
        project: &mut Project,
        take: TakeId,
        edit: &mut Edit,
        forward: bool,
    ) -> Result<(), String> {
        let (before, after, trashed) = match edit {
            Edit::Frames {
                before,
                after,
                trashed,
            } => (before, after, trashed),
            Edit::Drawings { before, after } => {
                let (from, to) = if forward {
                    (&*before, &*after)
                } else {
                    (&*after, &*before)
                };
                let shot = take.shot_id();
                if project.shot(shot).map(|s| s.drawings()) != Some(from) {
                    self.history = History::default();
                    return Err(t!("error-history-out-of-date"));
                }
                project
                    .set_drawings(shot, to.clone())
                    .map_err(|e| e.to_string())?;
                self.drawing.changed_to(to);
                return Ok(());
            }
        };
        let (from, to) = if forward {
            (&*before, &*after)
        } else {
            (&*after, &*before)
        };
        if project.take(take).map(|t| t.frames()) != Some(from.as_slice()) {
            self.history = History::default();
            return Err(t!("error-history-out-of-date"));
        }
        self.halt();
        project
            .restore_images(take, trashed)
            .map_err(|e| e.to_string())?;
        *trashed = project
            .set_frames(take, to.clone())
            .map_err(|e| e.to_string())?;
        // Show where the change happened.
        let changed = from.iter().zip(to).position(|(a, b)| a != b);
        let index = changed.unwrap_or(from.len().min(to.len()));
        self.view = if to.is_empty() {
            View::Live
        } else {
            View::Frame(index.min(to.len() - 1))
        };
        self.follow = true;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn holds_are_linked_to_their_frame() {
        let frames = [1, 2, 2, 2, 3, 3];
        assert_eq!(run_at(&frames, 0, 6), 0..1);
        assert_eq!(run_at(&frames, 1, 6), 1..4);
        assert_eq!(run_at(&frames, 3, 6), 1..4);
        assert_eq!(run_at(&frames, 5, 6), 4..6);
        // The capture point splits them.
        assert_eq!(run_at(&frames, 1, 2), 1..2);
        assert_eq!(run_at(&frames, 3, 2), 2..4);
        // A move into the gap between holds goes after them.
        assert_eq!(run_edge(&frames, 2, 6), 4);
        assert_eq!(run_edge(&frames, 1, 6), 1);
        assert_eq!(run_edge(&frames, 2, 2), 2);
    }

    #[test]
    fn holds_grow_and_shrink_at_their_end() {
        let mut frames = vec![1, 2, 3];
        resize_run(&mut frames, 1..2, 4);
        assert_eq!(frames, [1, 2, 2, 2, 2, 3]);
        resize_run(&mut frames, 1..5, 2);
        assert_eq!(frames, [1, 2, 2, 3]);
        // The frame itself always stays.
        resize_run(&mut frames, 1..3, 0);
        assert_eq!(frames, [1, 2, 3]);
        // A frame that is not there is not held.
        resize_run(&mut frames, 9..10, 2);
        assert_eq!(frames, [1, 2, 3]);
    }

    #[test]
    fn capture_point_follows_resized_and_moved_holds() {
        // Frames before the capture point push it along.
        assert_eq!(point_after_resize(5, 1..3, 4), 7);
        assert_eq!(point_after_resize(3, 1..3, 1), 2);
        // Frames after it leave it where it is.
        assert_eq!(point_after_resize(1, 1..3, 4), 1);
        // [a a b | c] moving a's to the end: [b | c a a]
        assert_eq!(point_after_move(3, 0..2, 4), 1);
        // [a | b b c] moving b's to the start: [b b a | c]
        assert_eq!(point_after_move(1, 1..3, 0), 3);
        // Moved into the capture point, they stay on their side of it.
        assert_eq!(point_after_move(3, 0..2, 3), 3);
        assert_eq!(point_after_move(1, 1..3, 1), 1);
        // Moves on one side of it leave it alone.
        assert_eq!(point_after_move(4, 0..1, 3), 4);
    }
}
