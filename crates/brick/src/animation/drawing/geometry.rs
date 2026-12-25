//! Where a drawing's line runs on the screen, where its ticks go, and what
//! the pointer is over (AT29, AT30, AT32).

use eframe::egui::{Pos2, Rect, TextureId, Vec2};

use brick_project::{Kind, Point, Ticks};

use super::add;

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
    /// The picture, to magnify around a point being placed (AT35, AT38).
    /// Nothing for the black frame playback ends on.
    pub texture: Option<TextureId>,
}

impl Placement {
    pub fn to_screen(self, point: Point) -> Pos2 {
        let (uv, frame) = (self.uv, self.frame);
        Pos2::new(
            frame.left() + (point[0] - uv.left()) / uv.width() * frame.width(),
            frame.top() + (point[1] - uv.top()) / uv.height() * frame.height(),
        )
    }

    /// `points` of the picture, each moved by `offset`, on screen.
    pub fn all_to_screen(self, points: &[Point], offset: Point) -> Vec<Pos2> {
        points
            .iter()
            .map(|p| self.to_screen(add(*p, offset)))
            .collect()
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

/// A line through points, measured along its length.
pub(super) struct Path {
    points: Vec<Pos2>,
    /// How far along the line each point is.
    lengths: Vec<f32>,
}

impl Path {
    pub fn new(points: Vec<Pos2>) -> Path {
        let mut lengths = Vec::with_capacity(points.len());
        let mut total = 0.0;
        for (i, point) in points.iter().enumerate() {
            if i > 0 {
                total += point.distance(points[i - 1]);
            }
            lengths.push(total);
        }
        Path { points, lengths }
    }

    pub fn length(&self) -> f32 {
        self.lengths.last().copied().unwrap_or(0.0)
    }

    /// The point `distance` along the line, and the way the line runs
    /// there.
    pub fn at(&self, distance: f32) -> Option<(Pos2, Vec2)> {
        let first = *self.points.first()?;
        if self.points.len() < 2 {
            return Some((first, Vec2::X));
        }
        let distance = distance.clamp(0.0, self.length());
        let piece = self
            .lengths
            .partition_point(|&l| l < distance)
            .clamp(1, self.points.len() - 1);
        let (a, b) = (self.points[piece - 1], self.points[piece]);
        let span = self.lengths[piece] - self.lengths[piece - 1];
        let t = if span > 0.0 {
            (distance - self.lengths[piece - 1]) / span
        } else {
            0.0
        };
        let direction = self.direction(piece);
        Some((a + (b - a) * t, direction))
    }

    /// How far along the line the point of it nearest `pos` is.
    pub fn along(&self, pos: Pos2) -> f32 {
        let mut nearest = (f32::INFINITY, 0.0);
        for (i, piece) in self.points.windows(2).enumerate() {
            let t = nearest_on_piece(piece[0], piece[1], pos);
            let away = piece[0].lerp(piece[1], t).distance(pos);
            if away < nearest.0 {
                let span = self.lengths[i + 1] - self.lengths[i];
                nearest = (away, self.lengths[i] + span * t);
            }
        }
        nearest.1
    }

    /// The way the line runs along the piece ending at point `piece`, or
    /// the nearest piece that has a length.
    fn direction(&self, piece: usize) -> Vec2 {
        let pieces = 1..self.points.len();
        let nearest = std::iter::once(piece)
            .chain((1..self.points.len()).flat_map(|d| [piece + d, piece.wrapping_sub(d)]))
            .filter(|p| pieces.contains(p))
            .find(|&p| self.points[p] != self.points[p - 1]);
        nearest.map_or(Vec2::X, |p| {
            (self.points[p] - self.points[p - 1]).normalized()
        })
    }
}

/// A tick mark along a path (AT32).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Tick {
    pub at: Pos2,
    /// Across the path, the way the tick is drawn.
    pub across: Vec2,
    /// Which tick it is, from 0 at the first key.
    pub index: usize,
    /// Whether it is a key at either end.
    pub key: bool,
}

/// The ticks along `path`, spaced by the velocity curve of `ticks` (AT32,
/// AT33), from its last point when they are reversed.
pub(super) fn ticks(path: &Path, ticks: &Ticks) -> Vec<Tick> {
    let spaces = ticks.spaces.max(1) as usize;
    let length = path.length();
    (0..=spaces)
        .filter_map(|index| {
            let time = index as f32 / spaces as f32;
            let distance = ticks.spacing.distance(time) * length;
            let distance = if ticks.reversed {
                length - distance
            } else {
                distance
            };
            // Across stays on the same side either way, so numbers and a
            // chart's ticks don't jump over the path when it is reversed.
            let (at, along) = path.at(distance)?;
            Some(Tick {
                at,
                across: along.rot90(),
                index,
                key: index == 0 || index == spaces,
            })
        })
        .collect()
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
    a.lerp(b, nearest_on_piece(a, b, pos)).distance(pos)
}

/// How far, from 0 at `a` to 1 at `b`, the point of the line between them
/// nearest `pos` is.
fn nearest_on_piece(a: Pos2, b: Pos2, pos: Pos2) -> f32 {
    let ab = b - a;
    let length = ab.length_sq();
    if length <= f32::EPSILON {
        return 0.0;
    }
    ((pos - a).dot(ab) / length).clamp(0.0, 1.0)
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
    use brick_project::Ease;

    #[test]
    fn placement_goes_to_the_screen_and_back() {
        let placement = Placement {
            frame: Rect::from_min_size(Pos2::new(100.0, 50.0), Vec2::new(800.0, 450.0)),
            // Cropped to the middle of the picture's width.
            uv: Rect::from_min_max(Pos2::new(0.25, 0.0), Pos2::new(0.75, 1.0)),
            texture: None,
        };
        assert_eq!(placement.to_screen([0.25, 0.0]), Pos2::new(100.0, 50.0));
        assert_eq!(placement.to_screen([0.5, 0.5]), Pos2::new(500.0, 275.0));
        let back = placement.to_picture(Pos2::new(300.0, 200.0));
        let again = placement.to_screen(back);
        assert!(again.distance(Pos2::new(300.0, 200.0)) < 1e-3);
    }

    #[test]
    fn evenly_spaced_ticks_split_the_line_evenly() {
        let path = Path::new(vec![Pos2::ZERO, Pos2::new(100.0, 0.0)]);
        let even = Ticks {
            spaces: 4,
            ..Ticks::default()
        };
        let found = ticks(&path, &even);
        let xs: Vec<f32> = found.iter().map(|t| t.at.x.round()).collect();
        assert_eq!(xs, [0.0, 25.0, 50.0, 75.0, 100.0]);
        assert!(found[0].key && found[4].key && !found[2].key);
        // Across a line running right is up or down.
        assert!(found[1].across.x.abs() < 1e-6);
    }

    #[test]
    fn eased_ticks_close_up_toward_a_slow_key() {
        let path = Path::new(vec![Pos2::ZERO, Pos2::new(100.0, 0.0)]);
        let slow_in = Ticks {
            spaces: 6,
            spacing: Ease::SLOW_IN,
            ..Ticks::default()
        };
        let xs: Vec<f32> = ticks(&path, &slow_in).iter().map(|t| t.at.x).collect();
        let gaps: Vec<f32> = xs.windows(2).map(|w| w[1] - w[0]).collect();
        assert!(gaps[0] > gaps[5] * 2.0, "{gaps:?}");
        assert!((xs[6] - 100.0).abs() < 0.01);
    }

    #[test]
    fn reversed_ticks_start_at_the_last_point() {
        let path = Path::new(vec![Pos2::ZERO, Pos2::new(100.0, 0.0)]);
        let forward = Ticks {
            spaces: 6,
            spacing: Ease::SLOW_IN,
            ..Ticks::default()
        };
        let reversed = Ticks {
            reversed: true,
            ..forward.clone()
        };
        let there = ticks(&path, &forward);
        let back = ticks(&path, &reversed);
        // The first tick is at the far end, and each is as far from it as
        // the forward one is from the start.
        assert!((back[0].at.x - 100.0).abs() < 0.01);
        for (a, b) in there.iter().zip(&back) {
            assert!((a.at.x + b.at.x - 100.0).abs() < 0.01, "{a:?} {b:?}");
            assert_eq!(a.index, b.index);
            assert_eq!(a.across, b.across);
        }
    }

    #[test]
    fn ticks_follow_a_curve_by_its_length() {
        let curve = line_points(
            Kind::Curve,
            &[
                Pos2::ZERO,
                Pos2::new(0.0, 100.0),
                Pos2::new(100.0, 100.0),
                Pos2::new(100.0, 0.0),
            ],
        );
        let path = Path::new(curve);
        let found = ticks(
            &path,
            &Ticks {
                spaces: 2,
                ..Ticks::default()
            },
        );
        // Halfway along a curve this shape is its middle, at the top.
        assert!((found[1].at.x - 50.0).abs() < 0.5, "{:?}", found[1]);
        assert!((found[1].at.y - 75.0).abs() < 0.5, "{:?}", found[1]);
    }

    #[test]
    fn a_point_beside_a_path_is_as_far_along_as_its_nearest_point() {
        let path = Path::new(vec![
            Pos2::new(0.0, 0.0),
            Pos2::new(10.0, 0.0),
            Pos2::new(10.0, 10.0),
        ]);
        assert_eq!(path.along(Pos2::new(4.0, 3.0)), 4.0);
        assert_eq!(path.along(Pos2::new(13.0, 6.0)), 16.0);
        assert_eq!(path.along(Pos2::new(-5.0, -5.0)), 0.0);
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
