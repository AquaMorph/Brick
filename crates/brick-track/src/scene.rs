//! How the larger flat surfaces of the picture moved between two frames.
//!
//! Spots of detail all over the frame are matched on their own, each first
//! as those near it went, which most do. Matches on one flat surface agree
//! on a homography. None is taken as where a point went. A point with
//! little around it to find it by, as on a road or a tabletop, is tried
//! where these would take it, and counts only by how the picture looks there
//! (`surface`).

use super::Pyramid;
use super::surface::{Alone, Finder, Motion};

/// One spot is matched in each cell this wide, in half-size pixels: the
/// place with the most detail every way, by at least `MIN_CORNER`, of one
/// every few pixels.
const CELL: i32 = 8;
const CELL_STEP: usize = 4;
const MIN_CORNER: f32 = 2.0;

/// How near, in half-size pixels, a match must be for the next spot to be
/// tried as it went, and how many of those nearest are tried.
const ALONG_RADIUS: f32 = 22.0;
const ALONG: usize = 3;

/// The most a match may differ, from 0 to 1, and how much more its closest
/// rival must, for it to say anything of how the picture moved.
const MAX_COST: f32 = 0.35;
const MIN_LEAD: f32 = 0.06;

/// Too few matches say nothing of the whole picture, or of a surface.
const MIN_MATCHES: usize = 16;
const MIN_ON_PLANE: usize = 8;

/// How far, in half-size pixels, a match may be from where a surface takes
/// it to agree with it.
const PLANE_TOLERANCE: f64 = 0.5;

/// How many guesses from a few matches at random are tried for each
/// surface, and how many surfaces are looked for.
const PLANE_TRIES: usize = 150;
const MAX_PLANES: usize = 6;

/// How far apart matches on one surface are guessed from, as a share of
/// half the width of the frame.
const PLANE_REACHES: [f64; 3] = [0.15, 0.3, 0.8];

/// The farthest a surface may take a point, in half-size pixels, and the
/// most it may stretch, for it to be tried there.
const MAX_MOVE: f32 = 90.0;
const MAX_SLOPE: f32 = 1.2;

type Matrix = [[f64; 3]; 3];

/// Where a spot was and is, from the middle of the frame, in halves of its
/// width, which keeps the equations well conditioned.
type Pair = ([f64; 2], [f64; 2]);

#[derive(Debug, Clone)]
pub(super) struct Scene {
    /// Take a place on each surface to where it went.
    planes: Vec<Matrix>,
    middle: [f64; 2],
    scale: f64,
}

impl Scene {
    pub fn new(from: &Pyramid, to: &Pyramid) -> Scene {
        let half = &from.levels[1];
        let middle = [half.width as f64 / 2.0, half.height as f64 / 2.0];
        let scale = 2.0 / half.width as f64;
        let mut scene = Scene {
            planes: Vec::new(),
            middle,
            scale,
        };
        let mut matches = matches(from, to);
        // The clearest first, as the first guesses are from those.
        matches.sort_by(|a, b| b.lead.total_cmp(&a.lead));
        if matches.len() < MIN_MATCHES {
            return scene;
        }
        let pairs: Vec<Pair> = matches
            .iter()
            .map(|m| (scene.inward(m.from), scene.inward(m.to())))
            .collect();
        scene.planes = planes(pairs, scale, &mut Random::new());
        scene
    }

    /// The same, from the second frame to the first.
    pub fn back(&self) -> Scene {
        Scene {
            planes: self.planes.iter().filter_map(inverse).collect(),
            ..*self
        }
    }

    fn inward(&self, at: [f32; 2]) -> [f64; 2] {
        std::array::from_fn(|i| (f64::from(at[i]) - self.middle[i]) * self.scale)
    }

    /// How each surface would move what is at `at`, in half-size pixels.
    pub fn motions(&self, at: [f32; 2]) -> impl Iterator<Item = Motion> {
        let [x, y] = self.inward(at);
        self.planes.iter().filter_map(move |h| {
            let [u, v, w] = times(h, [x, y, 1.0]);
            let to = [u / w, v / w];
            let slope = |i: usize, j: usize| {
                let still = if i == j { 1.0 } else { 0.0 };
                ((h[i][j] - to[i] * h[2][j]) / w - still) as f32
            };
            let motion = Motion {
                by: [to[0] - x, to[1] - y].map(|v| (v / self.scale) as f32),
                slopes: [slope(0, 0), slope(0, 1), slope(1, 0), slope(1, 1)],
            };
            let within = motion.by[0].hypot(motion.by[1]) < MAX_MOVE
                && motion.slopes.iter().all(|s| s.abs() < MAX_SLOPE);
            within.then_some(motion)
        })
    }
}

/// Where a spot matched on its own was, in half-size pixels, how it moved,
/// and how much less like it any other place is.
struct Match {
    from: [f32; 2],
    motion: Motion,
    lead: f32,
}

impl Match {
    fn to(&self) -> [f32; 2] {
        std::array::from_fn(|i| self.from[i] + self.motion.by[i])
    }

    /// How far it is from (`x`, `y`).
    fn apart(&self, x: i32, y: i32) -> f32 {
        (self.from[0] - x as f32).hypot(self.from[1] - y as f32)
    }
}

fn matches(from: &Pyramid, to: &Pyramid) -> Vec<Match> {
    let Some(mut finder) = Finder::new(from, to) else {
        return Vec::new();
    };
    let half = &from.levels[1];
    let cells = |size: usize| (4..size as i32 - CELL - 4).step_by(CELL as usize);
    let within = || (0..CELL).step_by(CELL_STEP);
    let mut matches: Vec<Match> = Vec::new();
    // Those in this row of cells and the ones above it near enough.
    let mut recent = 0;
    for top in cells(half.height) {
        while matches
            .get(recent)
            .is_some_and(|m| m.from[1] + ALONG_RADIUS < top as f32)
        {
            recent += 1;
        }
        for left in cells(half.width) {
            let places = within().flat_map(|y| within().map(move |x| (left + x, top + y)));
            let best = places
                .filter_map(|(x, y)| Some((half.detail(x, y, 3)?.1, x, y)))
                .max_by(|a, b| a.0.total_cmp(&b.0));
            let Some((corner, x, y)) = best else {
                continue;
            };
            if corner < MIN_CORNER {
                continue;
            }
            let mut near: Vec<&Match> = matches[recent..]
                .iter()
                .filter(|m| m.apart(x, y) < ALONG_RADIUS)
                .collect();
            near.sort_by(|a, b| a.apart(x, y).total_cmp(&b.apart(x, y)));
            near.truncate(ALONG);
            let along: Vec<_> = near.into_iter().map(|m| (m.motion, m.lead)).collect();
            if let Some(Alone { motion, cost, lead }) = finder.alone(x, y, &along)
                && cost <= MAX_COST
                && lead >= MIN_LEAD
            {
                let from = [x as f32, y as f32];
                matches.push(Match { from, motion, lead });
            }
        }
    }
    matches
}

/// The same numbers every time, so a point is followed the same way again.
struct Random(u64);

impl Random {
    fn new() -> Random {
        Random(0x9e37_79b9_7f4a_7c15)
    }

    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 20) as usize % n
    }
}

/// How well `pairs` agree with a guess `miss` squares off each.
fn support(pairs: &[Pair], tolerance: f64, miss: impl Fn(Pair) -> f64) -> f64 {
    let share = |pair: &Pair| (1.0 - miss(*pair) / tolerance).max(0.0);
    pairs.iter().map(share).sum()
}

/// The motion of each flat surface enough matches agree on, the one with
/// the most first.
fn planes(mut left: Vec<Pair>, scale: f64, random: &mut Random) -> Vec<Matrix> {
    let tolerance = (PLANE_TOLERANCE * scale).powi(2);
    let mut planes = Vec::new();
    while planes.len() < MAX_PLANES && left.len() >= MIN_ON_PLANE {
        let mut best: Option<(f64, Matrix)> = None;
        for t in 0..PLANE_TRIES {
            let Some(pick) = beside(&left, PLANE_REACHES[t % 3], random) else {
                continue;
            };
            let guess = plane_exactly(pick);
            let promising = best.map_or(5.0, |(most, _)| most * 0.7);
            let (agree, guess) = refine_plane(&left, tolerance, guess, promising);
            if best.is_none_or(|(most, _)| agree > most) {
                best = Some((agree, guess));
            }
        }
        let Some((_, plane)) = best else {
            break;
        };
        let before = left.len();
        left.retain(|pair| off_plane(&plane, *pair) >= tolerance);
        if before - left.len() < MIN_ON_PLANE {
            break;
        }
        planes.push(plane);
    }
    planes
}

/// Four different matches within `reach` of the first.
fn beside(pairs: &[Pair], reach: f64, random: &mut Random) -> Option<[Pair; 4]> {
    let first = pairs[random.below(pairs.len())];
    let mut pick = [first; 4];
    let mut count = 1;
    for _ in 0..30 {
        let next = pairs[random.below(pairs.len())];
        let near = (next.0[0] - first.0[0]).hypot(next.0[1] - first.0[1]) < reach;
        if near && pick[..count].iter().all(|p| p.0 != next.0) {
            pick[count] = next;
            count += 1;
            if count == pick.len() {
                return Some(pick);
            }
        }
    }
    None
}

/// Fits `guess` to all the matches that agree with it, if as many as
/// `promising` do, and gives how well they agree.
fn refine_plane(
    pairs: &[Pair],
    tolerance: f64,
    mut guess: Matrix,
    promising: f64,
) -> (f64, Matrix) {
    let score = |h: &Matrix| support(pairs, tolerance, |p| off_plane(h, p));
    let mut agree = score(&guess);
    if agree > promising {
        for _ in 0..4 {
            let next = plane_through(pairs.iter().filter_map(|&pair| {
                let near = 1.0 - off_plane(&guess, pair) / (4.0 * tolerance);
                (near > 0.0).then_some((pair, near))
            }));
            let agreeing = score(&next);
            if agreeing <= agree {
                break;
            }
            (guess, agree) = (next, agreeing);
        }
    }
    (agree, guess)
}

fn times(m: &Matrix, v: [f64; 3]) -> [f64; 3] {
    m.map(|row| row[0] * v[0] + row[1] * v[1] + row[2] * v[2])
}

/// The square of how far a pair is from where a surface takes it.
fn off_plane(h: &Matrix, (p, q): Pair) -> f64 {
    let [x, y, w] = times(h, [p[0], p[1], 1.0]);
    let miss = (x / w - q[0]).powi(2) + (y / w - q[1]).powi(2);
    // A degenerate guess divides nothing by nothing.
    if miss.is_finite() {
        miss
    } else {
        f64::INFINITY
    }
}

/// The motion of a flat surface nearest to that of at least four weighed
/// pairs.
fn plane_through(pairs: impl Iterator<Item = (Pair, f64)>) -> Matrix {
    // Each pair gives two equations for the nine numbers of the matrix,
    // (x, y, 1, 0, 0, 0, -ux, -uy, -u) and (0, 0, 0, x, y, 1, -vx, -vy, -v).
    // The products of their terms add up to those of (x, y, 1), as they are
    // and times `u`, `v`, and both squared.
    let mut sums = [[[0.0; 3]; 3]; 4];
    for (([x, y], [u, v]), weight) in pairs {
        let place = [x, y, 1.0];
        for (sum, times) in sums.iter_mut().zip([1.0, -u, -v, u * u + v * v]) {
            for i in 0..3 {
                let part = weight * times * place[i];
                for j in 0..=i {
                    sum[i][j] += part * place[j];
                }
            }
        }
    }
    let [one, u, v, both] = sums;
    let mut normal = [[0.0; 9]; 9];
    for i in 0..3 {
        for j in 0..3 {
            let (a, b) = (i.max(j), i.min(j));
            normal[i][j] = one[a][b];
            normal[i + 3][j + 3] = one[a][b];
            normal[i + 6][j] = u[a][b];
            normal[i + 6][j + 3] = v[a][b];
            normal[i + 6][j + 6] = both[a][b];
        }
    }
    // The rest is the same turned over, and not looked at.
    let v = least(normal);
    [[v[0], v[1], v[2]], [v[3], v[4], v[5]], [v[6], v[7], v[8]]]
}

/// The motion of a flat surface through just four pairs. No motion at all
/// where three of them are in line.
fn plane_exactly(pairs: [Pair; 4]) -> Matrix {
    // Takes the three axes, and what is as far along each, to the four
    // places.
    let onto = |[a, b, c, d]: [[f64; 2]; 4]| -> Option<Matrix> {
        let axes = [[a[0], b[0], c[0]], [a[1], b[1], c[1]], [1.0; 3]];
        let along = times(&inverse(&axes)?, [d[0], d[1], 1.0]);
        Some(axes.map(|row| std::array::from_fn(|i| row[i] * along[i])))
    };
    let from = onto(pairs.map(|pair| pair.0)).and_then(|from| inverse(&from));
    let Some((from, to)) = from.zip(onto(pairs.map(|pair| pair.1))) else {
        return [[0.0; 3]; 3];
    };
    to.map(|row| std::array::from_fn(|j| (0..3).map(|k| row[k] * from[k][j]).sum()))
}

/// The unit vector a symmetric matrix that is never negative shrinks the
/// most, by inverse iteration.
fn least<const N: usize>(mut a: [[f64; N]; N]) -> [f64; N] {
    // Kept from being singular, as it is where the pairs fit exactly.
    let total: f64 = (0..N).map(|i| a[i][i]).sum();
    for (i, row) in a.iter_mut().enumerate() {
        row[i] += total * 1e-13 + f64::MIN_POSITIVE;
    }
    // As the product of a lower triangular matrix, a diagonal one, kept in
    // its place, and the lower one again, turned over.
    for i in 0..N {
        for j in 0..i {
            let known: f64 = (0..j).map(|k| a[i][k] * a[j][k] * a[k][k]).sum();
            a[i][j] = (a[i][j] - known) / a[j][j];
        }
        let known: f64 = (0..i).map(|k| a[i][k] * a[i][k] * a[k][k]).sum();
        a[i][i] = (a[i][i] - known).max(total * 1e-16 + f64::MIN_POSITIVE);
    }
    // Any start does but one square to the answer.
    let mut v: [f64; N] = std::array::from_fn(|i| 1.0 + 0.37 * i as f64);
    for _ in 0..STEPS {
        for i in 0..N {
            v[i] -= (0..i).map(|k| a[i][k] * v[k]).sum::<f64>();
        }
        for (i, v) in v.iter_mut().enumerate() {
            *v /= a[i][i];
        }
        for i in (0..N).rev() {
            v[i] -= (i + 1..N).map(|k| a[k][i] * v[k]).sum::<f64>();
        }
        let long = v.iter().map(|v| v * v).sum::<f64>().sqrt();
        for v in &mut v {
            *v /= long;
        }
    }
    v
}

/// How many steps of it are taken: each leaves out the rest by as many
/// times as the next least direction is shrunk less.
const STEPS: usize = 8;

fn inverse(m: &Matrix) -> Option<Matrix> {
    let minor = |i: usize, j: usize| {
        let (a, b, c, d) = ((i + 1) % 3, (i + 2) % 3, (j + 1) % 3, (j + 2) % 3);
        m[a][c] * m[b][d] - m[a][d] * m[b][c]
    };
    let det: f64 = (0..3).map(|j| m[0][j] * minor(0, j)).sum();
    (det.abs() > 1e-12).then(|| std::array::from_fn(|i| std::array::from_fn(|j| minor(j, i) / det)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What an inward pixel measures in a half-size copy 320 wide.
    const SCALE: f64 = 2.0 / 320.0;

    fn spread(random: &mut Random) -> f64 {
        random.below(20_001) as f64 / 10_000.0 - 1.0
    }

    #[test]
    fn four_places_give_the_surface_they_are_on() {
        let plane: Matrix = [[1.1, -0.1, 0.05], [0.1, 0.9, -0.02], [0.05, 0.1, 1.0]];
        let to = |p: [f64; 2]| {
            let [x, y, w] = times(&plane, [p[0], p[1], 1.0]);
            (p, [x / w, y / w])
        };
        let four = [[-0.5, -0.2], [0.4, -0.3], [0.5, 0.4], [-0.3, 0.3]].map(to);
        let pairs = || four.into_iter().chain([to([0.1, 0.0])]);
        let nearest = plane_through(pairs().map(|pair| (pair, 1.0)));
        for found in [plane_exactly(four), nearest] {
            assert!(
                off_plane(&found, to([0.8, -0.4])).sqrt() < 1e-4,
                "{found:?}"
            );
        }
        // Three in line could be on any surface.
        let line = [[-0.5, 0.0], [0.0, 0.0], [0.5, 0.0], [0.1, 0.3]].map(to);
        assert!(off_plane(&plane_exactly(line), to([0.8, -0.4])).is_infinite());
    }

    #[test]
    fn each_surface_is_found_among_the_others() {
        // One turns and comes nearer, one slides, and some match anywhere.
        let first: Matrix = [[1.1, -0.1, 0.05], [0.1, 1.1, -0.02], [0.05, 0.1, 1.0]];
        let second: Matrix = [[1.0, 0.0, -0.12], [0.0, 1.0, 0.08], [0.0, 0.0, 1.0]];
        let to = |h: &Matrix, p: [f64; 2]| {
            let [x, y, w] = times(h, [p[0], p[1], 1.0]);
            [x / w, y / w]
        };
        let mut random = Random::new();
        let pairs: Vec<Pair> = (0..200)
            .map(|i| {
                let p = [spread(&mut random), spread(&mut random) * 0.56];
                match i % 10 {
                    0 | 1 => (p, [spread(&mut random), spread(&mut random) * 0.56]),
                    _ if p[0] < 0.2 => (p, to(&first, p)),
                    _ => (p, to(&second, p)),
                }
            })
            .collect();
        let found = planes(pairs, SCALE, &mut random);
        for (h, p) in [(first, [-0.5, 0.2]), (second, [0.6, -0.2])] {
            let near = |m: &Matrix| off_plane(m, (p, to(&h, p))).sqrt() < SCALE / 10.0;
            assert!(found.iter().any(near), "{p:?} {found:?}");
        }
    }

    #[test]
    fn a_scene_tells_how_a_place_moved_there_and_back() {
        // Everything half a tenth nearer, moved by 8 and -4 pixels.
        let plane = [
            [1.05, 0.0, 8.0 * SCALE],
            [0.0, 1.05, -4.0 * SCALE],
            [0.0, 0.0, 1.0],
        ];
        let scene = Scene {
            planes: vec![plane],
            middle: [160.0, 90.0],
            scale: SCALE,
        };
        let there = scene.motions([180.0, 100.0]).next().unwrap();
        assert!((there.by[0] - 9.0).abs() < 1e-3, "{there:?}");
        assert!((there.by[1] + 3.5).abs() < 1e-3, "{there:?}");
        assert!((there.slopes[0] - 0.05).abs() < 1e-5, "{there:?}");
        let back = scene.back().motions([189.0, 96.5]).next().unwrap();
        assert!((back.by[0] + 9.0).abs() < 1e-3, "{back:?}");
        assert!((back.by[1] - 3.5).abs() < 1e-3, "{back:?}");
    }
}
