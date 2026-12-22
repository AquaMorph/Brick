//! A captured frame going from the viewer to its card in the timeline
//! (AT49).

use eframe::egui::{self, Color32, Rect, Stroke, StrokeKind};

use crate::camera::Cameras;
use crate::theme;
use brick_project::{Preview, Project, TakeId};

use super::frame_cache::{FrameKey, Slot};
use super::timeline::cropped;
use super::{AnimationTab, View};

/// Seconds the frame takes to reach its card, as long as a tab switch
/// (U12).
const LANDING: f64 = 0.15;

/// The most seconds the frame waits to be decoded. One that takes longer
/// shows in its card without moving there, rather than setting off late.
const LANDING_WAIT: f64 = 0.5;

/// A captured frame on its way to its card.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Landing {
    /// The frame's image.
    number: u32,
    /// When the tab first drew it, in seconds of egui's clock.
    asked: Option<f64>,
    /// When it set off, once it was decoded.
    started: Option<f64>,
    /// Its image's place in the timeline as last drawn, if it is in sight.
    card: Option<Rect>,
}

impl Landing {
    /// How far the frame is on its way at `now`, quick at first and slowing
    /// to a stop, or `None` once it is there.
    fn progress(&self, now: f64) -> Option<f32> {
        let elapsed = self.started.map_or(0.0, |since| now - since);
        (elapsed < LANDING)
            .then(|| egui::emath::easing::cubic_out((elapsed / LANDING).max(0.0) as f32))
    }
}

/// The rectangle `t` of the way from `from` to `to`.
fn between(from: Rect, to: Rect, t: f32) -> Rect {
    Rect::from_min_max(from.min.lerp(to.min, t), from.max.lerp(to.max, t))
}

impl AnimationTab {
    /// Sends the frame with image `number`, just captured, to its card
    /// (AT49).
    pub(super) fn land(&mut self, number: u32) {
        self.landing = Some(Landing {
            number,
            asked: None,
            started: None,
            card: None,
        });
    }

    /// Whether a frame is on its way to its card (AT49).
    #[cfg(test)]
    pub fn is_landing(&self) -> bool {
        self.landing.is_some()
    }

    /// Notes that the tab is being drawn. A frame captured while another
    /// tab was shown is in its card already when this one is shown again.
    pub(super) fn landing_drawn(&mut self, ctx: &egui::Context) {
        let pass = ctx.cumulative_pass_nr();
        if pass > self.drawn_pass + 1 {
            self.landing = None;
        }
        self.drawn_pass = pass;
        if let Some(landing) = &mut self.landing {
            landing.card = None;
        }
    }

    /// Whether the card of the frame with image `number`, drawn in `rect`,
    /// is left empty for the frame on its way to it.
    pub(super) fn landing_on(&mut self, number: u32, rect: Rect) -> bool {
        match &mut self.landing {
            Some(landing) if landing.number == number => {
                landing.card = Some(rect);
                true
            }
            _ => false,
        }
    }

    /// The image to keep decoded for the frame on its way.
    pub(super) fn landing_key(&self) -> Option<FrameKey> {
        self.landing
            .map(|landing| FrameKey::play(landing.number, Preview::Low))
    }

    /// Draws the frame on its way from the viewer, `area`, to its card, over
    /// everything else in the tab. It gives way to anything else the viewer
    /// shows, and to live view gone black for a capture, which nothing may
    /// light (C18).
    pub(super) fn paint_landing(
        &mut self,
        ui: &egui::Ui,
        area: Rect,
        project: &Project,
        take: TakeId,
        cameras: &Cameras,
    ) {
        let Some(mut landing) = self.landing.take() else {
            return;
        };
        let live = self.view == View::Live && self.playback.is_none() && self.black.is_none();
        let now = ui.input(|i| i.time);
        let asked = *landing.asked.get_or_insert(now);
        let late = landing.started.is_none() && now - asked > LANDING_WAIT;
        let (Some(card), Some(progress), true) = (
            landing.card,
            landing.progress(now),
            live && !late && !cameras.is_blacked_out(),
        ) else {
            // Its card was left empty, so it is drawn again with the image.
            ui.ctx().request_repaint();
            return;
        };

        let key = FrameKey::play(landing.number, Preview::Low);
        let path = project.frame_path(take, landing.number, Preview::Low);
        self.frames.request(key, path, 0);
        // The card's own image has to be ready too, to take over from it.
        let thumb = FrameKey::thumb(landing.number);
        let failed = |key| matches!(self.frames.slot(key), Some(Slot::Failed(_)));
        if failed(&key) || failed(&thumb) {
            ui.ctx().request_repaint();
            return;
        }
        if let (Some(texture), Some(_)) = (self.frames.ready(&key), self.frames.ready(&thumb)) {
            // It is a screen refresh on its way when first drawn, so it never
            // covers live view whole.
            let refresh = f64::from(ui.input(|i| i.predicted_dt));
            landing
                .started
                .get_or_insert(now - refresh.min(LANDING / 2.0));
            let progress = landing.progress(now).unwrap_or(progress);
            let (from, from_uv) = self.place(area, texture, project);
            let (to, to_uv) = cropped(card, texture.aspect_ratio());
            let rect = between(from, to, progress);
            let uv = between(from_uv, to_uv, progress);
            let painter = ui.painter();
            painter.image(texture.id(), rect, uv, Color32::WHITE);
            let stroke = Stroke::new(1.0, theme::border());
            painter.rect_stroke(rect, 0.0, stroke, StrokeKind::Inside);
            ui.ctx().request_repaint();
        } else {
            // Decoding wakes the window when it is done, and otherwise it
            // is given up on.
            let left = (LANDING_WAIT - (now - asked)).max(0.0) as f32;
            ui.ctx().request_repaint_after_secs(left + 0.01);
        }
        self.landing = Some(landing);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_landing_is_quick_at_first_and_stops_within_a_tab_switch() {
        let mut landing = Landing {
            number: 1,
            asked: Some(0.0),
            started: None,
            card: None,
        };
        // Waiting to be decoded, it has not set off.
        assert_eq!(landing.progress(5.0), Some(0.0));
        landing.started = Some(5.0);
        assert_eq!(landing.progress(5.0), Some(0.0));
        let halfway = landing.progress(5.0 + LANDING / 2.0).unwrap();
        assert!(halfway > 0.5 && halfway < 1.0, "eases out: {halfway}");
        assert_eq!(landing.progress(5.0 + LANDING + 0.001), None);
    }

    #[test]
    fn a_frame_captured_while_the_tab_is_hidden_does_not_land_later() {
        let ctx = egui::Context::default();
        let mut tab = AnimationTab::default();
        let pass = |mut tab: Option<&mut AnimationTab>| {
            let output = ctx.run_ui(Default::default(), |ui| {
                if let Some(tab) = &mut tab {
                    tab.landing_drawn(ui.ctx());
                }
            });
            output.drop_without_applying_deltas();
        };
        pass(Some(&mut tab));
        tab.land(1);
        pass(Some(&mut tab));
        assert!(tab.landing.is_some());
        pass(None);
        pass(Some(&mut tab));
        assert!(tab.landing.is_none());
    }
}
