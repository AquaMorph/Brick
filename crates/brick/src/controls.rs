//! Icons drawn with the painter, and the flat buttons that carry them. They
//! are shapes rather than glyphs, so they stay sharp at every UI scale and
//! display scaling (U4, U10) and take their colors from the active theme
//! (U8).

use std::f32::consts::PI;

use eframe::egui::{
    self, Color32, Pos2, Rect, Response, Role, Sense, Shape, Stroke, TextStyle, Ui, Vec2, Widget,
    WidgetInfo,
};

use crate::theme;

/// Side of the square an icon is drawn in.
const ICON_SIZE: f32 = 16.0;
/// Height of a tool button.
pub const BUTTON_HEIGHT: f32 = 28.0;
/// Width of the arrow beside a toggle that opens its menu.
pub const PICK_WIDTH: f32 = 20.0;
/// Space between a tool button's edge and its content.
const PADDING: f32 = 8.0;
/// Space between a tool button's icon and its text.
const ICON_GAP: f32 = 6.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    /// A bar and two triangles pointing left.
    First,
    /// A triangle pointing left and a bar.
    Previous,
    Play,
    Stop,
    /// A bar and a triangle pointing right.
    Next,
    /// Two triangles pointing right and a bar.
    Last,
    /// A circular arrow.
    Loop,
    /// A strip of frames with the last ones filled and bracketed, for playing
    /// only the most recent frames.
    LastFrames,
    /// A photo of a mountain under the sun, for playing the captured images.
    HighRes,
    /// Three frames stacked, the earlier ones fainter.
    Onion,
    /// Two frames overlapping, with only where they overlap filled.
    Difference,
    Undo,
    Redo,
    /// A filled circle, like a record button.
    Capture,
    /// A frame divided in thirds, for composition guides.
    Guides,
    /// A chevron pointing down, to fold a panel away.
    Collapse,
    /// A chevron pointing up, to bring a folded panel back.
    Expand,
}

impl Icon {
    /// Draws the icon to fill the square in the middle of `rect`.
    pub fn paint(self, painter: &egui::Painter, rect: Rect, color: Color32) {
        let center = rect.center();
        let side = rect.width().min(rect.height());
        // A point in icon units, where the icon spans -0.5 to 0.5.
        let p = |x: f32, y: f32| center + Vec2::new(x, y) * side;
        let triangle = |points: [(f32, f32); 3]| {
            let points = points.iter().map(|&(x, y)| p(x, y)).collect();
            painter.add(Shape::convex_polygon(points, color, Stroke::NONE));
        };
        let bar = |left: f32| {
            let bar = Rect::from_min_max(p(left, -0.38), p(left + 0.13, 0.38));
            painter.rect_filled(bar, 0.0, color);
        };
        let stroke = Stroke::new((side * 0.1).max(1.4), color);
        match self {
            Icon::Play => triangle([(-0.3, -0.4), (0.42, 0.0), (-0.3, 0.4)]),
            Icon::Stop => {
                painter.rect_filled(
                    Rect::from_center_size(center, Vec2::splat(side * 0.62)),
                    0.0,
                    color,
                );
            }
            Icon::Next => {
                bar(-0.38);
                triangle([(-0.16, -0.38), (0.38, 0.0), (-0.16, 0.38)]);
            }
            Icon::Previous => {
                bar(0.25);
                triangle([(0.16, -0.38), (-0.38, 0.0), (0.16, 0.38)]);
            }
            Icon::Last => {
                triangle([(-0.46, -0.32), (-0.08, 0.0), (-0.46, 0.32)]);
                triangle([(-0.1, -0.32), (0.28, 0.0), (-0.1, 0.32)]);
                bar(0.3);
            }
            Icon::First => {
                bar(-0.43);
                triangle([(0.1, -0.32), (-0.28, 0.0), (0.1, 0.32)]);
                triangle([(0.46, -0.32), (0.08, 0.0), (0.46, 0.32)]);
            }
            Icon::Loop => {
                // Clockwise from the top right, leaving a gap for the head.
                arrow(
                    painter,
                    p(0.0, 0.0),
                    side * 0.36,
                    -0.25 * PI,
                    1.4 * PI,
                    stroke,
                );
            }
            Icon::LastFrames => {
                let thin = Stroke::new(stroke.width * 0.7, color.gamma_multiply(0.45));
                for left in [-0.44, -0.215] {
                    let frame = Rect::from_min_max(p(left, -0.3), p(left + 0.17, 0.12));
                    painter.rect_stroke(frame, 0.0, thin, egui::StrokeKind::Inside);
                }
                for left in [0.01, 0.25] {
                    let frame = Rect::from_min_max(p(left, -0.3), p(left + 0.19, 0.12));
                    painter.rect_filled(frame, 0.0, color);
                }
                // A bracket under the filled frames marks the range played.
                let bracket = vec![p(0.01, 0.2), p(0.01, 0.34), p(0.44, 0.34), p(0.44, 0.2)];
                painter.add(Shape::line(bracket, Stroke::new(stroke.width * 0.7, color)));
            }
            Icon::HighRes => {
                let frame = Rect::from_center_size(center, Vec2::new(0.8, 0.6) * side);
                let outline = Stroke::new(stroke.width * 0.8, color);
                painter.rect_stroke(frame, 0.0, outline, egui::StrokeKind::Inside);
                // Two peaks standing on the inside of the frame's bottom edge.
                triangle([(-0.3, 0.22), (-0.08, -0.08), (0.14, 0.22)]);
                triangle([(0.0, 0.22), (0.16, 0.0), (0.3, 0.22)]);
                painter.circle_filled(p(0.17, -0.12), side * 0.07, color);
            }
            Icon::Undo => {
                // Over the top from the right, ending pointing down on the
                // left.
                arrow(painter, p(0.0, 0.14), side * 0.36, 0.0, -PI, stroke);
            }
            Icon::Redo => arrow(painter, p(0.0, 0.14), side * 0.36, PI, 2.0 * PI, stroke),
            Icon::Onion => {
                let frame = Vec2::new(0.6, 0.46) * side;
                for (step, alpha) in [(-1.0, 0.4), (0.0, 0.7)] {
                    let rect = Rect::from_center_size(p(0.18 * step, 0.13 * step), frame);
                    let faded = Stroke::new(stroke.width * 0.8, color.gamma_multiply(alpha));
                    painter.rect_stroke(rect, 0.0, faded, egui::StrokeKind::Inside);
                }
                painter.rect_filled(Rect::from_center_size(p(0.18, 0.13), frame), 0.0, color);
            }
            Icon::Difference => {
                let frame = Vec2::splat(0.5) * side;
                let back = Rect::from_center_size(p(-0.13, -0.13), frame);
                let front = Rect::from_center_size(p(0.13, 0.13), frame);
                let outline = Stroke::new(stroke.width * 0.8, color);
                painter.rect_stroke(back, 0.0, outline, egui::StrokeKind::Inside);
                painter.rect_stroke(front, 0.0, outline, egui::StrokeKind::Inside);
                painter.rect_filled(back.intersect(front), 0.0, color);
            }
            Icon::Capture => {
                painter.circle_filled(center, side * 0.3, color);
            }
            Icon::Guides => {
                let frame = Rect::from_center_size(center, Vec2::new(0.8, 0.6) * side);
                let thin = Stroke::new(stroke.width * 0.6, color);
                painter.rect_stroke(frame, 0.0, thin, egui::StrokeKind::Inside);
                for t in [1.0 / 3.0, 2.0 / 3.0] {
                    let x = frame.left() + frame.width() * t;
                    let y = frame.top() + frame.height() * t;
                    painter.line_segment(
                        [Pos2::new(x, frame.top()), Pos2::new(x, frame.bottom())],
                        thin,
                    );
                    painter.line_segment(
                        [Pos2::new(frame.left(), y), Pos2::new(frame.right(), y)],
                        thin,
                    );
                }
            }
            Icon::Collapse | Icon::Expand => {
                let tip = if self == Icon::Collapse { 0.16 } else { -0.16 };
                let points = vec![p(-0.32, -tip), p(0.0, tip), p(0.32, -tip)];
                painter.add(Shape::line(points, stroke));
            }
        }
    }
}

/// An arc around `center` from angle `from` to `to` (radians, clockwise on
/// screen when `to` is larger) with an arrow head at `to`.
fn arrow(painter: &egui::Painter, center: Pos2, radius: f32, from: f32, to: f32, stroke: Stroke) {
    let at = |angle: f32| center + Vec2::angled(angle) * radius;
    let head = radius * 0.75;
    let direction = (to - from).signum();
    // The line ends inside the head, so it never pokes out of the tip.
    let end = to - direction * 0.15;
    let steps = 24;
    let points = (0..=steps)
        .map(|i| at(from + (end - from) * i as f32 / steps as f32))
        .collect();
    painter.add(Shape::line(points, stroke));
    // The way the arc is heading at its end.
    let tangent = Vec2::angled(to + direction * PI / 2.0);
    let normal = Vec2::new(-tangent.y, tangent.x);
    let base = at(to) - tangent * head * 0.35;
    let tip = base + tangent * head;
    let half = normal * head * 0.55;
    painter.add(Shape::convex_polygon(
        vec![tip, base + half, base - half],
        stroke.color,
        Stroke::NONE,
    ));
}

/// How a tool button is filled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// No fill until hovered.
    Plain,
    /// Filled like a selected toggle when on.
    Toggle(bool),
    /// Always filled with the brick accent (U2), for the main action.
    Primary,
}

/// A flat button with an icon, text, or both. A button with only an icon
/// takes its tooltip as its accessible name.
pub struct ToolButton {
    icon: Option<Icon>,
    text: Option<String>,
    name: String,
    kind: Kind,
    min_width: f32,
}

impl ToolButton {
    /// A square button showing only `icon`. `name` says what it does, for
    /// screen readers.
    pub fn icon(icon: Icon, name: impl Into<String>) -> Self {
        Self {
            icon: Some(icon),
            text: None,
            name: name.into(),
            kind: Kind::Plain,
            min_width: BUTTON_HEIGHT,
        }
    }

    pub fn text(text: impl Into<String>) -> Self {
        let text = text.into();
        Self {
            icon: None,
            name: text.clone(),
            text: Some(text),
            kind: Kind::Plain,
            min_width: 0.0,
        }
    }

    pub fn icon_text(icon: Icon, text: impl Into<String>) -> Self {
        Self {
            icon: Some(icon),
            ..Self::text(text)
        }
    }

    /// Shows the button as a toggle that is on or off.
    pub fn toggle(mut self, on: bool) -> Self {
        self.kind = Kind::Toggle(on);
        self
    }

    pub fn primary(mut self) -> Self {
        self.kind = Kind::Primary;
        self
    }

    pub fn min_width(mut self, width: f32) -> Self {
        self.min_width = width;
        self
    }
}

impl Widget for ToolButton {
    fn ui(self, ui: &mut Ui) -> Response {
        let font = TextStyle::Button.resolve(ui.style());
        let galley = self.text.map(|text| {
            ui.painter()
                .layout_no_wrap(text, font, Color32::PLACEHOLDER)
        });
        let icon_width = if self.icon.is_some() { ICON_SIZE } else { 0.0 };
        let text_width = galley.as_ref().map_or(0.0, |g| g.size().x);
        let gap = if self.icon.is_some() && galley.is_some() {
            ICON_GAP
        } else {
            0.0
        };
        let content = icon_width + gap + text_width;
        let width = (content + 2.0 * PADDING).max(self.min_width);
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(width, BUTTON_HEIGHT), Sense::click());
        let enabled = ui.is_enabled();
        response.widget_info(|| match self.kind {
            Kind::Toggle(on) => WidgetInfo::selected(Role::Button, enabled, on, &self.name),
            Kind::Plain | Kind::Primary => WidgetInfo::labeled(Role::Button, enabled, &self.name),
        });
        if !ui.is_rect_visible(rect) {
            return response;
        }

        let visuals = ui.visuals();
        let pressed = response.is_pointer_button_down_on();
        let hovered = response.hovered() && enabled;
        let (fill, color) = match self.kind {
            Kind::Primary if !enabled => (
                theme::brick().gamma_multiply(0.45),
                theme::on_brick().gamma_multiply(0.6),
            ),
            Kind::Primary if hovered || pressed => (theme::brick_hover(), theme::on_brick()),
            Kind::Primary => (theme::brick(), theme::on_brick()),
            _ if !enabled => (Color32::TRANSPARENT, theme::text_dim().gamma_multiply(0.6)),
            _ if pressed => (visuals.widgets.active.weak_bg_fill, theme::text()),
            _ if hovered => (visuals.widgets.hovered.weak_bg_fill, theme::text()),
            Kind::Toggle(true) => (visuals.selection.bg_fill, theme::text()),
            Kind::Toggle(false) | Kind::Plain => (Color32::TRANSPARENT, theme::text()),
        };
        let painter = ui.painter();
        painter.rect_filled(rect, 0.0, fill);
        let mut x = rect.center().x - content / 2.0;
        if let Some(icon) = self.icon {
            let square = Rect::from_center_size(
                Pos2::new(x + ICON_SIZE / 2.0, rect.center().y),
                Vec2::splat(ICON_SIZE),
            );
            icon.paint(painter, square, color);
            x += ICON_SIZE + gap;
        }
        if let Some(galley) = galley {
            let top = rect.center().y - galley.size().y / 2.0;
            painter.galley(Pos2::new(x, top), galley, color);
        }
        response.on_hover_cursor(if enabled {
            egui::CursorIcon::PointingHand
        } else {
            egui::CursorIcon::Default
        })
    }
}
