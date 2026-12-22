//! The full size JPEG a Canon RAW file holds (EX10, C4).
//!
//! Every Canon RAW file carries the camera's own full size JPEG of the
//! picture beside the sensor data. Reading it needs only the file's
//! container, never the RAW data itself, so the program needs no RAW decoder
//! (R6). CR3 files are ISO base media files whose first track is the JPEG;
//! CR2 files are TIFF files whose first image is the JPEG.
//!
//! It also reads whether the lens stabilizer was on, which Canon records in
//! the maker notes of every RAW file and JPEG it takes (C16).
//!
//! RAW files can come from anywhere, so a damaged file only ever means no
//! JPEG or setting is found: every length and offset is checked against the
//! file.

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

/// Whether a Canon RAW file came without all of its sensor data, as from a
/// download that was cut off (C7). A CR3 file's data box is its last and
/// says how long it is; a file of any other kind is only checked for being
/// too short to say what it is. The camera is asked how long each file is
/// as it is downloaded.
pub fn is_cut_off(file: &[u8]) -> bool {
    file.len() < 8 || (file.get(4..8) == Some(b"ftyp") && child(file, b"mdat").is_none())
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

/// The maker note tag holding Canon's camera settings, and the place of the
/// image stabilization setting among them.
const CAMERA_SETTINGS: u16 = 0x0001;
const IMAGE_STABILIZATION: usize = 34;
/// The Exif tags leading to the maker notes.
const EXIF_IFD: u16 = 0x8769;
const MAKER_NOTE: u16 = 0x927C;
/// The UUID of the box in a CR3 file's `moov` holding its metadata.
const CANON_METADATA: [u8; 16] = [
    0x85, 0xC0, 0xB6, 0x87, 0x82, 0x0F, 0x11, 0xE0, 0x81, 0x11, 0xF4, 0xCE, 0x46, 0x2B, 0x6A, 0x48,
];

/// Whether the lens stabilizer was on when a Canon camera took the picture
/// in `file`, a CR3 file or a JPEG, if the camera recorded it (C16). Canon
/// records it as Off, On, Shoot Only, Panning, or Dynamic, with 256 added
/// on newer cameras; every mode but Off counts as on.
pub fn stabilizer(file: &[u8]) -> Option<bool> {
    let value = if file.get(4..8) == Some(b"ftyp") {
        let notes = cr3_maker_notes(file)?;
        let tiff = Tiff::new(notes)?;
        tiff.short_at(CAMERA_SETTINGS, tiff.first_ifd()?, IMAGE_STABILIZATION)?
    } else {
        let tiff = Tiff::new(jpeg_exif(file)?)?;
        let exif = tiff.long(EXIF_IFD, tiff.first_ifd()?)?;
        let notes = tiff.long(MAKER_NOTE, usize::try_from(exif).ok()?)?;
        tiff.short_at(
            CAMERA_SETTINGS,
            usize::try_from(notes).ok()?,
            IMAGE_STABILIZATION,
        )?
    };
    match value & 0xFF {
        0 => Some(false),
        1..=4 => Some(true),
        _ => None,
    }
}

/// The maker notes of a CR3 file, a TIFF file of their own in the `CMT3`
/// box of its metadata box.
fn cr3_maker_notes(file: &[u8]) -> Option<&[u8]> {
    let moov = child(file, b"moov")?;
    boxes(moov)
        .filter(|b| &b.kind == b"uuid" && b.body.get(..16) == Some(&CANON_METADATA[..]))
        .find_map(|b| child(&b.body[16..], b"CMT3"))
}

/// The TIFF data of a JPEG's Exif segment.
fn jpeg_exif(file: &[u8]) -> Option<&[u8]> {
    if !file.starts_with(&JPEG_START) {
        return None;
    }
    let mut at = 2;
    loop {
        let marker = *file.get(at + 1)?;
        // The picture data starts, or the picture ends, before any Exif.
        if file[at] != 0xFF || marker == 0xDA || marker == 0xD9 {
            return None;
        }
        let length = usize::from(u16::from_be_bytes(
            file.get(at + 2..at + 4)?.try_into().ok()?,
        ));
        let segment = file.get(at + 4..at.checked_add(2 + length)?)?;
        if marker == 0xE1
            && let Some(tiff) = segment.strip_prefix(b"Exif\0\0")
        {
            return Some(tiff);
        }
        at += 2 + length;
    }
}

/// TIFF data, read in its own byte order. Offsets are from its start.
struct Tiff<'a> {
    data: &'a [u8],
    little: bool,
}

impl<'a> Tiff<'a> {
    fn new(data: &'a [u8]) -> Option<Self> {
        let little = match data.get(..2)? {
            b"II" => true,
            b"MM" => false,
            _ => return None,
        };
        Some(Self { data, little })
    }

    fn u16(&self, at: usize) -> Option<u16> {
        let bytes = self.data.get(at..at.checked_add(2)?)?.try_into().ok()?;
        Some(if self.little {
            u16::from_le_bytes(bytes)
        } else {
            u16::from_be_bytes(bytes)
        })
    }

    fn u32(&self, at: usize) -> Option<u32> {
        let bytes = self.data.get(at..at.checked_add(4)?)?.try_into().ok()?;
        Some(if self.little {
            u32::from_le_bytes(bytes)
        } else {
            u32::from_be_bytes(bytes)
        })
    }

    fn first_ifd(&self) -> Option<usize> {
        usize::try_from(self.u32(4)?).ok()
    }

    /// The entry for `tag` in the directory at `ifd`: its type, count, and
    /// where its value is, in the entry when it fits and elsewhere when not.
    fn entry(&self, tag: u16, ifd: usize) -> Option<(u16, u32, usize)> {
        let count = usize::from(self.u16(ifd)?);
        (0..count).find_map(|i| {
            let at = ifd.checked_add(2 + 12 * i)?;
            (self.u16(at)? == tag).then_some(())?;
            Some((self.u16(at + 2)?, self.u32(at + 4)?, at + 8))
        })
    }

    /// A tag's value as an offset or a single LONG.
    fn long(&self, tag: u16, ifd: usize) -> Option<u32> {
        let (_, _, value) = self.entry(tag, ifd)?;
        self.u32(value)
    }

    /// The SHORT at `index` of a tag holding several.
    fn short_at(&self, tag: u16, ifd: usize, index: usize) -> Option<u16> {
        const SHORT: u16 = 3;
        let (kind, count, value) = self.entry(tag, ifd)?;
        if kind != SHORT || index >= usize::try_from(count).ok()? {
            return None;
        }
        let values = if count > 2 {
            usize::try_from(self.u32(value)?).ok()?
        } else {
            value
        };
        self.u16(values.checked_add(2 * index)?)
    }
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
/// RAW data. The simulated camera saves its RAW files this way (C9), and
/// tests of the cameras' backends make them.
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

    #[test]
    fn a_file_missing_its_end_is_cut_off() {
        let file = cr3(JPEG, b"sensor data");
        assert!(!is_cut_off(&file));
        // What follows the data is not its own.
        assert!(!is_cut_off(&[file.as_slice(), b"padding"].concat()));
        for len in 8..file.len() {
            assert!(is_cut_off(&file[..len]), "{len} of {} bytes", file.len());
        }
        assert!(is_cut_off(b""));
        assert!(is_cut_off(&file[..7]));
        assert!(!is_cut_off(&cr2(JPEG)));
    }

    /// Canon's camera settings with image stabilization set to `value`, as
    /// a maker note directory at `at` in little endian TIFF data.
    fn camera_settings(at: u32, value: u16) -> Vec<u8> {
        let mut settings = [0u16; 40];
        settings[0] = 80;
        settings[IMAGE_STABILIZATION] = value;
        let mut ifd = 1u16.to_le_bytes().to_vec();
        ifd.extend_from_slice(&CAMERA_SETTINGS.to_le_bytes());
        ifd.extend_from_slice(&3u16.to_le_bytes());
        ifd.extend_from_slice(&40u32.to_le_bytes());
        ifd.extend_from_slice(&(at + 18).to_le_bytes());
        ifd.extend_from_slice(&0u32.to_le_bytes());
        ifd.extend(settings.iter().flat_map(|v| v.to_le_bytes()));
        ifd
    }

    /// A one entry directory at `at` whose tag points to `to`.
    fn pointer(tag: u16, kind: u16, to: u32) -> Vec<u8> {
        let mut ifd = 1u16.to_le_bytes().to_vec();
        ifd.extend_from_slice(&tag.to_le_bytes());
        ifd.extend_from_slice(&kind.to_le_bytes());
        ifd.extend_from_slice(&1u32.to_le_bytes());
        ifd.extend_from_slice(&to.to_le_bytes());
        ifd.extend_from_slice(&0u32.to_le_bytes());
        ifd
    }

    /// A JPEG whose Exif maker notes record image stabilization as `value`.
    fn jpeg_with(value: u16) -> Vec<u8> {
        // The header, then IFD0, the Exif directory, and the maker notes,
        // 18 bytes each but the last.
        let mut tiff = b"II\x2A\x00".to_vec();
        tiff.extend_from_slice(&8u32.to_le_bytes());
        tiff.extend(pointer(EXIF_IFD, 4, 26));
        tiff.extend(pointer(MAKER_NOTE, 7, 44));
        tiff.extend(camera_settings(44, value));
        let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 4, 0, 0, 0xFF, 0xE1];
        let length = u16::try_from(2 + 6 + tiff.len()).unwrap();
        jpeg.extend_from_slice(&length.to_be_bytes());
        jpeg.extend_from_slice(b"Exif\0\0");
        jpeg.extend(tiff);
        jpeg.extend_from_slice(&[0xFF, 0xDA, 0, 2, 0xFF, 0xD9]);
        jpeg
    }

    /// A CR3 file whose maker notes record image stabilization as `value`.
    fn cr3_with(value: u16) -> Vec<u8> {
        fn boxed(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
            let mut out = u32::try_from(body.len() + 8)
                .unwrap()
                .to_be_bytes()
                .to_vec();
            out.extend_from_slice(kind);
            out.extend_from_slice(body);
            out
        }
        let mut notes = b"II\x2A\x00".to_vec();
        notes.extend_from_slice(&8u32.to_le_bytes());
        notes.extend(camera_settings(8, value));
        let mut uuid = CANON_METADATA.to_vec();
        uuid.extend(boxed(b"CMT1", b"II\x2A\x00\x08\0\0\0\0\0"));
        uuid.extend(boxed(b"CMT3", &notes));
        let moov = boxed(b"moov", &boxed(b"uuid", &uuid));
        [boxed(b"ftyp", b"crx \0\0\0\x01crx isom"), moov].concat()
    }

    /// C16: the stabilizer is read from a JPEG and a CR3 file, as Canon
    /// cameras old and new record it.
    #[test]
    fn stabilizer_is_read_from_the_maker_notes() {
        for (value, on) in [
            (0, Some(false)),
            (1, Some(true)),
            (4, Some(true)),
            (256, Some(false)),
            (257, Some(true)),
            (0xFFFF, None),
        ] {
            assert_eq!(stabilizer(&jpeg_with(value)), on, "JPEG {value}");
            assert_eq!(stabilizer(&cr3_with(value)), on, "CR3 {value}");
        }
        assert_eq!(stabilizer(JPEG), None);
        assert_eq!(stabilizer(&cr3(JPEG, b"sensor data")), None);
        assert_eq!(stabilizer(b""), None);
    }

    /// No damaged maker notes panic or read past the file's end.
    #[test]
    fn damaged_maker_notes_give_nothing() {
        for file in [jpeg_with(257), cr3_with(257)] {
            for len in 0..file.len() {
                let _ = stabilizer(&file[..len]);
            }
            for at in 0..file.len() {
                for byte in [0x00, 0x01, 0x7F, 0xFF] {
                    let mut broken = file.clone();
                    broken[at] = byte;
                    let _ = stabilizer(&broken);
                }
            }
        }
    }
}
