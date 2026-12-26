//! Capturing a frame again in its place (AT47).

use brick_project::holds::run_at;
use brick_project::{Project, TakeId};

use super::history::Edit;
use super::{Change, Editor, frame_count, take_key};

/// A frame being captured again in its place (AT47).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Replace {
    /// Where the frame and its holds start, which the capture point sits
    /// before.
    pub(super) at: usize,
    /// The frame's image, and how far its holds are replaced.
    replaces: Replaces,
    /// Where the capture point was, which it goes back to.
    pub(super) capture_before: Option<usize>,
    /// Whether its capture has been asked for, so it is not asked twice.
    taken: bool,
}

/// What a capture takes the place of, asked for along with it, so it is
/// known once the capture is saved whatever take is shown by then (AT47).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Replaces {
    /// The image of the frame and its holds.
    pub number: u32,
    /// How many frames show it before the capture point, when that splits
    /// the frame's holds (AT22). The ones after it are kept.
    pub split: Option<usize>,
}

/// How many of `frames` from `at` show the image there before `point`, when
/// that splits a frame's holds (AT22).
fn split_at(frames: &[u32], at: usize, point: usize) -> Option<usize> {
    let len = run_at(frames, at, point).end - at;
    (at + len == point && frames.get(point) == frames.get(at)).then_some(len)
}

impl Editor {
    /// The frame being replaced, one based, if one is (AT47).
    pub fn replacing_frame(&self) -> Option<usize> {
        self.replacing.map(|replace| replace.at + 1)
    }

    /// Whether the capture that replaces a frame has been asked for.
    pub fn replacement_asked(&self) -> bool {
        self.replacing.is_some_and(|replace| replace.taken)
    }

    /// Asks for the capture that replaces the frame picked: where it goes in
    /// the take, and what it takes the place of. `None` when no frame is
    /// being replaced, or it was asked for already (AT47).
    pub fn ask_replacement(&mut self) -> Option<(usize, Replaces)> {
        let replace = self.replacing.as_mut().filter(|r| !r.taken)?;
        replace.taken = true;
        Some((replace.at, replace.replaces))
    }

    /// Starts replacing the frame at `index`: the capture point goes before
    /// it and its holds, for live view to show (AT47). Returns whether it
    /// did.
    pub fn start_replace(&mut self, project: &Project, take: TakeId, index: usize) -> bool {
        self.cancel_replace();
        // One being captured is put in its place first.
        if self.replacing.is_some() {
            return false;
        }
        let Some(frames) = project.take(take).map(|t| t.frames().to_vec()) else {
            return false;
        };
        let point = self.capture_point(frames.len());
        let run = run_at(&frames, index, point);
        let Some(&number) = frames.get(run.start) else {
            return false;
        };
        self.replacing = Some(Replace {
            at: run.start,
            replaces: Replaces {
                number,
                split: split_at(&frames, run.start, point),
            },
            capture_before: self.capture_at,
            taken: false,
        });
        self.capture_at = Some(run.start);
        true
    }

    /// Stops replacing a frame whose capture has not been asked for, and
    /// puts the capture point back (AT47).
    pub fn cancel_replace(&mut self) {
        if let Some(replace) = self.replacing.filter(|r| !r.taken) {
            self.replacing = None;
            self.capture_at = replace.capture_before;
        }
    }

    /// Lets a replacement whose capture failed be taken again (AT47).
    pub fn retry_replace(&mut self) {
        if let Some(replace) = &mut self.replacing {
            replace.taken = false;
        }
    }

    /// Makes an edit with the capture point where it was before a frame is
    /// replaced, so the edit moves it and undoing the edit puts it back as
    /// usual, then goes on replacing the frame if it is still in its place,
    /// or its capture was asked for already (AT47).
    pub(super) fn beside_replace(
        &mut self,
        project: &mut Project,
        take: TakeId,
        edit: impl FnOnce(&mut Self, &mut Project) -> Change,
    ) -> Change {
        let Some(mut replace) = self.replacing.take() else {
            return edit(self, project);
        };
        self.capture_at = replace.capture_before;
        let change = edit(self, project);
        let frames = project.take(take).map_or(&[][..], |t| t.frames());
        let point = self.capture_point(frames.len());
        let there = frames.get(replace.at) == Some(&replace.replaces.number);
        // Its holds may have moved into its place.
        let in_place = there && run_at(frames, replace.at, point).start == replace.at;
        // One being captured is put in its place, if it has one, once saved.
        if !in_place && !replace.taken {
            return change;
        }
        replace.capture_before = self.capture_at;
        if there {
            replace.replaces.split = split_at(frames, replace.at, point);
        }
        self.replacing = Some(replace);
        if in_place {
            self.capture_at = Some(replace.at);
        }
        change
    }

    /// Stops replacing a frame that is no longer where it was, as after an
    /// edit made elsewhere (AT47).
    pub fn check_replace(&mut self, project: &Project, take: TakeId) {
        let Some(replace) = self.replacing else {
            return;
        };
        let frames = project.take(take).map_or(&[][..], |t| t.frames());
        let in_place = frames.get(replace.at) == Some(&replace.replaces.number)
            && self.capture_at == Some(replace.at);
        if !replace.taken && !in_place {
            self.replacing = None;
            if self.capture_at == Some(replace.at) {
                self.capture_at = replace.capture_before;
            }
        }
    }

    /// Puts frame `number`, captured into `take` at `at` to replace the
    /// frame `replaces` and its holds just after it, up to the capture point
    /// that splits them (AT22), in their place, as one change that can be
    /// undone, and puts the capture point back (AT47). A frame no longer
    /// there to replace leaves the capture as a new frame. Returns whether
    /// `take` is the one edited.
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
    ) -> bool {
        let ours = self.take == take_key(project, take);
        let Some(frames) = project.take(take).map(|t| t.frames().to_vec()) else {
            return false;
        };
        let old = replaces.number;
        // Edits since it was asked for may have changed how far its holds
        // go, which is lost if another take was shown meanwhile.
        let split = match self.replacing {
            Some(r) if ours && r.taken && r.at == at && r.replaces.number == old => {
                r.replaces.split
            }
            _ => replaces.split,
        };
        let held = frames.get(at + 1..).map_or(0, |rest| {
            rest.iter()
                .take(split.unwrap_or(usize::MAX))
                .take_while(|&&n| n == old)
                .count()
        });
        if frames.get(at) != Some(&number) || held == 0 {
            if ours {
                self.replacing = None;
            }
            return self.captured(project, take, at, number, previous, version);
        }
        let mut after = frames;
        after.splice(at..at + 1 + held, std::iter::repeat_n(number, held));
        let trashed = match project.set_frames(take, after) {
            Ok(trashed) => trashed,
            Err(e) => {
                errors.push(t!("error-replace-frame", error = e.to_string()));
                if ours {
                    self.replacing = None;
                }
                return self.captured(project, take, at, number, previous, version);
            }
        };
        if !ours {
            return false;
        }
        let capture_at = self
            .replacing
            .take()
            .map_or(self.capture_at, |replace| replace.capture_before);
        self.history.order_changed(previous, version);
        self.history.order_version = project.take(take).map(brick_project::Take::order_version);
        self.history.push(Edit::Frames {
            at,
            before: vec![old; held],
            after: vec![number; held],
            capture_before: capture_at,
            capture_after: capture_at,
            trashed,
        });
        self.capture_at = capture_at;
        self.clamp(frame_count(project, take));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use brick_camera::{Capture, Original};
    use brick_project::FrameRate;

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

    /// A take of frames 1 to 4, frame 2 held three frames, active, shown
    /// on the editor.
    fn take() -> (tempfile::TempDir, Project, TakeId, Editor) {
        let dir = tempfile::tempdir().unwrap();
        let mut project =
            Project::create(&dir.path().join("Film"), "Film", FrameRate::default()).unwrap();
        let scene = project.add_scene("Scene").unwrap();
        let shot = project.add_shot(scene, "Shot").unwrap();
        let take = project.add_take(shot).unwrap();
        for at in 0..4 {
            project.add_frame_now(take, at, &capture(), None).unwrap();
        }
        project.set_frames(take, vec![1, 2, 2, 2, 3, 4]).unwrap();
        project.set_active(Some(take)).unwrap();
        let editor = Editor::new(take_key(&project, take));
        (dir, project, take, editor)
    }

    fn frames(project: &Project, take: TakeId) -> Vec<u32> {
        project.take(take).unwrap().frames().to_vec()
    }

    /// Asks for the capture that replaces the frame picked, as the capture
    /// button does.
    fn request(editor: &mut Editor) -> (usize, Replaces) {
        let replace = editor.replacing.as_mut().unwrap();
        replace.taken = true;
        (replace.at, replace.replaces)
    }

    /// Saves a capture asked for at `at`: it goes in before the frame it
    /// replaces, then takes its place.
    fn save(
        editor: &mut Editor,
        project: &mut Project,
        take: TakeId,
        at: usize,
        replaces: Replaces,
    ) -> Vec<String> {
        let previous = project.take(take).unwrap().order_version();
        let number = project.add_frame_now(take, at, &capture(), None).unwrap();
        let version = project.take(take).unwrap().order_version();
        let mut errors = Vec::new();
        editor.replaced(
            project,
            take,
            at,
            number,
            replaces,
            previous,
            version,
            &mut errors,
        );
        errors
    }

    #[test]
    fn replacing_a_frame_keeps_its_holds_and_undoes_as_one() {
        let (_dir, mut project, take, mut editor) = take();
        // A hold of frame 2 is picked: the capture point goes before it all.
        editor.start_replace(&project, take, 2);
        assert_eq!(editor.capture_at, Some(1));
        assert_eq!(editor.replacing_frame(), Some(2));

        let (at, replaces) = request(&mut editor);
        let mut errors = save(&mut editor, &mut project, take, at, replaces);
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(frames(&project, take), [1, 5, 5, 5, 3, 4]);
        assert_eq!(editor.capture_at, None, "the capture point goes back");
        assert!(editor.replacing.is_none());

        editor.undo(&mut project, take, &mut errors);
        assert_eq!(frames(&project, take), [1, 2, 2, 2, 3, 4]);
        editor.redo(&mut project, take, &mut errors);
        assert_eq!(frames(&project, take), [1, 5, 5, 5, 3, 4]);
        assert!(errors.is_empty(), "{errors:?}");
    }

    #[test]
    fn canceling_puts_the_capture_point_back() {
        let (_dir, project, take, mut editor) = take();
        editor.capture_at = Some(4);
        editor.start_replace(&project, take, 0);
        assert_eq!(editor.capture_at, Some(0));
        editor.cancel_replace();
        assert_eq!(editor.capture_at, Some(4));
        assert!(editor.replacing.is_none());
    }

    #[test]
    fn a_frame_moved_away_is_no_longer_replaced() {
        let (_dir, mut project, take, mut editor) = take();
        editor.start_replace(&project, take, 4);
        project.set_frames(take, vec![1, 2, 2, 2, 4]).unwrap();
        editor.check_replace(&project, take);
        assert!(editor.replacing.is_none());
        assert_eq!(editor.capture_at, None);
    }

    #[test]
    fn undoing_another_edit_goes_on_replacing_the_frame() {
        let (_dir, mut project, take, mut editor) = take();
        let mut errors = Vec::new();
        editor.start_replace(&project, take, 0);
        editor.remove(&mut project, take, 5, &mut errors);
        for redo in [false, true] {
            if redo {
                editor.redo(&mut project, take, &mut errors);
            } else {
                editor.undo(&mut project, take, &mut errors);
            }
            editor.check_replace(&project, take);
            assert_eq!(editor.replacing_frame(), Some(1), "redo: {redo}");
            assert_eq!(editor.capture_at, Some(0));
        }
        editor.cancel_replace();
        assert_eq!(editor.capture_at, None);
        assert!(errors.is_empty(), "{errors:?}");
    }

    /// Where the next capture goes.
    fn point(editor: &Editor, project: &Project, take: TakeId) -> usize {
        editor.capture_point(frames(project, take).len())
    }

    #[test]
    fn an_edit_that_leaves_the_frame_in_place_goes_on_replacing_it() {
        let (_dir, mut project, take, mut editor) = take();
        let mut errors = Vec::new();
        // [1 2 2 2 3 | 4], then frame 2 replaced and frame 3 removed.
        editor.capture_at = Some(5);
        editor.start_replace(&project, take, 1);
        editor.remove(&mut project, take, 4, &mut errors);
        assert_eq!(frames(&project, take), [1, 2, 2, 2, 4]);
        assert_eq!(editor.replacing_frame(), Some(2));
        assert_eq!(editor.capture_at, Some(1));
        // A hold more of the frame itself is kept too.
        editor.hold(&mut project, take, 1, &mut errors);
        assert_eq!(frames(&project, take), [1, 2, 2, 2, 2, 4]);
        assert_eq!(editor.replacing_frame(), Some(2));
        // Canceled, the capture point follows the same frame as before.
        editor.cancel_replace();
        assert_eq!(point(&editor, &project, take), 5);

        // Undone, each is back with the capture point.
        editor.undo(&mut project, take, &mut errors);
        assert_eq!(point(&editor, &project, take), 4);
        editor.undo(&mut project, take, &mut errors);
        assert_eq!(frames(&project, take), [1, 2, 2, 2, 3, 4]);
        assert_eq!(point(&editor, &project, take), 5);
        assert!(errors.is_empty(), "{errors:?}");
    }

    #[test]
    fn an_edit_that_moves_the_frame_stops_replacing_it() {
        type Make = fn(&mut Editor, &mut Project, TakeId, &mut Vec<String>) -> Change;
        // Where the capture point is after each, from the end of the take.
        let changes: [(Make, &[u32]); 4] = [
            (|t, p, k, e| t.remove(p, k, 0, e), &[2, 2, 2, 3, 4]),
            (|t, p, k, e| t.hold(p, k, 0, e), &[1, 1, 2, 2, 2, 3, 4]),
            (
                |t, p, k, e| t.move_frame(p, k, 1, 6, e),
                &[1, 3, 4, 2, 2, 2],
            ),
            (
                |t, p, k, e| t.move_frame(p, k, 4, 0, e),
                &[3, 1, 2, 2, 2, 4],
            ),
        ];
        for (change, expected) in changes {
            let (_dir, mut project, take, mut editor) = take();
            let mut errors = Vec::new();
            editor.start_replace(&project, take, 1);
            change(&mut editor, &mut project, take, &mut errors);
            assert_eq!(frames(&project, take), expected);
            assert!(editor.replacing.is_none(), "{expected:?}");
            assert_eq!(point(&editor, &project, take), expected.len());
            editor.undo(&mut project, take, &mut errors);
            assert_eq!(frames(&project, take), [1, 2, 2, 2, 3, 4]);
            assert_eq!(point(&editor, &project, take), 6);
            assert!(errors.is_empty(), "{errors:?}");
        }
    }

    /// AT22: the capture point splits a frame's holds, and only the side
    /// picked is replaced, whichever of its frames is picked.
    #[test]
    fn replacing_one_side_of_a_split_hold_keeps_the_other() {
        let left = [1, 5, 5, 2, 3, 4];
        let right = [1, 2, 2, 5, 3, 4];
        for (index, expected) in [(1, left), (2, left), (3, right)] {
            let (_dir, mut project, take, mut editor) = take();
            let image = project.full_path(take, 2).unwrap();
            editor.capture_at = Some(3);
            editor.start_replace(&project, take, index);
            let (at, replaces) = request(&mut editor);
            let mut errors = save(&mut editor, &mut project, take, at, replaces);
            assert_eq!(frames(&project, take), expected, "picked {index}");
            assert_eq!(editor.capture_at, Some(3));
            assert!(image.exists(), "the other side still shows it");

            editor.undo(&mut project, take, &mut errors);
            assert_eq!(frames(&project, take), [1, 2, 2, 2, 3, 4]);
            assert_eq!(editor.capture_at, Some(3));
            editor.redo(&mut project, take, &mut errors);
            assert_eq!(frames(&project, take), expected);
            assert_eq!(editor.capture_at, Some(3));
            assert!(image.exists());
            assert!(errors.is_empty(), "{errors:?}");
        }
    }

    /// The editor forgets what it was replacing when another take is shown, so
    /// the capture itself knows how far to replace.
    #[test]
    fn a_split_hold_is_kept_when_another_take_is_shown_before_the_save() {
        let (_dir, mut project, take, mut editor) = take();
        let other = project.add_take(take.shot_id()).unwrap();
        editor.capture_at = Some(3);
        editor.start_replace(&project, take, 1);
        let (at, replaces) = request(&mut editor);
        editor = Editor::new(take_key(&project, other));
        let errors = save(&mut editor, &mut project, take, at, replaces);
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(frames(&project, take), [1, 5, 5, 2, 3, 4]);
        assert!(project.full_path(take, 2).unwrap().exists());
    }

    /// Edits beside the frame, before its capture is asked for or while it
    /// is taken, change how many of its holds are before the capture point.
    #[test]
    fn edits_move_how_far_a_hold_is_replaced() {
        type Make = fn(&mut Editor, &mut Project, TakeId, &mut Vec<String>) -> Change;
        // Where the capture point is, the edit, the frames after both, and
        // where the capture point is then.
        type Case = (Option<usize>, Make, &'static [u32], Option<usize>);
        let changes: [Case; 6] = [
            // A hold on each side of the capture point removed.
            (
                Some(3),
                |t, p, k, e| t.remove(p, k, 2, e),
                &[1, 5, 2, 3, 4],
                Some(2),
            ),
            (
                Some(3),
                |t, p, k, e| t.remove(p, k, 3, e),
                &[1, 5, 5, 3, 4],
                Some(3),
            ),
            // One added at the end of them all.
            (
                Some(3),
                |t, p, k, e| t.hold(p, k, 1, e),
                &[1, 5, 5, 2, 2, 3, 4],
                Some(3),
            ),
            // Another frame removed.
            (
                Some(3),
                |t, p, k, e| t.remove(p, k, 5, e),
                &[1, 5, 5, 2, 3],
                Some(3),
            ),
            // Not split, all of them are replaced.
            (
                None,
                |t, p, k, e| t.hold(p, k, 1, e),
                &[1, 5, 5, 5, 5, 3, 4],
                None,
            ),
            (
                None,
                |t, p, k, e| t.remove(p, k, 2, e),
                &[1, 5, 5, 3, 4],
                None,
            ),
        ];
        for (case, (split, change, expected, point)) in changes.into_iter().enumerate() {
            for asked_first in [false, true] {
                let (_dir, mut project, take, mut editor) = take();
                let mut errors = Vec::new();
                editor.capture_at = split;
                editor.start_replace(&project, take, 1);
                let (at, replaces) = if asked_first {
                    let asked = request(&mut editor);
                    change(&mut editor, &mut project, take, &mut errors);
                    asked
                } else {
                    change(&mut editor, &mut project, take, &mut errors);
                    request(&mut editor)
                };
                errors.extend(save(&mut editor, &mut project, take, at, replaces));
                let what = format!("case {case}, asked first: {asked_first}");
                assert_eq!(frames(&project, take), expected, "{what}");
                assert_eq!(editor.capture_at, point, "{what}");
                assert!(errors.is_empty(), "{what}: {errors:?}");
            }
        }
    }

    /// A frame captured before the replacement was asked for, and saved
    /// after, moves the frame replaced along (AT13).
    #[test]
    fn an_earlier_capture_saved_meanwhile_keeps_a_hold_split() {
        // Before the frame, between its holds, or at the end of the take.
        let cases = [
            (0, 1, [5, 1, 6, 6, 2, 3, 4]),
            (3, 1, [1, 6, 6, 5, 2, 3, 4]),
            (3, 3, [1, 2, 2, 5, 6, 3, 4]),
            (6, 1, [1, 6, 6, 2, 3, 4, 5]),
            (6, 3, [1, 2, 2, 6, 3, 4, 5]),
        ];
        for ((earlier, index, expected), asked_first) in cases
            .into_iter()
            .flat_map(|case| [(case, false), (case, true)])
        {
            let (_dir, mut project, take, mut editor) = take();
            editor.capture_at = Some(3);
            editor.start_replace(&project, take, index);
            if asked_first {
                request(&mut editor);
            }
            let previous = project.take(take).unwrap().order_version();
            project
                .add_frame_now(take, earlier, &capture(), None)
                .unwrap();
            let version = project.take(take).unwrap().order_version();
            editor.captured(&project, take, earlier, 5, previous, version);
            editor.check_replace(&project, take);
            let (at, replaces) = request(&mut editor);
            let errors = save(&mut editor, &mut project, take, at, replaces);
            assert_eq!(frames(&project, take), expected);
            assert!(errors.is_empty(), "{errors:?}");
        }
    }

    #[test]
    fn a_frame_removed_while_its_capture_is_taken_leaves_a_new_frame() {
        let (_dir, mut project, take, mut editor) = take();
        let mut errors = Vec::new();
        editor.capture_at = Some(3);
        editor.start_replace(&project, take, 4);
        let (at, replaces) = request(&mut editor);
        editor.remove(&mut project, take, 4, &mut errors);
        errors.extend(save(&mut editor, &mut project, take, at, replaces));
        assert_eq!(frames(&project, take), [1, 2, 2, 2, 5, 4]);
        assert!(editor.replacing.is_none());
        assert!(errors.is_empty(), "{errors:?}");
    }
}
