//! Brick's icon (U7): Buddy, a smiling brick shaped like a lunchbox, in light
//! gray on a brick red (U2) rounded square. These are the shapes of
//! `linux/com.aquamorph.brick.svg`, drawn without an SVG renderer so the
//! program can use the icon for its window and `cargo xtask package` can turn
//! it into the Windows installer's `.ico`, which includes this file.
//!
//! It only uses the standard library, because both crates compile it.

/// The size the shapes are given at, in pixels.
pub const SIZE: u32 = 256;
const BACKGROUND_RADIUS: f32 = 56.0;
const BRICK: [u8; 3] = [0x96, 0x2a, 0x1e];
const MARK: [u8; 3] = [0xde, 0xde, 0xde];
/// Where Buddy's drawing is placed on the background, and how it is scaled,
/// so its outline is centered.
const OFFSET: [f32; 2] = [17.6, 19.2];
const SCALE: f32 = 0.8;
/// Samples taken across each pixel in each direction, to smooth the edges.
const SAMPLES: u32 = 4;
/// Lines each curve is drawn as.
const CURVE_STEPS: u32 = 16;

/// What a shape is filled with. The cutouts are painted in the background's
/// brick red.
#[derive(Clone, Copy)]
enum Paint {
    Mark,
    Brick,
}

impl Paint {
    fn color(self) -> [u8; 3] {
        match self {
            Paint::Mark => MARK,
            Paint::Brick => BRICK,
        }
    }
}

enum Shape {
    /// `x`, `y`, width, and height, with rounded corners.
    Rect([f32; 4], f32),
    /// Center and radius.
    Circle([f32; 2], f32),
    /// Corners, grown on every side by a distance with rounded corners, as a
    /// polygon stroked with round joins.
    Polygon(&'static [[f32; 2]], f32),
    /// A line from a start point with round caps and joins, and its width.
    Stroke([f32; 2], &'static [Segment], f32),
}

enum Segment {
    Line([f32; 2]),
    /// A quadratic curve through a control point to an end point.
    Quad([f32; 2], [f32; 2]),
}

/// Buddy, painted in order so later shapes cover earlier ones.
const BUDDY: [(Shape, Paint); 15] = [
    // Handle.
    (
        Shape::Stroke(
            [110.0, 92.0],
            &[
                Segment::Quad([108.0, 50.0], [140.0, 50.0]),
                Segment::Quad([172.0, 50.0], [170.0, 92.0]),
            ],
            12.0,
        ),
        Paint::Mark,
    ),
    // Feet.
    (Shape::Rect([68.0, 196.0, 26.0, 32.0], 8.0), Paint::Mark),
    (Shape::Rect([148.0, 196.0, 26.0, 32.0], 8.0), Paint::Mark),
    // Top, side, and front of the box.
    (
        Shape::Polygon(
            &[[80.0, 78.0], [232.0, 78.0], [196.0, 104.0], [44.0, 104.0]],
            6.0,
        ),
        Paint::Mark,
    ),
    (
        Shape::Polygon(
            &[
                [196.0, 104.0],
                [232.0, 78.0],
                [232.0, 180.0],
                [196.0, 206.0],
            ],
            6.0,
        ),
        Paint::Mark,
    ),
    (
        Shape::Polygon(
            &[[44.0, 104.0], [196.0, 104.0], [196.0, 206.0], [44.0, 206.0]],
            6.0,
        ),
        Paint::Mark,
    ),
    // Gaps between the faces, and between the box and its feet.
    (
        Shape::Stroke(
            [34.0, 104.0],
            &[Segment::Line([196.0, 104.0]), Segment::Line([242.0, 71.0])],
            7.0,
        ),
        Paint::Brick,
    ),
    (
        Shape::Stroke([196.0, 104.0], &[Segment::Line([196.0, 216.0])], 7.0),
        Paint::Brick,
    ),
    (
        Shape::Stroke([60.0, 212.0], &[Segment::Line([184.0, 212.0])], 7.0),
        Paint::Brick,
    ),
    // Screen, with eyes and a smile.
    (Shape::Rect([56.0, 118.0, 102.0, 70.0], 12.0), Paint::Brick),
    (
        Shape::Stroke(
            [76.0, 148.0],
            &[Segment::Quad([86.0, 135.0], [96.0, 148.0])],
            7.0,
        ),
        Paint::Mark,
    ),
    (
        Shape::Stroke(
            [118.0, 148.0],
            &[Segment::Quad([128.0, 135.0], [138.0, 148.0])],
            7.0,
        ),
        Paint::Mark,
    ),
    (
        Shape::Stroke(
            [94.0, 162.0],
            &[Segment::Quad([107.0, 175.0], [120.0, 162.0])],
            7.0,
        ),
        Paint::Mark,
    ),
    // Buttons.
    (Shape::Circle([178.0, 136.0], 11.0), Paint::Brick),
    (Shape::Circle([178.0, 166.0], 7.0), Paint::Brick),
];

/// A shape ready to test points against, with curves made into lines.
enum Prepared {
    Rect([f32; 4], f32),
    Circle([f32; 2], f32),
    Polygon(&'static [[f32; 2]], f32),
    /// Points along the line, and half its width.
    Stroke(Vec<[f32; 2]>, f32),
}

impl Prepared {
    fn new(shape: &Shape) -> Self {
        match *shape {
            Shape::Rect(rect, radius) => Prepared::Rect(rect, radius),
            Shape::Circle(center, radius) => Prepared::Circle(center, radius),
            Shape::Polygon(corners, grow) => Prepared::Polygon(corners, grow),
            Shape::Stroke(start, segments, width) => {
                let mut points = vec![start];
                let mut from = start;
                for segment in segments {
                    match *segment {
                        Segment::Line(to) => {
                            points.push(to);
                            from = to;
                        }
                        Segment::Quad([cx, cy], to) => {
                            for step in 1..=CURVE_STEPS {
                                let t = step as f32 / CURVE_STEPS as f32;
                                let u = 1.0 - t;
                                points.push([
                                    u * u * from[0] + 2.0 * u * t * cx + t * t * to[0],
                                    u * u * from[1] + 2.0 * u * t * cy + t * t * to[1],
                                ]);
                            }
                            from = to;
                        }
                    }
                }
                Prepared::Stroke(points, width / 2.0)
            }
        }
    }

    fn contains(&self, [x, y]: [f32; 2]) -> bool {
        match self {
            Prepared::Rect(rect, radius) => in_rounded_rect(x, y, *rect, *radius),
            Prepared::Circle([cx, cy], radius) => {
                (x - cx).powi(2) + (y - cy).powi(2) <= radius * radius
            }
            Prepared::Polygon(corners, grow) => {
                in_polygon([x, y], corners)
                    || edges(corners).any(|(a, b)| near_segment([x, y], a, b, *grow))
            }
            Prepared::Stroke(points, half) => points
                .windows(2)
                .any(|pair| near_segment([x, y], pair[0], pair[1], *half)),
        }
    }
}

/// The icon as `size` by `size` RGBA pixels, row by row from the top, with
/// straight (not premultiplied) alpha.
pub fn rgba(size: u32) -> Vec<u8> {
    let buddy = prepared();
    let scale = SIZE as f32 / size as f32;
    let mut pixels = Vec::with_capacity(size as usize * size as usize * 4);
    for row in 0..size {
        for column in 0..size {
            // Color summed over the covered samples, and how many there were.
            let mut sum = [0u32; 3];
            let mut covered = 0u32;
            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    let x = (column as f32 + (sx as f32 + 0.5) / SAMPLES as f32) * scale;
                    let y = (row as f32 + (sy as f32 + 0.5) / SAMPLES as f32) * scale;
                    let Some(color) = color_at(x, y, &buddy) else {
                        continue;
                    };
                    covered += 1;
                    for (sum, channel) in sum.iter_mut().zip(color) {
                        *sum += u32::from(channel);
                    }
                }
            }
            let all = SAMPLES * SAMPLES;
            for channel in sum {
                pixels.push(channel.checked_div(covered).unwrap_or(0) as u8);
            }
            pixels.push(((covered * 255 + all / 2) / all) as u8);
        }
    }
    pixels
}

/// Where Buddy is in its drawing, as `x`, `y`, width, and height: from the
/// left of the box's front to the right of its side, and from the top of the
/// handle to the bottom of the feet. The logo files are cropped to it.
pub const BUDDY_BOUNDS: [f32; 4] = [38.0, 44.0, 200.0, 184.0];

/// Buddy alone, at `scale` pixels to a unit of its drawing and cropped to
/// [`BUDDY_BOUNDS`]: the width and height in pixels, and how much of each
/// pixel Buddy covers, from 0 to 255, row by row from the top. With
/// `cutouts`, the screen, buttons, and gaps are cut out as in the one color
/// logo files, so whatever is behind Buddy shows through them. Without,
/// Buddy is solid: its silhouette.
pub fn buddy_coverage(scale: f32, cutouts: bool) -> (usize, usize, Vec<u8>) {
    let buddy = prepared();
    let covers = |point: [f32; 2]| {
        if cutouts {
            paint_at(point, &buddy) == Some(MARK)
        } else {
            buddy
                .iter()
                .any(|(shape, color)| *color == MARK && shape.contains(point))
        }
    };
    let [left, top, width, height] = BUDDY_BOUNDS;
    let columns = (width * scale).ceil() as usize;
    let rows = (height * scale).ceil() as usize;
    let all = SAMPLES * SAMPLES;
    let mut coverage = Vec::with_capacity(columns * rows);
    for row in 0..rows {
        for column in 0..columns {
            let mut covered = 0;
            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    let x = left + (column as f32 + (sx as f32 + 0.5) / SAMPLES as f32) / scale;
                    let y = top + (row as f32 + (sy as f32 + 0.5) / SAMPLES as f32) / scale;
                    if covers([x, y]) {
                        covered += 1;
                    }
                }
            }
            coverage.push(((covered * 255 + all / 2) / all) as u8);
        }
    }
    (columns, rows, coverage)
}

/// Buddy's shapes ready to test points against, with their colors.
fn prepared() -> Vec<(Prepared, [u8; 3])> {
    BUDDY
        .iter()
        .map(|(shape, paint)| (Prepared::new(shape), paint.color()))
        .collect()
}

/// The color at a point in the icon's coordinates, or `None` outside it.
fn color_at(x: f32, y: f32, buddy: &[(Prepared, [u8; 3])]) -> Option<[u8; 3]> {
    let size = SIZE as f32;
    if !in_rounded_rect(x, y, [0.0, 0.0, size, size], BACKGROUND_RADIUS) {
        return None;
    }
    let point = [(x - OFFSET[0]) / SCALE, (y - OFFSET[1]) / SCALE];
    Some(paint_at(point, buddy).unwrap_or(BRICK))
}

/// The color of the shape on top at a point in Buddy's drawing, or `None`
/// where no shape is.
fn paint_at(point: [f32; 2], buddy: &[(Prepared, [u8; 3])]) -> Option<[u8; 3]> {
    let top = buddy.iter().rev().find(|(shape, _)| shape.contains(point));
    top.map(|&(_, color)| color)
}

fn in_rounded_rect(x: f32, y: f32, [left, top, width, height]: [f32; 4], radius: f32) -> bool {
    let (right, bottom) = (left + width, top + height);
    if x < left || x > right || y < top || y > bottom {
        return false;
    }
    // How far the point is into a corner's square, past the straight edges.
    let dx = (left + radius - x).max(x - (right - radius)).max(0.0);
    let dy = (top + radius - y).max(y - (bottom - radius)).max(0.0);
    dx * dx + dy * dy <= radius * radius
}

/// Each side of a polygon, from one corner to the next.
fn edges(corners: &[[f32; 2]]) -> impl Iterator<Item = ([f32; 2], [f32; 2])> + '_ {
    corners
        .iter()
        .zip(corners.iter().cycle().skip(1))
        .map(|(&a, &b)| (a, b))
}

fn in_polygon([x, y]: [f32; 2], corners: &[[f32; 2]]) -> bool {
    // Count the sides crossed by a ray going right from the point.
    edges(corners)
        .filter(|&([ax, ay], [bx, by])| {
            (ay > y) != (by > y) && x < ax + (y - ay) / (by - ay) * (bx - ax)
        })
        .count()
        % 2
        == 1
}

/// Whether a point is within `distance` of the segment from `a` to `b`.
fn near_segment([x, y]: [f32; 2], [ax, ay]: [f32; 2], [bx, by]: [f32; 2], distance: f32) -> bool {
    let (dx, dy) = (bx - ax, by - ay);
    let length = dx * dx + dy * dy;
    let t = if length == 0.0 {
        0.0
    } else {
        (((x - ax) * dx + (y - ay) * dy) / length).clamp(0.0, 1.0)
    };
    let (px, py) = (ax + t * dx - x, ay + t * dy - y);
    px * px + py * py <= distance * distance
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(pixels: &[u8], size: u32, x: u32, y: u32) -> [u8; 4] {
        let at = ((y * size + x) * 4) as usize;
        pixels[at..at + 4].try_into().unwrap()
    }

    fn hex([r, g, b]: [u8; 3]) -> String {
        format!("#{r:02x}{g:02x}{b:02x}")
    }

    fn point([x, y]: [f32; 2]) -> String {
        format!("{x} {y}")
    }

    /// The SVG the shapes make, as `linux/com.aquamorph.brick.svg` writes it.
    fn svg() -> String {
        let mut svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{SIZE}\" height=\"{SIZE}\" \
             viewBox=\"0 0 {SIZE} {SIZE}\">\n  <rect width=\"{SIZE}\" height=\"{SIZE}\" \
             rx=\"{BACKGROUND_RADIUS}\" fill=\"{}\"/>\n  <g transform=\"translate({} {}) \
             scale({SCALE})\">\n",
            hex(BRICK),
            OFFSET[0],
            OFFSET[1]
        );
        for (shape, paint) in &BUDDY {
            let fill = hex(paint.color());
            let element = match *shape {
                Shape::Rect([x, y, width, height], radius) => format!(
                    "<rect x=\"{x}\" y=\"{y}\" width=\"{width}\" height=\"{height}\" \
                     rx=\"{radius}\" fill=\"{fill}\"/>"
                ),
                Shape::Circle([cx, cy], radius) => {
                    format!("<circle cx=\"{cx}\" cy=\"{cy}\" r=\"{radius}\" fill=\"{fill}\"/>")
                }
                Shape::Polygon(corners, grow) => {
                    let points: Vec<String> =
                        corners.iter().map(|[x, y]| format!("{x},{y}")).collect();
                    format!(
                        "<polygon points=\"{}\" fill=\"{fill}\" stroke=\"{fill}\" \
                         stroke-width=\"{}\" stroke-linejoin=\"round\"/>",
                        points.join(" "),
                        grow * 2.0
                    )
                }
                Shape::Stroke(start, segments, width) => {
                    let mut d = format!("M{}", point(start));
                    for segment in segments {
                        match *segment {
                            Segment::Line(to) => d += &format!("L{}", point(to)),
                            Segment::Quad(control, to) => {
                                d += &format!("Q{} {}", point(control), point(to))
                            }
                        }
                    }
                    format!(
                        "<path d=\"{d}\" fill=\"none\" stroke=\"{fill}\" stroke-width=\"{width}\" \
                         stroke-linecap=\"round\" stroke-linejoin=\"round\"/>"
                    )
                }
            };
            svg += &format!("    {element}\n");
        }
        svg + "  </g>\n</svg>\n"
    }

    #[test]
    fn matches_the_svg() {
        assert_eq!(include_str!("../linux/com.aquamorph.brick.svg"), svg());
    }

    /// A point in Buddy's drawing, in the icon's pixels.
    fn placed([x, y]: [f32; 2]) -> (u32, u32) {
        (
            (OFFSET[0] + x * SCALE) as u32,
            (OFFSET[1] + y * SCALE) as u32,
        )
    }

    #[test]
    fn draws_buddy_on_a_rounded_background() {
        let pixels = rgba(SIZE);
        assert_eq!(pixels.len(), (SIZE * SIZE * 4) as usize);
        let at = |point| {
            let (x, y) = placed(point);
            pixel(&pixels, SIZE, x, y)
        };
        // The rounded corner is transparent.
        assert_eq!(pixel(&pixels, SIZE, 0, 0), [0, 0, 0, 0]);
        // Around Buddy is the background.
        assert_eq!(pixel(&pixels, SIZE, 128, 20), [0x96, 0x2a, 0x1e, 255]);
        // The box is light gray, and its screen and buttons are cut out of it.
        assert_eq!(at([48.0, 160.0]), [0xde, 0xde, 0xde, 255]);
        assert_eq!(at([66.0, 128.0]), [0x96, 0x2a, 0x1e, 255]);
        assert_eq!(at([178.0, 136.0]), [0x96, 0x2a, 0x1e, 255]);
        // The smile is on the screen.
        assert_eq!(at([107.0, 168.5]), [0xde, 0xde, 0xde, 255]);
        // The gap between the front and the side.
        assert_eq!(at([196.0, 160.0]), [0x96, 0x2a, 0x1e, 255]);
        // Edges are smoothed.
        let edge = pixel(&rgba(16), 16, 0, 1)[3];
        assert!(edge > 0 && edge < 255, "{edge}");
    }

    #[test]
    fn draws_buddy_alone_with_its_cutouts_clear() {
        let scale = 0.5;
        let (width, height, coverage) = buddy_coverage(scale, true);
        let (_, _, solid) = buddy_coverage(scale, false);
        assert_eq!((width, height), (100, 92));
        let at = |coverage: &[u8], [x, y]: [f32; 2]| {
            let column = ((x - BUDDY_BOUNDS[0]) * scale) as usize;
            let row = ((y - BUDDY_BOUNDS[1]) * scale) as usize;
            coverage[row * width + column]
        };
        // The box is covered, and its screen, buttons, and the gap between
        // its front and side are not, unless Buddy is solid.
        assert_eq!(at(&coverage, [48.0, 160.0]), 255);
        for cutout in [[66.0, 128.0], [178.0, 136.0], [196.0, 160.0]] {
            assert_eq!(at(&coverage, cutout), 0);
            assert_eq!(at(&solid, cutout), 255);
        }
        // The smile is on the screen, and nothing is between the feet.
        assert_eq!(at(&coverage, [107.0, 168.5]), 255);
        assert_eq!(at(&coverage, [120.0, 220.0]), 0);
        assert_eq!(at(&solid, [120.0, 220.0]), 0);
        // Buddy reaches every edge of its bounds.
        let column = |c: usize| (0..height).map(|r| coverage[r * width + c]).max();
        let row = |r: usize| coverage[r * width..(r + 1) * width].iter().copied().max();
        for edge in [column(0), column(width - 1), row(0), row(height - 1)] {
            assert!(edge > Some(0), "{edge:?}");
        }
    }
}
