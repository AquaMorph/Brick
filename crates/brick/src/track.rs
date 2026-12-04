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
//! Frames are compared in gray at one width whatever size they come in, so
//! a live view frame and a frame's live view image (P14) line up.

use std::path::Path;

use image::{GrayImage, imageops};

/// The width frames are compared at, in pixels.
pub const WORK_WIDTH: u32 = 640;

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

/// How far, in pixels of the full copy, the patch of a frame the point was
/// placed on is looked for around where the point was followed to.
const KEY_RADIUS: i32 = 4;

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
/// copies.
#[derive(Debug, Clone)]
pub struct Pyramid {
    /// The full frame first.
    levels: Vec<Gray>,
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
        let (width, height) = (image.width().max(1), image.height().max(1));
        let work_height =
            ((f64::from(WORK_WIDTH) * f64::from(height) / f64::from(width)).round() as u32).max(1);
        let sized = if width > WORK_WIDTH {
            imageops::thumbnail(image, WORK_WIDTH, work_height)
        } else {
            imageops::resize(
                image,
                WORK_WIDTH,
                work_height,
                imageops::FilterType::Triangle,
            )
        };
        let mut levels = vec![Gray::from_image(&sized)];
        for _ in 1..LEVELS {
            let next = levels[levels.len() - 1].half();
            levels.push(next);
        }
        Pyramid { levels }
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
/// picture around where it was, from -1 to 1, and how far, in pixels of
/// the full copy, looking for it back landed from where it started.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Found {
    pub point: [f32; 2],
    pub score: f32,
    pub round_trip: f32,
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

/// Which size of patch, as an index of `PATCH_RADII`, a point at (`x`, `y`)
/// of the full copy `gray` is followed by, and how well: the smallest that
/// pins it down every way, or else the one that comes nearest to.
fn size_at(gray: &Gray, x: i32, y: i32) -> Option<(usize, Quality)> {
    let mut fallback: Option<(usize, f32)> = None;
    for (size, radii) in PATCH_RADII.iter().enumerate() {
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

/// The picture around a point, in each copy of a frame.
struct Template {
    /// The size of patch, as an index of `PATCH_RADII`.
    size: usize,
    /// For each copy, the full one first, the patch around the point and
    /// how far the point is from the patch's center, in that copy's pixels.
    /// Nothing for a copy where the patch reaches outside or is plain.
    levels: [Option<(Patch, [f32; 2])>; LEVELS],
}

impl Template {
    /// The picture around `point` of `from`, in the size of patch that
    /// suits it.
    fn take(from: &Pyramid, point: [f32; 2]) -> Option<Template> {
        let ((x, y), _) = from.levels[0].nearest(point);
        let (size, _) = size_at(&from.levels[0], x, y)?;
        Template::sized(from, point, size)
    }

    /// The picture around `point` of `from`, in the size of patch `size`.
    fn sized(from: &Pyramid, point: [f32; 2], size: usize) -> Option<Template> {
        let levels = std::array::from_fn(|level| {
            let gray = &from.levels[level];
            let ((x, y), offset) = gray.nearest(point);
            let radius = PATCH_RADII[size][LEVELS - 1 - level];
            Patch::take(gray, x, y, radius).map(|patch| (patch, offset))
        });
        // The full copy places the point exactly, so it must have a patch.
        let template = Template { size, levels };
        template.levels[0].is_some().then_some(template)
    }

    /// Where the point is in `to`, looked for within `reach` of `near`, from
    /// 0 to 1, and how alike the picture there is.
    fn find(&self, to: &Pyramid, near: [f32; 2], reach: Reach) -> Option<([f32; 2], f32)> {
        // Where the point was found so far, from 0 to 1, and in which copy.
        let mut guess: Option<([f32; 2], usize)> = None;
        for level in (0..LEVELS).rev() {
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
            // The patch's center is off the point by `offset`.
            let [x, y] = target.to_pixels(at);
            let (cx, cy) = (
                (x - offset[0]).round() as i32,
                (y - offset[1]).round() as i32,
            );
            let Some(((bx, by), score)) = patch.best(target, cx, cy, search) else {
                continue;
            };
            if level == 0 {
                let rough = patch.subpixel(target, bx, by, score);
                let [dx, dy] = patch.polish(target, bx, by, rough);
                let at = [bx as f32 + dx + offset[0], by as f32 + dy + offset[1]];
                return Some((target.to_point(at), score));
            }
            let at = [bx as f32 + offset[0], by as f32 + offset[1]];
            guess = Some((target.to_point(at), level));
        }
        None
    }
}

/// Where the point `point` of `from` is in `to`, looked for within `reach`
/// of where it was in `from`. Nothing when the point is too near the edge
/// of the frame or the picture around it is too plain to be found by.
pub fn follow(from: &Pyramid, to: &Pyramid, point: [f32; 2], reach: Reach) -> Option<Found> {
    let template = Template::take(from, point)?;
    let (found, score) = template.find(to, point, reach)?;
    // Back from where it was found, by a patch of the same size, as far.
    let round_trip = Template::sized(to, found, template.size)
        .and_then(|back| back.find(from, found, reach))
        .map_or(f32::INFINITY, |(back, _)| from.pixels_apart(back, point));
    Some(Found {
        point: found,
        score,
        round_trip,
    })
}

/// Where the point `point` of `key`, a frame it was placed on, is in `to`,
/// looked for only just around `near`, where it was followed to: so a
/// point followed through many frames is held to the picture it was placed
/// on, rather than drifting off it a little at each.
pub fn refine(key: &Pyramid, point: [f32; 2], to: &Pyramid, near: [f32; 2]) -> Option<Found> {
    let template = Template::take(key, point)?;
    let (patch, offset) = template.levels[0].as_ref()?;
    let target = &to.levels[0];
    let [x, y] = target.to_pixels(near);
    let (cx, cy) = (
        (x - offset[0]).round() as i32,
        (y - offset[1]).round() as i32,
    );
    let ((bx, by), score) = patch.best(target, cx, cy, KEY_RADIUS)?;
    let rough = patch.subpixel(target, bx, by, score);
    let [dx, dy] = patch.polish(target, bx, by, rough);
    let at = [bx as f32 + dx + offset[0], by as f32 + dy + offset[1]];
    Some(Found {
        point: target.to_point(at),
        score,
        round_trip: 0.0,
    })
}

/// How far apart two points of `pyramid` are, in pixels of its full copy.
pub fn pixels_apart(pyramid: &Pyramid, a: [f32; 2], b: [f32; 2]) -> f32 {
    pyramid.pixels_apart(a, b)
}

/// How well the point `point` of `pyramid` can be followed (AT35).
pub fn quality(pyramid: &Pyramid, point: [f32; 2]) -> Quality {
    let full = &pyramid.levels[0];
    let ((x, y), _) = full.nearest(point);
    size_at(full, x, y).map_or(Quality::Plain, |(_, quality)| quality)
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
}
