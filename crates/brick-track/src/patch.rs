//! A patch of a frame, and looking for it in another by normalized cross
//! correlation (AT35).

use std::cell::OnceCell;

use super::align::Pixels;
use super::{Gray, MIN_DEVIATION, SAME_SCORE};

/// How many places beside each other a patch is compared at together, which
/// takes about as long as at one.
const TOGETHER: usize = 16;

/// How much less alike, from -1 to 1, than the best place another may be
/// and still be worth looking at more closely.
const WORTH_A_LOOK: f32 = 0.3;

/// How many places are looked at more closely, at most: the most alike, and
/// the nearest of those about as alike as the best.
const MOST_ALIKE: usize = 5;
const NEAREST: usize = 3;

/// A patch of a frame, with what normalized cross correlation needs of it.
pub(super) struct Patch {
    pub radius: i32,
    /// Each pixel less the patch's mean.
    values: Vec<f32>,
    /// The square root of the sum of the squares of `values`.
    norm: f32,
    /// The mean subtracted above, kept to check changes in light.
    pub mean: f32,
    /// What lining it up needs of it, worked out when first asked for.
    pixels: OnceCell<Pixels>,
}

/// Where a patch fits in a copy of a frame: the pixel, and how alike the
/// picture is there, from -1 to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Place {
    pub at: (i32, i32),
    pub score: f32,
}

impl Place {
    /// How far it is from the pixel (`x`, `y`).
    pub fn distance(&self, (x, y): (i32, i32)) -> f32 {
        ((self.at.0 - x) as f32).hypot((self.at.1 - y) as f32)
    }
}

/// The places patches of one size are looked for at: a square of a copy of
/// a frame, as far as such a patch stays inside the copy.
pub(super) struct Area<'a> {
    gray: &'a Gray,
    radius: i32,
    /// The place at the left of the top row, and how many there are across
    /// and down.
    left: i32,
    top: i32,
    across: usize,
    down: usize,
    /// For each place, row by row, one over the square root of the sum of
    /// the squares of how far the picture under a patch there is from its
    /// mean, or nothing where the picture is all of one shade.
    steadiness: Vec<f32>,
    /// Local brightness for comparing the small grid patches.
    means: Vec<f32>,
}

impl<'a> Area<'a> {
    /// The places within `reach` of the pixel (`x`, `y`) of `gray` for
    /// patches of `radius`, or nothing where none stays inside.
    pub fn new(gray: &'a Gray, (x, y): (i32, i32), reach: i32, radius: i32) -> Option<Area<'a>> {
        let (left, top) = ((x - reach).max(radius), (y - reach).max(radius));
        let right = (x + reach).min(gray.width as i32 - 1 - radius);
        let bottom = (y + reach).min(gray.height as i32 - 1 - radius);
        if right < left || bottom < top {
            return None;
        }
        let across = (right - left + 1) as usize;
        let down = (bottom - top + 1) as usize;
        let mut area = Area {
            gray,
            radius,
            left,
            top,
            across,
            down,
            steadiness: Vec::new(),
            means: Vec::with_capacity(across * down),
        };
        area.measure();
        Some(area)
    }

    /// Works out `steadiness`, from sums kept up as the patch moves on by a
    /// pixel rather than added up again at each place.
    fn measure(&mut self) {
        let side = (2 * self.radius + 1) as usize;
        let count = (side * side) as f64;
        let first = (self.left - self.radius) as usize;
        let columns = self.across + side - 1;
        let row = |y: usize| {
            let start = y * self.gray.width + first;
            &self.gray.pixels[start..start + columns]
        };
        let above = (self.top - self.radius) as usize;
        // The sum and the sum of the squares of each column of the picture
        // under a patch in this row of places.
        let mut sums = vec![(0.0f64, 0.0f64); columns];
        let count_in = |sums: &mut [(f64, f64)], y: usize, sign: f64| {
            for (sum, v) in sums.iter_mut().zip(row(y)) {
                let v = f64::from(*v);
                sum.0 += sign * v;
                sum.1 += sign * v * v;
            }
        };
        for y in above..above + side - 1 {
            count_in(&mut sums, y, 1.0);
        }
        let mut steadiness = Vec::with_capacity(self.across * self.down);
        for j in 0..self.down {
            count_in(&mut sums, above + side - 1 + j, 1.0);
            let (mut sum, mut squares) = (0.0f64, 0.0f64);
            for column in &sums[..side - 1] {
                sum += column.0;
                squares += column.1;
            }
            for i in 0..self.across {
                sum += sums[i + side - 1].0;
                squares += sums[i + side - 1].1;
                self.means.push((sum / count) as f32);
                let variance = squares - sum * sum / count;
                steadiness.push(if variance > 1e-3 {
                    variance.sqrt().recip() as f32
                } else {
                    0.0
                });
                sum -= sums[i].0;
                squares -= sums[i].1;
            }
            count_in(&mut sums, above + j, -1.0);
        }
        self.steadiness = steadiness;
    }

    /// How alike `patch` is to the picture at each place, row by row.
    fn scores(&self, patch: &Patch) -> Vec<f32> {
        debug_assert_eq!(patch.radius, self.radius);
        let mut scores = Vec::with_capacity(self.across * self.down);
        for j in 0..self.down as i32 {
            let top = (self.top + j - self.radius) as usize;
            let start = top * self.gray.width + (self.left - self.radius) as usize;
            let mut i = 0;
            while i + TOGETHER <= self.across {
                scores.extend(patch.cross_together(self.gray, start + i));
                i += TOGETHER;
            }
            // Overlap the last block instead of scoring its remaining
            // positions one by one, unless there are very few left.
            if self.across - i >= 4 && self.across >= TOGETHER {
                let last = self.across - TOGETHER;
                let tail = patch.cross_together(self.gray, start + last);
                scores.extend_from_slice(&tail[i - last..]);
            } else {
                scores.extend((i..self.across).map(|i| patch.cross(self.gray, start + i)));
            }
        }
        // The patch's values sum to nothing, so the mean of the picture
        // under it drops out of the cross term.
        for (score, steadiness) in scores.iter_mut().zip(&self.steadiness) {
            *score *= steadiness / patch.norm;
        }
        scores
    }

    fn place(&self, index: usize, score: f32) -> Place {
        let (i, j) = (index % self.across, index / self.across);
        Place {
            at: (self.left + i as i32, self.top + j as i32),
            score,
        }
    }

    /// Small patches can correlate almost perfectly with an unrelated
    /// edge. Prefer similar brightness and contrast, with a mild penalty
    /// for distance. Only compute distances for competitive candidates.
    pub fn similar(&self, patch: &Patch, expected: (i32, i32)) -> Option<Place> {
        let mut scores = self.scores(patch);
        for ((score, mean), norm) in scores.iter_mut().zip(&self.means).zip(&self.steadiness) {
            let ratio = *norm * patch.norm;
            *score -= ((patch.mean - *mean).abs() * 0.007).min(0.5)
                + 0.4 * (ratio - 1.).abs() / (ratio + 1.);
        }
        let mut best = 0.35;
        let mut index = None;
        for (i, &score) in scores.iter().enumerate() {
            if score > best {
                let s = score - 0.0018 * self.place(i, score).distance(expected);
                if s > best {
                    best = s;
                    index = Some(i);
                }
            }
        }
        index.map(|i| self.place(i, scores[i]))
    }

    /// The place `patch` is most alike.
    pub fn best(&self, patch: &Patch) -> Option<Place> {
        let scores = self.scores(patch).into_iter().enumerate();
        scores
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(index, score)| self.place(index, score))
    }

    /// The places worth looking at more closely for `patch`, each the most
    /// alike around it, the most alike first: those most alike, and of those
    /// about as alike as the best the ones nearest `expected`.
    pub fn peaks(&self, patch: &Patch, expected: (i32, i32)) -> Vec<Place> {
        let scores = self.scores(patch);
        let best = scores.iter().copied().fold(0.0, f32::max);
        let mut tops: Vec<(usize, f32)> = Vec::new();
        for (index, &score) in scores.iter().enumerate() {
            // Nowhere it is not alike at all is worth it, such as where the
            // picture is plain, however little alike the best is.
            if score <= 0.0 || score < best - WORTH_A_LOOK {
                continue;
            }
            let (i, j) = (index % self.across, index / self.across);
            let (left, right) = (i.saturating_sub(1), (i + 1).min(self.across - 1));
            let (above, below) = (j.saturating_sub(1), (j + 1).min(self.down - 1));
            let higher = (above..=below)
                .any(|j| (left..=right).any(|i| scores[j * self.across + i] > score));
            if !higher {
                tops.push((index, score));
            }
        }
        // As `distinct`, but marking what is too near a place already taken,
        // as a fine pattern may have tens of thousands of tops.
        tops.sort_by(|a, b| b.1.total_cmp(&a.1));
        let apart = apart(self.radius) as usize;
        let mut taken = vec![false; scores.len()];
        let mut places: Vec<Place> = Vec::new();
        for (index, score) in tops {
            if taken[index] {
                continue;
            }
            let (i, j) = (index % self.across, index / self.across);
            let (left, right) = (i.saturating_sub(apart), (i + apart).min(self.across - 1));
            for row in j.saturating_sub(apart)..=(j + apart).min(self.down - 1) {
                taken[row * self.across + left..=row * self.across + right].fill(true);
            }
            places.push(self.place(index, score));
        }
        let mut near: Vec<Place> = places
            .iter()
            .copied()
            .filter(|p| p.score >= best - SAME_SCORE)
            .collect();
        near.sort_by(|a, b| a.distance(expected).total_cmp(&b.distance(expected)));
        near.truncate(NEAREST);
        let kept = places
            .iter()
            .enumerate()
            .filter(|(i, p)| *i < MOST_ALIKE || near.contains(p));
        kept.map(|(_, p)| *p).collect()
    }
}

/// How near each other two places for a patch of `radius` are one place.
pub(super) fn apart(radius: i32) -> i32 {
    (radius / 2).max(2)
}

/// `places` for a patch of `radius`, the most alike first, each only once:
/// of several nearer each other than half the patch, the most alike.
pub(super) fn distinct(mut places: Vec<Place>, radius: i32) -> Vec<Place> {
    places.sort_by(|a, b| b.score.total_cmp(&a.score));
    let apart = apart(radius);
    let mut kept: Vec<Place> = Vec::new();
    for place in places {
        let same = kept
            .iter()
            .any(|k| (k.at.0 - place.at.0).abs() <= apart && (k.at.1 - place.at.1).abs() <= apart);
        if !same {
            kept.push(place);
        }
    }
    kept
}

impl Patch {
    pub fn take(gray: &Gray, x: i32, y: i32, radius: i32) -> Option<Patch> {
        if !gray.holds(x, y, radius) {
            return None;
        }
        let side = (2 * radius + 1) as usize;
        let mut values = Vec::with_capacity(side * side);
        for dy in -radius..=radius {
            let start = (y + dy) as usize * gray.width + (x - radius) as usize;
            values.extend_from_slice(&gray.pixels[start..start + side]);
        }
        Patch::from_values(radius, values)
    }

    /// The patch of `gray` `radius` around the place `center`, in its
    /// pixels, as it would look turned by `turn` degrees and grown by
    /// `growth` about it.
    pub fn turned(
        gray: &Gray,
        center: [f32; 2],
        radius: i32,
        turn: f32,
        growth: f32,
    ) -> Option<Patch> {
        // Every pixel it reads from is inside, with the one beside it.
        let reach = radius as f32 * std::f32::consts::SQRT_2 / growth + 1.0;
        let inside = |at: f32, size: usize| at - reach >= 0.0 && at + reach <= size as f32 - 2.0;
        if !inside(center[0], gray.width) || !inside(center[1], gray.height) {
            return None;
        }
        let (sin, cos) = turn.to_radians().sin_cos();
        let mut values = Vec::with_capacity(((2 * radius + 1) * (2 * radius + 1)) as usize);
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                // Where this pixel of it was before it turned and grew.
                let (fx, fy) = (dx as f32, dy as f32);
                let x = (cos * fx + sin * fy) / growth;
                let y = (-sin * fx + cos * fy) / growth;
                values.push(gray.sample(center[0] + x, center[1] + y));
            }
        }
        Patch::from_values(radius, values)
    }

    /// A half-size patch as it would appear on a plane stretching
    /// vertically more than horizontally. Undo the stretch and shear
    /// at every sample, then convert the offset to full-size pixels.
    pub fn stretched(gray: &Gray, center: [f32; 2], radius: i32, slope: f32) -> Option<Patch> {
        let mut values = Vec::with_capacity((2 * radius + 1).pow(2) as usize);
        for j in -radius..=radius {
            let dy = j as f32 / 1.4;
            let y = center[1] + 2.0 * dy;
            for i in -radius..=radius {
                let dx = (i as f32 - slope * dy) / 1.18;
                let x = center[0] + 2.0 * dx;
                if !(0.0..gray.width as f32 - 1.0).contains(&x)
                    || !(0.0..gray.height as f32 - 1.0).contains(&y)
                {
                    return None;
                }
                values.push(gray.sample(x, y));
            }
        }
        Patch::from_values(radius, values)
    }

    /// The patch of these values, row by row, unless it is too plain to be
    /// found by.
    fn from_values(radius: i32, mut values: Vec<f32>) -> Option<Patch> {
        // Worked out closely, as `Area::scores` counts on what is left adding
        // up to nothing, which shows where the picture is bright and plain.
        let mean = values.iter().map(|v| f64::from(*v)).sum::<f64>() / values.len() as f64;
        for v in &mut values {
            *v = (f64::from(*v) - mean) as f32;
        }
        let norm = values.iter().map(|v| v * v).sum::<f32>().sqrt();
        // A patch all of one shade has nothing to be found by.
        let deviation = norm / (values.len() as f32).sqrt();
        (deviation >= MIN_DEVIATION).then_some(Patch {
            radius,
            values,
            norm,
            mean: mean as f32,
            pixels: OnceCell::new(),
        })
    }

    pub fn pixels(&self) -> &Pixels {
        self.pixels
            .get_or_init(|| Pixels::new(self.radius, &self.values))
    }

    fn side(&self) -> usize {
        (2 * self.radius + 1) as usize
    }

    /// The sum of the patch times the picture under it, for a patch whose
    /// top left is the pixel `start` of `gray`.
    fn cross(&self, gray: &Gray, start: usize) -> f32 {
        let side = self.side();
        let mut lanes = [0.0f32; 4];
        let mut rest = 0.0;
        let rows = gray.pixels[start..].chunks(gray.width);
        for (line, row) in rows.zip(self.values.chunks_exact(side)) {
            let (line, line_rest) = line[..side].as_chunks::<4>();
            let (row, row_rest) = row.as_chunks::<4>();
            for (v, p) in line.iter().zip(row) {
                for (lane, (v, p)) in lanes.iter_mut().zip(v.iter().zip(p)) {
                    *lane += v * p;
                }
            }
            for (v, p) in line_rest.iter().zip(row_rest) {
                rest += v * p;
            }
        }
        lanes.iter().sum::<f32>() + rest
    }

    /// As `cross`, for `TOGETHER` patches, each a pixel on from the one
    /// before.
    fn cross_together(&self, gray: &Gray, start: usize) -> [f32; TOGETHER] {
        let side = self.side();
        let mut sums = [0.0f32; TOGETHER];
        let rows = gray.pixels[start..].chunks(gray.width);
        for (line, row) in rows.zip(self.values.chunks_exact(side)) {
            let windows = line[..side + TOGETHER - 1].windows(TOGETHER);
            for (window, p) in windows.zip(row) {
                if let Some(window) = window.first_chunk::<TOGETHER>() {
                    for (sum, v) in sums.iter_mut().zip(window) {
                        *sum += v * p;
                    }
                }
            }
        }
        sums
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture 60 by 50 of shades at random.
    fn picture() -> Gray {
        let shade = |i: u32| (i.wrapping_mul(2_654_435_761) >> 24) as f32;
        Gray {
            width: 60,
            height: 50,
            pixels: (0..60 * 50).map(shade).collect(),
        }
    }

    /// How alike `patch` is to the picture around (`x`, `y`), added up the
    /// plain way.
    fn alike(patch: &Patch, gray: &Gray, x: i32, y: i32) -> f32 {
        let r = patch.radius;
        let under: Vec<f32> = (-r..=r)
            .flat_map(|dy| (-r..=r).map(move |dx| (dx, dy)))
            .map(|(dx, dy)| gray.at(x + dx, y + dy))
            .collect();
        let mean = under.iter().sum::<f32>() / under.len() as f32;
        let cross: f32 = under.iter().zip(&patch.values).map(|(v, p)| v * p).sum();
        let squares: f32 = under.iter().map(|v| (v - mean) * (v - mean)).sum();
        cross / (squares.sqrt() * patch.norm)
    }

    #[test]
    fn many_places_at_once_score_as_one_at_a_time() {
        let gray = picture();
        // Wider than are compared together, with some left over, and
        // narrower, and cut off by the edge of the picture.
        for (at, reach) in [((30, 25), 13), ((30, 25), 8), ((30, 25), 3), ((8, 45), 11)] {
            let patch = Patch::take(&gray, 28, 22, 6).unwrap();
            let area = Area::new(&gray, at, reach, 6).unwrap();
            let scores = area.scores(&patch);
            assert_eq!(scores.len(), area.across * area.down);
            for (index, score) in scores.into_iter().enumerate() {
                let (x, y) = area.place(index, score).at;
                let wanted = alike(&patch, &gray, x, y);
                assert!((score - wanted).abs() < 1e-3, "{x},{y}: {score} {wanted}");
            }
        }
        let area = Area::new(&gray, (30, 25), 13, 6).unwrap();
        let best = area.best(&Patch::take(&gray, 28, 22, 6).unwrap()).unwrap();
        assert_eq!(best.at, (28, 22));
        // Nowhere for the patch to be.
        assert!(Area::new(&gray, (30, 25), 13, 26).is_none());
    }
}
