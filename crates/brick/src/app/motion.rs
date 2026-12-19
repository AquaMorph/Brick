//! How a tab switch eases rather than snaps (U12): the brick red highlight
//! in the tab bar slides from the old tab to the new one, and the new tab
//! fades in. The highlight of the buttons that pick the panel beside the
//! Animation tab's viewer slides the same way.

use eframe::egui::{Rect, emath::easing};

use super::Tab;

/// Seconds a tab switch takes to settle.
pub const TAB_SWITCH: f32 = 0.15;

/// Where a tab switch is, in step with the frames shown. `T` names what is
/// switched between: the tabs, or the panels beside the viewer.
#[derive(Debug)]
pub struct TabMotion<T = Tab> {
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

    /// How opaque the shown tab is at `now`: it fades in as it is switched
    /// to.
    pub fn opacity(&self, now: f64) -> f32 {
        self.progress(now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{pos2, vec2};

    fn button(x: f32) -> Rect {
        Rect::from_min_size(pos2(x, 0.0), vec2(140.0, 32.0))
    }

    const SETTLED: f64 = TAB_SWITCH as f64;

    #[test]
    fn a_tab_fades_in_as_it_is_switched_to() {
        let mut motion = TabMotion::default();
        motion.show(Some(Tab::Direct), 10.0);
        assert_eq!(motion.opacity(10.0), 0.0);
        let halfway = motion.opacity(10.0 + SETTLED / 2.0);
        assert!(halfway > 0.5 && halfway < 1.0, "eases out: {halfway}");
        assert!(motion.moving(10.0 + SETTLED / 2.0));
        assert_eq!(motion.opacity(10.0 + SETTLED), 1.0);
        assert!(!motion.moving(10.0 + SETTLED));
    }

    /// The buttons of the tabs, 140 points wide with 2 between.
    fn buttons() -> Vec<(Tab, Rect)> {
        Tab::ALL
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
        assert_eq!(motion.opacity(20.0), 1.0);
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
}
