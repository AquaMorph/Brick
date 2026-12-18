//! The folder icon on Windows: Explorer's own folder art made Brick's, in a
//! hidden `.ico` in the folder that its hidden `desktop.ini`
//! points to by a relative path, so it travels with the folder.

use std::fs;
use std::path::Path;

use brick_folder_icon::windows as explorer;
use brick_project::folder_icon::{WINDOWS_DESKTOP_INI, WINDOWS_ICON};

use super::{Place, brand, ico, png};

/// Where Buddy goes on Explorer's folder: centered on its front.
pub const PLACE: Place = Place {
    center: [0.5, 0.6],
    height: 0.3,
};

/// The sizes Explorer shows a folder at, in pixels, each drawn on its own
/// so Explorer uses the folder art Windows draws for that size.
const SIZES: [u32; 6] = [16, 24, 32, 48, 64, 256];

pub fn set(root: &Path) -> Result<(), String> {
    let desktop_ini = root.join(WINDOWS_DESKTOP_INI);
    // A folder that already has one has its icon, from Brick or the user.
    if desktop_ini.exists() {
        return Ok(());
    }
    let mut images = Vec::with_capacity(SIZES.len());
    for size in SIZES {
        let mut pixels = explorer::folder_art(size).ok_or("Explorer's folder art is missing")?;
        brand(&mut pixels, size, PLACE);
        images.push((size, png(&pixels, size)?));
    }
    let icon = root.join(WINDOWS_ICON);
    let write = |path: &Path, bytes: &[u8]| {
        fs::write(path, bytes).map_err(|e| format!("{}: {e}", path.display()))
    };
    write(&icon, &ico(&images))?;
    write(
        &desktop_ini,
        format!("[.ShellClassInfo]\r\nIconResource={WINDOWS_ICON},0\r\n").as_bytes(),
    )?;
    explorer::mark(root, &desktop_ini, &icon)
}
