//! What the scopes measure of a picture: how many of its pixels are at each
//! level of brightness, over all of it (CT12) and from left to right (CT13).

use crate::Picture;

/// The most pixels sampled for one scope. Larger pictures are sampled
/// evenly, which keeps the shape while keeping the work fast.
const MAX_SAMPLES: usize = 1 << 16;
/// Columns across the luma waveform.
pub const WAVEFORM_COLUMNS: usize = 256;
/// Columns across each channel of the parade.
pub const PARADE_COLUMNS: usize = 128;
/// Brightness levels down a waveform.
pub const LEVELS: usize = 128;

/// A part of a picture, its edges given from 0 to 1 across and down it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Crop {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

/// How many sampled pixels have each brightness, from 0 to 255.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Counts {
    /// Brightness as the eye sees it (Rec. 709 luma).
    pub luma: [u32; 256],
    pub channels: [[u32; 256]; 3],
    pub samples: u32,
    /// Pixels with every channel at 0: shadows with no detail left.
    pub crushed: u32,
    /// Pixels with any channel at 255: highlights that have lost detail in
    /// at least one color.
    pub blown: u32,
}

impl Counts {
    /// The share of the picture with crushed shadows, from 0 to 1.
    pub fn crushed_share(&self) -> f32 {
        share(self.crushed, self.samples)
    }

    /// The share of the picture with blown highlights, from 0 to 1.
    pub fn blown_share(&self) -> f32 {
        share(self.blown, self.samples)
    }
}

fn share(count: u32, samples: u32) -> f32 {
    if samples == 0 {
        0.0
    } else {
        count as f32 / samples as f32
    }
}

/// The pixels sampled from the part of a picture inside a crop: every
/// `step`th pixel across and down, so at most MAX_SAMPLES.
struct Sampling {
    left: usize,
    right: usize,
    top: usize,
    bottom: usize,
    step: usize,
}

impl Sampling {
    /// The sampling of the part of `picture` inside `crop`, or `None`
    /// when the picture is empty or too short for its size.
    fn new(picture: Picture<'_>, crop: Crop) -> Option<Self> {
        let Picture {
            width,
            height,
            pixels,
        } = picture;
        if width == 0 || height == 0 || pixels.len() < width * height * 4 {
            return None;
        }
        let span = |from: f32, to: f32, size: usize| {
            let start = ((from.clamp(0.0, 1.0) * size as f32) as usize).min(size - 1);
            let end = ((to.clamp(0.0, 1.0) * size as f32).ceil() as usize).clamp(start + 1, size);
            (start, end)
        };
        let (left, right) = span(crop.left, crop.right, width);
        let (top, bottom) = span(crop.top, crop.bottom, height);
        let area = (right - left) * (bottom - top);
        let step = (area as f64 / MAX_SAMPLES as f64).sqrt().ceil().max(1.0) as usize;
        Some(Self {
            left,
            right,
            top,
            bottom,
            step,
        })
    }

    /// Calls `f` with each sampled pixel's place across the crop, from 0 to
    /// 1, and its red, green, and blue.
    fn each(&self, picture: Picture<'_>, mut f: impl FnMut(f32, [u8; 3])) {
        let span = (self.right - self.left) as f32;
        for y in (self.top..self.bottom).step_by(self.step) {
            let row = &picture.pixels[y * picture.width * 4..(y + 1) * picture.width * 4];
            for x in (self.left..self.right).step_by(self.step) {
                let across = (x - self.left) as f32 / span;
                f(across, [row[x * 4], row[x * 4 + 1], row[x * 4 + 2]]);
            }
        }
    }
}

/// Counts the part of `picture` inside `crop`.
pub fn count(picture: Picture<'_>, crop: Crop) -> Counts {
    let mut counts = Counts {
        luma: [0; 256],
        channels: [[0; 256]; 3],
        samples: 0,
        crushed: 0,
        blown: 0,
    };
    let Some(sampling) = Sampling::new(picture, crop) else {
        return counts;
    };
    sampling.each(picture, |_, [r, g, b]| {
        counts.channels[0][r as usize] += 1;
        counts.channels[1][g as usize] += 1;
        counts.channels[2][b as usize] += 1;
        counts.luma[luma(r, g, b) as usize] += 1;
        counts.samples += 1;
        if r == 0 && g == 0 && b == 0 {
            counts.crushed += 1;
        }
        if r == 255 || g == 255 || b == 255 {
            counts.blown += 1;
        }
    });
    counts
}

/// How many sampled pixels of each column of the picture are at each level
/// of brightness, for each plane: luma for the waveform, or red, green, and
/// blue for the parade.
#[derive(Debug)]
pub struct Trace {
    pub columns: usize,
    /// For each plane, `columns` by LEVELS counts, a column at a time from
    /// the left, darkest level first.
    pub planes: Vec<Vec<u32>>,
    /// How many samples fell in each column.
    pub per_column: Vec<u32>,
}

impl Trace {
    /// How many of `column`'s samples are at `level` in `plane`.
    pub fn at(&self, plane: usize, column: usize, level: usize) -> u32 {
        self.planes[plane][column * LEVELS + level]
    }
}

/// Traces the waveform of the part of `picture` inside `crop`: luma
/// alone, or each channel for the parade.
pub fn trace(picture: Picture<'_>, crop: Crop, parade: bool) -> Trace {
    let (columns, planes) = if parade {
        (PARADE_COLUMNS, 3)
    } else {
        (WAVEFORM_COLUMNS, 1)
    };
    let mut trace = Trace {
        columns,
        planes: vec![vec![0; columns * LEVELS]; planes],
        per_column: vec![0; columns],
    };
    let Some(sampling) = Sampling::new(picture, crop) else {
        return trace;
    };
    let level = |value: u8| value as usize * LEVELS / 256;
    sampling.each(picture, |across, [r, g, b]| {
        let column = ((across * columns as f32) as usize).min(columns - 1);
        trace.per_column[column] += 1;
        let base = column * LEVELS;
        if parade {
            for (plane, value) in [r, g, b].into_iter().enumerate() {
                trace.planes[plane][base + level(value)] += 1;
            }
        } else {
            trace.planes[0][base + level(luma(r, g, b))] += 1;
        }
    });
    trace
}

/// Rec. 709 luma in whole numbers. The weights add up to 256, so white is
/// 255.
fn luma(r: u8, g: u8, b: u8) -> u8 {
    ((54 * u32::from(r) + 183 * u32::from(g) + 19 * u32::from(b)) >> 8) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    fn whole() -> Crop {
        Crop {
            left: 0.0,
            top: 0.0,
            right: 1.0,
            bottom: 1.0,
        }
    }

    fn pixels(pixels: &[[u8; 3]]) -> Vec<u8> {
        pixels
            .iter()
            .flat_map(|&[r, g, b]| [r, g, b, 255])
            .collect()
    }

    fn picture(pixels: &[u8], width: usize, height: usize) -> Picture<'_> {
        Picture {
            width,
            height,
            pixels,
        }
    }

    /// The level a column's samples are all at, if they are.
    fn only_level(trace: &Trace, plane: usize, column: usize) -> Option<usize> {
        let levels: Vec<usize> = (0..LEVELS)
            .filter(|&level| trace.at(plane, column, level) > 0)
            .collect();
        match levels[..] {
            [level] => Some(level),
            _ => None,
        }
    }

    #[test]
    fn counts_every_channel_and_luma() {
        let rgba = pixels(&[[255, 255, 255], [0, 0, 0], [255, 0, 0], [128, 128, 128]]);
        let counts = count(picture(&rgba, 2, 2), whole());
        assert_eq!(counts.samples, 4);
        assert_eq!(counts.luma[255], 1);
        assert_eq!(counts.luma[0], 1);
        assert_eq!(counts.luma[luma(255, 0, 0) as usize], 1);
        assert_eq!(counts.channels[0][255], 2);
        assert_eq!(counts.channels[1][0], 2);
        assert_eq!(counts.channels[2][128], 1);
    }

    #[test]
    fn luma_spans_black_to_white() {
        assert_eq!(luma(0, 0, 0), 0);
        assert_eq!(luma(255, 255, 255), 255);
        // Green looks brighter than red, and red than blue.
        assert!(luma(0, 200, 0) > luma(200, 0, 0));
        assert!(luma(200, 0, 0) > luma(0, 0, 200));
    }

    #[test]
    fn clipping_counts_crushed_and_blown_pixels() {
        // A pure red is blown in red but not crushed: it still has a
        // channel above black.
        let rgba = pixels(&[[0, 0, 0], [255, 0, 0], [10, 10, 10], [200, 200, 200]]);
        let counts = count(picture(&rgba, 4, 1), whole());
        assert_eq!(counts.crushed, 1);
        assert_eq!(counts.blown, 1);
        assert_eq!(counts.crushed_share(), 0.25);
        assert_eq!(counts.blown_share(), 0.25);
    }

    #[test]
    fn only_the_crop_is_counted() {
        // Left half black, right half white.
        let rgba = pixels(&[[0, 0, 0], [255, 255, 255], [0, 0, 0], [255, 255, 255]]);
        let right = Crop {
            left: 0.5,
            ..whole()
        };
        let counts = count(picture(&rgba, 2, 2), right);
        assert_eq!(counts.samples, 2);
        assert_eq!(counts.luma[255], 2);
        assert_eq!(counts.crushed, 0);
    }

    #[test]
    fn large_pictures_are_sampled() {
        let (width, height) = (1000, 1000);
        let rgba = vec![100; width * height * 4];
        let counts = count(picture(&rgba, width, height), whole());
        assert!(counts.samples as usize <= MAX_SAMPLES);
        assert!(counts.samples as usize > MAX_SAMPLES / 2);
        assert_eq!(counts.luma[100], counts.samples);
    }

    #[test]
    fn an_empty_picture_counts_nothing() {
        let counts = count(picture(&[], 0, 0), whole());
        assert_eq!(counts.samples, 0);
        assert_eq!(counts.blown_share(), 0.0);
        // Too few bytes for its size.
        assert_eq!(count(picture(&[0; 4], 2, 2), whole()).samples, 0);
    }

    #[test]
    fn the_waveform_keeps_left_and_right() {
        // Black on the left, white on the right.
        let rgba = pixels(&[[0, 0, 0], [255, 255, 255]]);
        let trace = trace(picture(&rgba, 2, 1), whole(), false);
        assert_eq!(trace.planes.len(), 1);
        assert_eq!(only_level(&trace, 0, 0), Some(0));
        let right = WAVEFORM_COLUMNS / 2;
        assert_eq!(only_level(&trace, 0, right), Some(LEVELS - 1));
        assert_eq!(trace.per_column.iter().sum::<u32>(), 2);
    }

    #[test]
    fn the_parade_traces_each_channel() {
        let rgba = pixels(&[[255, 128, 0]]);
        let trace = trace(picture(&rgba, 1, 1), whole(), true);
        assert_eq!(trace.planes.len(), 3);
        assert_eq!(only_level(&trace, 0, 0), Some(LEVELS - 1));
        assert_eq!(only_level(&trace, 1, 0), Some(LEVELS / 2));
        assert_eq!(only_level(&trace, 2, 0), Some(0));
    }

    #[test]
    fn the_waveform_follows_the_crop() {
        // Only the white right half is traced, across the whole width.
        let rgba = pixels(&[[0, 0, 0], [255, 255, 255]]);
        let right = Crop {
            left: 0.5,
            ..whole()
        };
        let trace = trace(picture(&rgba, 2, 1), right, false);
        assert_eq!(only_level(&trace, 0, 0), Some(LEVELS - 1));
    }
}
