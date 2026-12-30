//! The flat themes with brick red accents (U1, U2, U8).
//!
//! The colors of the active theme are read through the functions in this
//! module, so drawing code never holds on to a color from an earlier theme.

use std::sync::RwLock;

use egui::{self, Color32, CornerRadius, Stroke, Visuals};
use serde::{Deserialize, Serialize};

/// A theme the user can pick from View > Theme (U8, U9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ThemeChoice {
    #[default]
    Black,
    DarkGray,
    Light,
    HighContrast,
    /// Black or Light, following the operating system's dark mode setting.
    System,
}

impl ThemeChoice {
    /// The View > Theme entries in order (U9).
    pub const MENU: [ThemeChoice; 5] = [
        ThemeChoice::Black,
        ThemeChoice::DarkGray,
        ThemeChoice::Light,
        ThemeChoice::HighContrast,
        ThemeChoice::System,
    ];

    pub fn label(self) -> String {
        match self {
            ThemeChoice::Black => t!("theme-black"),
            ThemeChoice::DarkGray => t!("theme-dark-gray"),
            ThemeChoice::Light => t!("theme-light"),
            ThemeChoice::HighContrast => t!("theme-high-contrast"),
            ThemeChoice::System => t!("theme-system"),
        }
    }

    /// The palette to draw with, given the operating system's dark mode
    /// setting when it is known.
    pub fn palette(self, system: Option<egui::Theme>) -> Palette {
        match self {
            ThemeChoice::Black => BLACK,
            ThemeChoice::DarkGray => DARK_GRAY,
            ThemeChoice::Light => LIGHT,
            ThemeChoice::HighContrast => HIGH_CONTRAST,
            ThemeChoice::System => match system {
                Some(egui::Theme::Light) => LIGHT,
                Some(egui::Theme::Dark) | None => BLACK,
            },
        }
    }
}

/// The colors of a theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    /// Whether the theme is dark, which picks egui's base visuals.
    dark: bool,
    /// Window and panel background.
    background: Color32,
    /// Background of raised surfaces such as the tab bar and status bar.
    surface: Color32,
    /// Separator lines between regions.
    border: Color32,
    /// Primary text.
    text: Color32,
    /// Secondary text such as labels in the status bar.
    text_dim: Color32,
    /// The accent color, filling primary buttons and the selected tab.
    brick: Color32,
    /// The accent used for highlighted text, outlines, and hovered accents.
    brick_hover: Color32,
    /// Text drawn on a `brick` fill.
    on_brick: Color32,
    /// Fill of a hovered widget.
    widget_hover: Color32,
    /// Fill of a pressed widget and of selected text.
    widget_active: Color32,
    /// Background of the error banner (U5).
    error_background: Color32,
}

/// The default black theme (U2).
const BLACK: Palette = Palette {
    dark: true,
    background: Color32::from_rgb(0, 0, 0),
    surface: Color32::from_rgb(14, 14, 14),
    border: Color32::from_rgb(38, 38, 38),
    text: Color32::from_rgb(222, 222, 222),
    text_dim: Color32::from_rgb(130, 130, 130),
    brick: Color32::from_rgb(150, 42, 30),
    brick_hover: Color32::from_rgb(178, 56, 40),
    on_brick: Color32::from_rgb(222, 222, 222),
    widget_hover: Color32::from_rgb(178, 56, 40),
    widget_active: Color32::from_rgb(150, 42, 30),
    error_background: Color32::from_rgb(58, 16, 12),
};

const DARK_GRAY: Palette = Palette {
    dark: true,
    background: Color32::from_rgb(30, 30, 30),
    surface: Color32::from_rgb(42, 42, 42),
    border: Color32::from_rgb(62, 62, 62),
    text: Color32::from_rgb(222, 222, 222),
    text_dim: Color32::from_rgb(145, 145, 145),
    ..BLACK
};

const LIGHT: Palette = Palette {
    dark: false,
    background: Color32::from_rgb(246, 246, 246),
    surface: Color32::from_rgb(230, 230, 230),
    border: Color32::from_rgb(200, 200, 200),
    text: Color32::from_rgb(24, 24, 24),
    text_dim: Color32::from_rgb(100, 100, 100),
    brick: Color32::from_rgb(150, 42, 30),
    brick_hover: Color32::from_rgb(170, 50, 36),
    on_brick: Color32::from_rgb(250, 250, 250),
    // Pale brick, so the dark text stays readable on hovered widgets.
    widget_hover: Color32::from_rgb(238, 206, 200),
    widget_active: Color32::from_rgb(224, 178, 170),
    error_background: Color32::from_rgb(246, 214, 208),
};

const HIGH_CONTRAST: Palette = Palette {
    dark: true,
    background: Color32::from_rgb(0, 0, 0),
    surface: Color32::from_rgb(0, 0, 0),
    border: Color32::from_rgb(200, 200, 200),
    text: Color32::from_rgb(255, 255, 255),
    text_dim: Color32::from_rgb(210, 210, 210),
    brick: Color32::from_rgb(190, 48, 32),
    brick_hover: Color32::from_rgb(255, 110, 90),
    on_brick: Color32::from_rgb(255, 255, 255),
    widget_hover: Color32::from_rgb(190, 48, 32),
    widget_active: Color32::from_rgb(150, 36, 24),
    error_background: Color32::from_rgb(90, 0, 0),
};

/// The palette drawing code reads. There is one window, so one palette.
static ACTIVE: RwLock<Palette> = RwLock::new(BLACK);

fn active() -> Palette {
    *ACTIVE
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Window and panel background.
pub fn background() -> Color32 {
    active().background
}
/// Background of raised surfaces such as the tab bar and status bar.
pub fn surface() -> Color32 {
    active().surface
}
/// Separator lines between regions.
pub fn border() -> Color32 {
    active().border
}
/// Primary text.
pub fn text() -> Color32 {
    active().text
}
/// Secondary text such as labels in the status bar.
pub fn text_dim() -> Color32 {
    active().text_dim
}
/// The accent color, a dark brick red, filling primary buttons.
pub fn brick() -> Color32 {
    active().brick
}
/// A lighter brick red for highlighted text, outlines, and hovered accents.
pub fn brick_hover() -> Color32 {
    active().brick_hover
}
/// Text drawn on a [`brick`] fill.
pub fn on_brick() -> Color32 {
    active().on_brick
}
/// Background of the error banner (U5).
pub fn error_background() -> Color32 {
    active().error_background
}

/// Text drawn over a camera image on a dark label, the same in every theme.
pub const ON_IMAGE: Color32 = Color32::from_rgb(222, 222, 222);

/// Installs `choice` on the context, following the operating system when it
/// is [`ThemeChoice::System`]. Cheap when nothing changed, so it runs every
/// frame and picks up dark mode being switched while the program runs.
pub fn apply(ctx: &egui::Context, choice: ThemeChoice) {
    let palette = choice.palette(ctx.system_theme());
    let id = egui::Id::unique("brick_theme");
    if ctx.data(|d| d.get_temp::<Palette>(id)) == Some(palette) {
        return;
    }
    *ACTIVE
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = palette;
    let visuals = visuals(&palette);
    // Both slots, so egui following the system theme never swaps in its own.
    ctx.set_visuals_of(egui::Theme::Dark, visuals.clone());
    ctx.set_visuals_of(egui::Theme::Light, visuals);
    ctx.data_mut(|d| d.insert_temp(id, palette));
    ctx.request_repaint();
}

fn visuals(p: &Palette) -> Visuals {
    let mut visuals = if p.dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };

    visuals.panel_fill = p.background;
    visuals.window_fill = p.surface;
    visuals.extreme_bg_color = p.background;
    visuals.faint_bg_color = p.surface;
    visuals.text_edit_bg_color = Some(p.surface);
    visuals.override_text_color = Some(p.text);
    visuals.hyperlink_color = p.brick_hover;
    visuals.selection.bg_fill = p.widget_active;
    visuals.selection.stroke = Stroke::new(1.0, p.text);
    visuals.window_stroke = Stroke::new(1.0, p.border);
    visuals.window_shadow = egui::epaint::Shadow::NONE;
    // Square dialogs, as the widgets in them are, and the brick red card
    // across the top of some reaches square into their corners.
    visuals.window_corner_radius = CornerRadius::ZERO;
    // Menus too, so a highlight reaching their edges fits their corners.
    visuals.menu_corner_radius = CornerRadius::ZERO;
    visuals.popup_shadow = egui::epaint::Shadow::NONE;

    // Flat widgets: no rounding, no shadows, accent only on interaction.
    let flat = CornerRadius::ZERO;
    let widgets = &mut visuals.widgets;
    for state in [
        &mut widgets.noninteractive,
        &mut widgets.inactive,
        &mut widgets.hovered,
        &mut widgets.active,
        &mut widgets.open,
    ] {
        state.corner_radius = flat;
        state.expansion = 0.0;
    }
    widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    widgets.inactive.bg_fill = p.surface;
    widgets.inactive.weak_bg_fill = p.surface;
    widgets.hovered.bg_fill = p.widget_hover;
    widgets.hovered.weak_bg_fill = p.widget_hover;
    widgets.hovered.bg_stroke = Stroke::NONE;
    widgets.active.bg_fill = p.widget_active;
    widgets.active.weak_bg_fill = p.widget_active;
    widgets.active.bg_stroke = Stroke::NONE;
    // Strong text, which egui takes from the pressed widget's text color.
    widgets.active.fg_stroke.color = p.text;

    visuals
}

const SCROLL_BAR_WIDTH: f32 = 8.0;
const SCROLL_BAR_GAP: f32 = 6.0;
/// Room a scroll bar styled by [`scroll_bars`] takes beside its content.
pub const SCROLL_BAR_SPACE: f32 = SCROLL_BAR_WIDTH + SCROLL_BAR_GAP;

/// Gives the scroll areas drawn in `ui` flat scroll bars in the theme's
/// colors (U1, U8): a strip of their own beside the content instead of a bar
/// floating over it, a border colored handle, and the brick accent while it
/// is hovered or dragged.
pub fn scroll_bars(ui: &mut egui::Ui) {
    ui.spacing_mut().scroll = egui::style::ScrollStyle {
        bar_width: SCROLL_BAR_WIDTH,
        bar_inner_margin: SCROLL_BAR_GAP,
        handle_min_length: 32.0,
        ..egui::style::ScrollStyle::solid()
    };
    let p = active();
    let visuals = ui.visuals_mut();
    visuals.extreme_bg_color = p.surface;
    visuals.widgets.inactive.bg_fill = p.border;
    visuals.widgets.hovered.bg_fill = p.brick_hover;
    visuals.widgets.active.bg_fill = p.brick;
}

/// Scrolls the contents of a side panel down the room left in `ui`, with a
/// [`scroll_bars`] bar beside them while they do not fit, so it shows there
/// is more. The contents keep the theme's own widget colors, which the
/// bar's colors would otherwise replace.
pub fn scroll_panel<R>(ui: &mut egui::Ui, contents: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.scope(|ui| {
        let visuals = ui.visuals().clone();
        scroll_bars(ui);
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                *ui.visuals_mut() = visuals;
                contents(ui)
            })
            .inner
    })
    .inner
}

/// Adds a button for an action that removes or deletes something, labeled
/// and outlined in the brick accent so it stands apart from other actions and
/// from the panel behind it. While the
/// button is hovered or pressed its fill is the accent too, so the label
/// takes the theme's text color to stay readable (U8). A disabled button is
/// labeled like any other.
pub fn destructive_button(
    ui: &mut egui::Ui,
    label: impl Into<String>,
    min_size: egui::Vec2,
    enabled: bool,
) -> egui::Response {
    // The button's response from the last frame, since its color must be
    // picked before it is added.
    let lit = ui
        .ctx()
        .read_response(ui.next_auto_id())
        .is_some_and(|r| r.hovered() || r.is_pointer_button_down_on());
    let p = active();
    let text = egui::RichText::new(label);
    let button = if enabled {
        egui::Button::new(text.color(destructive_text(&p, lit)))
            .stroke(Stroke::new(1.0, p.brick_hover))
    } else {
        egui::Button::new(text)
    };
    ui.add_enabled(enabled, button.min_size(min_size))
}

/// The label color of an enabled [`destructive_button`].
fn destructive_text(p: &Palette, lit: bool) -> Color32 {
    if lit { p.text } else { p.brick_hover }
}

/// Makes the rail of the sliders drawn in `ui` stand out on a surface
/// colored background such as a menu, where it would otherwise be the same
/// color (U8): a border colored rail, filled with the brick accent up to the
/// handle when the slider asks for it.
pub fn slider_rail(ui: &mut egui::Ui) {
    let p = active();
    let visuals = ui.visuals_mut();
    visuals.widgets.inactive.bg_fill = p.border;
    visuals.selection.bg_fill = p.brick;
}

/// Width of the border that marks live view (U6).
pub const LIVE_BORDER_WIDTH: f32 = 2.0;

/// Frames a live view image in brick red so it is never mistaken for a
/// captured frame or test shot (U6). The border is drawn inside `frame` so
/// it is not clipped when the image fills its area.
pub fn live_border(painter: &egui::Painter, frame: egui::Rect) {
    painter.rect_stroke(
        frame,
        0.0,
        Stroke::new(LIVE_BORDER_WIDTH, brick()),
        egui::StrokeKind::Inside,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_theme_follows_dark_mode() {
        let system = ThemeChoice::System;
        assert_eq!(system.palette(Some(egui::Theme::Light)), LIGHT);
        assert_eq!(system.palette(Some(egui::Theme::Dark)), BLACK);
        assert_eq!(system.palette(None), BLACK);
    }

    #[test]
    fn every_theme_keeps_the_brick_accent_readable() {
        for choice in ThemeChoice::MENU {
            let p = choice.palette(None);
            assert!(contrast(p.on_brick, p.brick) >= 4.5, "{choice:?}");
            assert!(contrast(p.text, p.background) >= 7.0, "{choice:?}");
            assert!(contrast(p.text, p.widget_hover) >= 3.0, "{choice:?}");
            let hovered = destructive_text(&p, true);
            assert!(contrast(hovered, p.widget_hover) >= 3.0, "{choice:?}");
        }
    }

    /// The names themselves, since settings people have saved hold them.
    #[test]
    fn choices_round_trip_through_settings() {
        #[derive(Serialize, Deserialize)]
        struct File {
            theme: ThemeChoice,
        }
        let names = ["black", "dark-gray", "light", "high-contrast", "system"];
        for (choice, name) in ThemeChoice::MENU.into_iter().zip(names) {
            let text = toml::to_string(&File { theme: choice }).unwrap();
            assert_eq!(text, format!("theme = \"{name}\"\n"));
            let back: File = toml::from_str(&text).unwrap();
            assert_eq!(back.theme, choice);
        }
    }

    /// The WCAG contrast ratio of two colors.
    fn contrast(a: Color32, b: Color32) -> f32 {
        fn luminance(c: Color32) -> f32 {
            let lin = |v: u8| {
                let v = f32::from(v) / 255.0;
                if v <= 0.04045 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
        }
        let (la, lb) = (luminance(a), luminance(b));
        (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
    }
}
