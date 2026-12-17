//! The pictures of Brick's simulated camera (C9): its scenes, and drawing,
//! styling, blurring, adding noise to, and encoding them.
//!
//! This is its own crate so it is optimized in development builds, which
//! are the only builds with the simulated camera. Unoptimized, a full size
//! capture takes many seconds to draw and encode.

mod scene;

use std::io::Cursor;

use image::codecs::jpeg::JpegEncoder;
use image::{ImageResult, RgbImage};

pub use scene::{Canvas, Defocus, Plane, Scene};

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
    scene.draw_set(&mut canvas, Defocus::default());
    scene.draw_subject(&mut canvas, moving, 0.);
    rgba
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

/// Adds `offset` to each color channel of an RGBA image, as a webcam's
/// brightness does.
pub fn brighten(rgba: &mut [u8], offset: f32) {
    if offset == 0.0 {
        return;
    }
    for pixel in rgba.as_chunks_mut::<4>().0 {
        for channel in &mut pixel[..3] {
            *channel = (f32::from(*channel) + offset).round().clamp(0.0, 255.0) as u8;
        }
    }
}

/// How far a webcam's tint moves green against red and blue at either end
/// of its range.
const MOST_TINT: f32 = 0.3;
/// How steeply HDR lifts the shadows: the slope of its tone curve at black.
const HDR_LIFT: f32 = 1.35;

/// Casts an RGBA image green for a negative `amount`, down to -1, or
/// magenta for a positive one, up to 1, as a webcam's tint does: green is
/// raised or lowered against red and blue.
pub fn tint(rgba: &mut [u8], amount: f32) {
    if amount == 0.0 {
        return;
    }
    let green = 1.0 - MOST_TINT * amount;
    let others = 1.0 + MOST_TINT * amount / 2.0;
    for pixel in rgba.as_chunks_mut::<4>().0 {
        for (channel, factor) in pixel[..3].iter_mut().zip([others, green, others]) {
            *channel = (f32::from(*channel) * factor).round().clamp(0.0, 255.0) as u8;
        }
    }
}

/// Saturates an RGBA image's dull colors more than its vivid ones, as a
/// webcam's vibrance does, by `amount` from -1, which leaves it gray, to 1.
pub fn vibrance(rgba: &mut [u8], amount: f32) {
    if amount == 0.0 {
        return;
    }
    for pixel in rgba.as_chunks_mut::<4>().0 {
        let [r, g, b] = [pixel[0], pixel[1], pixel[2]].map(f32::from);
        let (most, least) = (r.max(g).max(b), r.min(g).min(b));
        let saturation = if most > 0.0 {
            (most - least) / most
        } else {
            0.0
        };
        let factor = if amount < 0.0 {
            1.0 + amount
        } else {
            1.0 + amount * (1.0 - saturation)
        };
        let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        for channel in &mut pixel[..3] {
            let vivid = luma + (f32::from(*channel) - luma) * factor;
            *channel = vivid.round().clamp(0.0, 255.0) as u8;
        }
    }
}

/// Lifts the shadows of an RGBA image, as a webcam's HDR does, leaving
/// black and white where they are.
pub fn hdr(rgba: &mut [u8]) {
    for pixel in rgba.as_chunks_mut::<4>().0 {
        for channel in &mut pixel[..3] {
            let light = f32::from(*channel) / 255.0;
            let lifted = 1.0 - (1.0 - light).powf(HDR_LIFT);
            *channel = (lifted * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }
}

/// Sharpens an RGBA image by `amount` with an unsharp mask, pushing each
/// pixel away from the average of its neighbors, as a webcam's sharpness
/// does. A negative amount softens it instead.
pub fn sharpen(rgba: &mut [u8], width: u32, height: u32, amount: f32) {
    if amount == 0.0 {
        return;
    }
    if amount < 0.0 {
        box_blur(rgba, width, height, -amount);
        return;
    }
    let mut blurred = rgba.to_vec();
    box_blur(&mut blurred, width, height, 1.0);
    for (pixel, soft) in rgba
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(blurred.as_chunks::<4>().0)
    {
        for (channel, soft) in pixel[..3].iter_mut().zip(soft) {
            let sharp = f32::from(*channel) + (f32::from(*channel) - f32::from(*soft)) * amount;
            *channel = sharp.round().clamp(0.0, 255.0) as u8;
        }
    }
}

/// Magnifies the middle of an RGBA image `factor` times to fill it, as a
/// webcam's digital zoom does.
pub fn zoom(rgba: &mut [u8], width: u32, height: u32, factor: f32) {
    if factor <= 1.0 {
        return;
    }
    let source = rgba.to_vec();
    let (w, h) = (width as f32, height as f32);
    let row = width as usize * 4;
    for (y, line) in rgba.chunks_exact_mut(row).enumerate() {
        let sy = ((y as f32 + 0.5 - h / 2.0) / factor + h / 2.0) as usize;
        let from = &source[sy.min(height as usize - 1) * row..][..row];
        for (x, pixel) in line.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let sx = ((x as f32 + 0.5 - w / 2.0) / factor + w / 2.0) as usize;
            pixel.copy_from_slice(&from[sx.min(width as usize - 1) * 4..][..4]);
        }
    }
}

/// Blurs an RGBA image by averaging each pixel with those up to `radius`
/// pixels away across and then down. Weight the two outer samples by the
/// fractional part so even a small turn of the focus ring changes the image.
/// Filter all four channels together to preserve premultiplied alpha.
pub fn box_blur(rgba: &mut [u8], width: u32, height: u32, radius: f32) {
    if radius <= 0. {
        return;
    }
    let (width, height) = (width as usize, height as usize);
    let r = radius as isize;
    let edge = (radius.fract() * 256.).round() as u32;
    let weight = (2 * r + 1) as u32 * 256 + 2 * edge;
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
                [rgba[p], rgba[p + 1], rgba[p + 2], rgba[p + 3]]
            }));
            let mut sums = [0u32; 4];
            let at = |i: isize| line[i.clamp(0, length as isize - 1) as usize];
            for i in -r..=r {
                for (sum, c) in sums.iter_mut().zip(at(i)) {
                    *sum += u32::from(c);
                }
            }
            for i in 0..length {
                let p = start + i * step;
                let left = at(i as isize - r - 1);
                let right = at(i as isize + r + 1);
                let out = at(i as isize - r);
                for c in 0..4 {
                    let ends = u32::from(left[c]) + u32::from(right[c]);
                    let value = sums[c] * 256 + ends * edge;
                    rgba[p + c] = ((value + weight / 2) / weight) as u8;
                    sums[c] = sums[c] + u32::from(right[c]) - u32::from(out[c]);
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
    fn brighten_moves_every_channel() {
        let mut rgba = vec![10, 128, 250, 255];
        brighten(&mut rgba, 20.0);
        assert_eq!(rgba, [30, 148, 255, 255]);
        brighten(&mut rgba, -40.0);
        assert_eq!(rgba, [0, 108, 215, 255]);
    }

    #[test]
    fn tint_moves_green_against_red_and_blue() {
        let gray = vec![100, 100, 100, 255];
        let mut rgba = gray.clone();
        tint(&mut rgba, 0.0);
        assert_eq!(rgba, gray);
        tint(&mut rgba, -1.0);
        assert_eq!(rgba, [85, 130, 85, 255]);
        let mut rgba = gray.clone();
        tint(&mut rgba, 1.0);
        assert_eq!(rgba, [115, 70, 115, 255]);
    }

    #[test]
    fn vibrance_saturates_dull_colors_most() {
        let dull = [120, 100, 100, 255];
        let vivid = [240, 40, 40, 255];
        let mut rgba: Vec<u8> = dull.into_iter().chain(vivid).collect();
        vibrance(&mut rgba, 1.0);
        let spread = |p: &[u8]| i32::from(p[0]) - i32::from(p[1]);
        let (dull_gain, vivid_gain) = (spread(&rgba[..4]) - 20, spread(&rgba[4..]) - 200);
        assert!(dull_gain > 0, "{rgba:?}");
        // The vivid red is already near the edge, so it gains little.
        assert!(dull_gain * 200 > vivid_gain * 20, "{rgba:?}");
        let mut gray: Vec<u8> = dull.to_vec();
        vibrance(&mut gray, -1.0);
        assert_eq!(gray[0], gray[1]);
        assert_eq!(gray[1], gray[2]);
    }

    #[test]
    fn hdr_lifts_shadows_but_keeps_black_and_white() {
        let mut rgba = vec![0, 40, 255, 255];
        hdr(&mut rgba);
        assert_eq!(rgba[0], 0);
        assert!(rgba[1] > 40, "{rgba:?}");
        assert_eq!(rgba[2], 255);
    }

    #[test]
    fn sharpen_raises_edge_contrast() {
        // A gray step from dark to light, one row high.
        let mut rgba: Vec<u8> = [[64u8, 64, 64, 255]; 4]
            .into_iter()
            .chain([[192, 192, 192, 255]; 4])
            .flatten()
            .collect();
        let before = rgba.clone();
        sharpen(&mut rgba, 8, 1, 1.0);
        assert!(rgba[3 * 4] < before[3 * 4]);
        assert!(rgba[4 * 4] > before[4 * 4]);
        let mut soft = before.clone();
        sharpen(&mut soft, 8, 1, -1.0);
        assert!(soft[3 * 4] > before[3 * 4]);
    }

    #[test]
    fn zoom_magnifies_the_middle() {
        // Four pixels across: black, red, green, white.
        let mut rgba = vec![
            0, 0, 0, 255, 255, 0, 0, 255, 0, 255, 0, 255, 255, 255, 255, 255,
        ];
        let before = rgba.clone();
        zoom(&mut rgba, 4, 1, 1.0);
        assert_eq!(rgba, before);
        zoom(&mut rgba, 4, 1, 2.0);
        assert_eq!(
            rgba,
            [
                255, 0, 0, 255, 255, 0, 0, 255, 0, 255, 0, 255, 0, 255, 0, 255
            ]
        );
    }

    #[test]
    fn blur_softens_edges() {
        // A white column on black, three pixels high.
        let (width, height) = (9, 3);
        let mut rgba = vec![0u8; width * height * 4];
        for y in 0..height {
            rgba[(y * width + 4) * 4..][..3].copy_from_slice(&[255; 3]);
        }
        box_blur(&mut rgba, width as u32, height as u32, 1.);
        let red = |x: usize| rgba[(width + x) * 4];
        assert_eq!((red(2), red(3), red(4), red(5), red(6)), (0, 85, 85, 85, 0));
    }

    #[test]
    fn blur_filters_color_and_coverage_with_the_same_weights() {
        let mut pixels = [0, 0, 0, 0, 255, 0, 0, 255, 0, 0, 0, 0];
        box_blur(&mut pixels, 3, 1, 0.5);
        assert_eq!(pixels, [64, 0, 0, 64, 128, 0, 0, 128, 64, 0, 0, 64]);
    }

    /// Drawing the moving layer onto a cached exposure, as live view
    /// does, produces the same picture as a one-shot render.
    #[test]
    fn cached_set_matches_capture() {
        for scene in Scene::ALL {
            let (width, height) = (237, 153);
            let gain = [0.8, 1.0, 1.2];
            let mut rgba = vec![0; width as usize * height as usize * 4];
            let mut canvas = Canvas {
                rgba: &mut rgba,
                width,
                height,
                gain,
            };
            scene.draw_set(&mut canvas, Defocus::default());
            scene.draw_subject(&mut canvas, Some(0.7), 0.);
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
        let spread = |rgba: &[u8]| rgba.iter().map(|v| u32::from(v.abs_diff(128))).sum::<u32>();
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
