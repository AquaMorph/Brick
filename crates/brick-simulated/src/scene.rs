//! Miniature sets for the simulated camera (C9). The camera caches a still
//! for each exposure, then draws the props and their light on every frame.

mod drawing;
mod space;
mod tabletop;

use drawing::Drawing;

/// A scene the simulated camera shows. Each one is listed as its own camera,
/// so the camera list switches between them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scene {
    /// Buddy hops on a melting clock as a ball rolls across the checkerboard
    /// under a sun-shaped focus target.
    Tabletop,
    /// A rainy city at night under a huge moon, lit by neon signs, with men
    /// in bowler hats hanging in the air and a hover car flying through it.
    NeonCity,
    /// Buddy pilots a blue and gray ship above a lunar monorail.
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

    /// Draw the part of the scene that stays still between frames.
    pub(crate) fn draw_set(self, canvas: &mut Canvas) {
        match self {
            Scene::Tabletop => canvas.draw(640., |p| {
                tabletop::backdrop(p);
                tabletop::scenery(p);
                tabletop::stage(p);
            }),
            Scene::NeonCity => crate::draw_pixels(canvas, neon_city),
            Scene::MoonBase => canvas.draw(540., space::set),
        }
    }

    /// Draws what moves in the scene at `time` seconds over the exposed
    /// still scene.
    pub fn draw_moving(self, canvas: &mut Canvas, time: f32) {
        match self {
            Scene::Tabletop => canvas.draw(640., |p| tabletop::animate(p, time)),
            Scene::NeonCity => {
                draw_hover_car(canvas, time);
                draw_rain(canvas, time);
            }
            Scene::MoonBase => space::animate(canvas, time),
        }
    }
}

/// An exposed RGBA image to draw the moving part of a scene on.
pub struct Canvas<'a> {
    pub rgba: &'a mut [u8],
    pub width: u32,
    pub height: u32,
    /// The exposure gain of each color channel.
    pub gain: [f32; 3],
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
            Paint::Solid(color) => pixel.copy_from_slice(&crate::expose(*color, self.gain)),
            Paint::Light(light) => {
                for ((channel, add), gain) in pixel.iter_mut().zip(light).zip(self.gain) {
                    let linear = (*channel as f32 / 255.0).powf(2.2) + add * gain;
                    *channel = (linear.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0).round() as u8;
                }
            }
        }
    }

    /// Light blooming around a lamp.
    fn lamp(&mut self, center: (f32, f32), radius: f32, color: [f32; 3]) {
        self.sprite(center, radius, 1.0, (1.0, 1.0), |x, y| {
            let d = x * x + y * y;
            (d < 1.0)
                .then(|| scale(color, (1.0 - d).powi(2) / (1.0 + 45.0 * d)))
                .map(Paint::Light)
        });
    }

    /// Draws a sprite centered on `cx`, `cy` (0 to 1 across and down).
    /// `shape` is given each pixel's place in sprite units of `scale` times
    /// the picture height, mirrored across when `facing` is negative, and
    /// reaches at most `reach` units from the center.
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
fn swing(time: f32, center: f32, reach: f32, speed: f32) -> (f32, f32) {
    let x = center + reach * (time * speed).sin();
    let facing = if (time * speed).cos() >= 0.0 {
        1.0
    } else {
        -1.0
    };
    (x, facing)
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

/// A night sky, orange with smog toward the horizon, with a huge pale moon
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

const INK: u32 = 0x201c2c;
const CREAM: u32 = 0xfff1cf;
const BRICK: u32 = 0x962a1e;

/// The actor on the set is a puppet of Buddy, with the same handle,
/// buttons and curved smile as the logo, and a few extra expressions.
#[derive(Clone, Copy)]
enum Buddy {
    Happy,
    Jump,
    Pilot,
}

impl Buddy {
    fn draw(self, p: &mut Drawing) {
        let (edge, front, top, side, screen, face, button) = match self {
            Buddy::Pilot => (INK, 0xf05939, 0xff9060, BRICK, CREAM, INK, 0xffeb89),
            _ => (INK, 0xda4332, 0xff8052, BRICK, CREAM, INK, 0xffc654),
        };
        p.stroke(edge, 13., "M-29 -48 Q-32 -86 1 -86 Q32 -86 31 -48");
        let feet = if matches!(self, Buddy::Jump) {
            "M-56 67 l-11 14 M22 67 l13 13"
        } else {
            "M-56 67 v14 M22 67 v14"
        };
        p.stroke(edge, 23., feet);
        let lid = "M-94 -33 L-57 -59 H94 L58 -33Z";
        let flank = "M58 -33 L94 -59 V42 L58 68Z";
        for (outline, color) in [(lid, top), (flank, side)] {
            p.stroke(edge, 10., outline);
            p.path(color, outline);
        }
        p.rect(edge, -99., -38., 162., 111., 9.);
        p.rect(front, -91., -30., 146., 95., 4.);
        p.rect(edge, -84., -23., 111., 80., 17.);
        p.rect(screen, -79., -18., 101., 70., 13.);
        p.dot(edge, 41., 5., 11.);
        p.dot(button, 41., 5., 7.5);
        p.dot(edge, 41., 34., 7.);
        p.stroke(edge, 4., "M72 -25 l11 -8 M72 -15 l11 -8");
        match self {
            Buddy::Pilot => {
                p.oval(face, -46., 10., 5., 8.);
                p.oval(face, -4., 10., 5., 8.);
            }
            _ => p.stroke(face, 7., "M-60 13 Q-50 -1 -40 13 M-18 13 Q-8 -1 2 13"),
        }
        p.oval(0xff8b8b, -62., 28., 7., 4.);
        p.oval(0xff8b8b, 5., 28., 7., 4.);
        if matches!(self, Buddy::Jump) {
            p.path(face, "M-46 24 H-12 Q-14 43 -29 43 Q-44 43 -46 24Z");
            p.oval(0xff8172, -29., 37., 8., 4.);
        } else {
            p.stroke(face, 6., "M-41 28 Q-29 41 -17 28");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(scene: Scene, time: f32) -> Vec<u8> {
        crate::render(scene, 240, 160, [1.; 3], Some(time))
    }

    #[test]
    fn scenes_are_listed_by_their_ids() {
        for scene in Scene::ALL {
            assert_eq!(Scene::from_id(scene.id()), Some(scene));
        }
        assert_eq!(Scene::from_id("simulated-elsewhere"), None);
    }

    #[test]
    fn tabletop_holds_each_pose_for_two_frames_at_24_fps() {
        let first = render(Scene::Tabletop, 0.);
        assert!(render(Scene::Tabletop, 1. / 24.) == first);
        assert!(render(Scene::Tabletop, 2. / 24.) != first);
    }

    #[test]
    fn gain_applies_to_the_set_props_and_lights() {
        for scene in Scene::ALL {
            let rgba = crate::render(scene, 240, 160, [0.0, 1.0, 0.0], Some(0.0));
            assert!(
                rgba.as_chunks::<4>()
                    .0
                    .iter()
                    .all(|&[r, _, b, a]| (r, b, a) == (0, 0, 255)),
                "{scene:?}"
            );
        }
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
