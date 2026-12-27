//! Following a point by how the whole surface around it moved, for one that
//! cannot be told by its own patch: a plain place on a road or a tabletop,
//! or one that stretched as the camera came nearer.
//!
//! A grid of small patches around the point is matched all at once. Each
//! patch keeps several motions it may have made, with slopes so the motion
//! can differ from place to place on a tilted surface. Patches beside each
//! other then tell each other what they make of every motion, over and
//! over (belief propagation), so a patch that fits several places goes with
//! those around it that fit one, while a jump in the motion, as at the edge
//! of an object, costs only so much. Between rounds each patch also tries
//! the motions its neighbors believe in, carried on to where it is, the
//! motion the patches around it make together, and those of the larger
//! surfaces of the picture (`Scene`), each lined up by the picture.
//!
//! Where to look comes first from the smallest copies, each patch on its
//! own. A few patches spread out are enough most times. Where they are not
//! sure, more of them closer together are tried (`GRIDS`).
//!
//! The point goes with the motion its own patch and the rest agree on
//! most. How much better that is than any other place, and whether the
//! same from there leads back, say how sure it is.

use super::scene::Scene;
use super::{Evidence, Found, Gray, Pyramid, Turned, align};

/// How many patches a grid has on each side of the point, and how far apart
/// they are, in pixels of the half-size copy: a few first, and where those
/// are not sure, more of them closer together.
const GRIDS: [(i32, i32); 2] = [(2, 5), (3, 3)];

/// How many pixels a patch has: those looked for in the quarter-size copy,
/// and those compared in each larger copy.
const COARSE: usize = 5 * 5;
const FINE: usize = 7 * 7;

/// How many pixels a patch of `N` has on each side.
const fn side(n: usize) -> usize {
    n.isqrt()
}

/// How far each patch is looked for around where the point is expected, in
/// pixels of the half-size copy, when it may have gone anywhere, and when
/// it was followed there already (`anchor`).
const REACH: i32 = 48;
const ANCHOR_REACH: i32 = 10;

/// How far a patch on its own is looked for around where one near it went.
/// It goes with that one if it costs no more than `ALONG_COST`, and that is
/// good enough not to try others if no more than `CLEAR_COST`.
const ALONG_REACH: i32 = 24;
const ALONG_COST: f32 = 0.15;
const CLEAR_COST: f32 = 0.05;

/// Two motions of patches near one on its own that are this near each other,
/// in half-size pixels, are tried as one.
const ALONG_SAME: f32 = 0.5;

/// How many of the places a patch on its own looks most alike are looked at
/// closer.
const ALONE_PLACES: usize = 4;

/// Patches are looked for as they are and as much larger as this, for a
/// surface coming nearer.
const NEARER: f32 = 1.4;

/// How many of the places a patch looks most alike are kept to begin with,
/// and how alike they must be.
const PLACES: usize = 12;
const MIN_ALIKE: f32 = 0.2;

/// Shades of gray, at each pixel, that count as noise, so a plain patch is
/// about as alike everywhere instead of most like some speck.
const NOISE: f32 = 2.0;

/// What each shade of gray a patch is lighter or darker costs, up to a
/// limit, and what a difference in contrast does.
const LIGHT_COST: f32 = 0.002;
const MAX_LIGHT_COST: f32 = 0.4;
const CONTRAST_COST: f32 = 0.2;

/// The most a place may cost for looking unlike the patch, as the patch may
/// be covered up there.
const MAX_COST: f32 = 0.6;

/// How much the detail copy counts beside the full copy.
const DETAIL_SHARE: f32 = 0.4;

/// What a motion costs for slopes.
const SLOPE_COST: f32 = 0.005;

/// What each pixel costs by which the motions of two patches beside each
/// other disagree, up to a number of them, at first, when no slopes are
/// known yet and a pixel is let go, and then.
const FIRST_BOND: f32 = 0.03;
const FIRST_SLACK: f32 = 1.0;
const BOND: f32 = 0.04;
const MAX_JUMP: f32 = 4.0;

/// Patches of different shades are less surely on one surface: how many
/// shades apart they count `e` times less, and what is left at least.
const SHADES_APART: f32 = 20.0;
const LEAST_BOND: f32 = 0.25;

/// How often new motions are tried, how often patches tell each other what
/// they make of them each time, and how many each keeps in between.
const ROUNDS: usize = 3;
const TELLINGS: usize = 2;
const KEPT: usize = 2;

/// The steepest slope a motion fitted to the patches around may have, and
/// how many of them must agree on it.
const MAX_SLOPE: f32 = 0.7;
const MIN_FITTED: usize = 5;

/// How far lining a patch up may move it.
const MAX_SHIFT: f32 = 2.0;

/// Motions nearer each other than this are the same, in pixels and slopes,
/// and places farther apart than this are not the same place.
const SAME_PLACE: f32 = 0.15;
const SAME_SLOPE: f32 = 0.04;
const ELSEWHERE: f32 = 2.0;

/// The eight patches beside one, those ahead in reading order first, each
/// opposite the one four on.
const BESIDE: [(i32, i32); 8] = [
    (1, 0),
    (0, 1),
    (1, 1),
    (-1, 1),
    (-1, 0),
    (0, -1),
    (-1, -1),
    (1, -1),
];

/// How a small place moved, in half-size pixels: `by`, across and down, and
/// how much more of each for every pixel across and down.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Motion {
    pub by: [f32; 2],
    /// Across for each pixel across and down, then down for each.
    pub slopes: [f32; 4],
}

impl Motion {
    /// The motion `dx`, `dy` pixels away.
    fn at(&self, dx: f32, dy: f32) -> [f32; 2] {
        let [a, b, c, d] = self.slopes;
        [self.by[0] + a * dx + b * dy, self.by[1] + c * dx + d * dy]
    }

    fn carried(&self, dx: f32, dy: f32) -> Motion {
        Motion {
            by: self.at(dx, dy),
            slopes: self.slopes,
        }
    }

    fn same(&self, other: &Motion) -> bool {
        let apart =
            |a: &[f32], b: &[f32], most: f32| a.iter().zip(b).all(|(a, b)| (a - b).abs() < most);
        apart(&self.by, &other.by, SAME_PLACE) && apart(&self.slopes, &other.slopes, SAME_SLOPE)
    }

    fn apart(&self, other: &Motion) -> f32 {
        (self.by[0] - other.by[0]).hypot(self.by[1] - other.by[1])
    }

    /// The part of the slopes that turns and grows the picture.
    fn turned(&self) -> Turned {
        let [a, b, c, d] = self.slopes;
        let (along, across) = (1.0 + f32::midpoint(a, d), (c - b) / 2.0);
        Turned {
            turn: across.atan2(along).to_degrees(),
            growth: along.hypot(across),
        }
    }
}

/// The copies of a frame a patch is taken from: how many of its pixels each
/// half-size pixel spans.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Copy {
    Half = 1,
    Full = 2,
    Detail = 4,
}

const COPIES: [Copy; 3] = [Copy::Half, Copy::Full, Copy::Detail];

impl Copy {
    fn of(self, pyramid: &Pyramid) -> Option<&Gray> {
        match self {
            Copy::Half => pyramid.levels.get(1),
            Copy::Full => pyramid.levels.first(),
            Copy::Detail => pyramid.detail.as_ref(),
        }
    }

    /// Where a place in half-size pixels is in this copy. Pixels are
    /// counted by their centers.
    fn place(self, at: [f32; 2]) -> [f32; 2] {
        let times = f32::from(self as u8);
        at.map(|v| (v + 0.5) * times - 0.5)
    }
}

/// The picture under a patch.
#[derive(Clone)]
struct Shades<const N: usize> {
    /// Less their average.
    values: [f32; N],
    mean: f32,
    /// The square root of the sum of the squares of `values`, with the
    /// noise.
    strength: f32,
}

/// Parts of a pixel a place is rounded to.
const PARTS: i32 = 1 << 12;

/// The sum of the products of two patches, several at once.
fn dot<const N: usize>(a: &[f32; N], b: &[f32; N]) -> f32 {
    let (a, a_rest) = a.as_chunks::<8>();
    let (b, b_rest) = b.as_chunks::<8>();
    let mut lanes = [0.0f32; 8];
    for (a, b) in a.iter().zip(b) {
        for i in 0..8 {
            lanes[i] += a[i] * b[i];
        }
    }
    let rest: f32 = a_rest.iter().zip(b_rest).map(|(a, b)| a * b).sum();
    lanes.iter().sum::<f32>() + rest
}

/// What `NOISE` adds up to under a patch of `n` pixels.
const fn noise_squares(n: usize) -> f32 {
    NOISE * NOISE * n as f32
}

impl<const N: usize> Shades<N> {
    /// Around `at` in `gray`'s pixels, each pixel of the patch `steps` from
    /// the next, across and down for one across and then for one down.
    /// Nothing where it reaches outside.
    fn take(gray: &Gray, at: [f32; 2], steps: [f32; 4]) -> Option<Shades<N>> {
        let side = side(N);
        let [a, b, c, d] = steps;
        let r = (side / 2) as f32;
        // A little to spare for rounding.
        let (ex, ey) = (
            r * (a.abs() + b.abs()) + 0.01,
            r * (c.abs() + d.abs()) + 0.01,
        );
        let inside = at[0] - ex >= 0.0
            && at[1] - ey >= 0.0
            && at[0] + ex < gray.width as f32 - 1.0
            && at[1] + ey < gray.height as f32 - 1.0;
        if !inside {
            return None;
        }
        // In fractions of a pixel, as whole numbers are quick to split.
        let part = |v: f32| (v * PARTS as f32) as i32;
        let start = [part(at[0] - r * (a + b)), part(at[1] - r * (c + d))];
        let [a, b, c, d] = steps.map(part);
        let share = |v: i32| (v % PARTS) as f32 * (1.0 / PARTS as f32);
        let mut values = [0.0; N];
        if [a, b, c, d] == [PARTS, 0, 0, PARTS] {
            // Each pixel is as far between the four around it.
            let first = (start[1] / PARTS) as usize * gray.width + (start[0] / PARTS) as usize;
            let [fx, fy] = start.map(share);
            let mut rows = gray.pixels[first..].chunks(gray.width).map(|pixels| {
                let mut row = [0.0; N];
                for (v, two) in row[..side].iter_mut().zip(pixels.array_windows::<2>()) {
                    *v = two[0] + (two[1] - two[0]) * fx;
                }
                row
            });
            let mut above = rows.next()?;
            for (values, below) in values.chunks_exact_mut(side).zip(rows) {
                for ((value, above), below) in values.iter_mut().zip(&above).zip(&below) {
                    *value = above + (below - above) * fy;
                }
                above = below;
            }
            return Some(Shades::new(values));
        }
        // Each step for all the pixels at once, which is quicker.
        let (mut xs, mut ys) = ([0; N], [0; N]);
        let rows = xs.chunks_exact_mut(side).zip(ys.chunks_exact_mut(side));
        for (j, (xs, ys)) in (0i32..).zip(rows) {
            for (i, (x, y)) in (0i32..).zip(xs.iter_mut().zip(ys)) {
                *x = start[0] + b * j + a * i;
                *y = start[1] + d * j + c * i;
            }
        }
        let mut around = [[0.0; N]; 4];
        for k in 0..N {
            let at = (ys[k] / PARTS) as usize * gray.width + (xs[k] / PARTS) as usize;
            let above = &gray.pixels[at..at + gray.width + 2];
            let below = &above[gray.width..];
            around[0][k] = above[0];
            around[1][k] = above[1];
            around[2][k] = below[0];
            around[3][k] = below[1];
        }
        let [p, q, r, s] = &around;
        for k in 0..N {
            let (fx, fy) = (share(xs[k]), share(ys[k]));
            let (p, q, r, s) = (p[k], q[k], r[k], s[k]);
            let above = p + (q - p) * fx;
            let below = r + (s - r) * fx;
            values[k] = above + (below - above) * fy;
        }
        Some(Shades::new(values))
    }

    fn new(mut values: [f32; N]) -> Shades<N> {
        let mean = values.iter().sum::<f32>() / N as f32;
        for value in &mut values {
            *value -= mean;
        }
        let squares = noise_squares(N) + dot(&values, &values);
        Shades {
            values,
            mean,
            strength: squares.sqrt(),
        }
    }

    /// How alike two patches are, given the sum of the products of their
    /// pixels, up to 1 for the same.
    fn alike(&self, products: f32, mean: f32, strength: f32) -> f32 {
        let light = (self.mean - mean).abs() * LIGHT_COST;
        let light = if light < MAX_LIGHT_COST {
            light
        } else {
            MAX_LIGHT_COST
        };
        let contrast = (self.strength - strength).abs() / (self.strength + strength);
        (products + noise_squares(N)) / (self.strength * strength)
            - light
            - CONTRAST_COST * contrast
    }

    fn cost(&self, under: &Shades<N>) -> f32 {
        let products = dot(&self.values, &under.values);
        1.0 - self.alike(products, under.mean, under.strength)
    }

    /// How far to move `under` to line it up with this patch, in its own
    /// pixels, by one step of the Lucas-Kanade method.
    fn shift(&self, under: &Shades<N>) -> [f32; 2] {
        let side = side(N);
        let gain = (under.strength / self.strength).clamp(0.7, 1.4);
        let v = &under.values;
        // How steep the picture is, across and down, and how far off, where
        // there are pixels on every side.
        let (mut gx, mut gy, mut miss) = ([0.0; N], [0.0; N], [0.0; N]);
        let inner = side..N - side;
        let sides = v[side - 1..].iter().zip(&v[side + 1..]);
        for (g, (left, right)) in gx[inner.clone()].iter_mut().zip(sides) {
            *g = (right - left) / 2.0;
        }
        for (g, (above, below)) in gy[inner.clone()]
            .iter_mut()
            .zip(v.iter().zip(&v[2 * side..]))
        {
            *g = (below - above) / 2.0;
        }
        for ((miss, own), v) in miss.iter_mut().zip(&self.values).zip(v) {
            *miss = gain * own - v;
        }
        for row in inner.step_by(side) {
            for k in [row, row + side - 1] {
                gx[k] = 0.0;
                gy[k] = 0.0;
            }
        }
        let (mut xx, mut yy, xy) = (dot(&gx, &gx), dot(&gy, &gy), dot(&gx, &gy));
        let (bx, by) = (dot(&gx, &miss), dot(&gy, &miss));
        // Where the picture is plain, stay.
        let doubt = ((side - 2) * (side - 2)) as f32 * NOISE * NOISE;
        xx += doubt;
        yy += doubt;
        let det = xx * yy - xy * xy;
        [(yy * bx - xy * by) / det, (xx * by - xy * bx) / det].map(|v| v.clamp(-0.7, 0.7))
    }
}

/// One patch of the grid, or on its own.
struct Spot {
    x: i32,
    y: i32,
    /// In each of `COPIES`, where it is inside.
    shades: [Option<Shades<FINE>>; COPIES.len()],
    options: Vec<Choice>,
    /// Motions suggested before, and what became of each lined up, as most
    /// are suggested again.
    tried: Vec<(Motion, Choice)>,
    /// For each option, what the patches beside this one make of it.
    told: [Vec<f32>; BESIDE.len()],
}

/// A motion a patch may have made, what it costs for how the picture looks
/// there, and that with what the others make of it.
#[derive(Debug, Clone, Copy)]
struct Choice {
    motion: Motion,
    cost: f32,
    total: f32,
    /// Found by whole pixels of the quarter-size copy, and not lined up yet.
    rough: bool,
}

impl Choice {
    fn new(motion: Motion, cost: f32) -> Choice {
        Choice {
            motion,
            cost,
            total: cost,
            rough: false,
        }
    }
}

impl Spot {
    fn new(from: &Pyramid, x: i32, y: i32) -> Spot {
        let at = [x as f32, y as f32];
        Spot {
            x,
            y,
            shades: COPIES
                .map(|copy| Shades::take(copy.of(from)?, copy.place(at), [1.0, 0.0, 0.0, 1.0])),
            options: Vec::new(),
            tried: Vec::new(),
            told: Default::default(),
        }
    }

    /// The picture where `motion` takes this patch, in one of `COPIES`.
    fn under(&self, copy: Copy, motion: &Motion, to: &Pyramid) -> Option<Shades<FINE>> {
        let at = [self.x as f32 + motion.by[0], self.y as f32 + motion.by[1]];
        let [a, b, c, d] = motion.slopes;
        Shades::take(copy.of(to)?, copy.place(at), [1.0 + a, b, c, 1.0 + d])
    }

    fn cost(&self, motion: &Motion, to: &Pyramid) -> f32 {
        let unlike = |copy: usize| {
            self.shades[copy].as_ref().map(|shades| {
                self.under(COPIES[copy], motion, to)
                    .map_or(MAX_COST, |under| shades.cost(&under).min(MAX_COST))
            })
        };
        let full = unlike(1).unwrap_or(MAX_COST);
        let unlike = unlike(2).map_or(full, |detail| {
            full * (1.0 - DETAIL_SHARE) + detail * DETAIL_SHARE
        });
        let steep: f32 = motion.slopes.iter().map(|s| s.abs()).sum();
        unlike + SLOPE_COST * steep
    }

    /// `motion` moved so the patch lines up with the picture there, in
    /// each copy in turn, or as it is where that takes it too far.
    fn line_up(&self, motion: Motion, to: &Pyramid) -> Motion {
        let mut next = motion;
        for copy in [0, 0, 1, 2] {
            if let Some(shades) = &self.shades[copy]
                && let Some(under) = self.under(COPIES[copy], &next, to)
            {
                let shift = shades.shift(&under);
                let times = f32::from(COPIES[copy] as u8);
                next.by[0] += shift[0] / times;
                next.by[1] += shift[1] / times;
            }
        }
        if next.apart(&motion) > MAX_SHIFT {
            motion
        } else {
            next
        }
    }

    /// `motion` lined up, with what it costs there.
    fn try_out(&self, motion: Motion, to: &Pyramid) -> Choice {
        let motion = self.line_up(motion, to);
        Choice::new(motion, self.cost(&motion, to))
    }

    /// The options most believed in, the most first.
    fn believed(&self) -> Vec<Choice> {
        let mut options = self.options.clone();
        options.sort_by(|a, b| a.total.total_cmp(&b.total));
        options
    }
}

/// How a patch on its own moved, what that costs, and how much more the best
/// place anywhere else does.
pub(super) struct Alone {
    pub motion: Motion,
    pub cost: f32,
    pub lead: f32,
}

/// Looks for patches of one frame in another.
pub(super) struct Finder<'a> {
    from: &'a Pyramid,
    to: &'a Pyramid,
    /// For a patch around each pixel of the quarter-size copy of `to`, its
    /// average and `Shades::strength`. Nothing near the edge.
    means: Vec<f32>,
    strengths: Vec<f32>,
    /// Kept from one search to the next so it is not made anew.
    scores: Vec<f32>,
}

impl<'a> Finder<'a> {
    /// Nothing for frames too small for a patch.
    pub fn new(from: &'a Pyramid, to: &'a Pyramid) -> Option<Finder<'a>> {
        let gray = &to.levels[2];
        let side = side(COARSE);
        let (width, height) = (gray.width, gray.height);
        if width < side || height < side {
            return None;
        }
        let mut finder = Finder {
            from,
            to,
            means: vec![0.0; width * height],
            strengths: vec![1.0; width * height],
            scores: Vec::new(),
        };
        // Sums kept up as the patch moves on, less a middling gray, so they
        // stay small and exact.
        let mut columns = vec![(0.0f64, 0.0f64); width];
        let add = |columns: &mut [(f64, f64)], y: usize, sign: f64| {
            let row = &gray.pixels[y * width..(y + 1) * width];
            for (sum, v) in columns.iter_mut().zip(row) {
                let v = f64::from(*v) - 128.0;
                sum.0 += sign * v;
                sum.1 += sign * v * v;
            }
        };
        for y in 0..side - 1 {
            add(&mut columns, y, 1.0);
        }
        for top in 0..=height - side {
            add(&mut columns, top + side - 1, 1.0);
            let start = (top + side / 2) * width + side / 2;
            for (left, under) in columns.windows(side).enumerate() {
                let (sum, squares) = under
                    .iter()
                    .fold((0.0, 0.0), |sums, c| (sums.0 + c.0, sums.1 + c.1));
                let mean = sum / COARSE as f64;
                let squares = (squares - sum * mean).max(0.0) + f64::from(noise_squares(COARSE));
                finder.means[start + left] = (mean + 128.0) as f32;
                finder.strengths[start + left] = squares.sqrt() as f32;
            }
            add(&mut columns, top, -1.0);
        }
        Some(finder)
    }

    /// The best match of the patch at (`x`, `y`) on its own. `along` is how
    /// patches near it went, the nearest first, and how much more the best
    /// anywhere else cost each. Where it goes with one of them it is not
    /// looked for further.
    pub fn alone(&mut self, x: i32, y: i32, along: &[(Motion, f32)]) -> Option<Alone> {
        let spot = Spot::new(self.from, x, y);
        let mut same: Option<Alone> = None;
        for (i, (motion, lead)) in along.iter().enumerate() {
            let known = |(other, _): &(Motion, f32)| other.apart(motion) < ALONG_SAME;
            if along[..i].iter().any(known) {
                continue;
            }
            let Choice { motion, cost, .. } = spot.try_out(*motion, self.to);
            if cost <= ALONG_COST && same.as_ref().is_none_or(|same| cost < same.cost) {
                let lead = *lead;
                same = Some(Alone { motion, cost, lead });
                if cost <= CLEAR_COST {
                    break;
                }
            }
        }
        if same.is_some() {
            return same;
        }
        let (near, reach) = along.first().map_or(([0, 0], REACH), |(motion, _)| {
            (motion.by.map(|v| v.round() as i32), ALONG_REACH)
        });
        let mut places = self.places(&spot, near, reach, &[1.0]);
        places.truncate(ALONE_PLACES);
        for place in &mut places {
            *place = spot.try_out(place.motion, self.to);
        }
        places.sort_by(|a, b| a.cost.total_cmp(&b.cost));
        let best = places.first()?;
        let rival = places
            .iter()
            .find(|p| p.motion.apart(&best.motion) > ELSEWHERE);
        Some(Alone {
            motion: best.motion,
            cost: best.cost,
            lead: rival.map_or(1.0, |rival| rival.cost - best.cost),
        })
    }

    /// The places the patch of `spot` looks most alike, at each of `sizes`,
    /// the most alike of each first, within `reach` of where `near` would
    /// move it. Found by whole pixels of the quarter-size copy.
    fn places(&mut self, spot: &Spot, near: [i32; 2], reach: i32, sizes: &[f32]) -> Vec<Choice> {
        let gray = &self.to.levels[2];
        // Pixels are counted by their centers.
        let quarter = |v: i32| (v as f32 - 0.5) / 2.0;
        let at = [quarter(spot.x), quarter(spot.y)];
        let (x, y) = (
            quarter(spot.x + near[0]).round() as i32,
            quarter(spot.y + near[1]).round() as i32,
        );
        let (reach, radius) = (reach / 2, side(COARSE) as i32 / 2);
        let (left, right) = (
            (x - reach).max(radius),
            (x + reach).min(gray.width as i32 - 1 - radius),
        );
        let (top, bottom) = (
            (y - reach).max(radius),
            (y + reach).min(gray.height as i32 - 1 - radius),
        );
        if right < left || bottom < top {
            return Vec::new();
        }
        let (across, down) = ((right - left + 1) as usize, (bottom - top + 1) as usize);
        let mut places = Vec::with_capacity(sizes.len() * PLACES);
        for &size in sizes {
            let shades = if size == 1.0 {
                Shades::take(&self.from.levels[2], at, [1.0, 0.0, 0.0, 1.0])
            } else {
                // Made larger from the half-size copy, which has the detail to.
                let step = 2.0 / size;
                let at = [spot.x as f32, spot.y as f32];
                Shades::take(&self.from.levels[1], at, [step, 0.0, 0.0, step])
            };
            let Some(shades) = shades else {
                continue;
            };
            self.compare(&shades, (left, top), (across, down));
            for (place, score) in peaks(&self.scores, across, down) {
                let motion = Motion {
                    by: [
                        (left as f32 - at[0] + place[0]) * 2.0,
                        (top as f32 - at[1] + place[1]) * 2.0,
                    ],
                    slopes: [size - 1.0, 0.0, 0.0, size - 1.0],
                };
                places.push(Choice {
                    rough: true,
                    ..Choice::new(motion, (1.0 - score).min(MAX_COST))
                });
            }
        }
        places
    }

    /// How alike a patch is to the picture at each of `across` by `down`
    /// places from (`left`, `top`) on, into `scores`.
    fn compare(
        &mut self,
        shades: &Shades<COARSE>,
        (left, top): (i32, i32),
        (across, down): (usize, usize),
    ) {
        let gray = &self.to.levels[2];
        let side = side(COARSE);
        self.scores.clear();
        self.scores.resize(across * down, 0.0);
        for (j, scores) in self.scores.chunks_exact_mut(across).enumerate() {
            let y = top as usize + j;
            let start = (y - side / 2) * gray.width + left as usize - side / 2;
            products(&shades.values, &gray.pixels[start..], gray.width, scores);
            let start = y * gray.width + left as usize;
            let under = self.means[start..start + across]
                .iter()
                .zip(&self.strengths[start..start + across]);
            for (score, (mean, strength)) in scores.iter_mut().zip(under) {
                *score = shades.alike(*score, *mean, *strength);
            }
        }
    }
}

/// How many places beside each other a patch is compared at together.
const TOGETHER: usize = 16;

/// The sum of the products of a patch and the picture under it, for as many
/// places as `sums`, each a pixel on from the one before, from the first of
/// `pixels`, in rows of `width`, on.
fn products<const N: usize>(values: &[f32; N], pixels: &[f32], width: usize, sums: &mut [f32]) {
    let side = side(N);
    let taps = values.chunks_exact(side);
    if sums.len() < TOGETHER {
        for (at, sum) in sums.iter_mut().enumerate() {
            *sum = 0.0;
            for (taps, row) in taps.clone().zip(pixels.chunks(width)) {
                *sum += taps.iter().zip(&row[at..]).map(|(t, v)| t * v).sum::<f32>();
            }
        }
        return;
    }
    // The last few overlap those before.
    let last = sums.len() - TOGETHER;
    for at in (0..last).step_by(TOGETHER).chain([last]) {
        let mut lanes = [0.0f32; TOGETHER];
        for (taps, row) in taps.clone().zip(pixels.chunks(width)) {
            for (tap, under) in taps.iter().zip(row[at..].array_windows::<TOGETHER>()) {
                for (lane, v) in lanes.iter_mut().zip(under) {
                    *lane += tap * v;
                }
            }
        }
        sums[at..at + TOGETHER].copy_from_slice(&lanes);
    }
}

/// The best of the places alike enough and more so than those beside them,
/// between pixels, the most alike first.
fn peaks(scores: &[f32], across: usize, down: usize) -> Vec<([f32; 2], f32)> {
    let mut tops: Vec<(f32, usize)> = Vec::with_capacity(4 * PLACES);
    let mut least = MIN_ALIKE;
    let best = |tops: &mut Vec<(f32, usize)>| {
        tops.sort_by(|a, b| b.0.total_cmp(&a.0));
        tops.truncate(PLACES);
    };
    for (j, row) in scores.chunks_exact(across).enumerate() {
        for (i, &score) in row.iter().enumerate() {
            // Most are not above the one before or after.
            if score < least
                || (i > 0 && row[i - 1] > score)
                || row.get(i + 1).is_some_and(|next| *next > score)
            {
                continue;
            }
            let top = [j.wrapping_sub(1), j + 1].iter().all(|j| {
                *j >= down
                    || scores[j * across + i.saturating_sub(1)..j * across + (i + 2).min(across)]
                        .iter()
                        .all(|other| *other <= score)
            });
            if top {
                tops.push((score, j * across + i));
                if tops.len() == 4 * PLACES {
                    best(&mut tops);
                    least = tops[PLACES - 1].0;
                }
            }
        }
    }
    best(&mut tops);
    // The top of the curve through each and the two beside it.
    let between = |at: usize, size: usize, index: usize, step: usize| {
        if at == 0 || at + 1 == size {
            return at as f32;
        }
        let (before, after) = (scores[index - step], scores[index + step]);
        let bend = before - 2.0 * scores[index] + after;
        let off = if bend < -1e-6 {
            (0.5 * (before - after) / bend).clamp(-0.5, 0.5)
        } else {
            0.0
        };
        at as f32 + off
    };
    tops.into_iter()
        .map(|(score, index)| {
            let x = between(index % across, across, index, 1);
            let y = between(index / across, down, index, across);
            ([x, y], score)
        })
        .collect()
}

/// The patches around a point, row by row. Nothing where one is outside.
struct Grid {
    /// How many there are across, and how far apart they are, in pixels of
    /// the half-size copy.
    across: i32,
    spacing: i32,
    spots: Vec<Option<Spot>>,
}

impl Grid {
    fn beside(&self, k: usize, (dx, dy): (i32, i32)) -> Option<(usize, &Spot)> {
        let (i, j) = (k as i32 % self.across + dx, k as i32 / self.across + dy);
        if !(0..self.across).contains(&i) || !(0..self.across).contains(&j) {
            return None;
        }
        let q = (j * self.across + i) as usize;
        Some((q, self.spots[q].as_ref()?))
    }

    /// Every patch tells those beside it, in reading order and back, what
    /// it makes of each of their options: what the best of its own that
    /// goes with it costs, by all it was told by others.
    fn tell(&mut self, gray: &Gray, bond: f32, slack: f32) {
        // Several options in one, as rows of their costs and of where they
        // take this patch and the one told.
        let mut packs: Vec<[[f32; 8]; 5]> = Vec::new();
        for ahead in [true, false] {
            for k in 0..self.spots.len() {
                let k = if ahead { k } else { self.spots.len() - 1 - k };
                for direction in if ahead { 0..4 } else { 4..8 } {
                    let Some(teller) = &self.spots[k] else {
                        break;
                    };
                    let Some((q, listener)) = self.beside(k, BESIDE[direction]) else {
                        continue;
                    };
                    if teller.options.is_empty() || listener.options.is_empty() {
                        continue;
                    }
                    let shades = gray.at(teller.x, teller.y) - gray.at(listener.x, listener.y);
                    let alike = (-shades.abs() / SHADES_APART).exp();
                    let diagonal = BESIDE[direction].0 != 0 && BESIDE[direction].1 != 0;
                    let bond = bond
                        * if diagonal { 0.7 } else { 1.0 }
                        * (LEAST_BOND + (1.0 - LEAST_BOND) * alike);
                    let (dx, dy) = (
                        (listener.x - teller.x) as f32,
                        (listener.y - teller.y) as f32,
                    );
                    // Past any real option, so it is never the least.
                    packs.clear();
                    packs.resize(teller.options.len().div_ceil(8), [[1e6; 8]; 5]);
                    let mut least = f32::MAX;
                    let told = &teller.told[direction];
                    for (i, (option, told)) in teller.options.iter().zip(told).enumerate() {
                        // Not what the listener said itself.
                        let cost = option.total - told;
                        least = least.min(cost);
                        let there = option.motion.at(dx, dy);
                        let here = option.motion.by;
                        let row = [cost, here[0], here[1], there[0], there[1]];
                        for (pack, v) in packs[i / 8].iter_mut().zip(row) {
                            pack[i % 8] = v;
                        }
                    }
                    let most = least + bond * MAX_JUMP;
                    let says: Vec<f32> = listener
                        .options
                        .iter()
                        .map(|option| {
                            let there = option.motion.by;
                            let here = option.motion.at(-dx, -dy);
                            let mut best = [most; 8];
                            for [cost, hx, hy, tx, ty] in &packs {
                                for i in 0..8 {
                                    let (ax, ay) = (hx[i] - here[0], hy[i] - here[1]);
                                    let (bx, by) = (tx[i] - there[0], ty[i] - there[1]);
                                    let off = (ax * ax + ay * ay).sqrt()
                                        + (bx * bx + by * by).sqrt()
                                        - 2.0 * slack;
                                    let cost =
                                        cost[i] + bond / 2.0 * if off > 0.0 { off } else { 0.0 };
                                    best[i] = if cost < best[i] { cost } else { best[i] };
                                }
                            }
                            best.into_iter().fold(most, f32::min) - least
                        })
                        .collect();
                    if let Some(listener) = &mut self.spots[q] {
                        let told = &mut listener.told[(direction + 4) % 8];
                        for ((option, new), old) in
                            listener.options.iter_mut().zip(&says).zip(told.iter())
                        {
                            option.total += new - old;
                        }
                        *told = says;
                    }
                }
            }
        }
    }

    /// `motion` of patch `k`, with the slopes the motions the patches
    /// around it believe in make with it.
    fn fitted(&self, k: usize, motion: &Motion, believed: &[Vec<Choice>]) -> Option<Motion> {
        let mut normal = [[0.0; 3]; 3];
        let mut rhs = [[0.0; 3]; 2];
        let mut count = 0;
        for j in -2..=2 {
            for i in -2..=2 {
                let Some((q, _)) = self.beside(k, (i, j)) else {
                    continue;
                };
                let (dx, dy) = ((i * self.spacing) as f32, (j * self.spacing) as f32);
                let expected = Motion {
                    by: motion.at(dx, dy),
                    ..*motion
                };
                let nearest = if (i, j) == (0, 0) {
                    *motion
                } else {
                    let motions = believed[q].iter().map(|choice| choice.motion);
                    let Some(nearest) =
                        motions.min_by(|a, b| a.apart(&expected).total_cmp(&b.apart(&expected)))
                    else {
                        continue;
                    };
                    nearest
                };
                let miss = nearest.apart(&expected) / (0.6 + 0.4 * dx.hypot(dy));
                let weight = f64::from(1.0 - miss * miss);
                if weight <= 0.0 {
                    continue;
                }
                count += 1;
                let row = [1.0, f64::from(dx), f64::from(dy)];
                for a in 0..3 {
                    for b in 0..3 {
                        normal[a][b] += weight * row[a] * row[b];
                    }
                    for (rhs, by) in rhs.iter_mut().zip(nearest.by) {
                        rhs[a] += weight * row[a] * f64::from(by);
                    }
                }
            }
        }
        if count < MIN_FITTED {
            return None;
        }
        // Where little is known, no slope is likeliest.
        normal[1][1] += 20.0;
        normal[2][2] += 20.0;
        let u = align::solve(normal, rhs[0])?.map(|v| v as f32);
        let v = align::solve(normal, rhs[1])?.map(|v| v as f32);
        let slopes = [u[1], u[2], v[1], v[2]];
        slopes
            .iter()
            .all(|s| s.abs() < MAX_SLOPE)
            .then_some(Motion {
                by: [u[0], v[0]],
                slopes,
            })
    }

    /// Gives every patch new options: the best it had, and what the others
    /// and the surfaces of the picture suggest.
    fn suggest(&mut self, to: &Pyramid, scene: Option<&Scene>) {
        let believed: Vec<Vec<Choice>> = self
            .spots
            .iter()
            .map(|spot| {
                let mut believed = spot.as_ref().map_or_else(Vec::new, Spot::believed);
                believed.truncate(KEPT);
                believed
            })
            .collect();
        for k in 0..self.spots.len() {
            let Some(spot) = &mut self.spots[k] else {
                continue;
            };
            let mut tried = std::mem::take(&mut spot.tried);
            let Some(spot) = &self.spots[k] else {
                continue;
            };
            let mut suggested: Vec<Motion> = Vec::new();
            for choice in &believed[k] {
                suggested.extend(self.fitted(k, &choice.motion, &believed));
            }
            for (dx, dy) in BESIDE {
                if let Some((q, _)) = self.beside(k, (dx, dy))
                    && let Some(best) = believed[q].first()
                {
                    let (dx, dy) = ((-dx * self.spacing) as f32, (-dy * self.spacing) as f32);
                    suggested.push(best.motion.carried(dx, dy));
                }
            }
            let at = [spot.x as f32, spot.y as f32];
            suggested.extend(scene.into_iter().flat_map(|scene| scene.motions(at)));
            let mut try_out = |motion: Motion| {
                if let Some((_, choice)) = tried.iter().find(|(known, _)| known.same(&motion)) {
                    return *choice;
                }
                let choice = spot.try_out(motion, to);
                tried.push((motion, choice));
                choice
            };
            let mut options: Vec<Choice> = Vec::with_capacity(believed[k].len() + suggested.len());
            let mut add = |choice: Choice| {
                if !options
                    .iter()
                    .any(|known| known.motion.same(&choice.motion))
                {
                    options.push(choice);
                }
            };
            for choice in &believed[k] {
                add(if choice.rough {
                    try_out(choice.motion)
                } else {
                    *choice
                });
            }
            for motion in suggested {
                add(try_out(motion));
            }
            if let Some(spot) = &mut self.spots[k] {
                spot.options = options;
                spot.tried = tried;
            }
        }
        self.forget();
    }

    /// Clears what the patches told each other.
    fn forget(&mut self) {
        for spot in self.spots.iter_mut().flatten() {
            for told in &mut spot.told {
                told.clear();
                told.resize(spot.options.len(), 0.0);
            }
            for option in &mut spot.options {
                option.total = option.cost;
            }
        }
    }
}

/// Where a point went, and how sure that is.
struct Moved {
    to: [f32; 2],
    motion: Motion,
    cost: f32,
    /// How much better this is than anywhere else.
    lead: f32,
}

/// What a point is looked for by the surface around it with.
#[derive(Clone, Copy)]
struct Search<'a> {
    /// How the larger surfaces of the picture moved, where that is known.
    scene: Option<&'a Scene>,
    /// How far it is looked for, in pixels of the half-size copy.
    reach: i32,
    /// One of `GRIDS`.
    grid: (i32, i32),
}

/// Where `point` of `from` went with the surface around it, looked for
/// around `near`.
fn moved(
    from: &Pyramid,
    to: &Pyramid,
    search: Search,
    point: [f32; 2],
    near: [f32; 2],
) -> Option<Moved> {
    let Search { scene, reach, grid } = search;
    let mut finder = Finder::new(from, to)?;
    let gray = &from.levels[1];
    // Rows left out of the smaller copies put them a little off the frame,
    // so go by the pixels of the full copy.
    let half = |pyramid: &Pyramid, p| pyramid.levels[0].to_pixels(p).map(|v| v * 0.5 - 0.25);
    let (at, expected) = (half(from, point), half(to, near));
    let [x, y] = at.map(|v| v.round() as i32);
    let by = std::array::from_fn(|i| (expected[i] - at[i]).round() as i32);
    let (cells, spacing) = grid;
    let across = 2 * cells + 1;
    let spots = (0..across * across).map(|k| {
        let (i, j) = (k % across - cells, k / across - cells);
        let (x, y) = (x + i * spacing, y + j * spacing);
        if !gray.holds(x, y, 0) {
            return None;
        }
        let mut spot = Spot::new(from, x, y);
        spot.options = finder.places(&spot, by, reach, &[1.0, NEARER]);
        Some(spot)
    });
    let spots: Vec<_> = spots.collect();
    let middle = spots.len() / 2;
    let mut grid = Grid {
        across,
        spacing,
        spots,
    };
    grid.forget();
    grid.tell(gray, FIRST_BOND, FIRST_SLACK);
    for _ in 0..ROUNDS {
        grid.suggest(to, scene);
        for _ in 0..TELLINGS {
            grid.tell(gray, BOND, 0.0);
        }
    }
    let believed = grid.spots[middle].as_ref()?.believed();
    let best = believed.first()?;
    let rival = believed
        .iter()
        .find(|other| other.motion.apart(&best.motion) > ELSEWHERE);
    let motion = best.motion.carried(at[0] - x as f32, at[1] - y as f32);
    let [x, y] = from.levels[0].to_pixels(point);
    let to = to.levels[0].to_point([x + 2.0 * motion.by[0], y + 2.0 * motion.by[1]]);
    to.iter().all(|v| (0.0..1.0).contains(v)).then_some(Moved {
        to,
        motion,
        cost: best.cost,
        lead: rival.map_or(f32::INFINITY, |rival| rival.total - best.total),
    })
}

/// Where `point` of `from` is in `to`, by the surface around it, looked for
/// around `near`, and how far off looking for it back lands, where that
/// leaves no more doubt than `most`.
fn found(
    from: &Pyramid,
    to: &Pyramid,
    search: Search,
    point: [f32; 2],
    near: [f32; 2],
    most: f32,
) -> Option<Found> {
    let there = moved(from, to, search, point, near)?;
    let found = Found {
        point: there.to,
        turned: there.motion.turned(),
        score: 1.0 - there.cost,
        round_trip: 0.0,
        unique: true,
        strayed: from.pixels_apart(there.to, near),
        evidence: Evidence::Surface(there.lead),
    };
    // Looking for it back only ever adds to the doubt.
    if found.doubt() > most {
        return None;
    }
    let scene = search.scene.map(Scene::back);
    let search = Search {
        scene: scene.as_ref(),
        ..search
    };
    let expected = std::array::from_fn(|i| there.to[i] - near[i] + point[i]);
    let back = moved(to, from, search, there.to, expected)?;
    let found = Found {
        round_trip: from.pixels_apart(back.to, point),
        ..found
    };
    (found.doubt() <= most).then_some(found)
}

/// Where `point` of `from` is in `to`, by the surface around it, looked for
/// far around `near`, with no more doubt than `most`.
pub(super) fn follow(
    from: &Pyramid,
    to: &Pyramid,
    point: [f32; 2],
    near: [f32; 2],
    most: f32,
) -> Option<Found> {
    let scene = to.scene_from(from);
    GRIDS.into_iter().find_map(|grid| {
        let search = Search {
            scene: Some(&scene),
            reach: REACH,
            grid,
        };
        found(from, to, search, point, near, most)
    })
}

/// The same, looked for only just around `near`, where it was followed to
/// already, which takes far less.
pub(super) fn anchor(
    from: &Pyramid,
    to: &Pyramid,
    point: [f32; 2],
    near: [f32; 2],
    most: f32,
) -> Option<Found> {
    let search = Search {
        scene: None,
        reach: ANCHOR_REACH,
        grid: GRIDS[0],
    };
    found(from, to, search, point, near, most)
}
