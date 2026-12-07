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
//! The point is looked for around where it is expected, which may be
//! farther on than where it was, as when it keeps moving as it did. Of
//! several places about as alike, the one nearest where it was expected is
//! taken, and it counts only when that is clear: another place about as
//! alike and about as near, as in a repeated pattern, leaves it unsure.
//!
//! A point not found clearly is followed with spots of detail around it:
//! each is looked for by a small patch of its own, and where most of them
//! agree on how the picture around the point moved, turned, and grew, the
//! point goes with them. So a point partly hidden, as behind a hand, is
//! carried by the spots still seen, and a place merely like the point that
//! the spots around it do not follow is not taken for it.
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

/// How much less alike, from -1 to 1, than the best place another may be
/// and still be a place the point could be.
const SAME_SCORE: f32 = 0.04;

/// How many of the turns and growths that fit best in the smallest copies
/// are looked for through every copy.
const TURNS_TRIED: usize = 3;

/// How alike, from -1 to 1, a point must be to where it is found to be
/// taken without the spots around it (`SPOTS`).
const TRUSTED_SCORE: f32 = 0.9;

/// How many spots of detail around a point not found clearly are followed
/// with it, at most, the radius of their own patches, how far each is
/// looked for around where the point's move takes it, and how far apart
/// they are, all in pixels of the full copy. They are taken no farther from
/// the point than half again the radius of its own patch, so they are on
/// what it is on about as surely as its patch is.
const SPOTS: usize = 12;
const SPOT_RADIUS: i32 = 6;
const SPOT_SEARCH: i32 = 16;
const SPOT_SPACING: i32 = 6;

/// How far, in pixels of the full copy, a spot may be from where a move,
/// turn, and growth of the picture puts it, to agree with it, and how many
/// spots must agree for the point to go with them.
const AGREEMENT: f32 = 1.5;
const MIN_AGREEING: usize = 3;

/// How far, in pixels of the full copy, from where it was expected the
/// spots around a point may carry it. Small patches are fooled more easily
/// than the point's own, as by a pattern repeated on what they are on, so
/// they are trusted only near where the point should be.
const CARRIED_REACH: f32 = 10.0;

/// The most a move of the spots around a point may turn, in degrees, or
/// grow or shrink, for the point to go with them.
const MAX_SPOT_TURN: f32 = 60.0;
const MAX_SPOT_GROWTH: f32 = 1.6;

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
/// full copy, looking for it back landed from where it started, how far
/// the picture around it turned, in degrees, and grew between the frames to
/// be found, as far as that is known, and whether no other place about as
/// alike was about as near where it was expected.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Found {
    pub point: [f32; 2],
    pub score: f32,
    pub round_trip: f32,
    pub turn: f32,
    pub growth: f32,
    pub unique: bool,
}

impl Found {
    /// Whether it is alike enough (`MIN_SCORE`), leads back to where it
    /// started (`MAX_ROUND_TRIP`), and could be nowhere else, to count.
    pub fn sure(&self) -> bool {
        self.score >= MIN_SCORE && self.round_trip <= MAX_ROUND_TRIP && self.unique
    }
}

/// Where a patch was found in a copy of a frame: the pixel, how alike the
/// picture is there, and whether no other place about as alike was about
/// as near where it was looked for.
#[derive(Debug, Clone, Copy)]
struct Hit {
    at: (i32, i32),
    score: f32,
    unique: bool,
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

    /// The place for the patch within `radius` of (`x`, `y`) in `gray`: of
    /// the places about as alike as the best (`SAME_SCORE`), each the most
    /// alike around it, the nearest (`x`, `y`). It is unique unless another
    /// of them is nearly as near, so a repeated pattern, or two things alike
    /// side by side, leave it unsure unless one is clearly nearer.
    fn search(&self, gray: &Gray, x: i32, y: i32, radius: i32) -> Option<Hit> {
        let side = (2 * radius + 1) as usize;
        let mut scores = vec![f32::NEG_INFINITY; side * side];
        let mut best = f32::NEG_INFINITY;
        for j in 0..side {
            for i in 0..side {
                let (cx, cy) = (x - radius + i as i32, y - radius + j as i32);
                if let Some(score) = self.score(gray, cx, cy) {
                    scores[j * side + i] = score;
                    best = best.max(score);
                }
            }
        }
        if best == f32::NEG_INFINITY {
            return None;
        }
        // The places about as alike as the best, each the most alike
        // around it, the most alike first.
        let mut tops: Vec<(i32, i32, f32)> = Vec::new();
        for j in 0..side {
            for i in 0..side {
                let score = scores[j * side + i];
                if score < best - SAME_SCORE {
                    continue;
                }
                let higher = (-1..=1)
                    .flat_map(|dj| (-1..=1).map(move |di| (di, dj)))
                    .any(|(di, dj)| {
                        let (ni, nj) = (i as i32 + di, j as i32 + dj);
                        (0..side as i32).contains(&ni)
                            && (0..side as i32).contains(&nj)
                            && scores[nj as usize * side + ni as usize] > score
                    });
                if !higher {
                    tops.push((i as i32 - radius, j as i32 - radius, score));
                }
            }
        }
        tops.sort_by(|a, b| b.2.total_cmp(&a.2));
        // Tops nearer each other than half the patch are one place.
        let apart = (self.radius / 2).max(2);
        let mut places: Vec<(i32, i32, f32)> = Vec::new();
        for top in tops {
            let same = places
                .iter()
                .any(|p| (p.0 - top.0).abs() <= apart && (p.1 - top.1).abs() <= apart);
            if !same {
                places.push(top);
            }
        }
        let distance = |p: &(i32, i32, f32)| (p.0 as f32).hypot(p.1 as f32);
        places.sort_by(|a, b| distance(a).total_cmp(&distance(b)));
        let nearest = places[0];
        let unique = places
            .get(1)
            .is_none_or(|other| distance(other) > 2.0 * distance(&nearest) + 2.0);
        Some(Hit {
            at: (x + nearest.0, y + nearest.1),
            score: nearest.2,
            unique,
        })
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

/// The pixel of `gray` the center of a patch `offset` off the point is at
/// when the point is at `near`, from 0 to 1.
fn center(gray: &Gray, offset: [f32; 2], near: [f32; 2]) -> (i32, i32) {
    let [x, y] = gray.to_pixels(near);
    (
        (x - offset[0]).round() as i32,
        (y - offset[1]).round() as i32,
    )
}

/// The place within `radius` of `near`, from 0 to 1, in `gray` for a patch
/// whose center is `offset` off the point, looked for over a wide area, of
/// several about as alike the nearest `near` (`Patch::search`).
fn locate(
    patch: &Patch,
    offset: [f32; 2],
    gray: &Gray,
    near: [f32; 2],
    radius: i32,
) -> Option<Hit> {
    let (x, y) = center(gray, offset, near);
    patch.search(gray, x, y, radius)
}

/// The best place within the few pixels `radius` of `near`, from 0 to 1,
/// in `gray` for a patch whose center is `offset` off the point, sharpening
/// a place found already, `unique` or not.
fn sharpen(
    patch: &Patch,
    offset: [f32; 2],
    gray: &Gray,
    near: [f32; 2],
    radius: i32,
    unique: bool,
) -> Option<Hit> {
    let (x, y) = center(gray, offset, near);
    let (at, score) = patch.best(gray, x, y, radius)?;
    Some(Hit { at, score, unique })
}

/// Where the point is, from 0 to 1, for a patch whose center is `offset`
/// off it and fits best at the pixel `at` of `gray` with `score`, to a
/// fraction of a pixel.
fn place(patch: &Patch, offset: [f32; 2], gray: &Gray, hit: Hit) -> [f32; 2] {
    let (x, y) = hit.at;
    let rough = patch.subpixel(gray, x, y, hit.score);
    let [dx, dy] = patch.polish(gray, x, y, rough);
    gray.to_point([x as f32 + dx + offset[0], y as f32 + dy + offset[1]])
}

/// The better of two places a patch was found, the first unless the second
/// is more alike by `margin`.
fn better(first: Option<Hit>, second: Option<Hit>, margin: f32) -> Option<Hit> {
    match (first, second) {
        (Some(a), Some(b)) => Some(if b.score > a.score + margin { b } else { a }),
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
        let (x, y) = center(&to.levels[level], *offset, near);
        patch
            .best(&to.levels[level], x, y, radius)
            .map(|(_, score)| score)
    }

    /// Where the patch of the full copy fits best in `to`'s, looked for
    /// within `reach` of `near` through the smaller copies, and at full
    /// size just around `near` and `origin`, where the point was.
    fn find_full(
        &self,
        to: &Pyramid,
        near: [f32; 2],
        origin: [f32; 2],
        reach: Reach,
    ) -> Option<Hit> {
        // Where the point was found so far, from 0 to 1, in which copy, and
        // whether that was clear.
        let mut guess: Option<([f32; 2], usize, bool)> = None;
        for level in (1..LEVELS).rev() {
            let Some((patch, offset)) = &self.levels[level] else {
                // Too near the edge, or too plain, in this copy. A larger
                // copy may still hold it.
                continue;
            };
            let target = &to.levels[level];
            let hit = match guess {
                // A pixel of the copy it was found in spans this many of
                // this copy's.
                Some((at, found_in, unique)) => {
                    let radius = REFINE_RADIUS << (found_in - level - 1);
                    sharpen(patch, *offset, target, at, radius, unique)
                }
                None => locate(
                    patch,
                    *offset,
                    target,
                    near,
                    reach.radius() << (LEVELS - 1 - level),
                ),
            };
            let Some(hit) = hit else {
                continue;
            };
            let at = [hit.at.0 as f32 + offset[0], hit.at.1 as f32 + offset[1]];
            guess = Some((target.to_point(at), level, hit.unique));
        }
        let (patch, offset) = self.levels[0].as_ref()?;
        let target = &to.levels[0];
        let found = match guess {
            Some((at, found_in, unique)) => sharpen(
                patch,
                *offset,
                target,
                at,
                REFINE_RADIUS << (found_in - 1),
                unique,
            ),
            None => locate(patch, *offset, target, near, reach.radius() << (LEVELS - 1)),
        };
        // An object smaller than the smaller copies' patches is lost in
        // them among what does not move around it, but not at full size:
        // where it was expected, and, as it may have stopped, where it was.
        let local = better(
            locate(patch, *offset, target, near, LOCAL_RADIUS),
            (origin != near)
                .then(|| locate(patch, *offset, target, origin, LOCAL_RADIUS))
                .flatten(),
            SAME_SCORE,
        );
        better(found, local, 0.0)
    }

    /// Where the point is in `to`, looked for within `reach` of `near`,
    /// where it is expected, and just around `origin`, where it was, from 0
    /// to 1, how alike the picture there is, and whether that is clear.
    fn find(
        &self,
        to: &Pyramid,
        near: [f32; 2],
        origin: [f32; 2],
        reach: Reach,
    ) -> Option<([f32; 2], f32, bool)> {
        let full = self.find_full(to, near, origin, reach);
        let full_point = full.and_then(|hit| {
            let (patch, offset) = self.levels[0].as_ref()?;
            Some(place(patch, *offset, &to.levels[0], hit))
        });
        // Placed last in the detail copy, near where the full copy found
        // it, or near where it was expected or was, for an object too small
        // even for the full copy's patch.
        if let Some((patch, offset)) = &self.detail
            && let Some(gray) = &to.detail
        {
            let refined = full_point.and_then(|at| {
                let unique = full.is_some_and(|hit| hit.unique);
                sharpen(patch, *offset, gray, at, DETAIL_REFINE, unique)
            });
            let local = better(
                locate(patch, *offset, gray, near, DETAIL_LOCAL),
                (origin != near)
                    .then(|| locate(patch, *offset, gray, origin, DETAIL_LOCAL))
                    .flatten(),
                SAME_SCORE,
            );
            if let Some(hit) = better(refined, local, DETAIL_PREFERENCE) {
                return Some((place(patch, *offset, gray, hit), hit.score, hit.unique));
            }
        }
        let full = full?;
        Some((full_point?, full.score, full.unique))
    }
}

/// Where the point `point` of `from` is in `to`, by the picture around it
/// alone, looked for within `reach` of `near`. Nothing when the point is
/// too near the edge of the frame or the picture around it is too plain to
/// be found by.
fn follow_one(
    from: &Pyramid,
    to: &Pyramid,
    point: [f32; 2],
    near: [f32; 2],
    reach: Reach,
) -> Option<Found> {
    let template = Template::take(from, point)?;
    let sizes = template.sizes;
    let checked = |found: [f32; 2], score: f32, unique: bool, turn: f32, growth: f32| {
        let looked = Looked {
            point,
            near,
            sizes,
            reach,
        };
        check(from, to, &looked, found, score, unique, turn, growth)
    };
    let plain = template
        .find(to, near, point, reach)
        .map(|(found, score, unique)| checked(found, score, unique, 0.0, 1.0));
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
            let score = template.rough(to, near, reach)?;
            Some((score, turn, growth, template))
        })
        .collect();
    rough.sort_by(|a, b| b.0.total_cmp(&a.0));
    let turned = rough
        .into_iter()
        .take(TURNS_TRIED)
        .filter_map(|(_, turn, growth, template)| {
            let (found, score, unique) = template.find(to, near, point, reach)?;
            Some((found, score, unique, turn, growth))
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(found, score, unique, turn, growth)| checked(found, score, unique, turn, growth));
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

/// Where the point `point` of `from` is in `to`, looked for within `reach`
/// of `near`, where it is expected to be, which is where it was unless it
/// is expected to have moved on. Found clearly by the picture around it, it
/// is taken; otherwise the spots of detail around it decide, where enough
/// of them agree near where it was expected. Nothing when the point is too near the edge of the frame
/// or the picture around it is too plain to be found by.
pub fn follow(
    from: &Pyramid,
    to: &Pyramid,
    point: [f32; 2],
    near: [f32; 2],
    reach: Reach,
) -> Option<Found> {
    let alone = follow_one(from, to, point, near, reach);
    if alone.is_some_and(|f| f.sure() && f.score >= TRUSTED_SCORE) {
        return alone;
    }
    let full = &from.levels[0];
    let ((x, y), _) = full.nearest(point);
    let radius = size_at(full, x, y, PATCH_RADII.len())
        .map_or(PATCH_RADII[0][LEVELS - 1], |(size, _)| {
            PATCH_RADII[size][LEVELS - 1]
        });
    let spots = spots(full, point, radius * 3 / 2);
    if spots.len() < MIN_AGREEING {
        return alone;
    }
    let pixels = Pixels::of(full);
    let (z, expected) = (pixels.of_point(point), pixels.of_point(near));
    let spotted = |moved: Similarity| follow_spots(full, to, &spots, pixels, moved);
    let as_expected = Similarity::shift(z, expected);

    // Where the spots around it, looked for where it was expected, agree
    // it went: more surely than a match that is not clear, whether partly
    // hidden or mistaken.
    let around = spotted(as_expected);
    match agreed(&around, z, expected) {
        Some((carried, agree)) => Some(carried_point(carried, &agree, &around, pixels, z)),
        None => alone,
    }
}

/// Pixels of the full copy of a frame, for points from 0 to 1.
#[derive(Debug, Clone, Copy)]
struct Pixels {
    width: f32,
    height: f32,
}

impl Pixels {
    fn of(gray: &Gray) -> Pixels {
        Pixels {
            width: gray.width as f32,
            height: gray.height as f32,
        }
    }

    fn of_point(self, point: [f32; 2]) -> [f32; 2] {
        [point[0] * self.width, point[1] * self.height]
    }

    fn to_point(self, at: [f32; 2]) -> [f32; 2] {
        [at[0] / self.width, at[1] / self.height]
    }
}

/// A move, turn, and growth of a picture, in pixels: a place `z`, as `x + i
/// y`, goes to `a z + b`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Similarity {
    a: [f32; 2],
    b: [f32; 2],
}

impl Similarity {
    /// Moving `from` to `to`, without turning or growing.
    fn shift(from: [f32; 2], to: [f32; 2]) -> Similarity {
        Similarity {
            a: [1.0, 0.0],
            b: [to[0] - from[0], to[1] - from[1]],
        }
    }

    fn apply(&self, z: [f32; 2]) -> [f32; 2] {
        let turned = mul(self.a, z);
        [turned[0] + self.b[0], turned[1] + self.b[1]]
    }

    /// How far a spot found is from where this puts it.
    fn miss(&self, spot: &Spotted) -> f32 {
        let at = self.apply(spot.from);
        (at[0] - spot.to[0]).hypot(at[1] - spot.to[1])
    }

    fn turn(&self) -> f32 {
        self.a[1].atan2(self.a[0]).to_degrees()
    }

    fn growth(&self) -> f32 {
        self.a[0].hypot(self.a[1])
    }

    /// The one that puts `spots` nearest where they were found, by least
    /// squares, or moves alone for one spot.
    fn through(spots: &[&Spotted]) -> Option<Similarity> {
        let first = spots.first()?;
        if spots.len() == 1 {
            return Some(Similarity::shift(first.from, first.to));
        }
        let n = spots.len() as f32;
        let mean = |pick: fn(&Spotted) -> [f32; 2]| {
            let sum = spots.iter().fold([0.0, 0.0], |s, c| {
                let p = pick(c);
                [s[0] + p[0], s[1] + p[1]]
            });
            [sum[0] / n, sum[1] / n]
        };
        let (zm, wm) = (mean(|c| c.from), mean(|c| c.to));
        let (mut top, mut bottom) = ([0.0f32, 0.0f32], 0.0f32);
        for c in spots {
            let z = [c.from[0] - zm[0], c.from[1] - zm[1]];
            let w = [c.to[0] - wm[0], c.to[1] - wm[1]];
            // w times the conjugate of z.
            top[0] += w[0] * z[0] + w[1] * z[1];
            top[1] += w[1] * z[0] - w[0] * z[1];
            bottom += z[0] * z[0] + z[1] * z[1];
        }
        if bottom <= f32::EPSILON {
            return Some(Similarity::shift(zm, wm));
        }
        let a = [top[0] / bottom, top[1] / bottom];
        let turned = mul(a, zm);
        Some(Similarity {
            a,
            b: [wm[0] - turned[0], wm[1] - turned[1]],
        })
    }
}

fn mul(a: [f32; 2], z: [f32; 2]) -> [f32; 2] {
    [a[0] * z[0] - a[1] * z[1], a[0] * z[1] + a[1] * z[0]]
}

/// A spot of detail around a point, where it was, in pixels, and its patch.
struct Spot {
    at: [f32; 2],
    patch: Patch,
}

/// A spot found: where it was and where it is, in pixels, and how alike.
#[derive(Debug, Clone, Copy)]
struct Spotted {
    from: [f32; 2],
    to: [f32; 2],
    score: f32,
}

/// Up to `SPOTS` places of `gray`, the full copy, within `reach` pixels of
/// `point` but not on it, with detail every way, the most first, spread
/// `SPOT_SPACING` apart, each with its patch.
fn spots(gray: &Gray, point: [f32; 2], reach: i32) -> Vec<Spot> {
    let ((x, y), _) = gray.nearest(point);
    let mut found: Vec<(f32, i32, i32)> = Vec::new();
    for dy in (-reach..=reach).step_by(3) {
        for dx in (-reach..=reach).step_by(3) {
            let distance = dx * dx + dy * dy;
            if distance < 25 || distance > reach * reach {
                continue;
            }
            let (sx, sy) = (x + dx, y + dy);
            if let Some((deviation, corner)) = gray.detail(sx, sy, SPOT_RADIUS)
                && deviation >= MIN_DEVIATION
                && corner >= MIN_CORNER
            {
                found.push((corner, sx, sy));
            }
        }
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut spots: Vec<Spot> = Vec::new();
    for (_, sx, sy) in found {
        if spots.len() == SPOTS {
            break;
        }
        let near = spots.iter().any(|s| {
            (s.at[0] as i32 - sx).abs() < SPOT_SPACING && (s.at[1] as i32 - sy).abs() < SPOT_SPACING
        });
        if near {
            continue;
        }
        if let Some(patch) = Patch::take(gray, sx, sy, SPOT_RADIUS) {
            // Pixels of the full copy have their centers half a pixel in.
            let at = [sx as f32 + 0.5, sy as f32 + 0.5];
            spots.push(Spot { at, patch });
        }
    }
    spots
}

/// Where the `spots` of `from`, the full copy of a frame, are in `to`'s,
/// each looked for around where `moved` puts it, as it would look turned
/// and grown as `moved` turns and grows it, the ones found clearly.
fn follow_spots(
    from: &Gray,
    to: &Pyramid,
    spots: &[Spot],
    pixels: Pixels,
    moved: Similarity,
) -> Vec<Spotted> {
    let gray = &to.levels[0];
    let (turn, growth) = (moved.turn(), moved.growth());
    let plain = turn.abs() < 1.0 && (growth - 1.0).abs() < 0.02;
    spots
        .iter()
        .filter_map(|spot| {
            let turned;
            let patch = if plain {
                &spot.patch
            } else {
                // Its center, as `Gray` counts pixels.
                let center = [spot.at[0] - 0.5, spot.at[1] - 0.5];
                turned = Patch::turned(from, center, SPOT_RADIUS, turn, growth)?;
                &turned
            };
            let expected = pixels.to_point(moved.apply(spot.at));
            let hit = locate(patch, [0.0, 0.0], gray, expected, SPOT_SEARCH)?;
            if hit.score < MIN_SCORE || !hit.unique {
                return None;
            }
            let found = pixels.of_point(place(patch, [0.0, 0.0], gray, hit));
            Some(Spotted {
                from: spot.at,
                to: found,
                score: hit.score,
            })
        })
        .collect()
}

/// The move, turn, and growth most of the spots found, `spotted`, agree
/// on, where at least `MIN_AGREEING` and half of them do, within reason,
/// with the spots that agree, taking the point at `z` within
/// `CARRIED_REACH` of `expected`. Of as many agreeing on different moves,
/// the one taking the point nearest `expected` is taken.
fn agreed(
    spotted: &[Spotted],
    z: [f32; 2],
    expected: [f32; 2],
) -> Option<(Similarity, Vec<usize>)> {
    if spotted.len() < MIN_AGREEING {
        return None;
    }
    // Every spot alone, and every pair, as a guess, kept by how many agree.
    let mut guesses: Vec<Similarity> = spotted
        .iter()
        .map(|c| Similarity::shift(c.from, c.to))
        .collect();
    for i in 0..spotted.len() {
        for j in i + 1..spotted.len() {
            if let Some(guess) = Similarity::through(&[&spotted[i], &spotted[j]]) {
                guesses.push(guess);
            }
        }
    }
    let agreeing = |guess: &Similarity| -> Vec<usize> {
        (0..spotted.len())
            .filter(|i| guess.miss(&spotted[*i]) <= AGREEMENT)
            .collect()
    };
    let within_reason = |guess: &Similarity| {
        guess.turn().abs() <= MAX_SPOT_TURN
            && (1.0 / MAX_SPOT_GROWTH..=MAX_SPOT_GROWTH).contains(&guess.growth())
    };
    let off = |guess: &Similarity| {
        let at = guess.apply(z);
        (at[0] - expected[0]).hypot(at[1] - expected[1])
    };
    let best = guesses
        .iter()
        .filter(|g| within_reason(g) && off(g) <= CARRIED_REACH)
        .map(|g| (agreeing(g), *g))
        .max_by(|(a, ga), (b, gb)| a.len().cmp(&b.len()).then(off(gb).total_cmp(&off(ga))))?;
    let (agree, _) = best;
    if agree.len() < MIN_AGREEING || 2 * agree.len() < spotted.len() {
        return None;
    }
    let chosen: Vec<&Spotted> = agree.iter().map(|i| &spotted[*i]).collect();
    let fitted = Similarity::through(&chosen)?;
    (within_reason(&fitted) && off(&fitted) <= CARRIED_REACH).then_some((fitted, agree))
}

/// Where the point at `z`, in pixels, went with the spots of `spotted`
/// that agree on `moved`.
fn carried_point(
    moved: Similarity,
    agree: &[usize],
    spotted: &[Spotted],
    pixels: Pixels,
    z: [f32; 2],
) -> Found {
    let score = agree.iter().map(|i| spotted[*i].score).sum::<f32>() / agree.len() as f32;
    Found {
        point: pixels.to_point(moved.apply(z)),
        score,
        round_trip: 0.0,
        turn: moved.turn(),
        growth: moved.growth(),
        unique: true,
    }
}

/// How a point was looked for: where it was, where it was expected, by
/// patches of which sizes, and how far.
struct Looked {
    point: [f32; 2],
    near: [f32; 2],
    sizes: Sizes,
    reach: Reach,
}

/// The point looked for as `looked` says, found at `found` in `to` with
/// `score`, `unique` or not, turned by `turn` degrees and grown by
/// `growth`, with how far looking for it back from there, by patches turned
/// and grown back, expecting it to have moved back as far as it was expected
/// to move, lands from where it started.
#[allow(clippy::too_many_arguments)]
fn check(
    from: &Pyramid,
    to: &Pyramid,
    looked: &Looked,
    found: [f32; 2],
    score: f32,
    unique: bool,
    turn: f32,
    growth: f32,
) -> Found {
    let (point, sizes) = (looked.point, looked.sizes);
    let back = if turn == 0.0 && growth == 1.0 {
        Template::sized(to, found, sizes)
    } else {
        Template::turned(to, found, sizes, -turn, 1.0 / growth)
    };
    let expected = [
        found[0] - (looked.near[0] - point[0]),
        found[1] - (looked.near[1] - point[1]),
    ];
    let round_trip = back
        .and_then(|back| back.find(from, expected, found, looked.reach))
        .map_or(f32::INFINITY, |(back, _, _)| from.pixels_apart(back, point));
    Found {
        point: found,
        score,
        round_trip,
        turn,
        growth,
        unique,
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
    let hit = sharpen(patch, *offset, gray, near, radius, true)?;
    Some(Found {
        point: place(patch, *offset, gray, hit),
        score: hit.score,
        round_trip: 0.0,
        turn: 0.0,
        growth: 1.0,
        unique: true,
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

    /// Follows a point expected where it was.
    fn follow(from: &Pyramid, to: &Pyramid, point: [f32; 2], reach: Reach) -> Option<Found> {
        super::follow(from, to, point, point, reach)
    }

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

    /// A frame 640 wide of marked disks of `radius`, all marked alike, at
    /// `centers`, over a still marked backdrop.
    fn twins(centers: &[[f32; 2]], radius: f32) -> Pyramid {
        let mut rgba = Vec::with_capacity(640 * 360 * 4);
        for y in 0..360 {
            for x in 0..640 {
                let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                let inside = centers
                    .iter()
                    .find(|c| (fx - c[0]).powi(2) + (fy - c[1]).powi(2) < radius * radius);
                let v = match inside {
                    Some(c) => {
                        let (u, w) = (fx - c[0], fy - c[1]);
                        140.0 + 60.0 * (u * 0.31 + 0.4).sin() * (w * 0.23 + 1.1).cos()
                    }
                    None => 110.0 + 20.0 * (fx * 0.013).sin() * (fy * 0.017).cos(),
                };
                let v = v.clamp(0.0, 255.0) as u8;
                rgba.extend_from_slice(&[v, v, v, 255]);
            }
        }
        Pyramid::from_rgba(640, 360, &rgba).unwrap()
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
    fn four_equations_are_solved_or_said_to_have_no_answer() {
        let matrix = [
            [2.0, 1.0, 0.0, 0.0],
            [1.0, 3.0, 1.0, 0.0],
            [0.0, 1.0, 4.0, 1.0],
            [0.0, 0.0, 1.0, 5.0],
        ];
        let solution = solve(matrix, [4.0, 10.0, 18.0, 23.0]).unwrap();
        for (found, wanted) in solution.iter().zip([1.0, 2.0, 3.0, 4.0]) {
            assert!((found - wanted).abs() < 1e-9, "{solution:?}");
        }
        // One equation twice over: no one answer.
        let repeated = [
            [1.0, 2.0, 3.0, 4.0],
            [2.0, 4.0, 6.0, 8.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
        ];
        assert_eq!(solve(repeated, [1.0, 2.0, 3.0, 4.0]), None);
        // Nor where an unknown counts for next to nothing, which would
        // only give a wild guess at it.
        let mut faint = [[0.0; 4]; 4];
        for (i, row) in faint.iter_mut().enumerate() {
            row[i] = if i == 1 { 1e-12 } else { 1.0 };
        }
        assert_eq!(solve(faint, [1.0; 4]), None);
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

    #[test]
    fn of_two_things_alike_the_nearer_is_taken() {
        // Two puppets alike, side by side, both moved a little.
        let from = twins(&[[260.0, 180.0], [340.0, 180.0]], 25.0);
        let to = twins(&[[267.0, 183.0], [347.0, 183.0]], 25.0);
        let point = [345.0, 176.0];
        let found = follow(&from, &to, at(point), Reach::Near).unwrap();
        assert!(found.sure(), "{found:?}");
        assert!(miss(found.point, [352.0, 179.0]) < 0.3, "{found:?}");
    }

    #[test]
    fn a_repeated_pattern_is_not_sure() {
        // Studs every 16 pixels, moved by more than a third of that.
        let studs = |dx: f32| {
            drawn(move |x, y| {
                let (u, w) = ((x - dx).rem_euclid(16.0) - 8.0, y.rem_euclid(16.0) - 8.0);
                if u * u + w * w < 25.0 { 180.0 } else { 90.0 }
            })
        };
        for dx in [6.0, 9.0] {
            let found = follow(&studs(0.0), &studs(dx), [0.5, 0.5], Reach::Near);
            assert!(found.is_none_or(|f| !f.sure()), "{dx}: {found:?}");
        }
    }

    #[test]
    fn a_point_expected_farther_on_is_found_there() {
        // Moved farther than a point is looked for around where it was, as
        // fast as it moved the frame before.
        let center = [200.0, 180.0];
        let moved = [320.0, 186.0];
        let from = object(640, center, 40.0, 0.0, 1.0);
        let to = object(640, moved, 40.0, 0.0, 1.0);
        let expected = at([center[0] + 112.0, center[1]]);
        let found = super::follow(&from, &to, at(center), expected, Reach::Near).unwrap();
        assert!(found.sure(), "{found:?}");
        assert!(miss(found.point, moved) < 0.3, "{found:?}");
        // Without that, it is lost rather than mistaken.
        let found = follow(&from, &to, at(center), Reach::Near);
        assert!(
            found.is_none_or(|f| !f.sure() || miss(f.point, moved) < 0.5),
            "{found:?}"
        );
        // Expected farther on, but stopped where it was: found there.
        let still = object(640, center, 40.0, 0.0, 1.0);
        let found = super::follow(&from, &still, at(center), expected, Reach::Near).unwrap();
        assert!(found.sure(), "{found:?}");
        assert!(miss(found.point, center) < 0.3, "{found:?}");
    }

    /// Markings that do not repeat, as printed or painted ones seldom do:
    /// shades at random on a grid five pixels apart, blended between, at
    /// `u`, `w`.
    fn speckle(u: f32, w: f32) -> f32 {
        let shade = |i: i32, j: i32| {
            let h = (i.wrapping_mul(73_856_093) ^ j.wrapping_mul(19_349_663)) as u32;
            (h.wrapping_mul(2_654_435_761) >> 24) as f32
        };
        let (x, y) = (u / 5.0 + 100.0, w / 5.0 + 100.0);
        let (i, j) = (x.floor() as i32, y.floor() as i32);
        let (fx, fy) = (x - x.floor(), y - y.floor());
        let top = shade(i, j) * (1.0 - fx) + shade(i + 1, j) * fx;
        let bottom = shade(i, j + 1) * (1.0 - fx) + shade(i + 1, j + 1) * fx;
        60.0 + 0.55 * (top * (1.0 - fy) + bottom * fy)
    }

    #[test]
    fn a_point_partly_hidden_is_carried_by_the_detail_still_seen() {
        let center = [320.0, 180.0];
        let moved = [326.0, 183.0];
        let point = [center[0] + 6.0, center[1] - 2.0];
        let frame = |at: [f32; 2], card: bool| {
            drawn(move |x, y| {
                let (u, w) = (x - at[0], y - at[1]);
                // A plain card over half the patch around the point.
                if card && x > at[0] + 7.0 && (y - at[1]).abs() < 60.0 {
                    128.0
                } else if u * u + w * w < 60.0 * 60.0 {
                    speckle(u, w)
                } else {
                    110.0 + 45.0 * (x * 0.09).sin() * (y * 0.11).cos()
                }
            })
        };
        let (from, to) = (frame(center, false), frame(moved, true));
        // By the picture around it alone, it is not found clearly.
        let alone = follow_one(&from, &to, at(point), at(point), Reach::Near);
        assert!(
            alone.is_none_or(|f| !f.sure() || f.score < TRUSTED_SCORE),
            "{alone:?}"
        );
        let truth = [point[0] + 6.0, point[1] + 3.0];
        let found = follow(&from, &to, at(point), Reach::Near).unwrap();
        assert!(found.sure(), "{found:?}");
        assert!(miss(found.point, truth) < 0.5, "{found:?}");
    }

    #[test]
    fn spots_do_not_carry_a_point_far_from_where_it_was_expected() {
        // Hidden entirely, with something like it a little way off.
        let center = [320.0, 180.0];
        let point = [center[0] + 6.0, center[1] - 2.0];
        let from = drawn(move |x, y| {
            let (u, w) = (x - center[0], y - center[1]);
            if u * u + w * w < 60.0 * 60.0 {
                speckle(u, w)
            } else {
                110.0
            }
        });
        let to = drawn(move |x, y| {
            // The same markings, 20 pixels down, where it is not expected.
            let (u, w) = (x - center[0], y - center[1] - 20.0);
            if (x - point[0]).abs() < 25.0 && (y - point[1]).abs() < 25.0 {
                128.0
            } else if u * u + w * w < 60.0 * 60.0 {
                speckle(u, w)
            } else {
                110.0
            }
        });
        let found = follow(&from, &to, at(point), Reach::Near);
        assert!(found.is_none_or(|f| !f.sure()), "{found:?}");
    }

    #[test]
    fn the_spots_around_a_point_agree_on_how_it_turned() {
        // Spots moved, turned 20 degrees, and grown a tenth about (100,
        // 50), with one gone astray.
        let (sin, cos) = 20f32.to_radians().sin_cos();
        let moved = |z: [f32; 2]| {
            let (dx, dy) = (z[0] - 100.0, z[1] - 50.0);
            [
                103.0 + 1.1 * (cos * dx - sin * dy),
                52.0 + 1.1 * (sin * dx + cos * dy),
            ]
        };
        let mut spotted: Vec<Spotted> = [[90.0, 40.0], [112.0, 45.0], [95.0, 62.0], [108.0, 58.0]]
            .into_iter()
            .map(|from| Spotted {
                from,
                to: moved(from),
                score: 0.9,
            })
            .collect();
        spotted.push(Spotted {
            from: [100.0, 35.0],
            to: [140.0, 10.0],
            score: 0.9,
        });
        let (fitted, agree) = agreed(&spotted, [100.0, 50.0], [100.0, 50.0]).unwrap();
        assert_eq!(agree, vec![0, 1, 2, 3]);
        assert!((fitted.turn() - 20.0).abs() < 0.01, "{fitted:?}");
        assert!((fitted.growth() - 1.1).abs() < 0.001, "{fitted:?}");
        let at = fitted.apply([100.0, 50.0]);
        assert!(
            (at[0] - 103.0).abs() < 0.01 && (at[1] - 52.0).abs() < 0.01,
            "{at:?}"
        );
        // Too few agreeing to go by.
        let none = agreed(&spotted[3..], [100.0, 50.0], [100.0, 50.0]);
        assert_eq!(none.map(|(_, a)| a), None);
    }
}
