//! Pictures encoded as baseline JPEGs, a band of rows on each core.
//!
//! Each band is encoded on its own. With restart markers between them,
//! which every JPEG decoder reads, the bands are simply laid end to end: at
//! a restart marker the DC coefficients start again from zero and the data
//! starts on a byte, just as a band encoded on its own does. Without them,
//! as cameras make JPEGs, each band starts from the DC coefficients the
//! band before ends with and its bits are shifted to follow on from the
//! last bit of that band.

use crate::dct;
use crate::header::ZIGZAG;
use crate::{parallel, pool};

/// The luminance quantization table of Annex K.1, in row order.
const LUMA_QUANT: [u8; 64] = [
    16, 11, 10, 16, 24, 40, 51, 61, 12, 12, 14, 19, 26, 58, 60, 55, 14, 13, 16, 24, 40, 57, 69, 56,
    14, 17, 22, 29, 51, 87, 80, 62, 18, 22, 37, 56, 68, 109, 103, 77, 24, 35, 55, 64, 81, 104, 113,
    92, 49, 64, 78, 87, 103, 121, 120, 101, 72, 92, 95, 98, 112, 100, 103, 99,
];

/// The chrominance quantization table of Annex K.1, in row order.
const CHROMA_QUANT: [u8; 64] = [
    17, 18, 24, 47, 99, 99, 99, 99, 18, 21, 26, 66, 99, 99, 99, 99, 24, 26, 56, 99, 99, 99, 99, 99,
    47, 66, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
];

/// The Huffman tables of Annex K.3: how many codes of each length, and
/// their symbols.
pub type Table = ([u8; 16], &'static [u8]);

pub const LUMA_DC: Table = (
    [0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0],
    &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
);
pub const CHROMA_DC: Table = (
    [0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0],
    &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
);
pub const LUMA_AC: Table = (
    [0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 0x7D],
    &[
        0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05, 0x12, 0x21, 0x31, 0x41, 0x06, 0x13, 0x51, 0x61,
        0x07, 0x22, 0x71, 0x14, 0x32, 0x81, 0x91, 0xA1, 0x08, 0x23, 0x42, 0xB1, 0xC1, 0x15, 0x52,
        0xD1, 0xF0, 0x24, 0x33, 0x62, 0x72, 0x82, 0x09, 0x0A, 0x16, 0x17, 0x18, 0x19, 0x1A, 0x25,
        0x26, 0x27, 0x28, 0x29, 0x2A, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3A, 0x43, 0x44, 0x45,
        0x46, 0x47, 0x48, 0x49, 0x4A, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5A, 0x63, 0x64,
        0x65, 0x66, 0x67, 0x68, 0x69, 0x6A, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7A, 0x83,
        0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8A, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99,
        0x9A, 0xA2, 0xA3, 0xA4, 0xA5, 0xA6, 0xA7, 0xA8, 0xA9, 0xAA, 0xB2, 0xB3, 0xB4, 0xB5, 0xB6,
        0xB7, 0xB8, 0xB9, 0xBA, 0xC2, 0xC3, 0xC4, 0xC5, 0xC6, 0xC7, 0xC8, 0xC9, 0xCA, 0xD2, 0xD3,
        0xD4, 0xD5, 0xD6, 0xD7, 0xD8, 0xD9, 0xDA, 0xE1, 0xE2, 0xE3, 0xE4, 0xE5, 0xE6, 0xE7, 0xE8,
        0xE9, 0xEA, 0xF1, 0xF2, 0xF3, 0xF4, 0xF5, 0xF6, 0xF7, 0xF8, 0xF9, 0xFA,
    ],
);
pub const CHROMA_AC: Table = (
    [0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 0x77],
    &[
        0x00, 0x01, 0x02, 0x03, 0x11, 0x04, 0x05, 0x21, 0x31, 0x06, 0x12, 0x41, 0x51, 0x07, 0x61,
        0x71, 0x13, 0x22, 0x32, 0x81, 0x08, 0x14, 0x42, 0x91, 0xA1, 0xB1, 0xC1, 0x09, 0x23, 0x33,
        0x52, 0xF0, 0x15, 0x62, 0x72, 0xD1, 0x0A, 0x16, 0x24, 0x34, 0xE1, 0x25, 0xF1, 0x17, 0x18,
        0x19, 0x1A, 0x26, 0x27, 0x28, 0x29, 0x2A, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3A, 0x43, 0x44,
        0x45, 0x46, 0x47, 0x48, 0x49, 0x4A, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5A, 0x63,
        0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6A, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7A,
        0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8A, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97,
        0x98, 0x99, 0x9A, 0xA2, 0xA3, 0xA4, 0xA5, 0xA6, 0xA7, 0xA8, 0xA9, 0xAA, 0xB2, 0xB3, 0xB4,
        0xB5, 0xB6, 0xB7, 0xB8, 0xB9, 0xBA, 0xC2, 0xC3, 0xC4, 0xC5, 0xC6, 0xC7, 0xC8, 0xC9, 0xCA,
        0xD2, 0xD3, 0xD4, 0xD5, 0xD6, 0xD7, 0xD8, 0xD9, 0xDA, 0xE2, 0xE3, 0xE4, 0xE5, 0xE6, 0xE7,
        0xE8, 0xE9, 0xEA, 0xF2, 0xF3, 0xF4, 0xF5, 0xF6, 0xF7, 0xF8, 0xF9, 0xFA,
    ],
);

/// How many chroma samples a JPEG keeps.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sampling {
    /// 4:4:4, one for every pixel.
    Full,
    /// 4:2:2, one for every two pixels across, as cameras keep.
    Half,
    /// 4:2:0, one for every two by two pixels.
    Quarter,
}

impl Sampling {
    /// The luma blocks across and down an MCU, which has one block of each
    /// chroma component.
    pub fn luma(self) -> (usize, usize) {
        match self {
            Sampling::Full => (1, 1),
            Sampling::Half => (2, 1),
            Sampling::Quarter => (2, 2),
        }
    }
}

/// How a picture is encoded.
#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// 1 to 100, as libjpeg's quality.
    pub quality: u8,
    pub sampling: Sampling,
    /// Whether the bands are joined with restart markers, which is
    /// faster; without them the JPEG is as a camera makes it.
    pub restarts: bool,
}

/// The pixels of a picture to encode.
pub enum Pixels<'a> {
    /// Luma alone, a sample for every pixel, or luma and the two chroma
    /// components, the chroma already sampled as the options ask, each with
    /// how far apart its rows are.
    Planes(Vec<(&'a [u8], usize)>),
    /// RGB pixels of `channels` bytes each, the rest after the first three
    /// ignored, such as an RGBA picture's alpha.
    Rgb { data: &'a [u8], channels: usize },
}

/// A Huffman table for encoding: each symbol's code and its length.
struct Codes([(u16, u8); 256]);

impl Codes {
    fn new((counts, symbols): &Table) -> Self {
        let mut codes = [(0, 0); 256];
        let mut code = 0u16;
        let mut index = 0;
        for (length, &count) in (1..=16u8).zip(counts) {
            for _ in 0..count {
                codes[usize::from(symbols[index])] = (code, length);
                code += 1;
                index += 1;
            }
            code <<= 1;
        }
        Self(codes)
    }

    #[inline(always)]
    fn put(&self, bits: &mut Bits, symbol: usize) {
        let (code, length) = self.0[symbol & 0xFF];
        bits.put(u32::from(code), u32::from(length));
    }
}

/// Writes bits, with a zero byte after each 0xFF byte (B.1.1.5) when
/// `stuff`.
struct Bits {
    out: Vec<u8>,
    word: u64,
    count: u32,
    stuff: bool,
}

/// Whether any byte of `word` is 0xFF.
#[inline(always)]
fn has_ff(word: u32) -> bool {
    let inverse = !word;
    inverse.wrapping_sub(0x0101_0101) & !inverse & 0x8080_8080 != 0
}

impl Bits {
    fn new(capacity: usize, stuff: bool) -> Self {
        Self {
            out: pool::BYTES.take(capacity),
            word: 0,
            count: 0,
            stuff,
        }
    }

    /// Writes the low `length` bits of `bits`, up to 24.
    #[inline(always)]
    fn put(&mut self, bits: u32, length: u32) {
        self.word = (self.word << length) | u64::from(bits & ((1 << length) - 1));
        self.count += length;
        if self.count >= 32 {
            self.count -= 32;
            let word = (self.word >> self.count) as u32;
            if self.stuff && has_ff(word) {
                for byte in word.to_be_bytes() {
                    self.out.push(byte);
                    if byte == 0xFF {
                        self.out.push(0);
                    }
                }
            } else {
                self.out.extend_from_slice(&word.to_be_bytes());
            }
        }
    }

    /// Writes out the whole bytes held.
    fn flush(&mut self) {
        while self.count >= 8 {
            self.count -= 8;
            let byte = (self.word >> self.count) as u8;
            self.out.push(byte);
            if byte == 0xFF && self.stuff {
                self.out.push(0);
            }
        }
    }

    /// The bytes written, the last one filled out with ones.
    fn finish(mut self) -> Vec<u8> {
        self.flush();
        if self.count > 0 {
            let fill = 8 - self.count;
            self.put((1 << fill) - 1, fill);
            self.flush();
        }
        self.out
    }

    /// The bytes written, the last one partly, and how many bits that is.
    fn finish_raw(mut self) -> (Vec<u8>, usize) {
        self.flush();
        let bits = self.out.len() * 8 + self.count as usize;
        if self.count > 0 {
            self.out.push((self.word << (8 - self.count)) as u8);
        }
        (self.out, bits)
    }
}

/// A quantization table scaled for `quality`, 1 to 100, as libjpeg scales
/// it.
fn scaled(table: &[u8; 64], quality: u8) -> [u8; 64] {
    let quality = u32::from(quality.clamp(1, 100));
    let scale = if quality < 50 {
        5000 / quality
    } else {
        200 - 2 * quality
    };
    table.map(|q| ((u32::from(q) * scale + 50) / 100).clamp(1, 255) as u8)
}

/// The most blocks an MCU holds: four of luma and one of each chroma.
const MCU_BLOCKS: usize = 6;

/// Everything the bands share.
struct Encoder<'a> {
    width: usize,
    height: usize,
    pixels: Pixels<'a>,
    /// Luma blocks across and down an MCU.
    h: usize,
    v: usize,
    /// What to multiply the luma and chroma coefficients the AAN DCT makes
    /// by to quantize them, row by row.
    divisors: [[dct::Lanes; 8]; 2],
    luma: (Codes, Codes),
    chroma: (Codes, Codes),
}

/// `pixels`, `width` by `height`, as a baseline JPEG. `None` if it is too
/// large for a JPEG or the pixels do not fill it.
pub fn encode(width: usize, height: usize, pixels: Pixels, options: Options) -> Option<Vec<u8>> {
    if width == 0 || height == 0 || width > 0xFFFF || height > 0xFFFF {
        return None;
    }
    let (h, v) = options.sampling.luma();
    let filled = match &pixels {
        Pixels::Planes(planes) => {
            let fills = |(plane, stride): &(&[u8], usize), width: usize, height: usize| {
                *stride >= width && plane.len() >= stride * (height - 1) + width
            };
            match planes.as_slice() {
                [luma] => fills(luma, width, height),
                [luma, chroma @ ..] => {
                    fills(luma, width, height)
                        && chroma
                            .iter()
                            .all(|c| fills(c, width.div_ceil(h), height.div_ceil(v)))
                }
                [] => false,
            }
        }
        Pixels::Rgb { data, channels } => *channels >= 3 && data.len() >= width * height * channels,
    };
    let components = match &pixels {
        Pixels::Planes(planes) => planes.len(),
        Pixels::Rgb { .. } => 3,
    };
    if !filled || !matches!(components, 1 | 3) {
        return None;
    }
    let (h, v) = if components == 1 { (1, 1) } else { (h, v) };
    let luma_quant = scaled(&LUMA_QUANT, options.quality);
    let chroma_quant = scaled(&CHROMA_QUANT, options.quality);
    let divisors = |q: &[u8; 64]| {
        let table = dct::scaled_table(&q.map(f64::from), 8.0);
        std::array::from_fn(|v| std::array::from_fn(|u| 1.0 / table[v * 8 + u]))
    };
    let encoder = Encoder {
        width,
        height,
        pixels,
        h,
        v,
        divisors: [divisors(&luma_quant), divisors(&chroma_quant)],
        luma: (Codes::new(&LUMA_DC), Codes::new(&LUMA_AC)),
        chroma: (Codes::new(&CHROMA_DC), Codes::new(&CHROMA_AC)),
    };

    // Bands of whole MCU rows, as many as keep every core busy, and with
    // restart markers no more MCUs apart than a restart interval counts.
    let across = width.div_ceil(8 * h);
    let down = height.div_ceil(8 * v);
    let mut rows = down.div_ceil(parallel::threads() * 2).max(1);
    if options.restarts {
        rows = rows.min(0xFFFF / across).max(1);
    }
    let bands: Vec<usize> = (0..down).step_by(rows).collect();
    let count = bands.len();

    let mut out = Vec::new();
    out.extend_from_slice(&[0xFF, 0xD8]);
    segment(&mut out, 0xE0, b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0");
    let mut tables = vec![0u8];
    tables.extend(ZIGZAG.map(|k| luma_quant[k]));
    if components == 3 {
        tables.push(1);
        tables.extend(ZIGZAG.map(|k| chroma_quant[k]));
    }
    segment(&mut out, 0xDB, &tables);
    let mut frame = vec![8];
    frame.extend((height as u16).to_be_bytes());
    frame.extend((width as u16).to_be_bytes());
    frame.push(components as u8);
    for c in 0..components {
        let sampling = if c == 0 { (h << 4 | v) as u8 } else { 0x11 };
        frame.extend([c as u8 + 1, sampling, u8::from(c > 0)]);
    }
    segment(&mut out, 0xC0, &frame);
    let mut huffman = Vec::new();
    let mut table = |class: u8, (counts, symbols): &Table| {
        huffman.push(class);
        huffman.extend_from_slice(counts);
        huffman.extend_from_slice(symbols);
    };
    table(0x00, &LUMA_DC);
    table(0x10, &LUMA_AC);
    if components == 3 {
        table(0x01, &CHROMA_DC);
        table(0x11, &CHROMA_AC);
    }
    segment(&mut out, 0xC4, &huffman);
    if options.restarts && count > 1 {
        segment(&mut out, 0xDD, &((rows * across) as u16).to_be_bytes());
    }
    let mut scan = vec![components as u8];
    for c in 0..components {
        scan.extend([c as u8 + 1, if c > 0 { 0x11 } else { 0x00 }]);
    }
    scan.extend([0, 63, 0]);
    segment(&mut out, 0xDA, &scan);

    if options.restarts {
        let data = parallel::map(bands, |first| {
            let mut bits = Bits::new(rows * across * 64, true);
            encoder.band(first, (first + rows).min(down), [0; 3], &mut bits);
            bits.finish()
        });
        for (b, band) in data.into_iter().enumerate() {
            if b > 0 {
                out.extend([0xFF, 0xD0 + ((b - 1) % 8) as u8]);
            }
            out.extend_from_slice(&band);
            pool::BYTES.give(band);
        }
    } else {
        let data = parallel::map(bands, |first| {
            let mut bits = Bits::new(rows * across * 64, false);
            let previous = encoder.last_dc(first);
            encoder.band(first, (first + rows).min(down), previous, &mut bits);
            bits.finish_raw()
        });
        let mut bits = Bits::new(data.iter().map(|d| d.0.len()).sum::<usize>() + 1024, true);
        for (bytes, length) in data {
            for &byte in &bytes[..length / 8] {
                bits.put(u32::from(byte), 8);
            }
            let rest = (length % 8) as u32;
            if rest > 0 {
                bits.put(u32::from(bytes[length / 8] >> (8 - rest)), rest);
            }
            pool::BYTES.give(bytes);
        }
        let data = bits.finish();
        out.extend_from_slice(&data);
        pool::BYTES.give(data);
    }
    out.extend([0xFF, 0xD9]);
    Some(out)
}

fn segment(out: &mut Vec<u8>, marker: u8, body: &[u8]) {
    out.extend([0xFF, marker]);
    out.extend((body.len() as u16 + 2).to_be_bytes());
    out.extend_from_slice(body);
}

impl Encoder<'_> {
    /// Encodes MCU rows `first` to `last`, each component's DC coefficients
    /// following on from `previous`.
    fn band(&self, first: usize, last: usize, mut previous: [i32; 3], bits: &mut Bits) {
        let mut blocks = [Block::default(); MCU_BLOCKS];
        let luma_blocks = self.h * self.v;
        for row in first..last {
            for column in 0..self.width.div_ceil(8 * self.h) {
                let count = self.fetch(column, row, &mut blocks);
                for (b, block) in blocks.iter().enumerate().take(count) {
                    let (c, codes) = match b.checked_sub(luma_blocks) {
                        None => (0, &self.luma),
                        Some(chroma) => (chroma + 1, &self.chroma),
                    };
                    let (zigzag, mask) = quantize(block, &self.divisors[c.min(1)]);
                    previous[c] = write_block(bits, &zigzag, mask, previous[c], codes);
                }
            }
        }
    }

    /// The DC coefficient each component's last block before MCU row
    /// `row` ends with.
    fn last_dc(&self, row: usize) -> [i32; 3] {
        let mut previous = [0; 3];
        let Some(row) = row.checked_sub(1) else {
            return previous;
        };
        let mut blocks = [Block::default(); MCU_BLOCKS];
        let column = self.width.div_ceil(8 * self.h) - 1;
        let count = self.fetch(column, row, &mut blocks);
        let luma_blocks = self.h * self.v;
        for (b, block) in blocks.iter().enumerate().take(count) {
            let c = b.saturating_sub(luma_blocks - 1);
            previous[c] = quantize(block, &self.divisors[c.min(1)]).0[0];
        }
        previous
    }

    /// The blocks of the MCU at `column`, `row`, less 128, in the order the
    /// MCU holds them, with the picture's last row and column repeated past
    /// its edges. Returns how many there are.
    #[inline(always)]
    fn fetch(&self, column: usize, row: usize, blocks: &mut [Block; MCU_BLOCKS]) -> usize {
        let (h, v) = (self.h, self.v);
        let (x0, y0) = (column * 8 * h, row * 8 * v);
        let luma_blocks = h * v;
        // The columns of the MCU, repeating the last past the edge.
        let inside = x0 + 8 * h <= self.width;
        let columns: [usize; 16] = std::array::from_fn(|xx| (x0 + xx).min(self.width - 1));
        match &self.pixels {
            Pixels::Planes(planes) => {
                let (luma, stride) = planes[0];
                for yy in 0..8 * v {
                    let y = (y0 + yy).min(self.height - 1);
                    let line = &luma[y * stride..][..self.width];
                    for bx in 0..h {
                        let out = &mut blocks[(yy / 8) * h + bx][yy % 8];
                        if inside {
                            let from = &line[x0 + bx * 8..][..8];
                            for (sample, &value) in out.iter_mut().zip(from) {
                                *sample = f32::from(value) - 128.0;
                            }
                        } else {
                            for (dx, sample) in out.iter_mut().enumerate() {
                                *sample = f32::from(line[columns[bx * 8 + dx]]) - 128.0;
                            }
                        }
                    }
                }
                let chroma_width = self.width.div_ceil(h);
                let chroma_height = self.height.div_ceil(v);
                for (c, &(plane, stride)) in planes.iter().enumerate().skip(1) {
                    let block = &mut blocks[luma_blocks + c - 1];
                    for (dy, out) in block.iter_mut().enumerate() {
                        let y = (row * 8 + dy).min(chroma_height - 1);
                        let line = &plane[y * stride..][..chroma_width];
                        for (dx, sample) in out.iter_mut().enumerate() {
                            let x = (column * 8 + dx).min(chroma_width - 1);
                            *sample = f32::from(line[x]) - 128.0;
                        }
                    }
                }
                luma_blocks + planes.len() - 1
            }
            Pixels::Rgb { data, channels } => {
                let channels = *channels;
                let share = 1.0 / (h * v) as f32;
                let mut chroma = [Block::default(); 2];
                for yy in 0..8 * v {
                    let y = (y0 + yy).min(self.height - 1);
                    let line = &data[y * self.width * channels..][..self.width * channels];
                    let luma_row = (yy / 8) * h;
                    let (cy, cx_scale) = ((yy / v), h);
                    for xx in 0..8 * h {
                        let x = if inside { x0 + xx } else { columns[xx] };
                        let p = &line[x * channels..x * channels + 3];
                        let (r, g, b) = (f32::from(p[0]), f32::from(p[1]), f32::from(p[2]));
                        // JFIF's conversion, less 128 from luma.
                        blocks[luma_row + xx / 8][yy % 8][xx % 8] =
                            0.299 * r + 0.587 * g + 0.114 * b - 128.0;
                        let cx = xx / cx_scale;
                        chroma[0][cy][cx] += share * (-0.168_736 * r - 0.331_264 * g + 0.5 * b);
                        chroma[1][cy][cx] += share * (0.5 * r - 0.418_688 * g - 0.081_312 * b);
                    }
                }
                blocks[luma_blocks] = chroma[0];
                blocks[luma_blocks + 1] = chroma[1];
                luma_blocks + 2
            }
        }
    }
}

/// A block of samples, row by row.
type Block = [dct::Lanes; 8];

/// A block's quantized coefficients in zigzag order, rounded half away
/// from zero as libjpeg rounds them, and which of them are not zero, a bit
/// for each.
#[inline(always)]
fn quantize(block: &Block, divisors: &[dct::Lanes; 8]) -> ([i32; 64], u64) {
    let coefficients = dct::forward_2d(*block);
    let mut natural = [0i32; 64];
    for ((out, row), divisor) in natural
        .as_chunks_mut::<8>()
        .0
        .iter_mut()
        .zip(&coefficients)
        .zip(divisors)
    {
        for ((value, &c), &d) in out.iter_mut().zip(row).zip(divisor) {
            let q = c * d;
            *value = (q + 0.5f32.copysign(q)) as i32;
        }
    }
    let zigzag: [i32; 64] = std::array::from_fn(|k| natural[ZIGZAG[k]]);
    let mut mask = 0u64;
    for (k, &value) in zigzag.iter().enumerate() {
        mask |= u64::from(value != 0) << k;
    }
    (zigzag, mask)
}

/// Writes a block's coefficients, given in zigzag order with a bit set in
/// `mask` for each that is not zero, and returns its DC coefficient for the
/// next block of its component (F.1.2).
#[inline(always)]
fn write_block(
    bits: &mut Bits,
    zigzag: &[i32; 64],
    mask: u64,
    previous: i32,
    (dc, ac): &(Codes, Codes),
) -> i32 {
    let difference = zigzag[0] - previous;
    let size = magnitude(difference);
    dc.put(bits, size as usize);
    bits.put(value_bits(difference, size), size);
    let mut rest = mask & !1;
    let mut last = 0;
    while rest != 0 {
        let k = rest.trailing_zeros();
        rest &= rest - 1;
        let mut run = k - last - 1;
        while run > 15 {
            ac.put(bits, 0xF0);
            run -= 16;
        }
        let value = zigzag[k as usize];
        let size = magnitude(value);
        ac.put(bits, ((run << 4) | size) as usize);
        bits.put(value_bits(value, size), size);
        last = k;
    }
    if last != 63 {
        ac.put(bits, 0x00);
    }
    zigzag[0]
}

/// How many bits a coefficient's value takes, up to 11 for a DC difference
/// and 10 for an AC coefficient of 8 bit samples.
#[inline(always)]
fn magnitude(value: i32) -> u32 {
    32 - value.unsigned_abs().leading_zeros()
}

/// The bits of a value of `size` bits: as it is if positive, and one less
/// if negative (F.1.2.1.1).
#[inline(always)]
fn value_bits(value: i32, size: u32) -> u32 {
    let bits = if value < 0 { value - 1 } else { value };
    (bits as u32) & ((1u32 << size) - 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quality_scales_the_tables_as_libjpeg_does() {
        assert_eq!(scaled(&LUMA_QUANT, 50), LUMA_QUANT);
        assert_eq!(scaled(&LUMA_QUANT, 100), [1; 64]);
        let q90 = scaled(&LUMA_QUANT, 90);
        assert_eq!((q90[0], q90[1], q90[63]), (3, 2, 20));
        assert_eq!(scaled(&LUMA_QUANT, 1), [255; 64]);
    }

    #[test]
    fn values_are_written_as_jpeg_writes_them() {
        assert_eq!(magnitude(0), 0);
        assert_eq!(magnitude(1), 1);
        assert_eq!(magnitude(-1), 1);
        assert_eq!(magnitude(-7), 3);
        assert_eq!(magnitude(1023), 10);
        assert_eq!(value_bits(5, 3), 0b101);
        assert_eq!(value_bits(-5, 3), 0b010);
        assert_eq!(value_bits(-1, 1), 0);
        assert_eq!(value_bits(0, 0), 0);
    }

    #[test]
    fn ff_bytes_are_followed_by_a_zero() {
        let mut bits = Bits::new(0, true);
        bits.put(0xFF, 8);
        bits.put(0b101, 3);
        assert_eq!(bits.finish(), [0xFF, 0x00, 0b1011_1111]);
        let mut bits = Bits::new(0, false);
        bits.put(0xFF, 8);
        bits.put(0b101, 3);
        assert_eq!(bits.finish_raw(), (vec![0xFF, 0b1010_0000], 11));
    }

    #[test]
    fn standard_codes_are_built() {
        let codes = Codes::new(&LUMA_DC);
        // Category 0 is 00 and category 11 is 111111110 (Table K.3).
        assert_eq!(codes.0[0], (0b00, 2));
        assert_eq!(codes.0[11], (0b1_1111_1110, 9));
        let codes = Codes::new(&LUMA_AC);
        // End of block is 1010, and 16 zeros 11111111001 (Table K.5).
        assert_eq!(codes.0[0x00], (0b1010, 4));
        assert_eq!(codes.0[0xF0], (0b111_1111_1001, 11));
    }
}
