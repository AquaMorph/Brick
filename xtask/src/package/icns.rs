//! The macOS app's icon (U7), `Brick.icns`, which `iconutil` makes from
//! PNGs of the icon drawn from the same shapes as the program's window icon
//! (`crates/brick/src/icon.rs`), in the form macOS gives app icons: Buddy on
//! a rounded square with smooth corners, inside the margin Apple's app icon
//! grid keeps for its shadow.

use std::io::Write as _;
use std::path::Path;

use flate2::Crc;
use flate2::write::ZlibEncoder;

use super::{icon, write};

/// The sizes `iconutil` takes, in points, each also drawn twice as big for
/// Retina displays. Finder and the Dock pick the one closest to the size
/// they draw it at.
const SIZES: [u32; 5] = [16, 32, 128, 256, 512];

/// Writes the icon into `iconset`, a folder named `.iconset`, as the PNGs
/// `iconutil` makes an `.icns` file from.
pub fn write_iconset(iconset: &Path) -> Result<(), String> {
    super::create_dir(iconset)?;
    for (name, pixels) in images() {
        write(&iconset.join(name), &png(pixels, &icon::macos_rgba(pixels)))?;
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

/// A `size` by `size` PNG of `rgba`, its pixels row by row from the top.
fn png(size: u32, rgba: &[u8]) -> Vec<u8> {
    let row = size as usize * 4;
    // Each row starts with the filter it is stored with: none.
    let mut raw = Vec::with_capacity(rgba.len() + size as usize);
    for line in rgba.chunks(row) {
        raw.push(0);
        raw.extend(line);
    }
    let mut encoder = ZlibEncoder::new(Vec::new(), flate2::Compression::best());
    encoder
        .write_all(&raw)
        .expect("writing to memory cannot fail");
    let data = encoder.finish().expect("writing to memory cannot fail");

    let mut header = Vec::new();
    header.extend(size.to_be_bytes());
    header.extend(size.to_be_bytes());
    // 8 bits a channel, RGBA, deflate, no filter method, not interlaced.
    header.extend([8, 6, 0, 0, 0]);
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    for (kind, chunk) in [(b"IHDR", &header), (b"IDAT", &data), (b"IEND", &Vec::new())] {
        png.extend((chunk.len() as u32).to_be_bytes());
        let mut crc = Crc::new();
        crc.update(kind);
        crc.update(chunk);
        png.extend(kind);
        png.extend(chunk);
        png.extend(crc.sum().to_be_bytes());
    }
    png
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u32_at(bytes: &[u8], at: usize) -> usize {
        u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize
    }

    #[test]
    fn png_holds_its_pixels() {
        let rgba: Vec<u8> = (0..2 * 2 * 4).collect();
        let png = png(2, &rgba);
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&png[12..16], b"IHDR");
        assert_eq!([u32_at(&png, 16), u32_at(&png, 20)], [2, 2]);
        // The signature, then IHDR: its length, type, 13 bytes, and CRC.
        assert_eq!(&png[37..41], b"IDAT");
        let data = &png[41..41 + u32_at(&png, 33)];
        let mut raw = Vec::new();
        std::io::Read::read_to_end(&mut flate2::read::ZlibDecoder::new(data), &mut raw).unwrap();
        assert_eq!(raw[..9], [0, 0, 1, 2, 3, 4, 5, 6, 7]);
        assert_eq!(raw[9..], [0, 8, 9, 10, 11, 12, 13, 14, 15]);
        assert!(png.ends_with(b"IEND\xae\x42\x60\x82"));
    }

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
