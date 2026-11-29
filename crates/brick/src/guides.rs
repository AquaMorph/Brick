//! Composition guides drawn over camera images on the Cinematography and
//! Animation tabs: the project's aspect ratio guide, the rule of thirds, a
//! center mark, and broadcast safe areas (CT4, AT20).

use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, Vec2};
use serde::{Deserialize, Serialize};

use crate::cinematography::fit;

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

/// The guides a tab shows, besides the project's aspect ratio guide.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Guides {
    pub thirds: bool,
    pub center: bool,
    /// The action safe and title safe areas.
    pub safe: bool,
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

/// The action safe and title safe areas inside `composed`.
pub fn safe_areas(composed: Rect) -> [Rect; 2] {
    [ACTION_SAFE, TITLE_SAFE]
        .map(|share| Rect::from_center_size(composed.center(), composed.size() * share))
}

/// Draws the guides over an image placed in `frame` by `place`, with bars
/// `shade` dark outside the aspect ratio guide. The thirds, center mark, and
/// safe areas describe the part the aspect ratio guide frames.
pub fn paint(
    painter: &egui::Painter,
    frame: Rect,
    aspect: Option<AspectGuide>,
    shade: f32,
    guides: Guides,
) {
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
