//! The bar under the ruler that says which frames have an up to date
//! preview, and how many do (MC19), and which the rig cannot get to (MC28).

use eframe::egui::{self, Align2, FontId, Pos2, Rect, Sense, Stroke, Vec2};

use super::*;

/// Height of the bar's row, between the ruler and the lanes.
pub(super) const COVERAGE_HEIGHT: f32 = 24.0;

/// How tall the bar is where the preview is up to date, where a draft holds
/// an earlier frame, and where there is none to show, so they differ by more
/// than their color.
const CURRENT: f32 = 8.0;
const HELD: f32 = 4.0;
const STALE: f32 = 2.0;

/// What the bar says of a frame.
#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    /// A motor would go past its limits there, preview or not.
    Past,
    Current,
    /// A draft shows the frame before it there (MC29).
    Held,
    Stale,
}

impl MocoTab {
    fn state(&self, index: usize) -> State {
        if self.plan.past(index).next().is_some() {
            State::Past
        } else if self.preview.current(index) {
            State::Current
        } else if self.preview.source(index).is_some() {
            State::Held
        } else {
            State::Stale
        }
    }

    /// The bar in `row`, frame by frame up to `end`. Pressing or dragging it
    /// moves the playhead, as on the ruler.
    pub(super) fn coverage(&mut self, ui: &egui::Ui, row: Rect, end: usize, moco: &ShotMoco) {
        let id = egui::Id::unique("moco_coverage");
        let response = ui.interact(row, id, Sense::click_and_drag());
        if self.timeline.scrub(&response, row.left()) {
            self.timeline.playhead = self.timeline.playhead.min(*FRAMES.end() as usize - 1);
            self.follow_frame(moco);
        }
        let painter = ui.painter_at(row);
        painter.rect_filled(row, 0.0, theme::surface());
        painter.hline(
            row.x_range(),
            row.bottom() - 0.5,
            Stroke::new(1.0, theme::border()),
        );
        let zoom = self.timeline.zoom;
        let x = |index: usize| row.left() + index as f32 * zoom;
        let clip = ui.clip_rect();
        let last = (self.timeline.index_at(clip.right(), row.left()) + 1).min(end);
        let bottom = row.center().y + CURRENT / 2.0;
        let mut from = self.timeline.index_at(clip.left(), row.left());
        // Frames alike in a row are one piece.
        while from < last {
            let state = self.state(from);
            let to = (from + 1..last)
                .find(|&index| self.state(index) != state)
                .unwrap_or(last);
            let (height, fill) = match state {
                State::Past => (CURRENT, theme::brick_hover()),
                State::Current => (CURRENT, theme::text_dim()),
                State::Held => (HELD, theme::text_dim()),
                State::Stale => (STALE, theme::brick_hover()),
            };
            let piece = Rect::from_x_y_ranges(x(from)..=x(to), bottom - height..=bottom);
            painter.rect_filled(piece, 0.0, fill);
            from = to;
        }
        painter.vline(
            x(self.timeline.playhead) + zoom / 2.0,
            row.y_range(),
            Stroke::new(1.5, theme::brick_hover()),
        );
        let hovered = response
            .hover_pos()
            .map(|pointer| self.timeline.index_at(pointer.x, row.left()))
            .filter(|&index| index < end);
        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
        if let Some(index) = hovered {
            let frame = index + 1;
            response.on_hover_text(if let Some(names) = self.past_names(index) {
                t!("moco-coverage-past", frame = frame, names = names)
            } else if self.preview.current(index) {
                t!("moco-coverage-current", frame = frame)
            } else if let Some(from) = self.preview.source(index) {
                t!("moco-coverage-held", frame = frame, from = from + 1)
            } else if self.preview.has(index) {
                t!("moco-coverage-stale", frame = frame)
            } else {
                t!("moco-coverage-missing", frame = frame)
            });
        }
    }

    /// Beside the bar, over the lanes' headers: how many of the shot's
    /// frames are up to date.
    pub(super) fn coverage_header(&self, ui: &egui::Ui, bar: Rect, end: usize) {
        let row = Rect::from_min_size(
            Pos2::new(ui.clip_rect().left(), bar.top()),
            Vec2::new(HEADER_WIDTH, bar.height()),
        );
        // The bar scrolls under it, and takes no pointer there.
        ui.interact(
            row,
            egui::Id::unique("moco_coverage_header"),
            Sense::click(),
        );
        let painter = ui.painter_at(row);
        painter.rect_filled(row, 0.0, theme::surface());
        painter.hline(
            row.x_range(),
            row.bottom() - 0.5,
            Stroke::new(1.0, theme::border()),
        );
        let font = FontId::proportional(12.0);
        let at = Pos2::new(row.left() + 12.0, row.center().y);
        let label = painter.text(
            at,
            Align2::LEFT_CENTER,
            t!("moco-coverage"),
            font.clone(),
            theme::text_dim(),
        );
        if end == 0 {
            return;
        }
        let current = self.preview.count(end);
        painter.text(
            Pos2::new(label.right() + 8.0, at.y),
            Align2::LEFT_CENTER,
            t!("moco-coverage-count", current = current, of = end),
            font,
            theme::text(),
        );
    }
}
