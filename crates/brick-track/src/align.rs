//! Lining a patch up with the picture where it was found, to a small
//! fraction of a pixel, and by how much it turned and grew (AT35).

use super::Gray;
use super::patch::Patch;

/// The most steps taken, and how small one is, in pixels, when it is lined
/// up.
const STEPS: usize = 12;
const SETTLED: f32 = 3e-3;

/// How many steps a patch is given to come within `CLOSE` as alike as it is
/// somewhere else before it is given up on: most of the way is made in the
/// first few.
const TRIED: usize = 3;
const CLOSE: f32 = 0.1;

/// How far, in pixels, from where it was found a patch may be moved, how far
/// it may be turned, in degrees, and grown or shrunk. Farther, the steps
/// went astray.
const MAX_SHIFT: f32 = 2.0;
const MAX_TURN: f32 = 25.0;
const MAX_GROWTH: f32 = 1.3;

/// How far a patch is taken to turn or grow, at its edge and as a share of
/// its radius, where the picture tells little of it, and the noise, in
/// shades of gray, that is weighed against.
const LIKELY_TURN: f32 = 0.15;
const NOISE: f32 = 1.0;

/// How far, in shades of gray, at least, the picture may be from the patch
/// at a pixel before that pixel counts for much less, as something in front
/// of the object rather than noise.
const MIN_ODD: f32 = 6.0;

/// How much more the middle of a patch, where the point is, counts than its
/// edge, where what is behind the object may be: `e` to this.
const CENTERED: f32 = 0.7;

/// The least share of the patch that must be inside the frame.
const MIN_INSIDE: f32 = 0.7;

/// How a patch lines up with the picture: how far its center is from the
/// pixel it was found at, how far the picture turned and grew, as the
/// complex number that does so, and how alike they are then, from -1 to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Aligned {
    pub shift: [f32; 2],
    pub turned: [f32; 2],
    pub score: f32,
}

impl Aligned {
    pub fn turn(&self) -> f32 {
        self.turned[1].atan2(self.turned[0]).to_degrees()
    }

    pub fn growth(&self) -> f32 {
        self.turned[0].hypot(self.turned[1])
    }
}

/// The pixels of a patch inside its border, as lining it up needs them, each
/// part of them in a row of its own, which is quicker to add up.
#[derive(Default)]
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
        let mut pixels = Pixels::default();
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
    /// Looks at `gray` where the center of the patch is at `center`, turned
    /// and grown by `turned`.
    fn look(&mut self, pixels: &Pixels, gray: &Gray, center: [f32; 2], [a, b]: [f32; 2]) {
        self.shade.clear();
        self.counts.clear();
        let from = pixels.from[0].iter().zip(&pixels.from[1]);
        for ((dx, dy), counts) in from.zip(&pixels.counts) {
            let (x, y) = (center[0] + a * dx - b * dy, center[1] + b * dx + a * dy);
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

/// Lines `patch` up with `gray` around the pixel (`x`, `y`): Gauss-Newton steps on the difference between
/// the patch and the picture under it, allowing for the picture having
/// moved, turned, and grown, and turned lighter or darker or of more or less
/// contrast. Pixels far off, as where something is in front of the object,
/// count for little. Unlike the best of the places a pixel apart, it does
/// not lean toward whole pixels, so a point that creeps a fraction of a
/// pixel at each frame does not drift. Where the steps lead nowhere it is
/// left at that pixel, and where it stays much less alike than `rival`, how
/// alike it is somewhere else, wherever they got to. Nothing where the
/// picture there is nothing like it.
pub(super) fn align(patch: &Patch, gray: &Gray, (x, y): (i32, i32), rival: f32) -> Option<Aligned> {
    let pixels = patch.pixels();
    let radius = patch.radius as f32;
    let mut found = Aligned {
        shift: [0.0, 0.0],
        turned: [1.0, 0.0],
        score: 0.0,
    };
    // How it is at the start, for when the steps lead nowhere better.
    let mut first: Option<Aligned> = None;
    let mut under = Under::default();
    for step in 0..=STEPS {
        let center = [x as f32 + found.shift[0], y as f32 + found.shift[1]];
        under.look(pixels, gray, center, found.turned);
        let Some(fit) = Fit::of(pixels, &under) else {
            return first;
        };
        found.score = fit.score;
        let first = *first.get_or_insert(found);
        if step == STEPS || (step >= TRIED && found.score < rival - CLOSE) {
            break;
        }
        // Where the picture is far from the patch once lighter or darker, by
        // how far it is on the whole.
        let odd = (2.5 * fit.miss).max(MIN_ODD);
        let (normal, rhs) = equations(pixels, &under, &fit, found.turned, radius, odd);
        let Some(change) = solve(normal, rhs) else {
            return Some(first);
        };
        found.shift[0] += change[0] as f32;
        found.shift[1] += change[1] as f32;
        // Turning and growing are worked out as how far the edge moves.
        found.turned[0] += change[2] as f32 / radius;
        found.turned[1] += change[3] as f32 / radius;
        let growth = found.growth();
        if found.shift[0].abs() > MAX_SHIFT
            || found.shift[1].abs() > MAX_SHIFT
            || found.turn().abs() > MAX_TURN
            || !(1.0 / MAX_GROWTH..=MAX_GROWTH).contains(&growth)
        {
            return Some(first);
        }
        if change[..4].iter().all(|c| c.abs() < f64::from(SETTLED)) {
            break;
        }
    }
    first
        .filter(|first| first.score > found.score)
        .or(Some(found))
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
    fn of(pixels: &Pixels, under: &Under) -> Option<Fit> {
        let weighed =
            |of: &[f32]| -> Vec<f32> { of.iter().zip(&under.counts).map(|(v, c)| v * c).collect() };
        let (patch, picture) = (weighed(&pixels.shade), weighed(&under.shade));
        let n: f32 = under.counts.iter().sum();
        if n < MIN_INSIDE * pixels.counts.iter().sum::<f32>() {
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
        Some(Fit {
            gain,
            offset: v / n - gain * t / n,
            miss: ((vv - tv * gain).max(0.0) / n).sqrt(),
            score: (tv / (tt * vv).sqrt()).min(1.0),
        })
    }
}

/// The equations for the next step: how far to move, across and down, how
/// far the edge of the patch, `radius` from its center, grows and turns, and
/// how much more gain and offset.
fn equations(
    pixels: &Pixels,
    under: &Under,
    fit: &Fit,
    [a, b]: [f32; 2],
    radius: f32,
    odd: f32,
) -> ([[f64; 6]; 6], [f64; 6]) {
    let count = pixels.shade.len();
    // How steep the picture is where the patch is as steep as it is: turned
    // with it, and less where it grew.
    let scale = fit.gain / (a * a + b * b);
    let (a_steep, b_steep) = (scale * a, scale * b);
    let mut columns: [Vec<f32>; 6] = std::array::from_fn(|_| vec![0.0; count]);
    let mut counts = vec![0.0f32; count];
    let mut miss = vec![0.0f32; count];
    let [across, down, grow, turn, gain, offset] = &mut columns;
    offset.fill(-1.0);
    for i in 0..count {
        let (sx, sy) = (pixels.steep[0][i], pixels.steep[1][i]);
        across[i] = a_steep * sx - b_steep * sy;
        down[i] = b_steep * sx + a_steep * sy;
    }
    for i in 0..count {
        let (dx, dy) = (pixels.from[0][i] / radius, pixels.from[1][i] / radius);
        grow[i] = across[i] * dx + down[i] * dy;
        turn[i] = down[i] * dx - across[i] * dy;
        gain[i] = -pixels.shade[i];
    }
    for i in 0..count {
        miss[i] = under.shade[i] - (fit.gain * pixels.shade[i] + fit.offset);
        let off = miss[i] / odd;
        counts[i] = under.counts[i] / (1.0 + off * off);
    }
    let total: f32 = counts.iter().sum();
    let mut normal = [[0.0f32; 6]; 6];
    let mut rhs = [0.0f32; 6];
    let mut weighed = vec![0.0f32; count];
    for i in 0..6 {
        for ((weighed, column), counts) in weighed.iter_mut().zip(&columns[i]).zip(&counts) {
            *weighed = column * counts;
        }
        rhs[i] = -dot(&weighed, &miss);
        for j in i..6 {
            normal[i][j] = dot(&weighed, &columns[j]);
        }
    }
    // Where the picture tells little of turning and growing, not at all is
    // likeliest.
    let doubt = total * (NOISE / (LIKELY_TURN * radius)).powi(2);
    normal[2][2] += doubt;
    normal[3][3] += doubt;
    rhs[2] -= doubt * (a - 1.0) * radius;
    rhs[3] -= doubt * b * radius;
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
