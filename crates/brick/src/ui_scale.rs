//! The size of the whole interface, picked from View > UI Scale (U10).

use eframe::egui;
use serde::{Deserialize, Serialize};

/// A UI scale in percent. Saved as the percentage, and a saved value that is
/// not one of [`UiScale::MENU`] is read as the nearest one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "u16", into = "u16")]
pub struct UiScale(u16);

impl UiScale {
    /// The View > UI Scale entries in order (U10).
    pub const MENU: [UiScale; 8] = [
        UiScale(80),
        UiScale(90),
        UiScale(100),
        UiScale(110),
        UiScale(125),
        UiScale(150),
        UiScale(175),
        UiScale(200),
    ];

    pub fn percent(self) -> u16 {
        self.0
    }

    /// The factor egui multiplies the operating system's scale by.
    pub fn factor(self) -> f32 {
        f32::from(self.0) / 100.0
    }

    pub fn label(self) -> String {
        t!("ui-scale-percent", percent = self.0)
    }
}

impl Default for UiScale {
    fn default() -> Self {
        UiScale(100)
    }
}

impl From<u16> for UiScale {
    fn from(percent: u16) -> Self {
        Self::MENU
            .into_iter()
            .min_by_key(|scale| scale.0.abs_diff(percent))
            .unwrap_or_default()
    }
}

impl From<UiScale> for u16 {
    fn from(scale: UiScale) -> Self {
        scale.0
    }
}

/// Applies the scale on top of the operating system's display scaling. Only
/// the menu changes the scale, so egui's own zoom shortcuts are turned off.
pub fn apply(ctx: &egui::Context, scale: UiScale) {
    ctx.options_mut(|o| o.zoom_with_keyboard = false);
    if ctx.zoom_factor() != scale.factor() {
        ctx.set_zoom_factor(scale.factor());
    }
}

/// The minimum window size in points for a scale, so the layouts always get
/// at least the space of the minimum supported window (U4) and the window is
/// never made smaller than it on screen, as far as the monitor allows.
/// `monitor` is the monitor's size in points at that scale.
pub fn min_window_size(min: egui::Vec2, scale: UiScale, monitor: Option<egui::Vec2>) -> egui::Vec2 {
    let size = min / scale.factor().min(1.0);
    match monitor {
        Some(monitor) => size.min(monitor),
        None => size,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_percentages_read_as_the_nearest_scale() {
        assert_eq!(UiScale::from(100), UiScale::default());
        assert_eq!(UiScale::from(130).percent(), 125);
        assert_eq!(UiScale::from(10).percent(), 80);
        assert_eq!(UiScale::from(1000).percent(), 200);
    }

    #[test]
    fn min_window_size_keeps_the_layout_space() {
        let min = egui::vec2(1280.0, 720.0);
        // Larger scales keep 1280x720 points of layout, which is larger on
        // screen.
        assert_eq!(min_window_size(min, UiScale(150), None), min);
        // Smaller scales keep the window 1280x720 on screen.
        assert_eq!(
            min_window_size(min, UiScale(80), None),
            egui::vec2(1600.0, 900.0)
        );
        // Never larger than the monitor.
        let monitor = egui::vec2(960.0, 540.0);
        assert_eq!(min_window_size(min, UiScale(200), Some(monitor)), monitor);
    }
}
