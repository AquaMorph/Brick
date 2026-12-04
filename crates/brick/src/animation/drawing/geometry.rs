//! Where a drawing's line runs on the screen, and what the pointer is over
//! (AT29, AT30).

use eframe::egui::{Pos2, Rect, Vec2};

use crate::project::{Kind, Point};

/// How many straight pieces a curve is drawn with.
const CURVE_PIECES: usize = 64;

/// Where the viewer drew the picture, and which part of it, so a point on
/// the picture can be found on the screen and back (AT29).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::animation) struct Placement {
    /// Where the picture is on the screen.
    pub frame: Rect,
    /// The part of the picture shown there, from 0 to 1.
    pub uv: Rect,
}

impl Placement {
    pub fn to_screen(self, point: Point) -> Pos2 {
        let (uv, frame) = (self.uv, self.frame);
        Pos2::new(
            frame.left() + (point[0] - uv.left()) / uv.width() * frame.width(),
            frame.top() + (point[1] - uv.top()) / uv.height() * frame.height(),
        )
    }

    pub fn to_picture(self, pos: Pos2) -> Point {
        let (uv, frame) = (self.uv, self.frame);
        [
            uv.left() + (pos.x - frame.left()) / frame.width() * uv.width(),
            uv.top() + (pos.y - frame.top()) / frame.height() * uv.height(),
        ]
    }
}

/// A point on a cubic Bézier curve at `t` from 0 to 1.
pub(super) fn cubic(p: [Pos2; 4], t: f32) -> Pos2 {
    let u = 1.0 - t;
    let weights = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
    let mut at = Vec2::ZERO;
    for (point, weight) in p.iter().zip(weights) {
        at += point.to_vec2() * weight;
    }
    at.to_pos2()
}

/// The points a drawing's line runs through on the screen, from the points
/// of a drawing of `kind` placed on the screen.
pub(super) fn line_points(kind: Kind, points: &[Pos2]) -> Vec<Pos2> {
    match (kind, points) {
        (Kind::Curve, &[a, b, c, d]) => (0..=CURVE_PIECES)
            .map(|i| cubic([a, b, c, d], i as f32 / CURVE_PIECES as f32))
            .collect(),
        _ => points.to_vec(),
    }
}

/// How long the line through `points` is.
pub(super) fn length(points: &[Pos2]) -> f32 {
    points.windows(2).map(|w| w[0].distance(w[1])).sum()
}

/// How far `pos` is from the nearest point of the line through `points`.
pub(super) fn distance_to(points: &[Pos2], pos: Pos2) -> f32 {
    match points {
        [] => f32::INFINITY,
        [only] => only.distance(pos),
        _ => points
            .windows(2)
            .map(|w| distance_to_piece(w[0], w[1], pos))
            .fold(f32::INFINITY, f32::min),
    }
}

fn distance_to_piece(a: Pos2, b: Pos2, pos: Pos2) -> f32 {
    let ab = b - a;
    let length = ab.length_sq();
    if length <= f32::EPSILON {
        return a.distance(pos);
    }
    let t = ((pos - a).dot(ab) / length).clamp(0.0, 1.0);
    (a + ab * t).distance(pos)
}

/// `to` turned about `from` to the nearest multiple of 15 degrees, for a
/// line drawn with Shift held.
pub(super) fn snap_angle(from: Pos2, to: Pos2) -> Pos2 {
    let by = to - from;
    let step = 15f32.to_radians();
    let angle = (by.angle() / step).round() * step;
    from + Vec2::angled(angle) * by.length()
}

/// The points of a curve drawn straight from `from` to `to`, its handles a
/// third of the way from each end, ready to be bent (AT29).
pub(super) fn straight_curve(from: Point, to: Point) -> Vec<Point> {
    let lerp = |t: f32| {
        [
            from[0] + (to[0] - from[0]) * t,
            from[1] + (to[1] - from[1]) * t,
        ]
    };
    vec![from, lerp(1.0 / 3.0), lerp(2.0 / 3.0), to]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placement_goes_to_the_screen_and_back() {
        let placement = Placement {
            frame: Rect::from_min_size(Pos2::new(100.0, 50.0), Vec2::new(800.0, 450.0)),
            // Cropped to the middle of the picture's width.
            uv: Rect::from_min_max(Pos2::new(0.25, 0.0), Pos2::new(0.75, 1.0)),
        };
        assert_eq!(placement.to_screen([0.25, 0.0]), Pos2::new(100.0, 50.0));
        assert_eq!(placement.to_screen([0.5, 0.5]), Pos2::new(500.0, 275.0));
        let back = placement.to_picture(Pos2::new(300.0, 200.0));
        let again = placement.to_screen(back);
        assert!(again.distance(Pos2::new(300.0, 200.0)) < 1e-3);
    }

    #[test]
    fn distance_to_a_line_is_to_its_nearest_point() {
        let line = [Pos2::ZERO, Pos2::new(10.0, 0.0), Pos2::new(10.0, 10.0)];
        assert_eq!(distance_to(&line, Pos2::new(5.0, 3.0)), 3.0);
        assert_eq!(distance_to(&line, Pos2::new(14.0, 5.0)), 4.0);
        assert_eq!(distance_to(&line, Pos2::new(-3.0, -4.0)), 5.0);
    }

    #[test]
    fn shift_snaps_lines_to_steps_of_15_degrees() {
        let to = snap_angle(Pos2::ZERO, Pos2::new(10.0, 1.0));
        assert!(to.y.abs() < 1e-4 && (to.x - 10.0499).abs() < 1e-3, "{to:?}");
        let diagonal = snap_angle(Pos2::ZERO, Pos2::new(10.0, 9.0));
        assert!((diagonal.x - diagonal.y).abs() < 1e-3, "{diagonal:?}");
    }

    #[test]
    fn a_curve_starts_straight() {
        let points = straight_curve([0.0, 0.0], [0.3, 0.6]);
        assert_eq!(points.len(), 4);
        assert!((points[1][0] - 0.1).abs() < 1e-6 && (points[2][1] - 0.4).abs() < 1e-6);
    }
}
