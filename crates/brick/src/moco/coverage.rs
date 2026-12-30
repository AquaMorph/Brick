//! The bar under the ruler that says which frames have an up to date
//! preview, and taking the rest again (MC19).

use eframe::egui::{self, Align2, FontId, Pos2, Rect, Sense, Stroke, Vec2};

use super::*;

/// Height of the bar's row, between the ruler and the lanes.
pub(super) const COVERAGE_HEIGHT: f32 = 24.0;

/// How tall the bar is where the preview is up to date, and where it is
/// not, so the two differ by more than their color.
const CURRENT: f32 = 8.0;
const STALE: f32 = 2.0;

impl MocoTab {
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
            let current = self.preview.current(from);
            let to = (from + 1..last)
                .find(|&index| self.preview.current(index) != current)
                .unwrap_or(last);
            let (height, fill) = if current {
                (CURRENT, theme::text_dim())
            } else {
                (STALE, theme::brick_hover())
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
            response.on_hover_text(if self.preview.current(index) {
                t!("moco-coverage-current", frame = frame)
            } else if self.preview.has(index) {
                t!("moco-coverage-stale", frame = frame)
            } else {
                t!("moco-coverage-missing", frame = frame)
            });
        }
    }

    /// Beside the bar, over the lanes' headers: how many of the shot's
    /// frames are up to date, and Update, which takes the rest.
    pub(super) fn coverage_header(
        &mut self,
        ui: &mut egui::Ui,
        bar: Rect,
        end: usize,
        axes: &[Axis],
        moco: &ShotMoco,
        movers: Movers<'_>,
    ) {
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
        let refused = if self.previewing() {
            Some(t!("moco-update-recording"))
        } else if current == end {
            Some(t!("moco-update-current"))
        } else {
            record_refused(axes, moco, movers)
        };
        let builder = egui::UiBuilder::new()
            .id_salt("moco_update")
            .max_rect(row.shrink2(Vec2::new(6.0, 2.0)))
            .layout(Layout::right_to_left(Align::Center));
        let update = ui.scope_builder(builder, |ui| {
            let enabled = refused.is_none();
            let text = RichText::new(t!("moco-update")).size(12.0);
            let button = egui::Button::new(text)
                .small()
                .stroke(Stroke::new(1.0, theme::border()));
            let response = ui.add_enabled(enabled, button);
            response.widget_info(|| {
                let role = egui::accesskit::Role::Button;
                egui::WidgetInfo::labeled(role, enabled, t!("moco-update-preview"))
            });
            response
                .on_hover_text(t!("moco-update-hint", count = end - current))
                .on_disabled_hover_text(refused.unwrap_or_default())
                .clicked()
        });
        if update.inner {
            self.update_preview(end, moco, axes);
        }
    }
}
