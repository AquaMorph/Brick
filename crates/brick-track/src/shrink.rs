//! Turning a frame's pixels gray and to the width frames are compared at
//! (AT35), in one pass, keeping the fractions of a shade the average of
//! several pixels has.

use std::cmp::Ordering;

use super::Gray;

/// How much of each row or column of a picture goes into each of a copy of
/// another size.
struct Shares {
    /// For each of the copy's, the first of the picture's that goes into it.
    firsts: Vec<usize>,
    /// How many of the picture's in turn go into each, the same for all, so
    /// they are quick to go through; some may count for nothing.
    each: usize,
    /// `each` weights for each of the copy's, in turn.
    weights: Vec<f32>,
}

impl Shares {
    /// From `from` rows or columns to `to`: each the average of those it
    /// covers when the copy is smaller, and blended from the two it is
    /// between when it is larger.
    fn new(from: usize, to: usize) -> Shares {
        let scale = from as f32 / to as f32;
        let each = match from.cmp(&to) {
            Ordering::Less => 2.min(from),
            Ordering::Equal => 1,
            Ordering::Greater => (scale.ceil() as usize + 1).min(from),
        };
        let mut firsts = Vec::with_capacity(to);
        let mut weights = Vec::with_capacity(to * each);
        for i in 0..to {
            // What it covers, or, for a larger copy, the pixel's width
            // around its middle, which reaches into the two it is between
            // by as much as it is near each.
            let (start, end) = if from > to {
                (i as f32 * scale, (i + 1) as f32 * scale)
            } else {
                let middle = (i as f32 + 0.5) * scale;
                let start = (middle - 0.5).clamp(0.0, (from - 1) as f32);
                (start, start + 1.0)
            };
            let first = (start as usize).min(from - each);
            firsts.push(first);
            weights.extend((first..first + each).map(|k| {
                let covered = end.min((k + 1) as f32) - start.max(k as f32);
                covered.max(0.0) / (end - start)
            }));
        }
        Shares {
            firsts,
            each,
            weights,
        }
    }

    fn iter(&self) -> impl Iterator<Item = (usize, &[f32])> {
        let weights = self.weights.chunks_exact(self.each);
        self.firsts.iter().copied().zip(weights)
    }

    /// Adds `line`, a row of the picture, at the copy's width to `out`.
    fn across(&self, line: &[f32], out: &mut Vec<f32>) {
        // Quicker with the number of weights known.
        match self.each {
            1 if self.firsts.len() == line.len() => out.extend_from_slice(line),
            2 => self.few::<2>(line, out),
            3 => self.few::<3>(line, out),
            4 => self.few::<4>(line, out),
            _ => out.extend(self.iter().map(|(first, weights)| {
                let shades = line[first..].iter().zip(weights);
                shades.map(|(shade, weight)| shade * weight).sum::<f32>()
            })),
        }
    }

    /// As `across`, for `EACH` weights each.
    fn few<const EACH: usize>(&self, line: &[f32], out: &mut Vec<f32>) {
        let weights = self.weights.as_chunks::<EACH>().0;
        out.extend(self.firsts.iter().zip(weights).map(|(&first, weights)| {
            let shades = &line[first..first + EACH];
            let mut sum = 0.0;
            for i in 0..EACH {
                sum += shades[i] * weights[i];
            }
            sum
        }));
    }
}

/// A pixel in gray, from its first three bytes, red, green, and blue, in one
/// number, which is quicker to take apart for several pixels at once.
fn shade(rgb: u32) -> f32 {
    let rgb = rgb.cast_signed();
    let [r, g, b] = [rgb & 255, (rgb >> 8) & 255, (rgb >> 16) & 255].map(|c| c as f32);
    0.299 * r + 0.587 * g + 0.114 * b
}

/// Turns a row of pixels, `CHANNELS` bytes each, gray.
fn shades<const CHANNELS: usize>(pixels: &[u8], line: &mut [f32]) {
    if CHANNELS == 4 {
        for (to, p) in line.iter_mut().zip(pixels.as_chunks::<4>().0) {
            *to = shade(u32::from_le_bytes(*p));
        }
    } else {
        for (to, p) in line.iter_mut().zip(pixels.as_chunks::<CHANNELS>().0) {
            *to = shade(u32::from_le_bytes([p[0], p[1], p[2], 0]));
        }
    }
}

/// The picture `pixels`, `width` across, of `CHANNELS` bytes a pixel, the
/// first three red, green, and blue, in gray at `to_width` by `to_height`.
/// It must have a pixel at least.
pub(super) fn gray<const CHANNELS: usize>(
    pixels: &[u8],
    width: usize,
    height: usize,
    to_width: usize,
    to_height: usize,
) -> Gray {
    let columns = Shares::new(width, to_width);
    let rows = Shares::new(height, to_height);
    // The last two rows turned gray, as rows beside each other share them.
    let mut lines = [
        (usize::MAX, vec![0.0f32; width]),
        (usize::MAX, vec![0.0; width]),
    ];
    let mut sum = vec![0.0f32; width];
    let mut out = Vec::with_capacity(to_width * to_height);
    for (first, weights) in rows.iter() {
        sum.fill(0.0);
        for (row, weight) in (first..).zip(weights) {
            let (held, line) = &mut lines[row % 2];
            if *held != row {
                *held = row;
                let start = row * width * CHANNELS;
                shades::<CHANNELS>(&pixels[start..start + width * CHANNELS], line);
            }
            for (sum, shade) in sum.iter_mut().zip(line.iter()) {
                *sum += weight * shade;
            }
        }
        columns.across(&sum, &mut out);
    }
    Gray {
        width: to_width,
        height: to_height,
        pixels: out,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A gray picture 6 by 4, each pixel ten times its column more than its
    /// row.
    fn ramp() -> Vec<u8> {
        (0..4u8)
            .flat_map(|y| (0..6u8).flat_map(move |x| [10 * x + y; 3]))
            .collect()
    }

    #[test]
    fn a_smaller_copy_averages_what_each_pixel_covers() {
        let half = gray::<3>(&ramp(), 6, 4, 3, 2);
        for (y, row) in half.pixels.chunks(3).enumerate() {
            for (x, shade) in row.iter().enumerate() {
                let wanted = 10.0 * (2 * x) as f32 + 5.0 + (2 * y) as f32 + 0.5;
                assert!((shade - wanted).abs() < 0.001, "{x},{y}: {shade}");
            }
        }
        // Pixels covered in part count in part.
        let part = gray::<3>(&ramp(), 6, 4, 4, 4);
        assert!((part.pixels[0] - 10.0 / 3.0).abs() < 0.001, "{part:?}");
    }

    #[test]
    fn a_larger_copy_blends_between_pixels() {
        let twice = gray::<3>(&ramp(), 6, 4, 12, 8);
        assert_eq!((twice.width, twice.height), (12, 8));
        // Half way between columns 1 and 2, less a quarter, on row 0.
        assert!((twice.pixels[3] - 12.5).abs() < 0.001, "{twice:?}");
        // The size it is, as it is.
        let same = gray::<3>(&ramp(), 6, 4, 6, 4);
        assert!((same.pixels[2 * 6 + 5] - 52.0).abs() < 0.001, "{same:?}");
    }

    #[test]
    fn a_picture_a_pixel_across_is_stretched() {
        let one = gray::<4>(&[90, 90, 90, 255], 1, 1, 4, 2);
        assert!(
            one.pixels.iter().all(|v| (v - 90.0).abs() < 0.001),
            "{one:?}"
        );
    }
}
