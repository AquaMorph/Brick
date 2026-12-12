//! Dimensions in LDraw units. Model coordinates here are relative to the
//! corner of a part. Apply the camera scale only after laying out the part.
use super::{BLUE, DARK_BLUE, Drawing, EDGE, SHADOW, SPACE, STEEL};

pub(super) const PITCH: f64 = 20.;
pub(super) const PLATE: f64 = 8.;
pub(super) const STUD_RADIUS: f64 = 6.;
pub(super) const STUD_HEIGHT: f64 = 4.;

pub(super) fn center(left: f64, i: i32) -> f64 {
    left + (f64::from(i) + 0.5) * PITCH
}

// The front elevation shows just the lip of the top of a stud.
pub(super) fn stud(p: &mut Drawing, x: f64, y: f64, side: u32, top: u32) {
    let r = STUD_RADIUS;
    let h = STUD_HEIGHT;
    p.oval(side, x, y, r, 1.25);
    p.rect(side, x - r, y - h, 2. * r, h, 0.);
    p.oval(top, x, y - h, r, 1.25);
}

pub(super) fn beam(p: &mut Drawing, left: f64, top: f64, n: i32) {
    let width = PITCH * f64::from(n);
    p.rect(DARK_BLUE, left, top, width, 3. * PLATE, 1.);
    p.rect(BLUE, left, top, width, 20., 1.);
    p.rect(EDGE, left, top, width, 2., 1.);
    // One recessed hole directly under each stud, including the end studs.
    for i in 0..n {
        let x = center(left, i);
        let y = top + 10.;
        p.dot(EDGE, x, y + 0.5, 5.25);
        p.dot(DARK_BLUE, x, y - 0.4, 5.25);
        p.dot(SPACE, x, y, 4.);
    }
}

// Project the landing tile, studs and their occupants from one grid.
pub(super) const RAIL_ROW: i32 = 18;
pub(super) const RAIL_FEET: [i32; 5] = [-8, -4, 0, 4, 8];
const EYE_HEIGHT: f64 = 6.7;
const FOCAL_LENGTH: f64 = 500.;

fn ground_pitch(row: f64) -> f64 {
    FOCAL_LENGTH / (28. - row)
}

pub(super) fn ground_point(col: f64, row: f64) -> (f64, f64) {
    let pitch = ground_pitch(row);
    (470. + col * pitch, 181. + EYE_HEIGHT * pitch)
}

// A printed landing tile, ten studs square. Lay the marking out in
// the tile's own coordinates so it follows the same perspective.
fn landing_tile(p: &mut Drawing) {
    let print = |p: &mut Drawing, color, points: &[(f64, f64)]| {
        let projected: Vec<_> = points
            .iter()
            .map(|&(x, y)| ground_point(x + 0.5, y + 9.5))
            .collect();
        p.polygon(color, &projected);
    };
    let octagon = |p: &mut Drawing, color, r: f64| {
        let a = r * (2_f64.sqrt() - 1.);
        print(
            p,
            color,
            &[
                (-r, -a),
                (-a, -r),
                (a, -r),
                (r, -a),
                (r, a),
                (a, r),
                (-a, r),
                (-r, a),
            ],
        );
    };
    print(p, 0x9c99a8, &[(-5., -5.), (5., -5.), (5., 5.), (-5., 5.)]);
    octagon(p, 0xffd16e, 4.75);
    octagon(p, 0x777d96, 4.42);
    print(
        p,
        0xffefd6,
        &[
            (-2., -2.6),
            (-1., -2.6),
            (-1., -0.5),
            (1., -0.5),
            (1., -2.6),
            (2., -2.6),
            (2., 2.6),
            (1., 2.6),
            (1., 0.5),
            (-1., 0.5),
            (-1., 2.6),
            (-2., 2.6),
        ],
    );
}

pub(super) fn ground(p: &mut Drawing) {
    p.gradient(294., 540., [0x978b98, 0xccc2bd, 0x989aad]);
    landing_tile(p);
    // The craters are smooth molded regions. Keep their rims clear.
    let craters = [
        (263., 351., 0.48),
        (676., 348., 0.66),
        (121., 390., 0.86),
        (778., 454., 0.83),
        (963., 507., 0.61),
        (184., 526., 0.51),
    ];
    for row in 6..=RAIL_ROW {
        let pitch = ground_pitch(f64::from(row));
        let r = pitch * STUD_RADIUS / PITCH;
        let h = pitch * STUD_HEIGHT / PITCH;
        let ry = r * EYE_HEIGHT * pitch / FOCAL_LENGTH;
        for col in -22..=22 {
            let (x, y) = ground_point(f64::from(col), f64::from(row));
            if (row <= 14 && (-4..=5).contains(&col))
                || (row == RAIL_ROW && RAIL_FEET.contains(&col))
                || craters.iter().any(|&(cx, cy, s)| {
                    ((x - cx) / (101. * s + r)).powi(2) + ((y - cy) / (28. * s + ry + h)).powi(2)
                        < 1.
                })
            {
                continue;
            }
            p.oval(0x9796a5, x + r * 0.4, y, r * 1.16, ry);
            p.oval(0x868ba1, x, y, r, ry);
            p.rect(0xa2a4b5, x - r, y - h, 2. * r, h, 0.);
            p.oval(0xd1cbd0, x, y - h, r, ry);
        }
    }
    for (x, y, s) in craters {
        p.at(x, y, s, |p| {
            p.path(
                STEEL,
                "M-96 10 L-62 -7 Q-51 -23 -5 -22 Q46 -24 57 -9 L97 12 \
                 Q24 37 -96 10Z",
            );
            p.path(
                0xe2e1de,
                "M-97 10 L-64 -10 Q-50 -24 1 -24 Q48 -24 59 -10 L78 5 L45 1 \
                 Q7 18 -46 2Z",
            );
            p.oval(SHADOW, 0., -10., 48., 10.);
            p.oval(STEEL, 8., -7., 36., 6.);
        });
    }
}
