//! The macOS app's icon (U7), `Brick.icns`, which `iconutil` makes from
//! PNGs of the icon drawn from the same shapes as the program's window icon
//! (`crates/brick/src/icon.rs`), in the form macOS gives app icons: Buddy on
//! a rounded square with smooth corners, inside the margin Apple's app icon
//! grid keeps for its shadow.

use std::path::Path;

use super::icon;
use crate::screenshot_diff::{Picture, write};

/// The sizes `iconutil` takes, in points, each also drawn twice as big for
/// Retina displays. Finder and the Dock pick the one closest to the size
/// they draw it at.
const SIZES: [u32; 5] = [16, 32, 128, 256, 512];

/// Writes the icon into `iconset`, a folder named `.iconset`, as the PNGs
/// `iconutil` makes an `.icns` file from.
pub fn write_iconset(iconset: &Path) -> Result<(), String> {
    super::create_dir(iconset)?;
    for (name, pixels) in images() {
        let picture = Picture {
            width: pixels,
            height: pixels,
            rgba: icon::macos_rgba(pixels),
        };
        write(&iconset.join(name), &picture)?;
    }
    Ok(())
}

/// The name of each image in the iconset, and its size in pixels.
fn images() -> impl Iterator<Item = (String, u32)> {
    SIZES.into_iter().flat_map(|size| {
        [
            (format!("icon_{size}x{size}.png"), size),
            (format!("icon_{size}x{size}@2x.png"), size * 2),
        ]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iconset_has_each_size_iconutil_takes() {
        let names: Vec<(String, u32)> = images().collect();
        assert_eq!(names.len(), 10);
        assert!(names.contains(&("icon_512x512@2x.png".into(), 1024)));
        assert!(names.contains(&("icon_16x16.png".into(), 16)));
    }

    #[test]
    fn macos_icon_keeps_its_margin_clear() {
        let size = 256;
        let rgba = icon::macos_rgba(size);
        let alpha = |x: u32, y: u32| rgba[((y * size + x) * 4 + 3) as usize];
        // The corners and the top margin are clear; the middle is opaque.
        assert_eq!(alpha(0, 0), 0);
        assert_eq!(alpha(size / 2, 2), 0);
        assert_eq!(alpha(size / 2, size / 2), 255);
    }
}
