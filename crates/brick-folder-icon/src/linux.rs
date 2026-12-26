//! The folder icon on Linux. File managers here draw folders from the icon
//! theme, which there is no reading without an SVG renderer, so Brick draws
//! a folder of its own in the flat style of Adwaita and Breeze, made
//! Brick's as the other systems' folders are, and keeps it in a hidden PNG in the folder. Dolphin
//! reads it from the folder's `.directory` file, and Nautilus from the
//! folder's `metadata::custom-icon`, which GVfs keeps on this computer and
//! `gio` sets. Both name it by its full path, so they are pointed at it
//! again when the project has moved.

// The tests build it on every Unix, where only its drawing is used.
#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

use std::fs;
use std::io;
use std::path::Path;
use std::process::Command;

use brick_project::folder_icon::LINUX_ICON as ICON;

use super::{Place, brand, png};
use brick_icon as icon;

/// Where Buddy goes on the folder [`folder_art`] draws: centered on its
/// front.
pub const PLACE: Place = Place {
    center: [0.5, 0.585],
    height: 0.34,
};

/// The size the folder is drawn at, in pixels, which file managers scale
/// down from.
const SIZE: u32 = 512;
const DIRECTORY: &str = ".directory";
/// The folder's back and its tab, and its front, in the blues of Adwaita's
/// folders. Only how much lighter the front is than the back is kept, as
/// [`brand`] makes the front brick red.
const BACK: [u8; 3] = [0x43, 0x8d, 0xe6];
const FRONT: [u8; 3] = [0x62, 0xa0, 0xea];
/// The folder's parts, as `x`, `y`, width, height, and corner radius, on a
/// canvas 256 units on a side.
const TAB: [f32; 5] = [20.0, 32.0, 92.0, 40.0, 14.0];
const BACK_RECT: [f32; 5] = [20.0, 48.0, 216.0, 168.0, 14.0];
const FRONT_RECT: [f32; 5] = [20.0, 76.0, 216.0, 148.0, 14.0];

pub fn set(root: &Path) -> Result<(), String> {
    let icon = root.join(ICON);
    if !icon.exists() {
        let mut pixels = folder_art(SIZE);
        brand(&mut pixels, SIZE, PLACE);
        fs::write(&icon, png(&pixels, SIZE)?).map_err(|e| format!("{}: {e}", icon.display()))?;
    }
    let icon = fs::canonicalize(&icon).map_err(|e| format!("{}: {e}", icon.display()))?;
    point_dolphin(root, &icon)?;
    point_nautilus(root, &icon)
}

/// Brick's folder, `size` pixels on a side, as RGBA with straight alpha,
/// row by row from the top.
pub fn folder_art(size: u32) -> Vec<u8> {
    let side = size as usize;
    let scale = size as f32 / 256.0;
    let outline = |[x, y, width, height, radius]: [f32; 5]| -> Vec<[f32; 2]> {
        icon::rounded_rect([x, y, width, height], radius, scale)
            .into_iter()
            .map(|[x, y]| [x * scale, y * scale])
            .collect()
    };
    let back = icon::fill(side, side, &[outline(TAB), outline(BACK_RECT)]);
    let front = icon::fill(side, side, &[outline(FRONT_RECT)]);
    let mut out = Vec::with_capacity(side * side * 4);
    for (back, front) in back.into_iter().zip(front) {
        let alpha = front + back * (1.0 - front);
        let color = std::array::from_fn::<u8, 3, _>(|channel| {
            if alpha <= 0.0 {
                return 0;
            }
            let [b, f] = [BACK[channel], FRONT[channel]].map(|c| f32::from(c) / 255.0);
            icon::byte((f * front + b * back * (1.0 - front)) / alpha)
        });
        out.extend(color);
        out.push(icon::byte(alpha));
    }
    out
}

/// Points the `Icon` of the folder's `.directory` at `icon`, unless it
/// names an icon the user chose.
fn point_dolphin(root: &Path, icon: &Path) -> Result<(), String> {
    let path = root.join(DIRECTORY);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let Some(text) = with_icon(&text, &icon.to_string_lossy()) else {
        return Ok(());
    };
    fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))
}

/// `directory`, a `.directory` file, with its `Icon` set to `icon`, or
/// `None` when it already is or names an icon other than Brick's.
pub fn with_icon(directory: &str, icon: &str) -> Option<String> {
    let mut section = "";
    let mut lines: Vec<String> = Vec::new();
    let mut set = false;
    for line in directory.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            if section == "[Desktop Entry]" && !set {
                lines.push(format!("Icon={icon}"));
                set = true;
            }
            section = trimmed;
        } else if section == "[Desktop Entry]"
            && let Some(value) = trimmed.strip_prefix("Icon=")
        {
            if value == icon || !value.ends_with(ICON) {
                return None;
            }
            lines.push(format!("Icon={icon}"));
            set = true;
            continue;
        }
        lines.push(line.to_owned());
    }
    if !set {
        if section == "[Desktop Entry]" {
            lines.push(format!("Icon={icon}"));
        } else {
            if lines.last().is_some_and(|line| !line.trim().is_empty()) {
                lines.push(String::new());
            }
            lines.push("[Desktop Entry]".to_owned());
            lines.push(format!("Icon={icon}"));
        }
    }
    let mut text = lines.join("\n");
    text.push('\n');
    Some(text)
}

/// Points the folder's `metadata::custom-icon` at `icon` with `gio`, unless
/// it names an icon the user chose. Without `gio`, as on desktops other
/// than GNOME, there is nothing to set.
fn point_nautilus(root: &Path, icon: &Path) -> Result<(), String> {
    const KEY: &str = "metadata::custom-icon";
    let uri = file_uri(icon);
    let current = match Command::new("gio")
        .args(["info", "-a", KEY])
        .arg(root)
        .output()
    {
        Ok(output) => String::from_utf8_lossy(&output.stdout).into_owned(),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(format!("gio: {e}")),
    };
    let current = current
        .lines()
        .find_map(|line| line.trim().strip_prefix(&format!("{KEY}: ")))
        .map(str::to_owned);
    if current
        .as_deref()
        .is_some_and(|value| value == uri || !value.ends_with(ICON))
    {
        return Ok(());
    }
    let status = Command::new("gio")
        .args(["set", "-t", "string"])
        .arg(root)
        .arg(KEY)
        .arg(&uri)
        .status()
        .map_err(|e| format!("gio: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("gio set {KEY} failed: {status}"))
    }
}

/// The `file://` URI of the absolute path `path`, with every byte that is
/// not a letter, digit, `/`, `-`, `.`, `_`, or `~` escaped.
pub fn file_uri(path: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    let mut uri = String::from("file://");
    for &byte in path.as_os_str().as_bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~".contains(&byte) {
            uri.push(char::from(byte));
        } else {
            uri.push_str(&format!("%{byte:02X}"));
        }
    }
    uri
}
