//! Following a point of the picture from one frame to the next (AT35): the
//! patch of picture around the point in one frame is looked for in the
//! next, near where it was, by normalized cross correlation, first in small
//! copies of both frames so a point that moved far is still found, then in
//! larger ones. What fits best in the small copies may not at full size, so
//! each place that may be the point is followed up, and the patch is lined
//! up with the picture there, moved by fractions of a pixel, turned, and
//! grown, and sheared to account for changes in perspective, before the
//! best is picked (`align`).
//!
//! Where the picture around the point is plain, a larger patch is taken, so
//! there is more to find it by. A point found is looked for again, back in
//! the first frame from where it was found, and counts only when that leads
//! back to where it started, so a patch that fits more than one place, or a
//! place it does not belong, is not mistaken for the point.
//!
//! An object smaller than the patches of the small copies is lost in them
//! among what does not move around it, so the point is also looked for at
//! full size around where it was. Frames the camera gave more detail than
//! the full copy keeps have a copy at twice its width too, where the point
//! is placed last, by a patch small enough for a small object.
//!
//! When the point itself is difficult to match, a grid of small patches
//! estimates how the surface moved and stretched. Several distinct
//! estimates compete on how well the point lines up in both directions
//! at full size (`motion`).
//!
//! A point not found as it looked is looked for as it would look turned or
//! grown, for an object that turned or came nearer between the frames.
//!
//! The point is looked for around where it is expected, which may be
//! farther on than where it was, as when it keeps moving as it did. Of
//! several places about as alike, the one nearest where it was expected is
//! taken, and it counts only when that is clear: another place about as
//! alike and about as near, as in a repeated pattern, leaves it unsure.
//!
//! A point not found clearly is followed with spots of detail around it:
//! each is looked for by a small patch of its own, and where most of them
//! agree on how the picture around the point moved, turned, and grew, the
//! point goes with them. So a point partly hidden, as behind a hand, is
//! carried by the spots still seen, and a place merely like the point that
//! the spots around it do not follow is not taken for it.
//!
//! A point followed from one captured frame to the next that hardly moved
//! before may have gone anywhere. Where it is not found clearly at once, it
//! goes with the surface around it (`follow_closely`): a few patches around
//! it are matched together, each going with those beside it (`surface`),
//! helped by how the larger flat surfaces of the picture moved (`scene`).
//! The same from the frame it was placed on, just around where it was
//! followed to, takes out what it drifted since (`anchor`).
//!
//! How sure a place is weighs all of this together (`Found::doubt`): a point
//! lost is found again or placed by hand, but one mistaken leads the drawing
//! astray without a word.
//!
//! Frames are compared in gray at one width whatever size they come in, so
//! a live view frame and a frame's live view image (P14) line up.
//!
//! `drawings` follows the points a take's drawings follow through all its
//! frames and live view, in the background.

mod align;
pub mod drawings;
mod motion;
mod patch;
mod scene;
mod shrink;
mod spots;
mod surface;

use align::{Aligned, align};
use patch::{Area, Patch, Place, apart, distinct};
use scene::Scene;
use spots::carried;

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

/// The width frames are compared at, in pixels.
pub const WORK_WIDTH: u32 = 640;

/// The tallest a frame may be at that width, in pixels, far taller than any
/// camera's: a sliver of a picture made as wide would take all the memory
/// there is.
const MAX_HEIGHT: usize = 4 * WORK_WIDTH as usize;

/// How many times as wide as the full copy the detail copy of a frame wider
/// than `WORK_WIDTH` is.
const DETAIL_TIMES: usize = 2;

/// How alike the patch and where it is found must be, from -1 to 1, for the
/// point to count as found. Below it the point is lost.
pub const MIN_SCORE: f32 = 0.6;

/// How far, in pixels of the full copy, looking for a point found back in
/// the frame it came from may land from where it started, for it to count.
const MAX_ROUND_TRIP: f32 = 1.5;

/// The most a place may be doubted (`Found::doubt`) and still count, and how
/// little for the spots around the point not to be asked.
const MAX_DOUBT: f32 = 0.27;
const TRUSTED_DOUBT: f32 = 0.15;

/// How much each sign that a place is not the point adds to its doubt,
/// beside how much less alike it is, from 0 to 1: each pixel of the full
/// copy its round trip misses by and it is from where it was expected, each
/// degree it turned, the logarithm of how much it grew, and that the spots
/// around it carried it. Calibrated on the development footage from
/// KITTI Flow 2015 and TAP-Vid-DAVIS.
const ROUND_TRIP_DOUBT: f32 = 0.15;
const STRAYED_DOUBT: f32 = 0.002;
const TURN_DOUBT: f32 = 0.004;
const GROWTH_DOUBT: f32 = 0.3;
const CARRIED_DOUBT: f32 = 0.15;

/// The same for a point followed by the surface around it (`surface`), and
/// what being only a little better than elsewhere adds, less what is always
/// in its favor. Fitted on the same footage.
const SURFACE_SCORE_DOUBT: f32 = 0.5;
const SURFACE_ROUND_TRIP_DOUBT: f32 = 0.12;
const SURFACE_LEAD_DOUBT: f32 = 0.05;
const SURFACE_TRUST: f32 = 0.23;

/// Found with no more doubt than this, a point is not looked for by the
/// surface around it as well.
const CLEAR_DOUBT: f32 = 0.13;

/// A point expected to move no farther than this, in pixels of the full
/// copy, has hardly moved before, so nothing tells where it goes next. One
/// that moves on is seldom hard to find by itself unless it is covered up,
/// and what covers it moves as a surface too.
const HARDLY_MOVED: f32 = 1.0;

/// The most the surface around a point may be doubted to place it again
/// where it was followed to.
const MAX_ANCHOR_DOUBT: f32 = 0.04;

/// How far apart, in pixels of the full copy, two ways of following a point
/// may put it and still agree. The point's own patch places it better.
const AGREED: f32 = 2.5;

/// How far, in shades of gray from 0 to 255, a patch's pixels must differ
/// from its average on the whole for it to be found by.
const MIN_DEVIATION: f32 = 2.0;

/// How steep, in shades of gray a pixel, the picture in a patch must be on
/// the whole in the direction it is least steep, for the patch to pin the
/// point down every way rather than only across an edge. Above the noise of
/// a camera's picture at `WORK_WIDTH`.
const MIN_CORNER: f32 = 2.0;

/// How many smaller copies of a frame are kept, each half the size of the
/// one before.
const LEVELS: usize = 3;

/// How far the patch reaches from the point, in pixels of each copy,
/// smallest copy first, for each size of patch, smallest first. The
/// smallest copy's patch reaches farthest, in pixels of the full frame, to
/// find the point roughly; the largest copy's reaches least, so what moves
/// around the point matters least. A larger size is taken only where the
/// smaller ones are too plain.
const PATCH_RADII: [[i32; LEVELS]; 3] = [[6, 8, 10], [9, 12, 15], [13, 17, 22]];

/// How far from where it was the point is looked for in the smallest copy,
/// in its pixels: a quarter of the full frame's, so an eighth of its width
/// either way.
const NEAR_RADIUS: i32 = 20;

/// How far a point lost is looked for in the smallest copy: most of the
/// frame, as whatever hid it may have been there a while.
const FAR_RADIUS: i32 = 48;

/// How far the larger copies look around where the smaller one found it.
const REFINE_RADIUS: i32 = 3;

/// How far, in pixels of the full copy, the point is also looked for at
/// full size around where it was, for an object smaller than the patches
/// of the smaller copies.
const LOCAL_RADIUS: i32 = 24;

/// Within this many full-size pixels the search around the prediction
/// already covers the original point with room to spare at both sizes.
const SEARCH_OVERLAP: f32 = 8.0;

/// How many of the sizes of patch, smallest first, the detail copy places a
/// point by: only small ones, as it is there for small objects.
const DETAIL_SIZES: usize = 2;

/// How far, in pixels of the detail copy, it looks around where the full
/// copy found the point, and around where the point was.
const DETAIL_REFINE: i32 = 6;
const DETAIL_LOCAL: i32 = 32;

/// How much less alike, from -1 to 1, the place the detail copy finds near
/// where the full copy found the point may be than one it finds elsewhere
/// near where the point was, and still be taken.
const DETAIL_PREFERENCE: f32 = 0.03;

/// How far, in pixels of the full copy, the patch of a frame the point was
/// placed on is looked for around where the point was followed to.
const KEY_RADIUS: i32 = 4;

/// The turns, in degrees, and growths a point not found as it looked is
/// looked for with, each covering those about halfway to the next: a patch
/// as it looked is still found turned by about 15 degrees or grown by about
/// 15 percent.
const TURNS: [f32; 9] = [-45.0, -30.0, -20.0, -10.0, 0.0, 10.0, 20.0, 30.0, 45.0];
const GROWTHS: [f32; 3] = [0.8, 1.0, 1.25];

/// How much less alike, from -1 to 1, than the best place another may be
/// and still be a place the point could be.
const SAME_SCORE: f32 = 0.04;

/// As `SAME_SCORE`, where the best place is alike in every pixel.
const SURE_SCORE: f32 = 0.004;

/// How many of the turns and growths that fit best in the smallest copies
/// are looked for through every copy.
const TURNS_TRIED: usize = 2;

/// How alike, from -1 to 1, a point must be to where it is found to be
/// taken without looking for it turned or grown, or by the spots around it
/// (`SPOTS`).
const TRUSTED_SCORE: f32 = 0.9;

/// How much more alike, from -1 to 1, a point found turned or grown must be
/// than as it looked to be taken instead.
const TURNED_PREFERENCE: f32 = 0.02;

/// A frame in gray, as floats.
#[derive(Debug, Clone)]
struct Gray {
    width: usize,
    height: usize,
    pixels: Vec<f32>,
}

impl Gray {
    fn at(&self, x: i32, y: i32) -> f32 {
        self.pixels[y as usize * self.width + x as usize]
    }

    /// The picture at (`x`, `y`), between pixels, from the four around it.
    /// The four must be inside.
    fn sample(&self, x: f32, y: f32) -> f32 {
        let (left, top) = (x.floor(), y.floor());
        let (fx, fy) = (x - left, y - top);
        let (left, top) = (left as i32, top as i32);
        let above = self.at(left, top) * (1.0 - fx) + self.at(left + 1, top) * fx;
        let below = self.at(left, top + 1) * (1.0 - fx) + self.at(left + 1, top + 1) * fx;
        above * (1.0 - fy) + below * fy
    }

    /// Half the size, each pixel the average of four.
    fn half(&self) -> Gray {
        let (width, height) = ((self.width / 2).max(1), (self.height / 2).max(1));
        let mut pixels = Vec::with_capacity(width * height);
        for y in 0..height {
            let row = |y: usize| {
                let start = y.min(self.height - 1) * self.width;
                &self.pixels[start..start + self.width]
            };
            let (above, below) = (row(2 * y), row(2 * y + 1));
            if self.width == 1 {
                pixels.push(f32::midpoint(above[0], below[0]));
                continue;
            }
            let pairs = above
                .as_chunks::<2>()
                .0
                .iter()
                .zip(below.as_chunks::<2>().0);
            pixels.extend(pairs.map(|(a, b)| (a[0] + a[1] + b[0] + b[1]) / 4.0));
        }
        Gray {
            width,
            height,
            pixels,
        }
    }

    /// Whether a patch `radius` around (`x`, `y`) is all inside.
    fn holds(&self, x: i32, y: i32, radius: i32) -> bool {
        x - radius >= 0
            && y - radius >= 0
            && x + radius < self.width as i32
            && y + radius < self.height as i32
    }

    /// Where `point`, from 0 to 1, is in pixels, whole pixels being their
    /// centers.
    fn to_pixels(&self, point: [f32; 2]) -> [f32; 2] {
        [
            point[0] * self.width as f32 - 0.5,
            point[1] * self.height as f32 - 0.5,
        ]
    }

    /// Where a place in pixels is from 0 to 1.
    fn to_point(&self, at: [f32; 2]) -> [f32; 2] {
        [
            (at[0] + 0.5) / self.width as f32,
            (at[1] + 0.5) / self.height as f32,
        ]
    }

    /// The pixel nearest `point`, from 0 to 1, and how far the point is
    /// from its center.
    fn nearest(&self, point: [f32; 2]) -> ((i32, i32), [f32; 2]) {
        let [x, y] = self.to_pixels(point);
        let (px, py) = (x.round(), y.round());
        ((px as i32, py as i32), [x - px, y - py])
    }

    /// How much there is to find the patch `radius` around (`x`, `y`) by:
    /// how far its pixels are from their average on the whole, and how
    /// steep the picture in it is on the whole in the direction it is least
    /// steep, both in shades of gray. Nothing where it reaches outside.
    fn detail(&self, x: i32, y: i32, radius: i32) -> Option<(f32, f32)> {
        if !self.holds(x, y, radius) {
            return None;
        }
        let (mut sum, mut squares) = (0.0f32, 0.0f32);
        let (mut xx, mut yy, mut xy) = (0.0f32, 0.0f32, 0.0f32);
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                let (px, py) = (x + dx, y + dy);
                let v = self.at(px, py);
                sum += v;
                squares += v * v;
                if dx.abs() < radius && dy.abs() < radius {
                    let gx = (self.at(px + 1, py) - self.at(px - 1, py)) / 2.0;
                    let gy = (self.at(px, py + 1) - self.at(px, py - 1)) / 2.0;
                    xx += gx * gx;
                    yy += gy * gy;
                    xy += gx * gy;
                }
            }
        }
        let count = ((2 * radius + 1) * (2 * radius + 1)) as f32;
        let inner = ((2 * radius - 1) * (2 * radius - 1)) as f32;
        let deviation = ((squares - sum * sum / count) / count).max(0.0).sqrt();
        // The smaller eigenvalue of the structure tensor: the steepness in
        // the direction the patch is least steep, squared.
        let (a, c, b) = (xx / inner, yy / inner, xy / inner);
        let least = f32::midpoint(a, c) - ((a - c) * (a - c) / 4.0 + b * b).sqrt();
        Some((deviation, least.max(0.0).sqrt()))
    }
}

/// A frame ready to be compared: in gray at `WORK_WIDTH`, with its smaller
/// copies, and its detail copy when it is wider.
#[derive(Debug, Clone)]
pub struct Pyramid {
    /// The full frame first.
    levels: Vec<Gray>,
    /// The frame `DETAIL_TIMES` as wide, for a frame wider than `WORK_WIDTH`.
    detail: Option<Gray>,
    /// Tells it from other frames.
    id: u64,
    /// How the picture moved here from the last few frames asked about,
    /// the same for every point followed between two frames.
    scenes: Scenes,
}

/// How the picture moved from other frames, by their `Pyramid::id`, shared
/// by copies of the frame, the one asked for longest ago first.
type Scenes = Arc<Mutex<Vec<(u64, Arc<Scene>)>>>;

/// How many frames a frame remembers how the picture moved from: those
/// beside it, and a few more after edits.
const KEPT_SCENES: usize = 4;

impl Pyramid {
    /// From a frame's pixels, four bytes each.
    pub fn from_rgba(width: u32, height: u32, rgba: &[u8]) -> Option<Pyramid> {
        Pyramid::from_pixels::<4>(width, height, rgba)
    }

    /// Reads an image file.
    pub fn load(path: &Path) -> Result<Pyramid, String> {
        let image = image::open(path).map_err(|e| e.to_string())?.into_rgb8();
        Pyramid::from_pixels::<3>(image.width(), image.height(), &image)
            .ok_or_else(|| "The picture is empty".to_owned())
    }

    /// From a frame's pixels, `CHANNELS` bytes each.
    fn from_pixels<const CHANNELS: usize>(
        width: u32,
        height: u32,
        pixels: &[u8],
    ) -> Option<Pyramid> {
        let (w, h) = (width as usize, height as usize);
        let bytes = w.checked_mul(h)?.checked_mul(CHANNELS)?;
        if bytes == 0 || pixels.len() < bytes {
            return None;
        }
        let full_height = (f64::from(WORK_WIDTH) * f64::from(height) / f64::from(width)).round();
        let full_height = (full_height as usize).max(1);
        if full_height > MAX_HEIGHT {
            return None;
        }
        let sized = |times: usize| {
            let to_width = times * WORK_WIDTH as usize;
            shrink::gray::<CHANNELS>(pixels, w, h, to_width, times * full_height)
        };
        // The full copy of a frame with a detail copy is that at half its
        // size, which is quicker than from the frame again.
        let detail = (width > WORK_WIDTH).then(|| sized(DETAIL_TIMES));
        let mut levels = vec![detail.as_ref().map_or_else(|| sized(1), Gray::half)];
        for _ in 1..LEVELS {
            let next = levels[levels.len() - 1].half();
            levels.push(next);
        }
        static NEXT_ID: AtomicU64 = AtomicU64::new(0);
        Some(Pyramid {
            levels,
            detail,
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            scenes: Arc::default(),
        })
    }

    /// How the whole picture moved from `from` to this frame, worked out
    /// the first time it is asked for.
    fn scene_from(&self, from: &Pyramid) -> Arc<Scene> {
        let kept = || self.scenes.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, scene)) = kept().iter().find(|(id, _)| *id == from.id) {
            return Arc::clone(scene);
        }
        let scene = Arc::new(Scene::new(from, self));
        let mut scenes = kept();
        if scenes.len() == KEPT_SCENES {
            scenes.remove(0);
        }
        scenes.push((from.id, Arc::clone(&scene)));
        scene
    }

    /// How far apart two points are, in pixels of the full copy.
    pub fn pixels_apart(&self, a: [f32; 2], b: [f32; 2]) -> f32 {
        let full = &self.levels[0];
        let dx = (a[0] - b[0]) * full.width as f32;
        let dy = (a[1] - b[1]) * full.height as f32;
        dx.hypot(dy)
    }
}

/// How far from where it was a point is looked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Reach {
    /// Near where it was, as for a point found on the frame before.
    Near,
    /// Across most of the frame, as for a point lost a while.
    Far,
}

impl Reach {
    /// How far, in pixels of the smallest copy.
    fn radius(self) -> i32 {
        match self {
            Reach::Near => NEAR_RADIUS,
            Reach::Far => FAR_RADIUS,
        }
    }
}

/// How a picture turned, in degrees, and grew.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Turned {
    pub turn: f32,
    pub growth: f32,
}

impl Turned {
    /// As it was.
    pub const NOT: Turned = Turned {
        turn: 0.0,
        growth: 1.0,
    };

    /// This and then `next`.
    pub fn then(self, next: Turned) -> Turned {
        Turned {
            turn: (self.turn + next.turn + 180.0).rem_euclid(360.0) - 180.0,
            growth: self.growth * next.growth,
        }
    }

    /// The other way.
    fn back(self) -> Turned {
        Turned {
            turn: -self.turn,
            growth: 1.0 / self.growth,
        }
    }

    /// Whether it is too little for a patch to look any different.
    fn little(self) -> bool {
        self.turn.abs() < 1.5 && (self.growth - 1.0).abs() < 0.02
    }
}

/// Where a point was found, how the picture around it turned and grew to be
/// found there, how alike it is to the picture around where the point was,
/// from -1 to 1, how far, in pixels of the full copy, looking for it back
/// landed from where it started, and whether no other place about as alike
/// was about as near where it was expected.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Found {
    pub point: [f32; 2],
    pub turned: Turned,
    pub score: f32,
    pub round_trip: f32,
    pub unique: bool,
    /// How far, in pixels of the full copy, it is from where it was
    /// expected. Only the local grid retains this distance during a far search.
    strayed: f32,
    evidence: Evidence,
}

/// A direct comparison, a point carried by other spots, a direct
/// comparison backed by the weighted support of a grid of matches, or the
/// motion of the surface around the point, with how much better it is than
/// the best elsewhere.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Evidence {
    Direct,
    Carried,
    Grid(f32),
    Surface(f32),
}

impl Found {
    /// Whether it is alike enough (`MIN_SCORE`), leads back to where it
    /// started (`MAX_ROUND_TRIP`), could be nowhere else, and is not in
    /// doubt (`MAX_DOUBT`), to count.
    pub fn sure(&self) -> bool {
        // Its score is that of a tiny patch, and the way back is as free as
        // the way there, so these weigh in only by the doubt.
        if let Evidence::Surface(_) = self.evidence {
            return self.doubt() <= MAX_DOUBT;
        }
        self.score >= MIN_SCORE
            && self.round_trip <= MAX_ROUND_TRIP
            && self.unique
            && self.doubt() <= MAX_DOUBT
    }

    /// Whether it was found by how the surface around it moved, rather than
    /// by looking like itself.
    pub fn by_surface(&self) -> bool {
        matches!(self.evidence, Evidence::Surface(_))
    }

    /// How much there is to doubt that the point is there, from nothing for
    /// the same picture where it was expected. A place less alike may still
    /// be the point, and so may one far off, or that turned a lot, or that
    /// does not lead quite back, but one that is a little of each seldom is.
    pub fn doubt(&self) -> f32 {
        // With a fitted surface the neighboring matches independently
        // support the displacement, turn and growth. Discount those
        // penalties and weigh the residual against the support instead.
        if let Evidence::Grid(support) = self.evidence {
            return (1.0 - self.score) * 0.54
                + 0.21 / (support + 0.5)
                + 0.0005 * self.strayed
                + 0.035 * self.round_trip;
        }
        if let Evidence::Surface(lead) = self.evidence {
            return SURFACE_SCORE_DOUBT * (1.0 - self.score)
                + SURFACE_ROUND_TRIP_DOUBT * self.round_trip
                + SURFACE_LEAD_DOUBT / (lead + 0.1)
                - SURFACE_TRUST;
        }
        1.0 - self.score
            + ROUND_TRIP_DOUBT * self.round_trip
            + STRAYED_DOUBT * self.strayed
            + TURN_DOUBT * self.turned.turn.abs()
            + GROWTH_DOUBT * self.turned.growth.ln().abs()
            + if self.evidence == Evidence::Carried {
                CARRIED_DOUBT
            } else {
                0.0
            }
    }
}

/// Where a patch was found: the point, from 0 to 1, how the picture
/// around it turned and grew since, how alike it is, and whether that is
/// clear.
#[derive(Debug, Clone, Copy)]
struct Spot {
    point: [f32; 2],
    turned: Turned,
    score: f32,
    unique: bool,
}

/// How well a point of a frame can be followed, for picking one (AT35).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quality {
    /// The picture around it pins it down every way, as at a corner or a
    /// mark.
    Good,
    /// There is little around it to find it by, or only an edge it may
    /// slide along.
    Weak,
    /// Nothing around it to find it by, or it is too near the edge of the
    /// frame.
    Plain,
}

/// Which size of patch, as an index of `PATCH_RADII` below `sizes`, a point
/// at (`x`, `y`) of `gray`, the full or detail copy, is followed by, and
/// how well: the smallest that pins it down every way, or else the one that
/// comes nearest to.
fn size_at(gray: &Gray, x: i32, y: i32, sizes: usize) -> Option<(usize, Quality)> {
    let mut fallback: Option<(usize, f32)> = None;
    for (size, radii) in PATCH_RADII.iter().enumerate().take(sizes) {
        let Some((deviation, corner)) = gray.detail(x, y, radii[LEVELS - 1]) else {
            // Larger patches reach farther outside.
            break;
        };
        if deviation < MIN_DEVIATION {
            continue;
        }
        if corner >= MIN_CORNER {
            return Some((size, Quality::Good));
        }
        if fallback.is_none_or(|(_, best)| corner > best) {
            fallback = Some((size, corner));
        }
    }
    fallback.map(|(size, _)| (size, Quality::Weak))
}

/// The pixel of `gray` the center of a patch `offset` off the point is at
/// when the point is at `near`, from 0 to 1.
fn center(gray: &Gray, offset: [f32; 2], near: [f32; 2]) -> (i32, i32) {
    let [x, y] = gray.to_pixels(near);
    (
        (x - offset[0]).round() as i32,
        (y - offset[1]).round() as i32,
    )
}

/// The best place for `patch`, whose center is `offset` off the point,
/// within the few pixels `radius` of `near`, from 0 to 1, in `gray`.
fn sharpen(
    patch: &Patch,
    offset: [f32; 2],
    gray: &Gray,
    near: [f32; 2],
    radius: i32,
) -> Option<Place> {
    Area::new(gray, center(gray, offset, near), radius, patch.radius)?.best(patch)
}

/// The places worth a closer look for `patch`, whose center is `offset` off
/// the point, within `radius` of `near`, from 0 to 1, in `gray`.
fn peaks(patch: &Patch, offset: [f32; 2], gray: &Gray, near: [f32; 2], radius: i32) -> Vec<Place> {
    let at = center(gray, offset, near);
    Area::new(gray, at, radius, patch.radius).map_or_else(Vec::new, |area| area.peaks(patch, at))
}

/// Of `places` for `patch`, whose center is `offset` off the point, those
/// about as alike as the best (`SAME_SCORE`) once lined up with the picture
/// there, and whose surroundings are too, by `context`, the one nearest
/// `near`, from 0 to 1. It is unique unless another of them is nearly as
/// near, so a repeated pattern, or two things alike side by side, leave it
/// unsure unless one is clearly nearer.
fn choose(
    patch: &Patch,
    offset: [f32; 2],
    gray: &Gray,
    near: [f32; 2],
    places: Vec<Place>,
    context: impl Fn(&Spot) -> f32,
) -> Option<Spot> {
    let expected = center(gray, offset, near);
    let mut best = f32::NEG_INFINITY;
    let mut spots: Vec<(f32, Spot)> = distinct(places, patch.radius)
        .into_iter()
        .map(|place| {
            let spot = settle(patch, offset, gray, place, best);
            best = best.max(spot.score);
            (place.distance(expected), spot)
        })
        .collect();
    // Where the best is all but the same picture, one a little less alike is
    // another.
    let same = SAME_SCORE.min((1.0 - best) / 2.0 + SURE_SCORE);
    spots.retain(|(_, spot)| spot.score >= best - same);
    if spots.len() > 1 {
        let around: Vec<f32> = spots.iter().map(|(_, spot)| context(spot)).collect();
        let best = around.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let mut around = around.into_iter();
        spots.retain(|_| {
            around
                .next()
                .is_some_and(|score| score >= best - SAME_SCORE)
        });
    }
    spots.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (distance, nearest) = *spots.first()?;
    let clear = 2.0 * distance + apart(patch.radius) as f32;
    Some(Spot {
        unique: spots.get(1).is_none_or(|(other, _)| *other > clear),
        ..nearest
    })
}

/// Where the point is for a patch whose center is `offset` off it and fits
/// best at `place` of `gray`, to a small fraction of a pixel, less exactly
/// where it is much less alike than `rival`, how alike it is elsewhere.
fn settle(patch: &Patch, offset: [f32; 2], gray: &Gray, place: Place, rival: f32) -> Spot {
    let aligned = align(patch, gray, place.at, rival).unwrap_or(Aligned {
        shift: [0.0, 0.0],
        turned: [1.0, 0.0],
        shear: [0.0, 0.0],
        score: 0.0,
    });
    let [dx, dy] = aligned.offset(offset);
    let point = [
        place.at.0 as f32 + aligned.shift[0] + dx,
        place.at.1 as f32 + aligned.shift[1] + dy,
    ];
    Spot {
        point: gray.to_point(point),
        turned: Turned {
            turn: aligned.turn(),
            growth: aligned.growth(),
        },
        score: aligned.score,
        unique: true,
    }
}

/// The sizes of patch a template is taken in: in the full copy and the
/// smaller ones, and in the detail copy, as indexes of `PATCH_RADII`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Sizes {
    full: Option<usize>,
    detail: Option<usize>,
}

/// The picture around a point, in each copy of a frame.
struct Template {
    sizes: Sizes,
    /// For each copy, the full one first, the patch around the point and
    /// how far the point is from the patch's center, in that copy's pixels.
    /// Nothing for a copy where the patch reaches outside or is plain.
    levels: [Option<(Patch, [f32; 2])>; LEVELS],
    /// The same in the detail copy, where the frame has one with detail
    /// enough around the point.
    detail: Option<(Patch, [f32; 2])>,
}

impl Template {
    /// The picture around `point` of `from`, in the sizes of patch that suit
    /// it.
    fn take(from: &Pyramid, point: [f32; 2]) -> Option<Template> {
        let ((x, y), _) = from.levels[0].nearest(point);
        let full = size_at(&from.levels[0], x, y, PATCH_RADII.len()).map(|(size, _)| size);
        // The detail copy only where a small patch pins the point down.
        let detail = from.detail.as_ref().and_then(|gray| {
            let ((x, y), _) = gray.nearest(point);
            size_at(gray, x, y, DETAIL_SIZES)
                .filter(|(_, quality)| *quality == Quality::Good)
                .map(|(size, _)| size)
        });
        Template::sized(from, point, Sizes { full, detail })
    }

    fn sized(from: &Pyramid, point: [f32; 2], sizes: Sizes) -> Option<Template> {
        let levels = std::array::from_fn(|level| {
            let size = sizes.full?;
            let gray = &from.levels[level];
            let ((x, y), offset) = gray.nearest(point);
            let radius = PATCH_RADII[size][LEVELS - 1 - level];
            Patch::take(gray, x, y, radius).map(|patch| (patch, offset))
        });
        let detail = sizes.detail.and_then(|size| {
            let gray = from.detail.as_ref()?;
            let ((x, y), offset) = gray.nearest(point);
            Patch::take(gray, x, y, PATCH_RADII[size][LEVELS - 1]).map(|patch| (patch, offset))
        });
        // The full copy, or the detail copy, places the point exactly, so
        // one must have a patch.
        (levels[0].is_some() || detail.is_some()).then_some(Template {
            sizes,
            levels,
            detail,
        })
    }

    /// The picture around `point` of `from`, in the sizes of patch `sizes`,
    /// as it would look turned and grown by `turned` about the point.
    fn turned(from: &Pyramid, point: [f32; 2], sizes: Sizes, turned: Turned) -> Option<Template> {
        if turned.little() {
            return Template::sized(from, point, sizes);
        }
        let patch = |gray: &Gray, radius: i32| {
            Patch::turned(
                gray,
                gray.to_pixels(point),
                radius,
                turned.turn,
                turned.growth,
            )
            .map(|patch| (patch, [0.0, 0.0]))
        };
        let levels = std::array::from_fn(|level| {
            patch(
                &from.levels[level],
                PATCH_RADII[sizes.full?][LEVELS - 1 - level],
            )
        });
        let detail = sizes
            .detail
            .and_then(|size| patch(from.detail.as_ref()?, PATCH_RADII[size][LEVELS - 1]));
        (levels[0].is_some() || detail.is_some()).then_some(Template {
            sizes,
            levels,
            detail,
        })
    }

    /// Where the patch of the full copy fits best in `to`'s, looked for
    /// within `reach` of `near` through the smaller copies, and at full
    /// size just around `near` and `origin`, where the point was.
    fn find_full(
        &self,
        to: &Pyramid,
        near: [f32; 2],
        origin: [f32; 2],
        reach: Reach,
    ) -> Option<Spot> {
        let (patch, offset) = self.levels[0].as_ref()?;
        let target = &to.levels[0];
        // An object smaller than the smaller copies' patches is lost in
        // them among what does not move around it, but not at full size:
        // where it was expected, and, as it may have stopped, where it was.
        let mut places = peaks(patch, *offset, target, near, LOCAL_RADIUS);
        if to.pixels_apart(origin, near) > SEARCH_OVERLAP {
            places.extend(peaks(patch, *offset, target, origin, LOCAL_RADIUS));
        }
        // In the smallest copy with a patch, too near the edge or too plain
        // in smaller ones. What fits best in it may not at full size, so
        // each place that may be it is looked at closer.
        let widest = (0..LEVELS).rev().find(|l| self.levels[*l].is_some())?;
        let (small, small_offset) = self.levels[widest].as_ref()?;
        let radius = reach.radius() << (LEVELS - 1 - widest);
        let point = |level: usize, offset: [f32; 2], place: Place| {
            to.levels[level]
                .to_point([place.at.0 as f32 + offset[0], place.at.1 as f32 + offset[1]])
        };
        for start in peaks(small, *small_offset, &to.levels[widest], near, radius) {
            let mut guess = (point(widest, *small_offset, start), widest, start);
            for level in (0..widest).rev() {
                let Some((patch, offset)) = &self.levels[level] else {
                    continue;
                };
                // A pixel of the copy it was found in spans this many of
                // this copy's.
                let radius = REFINE_RADIUS << (guess.1 - level - 1);
                if let Some(place) = sharpen(patch, *offset, &to.levels[level], guess.0, radius) {
                    guess = (point(level, *offset, place), level, place);
                }
            }
            if guess.1 == 0 {
                places.push(guess.2);
            }
        }
        // The smallest copy's patch takes in the most around the point.
        // It is lined up too, as one between two pixels there looks less
        // like it than one on a pixel.
        choose(patch, *offset, target, near, places, |spot| {
            let around = &to.levels[widest];
            sharpen(small, *small_offset, around, spot.point, 1).map_or(0.0, |place| {
                settle(small, *small_offset, around, place, 0.0).score
            })
        })
    }

    /// Where the point is in `to`, looked for within `reach` of `near`,
    /// where it is expected, and just around `origin`, where it was, from 0
    /// to 1.
    fn find(&self, to: &Pyramid, near: [f32; 2], origin: [f32; 2], reach: Reach) -> Option<Spot> {
        let full = self.find_full(to, near, origin, reach);
        let (Some((patch, offset)), Some(gray)) = (&self.detail, &to.detail) else {
            return full;
        };
        // Placed last in the detail copy, near where the full copy found
        // it, or, for an object too small even for the full copy's patch,
        // near where it was expected or was.
        let refined = full.and_then(|full| {
            let place = sharpen(patch, *offset, gray, full.point, DETAIL_REFINE)?;
            Some(Spot {
                unique: full.unique,
                ..settle(patch, *offset, gray, place, 0.0)
            })
        });
        // Fine detail can be noisy or repeat. Keep the better-supported
        // full patch if the detail confirms the match but fits less well.
        // With no confirmation, look for a small object independently.
        let refined = match (full, refined) {
            (Some(full), Some(detail))
                if full.unique
                    && detail.score >= MIN_SCORE
                    && full.score > detail.score + DETAIL_PREFERENCE =>
            {
                Some(full)
            }
            (_, detail) => detail,
        };
        if refined.is_some_and(|spot| spot.score >= TRUSTED_SCORE) {
            return refined;
        }
        let mut places = peaks(patch, *offset, gray, near, DETAIL_LOCAL);
        if to.pixels_apart(origin, near) > SEARCH_OVERLAP {
            places.extend(peaks(patch, *offset, gray, origin, DETAIL_LOCAL));
        }
        let local = choose(patch, *offset, gray, near, places, |_| 0.0);
        match (refined, local) {
            (Some(refined), Some(local)) if local.score <= refined.score + DETAIL_PREFERENCE => {
                Some(refined)
            }
            (refined, local) => local.or(refined).or(full),
        }
    }
}

/// How alike the picture is, where it fits best in `to` within `reach` of
/// `near`, to that around `point` of `from` turned and grown by each of
/// `TURNS` and `GROWTHS`, by the patch of the smallest copy that has one,
/// of `sizes`: a rough guess at how well each fits. The best few, the most
/// alike first.
fn likely_turns(
    from: &Pyramid,
    to: &Pyramid,
    template: &Template,
    point: [f32; 2],
    near: [f32; 2],
    reach: Reach,
) -> Vec<Turned> {
    let level = (0..LEVELS).rev().find(|l| template.levels[*l].is_some());
    let Some((level, size)) = level.zip(template.sizes.full) else {
        return Vec::new();
    };
    let (gray, target) = (&from.levels[level], &to.levels[level]);
    let radius = PATCH_RADII[size][LEVELS - 1 - level];
    // At full size only as far as a point is looked for there anyway: so many
    // turns of so large a patch over most of the frame would take seconds.
    // During recovery two reference frames may each search most of
    // the image. Try fewer combinations and only refine a promising one.
    let far = reach == Reach::Far;
    let reach = match level {
        0 => LOCAL_RADIUS,
        _ => reach.radius() << (LEVELS - 1 - level),
    };
    let Some(area) = Area::new(target, center(target, [0.0, 0.0], near), reach, radius) else {
        return Vec::new();
    };
    let mut rough: Vec<(f32, Turned)> = TURNS
        .iter()
        .flat_map(|&turn| GROWTHS.iter().map(move |&growth| Turned { turn, growth }))
        .filter(|turned| {
            *turned != Turned::NOT
                && (!far || turned.growth == 1.0 || [0.0, -30.0, 30.0].contains(&turned.turn))
        })
        .filter_map(|turned| {
            let at = gray.to_pixels(point);
            let patch = Patch::turned(gray, at, radius, turned.turn, turned.growth)?;
            Some((area.best(&patch)?.score, turned))
        })
        .collect();
    rough.sort_by(|a, b| b.0.total_cmp(&a.0));
    if far {
        rough.retain(|(score, _)| *score > 0.65);
    }
    rough.truncate(if far { 1 } else { TURNS_TRIED });
    rough.into_iter().map(|(_, turned)| turned).collect()
}

/// How much is tried to find a point by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Effort {
    /// What finds most points, as something else is tried next.
    Quick,
    /// Turned and grown too, and on larger surfaces.
    Full,
}

/// Where the point `point` of `from` is in `to`, by the picture around it
/// and the local motion grid, looked for within `reach` of `near`.
fn follow_one(
    from: &Pyramid,
    to: &Pyramid,
    point: [f32; 2],
    near: [f32; 2],
    reach: Reach,
    effort: Effort,
) -> Option<Found> {
    let grid = || motion::follow(from, to, point, near, reach, effort);
    let Some(template) = Template::take(from, point) else {
        // The grid can still refine a patch centered just inside the edge.
        return if reach == Reach::Near {
            grid().filter(|found| {
                let r = PATCH_RADII[0][LEVELS - 1] as f32;
                let inner = |gray: &Gray, p: [f32; 2]| {
                    let [x, y] = gray.to_pixels(p);
                    gray.to_point([
                        x.clamp(r, gray.width as f32 - 1.0 - r),
                        y.clamp(r, gray.height as f32 - 1.0 - r),
                    ])
                };
                let clear = |a: &Pyramid, b: &Pyramid, p: [f32; 2], n: [f32; 2]| {
                    if a.levels[0].height <= 2 * r as usize {
                        return false;
                    }
                    let q = inner(&a.levels[0], p);
                    let n = [n[0] + q[0] - p[0], n[1] + q[1] - p[1]];
                    Template::take(a, q)
                        .and_then(|t| t.find(b, n, q, reach))
                        .is_none_or(|s| s.unique || s.score < MIN_SCORE)
                };
                let back = [
                    found.point[0] - (near[0] - point[0]),
                    found.point[1] - (near[1] - point[1]),
                ];
                clear(from, to, point, near) && clear(to, from, found.point, back)
            })
        } else {
            None
        };
    };
    // How far looking for the point back from where it was found, by patches
    // turned and grown back, expecting it to have moved back as far as it
    // was expected to move, lands from where it started.
    let checked = |spot: Spot| {
        let mut found = Found {
            point: spot.point,
            turned: spot.turned,
            score: spot.score,
            round_trip: 0.0,
            unique: spot.unique,
            strayed: strayed(from, spot.point, near, reach),
            evidence: Evidence::Direct,
        };
        // The two directions share the score. Skip the reverse search if
        // even a perfect return could not make this a confident match.
        let best_back = Found {
            score: f32::midpoint(found.score, 1.0),
            ..found
        };
        if found.score < MIN_SCORE || !best_back.sure() {
            found.round_trip = f32::INFINITY;
            return found;
        }
        let expected = [
            spot.point[0] - (near[0] - point[0]),
            spot.point[1] - (near[1] - point[1]),
        ];
        if let Some(back) = Template::turned(to, spot.point, template.sizes, spot.turned.back())
            .and_then(|back| back.find(from, expected, spot.point, reach))
            .filter(|back| back.score >= MIN_SCORE)
        {
            found.round_trip = from.pixels_apart(back.point, point);
            found.unique = back.unique;
            // Share the residual between the two frames. Always taking
            // the forward fit alone can accumulate a subpixel bias.
            if found.round_trip < MAX_ROUND_TRIP && back.unique {
                let (sin, cos) = found.turned.turn.to_radians().sin_cos();
                let [x, y] = from.levels[0].to_pixels(point);
                let [bx, by] = from.levels[0].to_pixels(back.point);
                let [tx, ty] = to.levels[0].to_pixels(found.point);
                let (dx, dy) = (
                    (x - bx) * 0.5 * found.turned.growth,
                    (y - by) * 0.5 * found.turned.growth,
                );
                found.point =
                    to.levels[0].to_point([tx + dx * cos - dy * sin, ty + dx * sin + dy * cos]);
            }
            found.score = f32::midpoint(found.score, back.score);
        } else {
            found.round_trip = f32::INFINITY;
        }
        found
    };
    let returns_to_several = |found: &Found| {
        let expected = [
            found.point[0] - (near[0] - point[0]),
            found.point[1] - (near[1] - point[1]),
        ];
        Template::turned(to, found.point, template.sizes, found.turned.back())
            .and_then(|back| back.find(from, expected, found.point, reach))
            .is_some_and(|back| back.score >= MIN_SCORE && !back.unique)
    };
    // On a weak forward match, check the grid before the direct match’s
    // reverse search. The grid keeps only one peak per cell, so it must never
    // override an ambiguous forward or reverse match.
    let spot = template.find(to, near, point, reach);
    let grid_first = reach == Reach::Near && spot.is_none_or(|p| p.unique && p.score < 0.94);
    if grid_first
        && let Some(found) = grid()
        && !returns_to_several(&found)
    {
        return Some(found);
    }
    let plain = spot.map(checked);
    if plain.is_some_and(|f| f.sure() && f.score >= TRUSTED_SCORE) {
        return plain;
    }
    if !grid_first
        && plain.is_none_or(|f| f.unique)
        && let Some(supported) = grid()
        && !returns_to_several(&supported)
    {
        return Some(supported);
    }
    if effort == Effort::Quick {
        return plain;
    }
    // Not found as it looked, or not very alike: as it would look turned or
    // grown, trying through every copy only those that fit best in the
    // smallest.
    let turned = likely_turns(from, to, &template, point, near, reach)
        .into_iter()
        .filter_map(|turned| {
            let found = Template::turned(from, point, template.sizes, turned)?
                .find(to, near, point, reach)?;
            Some(Spot {
                turned: turned.then(found.turned),
                ..found
            })
        })
        .max_by(|a, b| a.score.total_cmp(&b.score))
        .map(checked);
    match (plain, turned) {
        (Some(plain), Some(turned))
            if plain.sure()
                && (!turned.sure() || turned.score < plain.score + TURNED_PREFERENCE) =>
        {
            Some(plain)
        }
        (_, Some(turned)) if turned.sure() => Some(turned),
        (plain, turned) => plain.or(turned),
    }
}

/// Where the point `point` of `from` is in `to`, looked for within `reach`
/// of `near`, where it is expected to be, which is where it was unless it
/// is expected to have moved on. Found clearly by the picture around it, it
/// is taken; otherwise the spots of detail around it decide, where enough
/// of them agree near where it was expected. Near an edge, the grid can use
/// a patch centered just inside the picture.
pub fn follow(
    from: &Pyramid,
    to: &Pyramid,
    point: [f32; 2],
    near: [f32; 2],
    reach: Reach,
) -> Option<Found> {
    let alone = follow_one(from, to, point, near, reach, Effort::Full);
    if alone.is_some_and(|f| {
        f.sure()
            && (matches!(f.evidence, Evidence::Grid(_))
                || (f.score >= TRUSTED_SCORE && f.doubt() <= TRUSTED_DOUBT))
    }) {
        return alone;
    }
    let full = &from.levels[0];
    let ((x, y), _) = full.nearest(point);
    let radius = size_at(full, x, y, PATCH_RADII.len())
        .map_or(PATCH_RADII[0][LEVELS - 1], |(size, _)| {
            PATCH_RADII[size][LEVELS - 1]
        });
    // Where the spots around it agree it went is often more sure than a
    // match that is not clear, whether partly hidden or mistaken.
    let carried = carried(full, to, point, near, radius * 3 / 2).map(|found| Found {
        strayed: strayed(from, found.point, near, reach),
        ..found
    });
    match (alone, carried) {
        (Some(alone), Some(carried)) if alone.sure() && alone.doubt() <= carried.doubt() => {
            Some(alone)
        }
        (alone, carried) => carried.or(alone),
    }
}

/// As `follow`, for a point found on the frame before, between captured
/// frames. One that hardly moved before and is not found clearly at once is
/// also followed by how the surface around it moved (`surface`), which
/// decides where the two differ and it is sure. This takes the place of
/// what else `follow` would try, which takes longer and is wrong as often
/// as right.
pub fn follow_closely(
    from: &Pyramid,
    to: &Pyramid,
    point: [f32; 2],
    near: [f32; 2],
) -> Option<Found> {
    if to.pixels_apart(point, near) > HARDLY_MOVED {
        return follow(from, to, point, near, Reach::Near);
    }
    let alone = follow_one(from, to, point, near, Reach::Near, Effort::Quick);
    if alone.is_some_and(|f| f.sure() && f.doubt() <= CLEAR_DOUBT) {
        return alone;
    }
    let Some(surface) = surface::follow(from, to, point, near, MAX_DOUBT) else {
        return alone;
    };
    match alone {
        Some(alone) if alone.sure() && to.pixels_apart(alone.point, surface.point) <= AGREED => {
            Some(alone)
        }
        _ => Some(surface),
    }
}

/// Where the point `point` of `key`, a frame it was placed on, is in `to`
/// by the surface around it, where that is clear and lands within `reach`
/// pixels of the full copy of `near`, where it was followed to.
pub fn anchor(
    key: &Pyramid,
    point: [f32; 2],
    to: &Pyramid,
    near: [f32; 2],
    reach: f32,
) -> Option<Found> {
    surface::anchor(key, to, point, near, MAX_ANCHOR_DOUBT)
        .filter(|f| to.pixels_apart(f.point, near) <= reach)
}

/// How far, in pixels of the full copy of `from`, a point found at `found`
/// is from `near`, where it was expected, looked for within `reach`.
fn strayed(from: &Pyramid, found: [f32; 2], near: [f32; 2], reach: Reach) -> f32 {
    match reach {
        Reach::Near => from.pixels_apart(found, near),
        Reach::Far => 0.0,
    }
}

/// Where the point `point` of `key`, a frame it was placed on, is in `to`,
/// looked for only just around `near`, where it was followed to, as the
/// picture around it would look having turned and grown by `turned` since:
/// so a point followed through many frames is held to the picture it was
/// placed on, however far the object turned meanwhile a little at a time,
/// rather than drifting off it a little at each. How the picture turned and
/// grew is since `key` too. In the detail copies where both frames have
/// them.
pub fn hold(
    key: &Pyramid,
    point: [f32; 2],
    to: &Pyramid,
    near: [f32; 2],
    turned: Turned,
) -> Option<Found> {
    let sizes = Template::take(key, point)?.sizes;
    let template = Template::turned(key, point, sizes, turned)?;
    let ((patch, offset), gray, radius) = match (&template.detail, &to.detail) {
        (Some(patch), Some(gray)) => (patch, gray, KEY_RADIUS * DETAIL_TIMES as i32),
        _ => (template.levels[0].as_ref()?, &to.levels[0], KEY_RADIUS),
    };
    let place = sharpen(patch, *offset, gray, near, radius)?;
    let spot = settle(patch, *offset, gray, place, 0.0);
    let since = if turned.little() { Turned::NOT } else { turned };
    Some(Found {
        point: spot.point,
        turned: since.then(spot.turned),
        score: spot.score,
        round_trip: 0.0,
        unique: true,
        strayed: 0.0,
        evidence: Evidence::Direct,
    })
}

/// How well the point `point` of `pyramid` can be followed (AT35): as well
/// as its full copy or its detail copy pins it down.
pub fn quality(pyramid: &Pyramid, point: [f32; 2]) -> Quality {
    let full = &pyramid.levels[0];
    let ((x, y), _) = full.nearest(point);
    let full = size_at(full, x, y, PATCH_RADII.len()).map(|(_, quality)| quality);
    let detail = pyramid.detail.as_ref().and_then(|gray| {
        let ((x, y), _) = gray.nearest(point);
        size_at(gray, x, y, DETAIL_SIZES).map(|(_, quality)| quality)
    });
    match (full, detail) {
        (Some(Quality::Good), _) | (_, Some(Quality::Good)) => Quality::Good,
        (Some(_), _) | (_, Some(_)) => Quality::Weak,
        (None, None) => Quality::Plain,
    }
}

#[cfg(test)]
mod tests;
