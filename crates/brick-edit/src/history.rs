//! Frame edits: removing, holding, and moving frames with their holds, and
//! undoing and redoing them with the changes to the shot's drawings and
//! X-sheet (AT10, AT11, AT22, AT36, AT44).

use std::ops::Range;

use brick_project::holds::{point_after_move, point_after_resize, resize_run, run_at, run_edge};
use brick_project::{Drawings, Project, TakeId, TrashedImage, XSheet};

use super::{Change, Editor, Show, frame_count, frames_of, take_key};

/// One change, kept so it can be undone (AT11, AT36).
pub(super) enum Edit {
    /// A change to a take's frame order.
    Frames {
        /// Only the changed span is retained, even for a long take.
        at: usize,
        before: Vec<u32>,
        after: Vec<u32>,
        /// Where the capture point (AT13) was before and after the change,
        /// so undoing or redoing it puts the capture point back with the
        /// frames.
        capture_before: Option<usize>,
        capture_after: Option<usize>,
        /// Images moved to the trash by the last time this edit was done or
        /// undone, put back when it is undone or redone.
        trashed: Vec<TrashedImage>,
    },
    /// A change to the shot's drawings (AT36).
    Drawings { before: Drawings, after: Drawings },
    /// A change to the shot's X-sheet (AT44).
    XSheet {
        before: Box<XSheet>,
        after: Box<XSheet>,
    },
}

/// The undo and redo history of the active take (AT11), with the changes
/// to its shot's drawings made meanwhile (AT36).
#[derive(Default)]
pub(super) struct History {
    pub(super) order_version: Option<u64>,
    undo: Vec<Edit>,
    redo: Vec<Edit>,
    /// Where the run starts that the last edit made longer or shorter, which
    /// the next may go on with.
    stretched: Option<usize>,
}

impl History {
    /// The edits to redo when going `forward`, or to undo.
    fn side(&mut self, forward: bool) -> &mut Vec<Edit> {
        if forward {
            &mut self.redo
        } else {
            &mut self.undo
        }
    }

    pub(super) fn order_changed(&mut self, previous: u64, version: u64) {
        if self.order_version.is_some_and(|v| v != previous) {
            *self = Self::default();
        }
        self.order_version = Some(version);
    }

    pub(super) fn push(&mut self, edit: Edit) {
        self.undo.push(edit);
        self.redo.clear();
        self.stretched = None;
    }

    /// Makes the last edit and the one before it one edit, of a take whose
    /// frames were `between` them and are `after` now.
    fn join(&mut self, between: &[u32], after: &[u32]) {
        let Some(last) = self.undo.pop() else {
            return;
        };
        let first = self.undo.pop();
        let (
            Some(Edit::Frames {
                at,
                before,
                after: put,
                capture_before,
                ..
            }),
            Edit::Frames { capture_after, .. },
        ) = (&first, &last)
        else {
            self.undo.extend(first);
            self.undo.push(last);
            return;
        };
        let mut original = between.to_vec();
        original.splice(*at..*at + put.len(), before.iter().copied());
        // Back where it started, there is nothing to undo.
        if original != after {
            let (at, before, after) = changed(&original, after);
            self.undo.push(Edit::Frames {
                at,
                before,
                after,
                capture_before: *capture_before,
                capture_after: *capture_after,
                // Holds share their frame's image, so none is trashed.
                trashed: Vec::new(),
            });
        }
    }
}

/// Where `before` and `after` differ, and what each has there.
fn changed(before: &[u32], after: &[u32]) -> (usize, Vec<u32>, Vec<u32>) {
    let at = before.iter().zip(after).take_while(|(a, b)| a == b).count();
    let tail = before[at..]
        .iter()
        .rev()
        .zip(after[at..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    (
        at,
        before[at..before.len() - tail].to_vec(),
        after[at..after.len() - tail].to_vec(),
    )
}

/// Why an edit could not be undone or redone.
enum Failed {
    /// The take or the drawings were changed in a way the history does not
    /// know about, so the history is forgotten.
    OutOfDate,
    /// The change could not be saved, so the edit is kept to try again.
    Saving(String),
}

impl Failed {
    fn message(&self) -> String {
        match self {
            Failed::OutOfDate => t!("error-history-out-of-date"),
            Failed::Saving(error) => error.clone(),
        }
    }
}

impl Editor {
    /// How many changes there are to undo.
    pub fn undo_steps(&self) -> usize {
        self.history.undo.len()
    }

    /// How many changes there are to redo.
    pub fn redo_steps(&self) -> usize {
        self.history.redo.len()
    }

    /// Forgets the undo and redo history, for example once the trash it
    /// restores images from has been emptied (AT11, P8).
    pub fn clear_history(&mut self) {
        self.history = History::default();
    }

    /// Records a change saved to the shot's drawings, so it can be undone
    /// (AT36).
    pub fn drew(&mut self, before: Drawings, after: Drawings) {
        self.history.push(Edit::Drawings { before, after });
    }

    /// Records a change saved to the shot's X-sheet, so it can be undone
    /// (AT44).
    pub fn changed_xsheet(&mut self, before: XSheet, after: XSheet) {
        self.history.push(Edit::XSheet {
            before: Box::new(before),
            after: Box::new(after),
        });
    }

    /// Records a frame captured into `take` at position `at`, so the capture
    /// can be undone, and moves the capture point after it (AT11, AT13).
    /// Returns whether `take` is the one edited.
    pub fn captured(
        &mut self,
        project: &Project,
        take: TakeId,
        at: usize,
        number: u32,
        previous: u64,
        version: u64,
    ) -> bool {
        if self.take != take_key(project, take) {
            return false;
        }
        // One asked for before a frame was picked to replace went in where
        // the capture point was then (AT47).
        let replace = self.replacing.take();
        if let Some(replace) = &replace {
            self.capture_at = replace.capture_before;
        }
        // The frame went in at the capture point, which moves after it.
        let capture_after = self.capture_at.map(|_| at + 1);
        self.history.order_changed(previous, version);
        self.history.push(Edit::Frames {
            at,
            before: Vec::new(),
            after: vec![number],
            capture_before: self.capture_at.map(|_| at),
            capture_after,
            trashed: Vec::new(),
        });
        self.capture_at = capture_after;
        if let Some(mut replace) = replace {
            replace.at += usize::from(at <= replace.at);
            replace.capture_before = capture_after;
            self.replacing = Some(replace);
            self.capture_at = Some(replace.at);
        }
        true
    }

    /// Changes the frame order and moves the capture point to `capture_at`,
    /// and records both so they can be undone. The viewer shows `show` once
    /// it is done.
    fn edit(
        &mut self,
        project: &mut Project,
        take: TakeId,
        capture_at: Option<usize>,
        show: Show,
        errors: &mut Vec<String>,
        change: impl FnOnce(&mut Vec<u32>),
    ) -> Change {
        let Some(current) = project.take(take) else {
            return Change::None;
        };
        let previous = current.order_version();
        let before = current.frames();
        let mut after = before.to_vec();
        change(&mut after);
        if after == before {
            return Change::None;
        }
        let (at, removed, inserted) = changed(before, &after);
        match project.set_frames(take, after) {
            Ok(trashed) => {
                if let Some(changed) = project.take(take) {
                    self.history
                        .order_changed(previous, changed.order_version());
                }
                self.history.push(Edit::Frames {
                    at,
                    before: removed,
                    after: inserted,
                    capture_before: self.capture_at,
                    capture_after: capture_at,
                    trashed,
                });
                self.capture_at = capture_at;
                Change::Frames(show)
            }
            Err(e) => {
                errors.push(t!("error-change-frames", error = e.to_string()));
                Change::Unsaved
            }
        }
    }

    /// Removes the frame at `index`, moving its image to the trash unless a
    /// hold still shows it (P8).
    pub fn remove(
        &mut self,
        project: &mut Project,
        take: TakeId,
        index: usize,
        errors: &mut Vec<String>,
    ) -> Change {
        self.beside_replace(project, take, |editor, project| {
            let point = editor.capture_point(frame_count(project, take));
            // A frame before the capture point takes it one frame back.
            let capture_at = editor
                .capture_at
                .map(|at| if index < point { point - 1 } else { at });
            editor.edit(project, take, capture_at, Show::Same, errors, |frames| {
                if index < frames.len() {
                    frames.remove(index);
                }
            })
        })
    }

    /// Holds the frame at `index` one frame longer by repeating its image
    /// (AT10).
    pub fn hold(
        &mut self,
        project: &mut Project,
        take: TakeId,
        index: usize,
        errors: &mut Vec<String>,
    ) -> Change {
        let frames = frames_of(project, take);
        let run = run_at(&frames, index, self.capture_point(frames.len()));
        let len = run.len() + 1;
        self.resize_run(project, take, run, len, errors)
    }

    /// Makes the run of a frame and its holds at `run` `len` frames long,
    /// adding or removing holds at its end, as one edit to undo (AT22).
    pub fn resize_run(
        &mut self,
        project: &mut Project,
        take: TakeId,
        run: Range<usize>,
        len: usize,
        errors: &mut Vec<String>,
    ) -> Change {
        self.beside_replace(project, take, |editor, project| {
            let point = editor.capture_point(frame_count(project, take));
            let start = run.start;
            let capture_at = editor
                .capture_at
                .map(|_| point_after_resize(point, run.clone(), len));
            let show = Show::Frame(start + len.max(1) - 1);
            editor.edit(project, take, capture_at, show, errors, |frames| {
                resize_run(frames, run, len);
            })
        })
    }

    /// Holds the frame at `index` `by` frames longer, or shorter, down to the
    /// frame itself (AT22). It is one edit with the last when that did the
    /// same to the same frame and this one `goes_on` with it.
    pub fn stretch(
        &mut self,
        project: &mut Project,
        take: TakeId,
        index: usize,
        by: isize,
        goes_on: bool,
        errors: &mut Vec<String>,
    ) -> Change {
        let between = frames_of(project, take);
        let run = run_at(&between, index, self.capture_point(between.len()));
        let start = run.start;
        let len = run.len().saturating_add_signed(by).max(1);
        let joins = goes_on && self.history.stretched == Some(start);
        let change = self.resize_run(project, take, run, len, errors);
        if let Change::Frames(_) = change {
            let steps = self.history.undo.len();
            if joins {
                self.history.join(&between, &frames_of(project, take));
            }
            // With both gone, the edit left is not of this frame.
            let gone = joins && self.history.undo.len() + 2 == steps;
            self.history.stretched = (!gone).then_some(start);
        }
        change
    }

    /// Moves the frame at `from`, with its holds (AT22), into the gap before
    /// position `gap`. A gap between two of another frame's holds is taken
    /// as the gap after them, so a move never splits a frame from its holds.
    pub fn move_frame(
        &mut self,
        project: &mut Project,
        take: TakeId,
        from: usize,
        gap: usize,
        errors: &mut Vec<String>,
    ) -> Change {
        self.beside_replace(project, take, |editor, project| {
            let frames = frames_of(project, take);
            let point = editor.capture_point(frames.len());
            let run = run_at(&frames, from, point);
            let gap = run_edge(&frames, gap, point);
            if run.is_empty() || (run.start..=run.end).contains(&gap) || gap > frames.len() {
                return Change::None;
            }
            let start = if gap > run.start {
                gap - run.len()
            } else {
                gap
            };
            let offset = from - run.start;
            let capture_at = editor
                .capture_at
                .map(|_| point_after_move(point, run.clone(), gap));
            let show = Show::Frame(start + offset);
            editor.edit(project, take, capture_at, show, errors, |frames| {
                let numbers: Vec<u32> = frames.drain(run).collect();
                frames.splice(start..start, numbers);
            })
        })
    }

    /// Undoes the last edit made (AT11).
    pub fn undo(
        &mut self,
        project: &mut Project,
        take: TakeId,
        errors: &mut Vec<String>,
    ) -> Change {
        self.travel(project, take, false, errors)
    }

    /// Redoes the last edit undone (AT11).
    pub fn redo(
        &mut self,
        project: &mut Project,
        take: TakeId,
        errors: &mut Vec<String>,
    ) -> Change {
        self.travel(project, take, true, errors)
    }

    /// Redoes the last edit undone when going `forward`, or undoes the last
    /// one made. An edit that could not be saved stays to be tried again.
    fn travel(
        &mut self,
        project: &mut Project,
        take: TakeId,
        forward: bool,
        errors: &mut Vec<String>,
    ) -> Change {
        self.history.stretched = None;
        let Some(mut edit) = self.history.side(forward).pop() else {
            return Change::None;
        };
        self.beside_replace(project, take, |editor, project| {
            match editor.step(project, take, &mut edit, forward) {
                Ok(change) => {
                    editor.history.side(!forward).push(edit);
                    change
                }
                Err(failed) => {
                    let error = failed.message();
                    errors.push(if forward {
                        t!("error-redo", error = error)
                    } else {
                        t!("error-undo", error = error)
                    });
                    if let Failed::OutOfDate = failed {
                        return Change::None;
                    }
                    let frames = matches!(edit, Edit::Frames { .. });
                    editor.history.side(forward).push(edit);
                    if frames {
                        Change::Unsaved
                    } else {
                        Change::None
                    }
                }
            }
        })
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
    ) -> Result<Change, Failed> {
        let saving = |e: brick_project::Error| Failed::Saving(e.to_string());
        let (at, before, after, capture_before, capture_after, trashed) = match edit {
            Edit::Frames {
                at,
                before,
                after,
                capture_before,
                capture_after,
                trashed,
            } => (*at, before, after, *capture_before, *capture_after, trashed),
            Edit::Drawings { before, after } => {
                let (from, to) = if forward {
                    (&*before, &*after)
                } else {
                    (&*after, &*before)
                };
                let shot = take.shot_id();
                if project.shot(shot).map(brick_project::Shot::drawings) != Some(from) {
                    self.history = History::default();
                    return Err(Failed::OutOfDate);
                }
                project.set_drawings(shot, to.clone()).map_err(saving)?;
                return Ok(Change::Drawings(to.clone()));
            }
            Edit::XSheet { before, after } => {
                let (from, to) = if forward {
                    (&*before, &*after)
                } else {
                    (&*after, &*before)
                };
                let shot = take.shot_id();
                if project.shot(shot).map(brick_project::Shot::xsheet) != Some(&**from) {
                    self.history = History::default();
                    return Err(Failed::OutOfDate);
                }
                project.set_xsheet(shot, (**to).clone()).map_err(saving)?;
                return Ok(Change::XSheet {
                    from: from.clone(),
                    to: to.clone(),
                });
            }
        };
        let (from, to, capture_at) = if forward {
            (&*before, &*after, capture_after)
        } else {
            (&*after, &*before, capture_before)
        };
        let Some(current) = project.take(take).filter(|t| {
            Some(t.order_version()) == self.history.order_version
                && t.frames().get(at..at + from.len()) == Some(from.as_slice())
        }) else {
            self.history = History::default();
            return Err(Failed::OutOfDate);
        };
        let mut frames = current.frames().to_vec();
        frames.splice(at..at + from.len(), to.iter().copied());
        let len = frames.len();
        project.restore_images(take, trashed).map_err(saving)?;
        *trashed = project.set_frames(take, frames).map_err(saving)?;
        self.history.order_version = project.take(take).map(brick_project::Take::order_version);
        self.capture_at = capture_at;
        Ok(Change::Frames(if len == 0 {
            Show::Live
        } else {
            Show::Frame(at.min(len - 1))
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use brick_camera::{Capture, Original};
    use brick_project::{FrameRate, Preview};

    fn capture() -> Capture {
        Capture {
            orientation: Default::default(),
            full: Original {
                extension: "cr3".into(),
                data: vec![1; 8],
            },
            high_res: vec![1; 4],
        }
    }

    /// A take of `count` frames, numbered from 1, each with its image
    /// files.
    fn take_of(count: usize) -> (tempfile::TempDir, Project, TakeId) {
        let dir = tempfile::tempdir().unwrap();
        let mut project =
            Project::create(&dir.path().join("Film"), "Film", FrameRate::default()).unwrap();
        let scene = project.add_scene("Scene").unwrap();
        let shot = project.add_shot(scene, "Shot").unwrap();
        let take = project.add_take(shot).unwrap();
        for at in 0..count {
            project.add_frame_now(take, at, &capture(), None).unwrap();
        }
        (dir, project, take)
    }

    #[test]
    fn a_removed_frame_comes_back_on_undo_and_goes_again_on_redo() {
        let (_dir, mut project, take) = take_of(4);
        let image = project.frame_path(take, 2, Preview::High);
        let full = project.full_path(take, 2).unwrap();
        let mut editor = Editor::default();
        let mut errors = Vec::new();

        editor.remove(&mut project, take, 1, &mut errors);
        assert_eq!(frames_of(&project, take), [1, 3, 4]);
        // In the trash (P8).
        assert!(!image.exists() && !full.exists());

        let change = editor.undo(&mut project, take, &mut errors);
        assert_eq!(frames_of(&project, take), [1, 2, 3, 4]);
        assert!(image.exists() && full.exists());
        // The viewer shows where the change was.
        assert_eq!(change, Change::Frames(Show::Frame(1)));

        editor.redo(&mut project, take, &mut errors);
        assert_eq!(frames_of(&project, take), [1, 3, 4]);
        assert!(!image.exists() && !full.exists());

        // Each undo puts back what the redo before it trashed.
        editor.undo(&mut project, take, &mut errors);
        assert_eq!(frames_of(&project, take), [1, 2, 3, 4]);
        assert!(image.exists() && full.exists());
        assert!(errors.is_empty(), "{errors:?}");
        // Nothing more to undo, and undoing again changes nothing.
        editor.undo(&mut project, take, &mut errors);
        assert_eq!(frames_of(&project, take), [1, 2, 3, 4]);
        assert!(errors.is_empty(), "{errors:?}");
    }

    #[test]
    fn undoing_a_capture_trashes_its_frame_and_redoing_brings_it_back() {
        let (_dir, mut project, take) = take_of(3);
        let mut editor = Editor {
            take: take_key(&project, take),
            ..Editor::default()
        };
        // The capture of frame 3, as the app records it once it is saved.
        editor.captured(
            &project,
            take,
            2,
            3,
            0,
            project.take(take).unwrap().order_version(),
        );
        let image = project.frame_path(take, 3, Preview::High);
        let mut errors = Vec::new();

        editor.undo(&mut project, take, &mut errors);
        assert_eq!(frames_of(&project, take), [1, 2]);
        assert!(!image.exists());
        editor.redo(&mut project, take, &mut errors);
        assert_eq!(frames_of(&project, take), [1, 2, 3]);
        assert!(image.exists());
        assert!(errors.is_empty(), "{errors:?}");
    }

    #[test]
    fn capture_history_stores_one_image_number_per_capture() {
        let (_dir, project, take) = take_of(1);
        let mut editor = Editor {
            take: take_key(&project, take),
            ..Default::default()
        };
        for i in 0..10_000 {
            editor.captured(&project, take, i, (i + 1) as u32, i as u64, i as u64 + 1);
        }
        assert_eq!(editor.history.undo.len(), 10_000);
        for edit in &editor.history.undo {
            assert!(
                matches!(edit,Edit::Frames{before,after,..} if before.is_empty() && after.len()==1)
            );
        }
    }

    #[test]
    fn a_new_edit_drops_what_could_be_redone() {
        let (_dir, mut project, take) = take_of(3);
        let mut editor = Editor::default();
        let mut errors = Vec::new();
        editor.remove(&mut project, take, 0, &mut errors);
        editor.undo(&mut project, take, &mut errors);
        editor.hold(&mut project, take, 2, &mut errors);
        editor.redo(&mut project, take, &mut errors);
        assert_eq!(frames_of(&project, take), [1, 2, 3, 3]);
        assert!(errors.is_empty(), "{errors:?}");
    }

    #[test]
    fn frames_changed_elsewhere_are_never_undone() {
        let (_dir, mut project, take) = take_of(3);
        let mut editor = Editor::default();
        let mut errors = Vec::new();
        editor.remove(&mut project, take, 0, &mut errors);
        project.set_frames(take, vec![3, 2]).unwrap();
        editor.undo(&mut project, take, &mut errors);
        assert_eq!(frames_of(&project, take), [3, 2]);
        assert_eq!(errors.len(), 1);
        // The history no longer fits the take, so it is forgotten.
        assert!(editor.history.undo.is_empty() && editor.history.redo.is_empty());
    }

    #[test]
    fn removing_a_frame_keeps_the_next_capture_after_the_same_frame() {
        let (_dir, mut project, take) = take_of(4);
        // [1 2 | 3 4]
        let mut editor = Editor {
            capture_at: Some(2),
            ..Editor::default()
        };
        let mut errors = Vec::new();
        // [2 | 3 4]
        editor.remove(&mut project, take, 0, &mut errors);
        assert_eq!(editor.capture_point(3), 1);
        // A frame after the capture point leaves it be: [2 | 3]
        editor.remove(&mut project, take, 2, &mut errors);
        assert_eq!(editor.capture_point(2), 1);
        assert_eq!(frames_of(&project, take), [2, 3]);
        assert!(errors.is_empty(), "{errors:?}");
    }

    #[test]
    fn undo_and_redo_put_the_capture_point_back() {
        let (_dir, mut project, take) = take_of(5);
        // [1 2 3 | 4 5]
        let mut editor = Editor {
            take: take_key(&project, take),
            capture_at: Some(3),
            ..Editor::default()
        };
        let mut errors = Vec::new();
        let point =
            |editor: &Editor, project: &Project| editor.capture_point(frame_count(project, take));

        // The frame last captured removed by mistake (AT39): [1 2 | 4 5]
        editor.remove(&mut project, take, 2, &mut errors);
        assert_eq!(point(&editor, &project), 2);
        // Undone, it is before the capture point again, so the next
        // capture still follows it: [1 2 3 | 4 5]
        editor.undo(&mut project, take, &mut errors);
        assert_eq!(point(&editor, &project), 3);
        editor.redo(&mut project, take, &mut errors);
        assert_eq!(point(&editor, &project), 2);
        editor.undo(&mut project, take, &mut errors);
        assert_eq!(point(&editor, &project), 3);

        // A capture there undone leaves the capture point where the frame
        // went in: [1 2 3 6 | 4 5], then [1 2 3 | 4 5]
        let previous = project.take(take).unwrap().order_version();
        let number = project.add_frame_now(take, 3, &capture(), None).unwrap();
        editor.captured(
            &project,
            take,
            3,
            number,
            previous,
            project.take(take).unwrap().order_version(),
        );
        assert_eq!(point(&editor, &project), 4);
        editor.undo(&mut project, take, &mut errors);
        assert_eq!(point(&editor, &project), 3);

        // A hold before it: [1 2 3 3 | 4 5], then [1 2 3 | 4 5]
        editor.hold(&mut project, take, 2, &mut errors);
        assert_eq!(point(&editor, &project), 4);
        editor.undo(&mut project, take, &mut errors);
        assert_eq!(point(&editor, &project), 3);

        // A frame moved past it: [2 3 | 4 5 1], then [1 2 3 | 4 5]
        editor.move_frame(&mut project, take, 0, 5, &mut errors);
        assert_eq!(point(&editor, &project), 2);
        editor.undo(&mut project, take, &mut errors);
        assert_eq!(frames_of(&project, take), [1, 2, 3, 4, 5]);
        assert_eq!(point(&editor, &project), 3);
        assert!(errors.is_empty(), "{errors:?}");
    }

    #[test]
    fn frames_move_with_their_holds_to_either_end() {
        let (_dir, mut project, take) = take_of(4);
        project.set_frames(take, vec![1, 1, 2, 3, 4]).unwrap();
        let mut editor = Editor::default();
        let mut errors = Vec::new();
        // Its hold dragged into the gap after the last frame.
        let change = editor.move_frame(&mut project, take, 1, 5, &mut errors);
        assert_eq!(frames_of(&project, take), [2, 3, 4, 1, 1]);
        // The viewer shows the frame moved where it landed.
        assert_eq!(change, Change::Frames(Show::Frame(4)));
        // And back to the start.
        let change = editor.move_frame(&mut project, take, 3, 0, &mut errors);
        assert_eq!(frames_of(&project, take), [1, 1, 2, 3, 4]);
        assert_eq!(change, Change::Frames(Show::Frame(0)));
        // Never between another frame's holds: the gap after them instead.
        editor.move_frame(&mut project, take, 4, 1, &mut errors);
        assert_eq!(frames_of(&project, take), [1, 1, 4, 2, 3]);
        // Each move is undone on its own.
        editor.undo(&mut project, take, &mut errors);
        assert_eq!(frames_of(&project, take), [1, 1, 2, 3, 4]);
        assert!(errors.is_empty(), "{errors:?}");
    }

    #[test]
    fn a_hold_repeats_its_frame_before_the_capture_point() {
        let (_dir, mut project, take) = take_of(3);
        // [1 2 | 3]
        let mut editor = Editor {
            capture_at: Some(2),
            ..Editor::default()
        };
        let mut errors = Vec::new();
        let change = editor.hold(&mut project, take, 0, &mut errors);
        // [1 1 2 | 3], the hold shown.
        assert_eq!(frames_of(&project, take), [1, 1, 2, 3]);
        assert_eq!(editor.capture_point(4), 3);
        assert_eq!(change, Change::Frames(Show::Frame(1)));
        // A hold shares its frame's image (AT10).
        let images = |project: &Project| {
            walk(project.root())
                .into_iter()
                .filter(|p| p.extension().is_some_and(|e| e == "jpg"))
                .count()
        };
        assert_eq!(images(&project), 3);
        editor.undo(&mut project, take, &mut errors);
        assert_eq!(frames_of(&project, take), [1, 2, 3]);
        assert_eq!(images(&project), 3);
        assert!(errors.is_empty(), "{errors:?}");
    }

    #[test]
    fn stretching_a_frame_is_one_edit_until_it_stops() {
        let (_dir, mut project, take) = take_of(3);
        // [1 2 | 3]
        let mut editor = Editor {
            capture_at: Some(2),
            ..Editor::default()
        };
        let mut errors = Vec::new();
        let mut stretch = |editor: &mut Editor, project: &mut Project, index, by, goes_on| {
            editor.stretch(project, take, index, by, goes_on, &mut errors)
        };
        // Nothing before goes on with it, whatever is asked.
        editor.hold(&mut project, take, 1, &mut Vec::new());
        assert_eq!(frames_of(&project, take), [1, 2, 2, 3]);
        for _ in 0..3 {
            stretch(&mut editor, &mut project, 0, 1, true);
        }
        stretch(&mut editor, &mut project, 0, -1, true);
        assert_eq!(frames_of(&project, take), [1, 1, 1, 2, 2, 3]);
        assert_eq!((editor.undo_steps(), editor.capture_at), (2, Some(5)));
        // Another frame, or the same after a pause, is another edit.
        stretch(&mut editor, &mut project, 3, -1, true);
        assert_eq!(editor.undo_steps(), 3);
        stretch(&mut editor, &mut project, 3, 1, false);
        assert_eq!(editor.undo_steps(), 4);
        // Never less than the frame itself.
        stretch(&mut editor, &mut project, 5, -1, true);
        assert_eq!(editor.undo_steps(), 4);
        for expected in [
            &[1, 1, 1, 2, 3][..],
            &[1, 1, 1, 2, 2, 3],
            &[1, 2, 2, 3],
            &[1, 2, 3],
        ] {
            editor.undo(&mut project, take, &mut Vec::new());
            assert_eq!(frames_of(&project, take), expected);
        }
        assert_eq!(editor.capture_at, Some(2));
        editor.redo(&mut project, take, &mut Vec::new());
        editor.redo(&mut project, take, &mut Vec::new());
        assert_eq!(frames_of(&project, take), [1, 1, 1, 2, 2, 3]);
        assert_eq!(editor.capture_at, Some(5));

        // Turned back to where it started, it leaves the edits before alone.
        stretch(&mut editor, &mut project, 5, 1, true);
        stretch(&mut editor, &mut project, 5, -1, true);
        assert_eq!(editor.undo_steps(), 2);
        stretch(&mut editor, &mut project, 5, 1, true);
        assert_eq!(editor.undo_steps(), 3);
        assert!(errors.is_empty(), "{errors:?}");
    }

    /// Every file under `dir`.
    fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
        let mut files = Vec::new();
        let mut stack = vec![dir.to_owned()];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    stack.push(path);
                } else {
                    files.push(path);
                }
            }
        }
        files
    }

    /// Generate reproducible edit histories. Keep a snapshot of every change
    /// and check both directions, including files restored from the trash.
    #[test]
    fn mixed_edits_are_reversible_and_survive_reopening() {
        for seed in 1..=16u32 {
            let (_dir, mut project, take) = take_of(4);
            let other = project.add_take(take.shot_id()).unwrap();
            project.add_frame_now(other, 0, &capture(), None).unwrap();
            let mut editor = Editor {
                take: take_key(&project, take),
                ..Default::default()
            };
            let mut errors = Vec::new();
            let mut states = vec![frames_of(&project, take)];
            let mut state = seed;
            let mut pick = |len: usize| {
                state = state.wrapping_mul(1664525).wrapping_add(1013904223);
                (state >> 16) as usize % len
            };
            let check = |p: &Project, expected: &[u32]| {
                assert_eq!(frames_of(p, take), expected, "seed {seed}");
                assert_eq!(frames_of(p, other), [1]);
                for &n in expected {
                    assert!(p.frame_path(take, n, Preview::High).is_file());
                    assert!(p.full_path(take, n).unwrap().is_file());
                }
            };
            for _ in 0..16 {
                let before = frames_of(&project, take);
                let len = before.len();
                let index = pick(len.max(1));
                match pick(4) {
                    0 if len > 0 => {
                        editor.remove(&mut project, take, index, &mut errors);
                    }
                    1 if len > 0 => {
                        editor.hold(&mut project, take, index, &mut errors);
                    }
                    2 if len > 0 => {
                        editor.move_frame(&mut project, take, index, pick(len + 1), &mut errors);
                    }
                    _ => {
                        let at = pick(len + 1);
                        let previous = project.take(take).unwrap().order_version();
                        let number = project.add_frame_now(take, at, &capture(), None).unwrap();
                        editor.captured(
                            &project,
                            take,
                            at,
                            number,
                            previous,
                            project.take(take).unwrap().order_version(),
                        );
                    }
                }
                let after = frames_of(&project, take);
                check(&project, &after);
                if after != before {
                    states.push(after);
                }
            }
            for expected in states.iter().rev().skip(1) {
                editor.undo(&mut project, take, &mut errors);
                check(&project, expected);
            }
            for expected in states.iter().skip(1) {
                editor.redo(&mut project, take, &mut errors);
                check(&project, expected);
            }
            assert!(errors.is_empty(), "seed {seed}: {errors:?}");
            let root = project.root().to_owned();
            drop(project);
            check(&Project::open(&root).unwrap(), states.last().unwrap());
        }
    }
}
