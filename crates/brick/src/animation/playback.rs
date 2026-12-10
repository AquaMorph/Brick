//! Playback: which frames play, decoding them first, and timing them by the
//! clock (AT1, AT3-AT7, AT19).

use std::collections::HashSet;
use std::time::{Duration, Instant};

use eframe::egui;

use crate::camera::Cameras;
use crate::project::{Preview, Project, TakeId};

use super::frame_cache::FrameKey;
use super::{AnimationTab, Shown, View};

/// Frames playing back, or being decoded so they can (AT6).
pub(super) struct Playback {
    /// Image numbers in playback order, holds included.
    pub(super) frames: Vec<u32>,
    /// Timeline position of the first frame.
    pub(super) first: usize,
    pub(super) preview: Preview,
    /// What plays after the captured frames.
    pub(super) end: End,
    /// When the first frame was shown. `None` while frames are decoding.
    pub(super) started: Option<Instant>,
}

impl Playback {
    /// How many frames play, the live view or black frame after the
    /// captured ones included.
    pub(super) fn len(&self) -> usize {
        self.frames.len() + usize::from(self.end != End::Nothing)
    }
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
    /// Starts decoding the frames to play. Playback starts once all of them
    /// are in memory (AT6).
    pub(super) fn play(&mut self, project: &Project, take: TakeId, cameras: &Cameras) {
        let Some(all) = project.take(take).map(|t| t.frames()) else {
            return;
        };
        let selected = match self.view {
            View::Frame(i) => Some(i),
            View::Live => None,
        };
        let limit = self.limit.then_some(self.limit_frames);
        let (first, end, with_live) =
            play_range(all.len(), self.capture_point(all.len()), selected, limit);
        let frames = all[first..end].to_vec();
        let preview = self.preview();
        // The default playback ends on what the camera sees, so the next
        // frame can be judged before it is captured (AT4).
        let end = play_end(
            with_live,
            self.end_black,
            preview,
            cameras.live_frame().is_some(),
        );
        if frames.is_empty() && end == End::Nothing {
            return;
        }
        let wanted: HashSet<FrameKey> =
            frames.iter().map(|n| FrameKey::play(*n, preview)).collect();
        self.frames.retain_playback(&wanted);
        self.decoded_around = None;
        // In the order they play.
        self.frames.request_all(frames.iter().map(|number| {
            let path = project.frame_path(take, *number, preview);
            (FrameKey::play(*number, preview), path)
        }));
        self.playback = Some(Playback {
            frames,
            first,
            preview,
            end,
            started: None,
        });
        // The view is left as it is, so playback returns to the selected
        // frame, or to live view, when it ends (AT19).
    }

    /// Advances playback by the clock and returns what to show: the playback
    /// position, or `None` when nothing is playing.
    pub(super) fn advance(&mut self, ctx: &egui::Context, fps: u32) -> Option<usize> {
        let playback = self.playback.as_mut()?;
        let Some(started) = playback.started else {
            let ready = playback
                .frames
                .iter()
                .all(|n| self.frames.is_done(&FrameKey::play(*n, playback.preview)));
            if ready {
                playback.started = Some(Instant::now());
                ctx.request_repaint();
            }
            return None;
        };
        let elapsed = started.elapsed();
        match position(elapsed, fps, playback.len(), self.looping) {
            Some(index) => {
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
            playback: Some(Playback {
                frames: vec![1, 2],
                first: 0,
                preview: Preview::Low,
                end: End::Black,
                started: Some(Instant::now()),
            }),
            ..Default::default()
        };
        // The black frame takes one frame after the captured ones.
        assert_eq!(tab.playback.as_ref().map(Playback::len), Some(3));
        assert_eq!(tab.shown(Some(2), 2), Shown::Black(2));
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
            playback: Some(Playback {
                frames: vec![3, 4],
                first: 2,
                preview: Preview::Low,
                end: End::Nothing,
                started: Some(Instant::now() - Duration::from_secs(1)),
            }),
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
            playback: Some(Playback {
                frames: vec![3, 4],
                first: 2,
                preview: Preview::Low,
                end: End::Black,
                started: Some(Instant::now() - Duration::from_secs(1)),
            }),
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
        tab.capture_at = Some(4);
        assert_eq!(tab.shown(None, 10), Shown::Live(4));
        tab.view = View::Frame(2);
        assert_eq!(tab.shown(None, 10), Shown::Frame(2));

        // Playing the last three frames before the capture point, then the
        // live view frame (AT4, AT7).
        tab.playback = Some(Playback {
            frames: vec![2, 3, 4],
            first: 1,
            preview: Preview::Low,
            end: End::Live,
            started: Some(Instant::now()),
        });
        // Live view takes one frame after the captured ones.
        assert_eq!(tab.playback.as_ref().map(Playback::len), Some(4));
        assert_eq!(tab.shown(Some(0), 10), Shown::Frame(1));
        assert_eq!(tab.shown(Some(2), 10), Shown::Frame(3));
        assert_eq!(tab.shown(Some(3), 10), Shown::Live(4));
        // Decoding before playback starts shows the view.
        assert_eq!(tab.shown(None, 10), Shown::Frame(2));
    }
}
