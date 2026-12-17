//! A single elevated beam. Both cars run on it, coupled to the motor
//! in the middle, so the three parts can tilt separately on the incline.
use super::{BLUE, CREAM, DARK_BLUE, EDGE, RED, SHADOW, SILVER, SPACE, STEEL, WHITE, grid};
use crate::scene::{Canvas, Drawing};
use std::f64::consts::PI;

// The two level sections meet the grade with a horizontal tangent.
fn height(x: f64) -> f64 {
    let ramp = ((x - 204.) / 536.).clamp(0., 1.);
    414. + 42. * (ramp * PI).cos()
}

fn support(p: &mut Drawing, column: i32) {
    let (x, base) = grid::ground_point(f64::from(column), f64::from(grid::RAIL_ROW));
    let top = height(x) + 14.;
    p.at(x, top, 1., |p| {
        let h = base - top;
        p.oval(STEEL, 15., h + 3., 68., 7.);
        p.rect(SPACE, -25., h - 7., 50., 12., 1.);
        p.rect(SHADOW, -25., h - 7., 50., 3., 1.);
        p.rect(SPACE, -23., -3., 46., 10., 2.);
        p.rect(SILVER, -19., 7., 38., 6., 1.);
        p.rect(SPACE, -18., h * 0.53, 36., 8., 1.);
        for side in [-1., 1.] {
            p.polygon(
                SPACE,
                &[
                    (side * 4., 13.),
                    (side * 14., 13.),
                    (side * 24., h - 7.),
                    (side * 11., h - 7.),
                ],
            );
            p.line(SHADOW, 3., (side * 10., 14.), (side * 19., h - 10.));
        }
    });
}

pub(super) fn beam(p: &mut Drawing) {
    for column in grid::RAIL_FEET {
        support(p, column);
    }
    // The continuous silver rail, with a toothed rack down its spine.
    for (y, w, c) in [
        (6., 22., SPACE),
        (6., 17., STEEL),
        (1., 7., SILVER),
        (-1., 3., WHITE),
        (10., 3., SHADOW),
    ] {
        let edge = |i, dy| {
            let x = f64::from(i) * 12.;
            (x, height(x) + y + dy)
        };
        let profile: Vec<_> = (0..=80)
            .map(|i| edge(i, w / 2.))
            .chain((0..=80).rev().map(|i| edge(i, -w / 2.)))
            .collect();
        p.polygon(c, &profile);
    }
    for i in 0..160 {
        let x = f64::from(i) * 6.;
        p.line(SPACE, 2., (x, height(x) - 3.), (x, height(x) - 6.));
    }
    for i in 0..8 {
        let x = 27. + f64::from(i) * 132.;
        p.rect(SHADOW, x - 1., height(x) - 2., 2., 17., 0.);
        for dx in [-7., 7.] {
            p.dot(SHADOW, x + dx, height(x + dx) + 6., 2.);
        }
    }
}

fn car(p: &mut Drawing, battery: bool) {
    // A long low windscreen, with the driver's seat just visible inside.
    p.path(SPACE, "M20 -9 V-78 H120 L198 -33 V-9Z");
    p.path(WHITE, "M22 -74 H100 V-39 H191 V-23 H22Z");
    p.path(DARK_BLUE, "M103 -74 H119 L185 -38 H103Z");
    p.path(0x1789ce, "M108 -70 H117 L171 -41 H108Z");
    p.path(
        0x78eeff,
        "M117 -68 L144 -54 L131 -41 H117 L134 -55Z M158 -48 L150 -41 \
         H140 L151 -52Z",
    );
    p.path(DARK_BLUE, "M109 -63 H116 L120 -51 H129 V-41 H109Z");
    p.rect(SILVER, 92., -75., 11., 53., 1.);
    p.rect(WHITE, 93., -75., 6., 49., 1.);
    p.rect(SPACE, 18., -34., 174., 5., 0.);
    p.rect(WHITE, 17., -28., 178., 9., 1.);
    p.rect(STEEL, 18., -17., 174., 4., 1.);
    p.rect(BLUE, 108., -27., 24., 7., 2.);
    p.rect(RED, 168., -30., 28., 9., 3.);
    p.rect(CREAM, 183., -29., 12., 7., 2.);
    p.rect(SPACE, 40., -16., 32., 16., 3.);
    p.rect(SPACE, 143., -16., 32., 16., 3.);
    for x in [56., 159.] {
        p.rect(SHADOW, x - 12., -10., 24., 7., 2.);
    }
    // The light and power connection each replace a roof stud.
    for i in 1..5 {
        if battery && i == 1 {
            continue;
        }
        grid::stud(p, grid::center(20., i), -78., SILVER, WHITE);
    }
}

pub(super) struct Train {
    x: f64,
    direction: f64,
}

impl Train {
    pub(super) fn at(time: f32) -> Self {
        let (position, direction) = (f64::from(time) * 0.45).sin_cos();
        Self {
            x: 480. + 264. * position,
            direction,
        }
    }

    /// A cab rests on the beam at two points. Aim its floor along the
    /// chord between them, and use that pose for its lights as well.
    fn cab(&self, side: f64) -> (f64, f64) {
        let inner = height(self.x + side * 56.);
        let outer = height(self.x + side * 159.);
        let slope = (outer - inner) / (side * 103.);
        (inner - side * 56. * slope, slope.atan())
    }

    pub(super) fn draw(&self, p: &mut Drawing) {
        let x = self.x;
        for side in [-1., 1.] {
            let (y, angle) = self.cab(side);
            p.at(x, y, 1., |p| {
                p.rotate(angle, |p| {
                    if side < 0. {
                        p.mirror(|p| car(p, true));
                        // Battery pack and its little loop of power cable.
                        p.stroke(SPACE, 3., "M-30 -77 C-19 -101 -2 -105 1 -71");
                        p.stroke(
                            SHADOW,
                            3.,
                            "M-78 -64 L-83 -56 L-78 -48 M-35 -64 L-30 -56 L-35 -48 M-67 -49 \
                             H-61 V-63 H-68 V-56 H-62 M-55 -63 L-50 -49 L-45 -63",
                        );
                        p.rect(RED, -57., -88., 13., 10., 3.);
                    } else {
                        car(p, false);
                        p.rect(SPACE, 48., -71., 39., 31., 2.);
                        p.rect(BLUE, 51., -68., 33., 24., 2.);
                        p.path(
                            0x38beed,
                            "M52 -68 H72 L58 -44 H52Z M80 -68 H84 L69 -44 H65Z",
                        );
                        p.rect(SPACE, 20., -56., 28., 5., 0.);
                        p.rect(EDGE, 24., -86., 12., 8., 2.);
                    }
                });
            });
        }
        p.at(x, height(x), 1., |p| {
            p.rect(SPACE, -21., -53., 42., 51., 4.);
            p.rect(SILVER, -15., -73., 30., 57., 3.);
            p.rect(WHITE, -11., -73., 22., 57., 3.);
            p.rect(SHADOW, -10., -13., 20., 9., 2.);
            p.rect(BLUE, -7., -79., 14., 9., 3.);
            for i in 0..3 {
                p.rect(STEEL, -7., -52. + f64::from(i) * 7., 14., 3., 1.);
            }
        });
    }

    pub(super) fn lights(&self, canvas: &mut Canvas, time: f32) {
        for side in [-1., 1.] {
            let (y, angle) = self.cab(side);
            let (sin, cos) = angle.sin_cos();
            let lamp = |dx: f64, dy: f64| {
                (
                    ((self.x + dx * cos - dy * sin) / 960.) as f32,
                    ((y + dx * sin + dy * cos) / 540.) as f32,
                )
            };
            let light = if side * self.direction > 0. {
                [1.65, 1.18, 0.58]
            } else {
                [1.2, 0.025, 0.006]
            };
            canvas.lamp(lamp(side * 187., -25.), 0.047, light);
            if side < 0. && (time * 1.5).fract() < 0.45 {
                canvas.lamp(lamp(-50., -83.), 0.042, [1.8, 0.13, 0.015]);
            }
        }
    }
}
