//! Captured frames decoded on a few background threads and kept as textures,
//! for the Animation tab's take (AT6) and the Export tab's preview (EX11).
//!
//! Each frame asked for has a priority, and the threads always decode the
//! most urgent frame waiting next, so the frame on screen is never stuck
//! behind frames asked for earlier when the user moves on quickly.

use std::collections::{HashMap, HashSet};
use std::fmt::Debug;
use std::hash::Hash;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;

use eframe::egui;

use crate::images;

/// The longest side of a frame decoded for playback unless Settings picks
/// another (F38). Playback must keep the project frame rate, so it never
/// uses full resolution frames (AT5).
pub(crate) const DEFAULT_PLAY_SIDE: u32 = 1280;

/// The longest sides Settings offers for frames decoded for playback
/// (F38), the last being 4K.
pub(crate) const PLAY_SIDES: [u32; 5] = [960, DEFAULT_PLAY_SIDE, 1920, 2560, UHD_SIDE];

/// The longest side of a 4K frame, offered as 4K rather than in pixels.
pub(crate) const UHD_SIDE: u32 = 3840;

/// How a playback resolution is named in Settings (F38).
pub(crate) fn play_side_label(side: u32) -> String {
    if side == UHD_SIDE {
        "4K".to_owned()
    } else {
        side.to_string()
    }
}

/// What a decoded frame is kept under: which image it is and how large.
pub(crate) trait CacheKey: Clone + Eq + Hash + Debug + Send + 'static {
    /// The longest side, in pixels, the image is decoded at, when frames
    /// for playback are decoded with no side longer than `play_side`.
    fn max_side(&self, play_side: u32) -> u32;
}

/// How soon a frame is wanted: the lowest is decoded first, and frames of
/// the same priority in the order they were asked for.
pub(crate) type Priority = u32;

pub(crate) enum Slot {
    Loading,
    Ready(egui::TextureHandle),
    Failed(String),
}

/// A decoded frame, the longest side it was decoded at, and its pixels.
type Decoded<K> = (K, u32, Result<egui::ColorImage, String>);

/// A frame waiting for a decoding thread.
struct Job {
    path: PathBuf,
    /// The longest side it is decoded at.
    side: u32,
    priority: Priority,
    /// When it was asked for, so frames of a priority are decoded in turn.
    order: u64,
}

/// The frames waiting to be decoded, shared with the decoding threads.
struct Queue<K> {
    jobs: HashMap<K, Job>,
    asked: u64,
    /// Set once the cache is dropped, which ends the threads.
    closed: bool,
}

impl<K: CacheKey> Queue<K> {
    /// Takes the most urgent frame waiting.
    fn take(&mut self) -> Option<(K, Job)> {
        let key = self
            .jobs
            .iter()
            .min_by_key(|(_, job)| (job.priority, job.order))
            .map(|(key, _)| key.clone())?;
        let job = self.jobs.remove(&key)?;
        Some((key, job))
    }
}

struct Shared<K> {
    queue: Mutex<Queue<K>>,
    /// Wakes a thread when a frame is asked for or the cache is dropped.
    wake: Condvar,
}

/// Frames decoded on a few background threads and kept as textures.
pub(crate) struct FrameCache<K: CacheKey> {
    slots: HashMap<K, Slot>,
    /// The longest side of a frame decoded for playback (F38).
    play_side: u32,
    /// Frames asked for and not decoded yet. A frame no longer wanted is
    /// taken out, so the threads skip it, which keeps them on the frames
    /// wanted now when the user moves on quickly.
    shared: Arc<Shared<K>>,
    /// Whether the decoding threads are running.
    started: bool,
    sender: Sender<Decoded<K>>,
    receiver: Receiver<Decoded<K>>,
    ctx: Option<egui::Context>,
}

impl<K: CacheKey> Default for FrameCache<K> {
    fn default() -> Self {
        Self::new(DEFAULT_PLAY_SIDE)
    }
}

impl<K: CacheKey> FrameCache<K> {
    /// An empty cache decoding frames for playback with no side longer
    /// than `play_side` (F38).
    pub(crate) fn new(play_side: u32) -> Self {
        let (sender, receiver) = mpsc::channel();
        Self {
            slots: HashMap::new(),
            play_side,
            shared: Arc::new(Shared {
                queue: Mutex::new(Queue {
                    jobs: HashMap::new(),
                    asked: 0,
                    closed: false,
                }),
                wake: Condvar::new(),
            }),
            started: false,
            sender,
            receiver,
            ctx: None,
        }
    }
}

impl<K: CacheKey> Drop for FrameCache<K> {
    fn drop(&mut self) {
        if let Ok(mut queue) = self.shared.queue.lock() {
            queue.closed = true;
            queue.jobs.clear();
        }
        self.shared.wake.notify_all();
    }
}

impl<K: CacheKey> FrameCache<K> {
    /// The longest side of a frame decoded for playback (F38).
    pub(crate) fn play_side(&self) -> u32 {
        self.play_side
    }

    /// Decodes frames for playback with no side longer than `side` from
    /// now on (F38). Frames whose size it changes are freed, so they are
    /// decoded again at their new size when next asked for.
    pub(crate) fn set_play_side(&mut self, side: u32) {
        let old = self.play_side;
        if old == side {
            return;
        }
        self.play_side = side;
        self.retain(|key| key.max_side(old) == key.max_side(side));
    }

    /// Turns decoded frames into textures. Called once per UI frame.
    pub(crate) fn receive(&mut self, ctx: &egui::Context) {
        self.ctx = Some(ctx.clone());
        for (key, side, result) in self.receiver.try_iter() {
            // A frame that is no longer wanted, or was decoded at a size
            // no longer wanted, is dropped.
            if side != key.max_side(self.play_side) {
                continue;
            }
            let Some(slot) = self.slots.get_mut(&key) else {
                continue;
            };
            *slot = match result {
                Ok(image) => Slot::Ready(ctx.load_texture(
                    format!("frame_{key:?}"),
                    image,
                    egui::TextureOptions::LINEAR,
                )),
                Err(e) => Slot::Failed(e),
            };
        }
    }

    /// Starts decoding a frame at `priority` unless it is decoded or
    /// decoding already. A frame still waiting takes the new priority.
    pub(crate) fn request(&mut self, key: K, path: PathBuf, priority: Priority) {
        match self.slots.get(&key) {
            Some(Slot::Ready(_) | Slot::Failed(_)) => return,
            Some(Slot::Loading) => {
                if let Ok(mut queue) = self.shared.queue.lock()
                    && let Some(job) = queue.jobs.get_mut(&key)
                {
                    job.priority = priority;
                }
                return;
            }
            None => {}
        }
        if !self.start() {
            return;
        }
        let Ok(mut queue) = self.shared.queue.lock() else {
            return;
        };
        queue.asked += 1;
        let order = queue.asked;
        queue.jobs.insert(
            key.clone(),
            Job {
                path,
                side: key.max_side(self.play_side),
                priority,
                order,
            },
        );
        drop(queue);
        self.shared.wake.notify_one();
        self.slots.insert(key, Slot::Loading);
    }

    /// Starts decoding frames listed the most urgent first, each at its
    /// place in the list. A frame listed again keeps its first place.
    pub(crate) fn request_all(&mut self, frames: impl IntoIterator<Item = (K, PathBuf)>) {
        let mut seen = HashSet::new();
        for (key, path) in frames {
            if seen.insert(key.clone()) {
                let priority = Priority::try_from(seen.len() - 1).unwrap_or(Priority::MAX);
                self.request(key, path, priority);
            }
        }
    }

    pub(crate) fn slot(&self, key: &K) -> Option<&Slot> {
        self.slots.get(key)
    }

    pub(crate) fn ready(&self, key: &K) -> Option<&egui::TextureHandle> {
        match self.slots.get(key)? {
            Slot::Ready(texture) => Some(texture),
            Slot::Loading | Slot::Failed(_) => None,
        }
    }

    /// Whether a frame is decoded, or failed to decode and never will.
    pub(crate) fn is_done(&self, key: &K) -> bool {
        matches!(self.slots.get(key), Some(Slot::Ready(_) | Slot::Failed(_)))
    }

    /// Frees the frames `keep` says no to, and stops decoding them.
    pub(crate) fn retain(&mut self, keep: impl Fn(&K) -> bool) {
        self.slots.retain(|key, _| keep(key));
        if let Ok(mut queue) = self.shared.queue.lock() {
            queue.jobs.retain(|key, _| keep(key));
        }
    }

    /// Starts the decoding threads on first use. False until the cache has
    /// a context to wake the UI with.
    fn start(&mut self) -> bool {
        if self.started {
            return true;
        }
        let Some(ctx) = self.ctx.clone() else {
            return false;
        };
        let threads = thread::available_parallelism().map_or(2, |n| n.get().clamp(1, 4));
        for _ in 0..threads {
            let shared = Arc::clone(&self.shared);
            let sender = self.sender.clone();
            let ctx = ctx.clone();
            thread::spawn(move || {
                while let Some((key, job)) = next_job(&shared) {
                    let result =
                        brick_background::guarded(|| images::load(&job.path, job.side), Err);
                    if sender.send((key, job.side, result)).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                }
            });
        }
        self.started = true;
        true
    }
}

/// Waits for the most urgent frame to decode. `None` once the cache is
/// dropped.
fn next_job<K: CacheKey>(shared: &Shared<K>) -> Option<(K, Job)> {
    let mut queue = shared.queue.lock().ok()?;
    loop {
        if queue.closed {
            return None;
        }
        if let Some(job) = queue.take() {
            return Some(job);
        }
        queue = shared.wake.wait(queue).ok()?;
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;

    /// A frame, decoded for playback from [`PLAYED`] on, and otherwise as a
    /// thumbnail.
    #[derive(Debug, Clone, PartialEq, Eq, Hash)]
    struct Key(u32);

    const PLAYED: u32 = 100;

    impl CacheKey for Key {
        fn max_side(&self, play_side: u32) -> u32 {
            if self.0 >= PLAYED { play_side } else { 16 }
        }
    }

    /// Receives decoded frames until `key` is done.
    fn wait(cache: &mut FrameCache<Key>, ctx: &egui::Context, key: &Key) {
        let start = Instant::now();
        while !cache.is_done(key) {
            assert!(start.elapsed() < Duration::from_secs(5), "timed out");
            std::thread::sleep(Duration::from_millis(5));
            cache.receive(ctx);
        }
    }

    #[test]
    fn frames_are_decoded_again_when_the_play_side_changes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("frame.png");
        image::RgbImage::new(64, 32).save(&path).unwrap();
        let ctx = egui::Context::default();
        let mut cache = FrameCache::<Key>::new(32);
        cache.receive(&ctx);
        let (thumb, played) = (Key(1), Key(PLAYED));
        cache.request(thumb.clone(), path.clone(), 0);
        cache.request(played.clone(), path.clone(), 0);
        wait(&mut cache, &ctx, &thumb);
        wait(&mut cache, &ctx, &played);
        assert_eq!(cache.ready(&played).unwrap().resolution(), [32, 16]);

        cache.set_play_side(48);
        assert_eq!(cache.play_side(), 48);
        // The thumbnail keeps its size, so it is kept.
        assert!(cache.is_done(&thumb));
        assert!(cache.slot(&played).is_none());
        cache.request(played.clone(), path, 0);
        wait(&mut cache, &ctx, &played);
        assert_eq!(cache.ready(&played).unwrap().resolution(), [48, 24]);
    }

    #[test]
    fn frames_no_longer_wanted_are_freed_and_skipped() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("frame.png");
        image::RgbImage::new(32, 16).save(&path).unwrap();
        let ctx = egui::Context::default();
        let mut cache = FrameCache::<Key>::default();
        cache.receive(&ctx);
        cache.request(Key(1), path.clone(), 0);
        cache.request(Key(2), path, 0);
        cache.retain(|key| *key == Key(1));
        assert!(cache.slot(&Key(2)).is_none());
        let start = Instant::now();
        while !cache.is_done(&Key(1)) {
            assert!(start.elapsed() < Duration::from_secs(5), "timed out");
            std::thread::sleep(Duration::from_millis(5));
            cache.receive(&ctx);
        }
        let texture = cache.ready(&Key(1)).unwrap();
        // Scaled down to the key's size, keeping its shape.
        assert_eq!(texture.resolution(), [16, 8]);
        assert!(!cache.is_done(&Key(2)));
    }

    #[test]
    fn the_most_urgent_frame_is_decoded_first() {
        let mut queue = Queue {
            jobs: HashMap::new(),
            asked: 0,
            closed: false,
        };
        for (key, priority) in [(1, 5), (2, 0), (3, 5), (4, 1)] {
            queue.asked += 1;
            let job = Job {
                path: PathBuf::new(),
                side: 16,
                priority,
                order: queue.asked,
            };
            queue.jobs.insert(Key(key), job);
        }
        let order: Vec<u32> = std::iter::from_fn(|| queue.take())
            .map(|(k, _)| k.0)
            .collect();
        // By priority, then in the order asked for.
        assert_eq!(order, [2, 4, 1, 3]);
    }
}
