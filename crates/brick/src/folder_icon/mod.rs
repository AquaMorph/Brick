//! Brick's folder for every project (P17), so a project stands out among
//! other folders in the file manager but keeps the shape of the operating
//! system's own: its folder art in brick red, with Buddy in light gray on
//! the front, as on the app icon.
//!
//! The icon is set when a project is created or opened, on a thread of its
//! own so opening never waits for it. It is only decoration: when it cannot
//! be set, the reason is logged and nothing is shown.

// Built for the tests on every Unix, so its drawing is tested on each.
#[cfg(any(target_os = "linux", all(test, unix)))]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "windows")]
mod windows;

use std::path::{Path, PathBuf};

use crate::icon;
use crate::logging;

/// Where Finder keeps a folder's own icon, on macOS.
pub const MACOS_ICON: &str = "Icon\r";
/// What has Explorer show a folder's icon, and the icon, on Windows.
pub const WINDOWS_DESKTOP_INI: &str = "desktop.ini";
pub const WINDOWS_ICON: &str = ".brick-folder.ico";
/// The icon Dolphin and Nautilus are pointed at, on Linux.
pub const LINUX_ICON: &str = ".brick-folder.png";

/// The files at the root of a project that hold its folder's icon, on any
/// system. Save Project As leaves them out (F6), as they only work beside
/// the system's own marks on the folder, which a copy does not have; the
/// copy gets its own icon when it is opened.
pub const FILES: [&str; 4] = [MACOS_ICON, WINDOWS_DESKTOP_INI, WINDOWS_ICON, LINUX_ICON];

/// Where Buddy goes on a folder's art, as shares of its side: the center of
/// Buddy's bounds (`icon::BUDDY_BOUNDS`), and how tall Buddy is.
#[derive(Clone, Copy)]
// Each platform places Buddy on its own folder art; the tests place it on
// every platform.
#[cfg_attr(
    not(any(target_os = "linux", target_os = "macos", target_os = "windows")),
    allow(dead_code)
)]
pub struct Place {
    pub center: [f32; 2],
    pub height: f32,
}

/// How saturated a pixel of the folder's art must be to be recolored, so
/// the paper inside it and its white highlights stay as they are.
const COLORED: f32 = 0.15;

/// Sets the icon of the project folder `root` in the background, unless it
/// already has one, so a picture the user gave the folder is kept.
pub fn apply(root: &Path) {
    // Tests open projects in temporary folders by the hundred, and must
    // not touch the file manager.
    if cfg!(test) {
        return;
    }
    let root: PathBuf = root.to_owned();
    let spawned = std::thread::Builder::new()
        .name("folder icon".into())
        .spawn(move || {
            if let Err(e) = set(&root) {
                logging::info(&format!(
                    "Could not set the folder icon of {}: {e}",
                    root.display()
                ));
            }
        });
    if let Err(e) = spawned {
        logging::info(&format!("Could not set the folder icon: {e}"));
    }
}

#[cfg(target_os = "linux")]
use linux::set;
#[cfg(target_os = "macos")]
use macos::set;
#[cfg(target_os = "windows")]
use windows::set;

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
fn set(_root: &Path) -> Result<(), String> {
    Ok(())
}

/// Makes the folder art in `pixels`, `size` by `size` RGBA pixels with
/// straight alpha, row by row from the top, Brick's: its colored parts
/// brick red (U2), keeping the system's shading, and Buddy on its front at
/// `place` in light gray, as on the app icon. Buddy's screen, buttons, and
/// the gaps between its faces are cut out, so the red shows through them.
/// Only the color changes, never the alpha, so the folder keeps its
/// outline.
// Each platform draws on its own folder art.
#[cfg_attr(
    not(any(target_os = "linux", target_os = "macos", target_os = "windows")),
    allow(dead_code)
)]
pub fn brand(pixels: &mut [u8], size: u32, place: Place) {
    let side = size as usize;
    let [_, _, _, tall] = icon::BUDDY_BOUNDS;
    let scale = place.height * size as f32 / tall;
    let (columns, rows, coverage) = icon::buddy_coverage(scale, true);
    // Whole pixels, so Buddy's edges stay as sharp as it was drawn.
    let left = (place.center[0] * size as f32 - columns as f32 / 2.0).round() as isize;
    let top = (place.center[1] * size as f32 - rows as f32 / 2.0).round() as isize;
    // The front of the folder, where Buddy stands, becomes brick red
    // itself, and every other part as much lighter or darker than it as it
    // was.
    let center = [place.center[0], place.center[1]]
        .map(|share| ((share * size as f32) as usize).min(side.saturating_sub(1)));
    let at = (center[1] * side + center[0]) * 4;
    let front = pixels
        .get(at..at + 3)
        .map_or(1.0, |rgb| luminance([rgb[0], rgb[1], rgb[2]]))
        .max(1.0 / 255.0);
    let brick = icon::BRICK.map(|c| f32::from(c) / 255.0);
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let rgb = [pixel[0], pixel[1], pixel[2]];
        let max = rgb.into_iter().max().unwrap_or(0);
        let min = rgb.into_iter().min().unwrap_or(0);
        if max == 0 || f32::from(max - min) / f32::from(max) < COLORED {
            continue;
        }
        let shade = luminance(rgb) / front;
        for (channel, brick) in pixel.iter_mut().zip(brick) {
            *channel = icon::byte(brick * shade);
        }
    }
    let mark = icon::MARK.map(|c| f32::from(c) / 255.0);
    for row in 0..rows {
        for column in 0..columns {
            let (x, y) = (left + column as isize, top + row as isize);
            if x < 0 || y < 0 || x >= side as isize || y >= side as isize {
                continue;
            }
            let covered = f32::from(coverage[row * columns + column]) / 255.0;
            if covered == 0.0 {
                continue;
            }
            let at = (y as usize * side + x as usize) * 4;
            for (channel, mark) in pixels[at..at + 3].iter_mut().zip(mark) {
                let value = f32::from(*channel) / 255.0;
                *channel = icon::byte(value + (mark - value) * covered);
            }
        }
    }
}

/// How light a color looks, from 0 to 1.
fn luminance([r, g, b]: [u8; 3]) -> f32 {
    (0.2126 * f32::from(r) + 0.7152 * f32::from(g) + 0.0722 * f32::from(b)) / 255.0
}

/// `pixels` as straight alpha, from color multiplied by alpha, as the
/// systems draw their icons.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn unpremultiply(pixels: &mut [u8]) {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let alpha = pixel[3];
        if alpha == 0 || alpha == 255 {
            continue;
        }
        for channel in &mut pixel[..3] {
            *channel = ((u32::from(*channel) * 255 + u32::from(alpha) / 2) / u32::from(alpha))
                .min(255) as u8;
        }
    }
}

/// `pixels` as color multiplied by alpha, from straight alpha.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn premultiply(pixels: &mut [u8]) {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let alpha = u32::from(pixel[3]);
        for channel in &mut pixel[..3] {
            *channel = ((u32::from(*channel) * alpha + 127) / 255) as u8;
        }
    }
}

/// An `.ico` file of PNG images, each with its size in pixels.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn ico(images: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    let count = images.len() as u16;
    out.extend([0u16, 1, count].iter().flat_map(|v| v.to_le_bytes()));
    let mut offset = 6 + 16 * u32::from(count);
    for (size, data) in images {
        // A side of 256 or more is written as 0.
        let side = u8::try_from(*size).unwrap_or(0);
        out.extend([side, side, 0, 0]);
        out.extend(1u16.to_le_bytes());
        out.extend(32u16.to_le_bytes());
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(offset.to_le_bytes());
        offset += data.len() as u32;
    }
    for (_, data) in images {
        out.extend(data);
    }
    out
}

/// A PNG of `size` by `size` RGBA pixels.
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub fn png(pixels: &[u8], size: u32) -> Result<Vec<u8>, String> {
    use image::ImageEncoder;
    let mut out = Vec::new();
    image::codecs::png::PngEncoder::new(&mut out)
        .write_image(pixels, size, size, image::ExtendedColorType::Rgba8)
        .map_err(|e| e.to_string())?;
    Ok(out)
}

#[cfg(test)]
mod tests;
