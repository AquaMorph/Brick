//! What comes before a JPEG's picture data: its size, tables, and how its
//! blocks are laid out.
//!
//! JPEGs come from cameras, which may send damaged ones, so every length is
//! checked against the file and anything this decoder does not read is
//! refused rather than guessed at.

use crate::encode;

/// The order a block's 64 coefficients are stored in: for each place in
/// the zigzag order, the coefficient's index in row order.
pub const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20,
    13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59,
    52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

/// How many bits a Huffman code is looked up by at once. Longer codes are
/// rare and found bit by bit.
const FAST_BITS: u32 = 9;

pub struct Huffman {
    /// For each [`FAST_BITS`] bits, the length of the code they start with
    /// in the high byte and its symbol in the low byte, or 0 for a longer
    /// code.
    fast: Box<[u16; 1 << FAST_BITS]>,
    /// For each [`FAST_BITS`] bits that hold both an AC code and the value
    /// that follows it, the value in the high 16 bits, the zeros before it
    /// in bits 8 to 11, and the length of code and value in the low byte;
    /// otherwise 0.
    fast_ac: Box<[i32; 1 << FAST_BITS]>,
    /// For each length, the largest code of that length, or -1 if none.
    max: [i32; 17],
    /// For each length, what to add to a code of that length for the index
    /// of its symbol.
    offset: [i32; 17],
    symbols: [u8; 256],
}

impl Huffman {
    /// The table from a DHT segment's counts of codes of each length and
    /// their symbols, or `None` if the codes do not fit their lengths.
    pub fn new(counts: &[u8; 16], symbols: &[u8]) -> Option<Self> {
        let mut table = Self {
            fast: Box::new([0; 1 << FAST_BITS]),
            fast_ac: Box::new([0; 1 << FAST_BITS]),
            max: [-1; 17],
            offset: [0; 17],
            symbols: [0; 256],
        };
        if symbols.len() > 256 {
            return None;
        }
        table.symbols[..symbols.len()].copy_from_slice(symbols);
        let mut code = 0u32;
        let mut index = 0usize;
        for (length, &count) in (1..=16u32).zip(counts) {
            table.offset[length as usize] = index as i32 - code as i32;
            for _ in 0..count {
                let symbol = *symbols.get(index)?;
                // A code may not be all ones (Annex C).
                if code + 1 >= 1 << length {
                    return None;
                }
                if length <= FAST_BITS {
                    let shift = FAST_BITS - length;
                    let first = (code << shift) as usize;
                    let entry = ((length as u16) << 8) | u16::from(symbol);
                    table.fast[first..first + (1 << shift)].fill(entry);
                }
                code += 1;
                index += 1;
            }
            if count > 0 {
                table.max[length as usize] = code as i32 - 1;
            }
            code <<= 1;
        }
        for (prefix, &entry) in table.fast.iter().enumerate() {
            let (length, symbol) = (u32::from(entry >> 8), entry as u8);
            let (run, size) = (i32::from(symbol >> 4), u32::from(symbol & 15));
            if entry == 0 || size == 0 || length + size > FAST_BITS {
                continue;
            }
            let bits = (prefix as u64) << (64 - FAST_BITS) << length;
            let value = crate::entropy::extend(bits, size);
            table.fast_ac[prefix] = (value << 16) | (run << 8) | (length + size) as i32;
        }
        Some(table)
    }

    /// The AC code `bits` start with and the value after it, as
    /// [`Huffman::fast_ac`] holds them, if they fit in [`FAST_BITS`].
    #[inline(always)]
    pub fn decode_ac(&self, bits: u64) -> i32 {
        self.fast_ac[(bits >> (64 - FAST_BITS)) as usize]
    }

    /// The code `bits` start with, left aligned: its length and symbol, or
    /// `None` if they start with no code of the table.
    #[inline(always)]
    pub fn decode(&self, bits: u64) -> Option<(u32, u8)> {
        let entry = self.fast[(bits >> (64 - FAST_BITS)) as usize];
        if entry != 0 {
            return Some((u32::from(entry >> 8), entry as u8));
        }
        self.decode_long(bits)
    }

    #[cold]
    fn decode_long(&self, bits: u64) -> Option<(u32, u8)> {
        for length in FAST_BITS + 1..=16 {
            let code = (bits >> (64 - length)) as i32;
            if code <= self.max[length as usize] {
                let index = code + self.offset[length as usize];
                return Some((length, *self.symbols.get(usize::try_from(index).ok()?)?));
            }
        }
        None
    }
}

/// One color component of the picture.
pub struct Component {
    /// Its blocks across and down in each MCU.
    pub h: usize,
    pub v: usize,
    /// Its blocks across and down in the whole picture, a whole number of
    /// MCUs.
    pub blocks_across: usize,
    pub blocks_down: usize,
    /// Its samples across and down that are part of the picture.
    pub width: usize,
    pub height: usize,
    /// Its quantization table, in row order.
    pub quant: [u16; 64],
    dc: usize,
    ac: usize,
}

/// One block of an MCU, in the order an MCU holds them.
#[derive(Clone, Copy)]
pub struct Place {
    pub component: usize,
    /// Where the block is in the MCU's part of its component, in blocks.
    pub across: usize,
    pub down: usize,
}

/// Everything needed to decode a baseline JPEG's picture.
pub struct Header {
    pub width: usize,
    pub height: usize,
    pub components: Vec<Component>,
    /// MCUs across and down the picture.
    pub mcus_across: usize,
    pub mcus_down: usize,
    /// The blocks of each MCU, in order.
    pub places: Vec<Place>,
    /// MCUs between restart markers, or 0 for none.
    pub restart: usize,
    /// The Exif orientation, 1 to 8.
    pub orientation: u8,
    /// Where the picture data starts in the file.
    pub data: usize,
    dc: [Option<Huffman>; 4],
    ac: [Option<Huffman>; 4],
}

impl Header {
    /// The DC and AC tables of a block of `component`.
    #[inline(always)]
    pub fn tables(&self, component: usize) -> Option<(&Huffman, &Huffman)> {
        let c = self.components.get(component)?;
        Some((self.dc[c.dc].as_ref()?, self.ac[c.ac].as_ref()?))
    }

    /// Every block in the picture's data, a whole number of MCUs.
    pub fn blocks(&self) -> usize {
        self.mcus_across * self.mcus_down * self.places.len()
    }
}

/// The largest picture read, in pixels, so a damaged size cannot ask for
/// more memory than a camera's pictures need.
const MAX_PIXELS: usize = 1 << 28;

fn be16(data: &[u8], at: usize) -> Option<usize> {
    let bytes = data.get(at..at + 2)?;
    Some(usize::from(u16::from_be_bytes([bytes[0], bytes[1]])))
}

/// A frame header (SOF) before the components are matched to the scan.
struct Frame {
    width: usize,
    height: usize,
    /// Each component's id, sampling, and quantization table.
    components: Vec<(u8, usize, usize, usize)>,
}

/// The width and height of a JPEG of any kind, without reading its picture
/// data.
pub fn size(jpeg: &[u8]) -> Option<(usize, usize)> {
    let mut size = None;
    walk(jpeg, |marker, body| {
        if matches!(marker, 0xC0..=0xCF) && !matches!(marker, 0xC4 | 0xC8 | 0xCC) {
            let height = be16(body, 1)?;
            let width = be16(body, 3)?;
            size = Some((width, height));
            return None;
        }
        Some(())
    });
    size.filter(|&(w, h)| w > 0 && h > 0)
}

/// Look beyond the first scan header. EXIF may contain a complete
/// thumbnail, including its own end marker, before the main image.
pub fn has_scan_end(jpeg: &[u8]) -> bool {
    walk(jpeg, |_, _| Some(())).is_some_and(|data| {
        jpeg[data..]
            .windows(2)
            .rev()
            .any(|pair| pair == [0xff, 0xd9])
    })
}

/// Calls `segment` with each marker before the picture data and its
/// segment, until it returns `None` or the scan header (SOS), which it is
/// given last. Returns where the picture data starts, if `segment` saw the
/// scan header and accepted it.
fn walk(jpeg: &[u8], mut segment: impl FnMut(u8, &[u8]) -> Option<()>) -> Option<usize> {
    if jpeg.get(..2)? != [0xFF, 0xD8] {
        return None;
    }
    let mut at = 2;
    loop {
        if *jpeg.get(at)? != 0xFF {
            return None;
        }
        // Any number of fill bytes may come before a marker.
        while *jpeg.get(at)? == 0xFF {
            at += 1;
        }
        let marker = jpeg[at];
        at += 1;
        match marker {
            0x01 | 0xD0..=0xD8 => continue,
            0xD9 => return None,
            _ => {}
        }
        let length = be16(jpeg, at)?;
        let body = jpeg.get(at + 2..at.checked_add(length)?)?;
        at += length;
        segment(marker, body)?;
        if marker == 0xDA {
            return Some(at);
        }
    }
}

/// The header of a baseline or extended sequential JPEG with 8 bit samples,
/// one or three components, and all of them in a single scan, as cameras
/// make them. `None` for any other kind of JPEG, or a damaged one.
pub fn parse(jpeg: &[u8]) -> Option<Header> {
    let mut quant = [[0u16; 64]; 4];
    let mut quant_set = [false; 4];
    let mut dc: [Option<Huffman>; 4] = Default::default();
    let mut ac: [Option<Huffman>; 4] = Default::default();
    let mut frame = None;
    let mut restart = 0;
    let mut orientation = 1;
    let mut scan = Vec::new();
    let data = walk(jpeg, |marker, body| {
        match marker {
            0xDB => read_quant(body, &mut quant, &mut quant_set)?,
            0xC4 => read_huffman(body, &mut dc, &mut ac)?,
            0xC0 | 0xC1 if frame.is_none() => frame = Some(read_frame(body)?),
            // A second frame, whose size may not be the one [`size`] gives,
            // or a progressive, lossless, hierarchical, or arithmetic coded
            // one.
            0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => return None,
            0xDD => restart = be16(body, 0)?,
            0xE1 => {
                if let Some(exif) = body.strip_prefix(b"Exif\0\0") {
                    orientation = exif_orientation(exif).unwrap_or(1);
                }
            }
            0xDA => scan = read_scan(body)?,
            _ => {}
        }
        Some(())
    })?;
    let frame = frame?;
    // A webcam's motion JPEG frames leave out the Huffman tables, which are
    // then the standard ones (Annex K.3), luma's first and chroma's second.
    for &(_, dc_table, ac_table) in &scan {
        let (dc_standard, ac_standard) = match (dc_table, ac_table) {
            (0, _) | (_, 0) => (&encode::LUMA_DC, &encode::LUMA_AC),
            _ => (&encode::CHROMA_DC, &encode::CHROMA_AC),
        };
        if dc[dc_table].is_none() {
            dc[dc_table] = Huffman::new(&dc_standard.0, dc_standard.1);
        }
        if ac[ac_table].is_none() {
            ac[ac_table] = Huffman::new(&ac_standard.0, ac_standard.1);
        }
    }

    // Every component must be in the one scan, in the frame's order.
    if scan.len() != frame.components.len() {
        return None;
    }
    let hmax = frame.components.iter().map(|c| c.1).max()?;
    let vmax = frame.components.iter().map(|c| c.2).max()?;
    // A single component is not interleaved: its MCU is one block.
    let single = frame.components.len() == 1;
    let (mcu_width, mcu_height) = if single { (8, 8) } else { (8 * hmax, 8 * vmax) };
    let mcus_across = frame.width.div_ceil(mcu_width);
    let mcus_down = frame.height.div_ceil(mcu_height);
    let mut components = Vec::new();
    let mut places = Vec::new();
    for (index, (&(id, h, v, tq), &(scan_id, dc_table, ac_table))) in
        frame.components.iter().zip(&scan).enumerate()
    {
        if id != scan_id || !quant_set[tq] || dc[dc_table].is_none() || ac[ac_table].is_none() {
            return None;
        }
        let (h, v) = if single { (1, 1) } else { (h, v) };
        for down in 0..v {
            for across in 0..h {
                places.push(Place {
                    component: index,
                    across,
                    down,
                });
            }
        }
        components.push(Component {
            h,
            v,
            blocks_across: mcus_across * h,
            blocks_down: mcus_down * v,
            width: (frame.width * h).div_ceil(if single { 1 } else { hmax }),
            height: (frame.height * v).div_ceil(if single { 1 } else { vmax }),
            quant: quant[tq],
            dc: dc_table,
            ac: ac_table,
        });
    }
    // At most ten blocks to an MCU (B.2.3).
    if places.len() > 10 {
        return None;
    }
    Some(Header {
        width: frame.width,
        height: frame.height,
        components,
        mcus_across,
        mcus_down,
        places,
        restart,
        orientation,
        data,
        dc,
        ac,
    })
}

fn read_quant(mut body: &[u8], quant: &mut [[u16; 64]; 4], set: &mut [bool; 4]) -> Option<()> {
    while let Some((&pq_tq, rest)) = body.split_first() {
        let index = usize::from(pq_tq & 15);
        let wide = pq_tq >> 4 == 1;
        if index > 3 || pq_tq >> 4 > 1 {
            return None;
        }
        let size = if wide { 128 } else { 64 };
        let values = rest.get(..size)?;
        for (k, &natural) in ZIGZAG.iter().enumerate() {
            quant[index][natural] = if wide {
                u16::from_be_bytes([values[2 * k], values[2 * k + 1]])
            } else {
                u16::from(values[k])
            };
        }
        set[index] = true;
        body = &rest[size..];
    }
    Some(())
}

fn read_huffman(
    mut body: &[u8],
    dc: &mut [Option<Huffman>; 4],
    ac: &mut [Option<Huffman>; 4],
) -> Option<()> {
    while let Some((&tc_th, rest)) = body.split_first() {
        let index = usize::from(tc_th & 15);
        if index > 3 || tc_th >> 4 > 1 {
            return None;
        }
        let counts: &[u8; 16] = rest.get(..16)?.try_into().ok()?;
        let total = counts.iter().map(|&c| usize::from(c)).sum::<usize>();
        let symbols = rest.get(16..16 + total)?;
        let table = Huffman::new(counts, symbols)?;
        if tc_th >> 4 == 0 {
            dc[index] = Some(table);
        } else {
            ac[index] = Some(table);
        }
        body = &rest[16 + total..];
    }
    Some(())
}

fn read_frame(body: &[u8]) -> Option<Frame> {
    // 8 bit samples, and a height given here rather than in a DNL segment.
    if *body.first()? != 8 {
        return None;
    }
    let height = be16(body, 1)?;
    let width = be16(body, 3)?;
    let count = usize::from(*body.get(5)?);
    if width == 0 || height == 0 || width * height > MAX_PIXELS || !matches!(count, 1 | 3) {
        return None;
    }
    let mut components = Vec::new();
    for c in 0..count {
        let spec = body.get(6 + 3 * c..9 + 3 * c)?;
        let (h, v, tq) = (
            usize::from(spec[1] >> 4),
            usize::from(spec[1] & 15),
            usize::from(spec[2]),
        );
        if !(1..=4).contains(&h) || !(1..=4).contains(&v) || tq > 3 {
            return None;
        }
        components.push((spec[0], h, v, tq));
    }
    Some(Frame {
        width,
        height,
        components,
    })
}

/// Each component of the scan: its id and its DC and AC tables.
fn read_scan(body: &[u8]) -> Option<Vec<(u8, usize, usize)>> {
    let count = usize::from(*body.first()?);
    let mut scan = Vec::new();
    for c in 0..count {
        let spec = body.get(1 + 2 * c..3 + 2 * c)?;
        let (dc, ac) = (usize::from(spec[1] >> 4), usize::from(spec[1] & 15));
        if dc > 3 || ac > 3 {
            return None;
        }
        scan.push((spec[0], dc, ac));
    }
    // A sequential scan has every coefficient, at full precision.
    if body.get(1 + 2 * count..4 + 2 * count)? != [0, 63, 0] {
        return None;
    }
    Some(scan)
}

/// The orientation tag of an Exif block, which starts with its TIFF
/// header.
fn exif_orientation(tiff: &[u8]) -> Option<u8> {
    let big = match tiff.get(..2)? {
        b"MM" => true,
        b"II" => false,
        _ => return None,
    };
    let u16_at = |at: usize| -> Option<u16> {
        let b: [u8; 2] = tiff.get(at..at + 2)?.try_into().ok()?;
        Some(if big {
            u16::from_be_bytes(b)
        } else {
            u16::from_le_bytes(b)
        })
    };
    let u32_at = |at: usize| -> Option<u32> {
        let b: [u8; 4] = tiff.get(at..at + 4)?.try_into().ok()?;
        Some(if big {
            u32::from_be_bytes(b)
        } else {
            u32::from_le_bytes(b)
        })
    };
    let ifd = usize::try_from(u32_at(4)?).ok()?;
    let entries = usize::from(u16_at(ifd)?);
    (0..entries).find_map(|e| {
        let entry = ifd + 2 + 12 * e;
        // A SHORT orientation tag holds its value in place.
        if u16_at(entry)? == 0x0112 && u16_at(entry + 2)? == 3 {
            let value = u16_at(entry + 8)?;
            return (1..=8).contains(&value).then_some(value as u8);
        }
        None
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The standard luminance DC table (Annex K.3).
    const DC_COUNTS: [u8; 16] = [0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0];

    #[test]
    fn codes_are_read_by_their_length() {
        let symbols: Vec<u8> = (0..12).collect();
        let table = Huffman::new(&DC_COUNTS, &symbols).unwrap();
        // 00 is 0, 010 is 1, 110 is 5, and 111111110 is 11.
        assert_eq!(table.decode(0), Some((2, 0)));
        assert_eq!(table.decode(0b010 << 61), Some((3, 1)));
        assert_eq!(table.decode(0b110 << 61), Some((3, 5)));
        assert_eq!(table.decode(0b1_1111_1110 << 55), Some((9, 11)));
        // All ones is never a code.
        assert_eq!(table.decode(u64::MAX), None);
    }

    #[test]
    fn long_codes_are_read_too() {
        // One code of each length from 1 to 16.
        let counts = [1; 16];
        let symbols: Vec<u8> = (0..16).collect();
        let table = Huffman::new(&counts, &symbols).unwrap();
        // The code of length n is n - 1 ones and a zero.
        for length in 1..=16u32 {
            let code = ((1u64 << length) - 2) << (64 - length);
            assert_eq!(table.decode(code), Some((length, length as u8 - 1)));
        }
    }

    #[test]
    fn codes_too_many_for_their_length_are_refused() {
        let mut counts = [0; 16];
        counts[1] = 4;
        assert!(Huffman::new(&counts, &[0, 1, 2, 3]).is_none());
        counts[1] = 3;
        assert!(Huffman::new(&counts, &[0, 1, 2]).is_some());
        assert!(Huffman::new(&counts, &[0, 1]).is_none());
    }

    #[test]
    fn orientation_is_read_in_either_byte_order() {
        let little = [
            b'I', b'I', 42, 0, 8, 0, 0, 0, // header
            1, 0, // one entry
            0x12, 0x01, 3, 0, 1, 0, 0, 0, 6, 0, 0, 0,
        ];
        assert_eq!(exif_orientation(&little), Some(6));
        let big = [
            b'M', b'M', 0, 42, 0, 0, 0, 8, // header
            0, 1, // one entry
            0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, 8, 0, 0,
        ];
        assert_eq!(exif_orientation(&big), Some(8));
        assert_eq!(exif_orientation(&big[..12]), None);
        assert_eq!(exif_orientation(b"XX"), None);
    }
}
