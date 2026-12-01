//! The scenes the simulated camera draws (C9), in a surrealist style, and
//! art deco apart from the neon city. Each scene is a still background,
//! drawn once for each exposure, and something that moves over it, drawn
//! every frame, so animating and onion skinning can be tried out.

use std::f32::consts::TAU;

/// A scene the simulated camera shows. Each one is listed as its own camera,
/// so the camera list switches between them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scene {
    /// Stepped towers, a melting clock, and a floating focus target on an
    /// endless checkerboard at sunset, with a ball rolling across it.
    Tabletop,
    /// A rainy city at night under a huge moon, lit by neon signs, with men
    /// in bowler hats hanging in the air and a hover car flying through it.
    NeonCity,
    /// A grey studded moon base under a starry sky, with a floating rock, a
    /// monorail running through it, and a blue and grey spaceship flying
    /// over it.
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
                draw_monorail(canvas, time);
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
    /// The exposure gain of each colour channel.
    pub gain: [f32; 3],
}

/// How a sprite colors a pixel.
enum Paint {
    /// Covers the pixel with a linear color.
    Solid([f32; 3]),
    /// Adds linear light to the pixel, for glows, beams, and rain.
    Light([f32; 3]),
    /// Darkens the pixel by a factor, for shadows.
    Shade(f32),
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
                for ((channel, add), gain) in pixel.iter_mut().zip(light).zip(self.gain) {
                    let linear = (*channel as f32 / 255.0).powf(2.2) + add * gain;
                    *channel = (linear.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0).round() as u8;
                }
            }
            Paint::Shade(by) => {
                for channel in &mut pixel[..3] {
                    let linear = (*channel as f32 / 255.0).powf(2.2) * by;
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

/// Eases from 0 at `from` to 1 at `to`.
fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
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

// Art deco

/// The gold of the art deco trim on every scene.
const GOLD: [f32; 3] = [0.80, 0.56, 0.16];

/// The half width of a stepped art deco tower `above` its base, with the
/// tier it is in (0 at the base), or `None` above its top. The tower is
/// `rise` high and `half` wide each side at its base, and sets back twice on
/// the way up.
fn setback(above: f32, rise: f32, half: f32) -> Option<(usize, f32)> {
    let t = above / rise;
    if !(0.0..=1.0).contains(&t) {
        return None;
    }
    let tier = TIERS.iter().position(|&top| t <= top).unwrap_or(2);
    Some((tier, half * [1.0, 0.72, 0.45][tier]))
}

/// Where each tier of a stepped tower ends, as a share of its height.
const TIERS: [f32; 3] = [0.55, 0.8, 1.0];

/// A stepped art deco tower in `color`, `dx` across from its middle and
/// `above` its base: fluted walls lit from the left, a gold ledge at each
/// setback, gold chevrons around its top tier, and a gold spire.
fn deco_tower(dx: f32, above: f32, half: f32, rise: f32, color: [f32; 3]) -> Option<[f32; 3]> {
    let spire = 0.18 * rise;
    if (rise..rise + spire).contains(&above) {
        let width = 0.08 * half * (1.0 - (above - rise) / spire);
        return (dx.abs() < width).then(|| scale(GOLD, if dx < 0.0 { 1.0 } else { 0.6 }));
    }
    let (tier, width) = setback(above, rise, half)?;
    if dx.abs() >= width {
        return None;
    }
    let lit = 1.0 - 0.3 * dx / width;
    let to_ledge = TIERS[tier] * rise - above;
    if to_ledge < 0.05 * half {
        return Some(scale(GOLD, lit));
    }
    if tier == 2 {
        let chevron = ((dx.abs() + to_ledge) / (0.25 * half)).fract();
        if chevron < 0.3 {
            return Some(scale(GOLD, 0.8 * lit));
        }
    }
    let groove = (dx / (0.14 * half) + 0.5).rem_euclid(1.0) < 0.2;
    Some(scale(color, lit * if groove { 0.55 } else { 1.0 }))
}

// Tabletop

/// Where the checkerboard meets the sky.
const BOARD: f32 = 0.62;
const TARGET: (f32, f32) = (0.5, 0.30);
/// The towers on the board: middle across (a share of the width), base,
/// half width, height, and color.
const TOWERS: [(f32, f32, f32, f32, [f32; 3]); 3] = [
    (0.20, 0.80, 0.085, 0.36, [0.42, 0.08, 0.05]),
    (0.38, 0.72, 0.045, 0.17, [0.62, 0.45, 0.08]),
    (0.78, 0.76, 0.075, 0.30, [0.06, 0.14, 0.40]),
];

/// A floating focus target over an endless checkerboard at dusk, with
/// stepped towers casting long shadows towards the camera and a clock
/// melting over a ledge.
fn tabletop(u: f32, v: f32, aspect: f32) -> [f32; 3] {
    let x = u * aspect;
    // Focus target: a star of alternating wedges, fine at the center, in a
    // gold ring.
    let (dx, dy) = (x - TARGET.0 * aspect, v - TARGET.1);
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
    if r < 0.15 {
        return scale(GOLD, 0.9 - 2.0 * (dx + dy) / r * 0.2);
    }

    // The clock hangs off the red tower's first ledge.
    let (centre, base, half, rise, _) = TOWERS[0];
    let ledge = (centre * aspect + half, base - TIERS[0] * rise);
    if let Some(color) = melting_clock(x - ledge.0, v - ledge.1) {
        return color;
    }
    for (centre, base, half, rise, color) in TOWERS {
        if let Some(color) = deco_tower(x - centre * aspect, base - v, half, rise, color) {
            return color;
        }
    }
    let sun = 0.5 * aspect;
    if v < BOARD {
        return dusk_sky(x, v, sun);
    }
    board(x, v, aspect, sun)
}

/// A dusk sky with a gold sun setting on the horizon, its rays fanning out
/// across the sky, and a few clouds.
fn dusk_sky(x: f32, v: f32, sun: f32) -> [f32; 3] {
    let clouds = [(0.18, 0.16, 1.0), (1.28, 0.09, 0.8), (0.95, 0.50, 0.6)];
    for (cx, cy, size) in clouds {
        if let Some(color) = cloud((x - cx) / size, (v - cy) / size) {
            return color;
        }
    }
    let (dx, dy) = (x - sun, BOARD - v);
    let r = (dx * dx + dy * dy).sqrt();
    if r < 0.09 {
        return mix([1.0, 0.85, 0.55], GOLD, r / 0.09);
    }
    let t = (v / BOARD).clamp(0.0, 1.0);
    let mut sky = mix([0.01, 0.03, 0.05], [0.55, 0.30, 0.16], t * t);
    let ray = ((dy.atan2(dx) / std::f32::consts::PI * 24.0) as i32).rem_euclid(2) == 0;
    if ray {
        sky = add(sky, scale(GOLD, 0.12 * (-r * 2.0).exp()));
    }
    add(sky, scale(GOLD, 0.2 * (-r * 7.0).exp()))
}

/// A puffy cloud lit pink from below by the sun, `dx`, `dy` from its middle.
fn cloud(dx: f32, dy: f32) -> Option<[f32; 3]> {
    let puffs = [
        (-0.05, 0.0, 0.032),
        (0.0, -0.016, 0.044),
        (0.05, -0.002, 0.03),
    ];
    let inside = dy < 0.018
        && puffs
            .iter()
            .any(|(px, py, r)| (dx - px).powi(2) + (dy - py).powi(2) < r * r);
    inside.then(|| mix([0.30, 0.26, 0.30], [0.70, 0.45, 0.35], (dy + 0.06) / 0.08))
}

/// The endless checkerboard, fading into the haze at the horizon, with the
/// towers' shadows stretching towards the camera from the low sun.
fn board(x: f32, v: f32, aspect: f32, sun: f32) -> [f32; 3] {
    let away = 1.0 / (v - BOARD).max(1e-4);
    let across = (x - 0.5 * aspect) * away;
    let check = ((across * 2.0).floor() as i32 + (away * 2.0).floor() as i32).rem_euclid(2) == 0;
    let square = if check {
        [0.015, 0.015, 0.02]
    } else {
        [0.55, 0.48, 0.36]
    };
    // Squares too small to draw blur into grey, then into the haze.
    let near = mix(square, [0.28, 0.25, 0.19], smoothstep(6.0, 16.0, away));
    let glow = scale(GOLD, 0.5 * (-(x - sun).abs() * 5.0).exp());
    let haze = add([0.50, 0.30, 0.17], glow);
    let mut color = mix(near, haze, smoothstep(3.0, 40.0, away));

    for (centre, base, half, rise, _) in TOWERS {
        if v <= base || v - base > 0.8 * rise {
            continue;
        }
        let along = (base - BOARD) / (v - BOARD);
        let at_base = sun + (x - sun) * along;
        if (at_base - centre * aspect).abs() < half {
            color = scale(color, 0.2);
        }
    }
    color
}

/// A clock face melting over a ledge, `dx`, `dy` from where it rests on the
/// corner.
fn melting_clock(dx: f32, dy: f32) -> Option<[f32; 3]> {
    let r = 0.042;
    let (x, y) = (dx / r, dy / r);
    // It sags down past the corner and lies flatter on the ledge.
    let droop = 1.0 + 2.2 * smoothstep(-0.1, 1.0, x);
    let y = if y > 0.0 { y / droop } else { y * 1.6 };
    let d = (x * x + y * y).sqrt();
    if d >= 1.0 {
        return None;
    }
    if d > 0.86 {
        return Some(scale(GOLD, 0.9 - 0.3 * y));
    }
    let hand = |angle: f32, length: f32, width: f32| {
        let (sin, cos) = angle.sin_cos();
        let along = x * cos + y * sin;
        (0.0..length).contains(&along) && (x * sin - y * cos).abs() < width
    };
    if hand(-2.0, 0.75, 0.05) || hand(0.6, 0.5, 0.08) {
        return Some([0.02, 0.02, 0.025]);
    }
    let tick = ((y.atan2(x) / TAU * 12.0).rem_euclid(1.0) - 0.5).abs() > 0.42;
    if d > 0.66 && tick {
        return Some([0.05, 0.04, 0.03]);
    }
    Some(scale([0.78, 0.70, 0.52], 1.0 - 0.15 * y.max(0.0)))
}

/// A ball with gold and red rays rolling along the board, turning as it
/// rolls, over its shadow.
fn draw_ball(canvas: &mut Canvas, time: f32) {
    let aspect = canvas.width as f32 / canvas.height as f32;
    let radius = 0.06;
    let across = 0.5 + 0.32 * (time * 0.8).sin();
    let turn = across * aspect / radius;
    canvas.sprite((across, 0.86), radius, 1.0, (1.2, 1.3), |x, y| {
        let d = x * x + y * y;
        if d > 1.0 {
            let shadow = (x / 1.1).powi(2) + ((y - 0.95) / 0.2).powi(2);
            return (shadow < 1.0).then_some(Paint::Shade(0.3 + 0.5 * shadow));
        }
        let z = (1.0 - d).sqrt();
        let light = (-0.5 * x - 0.6 * y + 0.62 * z).max(0.0);
        let ray = ((y.atan2(x) - turn) / TAU * 10.0).rem_euclid(1.0) < 0.5;
        let color = if ray { GOLD } else { [0.45, 0.05, 0.04] };
        let shine = light.powi(24) * 0.8;
        Some(Paint::Solid(add(
            scale(color, 0.15 + 0.85 * light),
            [shine; 3],
        )))
    });
}

// Neon city

/// Where the street meets the buildings.
const STREET: f32 = 0.80;
const NEAR_TOWER: f32 = 0.11;
const FAR_TOWER: f32 = 0.045;
const NEON: [[f32; 3]; 4] = [
    [0.95, 0.08, 0.55],
    [0.08, 0.75, 0.95],
    [0.95, 0.12, 0.08],
    [0.90, 0.45, 0.85],
];
/// The moon hanging low and huge over the city: across, down, and radius.
const CITY_MOON: (f32, f32, f32) = (0.55, 0.26, 0.15);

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

    let base = near_tower(column, x, v)
        .or_else(|| bowler_man(x, v))
        .or_else(|| far_tower(x, v))
        .unwrap_or_else(|| night_sky(x, v));
    add(base, glow)
}

/// A near tower, dark with a few cold windows.
fn near_tower(column: i32, x: f32, v: f32) -> Option<[f32; 3]> {
    if !has_near_tower(column) || v < near_top(column) {
        return None;
    }
    let wx = (x / 0.012).floor() as i32;
    let wy = (v / 0.018).floor() as i32;
    let in_window = (x / 0.012).fract() < 0.55 && (v / 0.018).fract() < 0.5;
    Some(if in_window && hash(wx, wy) > 0.9 {
        [0.10, 0.13, 0.16]
    } else {
        [0.010, 0.010, 0.014]
    })
}

/// A far tower in the smog, with warm windows.
fn far_tower(x: f32, v: f32) -> Option<[f32; 3]> {
    let far = (x / FAR_TOWER).floor() as i32;
    if v < 0.16 + 0.32 * hash(far, 11) {
        return None;
    }
    let wx = (x / 0.006).floor() as i32;
    let wy = (v / 0.010).floor() as i32;
    let in_window = (x / 0.006).fract() < 0.6 && (v / 0.010).fract() < 0.55;
    Some(if in_window && hash(wx, wy) > 0.82 {
        [0.20, 0.12, 0.05]
    } else {
        [0.030, 0.026, 0.032]
    })
}

/// Men in overcoats and bowler hats hanging still in the air over the city,
/// lit from below by its glow.
fn bowler_man(x: f32, v: f32) -> Option<[f32; 3]> {
    let cell = 0.08;
    let (cx, cy) = ((x / cell).floor() as i32, (v / cell).floor() as i32);
    if v > 0.62 || hash(cx + 300, cy) < 0.72 {
        return None;
    }
    let size = 0.03 * (0.6 + 0.4 * hash(cx, cy + 300));
    let mx = (cx as f32 + 0.3 + 0.4 * hash(cx + 301, cy)) * cell;
    let my = (cy as f32 + 0.3 + 0.4 * hash(cx, cy + 301)) * cell;
    let (px, py) = ((x - mx) / size, (v - my) / size);
    let crown = px.abs() < 0.17 && (-0.52..-0.36).contains(&py);
    let brim = px.abs() < 0.27 && (-0.37..-0.32).contains(&py);
    let head = px * px + (py + 0.23).powi(2) < 0.1 * 0.1;
    let coat = (-0.14..0.5).contains(&py) && px.abs() < 0.18 + 0.08 * (py + 0.14);
    (crown || brim || head || coat).then(|| {
        let lit = ((py + 0.5) / 1.0).clamp(0.0, 1.0);
        let face = if head { [0.12, 0.07, 0.05] } else { [0.0; 3] };
        add(mix([0.012, 0.012, 0.016], [0.09, 0.04, 0.035], lit), face)
    })
}

/// A night sky, orange with smog towards the horizon, with a huge pale moon
/// low in it.
fn night_sky(x: f32, v: f32) -> [f32; 3] {
    let t = (v / 0.6).clamp(0.0, 1.0);
    let sky = mix([0.004, 0.006, 0.012], [0.12, 0.05, 0.025], t * t);
    let (mx, my, radius) = CITY_MOON;
    let (dx, dy) = (x - mx, v - my);
    let r = (dx * dx + dy * dy).sqrt();
    if r < radius {
        // Thin clouds drifting across its face.
        let streak = ((dy / radius * 6.0 + 0.5 * (dx / radius * 3.0).sin()).fract() - 0.5).abs();
        let crater = [
            (-0.05, -0.04, 0.03),
            (0.04, 0.03, 0.04),
            (0.06, -0.07, 0.02),
        ]
        .iter()
        .any(|(cx, cy, cr)| (dx - cx).powi(2) + (dy - cy).powi(2) < cr * cr);
        let face = scale([0.62, 0.56, 0.42], if crater { 0.82 } else { 1.0 });
        return mix(face, sky, (0.6 - streak * 2.0).clamp(0.0, 0.6));
    }
    add(
        sky,
        scale([0.30, 0.24, 0.16], 0.4 * (-(r - radius) * 18.0).exp()),
    )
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
/// The top of the monorail's beam.
const TRACK: f32 = 0.43;
const TRACK_DEPTH: f32 = 0.03;
/// Where the monorail's pylons stand on the ground.
const PYLON_FOOT: f32 = 0.68;
/// The pylons, across as a share of the width.
const PYLONS: [f32; 3] = [0.10, 0.56, 0.94];
const BASE_BLUE: [f32; 3] = [0.03, 0.08, 0.38];
const BASE_GREY: [f32; 3] = [0.28, 0.28, 0.30];
/// The yellow see-through canopies and doors of the base.
const CANOPY: [f32; 3] = [0.70, 0.48, 0.04];

fn moon_base(u: f32, v: f32, aspect: f32) -> [f32; 3] {
    let x = u * aspect;
    if let Some(color) = base_buildings(x, v, aspect) {
        return color;
    }
    if let Some(color) = monorail_track(x, v, aspect) {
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
    if let Some(color) = floating_rock(x - 0.16 * aspect, v - 0.20) {
        return color;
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
    // The dome, ribbed like a sunburst, with gold trim on its blue band.
    let (dx, dy) = (x - 0.3 * aspect, v - 0.74);
    let radius = 0.13;
    if dy <= 0.0 && dx * dx + dy * dy < radius * radius {
        let shade = 0.65 - 0.35 * dx / radius;
        let height = -dy / radius;
        if dx.abs() < 0.25 * radius && height < 0.32 {
            // A yellow see-through door.
            return Some(scale(CANOPY, 0.8));
        }
        if (0.36..0.38).contains(&height) || (0.52..0.54).contains(&height) {
            return Some(scale(GOLD, shade + 0.2));
        }
        if (0.38..0.52).contains(&height) {
            return Some(scale(BASE_BLUE, shade));
        }
        let across = dx / (radius * radius - dy * dy).sqrt();
        let rib = (across.asin() / std::f32::consts::PI * 14.0).rem_euclid(1.0) < 0.12;
        return Some(scale(
            [0.34, 0.34, 0.36],
            shade * if rib { 0.7 } else { 1.0 },
        ));
    }
    if (0.0..0.015).contains(&dy) && dx.abs() < radius {
        return Some([0.08, 0.08, 0.09]);
    }
    // The antenna on top of the dome, stepped at its foot.
    let above = -dy - radius;
    let width = if above < 0.012 {
        0.014
    } else if above < 0.022 {
        0.008
    } else {
        0.0035
    };
    if dx.abs() < width && (0.0..0.08).contains(&above) {
        return Some(if above < 0.022 {
            scale(GOLD, 0.7)
        } else {
            [0.30, 0.30, 0.32]
        });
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

/// The monorail's raised grey beam, running across the base on fluted
/// pylons that flare out to carry it.
fn monorail_track(x: f32, v: f32, aspect: f32) -> Option<[f32; 3]> {
    let beam_bottom = TRACK + TRACK_DEPTH;
    if (TRACK..beam_bottom).contains(&v) {
        let t = (v - TRACK) / TRACK_DEPTH;
        let color = if t < 0.15 {
            [0.45, 0.45, 0.47]
        } else if (0.45..0.6).contains(&t) {
            [0.10, 0.10, 0.11]
        } else if t > 0.85 {
            [0.14, 0.14, 0.15]
        } else {
            BASE_GREY
        };
        // The joins between the beam's sections.
        let join = (x / 0.16).rem_euclid(1.0) < 0.015;
        return Some(scale(color, if join { 0.5 } else { 1.0 }));
    }
    let below = v - beam_bottom;
    if !(0.0..PYLON_FOOT - beam_bottom).contains(&below) {
        return None;
    }
    for pylon in PYLONS {
        let dx = x - pylon * aspect;
        let flare = (1.0 - below / 0.03).max(0.0);
        let foot = v > PYLON_FOOT - 0.012;
        let half = if foot {
            0.02
        } else {
            0.008 + below * 0.02 + 0.022 * flare * flare
        };
        if dx.abs() < half {
            if foot || flare > 0.9 {
                return Some(scale(GOLD, 0.6 - 0.2 * dx / half));
            }
            let groove = (dx / half * 2.0 + 0.5).rem_euclid(1.0) < 0.2;
            let lit = 1.0 + 0.4 * dx / half;
            return Some(scale(BASE_GREY, lit * if groove { 0.6 } else { 1.0 }));
        }
    }
    None
}

/// A boulder floating in the sky with a little stepped tower on it.
fn floating_rock(dx: f32, dy: f32) -> Option<[f32; 3]> {
    if let Some(color) = deco_tower(dx - 0.012, -0.028 - dy, 0.02, 0.07, BASE_BLUE) {
        return Some(color);
    }
    if dy < -0.028 {
        return None;
    }
    let ex = dx / 0.075;
    let ey = dy / if dy > 0.0 { 0.10 } else { 0.05 };
    let angle = ey.atan2(ex);
    let rough = 1.0 + 0.08 * (7.0 * angle).sin() + 0.05 * (17.0 * angle + 1.0).sin();
    if ex * ex + ey * ey >= rough * rough {
        return None;
    }
    // Lit by the ringed planet to its right, with cracks running down it.
    let crack = ((ex * 3.0 + ey * 1.5).sin() * 2.0 + ey * 6.0).sin().abs() < 0.06;
    let lit = (0.45 + 0.45 * ex - 0.25 * ey).clamp(0.08, 1.0);
    Some(scale(
        [0.34, 0.30, 0.26],
        lit * if crack { 0.5 } else { 1.0 },
    ))
}

fn ringed_planet(dx: f32, dy: f32) -> Option<[f32; 3]> {
    let radius = 0.08;
    let (ex, ey) = (dx / 0.17, dy / 0.035);
    let q = ex * ex + ey * ey;
    let ring = (0.55..1.0).contains(&q);
    // Rings in bands of gold and cream.
    let ring_color = if ((q * 9.0) as i32).rem_euclid(2) == 0 {
        scale(GOLD, 0.4)
    } else {
        [0.24, 0.21, 0.16]
    };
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

/// A two car blue and grey monorail with yellow see-through windows,
/// running back and forth along its beam, riding on top of it with its
/// bogies wrapped around it.
fn draw_monorail(canvas: &mut Canvas, time: f32) {
    let (x, facing) = swing(time, 0.5, 0.55, 0.22);
    // The beam is 0.8 sprite units deep.
    canvas.sprite((x, TRACK), TRACK_DEPTH / 0.8, facing, (4.8, 1.8), |x, y| {
        let end = x.abs();
        // The headlight's glow ahead of the front car.
        if x > 4.0 {
            let d = ((x - 4.0) / 0.8).powi(2) + ((y + 0.35) / 0.3).powi(2);
            return (d < 1.0).then(|| Paint::Light(scale([0.5, 0.45, 0.3], 1.0 - d)));
        }
        if end >= 4.0 {
            return None;
        }
        // The bogies wrapped around the beam under each car.
        if y >= 0.0 {
            let bogie = (0.5..1.6).contains(&end) || (2.5..3.6).contains(&end);
            return (bogie && y < 0.6).then_some(Paint::Solid([0.16, 0.16, 0.17]));
        }
        if end < 0.1 {
            return ((-0.9..-0.3).contains(&y)).then_some(Paint::Solid([0.08, 0.08, 0.09]));
        }
        // Each car's outer end slopes down to its windscreen.
        let top = -1.6 + (end - 2.9).max(0.0) / 1.1 * 1.0;
        if y < top {
            return None;
        }
        if end > 3.85 && (-0.45..-0.25).contains(&y) {
            let lamp = if x > 0.0 {
                [1.0, 0.95, 0.80]
            } else {
                [1.0, 0.06, 0.04]
            };
            return Some(Paint::Solid(lamp));
        }
        if end > 2.9 && y < top + 0.9 {
            let glint = (y - top - 0.3).abs() < 0.06;
            return Some(Paint::Solid(if glint {
                [0.95, 0.85, 0.40]
            } else {
                CANOPY
            }));
        }
        if y < -1.35 {
            return Some(Paint::Solid([0.40, 0.40, 0.42]));
        }
        let window = ((end - 0.3) / 0.7).fract() < 0.6 && end < 2.7 && end > 0.3;
        if (-1.25..-0.85).contains(&y) && window {
            return Some(Paint::Solid(CANOPY));
        }
        if y > -0.25 {
            return Some(Paint::Solid(BASE_GREY));
        }
        if (-0.75..-0.68).contains(&y) {
            return Some(Paint::Solid(scale(GOLD, 0.8)));
        }
        Some(Paint::Solid(BASE_BLUE))
    });
}

/// A blue and grey spaceship with a yellow see-through canopy, flying back
/// and forth over the base.
fn draw_spaceship(canvas: &mut Canvas, time: f32) {
    let (x, facing) = swing(time, 0.5, 0.36, 0.4);
    let y = 0.24 + 0.07 * (time * 0.8).sin();
    let flame = 0.75 + 0.25 * (time * 37.0).sin();
    let blink = (time * 2.5).fract() < 0.4;
    let (blue, grey) = (BASE_BLUE, BASE_GREY);
    canvas.sprite((x, y), 0.06, facing, (2.8, 0.8), |x, y| {
        // The canopy over the front of the hull.
        let (cx, cy) = ((x - 0.5) / 0.45, (y + 0.25) / 0.28);
        if y < -0.25 && cx * cx + cy * cy < 1.0 {
            let glint = (cx + cy).abs() < 0.15 && cx < 0.0;
            return Some(Paint::Solid(if glint {
                [0.95, 0.85, 0.40]
            } else {
                CANOPY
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
        let mut rgba = super::super::render(scene, width, height, [1.0; 3], None);
        let mut canvas = Canvas {
            rgba: &mut rgba,
            width,
            height,
            gain: [1.0; 3],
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
