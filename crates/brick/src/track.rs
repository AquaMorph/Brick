//! Following a point of the picture from one frame to the next (AT35): the
//! patch of picture around the point in one frame is looked for in the
//! next, near where it was, by normalized cross correlation, first in small
//! copies of both frames so a point that moved far is still found, then in
//! larger ones to place it to a fraction of a pixel.
//!
//! Where the picture around the point is plain, a larger patch is taken, so
//! there is more to find it by. A point found is looked for again, back in
//! the first frame from where it was found, and counts only when that leads
//! back to where it started, so a patch that fits more than one place, or a
//! place it does not belong, is not mistaken for the point.
//!
//! An object smaller than the patches of the small copies is lost in them
//! among what does not move around it, so the point is also looked for at
//! full size around where it was. Frames the camera gave more detail than
//! the full copy keeps have a copy at twice its width too, where the point
//! is placed last, by a patch small enough for a small object.
//!
//! A point not found as it looked is looked for as it would look turned or
//! grown, for an object that turned or came nearer between the frames.
//!
//! Frames are compared in gray at one width whatever size they come in, so
//! a live view frame and a frame's live view image (P14) line up.

use std::path::Path;

use image::{GrayImage, imageops};

/// The width frames are compared at, in pixels.
pub const WORK_WIDTH: u32 = 640;

/// The width of the detail copy of a frame wider than `WORK_WIDTH`.
const DETAIL_WIDTH: u32 = 2 * WORK_WIDTH;

/// How alike the patch and where it is found must be, from -1 to 1, for the
/// point to count as found. Below it the point is lost.
pub const MIN_SCORE: f32 = 0.6;

/// How far, in pixels of the full copy, looking for a point found back in
/// the frame it came from may land from where it started, for it to count.
const MAX_ROUND_TRIP: f32 = 1.5;

/// How far, in shades of gray from 0 to 255, a patch's pixels must differ
/// from its average on the whole for it to be found by.
const MIN_DEVIATION: f32 = 2.0;

/// How steep, in shades of gray a pixel, the picture in a patch must be on
/// the whole in the direction it is least steep, for the patch to pin the
/// point down every way rather than only across an edge. Above the noise of
/// a camera's picture at `WORK_WIDTH`.
const MIN_CORNER: f32 = 2.0;

/// How many smaller copies of a frame are kept, each half the size of the
/// one before.
const LEVELS: usize = 3;

/// How far the patch reaches from the point, in pixels of each copy,
/// smallest copy first, for each size of patch, smallest first. The
/// smallest copy's patch reaches farthest, in pixels of the full frame, to
/// find the point roughly; the largest copy's reaches least, so what moves
/// around the point matters least. A larger size is taken only where the
/// smaller ones are too plain.
const PATCH_RADII: [[i32; LEVELS]; 3] = [[6, 8, 10], [9, 12, 15], [13, 17, 22]];

/// How far from where it was the point is looked for in the smallest copy,
/// in its pixels: a quarter of the full frame's, so an eighth of its width
/// either way.
const NEAR_RADIUS: i32 = 20;

/// How far a point lost is looked for in the smallest copy: most of the
/// frame, as whatever hid it may have been there a while.
const FAR_RADIUS: i32 = 48;

/// How far the larger copies look around where the smaller one found it.
const REFINE_RADIUS: i32 = 3;

/// How far, in pixels of the full copy, the point is also looked for at
/// full size around where it was, for an object smaller than the patches
/// of the smaller copies.
const LOCAL_RADIUS: i32 = 24;

/// How many of the sizes of patch, smallest first, the detail copy places a
/// point by: only small ones, as it is there for small objects.
const DETAIL_SIZES: usize = 2;

/// How far, in pixels of the detail copy, it looks around where the full
/// copy found the point, and around where the point was.
const DETAIL_REFINE: i32 = 6;
const DETAIL_LOCAL: i32 = 32;

/// How much less alike, from -1 to 1, the place the detail copy finds near
/// where the full copy found the point may be than one it finds elsewhere
/// near where the point was, and still be taken.
const DETAIL_PREFERENCE: f32 = 0.03;

/// How far, in pixels of the full copy, the patch of a frame the point was
/// placed on is looked for around where the point was followed to.
const KEY_RADIUS: i32 = 4;

/// The turns, in degrees, and growths a point not found as it looked is
/// looked for with, each covering those about halfway to the next: a patch
/// as it looked is still found turned by about 15 degrees or grown by about
/// 15 percent.
const TURNS: [f32; 9] = [-45.0, -30.0, -20.0, -10.0, 0.0, 10.0, 20.0, 30.0, 45.0];
const GROWTHS: [f32; 5] = [0.8, 0.9, 1.0, 1.12, 1.25];

/// How many of the turns and growths that fit best in the smallest copies
/// are looked for through every copy.
const TURNS_TRIED: usize = 3;

/// How alike, from -1 to 1, a point found as it looked must be to be taken
/// without also looking for it turned or grown: a turned patch is still
/// found, roughly, as it looked, but less alike and placed less exactly.
const UNTURNED_SCORE: f32 = 0.9;

/// How much more alike, from -1 to 1, a point found turned or grown must be
/// than as it looked to be taken instead.
const TURNED_PREFERENCE: f32 = 0.02;

/// A frame in gray, as floats.
#[derive(Debug, Clone)]
struct Gray {
    width: usize,
    height: usize,
    pixels: Vec<f32>,
}

impl Gray {
    fn from_image(image: &GrayImage) -> Gray {
        Gray {
            width: image.width() as usize,
            height: image.height() as usize,
            pixels: image.pixels().map(|p| f32::from(p.0[0])).collect(),
        }
    }

    fn at(&self, x: i32, y: i32) -> f32 {
        self.pixels[y as usize * self.width + x as usize]
    }

    /// The picture at (`x`, `y`), between pixels, from the four around it.
    /// The four must be inside.
    fn sample(&self, x: f32, y: f32) -> f32 {
        let (left, top) = (x.floor(), y.floor());
        let (fx, fy) = (x - left, y - top);
        let (left, top) = (left as i32, top as i32);
        let above = self.at(left, top) * (1.0 - fx) + self.at(left + 1, top) * fx;
        let below = self.at(left, top + 1) * (1.0 - fx) + self.at(left + 1, top + 1) * fx;
        above * (1.0 - fy) + below * fy
    }

    /// Half the size, each pixel the average of four.
    fn half(&self) -> Gray {
        let (width, height) = ((self.width / 2).max(1), (self.height / 2).max(1));
        let mut pixels = Vec::with_capacity(width * height);
        for y in 0..height {
            for x in 0..width {
                let (x0, y0) = (2 * x, 2 * y);
                let (x1, y1) = ((x0 + 1).min(self.width - 1), (y0 + 1).min(self.height - 1));
                let sum = self.pixels[y0 * self.width + x0]
                    + self.pixels[y0 * self.width + x1]
                    + self.pixels[y1 * self.width + x0]
                    + self.pixels[y1 * self.width + x1];
                pixels.push(sum / 4.0);
            }
        }
        Gray {
            width,
            height,
            pixels,
        }
    }

    /// Whether a patch `radius` around (`x`, `y`) is all inside.
    fn holds(&self, x: i32, y: i32, radius: i32) -> bool {
        x - radius >= 0
            && y - radius >= 0
            && x + radius < self.width as i32
            && y + radius < self.height as i32
    }

    /// Where `point`, from 0 to 1, is in pixels, whole pixels being their
    /// centers.
    fn to_pixels(&self, point: [f32; 2]) -> [f32; 2] {
        [
            point[0] * self.width as f32 - 0.5,
            point[1] * self.height as f32 - 0.5,
        ]
    }

    /// Where a place in pixels is from 0 to 1.
    fn to_point(&self, at: [f32; 2]) -> [f32; 2] {
        [
            (at[0] + 0.5) / self.width as f32,
            (at[1] + 0.5) / self.height as f32,
        ]
    }

    /// The pixel nearest `point`, from 0 to 1, and how far the point is
    /// from its center.
    fn nearest(&self, point: [f32; 2]) -> ((i32, i32), [f32; 2]) {
        let [x, y] = self.to_pixels(point);
        let (px, py) = (x.round(), y.round());
        ((px as i32, py as i32), [x - px, y - py])
    }

    /// How much there is to find the patch `radius` around (`x`, `y`) by:
    /// how far its pixels are from their average on the whole, and how
    /// steep the picture in it is on the whole in the direction it is least
    /// steep, both in shades of gray. Nothing where it reaches outside.
    fn detail(&self, x: i32, y: i32, radius: i32) -> Option<(f32, f32)> {
        if !self.holds(x, y, radius) {
            return None;
        }
        let (mut sum, mut squares) = (0.0f32, 0.0f32);
        let (mut xx, mut yy, mut xy) = (0.0f32, 0.0f32, 0.0f32);
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                let (px, py) = (x + dx, y + dy);
                let v = self.at(px, py);
                sum += v;
                squares += v * v;
                if dx.abs() < radius && dy.abs() < radius {
                    let gx = (self.at(px + 1, py) - self.at(px - 1, py)) / 2.0;
                    let gy = (self.at(px, py + 1) - self.at(px, py - 1)) / 2.0;
                    xx += gx * gx;
                    yy += gy * gy;
                    xy += gx * gy;
                }
            }
        }
        let count = ((2 * radius + 1) * (2 * radius + 1)) as f32;
        let inner = ((2 * radius - 1) * (2 * radius - 1)) as f32;
        let deviation = ((squares - sum * sum / count) / count).max(0.0).sqrt();
        // The smaller eigenvalue of the structure tensor: the steepness in
        // the direction the patch is least steep, squared.
        let (a, c, b) = (xx / inner, yy / inner, xy / inner);
        let least = (a + c) / 2.0 - ((a - c) * (a - c) / 4.0 + b * b).sqrt();
        Some((deviation, least.max(0.0).sqrt()))
    }
}

/// A frame ready to be compared: in gray at `WORK_WIDTH`, with its smaller
/// copies, and its detail copy when it is wider.
#[derive(Debug, Clone)]
pub struct Pyramid {
    /// The full frame first.
    levels: Vec<Gray>,
    /// The frame at `DETAIL_WIDTH`, for a frame wider than `WORK_WIDTH`.
    detail: Option<Gray>,
}

impl Pyramid {
    /// From a frame's pixels, four bytes each.
    pub fn from_rgba(width: u32, height: u32, rgba: &[u8]) -> Option<Pyramid> {
        if width == 0 || height == 0 || rgba.len() < (width * height * 4) as usize {
            return None;
        }
        let gray = GrayImage::from_fn(width, height, |x, y| {
            let i = ((y * width + x) * 4) as usize;
            let [r, g, b] = [rgba[i], rgba[i + 1], rgba[i + 2]].map(f32::from);
            image::Luma([(0.299 * r + 0.587 * g + 0.114 * b).round() as u8])
        });
        Some(Pyramid::from_gray(&gray))
    }

    /// Reads an image file.
    pub fn load(path: &Path) -> Result<Pyramid, String> {
        let image = image::open(path).map_err(|e| e.to_string())?;
        Ok(Pyramid::from_gray(&image.to_luma8()))
    }

    fn from_gray(image: &GrayImage) -> Pyramid {
        let width = image.width().max(1);
        let sized = |to: u32| {
            let height = ((f64::from(to) * f64::from(image.height()) / f64::from(width)).round()
                as u32)
                .max(1);
            let sized = if width > to {
                imageops::thumbnail(image, to, height)
            } else {
                imageops::resize(image, to, height, imageops::FilterType::Triangle)
            };
            Gray::from_image(&sized)
        };
        let mut levels = vec![sized(WORK_WIDTH)];
        for _ in 1..LEVELS {
            let next = levels[levels.len() - 1].half();
            levels.push(next);
        }
        let detail = (width > WORK_WIDTH).then(|| sized(DETAIL_WIDTH));
        Pyramid { levels, detail }
    }

    /// How far apart two points are, in pixels of the full copy.
    fn pixels_apart(&self, a: [f32; 2], b: [f32; 2]) -> f32 {
        let full = &self.levels[0];
        let dx = (a[0] - b[0]) * full.width as f32;
        let dy = (a[1] - b[1]) * full.height as f32;
        dx.hypot(dy)
    }
}

/// How far from where it was a point is looked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Reach {
    /// Near where it was, as for a point found on the frame before.
    Near,
    /// Across most of the frame, as for a point lost a while.
    Far,
}

impl Reach {
    /// How far, in pixels of the smallest copy.
    fn radius(self) -> i32 {
        match self {
            Reach::Near => NEAR_RADIUS,
            Reach::Far => FAR_RADIUS,
        }
    }
}

/// Where a point was found, how alike the picture around it is to the
/// picture around where it was, from -1 to 1, how far, in pixels of the
/// full copy, looking for it back landed from where it started, and how
/// far the picture around it turned, in degrees, and grew between the
/// frames to be found, as far as that is known.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Found {
    pub point: [f32; 2],
    pub score: f32,
    pub round_trip: f32,
    pub turn: f32,
    pub growth: f32,
}

impl Found {
    /// Whether it is alike enough (`MIN_SCORE`) and leads back to where it
    /// started (`MAX_ROUND_TRIP`), to count.
    pub fn sure(&self) -> bool {
        self.score >= MIN_SCORE && self.round_trip <= MAX_ROUND_TRIP
    }
}

/// How well a point of a frame can be followed, for picking one (AT35).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quality {
    /// The picture around it pins it down every way, as at a corner or a
    /// mark.
    Good,
    /// There is little around it to find it by, or only an edge it may
    /// slide along.
    Weak,
    /// Nothing around it to find it by, or it is too near the edge of the
    /// frame.
    Plain,
}

/// A patch of a frame, with what normalized cross correlation needs of it.
struct Patch {
    radius: i32,
    /// Each pixel less the patch's mean.
    values: Vec<f32>,
    /// The square root of the sum of the squares of `values`.
    norm: f32,
}

impl Patch {
    fn take(gray: &Gray, x: i32, y: i32, radius: i32) -> Option<Patch> {
        if !gray.holds(x, y, radius) {
            return None;
        }
        let mut values = Vec::with_capacity(((2 * radius + 1) * (2 * radius + 1)) as usize);
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                values.push(gray.at(x + dx, y + dy));
            }
        }
        Patch::from_values(radius, values)
    }

    /// The patch of `gray` `radius` around the place `center`, in its
    /// pixels, as it would look turned by `turn` degrees and grown by
    /// `growth` about it.
    fn turned(gray: &Gray, center: [f32; 2], radius: i32, turn: f32, growth: f32) -> Option<Patch> {
        // Every pixel it reads from is inside, with the one beside it.
        let reach = radius as f32 * std::f32::consts::SQRT_2 / growth + 1.0;
        let inside = |at: f32, size: usize| at - reach >= 0.0 && at + reach <= size as f32 - 2.0;
        if !inside(center[0], gray.width) || !inside(center[1], gray.height) {
            return None;
        }
        let (sin, cos) = turn.to_radians().sin_cos();
        let mut values = Vec::with_capacity(((2 * radius + 1) * (2 * radius + 1)) as usize);
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                // Where this pixel of it was before it turned and grew.
                let (fx, fy) = (dx as f32, dy as f32);
                let x = (cos * fx + sin * fy) / growth;
                let y = (-sin * fx + cos * fy) / growth;
                values.push(gray.sample(center[0] + x, center[1] + y));
            }
        }
        Patch::from_values(radius, values)
    }

    /// The patch of these values, row by row, unless it is too plain to be
    /// found by.
    fn from_values(radius: i32, mut values: Vec<f32>) -> Option<Patch> {
        let mean = values.iter().sum::<f32>() / values.len() as f32;
        for v in &mut values {
            *v -= mean;
        }
        let norm = values.iter().map(|v| v * v).sum::<f32>().sqrt();
        // A patch all of one shade has nothing to be found by.
        let deviation = norm / (values.len() as f32).sqrt();
        (deviation >= MIN_DEVIATION).then_some(Patch {
            radius,
            values,
            norm,
        })
    }

    /// How alike the patch is to the picture around (`x`, `y`) of `gray`,
    /// from -1 to 1, or nothing where the patch would reach outside it.
    fn score(&self, gray: &Gray, x: i32, y: i32) -> Option<f32> {
        let r = self.radius;
        if !gray.holds(x, y, r) {
            return None;
        }
        let side = (2 * r + 1) as usize;
        let count = (side * side) as f32;
        let (mut sum, mut squares, mut cross) = (0.0f32, 0.0f32, 0.0f32);
        for (row, dy) in (-r..=r).enumerate() {
            let start = (y + dy) as usize * gray.width + (x - r) as usize;
            let line = &gray.pixels[start..start + side];
            let patch = &self.values[row * side..(row + 1) * side];
            for (v, p) in line.iter().zip(patch) {
                sum += v;
                squares += v * v;
                cross += v * p;
            }
        }
        // The patch's values sum to nothing, so the window's mean drops out
        // of the cross term.
        let variance = squares - sum * sum / count;
        if variance <= f32::EPSILON {
            return Some(0.0);
        }
        Some(cross / (self.norm * variance.sqrt()))
    }

    /// The best place for the patch within `radius` of (`x`, `y`) in
    /// `gray`, and its score.
    fn best(&self, gray: &Gray, x: i32, y: i32, radius: i32) -> Option<((i32, i32), f32)> {
        let mut best: Option<((i32, i32), f32)> = None;
        for cy in y - radius..=y + radius {
            for cx in x - radius..=x + radius {
                if let Some(score) = self.score(gray, cx, cy)
                    && best.is_none_or(|(_, b)| score > b)
                {
                    best = Some(((cx, cy), score));
                }
            }
        }
        best
    }

    /// How far, to a fraction of a pixel, the best place for the patch at
    /// (`x`, `y`) with `score` is from that pixel, from the scores beside
    /// it.
    fn subpixel(&self, gray: &Gray, x: i32, y: i32, score: f32) -> [f32; 2] {
        let offset = |before: Option<f32>, after: Option<f32>| match (before, after) {
            (Some(a), Some(b)) => {
                let bend = a - 2.0 * score + b;
                if bend < -f32::EPSILON {
                    ((a - b) / (2.0 * bend)).clamp(-0.5, 0.5)
                } else {
                    0.0
                }
            }
            _ => 0.0,
        };
        [
            offset(self.score(gray, x - 1, y), self.score(gray, x + 1, y)),
            offset(self.score(gray, x, y - 1), self.score(gray, x, y + 1)),
        ]
    }

    /// Where the patch fits best around the pixel (`x`, `y`) of `gray`,
    /// to a small fraction of a pixel, from `start`, a fraction of a pixel
    /// off it: Gauss-Newton steps on the difference between the patch and
    /// the picture under it, allowing for the picture having turned lighter
    /// or darker or of more or less contrast. Steadier than `subpixel`
    /// alone, which leans toward whole pixels, and so drifts when a point
    /// creeps a fraction of a pixel each frame. Gives back `start` where
    /// the steps lead nowhere.
    fn polish(&self, gray: &Gray, x: i32, y: i32, start: [f32; 2]) -> [f32; 2] {
        /// The most steps taken.
        const STEPS: usize = 8;
        /// How far it may move from `start`, in pixels.
        const REACH: f32 = 1.0;
        let r = self.radius;
        // Room for the patch moved a pixel either way, and the steepness
        // around it.
        let margin = r + REACH as i32 + 2;
        if !gray.holds(x, y, margin) {
            return start;
        }
        let side = (2 * r + 1) as usize;
        let mut at = start;
        // How much lighter and of more contrast the picture is than the
        // patch: its gain and its offset.
        let (mut gain, mut offset) = (1.0f64, 0.0f64);
        for step in 0..STEPS {
            let mut normal = [[0.0f64; 4]; 4];
            let mut rhs = [0.0f64; 4];
            let (mut sum, mut cross) = (0.0f64, 0.0f64);
            for (k, value) in self.values.iter().enumerate() {
                let (dx, dy) = ((k % side) as i32 - r, (k / side) as i32 - r);
                let px = (x + dx) as f32 + at[0];
                let py = (y + dy) as f32 + at[1];
                let v = f64::from(gray.sample(px, py));
                let t = f64::from(*value);
                if step == 0 {
                    sum += v;
                    cross += v * t;
                    continue;
                }
                let gx = f64::from(gray.sample(px + 1.0, py) - gray.sample(px - 1.0, py)) / 2.0;
                let gy = f64::from(gray.sample(px, py + 1.0) - gray.sample(px, py - 1.0)) / 2.0;
                let row = [gx, gy, -t, -1.0];
                let miss = v - (gain * t + offset);
                for i in 0..4 {
                    rhs[i] -= row[i] * miss;
                    for j in 0..4 {
                        normal[i][j] += row[i] * row[j];
                    }
                }
            }
            if step == 0 {
                // The gain and offset that fit best where it starts. The
                // patch's values sum to nothing.
                let norm = f64::from(self.norm);
                gain = cross / (norm * norm).max(f64::EPSILON);
                offset = sum / self.values.len() as f64;
                continue;
            }
            let Some(change) = solve(normal, rhs) else {
                return start;
            };
            at = [at[0] + change[0] as f32, at[1] + change[1] as f32];
            gain += change[2];
            offset += change[3];
            if (at[0] - start[0]).abs() > REACH || (at[1] - start[1]).abs() > REACH {
                return start;
            }
            if change[0].abs() < 1e-3 && change[1].abs() < 1e-3 {
                break;
            }
        }
        at
    }
}

/// The solution of four linear equations, `matrix` times it being `rhs`,
/// by Gaussian elimination, or nothing when they have none.
fn solve(mut matrix: [[f64; 4]; 4], mut rhs: [f64; 4]) -> Option<[f64; 4]> {
    for column in 0..4 {
        let pivot = (column..4).max_by(|a, b| {
            matrix[*a][column]
                .abs()
                .total_cmp(&matrix[*b][column].abs())
        })?;
        if matrix[pivot][column].abs() < 1e-9 {
            return None;
        }
        matrix.swap(column, pivot);
        rhs.swap(column, pivot);
        for row in column + 1..4 {
            let factor = matrix[row][column] / matrix[column][column];
            for k in column..4 {
                matrix[row][k] -= factor * matrix[column][k];
            }
            rhs[row] -= factor * rhs[column];
        }
    }
    let mut solution = [0.0; 4];
    for row in (0..4).rev() {
        let known: f64 = (row + 1..4).map(|k| matrix[row][k] * solution[k]).sum();
        solution[row] = (rhs[row] - known) / matrix[row][row];
    }
    Some(solution)
}

/// Which size of patch, as an index of `PATCH_RADII` below `sizes`, a point
/// at (`x`, `y`) of `gray`, the full or detail copy, is followed by, and
/// how well: the smallest that pins it down every way, or else the one that
/// comes nearest to.
fn size_at(gray: &Gray, x: i32, y: i32, sizes: usize) -> Option<(usize, Quality)> {
    let mut fallback: Option<(usize, f32)> = None;
    for (size, radii) in PATCH_RADII.iter().enumerate().take(sizes) {
        let Some((deviation, corner)) = gray.detail(x, y, radii[LEVELS - 1]) else {
            // Larger patches reach farther outside.
            break;
        };
        if deviation < MIN_DEVIATION {
            continue;
        }
        if corner >= MIN_CORNER {
            return Some((size, Quality::Good));
        }
        if fallback.is_none_or(|(_, best)| corner > best) {
            fallback = Some((size, corner));
        }
    }
    fallback.map(|(size, _)| (size, Quality::Weak))
}

/// The best place within `radius` of `near`, from 0 to 1, in `gray` for a
/// patch whose center is `offset` off the point, and its score.
fn locate(
    patch: &Patch,
    offset: [f32; 2],
    gray: &Gray,
    near: [f32; 2],
    radius: i32,
) -> Option<((i32, i32), f32)> {
    let [x, y] = gray.to_pixels(near);
    let (cx, cy) = (
        (x - offset[0]).round() as i32,
        (y - offset[1]).round() as i32,
    );
    patch.best(gray, cx, cy, radius)
}

/// Where the point is, from 0 to 1, for a patch whose center is `offset`
/// off it and fits best at the pixel `at` of `gray` with `score`, to a
/// fraction of a pixel.
fn place(patch: &Patch, offset: [f32; 2], gray: &Gray, at: (i32, i32), score: f32) -> [f32; 2] {
    let (x, y) = at;
    let rough = patch.subpixel(gray, x, y, score);
    let [dx, dy] = patch.polish(gray, x, y, rough);
    gray.to_point([x as f32 + dx + offset[0], y as f32 + dy + offset[1]])
}

/// The better of two places a patch was found, the first unless the second
/// is more alike by `margin`.
fn better(
    first: Option<((i32, i32), f32)>,
    second: Option<((i32, i32), f32)>,
    margin: f32,
) -> Option<((i32, i32), f32)> {
    match (first, second) {
        (Some(a), Some(b)) => Some(if b.1 > a.1 + margin { b } else { a }),
        (a, b) => a.or(b),
    }
}

/// The sizes of patch a template is taken in: in the full copy and the
/// smaller ones, and in the detail copy, as indexes of `PATCH_RADII`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Sizes {
    full: Option<usize>,
    detail: Option<usize>,
}

/// The picture around a point, in each copy of a frame.
struct Template {
    sizes: Sizes,
    /// For each copy, the full one first, the patch around the point and
    /// how far the point is from the patch's center, in that copy's pixels.
    /// Nothing for a copy where the patch reaches outside or is plain.
    levels: [Option<(Patch, [f32; 2])>; LEVELS],
    /// The same in the detail copy, where the frame has one with detail
    /// enough around the point.
    detail: Option<(Patch, [f32; 2])>,
}

impl Template {
    /// The picture around `point` of `from`, in the sizes of patch that suit
    /// it.
    fn take(from: &Pyramid, point: [f32; 2]) -> Option<Template> {
        let ((x, y), _) = from.levels[0].nearest(point);
        let full = size_at(&from.levels[0], x, y, PATCH_RADII.len()).map(|(size, _)| size);
        // The detail copy only where a small patch pins the point down.
        let detail = from.detail.as_ref().and_then(|gray| {
            let ((x, y), _) = gray.nearest(point);
            size_at(gray, x, y, DETAIL_SIZES)
                .filter(|(_, quality)| *quality == Quality::Good)
                .map(|(size, _)| size)
        });
        Template::sized(from, point, Sizes { full, detail })
    }

    /// The picture around `point` of `from`, in the sizes of patch `sizes`.
    fn sized(from: &Pyramid, point: [f32; 2], sizes: Sizes) -> Option<Template> {
        let levels = std::array::from_fn(|level| {
            let size = sizes.full?;
            let gray = &from.levels[level];
            let ((x, y), offset) = gray.nearest(point);
            let radius = PATCH_RADII[size][LEVELS - 1 - level];
            Patch::take(gray, x, y, radius).map(|patch| (patch, offset))
        });
        let detail = sizes.detail.and_then(|size| {
            let gray = from.detail.as_ref()?;
            let ((x, y), offset) = gray.nearest(point);
            Patch::take(gray, x, y, PATCH_RADII[size][LEVELS - 1]).map(|patch| (patch, offset))
        });
        // The full copy, or the detail copy, places the point exactly, so
        // one must have a patch.
        let template = Template {
            sizes,
            levels,
            detail,
        };
        (template.levels[0].is_some() || template.detail.is_some()).then_some(template)
    }

    /// The picture around `point` of `from`, in the sizes of patch `sizes`,
    /// as it would look turned by `turn` degrees and grown by `growth`
    /// about the point.
    fn turned(
        from: &Pyramid,
        point: [f32; 2],
        sizes: Sizes,
        turn: f32,
        growth: f32,
    ) -> Option<Template> {
        let patch = |gray: &Gray, size: usize| {
            let radius = PATCH_RADII[size][LEVELS - 1];
            Patch::turned(gray, gray.to_pixels(point), radius, turn, growth)
        };
        let levels = std::array::from_fn(|level| {
            let gray = &from.levels[level];
            let radius = PATCH_RADII[sizes.full?][LEVELS - 1 - level];
            Patch::turned(gray, gray.to_pixels(point), radius, turn, growth)
                .map(|patch| (patch, [0.0, 0.0]))
        });
        let detail = sizes
            .detail
            .and_then(|size| patch(from.detail.as_ref()?, size))
            .map(|patch| (patch, [0.0, 0.0]));
        let template = Template {
            sizes,
            levels,
            detail,
        };
        (template.levels[0].is_some() || template.detail.is_some()).then_some(template)
    }

    /// How alike the picture is where the patch of the smallest copy that
    /// has one fits best in `to`, looked for within `reach` of `near`: a
    /// rough guess at how well the whole template fits.
    fn rough(&self, to: &Pyramid, near: [f32; 2], reach: Reach) -> Option<f32> {
        let level = (0..LEVELS).rev().find(|l| self.levels[*l].is_some())?;
        let (patch, offset) = self.levels[level].as_ref()?;
        let radius = reach.radius() << (LEVELS - 1 - level);
        locate(patch, *offset, &to.levels[level], near, radius).map(|(_, score)| score)
    }

    /// Where the patch of the full copy fits best in `to`'s, looked for
    /// within `reach` of `near` through the smaller copies, and at full
    /// size just around `near`, and its score.
    fn find_full(&self, to: &Pyramid, near: [f32; 2], reach: Reach) -> Option<((i32, i32), f32)> {
        // Where the point was found so far, from 0 to 1, and in which copy.
        let mut guess: Option<([f32; 2], usize)> = None;
        for level in (1..LEVELS).rev() {
            let Some((patch, offset)) = &self.levels[level] else {
                // Too near the edge, or too plain, in this copy. A larger
                // copy may still hold it.
                continue;
            };
            let target = &to.levels[level];
            let (search, at) = match guess {
                // A pixel of the copy it was found in spans this many of
                // this copy's.
                Some((at, found_in)) => (REFINE_RADIUS << (found_in - level - 1), at),
                None => (reach.radius() << (LEVELS - 1 - level), near),
            };
            let Some(((bx, by), _)) = locate(patch, *offset, target, at, search) else {
                continue;
            };
            let at = [bx as f32 + offset[0], by as f32 + offset[1]];
            guess = Some((target.to_point(at), level));
        }
        let (patch, offset) = self.levels[0].as_ref()?;
        let target = &to.levels[0];
        let found = match guess {
            Some((at, found_in)) => {
                locate(patch, *offset, target, at, REFINE_RADIUS << (found_in - 1))
            }
            None => locate(patch, *offset, target, near, reach.radius() << (LEVELS - 1)),
        };
        // An object smaller than the smaller copies' patches is lost in
        // them among what does not move around it, but not at full size.
        let local = locate(patch, *offset, target, near, LOCAL_RADIUS);
        better(found, local, 0.0)
    }

    /// Where the point is in `to`, looked for within `reach` of `near`, from
    /// 0 to 1, and how alike the picture there is.
    fn find(&self, to: &Pyramid, near: [f32; 2], reach: Reach) -> Option<([f32; 2], f32)> {
        let full = self.find_full(to, near, reach);
        let full_point = full.and_then(|(at, score)| {
            let (patch, offset) = self.levels[0].as_ref()?;
            Some(place(patch, *offset, &to.levels[0], at, score))
        });
        // Placed last in the detail copy, near where the full copy found
        // it, or near where it was, for an object too small even for the
        // full copy's patch.
        if let Some((patch, offset)) = &self.detail
            && let Some(gray) = &to.detail
        {
            let refined = full_point.and_then(|at| locate(patch, *offset, gray, at, DETAIL_REFINE));
            let local = locate(patch, *offset, gray, near, DETAIL_LOCAL);
            if let Some((at, score)) = better(refined, local, DETAIL_PREFERENCE) {
                return Some((place(patch, *offset, gray, at, score), score));
            }
        }
        Some((full_point?, full?.1))
    }
}

/// Where the point `point` of `from` is in `to`, looked for within `reach`
/// of where it was in `from`. Nothing when the point is too near the edge
/// of the frame or the picture around it is too plain to be found by.
pub fn follow(from: &Pyramid, to: &Pyramid, point: [f32; 2], reach: Reach) -> Option<Found> {
    let template = Template::take(from, point)?;
    let sizes = template.sizes;
    let plain = template
        .find(to, point, reach)
        .map(|(found, score)| check(from, to, point, found, score, sizes, reach, 0.0, 1.0));
    if plain.is_some_and(|f| f.sure() && f.score >= UNTURNED_SCORE) {
        return plain;
    }
    // Not found as it looked, or not very alike: as it would look turned or
    // grown, trying through every copy only those that fit best in the
    // smallest.
    let mut rough: Vec<(f32, f32, f32, Template)> = TURNS
        .iter()
        .flat_map(|turn| GROWTHS.iter().map(move |growth| (*turn, *growth)))
        .filter(|&(turn, growth)| turn != 0.0 || growth != 1.0)
        .filter_map(|(turn, growth)| {
            let template = Template::turned(from, point, sizes, turn, growth)?;
            let score = template.rough(to, point, reach)?;
            Some((score, turn, growth, template))
        })
        .collect();
    rough.sort_by(|a, b| b.0.total_cmp(&a.0));
    let turned = rough
        .into_iter()
        .take(TURNS_TRIED)
        .filter_map(|(_, turn, growth, template)| {
            let (found, score) = template.find(to, point, reach)?;
            Some((found, score, turn, growth))
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(found, score, turn, growth)| {
            check(from, to, point, found, score, sizes, reach, turn, growth)
        });
    match (plain, turned) {
        (Some(plain), Some(turned))
            if plain.sure()
                && (!turned.sure() || turned.score < plain.score + TURNED_PREFERENCE) =>
        {
            Some(plain)
        }
        (_, Some(turned)) if turned.sure() => Some(turned),
        (plain, turned) => plain.or(turned),
    }
}

/// The point `point` of `from` found at `found` in `to`, with `score`,
/// turned by `turn` degrees and grown by `growth`, with how far looking for
/// it back from there, by patches of the sizes `sizes` turned and grown
/// back, within `reach`, lands from where it started.
#[allow(clippy::too_many_arguments)]
fn check(
    from: &Pyramid,
    to: &Pyramid,
    point: [f32; 2],
    found: [f32; 2],
    score: f32,
    sizes: Sizes,
    reach: Reach,
    turn: f32,
    growth: f32,
) -> Found {
    let back = if turn == 0.0 && growth == 1.0 {
        Template::sized(to, found, sizes)
    } else {
        Template::turned(to, found, sizes, -turn, 1.0 / growth)
    };
    let round_trip = back
        .and_then(|back| back.find(from, found, reach))
        .map_or(f32::INFINITY, |(back, _)| from.pixels_apart(back, point));
    Found {
        point: found,
        score,
        round_trip,
        turn,
        growth,
    }
}

/// Where the point `point` of `key`, a frame it was placed on, is in `to`,
/// looked for only just around `near`, where it was followed to: so a
/// point followed through many frames is held to the picture it was placed
/// on, rather than drifting off it a little at each. In the detail copies
/// where both frames have them.
pub fn refine(key: &Pyramid, point: [f32; 2], to: &Pyramid, near: [f32; 2]) -> Option<Found> {
    let template = Template::take(key, point)?;
    let (patch, offset, gray, radius) = match (&template.detail, &to.detail) {
        (Some((patch, offset)), Some(gray)) => (patch, offset, gray, 2 * KEY_RADIUS),
        _ => {
            let (patch, offset) = template.levels[0].as_ref()?;
            (patch, offset, &to.levels[0], KEY_RADIUS)
        }
    };
    let (at, score) = locate(patch, *offset, gray, near, radius)?;
    Some(Found {
        point: place(patch, *offset, gray, at, score),
        score,
        round_trip: 0.0,
        turn: 0.0,
        growth: 1.0,
    })
}

/// How far apart two points of `pyramid` are, in pixels of its full copy.
pub fn pixels_apart(pyramid: &Pyramid, a: [f32; 2], b: [f32; 2]) -> f32 {
    pyramid.pixels_apart(a, b)
}

/// How well the point `point` of `pyramid` can be followed (AT35): as well
/// as its full copy or its detail copy pins it down.
pub fn quality(pyramid: &Pyramid, point: [f32; 2]) -> Quality {
    let full = &pyramid.levels[0];
    let ((x, y), _) = full.nearest(point);
    let full = size_at(full, x, y, PATCH_RADII.len()).map(|(_, quality)| quality);
    let detail = pyramid.detail.as_ref().and_then(|gray| {
        let ((x, y), _) = gray.nearest(point);
        size_at(gray, x, y, DETAIL_SIZES).map(|(_, quality)| quality)
    });
    match (full, detail) {
        (Some(Quality::Good), _) | (_, Some(Quality::Good)) => Quality::Good,
        (Some(_), _) | (_, Some(_)) => Quality::Weak,
        (None, None) => Quality::Plain,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A frame of soft blobs of different shades, the same every time, with
    /// everything moved `dx`, `dy` pixels of a frame 640 pixels wide.
    fn scene(width: u32, height: u32, dx: f32, dy: f32) -> Vec<u8> {
        let scale = width as f32 / 640.0;
        let mut rgba = Vec::with_capacity((width * height * 4) as usize);
        for y in 0..height {
            for x in 0..width {
                let (fx, fy) = (x as f32 / scale - dx, y as f32 / scale - dy);
                let v = 128.0
                    + 50.0 * (fx * 0.05).sin() * (fy * 0.07).cos()
                    + 40.0 * ((fx + 2.0 * fy) * 0.023).sin()
                    + 30.0 * ((fx * 0.11).cos() * (fy * 0.013).sin());
                let v = v.clamp(0.0, 255.0) as u8;
                rgba.extend_from_slice(&[v, v / 2, 255 - v, 255]);
            }
        }
        rgba
    }

    fn pyramid(width: u32, height: u32, dx: f32, dy: f32) -> Pyramid {
        Pyramid::from_rgba(width, height, &scene(width, height, dx, dy)).unwrap()
    }

    /// A gray frame 640 by 360 drawn by `shade`, given where each pixel's
    /// center is.
    fn drawn(shade: impl Fn(f32, f32) -> f32) -> Pyramid {
        let mut rgba = Vec::with_capacity(640 * 360 * 4);
        for y in 0..360 {
            for x in 0..640 {
                let v = shade(x as f32 + 0.5, y as f32 + 0.5).clamp(0.0, 255.0) as u8;
                rgba.extend_from_slice(&[v, v, v, 255]);
            }
        }
        Pyramid::from_rgba(640, 360, &rgba).unwrap()
    }

    /// A frame `width` wide, of 16 by 9, of a marked disk of `radius` at
    /// `center`, its markings turned by `angle` degrees and grown by
    /// `scale`, over a still marked backdrop, all measured as in a frame
    /// 640 wide.
    fn object(width: u32, center: [f32; 2], radius: f32, angle: f32, scale: f32) -> Pyramid {
        let height = width * 9 / 16;
        let unit = width as f32 / 640.0;
        let (sin, cos) = angle.to_radians().sin_cos();
        let mut rgba = Vec::with_capacity((width * height * 4) as usize);
        for y in 0..height {
            for x in 0..width {
                let (fx, fy) = ((x as f32 + 0.5) / unit, (y as f32 + 0.5) / unit);
                let (dx, dy) = (fx - center[0], fy - center[1]);
                let v = if dx * dx + dy * dy < (radius * scale).powi(2) {
                    let u = (cos * dx + sin * dy) / scale;
                    let w = (-sin * dx + cos * dy) / scale;
                    140.0
                        + 60.0 * (u * 0.31 + 0.4).sin() * (w * 0.23 + 1.1).cos()
                        + 40.0 * ((u - w) * 0.17).sin()
                        + 25.0 * (u * w * 0.011).cos()
                } else {
                    110.0
                        + 45.0 * (fx * 0.09).sin() * (fy * 0.11).cos()
                        + 30.0 * ((fx + fy) * 0.07).sin()
                };
                let v = v.clamp(0.0, 255.0) as u8;
                rgba.extend_from_slice(&[v, v, v, 255]);
            }
        }
        Pyramid::from_rgba(width, height, &rgba).unwrap()
    }

    /// How far, in pixels of a frame 640 wide, `found` is from `truth`,
    /// measured the same way.
    fn miss(found: [f32; 2], truth: [f32; 2]) -> f32 {
        (found[0] * 640.0 - truth[0]).hypot(found[1] * 360.0 - truth[1])
    }

    fn at(point: [f32; 2]) -> [f32; 2] {
        [point[0] / 640.0, point[1] / 360.0]
    }

    /// A soft dark spot of `radius` at (`x`, `y`) on a plain gray frame.
    fn spot(x: f32, y: f32, radius: f32) -> impl Fn(f32, f32) -> f32 {
        move |px, py| {
            let d = ((px - x).powi(2) + (py - y).powi(2)).sqrt();
            200.0 - 150.0 * (1.0 - ((d - radius) / 1.5).clamp(0.0, 1.0))
        }
    }

    #[test]
    fn finds_a_point_that_moved() {
        let from = pyramid(640, 360, 0.0, 0.0);
        for (dx, dy) in [(0.0, 0.0), (3.0, -2.0), (25.0, 10.0), (-60.0, 35.0)] {
            let to = pyramid(640, 360, dx, dy);
            let point = [0.5, 0.5];
            let found = follow(&from, &to, point, Reach::Near).expect("the patch has detail");
            assert!(found.sure(), "{dx},{dy}: {found:?}");
            let moved = [
                (found.point[0] - point[0]) * 640.0,
                (found.point[1] - point[1]) * 360.0,
            ];
            assert!((moved[0] - dx).abs() < 0.2, "{dx},{dy}: {moved:?}");
            assert!((moved[1] - dy).abs() < 0.2, "{dx},{dy}: {moved:?}");
        }
    }

    #[test]
    fn a_point_between_pixels_stays_between_them() {
        // Where the point is within its pixel is kept, not rounded away.
        let from = pyramid(640, 360, 0.0, 0.0);
        let to = pyramid(640, 360, 7.0, 4.0);
        for point in [[0.5004, 0.5011], [0.4207, 0.6123], [0.6019, 0.3958]] {
            let found = follow(&from, &to, point, Reach::Near).unwrap();
            let moved = [
                (found.point[0] - point[0]) * 640.0,
                (found.point[1] - point[1]) * 360.0,
            ];
            assert!((moved[0] - 7.0).abs() < 0.1, "{point:?}: {moved:?}");
            assert!((moved[1] - 4.0).abs() < 0.1, "{point:?}: {moved:?}");
        }
    }

    #[test]
    fn a_long_chain_of_small_moves_does_not_drift() {
        // A move of a fraction of a pixel at each frame, as a slow push in
        // or a puppet eased into a pose has.
        let (step_x, step_y) = (0.37, -0.21);
        let frames: Vec<Pyramid> = (0..40)
            .map(|i| pyramid(640, 360, i as f32 * step_x, i as f32 * step_y))
            .collect();
        let start = [0.45, 0.55];
        let mut at = start;
        for pair in frames.windows(2) {
            let found = follow(&pair[0], &pair[1], at, Reach::Near).unwrap();
            assert!(found.sure(), "{found:?}");
            at = found.point;
        }
        let moved = [(at[0] - start[0]) * 640.0, (at[1] - start[1]) * 360.0];
        let expected = [39.0 * step_x, 39.0 * step_y];
        assert!((moved[0] - expected[0]).abs() < 0.3, "{moved:?}");
        assert!((moved[1] - expected[1]).abs() < 0.3, "{moved:?}");
    }

    #[test]
    fn frames_of_other_sizes_line_up() {
        // A live view frame at twice the size of the frame it follows from.
        let from = pyramid(640, 360, 0.0, 0.0);
        let to = pyramid(1280, 720, 20.0, 10.0);
        let found = follow(&from, &to, [0.4, 0.6], Reach::Near).unwrap();
        assert!(found.sure());
        assert!((found.point[0] - (0.4 + 20.0 / 640.0)).abs() < 0.002);
        assert!((found.point[1] - (0.6 + 10.0 / 360.0)).abs() < 0.002);
    }

    #[test]
    fn plain_patches_and_edges_are_not_followed() {
        let gray = vec![90u8; 320 * 240 * 4];
        let plain = Pyramid::from_rgba(320, 240, &gray).unwrap();
        assert_eq!(follow(&plain, &plain, [0.5, 0.5], Reach::Near), None);
        let busy = pyramid(640, 360, 0.0, 0.0);
        assert_eq!(follow(&busy, &busy, [0.0, 0.0], Reach::Near), None);
    }

    #[test]
    fn something_else_is_not_sure() {
        let from = pyramid(640, 360, 0.0, 0.0);
        let rgba: Vec<u8> = (0..640 * 360 * 4)
            .map(|i: u32| (i.wrapping_mul(2_654_435_761) >> 24) as u8)
            .collect();
        let noise = Pyramid::from_rgba(640, 360, &rgba).unwrap();
        let found = follow(&from, &noise, [0.5, 0.5], Reach::Near);
        assert!(found.is_none_or(|f| !f.sure()), "{found:?}");
    }

    #[test]
    fn a_plain_spot_is_followed_by_the_detail_around_it() {
        // Plain for the smallest patch, with a mark a little way off that a
        // larger one takes in.
        let from = drawn(spot(332.0, 180.0, 3.0));
        let to = drawn(spot(341.0, 175.0, 3.0));
        let point = [320.5 / 640.0, 180.5 / 360.0];
        assert_eq!(quality(&from, point), Quality::Good);
        let found = follow(&from, &to, point, Reach::Near).unwrap();
        assert!(found.sure(), "{found:?}");
        let moved = [
            (found.point[0] - point[0]) * 640.0,
            (found.point[1] - point[1]) * 360.0,
        ];
        assert!((moved[0] - 9.0).abs() < 0.3, "{moved:?}");
        assert!((moved[1] + 5.0).abs() < 0.3, "{moved:?}");
        // Nothing at all within reach of the largest patch.
        assert_eq!(quality(&from, [0.2, 0.5]), Quality::Plain);
        assert_eq!(follow(&from, &to, [0.2, 0.5], Reach::Near), None);
    }

    #[test]
    fn an_edge_alone_is_weak_and_a_corner_good() {
        // Dark on the left, light on the right.
        let edge = drawn(|x, _| if x < 320.0 { 60.0 } else { 190.0 });
        assert_eq!(quality(&edge, [0.5, 0.5]), Quality::Weak);
        // Dark only in the top left quarter.
        let corner = drawn(|x, y| if x < 320.0 && y < 180.0 { 60.0 } else { 190.0 });
        assert_eq!(quality(&corner, [0.5, 0.5]), Quality::Good);
        // Soft shading only.
        let soft = pyramid(640, 360, 0.0, 0.0);
        assert_eq!(quality(&soft, [0.5, 0.5]), Quality::Weak);
        assert_eq!(quality(&soft, [0.005, 0.5]), Quality::Plain);
    }

    #[test]
    fn a_far_reach_finds_a_point_that_jumped() {
        let from = pyramid(640, 360, 0.0, 0.0);
        let to = pyramid(640, 360, 150.0, -40.0);
        let point = [0.3, 0.6];
        let near = follow(&from, &to, point, Reach::Near);
        assert!(
            near.is_none_or(|f| !f.sure() || f.point != point),
            "{near:?}"
        );
        let far = follow(&from, &to, point, Reach::Far).unwrap();
        assert!(far.sure(), "{far:?}");
        assert!(
            (far.point[0] - (0.3 + 150.0 / 640.0)).abs() < 0.001,
            "{far:?}"
        );
        assert!(
            (far.point[1] - (0.6 - 40.0 / 360.0)).abs() < 0.001,
            "{far:?}"
        );
    }

    #[test]
    fn refining_holds_a_point_to_the_frame_it_was_placed_on() {
        let key = pyramid(640, 360, 0.0, 0.0);
        let to = pyramid(640, 360, 12.0, 5.0);
        let point = [0.5, 0.5];
        let truth = [0.5 + 12.0 / 640.0, 0.5 + 5.0 / 360.0];
        // Followed to a little off where it is.
        let near = [truth[0] + 2.4 / 640.0, truth[1] - 1.7 / 360.0];
        let refined = refine(&key, point, &to, near).unwrap();
        assert!(refined.sure(), "{refined:?}");
        assert!(
            pixels_apart(&to, refined.point, truth) < 0.15,
            "{refined:?}"
        );
    }

    #[test]
    fn a_small_object_over_a_busy_backdrop_is_followed() {
        // About as wide as the smallest copy's patch reaches, which takes in
        // mostly the backdrop that stays where it is.
        let center = [320.0, 180.0];
        let moved = [332.0, 185.0];
        let from = object(640, center, 13.0, 0.0, 1.0);
        let to = object(640, moved, 13.0, 0.0, 1.0);
        let found = follow(&from, &to, at(center), Reach::Near).unwrap();
        assert!(found.sure(), "{found:?}");
        assert!(miss(found.point, moved) < 0.3, "{found:?}");
    }

    #[test]
    fn a_tiny_object_is_placed_by_the_detail_the_camera_gave() {
        // Too small even for the full copy's patch, in frames twice as wide
        // as it.
        let center = [320.0, 180.0];
        let moved = [331.0, 186.0];
        let from = object(1280, center, 7.0, 0.0, 1.0);
        let to = object(1280, moved, 7.0, 0.0, 1.0);
        let found = follow(&from, &to, at(center), Reach::Near).unwrap();
        assert!(found.sure(), "{found:?}");
        assert!(miss(found.point, moved) < 0.3, "{found:?}");
        // At the full copy's width alone it is lost, rather than mistaken.
        let (from, to) = (
            object(640, center, 7.0, 0.0, 1.0),
            object(640, moved, 7.0, 0.0, 1.0),
        );
        let found = follow(&from, &to, at(center), Reach::Near);
        assert!(
            found.is_none_or(|f| !f.sure() || miss(f.point, moved) < 0.5),
            "{found:?}"
        );
    }

    #[test]
    fn a_point_on_an_object_that_turned_or_grew_is_found() {
        let center = [320.0, 180.0];
        let moved = [326.0, 177.0];
        // A point on the object a little way off its middle.
        let point = [center[0] + 20.0, center[1] - 6.0];
        let from = object(640, center, 45.0, 0.0, 1.0);
        for (turn, growth) in [
            (25.0f32, 1.0f32),
            (-40.0, 1.0),
            (0.0, 1.25),
            (0.0, 0.8),
            (-22.0, 1.15),
        ] {
            let to = object(640, moved, 45.0, turn, growth);
            // Where the point went: turned and grown about the middle.
            let (sin, cos) = turn.to_radians().sin_cos();
            let (dx, dy) = (point[0] - center[0], point[1] - center[1]);
            let truth = [
                moved[0] + growth * (cos * dx - sin * dy),
                moved[1] + growth * (sin * dx + cos * dy),
            ];
            let found = follow(&from, &to, at(point), Reach::Near).unwrap();
            assert!(found.sure(), "{turn} {growth}: {found:?}");
            assert!(miss(found.point, truth) < 1.0, "{turn} {growth}: {found:?}");
        }
    }
}
