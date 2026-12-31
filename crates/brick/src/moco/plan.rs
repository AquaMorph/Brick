//! Saying what a move asks of the rig before it is run: the frames its keys
//! put a motor past its limits on, and how long recording takes (MC28).

use std::ops::Range;
use std::time::Duration;

use eframe::egui::{self, Rect};

use super::recording::Frames;
use super::*;
use brick_moco::Past;

/// The least height of a mark, so one of a motor just past its limit shows.
const MARK: f32 = 4.0;

/// How many pieces of a move are named, before the rest are left out.
const NAMED: usize = 3;

/// The space between Record and how long it takes.
const TIME_GAP: f32 = 10.0;

impl MocoTab {
    /// The names of the axes past their limits at timeline position
    /// `index`, if any are.
    pub(super) fn past_names(&self, index: usize) -> Option<String> {
        let names: Vec<&str> = (self.plan.past(index))
            .map(|(axis, _)| axis.name.as_str())
            .collect();
        (!names.is_empty()).then(|| names.join(", "))
    }

    /// How `axis` is past its limits at timeline position `index`.
    fn past_of(&self, axis: u32, index: usize) -> Option<Past> {
        let mut past = self.plan.past(index);
        past.find(|(of, _)| of.id == axis).map(|(_, past)| past)
    }

    /// Marks the frames in `lane` on which `axis` is past a limit: from the
    /// limit to the edge of the lane beyond it, `y` being where a position
    /// is drawn.
    pub(super) fn paint_past(
        &self,
        painter: &egui::Painter,
        lane: Rect,
        axis: &Axis,
        left: f32,
        y: impl Fn(f32) -> f32,
    ) {
        let clip = painter.clip_rect();
        let last = (self.timeline.index_at(clip.right(), left) + 1).min(self.plan.frames());
        let mut from = self.timeline.index_at(clip.left(), left);
        let x = |index: usize| left + index as f32 * self.timeline.zoom;
        // Frames alike in a row are one piece.
        while from < last {
            let past = self.past_of(axis.id, from);
            let to = (from + 1..last)
                .find(|&index| self.past_of(axis.id, index) != past)
                .unwrap_or(last);
            let beyond = match past {
                Some(Past::Max(max)) => {
                    let edge = lane.top() + MARK;
                    Some(lane.top()..=y(max as f32).clamp(edge, lane.bottom()))
                }
                Some(Past::Min(min)) => {
                    let edge = lane.bottom() - MARK;
                    Some(y(min as f32).clamp(lane.top(), edge)..=lane.bottom())
                }
                None => None,
            };
            if let Some(beyond) = beyond {
                painter.rect_filled(
                    Rect::from_x_y_ranges(x(from)..=x(to), beyond),
                    0.0,
                    theme::brick_hover().gamma_multiply(0.45),
                );
            }
            from = to;
        }
    }

    /// The timeline positions `frames` are, in a shot of `end` frames.
    fn positions(&self, frames: &Frames, end: usize) -> Vec<usize> {
        match frames {
            Frames::From(range) => range.clone().collect(),
            Frames::Stale(_) => (0..end)
                .filter(|&index| !self.preview.current(index))
                .collect(),
        }
    }

    /// Why `frames` cannot be recorded, if the keys put a motor past its
    /// limits on any, which would stop the recording there.
    pub(super) fn past_limits(&self, frames: &Frames, end: usize) -> Option<String> {
        let positions = self.positions(frames, end);
        let axis = (positions.iter()).find_map(|&index| self.plan.past(index).next())?;
        let (id, name) = (axis.0.id, axis.0.name.as_str());
        let past: Vec<usize> = (positions.into_iter())
            .filter(|&index| self.past_of(id, index).is_some())
            .collect();
        let frames = named(&pieces(&past));
        Some(t!(
            "moco-record-past",
            name = name,
            count = past.len(),
            frames = frames
        ))
    }

    /// About how long recording `frames` takes from where the rig is.
    pub(super) fn time_of(&self, frames: &Frames, end: usize, movers: Movers<'_>) -> String {
        let positions = self.positions(frames, end);
        about(self.plan.time(positions, movers.rig, movers.cameras))
    }
}

/// How long recording takes, at the left of Record in its layout from right
/// to left, where there is room for it.
pub(super) fn recording_time(ui: &mut egui::Ui, time: &str) {
    let text = ui.painter().layout_no_wrap(
        time.to_owned(),
        egui::TextStyle::Body.resolve(ui.style()),
        theme::text_dim(),
    );
    if ui.available_width() >= text.size().x + TIME_GAP {
        ui.add_space(TIME_GAP);
        ui.label(dim(time))
            .on_hover_text(t!("moco-record-time-hint"));
    }
}

/// The pieces `positions`, in order, are in.
fn pieces(positions: &[usize]) -> Vec<Range<usize>> {
    let mut pieces: Vec<Range<usize>> = Vec::new();
    for &index in positions {
        match pieces.last_mut() {
            Some(last) if last.end == index => last.end += 1,
            _ => pieces.push(index..index + 1),
        }
    }
    pieces
}

/// The frames of `pieces`, as `4, 8–12`, the first few of many.
fn named(pieces: &[Range<usize>]) -> String {
    let mut names: Vec<String> = (pieces.iter().take(NAMED))
        .map(|piece| match piece.len() {
            1 => piece.end.to_string(),
            _ => format!("{}–{}", piece.start + 1, piece.end),
        })
        .collect();
    if pieces.len() > NAMED {
        names.push("…".into());
    }
    names.join(", ")
}

/// `time` in words, no finer than it is known.
fn about(time: Duration) -> String {
    let seconds = time.as_secs_f64().ceil() as u64;
    if seconds < 60 {
        return t!("moco-record-time-seconds", seconds = seconds.max(1));
    }
    // Under ten minutes, to ten seconds.
    let tens = seconds.div_ceil(10) * 10;
    if tens < 600 && tens % 60 != 0 {
        return t!(
            "moco-record-time-both",
            minutes = tens / 60,
            seconds = tens % 60
        );
    }
    let minutes = seconds.div_ceil(60);
    if minutes < 60 {
        t!("moco-record-time-minutes", minutes = minutes)
    } else {
        t!(
            "moco-record-time-hours",
            hours = minutes / 60,
            minutes = minutes % 60
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_as_fine_as_they_are_known() {
        let of = |seconds| about(Duration::from_secs(seconds));
        assert_eq!(of(0), "About 1 s");
        assert_eq!(of(59), "About 59 s");
        assert_eq!(of(60), "About 1 min");
        assert_eq!(of(81), "About 1 min 30 s");
        assert_eq!(of(115), "About 2 min");
        assert_eq!(of(1450), "About 25 min");
        assert_eq!(of(3700), "About 1 h 2 min");
    }

    #[test]
    fn frames_in_a_row_are_named_together() {
        assert_eq!(named(&pieces(&[3])), "4");
        assert_eq!(named(&pieces(&[3, 7, 8, 9])), "4, 8–10");
        assert_eq!(named(&pieces(&[0, 2, 4, 6])), "1, 3, 5, …");
    }
}
