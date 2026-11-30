//! The scenes the simulated camera draws (C9). Each scene is a still
//! background, drawn once for each exposure, and something that moves over
//! it, drawn every frame, so animating and onion skinning can be tried out.

use std::f32::consts::TAU;

/// A scene the simulated camera shows. Each one is listed as its own camera,
/// so the camera list switches between them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scene {
    /// Brick blocks and a focus target on a table, with a ball rolling
    /// along it.
    Tabletop,
    /// A rainy city at night, lit by neon signs, with a hover car flying
    /// through it.
    NeonCity,
    /// A grey studded moon base under a starry sky, with a blue and grey
    /// spaceship flying over it.
    MoonBase,
}

impl Scene {
    pub const ALL: [Scene; 3] = [Scene::Tabletop, Scene::NeonCity, Scene::MoonBase];

    /// The camera id the scene is listed under.
    pub fn id(self) -> &'static str {
        match self {
            Scene::Tabletop => "simulated",
            Scene::NeonCity => "simulated-neon-city",
            Scene::MoonBase => "simulated-moon-base",
        }
    }

    pub fn from_id(id: &str) -> Option<Scene> {
        Scene::ALL.into_iter().find(|scene| scene.id() == id)
    }

    /// The name of the camera showing the scene.
    pub fn name(self) -> String {
        match self {
            Scene::Tabletop => t!("camera-simulated-name"),
            Scene::NeonCity => t!("camera-simulated-neon-city-name"),
            Scene::MoonBase => t!("camera-simulated-moon-base-name"),
        }
    }

    /// The still scene's linear color at `u`, `v` (0 to 1 across and down)
    /// in a picture `aspect` times as wide as it is high.
    pub fn still(self, u: f32, v: f32, aspect: f32) -> [f32; 3] {
        match self {
            Scene::Tabletop => tabletop(u, v, aspect),
            Scene::NeonCity => neon_city(u, v, aspect),
            Scene::MoonBase => moon_base(u, v, aspect),
        }
    }

    /// Draws what moves in the scene at `time` seconds over the exposed
    /// still scene.
    pub fn draw_moving(self, canvas: &mut Canvas, time: f32) {
        match self {
            Scene::Tabletop => draw_ball(canvas, time),
            Scene::NeonCity => {
                draw_hover_car(canvas, time);
                draw_rain(canvas, time);
            }
            Scene::MoonBase => {
                draw_beacon(canvas, time);
                draw_spaceship(canvas, time);
            }
        }
    }
}

/// An exposed RGBA image to draw the moving part of a scene on.
pub struct Canvas<'a> {
    pub rgba: &'a mut [u8],
    pub width: u32,
    pub height: u32,
    pub gain: f32,
}

/// How a sprite colors a pixel.
enum Paint {
    /// Covers the pixel with a linear color.
    Solid([f32; 3]),
    /// Adds linear light to the pixel, for glows, beams, and rain.
    Light([f32; 3]),
}

impl Canvas<'_> {
    fn index(&self, x: i32, y: i32) -> Option<usize> {
        let inside = (0..self.width as i32).contains(&x) && (0..self.height as i32).contains(&y);
        inside.then(|| ((y as u32 * self.width + x as u32) * 4) as usize)
    }

    fn paint(&mut self, x: i32, y: i32, paint: &Paint) {
        let Some(i) = self.index(x, y) else {
            return;
        };
        let pixel = &mut self.rgba[i..i + 4];
        match paint {
            Paint::Solid(color) => pixel.copy_from_slice(&super::expose(*color, self.gain)),
            Paint::Light(light) => {
                for (channel, add) in pixel.iter_mut().zip(light) {
                    let linear = (*channel as f32 / 255.0).powf(2.2) + add * self.gain;
                    *channel = (linear.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0).round() as u8;
                }
            }
        }
    }

    /// Draws a sprite centred on `cx`, `cy` (0 to 1 across and down).
    /// `shape` is given each pixel's place in sprite units of `scale` times
    /// the picture height, mirrored across when `facing` is negative, and
    /// reaches at most `reach` units from the centre.
    fn sprite(
        &mut self,
        (cx, cy): (f32, f32),
        scale: f32,
        facing: f32,
        reach: (f32, f32),
        shape: impl Fn(f32, f32) -> Option<Paint>,
    ) {
        let (w, h) = (self.width as f32, self.height as f32);
        let unit = scale * h;
        let (cx, cy) = (cx * w, cy * h);
        let x0 = (cx - reach.0 * unit).floor() as i32;
        let x1 = (cx + reach.0 * unit).ceil() as i32;
        let y0 = (cy - reach.1 * unit).floor() as i32;
        let y1 = (cy + reach.1 * unit).ceil() as i32;
        for y in y0.max(0)..=y1.min(self.height as i32 - 1) {
            for x in x0.max(0)..=x1.min(self.width as i32 - 1) {
                let lx = (x as f32 + 0.5 - cx) / unit * facing.signum();
                let ly = (y as f32 + 0.5 - cy) / unit;
                if let Some(paint) = shape(lx, ly) {
                    self.paint(x, y, &paint);
                }
            }
        }
    }
}

/// A repeatable pseudo random number from 0 to 1 for a pair of integers.
fn hash(a: i32, b: i32) -> f32 {
    let mut h = (a as u32).wrapping_mul(0x9E37_79B1) ^ (b as u32).wrapping_mul(0x85EB_CA77);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    (h & 0xFF_FFFF) as f32 / 16_777_216.0
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

fn scale(color: [f32; 3], by: f32) -> [f32; 3] {
    color.map(|c| c * by)
}

fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [0, 1, 2].map(|i| a[i] + b[i])
}

/// Where something swinging from side to side is at `time`, and which way it
/// faces.
fn swing(time: f32, centre: f32, reach: f32, speed: f32) -> (f32, f32) {
    let x = centre + reach * (time * speed).sin();
    let facing = if (time * speed).cos() >= 0.0 {
        1.0
    } else {
        -1.0
    };
    (x, facing)
}

// Tabletop

fn tabletop(u: f32, v: f32, aspect: f32) -> [f32; 3] {
    // Focus target: a star of alternating wedges, fine at the center.
    let (dx, dy) = ((u - 0.5) * aspect, v - 0.38);
    let r = (dx * dx + dy * dy).sqrt();
    if r < 0.13 {
        let wedge = ((dy.atan2(dx) / TAU + 0.5) * 48.0) as u32;
        return if wedge.is_multiple_of(2) {
            [0.03; 3]
        } else {
            [0.8; 3]
        };
    }
    if r < 0.135 {
        return [0.03; 3];
    }

    // Blocks standing on the table.
    let blocks = [
        (0.12, 0.30, 0.48, [0.42, 0.08, 0.05]),
        (0.70, 0.86, 0.54, [0.08, 0.16, 0.42]),
        (0.32, 0.40, 0.60, [0.62, 0.48, 0.06]),
    ];
    for (left, right, top, color) in blocks {
        if (left..right).contains(&u) && (top..0.70).contains(&v) {
            let row = ((v - top) / 0.04) as u32;
            let offset = if row.is_multiple_of(2) { 0.0 } else { 0.03 };
            let mortar = (v - top) % 0.04 < 0.004 || (u - left + offset) % 0.06 < 0.004;
            return if mortar { [0.25, 0.24, 0.22] } else { color };
        }
    }

    if v >= 0.70 {
        // A checkered table top.
        let check = ((u * 16.0) as u32 + ((v - 0.70) * 24.0) as u32).is_multiple_of(2);
        return if check {
            [0.36, 0.22, 0.12]
        } else {
            [0.30, 0.18, 0.10]
        };
    }
    // The back wall, lit from above.
    let light = 0.30 - v * 0.15;
    [light, light * 0.97, light * 0.92]
}

/// A green ball that rolls along the table.
fn draw_ball(canvas: &mut Canvas, time: f32) {
    let centre = (0.5 + 0.32 * (time * 0.8).sin(), 0.64);
    canvas.sprite(centre, 0.06, 1.0, (1.0, 1.0), |x, y| {
        let lit = x + y < 0.0;
        let color = if lit {
            [0.10, 0.45, 0.12]
        } else {
            [0.04, 0.18, 0.05]
        };
        (x * x + y * y <= 1.0).then_some(Paint::Solid(color))
    });
}

// Neon city

/// Where the street meets the buildings.
const STREET: f32 = 0.80;
const NEAR_TOWER: f32 = 0.11;
const NEON: [[f32; 3]; 4] = [
    [0.95, 0.08, 0.55],
    [0.08, 0.75, 0.95],
    [0.95, 0.12, 0.08],
    [0.90, 0.45, 0.85],
];

fn neon_city(u: f32, v: f32, aspect: f32) -> [f32; 3] {
    let x = u * aspect;
    if v < STREET {
        return skyline(x, v);
    }
    // The wet street mirrors the city, broken into ripples, darker the
    // nearer it is.
    let depth = v - STREET;
    let ripple = hash(7, (depth * 300.0 / (depth * 4.0 + 0.2)) as i32);
    let mirrored = STREET - depth * 1.6;
    let reflection = skyline(x + (ripple - 0.5) * 0.01, mirrored.max(0.0));
    let wet = 0.18 + 0.22 * ripple;
    add([0.006, 0.007, 0.010], scale(reflection, wet))
}

/// One of the near towers' neon signs: its left, top, right, and bottom
/// edge and its color.
fn neon_sign(column: i32) -> Option<(f32, f32, f32, f32, [f32; 3])> {
    if hash(column, 3) < 0.35 || !has_near_tower(column) {
        return None;
    }
    let left = (column as f32 + 0.15 + 0.6 * hash(column, 4)) * NEAR_TOWER;
    let top = near_top(column) + 0.03 + 0.08 * hash(column, 5);
    let bottom = top + 0.10 + 0.14 * hash(column, 6);
    let color = NEON[(hash(column, 8) * NEON.len() as f32) as usize % NEON.len()];
    Some((left, top, left + 0.02, bottom.min(STREET - 0.02), color))
}

fn has_near_tower(column: i32) -> bool {
    hash(column, 2) > 0.18
}

fn near_top(column: i32) -> f32 {
    0.30 + 0.34 * hash(column, 1)
}

fn skyline(x: f32, v: f32) -> [f32; 3] {
    let column = (x / NEAR_TOWER).floor() as i32;

    // The signs light the air and walls around them.
    let mut glow = [0.0; 3];
    for near in column - 1..=column + 1 {
        if let Some((left, top, right, bottom, color)) = neon_sign(near) {
            let dx = (left - x).max(x - right).max(0.0);
            let dy = (top - v).max(v - bottom).max(0.0);
            let distance = (dx * dx + dy * dy).sqrt();
            if distance == 0.0 {
                // Letters stacked down the sign, with dark gaps between.
                let letter = (v - top) % 0.03;
                return if letter < 0.006 {
                    scale(color, 0.08)
                } else {
                    color
                };
            }
            glow = add(glow, scale(color, 0.16 * (-distance * 30.0).exp()));
        }
    }

    let base = if has_near_tower(column) && v >= near_top(column) {
        // A near tower, dark with a few cold windows.
        let wx = (x / 0.012).floor() as i32;
        let wy = (v / 0.018).floor() as i32;
        let in_window = (x / 0.012).fract() < 0.55 && (v / 0.018).fract() < 0.5;
        if in_window && hash(wx, wy) > 0.9 {
            [0.10, 0.13, 0.16]
        } else {
            [0.010, 0.010, 0.014]
        }
    } else {
        let far = (x / 0.045).floor() as i32;
        let top = 0.16 + 0.32 * hash(far, 11);
        if v >= top {
            // A far tower in the smog, with warm windows.
            let wx = (x / 0.006).floor() as i32;
            let wy = (v / 0.010).floor() as i32;
            let in_window = (x / 0.006).fract() < 0.6 && (v / 0.010).fract() < 0.55;
            if in_window && hash(wx, wy) > 0.82 {
                [0.20, 0.12, 0.05]
            } else {
                [0.030, 0.026, 0.032]
            }
        } else {
            // A night sky, orange with smog towards the horizon.
            let t = (v / 0.6).clamp(0.0, 1.0);
            mix([0.004, 0.006, 0.012], [0.12, 0.05, 0.025], t * t)
        }
    };
    add(base, glow)
}

/// A hover car crossing the city with its headlights on.
fn draw_hover_car(canvas: &mut Canvas, time: f32) {
    let (x, facing) = swing(time, 0.5, 0.36, 0.45);
    let y = 0.42 + 0.03 * (time * 1.3).sin();
    let blink = (time * 2.0).fract() < 0.5;
    canvas.sprite((x, y), 0.06, facing, (7.2, 0.7), |x, y| {
        // The headlight beam reaching ahead.
        if x > 1.7 {
            let spread = 0.05 + (x - 1.7) * 0.11;
            let fade = (1.0 - (x - 1.7) / 5.5).max(0.0);
            return ((y - 0.15).abs() < spread)
                .then(|| Paint::Light(scale([0.20, 0.19, 0.16], fade * fade)));
        }
        let hull = (0.05..0.35).contains(&y) && x > -1.6 && x < 1.7 - (y - 0.05);
        let cabin =
            (-0.35..0.05).contains(&y) && x < 0.3 + (y + 0.35) * 1.5 && x > -0.6 - (y + 0.35) * 1.5;
        if hull {
            if x < -1.5 && (0.10..0.20).contains(&y) {
                return Some(Paint::Solid([1.0, 0.04, 0.04]));
            }
            if x > 1.45 && (0.10..0.20).contains(&y) {
                return Some(Paint::Solid([1.0, 0.95, 0.80]));
            }
            // Neon caught along the top of the hull.
            return Some(Paint::Solid(if y < 0.09 {
                [0.14, 0.18, 0.24]
            } else {
                [0.030, 0.034, 0.045]
            }));
        }
        if cabin {
            let window = y > -0.28 && x < 0.2 + (y + 0.35) * 1.5 && x > -0.5 - (y + 0.35) * 1.5;
            return Some(Paint::Solid(if window {
                [0.05, 0.12, 0.15]
            } else {
                [0.030, 0.034, 0.045]
            }));
        }
        // An amber light blinking on the roof.
        if x.abs() < 0.15 && (-0.45..-0.35).contains(&y) {
            return Some(Paint::Solid(if blink {
                [1.0, 0.55, 0.05]
            } else {
                [0.08, 0.05, 0.02]
            }));
        }
        // The blue glow it hovers on.
        if x.abs() < 1.2 && (0.35..0.65).contains(&y) {
            let fade = 1.0 - (y - 0.35) / 0.3;
            return Some(Paint::Light(scale([0.02, 0.06, 0.14], fade)));
        }
        None
    });
}

/// Rain falling at a slant across the picture.
fn draw_rain(canvas: &mut Canvas, time: f32) {
    let (w, h) = (canvas.width as f32, canvas.height as f32);
    let length = 0.035 * h;
    let drops = (w * h / 2000.0) as i32;
    let light = Paint::Light([0.05, 0.06, 0.07]);
    for drop in 0..drops {
        let speed = 1.2 + 0.5 * hash(drop, 21);
        let top = ((hash(drop, 22) + time * speed).fract()) * (h + length) - length;
        let left = hash(drop, 23) * (w + 0.3 * h);
        for step in 0..length as i32 {
            let y = top + step as f32;
            let x = left - 0.25 * y;
            canvas.paint(x as i32, y as i32, &light);
        }
    }
}

// Moon base

const HORIZON: f32 = 0.60;
/// Where the ground would vanish to if it went on for ever.
const VANISH: f32 = 0.55;
const STUD: f32 = 0.02;
/// Craters in the ground: across, away, and radius in ground units.
const CRATERS: [(f32, f32, f32); 4] = [
    (-0.08, 0.40, 0.05),
    (0.11, 0.70, 0.09),
    (-0.32, 1.30, 0.15),
    (0.40, 1.60, 0.22),
];

fn moon_base(u: f32, v: f32, aspect: f32) -> [f32; 3] {
    let x = u * aspect;
    if let Some(color) = base_buildings(x, v, aspect) {
        return color;
    }
    if v >= HORIZON {
        return ground(x - aspect / 2.0, v);
    }
    // Far hills along the horizon.
    let hill = HORIZON - 0.015 - 0.02 * (0.5 + 0.5 * (x * 9.0).sin() * (x * 3.7).cos());
    if v >= hill {
        return [0.07, 0.07, 0.075];
    }
    if let Some(color) = ringed_planet(x - 0.8 * aspect, v - 0.18) {
        return color;
    }
    stars(x, v)
}

/// The ground, a grey studded plate seen at a low angle, with raised
/// craters.
fn ground(x: f32, v: f32) -> [f32; 3] {
    let away = 0.1 / (v - VANISH);
    let across = x * away;
    let distance_light = 1.0 / (1.0 + away * 0.4);
    let plate = scale([0.17, 0.17, 0.18], distance_light);
    for (cx, cz, radius) in CRATERS {
        let d = ((across - cx).powi(2) + (away - cz).powi(2)).sqrt() / radius;
        if d < 1.0 {
            let rim = if d > 0.8 { 1.35 } else { 0.7 + 0.2 * d };
            return scale(plate, rim);
        }
    }
    // Studs fade out with distance before they get too small to draw.
    let fade = ((0.9 - away) / 0.3).clamp(0.0, 1.0);
    if fade == 0.0 {
        return plate;
    }
    let (fx, fz) = (
        (across / STUD).rem_euclid(1.0) - 0.5,
        (away / STUD).rem_euclid(1.0) - 0.5,
    );
    let r = (fx * fx + fz * fz).sqrt();
    let stud = if r < 0.3 {
        // The top of a stud, catching the light on its near left side.
        if fx - fz < 0.0 { 1.3 } else { 1.1 }
    } else if r < 0.36 && fz < 0.0 {
        0.75
    } else {
        1.0
    };
    scale(plate, 1.0 + (stud - 1.0) * fade)
}

/// The dome, antenna, and radar dish of the base, in front of the ground.
fn base_buildings(x: f32, v: f32, aspect: f32) -> Option<[f32; 3]> {
    // The dome.
    let (dx, dy) = (x - 0.3 * aspect, v - 0.74);
    let radius = 0.13;
    if dy <= 0.0 && dx * dx + dy * dy < radius * radius {
        let shade = 0.65 - 0.35 * dx / radius;
        let height = -dy / radius;
        if dx.abs() < 0.25 * radius && height < 0.32 {
            // A yellow see-through door.
            return Some(scale([0.75, 0.52, 0.04], 0.8));
        }
        if (0.38..0.52).contains(&height) {
            return Some(scale([0.04, 0.10, 0.42], shade));
        }
        return Some(scale([0.34, 0.34, 0.36], shade));
    }
    if (0.0..0.015).contains(&dy) && dx.abs() < radius {
        return Some([0.08, 0.08, 0.09]);
    }
    // The antenna on top of the dome.
    if dx.abs() < 0.0035 && (-radius - 0.08..-radius).contains(&dy) {
        return Some([0.30, 0.30, 0.32]);
    }

    // The radar dish, a bowl turned up to the sky on a pole.
    let (dx, dy) = (x - 0.82 * aspect, v - 0.58);
    if dx.abs() < 0.004 && (0.02..0.13).contains(&dy) {
        return Some([0.28, 0.28, 0.30]);
    }
    let ex = dx / 0.055;
    if ex * ex + (dy / 0.01).powi(2) < 1.0 {
        return Some([0.40, 0.40, 0.42]);
    }
    if dy >= 0.0 && ex * ex + (dy / 0.035).powi(2) < 1.0 {
        return Some(scale([0.30, 0.30, 0.32], 1.0 - 0.4 * ex));
    }
    None
}

fn ringed_planet(dx: f32, dy: f32) -> Option<[f32; 3]> {
    let radius = 0.08;
    let (ex, ey) = (dx / 0.17, dy / 0.035);
    let ring = (0.7..1.0).contains(&(ex * ex + ey * ey));
    let ring_color = [0.22, 0.19, 0.15];
    if ring && dy > 0.0 {
        return Some(ring_color);
    }
    let r = (dx * dx + dy * dy).sqrt();
    if r < radius {
        // Bands across the planet, lit from the left.
        let band = ((dy / radius * 4.0).floor() as i32).rem_euclid(2) == 0;
        let color = if band {
            [0.40, 0.22, 0.10]
        } else {
            [0.50, 0.36, 0.22]
        };
        let lit = (0.25 - 0.75 * dx / radius - 0.3 * dy / radius).clamp(0.05, 1.0);
        return Some(scale(color, lit));
    }
    ring.then_some(ring_color)
}

fn stars(x: f32, v: f32) -> [f32; 3] {
    let sky = [0.002, 0.002, 0.006];
    let cell = 0.012;
    let (cx, cy) = ((x / cell).floor() as i32, (v / cell).floor() as i32);
    if hash(cx, cy) < 0.8 {
        return sky;
    }
    let radius = 0.12 + 0.12 * hash(cy, cx);
    let sx = 0.25 + 0.5 * hash(cx + 101, cy);
    let sy = 0.25 + 0.5 * hash(cx, cy + 101);
    let (dx, dy) = ((x / cell).fract() - sx, (v / cell).fract() - sy);
    let d = (dx * dx + dy * dy).sqrt() / radius;
    if d >= 1.0 {
        return sky;
    }
    let brightness = (0.2 + 0.8 * hash(cx + 7, cy + 3)) * (1.0 - d);
    add(sky, [brightness, brightness, brightness * 1.05])
}

/// The red beacon on the base's antenna, blinking.
fn draw_beacon(canvas: &mut Canvas, time: f32) {
    // On top of the antenna, above the dome (`base_buildings`).
    let (u, v) = (0.3, 0.74 - 0.13 - 0.08);
    let on = (time * 1.5).fract() < 0.3;
    canvas.sprite((u, v), 0.006, 1.0, (4.0, 4.0), |x, y| {
        let r = (x * x + y * y).sqrt();
        if r < 1.0 {
            Some(Paint::Solid(if on {
                [1.0, 0.08, 0.05]
            } else {
                [0.15, 0.02, 0.02]
            }))
        } else if on && r < 4.0 {
            Some(Paint::Light(scale([0.25, 0.02, 0.01], (4.0 - r) / 3.0)))
        } else {
            None
        }
    });
}

/// A blue and grey spaceship with a yellow see-through canopy, flying back
/// and forth over the base.
fn draw_spaceship(canvas: &mut Canvas, time: f32) {
    let (x, facing) = swing(time, 0.5, 0.36, 0.4);
    let y = 0.30 + 0.08 * (time * 0.8).sin();
    let flame = 0.75 + 0.25 * (time * 37.0).sin();
    let blink = (time * 2.5).fract() < 0.4;
    let blue = [0.03, 0.08, 0.38];
    let grey = [0.28, 0.28, 0.30];
    canvas.sprite((x, y), 0.06, facing, (2.8, 0.8), |x, y| {
        // The canopy over the front of the hull.
        let (cx, cy) = ((x - 0.5) / 0.45, (y + 0.25) / 0.28);
        if y < -0.25 && cx * cx + cy * cy < 1.0 {
            let glint = (cx + cy).abs() < 0.15 && cx < 0.0;
            return Some(Paint::Solid(if glint {
                [0.95, 0.85, 0.40]
            } else {
                [0.70, 0.48, 0.04]
            }));
        }
        if (-1.4..1.0).contains(&x) && (-0.25..0.25).contains(&y) {
            return Some(Paint::Solid(if (-0.05..0.05).contains(&y) {
                grey
            } else {
                blue
            }));
        }
        // The nose.
        if (1.0..1.7).contains(&x) && y.abs() < 0.25 * (1.7 - x) / 0.7 {
            return Some(Paint::Solid(grey));
        }
        // The wing below the hull, with a light at its tip.
        if (-1.05..0.3).contains(&x) && (0.25..0.1 + (0.3 - x) / 1.3 * 0.55).contains(&y) {
            let tip = x < -0.85 && y > 0.5;
            return Some(Paint::Solid(match (tip, blink) {
                (true, true) => [1.0, 0.1, 0.05],
                (true, false) => [0.2, 0.03, 0.02],
                _ => grey,
            }));
        }
        // The tail fin.
        if (-1.4..-0.8).contains(&x) && y < -0.25 && y > -0.25 - 0.4 * (-0.8 - x) / 0.6 {
            return Some(Paint::Solid(blue));
        }
        // The engine and its flame.
        if (-1.6..-1.4).contains(&x) && y.abs() < 0.16 {
            return Some(Paint::Solid([0.10, 0.10, 0.11]));
        }
        let length = 1.0 * flame;
        if x < -1.6 && x > -1.6 - length && y.abs() < 0.13 * (x + 1.6 + length) / length {
            let heat = (x + 1.6 + length) / length;
            return Some(Paint::Light(scale([0.9, 0.45, 0.08], heat)));
        }
        None
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(scene: Scene, time: f32) -> Vec<u8> {
        let (width, height) = (240, 160);
        let mut rgba = super::super::render(scene, width, height, 1.0, None);
        let mut canvas = Canvas {
            rgba: &mut rgba,
            width,
            height,
            gain: 1.0,
        };
        scene.draw_moving(&mut canvas, time);
        rgba
    }

    #[test]
    fn scenes_are_listed_by_their_ids() {
        for scene in Scene::ALL {
            assert_eq!(Scene::from_id(scene.id()), Some(scene));
        }
        assert_eq!(Scene::from_id("simulated-elsewhere"), None);
    }

    /// Every scene has detail to look at and something that moves.
    #[test]
    fn scenes_have_detail_and_motion() {
        for scene in Scene::ALL {
            let first = render(scene, 0.0);
            let later = render(scene, 1.0);
            let colors: std::collections::HashSet<_> = first.chunks(4).collect();
            assert!(colors.len() > 50, "{scene:?} has {} colors", colors.len());
            let moved = first
                .chunks(4)
                .zip(later.chunks(4))
                .filter(|(a, b)| a != b)
                .count();
            assert!(moved > 200, "{scene:?} moved {moved} pixels");
        }
    }
}
