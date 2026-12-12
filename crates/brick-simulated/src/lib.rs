//! The pictures of Brick's simulated camera (C9): its scenes, and drawing,
//! styling, blurring, adding noise to, and encoding them.
//!
//! This is its own crate so it is optimized in development builds, which
//! are the only builds with the simulated camera. Unoptimized, a full size
//! capture takes many seconds to draw and encode.

mod scene;

use std::io::Cursor;
use std::num::NonZeroUsize;
use std::thread;

use image::codecs::jpeg::JpegEncoder;
use image::{ImageResult, RgbImage};

pub use scene::{Canvas, Scene};

/// Renders the scene, with what moves in it at time `moving` if given.
pub fn render(
    scene: Scene,
    width: u32,
    height: u32,
    gain: [f32; 3],
    moving: Option<f32>,
) -> Vec<u8> {
    let mut rgba = vec![0; width as usize * height as usize * 4];
    let mut canvas = Canvas {
        rgba: &mut rgba,
        width,
        height,
        gain,
    };
    scene.draw_set(&mut canvas);
    if let Some(time) = moving {
        scene.draw_moving(&mut canvas, time);
    }
    rgba
}

fn draw_pixels(canvas: &mut Canvas, color: fn(f32, f32, f32) -> [f32; 3]) {
    let (width, height, gain) = (canvas.width, canvas.height, canvas.gain);
    let aspect = width as f32 / height as f32;
    let row = width as usize * 4;
    // Each pixel of the still scene is worked out on its own, so the rows
    // are shared out between threads.
    let threads = thread::available_parallelism().map_or(1, NonZeroUsize::get);
    let rows = (height as usize).div_ceil(threads).max(1);
    thread::scope(|scope| {
        for (chunk, pixels) in canvas.rgba.chunks_mut(rows * row).enumerate() {
            scope.spawn(move || {
                for (i, line) in pixels.chunks_exact_mut(row).enumerate() {
                    let y = chunk * rows + i;
                    let v = (y as f32 + 0.5) / height as f32;
                    for (x, pixel) in line.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                        let u = (x as f32 + 0.5) / width as f32;
                        *pixel = expose(color(u, v, aspect), gain);
                    }
                }
            });
        }
    });
}

/// Applies the exposure gain and the display gamma to a linear color.
pub fn expose(color: [f32; 3], gain: [f32; 3]) -> [u8; 4] {
    let channel =
        |i: usize| ((color[i] * gain[i]).clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0).round() as u8;
    [channel(0), channel(1), channel(2), 255]
}

/// Changes the contrast and saturation of an RGBA image, as a picture style
/// does.
pub fn apply_style(rgba: &mut [u8], (contrast, saturation): (f32, f32)) {
    if contrast == 1.0 && saturation == 1.0 {
        return;
    }
    for pixel in rgba.as_chunks_mut::<4>().0 {
        let [r, g, b] = [pixel[0], pixel[1], pixel[2]].map(f32::from);
        let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        for channel in &mut pixel[..3] {
            let saturated = luma + (f32::from(*channel) - luma) * saturation;
            let contrasted = 128.0 + (saturated - 128.0) * contrast;
            *channel = contrasted.round().clamp(0.0, 255.0) as u8;
        }
    }
}

/// Blurs an RGBA image by averaging each pixel with those up to `radius`
/// pixels away across and then down, as an out of focus lens softens it.
pub fn box_blur(rgba: &mut [u8], width: u32, height: u32, radius: usize) {
    if radius == 0 {
        return;
    }
    let (width, height) = (width as usize, height as usize);
    let mut line = Vec::new();
    // Across each row, then down each column.
    for (lines, length, stride, step) in
        [(height, width, width * 4, 4), (width, height, 4, width * 4)]
    {
        for l in 0..lines {
            let start = l * stride;
            line.clear();
            line.extend((0..length).map(|i| {
                let p = start + i * step;
                [rgba[p], rgba[p + 1], rgba[p + 2]]
            }));
            let mut sums = [0u32; 3];
            let at = |i: isize| line[i.clamp(0, length as isize - 1) as usize];
            let r = radius as isize;
            for i in -r..=r {
                for (sum, c) in sums.iter_mut().zip(at(i)) {
                    *sum += u32::from(c);
                }
            }
            let count = (2 * radius + 1) as u32;
            for i in 0..length {
                let p = start + i * step;
                for c in 0..3 {
                    rgba[p + c] = (sums[c] / count) as u8;
                }
                let (out, inn) = (at(i as isize - r), at(i as isize + r + 1));
                for c in 0..3 {
                    sums[c] = sums[c] + u32::from(inn[c]) - u32::from(out[c]);
                }
            }
        }
    }
}

/// Moves an RGBA image `dx` pixels right and `dy` pixels down, as a lens
/// stabilizer moves the picture, repeating the pixels at its edges into the
/// part uncovered.
pub fn shift(rgba: &mut [u8], width: u32, height: u32, (dx, dy): (i32, i32)) {
    if dx == 0 && dy == 0 {
        return;
    }
    let (width, height) = (width as i32, height as i32);
    let row = width as usize * 4;
    let source = rgba.to_vec();
    for (y, line) in rgba.chunks_exact_mut(row).enumerate() {
        let from = (y as i32 - dy).clamp(0, height - 1) as usize;
        let from = &source[from * row..][..row];
        for (x, pixel) in line.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let sx = (x as i32 - dx).clamp(0, width - 1) as usize;
            pixel.copy_from_slice(&from[sx * 4..][..4]);
        }
    }
}

/// Moves each color channel of an RGBA image by a random amount up to
/// `most` either way, as sensor noise does. `state` holds the random
/// numbers between calls, so no two pictures get the same noise.
pub fn add_noise(rgba: &mut [u8], most: u32, state: &mut u32) {
    let span = 2 * most + 1;
    let mut random = *state;
    for pixel in rgba.as_chunks_mut::<4>().0 {
        for channel in &mut pixel[..3] {
            // Xorshift: plenty random for noise, and fast.
            random ^= random << 13;
            random ^= random >> 17;
            random ^= random << 5;
            let moved = i32::from(*channel) + (random % span) as i32 - most as i32;
            *channel = moved.clamp(0, 255) as u8;
        }
    }
    *state = random;
}

/// The average of `frames` copies of `clean`, each with its own noise as
/// [`add_noise`] adds it, rounded as a webcam's averaged frames are (C11).
pub fn average_noisy(clean: &[u8], frames: u16, most: u32, state: &mut u32) -> Vec<u8> {
    let frames = frames.max(1);
    // At most 16 frames of 255 fit in a `u16` with room to spare.
    let mut sums = vec![0u16; clean.len()];
    let mut noisy = clean.to_vec();
    for _ in 0..frames {
        noisy.copy_from_slice(clean);
        add_noise(&mut noisy, most, state);
        for (sum, value) in sums.iter_mut().zip(&noisy) {
            *sum += u16::from(*value);
        }
    }
    let half = frames / 2;
    sums.into_iter()
        .map(|sum| ((sum + half) / frames) as u8)
        .collect()
}

/// An RGBA image as an RGB one, or `None` if it is not `width` by `height`.
pub fn to_rgb(rgba: &[u8], width: u32, height: u32) -> Option<RgbImage> {
    if rgba.len() != width as usize * height as usize * 4 {
        return None;
    }
    let rgb = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| [p[0], p[1], p[2]]);
    RgbImage::from_raw(width, height, rgb.collect())
}

/// A picture as a camera's JPEG.
pub fn jpeg(rgb: &RgbImage) -> ImageResult<Vec<u8>> {
    let mut jpeg = Vec::new();
    JpegEncoder::new_with_quality(Cursor::new(&mut jpeg), 90).encode_image(rgb)?;
    Ok(jpeg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blur_softens_edges() {
        // A white column on black, three pixels high.
        let (width, height) = (9, 3);
        let mut rgba = vec![0u8; width * height * 4];
        for y in 0..height {
            rgba[(y * width + 4) * 4..][..3].copy_from_slice(&[255; 3]);
        }
        box_blur(&mut rgba, width as u32, height as u32, 1);
        let red = |x: usize| rgba[(width + x) * 4];
        assert_eq!((red(2), red(3), red(4), red(5), red(6)), (0, 85, 85, 85, 0));
    }

    /// Drawing the moving layer onto a cached exposure, as live view
    /// does, produces the same picture as a one-shot render.
    #[test]
    fn cached_set_matches_capture() {
        for scene in Scene::ALL {
            let (width, height) = (237, 153);
            let gain = [0.8, 1.0, 1.2];
            let mut rgba = render(scene, width, height, gain, None);
            let mut canvas = Canvas {
                rgba: &mut rgba,
                width,
                height,
                gain,
            };
            scene.draw_moving(&mut canvas, 0.7);
            assert!(
                rgba.as_chunks::<4>().0.iter().all(|p| p[3] == 255),
                "{scene:?}"
            );
            assert_eq!(rgba, render(scene, width, height, gain, Some(0.7)));
        }
    }

    #[test]
    fn shift_moves_the_picture() {
        // A 3 by 2 picture whose red channel numbers its pixels.
        let mut rgba: Vec<u8> = (0..6).flat_map(|i| [i, 0, 0, 255]).collect();
        shift(&mut rgba, 3, 2, (1, 1));
        let red: Vec<u8> = rgba.iter().step_by(4).copied().collect();
        assert_eq!(red, [0, 0, 1, 0, 0, 1]);
        let mut rgba: Vec<u8> = (0..6).flat_map(|i| [i, 0, 0, 255]).collect();
        shift(&mut rgba, 3, 2, (-1, 0));
        let red: Vec<u8> = rgba.iter().step_by(4).copied().collect();
        assert_eq!(red, [1, 2, 2, 4, 5, 5]);
    }

    #[test]
    fn averaging_lowers_the_noise() {
        let clean = vec![128u8; 4096];
        let spread = |rgba: &[u8]| rgba.iter().map(|v| v.abs_diff(128) as u32).sum::<u32>();
        let mut state = 0x2545_f491;
        let one = average_noisy(&clean, 1, 10, &mut state);
        let sixteen = average_noisy(&clean, 16, 10, &mut state);
        assert!(spread(&sixteen) * 3 < spread(&one));
    }

    #[test]
    fn rgb_drops_alpha() {
        let rgb = to_rgb(&[1, 2, 3, 255, 4, 5, 6, 255], 2, 1).unwrap();
        assert_eq!(rgb.as_raw(), &[1, 2, 3, 4, 5, 6]);
        assert!(to_rgb(&[0; 4], 2, 1).is_none());
    }
}
