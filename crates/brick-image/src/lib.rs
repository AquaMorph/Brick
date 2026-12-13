//! The pictures of Brick's captures, made fast enough that a capture is
//! ready once the camera has given its image (R15): JPEGs shrunk to the
//! high resolution preview as they are decoded, pictures encoded as JPEGs,
//! and webcam frames averaged, all on every core.
//!
//! This is its own crate so it is optimized in development builds too, as
//! the camera backends are; unoptimized, shrinking a DSLR's JPEG takes
//! seconds.
//!
//! The JPEGs read are the baseline JPEGs cameras make. Anything else, such
//! as a progressive JPEG, or a damaged one, is not read, and the caller
//! falls back to a decoder that reads every kind.

mod dct;
mod decode;
mod encode;
mod entropy;
mod header;
pub mod monitor;
mod parallel;
mod pool;
mod resample;

use decode::Plane;
use encode::Pixels;
pub use encode::{Options, Sampling};
pub use header::has_scan_end;
use resample::{Resampler, Target};

/// A picture of 8 bit RGBA pixels, row by row.
pub struct Rgba {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// The width and height of a JPEG of any kind, read from its header.
pub fn size(jpeg: &[u8]) -> Option<(u32, u32)> {
    let (width, height) = header::size(jpeg)?;
    Some((width as u32, height as u32))
}

/// Whether the scan format is handled by this decoder, even if the
/// compressed block data is damaged or incomplete.
pub fn is_baseline(jpeg: &[u8]) -> bool {
    header::parse(jpeg).is_some()
}

/// Whether a JPEG is a baseline JPEG with all of its picture data: every
/// block of it can be read. Much faster than decoding it.
pub fn readable(jpeg: &[u8]) -> bool {
    let Some(header) = header::parse(jpeg) else {
        return false;
    };
    entropy::decode(jpeg, &header, 1)
        .map(entropy::Blocks::recycle)
        .is_some()
}

/// The size a picture of `width` by `height` is shrunk to so its long edge
/// is `edge`, keeping its shape.
pub fn shrunk_size(width: u32, height: u32, edge: u32) -> (u32, u32) {
    let scale = f64::from(edge) / f64::from(width.max(height));
    let size = |side: u32| ((f64::from(side) * scale).round() as u32).max(1);
    (size(width), size(height))
}

/// A baseline JPEG shrunk so its long edge is `edge` pixels, turned upright
/// by its Exif orientation, and encoded at `quality`, 1 to 100, with its
/// chroma at a quarter of the pixels (4:2:0), as photos are kept. It is
/// decoded at a half, a quarter, or an eighth of its size where that is
/// still at least as large. `None` if it is not a baseline JPEG or is
/// damaged.
pub fn shrink(jpeg: &[u8], edge: u32, quality: u8) -> Option<Vec<u8>> {
    let (width, height) = header::size(jpeg)?;
    let (out_width, out_height) = shrunk_size(width as u32, height as u32, edge);
    let size = (out_width as usize, out_height as usize);
    let decoded = decode::decode(jpeg, scale((width, height), size))?;
    let extent = (decoded.width as f64, decoded.height as f64);
    let planes: Vec<&Plane> = decoded.planes.iter().collect();
    let planes = shrink_planes(&planes, size, extent);
    let orientation = decoded.orientation;
    decoded.recycle();
    encode_upright(planes, size, orientation, quality)
}

/// How many eighths of its size a picture of `width` by `height` is decoded
/// at: the most it can be shrunk while decoding it, keeping it at least as
/// large as `size`, which it ends up.
fn scale((width, height): (usize, usize), size: (usize, usize)) -> usize {
    [1, 2, 4, 8]
        .into_iter()
        .find(|&n| width * n / 8 >= size.0 && height * n / 8 >= size.1)
        .unwrap_or(8)
}

/// Luma alone, or luma and two chroma planes, shrunk to `size` with the
/// chroma at half of it across and down (4:2:0).
fn shrink_planes(
    planes: &[&Plane],
    (width, height): (usize, usize),
    extent: (f64, f64),
) -> Vec<Vec<u8>> {
    let (chroma_width, chroma_height) = (width.div_ceil(2), height.div_ceil(2));
    let jobs: Vec<(&Plane, Target)> = planes
        .iter()
        .enumerate()
        .map(|(c, plane)| {
            let target = if c == 0 {
                Target {
                    width,
                    height,
                    extent,
                }
            } else {
                // Each chroma sample spans two pixels across and down, past
                // the picture's edge when it is an odd size.
                Target {
                    width: chroma_width,
                    height: chroma_height,
                    extent: (
                        extent.0 * (2 * chroma_width) as f64 / width as f64,
                        extent.1 * (2 * chroma_height) as f64 / height as f64,
                    ),
                }
            };
            (*plane, target)
        })
        .collect();
    resample::resample(&jobs)
}

/// Planes of a picture of `size`, the chroma at half of it across and down,
/// turned by an Exif orientation and encoded.
fn encode_upright(
    planes: Vec<Vec<u8>>,
    (width, height): (usize, usize),
    orientation: u8,
    quality: u8,
) -> Option<Vec<u8>> {
    let (chroma_width, chroma_height) = (width.div_ceil(2), height.div_ceil(2));
    let mut size = (width, height);
    let planes: Vec<Vec<u8>> = planes
        .into_iter()
        .enumerate()
        .map(|(c, plane)| {
            if c == 0 {
                let (plane, w, h) = resample::orient(plane, width, height, orientation);
                size = (w, h);
                plane
            } else {
                resample::orient(plane, chroma_width, chroma_height, orientation).0
            }
        })
        .collect();
    let options = Options {
        quality,
        sampling: Sampling::Quarter,
        restarts: true,
    };
    let chroma_stride = if orientation >= 5 {
        chroma_height
    } else {
        chroma_width
    };
    let slices = planes
        .iter()
        .enumerate()
        .map(|(c, plane)| {
            (
                plane.as_slice(),
                if c == 0 { size.0 } else { chroma_stride },
            )
        })
        .collect();
    let jpeg = encode::encode(size.0, size.1, Pixels::Planes(slices), options);
    for plane in planes {
        pool::BYTES.give(plane);
    }
    jpeg
}

/// Calls `sink` with each row of a picture of `width` by `height`, whose
/// components are `planes` spanning `extent` pixels, as RGBA pixels, and
/// the row of `out` it goes to, `per_row` values long, each band of rows on
/// whichever core is free.
/// Each chroma row is grown to the picture's width as it is needed, so no
/// plane of the picture's full size is made.
fn rgba_rows<T: Send>(
    (width, height): (usize, usize),
    extent: (f64, f64),
    planes: &[&Plane],
    out: &mut [T],
    per_row: usize,
    sink: impl Fn(&[u8], &mut [T]) + Sync,
) {
    let target = Target {
        width,
        height,
        extent,
    };
    let resamplers: Vec<Resampler> = planes
        .iter()
        .map(|plane| Resampler::new(plane, &target))
        .collect();
    let rows = height.div_ceil(parallel::threads() * 3).max(1);
    let bands: Vec<_> = out.chunks_mut(rows * per_row).enumerate().collect();
    parallel::each(bands, |(b, band)| {
        let mut lines = vec![vec![0u8; width]; resamplers.len()];
        let mut column = Vec::new();
        let mut rgba = vec![255u8; width * 4];
        for (i, out_row) in band.chunks_exact_mut(per_row).enumerate() {
            for (resampler, line) in resamplers.iter().zip(&mut lines) {
                resampler.row(b * rows + i, line, &mut column);
            }
            if let [luma, cb, cr] = lines.as_slice() {
                for (((pixel, &y), &cb), &cr) in rgba
                    .as_chunks_mut::<4>()
                    .0
                    .iter_mut()
                    .zip(luma)
                    .zip(cb)
                    .zip(cr)
                {
                    let y = f32::from(y);
                    let cb = f32::from(cb) - 128.0;
                    let cr = f32::from(cr) - 128.0;
                    // JFIF's conversion.
                    let channel = |value: f32| (value + 0.5).clamp(0.0, 255.0) as u8;
                    pixel[0] = channel(y + 1.402 * cr);
                    pixel[1] = channel(y - 0.344_136 * cb - 0.714_136 * cr);
                    pixel[2] = channel(y + 1.772 * cb);
                }
            } else {
                for (pixel, &y) in rgba.as_chunks_mut::<4>().0.iter_mut().zip(&lines[0]) {
                    pixel[..3].fill(y);
                }
            }
            sink(&rgba, out_row);
        }
    });
}

/// A baseline JPEG's pixels, as they are stored: its Exif orientation, if
/// any, is not applied. `None` if it is not a baseline JPEG or is damaged.
pub fn decode(jpeg: &[u8]) -> Option<Rgba> {
    decode_rgba(jpeg, |size| size)
}

/// A baseline JPEG's pixels shrunk so neither side is longer than `edge`,
/// keeping its shape, and left as they are if they already fit. Like
/// [`decode`], its Exif orientation is not applied. It is decoded at a
/// half, a quarter, or an eighth of its size where that is still at least
/// as large, so a large JPEG is never decoded whole. `None` if it is not a
/// baseline JPEG or is damaged.
pub fn decode_shrunk(jpeg: &[u8], edge: u32) -> Option<Rgba> {
    decode_rgba(jpeg, |(width, height)| {
        if width.max(height) <= edge as usize {
            return (width, height);
        }
        let (width, height) = shrunk_size(width as u32, height as u32, edge);
        (width as usize, height as usize)
    })
}

/// A baseline JPEG's pixels scaled to the size `fit` gives for its own.
fn decode_rgba(jpeg: &[u8], fit: impl FnOnce((usize, usize)) -> (usize, usize)) -> Option<Rgba> {
    let full = header::size(jpeg)?;
    let (width, height) = fit(full);
    let decoded = decode::decode(jpeg, scale(full, (width, height)))?;
    let extent = (decoded.width as f64, decoded.height as f64);
    let mut pixels = vec![0u8; width * height * 4];
    let planes: Vec<&Plane> = decoded.planes.iter().collect();
    rgba_rows(
        (width, height),
        extent,
        &planes,
        &mut pixels,
        width * 4,
        |rgba, out| {
            out.copy_from_slice(rgba);
        },
    );
    decoded.recycle();
    Some(Rgba {
        width: width as u32,
        height: height as u32,
        pixels,
    })
}

/// RGB pixels of `channels` bytes each, the rest after the first three
/// ignored, encoded as a JPEG at `quality`, 1 to 100, keeping all of their
/// chroma (4:4:4), as the encoder Brick used before did. `None` if the
/// pixels do not fill `width` by `height` or it is too large for a JPEG.
pub fn encode(
    width: u32,
    height: u32,
    pixels: &[u8],
    channels: usize,
    quality: u8,
) -> Option<Vec<u8>> {
    let options = Options {
        quality,
        sampling: Sampling::Full,
        restarts: true,
    };
    encode_with(width, height, pixels, channels, options)
}

/// [`encode`] with any options.
pub fn encode_with(
    width: u32,
    height: u32,
    pixels: &[u8],
    channels: usize,
    options: Options,
) -> Option<Vec<u8>> {
    let data = Pixels::Rgb {
        data: pixels,
        channels,
    };
    encode::encode(width as usize, height as usize, data, options)
}

/// RGBA pixels shrunk so their long edge is `edge` and encoded as a JPEG at
/// `quality`, with their chroma at a quarter of the pixels (4:2:0). `None`
/// if the pixels do not fill `width` by `height`.
pub fn shrink_rgba(
    width: u32,
    height: u32,
    rgba: &[u8],
    edge: u32,
    quality: u8,
) -> Option<Vec<u8>> {
    let (w, h) = (width as usize, height as usize);
    if w == 0 || h == 0 || rgba.len() < w * h * 4 {
        return None;
    }
    let (out_width, out_height) = shrunk_size(width, height, edge);
    let shrunk = resample::resample_rgba(rgba, (w, h), out_width as usize, out_height as usize);
    let options = Options {
        quality,
        sampling: Sampling::Quarter,
        restarts: true,
    };
    let jpeg = encode_with(out_width, out_height, &shrunk, 4, options);
    pool::BYTES.give(shrunk);
    jpeg
}

/// Frames of a size added up sample by sample, to be averaged (C11).
///
/// They are added up as luma and chroma, as a JPEG keeps them: a motion
/// JPEG frame as it is stored, its chroma at the size the webcam keeps it,
/// with no work to turn it into pixels, and an RGBA frame turned into luma
/// and chroma first. The average is encoded as it is kept.
#[derive(Default)]
pub struct Sum {
    width: usize,
    height: usize,
    planes: Vec<PlaneSum>,
    /// How the chroma is kept, if a JPEG can keep it so.
    sampling: Option<Sampling>,
    frames: u16,
    /// Whether each plane's average is up to date with its sum.
    averaged: bool,
}

/// One component's samples added up.
struct PlaneSum {
    sums: Vec<u16>,
    /// The average of each sample. It is made with the sum, so its memory
    /// is not fresh by the time the last frame comes.
    average: Plane,
}

/// How a frame's component is laid out: the size of its buffer, how far
/// apart its rows are, its size in the picture, and how many pixels each
/// sample spans.
#[derive(Clone, Copy, PartialEq)]
struct Layout {
    len: usize,
    stride: usize,
    width: usize,
    height: usize,
    step: (f64, f64),
}

impl Layout {
    fn of(plane: &Plane) -> Self {
        Self {
            len: plane.data.len(),
            stride: plane.stride,
            width: plane.width,
            height: plane.height,
            step: plane.step,
        }
    }
}

/// How a JPEG keeps chroma laid out as `layout` for a picture of `width` by
/// `height`, if it can keep it as it is.
fn sampling_of(width: usize, height: usize, layout: &[Layout]) -> Option<Sampling> {
    let [luma, chroma, other] = layout else {
        return (layout.len() == 1).then_some(Sampling::Full);
    };
    if (luma.width, luma.height, luma.step) != (width, height, (1.0, 1.0))
        || (chroma.width, chroma.height, chroma.step) != (other.width, other.height, other.step)
    {
        return None;
    }
    let sampling = match chroma.step {
        (1.0, 1.0) => Sampling::Full,
        (2.0, 1.0) => Sampling::Half,
        (2.0, 2.0) => Sampling::Quarter,
        _ => return None,
    };
    let (h, v) = sampling.luma();
    (chroma.width == width.div_ceil(h) && chroma.height == height.div_ceil(v)).then_some(sampling)
}

impl Sum {
    /// The most frames that can be added up: 255 times this still fits a
    /// `u16`.
    pub const MAX_FRAMES: u16 = 256;

    /// A sum of no frames.
    pub fn new() -> Self {
        Self::default()
    }

    /// The width and height of the frames added, if any were.
    pub fn size(&self) -> Option<(u32, u32)> {
        (self.frames > 0).then_some((self.width as u32, self.height as u32))
    }

    /// Whether a frame of `width` by `height` laid out as `layout` can be
    /// added: the first frame lays the sum out, and the rest must be laid
    /// out the same.
    fn fits(&mut self, width: usize, height: usize, layout: &[Layout]) -> bool {
        if self.frames == 0 {
            self.width = width;
            self.height = height;
            self.planes = layout
                .iter()
                .map(|layout| PlaneSum {
                    sums: vec![0; layout.len],
                    average: Plane {
                        // Written now, so its pages are the program's
                        // before the last frame comes.
                        data: vec![128; layout.len],
                        stride: layout.stride,
                        width: layout.width,
                        height: layout.height,
                        step: layout.step,
                    },
                })
                .collect();
            self.sampling = sampling_of(width, height, layout);
            return true;
        }
        self.frames < Self::MAX_FRAMES
            && (width, height) == (self.width, self.height)
            && layout.len() == self.planes.len()
            && layout
                .iter()
                .zip(&self.planes)
                .all(|(layout, sum)| *layout == Layout::of(&sum.average))
    }

    /// Adds a frame of RGBA pixels. Returns `false`, adding nothing, if it
    /// is not laid out as the frames before, or the sum already holds
    /// [`Sum::MAX_FRAMES`] frames.
    pub fn add(&mut self, width: u32, height: u32, rgba: &[u8]) -> bool {
        let (width, height) = (width as usize, height as usize);
        let layout = Layout {
            len: width * height,
            stride: width,
            width,
            height,
            step: (1.0, 1.0),
        };
        if width == 0
            || height == 0
            || rgba.len() != width * height * 4
            || !self.fits(width, height, &[layout; 3])
        {
            return false;
        }
        let rows = height.div_ceil(parallel::threads() * 2).max(1);
        let [y_sum, cb_sum, cr_sum] = &mut self.planes[..] else {
            return false;
        };
        let bands: Vec<_> = y_sum
            .sums
            .chunks_mut(rows * width)
            .zip(cb_sum.sums.chunks_mut(rows * width))
            .zip(cr_sum.sums.chunks_mut(rows * width))
            .zip(rgba.chunks(rows * width * 4))
            .collect();
        parallel::each(bands, |(((ys, cbs), crs), pixels)| {
            let samples = ys
                .iter_mut()
                .zip(cbs)
                .zip(crs)
                .zip(pixels.as_chunks::<4>().0);
            for (((y, cb), cr), p) in samples {
                let (r, g, b) = (f32::from(p[0]), f32::from(p[1]), f32::from(p[2]));
                // JFIF's conversion, rounded.
                let sample = |value: f32| (value + 0.5).clamp(0.0, 255.0) as u16;
                *y += sample(0.299 * r + 0.587 * g + 0.114 * b);
                *cb += sample(-0.168_736 * r - 0.331_264 * g + 0.5 * b + 128.0);
                *cr += sample(0.5 * r - 0.418_688 * g - 0.081_312 * b + 128.0);
            }
        });
        self.frames += 1;
        self.averaged = false;
        true
    }

    /// Adds a baseline JPEG's picture, decoded on every core and added as
    /// it is stored. `None` if it is not a baseline JPEG or is damaged, and
    /// `Some(false)`, adding nothing, if it is not laid out as the frames
    /// before or the sum is full.
    pub fn add_jpeg(&mut self, jpeg: &[u8]) -> Option<bool> {
        let decoded = decode::decode(jpeg, 8)?;
        let layout: Vec<Layout> = decoded.planes.iter().map(Layout::of).collect();
        if !self.fits(decoded.width, decoded.height, &layout) {
            decoded.recycle();
            return Some(false);
        }
        let per_job = layout.iter().map(|l| l.len).sum::<usize>() / (parallel::threads() * 2) + 1;
        let jobs: Vec<_> = self
            .planes
            .iter_mut()
            .zip(&decoded.planes)
            .flat_map(|(sum, plane)| sum.sums.chunks_mut(per_job).zip(plane.data.chunks(per_job)))
            .collect();
        parallel::each(jobs, |(sums, samples)| {
            for (sum, &sample) in sums.iter_mut().zip(samples) {
                *sum += u16::from(sample);
            }
        });
        decoded.recycle();
        self.frames += 1;
        self.averaged = false;
        Some(true)
    }

    /// Brings each plane's average up to date with its sum, rounding each
    /// sample to the nearest.
    fn average(&mut self) {
        if self.averaged || self.frames == 0 {
            return;
        }
        let frames = u32::from(self.frames);
        // Each sum's average is looked up rather than divided, which takes
        // many times as long.
        let averages: Vec<u8> = (0..=u32::from(u16::MAX))
            .map(|sum| ((sum + frames / 2) / frames).min(255) as u8)
            .collect();
        let total: usize = self.planes.iter().map(|p| p.sums.len()).sum();
        let per_job = total / (parallel::threads() * 2) + 1;
        let jobs: Vec<_> = self
            .planes
            .iter_mut()
            .flat_map(|p| {
                p.average
                    .data
                    .chunks_mut(per_job)
                    .zip(p.sums.chunks(per_job))
            })
            .collect();
        parallel::each(jobs, |(out, sums)| {
            for (sample, &sum) in out.iter_mut().zip(sums) {
                *sample = averages[usize::from(sum)];
            }
        });
        self.averaged = true;
    }

    /// The average encoded as a JPEG at `quality`, 1 to 100, its chroma
    /// kept as the frames kept it. `None` if no frame was added.
    pub fn encode(&mut self, quality: u8) -> Option<Vec<u8>> {
        if self.frames == 0 {
            return None;
        }
        self.average();
        let (width, height) = (self.width, self.height);
        let Some(sampling) = self.sampling else {
            // Chroma a JPEG does not keep as it is, grown to the picture's
            // size.
            let target = || Target {
                width,
                height,
                extent: (width as f64, height as f64),
            };
            let jobs: Vec<(&Plane, Target)> =
                self.planes.iter().map(|p| (&p.average, target())).collect();
            let planes = resample::resample(&jobs);
            let slices = planes.iter().map(|p| (p.as_slice(), width)).collect();
            let options = Options {
                quality,
                sampling: Sampling::Full,
                restarts: true,
            };
            let jpeg = encode::encode(width, height, Pixels::Planes(slices), options);
            for plane in planes {
                pool::BYTES.give(plane);
            }
            return jpeg;
        };
        let slices = self
            .planes
            .iter()
            .map(|p| (p.average.data.as_slice(), p.average.stride))
            .collect();
        let options = Options {
            quality,
            sampling,
            restarts: true,
        };
        encode::encode(width, height, Pixels::Planes(slices), options)
    }

    /// The average shrunk so its long edge is `edge`, encoded as a JPEG at
    /// `quality` with its chroma at a quarter of the pixels (4:2:0). `None`
    /// if no frame was added.
    pub fn shrink(&mut self, edge: u32, quality: u8) -> Option<Vec<u8>> {
        if self.frames == 0 {
            return None;
        }
        self.average();
        let (width, height) = shrunk_size(self.width as u32, self.height as u32, edge);
        let size = (width as usize, height as usize);
        let planes: Vec<&Plane> = self.planes.iter().map(|p| &p.average).collect();
        let shrunk = shrink_planes(&planes, size, (self.width as f64, self.height as f64));
        encode_upright(shrunk, size, 1, quality)
    }

    /// The average as RGBA pixels, or `None` if no frame was added.
    pub fn rgba(&mut self) -> Option<Rgba> {
        if self.frames == 0 {
            return None;
        }
        self.average();
        let (width, height) = (self.width, self.height);
        let planes: Vec<&Plane> = self.planes.iter().map(|p| &p.average).collect();
        let mut pixels = vec![0u8; width * height * 4];
        rgba_rows(
            (width, height),
            (width as f64, height as f64),
            &planes,
            &mut pixels,
            width * 4,
            |rgba, out| {
                out.copy_from_slice(rgba);
            },
        );
        Some(Rgba {
            width: width as u32,
            height: height as u32,
            pixels,
        })
    }
}

#[cfg(test)]
mod tests;
