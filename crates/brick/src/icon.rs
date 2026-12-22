//! Brick's icon (U7): Buddy, a smiling brick shaped like a lunchbox, in light
//! gray on a brick red (U2) rounded square. These are the shapes of
//! `linux/com.aquamorph.brick.svg`, drawn without an SVG renderer so the
//! program's build script can draw the icon for its window and `cargo xtask
//! package` can turn it into the Windows installer's `.ico`, which both
//! include this file. The program draws Buddy alone with it for its title
//! card.
//!
//! It only uses the standard library, because all three compile it.

/// The size the shapes are given at, in pixels.
pub const SIZE: u32 = 256;
const BACKGROUND_RADIUS: f32 = 56.0;
pub const BRICK: [u8; 3] = [0x96, 0x2a, 0x1e];
pub const MARK: [u8; 3] = [0xde, 0xde, 0xde];
/// Where Buddy's drawing is placed on the background, and how it is scaled,
/// so its outline is centered.
const OFFSET: [f32; 2] = [17.6, 19.2];
const SCALE: f32 = 0.8;
/// The most a round shape is drawn off from where it truly is, in pixels.
const TOLERANCE: f32 = 0.1;
/// Lines each curve is drawn as.
const CURVE_STEPS: u32 = 16;

/// What a shape is filled with. The cutouts are painted in the background's
/// brick red.
#[derive(Clone, Copy, PartialEq)]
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

impl Shape {
    /// The shape as outlines in the units of Buddy's drawing, all turned the
    /// same way so that [`fill`] covers their union. Round parts are made
    /// into lines that stray from them by at most [`TOLERANCE`] at `scale`
    /// pixels to a unit.
    fn outlines(&self, scale: f32) -> Vec<Vec<[f32; 2]>> {
        let outlines = match *self {
            Shape::Rect(rect, radius) => vec![rounded_rect(rect, radius, scale)],
            Shape::Circle(center, radius) => vec![circle(center, radius, scale)],
            Shape::Polygon(corners, grow) => {
                let mut outlines = vec![corners.to_vec()];
                outlines.extend(round_line(corners, grow, scale, true));
                outlines
            }
            Shape::Stroke(start, segments, width) => {
                round_line(&points(start, segments), width / 2.0, scale, false)
            }
        };
        outlines.into_iter().map(turned).collect()
    }
}

/// The points along a line from `start` through `segments`, with each
/// curve made into [`CURVE_STEPS`] lines.
fn points(start: [f32; 2], segments: &[Segment]) -> Vec<[f32; 2]> {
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
    points
}

/// Lines a whole circle of `radius` units is made into at `scale` pixels to
/// a unit, so that none strays from it by more than [`TOLERANCE`]. A
/// multiple of four, so each quarter has as many.
pub fn steps(radius: f32, scale: f32) -> usize {
    let radius = radius * scale;
    if radius <= TOLERANCE {
        return 4;
    }
    // A line across an angle of the circle strays from it by
    // radius * (1 - cos(angle / 2)).
    let angle = 2.0 * (1.0 - TOLERANCE / radius).acos();
    ((std::f32::consts::TAU / angle).ceil() as usize).next_multiple_of(4)
}

/// The point `radius` from `center` at `angle` radians, clockwise from the
/// right as the y axis points down.
fn around([x, y]: [f32; 2], radius: f32, angle: f32) -> [f32; 2] {
    [x + radius * angle.cos(), y + radius * angle.sin()]
}

pub fn circle(center: [f32; 2], radius: f32, scale: f32) -> Vec<[f32; 2]> {
    let steps = steps(radius, scale);
    (0..steps)
        .map(|step| {
            let angle = step as f32 / steps as f32 * std::f32::consts::TAU;
            around(center, radius, angle)
        })
        .collect()
}

/// `x`, `y`, width, and height, with corners rounded by `radius`, drawn
/// with enough lines for `scale` pixels to a unit.
pub fn rounded_rect([x, y, width, height]: [f32; 4], radius: f32, scale: f32) -> Vec<[f32; 2]> {
    let quarter = steps(radius, scale) / 4;
    let (left, top) = (x + radius, y + radius);
    let (right, bottom) = (x + width - radius, y + height - radius);
    // Each corner from where its arc starts, going clockwise from the top
    // left.
    let corners = [[left, top], [right, top], [right, bottom], [left, bottom]];
    let mut outline = Vec::with_capacity(4 * (quarter + 1));
    for (corner, center) in corners.into_iter().enumerate() {
        for step in 0..=quarter {
            let turns = (corner + 2) as f32 + step as f32 / quarter as f32;
            let angle = turns * std::f32::consts::FRAC_PI_2;
            outline.push(around(center, radius, angle));
        }
    }
    outline
}

/// A line through `points`, `half` its width to either side, with round
/// caps and joins, and back to the first point if `closed`. Each part is a
/// band; where the line bends so little that a mitered join strays from a
/// round one by at most [`TOLERANCE`] at `scale` pixels to a unit, the
/// bands meet in a miter, and elsewhere they end square and a circle rounds
/// the join or cap.
pub fn round_line(points: &[[f32; 2]], half: f32, scale: f32, closed: bool) -> Vec<Vec<[f32; 2]>> {
    let count = points.len();
    let at = |index: usize| points[index % count];
    // How far to the left of the line each point's bands reach, where
    // they meet in a miter.
    let miters: Vec<Option<[f32; 2]>> = (0..count)
        .map(|index| {
            if !closed && (index == 0 || index + 1 == count) {
                return None;
            }
            let before = direction(at(index + count - 1), at(index))?;
            let after = direction(at(index), at(index + 1))?;
            let turn = before[0] * after[0] + before[1] * after[1];
            // The cosine of half the angle the line turns by.
            let half_cos = f32::midpoint(1.0, turn).sqrt();
            if half_cos == 0.0 || half * scale * (1.0 / half_cos - 1.0) > TOLERANCE {
                return None;
            }
            let (left, next_left) = (left_of(before), left_of(after));
            let reach = half / (1.0 + turn);
            Some([
                (left[0] + next_left[0]) * reach,
                (left[1] + next_left[1]) * reach,
            ])
        })
        .collect();
    let parts = if closed {
        count
    } else {
        count.saturating_sub(1)
    };
    let bands = (0..parts).filter_map(|index| {
        let (a, b) = (at(index), at(index + 1));
        let left = left_of(direction(a, b)?).map(|l| l * half);
        let from = miters[index].unwrap_or(left);
        let to = miters[(index + 1) % count].unwrap_or(left);
        Some(vec![
            [a[0] + from[0], a[1] + from[1]],
            [b[0] + to[0], b[1] + to[1]],
            [b[0] - to[0], b[1] - to[1]],
            [a[0] - from[0], a[1] - from[1]],
        ])
    });
    (0..count)
        .filter(|&index| miters[index].is_none())
        .map(|index| circle(points[index], half, scale))
        .chain(bands)
        .collect()
}

/// The direction from `a` to `b`, one unit long, or `None` if they are the
/// same point.
fn direction(a: [f32; 2], b: [f32; 2]) -> Option<[f32; 2]> {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let length = dx.hypot(dy);
    (length > 0.0).then_some([dx / length, dy / length])
}

/// `direction` turned a quarter turn to its left, as the y axis points
/// down.
fn left_of([dx, dy]: [f32; 2]) -> [f32; 2] {
    [dy, -dx]
}

/// `outline`, reversed if needed so that it goes clockwise as the y axis
/// points down.
pub fn turned(mut outline: Vec<[f32; 2]>) -> Vec<[f32; 2]> {
    let next = outline.iter().cycle().skip(1);
    let area: f32 = outline
        .iter()
        .zip(next)
        .map(|(a, b)| a[0] * b[1] - b[0] * a[1])
        .sum();
    if area < 0.0 {
        outline.reverse();
    }
    outline
}

/// `outlines` moved by `offset` and then scaled by `scale`.
pub fn placed(outlines: Vec<Vec<[f32; 2]>>, offset: [f32; 2], scale: f32) -> Vec<Vec<[f32; 2]>> {
    outlines
        .into_iter()
        .map(|outline| {
            outline
                .into_iter()
                .map(|[x, y]| [(x + offset[0]) * scale, (y + offset[1]) * scale])
                .collect()
        })
        .collect()
}

/// The icon as `size` by `size` RGBA pixels, row by row from the top, with
/// straight (not premultiplied) alpha.
// Drawn by the build script and `cargo xtask package`, not the program.
#[allow(dead_code)]
pub fn rgba(size: u32) -> Vec<u8> {
    let size = size as usize;
    // Pixels to a unit of the icon.
    let scale = size as f32 / SIZE as f32;
    // Each pixel's color and alpha, from 0 to 1, with the color multiplied
    // by the alpha, so each shape is laid over the ones before it.
    let mut pixels = vec![[0.0f32; 4]; size * size];
    let mut paint = |outlines: &[Vec<[f32; 2]>], [r, g, b]: [u8; 3]| {
        let color = [r, g, b, 255].map(|channel| f32::from(channel) / 255.0);
        paint_coverage(size, size, outlines, |at, coverage| {
            for (channel, value) in pixels[at].iter_mut().zip(color) {
                *channel += (value - *channel) * coverage;
            }
        });
    };
    let background = [0.0, 0.0, SIZE as f32, SIZE as f32];
    let background = vec![rounded_rect(background, BACKGROUND_RADIUS, scale)];
    paint(&placed(background, [0.0, 0.0], scale), BRICK);
    // Buddy's units to the icon's are a move by OFFSET after a scale by
    // SCALE, which is a move by OFFSET / SCALE before it.
    let offset = OFFSET.map(|o| o / SCALE);
    for (outlines, color) in layers(&BUDDY, scale * SCALE) {
        paint(&placed(outlines, offset, scale * SCALE), color.color());
    }
    pixels
        .into_iter()
        .flat_map(|[r, g, b, a]| {
            let straight = |channel: f32| if a > 0.0 { byte(channel / a) } else { 0 };
            [straight(r), straight(g), straight(b), byte(a)]
        })
        .collect()
}

/// The macOS icon's units: a canvas this many on a side, laid out as
/// Apple's app icon grid lays one out.
const MACOS_CANVAS: f32 = 1024.0;
/// The side of the rounded square on the macOS canvas, centered on it, which
/// leaves room around it for its shadow as every macOS app icon does.
const MACOS_SQUARE: f32 = 824.0;
/// The macOS rounded square's corners, as Apple draws them: as deep as a
/// circle of radius 185 would round them, but curving from further along
/// the sides, 1.528 times that, so the sides flow into them without a
/// visible join. Each is a quarter of a superellipse this far along the
/// sides, with this exponent.
const MACOS_CORNER: f32 = 283.0;
const MACOS_CORNER_EXPONENT: f32 = 3.26;
/// How wide Buddy is drawn on the macOS canvas: as big as fits with the
/// margin Apple's grid keeps inside the rounded square.
const MACOS_BUDDY_WIDTH: f32 = 640.0;
/// The rounded square's shadow on the macOS canvas: how far down it falls,
/// how soft it is (a Gaussian's standard deviation), and how dark.
const MACOS_SHADOW: [f32; 3] = [10.0, 10.0, 0.3];
/// The size the program's macOS window icon is drawn at, in pixels, so the
/// dock stays sharp as it magnifies it.
pub const MACOS_SIZE: u32 = 512;

/// The icon as macOS draws app icons, as `size` by `size` RGBA pixels like
/// [`rgba`]: Buddy as big as fits on a brick red rounded square with
/// Apple's smooth corners, casting a soft shadow, on the clear canvas
/// Apple's app icon grid puts it on. Buddy itself gets no shadow or
/// gradient (`docs/branding.md`).
// Drawn by the build script for macOS and `cargo xtask package`, not the
// program.
#[allow(dead_code)]
pub fn macos_rgba(size: u32) -> Vec<u8> {
    let pixels = size as usize;
    // Pixels to a unit of the canvas.
    let scale = size as f32 / MACOS_CANVAS;
    let square = fill(pixels, pixels, &[macos_square(size as f32, scale)]);
    let shadow = shadow_of(&square, pixels, MACOS_SHADOW.map(|value| value * scale));
    // Buddy's bounds centered on the canvas.
    let [left, top, width, height] = BUDDY_BOUNDS;
    let buddy_scale = scale * MACOS_BUDDY_WIDTH / width;
    let margin = [width, height].map(|side| (MACOS_CANVAS * scale - side * buddy_scale) / 2.0);
    let offset = [
        margin[0] / buddy_scale - left,
        margin[1] / buddy_scale - top,
    ];
    let buddy = buddy_grid(pixels, pixels, buddy_scale, offset, true);
    let mut out = Vec::with_capacity(pixels * pixels * 4);
    for at in 0..pixels * pixels {
        let color = std::array::from_fn::<f32, 3, _>(|channel| {
            let [brick, mark] = [BRICK[channel], MARK[channel]].map(|c| f32::from(c) / 255.0);
            brick + (mark - brick) * buddy[at]
        });
        // The rounded square over its shadow, which is black.
        let alpha = square[at] + shadow[at] * (1.0 - square[at]);
        let straight = |channel: f32| {
            if alpha > 0.0 {
                byte(channel * square[at] / alpha)
            } else {
                0
            }
        };
        out.extend(color.map(straight));
        out.push(byte(alpha));
    }
    out
}

/// The macOS rounded square, centered on a canvas `side` pixels on a side,
/// at `scale` pixels to a unit of the canvas.
fn macos_square(side: f32, scale: f32) -> Vec<[f32; 2]> {
    let start = (side - MACOS_SQUARE * scale) / 2.0;
    let end = start + MACOS_SQUARE * scale;
    let reach = MACOS_CORNER * scale;
    let (near, far) = (start + reach, end - reach);
    let power = 2.0 / MACOS_CORNER_EXPONENT;
    let quarter = steps(reach, 1.0) / 4;
    let corners = [[near, near], [far, near], [far, far], [near, far]];
    let mut outline = Vec::with_capacity(4 * (quarter + 1));
    // Each corner from where it starts to curve, going clockwise from the
    // top left, as `rounded_rect`.
    for (corner, [x, y]) in corners.into_iter().enumerate() {
        for step in 0..=quarter {
            let turns = (corner + 2) as f32 + step as f32 / quarter as f32;
            let (sin, cos) = (turns * std::f32::consts::FRAC_PI_2).sin_cos();
            outline.push([
                x + reach * cos.signum() * cos.abs().powf(power),
                y + reach * sin.signum() * sin.abs().powf(power),
            ]);
        }
    }
    turned(outline)
}

/// How dark the shadow of `coverage`, a `side` by `side` grid, is on each
/// pixel, from 0 to 1, where `[down, softness, darkness]` is how many pixels
/// it falls, its blur's standard deviation in pixels, and how dark it is
/// where it is whole.
fn shadow_of(coverage: &[f32], side: usize, [down, softness, darkness]: [f32; 3]) -> Vec<f32> {
    let down = down.round() as usize;
    let mut shadow = vec![0.0; side * side];
    shadow[down.min(side) * side..].copy_from_slice(&coverage[..(side - down.min(side)) * side]);
    // Three box blurs are close to a Gaussian blur, each a box this many
    // pixels to either side.
    let reach = (((4.0 * softness * softness + 1.0).sqrt() - 1.0) / 2.0).round() as usize;
    for _ in 0..3 {
        box_blur(&mut shadow, side, reach, 1, side);
        box_blur(&mut shadow, side, reach, side, 1);
    }
    for value in &mut shadow {
        *value *= darkness;
    }
    shadow
}

/// Blurs each line of `values`, a `side` by `side` grid, with a box `reach`
/// pixels to either side, the lines starting every `across` and their
/// pixels `along` apart. Beyond the grid is clear.
fn box_blur(values: &mut [f32], side: usize, reach: usize, along: usize, across: usize) {
    if reach == 0 {
        return;
    }
    let width = (2 * reach + 1) as f32;
    let mut line = vec![0.0; side];
    for start in (0..side).map(|line| line * across) {
        for (index, value) in line.iter_mut().enumerate() {
            *value = values[start + index * along];
        }
        let mut sum: f32 = line[..reach.min(side)].iter().sum();
        for index in 0..side {
            if index + reach < side {
                sum += line[index + reach];
            }
            values[start + index * along] = sum / width;
            if index >= reach {
                sum -= line[index - reach];
            }
        }
    }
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
    let [left, top, width, height] = BUDDY_BOUNDS;
    let columns = (width * scale).ceil() as usize;
    let rows = (height * scale).ceil() as usize;
    let coverage = buddy_grid(columns, rows, scale, [-left, -top], cutouts);
    (columns, rows, coverage.into_iter().map(byte).collect())
}

/// How many of [`BUDDY`]'s shapes, from the first, are its handle and feet.
const HANDLE_AND_FEET: usize = 3;
/// Which of [`BUDDY`]'s shapes are its eyes and smile.
const FACE: std::ops::Range<usize> = 10..13;

/// Buddy in the two parts of the two color logo files, drawn as
/// [`buddy_coverage`] draws it: its handle, feet, and face, and the box,
/// with its screen, buttons, and gaps cut out, which goes over them.
pub fn buddy_parts_coverage(scale: f32) -> (usize, usize, [Vec<u8>; 2]) {
    let [left, top, width, height] = BUDDY_BOUNDS;
    let columns = (width * scale).ceil() as usize;
    let rows = (height * scale).ceil() as usize;
    let parts = [true, false].map(|details| {
        let shapes = BUDDY
            .iter()
            .enumerate()
            .filter(|(i, _)| details == (*i < HANDLE_AND_FEET || FACE.contains(i)));
        let layers = layers(shapes.map(|(_, shape)| shape), scale);
        cut_out(columns, rows, scale, [-left, -top], layers)
            .into_iter()
            .map(byte)
            .collect()
    });
    (columns, rows, parts)
}

/// How much of each pixel of a `columns` by `rows` grid Buddy covers, from 0
/// to 1, drawn at `scale` pixels to a unit of its drawing after a move by
/// `offset` units, as [`placed`] places it, and with or without `cutouts`
/// as [`buddy_coverage`] draws it.
fn buddy_grid(
    columns: usize,
    rows: usize,
    scale: f32,
    offset: [f32; 2],
    cutouts: bool,
) -> Vec<f32> {
    let layers = layers(&BUDDY, scale);
    if cutouts {
        return cut_out(columns, rows, scale, offset, layers);
    }
    let marks: Vec<Vec<[f32; 2]>> = layers
        .into_iter()
        .filter(|(_, paint)| *paint == Paint::Mark)
        .flat_map(|(outlines, _)| placed(outlines, offset, scale))
        .collect();
    fill(columns, rows, &marks)
}

/// How much of each pixel `layers` cover, placed as [`buddy_grid`] places
/// them, with those painted as the background cut out of those before them.
fn cut_out(
    columns: usize,
    rows: usize,
    scale: f32,
    offset: [f32; 2],
    layers: Vec<Layer>,
) -> Vec<f32> {
    let mut coverage = vec![0.0; columns * rows];
    for (outlines, paint) in layers {
        let value = match paint {
            Paint::Mark => 1.0,
            Paint::Brick => 0.0,
        };
        let outlines = placed(outlines, offset, scale);
        paint_coverage(columns, rows, &outlines, |at, covered| {
            coverage[at] += (value - coverage[at]) * covered;
        });
    }
    coverage
}

/// Shapes painted alike, as outlines.
type Layer = (Vec<Vec<[f32; 2]>>, Paint);

/// The `shapes` of Buddy in the order they are painted, as outlines in the units
/// of its drawing (`Shape::outlines`), each run of shapes painted alike
/// filled at once, so where they meet leaves no seam between them.
fn layers<'a>(shapes: impl IntoIterator<Item = &'a (Shape, Paint)>, scale: f32) -> Vec<Layer> {
    let mut layers: Vec<Layer> = Vec::new();
    for (shape, paint) in shapes {
        match layers.last_mut() {
            Some((outlines, last)) if last == paint => outlines.extend(shape.outlines(scale)),
            _ => layers.push((shape.outlines(scale), *paint)),
        }
    }
    layers
}

/// A share from 0 to 1 as a byte from 0 to 255.
pub fn byte(share: f32) -> u8 {
    (share.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// How much of each pixel of a `width` by `height` grid `outlines` cover,
/// from 0 to 1, row by row from the top, their points being in pixels. A
/// point is covered where the outlines wind around it, as fonts fill their
/// glyphs: outlines turned the same way cover their union, and one turned
/// the other way inside another cuts a hole in it.
///
/// Each edge adds the area it closes off to the pixels it passes, and the
/// sum of what the pixels up to one have is how much it is covered, as
/// `font-rs` fills glyphs. Nothing is sampled, so edges are smoothed by the
/// exact part of each pixel they cover.
pub fn fill(width: usize, height: usize, outlines: &[Vec<[f32; 2]>]) -> Vec<f32> {
    // Two more, as an edge on the right side of the grid adds to the pixel
    // after it, which the sum passes before the next row.
    let mut area = vec![0.0; width * height + 2];
    for outline in outlines {
        let next = outline.iter().cycle().skip(1);
        for (&a, &b) in outline.iter().zip(next) {
            for [a, b] in within_sides(a, b, width as f32) {
                add_edge(&mut area, width, height, a, b);
            }
        }
    }
    area.truncate(width * height);
    let mut winding = 0.0f32;
    for value in &mut area {
        winding += *value;
        *value = winding.abs().min(1.0);
    }
    area
}

/// The edge from `a` to `b`, cut where it crosses the left and right sides
/// of a grid `width` wide, with the parts beyond them moved onto them. A
/// part beyond a side covers the pixels beside it as it did, whole.
fn within_sides(a: [f32; 2], b: [f32; 2], width: f32) -> Vec<[[f32; 2]; 2]> {
    let mut cuts = vec![0.0, 1.0];
    for side in [0.0, width] {
        let t = (side - a[0]) / (b[0] - a[0]);
        if t > 0.0 && t < 1.0 {
            cuts.push(t);
        }
    }
    cuts.sort_by(f32::total_cmp);
    let at = |t: f32| {
        let x = a[0] + (b[0] - a[0]) * t;
        [x.clamp(0.0, width), a[1] + (b[1] - a[1]) * t]
    };
    cuts.windows(2).map(|t| [at(t[0]), at(t[1])]).collect()
}

/// Adds to `area`, a grid `width` by `height` with two more after it, what
/// the edge from `a` to `b` adds to the winding of each pixel it passes,
/// and takes it away again from the pixel after it on each row. The edge
/// is within the grid's sides.
fn add_edge(area: &mut [f32], width: usize, height: usize, a: [f32; 2], b: [f32; 2]) {
    if a[1] == b[1] {
        return;
    }
    let (direction, top, bottom) = if a[1] < b[1] {
        (1.0, a, b)
    } else {
        (-1.0, b, a)
    };
    let slope = (bottom[0] - top[0]) / (bottom[1] - top[1]);
    let limit = width as f32;
    let first = top[1].max(0.0);
    let mut x = (top[0] + (first - top[1]) * slope).clamp(0.0, limit);
    let end = (bottom[1].ceil().max(0.0) as usize).min(height);
    for row in first as usize..end {
        let start = row * width;
        // How far down the row the edge goes, and where it leaves it.
        let dy = ((row + 1) as f32).min(bottom[1]) - (row as f32).max(top[1]);
        let next = (x + slope * dy).clamp(0.0, limit);
        let d = dy * direction;
        let (x0, x1) = if x < next { (x, next) } else { (next, x) };
        let (left, right) = (x0.floor(), x1.ceil());
        let (first_column, end_column) = (left as usize, right as usize);
        if end_column <= first_column + 1 {
            // Within one pixel: the share of it right of where the edge is
            // on average.
            let beyond = f32::midpoint(x, next) - left;
            area[start + first_column] += d - d * beyond;
            area[start + first_column + 1] += d * beyond;
        } else {
            // Across several: the triangles the edge cuts off the first and
            // last pixels, and as much of each pixel between as the edge
            // goes down across it.
            let per_column = (x1 - x0).recip();
            let into_first = x0 - left;
            let first_share = 0.5 * per_column * (1.0 - into_first) * (1.0 - into_first);
            let into_last = x1 - right + 1.0;
            let last_share = 0.5 * per_column * into_last * into_last;
            area[start + first_column] += d * first_share;
            if end_column == first_column + 2 {
                area[start + first_column + 1] += d * (1.0 - first_share - last_share);
            } else {
                let second = per_column * (1.5 - into_first);
                area[start + first_column + 1] += d * (second - first_share);
                for column in first_column + 2..end_column - 1 {
                    area[start + column] += d * per_column;
                }
                let before_last = second + (end_column - first_column - 3) as f32 * per_column;
                area[start + end_column - 1] += d * (1.0 - before_last - last_share);
            }
            area[start + end_column] += d * last_share;
        }
        x = next;
    }
}

/// Calls `each` with the index of every pixel of a `width` by `height` grid
/// that `outlines` cover, row by row from the top, and how much they cover
/// it, as [`fill`] gives it. Only the pixels around the outlines are
/// filled, so a small shape on a large grid takes little time.
pub fn paint_coverage(
    width: usize,
    height: usize,
    outlines: &[Vec<[f32; 2]>],
    mut each: impl FnMut(usize, f32),
) {
    let (mut min, mut max) = ([f32::MAX; 2], [f32::MIN; 2]);
    for &[x, y] in outlines.iter().flatten() {
        min = [min[0].min(x), min[1].min(y)];
        max = [max[0].max(x), max[1].max(y)];
    }
    let within = |value: f32, size: usize| (value.max(0.0) as usize).min(size);
    let (left, top) = (
        within(min[0].floor(), width),
        within(min[1].floor(), height),
    );
    let (right, bottom) = (within(max[0].ceil(), width), within(max[1].ceil(), height));
    if right <= left || bottom <= top {
        return;
    }
    let columns = right - left;
    let moved = placed(outlines.to_vec(), [-(left as f32), -(top as f32)], 1.0);
    let coverage = fill(columns, bottom - top, &moved);
    for (row, line) in (top..).zip(coverage.chunks(columns)) {
        for (column, &covered) in (left..).zip(line) {
            if covered > 0.0 {
                each(row * width + column, covered);
            }
        }
    }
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
                                d += &format!("Q{} {}", point(control), point(to));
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
    fn draws_buddy_in_the_two_parts_of_the_two_color_logo() {
        let (width, _, [details, front]) = buddy_parts_coverage(1.0);
        let at = |part: &[u8], x: usize, y: usize| {
            let [left, top, ..] = BUDDY_BOUNDS;
            part[(y - top as usize) * width + x - left as usize]
        };
        // The handle, a foot, and an eye are details; the front is the box.
        for (x, y) in [(140, 50), (80, 222), (86, 142)] {
            assert_eq!((at(&details, x, y), at(&front, x, y)), (255, 0));
        }
        assert_eq!((at(&details, 50, 150), at(&front, 50, 150)), (0, 255));
        // The screen, a button, and a gap show what is behind.
        for (x, y) in [(107, 125), (178, 136), (196, 160)] {
            assert_eq!((at(&details, x, y), at(&front, x, y)), (0, 0));
        }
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

    /// Whether each of `coverage` is close to what is `expected`.
    fn assert_near(coverage: &[f32], expected: &[f32]) {
        let near = coverage
            .iter()
            .zip(expected)
            .all(|(c, e)| (c - e).abs() < 1e-5);
        assert!(near && coverage.len() == expected.len(), "{coverage:?}");
    }

    #[test]
    fn fills_where_outlines_wind_around() {
        let square = |[x, y]: [f32; 2], size: f32| {
            vec![[x, y], [x + size, y], [x + size, y + size], [x, y + size]]
        };
        // Two squares turned the same way cover their union once.
        let union = [square([0.0, 0.0], 2.0), square([1.0, 0.0], 2.0)];
        assert_near(&fill(4, 1, &union), &[1.0, 1.0, 1.0, 0.0]);
        // Turned the other way inside another, one cuts a hole.
        let mut hole = square([1.0, 0.0], 1.0);
        hole.reverse();
        assert_near(
            &fill(3, 1, &[square([0.0, 0.0], 3.0), hole]),
            &[1.0, 0.0, 1.0],
        );
        // Edges across pixels cover the parts of them inside.
        assert_near(&fill(2, 1, &[square([0.5, 0.0], 1.0)]), &[0.5, 0.5]);
        let wide = vec![[0.5, 0.0], [2.25, 0.0], [2.25, 1.0], [0.5, 1.0]];
        assert_near(&fill(4, 1, &[wide]), &[0.5, 1.0, 0.25, 0.0]);
        assert_near(&fill(2, 1, &[square([-2.0, -1.0], 9.0)]), &[1.0, 1.0]);
        let lower_part = vec![[0.0, 0.6], [3.0, 0.6], [3.0, 3.0], [0.0, 3.0]];
        assert_near(&fill(3, 2, &[lower_part]), &[0.4, 0.4, 0.4, 1.0, 1.0, 1.0]);
    }
}
