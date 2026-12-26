//! Folder icons through the Windows shell.
//!
//! The calls here are `unsafe` in the bindings because they take raw
//! pointers and handles. The invariants they rely on are:
//!
//! - Every structure passed by pointer is initialized and sized as its
//!   function expects, and outlives the call.
//! - Every icon, bitmap, and device context made here is released exactly
//!   once, after its last use.

use std::path::Path;

use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits, HBITMAP,
    ReleaseDC,
};
use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_SYSTEM, FILE_FLAGS_AND_ATTRIBUTES, SetFileAttributesW,
};
use windows::Win32::UI::Shell::{
    PathMakeSystemFolderW, SHCNE_UPDATEITEM, SHCNF_PATHW, SHChangeNotify, SHDefExtractIconW,
    SHGSI_ICONLOCATION, SHGetStockIconInfo, SHSTOCKICONINFO, SIID_FOLDER,
};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO};
use windows::core::HSTRING;

/// Explorer's folder art, `size` pixels on a side, as RGBA with straight
/// alpha, row by row from the top.
pub fn folder_art(size: u32) -> Option<Vec<u8>> {
    let mut info = SHSTOCKICONINFO {
        cbSize: size_of::<SHSTOCKICONINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` is initialized with its size, as the call requires.
    unsafe { SHGetStockIconInfo(SIID_FOLDER, SHGSI_ICONLOCATION, &mut info) }.ok()?;
    let end = info
        .szPath
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(info.szPath.len());
    let file = HSTRING::from_wide(&info.szPath[..end]);
    let mut icon = HICON::default();
    // The size is asked for as its width in the low word and its height in
    // the high word.
    let sizes = size | (size << 16);
    // SAFETY: `icon` outlives the call, which writes the icon's handle to
    // it.
    let extracted =
        unsafe { SHDefExtractIconW(&file, info.iIcon, 0, Some(&mut icon), None, sizes) };
    if extracted.is_err() {
        return None;
    }
    let pixels = icon_pixels(icon, size);
    // SAFETY: the icon was made above and is not used again.
    let _ = unsafe { DestroyIcon(icon) };
    pixels
}

/// The pixels of `icon`, which is `size` pixels on a side.
fn icon_pixels(icon: HICON, size: u32) -> Option<Vec<u8>> {
    let mut info = ICONINFO::default();
    // SAFETY: `info` outlives the call, which fills it in.
    unsafe { GetIconInfo(icon, &mut info) }.ok()?;
    let pixels = bitmap_pixels(info.hbmColor, size);
    for bitmap in [info.hbmColor, info.hbmMask] {
        if !bitmap.is_invalid() {
            // SAFETY: `GetIconInfo` made these copies for the caller to
            // delete, and they are not used again.
            let _ = unsafe { DeleteObject(bitmap.into()) };
        }
    }
    let mut pixels = pixels?;
    // BGRA to RGBA.
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    // An icon without an alpha channel has none of its pixels opaque, and
    // would need its mask; the folder art of every Windows since Vista has
    // one.
    pixels
        .as_chunks::<4>()
        .0
        .iter()
        .any(|p| p[3] != 0)
        .then_some(pixels)
}

/// The pixels of `bitmap`, `size` pixels on a side, as 32 bit BGRA rows
/// from the top.
fn bitmap_pixels(bitmap: HBITMAP, size: u32) -> Option<Vec<u8>> {
    if bitmap.is_invalid() {
        return None;
    }
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size as i32,
            // Negative, for rows from the top.
            biHeight: -(size as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pixels = vec![0u8; size as usize * size as usize * 4];
    // SAFETY: the screen's device context, released below.
    let screen = unsafe { GetDC(None) };
    // SAFETY: `pixels` holds `size` rows of 32 bit pixels, as `info` asks
    // for, and both outlive the call.
    let rows = unsafe {
        GetDIBits(
            screen,
            bitmap,
            0,
            size,
            Some(pixels.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        )
    };
    // SAFETY: got above and not used again.
    unsafe { ReleaseDC(None, screen) };
    (rows == size as i32).then_some(pixels)
}

/// Has Explorer read `folder`'s `desktop.ini`, whose icon is in `icon`:
/// hides both files, marks the folder as one with a `desktop.ini` to read,
/// and tells Explorer its icon changed.
pub fn mark(folder: &Path, desktop_ini: &Path, icon: &Path) -> Result<(), String> {
    hide(desktop_ini, FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM)?;
    hide(icon, FILE_ATTRIBUTE_HIDDEN)?;
    let path = HSTRING::from(folder);
    // SAFETY: `path` is a path that outlives the call.
    if !unsafe { PathMakeSystemFolderW(&path) }.as_bool() {
        return Err(format!("{} could not be marked", folder.display()));
    }
    // SAFETY: `path` is the null terminated path `SHCNF_PATHW` says the
    // first item is, and outlives the call.
    unsafe {
        SHChangeNotify(
            SHCNE_UPDATEITEM,
            SHCNF_PATHW,
            Some(path.as_ptr().cast()),
            None,
        );
    }
    Ok(())
}

fn hide(file: &Path, attributes: FILE_FLAGS_AND_ATTRIBUTES) -> Result<(), String> {
    let path = HSTRING::from(file);
    // SAFETY: `path` is a path that outlives the call.
    unsafe { SetFileAttributesW(&path, attributes) }.map_err(|e| format!("{}: {e}", file.display()))
}
