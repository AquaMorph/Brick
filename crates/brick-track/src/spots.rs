//! Following a point not found clearly with spots of detail around it, by
//! the move, turn, and growth most of them agree on (AT35).

use super::{
    Found, Gray, MIN_CORNER, MIN_DEVIATION, MIN_SCORE, Patch, Pyramid, Turned, choose, peaks,
};

/// How many spots of detail around a point not found clearly are followed
/// with it, at most, the radius of their own patches, how far each is
/// looked for around where the point's move takes it, and how far apart
/// they are, all in pixels of the full copy. They are taken no farther from
/// the point than half again the radius of its own patch, so they are on
/// what it is on about as surely as its patch is.
const SPOTS: usize = 12;
const SPOT_RADIUS: i32 = 6;
const SPOT_SEARCH: i32 = 16;
const SPOT_SPACING: i32 = 6;

/// How far, in pixels of the full copy, a spot may be from where a move,
/// turn, and growth of the picture puts it, to agree with it, and how many
/// spots must agree for the point to go with them.
const AGREEMENT: f32 = 1.5;
const MIN_AGREEING: usize = 3;

/// How far, in pixels of the full copy, from where it was expected the
/// spots around a point may carry it. Small patches are fooled more easily
/// than the point's own, as by a pattern repeated on what they are on, so
/// they are trusted only near where the point should be.
const CARRIED_REACH: f32 = 10.0;

/// The most a move of the spots around a point may turn, in degrees, or
/// grow or shrink, for the point to go with them.
const MAX_SPOT_TURN: f32 = 60.0;
const MAX_SPOT_GROWTH: f32 = 1.6;

/// Pixels of the full copy of a frame, for points from 0 to 1.
#[derive(Debug, Clone, Copy)]
struct Pixels {
    width: f32,
    height: f32,
}

impl Pixels {
    fn of(gray: &Gray) -> Pixels {
        Pixels {
            width: gray.width as f32,
            height: gray.height as f32,
        }
    }

    fn of_point(self, point: [f32; 2]) -> [f32; 2] {
        [point[0] * self.width, point[1] * self.height]
    }

    fn to_point(self, at: [f32; 2]) -> [f32; 2] {
        [at[0] / self.width, at[1] / self.height]
    }
}

/// A move, turn, and growth of a picture, in pixels: a place `z`, as `x + i
/// y`, goes to `a z + b`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Similarity {
    a: [f32; 2],
    b: [f32; 2],
}

impl Similarity {
    /// Moving `from` to `to`, without turning or growing.
    fn shift(from: [f32; 2], to: [f32; 2]) -> Similarity {
        Similarity {
            a: [1.0, 0.0],
            b: [to[0] - from[0], to[1] - from[1]],
        }
    }

    fn apply(&self, z: [f32; 2]) -> [f32; 2] {
        let turned = mul(self.a, z);
        [turned[0] + self.b[0], turned[1] + self.b[1]]
    }

    /// How far a spot found is from where this puts it.
    fn miss(&self, spot: &Spotted) -> f32 {
        let at = self.apply(spot.from);
        (at[0] - spot.to[0]).hypot(at[1] - spot.to[1])
    }

    fn turn(&self) -> f32 {
        self.a[1].atan2(self.a[0]).to_degrees()
    }

    fn growth(&self) -> f32 {
        self.a[0].hypot(self.a[1])
    }

    /// The one that puts `spots` nearest where they were found, by least
    /// squares, or moves alone for one spot.
    fn through(spots: &[&Spotted]) -> Option<Similarity> {
        let first = spots.first()?;
        if spots.len() == 1 {
            return Some(Similarity::shift(first.from, first.to));
        }
        let n = spots.len() as f32;
        let mean = |pick: fn(&Spotted) -> [f32; 2]| {
            let sum = spots.iter().fold([0.0, 0.0], |s, c| {
                let p = pick(c);
                [s[0] + p[0], s[1] + p[1]]
            });
            [sum[0] / n, sum[1] / n]
        };
        let (zm, wm) = (mean(|c| c.from), mean(|c| c.to));
        let (mut top, mut bottom) = ([0.0f32, 0.0f32], 0.0f32);
        for c in spots {
            let z = [c.from[0] - zm[0], c.from[1] - zm[1]];
            let w = [c.to[0] - wm[0], c.to[1] - wm[1]];
            // w times the conjugate of z.
            top[0] += w[0] * z[0] + w[1] * z[1];
            top[1] += w[1] * z[0] - w[0] * z[1];
            bottom += z[0] * z[0] + z[1] * z[1];
        }
        if bottom <= f32::EPSILON {
            return Some(Similarity::shift(zm, wm));
        }
        let a = [top[0] / bottom, top[1] / bottom];
        let turned = mul(a, zm);
        Some(Similarity {
            a,
            b: [wm[0] - turned[0], wm[1] - turned[1]],
        })
    }
}

fn mul(a: [f32; 2], z: [f32; 2]) -> [f32; 2] {
    [a[0] * z[0] - a[1] * z[1], a[0] * z[1] + a[1] * z[0]]
}

/// Where the spots of detail within `reach` pixels of `point` of `full`, the
/// full copy, agree the point went in `to`, each looked for where the point
/// was expected, at `near`. Nothing when too few spots are found, or too few
/// agree.
pub(super) fn carried(
    full: &Gray,
    to: &Pyramid,
    point: [f32; 2],
    near: [f32; 2],
    reach: i32,
) -> Option<Found> {
    let spots = spots(full, point, reach);
    if spots.len() < MIN_AGREEING {
        return None;
    }
    let pixels = Pixels::of(full);
    let (z, expected) = (pixels.of_point(point), pixels.of_point(near));
    let around = follow_spots(full, to, &spots, pixels, Similarity::shift(z, expected));
    let (moved, agree) = agreed(&around, z, expected)?;
    Some(carried_point(moved, &agree, &around, pixels, z))
}

/// A spot of detail around a point, where it was, in pixels, and its patch.
struct Spot {
    at: [f32; 2],
    patch: Patch,
}

/// A spot found: where it was and where it is, in pixels, and how alike.
#[derive(Debug, Clone, Copy)]
struct Spotted {
    from: [f32; 2],
    to: [f32; 2],
    score: f32,
}

/// Up to `SPOTS` places of `gray`, the full copy, within `reach` pixels of
/// `point` but not on it, with detail every way, the most first, spread
/// `SPOT_SPACING` apart, each with its patch.
fn spots(gray: &Gray, point: [f32; 2], reach: i32) -> Vec<Spot> {
    let ((x, y), _) = gray.nearest(point);
    let mut found: Vec<(f32, i32, i32)> = Vec::new();
    for dy in (-reach..=reach).step_by(3) {
        for dx in (-reach..=reach).step_by(3) {
            let distance = dx * dx + dy * dy;
            if distance < 25 || distance > reach * reach {
                continue;
            }
            let (sx, sy) = (x + dx, y + dy);
            if let Some((deviation, corner)) = gray.detail(sx, sy, SPOT_RADIUS)
                && deviation >= MIN_DEVIATION
                && corner >= MIN_CORNER
            {
                found.push((corner, sx, sy));
            }
        }
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut spots: Vec<Spot> = Vec::new();
    for (_, sx, sy) in found {
        if spots.len() == SPOTS {
            break;
        }
        let near = spots.iter().any(|s| {
            (s.at[0] as i32 - sx).abs() < SPOT_SPACING && (s.at[1] as i32 - sy).abs() < SPOT_SPACING
        });
        if near {
            continue;
        }
        if let Some(patch) = Patch::take(gray, sx, sy, SPOT_RADIUS) {
            // Pixels of the full copy have their centers half a pixel in.
            let at = [sx as f32 + 0.5, sy as f32 + 0.5];
            spots.push(Spot { at, patch });
        }
    }
    spots
}

/// Where the `spots` of `from`, the full copy of a frame, are in `to`'s,
/// each looked for around where `moved` puts it, as it would look turned
/// and grown as `moved` turns and grows it, the ones found clearly.
fn follow_spots(
    from: &Gray,
    to: &Pyramid,
    spots: &[Spot],
    pixels: Pixels,
    moved: Similarity,
) -> Vec<Spotted> {
    let gray = &to.levels[0];
    let (turn, growth) = (moved.turn(), moved.growth());
    let plain = turn.abs() < 1.0 && (growth - 1.0).abs() < 0.02;
    spots
        .iter()
        .filter_map(|spot| {
            let turned;
            let patch = if plain {
                &spot.patch
            } else {
                // Its center, as `Gray` counts pixels.
                let center = [spot.at[0] - 0.5, spot.at[1] - 0.5];
                turned = Patch::turned(from, center, SPOT_RADIUS, turn, growth)?;
                &turned
            };
            let expected = pixels.to_point(moved.apply(spot.at));
            let places = peaks(patch, [0.0, 0.0], gray, expected, SPOT_SEARCH);
            let found = choose(patch, [0.0, 0.0], gray, expected, places, |_| 0.0)?;
            if found.score < MIN_SCORE || !found.unique {
                return None;
            }
            Some(Spotted {
                from: spot.at,
                to: pixels.of_point(found.point),
                score: found.score,
            })
        })
        .collect()
}

/// The move, turn, and growth most of the spots found, `spotted`, agree
/// on, where at least `MIN_AGREEING` and half of them do, within reason,
/// with the spots that agree, taking the point at `z` within
/// `CARRIED_REACH` of `expected`. Of as many agreeing on different moves,
/// the one taking the point nearest `expected` is taken.
fn agreed(
    spotted: &[Spotted],
    z: [f32; 2],
    expected: [f32; 2],
) -> Option<(Similarity, Vec<usize>)> {
    if spotted.len() < MIN_AGREEING {
        return None;
    }
    // Every spot alone, and every pair, as a guess, kept by how many agree.
    let mut guesses: Vec<Similarity> = spotted
        .iter()
        .map(|c| Similarity::shift(c.from, c.to))
        .collect();
    for i in 0..spotted.len() {
        for j in i + 1..spotted.len() {
            if let Some(guess) = Similarity::through(&[&spotted[i], &spotted[j]]) {
                guesses.push(guess);
            }
        }
    }
    let agreeing = |guess: &Similarity| -> Vec<usize> {
        (0..spotted.len())
            .filter(|i| guess.miss(&spotted[*i]) <= AGREEMENT)
            .collect()
    };
    let within_reason = |guess: &Similarity| {
        guess.turn().abs() <= MAX_SPOT_TURN
            && (1.0 / MAX_SPOT_GROWTH..=MAX_SPOT_GROWTH).contains(&guess.growth())
    };
    let off = |guess: &Similarity| {
        let at = guess.apply(z);
        (at[0] - expected[0]).hypot(at[1] - expected[1])
    };
    let best = guesses
        .iter()
        .filter(|g| within_reason(g) && off(g) <= CARRIED_REACH)
        .map(|g| (agreeing(g), *g))
        .max_by(|(a, ga), (b, gb)| a.len().cmp(&b.len()).then(off(gb).total_cmp(&off(ga))))?;
    let (agree, _) = best;
    if agree.len() < MIN_AGREEING || 2 * agree.len() < spotted.len() {
        return None;
    }
    let chosen: Vec<&Spotted> = agree.iter().map(|i| &spotted[*i]).collect();
    let fitted = Similarity::through(&chosen)?;
    (within_reason(&fitted) && off(&fitted) <= CARRIED_REACH).then_some((fitted, agree))
}

/// Where the point at `z`, in pixels, went with the spots of `spotted`
/// that agree on `moved`.
fn carried_point(
    moved: Similarity,
    agree: &[usize],
    spotted: &[Spotted],
    pixels: Pixels,
    z: [f32; 2],
) -> Found {
    let score = agree.iter().map(|i| spotted[*i].score).sum::<f32>() / agree.len() as f32;
    Found {
        point: pixels.to_point(moved.apply(z)),
        turned: Turned {
            turn: moved.turn(),
            growth: moved.growth(),
        },
        score,
        round_trip: 0.0,
        unique: true,
        strayed: 0.0,
        evidence: super::Evidence::Carried,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_spots_around_a_point_agree_on_how_it_turned() {
        // Spots moved, turned 20 degrees, and grown a tenth about (100,
        // 50), with one gone astray.
        let (sin, cos) = 20f32.to_radians().sin_cos();
        let moved = |z: [f32; 2]| {
            let (dx, dy) = (z[0] - 100.0, z[1] - 50.0);
            [
                103.0 + 1.1 * (cos * dx - sin * dy),
                52.0 + 1.1 * (sin * dx + cos * dy),
            ]
        };
        let mut spotted: Vec<Spotted> = [[90.0, 40.0], [112.0, 45.0], [95.0, 62.0], [108.0, 58.0]]
            .into_iter()
            .map(|from| Spotted {
                from,
                to: moved(from),
                score: 0.9,
            })
            .collect();
        spotted.push(Spotted {
            from: [100.0, 35.0],
            to: [140.0, 10.0],
            score: 0.9,
        });
        let (fitted, agree) = agreed(&spotted, [100.0, 50.0], [100.0, 50.0]).unwrap();
        assert_eq!(agree, vec![0, 1, 2, 3]);
        assert!((fitted.turn() - 20.0).abs() < 0.01, "{fitted:?}");
        assert!((fitted.growth() - 1.1).abs() < 0.001, "{fitted:?}");
        let at = fitted.apply([100.0, 50.0]);
        assert!(
            (at[0] - 103.0).abs() < 0.01 && (at[1] - 52.0).abs() < 0.01,
            "{at:?}"
        );
        // Too few agreeing to go by.
        let none = agreed(&spotted[3..], [100.0, 50.0], [100.0, 50.0]);
        assert_eq!(none.map(|(_, a)| a), None);
    }
}
