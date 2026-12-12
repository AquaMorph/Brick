//! Miniature sets for the simulated camera (C9). The camera caches a still
//! for each exposure, then draws the props and their light on every frame.

mod city;
mod drawing;
mod space;
mod tabletop;

use std::sync::LazyLock;

use drawing::Drawing;

/// A scene the simulated camera shows. Each one is listed as its own camera,
/// so the camera list switches between them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scene {
    /// Buddy hops on a melting clock as a ball rolls across the checkerboard
    /// under a sun-shaped focus target.
    Tabletop,
    /// A rainy city at night under a huge moon, lit by neon signs, with a
    /// projection of Buddy above a diner and a flying car passing by.
    NeonCity,
    /// Buddy pilots a blue and gray ship above a lunar monorail.
    MoonBase,
}

/// The DSLR sets are painted from back to front. Radii are in pixels of
/// the requested frame, so the same lens works at any capture size.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Defocus {
    pub backdrop: f32,
    pub scenery: f32,
    pub subject: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plane {
    Backdrop,
    Scenery,
    Subject,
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

    /// The cached part of a frame. The webcam uses its own focus control.
    pub fn draw_set(self, canvas: &mut Canvas, blur: Defocus) {
        match self {
            Scene::Tabletop => canvas.draw(640., tabletop::backdrop),
            Scene::NeonCity => canvas.draw(640., city::backdrop),
            Scene::MoonBase => return canvas.draw(540., space::set),
        }
        crate::box_blur(canvas.rgba, canvas.width, canvas.height, blur.backdrop);
        canvas.plane(blur.scenery, |p| self.scenery(p));
    }

    fn scenery(self, p: &mut Drawing) {
        match self {
            Scene::Tabletop => tabletop::scenery(p),
            Scene::NeonCity => city::scenery(p),
            Scene::MoonBase => (),
        }
    }

    fn stage(self, p: &mut Drawing, time: Option<f32>) {
        match self {
            Scene::Tabletop => {
                tabletop::stage(p);
                if let Some(t) = time {
                    tabletop::animate(p, t);
                }
            }
            Scene::NeonCity => {
                city::stage(p);
                if let Some(t) = time {
                    city::animate(p, t);
                }
            }
            Scene::MoonBase => (),
        }
    }

    /// Keep the moving props and the objects they touch in one focal plane.
    pub fn draw_subject(self, canvas: &mut Canvas, time: Option<f32>, radius: f32) {
        if self != Scene::MoonBase {
            canvas.plane(radius, |p| self.stage(p, time));
        }
        if let Some(t) = time {
            match self {
                Scene::Tabletop => (),
                Scene::NeonCity => city::lights(canvas, t),
                Scene::MoonBase => space::animate(canvas, t),
            }
        }
    }

    /// Find the closest object under the autofocus area, including the
    /// moving actors. Use the artwork's coverage so the hit test follows
    /// silhouettes and cutouts without a second set of shapes.
    pub fn focus_at(self, x: f32, y: f32, time: f32) -> Plane {
        // Use a square focus area one fifth of the frame height.
        const W: usize = 240;
        const H: usize = 160;
        const HALF: usize = H / 10;
        let mut rgba = vec![0; W * H * 4];
        let mut canvas = Canvas {
            rgba: &mut rgba,
            width: W as u32,
            height: H as u32,
            gain: [1.; 3],
        };
        let cx = (x.clamp(0., 1.) * W as f32) as usize;
        let cy = (y.clamp(0., 1.) * H as f32) as usize;
        let covered = |pixels: &[u8]| {
            (cy.saturating_sub(HALF)..(cy + HALF).min(H)).any(|row| {
                (cx.saturating_sub(HALF)..(cx + HALF).min(W))
                    .any(|col| pixels[(row * W + col) * 4 + 3] >= 128)
            })
        };
        canvas.draw(640., |p| self.stage(p, Some(time)));
        if covered(canvas.rgba) {
            return Plane::Subject;
        }
        canvas.rgba.fill(0);
        canvas.draw(640., |p| self.scenery(p));
        if covered(canvas.rgba) {
            Plane::Scenery
        } else {
            Plane::Backdrop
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

/// The inverse of the simulated camera's display gamma.
fn linear(value: u8) -> f32 {
    static LIGHT: LazyLock<[f32; 256]> =
        LazyLock::new(|| std::array::from_fn(|v| (v as f32 / 255.0).powf(2.2)));
    LIGHT[value as usize]
}

impl Canvas<'_> {
    /// Blur premultiplied color and coverage together before compositing.
    /// A defocused foreground edge can then spread over a sharp background
    /// without blurring it or picking up a dark outline.
    fn plane(&mut self, radius: f32, draw: impl FnOnce(&mut Drawing)) {
        if radius <= 0. {
            return self.draw(640., draw);
        }
        let mut layer = vec![0; self.rgba.len()];
        Canvas {
            rgba: &mut layer,
            ..*self
        }
        .draw(640., draw);
        crate::box_blur(&mut layer, self.width, self.height, radius);
        for (dst, src) in self
            .rgba
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(layer.as_chunks::<4>().0)
        {
            match src[3] {
                0 => continue,
                255 => *dst = *src,
                alpha => {
                    let through = u16::from(255 - alpha);
                    for c in 0..3 {
                        dst[c] = src[c]
                            .saturating_add(((u16::from(dst[c]) * through + 127) / 255) as u8);
                    }
                }
            }
        }
    }

    fn index(&self, x: i32, y: i32) -> Option<usize> {
        let inside = (0..self.width as i32).contains(&x) && (0..self.height as i32).contains(&y);
        inside.then(|| ((y as u32 * self.width + x as u32) * 4) as usize)
    }

    /// Add light to an already exposed pixel in linear space.
    fn add_light(&mut self, x: i32, y: i32, light: [f32; 3]) {
        let Some(i) = self.index(x, y) else {
            return;
        };
        let pixel = &mut self.rgba[i..i + 4];
        let light = [0, 1, 2].map(|c| light[c] * self.gain[c] + linear(pixel[c]));
        pixel.copy_from_slice(&crate::expose(light, [1.0; 3]));
    }

    /// Light blooming around a lamp.
    fn lamp(&mut self, center: (f32, f32), radius: f32, color: [f32; 3]) {
        self.sprite(center, radius, (1.0, 1.0), |x, y| {
            let d = x * x + y * y;
            (d < 1.0).then(|| scale(color, (1.0 - d).powi(2) / (1.0 + 45.0 * d)))
        });
    }

    /// Draws a sprite centered on `cx`, `cy` (0 to 1 across and down).
    /// `shape` is given each pixel's place in sprite units of `scale` times
    /// the picture height and reaches at most `reach` units from the center.
    fn sprite(
        &mut self,
        (cx, cy): (f32, f32),
        scale: f32,
        reach: (f32, f32),
        shape: impl Fn(f32, f32) -> Option<[f32; 3]>,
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
                let lx = (x as f32 + 0.5 - cx) / unit;
                let ly = (y as f32 + 0.5 - cy) / unit;
                if let Some(light) = shape(lx, ly) {
                    self.add_light(x, y, light);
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

fn scale(color: [f32; 3], by: f32) -> [f32; 3] {
    color.map(|c| c * by)
}

/// Eases from 0 at `from` to 1 at `to`.
fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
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
    Hologram { wink: bool },
}

impl Buddy {
    fn draw(self, p: &mut Drawing) {
        // A luminous version for the projection over the diner.
        let (edge, front, top, side, screen, face, button) = match self {
            Buddy::Hologram { .. } => (
                0xffadfc, 0xd2389b, 0xff7bcc, 0x842680, 0x4b185f, 0xffdafe, 0xffe1f6,
            ),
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
            Buddy::Hologram { wink: true } => {
                p.oval(face, -51., 10., 5., 8.);
                p.stroke(face, 6., "M-16 14 Q-6 3 4 14");
            }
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
    fn autofocus_follows_the_moving_car_and_sees_the_set_behind_it() {
        let city = Scene::NeonCity;
        assert_eq!(city.focus_at(0.5, 0.6, 0.), Plane::Subject);
        assert_ne!(city.focus_at(0.5, 0.6, 2.), Plane::Subject);
        // Aim at an unoccupied patch of checkerboard.
        assert_eq!(Scene::Tabletop.focus_at(0.9, 0.94, 0.), Plane::Scenery);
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
