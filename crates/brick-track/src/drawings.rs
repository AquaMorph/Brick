//! Drawings following a point of the picture through the active take's
//! frames and live view (AT35, AT38).
//!
//! The point is followed from each frame it was placed on, the one it was
//! picked on and any it was placed on by hand, to each frame beside it in
//! turn, both ways, as far as the next frame it was placed on, on a
//! background thread, so the UI never waits for it (AT12). Between two
//! frames it was placed on, where it was followed to from each is blended,
//! the nearer counting more, so it meets both without a jump. At each step
//! the point is held to the picture of the frame it was placed on, turned
//! and grown as the object has since, while that still looks like it, so it
//! does not drift off a little at each frame, and a place in doubt that
//! looks nothing like that picture is not taken. Where it no longer looks
//! quite like it, the surface around it there may still place it. A point
//! lost is looked for again farther afield, by the picture of the frame it
//! was last found on and then by that of the frame it was placed on, until
//! it is found.
//!
//! Each step is remembered by what it was worked out from, so a capture or
//! a frame edit only has the steps it changed to follow again. In live
//! view the point is followed from the frame before the capture point
//! (AT13) to each new live view frame, skipping frames that arrive while
//! one is followed, so it never falls behind the camera (CT2).
//!
//! A point set in live view is found on the frame before the capture
//! point and set there. With no frame there, or where it is not found, it
//! is set on the frame the next capture takes, and the live view picture it
//! was set on is held until that frame is captured: live view follows it
//! from that picture meanwhile, and then it is found on the new frame.

use std::collections::{HashMap, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread;

use crate::{self as track, Pyramid, Quality, Reach, Turned};
use brick_camera::Frame;
use brick_project::{Anchor, Drawing, Point, Preview, Project, TakeId};

/// How many frames the background thread keeps ready to compare.
const KEPT_FRAMES: usize = 10;

/// The minimum score for the original placement to correct drift. Give
/// the two positions equal weight when the older view scores KEY_SHORTFALL
/// below the recent one, and trust it more as the scores draw closer.
const KEY_SCORE: f32 = 0.75;
const KEY_SHORTFALL: f32 = 0.05;

/// How alike, from -1 to 1, the picture must be where a point lost is
/// found again far afield, so something else a little like it, such as
/// another puppet of the same kind, is not taken for it.
const FOUND_AGAIN_SCORE: f32 = 0.85;

/// How close a fallback match must be to the predicted point, in pixels
/// of the working image, to resume tracking without a second confirmation.
const RECOVERY_RADIUS: f32 = 24.0;

/// How much a place may be doubted (`track::Found::doubt`), where a point is
/// followed from the frame before, and still be taken however unlike the
/// picture of the frame it was placed on it is, as where the object turned
/// away or its face was swapped since, and how alike to that picture, from
/// -1 to 1, one more in doubt must be.
const PLAIN_DOUBT: f32 = 0.155;
const MIN_KEY_SCORE: f32 = 0.6;

/// How far, in pixels of the frames as compared (`track::WORK_WIDTH`), the
/// picture of the frame the point was placed on may move it from where it
/// was followed to.
const MAX_DRIFT: f32 = 2.0;

/// A point this much like the picture of the frame it was placed on needs
/// nothing more to place it. Otherwise the surface around it there may move
/// it, from where it was followed to, at least and at most so far, in
/// pixels of the frames as compared. Nearer, the point's own patch places
/// it better, and farther, the two are at odds.
const CLEAR_KEY_SCORE: f32 = 0.9;
const ANCHOR_SLACK: f32 = 1.0;
const ANCHOR_REACH: f32 = 15.0;

/// How far apart, across or down and from 0 to 1, where the point was
/// followed to from the frames it was placed on either side may be for the
/// two to be blended. Farther apart, one of them went astray, and the one
/// followed from the nearer frame is taken.
const MAX_DISAGREEMENT: f32 = 0.006;

/// How far, across or down and from 0 to 1, the point in live view must
/// move to be moved, so the camera's noise does not make the drawing
/// shimmer.
const LIVE_STILL: f32 = 0.0004;

/// Where the followed point is on a frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Followed {
    pub point: Point,
    /// Whether the point was lost on this frame, or before it, so it stays
    /// where it was last found (AT35).
    pub lost: bool,
    /// Whether the point was placed here, by picking it or by hand, rather
    /// than followed here (AT38).
    pub placed: bool,
}

impl Followed {
    fn found(point: Point) -> Followed {
        Followed {
            point,
            lost: false,
            placed: false,
        }
    }

    /// Lost, so shown where it was last found.
    fn lost(point: Point) -> Followed {
        Followed {
            lost: true,
            ..Followed::found(point)
        }
    }

    pub fn placed(point: Point) -> Followed {
        Followed {
            placed: true,
            ..Followed::found(point)
        }
    }
}

/// Which way through the take's frames a chain of steps goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Way {
    Forward,
    Back,
}

/// A chain of steps: from a frame a drawing's point was placed on, one way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct ChainId {
    drawing: u32,
    /// The image number of the frame the point was placed on.
    key: u32,
    way: Way,
}

/// One step of following a point: from the frame it was last found on,
/// where it is there, how far it moved to get there, and how the picture
/// around it turned and grew since the frame it was placed on, to another
/// frame, held to the picture of the frame it was placed on, and how far it
/// is looked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct StepKey {
    from: u32,
    point: [u32; 2],
    motion: [u32; 2],
    turned: [u32; 2],
    to: u32,
    key: u32,
    key_point: [u32; 2],
    reach: Reach,
}

fn bits(point: Point) -> [u32; 2] {
    point.map(f32::to_bits)
}

/// Where a step found the point, and how the picture around it turned and
/// grew since the frame it was placed on.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Seen {
    point: Point,
    turned: Turned,
}

/// Where a chain of steps has got to: the frame the point was last found
/// on, where it is there, how far it moved in the step that found it there,
/// how the picture around it turned and grew since the frame it was placed
/// on, and whether it was lost since.
#[derive(Debug, Clone, Copy, PartialEq)]
struct At {
    frame: u32,
    point: Point,
    motion: Point,
    turned: Turned,
    lost: bool,
}

impl At {
    fn start((frame, point): (u32, Point)) -> At {
        At {
            frame,
            point,
            motion: [0.0, 0.0],
            turned: Turned::NOT,
            lost: false,
        }
    }

    /// The next step, to `to`, of a chain from `key`. A point lost is
    /// looked for farther afield.
    fn step(&self, to: u32, key: (u32, Point)) -> StepKey {
        StepKey {
            from: self.frame,
            point: bits(self.point),
            motion: bits(self.motion),
            turned: bits([self.turned.turn, self.turned.growth]),
            to,
            key: key.0,
            key_point: bits(key.1),
            reach: self.reach(),
        }
    }

    fn reach(&self) -> Reach {
        if self.lost { Reach::Far } else { Reach::Near }
    }

    /// Where the point is expected next: as far on again as it moved last,
    /// as a moving object keeps moving between frames much as it did.
    fn expected(&self) -> Point {
        [
            self.point[0] + self.motion[0],
            self.point[1] + self.motion[1],
        ]
    }

    /// Where the chain is after a step to `to` that found the point at
    /// `found`, or did not, and where the point is shown there: where it
    /// was last found until it is found again.
    fn after(self, to: u32, found: Option<Seen>) -> (At, Followed) {
        match found {
            Some(Seen { point, turned }) => (
                At {
                    frame: to,
                    point,
                    motion: [point[0] - self.point[0], point[1] - self.point[1]],
                    turned,
                    lost: false,
                },
                Followed::found(point),
            ),
            None => (At { lost: true, ..self }, Followed::lost(self.point)),
        }
    }
}

/// A frame by its image number, and where its live view image is (P14).
type Image = (u32, PathBuf);

/// A point to follow into a live view frame: from where on which picture,
/// where it is expected, and how far to look.
struct LivePoint {
    drawing: u32,
    from: Source,
    point: Point,
    near: Point,
    reach: Reach,
}

/// A picture a point is followed from, probed on, or set on (AT35).
pub enum Source {
    /// A frame's live view image (P14).
    Frame(PathBuf),
    Live(Arc<Frame>),
}

/// A chain of steps the background thread works through.
struct Running {
    id: ChainId,
    /// The frame the point was placed on, and where, which it is held to.
    key: (Image, Point),
    at: At,
    /// Where the image of the frame the point was last found on is.
    from: PathBuf,
    steps: VecDeque<Image>,
}

enum Job {
    /// Follow a drawing's point through its steps in turn. A new chain with
    /// the same id replaces this one.
    Chain(Running),
    /// Stop following chains whose point was placed elsewhere since.
    Stop(Vec<ChainId>),
    /// Follow points into a live view frame.
    Live {
        frame: Arc<Frame>,
        points: Vec<LivePoint>,
    },
    /// Find where the point `point` of a live view frame is on the frame at
    /// `on`, for a point set in live view.
    Locate {
        request: u64,
        frame: Arc<Frame>,
        point: Point,
        on: PathBuf,
    },
    /// How well the point `point` of a picture can be followed, for
    /// picking it. Only the newest is answered.
    Probe { source: Source, point: Point },
}

enum Done {
    Step(StepKey, Option<Seen>),
    /// For each drawing, where its point was followed from and where it
    /// was found, if it was.
    Live(Vec<(u32, Point, Option<Point>)>),
    Located(u64, Option<Point>),
    Probed(Point, Quality),
}

/// Whether a point found within `reach` counts: alike enough and leading
/// back to where it started, and, found far afield, more alike still.
fn counts(found: &track::Found, reach: Reach) -> bool {
    found.sure() && (reach == Reach::Near || found.score >= FOUND_AGAIN_SCORE)
}

/// A step from `from`, where the point is as `at` has it, to `to`, held to
/// the picture of `key`, the frame the point was placed on, where the point
/// is at its point, when that is another frame. Where the point is on `to`,
/// if it was found.
fn step(from: &Pyramid, at: &At, key: Option<(&Pyramid, Point)>, to: &Pyramid) -> Option<Seen> {
    let (near, reach) = (at.expected(), at.reach());
    let follow = |from: &Pyramid, point: Point| {
        let found = match reach {
            Reach::Near => track::follow_closely(from, to, point, near),
            Reach::Far => track::follow(from, to, point, near, reach),
        };
        found.filter(|f| counts(f, reach))
    };
    let found = follow(from, at.point).map(|f| (f, at.turned.then(f.turned)));
    let Some((key, placed)) = key else {
        return found.map(|(f, turned)| Seen {
            point: f.point,
            turned,
        });
    };
    let hold = |(found, turned): (track::Found, Turned)| {
        // Blend in a nearby match to the original placement to take out
        // drift without snapping to a weaker match on a changed surface.
        let held = track::hold(key, placed, to, found.point, turned);
        if let Some(held) = held
            && held.score >= KEY_SCORE
            && to.pixels_apart(held.point, found.point) <= MAX_DRIFT
        {
            let amount = ((held.score - found.score + KEY_SHORTFALL) * 5.0 + 0.5).clamp(0.15, 1.0);
            let point =
                std::array::from_fn(|i| found.point[i] + (held.point[i] - found.point[i]) * amount);
            let seen = Seen {
                point,
                turned: if amount > 0.4 { held.turned } else { turned },
            };
            return Some((seen, held.score >= CLEAR_KEY_SCORE));
        }
        // Followed on from a mistake, a point would never be found again.
        // The surface around it moves on whatever the point looks like, so
        // it alone never says it is still the same.
        let plain = reach == Reach::Near && found.doubt() <= PLAIN_DOUBT && !found.by_surface();
        let seen = Seen {
            point: found.point,
            turned,
        };
        (plain || held.is_some_and(|held| held.score >= MIN_KEY_SCORE)).then_some((seen, false))
    };
    // The object may look more as it did on the frame the point was placed
    // on than on the one it was last found on, such as one half hidden, or
    // may have been mistaken for something else there.
    if let Some((seen, clear)) = found.and_then(hold) {
        if clear || reach == Reach::Far {
            return Some(seen);
        }
        // The surface around the point may still show where it is when the
        // point itself has changed too much to be held to how it looked.
        let anchored = track::anchor(key, placed, to, seen.point, ANCHOR_REACH)
            .filter(|a| to.pixels_apart(a.point, seen.point) > ANCHOR_SLACK);
        return Some(Seen {
            point: anchored.map_or(seen.point, |a| a.point),
            ..seen
        });
    }
    if reach == Reach::Near {
        // If the last view was already obscured, the original may still
        // give a clear match. Require the same resemblance as after a
        // loss and a confident return before continuing the chain.
        let matched = track::follow(key, to, placed, near, reach)?;
        return (matched.sure()
            && matched.score >= FOUND_AGAIN_SCORE
            && matched.doubt() < PLAIN_DOUBT
            && to.pixels_apart(near, matched.point) < RECOVERY_RADIUS)
            .then_some(Seen {
                point: matched.point,
                turned: matched.turned,
            });
    }
    if let Some((seen, _)) = follow(key, placed).and_then(|f| hold((f, f.turned))) {
        return Some(seen);
    }
    // The original appearance may have changed entirely. As a last
    // resort keep a particularly strong return near the predicted point,
    // only after looking for the original in case the last match was wrong.
    let (found, turned) = found?;
    (found.doubt() < 0.075 && to.pixels_apart(near, found.point) < RECOVERY_RADIUS).then_some(
        Seen {
            point: found.point,
            turned,
        },
    )
}

/// How many live view frames the background thread keeps ready to compare:
/// the newest, and those points set in live view are followed from.
const KEPT_LIVE: usize = 4;

/// The background thread's frames and live view frames, the most recently
/// used last.
#[derive(Default)]
struct Kept {
    frames: Vec<(PathBuf, Arc<Pyramid>)>,
    live: Vec<(Arc<Frame>, Arc<Pyramid>)>,
}

impl Kept {
    fn get(&mut self, path: &PathBuf) -> Option<Arc<Pyramid>> {
        kept(
            &mut self.frames,
            KEPT_FRAMES,
            path,
            |a, b| a == b,
            || Pyramid::load(path).ok(),
        )
    }

    fn live(&mut self, frame: &Arc<Frame>) -> Option<Arc<Pyramid>> {
        kept(&mut self.live, KEPT_LIVE, frame, Arc::ptr_eq, || {
            Pyramid::from_rgba(frame.width, frame.height, &frame.rgba)
        })
    }

    fn picture(&mut self, source: &Source) -> Option<Arc<Pyramid>> {
        match source {
            Source::Frame(path) => self.get(path),
            Source::Live(frame) => self.live(frame),
        }
    }
}

/// What `list` holds for `key`, made with `make` when it holds nothing,
/// letting go of the one used longest ago once it holds `most`.
fn kept<K: Clone>(
    list: &mut Vec<(K, Arc<Pyramid>)>,
    most: usize,
    key: &K,
    same: impl Fn(&K, &K) -> bool,
    make: impl FnOnce() -> Option<Pyramid>,
) -> Option<Arc<Pyramid>> {
    let entry = match list.iter().position(|(k, _)| same(k, key)) {
        Some(at) => list.remove(at),
        None => (key.clone(), Arc::new(make()?)),
    };
    if list.len() >= most {
        list.remove(0);
    }
    let pyramid = Arc::clone(&entry.1);
    list.push(entry);
    Some(pyramid)
}

impl Running {
    /// Takes the next step, giving back what it found, or nothing once
    /// there are no more.
    fn advance(&mut self, kept: &mut Kept) -> Option<(StepKey, Option<Seen>)> {
        let (number, path) = self.steps.pop_front()?;
        let ((key_number, key_path), key_point) = &self.key;
        let at = self.at;
        let found = match (kept.get(&self.from), kept.get(&path)) {
            (Some(from), Some(to)) => {
                // Followed from the frame it was placed on, it is already
                // held to its picture.
                let key = (at.frame != *key_number)
                    .then(|| kept.get(key_path))
                    .flatten();
                let key = key.as_deref().map(|k| (k, *key_point));
                step(&from, &at, key, &to)
            }
            // A frame that cannot be read loses the point.
            _ => None,
        };
        let key = at.step(number, (*key_number, *key_point));
        let (next, _) = at.after(number, found);
        if found.is_some() {
            self.from = path;
        }
        self.at = next;
        Some((key, found))
    }
}

/// The background thread: it answers live view, picking, and probing
/// first, then works through the chains a step at a time, so a long chain
/// never holds live view back.
fn run(jobs: &Receiver<Job>, done: &Sender<Done>, wake: &impl Fn()) {
    let mut kept = Kept::default();
    let mut chains: VecDeque<Running> = VecDeque::new();
    let mut urgent: VecDeque<Job> = VecDeque::new();
    loop {
        // Wait for work only when there is none.
        let next = if chains.is_empty() && urgent.is_empty() {
            match jobs.recv() {
                Ok(job) => Some(job),
                Err(_) => return,
            }
        } else {
            match jobs.try_recv() {
                Ok(job) => Some(job),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => return,
            }
        };
        if let Some(job) = next {
            match job {
                Job::Chain(chain) => {
                    chains.retain(|c| c.id != chain.id);
                    chains.push_back(chain);
                }
                Job::Stop(ids) => chains.retain(|c| !ids.contains(&c.id)),
                // Only the newest live view frame, and the newest point
                // probed, are worth answering.
                Job::Live { .. } => {
                    urgent.retain(|j| !matches!(j, Job::Live { .. }));
                    urgent.push_back(job);
                }
                Job::Probe { .. } => {
                    urgent.retain(|j| !matches!(j, Job::Probe { .. }));
                    urgent.push_back(job);
                }
                Job::Locate { .. } => urgent.push_back(job),
            }
            // Take every job waiting before doing any.
            continue;
        }
        let answer = if let Some(job) = urgent.pop_front() {
            match job {
                Job::Live { frame, points } => {
                    let live = kept.live(&frame);
                    let results = points
                        .into_iter()
                        .map(|p| {
                            let found = match (kept.picture(&p.from), &live) {
                                (Some(from), Some(live)) => {
                                    track::follow(&from, live, p.point, p.near, p.reach)
                                        .filter(|f| counts(f, p.reach))
                                        .map(|f| f.point)
                                }
                                _ => None,
                            };
                            (p.drawing, p.point, found)
                        })
                        .collect();
                    Done::Live(results)
                }
                Job::Locate {
                    request,
                    frame,
                    point,
                    on,
                } => {
                    // The object may have been moved a long way since the
                    // frame was captured.
                    let found = match (kept.live(&frame), kept.get(&on)) {
                        (Some(live), Some(on)) => {
                            { track::follow(&live, &on, point, point, Reach::Far) }
                                .filter(track::Found::sure)
                                .map(|f| f.point)
                        }
                        _ => None,
                    };
                    Done::Located(request, found)
                }
                Job::Probe { source, point } => {
                    let pyramid = kept.picture(&source);
                    let quality = pyramid.map_or(Quality::Plain, |p| track::quality(&p, point));
                    Done::Probed(point, quality)
                }
                Job::Chain(_) | Job::Stop(_) => continue,
            }
        } else if let Some(mut chain) = chains.pop_front() {
            // A chain is worked through to its end before the next.
            let Some((key, found)) = chain.advance(&mut kept) else {
                continue;
            };
            chains.push_front(chain);
            Done::Step(key, found)
        } else {
            continue;
        };
        if done.send(answer).is_err() {
            return;
        }
        wake();
    }
}

/// What the UI keeps of a drawing that follows a point.
#[derive(Default)]
struct Track {
    /// Where the point is on each frame it has been followed to, by image
    /// number.
    on: HashMap<u32, Followed>,
    progress: Progress,
    /// What `on` was worked out from, so it is worked out again only when
    /// that changes.
    from: u64,
    /// The chains sent, by what they were worked out from. A chain stays
    /// noted once done, so one that somehow left a step out is not sent
    /// again and again.
    sent: HashMap<ChainId, u64>,
    /// Where the point is in the newest live view frame followed to.
    live: Option<Followed>,
}

/// How following a drawing's point through the take is going (AT35).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Progress {
    /// How many of the take's frames, holds aside, it has been followed to
    /// every way it is followed there.
    pub done: usize,
    pub total: usize,
    /// Whether it is still being followed.
    pub working: bool,
}

/// What a point set in live view is for (AT35, AT38).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    /// Picked: the drawing follows it, without moving.
    Pick,
    /// Its target dragged there: placed by hand, the drawing moving with
    /// it.
    Place,
    /// Set on the frame the next capture takes, now captured: where it is
    /// on that frame.
    Settle,
}

/// A point set in live view, being found on a frame (AT35, AT38).
pub struct Locating {
    request: u64,
    pub drawing: u32,
    pub setting: Setting,
    /// The live view picture the point was set on, and where on it.
    pub picture: Arc<Frame>,
    pub picked: Point,
    /// The frame the point is being found on, by image number.
    pub on: u32,
}

/// A point set in live view on the frame the next capture takes, with the
/// picture it was set on, held until that frame is captured (AT35).
struct Held {
    /// The image number the next capture takes.
    number: u32,
    picture: Arc<Frame>,
    point: Point,
}

/// Follows the points drawings follow (AT35, AT38). What starts work here
/// takes a `wake`, called on the background thread each time an answer is
/// ready to be taken.
#[derive(Default)]
pub struct Follow {
    worker: Option<(Sender<Job>, Receiver<Done>)>,
    /// Steps followed so far, and where each found the point, if it did.
    steps: HashMap<StepKey, Option<Seen>>,
    /// Bumped whenever a step arrives, so tracks are worked out again.
    version: u64,
    tracks: HashMap<u32, Track>,
    /// Whether a live view frame is being followed, and the newest one sent.
    live_busy: bool,
    live_sent: Option<Arc<Frame>>,
    /// Points set in live view being found on a frame.
    locating: Vec<Locating>,
    /// Points set in live view, with where they were found, if they were,
    /// waiting to be taken.
    located: Vec<(Locating, Option<Point>)>,
    /// Points set in live view on the frame the next capture takes, by
    /// drawing.
    held: HashMap<u32, Held>,
    /// What was last probed for picking: the picture, as a hash of where
    /// it is or which live view frame it is, and the point.
    probe_asked: Option<(u64, Point)>,
    /// How well the point last probed can be followed, once that is known.
    probed: Option<(Point, Quality)>,
    next_request: u64,
}

impl Follow {
    fn send(&mut self, wake: &(impl Fn() + Clone + Send + 'static), job: Job) {
        let (jobs, _) = self.worker.get_or_insert_with(|| {
            let (job_sender, job_receiver) = mpsc::channel();
            let (done_sender, done_receiver) = mpsc::channel();
            let wake = wake.clone();
            thread::spawn(move || run(&job_receiver, &done_sender, &wake));
            (job_sender, done_receiver)
        });
        // The thread only stops once this side is dropped.
        let _ = jobs.send(job);
    }

    fn receive(&mut self) {
        let Some((_, done)) = &self.worker else {
            return;
        };
        for answer in done.try_iter() {
            match answer {
                Done::Step(key, found) => {
                    self.steps.insert(key, found);
                    self.version += 1;
                }
                Done::Live(results) => {
                    self.live_busy = false;
                    for (drawing, from, found) in results {
                        if let Some(track) = self.tracks.get_mut(&drawing) {
                            track.live = Some(still(track.live, from, found));
                        }
                    }
                }
                Done::Located(request, point) => {
                    if let Some(at) = self.locating.iter().position(|l| l.request == request) {
                        let locating = self.locating.remove(at);
                        self.located.push((locating, point));
                    }
                }
                // Only the newest probe is answered, so every answer is the
                // newest there is.
                Done::Probed(point, quality) => self.probed = Some((point, quality)),
            }
        }
    }

    /// Follows the points of `drawings` that follow one in `take`, through
    /// its frames and, while `live` is given, to the newest live view frame
    /// from the frame before the capture point `point`.
    pub fn update(
        &mut self,
        wake: &(impl Fn() + Clone + Send + 'static),
        project: &Project,
        take: TakeId,
        drawings: &[Drawing],
        point: usize,
        live: Option<&Arc<Frame>>,
    ) {
        self.receive();
        let frames = project.take(take).map_or(&[][..], |t| t.frames());
        let mut distinct = frames.to_vec();
        distinct.dedup();
        let mut stopped = Vec::new();
        self.tracks.retain(|id, track| {
            let followed = drawings
                .iter()
                .any(|d| d.id == *id && d.anchor(take.take).is_some());
            if !followed {
                stopped.extend(track.sent.keys().copied());
            }
            followed
        });
        let path = |n: u32| project.frame_path(take, n, Preview::Low);
        let live_from = live_from(frames, point);
        let mut live_points = Vec::new();
        let mut jobs = Vec::new();
        // A point held for the frame the next capture takes is let go once
        // it is set elsewhere, and found on that frame once it is captured.
        self.held.retain(|id, held| {
            drawings
                .iter()
                .filter_map(|d| d.anchor(take.take).filter(|_| d.id == *id))
                .any(|a| a.placed().any(|p| p == (held.number, held.point)))
        });
        let captured: Vec<u32> = self
            .held
            .iter()
            .filter(|(_, held)| distinct.contains(&held.number))
            .map(|(id, _)| *id)
            .collect();
        let mut settle = Vec::new();
        for id in captured {
            if let Some(held) = self.held.remove(&id) {
                settle.push((id, held));
            }
        }
        for drawing in drawings {
            let Some(anchor) = drawing.anchor(take.take) else {
                continue;
            };
            let keys = placed_on(anchor, &distinct);
            let mut hasher = DefaultHasher::new();
            (&distinct, &keys, self.version).hash(&mut hasher);
            let from = hasher.finish();
            let track = self.tracks.entry(drawing.id).or_default();
            if track.from != from {
                track.from = from;
                let mut wanted = Vec::new();
                let mut chains = Vec::with_capacity(keys.len());
                track.progress.working = false;
                for (i, &(at, frame, point)) in keys.iter().enumerate() {
                    let point = point.map(f32::from_bits);
                    // As far as the next frame the point was placed on,
                    // each way.
                    let end = keys.get(i + 1).map_or(distinct.len(), |k| k.0);
                    let start = if i == 0 { 0 } else { keys[i - 1].0 + 1 };
                    let mut chain = Walked {
                        at,
                        frame,
                        point,
                        forward: Vec::new(),
                        back: Vec::new(),
                    };
                    let forward = distinct[at + 1..end].to_vec();
                    let back: Vec<u32> = distinct[start..at].iter().rev().copied().collect();
                    for (way, order) in [(Way::Forward, forward), (Way::Back, back)] {
                        let (results, missing) = walk(&self.steps, (frame, point), &order);
                        match way {
                            Way::Forward => chain.forward = results,
                            Way::Back => chain.back = results,
                        }
                        let Some((stopped, rest)) = missing else {
                            continue;
                        };
                        track.progress.working = true;
                        // A chain already sent for the same frames from the
                        // same point is still on its way, or left a step
                        // out that sending it again would not fill.
                        let id = ChainId {
                            drawing: drawing.id,
                            key: frame,
                            way,
                        };
                        wanted.push(id);
                        let mut hasher = DefaultHasher::new();
                        (&order, frame, bits(point)).hash(&mut hasher);
                        let sent = hasher.finish();
                        if track.sent.get(&id) == Some(&sent) {
                            continue;
                        }
                        track.sent.insert(id, sent);
                        jobs.push(Job::Chain(Running {
                            id,
                            key: ((frame, path(frame)), point),
                            at: stopped,
                            from: path(stopped.frame),
                            steps: rest.into_iter().map(|n| (n, path(n))).collect(),
                        }));
                    }
                    chains.push(chain);
                }
                // Forgotten too, so a point placed there again is followed.
                track.sent.retain(|id, _| {
                    let kept = wanted.contains(id);
                    if !kept {
                        stopped.push(*id);
                    }
                    kept
                });
                let (on, complete) = combine(&distinct, &chains);
                track.on = on;
                track.progress.done = complete;
                track.progress.total = distinct.len();
            }
            // In live view the point is looked for around where it was
            // last seen there, so it is followed however far it is moved
            // between captures, a little at a time.
            let last_seen = track.live.filter(|f| !f.lost).map(|f| f.point);
            // A point held for the next capture is followed from the
            // picture it was set on.
            if let Some(held) = self.held.get(&drawing.id) {
                live_points.push(LivePoint {
                    drawing: drawing.id,
                    from: Source::Live(Arc::clone(&held.picture)),
                    point: held.point,
                    near: last_seen.unwrap_or(held.point),
                    reach: if last_seen.is_some() {
                        Reach::Near
                    } else {
                        Reach::Far
                    },
                });
                continue;
            }
            // Otherwise from the frame before the capture point, or, where
            // it was lost there, from the frame it was last found on,
            // looking farther afield.
            if let Some(from) = live_from
                && let Some(at) = track.on.get(&from)
            {
                let found = if at.lost {
                    let before = distinct.iter().position(|n| *n == from).unwrap_or(0);
                    distinct[..before].iter().rev().find_map(|n| {
                        track
                            .on
                            .get(n)
                            .filter(|f| !f.lost)
                            .map(|f| (*n, f.point, Reach::Far))
                    })
                } else {
                    Some((from, at.point, Reach::Near))
                };
                if let Some((frame, point, reach)) = found {
                    live_points.push(LivePoint {
                        drawing: drawing.id,
                        from: Source::Frame(path(frame)),
                        point,
                        near: last_seen.unwrap_or(point),
                        reach,
                    });
                }
            }
        }
        if !stopped.is_empty() {
            self.send(wake, Job::Stop(stopped));
        }
        for job in jobs {
            self.send(wake, job);
        }
        for (drawing, held) in settle {
            let on = (held.number, path(held.number));
            self.locate(
                wake,
                drawing,
                Setting::Settle,
                &held.picture,
                held.point,
                on,
            );
        }
        // The newest live view frame, once the one before is done.
        if let Some(frame) = live
            && !live_points.is_empty()
            && !self.live_busy
            && self
                .live_sent
                .as_ref()
                .is_none_or(|s| !Arc::ptr_eq(s, frame))
        {
            self.live_busy = true;
            self.live_sent = Some(Arc::clone(frame));
            let job = Job::Live {
                frame: Arc::clone(frame),
                points: live_points,
            };
            self.send(wake, job);
        }
    }

    /// Where the point `drawing` follows is on the frame with image number
    /// `frame`, once it has been followed there.
    pub fn on_frame(&self, drawing: u32, frame: u32) -> Option<Followed> {
        self.tracks.get(&drawing)?.on.get(&frame).copied()
    }

    /// Where the point `drawing` follows is in the newest live view frame
    /// followed to.
    pub fn in_live_view(&self, drawing: u32) -> Option<Followed> {
        self.tracks.get(&drawing)?.live
    }

    /// The timeline positions among `frames` of the frames the point
    /// `drawing` follows is lost on, a frame and its holds once.
    pub fn lost(&self, drawing: u32, frames: &[u32]) -> Vec<usize> {
        let Some(track) = self.tracks.get(&drawing) else {
            return Vec::new();
        };
        frames
            .iter()
            .enumerate()
            .filter(|(i, n)| {
                (*i == 0 || frames[i - 1] != **n) && track.on.get(n).is_some_and(|f| f.lost)
            })
            .map(|(i, _)| i)
            .collect()
    }

    /// How following the point `drawing` follows is going.
    pub fn progress(&self, drawing: u32) -> Progress {
        self.tracks
            .get(&drawing)
            .map_or(Progress::default(), |track| track.progress)
    }

    /// Starts finding where the point set at `picked` in the live view
    /// `frame` for `setting` is on the frame `on`, by image number and the
    /// path of its live view image (AT35, AT38). A point picked or placed
    /// replaces one still being found.
    pub fn locate(
        &mut self,
        wake: &(impl Fn() + Clone + Send + 'static),
        drawing: u32,
        setting: Setting,
        frame: &Arc<Frame>,
        picked: Point,
        on: (u32, PathBuf),
    ) {
        if setting != Setting::Settle {
            self.cancel_locating();
        }
        self.next_request += 1;
        let request = self.next_request;
        self.locating.push(Locating {
            request,
            drawing,
            setting,
            picture: Arc::clone(frame),
            picked,
            on: on.0,
        });
        let job = Job::Locate {
            request,
            frame: Arc::clone(frame),
            point: picked,
            on: on.1,
        };
        self.send(wake, job);
    }

    /// Whether a point picked or placed in live view is still being found.
    pub fn is_locating(&self) -> bool {
        self.locating.iter().any(|l| l.setting != Setting::Settle)
    }

    /// Where the target of the point `drawing` follows was let go in live
    /// view, while the point is still being found (AT38).
    pub fn placing(&self, drawing: u32) -> Option<Point> {
        self.locating
            .iter()
            .find(|l| l.drawing == drawing && l.setting == Setting::Place)
            .map(|l| l.picked)
    }

    /// The points set in live view, with where each was found, once they
    /// are done.
    pub fn take_located(&mut self) -> Vec<(Locating, Option<Point>)> {
        std::mem::take(&mut self.located)
    }

    /// Forgets the points picked or placed in live view still being found,
    /// for example when the picking is canceled.
    pub fn cancel_locating(&mut self) {
        self.locating.retain(|l| l.setting == Setting::Settle);
        self.located.retain(|(l, _)| l.setting == Setting::Settle);
    }

    /// Holds the live view `picture` the point `drawing` follows was set on
    /// at `point`, on the frame the next capture takes, image number
    /// `number`, so live view follows it from there until that frame is
    /// captured, and it is found on that frame then (AT35).
    pub fn hold(&mut self, drawing: u32, number: u32, picture: &Arc<Frame>, point: Point) {
        let held = Held {
            number,
            picture: Arc::clone(picture),
            point,
        };
        self.held.insert(drawing, held);
    }

    /// Shows the point `drawing` follows at `point` in live view, where it
    /// was just set, until the next live view frame is followed.
    pub fn show_live(&mut self, drawing: u32, point: Point) {
        self.tracks.entry(drawing).or_default().live = Some(Followed::placed(point));
    }

    /// Starts working out how well the point `point` of `source` can be
    /// followed, for picking it, unless it was last asked about.
    pub fn probe(
        &mut self,
        wake: &(impl Fn() + Clone + Send + 'static),
        source: Source,
        point: Point,
    ) {
        let mut hasher = DefaultHasher::new();
        match &source {
            Source::Frame(path) => path.hash(&mut hasher),
            Source::Live(frame) => (Arc::as_ptr(frame) as usize).hash(&mut hasher),
        }
        let asked = (hasher.finish(), point);
        if self.probe_asked == Some(asked) {
            return;
        }
        self.probe_asked = Some(asked);
        self.send(wake, Job::Probe { source, point });
    }

    /// How well the point last probed can be followed, once that is known,
    /// and which point that was.
    pub fn probed(&self) -> Option<(Point, Quality)> {
        self.probed
    }

    /// Forgets what was probed, so a new picture is probed afresh.
    pub fn forget_probed(&mut self) {
        self.probe_asked = None;
        self.probed = None;
    }
}

/// Where the point is in a live view frame: where it was found, if it was,
/// or where it was followed from. A point found a hair from where it was
/// last shown stays there, so the camera's noise does not make the drawing
/// shimmer.
fn still(shown: Option<Followed>, from: Point, found: Option<Point>) -> Followed {
    let Some(point) = found else {
        return Followed::lost(from);
    };
    match shown {
        Some(shown)
            if !shown.lost
                && (shown.point[0] - point[0]).abs() < LIVE_STILL
                && (shown.point[1] - point[1]).abs() < LIVE_STILL =>
        {
            shown
        }
        _ => Followed::found(point),
    }
}

/// The frames among `frames`, the take's without holds, that the point of
/// `anchor` was placed on, in their order: where each is among `frames`,
/// its image number, and where the point is, as bits so it can be hashed.
fn placed_on(anchor: &Anchor, frames: &[u32]) -> Vec<(usize, u32, [u32; 2])> {
    let mut keys: Vec<(usize, u32, [u32; 2])> = anchor
        .placed()
        .filter_map(|(frame, point)| {
            let at = frames.iter().position(|n| *n == frame)?;
            Some((at, frame, bits(point)))
        })
        .collect();
    keys.sort_by_key(|k| k.0);
    keys.dedup_by_key(|k| k.0);
    keys
}

/// The frame live view follows points from: the one before the capture
/// point (AT13), or the first frame when the capture point is before it.
pub fn live_from(frames: &[u32], point: usize) -> Option<u32> {
    match point.checked_sub(1) {
        Some(before) => frames.get(before).copied(),
        None => frames.first().copied(),
    }
}

/// Walks a chain from the frame `key` the point was placed on through the
/// frames in `order` with the steps already followed. Returns where the
/// point is on each frame walked to and, where a step is still to be
/// followed, where the chain got to and the frames still to go.
#[allow(clippy::type_complexity)]
fn walk(
    steps: &HashMap<StepKey, Option<Seen>>,
    key: (u32, Point),
    order: &[u32],
) -> (Vec<(u32, Followed)>, Option<(At, Vec<u32>)>) {
    let mut at = At::start(key);
    let mut walked = Vec::with_capacity(order.len());
    for (i, &next) in order.iter().enumerate() {
        let Some(&found) = steps.get(&at.step(next, key)) else {
            return (walked, Some((at, order[i..].to_vec())));
        };
        let (after, followed) = at.after(next, found);
        walked.push((next, followed));
        at = after;
    }
    (walked, None)
}

/// A frame the point was placed on, and where it was followed to from
/// there each way, nearest first.
struct Walked {
    /// Where the frame is among the take's frames, holds aside.
    at: usize,
    frame: u32,
    point: Point,
    forward: Vec<(u32, Followed)>,
    back: Vec<(u32, Followed)>,
}

/// Where the point is on each of `frames`, the take's frames without holds,
/// from the frames it was placed on, in their order, and where it was
/// followed to from each, and on how many of them that is known every way
/// it is followed there (AT38).
fn combine(frames: &[u32], chains: &[Walked]) -> (HashMap<u32, Followed>, usize) {
    let mut on = HashMap::with_capacity(frames.len());
    let mut complete = 0;
    let Some((first, last)) = chains.first().zip(chains.last()) else {
        return (on, 0);
    };
    for chain in chains {
        on.insert(chain.frame, Followed::placed(chain.point));
        complete += 1;
    }
    // Before the first frame placed on and after the last, followed one
    // way.
    for (frame, followed) in first.back.iter().chain(&last.forward) {
        on.insert(*frame, *followed);
        complete += 1;
    }
    // Between two, from both, blended.
    for pair in chains.windows(2) {
        let (before, after) = (&pair[0], &pair[1]);
        let span = (after.at - before.at) as f32;
        let forward: HashMap<u32, Followed> = before.forward.iter().copied().collect();
        let back: HashMap<u32, Followed> = after.back.iter().copied().collect();
        for (offset, frame) in frames[before.at + 1..after.at].iter().enumerate() {
            let share = (offset + 1) as f32 / span;
            let (forward, back) = (forward.get(frame).copied(), back.get(frame).copied());
            if forward.is_some() && back.is_some() {
                complete += 1;
            }
            if let Some(followed) = blend(forward, back, share) {
                on.insert(*frame, followed);
            }
        }
    }
    (on, complete)
}

/// Where the point is on a frame between two it was placed on, from where
/// it was followed to from the one before, `forward`, and from the one
/// after, `back`, `share` of the way from the one before to the one after.
fn blend(forward: Option<Followed>, back: Option<Followed>, share: f32) -> Option<Followed> {
    let nearer = |f: Followed, b: Followed| if share <= 0.5 { f } else { b };
    match (forward, back) {
        (Some(f), Some(b)) => Some(match (f.lost, b.lost) {
            (false, false) => {
                let apart = (f.point[0] - b.point[0])
                    .abs()
                    .max((f.point[1] - b.point[1]).abs());
                if apart <= MAX_DISAGREEMENT {
                    Followed::found([
                        f.point[0] + (b.point[0] - f.point[0]) * share,
                        f.point[1] + (b.point[1] - f.point[1]) * share,
                    ])
                } else {
                    nearer(f, b)
                }
            }
            (false, true) => f,
            (true, false) => b,
            (true, true) => nearer(f, b),
        }),
        (one, other) => one.or(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(x: f32) -> Option<Seen> {
        Some(Seen {
            point: [x, 0.5],
            turned: Turned::NOT,
        })
    }

    /// The step from `x` on `from`, having moved `moved` across to get
    /// there, to `to`.
    fn step_key(from: u32, x: f32, moved: f32, to: u32, key: (u32, f32), reach: Reach) -> StepKey {
        StepKey {
            from,
            point: bits([x, 0.5]),
            motion: bits([moved, 0.0]),
            turned: bits([0.0, 1.0]),
            to,
            key: key.0,
            key_point: bits([key.1, 0.5]),
            reach,
        }
    }

    fn at(x: f32) -> Followed {
        Followed::found([x, 0.5])
    }

    #[test]
    fn walks_through_steps_already_followed() {
        let key = (1, [0.1, 0.5]);
        let mut steps = HashMap::new();
        steps.insert(step_key(1, 0.1, 0.0, 2, (1, 0.1), Reach::Near), found(0.2));
        steps.insert(
            step_key(2, 0.2, 0.2 - 0.1, 3, (1, 0.1), Reach::Near),
            found(0.3),
        );
        // The walk stops where no step is known.
        let (walked, missing) = walk(&steps, key, &[2, 3, 4, 5]);
        assert_eq!(walked, vec![(2, at(0.2)), (3, at(0.3))]);
        let (stopped, rest) = missing.unwrap();
        assert_eq!(
            stopped,
            At {
                frame: 3,
                point: [0.3, 0.5],
                motion: [0.3 - 0.2, 0.0],
                turned: Turned::NOT,
                lost: false
            }
        );
        assert_eq!(rest, vec![4, 5]);
        // Everything known.
        assert_eq!(walk(&steps, key, &[2, 3]).1, None);
        // A step from somewhere else on the frame is not the same step.
        let (walked, missing) = walk(&steps, (1, [0.15, 0.5]), &[2, 3]);
        assert!(walked.is_empty());
        assert_eq!(missing.unwrap().1, vec![2, 3]);
    }

    #[test]
    fn a_point_lost_is_looked_for_from_where_it_was_last_found() {
        let key = (1, [0.1, 0.5]);
        let mut steps = HashMap::new();
        steps.insert(step_key(1, 0.1, 0.0, 2, (1, 0.1), Reach::Near), found(0.2));
        // Lost on 3 and 4, looked for from 2 farther afield, found on 5.
        let moved = 0.2 - 0.1;
        steps.insert(step_key(2, 0.2, moved, 3, (1, 0.1), Reach::Near), None);
        steps.insert(step_key(2, 0.2, moved, 4, (1, 0.1), Reach::Far), None);
        steps.insert(step_key(2, 0.2, moved, 5, (1, 0.1), Reach::Far), found(0.5));
        steps.insert(
            step_key(5, 0.5, 0.5 - 0.2, 6, (1, 0.1), Reach::Near),
            found(0.6),
        );
        let (walked, missing) = walk(&steps, key, &[2, 3, 4, 5, 6]);
        assert_eq!(missing, None);
        let lost = Followed {
            point: [0.2, 0.5],
            lost: true,
            placed: false,
        };
        assert_eq!(
            walked,
            vec![
                (2, at(0.2)),
                (3, lost),
                (4, lost),
                (5, at(0.5)),
                (6, at(0.6))
            ]
        );
    }

    fn walked(
        at: usize,
        frame: u32,
        x: f32,
        forward: &[(u32, Followed)],
        back: &[(u32, Followed)],
    ) -> Walked {
        Walked {
            at,
            frame,
            point: [x, 0.5],
            forward: forward.to_vec(),
            back: back.to_vec(),
        }
    }

    #[test]
    fn between_two_frames_placed_on_both_are_blended() {
        let frames = [10, 11, 12, 13, 14, 15];
        let chains = [
            walked(
                1,
                11,
                0.1,
                &[(12, at(0.2)), (13, at(0.3)), (14, at(0.4))],
                &[(10, at(0.05))],
            ),
            walked(
                4,
                14,
                0.403,
                &[(15, at(0.5))],
                &[(13, at(0.304)), (12, at(0.2045))],
            ),
        ];
        let (on, complete) = combine(&frames, &chains);
        assert_eq!(complete, 6);
        assert_eq!(on[&10], at(0.05));
        assert!(on[&11].placed && on[&14].placed);
        assert_eq!(on[&14].point, [0.403, 0.5]);
        assert_eq!(on[&15], at(0.5));
        // A third of the way, a third toward where it was followed from
        // the frame after.
        assert!((on[&12].point[0] - (0.2 + 0.0045 / 3.0)).abs() < 1e-6);
        assert!((on[&13].point[0] - (0.3 + 0.004 * 2.0 / 3.0)).abs() < 1e-6);
    }

    #[test]
    fn where_the_two_disagree_the_nearer_is_taken() {
        let frames = [1, 2, 3, 4, 5];
        let lost = Followed {
            point: [0.9, 0.5],
            lost: true,
            placed: false,
        };
        let chains = [
            walked(0, 1, 0.1, &[(2, at(0.2)), (3, at(0.3)), (4, lost)], &[]),
            walked(4, 5, 0.5, &[], &[(4, at(0.42)), (3, at(0.6)), (2, at(0.7))]),
        ];
        let (on, _) = combine(&frames, &chains);
        // Far apart: the one from the nearer frame placed on.
        assert_eq!(on[&2], at(0.2));
        assert_eq!(on[&3], at(0.3));
        // Lost one way, found the other.
        assert_eq!(on[&4], at(0.42));
    }

    #[test]
    fn steps_still_on_their_way_leave_frames_incomplete() {
        let frames = [1, 2, 3];
        let chains = [
            walked(0, 1, 0.1, &[(2, at(0.2))], &[]),
            walked(2, 3, 0.3, &[], &[]),
        ];
        let (on, complete) = combine(&frames, &chains);
        assert_eq!(complete, 2);
        // Shown from the way that has arrived meanwhile.
        assert_eq!(on[&2], at(0.2));
    }

    #[test]
    fn live_view_holds_still_against_noise() {
        let shown = Some(at(0.5));
        assert_eq!(still(shown, [0.4, 0.5], Some([0.5001, 0.5])), at(0.5));
        assert_eq!(still(shown, [0.4, 0.5], Some([0.502, 0.5])), at(0.502));
        let lost = still(shown, [0.4, 0.5], None);
        assert!(lost.lost);
        assert_eq!(lost.point, [0.4, 0.5]);
    }

    #[test]
    fn the_frames_placed_on_are_ordered_as_the_take() {
        let mut anchor = Anchor {
            take: 1,
            frame: 7,
            point: [0.5, 0.5],
            shift: [0.0, 0.0],
            keys: Vec::new(),
        };
        anchor.place(9, [0.6, 0.5]);
        anchor.place(3, [0.4, 0.5]);
        // No longer in the take.
        anchor.place(40, [0.4, 0.5]);
        let keys = placed_on(&anchor, &[3, 5, 7, 9]);
        let frames: Vec<u32> = keys.iter().map(|k| k.1).collect();
        assert_eq!(frames, vec![3, 7, 9]);
        assert_eq!(keys[0].0, 0);
        assert_eq!(keys[2].0, 3);
    }

    /// A frame 640 by 360 of a textured ball of radius 40 centered at
    /// `ball` over a still textured backdrop, hidden behind a plain gray
    /// card while `hidden`, saved as a PNG in `dir`.
    fn ball_frame(dir: &std::path::Path, number: u32, ball: [f32; 2], hidden: bool) -> PathBuf {
        let image = image::RgbImage::from_fn(640, 360, |x, y| {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let (dx, dy) = (fx - ball[0], fy - ball[1]);
            let v = if hidden && (200.0..520.0).contains(&fx) {
                128.0
            } else if dx * dx + dy * dy < 40.0 * 40.0 {
                // The ball's own markings move with it.
                140.0
                    + 60.0 * (dx * 0.31).sin() * (dy * 0.23).cos()
                    + 40.0 * ((dx - dy) * 0.17).sin()
            } else {
                110.0
                    + 45.0 * (fx * 0.043).sin() * (fy * 0.061).cos()
                    + 30.0 * ((fx + fy) * 0.029).sin()
            };
            let v = v.clamp(0.0, 255.0) as u8;
            image::Rgb([v, v, v])
        });
        let path = dir.join(format!("{number:06}.png"));
        image.save(&path).unwrap();
        path
    }

    #[test]
    fn a_chain_followed_in_the_background_walks_to_its_end() {
        let dir = tempfile::tempdir().unwrap();
        let start = [180.0, 200.0];
        let at = |n: u32| [start[0] + 4.3 * n as f32, start[1] - 2.1 * n as f32];
        // Hidden on frame 6, and found again after.
        let images: Vec<Image> = (0..12)
            .map(|n| (n, ball_frame(dir.path(), n, at(n), n == 6)))
            .collect();
        let point = [at(0)[0] / 640.0, at(0)[1] / 360.0];
        let key = (0, point);
        let order: Vec<u32> = (1..12).collect();

        let (jobs, job_receiver) = mpsc::channel();
        let (done_sender, done) = mpsc::channel();
        let worker = thread::spawn(move || {
            run(&job_receiver, &done_sender, &|| {});
        });
        jobs.send(Job::Chain(Running {
            id: ChainId {
                drawing: 1,
                key: 0,
                way: Way::Forward,
            },
            key: (images[0].clone(), point),
            at: At::start(key),
            from: images[0].1.clone(),
            steps: images[1..].iter().cloned().collect(),
        }))
        .unwrap();
        let mut steps = HashMap::new();
        while steps.len() < order.len() {
            match done
                .recv_timeout(std::time::Duration::from_secs(30))
                .unwrap()
            {
                Done::Step(key, found) => {
                    steps.insert(key, found);
                }
                _ => unreachable!(),
            }
        }
        drop(jobs);
        worker.join().unwrap();

        // The steps the worker took are the ones the walk looks for.
        let (walked, missing) = walk(&steps, key, &order);
        assert_eq!(missing, None);
        for (frame, followed) in walked {
            let truth = at(frame);
            if frame == 6 {
                assert!(followed.lost, "{frame}: {followed:?}");
                continue;
            }
            assert!(!followed.lost, "{frame}: {followed:?}");
            let off = [
                followed.point[0] * 640.0 - truth[0],
                followed.point[1] * 360.0 - truth[1],
            ];
            assert!(
                off[0].abs() < 0.25 && off[1].abs() < 0.25,
                "{frame}: {off:?}"
            );
        }
    }

    #[test]
    fn a_chain_cut_short_by_a_point_placed_after_it_is_stopped() {
        let dir = tempfile::tempdir().unwrap();
        let rate = brick_project::FrameRate::default();
        let mut project = Project::create(&dir.path().join("Film"), "Film", rate).unwrap();
        let scene = project.add_scene("Scene").unwrap();
        let shot = project.add_shot(scene, "Shot").unwrap();
        let take = project.add_take(shot).unwrap();
        let capture = brick_camera::Capture::from_rgba(16, 16, vec![90; 16 * 16 * 4]).unwrap();
        for i in 0..4 {
            project.add_frame_now(take, i, &capture, None).unwrap();
        }
        let frames = project.take(take).unwrap().frames().to_vec();
        let mut drawing = Drawing {
            id: 1,
            kind: brick_project::Kind::Line,
            color: brick_project::Rgb([0; 3]),
            width: 3.0,
            hidden: false,
            points: vec![[0.1, 0.1], [0.3, 0.2]],
            ticks: None,
            follow: vec![Anchor {
                take: take.take,
                frame: frames[0],
                point: [0.5, 0.5],
                shift: [0.0, 0.0],
                keys: Vec::new(),
            }],
        };
        let mut follow = Follow::default();
        let sent = |follow: &Follow| {
            let mut keys: Vec<_> = follow.tracks[&1].sent.keys().map(|id| id.key).collect();
            keys.sort_unstable();
            keys
        };
        // The answers are left unread, so nothing is known to be done.
        follow.update(&|| {}, &project, take, &[drawing.clone()], 4, None);
        assert_eq!(sent(&follow), [frames[0]]);
        drawing.follow[0].place(frames[1], [0.4, 0.4]);
        follow.steps.clear();
        follow.update(&|| {}, &project, take, &[drawing], 4, None);
        assert_eq!(sent(&follow), [frames[1]]);
    }

    #[test]
    fn a_point_placed_elsewhere_does_not_wait_for_its_old_chain() {
        let id = |key| ChainId {
            drawing: 1,
            key,
            way: Way::Forward,
        };
        let chain = |key: u32| {
            Job::Chain(Running {
                id: id(key),
                key: ((key, PathBuf::from("none")), [0.5, 0.5]),
                at: At::start((key, [0.5, 0.5])),
                from: PathBuf::from("none"),
                steps: (key + 1..key + 20)
                    .map(|n| (n, PathBuf::from("none")))
                    .collect(),
            })
        };
        let (jobs, job_receiver) = mpsc::channel();
        let (done_sender, done) = mpsc::channel();
        for job in [chain(1), Job::Stop(vec![id(1)]), chain(1000)] {
            jobs.send(job).unwrap();
        }
        let worker = thread::spawn(move || {
            run(&job_receiver, &done_sender, &|| {});
        });
        let first = done.recv_timeout(std::time::Duration::from_secs(30));
        assert!(matches!(first, Ok(Done::Step(key, _)) if key.key == 1000));
        drop(jobs);
        worker.join().unwrap();
    }

    #[test]
    fn a_point_that_speeds_up_is_followed_farther_on() {
        // Moved 60 pixels, then 100 at each frame: more than a point is
        // looked for around where it was, but not around where it is
        // expected.
        let dir = tempfile::tempdir().unwrap();
        let xs = [100.0, 160.0, 260.0, 360.0, 460.0];
        let images: Vec<Image> = xs
            .iter()
            .enumerate()
            .map(|(n, x)| {
                (
                    n as u32,
                    ball_frame(dir.path(), n as u32, [*x, 180.0], false),
                )
            })
            .collect();
        let point = [xs[0] / 640.0, 180.0 / 360.0];
        let key = (0, point);
        let order: Vec<u32> = (1..xs.len() as u32).collect();
        let mut kept = Kept::default();
        let mut chain = Running {
            id: ChainId {
                drawing: 1,
                key: 0,
                way: Way::Forward,
            },
            key: (images[0].clone(), point),
            at: At::start(key),
            from: images[0].1.clone(),
            steps: images[1..].iter().cloned().collect(),
        };
        let mut steps = HashMap::new();
        while let Some((key, found)) = chain.advance(&mut kept) {
            steps.insert(key, found);
        }
        let (walked, missing) = walk(&steps, key, &order);
        assert_eq!(missing, None);
        for ((frame, followed), x) in walked.into_iter().zip(&xs[1..]) {
            assert!(!followed.lost, "{frame}: {followed:?}");
            assert!(
                (followed.point[0] * 640.0 - x).abs() < 0.3,
                "{frame}: {followed:?}"
            );
        }
    }

    #[test]
    fn a_point_not_like_where_it_was_last_found_is_found_as_it_was_placed() {
        let dir = tempfile::tempdir().unwrap();
        let load = |n: u32, ball: [f32; 2], hidden: bool| {
            Pyramid::load(&ball_frame(dir.path(), n, ball, hidden)).unwrap()
        };
        let placed = [230.0 / 640.0, 0.5];
        let key = load(1, [230.0, 180.0], false);
        // Last found, by mistake, on a card in front of the ball.
        let mistaken = load(2, [230.0, 180.0], true);
        let to = load(3, [250.0, 184.0], false);
        let at = At {
            frame: 2,
            point: placed,
            motion: [0.0, 0.0],
            turned: Turned::NOT,
            lost: true,
        };
        assert_eq!(step(&mistaken, &at, None, &to), None);
        let seen = step(&mistaken, &at, Some((&key, placed)), &to).unwrap();
        assert!((seen.point[0] * 640.0 - 250.0).abs() < 0.3, "{seen:?}");
        assert!((seen.point[1] * 360.0 - 184.0).abs() < 0.3, "{seen:?}");

        // The first failed step should also try the original placement,
        // without waiting for the next frame to start a wider search.
        let before_loss = At { lost: false, ..at };
        assert_eq!(step(&mistaken, &before_loss, None, &to), None);
        let recovered = step(&mistaken, &before_loss, Some((&key, placed)), &to).unwrap();
        assert!(to.pixels_apart(recovered.point, [250.0 / 640.0, 184.0 / 360.0]) < 0.3);
        assert_eq!(
            step(&mistaken, &before_loss, Some((&key, placed)), &mistaken),
            None
        );
    }

    #[test]
    fn a_point_mistaken_for_something_still_in_view_is_found_as_it_was_placed() {
        let dir = tempfile::tempdir().unwrap();
        let load = |n: u32, ball: [f32; 2]| {
            Pyramid::load(&ball_frame(dir.path(), n, ball, false)).unwrap()
        };
        let placed = [230.0 / 640.0, 0.5];
        let key = load(1, [230.0, 180.0]);
        // Last found, by mistake, on the backdrop, which is as it was there
        // in the next frame too.
        let mistaken = load(2, [230.0, 180.0]);
        let to = load(3, [250.0, 184.0]);
        let at = At {
            frame: 2,
            point: [330.0 / 640.0, 0.5],
            motion: [0.0, 0.0],
            turned: Turned::NOT,
            lost: true,
        };
        let astray = step(&mistaken, &at, None, &to).unwrap();
        assert!((astray.point[0] * 640.0 - 330.0).abs() < 0.3, "{astray:?}");
        let seen = step(&mistaken, &at, Some((&key, placed)), &to).unwrap();
        assert!((seen.point[0] * 640.0 - 250.0).abs() < 0.3, "{seen:?}");
        assert!((seen.point[1] * 360.0 - 184.0).abs() < 0.3, "{seen:?}");
    }

    #[test]
    fn live_view_follows_from_the_frame_before_the_capture_point() {
        assert_eq!(live_from(&[4, 5, 6], 3), Some(6));
        assert_eq!(live_from(&[4, 5, 6], 1), Some(4));
        assert_eq!(live_from(&[4, 5, 6], 0), Some(4));
        assert_eq!(live_from(&[], 0), None);
    }
}

#[cfg(test)]
mod footage;
