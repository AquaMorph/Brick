//! Painting drawings over the frame: their lines and ticks, the handles of
//! the one selected, the point it follows and its trail, and the loupe that
//! places it by hand (AT29, AT30, AT35, AT37, AT38).

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2};

use crate::theme;
use brick_project::{Drawing, Kind, Point, TickStyle, Ticks};

use super::follow::Followed;
use super::geometry::Placement;
use super::geometry::{Path, Tick, line_points, ticks};
use super::{PICK_DISTANCE, add, color32};

/// Half the side of a handle's square.
const HANDLE_SIZE: f32 = 4.5;

/// How near, in points, the pointer must be to the target of a followed
/// point to drag it (AT38).
pub(super) const TARGET_REACH: f32 = 12.0;

/// The side of the magnifier shown while a point is placed, in points, and
/// how many times larger it shows the picture than the viewer does (AT35,
/// AT38).
const LOUPE_SIDE: f32 = 132.0;
const LOUPE_ZOOM: f32 = 4.0;

/// The colors of the target while picking a point (AT35), by how well the
/// point under the pointer can be followed: a corner or a mark, little
/// detail, and nothing to follow.
pub(super) const GOOD: Color32 = Color32::from_rgb(0x30, 0xd1, 0x58);
pub(super) const WEAK: Color32 = Color32::from_rgb(0xff, 0x9f, 0x0a);
pub(super) const LOST: Color32 = Color32::from_rgb(0xff, 0x45, 0x3a);

/// A path's line on the screen, and its ticks there, for a drawing that has
/// ticks (AT32).
pub(super) fn screen_ticks(
    placement: Placement,
    drawing: &Drawing,
    offset: Point,
) -> Option<(Path, Vec<Tick>)> {
    let settings = drawing.ticks.as_ref().filter(|_| drawing.kind.is_path())?;
    let points: Vec<Pos2> = drawing
        .points
        .iter()
        .map(|p| placement.to_screen(add(*p, offset)))
        .collect();
    let path = Path::new(line_points(drawing.kind, &points));
    let ticks = ticks(&path, settings);
    Some((path, ticks))
}

/// A ring around the tick under the pointer or being dragged, showing it
/// can be moved along its path (AT33).
pub(super) fn paint_held_tick(shapes: &mut Vec<Shape>, at: Pos2, width: f32) {
    let radius = HANDLE_SIZE + 2.0 + width / 2.0;
    shapes.push(Shape::circle_stroke(
        at,
        radius,
        Stroke::new(3.5, Color32::from_black_alpha(140)),
    ));
    shapes.push(Shape::circle_stroke(
        at,
        radius,
        Stroke::new(1.5, Color32::WHITE),
    ));
}

/// The points of a drawing that can be dragged: a line's ends, and a
/// curve's ends and handles (AT30).
pub(super) fn handles(drawing: &Drawing) -> Vec<usize> {
    match drawing.kind {
        Kind::Stroke => Vec::new(),
        Kind::Line => vec![0, 1],
        Kind::Curve => vec![0, 1, 2, 3],
    }
}

/// A drawing's line, its ticks, and their numbers (AT29, AT32, AT34,
/// AT37).
pub(super) fn paint_drawing(
    painter: &egui::Painter,
    shapes: &mut Vec<Shape>,
    placement: Placement,
    drawing: &Drawing,
    offset: Point,
    frame_number: Option<u32>,
) {
    let color = color32(drawing.color);
    let points: Vec<Pos2> = drawing
        .points
        .iter()
        .map(|p| placement.to_screen(add(*p, offset)))
        .collect();
    let line = line_points(drawing.kind, &points);
    shapes.push(Shape::line(
        line.clone(),
        Stroke::new(drawing.width + 2.0, EDGE),
    ));
    shapes.push(Shape::line(line.clone(), Stroke::new(drawing.width, color)));
    let Some(settings) = drawing.ticks.as_ref().filter(|_| drawing.kind.is_path()) else {
        return;
    };
    let path = Path::new(line);
    // The tick of the frame in the viewer (AT34).
    let marked = settings
        .first_frame
        .zip(frame_number)
        .and_then(|(first, shown)| shown.checked_sub(first))
        .map(|i| i as usize);
    let color = settings.color.map_or(color, color32);
    let mut numbers = Vec::new();
    let ticks = ticks(&path, settings);
    for tick in &ticks {
        let reach = paint_tick(shapes, tick, settings, drawing.width, color);
        if marked == Some(tick.index) {
            shapes.push(Shape::circle_stroke(
                tick.at,
                reach + 3.0,
                Stroke::new(2.0, Color32::WHITE),
            ));
            shapes.push(Shape::circle_stroke(
                tick.at,
                reach + 5.0,
                Stroke::new(2.0, color),
            ));
        }
        if settings.numbers {
            let label = settings
                .first_frame
                .map_or(tick.index as u32 + 1, |f| f + tick.index as u32);
            let galley =
                painter.layout_no_wrap(label.to_string(), FontId::proportional(11.0), color);
            let at = tick.at + tick.across * (reach + 4.0 + galley.size().y / 2.0);
            let rect = Align2::CENTER_CENTER.anchor_size(at, galley.size());
            numbers.push((rect.expand(2.0), galley));
        }
    }
    // Over every tick, so none is drawn across a number.
    let rects: Vec<Rect> = numbers.iter().map(|(rect, _)| *rect).collect();
    let shown = numbers_shown(&rects, marked);
    for ((rect, galley), _) in numbers.into_iter().zip(shown).filter(|(_, shown)| *shown) {
        shapes.push(Shape::rect_filled(
            rect,
            2.0,
            Color32::from_black_alpha(140),
        ));
        shapes.push(Shape::galley(rect.min + Vec2::splat(2.0), galley, color));
    }
}

/// Which of the numbers of a path's ticks, in the ticks' order, are shown so
/// that none covers another (AT32): the `marked` tick's first (AT34), then
/// those of the keys at either end, then each of the others there is room
/// for.
fn numbers_shown(numbers: &[Rect], marked: Option<usize>) -> Vec<bool> {
    let mut shown = vec![false; numbers.len()];
    let mut kept: Vec<Rect> = Vec::new();
    let keys = [Some(0), numbers.len().checked_sub(1)];
    for index in marked
        .into_iter()
        .chain(keys.into_iter().flatten())
        .chain(0..numbers.len())
    {
        let Some(rect) = numbers.get(index) else {
            continue;
        };
        if !shown[index] && !kept.iter().any(|other| other.intersects(*rect)) {
            shown[index] = true;
            kept.push(*rect);
        }
    }
    shown
}

/// The faint dark edge under lines and ticks, which keeps them readable on
/// a light picture.
const EDGE: Color32 = Color32::from_black_alpha(90);

/// One tick drawn in its style (AT37), on a line `width` wide. Returns how
/// far it reaches from the path, for its number and its mark (AT34).
fn paint_tick(
    shapes: &mut Vec<Shape>,
    tick: &Tick,
    settings: &Ticks,
    width: f32,
    color: Color32,
) -> f32 {
    let size = settings.size;
    let stroke = (width * 0.75).max(1.5);
    // A shape drawn twice: on its dark edge, then in its color.
    let mut line = |ends: [Pos2; 2], thickness: f32| {
        shapes.push(Shape::line_segment(
            ends,
            Stroke::new(thickness + 2.0, EDGE),
        ));
        shapes.push(Shape::line_segment(ends, Stroke::new(thickness, color)));
    };
    match settings.style {
        TickStyle::Lines => {
            let reach = size
                * if tick.key {
                    9.0 + width
                } else {
                    5.0 + width / 2.0
                };
            line(
                [tick.at - tick.across * reach, tick.at + tick.across * reach],
                stroke,
            );
            reach
        }
        TickStyle::Chart => {
            // Ticks to one side, as on a paper spacing chart, the keys
            // circled.
            let reach = size
                * if tick.key {
                    12.0 + width
                } else {
                    7.0 + width / 2.0
                };
            line([tick.at, tick.at + tick.across * reach], stroke);
            if tick.key {
                let radius = size * (5.0 + width / 2.0);
                shapes.push(Shape::circle_stroke(
                    tick.at,
                    radius,
                    Stroke::new(stroke + 2.0, EDGE),
                ));
                shapes.push(Shape::circle_stroke(
                    tick.at,
                    radius,
                    Stroke::new(stroke, color),
                ));
            }
            reach
        }
        TickStyle::Dots => {
            let radius = size
                * if tick.key {
                    3.5 + width * 0.6
                } else {
                    2.5 + width * 0.4
                };
            shapes.push(Shape::circle_filled(tick.at, radius + 1.0, EDGE));
            shapes.push(Shape::circle_filled(tick.at, radius, color));
            if tick.key {
                let ring = radius + 3.0;
                shapes.push(Shape::circle_stroke(tick.at, ring, Stroke::new(3.5, EDGE)));
                shapes.push(Shape::circle_stroke(tick.at, ring, Stroke::new(1.5, color)));
                ring
            } else {
                radius
            }
        }
        TickStyle::Rings => {
            // About the size of a ball being animated along the path.
            let radius = size * (8.0 + width);
            let thickness = if tick.key { stroke * 1.8 } else { stroke * 0.8 };
            if tick.key {
                shapes.push(Shape::circle_filled(
                    tick.at,
                    radius,
                    color.gamma_multiply(0.18),
                ));
            }
            shapes.push(Shape::circle_stroke(
                tick.at,
                radius,
                Stroke::new(thickness + 2.0, EDGE),
            ));
            shapes.push(Shape::circle_stroke(
                tick.at,
                radius,
                Stroke::new(thickness, color),
            ));
            radius
        }
    }
}

/// The selected drawing's handles (AT30): squares at a line's or curve's
/// ends, circles at a curve's handles joined to its ends, and a dashed box
/// around a freehand stroke.
pub(super) fn paint_handles(
    shapes: &mut Vec<Shape>,
    placement: Placement,
    drawing: &Drawing,
    offset: Point,
) {
    let points: Vec<Pos2> = drawing
        .points
        .iter()
        .map(|p| placement.to_screen(add(*p, offset)))
        .collect();
    let outline = Stroke::new(1.5, Color32::BLACK);
    let fill = Color32::WHITE;
    let square = |shapes: &mut Vec<Shape>, at: Pos2| {
        let rect = Rect::from_center_size(at, Vec2::splat(2.0 * HANDLE_SIZE));
        shapes.push(Shape::rect_filled(rect, 0.0, fill));
        shapes.push(Shape::rect_stroke(rect, 0.0, outline, StrokeKind::Outside));
    };
    match (drawing.kind, points.as_slice()) {
        (Kind::Line, &[a, b]) => {
            square(shapes, a);
            square(shapes, b);
        }
        (Kind::Curve, &[a, b, c, d]) => {
            let arm = Stroke::new(1.0, Color32::from_white_alpha(200));
            shapes.push(Shape::line_segment([a, b], arm));
            shapes.push(Shape::line_segment([d, c], arm));
            for handle in [b, c] {
                shapes.push(Shape::circle_filled(handle, HANDLE_SIZE, fill));
                shapes.push(Shape::circle_stroke(handle, HANDLE_SIZE, outline));
            }
            square(shapes, a);
            square(shapes, d);
        }
        _ => {
            let bounds = Rect::from_points(&points).expand(4.0 + drawing.width / 2.0);
            let corners = [
                bounds.left_top(),
                bounds.right_top(),
                bounds.right_bottom(),
                bounds.left_bottom(),
                bounds.left_top(),
            ];
            shapes.extend(Shape::dashed_line(
                &corners,
                Stroke::new(1.0, Color32::from_white_alpha(220)),
                5.0,
                4.0,
            ));
        }
    }
}

/// A target at `at` in `color` for the point a drawing follows (AT35): a
/// ring with ticks out from it, with a dot at its middle where the point
/// was placed rather than followed (AT38).
pub(super) fn paint_target(shapes: &mut Vec<Shape>, at: Pos2, color: Color32, placed: bool) {
    let edge = Stroke::new(3.0, Color32::from_black_alpha(140));
    let stroke = Stroke::new(1.5, color);
    for s in [edge, stroke] {
        shapes.push(Shape::circle_stroke(at, 7.0, s));
        for direction in [Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y] {
            shapes.push(Shape::line_segment(
                [at + direction * 3.0, at + direction * 12.0],
                s,
            ));
        }
    }
    if placed {
        shapes.push(Shape::circle_filled(
            at,
            2.5,
            Color32::from_black_alpha(140),
        ));
        shapes.push(Shape::circle_filled(at, 1.5, color));
    }
}

/// The dot of the path the point takes under `pos`, by its frame's
/// timeline position (AT38).
pub(super) fn trail_at(
    placement: Placement,
    trail: &[(Option<usize>, Followed)],
    pos: Pos2,
) -> Option<usize> {
    trail
        .iter()
        .filter_map(|(index, followed)| {
            let distance = placement.to_screen(followed.point).distance(pos);
            Some((index.as_ref().copied()?, distance))
        })
        .filter(|(_, d)| *d <= PICK_DISTANCE)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// The path the point a drawing follows takes through the take (AT38): a
/// faint line through where it is on each frame, with a dot at each, a red
/// ring where it is lost, and a diamond where it was placed. The dot of the
/// frame at `hovered` is larger.
pub(super) fn paint_trail(
    shapes: &mut Vec<Shape>,
    placement: Placement,
    trail: &[(Option<usize>, Followed)],
    hovered: Option<usize>,
) {
    if trail.len() < 2 {
        return;
    }
    let points: Vec<Pos2> = trail
        .iter()
        .map(|(_, f)| placement.to_screen(f.point))
        .collect();
    shapes.push(Shape::line(points.clone(), Stroke::new(3.0, EDGE)));
    shapes.push(Shape::line(
        points.clone(),
        Stroke::new(1.0, Color32::from_white_alpha(150)),
    ));
    for ((index, followed), at) in trail.iter().zip(points) {
        let grow = if index.is_some() && *index == hovered {
            1.5
        } else {
            1.0
        };
        if followed.placed {
            let r = 4.0 * grow;
            let diamond = vec![
                at - Vec2::Y * r,
                at + Vec2::X * r,
                at + Vec2::Y * r,
                at - Vec2::X * r,
            ];
            shapes.push(Shape::convex_polygon(
                diamond,
                Color32::WHITE,
                Stroke::new(1.0, Color32::BLACK),
            ));
        } else if followed.lost {
            let r = 3.0 * grow;
            shapes.push(Shape::circle_stroke(at, r, Stroke::new(3.0, EDGE)));
            shapes.push(Shape::circle_stroke(at, r, Stroke::new(1.5, LOST)));
        } else {
            let r = 2.0 * grow;
            shapes.push(Shape::circle_filled(at, r + 1.0, EDGE));
            shapes.push(Shape::circle_filled(at, r, Color32::from_white_alpha(230)));
        }
    }
}

/// A magnifier beside `pointer` showing the picture around `at`, a point
/// on it, `LOUPE_ZOOM` times larger than the viewer shows it, with a cross
/// at its middle in `color`, so a point is placed exactly (AT35, AT38).
pub(super) fn paint_loupe(
    painter: &egui::Painter,
    placement: Placement,
    at: Point,
    pointer: Pos2,
    color: Color32,
) {
    let Some(texture) = placement.texture else {
        return;
    };
    let frame = placement.frame;
    let side = LOUPE_SIDE
        .min(frame.width() / 2.5)
        .min(frame.height() / 2.5);
    if side < 48.0 {
        return;
    }
    // Above and to the right of the pointer, or wherever there is room.
    let gap = 28.0;
    let mut min = Pos2::new(pointer.x + gap, pointer.y - gap - side);
    if min.x + side > frame.right() {
        min.x = pointer.x - gap - side;
    }
    if min.y < frame.top() {
        min.y = pointer.y + gap;
    }
    min.x = min
        .x
        .clamp(frame.left(), (frame.right() - side).max(frame.left()));
    min.y = min
        .y
        .clamp(frame.top(), (frame.bottom() - side).max(frame.top()));
    let rect = Rect::from_min_size(min, Vec2::splat(side));
    // The part of the picture shown, and of that what is on the picture,
    // so its edge shows as an edge rather than smeared.
    let span = Vec2::new(
        side / LOUPE_ZOOM * placement.uv.width() / frame.width(),
        side / LOUPE_ZOOM * placement.uv.height() / frame.height(),
    );
    let uv = Rect::from_center_size(Pos2::new(at[0], at[1]), span);
    let shown = uv.intersect(Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)));
    painter.rect_filled(rect, 0.0, Color32::BLACK);
    if shown.is_positive() {
        let to_rect = |p: Pos2| {
            rect.min
                + Vec2::new(
                    (p.x - uv.min.x) / uv.width() * side,
                    (p.y - uv.min.y) / uv.height() * side,
                )
        };
        let inner = Rect::from_min_max(to_rect(shown.min), to_rect(shown.max));
        painter.image(texture, inner, shown, Color32::WHITE);
    }
    let center = rect.center();
    for stroke in [
        Stroke::new(3.0, Color32::from_black_alpha(140)),
        Stroke::new(1.0, color),
    ] {
        for direction in [Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y] {
            painter.line_segment(
                [center + direction * 5.0, center + direction * 16.0],
                stroke,
            );
        }
    }
    painter.rect_stroke(
        rect,
        0.0,
        Stroke::new(3.0, Color32::from_black_alpha(160)),
        StrokeKind::Outside,
    );
    painter.rect_stroke(rect, 0.0, Stroke::new(1.0, color), StrokeKind::Outside);
}

/// A label along the bottom of the picture, saying what a click on it does.
pub(super) fn banner(painter: &egui::Painter, frame: Rect, text: &str) {
    let galley =
        painter.layout_no_wrap(text.to_owned(), FontId::proportional(11.0), theme::ON_IMAGE);
    let rect = Rect::from_min_size(
        Pos2::new(
            frame.left() + 8.0,
            frame.bottom() - 8.0 - galley.size().y - 6.0,
        ),
        galley.size() + Vec2::new(12.0, 6.0),
    );
    painter.rect_filled(rect, 0.0, Color32::from_black_alpha(200));
    painter.galley(rect.min + Vec2::new(6.0, 3.0), galley, theme::ON_IMAGE);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Numbers ten points wide at each of `at`.
    fn numbers(at: &[f32]) -> Vec<Rect> {
        at.iter()
            .map(|x| Rect::from_min_size(Pos2::new(*x, 0.0), Vec2::splat(10.0)))
            .collect()
    }

    #[test]
    fn numbers_with_room_are_all_shown() {
        assert_eq!(numbers_shown(&numbers(&[0.0, 20.0, 40.0]), None), [true; 3]);
        assert!(numbers_shown(&[], Some(3)).is_empty());
    }

    #[test]
    fn numbers_never_cover_the_keys_or_the_marked_one() {
        // Easing into the last key, as frames bunch up.
        let easing = numbers(&[0.0, 20.0, 34.0, 42.0, 46.0, 48.0]);
        assert_eq!(
            numbers_shown(&easing, None),
            [true, true, true, false, false, true]
        );
        // The marked one is shown over a key it would cover.
        assert_eq!(
            numbers_shown(&easing, Some(4)),
            [true, true, true, false, true, false]
        );
        // One past the last tick marks nothing.
        assert_eq!(
            numbers_shown(&easing, Some(9)),
            numbers_shown(&easing, None)
        );
    }
}
