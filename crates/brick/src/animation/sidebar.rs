//! The panel at the right of the Animation tab's viewer, and beside another
//! tab's details, sliding in and out and from one panel to another (AT26,
//! AT28, AU10, AT48, DT16, U12).

use eframe::egui;

use super::viewer::viewer_frame;
use super::xsheet::XSHEET_WIDTHS;

/// What the panel shows. The Audio, Lighting, Cinematography, and MOCO tabs
/// show only the X-sheet and the notes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sidebar {
    #[default]
    None,
    XSheet,
    Reference,
    Drawing,
    Notes,
}

impl Sidebar {
    /// Shows `side`, in the place of what is shown, or hides it when it is
    /// the one shown.
    pub fn toggle(&mut self, side: Sidebar) {
        *self = if *self == side { Sidebar::None } else { side };
    }

    /// Where the panel's button is in the tab bar, from the left (U3).
    fn place(self) -> i8 {
        match self {
            Sidebar::None => 0,
            Sidebar::Reference => 1,
            Sidebar::Drawing => 2,
            Sidebar::XSheet => 3,
            Sidebar::Notes => 4,
        }
    }
}

/// Seconds a panel taking another's place beside the viewer takes to fade
/// in, as long as a tab switch (U12).
const SIDEBAR_SWITCH: f32 = 0.15;

/// How opaque the panel beside the viewer is at `now`, having taken another
/// panel's place at `since`: it fades in, quick at first and slowing to a
/// stop (U12).
fn switch_opacity(since: f64, now: f64) -> f32 {
    let t = ((now - since) as f32 / SIDEBAR_SWITCH).clamp(0.0, 1.0);
    egui::emath::easing::cubic_out(t)
}

/// Points a panel slides in from as it takes another's place.
const SIDEBAR_SLIDE: f32 = 24.0;

/// How far across the panel beside the viewer is drawn, `progress` of the
/// way through taking the place of `from`: it comes in from the side its
/// button is on, from `from`'s, as the tab bar's highlight moves (U12).
fn switch_offset(from: Sidebar, to: Sidebar, progress: f32) -> f32 {
    let side = f32::from((to.place() - from.place()).signum());
    side * SIDEBAR_SLIDE * (1.0 - progress)
}

/// Draws `add_contents` moved `dx` points across, kept within where it would
/// have been drawn. Only what is drawn moves, not where it is laid out or
/// clicked, which a slide this short and quick never shows.
fn slid<R>(ui: &mut egui::Ui, dx: f32, add_contents: impl FnOnce(&mut egui::Ui) -> R) -> R {
    use egui::layers::ShapeIdx;
    let layer = ui.layer_id();
    let bounds = ui.clip_rect();
    let start = ui.ctx().graphics(|g| {
        g.get(layer)
            .map_or(ShapeIdx(0), egui::layers::PaintList::next_idx)
    });
    let inner = add_contents(ui);
    if dx != 0.0 {
        let move_by = egui::emath::TSTransform::from_translation(egui::vec2(dx, 0.0));
        ui.ctx().graphics_mut(|g| {
            let list = g.entry(layer);
            for i in start.0..list.next_idx().0 {
                list.mutate_shape(ShapeIdx(i), |shape| {
                    shape.transform(move_by);
                    shape.clip_rect = shape.clip_rect.intersect(bounds);
                });
            }
        });
    }
    inner
}

/// How the panel was last drawn, for it to slide.
#[derive(Debug)]
pub(super) struct PanelSlide {
    /// Its width, so it is saved only once it stops changing, not while it
    /// slides in or out (AT26).
    drawn: f32,
    /// What it showed last, kept in it while it slides away.
    showing: Sidebar,
    /// When it last switched from one panel to another, in seconds of
    /// egui's clock, and the panel it switched from, which says the side the
    /// new one slides in from.
    switched: f64,
    from: Sidebar,
}

impl Default for PanelSlide {
    fn default() -> Self {
        Self {
            drawn: 0.0,
            showing: Sidebar::XSheet,
            switched: f64::NEG_INFINITY,
            from: Sidebar::XSheet,
        }
    }
}

impl PanelSlide {
    /// Draws the panel at the right of what is left of `ui`, under `id`,
    /// sliding in and out as `side` changes. It can be dragged wider by its
    /// left edge, which sets `width` (AT26). `contents` draws the panel it is
    /// given, which is the last one while the panel slides away. Returns
    /// whether it was dragged shut.
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        id: &str,
        side: Sidebar,
        width: &mut u16,
        contents: impl FnOnce(&mut egui::Ui, Sidebar),
    ) -> bool {
        let open = side != Sidebar::None;
        // One panel taking another's place, while the panel is open, slides
        // in from the side of its button and fades in, as a tab does (U12).
        let now = ui.input(|i| i.time);
        if open && side != self.showing && self.drawn > 0.0 {
            self.switched = now;
            self.from = self.showing;
        }
        if open {
            self.showing = side;
        }
        let fade = switch_opacity(self.switched, now);
        let slide = switch_offset(self.from, self.showing, fade);
        if fade < 1.0 {
            ui.ctx().request_repaint();
        }
        let hidden = egui::Panel::right(egui::IdSalt::new((id, "hidden")))
            .resizable(false)
            .show_separator_line(false)
            .exact_size(0.0)
            .frame(egui::Frame::NONE);
        let widths = f32::from(*XSHEET_WIDTHS.start())..=f32::from(*XSHEET_WIDTHS.end());
        let full = egui::Panel::right(egui::IdSalt::new(id))
            .resizable(true)
            .default_size(f32::from(*width))
            .size_range(widths.clone())
            .frame(viewer_frame());
        let mut still_open = open;
        let drawn =
            egui::Panel::show_switched(ui, &mut still_open, hidden, full, |ui, expanded| {
                if !expanded {
                    return;
                }
                ui.multiply_opacity(fade);
                slid(ui, slide, |ui| contents(ui, self.showing));
            })
            .response
            .rect
            .width();
        // The width is saved once the pointer is let go and the panel has
        // stopped sliding.
        let settled = drawn == self.drawn && !ui.input(|i| i.pointer.any_down());
        if open && settled && widths.contains(&drawn) {
            // In range, so the cast cannot overflow.
            *width = drawn.round() as u16;
        }
        self.drawn = drawn;
        open && !still_open
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panel_taking_anothers_place_fades_in() {
        assert_eq!(switch_opacity(f64::NEG_INFINITY, 0.0), 1.0);
        assert_eq!(switch_opacity(10.0, 10.0), 0.0);
        let halfway = switch_opacity(10.0, 10.0 + f64::from(SIDEBAR_SWITCH) / 2.0);
        assert!(halfway > 0.5 && halfway < 1.0, "eases out: {halfway}");
        assert_eq!(switch_opacity(10.0, 10.0 + f64::from(SIDEBAR_SWITCH)), 1.0);
    }

    #[test]
    fn a_panel_slides_in_from_the_side_of_its_button() {
        // The drawing panel's button is left of the X-sheet's.
        let from_left = switch_offset(Sidebar::XSheet, Sidebar::Drawing, 0.0);
        assert_eq!(from_left, -SIDEBAR_SLIDE);
        let from_right = switch_offset(Sidebar::Reference, Sidebar::XSheet, 0.0);
        assert_eq!(from_right, SIDEBAR_SLIDE);
        let halfway = switch_offset(Sidebar::Reference, Sidebar::XSheet, 0.5);
        assert_eq!(halfway, SIDEBAR_SLIDE / 2.0);
        assert_eq!(switch_offset(Sidebar::XSheet, Sidebar::Drawing, 1.0), 0.0);
    }
}
