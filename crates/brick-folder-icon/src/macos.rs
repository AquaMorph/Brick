//! Folder icons through AppKit.
//!
//! The calls here are `unsafe` in the bindings only where they take raw
//! pointers or read extern statics. The invariants they rely on are:
//!
//! - A bitmap made with null planes allocates its own pixels, `bytesPerRow`
//!   bytes for each of its rows, which live as long as the bitmap.
//! - The extern statics are constant strings AppKit defines.
//! - Paths and names passed to the extended attribute calls are null
//!   terminated, and the buffers are as long as the sizes given with them.

use std::ffi::CString;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use objc2::AnyThread;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSBitmapImageRep, NSBundleImageExtension, NSDeviceRGBColorSpace, NSGraphicsContext, NSImage,
    NSImageNameFolder, NSWorkspace, NSWorkspaceIconCreationOptions,
};
use objc2_foundation::{NSBundle, NSPoint, NSProcessInfo, NSRect, NSSize, NSString};

/// Where Finder's folder art is kept.
const CORE_TYPES: &str = "/System/Library/CoreServices/CoreTypes.bundle";
/// The parts Finder draws a folder from since macOS 26, back to front: the
/// back flap with its tab, a sheet of paper, and the front flap. AppKit's
/// own folder image is still the single picture of earlier versions, which
/// has no paper and looks out of place beside Finder's folders.
const PARTS: [&str; 3] = [
    "FolderComponent_BackFlap",
    "FolderComponent_PaperSheet",
    "FolderComponent_FrontFlap",
];
/// The sizes the parts are drawn at, in points, each also drawn at twice
/// the pixels.
const PART_SIZES: [u32; 5] = [16, 32, 128, 256, 512];

/// Finder's folder art, `size` pixels on a side, as the current macOS draws
/// it, with the color multiplied by the alpha: from Finder's parts where
/// this macOS has them, or else AppKit's folder image.
pub fn folder_art(size: u32) -> Option<Vec<u8>> {
    let images = parts(size).or_else(|| {
        // SAFETY: a constant AppKit defines.
        let name = unsafe { NSImageNameFolder };
        Some(vec![NSImage::imageNamed(name)?])
    })?;
    let bitmap = bitmap(size)?;
    let context = NSGraphicsContext::graphicsContextWithBitmapImageRep(&bitmap)?;
    NSGraphicsContext::saveGraphicsState_class();
    NSGraphicsContext::setCurrentContext(Some(&context));
    let side = f64::from(size);
    for image in images {
        image.drawInRect(NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(side, side)));
    }
    context.flushGraphics();
    NSGraphicsContext::restoreGraphicsState_class();
    Some(pixels(&bitmap, size))
}

/// Finder's folder parts drawn for `size` pixels, back to front, or `None`
/// when this macOS does not have them all.
fn parts(size: u32) -> Option<Vec<Retained<NSImage>>> {
    let bundle = NSBundle::bundleWithPath(&NSString::from_str(CORE_TYPES))?;
    // The largest drawn for this size or smaller, whose pixels at twice
    // the size cover sizes between.
    let points = PART_SIZES
        .iter()
        .rev()
        .find(|&&points| points <= size)
        .unwrap_or(&PART_SIZES[0]);
    PARTS
        .iter()
        .map(|part| bundle.imageForResource(&NSString::from_str(&format!("{part}/image_{points}"))))
        .collect()
}

/// Gives `folder` an icon drawn at each of `images`' sizes, which Finder
/// chooses between for the size it shows the folder at, each with the color
/// multiplied by the alpha. Returns whether Finder took it.
pub fn set_icon(folder: &Path, images: &[(u32, Vec<u8>)]) -> bool {
    let Some(largest) = images.iter().map(|(size, _)| *size).max() else {
        return false;
    };
    let side = f64::from(largest);
    let image = NSImage::initWithSize(NSImage::alloc(), NSSize::new(side, side));
    for (size, rgba) in images {
        let Some(bitmap) = bitmap(*size) else {
            return false;
        };
        if !fill(&bitmap, *size, rgba) {
            return false;
        }
        // Every drawing covers the whole icon, at its own pixel density.
        bitmap.setSize(NSSize::new(side, side));
        image.addRepresentation(&bitmap);
    }
    let path = NSString::from_str(&folder.to_string_lossy());
    NSWorkspace::sharedWorkspace().setIcon_forFile_options(
        Some(&image),
        &path,
        NSWorkspaceIconCreationOptions(0),
    )
}

/// An empty RGBA bitmap `size` pixels on a side, with the color multiplied
/// by the alpha.
fn bitmap(size: u32) -> Option<Retained<NSBitmapImageRep>> {
    let side = size as isize;
    // SAFETY: null planes have the bitmap allocate its own pixels, and the
    // color space name is a constant AppKit defines.
    unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(),
            std::ptr::null_mut(),
            side,
            side,
            8,
            4,
            true,
            false,
            NSDeviceRGBColorSpace,
            0,
            32,
        )
    }
}

/// The pixels of a bitmap made by [`bitmap`].
fn pixels(bitmap: &NSBitmapImageRep, size: u32) -> Vec<u8> {
    let row = size as usize * 4;
    let stride = bitmap.bytesPerRow() as usize;
    let data = bitmap.bitmapData();
    let mut out = Vec::with_capacity(row * size as usize);
    for y in 0..size as usize {
        // SAFETY: the bitmap holds `stride` bytes for each of its `size`
        // rows, of which the first `row` are its pixels, and lives until
        // this returns.
        let line = unsafe { std::slice::from_raw_parts(data.add(y * stride), row) };
        out.extend_from_slice(line);
    }
    out
}

/// Copies `rgba` into a bitmap made by [`bitmap`]. Returns false when it is
/// not the bitmap's size.
fn fill(bitmap: &NSBitmapImageRep, size: u32, rgba: &[u8]) -> bool {
    let row = size as usize * 4;
    if rgba.len() != row * size as usize {
        return false;
    }
    let stride = bitmap.bytesPerRow() as usize;
    let data = bitmap.bitmapData();
    for (y, line) in rgba.chunks_exact(row).enumerate() {
        // SAFETY: as in `pixels`, and nothing else reads or writes the
        // bitmap while it is filled.
        let target = unsafe { std::slice::from_raw_parts_mut(data.add(y * stride), row) };
        target.copy_from_slice(line);
    }
    true
}

/// The version of macOS, as "Version 27.2.1 (Build 26B131)".
pub fn system_version() -> String {
    NSProcessInfo::processInfo()
        .operatingSystemVersionString()
        .to_string()
}

/// The extended attribute `name` of `path`, as text, or `None` when it has
/// none.
pub fn attribute(path: &Path, name: &str) -> Option<String> {
    let path = CString::new(path.as_os_str().as_bytes()).ok()?;
    let name = CString::new(name).ok()?;
    let mut value = vec![0u8; 256];
    // SAFETY: both strings are null terminated, and `value` is as long as
    // the size given.
    let read = unsafe {
        libc::getxattr(
            path.as_ptr(),
            name.as_ptr(),
            value.as_mut_ptr().cast(),
            value.len(),
            0,
            0,
        )
    };
    let read = usize::try_from(read).ok()?;
    value.truncate(read);
    String::from_utf8(value).ok()
}

/// Sets the extended attribute `name` of `path` to `value`. Returns whether
/// it was set.
pub fn set_attribute(path: &Path, name: &str, value: &str) -> bool {
    let (Ok(path), Ok(name)) = (
        CString::new(path.as_os_str().as_bytes()),
        CString::new(name),
    ) else {
        return false;
    };
    // SAFETY: both strings are null terminated, and `value` is as long as
    // the size given.
    let result = unsafe {
        libc::setxattr(
            path.as_ptr(),
            name.as_ptr(),
            value.as_ptr().cast(),
            value.len(),
            0,
            0,
        )
    };
    result == 0
}
