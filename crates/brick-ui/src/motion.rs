//! How a tab switch eases rather than snaps (U12): the brick red highlight
//! in the tab bar slides from the old tab to the new one, and the new tab
//! fades in. The highlight of the buttons that pick the panel beside the
//! Animation tab's viewer slides the same way. The fill of a button that
//! shows progress glides too (MC6).

use egui::{Rect, emath::easing};

use crate::theme;

/// Seconds a tab switch takes to settle.
pub const TAB_SWITCH: f32 = 0.15;

/// Where a tab switch is, in step with the frames shown. `T` names what is
/// switched between: the tabs, or the panels beside the viewer.
#[derive(Debug)]
pub struct TabMotion<T> {
    /// The tab shown, if any: none while no project is open.
    shown: Option<T>,
    /// When `shown` was switched to, in seconds of egui's clock.
    since: f64,
    /// Where the highlight was when the switch began, if it was showing.
    from: Option<Rect>,
    /// Where the highlight was painted last.
    highlight: Option<Rect>,
}

impl<T> Default for TabMotion<T> {
    fn default() -> Self {
        Self {
            shown: None,
            since: 0.0,
            from: None,
            highlight: None,
        }
    }
}

impl<T: Copy + PartialEq> TabMotion<T> {
    /// Follows the tab shown at `now`, starting a switch when it changed.
    pub fn show(&mut self, tab: Option<T>, now: f64) {
        if tab == self.shown {
            return;
        }
        self.shown = tab;
        self.since = now;
        // A switch from no tab, as a project opens, has no highlight to
        // slide from, so it starts on the tab.
        self.from = self.highlight.filter(|_| tab.is_some());
        if tab.is_none() {
            self.highlight = None;
        }
    }

    /// How far the switch is at `now`, from 0 as it begins to 1 once it has
    /// settled, quick at first and slowing to a stop.
    pub fn progress(&self, now: f64) -> f32 {
        let t = ((now - self.since) as f32 / TAB_SWITCH).clamp(0.0, 1.0);
        easing::cubic_out(t)
    }

    /// Whether the switch is still under way at `now`, so another frame is
    /// wanted.
    pub fn moving(&self, now: f64) -> bool {
        self.progress(now) < 1.0
    }

    /// Where to paint the highlight at `now`, over the shown tab's button
    /// among `buttons`, each tab's as laid out.
    pub fn highlight(&mut self, buttons: &[(T, Rect)], now: f64) -> Option<Rect> {
        let (_, to) = buttons.iter().find(|(tab, _)| Some(*tab) == self.shown)?;
        let rect = match self.from {
            Some(from) => {
                let t = self.progress(now);
                Rect::from_min_max(from.min.lerp(to.min, t), from.max.lerp(to.max, t))
            }
            None => *to,
        };
        self.highlight = Some(rect);
        self.highlight
    }
}

/// Paints what `paint` draws in the tab bar's text color beside the
/// highlight, and in the color on brick red where it is over it, so a title
/// the highlight is passing is lit only where it is under it (U12).
pub fn paint_lit(
    painter: &egui::Painter,
    highlight: Option<egui::Rect>,
    unlit: egui::Color32,
    paint: impl Fn(&egui::Painter, egui::Color32),
) {
    let Some(lit) = highlight else {
        paint(painter, unlit);
        return;
    };
    let clip = painter.clip_rect();
    let beside = [
        egui::Rect::from_x_y_ranges(clip.left()..=lit.left(), clip.y_range()),
        egui::Rect::from_x_y_ranges(lit.right()..=clip.right(), clip.y_range()),
    ];
    for side in beside.into_iter().filter(|side| side.width() > 0.0) {
        paint(&painter.with_clip_rect(side), unlit);
    }
    paint(&painter.with_clip_rect(lit), theme::on_brick());
}

/// Seconds [`ProgressMotion`] takes to cover most of the way to where the
/// work has got.
const PROGRESS_EASE: f32 = 0.12;

/// How far along some work is as it is painted: it glides to how far the
/// work has got, and never goes back.
#[derive(Debug, Default)]
pub struct ProgressMotion {
    share: f32,
    begun: f32,
}

impl ProgressMotion {
    /// Follows work that is `share` along, from 0 to 1, `dt` seconds after
    /// it was last painted.
    pub fn follow(&mut self, share: f32, dt: f32) {
        let ease = 1.0 - (-dt.max(0.0) / PROGRESS_EASE).exp();
        self.share += (share.clamp(0.0, 1.0) - self.share).max(0.0) * ease;
        self.begun += (1.0 - self.begun) * ease;
    }

    /// Starts over, for other work.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// How far along to paint the work, from 0 to 1.
    pub fn share(&self) -> f32 {
        self.share
    }

    /// How far what shows the progress has come in, from 0 as the work
    /// begins to 1.
    pub fn begun(&self) -> f32 {
        self.begun
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{pos2, vec2};

    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Tab {
        Direct,
        Audio,
        Export,
    }

    fn button(x: f32) -> Rect {
        Rect::from_min_size(pos2(x, 0.0), vec2(140.0, 32.0))
    }

    const SETTLED: f64 = TAB_SWITCH as f64;

    #[test]
    fn a_tab_fades_in_as_it_is_switched_to() {
        let mut motion = TabMotion::default();
        motion.show(Some(Tab::Direct), 10.0);
        assert_eq!(motion.progress(10.0), 0.0);
        let halfway = motion.progress(10.0 + SETTLED / 2.0);
        assert!(halfway > 0.5 && halfway < 1.0, "eases out: {halfway}");
        assert!(motion.moving(10.0 + SETTLED / 2.0));
        assert_eq!(motion.progress(10.0 + SETTLED), 1.0);
        assert!(!motion.moving(10.0 + SETTLED));
    }

    /// The buttons of the tabs, 140 points wide with 2 between.
    fn buttons() -> Vec<(Tab, Rect)> {
        [Tab::Direct, Tab::Audio, Tab::Export]
            .into_iter()
            .enumerate()
            .map(|(i, tab)| (tab, button(i as f32 * 142.0)))
            .collect()
    }

    #[test]
    fn showing_the_same_tab_again_starts_nothing() {
        let mut motion = TabMotion::default();
        motion.show(Some(Tab::Direct), 10.0);
        motion.show(Some(Tab::Direct), 20.0);
        assert_eq!(motion.progress(20.0), 1.0);
    }

    #[test]
    fn the_highlight_slides_from_the_old_tab_to_the_new() {
        let mut motion = TabMotion::default();
        motion.show(Some(Tab::Direct), 0.0);
        // As a project opens the highlight starts on its tab.
        assert_eq!(motion.highlight(&buttons(), 0.0), Some(button(0.0)));
        motion.show(Some(Tab::Audio), 1.0);
        assert_eq!(motion.highlight(&buttons(), 1.0), Some(button(0.0)));
        let between = motion.highlight(&buttons(), 1.0 + SETTLED / 2.0).unwrap();
        assert!(between.left() > 71.0 && between.left() < 142.0);
        assert_eq!(
            motion.highlight(&buttons(), 1.0 + SETTLED),
            Some(button(142.0))
        );
    }

    #[test]
    fn a_switch_during_a_switch_slides_on_from_where_the_highlight_is() {
        let mut motion = TabMotion::default();
        motion.show(Some(Tab::Direct), 0.0);
        motion.highlight(&buttons(), 0.0);
        motion.show(Some(Tab::Export), 1.0);
        let at = 1.0 + SETTLED / 3.0;
        let midway = motion.highlight(&buttons(), at);
        motion.show(Some(Tab::Audio), at);
        assert_eq!(motion.highlight(&buttons(), at), midway);
    }

    #[test]
    fn a_project_opened_after_one_closed_starts_on_its_tab() {
        let mut motion = TabMotion::default();
        motion.show(Some(Tab::Export), 0.0);
        motion.highlight(&buttons(), 0.0);
        motion.show(None, 5.0);
        motion.show(Some(Tab::Direct), 6.0);
        assert_eq!(motion.highlight(&buttons(), 6.0), Some(button(0.0)));
    }

    /// MC6: progress glides on however often it is painted, and not back.
    #[test]
    fn progress_glides_and_never_goes_back() {
        let mut coarse = ProgressMotion::default();
        coarse.follow(0.5, 0.1);
        let mut fine = ProgressMotion::default();
        for _ in 0..10 {
            fine.follow(0.5, 0.01);
        }
        assert!((coarse.share() - fine.share()).abs() < 1e-4);
        assert!(coarse.share() > 0.0 && coarse.share() < 0.5);
        let had = coarse.share();
        coarse.follow(0.0, 0.1);
        assert_eq!(coarse.share(), had);
        coarse.follow(1.0, 10.0);
        assert!(coarse.share() > 0.999 && coarse.begun() > 0.999);
        coarse.reset();
        assert_eq!((coarse.share(), coarse.begun()), (0.0, 0.0));
    }
}
