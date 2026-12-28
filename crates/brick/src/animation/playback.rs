//! Playback: which frames play, decoding them as they play, and timing them
//! by the clock (AT1, AT3-AT7, AT19).

use std::collections::HashSet;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui;

use crate::camera::Cameras;
use brick_audio::Clock;
use brick_project::{Preview, Project, TakeId};

use super::frame_cache::{FrameCache, FrameKey};
use super::{AnimationTab, Shown, View};

/// How far ahead of the frame playing frames are decoded, so a frame that
/// takes longer to decode does not hold playback up (AT6).
const AHEAD: Duration = Duration::from_secs(2);

/// The fewest and most frames decoded ahead, whatever the frame rate. The
/// most keeps the memory they take in check at high frame rates.
const FEWEST_AHEAD: usize = 8;
const MOST_AHEAD: usize = 60;

/// How many frames ahead of the one playing are decoded at `fps`.
fn frames_ahead(fps: u32) -> usize {
    ((AHEAD.as_secs_f64() * f64::from(fps)).ceil() as usize).clamp(FEWEST_AHEAD, MOST_AHEAD)
}

/// How much of the playback is decoded before it starts: frames decode many
/// times faster than they play, so the rest are decoded long before they
/// are due, and playback starts at once (AT6).
const START: Duration = Duration::from_millis(250);

/// How many frames are decoded before playback starts at `fps`.
pub(super) fn frames_to_start(fps: u32) -> usize {
    ((START.as_secs_f64() * f64::from(fps)).ceil() as usize).max(2)
}

/// Frames playing back, or being decoded so they can (AT6).
pub(super) struct Playback {
    /// Image numbers in playback order, holds included.
    pub(super) frames: Vec<u32>,
    /// Where each of `frames` is read from.
    paths: Vec<PathBuf>,
    /// Timeline position of the first frame.
    pub(super) first: usize,
    pub(super) preview: Preview,
    /// The preview played before high resolution playback was toggled
    /// while playing, whose frames already decoded stand in for those of
    /// `preview` until they are decoded, so playback goes on (AT5).
    fallback: Option<Preview>,
    /// What plays after the captured frames.
    pub(super) end: End,
    /// Whether playback ends at the capture point, where live view or a
    /// black frame can play after the captured frames.
    at_point: bool,
    /// Whether it was to end on black when `end` was picked (AT7).
    end_black: bool,
    /// The last frames playback was limited to when `frames` were picked
    /// (AT7).
    limit: Option<usize>,
    /// The frame shown before the limit changed while playing, kept in the
    /// viewer until one of `frames` is shown (AT7).
    pub(super) held: Option<FrameKey>,
    /// When the first frame was shown, or would have been had playback not
    /// waited since for frames to decode. `None` while it waits.
    pub(super) started: Option<Clock>,
    /// The playback position playback starts, or goes on, from once the
    /// frames ahead of it are decoded.
    at: usize,
    /// The playback position last shown, kept in the viewer while playback
    /// waits part way.
    pub(super) shown: Option<usize>,
    /// How many frames ahead of the one playing are decoded.
    ahead: usize,
    /// How many frames are decoded before playback starts.
    start: usize,
    /// The playback position the frames decoded were last chosen for.
    decoding_for: Option<(usize, bool)>,
}

impl Playback {
    fn new(
        frames: Vec<u32>,
        paths: Vec<PathBuf>,
        first: usize,
        preview: Preview,
        end: End,
        fps: u32,
    ) -> Self {
        Self {
            frames,
            paths,
            first,
            preview,
            fallback: None,
            end,
            at_point: false,
            end_black: false,
            limit: None,
            held: None,
            started: None,
            at: 0,
            shown: None,
            ahead: frames_ahead(fps),
            start: frames_to_start(fps),
            decoding_for: None,
        }
    }

    /// How many frames play, the live view or black frame after the
    /// captured ones included.
    pub(super) fn len(&self) -> usize {
        self.frames.len() + usize::from(self.end != End::Nothing)
    }

    fn key(&self, index: usize) -> FrameKey {
        FrameKey::play(self.frames[index], self.preview)
    }

    /// The frame at `index` to show: in `preview` once it is decoded,
    /// otherwise in the preview played before, when that one is (AT5).
    pub(super) fn shown_key(&self, cache: &FrameCache, index: usize) -> FrameKey {
        let key = self.key(index);
        if cache.is_done(&key) {
            return key;
        }
        self.fallback
            .map(|preview| FrameKey::play(self.frames[index], preview))
            .filter(|old| cache.ready(old).is_some())
            .unwrap_or(key)
    }

    /// Plays on from the frame playing with the frames of `preview`, read
    /// from `paths`, the frames already decoded standing in for them until
    /// they are decoded (AT5).
    pub(super) fn switch_preview(&mut self, preview: Preview, paths: Vec<PathBuf>) {
        if preview == self.preview {
            return;
        }
        self.fallback = Some(self.preview);
        self.preview = preview;
        self.paths = paths;
        self.decoding_for = None;
    }

    /// The playback positions of captured frames decoded while the one at
    /// `at` plays: it and those after it, the most urgent first, from the
    /// start again when `looping`.
    fn window(&self, at: usize, looping: bool) -> Vec<usize> {
        let len = self.len();
        (at..at + self.ahead.min(len))
            .map_while(|i| match looping {
                true => Some(i % len),
                false => (i < len).then_some(i),
            })
            .filter(|i| *i < self.frames.len())
            .collect()
    }

    /// The frames playback waits for before it starts, or goes on, as how
    /// many of them are decoded and how many there are: its first frames
    /// to start, and every frame ahead to go on after waiting part way, so
    /// it does not have to wait again straight away.
    pub(super) fn waiting_for(&self, cache: &FrameCache, looping: bool) -> (usize, usize) {
        let mut window = self.window(self.at, looping);
        if self.shown.is_none() {
            window.truncate(self.start);
        }
        let done = window
            .iter()
            .filter(|i| cache.is_done(&self.shown_key(cache, **i)))
            .count();
        (done, window.len())
    }

    /// Decodes the frames ahead of the position `at`, nearest first, and
    /// frees the others, keeping the frame last shown or held.
    fn decode_ahead(&mut self, cache: &mut FrameCache, at: usize, looping: bool) {
        if self.decoding_for == Some((at, looping)) {
            return;
        }
        self.decoding_for = Some((at, looping));
        let window = self.window(at, looping);
        // The frames of the preview played before are let go once those
        // ahead are decoded in the new one.
        if window.iter().all(|i| cache.is_done(&self.key(*i))) {
            self.fallback = None;
        }
        let keep: HashSet<FrameKey> = window
            .iter()
            .chain(self.shown.iter().filter(|i| **i < self.frames.len()))
            .flat_map(|i| {
                let number = self.frames[*i];
                std::iter::once(self.preview)
                    .chain(self.fallback)
                    .map(move |preview| FrameKey::play(number, preview))
            })
            .chain(self.held)
            .collect();
        cache.retain_playback(&keep);
        cache.request_all(
            window
                .into_iter()
                .map(|i| (self.key(i), self.paths[i].clone())),
        );
    }
}

/// Moves a clock on so it reads `position` frames at `fps` now, rounding
/// up so the frame at `position` is the one shown.
fn started_at(now: Instant, position: usize, fps: u32) -> Clock {
    let nanos = (position as u128 * 1_000_000_000).div_ceil(u128::from(fps.max(1)));
    Clock::back(now, Duration::from_nanos(nanos as u64))
}

/// Moves a clock that reads `elapsed` to the frame at `position`, as far
/// into it as it was into its own frame, so the frame playing is shown no
/// longer than it would have been.
fn moved_to(now: Instant, elapsed: Duration, position: usize, fps: u32) -> Clock {
    let frame = Duration::from_secs(1) / fps.max(1);
    let into = frame.saturating_sub(until_next(elapsed, fps));
    started_at(now.checked_sub(into).unwrap_or(now), position, fps)
}

/// What plays after the captured frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum End {
    Nothing,
    /// Live view (AT4). It is drawn from the camera as it plays, not kept
    /// from when playback started, so a change made while looping shows
    /// straight away.
    Live,
    /// A black frame, so each pass of a loop is easy to tell apart, held
    /// when playback finishes (AT7).
    Black,
}

/// The black frame a finished playback ended on (AT7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Black {
    /// Its timeline position: the capture point.
    at: usize,
    /// The frame played before it, whose size it takes.
    pub(super) last: Option<FrameKey>,
}

/// The position in a clip of `len` frames to show `elapsed` after it
/// started, or `None` once a clip that does not loop has finished (AT6,
/// AT7). Timing comes only from the clock, never from how often the UI
/// draws, so a slow redraw skips a frame instead of slowing playback down.
pub(crate) fn position(elapsed: Duration, fps: u32, len: usize, looping: bool) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let index = (elapsed.as_secs_f64() * f64::from(fps)).floor() as usize;
    if index < len {
        Some(index)
    } else if looping {
        Some(index % len)
    } else {
        None
    }
}

/// The timeline positions `first..end` to play from a take of `len` frames
/// with the capture point at `point`, and whether the live view frame plays
/// after them. Playback starts at the `selected` frame when there is one
/// (AT19), otherwise at the start of the take or of the last `limit` frames
/// (AT7). It ends at the capture point and the live view frame (AT4), or at
/// the end of the take when the selected frame is past the capture point.
pub(crate) fn play_range(
    len: usize,
    point: usize,
    selected: Option<usize>,
    limit: Option<usize>,
) -> (usize, usize, bool) {
    let point = point.min(len);
    match selected {
        Some(i) if i < point => (i, point, true),
        Some(i) if i < len => (i, len, false),
        _ => (limit.map_or(0, |n| point.saturating_sub(n)), point, true),
    }
}

/// What plays after the captured frames, when playback ends at the capture
/// point (`at_point`). The default playback ends on what the camera sees, so
/// the next frame can be judged before it is captured (AT4), when there is a
/// camera frame (`live`). Playing the last frames can end on `black` instead
/// (AT7), which needs no camera, so it plays in high resolution too.
pub(crate) fn play_end(at_point: bool, black: bool, preview: Preview, live: bool) -> End {
    if !at_point {
        End::Nothing
    } else if black {
        End::Black
    } else if matches!(preview, Preview::Low) && live {
        End::Live
    } else {
        End::Nothing
    }
}

/// How long until the frame after the one at `elapsed` is due.
pub(crate) fn until_next(elapsed: Duration, fps: u32) -> Duration {
    let index = (elapsed.as_secs_f64() * f64::from(fps)).floor();
    Duration::from_secs_f64((index + 1.0) / f64::from(fps)).saturating_sub(elapsed)
}

impl AnimationTab {
    /// Starts decoding the frames to play. Playback starts once the frames
    /// of its first seconds are decoded, and the rest are decoded as it
    /// plays (AT6).
    pub(super) fn play(&mut self, project: &Project, take: TakeId, cameras: &Cameras) {
        let Some(mut playback) = self.pick_frames(project, take, cameras, self.selected()) else {
            return;
        };
        self.kept.clear();
        playback.decode_ahead(&mut self.frames, 0, self.looping);
        self.playback = Some(playback);
        // The view is left as it is, so playback returns to the selected
        // frame, or to live view, when it ends (AT19).
    }

    /// The last frames playback is limited to, if it is (AT7).
    pub(super) fn last_frames(&self) -> Option<usize> {
        self.limit.then_some(self.limit_frames)
    }

    /// The frame selected in the timeline, if any.
    fn selected(&self) -> Option<usize> {
        match self.view {
            View::Frame(i) => Some(i),
            View::Live => None,
        }
    }

    /// The playback of `take` from the `selected` frame, or as limited to
    /// the last frames, or `None` when there is nothing to play.
    fn pick_frames(
        &self,
        project: &Project,
        take: TakeId,
        cameras: &Cameras,
        selected: Option<usize>,
    ) -> Option<Playback> {
        let all = project.take(take)?.frames();
        let limit = self.last_frames();
        let (first, end, at_point) =
            play_range(all.len(), self.capture_point(all.len()), selected, limit);
        let frames = all[first..end].to_vec();
        let preview = self.preview();
        // The default playback ends on what the camera sees, so the next
        // frame can be judged before it is captured (AT4).
        let end = play_end(
            at_point,
            self.end_black,
            preview,
            cameras.live_frame().is_some(),
        );
        if frames.is_empty() && end == End::Nothing {
            return None;
        }
        let paths = frames
            .iter()
            .map(|n| project.frame_path(take, *n, preview))
            .collect();
        let fps = project.frame_rate().fps();
        let mut playback = Playback::new(frames, paths, first, preview, end, fps);
        playback.at_point = at_point;
        playback.end_black = self.end_black;
        playback.limit = limit;
        Some(playback)
    }

    /// Plays the last frames, or all of them again, as soon as the limit
    /// changes while playing (AT7). Playback goes on from the frame playing
    /// when it still plays, otherwise from the first that does.
    pub(super) fn follow_limit(&mut self, project: &Project, take: TakeId, cameras: &Cameras) {
        let limit = self.last_frames();
        let Some(old) = self.playback.as_mut().filter(|p| p.limit != limit) else {
            return;
        };
        old.limit = limit;
        // Turned on while playing, the limit applies even when playback
        // started from a selected frame.
        let selected = self.selected().filter(|_| limit.is_none());
        let Some(mut new) = self.pick_frames(project, take, cameras, selected) else {
            return;
        };
        let Some(old) = &self.playback else {
            return;
        };
        let fps = project.frame_rate().fps();
        let now = Instant::now();
        let elapsed = old.started.map(|started| started.since(now));
        let index = match elapsed {
            Some(elapsed) => position(elapsed, fps, old.len(), self.looping),
            None => Some(old.at),
        };
        // Playback that has finished ends as it would have.
        let Some(index) = index else {
            return;
        };
        if let Some(at) = (old.first + index)
            .checked_sub(new.first)
            .filter(|at| *at < new.len())
        {
            new.at = at;
            // The frame playing is shown no longer than it would have been.
            new.started = elapsed.map(|elapsed| moved_to(now, elapsed, at, fps));
        }
        new.fallback = old.fallback;
        new.held = match old.shown {
            Some(shown) if shown < old.frames.len() => Some(old.shown_key(&self.frames, shown)),
            Some(_) => None,
            None => old.held,
        };
        self.playback = Some(new);
    }

    /// Ends playback on black, or on live view again, as soon as that is
    /// changed while playing (AT7). The captured frames play on as they are.
    /// `live` is whether there is a camera frame to end on.
    pub(super) fn follow_end(&mut self, fps: u32, live: bool) {
        let (black, looping) = (self.end_black, self.looping);
        let Some(playback) = self.playback.as_mut().filter(|p| p.end_black != black) else {
            return;
        };
        let old_len = playback.len();
        playback.end_black = black;
        playback.end = play_end(playback.at_point, black, playback.preview, live);
        let len = playback.len();
        if len == old_len {
            return;
        }
        // The frames ahead go round after the last one.
        playback.decoding_for = None;
        // The frame after the captured ones may no longer play.
        playback.shown = playback.shown.filter(|shown| *shown < len);
        if !looping {
            return;
        }
        // Passes of the loop are now longer or shorter, so the clock is set
        // to go on from the frame playing.
        let now = Instant::now();
        if let Some(elapsed) = playback.started.map(|started| started.since(now))
            && let Some(index) = position(elapsed, fps, old_len, true)
        {
            let at = if index < len { index } else { 0 };
            playback.started = Some(moved_to(now, elapsed, at, fps));
        }
    }

    /// Advances playback by the clock and returns what to show: the playback
    /// position, or `None` when nothing is playing. Should a frame not be
    /// decoded by the time it is due, playback waits on the frame shown
    /// until the frames ahead are decoded, never skipping one (AT6).
    pub(super) fn advance(&mut self, ctx: &egui::Context, fps: u32) -> Option<usize> {
        let looping = self.looping;
        let playback = self.playback.as_mut()?;
        let Some(started) = playback.started else {
            playback.decode_ahead(&mut self.frames, playback.at, looping);
            let (done, total) = playback.waiting_for(&self.frames, looping);
            if done == total {
                playback.started = Some(started_at(Instant::now(), playback.at, fps));
                ctx.request_repaint();
            }
            return playback.shown;
        };
        let elapsed = started.elapsed();
        match position(elapsed, fps, playback.len(), looping) {
            Some(index)
                if index < playback.frames.len()
                    && !self
                        .frames
                        .is_done(&playback.shown_key(&self.frames, index)) =>
            {
                // Decoding fell behind: wait on the frame shown.
                playback.started = None;
                playback.at = index;
                playback.decode_ahead(&mut self.frames, index, looping);
                playback.shown
            }
            Some(index) => {
                playback.shown = Some(index);
                playback.held = None;
                playback.decode_ahead(&mut self.frames, index, looping);
                ctx.request_repaint_after(until_next(elapsed, fps));
                Some(index)
            }
            None => {
                // Ending on black stays on black (AT7).
                self.black = (playback.end == End::Black).then(|| Black {
                    at: playback.first + playback.frames.len(),
                    last: playback
                        .frames
                        .last()
                        .map(|n| FrameKey::play(*n, playback.preview)),
                });
                self.playback = None;
                self.follow = true;
                None
            }
        }
    }

    /// What the viewer shows: the frame playing, or the view when nothing
    /// is.
    pub(super) fn shown(&self, playing: Option<usize>, len: usize) -> Shown {
        if let Some(index) = playing
            && let Some(playback) = &self.playback
        {
            return match playback.frames.get(index) {
                Some(_) => Shown::Frame(playback.first + index),
                None if playback.end == End::Black => {
                    Shown::Black(playback.first + playback.frames.len())
                }
                None => Shown::Live(playback.first + playback.frames.len()),
            };
        }
        if let Some(black) = self.black {
            return Shown::Black(black.at);
        }
        match self.view {
            View::Frame(index) => Shown::Frame(index),
            View::Live => Shown::Live(self.capture_point(len)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Playback of `frames` from the timeline position `first`, started at
    /// `started`.
    fn playing(frames: Vec<u32>, first: usize, end: End, started: Option<Clock>) -> Playback {
        let paths = frames.iter().map(|_| PathBuf::new()).collect();
        let mut playback = Playback::new(frames, paths, first, Preview::Low, end, 12);
        playback.started = started;
        playback
    }

    #[test]
    fn playback_ends_on_live_view_or_black() {
        // Live view after the frames, when the camera has a frame (AT4).
        assert_eq!(play_end(true, false, Preview::Low, true), End::Live);
        assert_eq!(play_end(true, false, Preview::Low, false), End::Nothing);
        assert_eq!(play_end(true, false, Preview::High, true), End::Nothing);
        // Black instead, with or without a camera, in either mode (AT7).
        assert_eq!(play_end(true, true, Preview::Low, true), End::Black);
        assert_eq!(play_end(true, true, Preview::Low, false), End::Black);
        assert_eq!(play_end(true, true, Preview::High, true), End::Black);
        // Nothing after frames past the capture point (AT19).
        assert_eq!(play_end(false, true, Preview::Low, true), End::Nothing);
        assert_eq!(play_end(false, false, Preview::Low, true), End::Nothing);

        let tab = AnimationTab {
            playback: Some(playing(
                vec![1, 2],
                0,
                End::Black,
                Some(Instant::now().into()),
            )),
            ..Default::default()
        };
        // The black frame takes one frame after the captured ones.
        assert_eq!(tab.playback.as_ref().map(Playback::len), Some(3));
        assert_eq!(tab.shown(Some(2), 2), Shown::Black(2));
    }

    /// AT7: the frame playback ends on changes while it loops, going on
    /// from the frame playing.
    #[test]
    fn ending_on_black_changes_while_looping() {
        // Past several passes, 20 ms into the second of three frames.
        let started = || {
            let into = Duration::from_millis(20);
            Some(started_at(
                Instant::now().checked_sub(into).unwrap(),
                31,
                12,
            ))
        };
        let index = |tab: &AnimationTab| {
            let playback = tab.playback.as_ref().unwrap();
            position(
                playback.started.unwrap().elapsed(),
                12,
                playback.len(),
                true,
            )
        };
        let mut playback = playing(vec![1, 2, 3], 0, End::Nothing, started());
        playback.at_point = true;
        let mut tab = AnimationTab {
            playback: Some(playback),
            looping: true,
            ..Default::default()
        };
        let end = |tab: &AnimationTab| tab.playback.as_ref().unwrap().end;
        assert_eq!(index(&tab), Some(1));

        // Without a camera, black is one more frame.
        tab.end_black = true;
        tab.follow_end(12, false);
        assert_eq!((end(&tab), index(&tab)), (End::Black, Some(1)));
        // With one, it takes the place of live view.
        tab.end_black = false;
        tab.follow_end(12, true);
        assert_eq!((end(&tab), index(&tab)), (End::Live, Some(1)));
        tab.end_black = true;
        tab.follow_end(12, true);
        assert_eq!((end(&tab), index(&tab)), (End::Black, Some(1)));

        // Turned off while black is shown, the loop starts over.
        let playback = tab.playback.as_mut().unwrap();
        playback.started = Some(started_at(Instant::now(), 3, 12));
        playback.shown = Some(3);
        tab.end_black = false;
        tab.follow_end(12, false);
        assert_eq!((end(&tab), index(&tab)), (End::Nothing, Some(0)));
        assert_eq!(tab.playback.as_ref().unwrap().shown, None);

        // Past the capture point nothing plays after the frames (AT19).
        tab.playback.as_mut().unwrap().at_point = false;
        tab.end_black = true;
        tab.follow_end(12, true);
        assert_eq!(end(&tab), End::Nothing);
    }

    #[test]
    fn toggling_high_resolution_plays_on_in_the_other_preview() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("frame.png");
        image::RgbImage::new(8, 8).save(&path).unwrap();
        let ctx = egui::Context::default();
        let mut cache = FrameCache::default();
        cache.receive(&ctx);
        let wait = |cache: &mut FrameCache, key: &FrameKey| {
            let start = Instant::now();
            while !cache.is_done(key) {
                assert!(start.elapsed() < Duration::from_secs(5), "timed out");
                std::thread::sleep(Duration::from_millis(5));
                cache.receive(&ctx);
            }
        };
        let (low, high) = (
            FrameKey::play(1, Preview::Low),
            FrameKey::play(1, Preview::High),
        );
        let mut playback = Playback::new(
            vec![1],
            vec![path.clone()],
            0,
            Preview::Low,
            End::Nothing,
            12,
        );
        playback.decode_ahead(&mut cache, 0, false);
        wait(&mut cache, &low);
        assert_eq!(playback.shown_key(&cache, 0), low);

        playback.switch_preview(Preview::High, vec![path]);
        assert_eq!(playback.preview, Preview::High);
        // The low resolution frame stands in while the other is decoded.
        playback.decode_ahead(&mut cache, 0, false);
        assert!(cache.is_done(&low));
        assert_eq!(playback.shown_key(&cache, 0), low);
        wait(&mut cache, &high);
        assert_eq!(playback.shown_key(&cache, 0), high);
        // And is let go once it is.
        playback.decoding_for = None;
        playback.decode_ahead(&mut cache, 0, false);
        assert!(playback.fallback.is_none());
        assert!(cache.slot(&low).is_none());
    }

    fn ms(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    #[test]
    fn playback_follows_the_clock() {
        // 12 fps: a new frame every 83.3 ms.
        assert_eq!(position(ms(0), 12, 3, false), Some(0));
        assert_eq!(position(ms(83), 12, 3, false), Some(0));
        assert_eq!(position(ms(84), 12, 3, false), Some(1));
        assert_eq!(position(ms(249), 12, 3, false), Some(2));
        assert_eq!(position(ms(250), 12, 3, false), None);
        // A late redraw skips frames instead of slowing down (AT1).
        assert_eq!(position(ms(200), 12, 10, false), Some(2));
        assert_eq!(position(ms(10), 12, 0, true), None);
    }

    #[test]
    fn playback_starts_at_the_selected_frame() {
        // Nothing selected: the whole take up to the capture point, or its
        // last frames, then live view (AT4, AT7).
        assert_eq!(play_range(10, 10, None, None), (0, 10, true));
        assert_eq!(play_range(10, 6, None, Some(4)), (2, 6, true));
        assert_eq!(play_range(10, 3, None, Some(4)), (0, 3, true));
        // A selected frame starts playback, even with the limit on (AT19).
        assert_eq!(play_range(10, 10, Some(4), None), (4, 10, true));
        assert_eq!(play_range(10, 10, Some(1), Some(4)), (1, 10, true));
        // Past the capture point it plays to the end of the take, without
        // the live view frame, which belongs at the capture point.
        assert_eq!(play_range(10, 5, Some(7), None), (7, 10, false));
        assert_eq!(play_range(10, 5, Some(5), None), (5, 10, false));
        // A selection outside the take is ignored.
        assert_eq!(play_range(3, 3, Some(5), None), (0, 3, true));
    }

    #[test]
    fn finished_playback_returns_to_the_selected_frame() {
        let ctx = egui::Context::default();
        let mut tab = AnimationTab {
            view: View::Frame(2),
            playback: Some(playing(
                vec![3, 4],
                2,
                End::Nothing,
                Some(Clock::back(Instant::now(), Duration::from_secs(1))),
            )),
            ..Default::default()
        };
        assert_eq!(tab.advance(&ctx, 12), None);
        assert!(tab.playback.is_none());
        assert_eq!(tab.view, View::Frame(2));
    }

    #[test]
    fn finished_playback_stays_on_black() {
        let ctx = egui::Context::default();
        let mut tab = AnimationTab {
            view: View::Frame(2),
            playback: Some(playing(
                vec![3, 4],
                2,
                End::Black,
                Some(Clock::back(Instant::now(), Duration::from_secs(1))),
            )),
            ..Default::default()
        };
        assert_eq!(tab.advance(&ctx, 12), None);
        assert!(tab.playback.is_none());
        // The black frame stays in the viewer, at the capture point, in
        // the place of the frame before it.
        assert_eq!(
            tab.black,
            Some(Black {
                at: 4,
                last: Some(FrameKey::play(4, Preview::Low)),
            })
        );
        assert_eq!(tab.shown(None, 6), Shown::Black(4));
        // Until the user does something else.
        tab.halt();
        assert_eq!(tab.shown(None, 6), Shown::Frame(2));
    }

    #[test]
    fn switching_loop_while_buffering_schedules_the_wrapped_frames() {
        let ctx = egui::Context::default();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("frame.png");
        image::RgbImage::new(32, 16).save(&path).unwrap();
        let mut cache = FrameCache::default();
        cache.receive(&ctx);
        let mut playback = playing((1..=36).collect(), 0, End::Nothing, None);
        playback.paths.fill(path);
        playback.at = 34;
        playback.shown = Some(33);
        for looping in [false, true, false, true] {
            playback.decode_ahead(&mut cache, 34, looping);
            let window = playback.window(34, looping);
            assert_eq!(window.len(), if looping { 24 } else { 2 });
            assert!(
                window
                    .iter()
                    .all(|i| cache.slot(&playback.key(*i)).is_some())
            );
            assert_eq!(cache.slot(&playback.key(0)).is_some(), looping);
        }

        // Deliver the successful reads only after every switch. Playback
        // must leave buffering with the wrapped frames ready.
        let wrapped = playback.key(0);
        let mut tab = AnimationTab {
            playback: Some(playback),
            frames: cache,
            looping: true,
            ..Default::default()
        };
        assert_eq!(tab.advance(&ctx, 12), Some(33));
        let start = Instant::now();
        while tab.playback.as_ref().unwrap().started.is_none() {
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "playback stalled"
            );
            std::thread::sleep(Duration::from_millis(5));
            tab.frames.receive(&ctx);
            tab.advance(&ctx, 12);
        }
        assert!(tab.frames.ready(&wrapped).is_some());
    }

    #[test]
    fn looping_starts_over() {
        assert_eq!(position(ms(250), 12, 3, true), Some(0));
        assert_eq!(position(ms(1000), 24, 5, true), Some(4));
        assert_eq!(position(ms(1000), 30, 30, true), Some(0));
    }

    #[test]
    fn repaints_when_the_next_frame_is_due() {
        assert_eq!(until_next(ms(0), 8), ms(125));
        assert_eq!(until_next(ms(100), 8), ms(25));
        assert_eq!(until_next(ms(125), 8), ms(125));
    }

    #[test]
    fn readout_follows_what_the_viewer_shows() {
        let mut tab = AnimationTab::default();
        // Live view stands where the next capture goes (AT13).
        assert_eq!(tab.shown(None, 10), Shown::Live(10));
        tab.editor.set_capture_at(Some(4));
        assert_eq!(tab.shown(None, 10), Shown::Live(4));
        tab.view = View::Frame(2);
        assert_eq!(tab.shown(None, 10), Shown::Frame(2));

        // Playing the last three frames before the capture point, then the
        // live view frame (AT4, AT7).
        tab.playback = Some(playing(
            vec![2, 3, 4],
            1,
            End::Live,
            Some(Instant::now().into()),
        ));
        // Live view takes one frame after the captured ones.
        assert_eq!(tab.playback.as_ref().map(Playback::len), Some(4));
        assert_eq!(tab.shown(Some(0), 10), Shown::Frame(1));
        assert_eq!(tab.shown(Some(2), 10), Shown::Frame(3));
        assert_eq!(tab.shown(Some(3), 10), Shown::Live(4));
        // Decoding before playback starts shows the view.
        assert_eq!(tab.shown(None, 10), Shown::Frame(2));
    }

    #[test]
    fn decodes_the_frames_ahead_of_the_one_playing() {
        let mut playback = playing((0..100).collect(), 0, End::Live, None);
        playback.ahead = 4;
        assert_eq!(playback.window(0, false), [0, 1, 2, 3]);
        // Near the end, up to the live view frame, which needs no decoding.
        assert_eq!(playback.window(98, false), [98, 99]);
        // Looping, the start is decoded before playback gets back to it.
        assert_eq!(playback.window(98, true), [98, 99, 0]);
        // A playback shorter than the frames ahead is decoded whole, once.
        let mut short = playing(vec![7, 8], 0, End::Nothing, None);
        short.ahead = 4;
        assert_eq!(short.window(1, true), [1, 0]);
        // At least a few frames, and not too many, at any frame rate.
        assert_eq!(frames_ahead(1), FEWEST_AHEAD);
        assert_eq!(frames_ahead(12), 24);
        assert_eq!(frames_ahead(120), MOST_AHEAD);
        // Playback starts once its first quarter second is decoded.
        assert_eq!(frames_to_start(12), 3);
        assert_eq!(frames_to_start(24), 6);
        assert_eq!(frames_to_start(1), 2);
    }

    #[test]
    fn playback_goes_on_from_where_it_waited() {
        let now = Instant::now();
        for (position, fps) in [(0, 12), (1, 12), (7, 24), (1001, 30), (3, 7)] {
            let elapsed = started_at(now, position, fps).since(now);
            assert_eq!(super::position(elapsed, fps, 2000, false), Some(position));
        }
    }

    #[test]
    fn playback_waits_for_a_frame_not_decoded_in_time() {
        let ctx = egui::Context::default();
        let mut playback = playing(vec![1, 2, 3], 0, End::Nothing, None);
        // The first frame was shown, and the second is due but not decoded.
        playback.started = Some(Clock::back(Instant::now(), Duration::from_millis(100)));
        playback.shown = Some(0);
        let mut tab = AnimationTab {
            playback: Some(playback),
            ..Default::default()
        };
        // The first frame stays, and playback waits to go on from the second.
        assert_eq!(tab.advance(&ctx, 12), Some(0));
        let playback = tab.playback.as_ref().unwrap();
        assert_eq!(playback.started, None);
        assert_eq!(playback.at, 1);
        // The sound waits with it (AU8).
        assert!(tab.cue().is_none());
        // To go on, it waits for every frame ahead, not just the first.
        let playback = tab.playback.as_ref().unwrap();
        assert_eq!(playback.waiting_for(&tab.frames, false), (0, 2));
    }

    #[test]
    fn playback_starts_once_its_first_frames_are_decoded() {
        let playback = playing((0..100).collect(), 0, End::Nothing, None);
        let cache = FrameCache::default();
        // At 12 fps, a quarter second.
        assert_eq!(playback.waiting_for(&cache, false), (0, 3));
    }
}
