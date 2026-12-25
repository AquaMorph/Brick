//! Frame edits: removing, holding, and moving frames with their holds, and
//! undoing and redoing them with the changes to the shot's drawings and
//! X-sheet (AT10, AT11, AT22, AT36, AT44).

use std::ops::Range;

use brick_project::{Drawings, Project, TakeId, TrashedImage, XSheet};

use super::{AnimationTab, View, frame_count, frames_of, take_key};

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
    pub(super) undo: Vec<Edit>,
    pub(super) redo: Vec<Edit>,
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
    }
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
        number: u32,
        previous: u64,
        version: u64,
    ) {
        if self.take != take_key(project, take) {
            return;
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
        self.view = View::Live;
        self.follow = true;
        self.landing.land(number);
    }

    /// Changes the frame order and moves the capture point to `capture_at`,
    /// and records both so they can be undone.
    fn edit(
        &mut self,
        project: &mut Project,
        take: TakeId,
        capture_at: Option<usize>,
        errors: &mut Vec<String>,
        change: impl FnOnce(&mut Vec<u32>),
    ) -> bool {
        let Some(current) = project.take(take) else {
            return false;
        };
        let previous = current.order_version();
        let before = current.frames();
        let mut after = before.to_vec();
        change(&mut after);
        if after == before {
            return false;
        }
        let at = before
            .iter()
            .zip(&after)
            .take_while(|(a, b)| a == b)
            .count();
        let tail = before[at..]
            .iter()
            .rev()
            .zip(after[at..].iter().rev())
            .take_while(|(a, b)| a == b)
            .count();
        let removed = before[at..before.len() - tail].to_vec();
        let inserted = after[at..after.len() - tail].to_vec();
        self.halt();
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
        self.beside_replace(project, take, |tab, project| {
            let point = tab.capture_point(frame_count(project, take));
            // A frame before the capture point takes it one frame back.
            let capture_at = tab
                .capture_at
                .map(|at| if index < point { point - 1 } else { at });
            tab.edit(project, take, capture_at, errors, |frames| {
                if index < frames.len() {
                    frames.remove(index);
                }
            });
        });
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
        self.beside_replace(project, take, |tab, project| {
            let point = tab.capture_point(frame_count(project, take));
            let start = run.start;
            let capture_at = tab
                .capture_at
                .map(|_| point_after_resize(point, run.clone(), len));
            if tab.edit(project, take, capture_at, errors, |frames| {
                resize_run(frames, run, len);
            }) {
                tab.view = View::Frame(start + len.max(1) - 1);
                tab.follow = true;
            }
        });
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
        self.beside_replace(project, take, |tab, project| {
            let frames = frames_of(project, take);
            let point = tab.capture_point(frames.len());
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
            let capture_at = tab
                .capture_at
                .map(|_| point_after_move(point, run.clone(), gap));
            if tab.edit(project, take, capture_at, errors, |frames| {
                let numbers: Vec<u32> = frames.drain(run).collect();
                frames.splice(start..start, numbers);
            }) {
                tab.view = View::Frame(start + offset);
                tab.follow = true;
            }
        });
    }

    pub(super) fn undo(&mut self, project: &mut Project, take: TakeId, errors: &mut Vec<String>) {
        self.travel(project, take, false, errors);
    }

    pub(super) fn redo(&mut self, project: &mut Project, take: TakeId, errors: &mut Vec<String>) {
        self.travel(project, take, true, errors);
    }

    /// Redoes the last edit undone when going `forward`, or undoes the last
    /// one made. An edit that could not be saved stays to be tried again.
    fn travel(
        &mut self,
        project: &mut Project,
        take: TakeId,
        forward: bool,
        errors: &mut Vec<String>,
    ) {
        let Some(mut edit) = self.history.side(forward).pop() else {
            return;
        };
        self.beside_replace(project, take, |tab, project| {
            match tab.step(project, take, &mut edit, forward) {
                Ok(()) => tab.history.side(!forward).push(edit),
                Err(failed) => {
                    let error = failed.message();
                    errors.push(if forward {
                        t!("error-redo", error = error)
                    } else {
                        t!("error-undo", error = error)
                    });
                    if let Failed::Saving(_) = failed {
                        tab.history.side(forward).push(edit);
                    }
                }
            }
        });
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
    ) -> Result<(), Failed> {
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
                self.drawing.changed_to(to);
                return Ok(());
            }
            Edit::XSheet { before, after } => {
                let (from, to) = if forward {
                    (&**before, &**after)
                } else {
                    (&**after, &**before)
                };
                let shot = take.shot_id();
                if project.shot(shot).map(brick_project::Shot::xsheet) != Some(from) {
                    self.history = History::default();
                    return Err(Failed::OutOfDate);
                }
                project.set_xsheet(shot, to.clone()).map_err(saving)?;
                self.xsheet_changed(from, to);
                return Ok(());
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
        self.halt();
        project.restore_images(take, trashed).map_err(saving)?;
        *trashed = project.set_frames(take, frames).map_err(saving)?;
        self.history.order_version = project.take(take).map(brick_project::Take::order_version);
        self.capture_at = capture_at;
        self.view = if len == 0 {
            View::Live
        } else {
            View::Frame(at.min(len - 1))
        };
        self.follow = true;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::{Capture, Original};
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
        let mut tab = AnimationTab::default();
        let mut errors = Vec::new();
        let series = Some(super::super::series::Series { total: 5, taken: 1 });

        // An edit stops the captures under way (AT45).
        tab.series = series;
        tab.remove(&mut project, take, 1, &mut errors);
        assert!(tab.series.is_none());
        assert_eq!(frames_of(&project, take), [1, 3, 4]);
        // In the trash (P8).
        assert!(!image.exists() && !full.exists());

        tab.series = series;
        tab.undo(&mut project, take, &mut errors);
        assert!(tab.series.is_none());
        assert_eq!(frames_of(&project, take), [1, 2, 3, 4]);
        assert!(image.exists() && full.exists());
        // The viewer shows where the change was.
        assert_eq!(tab.view, View::Frame(1));

        tab.redo(&mut project, take, &mut errors);
        assert_eq!(frames_of(&project, take), [1, 3, 4]);
        assert!(!image.exists() && !full.exists());

        // Each undo puts back what the redo before it trashed.
        tab.undo(&mut project, take, &mut errors);
        assert_eq!(frames_of(&project, take), [1, 2, 3, 4]);
        assert!(image.exists() && full.exists());
        assert!(errors.is_empty(), "{errors:?}");
        // Nothing more to undo, and undoing again changes nothing.
        tab.undo(&mut project, take, &mut errors);
        assert_eq!(frames_of(&project, take), [1, 2, 3, 4]);
        assert!(errors.is_empty(), "{errors:?}");
    }

    #[test]
    fn undoing_a_capture_trashes_its_frame_and_redoing_brings_it_back() {
        let (_dir, mut project, take) = take_of(3);
        let mut tab = AnimationTab {
            take: take_key(&project, take),
            ..AnimationTab::default()
        };
        // The capture of frame 3, as the app records it once it is saved.
        tab.captured(
            &project,
            take,
            2,
            3,
            0,
            project.take(take).unwrap().order_version(),
        );
        let image = project.frame_path(take, 3, Preview::High);
        let mut errors = Vec::new();

        tab.undo(&mut project, take, &mut errors);
        assert_eq!(frames_of(&project, take), [1, 2]);
        assert!(!image.exists());
        tab.redo(&mut project, take, &mut errors);
        assert_eq!(frames_of(&project, take), [1, 2, 3]);
        assert!(image.exists());
        assert!(errors.is_empty(), "{errors:?}");
    }

    #[test]
    fn capture_history_stores_one_image_number_per_capture() {
        let (_dir, project, take) = take_of(1);
        let mut tab = AnimationTab {
            take: take_key(&project, take),
            ..Default::default()
        };
        for i in 0..10_000 {
            tab.captured(&project, take, i, (i + 1) as u32, i as u64, i as u64 + 1);
        }
        assert_eq!(tab.history.undo.len(), 10_000);
        for edit in &tab.history.undo {
            assert!(
                matches!(edit,Edit::Frames{before,after,..} if before.is_empty() && after.len()==1)
            );
        }
    }

    #[test]
    fn a_new_edit_drops_what_could_be_redone() {
        let (_dir, mut project, take) = take_of(3);
        let mut tab = AnimationTab::default();
        let mut errors = Vec::new();
        tab.remove(&mut project, take, 0, &mut errors);
        tab.undo(&mut project, take, &mut errors);
        tab.hold(&mut project, take, 2, &mut errors);
        tab.redo(&mut project, take, &mut errors);
        assert_eq!(frames_of(&project, take), [1, 2, 3, 3]);
        assert!(errors.is_empty(), "{errors:?}");
    }

    #[test]
    fn frames_changed_elsewhere_are_never_undone() {
        let (_dir, mut project, take) = take_of(3);
        let mut tab = AnimationTab::default();
        let mut errors = Vec::new();
        tab.remove(&mut project, take, 0, &mut errors);
        project.set_frames(take, vec![3, 2]).unwrap();
        tab.undo(&mut project, take, &mut errors);
        assert_eq!(frames_of(&project, take), [3, 2]);
        assert_eq!(errors.len(), 1);
        // The history no longer fits the take, so it is forgotten.
        assert!(tab.history.undo.is_empty() && tab.history.redo.is_empty());
    }

    #[test]
    fn removing_a_frame_keeps_the_next_capture_after_the_same_frame() {
        let (_dir, mut project, take) = take_of(4);
        // [1 2 | 3 4]
        let mut tab = AnimationTab {
            capture_at: Some(2),
            ..AnimationTab::default()
        };
        let mut errors = Vec::new();
        // [2 | 3 4]
        tab.remove(&mut project, take, 0, &mut errors);
        assert_eq!(tab.capture_point(3), 1);
        // A frame after the capture point leaves it be: [2 | 3]
        tab.remove(&mut project, take, 2, &mut errors);
        assert_eq!(tab.capture_point(2), 1);
        assert_eq!(frames_of(&project, take), [2, 3]);
        assert!(errors.is_empty(), "{errors:?}");
    }

    #[test]
    fn undo_and_redo_put_the_capture_point_back() {
        let (_dir, mut project, take) = take_of(5);
        // [1 2 3 | 4 5]
        let mut tab = AnimationTab {
            take: take_key(&project, take),
            capture_at: Some(3),
            ..AnimationTab::default()
        };
        let mut errors = Vec::new();
        let point =
            |tab: &AnimationTab, project: &Project| tab.capture_point(frame_count(project, take));

        // The frame last captured removed by mistake (AT39): [1 2 | 4 5]
        tab.remove(&mut project, take, 2, &mut errors);
        assert_eq!(point(&tab, &project), 2);
        // Undone, it is before the capture point again, so the next
        // capture still follows it: [1 2 3 | 4 5]
        tab.undo(&mut project, take, &mut errors);
        assert_eq!(point(&tab, &project), 3);
        tab.redo(&mut project, take, &mut errors);
        assert_eq!(point(&tab, &project), 2);
        tab.undo(&mut project, take, &mut errors);
        assert_eq!(point(&tab, &project), 3);

        // A capture there undone leaves the capture point where the frame
        // went in: [1 2 3 6 | 4 5], then [1 2 3 | 4 5]
        let previous = project.take(take).unwrap().order_version();
        let number = project.add_frame_now(take, 3, &capture(), None).unwrap();
        tab.captured(
            &project,
            take,
            3,
            number,
            previous,
            project.take(take).unwrap().order_version(),
        );
        assert_eq!(point(&tab, &project), 4);
        tab.undo(&mut project, take, &mut errors);
        assert_eq!(point(&tab, &project), 3);

        // A hold before it: [1 2 3 3 | 4 5], then [1 2 3 | 4 5]
        tab.hold(&mut project, take, 2, &mut errors);
        assert_eq!(point(&tab, &project), 4);
        tab.undo(&mut project, take, &mut errors);
        assert_eq!(point(&tab, &project), 3);

        // A frame moved past it: [2 3 | 4 5 1], then [1 2 3 | 4 5]
        tab.move_frame(&mut project, take, 0, 5, &mut errors);
        assert_eq!(point(&tab, &project), 2);
        tab.undo(&mut project, take, &mut errors);
        assert_eq!(frames_of(&project, take), [1, 2, 3, 4, 5]);
        assert_eq!(point(&tab, &project), 3);
        assert!(errors.is_empty(), "{errors:?}");
    }

    #[test]
    fn frames_move_with_their_holds_to_either_end() {
        let (_dir, mut project, take) = take_of(4);
        project.set_frames(take, vec![1, 1, 2, 3, 4]).unwrap();
        let mut tab = AnimationTab::default();
        let mut errors = Vec::new();
        // Its hold dragged into the gap after the last frame.
        tab.move_frame(&mut project, take, 1, 5, &mut errors);
        assert_eq!(frames_of(&project, take), [2, 3, 4, 1, 1]);
        // The viewer shows the frame moved where it landed.
        assert_eq!(tab.view, View::Frame(4));
        // And back to the start.
        tab.move_frame(&mut project, take, 3, 0, &mut errors);
        assert_eq!(frames_of(&project, take), [1, 1, 2, 3, 4]);
        assert_eq!(tab.view, View::Frame(0));
        // Never between another frame's holds: the gap after them instead.
        tab.move_frame(&mut project, take, 4, 1, &mut errors);
        assert_eq!(frames_of(&project, take), [1, 1, 4, 2, 3]);
        // Each move is undone on its own.
        tab.undo(&mut project, take, &mut errors);
        assert_eq!(frames_of(&project, take), [1, 1, 2, 3, 4]);
        assert!(errors.is_empty(), "{errors:?}");
    }

    #[test]
    fn a_hold_repeats_its_frame_before_the_capture_point() {
        let (_dir, mut project, take) = take_of(3);
        // [1 2 | 3]
        let mut tab = AnimationTab {
            capture_at: Some(2),
            ..AnimationTab::default()
        };
        let mut errors = Vec::new();
        tab.hold(&mut project, take, 0, &mut errors);
        // [1 1 2 | 3], the hold shown.
        assert_eq!(frames_of(&project, take), [1, 1, 2, 3]);
        assert_eq!(tab.capture_point(4), 3);
        assert_eq!(tab.view, View::Frame(1));
        // A hold shares its frame's image (AT10).
        let images = |project: &Project| {
            walk(project.root())
                .into_iter()
                .filter(|p| p.extension().is_some_and(|e| e == "jpg"))
                .count()
        };
        assert_eq!(images(&project), 3);
        tab.undo(&mut project, take, &mut errors);
        assert_eq!(frames_of(&project, take), [1, 2, 3]);
        assert_eq!(images(&project), 3);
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

    /// Generate reproducible edit histories. Keep a snapshot of every change
    /// and check both directions, including files restored from the trash.
    #[test]
    fn mixed_edits_are_reversible_and_survive_reopening() {
        for seed in 1..=16u32 {
            let (_dir, mut project, take) = take_of(4);
            let other = project.add_take(take.shot_id()).unwrap();
            project.add_frame_now(other, 0, &capture(), None).unwrap();
            let mut tab = AnimationTab {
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
                    0 if len > 0 => tab.remove(&mut project, take, index, &mut errors),
                    1 if len > 0 => tab.hold(&mut project, take, index, &mut errors),
                    2 if len > 0 => {
                        tab.move_frame(&mut project, take, index, pick(len + 1), &mut errors);
                    }
                    _ => {
                        let at = pick(len + 1);
                        let previous = project.take(take).unwrap().order_version();
                        let number = project.add_frame_now(take, at, &capture(), None).unwrap();
                        tab.captured(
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
                tab.undo(&mut project, take, &mut errors);
                check(&project, expected);
            }
            for expected in states.iter().skip(1) {
                tab.redo(&mut project, take, &mut errors);
                check(&project, expected);
            }
            assert!(errors.is_empty(), "seed {seed}: {errors:?}");
            let root = project.root().to_owned();
            drop(project);
            check(&Project::open(&root).unwrap(), states.last().unwrap());
        }
    }
}
