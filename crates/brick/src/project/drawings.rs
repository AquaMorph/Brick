//! A shot's reference drawings, drawn over the Animation tab's viewer and
//! saved in `drawings.conf` beside `shot.conf` (AT29-AT31, P12).

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A place on the picture, from 0 at its left and top to 1 at its right and
/// bottom, so it stays on the same part of the picture whatever size the
/// picture is shown at (AT29).
pub type Point = [f32; 2];

/// The widest a drawing's line can be, in points.
pub const MAX_WIDTH: f32 = 12.0;
/// The thinnest a drawing's line can be, in points.
pub const MIN_WIDTH: f32 = 1.0;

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
    fn parse(text: &str) -> Option<Rgb> {
        let hex = text.strip_prefix('#')?;
        if hex.len() != 6 || !hex.is_ascii() {
            return None;
        }
        let channel = |at: usize| u8::from_str_radix(&hex[at..at + 2], 16).ok();
        Some(Rgb([channel(0)?, channel(2)?, channel(4)?]))
    }
}

/// `value` to the nearest `1 / scale`, as a 64 bit float so it is written
/// with no more digits than that.
fn round(value: f32, scale: f64) -> f64 {
    (f64::from(value) * scale).round() / scale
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
}

impl Drawing {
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
        }
    }
}

/// Points written with five decimals, a fraction of a pixel of even a 4K
/// picture.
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
        let read: Drawings = toml::from_str(&text).unwrap();
        assert_eq!(read.items.len(), 1);
        assert_eq!(read.items[0].color, drawings.items[0].color);
        assert!((read.items[0].points[1][0] - 0.12346).abs() < 1e-6);
    }

    #[test]
    fn broken_drawings_are_tidied_away() {
        let mut two = line();
        two.kind = Kind::Curve;
        let mut wide = line();
        wide.width = 400.0;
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
        assert_eq!(drawings.next_id(), 3);
    }

    #[test]
    fn colors_read_back_as_written() {
        assert_eq!(Rgb::parse("#00ff7f"), Some(Rgb([0, 255, 127])));
        assert_eq!(Rgb::parse("00ff7f"), None);
        assert_eq!(Rgb::parse("#00ff7"), None);
        assert_eq!(Rgb::parse("#zzzzzz"), None);
    }
}
