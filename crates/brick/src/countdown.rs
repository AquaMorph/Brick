//! The countdown before a delayed capture (F26), so hands and shadows can
//! leave the set before the frame or test shot is taken.

use std::time::{Duration, Instant};

use eframe::egui::{self, Align2, Color32, FontId, Rect};

use crate::theme;

/// The longest delay Settings allows, in seconds. `0` captures at once.
pub const MAX_DELAY: u8 = 60;

/// How long before the capture a linked pad's lights go out, as it hears of it
/// late (CL3).
const DARK_BEFORE: Duration = Duration::from_millis(500);

/// The capture button or key was pressed: returns whether to capture now.
/// With a delay it starts `countdown` instead, and pressed while counting
/// down it stops it.
pub fn press(countdown: &mut Option<Countdown>, delay: u8) -> bool {
    if countdown.take().is_some() {
        return false;
    }
    if delay == 0 {
        return true;
    }
    *countdown = Some(Countdown::start(delay));
    false
}

/// A capture waiting for its delay to run out.
#[derive(Debug, Clone, Copy)]
pub struct Countdown {
    ends: Instant,
    /// The whole delay, so the share of it left can be drawn.
    total: Duration,
}

impl Countdown {
    pub fn start(seconds: u8) -> Self {
        Self::from(Instant::now(), seconds)
    }

    fn from(now: Instant, seconds: u8) -> Self {
        let total = Duration::from_secs(u64::from(seconds));
        Self {
            ends: now + total,
            total,
        }
    }

    /// The share of the delay still to run, from 1 when it starts down to
    /// 0 when the capture is taken.
    pub fn remaining(&self) -> f32 {
        self.remaining_at(Instant::now())
    }

    fn remaining_at(&self, now: Instant) -> f32 {
        if self.total.is_zero() {
            return 0.0;
        }
        let left = self.ends.saturating_duration_since(now);
        (left.as_secs_f32() / self.total.as_secs_f32()).clamp(0.0, 1.0)
    }

    /// Whole seconds left, counting the one under way, as a countdown
    /// reads: 3, 2, 1, then done.
    pub fn left(&self) -> u64 {
        self.left_at(Instant::now())
    }

    fn left_at(&self, now: Instant) -> u64 {
        let left = self.ends.saturating_duration_since(now);
        left.as_secs() + u64::from(left.subsec_nanos() > 0)
    }

    /// Whether the capture is so near that nothing may light the set (CL3).
    pub fn nearly_done(&self) -> bool {
        self.nearly_done_at(Instant::now())
    }

    fn nearly_done_at(&self, now: Instant) -> bool {
        self.ends.saturating_duration_since(now) <= DARK_BEFORE
    }

    /// Whether the delay has run out, so the capture is taken. Until then
    /// the window is redrawn as each second passes, and as it is
    /// [nearly done](Self::nearly_done).
    pub fn done(&self, ctx: &egui::Context) -> bool {
        let now = Instant::now();
        if now >= self.ends {
            return true;
        }
        let left = self.ends - now;
        let next = Duration::from_nanos(u64::from(left.subsec_nanos()));
        let next = if next.is_zero() {
            Duration::from_secs(1)
        } else {
            next
        };
        ctx.request_repaint_after(match left.checked_sub(DARK_BEFORE) {
            Some(dark) if !dark.is_zero() => next.min(dark),
            _ => next,
        });
        false
    }

    /// Draws the seconds left large in the middle of live view, on a dark
    /// disc so they read over any picture, the same in every theme (U8).
    pub fn paint(&self, painter: &egui::Painter, frame: Rect) {
        let size = (frame.height() * 0.28).clamp(48.0, 160.0);
        let center = frame.center();
        painter.circle_filled(center, size * 0.75, Color32::from_black_alpha(170));
        painter.circle_stroke(center, size * 0.75, egui::Stroke::new(2.0, theme::brick()));
        painter.text(
            center,
            Align2::CENTER_CENTER,
            self.left().to_string(),
            FontId::proportional(size),
            theme::ON_IMAGE,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pressing_captures_counts_down_or_stops_the_countdown() {
        let mut countdown = None;
        assert!(press(&mut countdown, 0), "no delay captures at once");
        assert!(countdown.is_none());

        assert!(!press(&mut countdown, 3), "a delay counts down first");
        assert_eq!(countdown.map(|c| c.left()), Some(3));
        assert!(!press(&mut countdown, 3), "pressing again stops it");
        assert!(countdown.is_none());
    }

    #[test]
    fn counts_whole_seconds_down_to_zero() {
        let now = Instant::now();
        let countdown = Countdown::from(now, 3);
        assert_eq!(countdown.left_at(now), 3);
        assert_eq!(countdown.left_at(now + Duration::from_millis(1)), 3);
        assert_eq!(countdown.left_at(now + Duration::from_millis(1000)), 2);
        assert_eq!(countdown.left_at(now + Duration::from_millis(2500)), 1);
        assert_eq!(countdown.left_at(now + Duration::from_secs(3)), 0);
        assert_eq!(countdown.left_at(now + Duration::from_secs(9)), 0);
        assert!(!countdown.nearly_done_at(now + Duration::from_millis(2400)));
        assert!(countdown.nearly_done_at(now + Duration::from_millis(2500)));
        assert!(countdown.nearly_done_at(now + Duration::from_secs(9)));
    }

    #[test]
    fn the_share_left_runs_from_one_to_zero() {
        let now = Instant::now();
        let countdown = Countdown::from(now, 4);
        assert!((countdown.remaining_at(now) - 1.0).abs() < 1e-6);
        assert!((countdown.remaining_at(now + Duration::from_secs(1)) - 0.75).abs() < 1e-6);
        assert!(countdown.remaining_at(now + Duration::from_secs(9)).abs() < 1e-6);
    }
}
