//! Brick's icon (U7): a dark red brick wall (U2) on a black rounded square.
//! These are the shapes of `linux/com.aquamorph.brick.svg`, drawn without an
//! SVG renderer so the program can use the icon for its window and
//! `cargo xtask package` can turn it into the Windows installer's `.ico`,
//! which includes this file.
//!
//! It only uses the standard library, because both crates compile it.

/// The size the shapes are given at, in pixels.
pub const SIZE: u32 = 256;
const BACKGROUND: [u8; 3] = [0x0e, 0x0e, 0x0e];
const BACKGROUND_RADIUS: f32 = 40.0;
const BRICK: [u8; 3] = [0x96, 0x2a, 0x1e];
const BRICK_RADIUS: f32 = 4.0;
/// Each brick's `x`, `y`, width, and height.
const BRICKS: [[f32; 4]; 7] = [
    [28.0, 54.0, 96.0, 40.0],
    [132.0, 54.0, 96.0, 40.0],
    [28.0, 108.0, 44.0, 40.0],
    [80.0, 108.0, 96.0, 40.0],
    [184.0, 108.0, 44.0, 40.0],
    [28.0, 162.0, 96.0, 40.0],
    [132.0, 162.0, 96.0, 40.0],
];
/// Samples taken across each pixel in each direction, to smooth the edges.
const SAMPLES: u32 = 4;

/// The icon as `size` by `size` RGBA pixels, row by row from the top, with
/// straight (not premultiplied) alpha.
pub fn rgba(size: u32) -> Vec<u8> {
    let scale = SIZE as f32 / size as f32;
    let mut pixels = Vec::with_capacity(size as usize * size as usize * 4);
    for row in 0..size {
        for column in 0..size {
            // Colour summed over the covered samples, and how many there were.
            let mut sum = [0u32; 3];
            let mut covered = 0u32;
            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    let x = (column as f32 + (sx as f32 + 0.5) / SAMPLES as f32) * scale;
                    let y = (row as f32 + (sy as f32 + 0.5) / SAMPLES as f32) * scale;
                    let Some(colour) = colour_at(x, y) else {
                        continue;
                    };
                    covered += 1;
                    for (sum, channel) in sum.iter_mut().zip(colour) {
                        *sum += u32::from(channel);
                    }
                }
            }
            let all = SAMPLES * SAMPLES;
            for channel in sum {
                pixels.push(channel.checked_div(covered).unwrap_or(0) as u8);
            }
            pixels.push(((covered * 255 + all / 2) / all) as u8);
        }
    }
    pixels
}

/// The colour at a point in the icon's coordinates, or `None` outside it.
fn colour_at(x: f32, y: f32) -> Option<[u8; 3]> {
    let size = SIZE as f32;
    if !in_rounded_rect(x, y, [0.0, 0.0, size, size], BACKGROUND_RADIUS) {
        return None;
    }
    let brick = BRICKS
        .iter()
        .any(|&rect| in_rounded_rect(x, y, rect, BRICK_RADIUS));
    Some(if brick { BRICK } else { BACKGROUND })
}

fn in_rounded_rect(x: f32, y: f32, [left, top, width, height]: [f32; 4], radius: f32) -> bool {
    let (right, bottom) = (left + width, top + height);
    if x < left || x > right || y < top || y > bottom {
        return false;
    }
    // How far the point is into a corner's square, past the straight edges.
    let dx = (left + radius - x).max(x - (right - radius)).max(0.0);
    let dy = (top + radius - y).max(y - (bottom - radius)).max(0.0);
    dx * dx + dy * dy <= radius * radius
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(pixels: &[u8], size: u32, x: u32, y: u32) -> [u8; 4] {
        let at = ((y * size + x) * 4) as usize;
        pixels[at..at + 4].try_into().unwrap()
    }

    #[test]
    fn matches_the_svg() {
        let svg = include_str!("../linux/com.aquamorph.brick.svg");
        let hex = |[r, g, b]: [u8; 3]| format!("#{r:02x}{g:02x}{b:02x}");
        assert!(svg.contains(&format!(
            "<rect width=\"{SIZE}\" height=\"{SIZE}\" rx=\"{BACKGROUND_RADIUS}\" fill=\"{}\"/>",
            hex(BACKGROUND)
        )));
        assert!(svg.contains(&format!("<g fill=\"{}\">", hex(BRICK))));
        assert_eq!(svg.matches("rx=\"4\"").count(), BRICKS.len());
        for [x, y, width, height] in BRICKS {
            assert!(svg.contains(&format!(
                "<rect x=\"{x}\" y=\"{y}\" width=\"{width}\" height=\"{height}\" \
                 rx=\"{BRICK_RADIUS}\"/>"
            )));
        }
    }

    #[test]
    fn draws_bricks_on_a_rounded_background() {
        let pixels = rgba(SIZE);
        assert_eq!(pixels.len(), (SIZE * SIZE * 4) as usize);
        // The rounded corner is transparent.
        assert_eq!(pixel(&pixels, SIZE, 0, 0), [0, 0, 0, 0]);
        // Between the bricks is the background, and the bricks are brick red.
        assert_eq!(pixel(&pixels, SIZE, 128, 20), [0x0e, 0x0e, 0x0e, 255]);
        assert_eq!(pixel(&pixels, SIZE, 128, 100), [0x0e, 0x0e, 0x0e, 255]);
        assert_eq!(pixel(&pixels, SIZE, 128, 128), [0x96, 0x2a, 0x1e, 255]);
        // Edges are smoothed.
        let edge = pixel(&rgba(16), 16, 0, 1)[3];
        assert!(edge > 0 && edge < 255, "{edge}");
    }
}
