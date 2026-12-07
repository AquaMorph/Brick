//! Brick's horizontal lockup (`docs/branding.md`): Buddy beside the
//! wordmark. Both are placed as the branding files place them, and the
//! wordmark is drawn from its outlines there, so the program needs no copy of
//! its typeface and cannot drift from the branding.

use std::sync::OnceLock;

use eframe::egui::{Pos2, Rect, Vec2, pos2, vec2};

use crate::icon;

/// The lockup that Buddy's place and the wordmark's outlines are read from.
/// Every color of it has the same shapes.
const SVG: &str = include_str!("../../../docs/branding/lockup-horizontal-one-color.svg");
/// Lines each curve of the wordmark is drawn as.
const CURVE_STEPS: usize = 8;
/// Rows sampled in each row of pixels to smooth the wordmark's edges. Along
/// a row the coverage is exact.
const SUBROWS: usize = 5;

/// The lockup, in the units of its file, which are those of Buddy's drawing.
#[derive(Debug)]
pub struct Lockup {
    /// The file's view box.
    bounds: Rect,
    /// Where Buddy is, around its drawing (`icon::BUDDY_BOUNDS`).
    buddy: Rect,
    /// The wordmark's outlines, each a closed run of points.
    wordmark: Vec<Vec<Pos2>>,
    /// Where the wordmark is, around its outlines.
    wordmark_bounds: Rect,
}

impl Lockup {
    /// The lockup the program is built with, or `None` if its file cannot be
    /// read, which a test rules out.
    pub fn get() -> Option<&'static Lockup> {
        static LOCKUP: OnceLock<Option<Lockup>> = OnceLock::new();
        LOCKUP.get_or_init(|| Lockup::parse(SVG)).as_ref()
    }

    fn parse(svg: &str) -> Option<Lockup> {
        let [x, y, width, height] = numbers(attribute(tag(svg, "<svg ")?, "viewBox")?)?[..] else {
            return None;
        };
        let bounds = Rect::from_min_size(pos2(x, y), vec2(width, height));

        // Buddy is where its drawing is, unless a group moves it there, as
        // in the stacked lockup.
        let offset = match tag(svg, "<g transform=") {
            Some(group) => transform(attribute(group, "transform")?)?.0,
            None => Vec2::ZERO,
        };
        let [left, top, width, height] = icon::BUDDY_BOUNDS;
        let buddy = Rect::from_min_size(pos2(left, top) + offset, vec2(width, height));

        // The wordmark is the one path placed on its own.
        let path = tag(svg, "<path transform=")?;
        let (offset, scale) = transform(attribute(path, "transform")?)?;
        let wordmark: Vec<Vec<Pos2>> = outlines(attribute(path, "d")?)?
            .into_iter()
            .map(|outline| {
                outline
                    .into_iter()
                    .map(|point| (point.to_vec2() * scale + offset).to_pos2())
                    .collect()
            })
            .collect();
        let points: Vec<Pos2> = wordmark.concat();
        if points.is_empty() {
            return None;
        }
        Some(Lockup {
            bounds,
            buddy,
            wordmark,
            wordmark_bounds: Rect::from_points(&points),
        })
    }

    /// The size of the whole lockup.
    pub fn size(&self) -> Vec2 {
        self.bounds.size()
    }

    /// Where Buddy is, from the lockup's top left corner.
    pub fn buddy(&self) -> Rect {
        self.buddy.translate(-self.bounds.min.to_vec2())
    }

    /// Where the wordmark is, from the lockup's top left corner.
    pub fn wordmark(&self) -> Rect {
        self.wordmark_bounds.translate(-self.bounds.min.to_vec2())
    }

    /// The wordmark at `scale` pixels to a unit of the lockup, cropped to
    /// [`Lockup::wordmark`]: the width and height in pixels, and how much of
    /// each pixel the wordmark covers, from 0 to 255, row by row from the
    /// top. The counters of its letters are left clear.
    pub fn wordmark_coverage(&self, scale: f32) -> (usize, usize, Vec<u8>) {
        let origin = self.wordmark_bounds.min;
        let width = (self.wordmark_bounds.width() * scale).ceil() as usize;
        let height = (self.wordmark_bounds.height() * scale).ceil() as usize;
        let pixel = |point: Pos2| ((point - origin) * scale).to_pos2();
        let edges: Vec<(Pos2, Pos2)> = self
            .wordmark
            .iter()
            .flat_map(|outline| {
                let next = outline.iter().cycle().skip(1);
                outline
                    .iter()
                    .zip(next)
                    .map(|(&a, &b)| (pixel(a), pixel(b)))
            })
            .collect();

        let mut coverage = vec![0.0; width * height];
        let mut crossings: Vec<(f32, i32)> = Vec::new();
        for (row, line) in coverage.chunks_mut(width.max(1)).enumerate() {
            for subrow in 0..SUBROWS {
                let y = row as f32 + (subrow as f32 + 0.5) / SUBROWS as f32;
                crossings.clear();
                for &(a, b) in &edges {
                    if (a.y <= y) != (b.y <= y) {
                        let x = a.x + (y - a.y) / (b.y - a.y) * (b.x - a.x);
                        crossings.push((x, if b.y > a.y { 1 } else { -1 }));
                    }
                }
                crossings.sort_by(|a, b| a.0.total_cmp(&b.0));
                // Filled wherever the outlines wind around the point, as
                // fonts fill their glyphs.
                let mut winding = 0;
                let mut start = 0.0;
                for &(x, direction) in &crossings {
                    let before = winding;
                    winding += direction;
                    if before == 0 {
                        start = x;
                    } else if winding == 0 {
                        cover(line, start, x, 1.0 / SUBROWS as f32);
                    }
                }
            }
        }
        let coverage = coverage
            .into_iter()
            .map(|c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u8)
            .collect();
        (width, height, coverage)
    }
}

/// Adds `weight` times how much of each pixel of `line` lies between `from`
/// and `to`.
fn cover(line: &mut [f32], from: f32, to: f32, weight: f32) {
    let from = from.max(0.0);
    let to = to.min(line.len() as f32);
    if to <= from {
        return;
    }
    let first = from.floor() as usize;
    let last = (to.ceil() as usize).min(line.len());
    for (column, value) in line.iter_mut().enumerate().take(last).skip(first) {
        let column = column as f32;
        *value += (to.min(column + 1.0) - from.max(column)) * weight;
    }
}

/// The first tag in `svg` that starts with `start`, up to its closing `>`.
fn tag<'a>(svg: &'a str, start: &str) -> Option<&'a str> {
    let rest = &svg[svg.find(start)?..];
    Some(&rest[..rest.find('>')?])
}

/// The value of the attribute `name` in `tag`.
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let rest = &tag[tag.find(&format!(" {name}=\""))? + name.len() + 3..];
    Some(&rest[..rest.find('"')?])
}

/// The numbers in `text`, separated by spaces or commas.
fn numbers(text: &str) -> Option<Vec<f32>> {
    text.split([' ', ','])
        .filter(|number| !number.is_empty())
        .map(|number| number.parse().ok())
        .collect()
}

/// The offset and scale of a `translate(x y) scale(s)` transform, where the
/// scale may be left out.
fn transform(text: &str) -> Option<(Vec2, f32)> {
    let arguments = |name: &str| -> Option<Vec<f32>> {
        let rest = &text[text.find(&format!("{name}("))? + name.len() + 1..];
        numbers(&rest[..rest.find(')')?])
    };
    let [x, y] = arguments("translate")?[..] else {
        return None;
    };
    let scale = match arguments("scale").as_deref() {
        Some(&[scale]) => scale,
        Some(_) => return None,
        None => 1.0,
    };
    Some((vec2(x, y), scale))
}

/// A command letter or a number of a path's data.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Token {
    Command(char),
    Number(f32),
}

fn tokens(data: &str) -> Option<Vec<Token>> {
    let mut tokens = Vec::new();
    let mut rest = data;
    while let Some(c) = rest.chars().next() {
        if c.is_ascii_alphabetic() {
            tokens.push(Token::Command(c));
            rest = &rest[1..];
        } else if c == ',' || c.is_ascii_whitespace() {
            rest = &rest[1..];
        } else if c.is_ascii_digit() || matches!(c, '-' | '+' | '.') {
            // A sign only starts a number, so `1-2` is two numbers.
            let length = rest[1..]
                .find(|c: char| !(c.is_ascii_digit() || c == '.'))
                .map_or(rest.len(), |end| end + 1);
            tokens.push(Token::Number(rest[..length].parse().ok()?));
            rest = &rest[length..];
        } else {
            return None;
        }
    }
    Some(tokens)
}

/// The closed outlines a path's data draws, with its curves made into lines.
/// It reads the commands the branding files are written with: `M`, `L`, `H`,
/// `V`, `Q`, and `Z`, in absolute coordinates.
fn outlines(data: &str) -> Option<Vec<Vec<Pos2>>> {
    let tokens = tokens(data)?;
    let mut outlines = Vec::new();
    let mut outline: Vec<Pos2> = Vec::new();
    let mut close = |outline: &mut Vec<Pos2>| {
        if outline.len() > 2 {
            outlines.push(std::mem::take(outline));
        }
        outline.clear();
    };
    let (mut at, mut start) = (Pos2::ZERO, Pos2::ZERO);
    let mut command = ' ';
    let mut i = 0;
    while i < tokens.len() {
        if let Token::Command(c) = tokens[i] {
            command = c;
            i += 1;
            if c == 'Z' {
                close(&mut outline);
                at = start;
                continue;
            }
        }
        let count = match command {
            'M' | 'L' => 2,
            'H' | 'V' => 1,
            'Q' => 4,
            _ => return None,
        };
        let arguments = tokens
            .get(i..i + count)?
            .iter()
            .map(|token| match token {
                Token::Number(number) => Some(*number),
                Token::Command(_) => None,
            })
            .collect::<Option<Vec<f32>>>()?;
        i += count;
        match command {
            'M' => {
                close(&mut outline);
                at = pos2(arguments[0], arguments[1]);
                start = at;
                outline.push(at);
                // Numbers after a move draw lines.
                command = 'L';
            }
            'L' => {
                at = pos2(arguments[0], arguments[1]);
                outline.push(at);
            }
            'H' => {
                at.x = arguments[0];
                outline.push(at);
            }
            'V' => {
                at.y = arguments[0];
                outline.push(at);
            }
            _ => {
                let control = pos2(arguments[0], arguments[1]);
                let to = pos2(arguments[2], arguments[3]);
                for step in 1..=CURVE_STEPS {
                    let t = step as f32 / CURVE_STEPS as f32;
                    let u = 1.0 - t;
                    let point = at.to_vec2() * (u * u)
                        + control.to_vec2() * (2.0 * u * t)
                        + to.to_vec2() * (t * t);
                    outline.push(point.to_pos2());
                }
                at = to;
            }
        }
    }
    close(&mut outline);
    Some(outlines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_lockup_from_the_branding_files() {
        let lockup = Lockup::get().expect("the horizontal lockup is read");
        let size = lockup.size();
        // Buddy stands at the left as tall as the lockup, and the wordmark
        // ends at its right, about a sixth of Buddy's width beside it.
        let buddy = lockup.buddy();
        let wordmark = lockup.wordmark();
        assert_eq!(buddy.min, Pos2::ZERO);
        assert_eq!(buddy.height(), size.y);
        assert!(
            (wordmark.right() - size.x).abs() < 0.5,
            "{wordmark:?} {size:?}"
        );
        let gap = wordmark.left() - buddy.right();
        assert!((gap - buddy.width() / 6.0).abs() < 3.0, "{gap}");
        // The name is as tall as Buddy's box, from the top of its lid to its
        // bottom.
        let [_, top, _, _] = icon::BUDDY_BOUNDS;
        let (lid, bottom) = (72.0 - top, 212.0 - top);
        assert!((wordmark.top() - lid).abs() < 5.0, "{wordmark:?}");
        assert!((wordmark.bottom() - bottom).abs() < 5.0, "{wordmark:?}");

        // The stacked lockup moves Buddy onto its name with a group.
        let stacked = include_str!("../../../docs/branding/lockup-stacked-one-color.svg");
        let stacked = Lockup::parse(stacked).unwrap();
        assert!(stacked.buddy().bottom() < stacked.wordmark().top());
        assert!(stacked.buddy().left() > 0.0);

        // Every lockup file has the same wordmark.
        fn d(svg: &str) -> &str {
            attribute(tag(svg, "<path transform=").unwrap(), "d").unwrap()
        }
        for other in [
            include_str!("../../../docs/branding/wordmark.svg"),
            include_str!("../../../docs/branding/lockup-stacked-two-color.svg"),
            include_str!("../../../docs/branding/lockup-horizontal-two-color.svg"),
        ] {
            assert_eq!(d(other), d(SVG));
        }
    }

    #[test]
    fn draws_the_wordmark_with_its_counters_clear() {
        let lockup = Lockup::get().unwrap();
        let scale = 2.0;
        let (width, height, coverage) = lockup.wordmark_coverage(scale);
        let wordmark = lockup.wordmark();
        assert_eq!(width, (wordmark.width() * scale).ceil() as usize);
        assert_eq!(height, (wordmark.height() * scale).ceil() as usize);
        // A point of the wordmark in font units, as its outline gives them.
        let at = |x: f32, y: f32| {
            let path = tag(SVG, "<path transform=").unwrap();
            let (offset, font) = transform(attribute(path, "transform").unwrap()).unwrap();
            let point = (vec2(x, y) * font + offset - lockup.wordmark_bounds.min.to_vec2()) * scale;
            coverage[point.y as usize * width + point.x as usize]
        };
        // The stem of the B, and the two counters inside it.
        assert_eq!(at(100.0, -350.0), 255);
        assert_eq!(at(300.0, -480.0), 0);
        assert_eq!(at(350.0, -200.0), 0);
        // The dot of the i, and the gap between it and its stem.
        assert_eq!(at(1160.0, -640.0), 255);
        assert_eq!(at(1160.0, -530.0), 0);
        // Edges are smoothed.
        assert!(coverage.iter().any(|&c| c > 0 && c < 255));
    }

    #[test]
    fn reads_path_data_as_the_branding_files_write_it() {
        assert_eq!(
            tokens("M1 2.5H-3V4Q5,6 7-8Z").unwrap(),
            [
                Token::Command('M'),
                Token::Number(1.0),
                Token::Number(2.5),
                Token::Command('H'),
                Token::Number(-3.0),
                Token::Command('V'),
                Token::Number(4.0),
                Token::Command('Q'),
                Token::Number(5.0),
                Token::Number(6.0),
                Token::Number(7.0),
                Token::Number(-8.0),
                Token::Command('Z'),
            ]
        );
        let square = outlines("M0 0H10V10L0 10ZM20 0 30 0 30 10Z").unwrap();
        assert_eq!(square.len(), 2);
        assert_eq!(
            square[0],
            [
                pos2(0.0, 0.0),
                pos2(10.0, 0.0),
                pos2(10.0, 10.0),
                pos2(0.0, 10.0)
            ]
        );
        assert_eq!(square[1].len(), 3);
        // A curve is made into lines that end where it does.
        let curve = outlines("M0 0Q5 10 10 0Z").unwrap();
        assert_eq!(curve[0].len(), 1 + CURVE_STEPS);
        assert_eq!(curve[0].last(), Some(&pos2(10.0, 0.0)));
        // Commands the files do not use are refused, not drawn wrong.
        assert!(outlines("M0 0C1 1 2 2 3 3Z").is_none());
        assert!(outlines("M0 0l5 5Z").is_none());
        assert!(numbers("1 x").is_none());
    }

    #[test]
    fn covers_parts_of_pixels() {
        let mut line = [0.0; 4];
        cover(&mut line, 0.5, 2.25, 1.0);
        assert_eq!(line, [0.5, 1.0, 0.25, 0.0]);
        cover(&mut line, -3.0, 9.0, 0.5);
        assert_eq!(line, [1.0, 1.5, 0.75, 0.5]);
    }
}
