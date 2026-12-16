//! The badge over live view while the MOCO rig moves into position
//! (MC8).

use std::time::Duration;

use eframe::egui::{self, Color32, FontId, Pos2, Rect, Vec2};

use crate::theme;

use super::AnimationTab;

/// The size of the rig badge's text, room around it, its brick band, and
/// its distance from the corner of live view (MC8).
const RIG_TEXT: f32 = 13.0;
const RIG_PADDING: Vec2 = Vec2::new(12.0, 7.0);
const RIG_BAND: f32 = 4.0;
const RIG_MARGIN: f32 = 12.0;

/// The MOCO rig on its way into position, as the Animation tab shows it
/// (MC8).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RigMove {
    /// About how long it has left to settle.
    pub left: Duration,
    /// How long it is given to settle in all.
    pub total: Duration,
    /// Whether a capture waits for it.
    pub holding: bool,
}

impl AnimationTab {
    /// Where the MOCO rig is, so live view and the capture button can say
    /// how long it has left (MC8).
    pub fn set_rig(&mut self, rig: Option<RigMove>) {
        self.rig = rig;
    }

    /// A badge in the top right corner of live view while the rig moves
    /// into position, flat and square as the program's panels are, saying
    /// about how many seconds it has left, over a brick band along its
    /// bottom edge that empties from the right as the rig settles. It is as
    /// wide as its longest count, so it holds still as it counts down
    /// (MC8).
    pub(super) fn paint_rig(&self, painter: &egui::Painter, frame: Rect) {
        let Some(rig) = self.rig else {
            return;
        };
        let label = |left: Duration| {
            let seconds = format!("{:.1}", left.as_secs_f32());
            if rig.holding {
                t!("anim-rig-holding", seconds = seconds)
            } else {
                t!("anim-rig-moving", seconds = seconds)
            }
        };
        let font = FontId::proportional(RIG_TEXT);
        let galley = painter.layout_no_wrap(label(rig.left), font.clone(), theme::ON_IMAGE);
        let widest = painter
            .layout_no_wrap(label(rig.total.max(rig.left)), font, theme::ON_IMAGE)
            .size()
            .x
            .max(galley.size().x);
        let size = Vec2::new(
            widest + 2.0 * RIG_PADDING.x,
            galley.size().y + 2.0 * RIG_PADDING.y + RIG_BAND,
        );
        let rect = Rect::from_min_size(
            Pos2::new(
                frame.right() - size.x - RIG_MARGIN,
                frame.top() + RIG_MARGIN,
            ),
            size,
        );
        painter.rect_filled(rect, 0.0, Color32::from_black_alpha(200));
        painter.galley(rect.min + RIG_PADDING, galley, theme::ON_IMAGE);
        // The band along the bottom: the time left in bright brick, the time
        // had in a dim brick.
        let share = if rig.total.is_zero() {
            0.0
        } else {
            (rig.left.as_secs_f32() / rig.total.as_secs_f32()).clamp(0.0, 1.0)
        };
        // Inside the frame, so the frame stays whole around it.
        let band = Rect::from_min_max(
            Pos2::new(rect.left() + 1.0, rect.bottom() - 1.0 - RIG_BAND),
            Pos2::new(rect.right() - 1.0, rect.bottom() - 1.0),
        );
        painter.rect_filled(band, 0.0, theme::brick().gamma_multiply(0.3));
        painter.rect_filled(
            Rect::from_min_size(band.min, Vec2::new(band.width() * share, band.height())),
            0.0,
            theme::brick_hover(),
        );
        painter.rect_stroke(
            rect,
            0.0,
            egui::Stroke::new(1.0, theme::brick()),
            egui::StrokeKind::Inside,
        );
    }
}
