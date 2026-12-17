//! A shot's reference drawings, drawn over the Animation tab's viewer and
//! saved in `drawings.conf` beside `shot.conf` (AT29-AT36, P12).

use std::io;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::{DRAWINGS_CONF, Error, Project, ShotId, disk};

/// A place on the picture, from 0 at its left and top to 1 at its right and
/// bottom, so it stays on the same part of the picture whatever size the
/// picture is shown at (AT29).
pub type Point = [f32; 2];

/// The widest a drawing's line can be, in points.
pub const MAX_WIDTH: f32 = 12.0;
/// The thinnest a drawing's line can be, in points.
pub const MIN_WIDTH: f32 = 1.0;
/// The most spaces a path's ticks can have (AT32).
pub const MAX_SPACES: u32 = 120;

/// What a drawing is (AT29).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Drawn freehand, through all its points.
    Stroke,
    /// A straight line from its first point to its second.
    Line,
    /// A curve from its first point to its fourth, bent toward its second
    /// and third, the handles of a cubic Bézier curve.
    Curve,
}

impl Kind {
    /// How many points a drawing of this kind has. A stroke has any number
    /// from two.
    pub fn points(self) -> Option<usize> {
        match self {
            Kind::Stroke => None,
            Kind::Line => Some(2),
            Kind::Curve => Some(4),
        }
    }

    /// Whether a drawing of this kind is a path that can have ticks (AT32).
    pub fn is_path(self) -> bool {
        self != Kind::Stroke
    }
}

/// A color, written as `#rrggbb` (AT31).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb(pub [u8; 3]);

impl Serialize for Rgb {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let [r, g, b] = self.0;
        serializer.serialize_str(&format!("#{r:02x}{g:02x}{b:02x}"))
    }
}

impl<'de> Deserialize<'de> for Rgb {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Rgb::parse(&text)
            .ok_or_else(|| serde::de::Error::custom(format!("not a #rrggbb color: {text}")))
    }
}

impl Rgb {
    pub fn parse(text: &str) -> Option<Rgb> {
        let hex = text.strip_prefix('#')?;
        if hex.len() != 6 || !hex.is_ascii() {
            return None;
        }
        let channel = |at: usize| u8::from_str_radix(&hex[at..at + 2], 16).ok();
        Some(Rgb([channel(0)?, channel(2)?, channel(4)?]))
    }
}

/// The velocity curve a path's ticks are spaced by (AT33): how far along
/// the path, from 0 to 1, each moment from 0 to 1 is, as a cubic Bézier
/// curve from (0, 0) to (1, 1) bent toward two handles, the way a timing
/// curve is drawn. Written as `[x1, y1, x2, y2]`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ease {
    pub handles: [Point; 2],
}

impl Ease {
    /// Even spacing, every tick as far from the next.
    pub const EVEN: Ease = Ease::new(1.0 / 3.0, 1.0 / 3.0, 2.0 / 3.0, 2.0 / 3.0);
    /// Slow out of the first key: ticks close together at the start,
    /// spreading out toward the end.
    pub const SLOW_OUT: Ease = Ease::new(0.5, 0.0, 0.9, 0.7);
    /// Slow into the last key: ticks spread out at the start, closing up
    /// toward the end.
    pub const SLOW_IN: Ease = Ease::new(0.1, 0.3, 0.5, 1.0);
    /// Slow out of the first key and into the last.
    pub const SLOW_IN_OUT: Ease = Ease::new(0.5, 0.0, 0.5, 1.0);

    pub const fn new(x1: f32, y1: f32, x2: f32, y2: f32) -> Ease {
        Ease {
            handles: [[x1, y1], [x2, y2]],
        }
    }

    /// With both handles inside the unit square, so the curve never runs
    /// back in time or past either key.
    pub fn clamped(self) -> Ease {
        Ease {
            handles: self.handles.map(|[x, y]| [clamp01(x), clamp01(y)]),
        }
    }

    /// How far along the path, from 0 to 1, the moment `time` from 0 to 1
    /// is.
    pub fn distance(&self, time: f32) -> f32 {
        let time = clamp01(time);
        let [[x1, y1], [x2, y2]] = self.handles;
        // The curve's x runs from 0 to 1 without turning back while the
        // handles are in the unit square, so the parameter giving `time` is
        // found by bisection, then sharpened by Newton's method.
        let x = |t: f32| bezier(0.0, x1, x2, 1.0, t);
        let (mut low, mut high) = (0.0f32, 1.0f32);
        for _ in 0..24 {
            let mid = f32::midpoint(low, high);
            if x(mid) < time {
                low = mid;
            } else {
                high = mid;
            }
        }
        let mut t = f32::midpoint(low, high);
        for _ in 0..3 {
            let slope = bezier_slope(0.0, x1, x2, 1.0, t);
            if slope.abs() < 1e-6 {
                break;
            }
            t = clamp01(t - (x(t) - time) / slope);
        }
        bezier(0.0, y1, y2, 1.0, t)
    }

    /// The curve nearest this one that puts the moment `time` at
    /// `distance` along the path, or as near as a curve can (AT33), for a
    /// tick dragged along its path. The handles' heights change more
    /// readily than their times, so the other ticks move as little as they
    /// can.
    pub fn through(self, time: f32, distance: f32) -> Ease {
        /// How readily each of `[x1, y1, x2, y2]` changes.
        const WEIGHTS: [f32; 4] = [0.25, 1.0, 0.25, 1.0];
        const STEP: f32 = 1e-3;
        let distance = clamp01(distance);
        let mut values = self.clamped().values();
        for _ in 0..48 {
            let at = Ease::from_values(values).distance(time);
            let miss = distance - at;
            if miss.abs() < 1e-4 {
                break;
            }
            // How the distance at `time` changes with each value, and how
            // far each may change: not past the edge of the unit square.
            let mut gradient = [0.0; 4];
            let mut weights = WEIGHTS;
            for i in 0..4 {
                let mut moved = values;
                let step = if values[i] + STEP <= 1.0 { STEP } else { -STEP };
                moved[i] += step;
                gradient[i] = (Ease::from_values(moved).distance(time) - at) / step;
                let outward = (values[i] <= 0.0 && gradient[i] * miss < 0.0)
                    || (values[i] >= 1.0 && gradient[i] * miss > 0.0);
                if outward {
                    weights[i] = 0.0;
                }
            }
            let scale: f32 = (0..4).map(|i| weights[i] * gradient[i] * gradient[i]).sum();
            if scale < 1e-9 {
                break;
            }
            for i in 0..4 {
                values[i] = clamp01(values[i] + weights[i] * gradient[i] * miss / scale);
            }
        }
        Ease::from_values(values)
    }

    fn values(self) -> [f32; 4] {
        let [[x1, y1], [x2, y2]] = self.handles;
        [x1, y1, x2, y2]
    }

    fn from_values([x1, y1, x2, y2]: [f32; 4]) -> Ease {
        Ease::new(x1, y1, x2, y2)
    }

    /// How fast the path is covered at `time`, from 0 to 1: the velocity
    /// curve, where 1 is the speed of even spacing.
    pub fn velocity(&self, time: f32) -> f32 {
        let step = 1e-3;
        let (a, b) = (clamp01(time - step), clamp01(time + step));
        if b <= a {
            return 1.0;
        }
        (self.distance(b) - self.distance(a)) / (b - a)
    }
}

impl Default for Ease {
    fn default() -> Self {
        Ease::EVEN
    }
}

impl Serialize for Ease {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let [[x1, y1], [x2, y2]] = self.handles;
        [x1, y1, x2, y2]
            .map(|v| round(v, 1e3))
            .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Ease {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let [x1, y1, x2, y2] = <[f32; 4]>::deserialize(deserializer)?;
        Ok(Ease::new(x1, y1, x2, y2).clamped())
    }
}

/// A point of a cubic Bézier curve with these coordinates at `t`.
fn bezier(a: f32, b: f32, c: f32, d: f32, t: f32) -> f32 {
    let u = 1.0 - t;
    u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d
}

/// How fast `bezier` changes with `t`.
fn bezier_slope(a: f32, b: f32, c: f32, d: f32, t: f32) -> f32 {
    let u = 1.0 - t;
    3.0 * u * u * (b - a) + 6.0 * u * t * (c - b) + 3.0 * t * t * (d - c)
}

fn clamp01(value: f32) -> f32 {
    if value.is_nan() {
        0.0
    } else {
        value.clamp(0.0, 1.0)
    }
}

/// `value` to the nearest `1 / scale`, as a 64 bit float so it is written
/// with no more digits than that.
fn round(value: f32, scale: f64) -> f64 {
    (f64::from(value) * scale).round() / scale
}

/// How a path's ticks are drawn (AT37).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TickStyle {
    /// Short lines across the path, the keys' longer.
    #[default]
    Lines,
    /// Dots on the path, the keys' larger and ringed.
    Dots,
    /// Rings around each place on the path, like the outline of a ball at
    /// each frame.
    Rings,
    /// An animator's spacing chart: ticks to one side of the path, the keys
    /// circled.
    Chart,
}

impl TickStyle {
    pub const ALL: [TickStyle; 4] = [
        TickStyle::Lines,
        TickStyle::Dots,
        TickStyle::Rings,
        TickStyle::Chart,
    ];
}

/// The smallest and largest ticks, as a share of their usual size (AT37).
pub const TICK_SIZES: std::ops::RangeInclusive<f32> = 0.5..=3.0;

fn is_one(value: &f32) -> bool {
    *value == 1.0
}

fn one() -> f32 {
    1.0
}

/// Tick marks along a line or curve (AT32-AT34, AT37).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Ticks {
    /// The spaces between the ticks, one fewer than the ticks: the frames
    /// the path takes from its first key to its last.
    pub spaces: u32,
    /// The velocity curve the ticks are spaced by (AT33).
    #[serde(default)]
    pub spacing: Ease,
    /// Whether each tick is numbered.
    #[serde(default, skip_serializing_if = "is_false")]
    pub numbers: bool,
    /// Whether the ticks run from the path's last point to its first, so
    /// the first tick, its number, and the spacing start at that end.
    #[serde(default, skip_serializing_if = "is_false")]
    pub reversed: bool,
    /// The frame, counted from 1, the first tick is for, when the tick of
    /// the frame in the viewer is marked (AT34).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_frame: Option<u32>,
    /// How the ticks are drawn (AT37).
    #[serde(default, skip_serializing_if = "is_lines")]
    pub style: TickStyle,
    /// How large the ticks are, as a share of their usual size, within
    /// `TICK_SIZES` (AT37).
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub size: f32,
    /// The ticks' color, or the line's when it has none of its own (AT37).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Rgb>,
}

fn is_lines(style: &TickStyle) -> bool {
    *style == TickStyle::Lines
}

impl Default for Ticks {
    fn default() -> Self {
        Self {
            spaces: 8,
            spacing: Ease::EVEN,
            numbers: false,
            reversed: false,
            first_frame: None,
            style: TickStyle::Lines,
            size: 1.0,
            color: None,
        }
    }
}

/// Where the point a drawing follows was placed by hand on a frame, where
/// following it went astray (AT38).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Key {
    /// The image number (P5) of the frame.
    pub frame: u32,
    /// Where the point is on that frame.
    #[serde(with = "point")]
    pub point: Point,
}

/// Where a drawing follows a point of a take's picture from (AT35).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Anchor {
    /// The take it is followed in. Each take follows the point from a
    /// frame of its own.
    pub take: u32,
    /// The image number (P5) of the frame the point was picked on.
    pub frame: u32,
    /// Where the point is on that frame.
    #[serde(with = "point")]
    pub point: Point,
    /// How far the drawing is moved from where it is saved on that frame,
    /// so picking the point never moves the drawing.
    #[serde(default, skip_serializing_if = "is_origin", with = "point")]
    pub shift: Point,
    /// Where the point was placed by hand on other frames of the take
    /// (AT38). Last, as TOML tables named `key`.
    #[serde(default, rename = "key", skip_serializing_if = "Vec::is_empty")]
    pub keys: Vec<Key>,
}

impl Anchor {
    /// Every frame the point was placed on, by image number, with where:
    /// the frame it was picked on first, then those it was placed on by
    /// hand (AT38).
    pub fn placed(&self) -> impl Iterator<Item = (u32, Point)> + '_ {
        std::iter::once((self.frame, self.point))
            .chain(self.keys.iter().map(|k| (k.frame, k.point)))
    }

    /// Places the point at `point` on the frame `frame` by hand (AT38). The
    /// drawing moves with it there, as it does with the point followed: on
    /// the frame the point was picked on, picking it there instead.
    pub fn place(&mut self, frame: u32, point: Point) {
        if frame == self.frame {
            self.shift = [
                self.shift[0] + point[0] - self.point[0],
                self.shift[1] + point[1] - self.point[1],
            ];
            self.point = point;
            return;
        }
        match self.keys.iter_mut().find(|k| k.frame == frame) {
            Some(key) => key.point = point,
            None => self.keys.push(Key { frame, point }),
        }
    }

    /// Forgets where the point was placed by hand on the frame `frame`, so
    /// it is followed there again (AT38). Whether it was.
    pub fn unplace(&mut self, frame: u32) -> bool {
        let before = self.keys.len();
        self.keys.retain(|k| k.frame != frame);
        self.keys.len() != before
    }
}

fn is_origin(point: &Point) -> bool {
    *point == [0.0, 0.0]
}

/// One reference drawing (AT29).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Drawing {
    /// Tells the shot's drawings apart. Never reused within the shot.
    pub id: u32,
    pub kind: Kind,
    pub color: Rgb,
    /// The width of its line, in points.
    pub width: f32,
    /// Whether it is hidden on its own (AT29).
    #[serde(default, skip_serializing_if = "is_false")]
    pub hidden: bool,
    /// Its points, as `kind` says.
    #[serde(with = "points")]
    pub points: Vec<Point>,
    /// Its ticks, for a line or curve that has them (AT32). A TOML table.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ticks: Option<Ticks>,
    /// Where it follows a point from, in each take that follows one
    /// (AT35). Last, as TOML tables.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub follow: Vec<Anchor>,
}

impl Drawing {
    /// Where it follows a point from in `take`, if it does.
    pub fn anchor(&self, take: u32) -> Option<&Anchor> {
        self.follow.iter().find(|a| a.take == take)
    }

    /// Moves every point by `by`.
    pub fn translate(&mut self, by: Point) {
        for point in &mut self.points {
            point[0] += by[0];
            point[1] += by[1];
        }
    }

    /// Whether the drawing has the points its kind needs.
    fn is_valid(&self) -> bool {
        let finite = self.points.iter().flatten().all(|v| v.is_finite());
        let count = match self.kind.points() {
            Some(n) => self.points.len() == n,
            None => self.points.len() >= 2,
        };
        finite && count
    }
}

/// A shot's reference drawings, oldest first, so the newest is drawn on top
/// (AT29).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Drawings {
    /// Whether every drawing is hidden (AT29).
    #[serde(default, skip_serializing_if = "is_false")]
    pub hidden: bool,
    /// As TOML tables named `drawing`.
    #[serde(default, rename = "drawing", skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<Drawing>,
}

fn is_false(value: &bool) -> bool {
    !value
}

impl Drawings {
    /// Whether there is nothing to save, so `drawings.conf` is left out.
    pub fn is_empty(&self) -> bool {
        !self.hidden && self.items.is_empty()
    }

    pub fn get(&self, id: u32) -> Option<&Drawing> {
        self.items.iter().find(|d| d.id == id)
    }

    pub fn get_mut(&mut self, id: u32) -> Option<&mut Drawing> {
        self.items.iter_mut().find(|d| d.id == id)
    }

    /// The id the next new drawing gets.
    pub fn next_id(&self) -> u32 {
        self.items.iter().map(|d| d.id).max().map_or(1, |id| id + 1)
    }

    /// Without drawings a file edited by hand left broken, and with every
    /// value in range and every id its own.
    pub fn tidy(&mut self) {
        self.items.retain(Drawing::is_valid);
        let mut seen = std::collections::BTreeSet::new();
        let mut next = self.next_id();
        for drawing in &mut self.items {
            if !seen.insert(drawing.id) {
                drawing.id = next;
                seen.insert(next);
                next += 1;
            }
            drawing.width = if drawing.width.is_finite() {
                drawing.width.clamp(MIN_WIDTH, MAX_WIDTH)
            } else {
                MIN_WIDTH
            };
            if !drawing.kind.is_path() {
                drawing.ticks = None;
            }
            if let Some(ticks) = &mut drawing.ticks {
                ticks.spaces = ticks.spaces.clamp(1, MAX_SPACES);
                ticks.first_frame = ticks.first_frame.map(|f| f.max(1));
                ticks.size = if ticks.size.is_finite() {
                    ticks.size.clamp(*TICK_SIZES.start(), *TICK_SIZES.end())
                } else {
                    1.0
                };
            }
            let mut takes = std::collections::BTreeSet::new();
            drawing.follow.retain(|a| {
                a.point.iter().chain(&a.shift).all(|v| v.is_finite()) && takes.insert(a.take)
            });
            for anchor in &mut drawing.follow {
                let mut frames = std::collections::BTreeSet::from([anchor.frame]);
                anchor
                    .keys
                    .retain(|k| k.point.iter().all(|v| v.is_finite()) && frames.insert(k.frame));
            }
        }
    }
}

/// A point written with five decimals, a fraction of a pixel of even a 4K
/// picture.
mod point {
    use super::*;

    pub fn serialize<S: Serializer>(point: &Point, serializer: S) -> Result<S::Ok, S::Error> {
        point.map(|v| round(v, 1e5)).serialize(serializer)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Point, D::Error> {
        <[f32; 2]>::deserialize(deserializer)
    }
}

/// Points written as `point` writes each.
mod points {
    use super::*;

    pub fn serialize<S: Serializer>(points: &[Point], serializer: S) -> Result<S::Ok, S::Error> {
        points
            .iter()
            .map(|p| p.map(|v| round(v, 1e5)))
            .collect::<Vec<_>>()
            .serialize(serializer)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<Point>, D::Error> {
        Vec::<[f32; 2]>::deserialize(deserializer)
    }
}

impl Project {
    /// Saves a shot's reference drawings in its `drawings.conf`, which is
    /// removed when there are none (AT29, P12).
    pub fn set_drawings(&mut self, id: ShotId, drawings: Drawings) -> super::Result<()> {
        let Some(shot) = self.shot(id) else {
            return Err(Error::Invalid(t!("project-no-shot")));
        };
        if shot.drawings == drawings {
            return Ok(());
        }
        let path = self.root.join(self.shot_relative(id)).join(DRAWINGS_CONF);
        if drawings.is_empty() {
            match std::fs::remove_file(&path) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(Error::io(&path, e)),
                _ => {}
            }
        } else {
            disk::write_config(&path, &drawings)?;
        }
        self.scenes[id.scene].shots[id.shot].drawings = drawings;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line() -> Drawing {
        Drawing {
            id: 1,
            kind: Kind::Line,
            color: Rgb([0xe0, 0x40, 0x10]),
            width: 2.0,
            hidden: false,
            points: vec![[0.1, 0.2], [0.123_456_7, 0.9]],
            ticks: Some(Ticks {
                spaces: 6,
                spacing: Ease::SLOW_IN_OUT,
                numbers: true,
                reversed: true,
                first_frame: Some(12),
                style: TickStyle::Rings,
                size: 1.5,
                color: Some(Rgb([255, 255, 255])),
            }),
            follow: vec![Anchor {
                take: 2,
                frame: 7,
                point: [0.5, 0.5],
                shift: [0.0, 0.0],
                keys: vec![Key {
                    frame: 12,
                    point: [0.55, 0.48],
                }],
            }],
        }
    }

    #[test]
    fn drawings_are_saved_as_readable_toml() {
        let drawings = Drawings {
            hidden: false,
            items: vec![line()],
        };
        let text = toml::to_string(&drawings).unwrap();
        assert!(text.contains("[[drawing]]"), "{text}");
        assert!(text.contains("color = \"#e04010\""), "{text}");
        assert!(text.contains("kind = \"line\""), "{text}");
        // Five decimals are plenty.
        assert!(text.contains("0.12346"), "{text}");
        assert!(text.contains("spacing = [0.5, 0.0, 0.5, 1.0]"), "{text}");
        assert!(text.contains("style = \"rings\""), "{text}");
        assert!(text.contains("color = \"#ffffff\""), "{text}");
        assert!(!text.contains("shift"), "{text}");
        assert!(text.contains("[[drawing.follow.key]]"), "{text}");
        let read: Drawings = toml::from_str(&text).unwrap();
        assert_eq!(read.items.len(), 1);
        assert_eq!(read.items[0].ticks, drawings.items[0].ticks);
        assert_eq!(read.items[0].follow[0].frame, 7);
        assert_eq!(read.items[0].follow, drawings.items[0].follow);
        assert!((read.items[0].points[1][0] - 0.12346).abs() < 1e-6);
    }

    #[test]
    fn broken_drawings_are_tidied_away() {
        let mut two = line();
        two.kind = Kind::Curve;
        let mut wide = line();
        wide.width = 400.0;
        wide.ticks.as_mut().unwrap().spaces = 0;
        wide.ticks.as_mut().unwrap().size = 40.0;
        let mut drawings = Drawings {
            hidden: false,
            items: vec![line(), two, wide],
        };
        drawings.tidy();
        // A curve needs four points.
        assert_eq!(drawings.items.len(), 2);
        // Ids are made unique.
        assert_ne!(drawings.items[0].id, drawings.items[1].id);
        assert_eq!(drawings.items[1].width, MAX_WIDTH);
        assert_eq!(drawings.items[1].ticks.as_ref().unwrap().spaces, 1);
        assert_eq!(
            drawings.items[1].ticks.as_ref().unwrap().size,
            *TICK_SIZES.end()
        );
        assert_eq!(drawings.next_id(), 3);
    }

    #[test]
    fn only_lines_and_curves_have_ticks() {
        assert!(Kind::Line.is_path() && Kind::Curve.is_path());
        assert!(!Kind::Stroke.is_path());
        // A freehand stroke written with ticks loses them (AT32).
        let mut stroke = line();
        stroke.kind = Kind::Stroke;
        stroke.points.push([0.5, 0.5]);
        assert!(stroke.ticks.is_some());
        let mut drawings = Drawings {
            hidden: false,
            items: vec![stroke, line()],
        };
        drawings.tidy();
        assert_eq!(drawings.items.len(), 2);
        assert!(drawings.items[0].ticks.is_none());
        assert!(drawings.items[1].ticks.is_some());
    }

    #[test]
    fn a_point_placed_by_hand_is_kept_once_a_frame() {
        let mut anchor = line().follow.remove(0);
        // Another frame: a key, replaced when placed there again.
        anchor.place(9, [0.6, 0.4]);
        anchor.place(9, [0.61, 0.41]);
        assert_eq!(anchor.keys.len(), 2);
        assert_eq!(anchor.keys[1].point, [0.61, 0.41]);
        // The frame it was picked on: picked there instead, and the drawing
        // moves with it.
        anchor.place(7, [0.52, 0.47]);
        assert_eq!(anchor.point, [0.52, 0.47]);
        assert!((anchor.shift[0] - 0.02).abs() < 1e-6);
        assert!((anchor.shift[1] + 0.03).abs() < 1e-6);
        assert_eq!(
            anchor.placed().map(|(f, _)| f).collect::<Vec<_>>(),
            vec![7, 12, 9]
        );
        assert!(anchor.unplace(9));
        assert!(!anchor.unplace(9));
        assert!(!anchor.unplace(7));
        assert_eq!(anchor.keys.len(), 1);
    }

    #[test]
    fn keys_on_one_frame_twice_are_tidied_away() {
        let mut drawing = line();
        let anchor = &mut drawing.follow[0];
        anchor.keys.push(Key {
            frame: 12,
            point: [0.1, 0.1],
        });
        anchor.keys.push(Key {
            frame: 7,
            point: [0.1, 0.1],
        });
        anchor.keys.push(Key {
            frame: 13,
            point: [f32::NAN, 0.1],
        });
        let mut drawings = Drawings {
            hidden: false,
            items: vec![drawing],
        };
        drawings.tidy();
        let keys = &drawings.items[0].follow[0].keys;
        assert_eq!(keys.len(), 1);
        assert_eq!(keys[0].point, [0.55, 0.48]);
    }

    #[test]
    fn plain_ticks_leave_their_look_out() {
        let text = toml::to_string(&Ticks::default()).unwrap();
        assert!(!text.contains("style"), "{text}");
        assert!(!text.contains("size"), "{text}");
        assert!(!text.contains("color"), "{text}");
        let read: Ticks = toml::from_str("spaces = 4\n").unwrap();
        assert_eq!(read.style, TickStyle::Lines);
        assert_eq!(read.size, 1.0);
        assert_eq!(read.color, None);
    }

    #[test]
    fn colors_read_back_as_written() {
        assert_eq!(Rgb::parse("#00ff7f"), Some(Rgb([0, 255, 127])));
        assert_eq!(Rgb::parse("00ff7f"), None);
        assert_eq!(Rgb::parse("#00ff7"), None);
        assert_eq!(Rgb::parse("#zzzzzz"), None);
    }

    #[test]
    fn even_spacing_is_a_straight_line() {
        for i in 0..=10 {
            let t = i as f32 / 10.0;
            assert!((Ease::EVEN.distance(t) - t).abs() < 1e-4, "{t}");
            assert!((Ease::EVEN.velocity(t) - 1.0).abs() < 0.01, "{t}");
        }
    }

    #[test]
    fn slow_out_starts_slow_and_slow_in_ends_slow() {
        let quarter = 0.25;
        assert!(Ease::SLOW_OUT.distance(quarter) < quarter * 0.6);
        assert!(Ease::SLOW_IN.distance(1.0 - quarter) > 1.0 - quarter * 0.6);
        assert!(Ease::SLOW_IN_OUT.velocity(0.02) < 0.3);
        assert!(Ease::SLOW_IN_OUT.velocity(0.98) < 0.3);
        assert!(Ease::SLOW_IN_OUT.velocity(0.5) > 1.2);
        // Every curve covers the whole path.
        for ease in [Ease::EVEN, Ease::SLOW_OUT, Ease::SLOW_IN, Ease::SLOW_IN_OUT] {
            assert!(ease.distance(0.0).abs() < 1e-4);
            assert!((ease.distance(1.0) - 1.0).abs() < 1e-4);
        }
    }

    #[test]
    fn a_tick_dragged_along_its_path_bends_the_curve_through_it() {
        for ease in [Ease::EVEN, Ease::SLOW_OUT, Ease::SLOW_IN_OUT] {
            for (time, distance) in [(0.5, 0.3), (0.25, 0.05), (0.75, 0.95), (0.125, 0.4)] {
                let bent = ease.through(time, distance);
                assert!(
                    (bent.distance(time) - distance).abs() < 2e-3,
                    "{ease:?} {time} {distance}: {}",
                    bent.distance(time)
                );
                // The ticks stay in order.
                let ticks: Vec<f32> = (0..=8).map(|i| bent.distance(i as f32 / 8.0)).collect();
                assert!(ticks.windows(2).all(|w| w[0] <= w[1] + 1e-4), "{ticks:?}");
                assert_eq!(bent, bent.clamped());
            }
        }
    }

    #[test]
    fn a_tick_left_where_it_is_leaves_the_curve() {
        let ease = Ease::SLOW_IN;
        assert_eq!(ease.through(0.5, ease.distance(0.5)), ease);
    }

    #[test]
    fn a_tick_dragged_past_reach_goes_as_far_as_it_can() {
        let bent = Ease::EVEN.through(0.5, 1.0);
        assert!(bent.distance(0.5) > 0.9, "{}", bent.distance(0.5));
        assert!((bent.distance(1.0) - 1.0).abs() < 1e-4);
    }

    #[test]
    fn handles_are_kept_in_the_unit_square() {
        let ease = Ease::new(-1.0, 2.0, 1.5, f32::NAN).clamped();
        assert_eq!(ease.handles, [[0.0, 1.0], [1.0, 0.0]]);
    }
}
