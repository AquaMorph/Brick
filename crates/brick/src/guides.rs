//! Composition guides drawn over camera images on the Cinematography and
//! Animation tabs: the project's aspect ratio guide, the rule of thirds, a
//! center mark, and broadcast safe areas (CT4, AT20).

use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, Vec2};
use serde::{Deserialize, Serialize};

use crate::cinematography::fit;
use crate::controls::{Icon, PICK_WIDTH, ToolButton};
use crate::direct::dim;
use crate::theme;

/// How dark the bars outside the aspect ratio guide are at first, and after
/// a double click on their slider.
pub const DEFAULT_SHADE: f32 = 0.7;
/// The lines of the guides.
const LINE: Color32 = Color32::from_rgba_premultiplied(110, 110, 110, 110);
/// The share of the picture's width and height inside the action safe and
/// title safe areas (EBU R 95).
const ACTION_SAFE: f32 = 0.93;
const TITLE_SAFE: f32 = 0.90;

/// The aspect ratio the film is framed for, saved with the project (P12).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AspectGuide {
    #[serde(rename = "4:3")]
    FourThree,
    #[serde(rename = "16:9")]
    SixteenNine,
    #[serde(rename = "1.85:1")]
    Flat,
    #[serde(rename = "2.39:1")]
    Scope,
}

impl AspectGuide {
    pub const ALL: [AspectGuide; 4] = [
        AspectGuide::FourThree,
        AspectGuide::SixteenNine,
        AspectGuide::Flat,
        AspectGuide::Scope,
    ];

    /// How the ratio is written. Ratios are not translated (L6).
    pub fn label(self) -> &'static str {
        match self {
            AspectGuide::FourThree => "4:3",
            AspectGuide::SixteenNine => "16:9",
            AspectGuide::Flat => "1.85:1",
            AspectGuide::Scope => "2.39:1",
        }
    }

    pub fn ratio(self) -> f32 {
        match self {
            AspectGuide::FourThree => 4.0 / 3.0,
            AspectGuide::SixteenNine => 16.0 / 9.0,
            AspectGuide::Flat => 1.85,
            AspectGuide::Scope => 2.39,
        }
    }
}

/// The composition guides, saved with the project (P12) and shared by the
/// Cinematography and Animation tabs (CT4, AT20).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Guides {
    /// Whether the guides are shown at all.
    pub shown: bool,
    /// The aspect ratio the film is framed for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aspect: Option<AspectGuide>,
    /// How dark the bars outside the aspect ratio guide are, from 0 to 1,
    /// where they crop the picture (`crops`).
    pub shade: f32,
    pub thirds: bool,
    pub center: bool,
    /// The action safe and title safe areas.
    pub safe: bool,
}

impl Default for Guides {
    fn default() -> Self {
        Self {
            shown: false,
            aspect: None,
            shade: DEFAULT_SHADE,
            // Something shows when the guides are first turned on.
            thirds: true,
            center: false,
            safe: false,
        }
    }
}

impl Guides {
    /// The aspect ratio guide, while the guides are shown.
    pub fn framing(&self) -> Option<AspectGuide> {
        self.aspect.filter(|_| self.shown)
    }

    /// Where an image `image_aspect` wide for its height is drawn in `area`,
    /// and the part of it drawn there, cropped to the aspect ratio guide
    /// while the guides are shown and its bars are opaque (`place`).
    pub fn place(&self, area: Rect, image_aspect: f32) -> (Rect, Rect) {
        place(area, image_aspect, self.framing(), self.shade)
    }
}

/// The part of `frame` the film is framed for: the largest rect with the
/// guide's aspect ratio centered in it, or all of it without a guide.
pub fn composed(frame: Rect, aspect: Option<AspectGuide>) -> Rect {
    aspect.map_or(frame, |a| fit(frame, a.ratio()))
}

/// Whether bars as dark as `shade` crop the picture to the aspect ratio
/// instead of being drawn over it.
pub fn crops(aspect: Option<AspectGuide>, shade: f32) -> bool {
    aspect.is_some() && shade >= 1.0
}

/// Where an image `image_aspect` wide for its height is drawn in `area`, and
/// the part of it drawn there in texture coordinates. With opaque bars
/// (`crops`) only the part the aspect ratio guide frames is drawn, as large
/// as `area` allows. Otherwise the whole image is.
pub fn place(
    area: Rect,
    image_aspect: f32,
    aspect: Option<AspectGuide>,
    shade: f32,
) -> (Rect, Rect) {
    let whole = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    match aspect {
        Some(guide) if crops(aspect, shade) => {
            let image = Rect::from_min_size(Pos2::ZERO, Vec2::new(image_aspect, 1.0));
            let framed = fit(image, guide.ratio());
            let uv = Rect::from_min_max(
                Pos2::new(framed.left() / image_aspect, framed.top()),
                Pos2::new(framed.right() / image_aspect, framed.bottom()),
            );
            (fit(area, guide.ratio()), uv)
        }
        _ => (fit(area, image_aspect), whole),
    }
}

/// The slider setting how dark the bars outside the aspect ratio guide are,
/// from clear to opaque, where they crop the picture (`crops`). A double
/// click returns it to its default. `editing` holds the value while the
/// slider is dragged, so the project is saved once when it is let go.
/// Returns the value to save, if one was settled on.
pub fn shade_slider(
    ui: &mut egui::Ui,
    saved: f32,
    editing: &mut Option<f32>,
) -> (egui::Response, Option<f32>) {
    let mut value = editing.unwrap_or(saved);
    let slider = egui::Slider::new(&mut value, 0.0..=1.0)
        .show_value(false)
        .trailing_fill(true);
    // A slider only senses drags, so it never reports a double click
    // without sensing clicks as well.
    let mut response = ui.add(slider).interact(Sense::click());
    if response.double_clicked() {
        value = DEFAULT_SHADE;
        response.mark_changed();
    }
    if response.dragged() {
        *editing = Some(value);
        return (response, None);
    }
    *editing = None;
    let settled = (value != saved).then_some(value);
    (response, settled)
}

/// Width of the choices listed in the guides menu.
const MENU_WIDTH: f32 = 160.0;

/// The guides' toggle, with an arrow beside it opening a menu that picks the
/// aspect ratio, how dark its bars are, and the other guides (CT4, AT20).
/// Both tabs show it the same way.
#[derive(Default)]
pub struct GuidesControl {
    /// How dark the bars are while their slider is dragged. The project is
    /// saved once it is let go.
    shade_editing: Option<f32>,
    /// The menu's list of aspect ratios, by its id.
    aspect_list: Option<egui::Id>,
    /// Whether the menu is open. It is kept here rather than in egui's
    /// memory, which holds one open popup at a time, so opening the aspect
    /// ratio list inside the menu does not close the menu.
    menu_open: bool,
    /// Where the list's button was last drawn, for tests to click it.
    #[cfg(test)]
    list_button: Option<Rect>,
}

impl GuidesControl {
    /// The guides as they are drawn: `saved` with the shade being dragged.
    pub fn current(&self, saved: Guides) -> Guides {
        Guides {
            shade: self.shade_editing.unwrap_or(saved.shade),
            ..saved
        }
    }

    /// Draws the toggle and its arrow, with the menu the arrow opens, and
    /// changes `guides` as the user asks. The toggle's tooltip is `hint`.
    /// In a right to left layout the arrow comes first so it stays at the
    /// toggle's right.
    pub fn ui(&mut self, ui: &mut egui::Ui, guides: &mut Guides, hint: String) {
        let right_to_left = ui.layout().prefer_right_to_left();
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let pick = |ui: &mut egui::Ui| {
                let pick = ToolButton::icon(Icon::Collapse, t!("guides-pick"))
                    .min_width(PICK_WIDTH)
                    .toggle(guides.shown);
                ui.add(pick).on_hover_text(t!("guides-pick"))
            };
            let toggle = |ui: &mut egui::Ui| {
                let toggle = ToolButton::icon_text(Icon::Guides, t!("guides")).toggle(guides.shown);
                ui.add(toggle).on_hover_text(hint)
            };
            let (toggle, pick) = if right_to_left {
                let pick = pick(ui);
                (toggle(ui), pick)
            } else {
                let toggle = toggle(ui);
                (toggle, pick(ui))
            };
            if toggle.clicked() {
                guides.shown = !guides.shown;
            }
            if pick.clicked() {
                self.menu_open = !self.menu_open;
            }
            // The menu lines up with the toggle and its arrow as one button,
            // on the side the button sits, and stays open while its settings
            // are changed. Picking from the aspect ratio list is a click
            // outside the menu, which must not close it.
            let button = toggle.rect.union(pick.rect);
            let list_open = self
                .aspect_list
                .is_some_and(|id| egui::ComboBox::is_open(ui.ctx(), id));
            // The click on the arrow that opens the menu, or closes it, is
            // not a click outside it.
            let close = if list_open || pick.clicked() {
                egui::PopupCloseBehavior::IgnoreClicks
            } else {
                egui::PopupCloseBehavior::CloseOnClickOutside
            };
            let (align, alternative) = if right_to_left {
                (egui::RectAlign::BOTTOM_END, egui::RectAlign::TOP_END)
            } else {
                (egui::RectAlign::BOTTOM_START, egui::RectAlign::TOP_START)
            };
            let mut open = self.menu_open;
            egui::Popup::menu(&pick)
                .open_bool(&mut open)
                .anchor(button)
                .align(align)
                .align_alternatives(&[alternative])
                .close_behavior(close)
                .show(|ui| self.menu(ui, guides));
            self.menu_open = open;
        });
    }

    /// The guides menu: the aspect ratio guide and how dark its bars are,
    /// the rule of thirds, the center mark, and the broadcast safe areas.
    /// Picking one shows the guides.
    fn menu(&mut self, ui: &mut egui::Ui, guides: &mut Guides) {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.label(dim(t!("guides-aspect")));
        let aspect = guides.aspect;
        let mut picked = aspect;
        let combo = egui::ComboBox::from_id_salt("guides_aspect")
            .width(MENU_WIDTH)
            .selected_text(aspect.map_or_else(|| t!("guide-none"), |g| g.label().to_owned()))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut picked, None, t!("guide-none"));
                for guide in AspectGuide::ALL {
                    ui.selectable_value(&mut picked, Some(guide), guide.label());
                }
            });
        // Remembered so the menu stays open while its list is.
        self.aspect_list = Some(combo.response.id);
        #[cfg(test)]
        {
            self.list_button = Some(combo.response.rect);
        }
        combo.response.on_hover_text(t!("guide-aspect-hint"));
        if picked != aspect {
            guides.aspect = picked;
            guides.shown = true;
        }
        ui.add_space(6.0);
        ui.add_enabled_ui(guides.aspect.is_some(), |ui| {
            ui.label(dim(t!("guide-shade")));
            // The slider spans the menu.
            ui.spacing_mut().slider_width = MENU_WIDTH;
            // The rail would vanish into the menu's own fill.
            theme::slider_rail(ui);
            let (response, settled) = shade_slider(ui, guides.shade, &mut self.shade_editing);
            response.on_hover_text(t!("guide-shade-hint"));
            if let Some(shade) = settled {
                guides.shade = shade;
                guides.shown = true;
            }
        });
        ui.separator();
        let toggles = [
            (&mut guides.thirds, t!("guide-thirds"), None),
            (&mut guides.center, t!("guide-center"), None),
            (
                &mut guides.safe,
                t!("guide-safe"),
                Some(t!("guide-safe-hint")),
            ),
        ];
        let mut turned_on = false;
        for (on, label, hint) in toggles {
            let item = ToolButton::text(label).min_width(MENU_WIDTH).toggle(*on);
            let mut response = ui.add(item);
            if let Some(hint) = hint {
                response = response.on_hover_text(hint);
            }
            if response.clicked() {
                *on = !*on;
                turned_on |= *on;
            }
        }
        if turned_on {
            guides.shown = true;
        }
    }
}

/// The action safe and title safe areas inside `composed`.
pub fn safe_areas(composed: Rect) -> [Rect; 2] {
    [ACTION_SAFE, TITLE_SAFE]
        .map(|share| Rect::from_center_size(composed.center(), composed.size() * share))
}

/// Draws the guides over an image placed in `frame` by `Guides::place`,
/// while they are shown. The thirds, center mark, and safe areas describe
/// the part the aspect ratio guide frames.
pub fn paint(painter: &egui::Painter, frame: Rect, guides: &Guides) {
    if !guides.shown {
        return;
    }
    let (aspect, shade) = (guides.aspect, guides.shade);
    let painter = painter.with_clip_rect(frame);
    let composed = composed(frame, aspect);
    let stroke = Stroke::new(1.0, LINE);
    // A cropped picture is all inside the guide, so it has no bars.
    if aspect.is_some() && !crops(aspect, shade) {
        let bar = Color32::from_black_alpha((shade.clamp(0.0, 1.0) * 255.0).round() as u8);
        for shade in [
            Rect::from_x_y_ranges(frame.x_range(), frame.top()..=composed.top()),
            Rect::from_x_y_ranges(frame.x_range(), composed.bottom()..=frame.bottom()),
            Rect::from_x_y_ranges(frame.left()..=composed.left(), composed.y_range()),
            Rect::from_x_y_ranges(composed.right()..=frame.right(), composed.y_range()),
        ] {
            if shade.width() > 0.0 && shade.height() > 0.0 {
                painter.rect_filled(shade, 0.0, bar);
            }
        }
        painter.rect_stroke(composed, 0.0, stroke, egui::StrokeKind::Outside);
    }
    if guides.thirds {
        for i in 1..3 {
            let t = i as f32 / 3.0;
            let x = composed.left() + composed.width() * t;
            let y = composed.top() + composed.height() * t;
            painter.line_segment(
                [
                    Pos2::new(x, composed.top()),
                    Pos2::new(x, composed.bottom()),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(composed.left(), y),
                    Pos2::new(composed.right(), y),
                ],
                stroke,
            );
        }
    }
    if guides.safe {
        let [action, title] = safe_areas(composed);
        painter.rect_stroke(action, 0.0, stroke, egui::StrokeKind::Middle);
        // Title safe is dashed so the two are told apart.
        let corners = [
            title.left_top(),
            title.right_top(),
            title.right_bottom(),
            title.left_bottom(),
            title.left_top(),
        ];
        painter.extend(egui::Shape::dashed_line(&corners, stroke, 6.0, 4.0));
    }
    if guides.center {
        let c = composed.center();
        let arm = 14.0;
        let stroke = Stroke::new(1.5, Color32::from_white_alpha(200));
        painter.line_segment([c - Vec2::X * arm, c + Vec2::X * arm], stroke);
        painter.line_segment([c - Vec2::Y * arm, c + Vec2::Y * arm], stroke);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::BUTTON_HEIGHT;

    #[test]
    fn aspect_guide_frames_the_middle_of_the_image() {
        let frame = Rect::from_min_size(Pos2::ZERO, Vec2::new(1600.0, 900.0));
        assert_eq!(composed(frame, None), frame);
        let scope = composed(frame, Some(AspectGuide::Scope));
        assert_eq!(scope.width(), 1600.0);
        assert!((scope.height() - 1600.0 / 2.39).abs() < 0.01);
        assert_eq!(scope.center(), frame.center());
        let four_three = composed(frame, Some(AspectGuide::FourThree));
        assert_eq!(four_three.height(), 900.0);
        assert_eq!(four_three.width(), 1200.0);
    }

    #[test]
    fn opaque_bars_crop_the_picture_to_fill_the_view() {
        let area = Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 1000.0));
        let guide = Some(AspectGuide::Scope);
        // See-through bars draw the whole 16:9 image.
        let (frame, uv) = place(area, 16.0 / 9.0, guide, 0.99);
        assert!((frame.width() / frame.height() - 16.0 / 9.0).abs() < 0.001);
        assert_eq!(uv, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)));
        // Opaque bars draw only the 2.39:1 middle, filling the width.
        let (frame, uv) = place(area, 16.0 / 9.0, guide, 1.0);
        assert_eq!(frame.width(), 1000.0);
        assert!((frame.height() - 1000.0 / 2.39).abs() < 0.01);
        assert_eq!(uv.x_range(), 0.0f32..=1.0);
        assert!((uv.height() - (16.0 / 9.0) / 2.39).abs() < 0.001);
        assert!((uv.center().y - 0.5).abs() < 0.001);
        // A guide narrower than the image crops its sides.
        let (_, uv) = place(area, 16.0 / 9.0, Some(AspectGuide::FourThree), 1.0);
        assert_eq!(uv.y_range(), 0.0f32..=1.0);
        assert!((uv.width() - 0.75).abs() < 0.001);
        // Without a guide nothing is cropped.
        assert!(!crops(None, 1.0));
    }

    #[test]
    fn shade_is_saved_when_its_slider_is_let_go() {
        let ctx = egui::Context::default();
        let mut time = 0.0;
        let mut editing = None;
        let mut saved = DEFAULT_SHADE;
        // Runs one UI frame and returns where the slider is and the shade
        // to save.
        let mut frame = |events: Vec<egui::Event>, saved: f32, editing: &mut Option<f32>| {
            time += 0.05;
            let input = egui::RawInput {
                time: Some(time),
                events,
                ..Default::default()
            };
            let mut result = (Rect::NOTHING, None);
            let mut output = ctx.run_ui(input, |ui| {
                let (response, settled) = shade_slider(ui, saved, editing);
                result = (response.rect, settled);
            });
            output.textures_delta.clear();
            result
        };
        let (slider, _) = frame(Vec::new(), saved, &mut editing);
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let from = slider.center();
        let past_the_end = Pos2::new(slider.right() + 40.0, from.y);
        frame(vec![egui::Event::PointerMoved(from)], saved, &mut editing);
        frame(vec![button(from, true)], saved, &mut editing);
        let (_, settled) = frame(
            vec![egui::Event::PointerMoved(past_the_end)],
            saved,
            &mut editing,
        );
        // Nothing is saved mid drag, but the view follows the slider.
        assert_eq!(settled, None);
        assert_eq!(editing, Some(1.0));
        let (_, settled) = frame(vec![button(past_the_end, false)], saved, &mut editing);
        assert_eq!(settled, Some(1.0));
        assert_eq!(editing, None);
        saved = 1.0;
        assert!(crops(Some(AspectGuide::Scope), saved));
    }

    #[test]
    fn turning_a_guide_on_shows_the_guides() {
        let ctx = egui::Context::default();
        let mut control = GuidesControl::default();
        let mut guides = Guides::default();
        let mut time = 0.0;
        // Runs one UI frame of the menu and returns where it is.
        let mut frame =
            |events: Vec<egui::Event>, control: &mut GuidesControl, guides: &mut Guides| {
                time += 0.05;
                let input = egui::RawInput {
                    time: Some(time),
                    events,
                    ..Default::default()
                };
                let mut menu = Rect::NOTHING;
                let mut output = ctx.run_ui(input, |ui| {
                    menu = ui.scope(|ui| control.menu(ui, guides)).response.rect;
                });
                output.textures_delta.clear();
                menu
            };
        let menu = frame(Vec::new(), &mut control, &mut guides);
        assert!(!guides.shown);
        assert!(guides.thirds);
        let mut click = |at: Pos2, control: &mut GuidesControl, guides: &mut Guides| {
            let button = |pressed| egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            frame(vec![egui::Event::PointerMoved(at)], control, guides);
            frame(vec![button(true)], control, guides);
            frame(vec![button(false)], control, guides);
        };
        // The toggles are the last rows: thirds, center, then broadcast safe.
        let row = |from_bottom: f32| {
            // Near the left, as the separator spans the whole width.
            Pos2::new(
                menu.left() + 20.0,
                menu.bottom() - BUTTON_HEIGHT / 2.0 - from_bottom * (BUTTON_HEIGHT + 2.0),
            )
        };
        click(row(0.0), &mut control, &mut guides);
        assert!(guides.safe);
        assert!(guides.shown);

        // Turning a guide off leaves the guides hidden.
        guides.shown = false;
        click(row(2.0), &mut control, &mut guides);
        assert!(!guides.thirds);
        assert!(!guides.shown);
        assert_eq!(guides.aspect, None);
    }

    #[test]
    fn aspect_ratio_is_picked_from_the_list_inside_the_menu() {
        for layout in [
            egui::Layout::left_to_right(egui::Align::Center),
            egui::Layout::right_to_left(egui::Align::Center),
        ] {
            let ctx = egui::Context::default();
            let mut control = GuidesControl::default();
            let mut guides = Guides::default();
            let mut time = 0.0;
            // Runs one UI frame of the control.
            let mut frame =
                |events: Vec<egui::Event>, control: &mut GuidesControl, guides: &mut Guides| {
                    time += 0.05;
                    let input = egui::RawInput {
                        time: Some(time),
                        events,
                        ..Default::default()
                    };
                    let mut output = ctx.run_ui(input, |ui| {
                        ui.with_layout(layout, |ui| control.ui(ui, guides, String::new()));
                    });
                    output.textures_delta.clear();
                };
            let mut click = |at: Pos2, control: &mut GuidesControl, guides: &mut Guides| {
                let button = |pressed| egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                };
                frame(vec![egui::Event::PointerMoved(at)], control, guides);
                frame(vec![button(true)], control, guides);
                frame(vec![button(false)], control, guides);
                frame(Vec::new(), control, guides);
            };
            // Click along the bar until the arrow opens the menu. A click
            // on the toggle shows the guides, so they are hidden again.
            let screen = ctx.content_rect();
            let mut x = screen.left() + 2.0;
            while !control.menu_open {
                assert!(x < screen.right(), "the arrow opens the menu");
                click(Pos2::new(x, screen.center().y), &mut control, &mut guides);
                guides.shown = false;
                x += 4.0;
            }
            let list = control.aspect_list.expect("the menu shows its list");
            let combo = control.list_button.expect("the menu shows its list");
            click(combo.center(), &mut control, &mut guides);
            assert!(control.menu_open, "opening the list keeps the menu open");
            assert!(egui::ComboBox::is_open(&ctx, list));
            // The list's rows follow its button, starting with no guide.
            let ratio = combo.center() + Vec2::new(0.0, combo.height() * 3.0);
            click(ratio, &mut control, &mut guides);
            assert!(guides.aspect.is_some());
            assert!(guides.shown);
            assert!(
                control.menu_open,
                "picking from the list keeps the menu open"
            );
        }
    }

    #[test]
    fn guides_are_only_drawn_and_crop_while_shown() {
        let area = Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 1000.0));
        let mut guides = Guides {
            aspect: Some(AspectGuide::Scope),
            shade: 1.0,
            ..Guides::default()
        };
        let whole = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        assert_eq!(guides.framing(), None);
        assert_eq!(guides.place(area, 16.0 / 9.0).1, whole);
        guides.shown = true;
        assert_eq!(guides.framing(), Some(AspectGuide::Scope));
        assert_ne!(guides.place(area, 16.0 / 9.0).1, whole);
    }

    #[test]
    fn safe_areas_follow_ebu_r95() {
        let composed = Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 500.0));
        let [action, title] = safe_areas(composed);
        assert_eq!(action.size(), Vec2::new(930.0, 465.0));
        assert_eq!(title.size(), Vec2::new(900.0, 450.0));
        assert_eq!(action.center(), composed.center());
        assert_eq!(title.center(), composed.center());
    }

    #[test]
    fn aspect_guides_are_saved_as_their_ratio() {
        #[derive(Serialize, Deserialize)]
        struct Conf {
            guide: AspectGuide,
        }
        for guide in AspectGuide::ALL {
            let text = toml::to_string(&Conf { guide }).unwrap();
            assert_eq!(text.trim(), format!("guide = \"{}\"", guide.label()));
            assert_eq!(toml::from_str::<Conf>(&text).unwrap().guide, guide);
        }
    }
}
