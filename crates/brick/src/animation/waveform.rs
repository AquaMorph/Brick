//! The shot's audio under the timeline's frames: the waveform of its mix,
//! each frame's part under its card, and the audio still to come after
//! the last card, so the animator sees what each frame is heard with and
//! what is coming (AU9).

use eframe::egui::{self, Rect, Sense, Stroke, Vec2};

use crate::audio::{Peaks, first_column};
use crate::theme;

/// The heights the waveform under the timeline's cards can be set to
/// (AU9).
pub const WAVE_HEIGHTS: std::ops::RangeInclusive<u16> = 20..=160;

/// The waveform's height until it is set, and after a double click on its
/// slider (AU9).
pub const DEFAULT_WAVE_HEIGHT: u16 = 40;

/// Space between the cards and the waveform.
pub(super) const WAVE_GAP: f32 = 4.0;

/// Width of the columns the waveform is drawn in.
const COLUMN: f32 = 2.0;

/// Seconds the waveform takes to slide open or shut (AU9).
const WAVE_SLIDE: f32 = 0.15;

/// How far open the waveform is as it slides open or shut when it is
/// `shown` or hidden, from 0, hidden, to 1, shown (AU9).
pub(super) fn wave_open(ctx: &egui::Context, shown: bool) -> f32 {
    ctx.animate_bool_with_time_and_easing(
        egui::Id::unique("animation_waveform_open"),
        shown,
        WAVE_SLIDE,
        egui::emath::easing::cubic_out,
    )
}

/// A card's part of the waveform: where it is across, reaching halfway
/// into the gaps beside the card so the parts meet, and the timeline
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

/// Draws the waveform `height` tall under the cards laid out in `slots`,
/// and the audio still to come after them in frames `pitch` apart.
/// `current` is the position shown in the viewer, and whether it is live
/// view there.
pub(super) fn waveform_strip(
    ui: &mut egui::Ui,
    peaks: &Peaks,
    fps: u32,
    slots: &[WaveSlot],
    pitch: f32,
    height: f32,
    current: Option<(usize, bool)>,
) {
    let last = slots.last().copied();
    let next = last.map_or(0, |s| s.position + 1);
    let start = last.map_or(ui.cursor().left(), |s| s.right);
    let after = frames_after(peaks.seconds(), fps, next);
    let left = slots.first().map_or(start, |s| s.left);
    let right = start + after as f32 * pitch;
    // The first part starts halfway into the gap before the first card,
    // left of where the strip is laid out.
    let (laid, _) = ui.allocate_exact_size(
        Vec2::new((right - ui.cursor().left()).max(1.0), height),
        Sense::hover(),
    );
    let rect = Rect::from_x_y_ranges(left..=right.max(left + 1.0), laid.y_range());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let painter = ui.painter().with_clip_rect(ui.clip_rect().intersect(rect));
    let clip = painter.clip_rect();
    // One background under every part, so nothing breaks it between cards.
    painter.rect_filled(rect, 0.0, theme::surface());
    let cell = |l: f32, r: f32| Rect::from_x_y_ranges(l..=r, rect.y_range());
    let fps = f64::from(fps.max(1));
    let draw = |area: Rect, position: usize, color: egui::Color32| {
        if area.right() < clip.left() || area.left() > clip.right() {
            return;
        }
        let half_height = area.height() / 2.0 - 1.0;
        let mut x = first_column(area.left(), clip.left(), COLUMN);
        let right = area.right().min(clip.right() + COLUMN);
        while x < right {
            // The last column of a part may be narrower, so it ends where
            // the next part starts.
            let column = COLUMN.min(area.right() - x);
            let along = f64::from((x - area.left()) / area.width());
            let step = f64::from(column / area.width());
            let from = (position as f64 + along) / fps;
            let peak = peaks.between(from, from + step / fps);
            let half = (peak * half_height).max(0.5);
            painter.vline(
                x + column / 2.0,
                (area.center().y - half)..=(area.center().y + half),
                Stroke::new((column - 0.5).max(0.5), color),
            );
            x += column;
        }
    };
    let mut outline = None;
    for slot in slots {
        let area = cell(slot.left, slot.right);
        let color = if slot.live {
            theme::brick_hover()
        } else {
            theme::text_dim()
        };
        draw(area, slot.position, color);
        if current == Some((slot.position, slot.live)) {
            outline = Some(area);
        }
    }
    // What is still to come, fainter, so the animator sees it coming.
    let first = ((clip.left() - start) / pitch).floor() as usize;
    let end = ((clip.right() - start) / pitch).ceil() as usize;
    for index in first..after.min(end) {
        let l = start + index as f32 * pitch;
        draw(
            cell(l, l + pitch),
            next + index,
            theme::text_dim().gamma_multiply(0.5),
        );
    }
    // Drawn last, so the next part's columns do not cover it.
    if let Some(area) = outline {
        painter.rect_stroke(
            area,
            0.0,
            Stroke::new(1.5, theme::text()),
            egui::StrokeKind::Inside,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waveform_slides_open_and_shut() {
        let ctx = egui::Context::default();
        let mut time = 0.0;
        // How open the waveform is after a UI frame `seconds` later.
        let mut after = |seconds: f64, shown: bool| {
            time += seconds;
            let input = egui::RawInput {
                time: Some(time),
                ..Default::default()
            };
            let mut open = 0.0;
            let mut output = ctx.run_ui(input, |ui| open = wave_open(ui.ctx(), shown));
            // No renderer takes the font texture.
            output.textures_delta.clear();
            open
        };
        assert_eq!(after(0.0, true), 1.0);
        assert_eq!(after(1.0, true), 1.0);
        let sliding = after(0.0, false);
        let partway = after(f64::from(WAVE_SLIDE) / 2.0, false);
        assert!(partway > 0.0 && partway < 1.0, "{sliding} {partway}");
        assert_eq!(after(1.0, false), 0.0);
    }

    #[test]
    fn audio_to_come_is_counted_in_frames() {
        // Two seconds at 12 fps is 24 frames; 10 are on cards already.
        assert_eq!(frames_after(2.0, 12, 10), 14);
        assert_eq!(frames_after(2.0, 12, 30), 0);
        // A part of a frame counts as one.
        assert_eq!(frames_after(1.01, 10, 0), 11);
        assert!(WAVE_HEIGHTS.contains(&DEFAULT_WAVE_HEIGHT));
    }
}
