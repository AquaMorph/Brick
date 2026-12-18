//! The folder icon on macOS: Finder's own folder art made Brick's, set through `NSWorkspace`, which keeps it in the folder's hidden
//! `Icon\r` file so it travels with the folder.
//!
//! The folder is marked with the version of the drawing and of macOS it
//! was drawn for, so it is drawn again when either changes, as when macOS
//! draws its folders anew. An icon without the mark is the user's, and is
//! kept.

use std::path::Path;

use brick_folder_icon::macos as finder;
use brick_project::folder_icon::MACOS_ICON;

use super::{Place, brand, premultiply, unpremultiply};

/// Where Buddy goes on Finder's folder: centered on its front, as tall as
/// the system's marks such as the Movies folder's film strip.
pub const PLACE: Place = Place {
    center: [0.5, 0.566],
    height: 0.31,
};

/// The extended attribute the folder is marked with.
const MARK: &str = "com.aquamorph.brick.folder-icon";
/// The version of the drawing, raised whenever it changes, so folders
/// drawn before are drawn again.
const VERSION: u32 = 3;

/// The sizes Finder shows a folder at, in pixels, each drawn on its own so
/// Finder uses the folder art macOS draws for that size.
const SIZES: [u32; 7] = [16, 32, 64, 128, 256, 512, 1024];

pub fn set(root: &Path) -> Result<(), String> {
    let mark = format!("{VERSION} {}", finder::system_version());
    if root.join(MACOS_ICON).exists() {
        match finder::attribute(root, MARK) {
            // Drawn already, for this drawing and this macOS.
            Some(current) if current == mark => return Ok(()),
            // Drawn by Brick before, so drawn again.
            Some(_) => {}
            // The user's own.
            None => return Ok(()),
        }
    }
    let mut images = Vec::with_capacity(SIZES.len());
    for size in SIZES {
        let mut pixels = finder::folder_art(size).ok_or("Finder's folder art is missing")?;
        unpremultiply(&mut pixels);
        brand(&mut pixels, size, PLACE);
        premultiply(&mut pixels);
        images.push((size, pixels));
    }
    if !finder::set_icon(root, &images) {
        return Err("Finder did not take the icon".into());
    }
    if finder::set_attribute(root, MARK, &mark) {
        Ok(())
    } else {
        Err("the folder could not be marked as having Brick's icon".into())
    }
}
