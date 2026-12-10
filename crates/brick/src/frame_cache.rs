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

/// What a decoded frame is kept under: which image it is and how large.
pub(crate) trait CacheKey: Clone + Eq + Hash + Debug + Send + 'static {
    /// The longest side, in pixels, the image is decoded at.
    fn max_side(&self) -> u32;
}

/// How soon a frame is wanted: the lowest is decoded first, and frames of
/// the same priority in the order they were asked for.
pub(crate) type Priority = u32;

pub(crate) enum Slot {
    Loading,
    Ready(egui::TextureHandle),
    Failed(String),
}

type Decoded<K> = (K, Result<egui::ColorImage, String>);

/// A frame waiting for a decoding thread.
struct Job {
    path: PathBuf,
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
    fn take(&mut self) -> Option<(K, PathBuf)> {
        let key = self
            .jobs
            .iter()
            .min_by_key(|(_, job)| (job.priority, job.order))
            .map(|(key, _)| key.clone())?;
        let job = self.jobs.remove(&key)?;
        Some((key, job.path))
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
        let (sender, receiver) = mpsc::channel();
        Self {
            slots: HashMap::new(),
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
    /// Turns decoded frames into textures. Called once per UI frame.
    pub(crate) fn receive(&mut self, ctx: &egui::Context) {
        self.ctx = Some(ctx.clone());
        for (key, result) in self.receiver.try_iter() {
            // A frame that is no longer wanted is dropped.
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
                while let Some((key, path)) = next_job(&shared) {
                    let result = images::load(&path, key.max_side());
                    if sender.send((key, result)).is_err() {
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
fn next_job<K: CacheKey>(shared: &Shared<K>) -> Option<(K, PathBuf)> {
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

    #[derive(Debug, Clone, PartialEq, Eq, Hash)]
    struct Key(u32);

    impl CacheKey for Key {
        fn max_side(&self) -> u32 {
            16
        }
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
