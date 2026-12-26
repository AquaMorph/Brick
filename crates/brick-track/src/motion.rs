//! A local affine motion estimate for a point whose own patch is hard to
//! match. Small patches can still be recognized when a larger one stretches
//! unevenly, or when part of it moves off the edge of the picture.
//!
//! Match a grid in the half-size image, fit several competing motions to
//! the matches, then line up the point itself in both directions at full
//! size. The grid supplies the starting warp.
use super::{Aligned, Area, Found, Gray, Patch, Pyramid, Reach, Turned, align};

const GRID_RADIUS: i32 = 2;
const SPACING: i32 = 4;
const SMALL: i32 = 3;
const FULL: i32 = 8;
const MIN_SUPPORT: usize = 4;
const MAX_TRIES: usize = 5;

/// A small patch at (x, y) relative to the point, displaced by (u, v).
/// All four distances are in pixels of the half-size image.
#[derive(Clone, Copy, Debug)]
struct Pair {
    x: f32,
    y: f32,
    u: f32,
    v: f32,
    weight: f32,
}

/// Each row gives one component of displacement as a constant plus
/// multiples of x and y. At the point itself only the constant remains.
#[derive(Clone, Copy, Debug)]
struct Flow {
    u: [f32; 3],
    v: [f32; 3],
}

impl Flow {
    // Solve the two slopes by subtracting the equation for p. Skip
    // collinear triples, including those left nearly so by rounding.
    fn through(p: Pair, q: Pair, r: Pair) -> Option<Self> {
        let (a, b, c, d) = (q.x - p.x, q.y - p.y, r.x - p.x, r.y - p.y);
        let det = a * d - b * c;
        if det.abs() < 0.5 * (SPACING * SPACING) as f32 {
            return None;
        }
        let row = |base: f32, s: f32, t: f32| {
            let x = ((s - base) * d - (t - base) * b) / det;
            let y = ((t - base) * a - (s - base) * c) / det;
            [base - p.x * x - p.y * y, x, y]
        };
        let f = Flow {
            u: row(p.u, q.u, r.u),
            v: row(p.v, q.v, r.v),
        };
        f.valid().then_some(f)
    }

    // Bound both the change in area and the departure from translation.
    fn valid(self) -> bool {
        let [_, a, b] = self.u;
        let [_, c, d] = self.v;
        let scale = (1.0 + a) * (1.0 + d) - b * c;
        (0.45..3.0).contains(&scale) && a * a + b * b + c * c + d * d < 1.5
    }

    fn error_squared(self, p: Pair) -> f32 {
        let err = |r: [f32; 3], v: f32| r[0] + r[1] * p.x + r[2] * p.y - v;
        err(self.u, p.u).powi(2) + err(self.v, p.v).powi(2)
    }

    fn votes(self, pairs: &[Pair]) -> f32 {
        pairs
            .iter()
            .map(|&p| p.weight * (1.0 - self.error_squared(p) / 3.0).max(0.0))
            .sum()
    }

    // Refit by weighted least squares, ignoring outliers. Penalize
    // slopes slightly to keep the estimate stable near the frame border.
    fn refine(self, pairs: &[Pair]) -> Option<Self> {
        let mut mat = [[0.0; 3]; 3];
        let mut rhs = [[0.0; 3]; 2];
        for &p in pairs {
            let w = f64::from(p.weight * (1.0 - self.error_squared(p) / 4.0).max(0.0));
            let row = [1.0, f64::from(p.x), f64::from(p.y)];
            for i in 0..3 {
                for j in 0..3 {
                    mat[i][j] += w * row[i] * row[j];
                }
                rhs[0][i] += w * row[i] * f64::from(p.u);
                rhs[1][i] += w * row[i] * f64::from(p.v);
            }
        }
        mat[1][1] += 3.0;
        mat[2][2] += 3.0;
        Some(Flow {
            u: align::solve(mat, rhs[0])?.map(|v| v as f32),
            v: align::solve(mat, rhs[1])?.map(|v| v as f32),
        })
    }
}

fn grid(
    from: &Pyramid,
    to: &Pyramid,
    point: [f32; 2],
    near: [f32; 2],
    reach: Reach,
) -> Option<Vec<Pair>> {
    let source = &from.levels[1];
    let target = &to.levels[1];
    // Gray::half averages 2x2 blocks and drops an odd last row.
    // Convert pixel centers directly to keep that half-pixel offset.
    let [px, py] = from.levels[0].to_pixels(point).map(|v| v * 0.5 - 0.25);
    let (x, y) = (px.round() as i32, py.round() as i32);
    let ((tx, ty), _) = target.nearest(near);
    // The template search already covers the wide area after a loss.
    // In that case use this extra check only around the prediction.
    let radius = match reach {
        Reach::Near => 48,
        Reach::Far => 28,
    };
    let area = Area::new(target, (tx, ty), radius, SMALL)?;
    let mut pairs = Vec::with_capacity((2 * GRID_RADIUS + 1).pow(2) as usize);
    for j in -GRID_RADIUS..=GRID_RADIUS {
        for i in -GRID_RADIUS..=GRID_RADIUS {
            let (sx, sy) = (x + SPACING * i, y + SPACING * j);
            // Alternate near-scale and enlarged samples so approaching
            // surfaces can agree on motion without two searches per cell.
            let patch = match reach {
                Reach::Near => {
                    let zoom = if (i + j) % 2 != 0 { 1.3 } else { 1.05 };
                    let center = [2.0 * sx as f32 + 0.5, 2.0 * sy as f32 + 0.5];
                    Patch::turned(&from.levels[0], center, SMALL, 0.0, zoom / 2.0)
                }
                Reach::Far => Patch::take(source, sx, sy, SMALL),
            };
            let Some(patch) = patch else {
                continue;
            };
            let Some(place) = area.similar(&patch, (tx + sx - x, ty + sy - y)) else {
                continue;
            };
            if place.score < 0.40 {
                continue;
            }
            let Some(aligned) = align(&patch, target, place.at, 0.0) else {
                continue;
            };
            if aligned.score < 0.45 {
                continue;
            }
            let u = place.at.0 as f32 + aligned.shift[0] - sx as f32;
            let v = place.at.1 as f32 + aligned.shift[1] - sy as f32;
            let weight = aligned.score.powi(2) / (1.0 + 0.18 * (i * i + j * j) as f32);
            pairs.push(Pair {
                x: sx as f32 - px,
                y: sy as f32 - py,
                u,
                v,
                weight,
            });
        }
    }
    (pairs.len() >= MIN_SUPPORT).then_some(pairs)
}

/// There are at most 2,300 triples. Trying them in order is cheap and
/// deterministic. Keep one model per distinct prediction of the point.
fn candidates(pairs: &[Pair]) -> Vec<(f32, Flow)> {
    let mut hypotheses: Vec<(f32, Flow)> = Vec::new();
    let mut best = 0.0;

    for i in 0..pairs.len() {
        for j in 0..i {
            for k in 0..j {
                let Some(flow) = Flow::through(pairs[i], pairs[j], pairs[k]) else {
                    continue;
                };
                let score = flow.votes(pairs);
                best = score.max(best);
                if score <= 0.9 || score <= best * 0.16 {
                    continue;
                }
                let same =
                    |f: &Flow| (f.u[0] - flow.u[0]).abs() < 1.8 && (f.v[0] - flow.v[0]).abs() < 1.8;
                if let Some(entry) = hypotheses.iter_mut().find(|(_, f)| same(f)) {
                    if score > entry.0 {
                        *entry = (score, flow);
                    }
                } else {
                    hypotheses.push((score, flow));
                }
            }
        }
    }
    hypotheses.retain(|(score, _)| *score >= best * 0.2);
    hypotheses.sort_by(|a, b| b.0.total_cmp(&a.0));
    hypotheses.truncate(MAX_TRIES);
    hypotheses
}

pub(super) fn follow(
    from: &Pyramid,
    to: &Pyramid,
    point: [f32; 2],
    near: [f32; 2],
    reach: Reach,
) -> Option<Found> {
    let [fx, fy] = from.levels[0].to_pixels(point);
    if !from.levels[0].holds(fx.round() as i32, fy.round() as i32, 2) {
        return None;
    }
    let full = &from.levels[0];
    let next = &to.levels[0];
    let forward = Window::new(full, point)?;
    let pairs = grid(from, to, point, near, reach)?;
    let mut matches = Vec::with_capacity(MAX_TRIES);
    for (_, g) in candidates(&pairs) {
        let Some(g) = g.refine(&pairs).and_then(|g| g.refine(&pairs)) else {
            continue;
        };
        if !g.valid() {
            continue;
        }
        let count = pairs.iter().filter(|&&p| g.error_squared(p) < 2.25).count();
        if count < MIN_SUPPORT {
            continue;
        }
        let support = g.votes(&pairs);
        let Some((position, warp)) =
            forward.find(next, [fx + 2.0 * g.u[0], fy + 2.0 * g.v[0]], g.warp())
        else {
            continue;
        };
        let rank = warp.score + support.min(9.0) * 0.035;
        if warp.score > 0.59 {
            matches.push((rank, position, warp, support));
        }
    }
    let &(rank, position, warp, support) = matches.iter().max_by(|a, b| a.0.total_cmp(&b.0))?;
    // Several motion estimates may converge to the same point. Only
    // a rival landing elsewhere makes the match ambiguous.
    if matches
        .iter()
        .any(|(r, p, _, _)| rank - r < 0.02 && (p[0] - position[0]).hypot(p[1] - position[1]) > 4.0)
    {
        return None;
    }
    let at = next.to_point(position);
    let strayed = to.pixels_apart(at, near);
    if strayed > 80.0 || !at.iter().all(|v| (0.0..1.0).contains(v)) {
        return None;
    }
    let inverse = back(warp)?;
    let (source_pos, reverse) = Window::new(next, at)?.find(full, [fx, fy], inverse)?;
    let round_trip = (source_pos[0] - fx).hypot(source_pos[1] - fy);
    // Split the residual between the two frames, expressed in the
    // target frame so a rotation or stretch also acts on the correction.
    let [dx, dy] = warp.offset([fx - source_pos[0], fy - source_pos[1]]);
    let at = next.to_point([position[0] + dx * 0.5, position[1] + dy * 0.5]);
    let score = f32::midpoint(warp.score, reverse.score);
    if !at.iter().all(|v| (0.0..1.0).contains(v)) || score < 0.69 || (support < 1.9 && score < 0.90)
    {
        return None;
    }
    if reach == Reach::Far && (score < 0.85 || support <= 2.5) {
        return None;
    }
    let turned = Turned {
        turn: warp.turn(),
        growth: warp.growth(),
    };
    let found = Found {
        point: at,
        turned,
        score,
        round_trip,
        unique: true,
        strayed,
        evidence: super::Evidence::Grid(support),
    };
    found.sure().then_some(found)
}

impl Flow {
    fn warp(self) -> Aligned {
        let [_, a, b] = self.u;
        let [_, c, d] = self.v;
        Aligned {
            shift: [0.0, 0.0],
            turned: [1.0 + f32::midpoint(a, d), (c - b) * 0.5],
            shear: [(a - d) * 0.5, f32::midpoint(b, c)],
            score: 0.0,
        }
    }
}

// Invert the linear part. The translation is set by Window::find.
fn back(warp: Aligned) -> Option<Aligned> {
    let [a, b] = warp.turned;
    let [c, d] = warp.shear;
    let det = a * a + b * b - c * c - d * d;
    if !(0.4..3.4).contains(&det) {
        return None;
    }
    Some(Aligned {
        shift: [0.0, 0.0],
        turned: [a / det, -b / det],
        shear: [-c / det, -d / det],
        score: 0.0,
    })
}

/// Keep the patch inside the image even when the point is near an
/// edge. Its offset from the patch center must travel with the warp.
struct Window {
    patch: Patch,
    offset: [f32; 2],
}

impl Window {
    fn new(source: &Gray, point: [f32; 2]) -> Option<Self> {
        let [x, y] = source.to_pixels(point);
        let radius = FULL;
        if source.height.min(source.width) < (2 * radius + 1) as usize {
            return None;
        }
        let cx = (x.round() as i32).clamp(radius, source.width as i32 - radius - 1);
        let cy = (y.round() as i32).clamp(radius, source.height as i32 - radius - 1);
        let patch = Patch::take(source, cx, cy, radius)?;
        Some(Self {
            patch,
            offset: [x - cx as f32, y - cy as f32],
        })
    }

    fn find(
        &self,
        target: &Gray,
        [px, py]: [f32; 2],
        mut start: Aligned,
    ) -> Option<([f32; 2], Aligned)> {
        let [dx, dy] = start.offset(self.offset);
        let (x, y) = (px - dx, py - dy);
        let center = (x.round() as i32, y.round() as i32);
        start.shift = [x - x.round(), y - y.round()];
        let next = align::refine(&self.patch, target, center, 0.0, Some(start))?;
        let [dx, dy] = next.offset(self.offset);
        let position = [
            center.0 as f32 + next.shift[0] + dx,
            center.1 as f32 + next.shift[1] + dy,
        ];
        Some((position, next))
    }
}
