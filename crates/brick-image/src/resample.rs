//! Planes of samples scaled to another size, and turned upright.

use crate::decode::Plane;
use crate::{parallel, pool};

/// For each sample of a row or column scaled to a new size, the samples it
/// is made of and how much each counts.
struct Axis {
    taps: usize,
    index: Vec<usize>,
    weight: Vec<f32>,
}

impl Axis {
    /// `out` samples spanning `extent` pixels, made from `len` samples
    /// each spanning `step` pixels, by a triangle filter as wide as the
    /// larger of the two spacings, so shrinking takes in every sample and
    /// growing blends the two nearest.
    fn new(out: usize, len: usize, step: f64, extent: f64) -> Self {
        let out_step = extent / out as f64;
        let ratio = (out_step / step).max(1.0);
        let taps = 2 * ratio.ceil() as usize + 1;
        let mut index = Vec::with_capacity(out * taps);
        let mut weight = Vec::with_capacity(out * taps);
        let last = len as isize - 1;
        for j in 0..out {
            let center = (j as f64 + 0.5) * out_step / step - 0.5;
            let first = (center - ratio).floor() as isize + 1;
            let start = weight.len();
            let mut sum = 0.0;
            for t in 0..taps as isize {
                let i = first + t;
                let w = (1.0 - (i as f64 - center).abs() / ratio).max(0.0);
                index.push(i.clamp(0, last) as usize);
                weight.push(w as f32);
                sum += w;
            }
            for w in &mut weight[start..] {
                *w = (f64::from(*w) / sum) as f32;
            }
        }
        Self {
            taps,
            index,
            weight,
        }
    }

    /// The samples sample `j` is made of, and their weights.
    fn taps(&self, j: usize) -> impl Iterator<Item = (usize, f32)> + '_ {
        let at = j * self.taps;
        self.index[at..at + self.taps]
            .iter()
            .copied()
            .zip(self.weight[at..at + self.taps].iter().copied())
    }
}

/// What a plane is scaled to: `width` by `height` samples spanning
/// `extent` pixels of the picture across and down.
pub struct Target {
    pub width: usize,
    pub height: usize,
    pub extent: (f64, f64),
}

/// Scales a plane to a target a row at a time.
pub struct Resampler<'a> {
    plane: &'a Plane,
    across: Axis,
    down: Axis,
    /// Whether the target is the plane as it is.
    same: bool,
}

impl<'a> Resampler<'a> {
    pub fn new(plane: &'a Plane, target: &Target) -> Self {
        Self {
            plane,
            across: Axis::new(target.width, plane.width, plane.step.0, target.extent.0),
            down: Axis::new(target.height, plane.height, plane.step.1, target.extent.1),
            same: plane.width == target.width
                && plane.height == target.height
                && plane.step.0 * target.width as f64 == target.extent.0
                && plane.step.1 * target.height as f64 == target.extent.1,
        }
    }

    /// Writes the target's row `y` to `line`, using `column` to work in.
    pub fn row(&self, y: usize, line: &mut [u8], column: &mut Vec<f32>) {
        let plane = self.plane;
        if self.same {
            line.copy_from_slice(&plane.data[y * plane.stride..][..line.len()]);
            return;
        }
        // Down first, the rows this one is made of blended into one, then
        // across.
        column.clear();
        column.resize(plane.width, 0.5);
        for (row, w) in self.down.taps(y) {
            let source = &plane.data[row * plane.stride..][..plane.width];
            for (sum, &sample) in column.iter_mut().zip(source) {
                *sum += w * f32::from(sample);
            }
        }
        for (j, pixel) in line.iter_mut().enumerate() {
            let sum: f32 = self.across.taps(j).map(|(x, w)| w * column[x]).sum();
            *pixel = sum.clamp(0.0, 255.0) as u8;
        }
    }
}

/// Each plane scaled to its target, all of them side by side on every core.
pub fn resample(jobs: &[(&Plane, Target)]) -> Vec<Vec<u8>> {
    let mut outs: Vec<Vec<u8>> = jobs
        .iter()
        .map(|(_, target)| pool::BYTES.filled(target.width * target.height, 0))
        .collect();
    let resamplers: Vec<Resampler> = jobs
        .iter()
        .map(|(plane, target)| Resampler::new(plane, target))
        .collect();
    // Bands of rows of every plane, as many as keep every core busy.
    let rows_total: usize = jobs.iter().map(|(_, t)| t.height).sum();
    let rows = rows_total.div_ceil(parallel::threads() * 3).max(1);
    let mut bands = Vec::new();
    for (j, out) in outs.iter_mut().enumerate() {
        let width = jobs[j].1.width;
        for (b, band) in out.chunks_mut(rows * width).enumerate() {
            bands.push((j, b * rows, band));
        }
    }
    parallel::each(bands, |(j, first, band)| {
        let mut column = Vec::new();
        let width = jobs[j].1.width;
        for (i, line) in band.chunks_exact_mut(width).enumerate() {
            resamplers[j].row(first + i, line, &mut column);
        }
    });
    outs
}

/// RGBA pixels scaled to `width` by `height`, every pixel opaque.
pub fn resample_rgba(
    rgba: &[u8],
    (in_width, in_height): (usize, usize),
    width: usize,
    height: usize,
) -> Vec<u8> {
    let across = Axis::new(width, in_width, 1.0, in_width as f64);
    let down = Axis::new(height, in_height, 1.0, in_height as f64);
    let mut out = pool::BYTES.filled(width * height * 4, 255);
    let rows = height.div_ceil(parallel::threads() * 3).max(1);
    let bands: Vec<_> = out.chunks_mut(rows * width * 4).enumerate().collect();
    parallel::each(bands, |(b, band)| {
        let mut column = vec![0f32; in_width * 4];
        for (i, line) in band.chunks_exact_mut(width * 4).enumerate() {
            column.fill(0.5);
            for (row, w) in down.taps(b * rows + i) {
                let source = &rgba[row * in_width * 4..][..in_width * 4];
                for (sum, &value) in column.iter_mut().zip(source) {
                    *sum += w * f32::from(value);
                }
            }
            for (j, pixel) in line.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let mut sums = [0f32; 3];
                for (x, w) in across.taps(j) {
                    let from = &column[x * 4..x * 4 + 3];
                    for (sum, value) in sums.iter_mut().zip(from) {
                        *sum += w * value;
                    }
                }
                for (channel, sum) in pixel.iter_mut().zip(sums) {
                    *channel = sum.clamp(0.0, 255.0) as u8;
                }
            }
        }
    });
    out
}

/// A plane of `width` by `height` samples turned by an Exif orientation, 1
/// to 8, so it stands upright. Returns it with its new width and height.
pub fn orient(
    plane: Vec<u8>,
    width: usize,
    height: usize,
    orientation: u8,
) -> (Vec<u8>, usize, usize) {
    if !(2..=8).contains(&orientation) {
        return (plane, width, height);
    }
    let turned = orientation >= 5;
    let (out_width, out_height) = if turned {
        (height, width)
    } else {
        (width, height)
    };
    let mut out = pool::BYTES.filled(plane.len(), 0);
    // For each sample upright, where it is in the plane.
    let source = |x: usize, y: usize| -> (usize, usize) {
        match orientation {
            2 => (width - 1 - x, y),
            3 => (width - 1 - x, height - 1 - y),
            4 => (x, height - 1 - y),
            5 => (y, x),
            6 => (y, height - 1 - x),
            7 => (width - 1 - y, height - 1 - x),
            _ => (width - 1 - y, x),
        }
    };
    let rows = out_height.div_ceil(parallel::threads() * 2).max(1);
    let bands: Vec<_> = out.chunks_mut(rows * out_width).enumerate().collect();
    parallel::each(bands, |(b, band)| {
        for (i, line) in band.chunks_exact_mut(out_width).enumerate() {
            let y = b * rows + i;
            for (x, pixel) in line.iter_mut().enumerate() {
                let (sx, sy) = source(x, y);
                *pixel = plane[sy * width + sx];
            }
        }
    });
    pool::BYTES.give(plane);
    (out, out_width, out_height)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(plane: &Plane, width: usize, height: usize, extent: (f64, f64)) -> Vec<u8> {
        let target = Target {
            width,
            height,
            extent,
        };
        resample(&[(plane, target)]).remove(0)
    }

    fn plane(width: usize, height: usize, data: Vec<u8>, step: f64) -> Plane {
        Plane {
            data,
            stride: width,
            width,
            height,
            step: (step, step),
        }
    }

    #[test]
    fn a_flat_plane_stays_flat() {
        let flat = plane(40, 30, vec![77; 1200], 1.0);
        let out = one(&flat, 13, 9, (40.0, 30.0));
        assert!(out.iter().all(|&v| v == 77), "{out:?}");
        let out = one(&flat, 80, 60, (40.0, 30.0));
        assert!(out.iter().all(|&v| v == 77));
    }

    #[test]
    fn halving_averages_pairs() {
        // Columns of 0 and 200, halved across: each sample is the mean.
        let data = (0..16 * 4)
            .map(|i| if i % 2 == 0 { 0 } else { 200 })
            .collect();
        let stripes = plane(16, 4, data, 1.0);
        let out = one(&stripes, 8, 4, (16.0, 4.0));
        // The middle samples take in their two neighbors too, evenly.
        assert!(out[1..7].iter().all(|&v| v.abs_diff(100) <= 1), "{out:?}");
    }

    #[test]
    fn chroma_at_half_size_is_grown_to_the_picture() {
        // A chroma plane half the picture's width, each sample spanning
        // two pixels: 0 on the left, 200 on the right.
        let data = (0..8 * 2)
            .map(|i| if i % 8 < 4 { 0 } else { 200 })
            .collect();
        let chroma = Plane {
            data,
            stride: 8,
            width: 8,
            height: 2,
            step: (2.0, 1.0),
        };
        let out = one(&chroma, 16, 2, (16.0, 2.0));
        assert_eq!(&out[..6], [0; 6]);
        assert_eq!(&out[10..16], [200; 6]);
        // Blended where they meet.
        assert!(out[7] > 0 && out[7] < 200 && out[8] > 0 && out[8] < 200);
    }

    #[test]
    fn the_same_size_is_copied() {
        let data: Vec<u8> = (0..12).collect();
        let source = Plane {
            data: [&data[..4], &[9, 9], &data[4..8], &[9, 9], &data[8..]].concat(),
            stride: 6,
            width: 4,
            height: 3,
            step: (1.0, 1.0),
        };
        assert_eq!(one(&source, 4, 3, (4.0, 3.0)), data);
    }

    #[test]
    fn orientations_turn_the_plane_upright() {
        // 1 2 3
        // 4 5 6
        let plane = vec![1, 2, 3, 4, 5, 6];
        let turn = |o| orient(plane.clone(), 3, 2, o);
        assert_eq!(turn(1), (plane.clone(), 3, 2));
        assert_eq!(turn(2), (vec![3, 2, 1, 6, 5, 4], 3, 2));
        assert_eq!(turn(3), (vec![6, 5, 4, 3, 2, 1], 3, 2));
        assert_eq!(turn(4), (vec![4, 5, 6, 1, 2, 3], 3, 2));
        assert_eq!(turn(5), (vec![1, 4, 2, 5, 3, 6], 2, 3));
        // A quarter turn clockwise.
        assert_eq!(turn(6), (vec![4, 1, 5, 2, 6, 3], 2, 3));
        assert_eq!(turn(7), (vec![6, 3, 5, 2, 4, 1], 2, 3));
        assert_eq!(turn(8), (vec![3, 6, 2, 5, 1, 4], 2, 3));
    }
}
