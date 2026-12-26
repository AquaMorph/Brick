//! Lining a patch up with the picture where it was found, to a small
//! fraction of a pixel, and by how much it turned and grew (AT35).

use super::Gray;
use super::patch::Patch;

/// The most steps taken, and how small one is, in pixels, when it is lined
/// up.
const STEPS: usize = 8;
const SETTLED: f32 = 6e-3;

/// How many steps a patch is given to come within `CLOSE` as alike as it is
/// somewhere else before it is given up on: most of the way is made in the
/// first few.
const TRIED: usize = 2;
const CLOSE: f32 = 0.1;

/// How far, in pixels, from where it was found a patch may be moved, how far
/// it may be turned, in degrees, and grown or shrunk. Farther, the steps
/// went astray.
const MAX_SHIFT: f32 = 2.0;
const MAX_TURN: f32 = 25.0;
const MAX_GROWTH: f32 = 1.3;
const MAX_SHEAR: f32 = 0.22;

/// How far a patch is taken to turn, grow or shear, at its edge and as a share of
/// its radius, where the picture tells little of it, and the noise, in
/// shades of gray, that is weighed against.
const LIKELY_TURN: f32 = 0.15;
const LIKELY_SHEAR: f32 = 0.1;
const NOISE: f32 = 1.0;

/// An unrefined match may land exactly on a pixel in both directions by
/// chance. How much less to trust it, at most.
const UNREFINED: f32 = 0.12;

/// Small changes in light and contrast are common even on a still set.
/// Larger ones make it more likely the patch is on a different object.
const LIGHT_CHANGE: f32 = 6.0;
const LOG_CONTRAST_CHANGE: f32 = 0.15;
const LIGHT_COST: f32 = 0.004;
const CONTRAST_COST: f32 = 0.18;
const MAX_LIGHT_COST: f32 = 0.18;
const MAX_APPEARANCE_COST: f32 = 0.4;

/// How far, in shades of gray, at least, the picture may be from the patch
/// at a pixel before that pixel counts for much less, as something in front
/// of the object rather than noise.
const MIN_ODD: f32 = 6.0;

/// How much more the middle of a patch, where the point is, counts than its
/// edge, where what is behind the object may be: `e` to this.
const CENTERED: f32 = 1.6;

/// The least share of the patch that must be inside the frame.
const MIN_INSIDE: f32 = 0.7;

/// How a patch lines up with the picture: how far its center is from the
/// pixel it was found at, how far the picture turned and grew, as the
/// complex number that does so, and how alike they are then, from -1 to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Aligned {
    pub shift: [f32; 2],
    pub turned: [f32; 2],
    // Together with the turn and growth (a, b), these two terms (c, d)
    // describe the local affine map [[a+c, d-b], [b+d, a-c]]. Only the
    // turn and growth are carried forward to the next frame.
    pub shear: [f32; 2],
    pub score: f32,
}

impl Aligned {
    /// Where an offset from the patch center goes with it.
    pub fn offset(&self, [dx, dy]: [f32; 2]) -> [f32; 2] {
        let [a, b] = self.turned;
        let [c, d] = self.shear;
        [(a + c) * dx - (b - d) * dy, (b + d) * dx + (a - c) * dy]
    }

    pub fn turn(&self) -> f32 {
        self.turned[1].atan2(self.turned[0]).to_degrees()
    }

    pub fn growth(&self) -> f32 {
        self.turned[0].hypot(self.turned[1])
    }
}

/// The pixels of a patch inside its border, as lining it up needs them, each
/// part of them in a row of its own, which is quicker to add up.
pub(super) struct Pixels {
    /// How far each is from the center, across and down, in pixels.
    from: [Vec<f32>; 2],
    /// Its shade less the patch's mean.
    shade: Vec<f32>,
    /// How steep the patch is there, across and down.
    steep: [Vec<f32>; 2],
    /// How much it counts: those near the center most, as they are surest to
    /// be on the object the point is on.
    counts: Vec<f32>,
}

impl Pixels {
    pub fn new(radius: i32, values: &[f32]) -> Pixels {
        let side = (2 * radius + 1) as usize;
        let capacity = (side - 2).pow(2);
        let mut pixels = Pixels {
            from: std::array::from_fn(|_| Vec::with_capacity(capacity)),
            shade: Vec::with_capacity(capacity),
            steep: std::array::from_fn(|_| Vec::with_capacity(capacity)),
            counts: Vec::with_capacity(capacity),
        };
        for y in 1..side - 1 {
            for x in 1..side - 1 {
                let at = y * side + x;
                let from = [x as f32 - radius as f32, y as f32 - radius as f32];
                let off = (from[0] * from[0] + from[1] * from[1]) / (radius * radius) as f32;
                pixels.from[0].push(from[0]);
                pixels.from[1].push(from[1]);
                pixels.shade.push(values[at]);
                pixels.steep[0].push((values[at + 1] - values[at - 1]) / 2.0);
                pixels.steep[1].push((values[at + side] - values[at - side]) / 2.0);
                pixels.counts.push((-CENTERED * off).exp());
            }
        }
        pixels
    }
}

/// The sum of the products of `a` and `b`, several at once.
fn dot(a: &[f32], b: &[f32]) -> f32 {
    let (a, a_rest) = a.as_chunks::<8>();
    let (b, b_rest) = b.as_chunks::<8>();
    let mut lanes = [0.0f32; 8];
    for (a, b) in a.iter().zip(b) {
        for (lane, (a, b)) in lanes.iter_mut().zip(a.iter().zip(b)) {
            *lane += a * b;
        }
    }
    let rest: f32 = a_rest.iter().zip(b_rest).map(|(a, b)| a * b).sum();
    lanes.iter().sum::<f32>() + rest
}

/// The picture under each pixel of a patch, less a middling gray, so sums of
/// it stay small, and how much each counts, nothing outside the frame.
#[derive(Default)]
struct Under {
    shade: Vec<f32>,
    counts: Vec<f32>,
}

impl Under {
    /// Samples the picture under the current alignment.
    fn look(&mut self, pixels: &Pixels, gray: &Gray, center: [f32; 2], found: Aligned) {
        self.shade.clear();
        self.counts.clear();
        let from = pixels.from[0].iter().zip(&pixels.from[1]);
        for ((dx, dy), counts) in from.zip(&pixels.counts) {
            let [u, v] = found.offset([*dx, *dy]);
            let (x, y) = (center[0] + u, center[1] + v);
            let inside =
                x >= 0.0 && y >= 0.0 && x < (gray.width - 1) as f32 && y < (gray.height - 1) as f32;
            let (shade, counts) = if inside {
                (gray.sample(x, y) - 128.0, *counts)
            } else {
                (0.0, 0.0)
            };
            self.shade.push(shade);
            self.counts.push(counts);
        }
    }
}

/// Lines `patch` up with `gray` around the pixel (`x`, `y`) by Gauss-Newton
/// steps on the difference between the patch and the picture under it.
/// Allows for motion, rotation, growth, shear and changes in light and
/// contrast. Pixels far off, as where something is in front of the object,
/// count for little. Unlike the best of the places a pixel apart, it does
/// not lean toward whole pixels, so a point that creeps a fraction of a
/// pixel at each frame does not drift. If the fit gets worse or never
/// approaches `rival`, keep the best alignment seen so far.
pub(super) fn align(patch: &Patch, gray: &Gray, (x, y): (i32, i32), rival: f32) -> Option<Aligned> {
    refine(patch, gray, (x, y), rival, None)
}

/// When several patches agree on an initial warp, start there. Permit
/// stronger perspective changes and partial overlap at image borders.
pub(super) fn refine(
    patch: &Patch,
    gray: &Gray,
    (x, y): (i32, i32),
    rival: f32,
    initial: Option<Aligned>,
) -> Option<Aligned> {
    let guided = initial.is_some();
    let mut found = initial.unwrap_or(Aligned {
        shift: [0.0, 0.0],
        turned: [1.0, 0.0],
        shear: [0.0, 0.0],
        score: 0.0,
    });
    let (max_shear, max_turn, growth_range, min_inside) = if guided {
        (0.7, 55.0, 0.65..=1.85, 0.44)
    } else {
        (
            MAX_SHEAR,
            MAX_TURN,
            1.0 / MAX_GROWTH..=MAX_GROWTH,
            MIN_INSIDE,
        )
    };
    let pixels = patch.pixels();
    let radius = patch.radius as f32;
    let mut best: Option<Aligned> = None;
    let mut under = Under::default();
    let mut work = None;
    for step in 0..=STEPS {
        let center = [x as f32 + found.shift[0], y as f32 + found.shift[1]];
        under.look(pixels, gray, center, found);
        let Some(fit) = Fit::of(pixels, &under, patch.mean, min_inside) else {
            return best;
        };
        found.score = fit.score;
        if step == 0 && !guided {
            found.score -= (1.0 - found.score).min(UNREFINED);
        }
        if best.is_none_or(|b| found.score > b.score) {
            best = Some(found);
        }
        if found.score >= 1.0 || step == STEPS || (step >= TRIED && found.score < rival - CLOSE) {
            break;
        }
        // Where the picture is far from the patch once lighter or darker, by
        // how far it is on the whole.
        let odd = (2.5 * fit.miss).max(MIN_ODD);
        let work = work.get_or_insert_with(|| Work::new(pixels.shade.len()));
        let (normal, rhs) = equations(pixels, &under, &fit, found, radius, odd, work);
        let Some(change) = solve(normal, rhs) else {
            return best;
        };
        found.shift[0] += change[0] as f32;
        found.shift[1] += change[1] as f32;
        // Turning and growing are worked out as how far the edge moves.
        found.turned[0] += change[2] as f32 / radius;
        found.turned[1] += change[3] as f32 / radius;
        found.shear[0] += change[4] as f32 / radius;
        found.shear[1] += change[5] as f32 / radius;
        let growth = found.growth();
        let shear = found.shear[0].hypot(found.shear[1]);
        if shear > max_shear
            || growth * growth - shear * shear < 0.1
            || found.shift[0].abs() > MAX_SHIFT
            || found.shift[1].abs() > MAX_SHIFT
            || found.turn().abs() > max_turn
            || !growth_range.contains(&growth)
        {
            return best;
        }
        if change[..6].iter().all(|c| c.abs() < f64::from(SETTLED)) {
            // Prefer the converged subpixel position when the difference
            // in scores is lost in rounding.
            found.score = fit.score;
            return best
                .filter(|b| b.score > found.score + 0.001)
                .or(Some(found));
        }
    }
    best
}

/// How the shades of the picture under a patch go with the patch's: times
/// `gain` and `offset` more, how far off they are then on the whole, and how
/// alike the two are, from -1 to 1.
struct Fit {
    gain: f32,
    offset: f32,
    miss: f32,
    score: f32,
}

impl Fit {
    /// By how much each pixel counts.
    fn of(pixels: &Pixels, under: &Under, mean: f32, min_inside: f32) -> Option<Fit> {
        let weighed =
            |of: &[f32]| -> Vec<f32> { of.iter().zip(&under.counts).map(|(v, c)| v * c).collect() };
        let (patch, picture) = (weighed(&pixels.shade), weighed(&under.shade));
        let n: f32 = under.counts.iter().sum();
        if n < min_inside * pixels.counts.iter().sum::<f32>() {
            return None;
        }
        let (t, v): (f32, f32) = (patch.iter().sum(), picture.iter().sum());
        let tt = dot(&patch, &pixels.shade) - t * t / n;
        let vv = dot(&picture, &under.shade) - v * v / n;
        let tv = dot(&picture, &pixels.shade) - t * v / n;
        if tt <= f32::EPSILON || vv <= f32::EPSILON || tv <= 0.0 {
            return None;
        }
        let gain = tv / tt;
        // Restore the means removed from each picture. Correlation alone
        // gives even a faint shadow the same score as a dark mark.
        let drift = (v / n + 128.0 - t / n - mean).abs();
        let contrast = ((vv / tt).sqrt().ln().abs() - LOG_CONTRAST_CHANGE).max(0.0);
        let cost = ((drift - LIGHT_CHANGE).max(0.0) * LIGHT_COST).min(MAX_LIGHT_COST)
            + CONTRAST_COST * contrast;
        Some(Fit {
            gain,
            offset: v / n - gain * t / n,
            miss: ((vv - tv * gain).max(0.0) / n).sqrt(),
            score: (tv / (tt * vv).sqrt()).min(1.0) - cost.min(MAX_APPEARANCE_COST),
        })
    }
}

/// Reuse the columns and weights across all steps of an alignment.
struct Work {
    columns: [Vec<f32>; 8],
    counts: Vec<f32>,
    miss: Vec<f32>,
    weighed: Vec<f32>,
}

impl Work {
    fn new(count: usize) -> Work {
        Work {
            columns: std::array::from_fn(|_| vec![0.0; count]),
            counts: vec![0.0; count],
            miss: vec![0.0; count],
            weighed: vec![0.0; count],
        }
    }
}

/// The equations for the next step: how far to move, across and down, how
/// far the edge of the patch, `radius` from its center, grows, turns,
/// stretches and skews, and how much more gain and offset.
fn equations(
    pixels: &Pixels,
    under: &Under,
    fit: &Fit,
    found: Aligned,
    radius: f32,
    odd: f32,
    work: &mut Work,
) -> ([[f64; 8]; 8], [f64; 8]) {
    let count = pixels.shade.len();
    let [a, b] = found.turned;
    let [c, d] = found.shear;
    let Work {
        columns,
        counts,
        miss,
        weighed,
    } = work;
    // The gradient transforms by the inverse transpose of the affine map.
    // The bounds on growth and shear keep its determinant positive.
    let scale = fit.gain / (a * a + b * b - c * c - d * d);
    let (a_steep, b_steep) = (scale * a, scale * b);
    let [across, down, grow, turn, stretch, skew, gain, offset] = columns;
    offset.fill(-1.0);
    for i in 0..count {
        let (sx, sy) = (pixels.steep[0][i], pixels.steep[1][i]);
        across[i] = (a_steep - scale * c) * sx - (b_steep + scale * d) * sy;
        down[i] = (b_steep - scale * d) * sx + (a_steep + scale * c) * sy;
    }
    for i in 0..count {
        let (dx, dy) = (pixels.from[0][i] / radius, pixels.from[1][i] / radius);
        grow[i] = across[i] * dx + down[i] * dy;
        turn[i] = down[i] * dx - across[i] * dy;
        stretch[i] = across[i] * dx - down[i] * dy;
        skew[i] = down[i] * dx + across[i] * dy;
        gain[i] = -pixels.shade[i];
    }
    for i in 0..count {
        miss[i] = under.shade[i] - (fit.gain * pixels.shade[i] + fit.offset);
        let off = miss[i] / odd;
        counts[i] = under.counts[i] / (1.0 + off * off);
    }
    let total: f32 = counts.iter().sum();
    let mut normal = [[0.0f32; 8]; 8];
    let mut rhs = [0.0f32; 8];
    for i in 0..8 {
        for ((weighed, column), counts) in weighed.iter_mut().zip(&columns[i]).zip(counts.iter()) {
            *weighed = column * counts;
        }
        rhs[i] = -dot(weighed, miss);
        for j in i..8 {
            normal[i][j] = dot(weighed, &columns[j]);
        }
    }
    // Where the picture tells little of turning and growing, not at all is
    // likeliest.
    let doubt = total * (NOISE / (LIKELY_TURN * radius)).powi(2);
    normal[2][2] += doubt;
    normal[3][3] += doubt;
    rhs[2] -= doubt * (a - 1.0) * radius;
    rhs[3] -= doubt * b * radius;
    let penalty = total * (NOISE / (LIKELY_SHEAR * radius)).powi(2);
    normal[4][4] += penalty;
    normal[5][5] += penalty;
    rhs[4] -= penalty * c * radius;
    rhs[5] -= penalty * d * radius;
    let normal =
        std::array::from_fn(|i| std::array::from_fn(|j| f64::from(normal[i.min(j)][i.max(j)])));
    (normal, rhs.map(f64::from))
}

/// The solution of `N` linear equations, `matrix` times it being `rhs`, by
/// Gaussian elimination, or nothing when they have none.
pub(super) fn solve<const N: usize>(
    mut matrix: [[f64; N]; N],
    mut rhs: [f64; N],
) -> Option<[f64; N]> {
    for column in 0..N {
        let pivot = (column..N).max_by(|a, b| {
            matrix[*a][column]
                .abs()
                .total_cmp(&matrix[*b][column].abs())
        })?;
        if matrix[pivot][column].abs() < 1e-9 {
            return None;
        }
        matrix.swap(column, pivot);
        rhs.swap(column, pivot);
        for row in column + 1..N {
            let factor = matrix[row][column] / matrix[column][column];
            for k in column..N {
                matrix[row][k] -= factor * matrix[column][k];
            }
            rhs[row] -= factor * rhs[column];
        }
    }
    let mut solution = [0.0; N];
    for row in (0..N).rev() {
        let known: f64 = (row + 1..N).map(|k| matrix[row][k] * solution[k]).sum();
        solution[row] = (rhs[row] - known) / matrix[row][row];
    }
    Some(solution)
}
