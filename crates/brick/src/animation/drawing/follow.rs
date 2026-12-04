//! Drawings following a point of the picture through the active take's
//! frames and live view (AT35). The point is followed from the frame it was
//! picked on to each frame beside it in turn, both ways, on a background
//! thread, so the UI never waits for it (AT12). Each step is remembered by
//! the frames it goes between and where it starts, so a capture or a frame
//! edit only has the steps it changed to follow again. In live view the
//! point is followed from the frame before the capture point (AT13) to each
//! new live view frame, skipping frames that arrive while one is followed,
//! so it never falls behind the camera (CT2).

use std::collections::{HashMap, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread;

use eframe::egui;

use crate::camera::Frame;
use crate::project::{Drawing, Point, Preview, Project, TakeId};
use crate::track::{self, Pyramid};

/// How many frames the background thread keeps ready to compare.
const KEPT_FRAMES: usize = 8;

/// Where the followed point is on a frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Followed {
    pub point: Point,
    /// Whether the point was lost on this frame, or before it, so it stays
    /// where it was last found (AT35).
    pub lost: bool,
}

/// One step of following a point: from one frame, where the point is on
/// it, to another.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct StepKey {
    from: u32,
    to: u32,
    point: [u32; 2],
}

impl StepKey {
    fn new(from: u32, to: u32, point: Point) -> StepKey {
        StepKey {
            from,
            to,
            point: point.map(f32::to_bits),
        }
    }
}

/// Which way through the take's frames a chain of steps goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Way {
    Forward,
    Back,
}

/// A frame by its image number, and where its live view image is (P14).
type Image = (u32, PathBuf);

enum Job {
    /// Follow a drawing's point from `start` through `steps` in turn. A new
    /// chain for the same drawing and way replaces this one.
    Chain {
        drawing: u32,
        way: Way,
        start: (Image, Followed),
        steps: VecDeque<Image>,
    },
    /// Follow points from the frame at `from` to a live view frame.
    Live {
        from: PathBuf,
        points: Vec<(u32, Followed)>,
        frame: Arc<Frame>,
    },
    /// Find where the point `point` of a live view frame is on the frame at
    /// `on`, for picking a point in live view.
    Locate {
        request: u64,
        frame: Arc<Frame>,
        point: Point,
        on: PathBuf,
    },
}

enum Done {
    Step(StepKey, Followed),
    ChainEnd(u32, Way),
    Live(Vec<(u32, Followed)>),
    Located(u64, Option<Point>),
}

/// A step from `from`, where the point was, to `to`. A point already lost
/// stays where it was until it is found again.
fn step(from: &Pyramid, to: &Pyramid, at: Followed) -> Followed {
    match track::follow(from, to, at.point) {
        Some(found) if found.sure() => Followed {
            point: found.point,
            lost: false,
        },
        _ => Followed {
            point: at.point,
            lost: true,
        },
    }
}

/// The background thread's frames, the most recently used last.
struct Kept(Vec<(PathBuf, Arc<Pyramid>)>);

impl Kept {
    fn get(&mut self, path: &PathBuf) -> Option<Arc<Pyramid>> {
        if let Some(at) = self.0.iter().position(|(p, _)| p == path) {
            let entry = self.0.remove(at);
            let pyramid = Arc::clone(&entry.1);
            self.0.push(entry);
            return Some(pyramid);
        }
        let pyramid = Arc::new(Pyramid::load(path).ok()?);
        if self.0.len() >= KEPT_FRAMES {
            self.0.remove(0);
        }
        self.0.push((path.clone(), Arc::clone(&pyramid)));
        Some(pyramid)
    }
}

/// A chain of steps the background thread is working through.
struct Running {
    drawing: u32,
    way: Way,
    at: (Image, Followed),
    steps: VecDeque<Image>,
}

/// The background thread: it answers live view and picking first, then
/// works through the chains a step at a time, so a long chain never holds
/// live view back.
fn run(jobs: &Receiver<Job>, done: &Sender<Done>, ctx: &egui::Context) {
    let mut kept = Kept(Vec::new());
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
                Job::Chain {
                    drawing,
                    way,
                    start,
                    steps,
                } => {
                    chains.retain(|c| (c.drawing, c.way) != (drawing, way));
                    chains.push_back(Running {
                        drawing,
                        way,
                        at: start,
                        steps,
                    });
                }
                // Only the newest live view frame is worth following.
                Job::Live { .. } => {
                    urgent.retain(|j| !matches!(j, Job::Live { .. }));
                    urgent.push_back(job);
                }
                Job::Locate { .. } => urgent.push_back(job),
            }
            // Take every job waiting before doing any.
            continue;
        }
        let answer = if let Some(job) = urgent.pop_front() {
            match job {
                Job::Live {
                    from,
                    points,
                    frame,
                } => {
                    let live = Pyramid::from_rgba(frame.width, frame.height, &frame.rgba);
                    let results = match (kept.get(&from), live) {
                        (Some(from), Some(live)) => points
                            .into_iter()
                            .map(|(id, at)| (id, step(&from, &live, at)))
                            .collect(),
                        _ => points
                            .into_iter()
                            .map(|(id, at)| (id, Followed { lost: true, ..at }))
                            .collect(),
                    };
                    Done::Live(results)
                }
                Job::Locate {
                    request,
                    frame,
                    point,
                    on,
                } => {
                    let live = Pyramid::from_rgba(frame.width, frame.height, &frame.rgba);
                    let found = match (live, kept.get(&on)) {
                        (Some(live), Some(on)) => track::follow(&live, &on, point)
                            .filter(track::Found::sure)
                            .map(|f| f.point),
                        _ => None,
                    };
                    Done::Located(request, found)
                }
                Job::Chain { .. } => continue,
            }
        } else if let Some(mut chain) = chains.pop_front() {
            match chain.steps.pop_front() {
                Some(to) => {
                    let ((from_number, from_path), at) = &chain.at;
                    let result = match (kept.get(from_path), kept.get(&to.1)) {
                        (Some(from), Some(next)) => step(&from, &next, *at),
                        // A frame that cannot be read loses the point.
                        _ => Followed { lost: true, ..*at },
                    };
                    let key = StepKey::new(*from_number, to.0, at.point);
                    chain.at = (to, result);
                    chains.push_front(chain);
                    Done::Step(key, result)
                }
                None => Done::ChainEnd(chain.drawing, chain.way),
            }
        } else {
            continue;
        };
        if done.send(answer).is_err() {
            return;
        }
        ctx.request_repaint();
    }
}

/// What the UI keeps of a drawing that follows a point.
#[derive(Default)]
struct Track {
    /// Where the point is on each frame it has been followed to, by image
    /// number.
    on: HashMap<u32, Followed>,
    /// What `on` was worked out from, so it is worked out again only when
    /// that changes.
    from: u64,
    /// The chains sent for each way, by what they were worked out from.
    sent: HashMap<Way, u64>,
    /// Where the point is in the newest live view frame followed to.
    live: Option<Followed>,
}

/// A point picked in live view, being found on the frame before the
/// capture point (AT35).
pub(super) struct Locating {
    request: u64,
    /// The drawing the point is for.
    pub drawing: u32,
    /// Where the point was picked in live view.
    pub picked: Point,
    /// The frame the point is being found on, by image number.
    pub on: u32,
}

/// Follows the points drawings follow (AT35).
#[derive(Default)]
pub(super) struct Follow {
    worker: Option<(Sender<Job>, Receiver<Done>)>,
    /// Steps followed so far.
    steps: HashMap<StepKey, Followed>,
    /// Bumped whenever a step arrives, so tracks are worked out again.
    version: u64,
    tracks: HashMap<u32, Track>,
    /// Whether a live view frame is being followed, and the newest one sent.
    live_busy: bool,
    live_sent: Option<Arc<Frame>>,
    locating: Option<Locating>,
    /// A point picked in live view that was found on the frame before the
    /// capture point, or not, waiting to be taken.
    located: Option<(Locating, Option<Point>)>,
    next_request: u64,
}

impl Follow {
    fn send(&mut self, ctx: &egui::Context, job: Job) {
        let (jobs, _) = self.worker.get_or_insert_with(|| {
            let (job_sender, job_receiver) = mpsc::channel();
            let (done_sender, done_receiver) = mpsc::channel();
            let ctx = ctx.clone();
            thread::spawn(move || run(&job_receiver, &done_sender, &ctx));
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
                Done::Step(key, followed) => {
                    self.steps.insert(key, followed);
                    self.version += 1;
                }
                Done::ChainEnd(drawing, way) => {
                    if let Some(track) = self.tracks.get_mut(&drawing) {
                        track.sent.remove(&way);
                    }
                }
                Done::Live(results) => {
                    self.live_busy = false;
                    for (drawing, followed) in results {
                        if let Some(track) = self.tracks.get_mut(&drawing) {
                            track.live = Some(followed);
                        }
                    }
                }
                Done::Located(request, point) => {
                    if let Some(locating) = self.locating.take_if(|l| l.request == request) {
                        self.located = Some((locating, point));
                    }
                }
            }
        }
    }

    /// Follows the points of `drawings` that follow one in `take`, through
    /// its frames and, while `live` is given, to the newest live view frame
    /// from the frame before the capture point `point`.
    pub fn update(
        &mut self,
        ctx: &egui::Context,
        project: &Project,
        take: TakeId,
        drawings: &[Drawing],
        point: usize,
        live: Option<&Arc<Frame>>,
    ) {
        self.receive();
        let frames = project.take(take).map_or(&[][..], |t| t.frames());
        self.tracks.retain(|id, _| {
            drawings
                .iter()
                .any(|d| d.id == *id && d.anchor(take.take).is_some())
        });
        let mut live_points = Vec::new();
        let mut jobs = Vec::new();
        let live_from = live_from(frames, point);
        for drawing in drawings {
            let Some(anchor) = drawing.anchor(take.take) else {
                continue;
            };
            let mut hasher = DefaultHasher::new();
            (
                frames,
                anchor.frame,
                anchor.point.map(f32::to_bits),
                self.version,
            )
                .hash(&mut hasher);
            let from = hasher.finish();
            let track = self.tracks.entry(drawing.id).or_default();
            if track.from != from || track.on.is_empty() {
                track.from = from;
                track.on.clear();
                let start = Followed {
                    point: anchor.point,
                    lost: false,
                };
                if let Some(at) = frames.iter().position(|n| *n == anchor.frame) {
                    track.on.insert(anchor.frame, start);
                    let ways = [
                        (Way::Forward, frames[at + 1..].to_vec()),
                        (Way::Back, frames[..at].iter().rev().copied().collect()),
                    ];
                    for (way, order) in ways {
                        let missing = walk(&self.steps, &mut track.on, anchor.frame, start, &order);
                        let Some((from_frame, at_from, rest)) = missing else {
                            continue;
                        };
                        // A chain already sent for the same frames from the
                        // same point is still on its way.
                        let mut hasher = DefaultHasher::new();
                        (&order, anchor.frame, anchor.point.map(f32::to_bits)).hash(&mut hasher);
                        let chain = hasher.finish();
                        if track.sent.get(&way) == Some(&chain) {
                            continue;
                        }
                        track.sent.insert(way, chain);
                        let path = |n: u32| project.frame_path(take, n, Preview::Low);
                        let job = Job::Chain {
                            drawing: drawing.id,
                            way,
                            start: ((from_frame, path(from_frame)), at_from),
                            steps: rest.into_iter().map(|n| (n, path(n))).collect(),
                        };
                        jobs.push(job);
                    }
                }
            }
            if let Some(from) = live_from
                && let Some(at) = track.on.get(&from)
            {
                live_points.push((drawing.id, *at));
            }
        }
        for job in jobs {
            self.send(ctx, job);
        }
        // The newest live view frame, once the one before is done.
        if let (Some(frame), Some(from)) = (live, live_from)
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
                from: project.frame_path(take, from, Preview::Low),
                points: live_points,
                frame: Arc::clone(frame),
            };
            self.send(ctx, job);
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

    /// The first frame, by timeline position, the point `drawing` follows
    /// is lost on, among `frames`.
    pub fn lost_at(&self, drawing: u32, frames: &[u32]) -> Option<usize> {
        let track = self.tracks.get(&drawing)?;
        frames
            .iter()
            .position(|n| track.on.get(n).is_some_and(|f| f.lost))
    }

    /// How many of `frames` the point `drawing` follows has been followed
    /// to.
    pub fn done(&self, drawing: u32, frames: &[u32]) -> usize {
        self.tracks.get(&drawing).map_or(0, |track| {
            frames.iter().filter(|n| track.on.contains_key(n)).count()
        })
    }

    /// Starts finding where the point picked at `picked` in the live view
    /// `frame` is on the frame `on`, by image number and the path of its
    /// live view image (AT35).
    pub fn locate(
        &mut self,
        ctx: &egui::Context,
        drawing: u32,
        frame: &Arc<Frame>,
        picked: Point,
        on: (u32, PathBuf),
    ) {
        self.next_request += 1;
        let request = self.next_request;
        self.locating = Some(Locating {
            request,
            drawing,
            picked,
            on: on.0,
        });
        self.located = None;
        let job = Job::Locate {
            request,
            frame: Arc::clone(frame),
            point: picked,
            on: on.1,
        };
        self.send(ctx, job);
    }

    /// Whether a point picked in live view is still being found.
    pub fn is_locating(&self) -> bool {
        self.locating.is_some()
    }

    /// A point picked in live view, with where it was found on the frame
    /// before the capture point, once it is done.
    pub fn take_located(&mut self) -> Option<(Locating, Option<Point>)> {
        self.located.take()
    }

    /// Forgets a point being found, for example when the picking is
    /// canceled.
    pub fn cancel_locating(&mut self) {
        self.locating = None;
        self.located = None;
    }
}

/// The frame live view follows points from: the one before the capture
/// point, or the first frame when the capture point is before it.
pub(super) fn live_from(frames: &[u32], point: usize) -> Option<u32> {
    match point.checked_sub(1) {
        Some(before) => frames.get(before).copied(),
        None => frames.first().copied(),
    }
}

/// Walks from `start` on the frame `from` through the frames in `order`
/// with the steps already followed, noting where the point is on each in
/// `on`. A frame's holds repeat it and take no step. Returns where the walk
/// stopped for want of a step: the frame it is on, where the point is
/// there, and the frames still to go.
fn walk(
    steps: &HashMap<StepKey, Followed>,
    on: &mut HashMap<u32, Followed>,
    from: u32,
    start: Followed,
    order: &[u32],
) -> Option<(u32, Followed, Vec<u32>)> {
    let (mut frame, mut at) = (from, start);
    let mut rest = order.iter().copied().peekable();
    while let Some(&next) = rest.peek() {
        if next == frame {
            rest.next();
            continue;
        }
        let Some(&followed) = steps.get(&StepKey::new(frame, next, at.point)) else {
            let mut left: Vec<u32> = Vec::new();
            for n in rest {
                if left.last() != Some(&n) && n != frame {
                    left.push(n);
                }
            }
            return Some((frame, at, left));
        };
        // A point lost before stays lost until it is found again.
        on.insert(next, followed);
        (frame, at) = (next, followed);
        rest.next();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f32) -> Followed {
        Followed {
            point: [x, 0.5],
            lost: false,
        }
    }

    #[test]
    fn walks_through_steps_already_followed() {
        let mut steps = HashMap::new();
        steps.insert(StepKey::new(1, 2, [0.1, 0.5]), at(0.2));
        steps.insert(StepKey::new(2, 3, [0.2, 0.5]), at(0.3));
        let mut on = HashMap::new();
        // Holds take no step, and the walk stops where no step is known.
        let missing = walk(&steps, &mut on, 1, at(0.1), &[2, 2, 3, 4, 4, 5]);
        assert_eq!(missing, Some((3, at(0.3), vec![4, 5])));
        assert_eq!(on.get(&2), Some(&at(0.2)));
        assert_eq!(on.get(&3), Some(&at(0.3)));
        assert_eq!(on.get(&4), None);
        // Everything known.
        let mut on = HashMap::new();
        assert_eq!(walk(&steps, &mut on, 1, at(0.1), &[2, 3]), None);
        // A step from somewhere else on the frame is not the same step.
        let mut on = HashMap::new();
        let missing = walk(&steps, &mut on, 1, at(0.15), &[2, 3]);
        assert_eq!(missing, Some((1, at(0.15), vec![2, 3])));
    }

    #[test]
    fn live_view_follows_from_the_frame_before_the_capture_point() {
        assert_eq!(live_from(&[4, 5, 6], 3), Some(6));
        assert_eq!(live_from(&[4, 5, 6], 1), Some(4));
        assert_eq!(live_from(&[4, 5, 6], 0), Some(4));
        assert_eq!(live_from(&[], 0), None);
    }
}
