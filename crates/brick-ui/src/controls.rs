//! Icons drawn with the painter, and the flat buttons that carry them. They
//! are shapes rather than glyphs, so they stay sharp at every UI scale and
//! display scaling (U4, U10) and take their colors from the active theme
//! (U8).

use std::f32::consts::PI;
use std::ops::RangeInclusive;

use egui::{
    self, Color32, Pos2, Rect, Response, Role, Sense, Shape, Stroke, TextStyle, Ui, Vec2, Widget,
    WidgetInfo,
};

use crate::motion::{TabMotion, paint_lit};
use crate::theme;

/// Side of the square an icon is drawn in.
pub const ICON_SIZE: f32 = 16.0;
pub const BUTTON_HEIGHT: f32 = 28.0;
/// Width of the arrow beside a toggle that opens its menu.
pub const PICK_WIDTH: f32 = 20.0;
/// Space between a tool button's edge and its content.
const PADDING: f32 = 8.0;
pub const ICON_BUTTON_WIDTH: f32 = ICON_SIZE + 2.0 * PADDING;
/// Space between a tool button's icon and its text.
const ICON_GAP: f32 = 6.0;

/// A slider without its number, which a double click returns to `default`.
pub fn slider<Num: egui::emath::Numeric>(
    ui: &mut Ui,
    value: &mut Num,
    range: RangeInclusive<Num>,
    default: Num,
) -> Response {
    let slider = egui::Slider::new(value, range)
        .show_value(false)
        .trailing_fill(true);
    // A slider only senses drags, so it never reports a double click
    // without sensing clicks as well.
    let mut response = ui.add(slider).interact(Sense::click());
    if response.double_clicked() {
        *value = default;
        response.mark_changed();
    }
    response
}

/// A [`slider`] for a value saved to disk. `editing` holds the value while
/// the slider is dragged, so it is saved once, when it is let go. Returns
/// the value to save, if one was settled on.
pub fn settling_slider<Num: egui::emath::Numeric>(
    ui: &mut Ui,
    saved: Num,
    editing: &mut Option<Num>,
    range: RangeInclusive<Num>,
    default: Num,
) -> (Response, Option<Num>) {
    let mut value = editing.unwrap_or(saved);
    let response = slider(ui, &mut value, range, default);
    if response.dragged() {
        *editing = Some(value);
        return (response, None);
    }
    *editing = None;
    let settled = (value != saved).then_some(value);
    (response, settled)
}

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
    /// Two pictures side by side, a movable divider, and switching pictures.
    SideBySide,
    Wipe,
    Flip,
    /// Two frames overlapping, with only where they overlap filled.
    Difference,
    Undo,
    Redo,
    /// A filled circle, like a record button.
    Capture,
    /// A frame divided in thirds, for composition guides.
    Guides,
    /// A sheet ruled in rows, with a column at its left, for the X-sheet
    /// (AT26).
    XSheet,
    /// A page with a folded corner and lines of writing, for the notes
    /// panel (DT16).
    Notes,
    /// A clapperboard whose board is a toy brick, for the Direct tab (W3).
    Clapperboard,
    /// A camera body with a lens, for the Cinematography tab (W4).
    Camera,
    /// A robot arm holding a camera, riding a rail on its legs, for the
    /// MOCO tab (W11) and moving its rig (MC5).
    MocoRig,
    /// A ball landing on the ground at the end of a dashed bounce, for the
    /// Animation tab (W5).
    BouncingBall,
    /// An arrow rising out of a tray, for the Export tab (W6).
    Export,
    /// A chevron pointing down, to fold a panel away.
    Collapse,
    /// A chevron pointing up, to bring a folded panel back.
    Expand,
    /// One to three triangles pointing left, for driving a lens's focus
    /// nearer by a small, medium, or large step (C13).
    Nearer(u8),
    /// One to three triangles pointing right, for driving it farther.
    Farther(u8),
    /// A speaker sounding, for the Audio tab (AU1) and for audio that
    /// plays (AU8).
    Speaker,
    /// A speaker crossed out, for audio that is muted (AU8).
    Muted,
    /// Bars of a waveform, for the waveform under the timeline (AU9).
    Waveform,
    /// A strip of film with its sprocket holes, for a reference video
    /// (AU4).
    Film,
    /// Headphones, for hearing a sound alone (AU15).
    Headphones,
    /// A pencil, for the drawing panel (AT28) and drawing freehand (AT29).
    Pencil,
    /// A pointer arrow, for picking and moving drawings (AT30).
    Pointer,
    /// A straight line between two ends, for drawing lines (AT29).
    Line,
    /// A curve bent toward two handles, for drawing curves (AT29).
    Curve,
    /// A line crossed by ticks, for a path's tick marks (AT32).
    Ticks,
    /// An open eye, for what is shown.
    Eye,
    /// An eye struck through, for what is hidden.
    EyeClosed,
    /// The padlock on a light's lane (LT16).
    Locked,
    Unlocked,
    /// A target, for a point of the picture a drawing follows (AT35).
    Target,
    /// A house, for where the rig's motors were called home (MC10).
    Home,
    /// The digit 0, for where the rig's motors are measured from (MC10).
    Zero,
    /// A cross, to remove something.
    Cross,
    /// A waste bin, to take something off the project for good.
    Trash,
    /// A plus, to make something new.
    Plus,
    /// A folder, to open something kept in one.
    Folder,
    /// A film light on a stand throwing a soft beam, for the Lighting tab
    /// (LT1) and lights that follow the playhead (LT8).
    FilmLight,
    /// A diamond, for a light's key on the Lighting tab's timeline (LT7).
    Keyframe,
    /// A diamond and a triangle pointing left to it, for going to the
    /// previous key (LT9).
    PreviousKey,
    /// A triangle pointing right to a diamond, for going to the next key.
    NextKey,
    /// Two rows of tiles, for the stops, whites, and gels of a light's key
    /// (LT7).
    Tiles,
    /// A lightning bolt, for a quick draft of a preview (MC29).
    Bolt,
    Power,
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
            Icon::SideBySide => {
                let thin = Stroke::new(stroke.width * 0.8, color);
                for x in [-0.44, 0.06] {
                    let pane = Rect::from_min_max(p(x, -0.32), p(x + 0.38, 0.32));
                    painter.rect_stroke(pane, 0.0, thin, egui::StrokeKind::Inside);
                }
            }
            Icon::Wipe => {
                painter.line_segment([p(0.0, -0.42), p(0.0, 0.42)], stroke);
                for sign in [-1.0, 1.0] {
                    triangle([(sign * 0.46, 0.0), (sign * 0.16, -0.2), (sign * 0.16, 0.2)]);
                }
            }
            Icon::Flip => {
                for sign in [-1.0, 1.0] {
                    let y = -sign * 0.18;
                    painter.line_segment([p(-sign * 0.38, y), p(sign * 0.37, y)], stroke);
                    painter.add(Shape::line(
                        vec![
                            p(sign * 0.16, y - sign * 0.22),
                            p(sign * 0.38, y),
                            p(sign * 0.16, y + sign * 0.22),
                        ],
                        stroke,
                    ));
                }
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
            Icon::XSheet => {
                let sheet = Rect::from_min_max(p(-0.3, -0.4), p(0.3, 0.4));
                let thin = Stroke::new(stroke.width * 0.6, color);
                painter.rect_stroke(sheet, 0.0, thin, egui::StrokeKind::Inside);
                let column = sheet.left() + sheet.width() * 0.3;
                painter.line_segment(
                    [
                        Pos2::new(column, sheet.top()),
                        Pos2::new(column, sheet.bottom()),
                    ],
                    thin,
                );
                for t in [0.2, 0.4, 0.6, 0.8] {
                    let y = sheet.top() + sheet.height() * t;
                    painter.line_segment(
                        [Pos2::new(sheet.left(), y), Pos2::new(sheet.right(), y)],
                        thin,
                    );
                }
            }
            Icon::Notes => {
                let thin = Stroke::new(stroke.width * 0.6, color);
                let (left, top, right, bottom, fold) = (-0.3, -0.4, 0.3, 0.4, 0.18);
                let page = vec![
                    p(left, top),
                    p(right - fold, top),
                    p(right, top + fold),
                    p(right, bottom),
                    p(left, bottom),
                ];
                painter.add(Shape::closed_line(page, thin));
                // The folded corner.
                let corner = vec![
                    p(right - fold, top),
                    p(right - fold, top + fold),
                    p(right, top + fold),
                ];
                painter.add(Shape::line(corner, thin));
                for (y, end) in [(0.0, 0.16), (0.14, 0.16), (0.28, 0.02)] {
                    painter.line_segment([p(-0.16, y), p(end, y)], thin);
                }
            }
            Icon::Clapperboard => {
                // A toy brick with a row of studs for the board.
                let outline = Stroke::new(stroke.width * 0.8, color);
                let body = Rect::from_min_max(p(-0.4, -0.02), p(0.4, 0.42));
                painter.rect_stroke(body, 0.0, outline, egui::StrokeKind::Inside);
                for x in [-0.2, 0.0, 0.2] {
                    painter.circle_filled(p(x, 0.2), side * 0.075, color);
                }
                // The clapper, three blocks tilted open about a hinge at the
                // left. A point is given along the clapper and up from its
                // hinge.
                let hinge = p(-0.4, -0.08);
                let (sin, cos) = (-0.22f32).sin_cos();
                let clapper = |along: f32, up: f32| {
                    let (x, y) = (along * side, -up * side);
                    hinge + Vec2::new(x * cos - y * sin, x * sin + y * cos)
                };
                for along in [0.0, 0.28, 0.56] {
                    let block = vec![
                        clapper(along, 0.0),
                        clapper(along + 0.24, 0.0),
                        clapper(along + 0.24, 0.18),
                        clapper(along, 0.18),
                    ];
                    painter.add(Shape::convex_polygon(block, color, Stroke::NONE));
                }
            }
            Icon::Camera => {
                let outline = Stroke::new(stroke.width * 0.8, color);
                let body = Rect::from_min_max(p(-0.42, -0.16), p(0.42, 0.32));
                painter.rect_stroke(body, 0.0, outline, egui::StrokeKind::Inside);
                // The viewfinder hump on top.
                let hump = [(-0.18, -0.15), (-0.1, -0.32), (0.1, -0.32), (0.18, -0.15)];
                let hump = hump.iter().map(|&(x, y)| p(x, y)).collect();
                painter.add(Shape::convex_polygon(hump, color, Stroke::NONE));
                painter.circle_stroke(p(0.0, 0.08), side * 0.15, outline);
            }
            Icon::MocoRig => {
                // Drawn on a grid of sixteenths, as it was designed.
                let q = |x: f32, y: f32| p(x / 16.0 - 0.5, y / 16.0 - 0.5);
                let width = |sixteenths: f32| side * sixteenths / 16.0;
                let line = |from: (f32, f32), to: (f32, f32), sixteenths: f32| {
                    painter.line_segment(
                        [q(from.0, from.1), q(to.0, to.1)],
                        Stroke::new(width(sixteenths), color),
                    );
                };
                let block = |left: f32, top: f32, right: f32, bottom: f32| {
                    painter.rect_filled(
                        Rect::from_min_max(q(left, top), q(right, bottom)),
                        0.0,
                        color,
                    );
                };
                // The rail on its legs.
                line((0.32, 13.2), (15.68, 13.2), 1.8);
                for x in [1.6, 14.4] {
                    line((x, 13.2), (x, 15.6), 1.4);
                }
                // The carriage, and the arm's two links between its joints.
                block(2.4, 10.6, 7.6, 12.4);
                painter.circle_filled(q(5.0, 10.0), width(1.3), color);
                line((5.0, 10.0), (7.8, 4.8), 1.9);
                painter.circle_filled(q(7.8, 4.8), width(1.4), color);
                line((7.8, 4.8), (10.6, 6.0), 1.9);
                // The camera, solid around its lens, which is left open so
                // it shows on any background.
                block(10.2, 4.0, 15.6, 4.9);
                block(10.2, 6.9, 15.6, 7.8);
                block(10.2, 4.9, 11.9, 6.9);
                block(13.9, 4.9, 15.6, 6.9);
            }
            Icon::BouncingBall => {
                let thin = Stroke::new(stroke.width * 0.6, color);
                painter.line_segment([p(-0.44, 0.36), p(0.44, 0.36)], thin);
                // The path of the last bounce, from the ground at the left
                // up and down to the ball.
                let height = |x: f32| 0.22 - 0.58 * (1.0 - ((x + 0.05) / 0.35).powi(2));
                let steps = 24;
                let path: Vec<Pos2> = (0..=steps)
                    .map(|i| -0.4 + 0.62 * i as f32 / steps as f32)
                    .map(|x| p(x, height(x)))
                    .collect();
                let trail = Stroke::new(thin.width, color.gamma_multiply(0.7));
                painter.extend(Shape::dashed_line(&path, trail, side * 0.09, side * 0.07));
                painter.circle_filled(p(0.3, 0.22), side * 0.12, color);
            }
            Icon::FilmLight => {
                let block = |left: f32, top: f32, right: f32, bottom: f32| {
                    painter.rect_filled(
                        Rect::from_min_max(p(left, top), p(right, bottom)),
                        0.0,
                        color,
                    );
                };
                // The lamp head seen from the side, and the lens at its front.
                block(-0.42, -0.42, -0.06, -0.1);
                block(-0.06, -0.46, 0.02, -0.06);
                // The soft beam it throws.
                let beam = vec![p(0.06, -0.42), p(0.48, -0.54), p(0.48, 0.02), p(0.06, -0.1)];
                painter.add(Shape::convex_polygon(
                    beam,
                    color.gamma_multiply(0.45),
                    Stroke::NONE,
                ));
                // The stand on its tripod legs.
                let outline = Stroke::new(stroke.width * 0.8, color);
                painter.line_segment([p(-0.24, -0.1), p(-0.24, 0.3)], outline);
                let legs = vec![p(-0.46, 0.46), p(-0.24, 0.3), p(-0.02, 0.46)];
                painter.add(Shape::line(legs, outline));
            }
            Icon::Keyframe => {
                let diamond = [(0.0, -0.36), (0.36, 0.0), (0.0, 0.36), (-0.36, 0.0)]
                    .iter()
                    .map(|&(x, y)| p(x, y))
                    .collect();
                painter.add(Shape::convex_polygon(diamond, color, Stroke::NONE));
            }
            Icon::PreviousKey | Icon::NextKey => {
                // Drawn pointing right, and mirrored for the previous key.
                let x = if self == Icon::NextKey { 1.0 } else { -1.0 };
                triangle([(-0.44 * x, -0.32), (0.0, 0.0), (-0.44 * x, 0.32)]);
                let diamond = [(0.24, -0.24), (0.46, 0.0), (0.24, 0.24), (0.02, 0.0)]
                    .iter()
                    .map(|&(dx, y)| p(dx * x, y))
                    .collect();
                painter.add(Shape::convex_polygon(diamond, color, Stroke::NONE));
            }
            Icon::Export => {
                let tray = vec![p(-0.38, 0.02), p(-0.38, 0.36), p(0.38, 0.36), p(0.38, 0.02)];
                painter.add(Shape::line(tray, stroke));
                painter.line_segment([p(0.0, 0.18), p(0.0, -0.22)], stroke);
                triangle([(0.0, -0.44), (0.2, -0.16), (-0.2, -0.16)]);
            }
            Icon::Collapse | Icon::Expand => {
                let tip = if self == Icon::Collapse { 0.16 } else { -0.16 };
                let points = vec![p(-0.32, -tip), p(0.0, tip), p(0.32, -tip)];
                painter.add(Shape::line(points, stroke));
            }
            Icon::Speaker | Icon::Muted => {
                // A box and the cone opening out of it to the right.
                let cone = [
                    p(-0.42, -0.12),
                    p(-0.24, -0.12),
                    p(0.02, -0.36),
                    p(0.02, 0.36),
                    p(-0.24, 0.12),
                    p(-0.42, 0.12),
                ];
                painter.add(Shape::convex_polygon(
                    cone[1..5].to_vec(),
                    color,
                    Stroke::NONE,
                ));
                painter.rect_filled(Rect::from_min_max(cone[0], cone[4]), 0.0, color);
                let thin = Stroke::new(stroke.width * 0.8, color);
                if self == Icon::Speaker {
                    // Two waves, the farther one larger.
                    for (radius, reach) in [(0.2, 0.7), (0.36, 0.75)] {
                        let center = p(-0.02, 0.0);
                        let points = (0..=12)
                            .map(|i| {
                                let angle = -reach + 2.0 * reach * i as f32 / 12.0;
                                center + Vec2::angled(angle) * side * radius
                            })
                            .collect();
                        painter.add(Shape::line(points, thin));
                    }
                } else {
                    painter.line_segment([p(0.14, -0.14), p(0.42, 0.14)], thin);
                    painter.line_segment([p(0.14, 0.14), p(0.42, -0.14)], thin);
                }
            }
            Icon::Waveform => {
                let bars = [0.18, 0.4, 0.7, 0.46, 0.8, 0.34, 0.22];
                let step = 0.84 / bars.len() as f32;
                for (i, height) in bars.iter().enumerate() {
                    let x = -0.42 + step * (i as f32 + 0.5);
                    let bar =
                        Rect::from_center_size(p(x, 0.0), Vec2::new(step * 0.55, *height) * side);
                    painter.rect_filled(bar, side * 0.03, color);
                }
            }
            Icon::Bolt => {
                // Not convex, but a polygon is filled from its first point,
                // clockwise, and every other point is in sight of this one.
                let points = [
                    (0.0375, -0.0875),
                    (0.3125, -0.0875),
                    (-0.1125, 0.45),
                    (-0.0375, 0.0625),
                    (-0.3125, 0.0625),
                    (0.1125, -0.45),
                ];
                let points = points.iter().map(|&(x, y)| p(x, y)).collect();
                painter.add(Shape::convex_polygon(points, color, Stroke::NONE));
            }
            Icon::Film => {
                let outline = Stroke::new(stroke.width * 0.8, color);
                let strip = Rect::from_min_max(p(-0.42, -0.34), p(0.42, 0.34));
                painter.rect_stroke(strip, 0.0, outline, egui::StrokeKind::Inside);
                // The picture between the rows of sprocket holes.
                let frame = Rect::from_min_max(p(-0.26, -0.16), p(0.26, 0.16));
                painter.rect_filled(frame, 0.0, color);
                for x in [-0.3, -0.1, 0.1, 0.3] {
                    for y in [-0.25, 0.25] {
                        let hole = Rect::from_center_size(p(x, y), Vec2::splat(side * 0.07));
                        painter.rect_filled(hole, 0.0, color);
                    }
                }
            }
            Icon::Headphones => {
                // The band over the top, and a cup at each end.
                let band = Stroke::new(stroke.width * 0.85, color);
                let middle = p(0.0, 0.06);
                let radius = side * 0.34;
                let points = (0..=20)
                    .map(|i| middle + Vec2::angled(PI + PI * i as f32 / 20.0) * radius)
                    .collect();
                painter.add(Shape::line(points, band));
                for x in [-0.44, 0.24] {
                    let cup = Rect::from_min_max(p(x, 0.02), p(x + 0.2, 0.4));
                    painter.rect_filled(cup, side * 0.05, color);
                }
            }
            Icon::Pencil => {
                // Along the pencil from its tip at the bottom left, and
                // across it.
                let along = Vec2::new(1.0, -1.0).normalized();
                let across = along.rot90();
                let tip = p(-0.42, 0.42);
                let at = |a: f32, c: f32| tip + (along * a + across * c) * side;
                let half = 0.12;
                triangle_at(
                    painter,
                    [at(0.0, 0.0), at(0.24, -half), at(0.24, half)],
                    color,
                );
                let body = vec![
                    at(0.3, -half),
                    at(0.86, -half),
                    at(0.86, half),
                    at(0.3, half),
                ];
                painter.add(Shape::convex_polygon(body, color, Stroke::NONE));
                let cap = vec![
                    at(0.92, -half),
                    at(1.08, -half),
                    at(1.08, half),
                    at(0.92, half),
                ];
                painter.add(Shape::convex_polygon(cap, color, Stroke::NONE));
            }
            Icon::Pointer => {
                triangle([(-0.26, -0.44), (-0.26, 0.3), (0.26, 0.1)]);
                let tail = [(-0.08, 0.12), (0.04, 0.06), (0.18, 0.4), (0.06, 0.46)];
                let tail = tail.iter().map(|&(x, y)| p(x, y)).collect();
                painter.add(Shape::convex_polygon(tail, color, Stroke::NONE));
            }
            Icon::Line => {
                let (a, b) = (p(-0.34, 0.34), p(0.34, -0.34));
                painter.line_segment([a, b], stroke);
                for end in [a, b] {
                    painter.rect_filled(
                        Rect::from_center_size(end, Vec2::splat(side * 0.2)),
                        0.0,
                        color,
                    );
                }
            }
            Icon::Curve => {
                let ends = [p(-0.38, 0.3), p(-0.2, -0.5), p(0.2, -0.5), p(0.38, 0.3)];
                let points = (0..=20)
                    .map(|i| {
                        let t = i as f32 / 20.0;
                        let u = 1.0 - t;
                        let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
                        let mut at = Vec2::ZERO;
                        for (end, w) in ends.iter().zip(w) {
                            at += end.to_vec2() * w;
                        }
                        at.to_pos2()
                    })
                    .collect();
                painter.add(Shape::line(points, stroke));
                for end in [ends[0], ends[3]] {
                    painter.circle_filled(end, side * 0.1, color);
                }
            }
            Icon::Ticks => {
                painter.line_segment([p(-0.44, 0.0), p(0.44, 0.0)], stroke);
                let thin = Stroke::new(stroke.width * 0.8, color);
                for (x, reach) in [
                    (-0.4, 0.32),
                    (-0.12, 0.18),
                    (0.08, 0.18),
                    (0.22, 0.18),
                    (0.4, 0.32),
                ] {
                    painter.line_segment([p(x, -reach), p(x, reach)], thin);
                }
            }
            Icon::Tiles => {
                for row in [-0.2, 0.2] {
                    for column in [-0.3, 0.0, 0.3] {
                        let tile = Rect::from_center_size(p(column, row), Vec2::splat(side * 0.24));
                        painter.rect_filled(tile, side * 0.03, color);
                    }
                }
            }
            Icon::Eye | Icon::EyeClosed => {
                let thin = Stroke::new(stroke.width * 0.8, color);
                // Two arcs meeting at the corners of the eye.
                for sign in [-1.0, 1.0] {
                    let points = (0..=16)
                        .map(|i| {
                            let x = -0.44 + 0.88 * i as f32 / 16.0;
                            let y = sign * 0.3 * (1.0 - (x / 0.44).powi(2));
                            p(x, y)
                        })
                        .collect();
                    painter.add(Shape::line(points, thin));
                }
                painter.circle_filled(center, side * 0.13, color);
                if self == Icon::EyeClosed {
                    painter.line_segment([p(-0.38, 0.38), p(0.38, -0.38)], stroke);
                }
            }
            Icon::Locked | Icon::Unlocked => {
                let body = Rect::from_min_max(p(-0.32, -0.06), p(0.32, 0.42));
                painter.rect_stroke(body, 2.0, stroke, egui::StrokeKind::Middle);
                painter.circle_filled(p(0.0, 0.18), side * 0.07, color);
                // The open shackle swings out to the right.
                let x = if self == Icon::Locked { 0.0 } else { 0.27 };
                let mut shackle = vec![p(x - 0.18, -0.06)];
                for i in 0..=12 {
                    let angle = PI * i as f32 / 12.0;
                    shackle.push(p(x - angle.cos() * 0.18, -0.24 - angle.sin() * 0.18));
                }
                if self == Icon::Locked {
                    shackle.push(p(0.18, -0.06));
                }
                painter.add(Shape::line(shackle, stroke));
            }
            Icon::Power => {
                // Most of a circle, open at the top for the line.
                let arc = (0..=24)
                    .map(|i| {
                        let angle = PI * (-0.3 + 1.6 * i as f32 / 24.0);
                        p(angle.cos() * 0.38, angle.sin() * 0.38 + 0.05)
                    })
                    .collect();
                painter.add(Shape::line(arc, stroke));
                painter.line_segment([p(0.0, -0.44), p(0.0, 0.02)], stroke);
            }
            Icon::Target => {
                let thin = Stroke::new(stroke.width * 0.8, color);
                painter.circle_stroke(center, side * 0.28, thin);
                for (x, y) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                    painter.line_segment([p(x * 0.12, y * 0.12), p(x * 0.46, y * 0.46)], thin);
                }
            }
            Icon::Home => {
                let thin = Stroke::new(stroke.width * 0.8, color);
                let roof = vec![p(-0.44, 0.02), p(0.0, -0.38), p(0.44, 0.02)];
                painter.add(Shape::line(roof, thin));
                let walls = vec![p(-0.3, -0.06), p(-0.3, 0.38), p(0.3, 0.38), p(0.3, -0.06)];
                painter.add(Shape::line(walls, thin));
            }
            Icon::Zero => {
                let digit = (0..24)
                    .map(|i| {
                        let angle = PI * i as f32 / 12.0;
                        p(angle.cos() * 0.25, angle.sin() * 0.4)
                    })
                    .collect();
                painter.add(Shape::closed_line(digit, stroke));
            }
            Icon::Cross => {
                painter.line_segment([p(-0.28, -0.28), p(0.28, 0.28)], stroke);
                painter.line_segment([p(-0.28, 0.28), p(0.28, -0.28)], stroke);
            }
            Icon::Trash => {
                let thin = Stroke::new(stroke.width * 0.8, color);
                // The lid and its handle.
                painter.line_segment([p(-0.38, -0.26), p(0.38, -0.26)], thin);
                let handle = vec![
                    p(-0.12, -0.26),
                    p(-0.12, -0.4),
                    p(0.12, -0.4),
                    p(0.12, -0.26),
                ];
                painter.add(Shape::line(handle, thin));
                // The bin, narrowing to its foot, with two ribs.
                let bin = vec![
                    p(-0.28, -0.16),
                    p(-0.22, 0.42),
                    p(0.22, 0.42),
                    p(0.28, -0.16),
                ];
                painter.add(Shape::closed_line(bin, thin));
                for x in [-0.07, 0.07] {
                    painter.line_segment([p(x, -0.04), p(x, 0.3)], thin);
                }
            }
            Icon::Plus => {
                painter.line_segment([p(-0.36, 0.0), p(0.36, 0.0)], stroke);
                painter.line_segment([p(0.0, -0.36), p(0.0, 0.36)], stroke);
            }
            Icon::Folder => {
                // The folder's back with its tab at the top left, and its
                // front, open a little from the back.
                let thin = Stroke::new(stroke.width * 0.8, color);
                let back = vec![
                    p(-0.42, 0.34),
                    p(-0.42, -0.32),
                    p(-0.12, -0.32),
                    p(-0.02, -0.2),
                    p(0.36, -0.2),
                    p(0.36, -0.06),
                ];
                painter.add(Shape::line(back, thin));
                let front = vec![
                    p(-0.42, 0.34),
                    p(-0.26, -0.06),
                    p(0.46, -0.06),
                    p(0.3, 0.34),
                ];
                painter.add(Shape::closed_line(front, thin));
            }
            Icon::Nearer(count) | Icon::Farther(count) => {
                // Filled triangles overlapping like the transport's first and
                // last frame icons, one to three of them.
                let count = count.clamp(1, 3);
                let dir = if matches!(self, Icon::Nearer(_)) {
                    -1.0
                } else {
                    1.0
                };
                let (width, step) = (0.34, 0.27);
                let span = width + step * f32::from(count - 1);
                for i in 0..count {
                    let back = -span / 2.0 + step * f32::from(i);
                    let (back, tip) = (dir * back, dir * (back + width));
                    triangle([(back, -0.32), (tip, 0.0), (back, 0.32)]);
                }
            }
        }
    }
}

/// A filled triangle through three points.
fn triangle_at(painter: &egui::Painter, points: [Pos2; 3], color: Color32) {
    painter.add(Shape::convex_polygon(points.to_vec(), color, Stroke::NONE));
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
    height: f32,
    /// Other texts it is wide enough for.
    room_for: Vec<String>,
    /// Whether a toggle that is on fills itself, rather than its caller
    /// painting the fill under it.
    on_fill: bool,
    /// Whether a line is drawn around it.
    framed: bool,
    /// How far along what it stops is, and how far the rest of it has
    /// darkened, both from 0 to 1.
    progress: Option<(f32, f32)>,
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
            height: BUTTON_HEIGHT,
            room_for: Vec::new(),
            on_fill: true,
            framed: false,
            progress: None,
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
            height: BUTTON_HEIGHT,
            room_for: Vec::new(),
            on_fill: true,
            framed: false,
            progress: None,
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

    /// Leaves a toggle that is on unfilled, for a highlight painted under
    /// it that moves between buttons (U12).
    pub fn on_fill(mut self, fill: bool) -> Self {
        self.on_fill = fill;
        self
    }

    pub fn primary(mut self) -> Self {
        self.kind = Kind::Primary;
        self
    }

    /// Draws a line around the button, for one of a set laid out in a grid,
    /// where text alone would not show how far each reaches.
    pub fn framed(mut self) -> Self {
        self.framed = true;
        self
    }

    /// Fills a primary button from the left only as far as `share`, from 0
    /// to 1, and darkens the rest, for one that stops what is that far along.
    /// `begun` is how far the rest has darkened, from 0 to 1, as it starts.
    pub fn progress(mut self, share: f32, begun: f32) -> Self {
        self.progress = Some((share.clamp(0.0, 1.0), begun.clamp(0.0, 1.0)));
        self
    }

    pub fn min_width(mut self, width: f32) -> Self {
        self.min_width = width;
        self
    }

    pub fn height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }

    /// Makes the button wide enough for any of `texts` in place of its own,
    /// for text that changes while it shows.
    pub fn room_for(mut self, texts: impl IntoIterator<Item = String>) -> Self {
        self.room_for = texts.into_iter().collect();
        self
    }
}

impl Widget for ToolButton {
    fn ui(self, ui: &mut Ui) -> Response {
        let font = TextStyle::Button.resolve(ui.style());
        let layout = |text| {
            ui.painter()
                .layout_no_wrap(text, font.clone(), Color32::PLACEHOLDER)
        };
        let galley = self.text.map(layout);
        let room = self.room_for.into_iter().map(layout);
        let room = room.fold(0.0_f32, |width, galley| width.max(galley.size().x));
        let icon_width = if self.icon.is_some() { ICON_SIZE } else { 0.0 };
        let text_width = galley.as_ref().map_or(0.0, |g| g.size().x);
        let gap = if self.icon.is_some() && galley.is_some() {
            ICON_GAP
        } else {
            0.0
        };
        let content = icon_width + gap + text_width;
        let widest = content.max(icon_width + gap + room);
        let width = (widest + 2.0 * PADDING).max(self.min_width);
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(width, self.height), Sense::click());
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
            Kind::Toggle(true) if self.on_fill => (visuals.selection.bg_fill, theme::text()),
            Kind::Toggle(_) | Kind::Plain => (Color32::TRANSPARENT, theme::text()),
        };
        let painter = ui.painter();
        if let Some((share, begun)) = self.progress {
            painter.rect_filled(rect, 0.0, fill.lerp_to_gamma(Color32::BLACK, 0.4 * begun));
            let done = Vec2::new(rect.width() * share, rect.height());
            painter.rect_filled(Rect::from_min_size(rect.min, done), 0.0, fill);
        } else {
            painter.rect_filled(rect, 0.0, fill);
        }
        if self.framed {
            painter.rect_stroke(
                rect,
                0.0,
                Stroke::new(1.0, theme::border()),
                egui::StrokeKind::Inside,
            );
        }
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

pub const SWITCH_SIZE: Vec2 = Vec2::new(30.0, 16.0);

/// Fills `rect` as a switch that is `on` or off, `lit` while hovered: a
/// flat track with a square knob that slides across and turns the track
/// brick red as it goes.
pub fn paint_switch(ui: &Ui, rect: Rect, id: egui::Id, on: bool, lit: bool) {
    let how_on = ui.ctx().animate_bool_with_time(id, on, 0.12);
    let off_track = if lit {
        theme::text_dim().gamma_multiply(0.6)
    } else {
        theme::border()
    };
    let on_track = if lit {
        theme::brick_hover()
    } else {
        theme::brick()
    };
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, off_track.lerp_to_gamma(on_track, how_on));
    let knob = rect.height() - 6.0;
    let left = rect.left() + 3.0 + knob / 2.0;
    let right = rect.right() - 3.0 - knob / 2.0;
    let center = Pos2::new(left + (right - left) * how_on, rect.center().y);
    let color = theme::text_dim().lerp_to_gamma(theme::on_brick(), how_on);
    painter.rect_filled(
        Rect::from_center_size(center, Vec2::splat(knob)),
        0.0,
        color,
    );
}

/// A switch alone, [`SWITCH_SIZE`], named `name` for screen readers.
/// Returns its response, clicked when it is flipped.
pub fn switch(ui: &mut Ui, on: bool, name: String) -> Response {
    switch_sized(ui, SWITCH_SIZE, on, name)
}

/// A switch alone, `size` large, named `name` for screen readers. Returns
/// its response, clicked when it is flipped.
pub fn switch_sized(ui: &mut Ui, size: Vec2, on: bool, name: String) -> Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, enabled, on, &name));
    paint_switch(ui, rect, response.id, on, response.hovered());
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A row with `label` at its left and a switch at its right. A click
/// anywhere on the row flips it. Returns its response.
pub fn switch_row(ui: &mut Ui, label: String, on: bool, idle: Color32) -> Response {
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), BUTTON_HEIGHT),
        Sense::click(),
    );
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, enabled, on, &label));
    let lit = response.hovered();
    let color = if lit { theme::text() } else { idle };
    let galley = ui
        .painter()
        .layout_no_wrap(label, TextStyle::Body.resolve(ui.style()), color);
    let at = Pos2::new(rect.left(), rect.center().y - galley.size().y / 2.0);
    ui.painter().galley(at, galley, color);
    let track = Rect::from_center_size(
        Pos2::new(rect.right() - SWITCH_SIZE.x / 2.0, rect.center().y),
        SWITCH_SIZE,
    );
    paint_switch(ui, track, response.id, on, lit);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Inset of a color from the edge of its tile.
const CHIP_INSET: f32 = 4.0;

/// A tile of a bar of colors, `width` wide, named `name` for screen
/// readers. It is filled with the brick accent while `chosen`, as a picked
/// tool is, and lit while hovered. A tile without a color shows the hue spectrum.
pub fn color_tile(
    ui: &mut Ui,
    width: f32,
    chosen: bool,
    name: &str,
    color: Option<Color32>,
) -> Response {
    let height = BUTTON_HEIGHT - 4.0;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::selected(Role::Button, enabled, chosen, name));
    let lit = response.hovered() || response.is_pointer_button_down_on();
    let fill = if chosen {
        theme::brick()
    } else if lit {
        theme::border()
    } else {
        theme::surface()
    };
    ui.painter().rect_filled(rect, 0.0, fill);
    let chip = rect.shrink(CHIP_INSET);
    if let Some(color) = color {
        ui.painter().rect_filled(chip, 0.0, color);
    } else {
        let mut mesh = egui::Mesh::default();
        let stops = 6;
        for i in 0..=stops {
            let t = i as f32 / stops as f32;
            let hue = egui::ecolor::Hsva::new(t, 0.85, 1.0, 1.0);
            let x = chip.left() + chip.width() * t;
            mesh.colored_vertex(egui::pos2(x, chip.top()), hue.into());
            mesh.colored_vertex(egui::pos2(x, chip.bottom()), hue.into());
            if i > 0 {
                let at = (2 * i) as u32;
                mesh.add_triangle(at - 2, at - 1, at);
                mesh.add_triangle(at - 1, at, at + 1);
            }
        }
        ui.painter().add(egui::Shape::mesh(mesh));
    }
    // Keep red distinguishable against the selected tile.
    if chosen {
        ui.painter().rect_stroke(
            chip,
            0.0,
            Stroke::new(1.0, theme::background()),
            egui::StrokeKind::Outside,
        );
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

const RAIL_HEIGHT: f32 = 10.0;
/// How many bands a colored rail is drawn in.
const RAIL_BANDS: usize = 48;

/// Adds `slider` as wide as `ui` with no rail of its own. Returns its
/// response, the rail's place, lined up with the values the handle shows
/// there, and the slot under the handle to paint it in.
fn bare_slider(
    ui: &mut egui::Ui,
    slider: egui::Slider<'_>,
) -> (egui::Response, Rect, egui::layers::ShapeIdx) {
    let slot = ui.painter().add(Shape::Noop);
    let response = ui
        .scope(|ui| {
            ui.spacing_mut().slider_width = ui.available_width();
            ui.spacing_mut().slider_rail_height = 0.0;
            ui.add(slider.show_value(false))
        })
        .inner;
    // Inset as egui insets the handle's path.
    let inset = response.rect.height() / 2.5 * 0.75;
    let rect = Rect::from_center_size(
        response.rect.center(),
        Vec2::new(response.rect.width() - 2.0 * inset, RAIL_HEIGHT),
    );
    (response, rect, slot)
}

/// The line around a slider's rail, so a dark end still shows on the panel.
fn rail_ring(rect: Rect) -> Shape {
    Shape::rect_stroke(
        rect.expand(1.0),
        0.0,
        Stroke::new(1.0, theme::border()),
        egui::StrokeKind::Inside,
    )
}

/// A slider as wide as `ui` whose rail is painted `color_at` each share of
/// the way along it, so it shows what the setting does as it is dragged. It
/// is flat and square like every other rail (U1), ringed so a dark end still
/// shows on the panel, and faded while the slider is disabled.
pub fn rail_slider(
    ui: &mut egui::Ui,
    slider: egui::Slider<'_>,
    color_at: impl Fn(f32) -> Color32,
) -> egui::Response {
    let (response, rect, slot) = bare_slider(ui, slider);
    let enabled = ui.is_enabled();
    let mut mesh = egui::Mesh::default();
    for band in 0..=RAIL_BANDS {
        let share = band as f32 / RAIL_BANDS as f32;
        let x = egui::lerp(rect.left()..=rect.right(), share);
        let mut color = color_at(share);
        if !enabled {
            color = color.gamma_multiply(0.4);
        }
        let top = mesh.vertices.len() as u32;
        mesh.colored_vertex(Pos2::new(x, rect.top()), color);
        mesh.colored_vertex(Pos2::new(x, rect.bottom()), color);
        if band > 0 {
            mesh.add_triangle(top - 2, top - 1, top);
            mesh.add_triangle(top - 1, top, top + 1);
        }
    }
    ui.painter()
        .set(slot, Shape::Vec(vec![Shape::mesh(mesh), rail_ring(rect)]));
    response
}

/// A slider as wide as `ui` for a position in whole steps across `range`,
/// its rail filled with the brick accent from 0, or from the end nearest 0,
/// to the position, with a notch at 0 where that is along the way. `now` is
/// where the thing positioned really is, marked by a pointer over the rail,
/// so how far it has yet to go shows at a glance.
pub fn position_slider(
    ui: &mut egui::Ui,
    value: &mut f32,
    range: RangeInclusive<f32>,
    now: Option<f32>,
) -> egui::Response {
    let slider = egui::Slider::new(value, range.clone()).step_by(1.0);
    let (response, rect, slot) = bare_slider(ui, slider);
    let x = |at: f32| egui::remap_clamp(at, range.clone(), rect.x_range());
    let zero = x(0.0);
    let filled = Rect::from_x_y_ranges(zero.min(x(*value))..=zero.max(x(*value)), rect.y_range());
    let mut shapes = vec![
        Shape::rect_filled(rect, 0.0, theme::surface()),
        Shape::rect_filled(filled, 0.0, theme::brick()),
        rail_ring(rect),
    ];
    if *range.start() < 0.0 && *range.end() > 0.0 {
        shapes.push(Shape::vline(
            zero,
            rect.y_range(),
            Stroke::new(1.0, theme::text_dim()),
        ));
    }
    if let Some(now) = now {
        let (x, top) = (x(now), rect.top() - 1.0);
        shapes.push(Shape::vline(
            x,
            rect.y_range(),
            Stroke::new(1.5, theme::text()),
        ));
        shapes.push(Shape::convex_polygon(
            vec![
                Pos2::new(x - 4.5, top - 6.0),
                Pos2::new(x + 4.5, top - 6.0),
                Pos2::new(x, top),
            ],
            theme::text(),
            Stroke::NONE,
        ));
    }
    ui.painter().set(slot, Shape::Vec(shapes));
    response
}

const DIAL_RING: f32 = 3.0;

/// A dial `size` across with `icon` in it, for a position along a range: its
/// ring runs clockwise from its lower left, filled with the brick accent
/// from where 0 is to `at` and marked there, both shares of the way round.
/// With no position the ring is empty and the icon dim.
pub fn dial(ui: &mut Ui, size: f32, icon: Icon, zero: f32, at: Option<f32>) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let painter = ui.painter();
    let radius = (size - DIAL_RING) / 2.0;
    let toward = |share: f32| Vec2::angled((0.75 + 1.5 * share) * PI);
    let arc = |from: f32, to: f32, color: Color32| {
        let steps = (48.0 * (to - from)).ceil().max(1.0) as usize;
        let points = (0..=steps)
            .map(|i| {
                let share = egui::lerp(from..=to, i as f32 / steps as f32);
                rect.center() + toward(share) * radius
            })
            .collect();
        painter.add(Shape::line(points, Stroke::new(DIAL_RING, color)));
    };
    arc(0.0, 1.0, theme::border());
    let mut color = theme::text_dim();
    if let Some(at) = at {
        color = theme::text();
        if at != zero {
            arc(zero.min(at), zero.max(at), theme::brick_hover());
        }
        let mark = [radius - 4.0, radius + DIAL_RING / 2.0];
        painter.line_segment(
            mark.map(|reach| rect.center() + toward(at) * reach),
            Stroke::new(2.0, color),
        );
    }
    let square = Rect::from_center_size(rect.center(), Vec2::splat(ICON_SIZE));
    icon.paint(painter, square, color);
}

pub const SEGMENT_HEIGHT: f32 = 32.0;

/// A choice of one of a few `options`, side by side in one bordered box as
/// `width` wide, the one picked filled with the brick accent (U2), so every
/// option reads as one that can be clicked. Returns whether `value` changed.
pub fn segmented<T: PartialEq + Copy>(
    ui: &mut Ui,
    width: f32,
    value: &mut T,
    options: &[(T, String)],
) -> bool {
    segmented_with_hints(ui, width, value, options, None, |_| None)
}

/// A segmented control with an optional hint for each choice.
pub fn segmented_with_hints<T: PartialEq + Copy>(
    ui: &mut Ui,
    width: f32,
    value: &mut T,
    options: &[(T, String)],
    motion: Option<&mut TabMotion<T>>,
    hint: impl Fn(T) -> Option<String>,
) -> bool {
    let id = ui.next_auto_id();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, SEGMENT_HEIGHT), Sense::hover());
    let each = width / options.len().max(1) as f32;
    let enabled = ui.is_enabled();
    let font = TextStyle::Button.resolve(ui.style());
    let mut changed = false;
    ui.painter().rect_filled(rect, 0.0, theme::background());
    // Track the highlight relative to the strip so it follows scrolling.
    let origin = rect.min.to_vec2();
    let local_rect = |index: usize| {
        Rect::from_min_size(
            egui::pos2(each * index as f32, 0.0),
            Vec2::new(each, SEGMENT_HEIGHT),
        )
    };
    let highlight = motion.and_then(|motion| {
        let buttons: Vec<_> = options
            .iter()
            .enumerate()
            .map(|(index, (option, _))| (*option, local_rect(index)))
            .collect();
        let now = ui.input(|i| i.time);
        motion.show(Some(*value), now);
        if motion.moving(now) {
            ui.ctx().request_repaint();
        }
        motion
            .highlight(&buttons, now)
            .map(|r| r.translate(origin).shrink(1.0))
    });
    for (index, (option, label)) in options.iter().enumerate() {
        let segment = local_rect(index).translate(origin);
        let response = ui
            .interact(segment, id.with(index), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let on = *value == *option;
        response.widget_info(|| WidgetInfo::selected(Role::RadioButton, enabled, on, label));
        if response.clicked() && !on {
            *value = *option;
            changed = true;
        }
        let (fill, color) = if on {
            let fill = if response.hovered() {
                theme::brick_hover()
            } else {
                theme::brick()
            };
            (fill, theme::on_brick())
        } else if response.hovered() {
            (ui.visuals().widgets.hovered.weak_bg_fill, theme::text())
        } else {
            (Color32::TRANSPARENT, theme::text_dim())
        };
        if response.hovered()
            && let Some(text) = hint(*option)
        {
            response.on_hover_text(text);
        }
        let painter = ui.painter();
        if highlight.is_none() || !on {
            painter.rect_filled(segment.shrink(1.0), 0.0, fill);
        }
        if index > 0 {
            painter.vline(
                segment.left(),
                segment.y_range().shrink(6.0),
                Stroke::new(1.0, theme::border()),
            );
        }
        let galley = painter.layout_no_wrap(label.clone(), font.clone(), color);
        let at = segment.center() - galley.size() / 2.0;
        if let Some(lit) = highlight {
            let painter = painter.with_clip_rect(segment);
            painter.rect_filled(lit, 0.0, if on { fill } else { theme::brick() });
            paint_lit(
                &painter,
                Some(lit),
                if on { theme::text_dim() } else { color },
                |p, color| {
                    p.galley_with_override_text_color(at, galley.clone(), color);
                },
            );
        } else {
            painter.galley(at, galley, color);
        }
    }
    ui.painter().rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0, theme::border()),
        egui::StrokeKind::Inside,
    );
    changed
}
