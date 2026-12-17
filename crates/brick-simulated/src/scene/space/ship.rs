//! LL 24. One projected model for the airframe, markings, engines and
//! navigation lights. Coordinates are studs along and across the wing,
//! and plate heights above it. Positive y is the wing nearest the camera.
use super::{
    AMBER, BLUE, Buddy, CREAM, Canvas, DARK_BLUE, Drawing, EDGE, RED, SHADOW, SILVER, SPACE, STEEL,
    WHITE, YELLOW,
    grid::{PITCH, PLATE, STUD_HEIGHT, STUD_RADIUS},
};

type Point = (f64, f64);

const SCALE: f64 = 0.76;
const ENGINE_X: f64 = -9.;
const ENGINE_ROW: i32 = 6;
const ENGINE_Z: f64 = 4.;
const GREEN: u32 = 0x48f69d;

pub(super) struct Flight {
    center: Point,
    bank: f64,
    elevation: f64,
}

impl Flight {
    pub(super) fn at(time: f32) -> Self {
        let t = f64::from(time) * 0.62;
        let drift = t.sin();
        Self {
            center: (503. + 21. * drift, 140. - 5. * drift * drift),
            bank: -0.285 + 0.048 * t.cos(),
            elevation: 0.56 + 0.041 * drift,
        }
    }

    fn project(&self, x: f64, y: f64, z: f64) -> Point {
        let (sin, cos) = 0.7_f64.sin_cos();
        let (up, flat) = self.elevation.sin_cos();
        (
            PITCH * (x * cos - y * sin),
            PITCH * (x * sin + y * cos) * up - PLATE * z * flat,
        )
    }

    fn face<const N: usize>(&self, p: &mut Drawing, color: u32, vertices: [(f64, f64, f64); N]) {
        p.polygon(color, &vertices.map(|(x, y, z)| self.project(x, y, z)));
    }

    fn deck<const N: usize>(&self, p: &mut Drawing, color: u32, z: f64, vertices: [Point; N]) {
        p.polygon(color, &vertices.map(|(x, y)| self.project(x, y, z)));
    }

    // A circular stud projects to an ellipse. Its base and lid share
    // the exact center of a cell, regardless of the ship's bank.
    fn stud(&self, p: &mut Drawing, i: i32, j: i32, z: f64, side: u32, cap: u32) {
        let (x, y) = self.project(f64::from(i) + 0.5, f64::from(j) + 0.5, z);
        let r = STUD_RADIUS;
        let ry = r * self.elevation.sin();
        let h = STUD_HEIGHT * self.elevation.cos();
        p.oval(side, x, y, r, ry);
        p.rect(side, x - r, y - h, 2. * r, h, 0.);
        p.oval(cap, x, y - h, r, ry);
    }

    // A rectangular stack, with the forward and starboard faces visible.
    fn block(
        &self,
        p: &mut Drawing,
        (x, y, z): (f64, f64, f64),
        (length, width, height): (f64, f64, f64),
        colors: [u32; 3],
    ) {
        let (u, v, h) = (x + length, y + width, z + height);
        let [top, side, front] = colors;
        self.face(p, side, [(x, v, z), (u, v, z), (u, v, h), (x, v, h)]);
        self.face(p, front, [(u, y, z), (u, v, z), (u, v, h), (u, y, h)]);
        self.deck(p, top, h, [(x, y), (u, y), (u, v), (x, v)]);
    }

    fn wings(&self, p: &mut Drawing) {
        // Each side tapers by two studs per row. The smooth edge is
        // wide enough to contain the entire circumference of each stud.
        self.face(
            p,
            SHADOW,
            [(-4., 9., 0.), (12., 1., 0.), (12., 1., -2.), (-4., 9., -2.)],
        );
        self.face(
            p,
            STEEL,
            [(-7., 9., 0.), (-4., 9., 0.), (-4., 9., -2.), (-7., 9., -2.)],
        );
        self.face(
            p,
            STEEL,
            [
                (12., -1., 0.),
                (12., 1., 0.),
                (12., 1., -2.),
                (12., -1., -2.),
            ],
        );
        self.deck(
            p,
            SILVER,
            0.,
            [
                (-7., -9.),
                (-4., -9.),
                (12., -1.),
                (12., 1.),
                (-4., 9.),
                (-7., 9.),
            ],
        );
        for side in [-1., 1.] {
            self.deck(
                p,
                WHITE,
                0.,
                [(-4., 9. * side), (12., side), (10., side), (-6., 9. * side)],
            );
            // Two black and yellow tiles at each wing root.
            self.deck(
                p,
                YELLOW,
                0.,
                [
                    (-1., 3. * side),
                    (1., 3. * side),
                    (1., 5. * side),
                    (-1., 5. * side),
                ],
            );
            self.deck(
                p,
                SPACE,
                0.,
                [
                    (-1., 4. * side),
                    (1., 4. * side),
                    (1., 4.5 * side),
                    (-1., 4.5 * side),
                ],
            );
        }
        for j in -9..9 {
            for i in -7..12 {
                if exposed(i, j) {
                    self.stud(p, i, j, 0., 0x8491a8, 0xe4ebf2);
                }
            }
        }
        for (j, color) in [(-9, GREEN), (8, RED)] {
            self.block(
                p,
                (-7., f64::from(j), 0.),
                (1., 1., 1.),
                [color, color, WHITE],
            );
            self.stud(p, -7, j, 1., color, CREAM);
        }
    }

    fn hull(&self, p: &mut Drawing) {
        let blue = [EDGE, BLUE, DARK_BLUE];
        // Fuselage and the matching swept fins over the engine bay.
        self.block(p, (-8., -2., 0.), (16., 4., 3.), blue);
        self.face(p, DARK_BLUE, [(8., 2., 0.), (8., 2., 3.), (10., 2., 0.)]);
        self.face(
            p,
            BLUE,
            [(8., -2., 3.), (8., 2., 3.), (10., 2., 0.), (10., -2., 0.)],
        );
        self.block(p, (-8., -2., 3.), (8., 4., 6.), blue);
        self.fins(p);
        self.markings(p);
        self.canopy(p);
    }

    fn fins(&self, p: &mut Drawing) {
        for y in [-2., 1.] {
            let side = y + 1.;
            self.face(
                p,
                BLUE,
                [
                    (-8., side, 9.),
                    (-4., side, 9.),
                    (-8., side, 14.),
                    (-9., side, 14.),
                ],
            );
            self.face(
                p,
                EDGE,
                [
                    (-4., y, 9.),
                    (-4., side, 9.),
                    (-8., side, 14.),
                    (-8., y, 14.),
                ],
            );
            self.deck(
                p,
                SILVER,
                14.,
                [(-9., y), (-8., y), (-8., side), (-9., side)],
            );
            self.face(
                p,
                WHITE,
                [
                    (-8.4, side, 11.),
                    (-5.6, side, 11.),
                    (-6.4, side, 12.),
                    (-8.6, side, 12.),
                ],
            );
            self.face(
                p,
                RED,
                [
                    (-8.8, side, 13.),
                    (-7.2, side, 13.),
                    (-8., side, 14.),
                    (-9., side, 14.),
                ],
            );
        }
        for j in -2..2 {
            for i in -4..-2 {
                self.stud(p, i, j, 9., BLUE, 0x8cbfff);
            }
        }
        // A recessed intake with four louvers under the near fin.
        self.face(
            p,
            DARK_BLUE,
            [
                (-7.65, 2., 3.6),
                (-4.35, 2., 3.6),
                (-4.35, 2., 8.),
                (-7.65, 2., 8.),
            ],
        );
        for i in -8..-4 {
            let x = f64::from(i) + 0.5;
            self.face(
                p,
                EDGE,
                [
                    (x - 0.18, 2., 3.9),
                    (x + 0.18, 2., 3.9),
                    (x + 0.54, 2., 7.7),
                    (x + 0.18, 2., 7.7),
                ],
            );
        }
        self.face(
            p,
            0x0d4097,
            [(-8., 2., 0.), (8., 2., 0.), (8., 2., 0.5), (-8., 2., 0.5)],
        );
    }

    fn markings(&self, p: &mut Drawing) {
        let angle = self.axis_angle();
        let (x, y) = self.project(-2., 2., 6.);
        p.at(x, y, 1., |p| {
            p.rotate(angle, |p| {
                // The red comet and its gold planet.
                p.oval(AMBER, 0., 0., 15., 16.);
                p.oval(YELLOW, -2., -2., 13., 14.);
                p.stroke(WHITE, 3., "M-14 -2 C-53 24 32 -2 16 -11");
                p.path(RED, "M9 -12 L29 -18 L22 -2 L18 -7 L9 -4Z");
            });
        });
        let (x, y) = self.project(4., 2., 1.5);
        p.at(x, y, 1., |p| {
            p.rotate(angle, |p| {
                p.stroke(
                    WHITE,
                    3.5,
                    "M-28 -5 V5 H-20 M-15 -5 V5 H-7 M2 -5 H11 V0 H2 V5 H11 M18 -5 \
                     V1 H27 M26 -5 V5",
                );
            });
        });
    }

    fn canopy(&self, p: &mut Drawing) {
        let blue = [EDGE, BLUE, DARK_BLUE];
        let angle = self.axis_angle();
        // The stepped roof locks the back of the canopy to the cabin.
        self.block(p, (-2., -2., 9.), (2., 4., 2.), blue);
        for j in -2..2 {
            for i in -2..0 {
                self.stud(p, i, j, 11., BLUE, 0x8cbfff);
            }
        }
        self.face(
            p,
            AMBER,
            [(0., 2., 3.), (0., 2., 11.), (4., 2., 11.), (8., 2., 3.)],
        );
        self.face(
            p,
            YELLOW,
            [
                (0.25, 2., 3.6),
                (0.25, 2., 10.5),
                (4., 2., 10.5),
                (7.45, 2., 3.6),
            ],
        );
        self.deck(p, 0xffea65, 11., [(0., -2.), (4., -2.), (4., 2.), (0., 2.)]);
        self.face(
            p,
            0xf7ab28,
            [(4., -2., 11.), (4., 2., 11.), (8., 2., 3.), (8., -2., 3.)],
        );
        self.face(
            p,
            0xffdf39,
            [
                (4.2, -1.75, 10.6),
                (4.2, 1.75, 10.6),
                (7.8, 1.75, 3.4),
                (7.8, -1.75, 3.4),
            ],
        );
        self.face(
            p,
            CREAM,
            [
                (4.2, -1., 10.6),
                (4.2, 0., 10.6),
                (7.8, 1.25, 3.4),
                (7.8, 0.25, 3.4),
            ],
        );
        self.deck(p, CREAM, 11., [(4., -1.), (4., 0.), (0., -1.), (0., -2.)]);
        let (x, y) = self.project(2.35, 2., 7.);
        p.at(x, y, 0.246, |p| p.rotate(angle, |p| Buddy::Pilot.draw(p)));
        self.face(
            p,
            CREAM,
            [
                (4.7, 2., 8.7),
                (5.1, 2., 8.7),
                (6.2, 2., 4.4),
                (5.8, 2., 4.4),
            ],
        );
    }

    fn axis_angle(&self) -> f64 {
        let (x, y) = self.project(1., 0., 0.);
        y.atan2(x)
    }

    fn engine(&self, p: &mut Drawing, side: f64, flame: f64) {
        // A two-stud pylon supports each silver nacelle.
        self.block(
            p,
            (-7., f64::from(ENGINE_ROW) * side - 1., 0.),
            (4., 2., 2.),
            [SILVER, STEEL, SHADOW],
        );
        let (x, y) = self.project(ENGINE_X, f64::from(ENGINE_ROW) * side, ENGINE_Z);
        p.at(x, y, 1., |p| {
            p.rotate(self.axis_angle(), |p| {
                p.at(0., 0., flame, |p| {
                    p.path(0x267afa, "M0 -14 L-87 -2 L-51 3 L-69 9 L0 15Z");
                    p.path(0x53ecff, "M0 -10 L-76 0 L0 10Z");
                    p.path(WHITE, "M0 -6 L-50 0 L0 6Z");
                });
                // Bell, barrel and end cap share one centerline.
                p.path(STEEL, "M0 -23 L50 -14 V14 L0 23Z");
                p.path(SILVER, "M0 -23 L50 -14 V3 L0 6Z");
                p.path(WHITE, "M0 -18 L50 -11 V-6 L0 -9Z");
                p.oval(STEEL, 0., 0., 5., 23.);
                p.oval(0x9feeff, -1., 0., 3., 18.);
                p.rect(SHADOW, 43., -15., 45., 30., 5.);
                p.rect(SILVER, 43., -15., 45., 23., 5.);
                p.rect(WHITE, 43., -11., 45., 6., 3.);
                for x in [43., 55., 78.] {
                    p.oval(SHADOW, x, 0., 4., 16.);
                    p.oval(STEEL, x + 3., 0., 4., 16.);
                }
                p.rect(BLUE, 63., -15., 11., 30., 2.);
                p.rect(EDGE, 63., -12., 11., 12., 2.);
                p.path(STEEL, "M83 -15 L126 -6 V6 L83 15Z");
                p.path(WHITE, "M83 -15 L126 -6 V1 L83 2Z");
                p.oval(SILVER, 126., 0., 3., 6.);
            });
        });
    }

    pub(super) fn draw(&self, p: &mut Drawing, time: f32) {
        let flame = 0.72 + 0.075 * (f64::from(time) * 24.).sin();
        p.at(self.center.0, self.center.1, SCALE, |p| {
            p.rotate(self.bank, |p| {
                self.wings(p);
                self.engine(p, -1., flame);
                self.hull(p);
                self.engine(p, 1., flame);
            });
        });
    }

    pub(super) fn lights(&self, canvas: &mut Canvas, time: f32) {
        let (sin, cos) = self.bank.sin_cos();
        let lamp = |x, y, z| {
            let (u, v) = self.project(x, y, z);
            (
                ((self.center.0 + SCALE * (u * cos - v * sin)) / 960.) as f32,
                ((self.center.1 + SCALE * (u * sin + v * cos)) / 540.) as f32,
            )
        };
        canvas.lamp(
            lamp(ENGINE_X, f64::from(ENGINE_ROW), ENGINE_Z),
            0.068,
            [0.23, 0.6, 1.],
        );
        if (time * 1.5).fract() < 0.35 {
            canvas.lamp(lamp(-6.5, 8.5, 1.), 0.036, [1.8, 0.08, 0.005]);
            canvas.lamp(lamp(-6.5, -8.5, 1.), 0.036, [0.08, 1., 0.05]);
        }
    }
}

fn exposed(i: i32, j: i32) -> bool {
    // Mirror row numbers about the seam between the two wing plates.
    let row = if j < 0 { -1 - j } else { j };
    // The white leading strip starts at x + 2|y| = 12. Keep
    // the whole 1×1 cell on the silver side of that diagonal.
    let on_wing = i + 1 + 2 * (row + 1) <= 12;
    let hull = row < 2;
    let pylon = (ENGINE_ROW - 1..=ENGINE_ROW).contains(&row) && i < -3;
    let stripe = (3..5).contains(&row) && (-1..1).contains(&i);
    let light = row == 8 && i == -7;
    on_wing && !(hull || pylon || stripe || light)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wing_studs_clear_the_edge_and_both_engine_mounts() {
        for j in 0..9 {
            for i in -7..12 {
                assert_eq!(exposed(i, j), exposed(i, -1 - j));
                let x = f64::from(i) + 0.5;
                let y = f64::from(j) + 0.5;
                let clearance = (12. - x - 2. * y) / 5_f64.sqrt();
                let pylon = x < -3. && (y - f64::from(ENGINE_ROW)).abs() < 1.;
                let light = x < -6. && y > 8.;
                let tile = x.abs() < 1. && (y - 4.).abs() < 1.;
                let fits = y > 2. && clearance >= STUD_RADIUS / PITCH && !pylon && !light && !tile;
                assert_eq!(exposed(i, j), fits, "cell ({i}, {j})");
            }
        }
    }
}
