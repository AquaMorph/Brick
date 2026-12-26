//! How much the brightness of a run of pictures changes from one to the next,
//! over all of each and tile by tile (CT20).

use crate::Picture;

/// The side of the tiles a picture is averaged in, in pixels.
pub const TILE: usize = 8;

/// What is measured of one picture.
#[derive(Clone)]
pub struct Sample {
    /// The picture's width and height, in pixels.
    size: [usize; 2],
    /// Mean luma, red, green, and blue in 8 bit display levels.
    levels: [f32; 4],
    /// The mean red, green, and blue of each tile, row by row.
    tiles: Vec<[f32; 3]>,
}

impl Sample {
    pub fn of(picture: Picture<'_>) -> Sample {
        let Picture {
            width: w,
            height: h,
            pixels,
        } = picture;
        let cols = w.div_ceil(TILE);
        let mut tiles = vec![[0.0; 3]; cols * h.div_ceil(TILE)];
        let mut total = [0u64; 3];
        for (i, p) in pixels.as_chunks::<4>().0.iter().take(w * h).enumerate() {
            let tile = &mut tiles[i / w / TILE * cols + i % w / TILE];
            for c in 0..3 {
                total[c] += u64::from(p[c]);
                tile[c] += f32::from(p[c]);
            }
        }
        for (i, tile) in tiles.iter_mut().enumerate() {
            let area = (w - i % cols * TILE).min(TILE) * (h - i / cols * TILE).min(TILE);
            *tile = tile.map(|v| v / area as f32);
        }
        let [r, g, b] = total.map(|n| n as f32 / (w * h) as f32);
        Sample {
            size: [w, h],
            levels: [0.2126 * r + 0.7152 * g + 0.0722 * b, r, g, b],
            tiles,
        }
    }
}

/// What is measured of a run of pictures.
#[derive(Default)]
pub struct Stats {
    size: [usize; 2],
    /// Each picture's mean luma, red, green, and blue in 8 bit display
    /// levels.
    pub levels: Vec<[f32; 4]>,
    /// The lowest and highest mean of each tile.
    ranges: Vec<[[f32; 3]; 2]>,
}

impl Stats {
    /// Adds a picture, unless it is not the size of those before it.
    #[must_use]
    pub fn add(&mut self, s: &Sample) -> bool {
        if self.levels.is_empty() {
            self.size = s.size;
            self.ranges = s.tiles.iter().map(|&rgb| [rgb, rgb]).collect();
        } else if self.size != s.size {
            return false;
        }
        self.levels.push(s.levels);
        for ([low, high], rgb) in self.ranges.iter_mut().zip(&s.tiles) {
            for c in 0..3 {
                low[c] = low[c].min(rgb[c]);
                high[c] = high[c].max(rgb[c]);
            }
        }
        true
    }

    /// The lowest and highest of the pictures' levels in channel `c` of
    /// `levels`.
    pub fn bounds(&self, c: usize) -> (f32, f32) {
        self.levels
            .iter()
            .fold((255.0_f32, 0.0_f32), |(lo, hi), v| {
                (lo.min(v[c]), hi.max(v[c]))
            })
    }

    /// How many tiles there are across and down.
    pub fn tiles(&self) -> [usize; 2] {
        self.size.map(|side| side.div_ceil(TILE))
    }

    /// Peak-to-peak variation of a tile's average, in the channel that
    /// changed most, the tiles counted row by row. Use the same scale for
    /// every take and every test.
    pub fn variation(&self, tile: usize) -> f32 {
        let [lo, hi] = self.ranges[tile];
        (0..3).map(|c| hi[c] - lo[c]).fold(0.0_f32, f32::max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gray(width: usize, height: usize, value: u8) -> Sample {
        Sample::of(Picture {
            width,
            height,
            pixels: &vec![value; width * height * 4],
        })
    }

    #[test]
    fn levels_and_tiles_measure_different_kinds_of_change() {
        let mut stats = Stats::default();
        let mut sample = gray(17, 9, 80);
        assert!(stats.add(&sample));
        assert!(stats.add(&sample));
        assert_eq!(stats.tiles(), [3, 2]);
        assert!((0..6).all(|tile| stats.variation(tile) == 0.0));
        sample.tiles[1][2] += 4.0;
        assert!(stats.add(&sample));
        assert_eq!(stats.variation(1), 4.0);
        assert_eq!(stats.variation(0), 0.0);
        assert_eq!(stats.bounds(0).0, stats.bounds(0).1);
    }

    #[test]
    fn a_picture_of_another_size_is_refused() {
        let mut stats = Stats::default();
        assert!(stats.add(&gray(17, 9, 80)));
        assert!(!stats.add(&gray(9, 17, 90)));
        assert_eq!(stats.levels.len(), 1);
    }
}
