//! The full size JPEG a Canon RAW file holds (EX10, C4).
//!
//! Every Canon RAW file carries the camera's own full size JPEG of the
//! picture beside the sensor data. Reading it needs only the file's
//! container, never the RAW data itself, so the program needs no RAW decoder
//! (R6). CR3 files are ISO base media files whose first track is the JPEG;
//! CR2 files are TIFF files whose first image is the JPEG.
//!
//! RAW files can come from anywhere, so a damaged file only ever means no
//! JPEG is found: every length and offset is checked against the file.

/// The start of every JPEG.
const JPEG_START: [u8; 2] = [0xFF, 0xD8];
/// How deep boxes are searched for the first track of a CR3 file.
const MAX_DEPTH: usize = 8;

/// The full size JPEG a Canon RAW file holds, if it is a CR3 or CR2 file
/// that holds one.
pub fn embedded_jpeg(file: &[u8]) -> Option<&[u8]> {
    let jpeg = if file.get(4..8) == Some(b"ftyp") {
        cr3_jpeg(file)?
    } else {
        cr2_jpeg(file)?
    };
    jpeg.starts_with(&JPEG_START).then_some(jpeg)
}

/// One ISO base media box: its type and what it holds.
struct Atom<'a> {
    kind: [u8; 4],
    body: &'a [u8],
}

/// The boxes laid end to end in `data`. Iteration stops at the first box
/// that does not fit.
fn boxes(mut data: &[u8]) -> impl Iterator<Item = Atom<'_>> {
    std::iter::from_fn(move || {
        let size = u64::from(be_u32(data, 0)?);
        let kind: [u8; 4] = data.get(4..8)?.try_into().ok()?;
        let (header, size) = match size {
            0 => (8, data.len() as u64),
            1 => (16, be_u64(data, 8)?),
            size => (8, size),
        };
        if size < header as u64 || size > data.len() as u64 {
            return None;
        }
        let size = usize::try_from(size).ok()?;
        let body = data.get(header..size)?;
        data = &data[size..];
        Some(Atom { kind, body })
    })
}

/// The first box of a kind among `data`'s boxes.
fn child<'a>(data: &'a [u8], kind: &[u8; 4]) -> Option<&'a [u8]> {
    boxes(data).find(|b| &b.kind == kind).map(|b| b.body)
}

/// A CR3 file's first track, the full size JPEG: the first sample of the
/// first `trak` in `moov`.
fn cr3_jpeg(file: &[u8]) -> Option<&[u8]> {
    let moov = child(file, b"moov")?;
    let trak = child(moov, b"trak")?;
    let stbl = find(trak, b"stbl", 0)?;
    let size = first_sample_size(child(stbl, b"stsz")?)?;
    // The chunk offsets: version and flags, the count, then the offsets,
    // 64 bit in `co64` and 32 bit in `stco`.
    let (entries, offset) = match child(stbl, b"co64") {
        Some(co64) => (be_u32(co64, 4)?, be_u64(co64, 8)?),
        None => {
            let stco = child(stbl, b"stco")?;
            (be_u32(stco, 4)?, u64::from(be_u32(stco, 8)?))
        }
    };
    if entries == 0 {
        return None;
    }
    let start = usize::try_from(offset).ok()?;
    let end = start.checked_add(usize::try_from(size).ok()?)?;
    file.get(start..end)
}

/// The first box of a kind anywhere under `data`, searching each box's
/// children in order.
fn find<'a>(data: &'a [u8], kind: &[u8; 4], depth: usize) -> Option<&'a [u8]> {
    if depth > MAX_DEPTH {
        return None;
    }
    boxes(data).find_map(|b| {
        if &b.kind == kind {
            Some(b.body)
        } else if CONTAINERS.contains(&&b.kind) {
            find(b.body, kind, depth + 1)
        } else {
            None
        }
    })
}

/// The boxes on the way from a track to its sample table.
const CONTAINERS: [&[u8; 4]; 3] = [b"mdia", b"minf", b"stbl"];

/// The size of the first sample in a sample size box.
fn first_sample_size(stsz: &[u8]) -> Option<u32> {
    // Version and flags, then a size shared by every sample or 0, then the
    // sample count, then each sample's size when they differ.
    let shared = be_u32(stsz, 4)?;
    let count = be_u32(stsz, 8)?;
    if count == 0 {
        return None;
    }
    if shared != 0 {
        return Some(shared);
    }
    be_u32(stsz, 12)
}

/// A CR2 file's first image, the full size JPEG: the strip of its first
/// TIFF directory.
fn cr2_jpeg(file: &[u8]) -> Option<&[u8]> {
    let little = match file.get(0..4)? {
        [b'I', b'I', 0x2A, 0x00] => true,
        [b'M', b'M', 0x00, 0x2A] => false,
        _ => return None,
    };
    let u16_at = |at: usize| {
        let bytes: [u8; 2] = file.get(at..at.checked_add(2)?)?.try_into().ok()?;
        Some(if little {
            u16::from_le_bytes(bytes)
        } else {
            u16::from_be_bytes(bytes)
        })
    };
    let u32_at = |at: usize| {
        let bytes: [u8; 4] = file.get(at..at.checked_add(4)?)?.try_into().ok()?;
        Some(if little {
            u32::from_le_bytes(bytes)
        } else {
            u32::from_be_bytes(bytes)
        })
    };
    let directory = usize::try_from(u32_at(4)?).ok()?;
    let entries = usize::from(u16_at(directory)?);
    let mut offset = None;
    let mut length = None;
    for index in 0..entries {
        let entry = directory
            .checked_add(2)?
            .checked_add(index.checked_mul(12)?)?;
        // Only a single SHORT (3) or LONG (4) value is a strip this file can
        // hold; the value sits in the entry itself.
        let value = match (u16_at(entry + 2)?, u32_at(entry + 4)?) {
            (3, 1) => u32::from(u16_at(entry + 8)?),
            (4, 1) => u32_at(entry + 8)?,
            _ => continue,
        };
        match u16_at(entry)? {
            0x0111 => offset = Some(value),
            0x0117 => length = Some(value),
            _ => {}
        }
    }
    let start = usize::try_from(offset?).ok()?;
    let end = start.checked_add(usize::try_from(length?).ok()?)?;
    file.get(start..end)
}

fn be_u32(data: &[u8], at: usize) -> Option<u32> {
    let bytes = data.get(at..at.checked_add(4)?)?;
    Some(u32::from_be_bytes(bytes.try_into().ok()?))
}

fn be_u64(data: &[u8], at: usize) -> Option<u64> {
    let bytes = data.get(at..at.checked_add(8)?)?;
    Some(u64::from_be_bytes(bytes.try_into().ok()?))
}

/// A CR3 file laid out as a Canon camera lays it out, as far as reading its
/// JPEG goes: its first track holds `jpeg` and a later one `sensor`, the
/// RAW data. The simulated camera saves its RAW files this way (C9).
#[cfg(any(test, debug_assertions))]
pub fn cr3(jpeg: &[u8], sensor: &[u8]) -> Vec<u8> {
    fn boxed(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let size = u32::try_from(body.len() + 8).unwrap_or(u32::MAX);
        let mut out = size.to_be_bytes().to_vec();
        out.extend_from_slice(kind);
        out.extend_from_slice(body);
        out
    }
    fn track(offset: u64, size: usize) -> Vec<u8> {
        let size = u32::try_from(size).unwrap_or(u32::MAX);
        let mut stsz = vec![0; 4];
        stsz.extend_from_slice(&0u32.to_be_bytes());
        stsz.extend_from_slice(&1u32.to_be_bytes());
        stsz.extend_from_slice(&size.to_be_bytes());
        let mut co64 = vec![0; 4];
        co64.extend_from_slice(&1u32.to_be_bytes());
        co64.extend_from_slice(&offset.to_be_bytes());
        let stbl = [boxed(b"stsz", &stsz), boxed(b"co64", &co64)].concat();
        let minf = boxed(b"stbl", &stbl);
        let mdia = boxed(b"minf", &minf);
        boxed(b"trak", &boxed(b"mdia", &mdia))
    }
    let ftyp = boxed(b"ftyp", b"crx \0\0\0\x01crx isom");
    // The tracks' offsets depend on the size of `moov`, which does not
    // depend on the offsets, so it is laid out once to measure it.
    let moov_size = boxed(b"moov", &[track(0, 0), track(0, 0)].concat()).len();
    let data_start = (ftyp.len() + moov_size + 8) as u64;
    let moov = boxed(
        b"moov",
        &[
            track(data_start, jpeg.len()),
            track(data_start + jpeg.len() as u64, sensor.len()),
        ]
        .concat(),
    );
    let mdat = boxed(b"mdat", &[jpeg, sensor].concat());
    [ftyp, moov, mdat].concat()
}

#[cfg(test)]
mod tests {
    use super::*;

    const JPEG: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3, 0xFF, 0xD9];

    fn cr2(jpeg: &[u8]) -> Vec<u8> {
        let mut file = b"II\x2A\x00".to_vec();
        file.extend_from_slice(&16u32.to_le_bytes());
        file.extend_from_slice(b"CR\x02\x00\0\0\0\0");
        // The first directory: an unrelated SHORT, the strip offset, and
        // its length.
        file.extend_from_slice(&3u16.to_le_bytes());
        let entry = |file: &mut Vec<u8>, tag: u16, kind: u16, value: u32| {
            file.extend_from_slice(&tag.to_le_bytes());
            file.extend_from_slice(&kind.to_le_bytes());
            file.extend_from_slice(&1u32.to_le_bytes());
            file.extend_from_slice(&value.to_le_bytes());
        };
        let start = 16 + 2 + 3 * 12 + 4;
        entry(&mut file, 0x0100, 3, 6000);
        entry(&mut file, 0x0111, 4, start);
        entry(&mut file, 0x0117, 4, jpeg.len() as u32);
        file.extend_from_slice(&0u32.to_le_bytes());
        file.extend_from_slice(jpeg);
        file.extend_from_slice(b"sensor data");
        file
    }

    #[test]
    fn cr3_files_give_their_first_track() {
        let file = cr3(JPEG, b"sensor data");
        assert_eq!(embedded_jpeg(&file), Some(JPEG));
    }

    #[test]
    fn cr2_files_give_their_first_strip() {
        let file = cr2(JPEG);
        assert_eq!(embedded_jpeg(&file), Some(JPEG));
    }

    #[test]
    fn other_files_give_nothing() {
        assert_eq!(embedded_jpeg(b""), None);
        assert_eq!(embedded_jpeg(JPEG), None);
        // A track that holds no JPEG.
        assert_eq!(embedded_jpeg(&cr3(b"not a jpeg", b"")), None);
    }

    /// No damaged file panics or reads past its end.
    #[test]
    fn damaged_files_give_nothing() {
        for file in [cr3(JPEG, b"sensor data"), cr2(JPEG)] {
            for len in 0..file.len() {
                let cut = &file[..len];
                if let Some(jpeg) = embedded_jpeg(cut) {
                    assert_eq!(jpeg, JPEG);
                }
            }
            for at in 0..file.len() {
                for byte in [0x00, 0x01, 0x7F, 0xFF] {
                    let mut broken = file.clone();
                    broken[at] = byte;
                    let _ = embedded_jpeg(&broken);
                }
            }
        }
    }
}
