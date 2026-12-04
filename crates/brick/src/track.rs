//! Following a point of the picture from one frame to the next (AT35): the
//! patch of picture around the point in one frame is looked for in the
//! next, near where it was, by normalized cross correlation, first in small
//! copies of both frames so a point that moved far is still found, then in
//! larger ones to place it exactly.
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

/// How far, in shades of gray from 0 to 255, a patch's pixels must differ
/// from its average on the whole for it to be found by.
const MIN_DEVIATION: f32 = 2.0;

/// How many smaller copies of a frame are kept, each half the size of the
/// one before.
const LEVELS: usize = 3;

/// How far the patch reaches from the point, in pixels of each copy,
/// smallest copy first. The smallest copy's patch reaches farthest, in
/// pixels of the full frame, to find the point roughly; the largest copy's
/// reaches least, so what moves around the point matters least.
const PATCH_RADII: [i32; LEVELS] = [6, 8, 10];

/// How far from where it was the point is looked for in the smallest copy,
/// in its pixels: a quarter of the full frame's, so an eighth of its width
/// either way.
const SEARCH_RADIUS: i32 = 20;

/// How far the larger copies look around where the smaller one found it.
const REFINE_RADIUS: i32 = 3;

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
}

/// Where a point was found, and how alike the picture around it is to the
/// picture around where it was, from -1 to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Found {
    pub point: [f32; 2],
    pub score: f32,
}

impl Found {
    /// Whether it is alike enough to count (`MIN_SCORE`).
    pub fn sure(&self) -> bool {
        self.score >= MIN_SCORE
    }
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
}

/// Where the point `point` of `from` is in `to`, looked for near where it
/// was in `from`. Nothing when the point is too near the edge of the frame
/// or its patch is too plain to be found by.
pub fn follow(from: &Pyramid, to: &Pyramid, point: [f32; 2]) -> Option<Found> {
    // Where the point was found so far, from 0 to 1, and in which copy.
    let mut guess: Option<([f32; 2], usize)> = None;
    let mut found = None;
    for level in (0..LEVELS).rev() {
        let (source, target) = (&from.levels[level], &to.levels[level]);
        let radius = PATCH_RADII[LEVELS - 1 - level];
        let (x, y) = pixel(source, point);
        let Some(patch) = Patch::take(source, x, y, radius) else {
            // Too near the edge, or too plain, in this copy. A larger copy
            // may still hold it.
            continue;
        };
        let (search, (gx, gy)) = match guess {
            // A pixel of the copy it was found in spans this many of this
            // copy's.
            Some((at, from_level)) => {
                (REFINE_RADIUS << (from_level - level - 1), pixel(target, at))
            }
            None => (SEARCH_RADIUS << (LEVELS - 1 - level), pixel(target, point)),
        };
        let Some(((bx, by), score)) = patch.best(target, gx, gy, search) else {
            continue;
        };
        guess = Some((
            [
                (bx as f32 + 0.5) / target.width as f32,
                (by as f32 + 0.5) / target.height as f32,
            ],
            level,
        ));
        if level == 0 {
            found = Some(subpixel(&patch, target, bx, by, score));
        }
    }
    found
}

/// The pixel of `gray` at `point`, from 0 to 1.
fn pixel(gray: &Gray, point: [f32; 2]) -> (i32, i32) {
    (
        (point[0] * gray.width as f32 - 0.5).round() as i32,
        (point[1] * gray.height as f32 - 0.5).round() as i32,
    )
}

/// The place of the best score to a fraction of a pixel, from the scores
/// beside it, as a point from 0 to 1.
fn subpixel(patch: &Patch, gray: &Gray, x: i32, y: i32, score: f32) -> Found {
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
    let dx = offset(patch.score(gray, x - 1, y), patch.score(gray, x + 1, y));
    let dy = offset(patch.score(gray, x, y - 1), patch.score(gray, x, y + 1));
    Found {
        point: [
            (x as f32 + dx + 0.5) / gray.width as f32,
            (y as f32 + dy + 0.5) / gray.height as f32,
        ],
        score,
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

    #[test]
    fn finds_a_point_that_moved() {
        let from = pyramid(640, 360, 0.0, 0.0);
        for (dx, dy) in [(0.0, 0.0), (3.0, -2.0), (25.0, 10.0), (-60.0, 35.0)] {
            let to = pyramid(640, 360, dx, dy);
            let point = [0.5, 0.5];
            let found = follow(&from, &to, point).expect("the patch has detail");
            assert!(found.sure(), "{dx},{dy}: {found:?}");
            let moved = [
                (found.point[0] - point[0]) * 640.0,
                (found.point[1] - point[1]) * 360.0,
            ];
            assert!((moved[0] - dx).abs() < 0.75, "{dx},{dy}: {moved:?}");
            assert!((moved[1] - dy).abs() < 0.75, "{dx},{dy}: {moved:?}");
        }
    }

    #[test]
    fn frames_of_other_sizes_line_up() {
        // A live view frame at twice the size of the frame it follows from.
        let from = pyramid(640, 360, 0.0, 0.0);
        let to = pyramid(1280, 720, 20.0, 10.0);
        let found = follow(&from, &to, [0.4, 0.6]).unwrap();
        assert!(found.sure());
        assert!((found.point[0] - (0.4 + 20.0 / 640.0)).abs() < 0.003);
        assert!((found.point[1] - (0.6 + 10.0 / 360.0)).abs() < 0.003);
    }

    #[test]
    fn plain_patches_and_edges_are_not_followed() {
        let gray = vec![90u8; 320 * 240 * 4];
        let plain = Pyramid::from_rgba(320, 240, &gray).unwrap();
        assert_eq!(follow(&plain, &plain, [0.5, 0.5]), None);
        let busy = pyramid(640, 360, 0.0, 0.0);
        assert_eq!(follow(&busy, &busy, [0.0, 0.0]), None);
    }

    #[test]
    fn something_else_is_not_sure() {
        let from = pyramid(640, 360, 0.0, 0.0);
        let rgba: Vec<u8> = (0..640 * 360 * 4)
            .map(|i: u32| (i.wrapping_mul(2_654_435_761) >> 24) as u8)
            .collect();
        let noise = Pyramid::from_rgba(640, 360, &rgba).unwrap();
        let found = follow(&from, &noise, [0.5, 0.5]);
        assert!(found.is_none_or(|f| !f.sure()), "{found:?}");
    }
}
