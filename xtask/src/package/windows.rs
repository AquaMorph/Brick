//! Builds the Windows installer (R1, B7): an MSI written to `dist/`, from
//! `crates/brick/windows/brick.wxs` with the WiX Toolset. It installs:
//!
//! ```text
//! C:\Program Files\Brick\
//! ├── brick.exe
//! ├── LICENSE.txt
//! ├── EDSDK.dll, EdsImage.dll    only when built with the EDSDK (R11), with
//! │                             the RAW engine folders of the EDSDK for RAW
//! │                             Develop
//! └── EDSDK-readme.txt           Canon's notice, only with the EDSDK
//! ```
//!
//! and a Start menu shortcut. The icon is drawn from the same shapes as the
//! program's window icon (`crates/brick/src/icon.rs`).
//!
//! Building it needs `wix` (WiX Toolset 5) and its UI extension:
//!
//! ```text
//! dotnet tool install --global wix --version 5.0.2
//! wix extension add --global WixToolset.UI.wixext/5.0.2
//! ```

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::{create_dir, icon, output, run_command, target_dir, write};
use crate::edsdk::workspace_root;
use crate::repo::remove_dir;

const UI_EXTENSION: &str = "WixToolset.UI.wixext";
const INSTALL_WIX: &str = "dotnet tool install --global wix --version 5.0.2";
const INSTALL_UI_EXTENSION: &str = "wix extension add --global WixToolset.UI.wixext/5.0.2";
/// The sizes in the installer's icon. Windows picks the closest one for the
/// Start menu, the taskbar, and the list of installed apps.
const ICON_SIZES: [u32; 6] = [16, 24, 32, 48, 64, 256];
/// Statically linking the C runtime lets the program run on a Windows that
/// has no Visual C++ redistributable installed.
const STATIC_CRT: &str = "-C target-feature=+crt-static";

pub fn run(formats: &[&str]) -> Result<(), String> {
    if !formats.is_empty() {
        return Err("Windows is only packaged as an MSI; it takes no formats".into());
    }
    let wix = output(Command::new("wix").arg("--version"))
        .map_err(|e| format!("{e}\npackaging needs the WiX Toolset: {INSTALL_WIX}"))?;
    eprintln!("using WiX Toolset {}", wix.trim());
    let extensions = output(Command::new("wix").args(["extension", "list", "--global"]))?;
    if !extensions.contains(UI_EXTENSION) {
        return Err(format!(
            "packaging needs the WiX UI extension: {INSTALL_UI_EXTENSION}"
        ));
    }

    let root = workspace_root();
    let version = env!("CARGO_PKG_VERSION");
    let arch = std::env::consts::ARCH;
    let wix_arch = wix_arch(arch)?;

    eprintln!("building brick (release)");
    let mut rustflags = std::env::var("RUSTFLAGS").unwrap_or_default();
    if !rustflags.is_empty() {
        rustflags.push(' ');
    }
    rustflags.push_str(STATIC_CRT);
    run_command(
        super::release_build(&root)?
            .env("RUSTFLAGS", rustflags)
            .env("CARGO_PROFILE_RELEASE_STRIP", "symbols")
            .current_dir(&root),
    )?;
    let program = target_dir(&root)?.join("release/brick.exe");

    let staging = root.join("dist/windows");
    remove_dir(&staging)?;
    create_dir(&staging)?;
    let icon = staging.join("brick.ico");
    write(&icon, &ico(&ICON_SIZES))?;
    let license = root.join("LICENSE");
    let license_rtf = staging.join("LICENSE.rtf");
    let text = fs::read_to_string(&license)
        .map_err(|e| format!("cannot read {}: {e}", license.display()))?;
    write(&license_rtf, rtf(&text).as_bytes())?;

    let define = |name: &str, value: &Path| format!("{name}={}", value.display());
    let mut wix = Command::new("wix");
    wix.args(["build", "-arch", wix_arch, "-ext", UI_EXTENSION])
        .arg("-d")
        .arg(format!("Version={}", msi_version(version)?))
        .arg("-d")
        .arg(format!(
            "Manufacturer={}",
            env!("CARGO_PKG_AUTHORS").replace(':', ", ")
        ))
        .arg("-d")
        .arg(define("Program", &program))
        .arg("-d")
        .arg(define("Icon", &icon))
        .arg("-d")
        .arg(define("License", &license))
        .arg("-d")
        .arg(define("LicenseRtf", &license_rtf));
    if let Some(sdk) = edsdk(&root, arch) {
        eprintln!("bundling the EDSDK from {}", sdk.display());
        wix.arg("-d").arg(define("Edsdk", &sdk));
        let notice = root.join("edsdk/readme.txt");
        if notice.exists() {
            wix.arg("-d").arg(define("EdsdkNotice", &notice));
        }
    } else {
        eprintln!("the EDSDK is not installed; packaging without DSLR support (R11)");
    }
    // Built in the staging directory so WiX's debug file stays there.
    let built = staging.join("Brick.msi");
    run_command(
        wix.arg("-o")
            .arg(&built)
            .arg(root.join("crates/brick/windows/brick.wxs")),
    )?;

    let msi = root.join(format!("dist/Brick-{version}-windows-{wix_arch}.msi"));
    fs::rename(&built, &msi)
        .map_err(|e| format!("cannot move the installer to {}: {e}", msi.display()))?;
    eprintln!("packaged {}", msi.display());
    Ok(())
}

/// The directory holding the EDSDK DLLs, when the program was built with
/// them. Found the same way `crates/brick-edsdk/build.rs` finds them.
fn edsdk(root: &Path, arch: &str) -> Option<PathBuf> {
    let sdk = std::env::var_os("BRICK_EDSDK_DIR")
        .map_or_else(|| root.join("edsdk/windows"), PathBuf::from);
    let dir = sdk.join(arch).canonicalize().ok()?;
    dir.join("EDSDK.lib").exists().then_some(dir)
}

/// WiX's name for an architecture.
fn wix_arch(arch: &str) -> Result<&'static str, String> {
    match arch {
        "x86_64" => Ok("x64"),
        "aarch64" => Ok("arm64"),
        "x86" => Ok("x86"),
        arch => Err(format!("Windows on {arch} cannot be packaged")),
    }
}

/// The MSI version of the date based program version (B8). An MSI version is
/// only numbers and its first field is at most 255, so the year is counted
/// from 2000: `2026.11.0` installs as `26.11.0`, and a pre-release such as
/// `2026.11.0-beta.1` as `26.11.0`.
fn msi_version(version: &str) -> Result<String, String> {
    let release = version.split(['-', '+']).next().unwrap_or(version);
    let (year, rest) = release
        .split_once('.')
        .ok_or_else(|| format!("version {version} is not YEAR.MONTH.RELEASE"))?;
    let year: u32 = year
        .parse()
        .map_err(|_| format!("version {version} does not start with a year"))?;
    match year.checked_sub(2000) {
        Some(major @ 0..=255) => Ok(format!("{major}.{rest}")),
        _ => Err(format!("version {version} has a year MSI cannot hold")),
    }
}

/// An `.ico` file holding the icon at each of `sizes`, as 32 bit bitmaps.
fn ico(sizes: &[u32]) -> Vec<u8> {
    let images: Vec<Vec<u8>> = sizes.iter().map(|&size| ico_bitmap(size)).collect();
    let mut ico = Vec::new();
    // Reserved, type 1 (icon), image count.
    for value in [0, 1, sizes.len() as u16] {
        ico.extend(value.to_le_bytes());
    }
    let mut offset = 6 + 16 * sizes.len();
    for (&size, image) in sizes.iter().zip(&images) {
        // 256 is written as 0.
        let side = if size >= 256 { 0 } else { size as u8 };
        ico.extend([side, side, 0, 0]);
        ico.extend(1u16.to_le_bytes()); // color planes
        ico.extend(32u16.to_le_bytes()); // bits per pixel
        ico.extend((image.len() as u32).to_le_bytes());
        ico.extend((offset as u32).to_le_bytes());
        offset += image.len();
    }
    for image in images {
        ico.extend(image);
    }
    ico
}

/// One image of an `.ico`: a bitmap header, the pixels from the bottom row
/// up as BGRA, and a transparency mask, left empty because the alpha channel
/// replaces it.
fn ico_bitmap(size: u32) -> Vec<u8> {
    let rgba = icon::rgba(size);
    let mask_row = size.div_ceil(32) * 4;
    let pixels_len = size * size * 4;
    let mut bitmap = Vec::new();
    bitmap.extend(40u32.to_le_bytes()); // header size
    bitmap.extend(size.to_le_bytes());
    // The height counts the pixels and the mask.
    bitmap.extend((size * 2).to_le_bytes());
    bitmap.extend(1u16.to_le_bytes()); // planes
    bitmap.extend(32u16.to_le_bytes()); // bits per pixel
    bitmap.extend(0u32.to_le_bytes()); // uncompressed
    bitmap.extend((pixels_len + mask_row * size).to_le_bytes());
    bitmap.extend([0; 16]); // resolution and palette, unused
    for row in rgba.chunks_exact(size as usize * 4).rev() {
        for pixel in row.as_chunks::<4>().0 {
            bitmap.extend([pixel[2], pixel[1], pixel[0], pixel[3]]);
        }
    }
    bitmap.resize(bitmap.len() + (mask_row * size) as usize, 0);
    bitmap
}

/// The license as RTF for the installer's license page. Lines are joined
/// into paragraphs, which are separated by blank lines.
fn rtf(text: &str) -> String {
    let mut rtf =
        String::from("{\\rtf1\\ansi\\deff0{\\fonttbl{\\f0\\fswiss Segoe UI;}}\\f0\\fs18\n");
    let text = text.replace("\r\n", "\n");
    for paragraph in text.split("\n\n") {
        let words: Vec<&str> = paragraph
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect();
        if words.is_empty() {
            continue;
        }
        rtf.push_str("{\\pard\\sa180 ");
        for c in words.join(" ").chars() {
            match c {
                '\\' | '{' | '}' => {
                    rtf.push('\\');
                    rtf.push(c);
                }
                c if c.is_ascii() => rtf.push(c),
                // RTF takes other characters as signed 16 bit units, with `?`
                // for readers that cannot show them.
                c => {
                    let mut units = [0; 2];
                    for unit in c.encode_utf16(&mut units) {
                        rtf.push_str(&format!("\\u{}?", *unit as i16));
                    }
                }
            }
        }
        rtf.push_str("\\par}\n");
    }
    rtf.push('}');
    rtf
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u16_at(bytes: &[u8], at: usize) -> u16 {
        u16::from_le_bytes([bytes[at], bytes[at + 1]])
    }

    fn u32_at(bytes: &[u8], at: usize) -> u32 {
        u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
    }

    #[test]
    fn ico_holds_each_size() {
        let ico = ico(&[16, 256]);
        assert_eq!(
            [u16_at(&ico, 0), u16_at(&ico, 2), u16_at(&ico, 4)],
            [0, 1, 2]
        );
        let mut end = 6 + 2 * 16;
        for (index, size) in [16u32, 256].into_iter().enumerate() {
            let entry = 6 + 16 * index;
            let side = if size == 256 { 0 } else { size as u8 };
            assert_eq!(ico[entry..entry + 2], [side, side]);
            assert_eq!(u16_at(&ico, entry + 6), 32);
            let len = u32_at(&ico, entry + 8) as usize;
            let offset = u32_at(&ico, entry + 12) as usize;
            assert_eq!(offset, end);
            end += len;
            // Pixels, then a mask row of whole 32 bit words per row.
            let mask = size.div_ceil(32) * 4 * size;
            assert_eq!(len as u32, 40 + size * size * 4 + mask);
            assert_eq!(u32_at(&ico, offset), 40);
            assert_eq!(u32_at(&ico, offset + 4), size);
            assert_eq!(u32_at(&ico, offset + 8), size * 2);
        }
        assert_eq!(ico.len(), end);
    }

    #[test]
    fn ico_rows_run_from_the_bottom_in_bgra() {
        let size = 32;
        let bitmap = ico_bitmap(size);
        let rgba = icon::rgba(size);
        let pixel = |x: u32, y: u32| {
            let at = ((y * size + x) * 4) as usize;
            [rgba[at + 2], rgba[at + 1], rgba[at], rgba[at + 3]]
        };
        // The first pixel written is the bottom left one.
        assert_eq!(bitmap[40..44], pixel(0, size - 1));
        let middle = 40 + (((size - 1 - 16) * size + 16) * 4) as usize;
        assert_eq!(bitmap[middle..middle + 4], pixel(16, 16));
    }

    #[test]
    fn license_becomes_rtf_paragraphs() {
        let rtf = rtf("MIT License\r\n\r\nCopyright (c) Zoë\n{braces} and \\ here\r\n");
        assert!(rtf.starts_with("{\\rtf1\\ansi"));
        assert!(rtf.contains("{\\pard\\sa180 MIT License\\par}\n"));
        assert!(
            rtf.contains(
                "{\\pard\\sa180 Copyright (c) Zo\\u235? \\{braces\\} and \\\\ here\\par}\n"
            )
        );
        assert!(rtf.ends_with("\\par}\n}"));
    }

    #[test]
    fn msi_versions_are_numbers() {
        assert_eq!(msi_version("2026.11.0").unwrap(), "26.11.0");
        assert_eq!(msi_version("2026.11.0-beta.1").unwrap(), "26.11.0");
        assert_eq!(msi_version("2027.1.2+build.5").unwrap(), "27.1.2");
        assert!(msi_version("1999.1.0").is_err());
        assert!(msi_version("2256.1.0").is_err());
        assert!(msi_version("x.1.0").is_err());
    }

    #[test]
    fn installer_defines_every_variable() {
        let wxs =
            fs::read_to_string(workspace_root().join("crates/brick/windows/brick.wxs")).unwrap();
        for name in [
            "Version",
            "Manufacturer",
            "Program",
            "Icon",
            "License",
            "LicenseRtf",
        ] {
            assert!(wxs.contains(&format!("$(var.{name})")), "{name}");
        }
        for name in ["Edsdk", "EdsdkNotice"] {
            assert!(wxs.contains(&format!("<?ifdef {name} ?>")), "{name}");
        }
        assert!(wxs.contains("<ui:WixUI Id=\"WixUI_InstallDir\""));
    }

    /// B7: Windows takes a package for an upgrade of Brick by this code, so
    /// another one would leave two copies installed.
    #[test]
    fn the_upgrade_code_never_changes() {
        let wxs = fs::read_to_string(workspace_root().join("crates/brick/windows/brick.wxs"));
        let wxs = wxs.unwrap();
        for part in [
            r#"UpgradeCode="7AD6E145-4F2D-432C-9C67-0F658353DB7F""#,
            r#"Scope="perMachine""#,
            "<MajorUpgrade ",
        ] {
            assert!(wxs.contains(part), "no {part}");
        }
    }
}
