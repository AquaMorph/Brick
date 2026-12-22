//! Capturing a frame again in its place (AT47).

use brick_project::{Project, TakeId};

use super::edit::Edit;
use super::{AnimationTab, View, take_key};

/// A frame being captured again in its place (AT47).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Replace {
    /// Where the frame and its holds start, which the capture point sits
    /// before.
    pub(super) at: usize,
    /// The frame's image.
    pub(super) number: u32,
    /// Where the capture point was, which it goes back to.
    pub(super) capture_before: Option<usize>,
    /// Whether its capture has been asked for, so it is not asked twice.
    pub(super) taken: bool,
}

impl AnimationTab {
    /// The frame being replaced, one based, if one is (AT47).
    pub(super) fn replacing_frame(&self) -> Option<usize> {
        self.replacing.map(|replace| replace.at + 1)
    }

    /// Starts replacing the frame at `index`: the capture point goes before
    /// it and its holds, and live view shows (AT47).
    pub(super) fn start_replace(&mut self, project: &Project, take: TakeId, index: usize) {
        self.cancel_replace();
        // One being captured is put in its place first.
        if self.replacing.is_some() {
            return;
        }
        let Some(frames) = project.take(take).map(|t| t.frames().to_vec()) else {
            return;
        };
        let point = self.capture_point(frames.len());
        let run = super::edit::run_at(&frames, index, point);
        let Some(&number) = frames.get(run.start) else {
            return;
        };
        self.halt();
        self.countdown = None;
        self.series = None;
        self.replacing = Some(Replace {
            at: run.start,
            number,
            capture_before: self.capture_at,
            taken: false,
        });
        self.capture_at = Some(run.start);
        self.view = View::Live;
        self.follow = true;
    }

    /// Stops replacing a frame whose capture has not been asked for, and
    /// puts the capture point back (AT47).
    pub(super) fn cancel_replace(&mut self) {
        if let Some(replace) = self.replacing.filter(|r| !r.taken) {
            self.replacing = None;
            self.capture_at = replace.capture_before;
        }
    }

    /// Lets a replacement whose capture failed be taken again (AT47).
    pub(super) fn retry_replace(&mut self) {
        if let Some(replace) = &mut self.replacing {
            replace.taken = false;
        }
    }

    /// Makes an edit with the capture point where it was before a frame is
    /// replaced, so the edit moves it and undoing the edit puts it back as
    /// usual, then goes on replacing the frame if it is still in its place
    /// (AT47).
    pub(super) fn beside_replace(
        &mut self,
        project: &mut Project,
        take: TakeId,
        edit: impl FnOnce(&mut Self, &mut Project),
    ) {
        let Some(replace) = self.replacing.take_if(|replace| !replace.taken) else {
            return edit(self, project);
        };
        self.capture_at = replace.capture_before;
        edit(self, project);
        let frames = project.take(take).map_or(&[][..], |t| t.frames());
        let point = self.capture_point(frames.len());
        // Its holds may have moved into its place.
        if frames.get(replace.at) == Some(&replace.number)
            && super::edit::run_at(frames, replace.at, point).start == replace.at
        {
            self.replacing = Some(Replace {
                capture_before: self.capture_at,
                ..replace
            });
            self.capture_at = Some(replace.at);
        }
    }

    /// Stops replacing a frame that is no longer where it was, as after an
    /// edit made elsewhere (AT47).
    pub(super) fn check_replace(&mut self, project: &Project, take: TakeId) {
        let Some(replace) = self.replacing else {
            return;
        };
        let frames = project.take(take).map_or(&[][..], |t| t.frames());
        let in_place =
            frames.get(replace.at) == Some(&replace.number) && self.capture_at == Some(replace.at);
        if !replace.taken && !in_place {
            self.replacing = None;
            if self.capture_at == Some(replace.at) {
                self.capture_at = replace.capture_before;
            }
        }
    }

    /// Puts frame `number`, captured into `take` at `at` to replace frame
    /// `old` and its holds just after it, in their place, as one change
    /// that can be undone, and puts the capture point back (AT47). A frame
    /// no longer there to replace leaves the capture as a new frame.
    #[allow(clippy::too_many_arguments)]
    pub fn replaced(
        &mut self,
        project: &mut Project,
        take: TakeId,
        at: usize,
        number: u32,
        old: u32,
        previous: u64,
        version: u64,
        errors: &mut Vec<String>,
    ) {
        let ours = self.take == take_key(project, take);
        let Some(frames) = project.take(take).map(|t| t.frames().to_vec()) else {
            return;
        };
        let held = frames
            .get(at + 1..)
            .map_or(0, |rest| rest.iter().take_while(|&&n| n == old).count());
        if frames.get(at) != Some(&number) || held == 0 {
            if ours {
                self.replacing = None;
            }
            self.captured(project, take, at, number, previous, version);
            return;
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
                self.captured(project, take, at, number, previous, version);
                return;
            }
        };
        if !ours {
            return;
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
        self.clamp(project, take);
        self.view = View::Live;
        self.follow = true;
        self.landing.land(number);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::{Capture, Original};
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
    /// on the tab.
    fn take() -> (tempfile::TempDir, Project, TakeId, AnimationTab) {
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
        let mut tab = AnimationTab::default();
        tab.reset(take_key(&project, take));
        (dir, project, take, tab)
    }

    fn frames(project: &Project, take: TakeId) -> Vec<u32> {
        project.take(take).unwrap().frames().to_vec()
    }

    #[test]
    fn replacing_a_frame_keeps_its_holds_and_undoes_as_one() {
        let (_dir, mut project, take, mut tab) = take();
        // A hold of frame 2 is picked: the capture point goes before it all.
        tab.start_replace(&project, take, 2);
        assert_eq!(tab.capture_at, Some(1));
        assert_eq!(tab.capture_index(&project), Some(1));
        assert_eq!(tab.replacing_frame(), Some(2));

        // The capture goes in before it, then takes its place.
        let previous = project.take(take).unwrap().order_version();
        project.add_frame_now(take, 1, &capture(), None).unwrap();
        let version = project.take(take).unwrap().order_version();
        tab.replacing.as_mut().unwrap().taken = true;
        let mut errors = Vec::new();
        tab.replaced(&mut project, take, 1, 5, 2, previous, version, &mut errors);
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(frames(&project, take), [1, 5, 5, 5, 3, 4]);
        assert_eq!(tab.capture_at, None, "the capture point goes back");
        assert!(tab.replacing.is_none());

        tab.undo(&mut project, take, &mut errors);
        assert_eq!(frames(&project, take), [1, 2, 2, 2, 3, 4]);
        tab.redo(&mut project, take, &mut errors);
        assert_eq!(frames(&project, take), [1, 5, 5, 5, 3, 4]);
        assert!(errors.is_empty(), "{errors:?}");
    }

    #[test]
    fn canceling_puts_the_capture_point_back() {
        let (_dir, project, take, mut tab) = take();
        tab.capture_at = Some(4);
        tab.start_replace(&project, take, 0);
        assert_eq!(tab.capture_at, Some(0));
        tab.cancel_replace();
        assert_eq!(tab.capture_at, Some(4));
        assert!(tab.replacing.is_none());
    }

    #[test]
    fn a_frame_moved_away_is_no_longer_replaced() {
        let (_dir, mut project, take, mut tab) = take();
        tab.start_replace(&project, take, 4);
        project.set_frames(take, vec![1, 2, 2, 2, 4]).unwrap();
        tab.check_replace(&project, take);
        assert!(tab.replacing.is_none());
        assert_eq!(tab.capture_at, None);
    }

    #[test]
    fn undoing_another_edit_goes_on_replacing_the_frame() {
        let (_dir, mut project, take, mut tab) = take();
        let mut errors = Vec::new();
        tab.start_replace(&project, take, 0);
        tab.remove(&mut project, take, 5, &mut errors);
        for redo in [false, true] {
            if redo {
                tab.redo(&mut project, take, &mut errors);
            } else {
                tab.undo(&mut project, take, &mut errors);
            }
            tab.check_replace(&project, take);
            assert_eq!(tab.replacing_frame(), Some(1), "redo: {redo}");
            assert_eq!(tab.capture_at, Some(0));
        }
        tab.cancel_replace();
        assert_eq!(tab.capture_at, None);
        assert!(errors.is_empty(), "{errors:?}");
    }

    /// Where the next capture goes.
    fn point(tab: &AnimationTab, project: &Project, take: TakeId) -> usize {
        tab.capture_point(frames(project, take).len())
    }

    #[test]
    fn an_edit_that_leaves_the_frame_in_place_goes_on_replacing_it() {
        let (_dir, mut project, take, mut tab) = take();
        let mut errors = Vec::new();
        // [1 2 2 2 3 | 4], then frame 2 replaced and frame 3 removed.
        tab.capture_at = Some(5);
        tab.start_replace(&project, take, 1);
        tab.remove(&mut project, take, 4, &mut errors);
        assert_eq!(frames(&project, take), [1, 2, 2, 2, 4]);
        assert_eq!(tab.replacing_frame(), Some(2));
        assert_eq!(tab.capture_at, Some(1));
        // A hold more of the frame itself is kept too.
        tab.hold(&mut project, take, 1, &mut errors);
        assert_eq!(frames(&project, take), [1, 2, 2, 2, 2, 4]);
        assert_eq!(tab.replacing_frame(), Some(2));
        // Canceled, the capture point follows the same frame as before.
        tab.cancel_replace();
        assert_eq!(point(&tab, &project, take), 5);

        // Undone, each is back with the capture point.
        tab.undo(&mut project, take, &mut errors);
        assert_eq!(point(&tab, &project, take), 4);
        tab.undo(&mut project, take, &mut errors);
        assert_eq!(frames(&project, take), [1, 2, 2, 2, 3, 4]);
        assert_eq!(point(&tab, &project, take), 5);
        assert!(errors.is_empty(), "{errors:?}");
    }

    #[test]
    fn an_edit_that_moves_the_frame_stops_replacing_it() {
        type Change = fn(&mut AnimationTab, &mut Project, TakeId, &mut Vec<String>);
        // Where the capture point is after each, from the end of the take.
        let changes: [(Change, &[u32]); 4] = [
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
            let (_dir, mut project, take, mut tab) = take();
            let mut errors = Vec::new();
            tab.start_replace(&project, take, 1);
            change(&mut tab, &mut project, take, &mut errors);
            assert_eq!(frames(&project, take), expected);
            assert!(tab.replacing.is_none(), "{expected:?}");
            assert_eq!(point(&tab, &project, take), expected.len());
            tab.undo(&mut project, take, &mut errors);
            assert_eq!(frames(&project, take), [1, 2, 2, 2, 3, 4]);
            assert_eq!(point(&tab, &project, take), 6);
            assert!(errors.is_empty(), "{errors:?}");
        }
    }
}
