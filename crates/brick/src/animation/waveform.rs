//! The shot's audio under the timeline's frames: the waveform of its mix,
//! each frame's part under its card, and the audio still to come after
//! the last card, so the animator sees what each frame is heard with and
//! what is coming (AU9).

use eframe::egui::{self, Rect, Sense, Stroke, Vec2};

use crate::audio::Peaks;
use crate::theme;

/// Height of the waveform under the timeline's cards.
const EXPANDED_HEIGHT: f32 = 40.0;

/// Height of the waveform while it is minimized (AU9).
const MINIMIZED_HEIGHT: f32 = 12.0;

/// Space between the cards and the waveform.
pub(super) const WAVE_GAP: f32 = 4.0;

/// Width of the columns the waveform is drawn in.
const COLUMN: f32 = 2.0;

/// How tall the waveform is drawn, minimized or not.
pub(super) fn wave_height(minimized: bool) -> f32 {
    if minimized {
        MINIMIZED_HEIGHT
    } else {
        EXPANDED_HEIGHT
    }
}

/// A card's place on the timeline: where it is across, and the timeline
/// position, from 0, whose audio it is heard with.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct WaveSlot {
    pub left: f32,
    pub right: f32,
    pub position: usize,
    /// The live view card, where the next capture goes.
    pub live: bool,
}

/// How many frames of audio follow timeline position `next` in a waveform
/// `seconds` long at `fps`: the frames still to come after the last card.
pub(super) fn frames_after(seconds: f64, fps: u32, next: usize) -> usize {
    let frames = (seconds * f64::from(fps.max(1))).ceil() as usize;
    frames.saturating_sub(next)
}

/// Draws the waveform under the cards laid out in `slots`, and the audio
/// still to come after them in frames `pitch` apart and `width` wide.
/// `current` is the position shown in the viewer, and whether it is live
/// view there.
#[allow(clippy::too_many_arguments)]
pub(super) fn waveform_strip(
    ui: &mut egui::Ui,
    peaks: &Peaks,
    fps: u32,
    slots: &[WaveSlot],
    width: f32,
    pitch: f32,
    minimized: bool,
    current: Option<(usize, bool)>,
) {
    let height = wave_height(minimized);
    let last = slots.last().copied();
    let next = last.map_or(0, |s| s.position + 1);
    let start = last.map_or(0.0, |s| s.right) + pitch - width;
    let after = frames_after(peaks.seconds(), fps, next);
    let end = start + after as f32 * pitch;
    let left = slots.first().map_or(start, |s| s.left);
    let right = end.max(last.map_or(left, |s| s.right));
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new((right - ui.cursor().left()).max(1.0), height),
        Sense::hover(),
    );
    if !ui.is_rect_visible(rect) {
        return;
    }
    let painter = ui.painter_at(rect);
    let clip = ui.clip_rect();
    let cell = |l: f32, r: f32| Rect::from_x_y_ranges(l..=r, rect.y_range());
    let fps = f64::from(fps.max(1));
    let draw = |area: Rect, position: usize, color: egui::Color32| {
        if area.right() < clip.left() || area.left() > clip.right() {
            return;
        }
        painter.rect_filled(area, 0.0, theme::surface());
        let mut x = area.left().max(clip.left() - COLUMN);
        while x < area.right().min(clip.right() + COLUMN) {
            let along = f64::from((x - area.left()) / area.width());
            let step = f64::from(COLUMN / area.width());
            let from = (position as f64 + along) / fps;
            let peak = peaks.between(from, from + step / fps);
            let half = (peak * (area.height() / 2.0 - 1.0)).max(0.5);
            painter.vline(
                x + COLUMN / 2.0,
                (area.center().y - half)..=(area.center().y + half),
                Stroke::new(COLUMN - 0.5, color),
            );
            x += COLUMN;
        }
    };
    for slot in slots {
        let area = cell(slot.left, slot.right);
        let color = if slot.live {
            theme::brick_hover()
        } else {
            theme::text_dim()
        };
        draw(area, slot.position, color);
        if current == Some((slot.position, slot.live)) {
            painter.rect_stroke(
                area,
                0.0,
                Stroke::new(1.5, theme::text()),
                egui::StrokeKind::Inside,
            );
        }
    }
    // What is still to come, fainter, so the animator sees it coming.
    for index in 0..after {
        let l = start + index as f32 * pitch;
        draw(
            cell(l, l + width),
            next + index,
            theme::text_dim().gamma_multiply(0.5),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_to_come_is_counted_in_frames() {
        // Two seconds at 12 fps is 24 frames; 10 are on cards already.
        assert_eq!(frames_after(2.0, 12, 10), 14);
        assert_eq!(frames_after(2.0, 12, 30), 0);
        // A part of a frame counts as one.
        assert_eq!(frames_after(1.01, 10, 0), 11);
        assert!(wave_height(true) < wave_height(false));
    }
}
