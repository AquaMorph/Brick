//! A JPEG's blocks made into a plane of samples for each of its components,
//! at full size or shrunk by 2, 4, or 8 as they are made.
//!
//! A block shrunk by 2 is made from the top left 4 by 4 of its 64
//! coefficients, which hold all of it a picture half the size can show, by
//! a 4 point inverse DCT in place of the 8 point one (the scaled decoding
//! of libjpeg). So a large JPEG is shrunk at a fraction of the cost of
//! decoding it, and of the memory.

use std::f32::consts::PI;

use crate::dct;
use crate::entropy::{self, Blocks, Run};
use crate::header::{self, Header};
use crate::{parallel, pool};

/// The samples of one component, a whole number of blocks across and down.
pub struct Plane {
    pub data: Vec<u8>,
    /// Samples in a row of `data`.
    pub stride: usize,
    /// Samples across and down that are part of the picture.
    pub width: usize,
    pub height: usize,
    /// How many of the picture's pixels a sample spans, across and down.
    pub step: (f64, f64),
}

/// A decoded JPEG.
pub struct Decoded {
    pub width: usize,
    pub height: usize,
    /// The Exif orientation, 1 to 8.
    pub orientation: u8,
    /// Luma alone, or luma and the two chroma components.
    pub planes: Vec<Plane>,
}

impl Decoded {
    /// Keeps the planes' memory for the next picture.
    pub fn recycle(self) {
        for plane in self.planes {
            pool::BYTES.give(plane.data);
        }
    }
}

/// The JPEG's components, each shrunk to `n`/8 of its size: `n` is 1, 2, 4,
/// or 8. `None` if it is not a baseline JPEG or is damaged.
pub fn decode(jpeg: &[u8], n: usize) -> Option<Decoded> {
    let header = header::parse(jpeg)?;
    let mut blocks = entropy::decode(jpeg, &header, n)?;
    undifference(&header, &mut blocks);
    let planes = planes(&header, &blocks);
    blocks.recycle();
    Some(Decoded {
        width: header.width,
        height: header.height,
        orientation: header.orientation,
        planes,
    })
}

/// Turns the DC difference each block holds into its DC coefficient, by
/// adding up the differences of its component from the start of the
/// picture, or of its restart interval.
fn undifference(header: &Header, blocks: &mut Blocks) {
    let stride = blocks.n * blocks.n;
    let places = header.places.len();
    let component = |index: usize| header.places[index % places].component;
    // Damaged data can add up to more than fits; it only makes the picture
    // wrong.
    let store = |sum: i64| sum.clamp(i64::from(i16::MIN), i64::from(i16::MAX)) as i16;
    let runs: Vec<&mut Run> = blocks.runs.iter_mut().collect();
    if header.restart > 0 {
        // Every run starts a restart interval.
        let interval = header.restart * places;
        parallel::each(runs, |run| {
            let mut sum = [0i64; 4];
            for (index, block) in (run.first..).zip(run.blocks_mut(stride)) {
                if index % interval == 0 {
                    sum = [0; 4];
                }
                let c = component(index);
                sum[c] += i64::from(block[0]);
                block[0] = store(sum[c]);
            }
        });
        return;
    }
    // Each run's differences are added up on its own, then each run starts
    // from the sum of those before it.
    let totals = parallel::map(runs, |run| {
        let mut sum = [0i64; 4];
        for (index, block) in (run.first..).zip(run.blocks_mut(stride)) {
            sum[component(index)] += i64::from(block[0]);
        }
        sum
    });
    let mut before = [0i64; 4];
    let starts: Vec<[i64; 4]> = totals
        .iter()
        .map(|total| {
            let start = before;
            for (b, t) in before.iter_mut().zip(total) {
                *b += t;
            }
            start
        })
        .collect();
    let runs: Vec<(&mut Run, [i64; 4])> = blocks.runs.iter_mut().zip(starts).collect();
    parallel::each(runs, |(run, mut sum)| {
        for (index, block) in (run.first..).zip(run.blocks_mut(stride)) {
            let c = component(index);
            sum[c] += i64::from(block[0]);
            block[0] = store(sum[c]);
        }
    });
}

/// The inverse DCT of `n` points, as a matrix: row `u` holds frequency `u`
/// at each of the `n` samples, scaled so a block of `n` by `n` samples is
/// `basis' F basis` for its coefficients `F`.
fn basis(n: usize) -> [[f32; 8]; 8] {
    let mut basis = [[0.0; 8]; 8];
    for (u, row) in basis.iter_mut().enumerate().take(n) {
        let scale = if u == 0 { 0.5 / 2f32.sqrt() } else { 0.5 };
        for (x, value) in row.iter_mut().enumerate().take(n) {
            *value = scale * ((2 * x + 1) as f32 * u as f32 * PI / (2 * n) as f32).cos();
        }
    }
    basis
}

/// Makes every block into samples, each MCU row's blocks on whichever core
/// is free.
fn planes(header: &Header, blocks: &Blocks) -> Vec<Plane> {
    let n = blocks.n;
    let hmax = header.components.iter().map(|c| c.h).max().unwrap_or(1);
    let vmax = header.components.iter().map(|c| c.v).max().unwrap_or(1);
    let mut planes: Vec<Plane> = header
        .components
        .iter()
        .map(|c| {
            let stride = c.blocks_across * n;
            Plane {
                // Every sample is written, each block at its place.
                data: pool::BYTES.filled(stride * c.blocks_down * n, 0),
                stride,
                width: (c.width * n).div_ceil(8),
                height: (c.height * n).div_ceil(8),
                step: (
                    (8 * hmax) as f64 / (n * c.h) as f64,
                    (8 * vmax) as f64 / (n * c.v) as f64,
                ),
            }
        })
        .collect();

    let basis = basis(n);
    let quant: Vec<[f32; 64]> = header
        .components
        .iter()
        .map(|c| c.quant.map(f32::from))
        .collect();
    // At full size the AAN inverse DCT takes the coefficients scaled.
    let scaled: Vec<[f32; 64]> = header
        .components
        .iter()
        .map(|c| dct::scaled_table(&c.quant.map(f64::from), 0.125))
        .collect();
    let strides: Vec<usize> = planes.iter().map(|p| p.stride).collect();
    let rows = header.mcus_down.div_ceil(parallel::threads() * 2).max(1);
    let mut bands: Vec<_> = planes
        .iter_mut()
        .zip(&header.components)
        .map(|(plane, c)| plane.data.chunks_mut(rows * c.v * n * plane.stride))
        .collect();
    let mut jobs = Vec::new();
    for first in (0..header.mcus_down).step_by(rows) {
        let band: Option<Vec<&mut [u8]>> = bands.iter_mut().map(Iterator::next).collect();
        let Some(band) = band else { break };
        jobs.push((first, band));
    }
    let stride = n * n;
    parallel::each(jobs, |(first, mut band)| {
        let last = (first + rows).min(header.mcus_down);
        let start = first * header.mcus_across * header.places.len();
        let mut run = blocks.runs.partition_point(|r| r.first + r.len <= start);
        let mut index = start;
        for mcu_row in first..last {
            for mcu in 0..header.mcus_across {
                for place in &header.places {
                    while blocks.runs[run].first + blocks.runs[run].len <= index {
                        run += 1;
                    }
                    let coefficients = blocks.runs[run].block(index, stride);
                    index += 1;
                    let c = place.component;
                    let component = &header.components[c];
                    let x = (mcu * component.h + place.across) * n;
                    let y = ((mcu_row - first) * component.v + place.down) * n;
                    let out = &mut band[c][y * strides[c] + x..];
                    match n {
                        8 => idct_8(coefficients, &quant[c], &scaled[c], out, strides[c]),
                        4 => idct::<4>(coefficients, &quant[c], &basis, out, strides[c]),
                        2 => idct::<2>(coefficients, &quant[c], &basis, out, strides[c]),
                        _ => dc_only(coefficients, &quant[c], out, strides[c]),
                    }
                }
            }
        }
    });
    planes
}

/// A block of `N` by `N` samples from its top left `N` by `N` coefficients,
/// written to `out`, whose rows are `stride` apart.
#[inline(always)]
fn idct<const N: usize>(
    coefficients: &[i16],
    quant: &[f32; 64],
    basis: &[[f32; 8]; 8],
    out: &mut [u8],
    stride: usize,
) {
    // A block with no detail, as most of a picture's smooth parts are, is
    // its mean throughout.
    if coefficients[1..N * N].iter().all(|&c| c == 0) {
        let mean = f32::from(coefficients[0]) * quant[0] / 8.0 + 128.5;
        let mean = mean.clamp(0.0, 255.0) as u8;
        for y in 0..N {
            out[y * stride..y * stride + N].fill(mean);
        }
        return;
    }
    // Each row of frequencies across: rows[v][x] = sum over u of
    // F[v][u] basis[u][x].
    let mut rows = [[0f32; N]; N];
    for (v, row) in rows.iter_mut().enumerate() {
        for u in 0..N {
            let f = f32::from(coefficients[v * N + u]) * quant[v * 8 + u];
            for (value, b) in row.iter_mut().zip(&basis[u][..N]) {
                *value += f * b;
            }
        }
    }
    // Then down: sample[y][x] = sum over v of basis[v][y] rows[v][x].
    for y in 0..N {
        let mut samples = [128.5f32; N];
        for (v, row) in rows.iter().enumerate() {
            let b = basis[v][y];
            for (sample, value) in samples.iter_mut().zip(row) {
                *sample += b * value;
            }
        }
        let line = &mut out[y * stride..y * stride + N];
        for (pixel, sample) in line.iter_mut().zip(samples) {
            *pixel = sample.clamp(0.0, 255.0) as u8;
        }
    }
}

/// A full size block of samples from its coefficients, written to `out`,
/// whose rows are `stride` apart, by the AAN inverse DCT, which takes the
/// coefficients multiplied by `scaled`.
#[inline(always)]
fn idct_8(
    coefficients: &[i16],
    quant: &[f32; 64],
    scaled: &[f32; 64],
    out: &mut [u8],
    stride: usize,
) {
    if coefficients[1..64].iter().all(|&c| c == 0) {
        let mean = f32::from(coefficients[0]) * quant[0] / 8.0 + 128.5;
        let mean = mean.clamp(0.0, 255.0) as u8;
        for y in 0..8 {
            out[y * stride..y * stride + 8].fill(mean);
        }
        return;
    }
    let input = std::array::from_fn(|v| {
        std::array::from_fn(|u| f32::from(coefficients[v * 8 + u]) * scaled[v * 8 + u])
    });
    for (y, row) in dct::inverse_2d(input).iter().enumerate() {
        let line = &mut out[y * stride..y * stride + 8];
        for (pixel, sample) in line.iter_mut().zip(row) {
            *pixel = (sample + 128.5).clamp(0.0, 255.0) as u8;
        }
    }
}

/// A block shrunk to one sample: its mean, from its DC coefficient.
#[inline(always)]
fn dc_only(coefficients: &[i16], quant: &[f32; 64], out: &mut [u8], _stride: usize) {
    let mean = f32::from(coefficients[0]) * quant[0] / 8.0 + 128.5;
    out[0] = mean.clamp(0.0, 255.0) as u8;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The 8 point inverse DCT as JPEG defines it (A.3.3).
    fn reference(coefficients: &[f32; 64]) -> [f32; 64] {
        let c = |u: usize| if u == 0 { 1.0 / 2f32.sqrt() } else { 1.0 };
        let mut out = [0.0; 64];
        for y in 0..8 {
            for x in 0..8 {
                let mut sum = 0.0;
                for v in 0..8 {
                    for u in 0..8 {
                        sum += c(u)
                            * c(v)
                            * coefficients[v * 8 + u]
                            * ((2 * x + 1) as f32 * u as f32 * PI / 16.0).cos()
                            * ((2 * y + 1) as f32 * v as f32 * PI / 16.0).cos();
                    }
                }
                out[y * 8 + x] = sum / 4.0 + 128.0;
            }
        }
        out
    }

    #[test]
    fn full_size_blocks_match_the_standard() {
        let mut coefficients = [0i16; 64];
        for (k, c) in coefficients.iter_mut().enumerate() {
            *c = ((k * 37 % 23) as i16 - 11) * if k < 10 { 8 } else { 1 };
        }
        let quant = [2.0f32; 64];
        let scaled = dct::scaled_table(&[2.0; 64], 0.125);
        let mut out = [0u8; 64];
        idct_8(&coefficients, &quant, &scaled, &mut out, 8);
        let mut matrix = [0u8; 64];
        idct::<8>(&coefficients, &quant, &basis(8), &mut matrix, 8);
        assert!(out.iter().zip(matrix).all(|(a, b)| a.abs_diff(b) <= 1));
        let expected = reference(&coefficients.map(|c| f32::from(c) * 2.0));
        for (got, want) in out.iter().zip(expected) {
            assert!(
                (f32::from(*got) - want.clamp(0.0, 255.0)).abs() <= 1.0,
                "{got} {want}"
            );
        }
    }

    #[test]
    fn shrunk_blocks_are_the_mean_of_what_they_stand_for() {
        // A block brighter on its left half than its right.
        let mut samples = [0f32; 64];
        for (i, s) in samples.iter_mut().enumerate() {
            *s = if i % 8 < 4 { 200.0 } else { 40.0 } - 128.0;
        }
        // Its coefficients, by the forward DCT (A.3.3).
        let c = |u: usize| if u == 0 { 1.0 / 2f32.sqrt() } else { 1.0 };
        let mut coefficients = [0i16; 64];
        for v in 0..8 {
            for u in 0..8 {
                let mut sum = 0.0;
                for y in 0..8 {
                    for x in 0..8 {
                        sum += samples[y * 8 + x]
                            * ((2 * x + 1) as f32 * u as f32 * PI / 16.0).cos()
                            * ((2 * y + 1) as f32 * v as f32 * PI / 16.0).cos();
                    }
                }
                coefficients[v * 8 + u] = (c(u) * c(v) * sum / 4.0).round() as i16;
            }
        }
        let quant = [1.0f32; 64];
        let keep = |n: usize| {
            let mut kept = vec![0i16; n * n];
            for v in 0..n {
                for u in 0..n {
                    kept[v * n + u] = coefficients[v * 8 + u];
                }
            }
            kept
        };
        let mut out = [0u8; 16];
        idct::<2>(&keep(2), &quant, &basis(2), &mut out, 2);
        // Left and right halves, each near its mean.
        assert!(
            out[0].abs_diff(200) <= 12 && out[2].abs_diff(200) <= 12,
            "{out:?}"
        );
        assert!(
            out[1].abs_diff(40) <= 12 && out[3].abs_diff(40) <= 12,
            "{out:?}"
        );
        dc_only(&keep(1), &quant, &mut out, 1);
        assert_eq!(out[0], 120);
    }
}
