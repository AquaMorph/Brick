//! Draws a pose of Buddy, filling the logo's shapes from their outlines as
//! `icon.rs` does once the pose has moved them.

use super::{Eyes, KEY_RATE, Pose, Prop, ROOM, Routine, Screen};
use crate::icon::{self, BUDDY_BOUNDS};

type Point = [f32; 2];
/// Outlines in the units of Buddy's drawing, all turned the same way.
type Outlines = Vec<Vec<Point>>;

/// The colors a drawing is made in, as RGB.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Colors {
    /// The handle, feet, face, and props.
    pub details: [u8; 3],
    /// The box. The gaps cut through the feet too when it is the color of
    /// the details, as in the one color logo.
    pub front: [u8; 3],
    /// What shows through Buddy's cutouts, for the drawing shown. `None` for
    /// an onion skin, which has whatever is behind it show.
    pub behind: Option<[u8; 3]>,
}

/// A drawing of Buddy with [`ROOM`] around it.
pub(crate) struct Drawing {
    pub size: [usize; 2],
    /// How far in the logo's bounds start, in pixels.
    pub inset: [usize; 2],
    /// RGBA pixels with the color multiplied by the alpha.
    pub pixels: Vec<[u8; 4]>,
}

/// How much of each pixel something covers, from 0 to 1.
struct Grid {
    size: [usize; 2],
    offset: Point,
    scale: f32,
    cover: Vec<f32>,
}

impl Grid {
    /// Brings the pixels under `outlines` as close to `value` as they are
    /// covered, less where `strength` is under 1.
    fn paint(&mut self, outlines: &Outlines, value: f32, strength: f32) {
        let placed = icon::placed(outlines.clone(), self.offset, self.scale);
        icon::paint_coverage(self.size[0], self.size[1], &placed, |at, covered| {
            self.cover[at] += (value - self.cover[at]) * covered * strength;
        });
    }
    fn add(&mut self, outlines: &Outlines) {
        self.paint(outlines, 1.0, 1.0);
    }
    fn cut(&mut self, outlines: &Outlines) {
        self.paint(outlines, 0.0, 1.0);
    }
}

/// Buddy `at` seconds into `routine`, at `scale` pixels to a unit.
pub(crate) fn draw(routine: &Routine, at: f64, scale: f32, colors: Colors) -> Drawing {
    let time = (at * KEY_RATE) as f32;
    let pose = routine.pose(time);
    let over = time <= 0.0 || at >= routine.seconds();
    let prop = if over { Prop::Nothing } else { routine.prop };

    // Whole pixels of room, so at rest Buddy is on the pixels the logo is.
    let [up, side, down] = ROOM.map(|room| (room * scale).ceil() as usize);
    let [left, top, width, height] = BUDDY_BOUNDS;
    let size = [
        (width * scale).ceil() as usize + 2 * side,
        (height * scale).ceil() as usize + up + down,
    ];
    let grid = || Grid {
        size,
        offset: [side as f32 / scale - left, up as f32 / scale - top],
        scale,
        cover: vec![0.0; size[0] * size[1]],
    };
    let shapes = Shapes {
        body: Body::new(&pose),
        pose: &pose,
        scale,
    };

    let (mut back, mut details, mut front, mut face, mut props) =
        (grid(), grid(), grid(), grid(), grid());
    let limbs = shapes.limbs();
    let lid = shapes.lid();
    let faces = shapes.faces();
    let mut solid = grid();
    solid.add(&joined([&limbs, &lid, &faces, &shapes.opening()]));

    if prop == Prop::Balloon {
        shapes.balloon(time, &mut back);
    }
    // Parts of a color are one shape, so no seam shows where they meet.
    if colors.details == colors.front {
        front.add(&joined([&limbs, &lid, &faces]));
    } else {
        details.add(&limbs);
        front.add(&joined([&lid, &faces]));
    }
    if prop == Prop::Apple {
        let (apple, halo) = shapes.apple(time);
        front.cut(&halo);
        face.add(&apple);
        // It falls behind the front of the box.
        face.cut(&faces);
        front.add(&faces);
    }
    let gaps = shapes.gaps();
    front.cut(&gaps);
    face.cut(&gaps);
    let glass = shapes.glass();
    let cutouts = joined([&glass, &shapes.buttons()]);
    front.cut(&cutouts);
    details.cut(&cutouts);

    // The face stays within the screen.
    let (mut shown, mut within) = (grid(), grid());
    within.add(&glass);
    shapes.screen(time, &mut shown);
    for ((face, shown), within) in face.cover.iter_mut().zip(&shown.cover).zip(&within.cover) {
        *face = face.max(shown * within);
    }
    match prop {
        Prop::Glint => shapes.glint(time, &mut props),
        Prop::Hearts => shapes.hearts(time, &mut props),
        Prop::Snores => shapes.snores(time, &mut props),
        Prop::Clap => shapes.clap(time, &mut props),
        Prop::Nothing | Prop::Balloon | Prop::Apple => {}
    }

    let mark = Some(colors.details);
    let layers = [
        (&back, mark),
        (&solid, colors.behind),
        (&details, mark),
        (&front, Some(colors.front)),
        (&face, mark),
        (&props, mark),
    ];
    let pixels = (0..size[0] * size[1])
        .map(|at| {
            let mut pixel = [0.0f32; 4];
            for (grid, color) in &layers {
                let (Some([r, g, b]), cover) = (*color, grid.cover[at]) else {
                    continue;
                };
                for (channel, value) in pixel.iter_mut().zip([r, g, b, 255]) {
                    *channel += (f32::from(value) / 255.0 - *channel) * cover;
                }
            }
            pixel.map(icon::byte)
        })
        .collect();
    Drawing {
        size,
        inset: [side, up],
        pixels,
    }
}

/// Where the middle of the back of the lid is in `pose`, which the handle
/// trails behind.
pub(super) fn lid_top(pose: &Pose) -> Point {
    Body::new(pose).place([138.0, 78.0])
}

fn rotated([x, y]: Point, degrees: f32) -> Point {
    let (sin, cos) = degrees.to_radians().sin_cos();
    [x * cos - y * sin, x * sin + y * cos]
}

/// Moves points of the drawing as a pose moves Buddy.
struct Body {
    pose: Pose,
    /// The middle of the box's front, and half its width, which narrows as
    /// the box turns away.
    middle: f32,
    half: f32,
}

impl Body {
    fn new(pose: &Pose) -> Self {
        let turned = pose.depth[0].abs();
        Body {
            pose: *pose,
            middle: 138.0 - pose.depth[0] / 2.0,
            half: if turned > 36.0 {
                76.0 - (turned - 36.0) * 0.6
            } else {
                76.0 + (1.0 - turned / 36.0) * 8.0
            },
        }
    }

    /// A point that moves with all of Buddy, as its feet do.
    fn ground(&self, [x, y]: Point) -> Point {
        let Pose { pivot, turn, .. } = self.pose;
        let [x, y] = rotated([x - pivot[0], y - pivot[1]], turn);
        [x + pivot[0] + self.pose.x, y + pivot[1] - self.pose.y]
    }

    /// A point of the box.
    fn place(&self, [x, y]: Point) -> Point {
        let pose = &self.pose;
        let tall = 1.0 + pose.stretch;
        let up = (206.0 - y) * tall;
        let across = (x - self.middle) / tall.max(0.3).sqrt() + pose.lean * up / 102.0;
        let [x, y] = rotated([across, -up], pose.box_turn);
        self.ground([self.middle + x + pose.box_x, 206.0 + y - pose.box_y])
    }

    /// Where `x` on the logo's front is on this one.
    fn across(&self, x: f32) -> f32 {
        self.middle + (x - 120.0) * self.half / 76.0
    }

    /// A point of the box's front, as the logo has it.
    fn front(&self, [x, y]: Point) -> Point {
        self.place([self.across(x), y])
    }
}

fn joined<'a>(parts: impl IntoIterator<Item = &'a Outlines>) -> Outlines {
    parts.into_iter().flatten().cloned().collect()
}

/// Points along a curve from `a` to `b` through the control point `c`.
fn curve(a: Point, c: Point, b: Point) -> impl Iterator<Item = Point> {
    (0..=16).map(move |step| {
        let t = step as f32 / 16.0;
        let u = 1.0 - t;
        [0, 1].map(|i| u * u * a[i] + 2.0 * u * t * c[i] + t * t * b[i])
    })
}

fn heart([x, y]: Point, r: f32) -> Vec<Point> {
    // Down the right side from the notch, and up the left.
    let half = [
        ([0.0, -0.45], [0.35, -1.15], [0.85, -1.0]),
        ([0.85, -1.0], [1.45, -0.75], [1.2, -0.1]),
        ([1.2, -0.1], [0.9, 0.45], [0.0, 1.0]),
    ];
    let right: Vec<Point> = half
        .into_iter()
        .flat_map(|(a, c, b)| curve(a, c, b))
        .collect();
    let left = right.iter().rev().map(|[x, y]| [-x, *y]);
    right
        .iter()
        .copied()
        .chain(left)
        .map(|[hx, hy]| [x + hx * r, y + hy * r])
        .collect()
}

/// Buddy's shapes, moved by its pose.
struct Shapes<'a> {
    body: Body,
    pose: &'a Pose,
    /// Pixels to a unit, which round parts are drawn finely enough for.
    scale: f32,
}

impl Shapes<'_> {
    fn filled(corners: Vec<Point>) -> Outlines {
        vec![icon::turned(corners)]
    }

    fn disc(&self, center: Point, radius: f32) -> Outlines {
        Self::filled(icon::circle(center, radius.max(0.0), self.scale))
    }

    fn line(&self, points: &[Point], width: f32) -> Outlines {
        icon::round_line(points, width / 2.0, self.scale, false)
            .into_iter()
            .map(icon::turned)
            .collect()
    }

    /// A shape grown by `grow` on every side with rounded corners.
    fn slab(&self, corners: &[Point], grow: f32) -> Outlines {
        let mut outlines = Self::filled(corners.to_vec());
        outlines.extend(
            icon::round_line(corners, grow, self.scale, true)
                .into_iter()
                .map(icon::turned),
        );
        outlines
    }

    /// Four corners grown by `grow` with rounded corners, as one outline.
    fn rounded(&self, corners: [Point; 4], grow: f32) -> Vec<Point> {
        let corners = icon::turned(corners.to_vec());
        // The way out of the shape from the edge between two corners.
        let out = |from: Point, to: Point| (from[0] - to[0]).atan2(to[1] - from[1]);
        let steps = icon::steps(grow, self.scale) as f32;
        let mut outline = Vec::new();
        for (n, &corner) in corners.iter().enumerate() {
            let (before, after) = (corners[(n + 3) % 4], corners[(n + 1) % 4]);
            // Around the corner from square to one edge to square to the next.
            let from = out(before, corner);
            let bend = (out(corner, after) - from).rem_euclid(std::f32::consts::TAU);
            let count = (steps * bend / std::f32::consts::TAU).round().max(1.0) as usize;
            outline.extend((0..=count).map(|step| {
                let angle = from + bend * step as f32 / count as f32;
                [
                    corner[0] + grow * angle.cos(),
                    corner[1] + grow * angle.sin(),
                ]
            }));
        }
        icon::turned(outline)
    }

    fn boxed(&self, corners: [Point; 4], grow: f32) -> Outlines {
        self.slab(&corners.map(|corner| self.body.place(corner)), grow)
    }

    /// The feet and the handle.
    fn limbs(&self) -> Outlines {
        let (body, pose) = (&self.body, self.pose);
        let mut outlines = Vec::new();
        for (side, rest) in [81.0, 161.0].into_iter().enumerate() {
            let hip = body.across(rest);
            let foot = rest + (hip - rest) * pose.step;
            let sole = |x: f32| {
                let [x, y] = rotated([x, -8.0], pose.feet_turn[side]);
                body.ground([foot + x, 228.0 - pose.feet_up[side] + y])
            };
            // The leg goes up into the box, so it shows as the box rises.
            let top = |x: f32| body.place([hip + x, 200.0]);
            let leg = [top(-5.0), top(5.0), sole(5.0), sole(-5.0)];
            outlines.push(self.rounded(leg, 8.0));
        }

        // The handle stands on the lid and turns with it.
        let (sin, cos) = pose.lid.to_radians().sin_cos();
        let [deep, back] = pose.depth;
        let at = |[u, v]: Point| {
            let tall = v * (1.0 + pose.handle[1] / 42.0);
            let x = body.middle + deep + (u - 2.0) * body.half / 76.0 + 2.0 - cos * deep * 0.5
                + sin * tall * deep / 46.0
                + pose.handle[0] * v / 42.0;
            let y = 104.0 - back + cos * back * 0.5
                - sin * 24.0
                - cos * tall
                - sin * tall * back / 46.0;
            body.place([x, y])
        };
        let [a, b, c, d, e] = [
            [-28.0, -1.0],
            [-30.0, 41.0],
            [2.0, 41.0],
            [34.0, 41.0],
            [32.0, -1.0],
        ]
        .map(at);
        let handle: Vec<Point> = curve(a, b, c).chain(curve(c, d, e).skip(1)).collect();
        outlines.extend(self.line(&handle, 12.0));
        outlines
    }

    /// The left and right edges of the front.
    fn edges(&self) -> [f32; 2] {
        [
            self.body.middle - self.body.half,
            self.body.middle + self.body.half,
        ]
    }

    /// The top of the box, which opens on a hinge along its back.
    fn lid(&self) -> Outlines {
        let [left, right] = self.edges();
        let [deep, back] = self.pose.depth;
        let (sin, cos) = self.pose.lid.to_radians().sin_cos();
        let hinge = 104.0 - back;
        let (x, y) = (deep - cos * deep, hinge + cos * back - sin * 48.0);
        let corners = [
            [left + deep, hinge],
            [right + deep, hinge],
            [right + x, y],
            [left + x, y],
        ];
        self.boxed(corners, 6.0)
    }

    /// The inside of the box, seen where the lid is open.
    fn opening(&self) -> Outlines {
        let [left, right] = self.edges();
        let [deep, back] = self.pose.depth;
        let hinge = 104.0 - back;
        let corners = [
            [left + deep, hinge],
            [right + deep, hinge],
            [right, 104.0],
            [left, 104.0],
        ];
        self.boxed(corners, 4.0)
    }

    /// The side that faces the viewer, if one does: its edge of the front.
    fn side(&self) -> Option<f32> {
        let [left, right] = self.edges();
        let deep = self.pose.depth[0];
        (deep.abs() >= 8.0).then_some(if deep > 0.0 { right } else { left })
    }

    /// The front and side of the box.
    fn faces(&self) -> Outlines {
        let [left, right] = self.edges();
        let [deep, back] = self.pose.depth;
        let front = [[left, 104.0], [right, 104.0], [right, 206.0], [left, 206.0]];
        let mut outlines = self.boxed(front, 6.0);
        if let Some(edge) = self.side() {
            let side = [
                [edge, 104.0],
                [edge + deep, 104.0 - back],
                [edge + deep, 206.0 - back],
                [edge, 206.0],
            ];
            outlines.extend(self.boxed(side, 6.0));
        }
        outlines
    }

    /// The gaps between the faces, and between the box and its feet.
    fn gaps(&self) -> Outlines {
        let [left, right] = self.edges();
        let [deep, back] = self.pose.depth;
        let place = |points: &[Point]| -> Vec<Point> {
            points.iter().map(|point| self.body.place(*point)).collect()
        };
        let mut outlines = match self.side() {
            Some(edge) => {
                let far = if deep > 0.0 {
                    left - 10.0
                } else {
                    right + 10.0
                };
                // On past the corner, as the logo's gap goes.
                let end = [edge + deep * 46.0 / 36.0, 104.0 - back * 33.0 / 26.0];
                let mut top = self.line(&place(&[[far, 104.0], [edge, 104.0], end]), 7.0);
                top.extend(self.line(&place(&[[edge, 104.0], [edge, 216.0]]), 7.0));
                top
            }
            None => self.line(&place(&[[left - 10.0, 104.0], [right + 10.0, 104.0]]), 7.0),
        };
        let bottom = [[60.0, 212.0], [184.0, 212.0]].map(|point| self.body.front(point));
        outlines.extend(self.line(&bottom, 7.0));
        outlines
    }

    /// The screen.
    fn glass(&self) -> Outlines {
        let glass = icon::rounded_rect([56.0, 118.0, 102.0, 70.0], 12.0, self.scale);
        self.on_front(vec![glass])
    }

    fn buttons(&self) -> Outlines {
        let mut outlines = self.disc(self.body.front([178.0, 136.0]), 11.0 * self.pose.button);
        outlines.extend(self.disc(self.body.front([178.0, 166.0]), 7.0));
        outlines
    }

    /// Outlines drawn on the logo's front, as this one has them.
    fn on_front(&self, outlines: Outlines) -> Outlines {
        outlines
            .into_iter()
            .map(|outline| {
                let moved = outline.into_iter().map(|point| self.body.front(point));
                icon::turned(moved.collect())
            })
            .collect()
    }

    /// What the screen shows, `time` drawings into the act.
    fn screen(&self, time: f32, grid: &mut Grid) {
        match self.pose.screen {
            Screen::Face => {
                let mut face = self.eyes();
                face.extend(self.mouth());
                grid.add(&self.on_front(face));
            }
            Screen::Off => {}
            Screen::Line => {
                let warm = ((time - 8.0) / 2.0).clamp(0.0, 1.0);
                let wide = 45.0 * (warm * 2.0 + 0.15).min(1.0);
                let tall = 2.0 + 20.0 * (warm - 0.5).max(0.0);
                grid.add(&self.on_front(vec![rect(
                    107.0 - wide,
                    153.0 - tall,
                    2.0 * wide,
                    2.0 * tall,
                )]));
            }
            Screen::Snow => {
                let mut seed = (time.max(0.0) as u32).wrapping_mul(7919).wrapping_add(13);
                let mut snow = Vec::new();
                for row in 0..10u8 {
                    for column in 0..13u8 {
                        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                        if (seed >> 16) % 100 < 46 {
                            let (x, y) = (f32::from(column) * 8.0, f32::from(row) * 7.0);
                            snow.push(rect(56.0 + x, 118.0 + y, 8.0, 7.0));
                        }
                    }
                }
                grid.add(&self.on_front(snow));
            }
            Screen::Slate => {
                grid.add(&self.on_front(vec![rect(50.0, 112.0, 114.0, 25.0)]));
                let stripes = (0..6u8).map(|n| {
                    let x = 40.0 + 24.0 * f32::from(n);
                    vec![
                        [x, 137.0],
                        [x + 12.0, 137.0],
                        [x + 26.0, 112.0],
                        [x + 14.0, 112.0],
                    ]
                });
                grid.cut(&self.on_front(stripes.collect()));
                // The slate's lines, and the first take.
                let mut written = self.line(&[[70.0, 154.0], [102.0, 154.0]], 5.0);
                written.extend(self.line(&[[70.0, 171.0], [92.0, 171.0]], 5.0));
                written.extend(self.line(&digit(1, [133.0, 163.0]), 7.0));
                grid.add(&self.on_front(written));
            }
            Screen::Leader => {
                let counted = ((time - 1.0) / 12.0).clamp(0.0, 2.999);
                let sweep = counted.fract() * std::f32::consts::TAU;
                let center = [107.0, 153.0];
                let mut sector = vec![center];
                sector.extend((0..=48u8).map(|n| {
                    let (sin, cos) = (sweep * f32::from(n) / 48.0).sin_cos();
                    [center[0] + 90.0 * sin, center[1] - 90.0 * cos]
                }));
                grid.paint(&self.on_front(vec![sector]), 1.0, 0.35);
                grid.add(&self.on_front(self.disc(center, 31.0)));
                grid.cut(&self.on_front(self.disc(center, 27.0)));
                let number = self.line(&digit(3 - counted as u8, center), 7.0);
                grid.add(&self.on_front(number));
            }
        }
    }

    fn eyes(&self) -> Outlines {
        let pose = self.pose;
        let mut outlines = Vec::new();
        for (x, inward, less) in [(86.0, 1.0, 0.0), (128.0, -1.0, pose.wink)] {
            let (x, y) = (x + pose.face[0], 144.0 + pose.face[1]);
            // A winking eye is an arc whatever the other is.
            let eyes = if less < -8.0 { Eyes::Arcs } else { pose.eyes };
            outlines.extend(match eyes {
                Eyes::Arcs => {
                    let slant = pose.slant * inward;
                    let ends = [[x - 10.0, y + 4.0 - slant], [x + 10.0, y + 4.0 + slant]];
                    let top = [x, y + 4.0 - pose.open - less];
                    let arc: Vec<Point> = curve(ends[0], top, ends[1]).collect();
                    self.line(&arc, 7.0)
                }
                Eyes::Dots => Self::filled(oval([x, y], [7.5, 8.6].map(|r| r * pose.eye_size))),
                Eyes::Hearts => Self::filled(heart([x, y], 11.0 * pose.eye_size)),
                Eyes::Spirals => {
                    let turn = |n: u8| rotated([f32::from(n) * 0.5, 0.0], f32::from(n) * 24.0);
                    let spiral: Vec<Point> = (0..=26)
                        .map(turn)
                        .map(|[dx, dy]| [x + dx, y + dy])
                        .collect();
                    self.line(&spiral, 4.0)
                }
                Eyes::Crosses => {
                    let mut cross = self.line(&[[x - 7.0, y - 7.0], [x + 7.0, y + 7.0]], 7.0);
                    cross.extend(self.line(&[[x + 7.0, y - 7.0], [x - 7.0, y + 7.0]], 7.0));
                    cross
                }
                Eyes::Tight => {
                    let (out, tip) = (x - 7.0 * inward, x + 6.0 * inward);
                    self.line(&[[out, y - 8.0], [tip, y], [out, y + 8.0]], 7.0)
                }
            });
        }
        outlines
    }

    fn mouth(&self) -> Outlines {
        let pose = self.pose;
        let half = pose.mouth / 2.0;
        let x = 107.0 + pose.face[0] + pose.mouth_x;
        // A frown starts lower, so it stays in the middle of its place.
        let y = 162.0 + pose.face[1] + (13.0 - pose.smile.max(-13.0)) * 0.25;
        let (left, right) = ([x - half, y], [x + half, y]);
        let lip: Vec<Point> = curve(left, [x, y + pose.smile], right).collect();
        if pose.gape <= 0.5 {
            return self.line(&lip, 7.0);
        }
        if pose.mouth < 16.0 {
            return Self::filled(oval([x, y + 6.0], [half + 3.0, 4.0 + pose.gape]));
        }
        let low = [x, y + pose.smile + 2.0 * pose.gape];
        let below = curve(right, low, left).skip(1).take(15);
        self.slab(&lip.into_iter().chain(below).collect::<Vec<_>>(), 3.5)
    }

    /// The balloon over the handle, let down to it, and its pop.
    fn balloon(&self, time: f32, grid: &mut Grid) {
        let [x, y] = self.body.place([140.0, 46.0 - self.pose.handle[1]]);
        if time < 23.0 {
            let above = 12.0 * (1.0 - time / 5.0).max(0.0);
            let knot = [x, y - 9.0 - above];
            grid.add(&self.line(&[[x, y - above], knot], 3.0));
            grid.add(&Self::filled(oval([x, knot[1] - 17.5], [15.5, 18.0])));
        } else if time < 25.0 {
            let far = 12.0 + (time - 23.0) * 5.0;
            for n in 0..8u8 {
                let ray = |r: f32| {
                    let [dx, dy] = rotated([r, 0.0], 45.0 * f32::from(n));
                    [x + dx, y - 30.0 + dy]
                };
                grid.add(&self.line(&[ray(far), ray(far + 7.0)], 4.0));
            }
        }
    }

    /// The apple as it drops into the box, and the space around it, which
    /// tells it from the lid behind it.
    fn apple(&self, time: f32) -> (Outlines, Outlines) {
        // It is in sight from the third drawing until the lid shuts on it.
        if !(3.0..11.0).contains(&time) {
            return (Vec::new(), Vec::new());
        }
        let fallen = (time - 3.0) / 8.0;
        let y = 2.0 + 130.0 * fallen * fallen.sqrt();
        let halves = |r: f32| {
            let mut apple = self.disc([130.0, y], r);
            apple.extend(self.disc([146.0, y], r));
            apple
        };
        let mut apple = halves(16.0);
        let stem: Vec<Point> =
            curve([138.0, y - 12.0], [138.0, y - 24.0], [146.0, y - 28.0]).collect();
        apple.extend(self.line(&stem, 5.0));
        let mut halo = halves(22.0);
        halo.extend(self.line(&stem, 15.0));
        (apple, halo)
    }

    /// A glint off the corner.
    fn glint(&self, time: f32, grid: &mut Grid) {
        let size = 21.0
            * ((time - 3.0) / 2.0)
                .min((11.0 - time) / 5.0)
                .clamp(0.0, 1.0);
        if size > 1.0 {
            let points = (0..8u8).map(|n| {
                let r = if n % 2 == 0 { size } else { size * 0.28 };
                let [x, y] = rotated([0.0, -r], 45.0 * f32::from(n) + 4.0 * time);
                [244.0 + x, 58.0 + y]
            });
            grid.add(&Self::filled(points.collect()));
        }
    }

    fn hearts(&self, time: f32, grid: &mut Grid) {
        for (x, start) in [(232.0, 4.0), (62.0, 9.0), (190.0, 14.0)] {
            let t = (time - start) / 12.0;
            if t > 0.0 && t < 1.0 {
                let r = 5.0 + 7.0 * (t * 3.0).min(1.0);
                let at = [x + 8.0 * (t * 7.0).sin(), 38.0 - 55.0 * t];
                let strength = (2.4 - 2.4 * t).min(1.0);
                grid.paint(&Self::filled(heart(at, r)), 1.0, strength);
            }
        }
    }

    fn snores(&self, time: f32, grid: &mut Grid) {
        // Until it wakes.
        if time >= 41.0 {
            return;
        }
        for (start, size) in [(18.0, 11.0), (24.0, 15.0), (30.0, 19.0)] {
            let t = (time - start) / 13.0;
            if t > 0.0 && t < 1.0 {
                let (x, y) = (214.0 + 34.0 * t + 4.0 * (t * 9.0).sin(), 58.0 - 70.0 * t);
                let r = size / 2.0;
                let z = [
                    [x - r, y - r],
                    [x + r, y - r],
                    [x - r, y + r],
                    [x + r, y + r],
                ];
                grid.paint(&self.line(&z, size * 0.25), 1.0, (2.0 - 2.0 * t).min(1.0));
            }
        }
    }

    /// Lines off the corners of the lid as it claps shut.
    fn clap(&self, time: f32, grid: &mut Grid) {
        if !(13.0..16.0).contains(&time) {
            return;
        }
        let near = 5.0 + (time - 13.0) * 4.0;
        for (x, y, angle) in [
            (38.0, 80.0, 200.0),
            (52.0, 62.0, 240.0),
            (226.0, 56.0, -60.0),
            (236.0, 76.0, -20.0),
        ] {
            let at = |r: f32| {
                let [dx, dy] = rotated([r, 0.0], angle);
                [x + dx, y + dy]
            };
            grid.add(&self.line(&[at(near), at(near + 12.0)], 6.0));
        }
    }
}

fn rect(x: f32, y: f32, width: f32, height: f32) -> Vec<Point> {
    vec![
        [x, y],
        [x + width, y],
        [x + width, y + height],
        [x, y + height],
    ]
}

fn oval([x, y]: Point, [across, down]: [f32; 2]) -> Vec<Point> {
    (0..32u8)
        .map(|n| {
            let (sin, cos) = (f32::from(n) / 32.0 * std::f32::consts::TAU).sin_cos();
            [x + across * cos, y + down * sin]
        })
        .collect()
}

/// The line a 1, 2, or 3 is written with, its middle at `center`.
fn digit(number: u8, [x, y]: Point) -> Vec<Point> {
    let line: Vec<Point> = match number {
        1 => vec![[-6.0, -9.0], [1.0, -14.0], [1.0, 14.0]],
        2 => curve([-9.0, -7.0], [-8.0, -15.0], [0.0, -15.0])
            .chain(curve([0.0, -15.0], [10.0, -15.0], [9.0, -6.0]))
            .chain(curve([9.0, -6.0], [7.0, 1.0], [-9.0, 14.0]))
            .chain([[10.0, 14.0]])
            .collect(),
        _ => curve([-8.0, -11.0], [-4.0, -15.0], [1.0, -15.0])
            .chain(curve([1.0, -15.0], [9.0, -15.0], [9.0, -8.0]))
            .chain(curve([9.0, -8.0], [9.0, -1.0], [-1.0, -1.0]))
            .chain(curve([-1.0, -1.0], [10.0, -1.0], [10.0, 7.0]))
            .chain(curve([10.0, 7.0], [10.0, 15.0], [0.0, 15.0]))
            .chain(curve([0.0, 15.0], [-6.0, 15.0], [-9.0, 10.0]))
            .collect(),
    };
    line.into_iter().map(|[dx, dy]| [x + dx, y + dy]).collect()
}
