//! A JPEG's picture data read into the coefficients of its blocks, shared
//! out between the cores.
//!
//! The picture data is one stream of Huffman codes with no way to tell
//! where a block starts but to read every code before it, and the cameras
//! Brick works with put no restart markers in it to start again from. It is
//! read on every core anyway, because Huffman codes find their own way
//! back: each core starts reading at its own place in the stream as if a
//! block started there. What it reads is wrong at first, but soon its codes
//! line up with the real ones, and from then on it reads exactly what
//! reading from the start would. Once every core is done, each part is
//! joined to the part before it: reading on from where the part before
//! ended, the first block found starting at the same bit, and at the same
//! place in its MCU, as a block the core read means everything after it
//! was read right. A part whose codes never lined up is read again from
//! where the part before ended, so the picture is always read exactly as
//! reading it from the start would, only faster.
//!
//! A JPEG with restart markers is simpler: each part between markers starts
//! afresh, so the parts are read side by side as they are.

use crate::header::{Header, Huffman, ZIGZAG};
use crate::{parallel, pool};

/// What follows the picture data, so a read past its end finds bytes that
/// start no Huffman code and never runs off the end. It is longer than the
/// longest block.
const PADDING: usize = 1024;

/// The fewest bytes of picture data a core is given to read, so it has room
/// to line up with the real codes and the joins stay few.
const MIN_PART: usize = 16 * 1024;

/// The decoded blocks, each as the coefficients kept of it.
pub struct Blocks {
    /// Coefficients kept of each block: the top left `n` by `n` of them, in
    /// row order. The first, the DC coefficient, is still the difference
    /// from the DC coefficient of the component's block before.
    pub n: usize,
    pub runs: Vec<Run>,
}

/// Blocks that follow each other in the picture.
pub struct Run {
    /// The index of the first block in the picture.
    pub first: usize,
    /// How many blocks it holds.
    pub len: usize,
    /// Where its first block starts in `coefficients`.
    skip: usize,
    pub coefficients: Vec<i16>,
}

impl Run {
    /// The coefficients of each block of the run, in order.
    pub fn blocks_mut(&mut self, stride: usize) -> impl Iterator<Item = &mut [i16]> {
        self.coefficients[self.skip * stride..]
            .chunks_exact_mut(stride)
            .take(self.len)
    }

    /// The coefficients of the block `index` of the picture, which must be
    /// in the run.
    pub fn block(&self, index: usize, stride: usize) -> &[i16] {
        let at = (self.skip + index - self.first) * stride;
        &self.coefficients[at..at + stride]
    }
}

/// The picture data of `jpeg`, from `header.data` on, read into its blocks,
/// keeping the top left `n` by `n` coefficients of each.
pub fn decode(jpeg: &[u8], header: &Header, n: usize) -> Option<Blocks> {
    let data = jpeg.get(header.data..)?.len();
    let parts = (parallel::threads() * 4).min(data / MIN_PART).max(1);
    decode_in(jpeg, header, n, parts)
}

/// [`decode`], sharing data without restart markers out between `parts`
/// readers.
pub fn decode_in(jpeg: &[u8], header: &Header, n: usize, parts: usize) -> Option<Blocks> {
    let (stream, restarts) = destuff(jpeg.get(header.data..)?);
    let runs = Reader::new(header, &stream, n).and_then(|reader| {
        if reader.restart > 0 {
            reader.intervals(&restarts)
        } else {
            reader.speculate(stream.len() - PADDING, parts)
        }
    });
    pool::BYTES.give(stream);
    Some(Blocks { n, runs: runs? })
}

impl Blocks {
    /// Keeps the blocks' memory for the next picture.
    pub fn recycle(self) {
        for run in self.runs {
            pool::COEFFICIENTS.give(run.coefficients);
        }
    }
}

/// The picture data with each 0xFF byte's stuffed zero and the restart
/// markers taken out, up to the marker that ends it, followed by
/// [`PADDING`], and where each part between restart markers starts.
fn destuff(data: &[u8]) -> (Vec<u8>, Vec<usize>) {
    let mut out = pool::BYTES.take(data.len() + PADDING);
    let mut restarts = vec![0];
    let mut at = 0;
    while let Some(found) = find_ff(&data[at..]) {
        out.extend_from_slice(&data[at..at + found]);
        at += found + 1;
        // Fill bytes may come before a marker.
        while data.get(at) == Some(&0xFF) {
            at += 1;
        }
        match data.get(at) {
            Some(0x00) => out.push(0xFF),
            Some(0xD0..=0xD7) => restarts.push(out.len()),
            // Any other marker, or the end of the file, ends the data.
            _ => {
                at = data.len();
                break;
            }
        }
        at += 1;
    }
    out.extend_from_slice(&data[at.min(data.len())..]);
    out.resize(out.len() + PADDING, 0xFF);
    (out, restarts)
}

/// The index of the first 0xFF byte, looking at eight bytes at a time:
/// they come about once in 256 bytes of picture data.
fn find_ff(data: &[u8]) -> Option<usize> {
    const LOW: u64 = 0x0101_0101_0101_0101;
    const HIGH: u64 = 0x8080_8080_8080_8080;
    let (chunks, rest) = data.as_chunks::<8>();
    for (c, chunk) in chunks.iter().enumerate() {
        // A 0xFF byte is a zero byte of the inverse.
        let inverse = !u64::from_le_bytes(*chunk);
        if inverse.wrapping_sub(LOW) & !inverse & HIGH != 0 {
            return chunk.iter().position(|&b| b == 0xFF).map(|i| c * 8 + i);
        }
    }
    rest.iter()
        .position(|&b| b == 0xFF)
        .map(|i| chunks.len() * 8 + i)
}

/// Where a block's coefficients are read to: the kept ones at their
/// places, and the rest to [`TRASH`].
type Scratch = [i16; SCRATCH];
const SCRATCH: usize = 128;
const TRASH: usize = SCRATCH - 1;

/// Where a reader is in the stream: at the start of a block.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct State {
    /// The bit the block starts at.
    bit: usize,
    /// The block's place in its MCU.
    place: usize,
}

/// What one core read of its part of the stream.
struct Part {
    /// The coefficients kept of each block read.
    coefficients: Vec<i16>,
    /// The bit each block read starts at. The first block was taken to be
    /// the first of an MCU, so block `i` was taken to be at place
    /// `i % places` of its MCU.
    starts: Vec<usize>,
    /// Where the reader was when it reached the end of the part: the start
    /// of the first block at or after it. `None` if it stopped at a code
    /// that is not one, as at the end of the data.
    end: Option<State>,
}

/// Reads blocks out of the stream.
struct Reader<'a> {
    stream: &'a [u8],
    /// Coefficients kept of each block.
    stride: usize,
    /// For each coefficient in zigzag order, where it is kept, or
    /// [`TRASH`] if it is not.
    keep: [u8; 64],
    /// The DC and AC tables of each block of an MCU.
    tables: Vec<(&'a Huffman, &'a Huffman)>,
    places: usize,
    blocks: usize,
    /// MCUs between restart markers, or 0 for none.
    restart: usize,
}

impl<'a> Reader<'a> {
    fn new(header: &'a Header, stream: &'a [u8], n: usize) -> Option<Self> {
        let mut keep = [TRASH as u8; 64];
        for (k, &natural) in ZIGZAG.iter().enumerate() {
            let (row, column) = (natural / 8, natural % 8);
            if row < n && column < n {
                keep[k] = (row * n + column) as u8;
            }
        }
        let tables = header
            .places
            .iter()
            .map(|place| header.tables(place.component))
            .collect::<Option<_>>()?;
        Some(Self {
            stream,
            stride: n * n,
            keep,
            tables,
            places: header.places.len(),
            blocks: header.blocks(),
            restart: header.restart,
        })
    }

    /// The 64 bits from `bit` on, left aligned; the last 7 may be zeros
    /// rather than the stream's. Past the end of the stream they are all
    /// ones, which start no code.
    #[inline(always)]
    fn peek(&self, bit: usize) -> u64 {
        let at = bit >> 3;
        match self.stream.get(at..at + 8) {
            Some(bytes) => u64::from_be_bytes(bytes.try_into().unwrap_or([0xFF; 8])) << (bit & 7),
            None => u64::MAX,
        }
    }

    /// Reads the block at `bit`, which is at `place` in its MCU, into
    /// `scratch`, which holds zeros where coefficients are kept: its DC
    /// difference and the coefficients kept. Returns the bit after it, or
    /// `None` if the bits there are not a block.
    #[inline(always)]
    fn block(&self, mut bit: usize, place: usize, scratch: &mut Scratch) -> Option<usize> {
        let (dc, ac) = self.tables[place];
        let bits = self.peek(bit);
        let (length, size) = dc.decode(bits)?;
        let size = u32::from(size);
        if size > 15 {
            return None;
        }
        scratch[0] = extend(bits << length, size) as i16;
        bit += (length + size) as usize;
        let mut k = 1;
        while k < 64 {
            let bits = self.peek(bit);
            // Most codes and their values are short enough to read at once.
            let fast = ac.decode_ac(bits);
            if fast != 0 {
                k += ((fast >> 8) & 15) as usize;
                bit += (fast & 0xFF) as usize;
                if k > 63 {
                    return None;
                }
                scratch[usize::from(self.keep[k]) & TRASH] = (fast >> 16) as i16;
                k += 1;
                continue;
            }
            let (length, symbol) = ac.decode(bits)?;
            let (run, size) = (usize::from(symbol >> 4), u32::from(symbol & 15));
            bit += (length + size) as usize;
            if size == 0 {
                if run != 15 {
                    // The rest of the block is zeros.
                    break;
                }
                k += 16;
                continue;
            }
            k += run;
            if k > 63 {
                return None;
            }
            scratch[usize::from(self.keep[k]) & TRASH] = extend(bits << length, size) as i16;
            k += 1;
        }
        Some(bit)
    }

    /// Reads the block at `bit`, at `place` in its MCU, onto the end of
    /// `out`. Returns the bit after it, or `None` if the bits there are not
    /// a block, adding nothing.
    #[inline(always)]
    fn read(
        &self,
        bit: usize,
        place: usize,
        scratch: &mut Scratch,
        out: &mut Vec<i16>,
    ) -> Option<usize> {
        let next = self.block(bit, place, scratch);
        if next.is_some() {
            out.extend_from_slice(&scratch[..self.stride]);
        }
        scratch[..self.stride].fill(0);
        next
    }

    /// Reads blocks from `from` until one starts at or after `stop`, or
    /// `limit` are read. With `log`, notes where each block starts. With
    /// `retry`, a block that cannot be read means the reader is not lined
    /// up with the real codes yet: what it read is dropped and it starts
    /// again at the next byte.
    fn part(&self, from: State, stop: usize, limit: usize, log: bool, retry: bool) -> Part {
        // About as many blocks as the part's share of the stream holds.
        let share = stop.min(self.stream.len() * 8).saturating_sub(from.bit);
        let expected =
            (self.blocks as u128 * share as u128 / (self.stream.len() as u128 * 8)) as usize;
        let expected = (expected + expected / 4 + 64).min(self.blocks + 64);
        let mut part = Part {
            coefficients: pool::COEFFICIENTS.take(expected * self.stride),
            starts: Vec::with_capacity(if log { expected } else { 0 }),
            end: None,
        };
        let mut state = from;
        let mut read = 0;
        let mut scratch = [0; SCRATCH];
        loop {
            if state.bit >= stop || read == limit {
                part.end = Some(state);
                break;
            }
            match self.read(state.bit, state.place, &mut scratch, &mut part.coefficients) {
                Some(next) => {
                    if log {
                        part.starts.push(state.bit);
                    }
                    state = State {
                        bit: next,
                        place: (state.place + 1) % self.places,
                    };
                    read += 1;
                }
                None if retry => {
                    part.coefficients.clear();
                    part.starts.clear();
                    read = 0;
                    state = State {
                        bit: (state.bit / 8 + 1) * 8,
                        place: 0,
                    };
                }
                None => break,
            }
        }
        part
    }

    /// Reads a stream with restart markers, whose parts each start with a
    /// fresh MCU at `restarts`.
    fn intervals(&self, restarts: &[usize]) -> Option<Vec<Run>> {
        let interval = self.restart * self.places;
        let count = self.blocks.div_ceil(interval);
        let restarts = restarts.get(..count)?;
        let per_job = count.div_ceil(parallel::threads() * 4).max(1);
        let jobs: Vec<usize> = (0..count).step_by(per_job).collect();
        let runs = parallel::map(jobs, |first| {
            let mut coefficients = pool::COEFFICIENTS.take(per_job * interval * self.stride);
            let mut len = 0;
            for (i, &start) in restarts.iter().enumerate().skip(first).take(per_job) {
                let limit = interval.min(self.blocks - i * interval);
                let from = State {
                    bit: start * 8,
                    place: 0,
                };
                let part = self.part(from, usize::MAX, limit, false, false);
                part.end?;
                len += limit;
                coefficients.extend(part.coefficients);
            }
            Some(Run {
                first: first * interval,
                len,
                skip: 0,
                coefficients,
            })
        });
        runs.into_iter().collect()
    }

    /// Reads a stream of `length` bytes without restart markers in `parts`
    /// parts, each on whichever core is free, and joins them.
    fn speculate(&self, length: usize, parts: usize) -> Option<Vec<Run>> {
        let parts = parts.clamp(1, length.max(1));
        let bounds: Vec<usize> = (0..=parts).map(|p| p * length / parts * 8).collect();
        let jobs: Vec<usize> = (0..parts).collect();
        let read = parallel::map(jobs, |p| {
            let last = p + 1 == parts;
            let stop = if last { usize::MAX } else { bounds[p + 1] };
            let from = State {
                bit: bounds[p],
                place: 0,
            };
            // The first part starts where the data does, so it is read
            // right from the start and is all the picture's blocks at
            // most. The last runs to the end of the data, where its reader
            // stops at the padding rather than starting again.
            let limit = if p == 0 { self.blocks } else { usize::MAX };
            self.part(from, stop, limit, p > 0, !last && p > 0)
        });
        self.join(read, &bounds)
    }

    /// Joins the parts each core read into runs of blocks read right,
    /// reading again what was read wrong.
    fn join(&self, parts: Vec<Part>, bounds: &[usize]) -> Option<Vec<Run>> {
        let mut runs = Vec::new();
        let mut read = 0;
        let mut state = State { bit: 0, place: 0 };
        for (p, part) in parts.into_iter().enumerate() {
            if read == self.blocks {
                break;
            }
            let stop = bounds.get(p + 1).copied().unwrap_or(usize::MAX);
            if p == 0 {
                // Read from the start, so all of it is right.
                let len = (part.coefficients.len() / self.stride).min(self.blocks);
                state = part.end?;
                runs.push(Run {
                    first: 0,
                    len,
                    skip: 0,
                    coefficients: part.coefficients,
                });
                read = len;
                continue;
            }
            // Read on from where the part before ended until a block starts
            // where the core found one, at the same place in its MCU.
            let first = read;
            let mut coefficients = Vec::new();
            let mut joined = None;
            let mut seen = 0;
            let mut scratch = [0; SCRATCH];
            while state.bit < stop && read < self.blocks {
                while seen < part.starts.len() && part.starts[seen] < state.bit {
                    seen += 1;
                }
                if part.starts.get(seen) == Some(&state.bit) && seen % self.places == state.place {
                    joined = Some(seen);
                    break;
                }
                let next = self.read(state.bit, state.place, &mut scratch, &mut coefficients)?;
                state = State {
                    bit: next,
                    place: (state.place + 1) % self.places,
                };
                read += 1;
            }
            if read > first {
                runs.push(Run {
                    first,
                    len: read - first,
                    skip: 0,
                    coefficients,
                });
            }
            let Some(skip) = joined else {
                pool::COEFFICIENTS.give(part.coefficients);
                continue;
            };
            let len = (part.starts.len() - skip).min(self.blocks - read);
            runs.push(Run {
                first: read,
                len,
                skip,
                coefficients: part.coefficients,
            });
            read += len;
            if read < self.blocks {
                // The part was read right from the join to its end, so it
                // ended where the real codes do.
                state = part.end?;
            }
        }
        (read == self.blocks).then_some(runs)
    }
}

/// The value of a coefficient of `size` bits, up to 15, whose bits start
/// `bits`, left aligned (F.2.2.1). Its sign is worked out without a branch,
/// as it is as likely one way as the other.
#[inline(always)]
pub fn extend(bits: u64, size: u32) -> i32 {
    let value = ((bits >> 1) >> (63 - size)) as i32;
    let negative = value < (1 << size) >> 1;
    value - i32::from(negative) * ((1 << size) - 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stuffed_zeros_and_restart_markers_are_taken_out() {
        let data = [1, 0xFF, 0x00, 2, 0xFF, 0xD0, 3, 0xFF, 0xFF, 0xD9, 4];
        let (stream, restarts) = destuff(&data);
        assert_eq!(&stream[..4], [1, 0xFF, 2, 3]);
        assert_eq!(stream.len(), 4 + PADDING);
        assert!(stream[4..].iter().all(|&b| b == 0xFF));
        assert_eq!(restarts, [0, 3]);
    }

    #[test]
    fn data_without_an_end_marker_runs_to_the_end() {
        let (stream, restarts) = destuff(&[7, 8, 9]);
        assert_eq!(&stream[..3], [7, 8, 9]);
        assert_eq!(stream.len(), 3 + PADDING);
        assert_eq!(restarts, [0]);
        let (stream, _) = destuff(&[7, 0xFF]);
        assert_eq!(stream.len(), 1 + PADDING);
    }

    #[test]
    fn ff_bytes_are_found_anywhere() {
        for length in 0..20 {
            for at in 0..length {
                let mut data = vec![0x7F; length];
                data[at] = 0xFF;
                assert_eq!(find_ff(&data), Some(at));
            }
            assert_eq!(find_ff(&vec![0xFE; length]), None);
        }
    }

    #[test]
    fn coefficients_extend_to_their_sign() {
        // F.2.2.1: of size 3, 000 is -7, 011 is -4, 100 is 4, and 111 is 7.
        assert_eq!(extend(0, 3), -7);
        assert_eq!(extend(0b011 << 61, 3), -4);
        assert_eq!(extend(0b100 << 61, 3), 4);
        assert_eq!(extend(0b111 << 61, 3), 7);
        assert_eq!(extend(u64::MAX, 0), 0);
    }
}
