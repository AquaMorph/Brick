//! A picture just captured going from the viewer to its card, in the
//! Animation tab's timeline (AT49) or the Cinematography tab's strip of
//! test shots (CT22).

use eframe::egui::{self, Color32, Rect, Stroke, StrokeKind};

use crate::theme;

/// Seconds the picture takes to reach its card, as long as a tab switch
/// (U12).
const LANDING: f64 = 0.15;

/// The most seconds the picture waits to be decoded. One that takes longer
/// shows in its card without moving there, rather than setting off late.
const LANDING_WAIT: f64 = 0.5;

/// A captured picture on its way to its card.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Flight {
    /// The picture's number.
    number: u32,
    /// When the tab first drew it, in seconds of egui's clock.
    asked: Option<f64>,
    /// When it set off, once it was decoded.
    started: Option<f64>,
    /// Its place in its card as last drawn, if it is in sight.
    card: Option<Rect>,
}

impl Flight {
    /// How far the picture is on its way at `now`, quick at first and
    /// slowing to a stop, or `None` once it is there.
    fn progress(&self, now: f64) -> Option<f32> {
        let elapsed = self.started.map_or(0.0, |since| now - since);
        (elapsed < LANDING)
            .then(|| egui::emath::easing::cubic_out((elapsed / LANDING).max(0.0) as f32))
    }
}

/// The picture to move, as far as it is decoded.
pub(crate) enum Picture {
    Loading,
    Failed,
    /// Decoded, for the card as well, to take over from it.
    Ready {
        texture: egui::TextureId,
        /// Where it is in the viewer, and the part of it shown there.
        from: (Rect, Rect),
        /// Where it is in its card, and the part of it shown there.
        to: (Rect, Rect),
    },
}

/// The rectangle `t` of the way from `from` to `to`.
fn between(from: Rect, to: Rect, t: f32) -> Rect {
    Rect::from_min_max(from.min.lerp(to.min, t), from.max.lerp(to.max, t))
}

/// The picture a tab last captured, while it is on its way to its card.
#[derive(Default)]
pub(crate) struct Landing {
    flight: Option<Flight>,
    /// The pass of the window the tab was last drawn in, which tells when
    /// another tab was shown meanwhile.
    drawn_pass: u64,
}

impl Landing {
    /// Sends picture `number`, just captured, to its card.
    pub fn land(&mut self, number: u32) {
        self.flight = Some(Flight {
            number,
            asked: None,
            started: None,
            card: None,
        });
    }

    /// Gives up on the picture on its way, which shows in its card.
    pub fn clear(&mut self) {
        self.flight = None;
    }

    /// The picture on its way, if one is.
    pub fn number(&self) -> Option<u32> {
        self.flight.map(|flight| flight.number)
    }

    /// Notes that the tab is being drawn. A picture captured while another
    /// tab was shown is in its card already when this one is shown again,
    /// and one that has arrived is drawn there from this pass on, so its
    /// card never blinks.
    pub fn drawn(&mut self, ctx: &egui::Context) {
        let pass = ctx.cumulative_pass_nr();
        let now = ctx.input(|i| i.time);
        let arrived = self.flight.is_some_and(|f| f.progress(now).is_none());
        if arrived || pass > self.drawn_pass + 1 {
            self.flight = None;
        }
        self.drawn_pass = pass;
        if let Some(flight) = &mut self.flight {
            flight.card = None;
        }
    }

    /// Whether the card of picture `number`, drawn in `rect`, is left empty
    /// for the picture on its way to it.
    pub fn on(&mut self, number: u32, rect: Rect) -> bool {
        match &mut self.flight {
            Some(flight) if flight.number == number => {
                flight.card = Some(rect);
                true
            }
            _ => false,
        }
    }

    /// Draws the picture on its way over everything drawn before it, while
    /// the viewer is still `shown` as the capture left it. `picture` finds
    /// it by its number and where its card is.
    pub fn paint(
        &mut self,
        ui: &egui::Ui,
        shown: bool,
        picture: impl FnOnce(u32, Rect) -> Picture,
    ) {
        let Some(mut flight) = self.flight.take() else {
            return;
        };
        // Whatever becomes of it, its card is drawn again: with the picture
        // moved, or in it.
        let ctx = ui.ctx();
        let now = ui.input(|i| i.time);
        let first = flight.asked.is_none();
        let asked = *flight.asked.get_or_insert(now);
        let late = flight.started.is_none() && now - asked > LANDING_WAIT;
        if !shown || late || flight.progress(now).is_none() {
            ctx.request_repaint();
            return;
        }
        let Some(card) = flight.card else {
            // The cards may only scroll to a new one in the next pass.
            if first {
                self.flight = Some(flight);
            }
            ctx.request_repaint();
            return;
        };
        match picture(flight.number, card) {
            Picture::Failed => {
                ctx.request_repaint();
                return;
            }
            Picture::Loading => {
                // Decoding wakes the window when it is done, and otherwise
                // it is given up on.
                let left = (LANDING_WAIT - (now - asked)).max(0.0) as f32;
                ctx.request_repaint_after_secs(left + 0.01);
            }
            Picture::Ready { texture, from, to } => {
                // It is a screen refresh on its way when first drawn, so it
                // never covers the viewer whole.
                let refresh = f64::from(ui.input(|i| i.predicted_dt));
                flight
                    .started
                    .get_or_insert(now - refresh.min(LANDING / 2.0));
                let progress = flight.progress(now).unwrap_or(1.0);
                let rect = between(from.0, to.0, progress);
                let uv = between(from.1, to.1, progress);
                let painter = ui.painter();
                painter.image(texture, rect, uv, Color32::WHITE);
                let stroke = Stroke::new(1.0, theme::border());
                painter.rect_stroke(rect, 0.0, stroke, StrokeKind::Inside);
                ctx.request_repaint();
            }
        }
        self.flight = Some(flight);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_landing_is_quick_at_first_and_stops_within_a_tab_switch() {
        let mut flight = Flight {
            number: 1,
            asked: Some(0.0),
            started: None,
            card: None,
        };
        // Waiting to be decoded, it has not set off.
        assert_eq!(flight.progress(5.0), Some(0.0));
        flight.started = Some(5.0);
        assert_eq!(flight.progress(5.0), Some(0.0));
        let halfway = flight.progress(5.0 + LANDING / 2.0).unwrap();
        assert!(halfway > 0.5 && halfway < 1.0, "eases out: {halfway}");
        assert_eq!(flight.progress(5.0 + LANDING + 0.001), None);
    }

    #[test]
    fn a_picture_captured_while_the_tab_is_hidden_does_not_land_later() {
        let ctx = egui::Context::default();
        let mut landing = Landing::default();
        let pass = |mut landing: Option<&mut Landing>| {
            let output = ctx.run_ui(Default::default(), |ui| {
                if let Some(landing) = &mut landing {
                    landing.drawn(ui.ctx());
                }
            });
            output.drop_without_applying_deltas();
        };
        pass(Some(&mut landing));
        landing.land(1);
        pass(Some(&mut landing));
        assert_eq!(landing.number(), Some(1));
        pass(None);
        pass(Some(&mut landing));
        assert_eq!(landing.number(), None);
    }

    #[test]
    fn a_card_is_never_empty_once_its_picture_has_arrived() {
        let ctx = egui::Context::default();
        let mut landing = Landing::default();
        landing.land(1);
        let mut moved = 0;
        for pass in 0..30 {
            let input = egui::RawInput {
                time: Some(f64::from(pass) / 60.0),
                ..Default::default()
            };
            let output = ctx.run_ui(input, |ui| {
                landing.drawn(ui.ctx());
                let empty = landing.on(1, Rect::ZERO);
                let mut drawn = false;
                landing.paint(ui, true, |_, card| {
                    drawn = true;
                    Picture::Ready {
                        texture: egui::TextureId::default(),
                        from: (card, card),
                        to: (card, card),
                    }
                });
                assert_eq!(empty, drawn, "pass {pass}");
                moved += usize::from(drawn);
            });
            output.drop_without_applying_deltas();
        }
        assert!((5..=10).contains(&moved), "{moved}");
        assert_eq!(landing.number(), None);
    }

    #[test]
    fn a_picture_whose_card_stays_out_of_sight_is_given_up_on() {
        let ctx = egui::Context::default();
        let mut landing = Landing::default();
        landing.land(1);
        for expected in [Some(1), None] {
            let output = ctx.run_ui(Default::default(), |ui| {
                landing.paint(ui, true, |_, _| Picture::Loading);
            });
            output.drop_without_applying_deltas();
            assert_eq!(landing.number(), expected);
        }
    }
}
