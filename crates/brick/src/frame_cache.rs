//! Captured frames decoded on a few background threads and kept as textures,
//! for the Animation tab's take (AT6) and the Export tab's preview (EX11).

use std::collections::{HashMap, HashSet};
use std::fmt::Debug;
use std::hash::Hash;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;

use eframe::egui;

use crate::images;

/// What a decoded frame is kept under: which image it is and how large.
pub(crate) trait CacheKey: Clone + Eq + Hash + Debug + Send + 'static {
    /// The longest side, in pixels, the image is decoded at.
    fn max_side(&self) -> u32;
}

pub(crate) enum Slot {
    Loading,
    Ready(egui::TextureHandle),
    Failed(String),
}

type Job<K> = (K, PathBuf);

type Decoded<K> = (K, Result<egui::ColorImage, String>);

/// Frames decoded on a few background threads and kept as textures.
pub(crate) struct FrameCache<K: CacheKey> {
    slots: HashMap<K, Slot>,
    /// Frames asked for and not decoded yet. A frame no longer wanted is
    /// taken out, so the threads skip it, which keeps them on the frames
    /// wanted now when the user moves on quickly.
    pending: Arc<Mutex<HashSet<K>>>,
    jobs: Option<Sender<Job<K>>>,
    sender: Sender<Decoded<K>>,
    receiver: Receiver<Decoded<K>>,
    ctx: Option<egui::Context>,
    /// Tells the decoding threads to skip what is left once the cache is
    /// dropped.
    canceled: Arc<AtomicBool>,
}

impl<K: CacheKey> Default for FrameCache<K> {
    fn default() -> Self {
        let (sender, receiver) = mpsc::channel();
        Self {
            slots: HashMap::new(),
            pending: Arc::default(),
            jobs: None,
            sender,
            receiver,
            ctx: None,
            canceled: Arc::new(AtomicBool::new(false)),
        }
    }
}

impl<K: CacheKey> Drop for FrameCache<K> {
    fn drop(&mut self) {
        self.canceled.store(true, Ordering::Relaxed);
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

    /// Starts decoding a frame unless it is decoded or decoding already.
    pub(crate) fn request(&mut self, key: K, path: PathBuf) {
        if self.slots.contains_key(&key) {
            return;
        }
        let pending = Arc::clone(&self.pending);
        let Some(jobs) = self.jobs() else {
            return;
        };
        if let Ok(mut pending) = pending.lock() {
            pending.insert(key.clone());
        }
        if jobs.send((key.clone(), path)).is_ok() {
            self.slots.insert(key, Slot::Loading);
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
        if let Ok(mut pending) = self.pending.lock() {
            pending.retain(|key| keep(key));
        }
    }

    /// The queue of the decoding threads, started on first use.
    fn jobs(&mut self) -> Option<&Sender<Job<K>>> {
        if self.jobs.is_none() {
            let ctx = self.ctx.clone()?;
            let (jobs, queue) = mpsc::channel::<Job<K>>();
            let queue = Arc::new(Mutex::new(queue));
            let threads = thread::available_parallelism().map_or(2, |n| n.get().clamp(1, 4));
            for _ in 0..threads {
                let queue = Arc::clone(&queue);
                let sender = self.sender.clone();
                let ctx = ctx.clone();
                let canceled = Arc::clone(&self.canceled);
                let pending = Arc::clone(&self.pending);
                thread::spawn(move || {
                    loop {
                        let job = match queue.lock() {
                            Ok(queue) => queue.recv(),
                            Err(_) => return,
                        };
                        let Ok((key, path)) = job else {
                            return;
                        };
                        if canceled.load(Ordering::Relaxed) {
                            continue;
                        }
                        let wanted = pending.lock().map_or(true, |mut p| p.remove(&key));
                        if !wanted {
                            continue;
                        }
                        let result = images::load(&path, key.max_side());
                        if sender.send((key, result)).is_err() {
                            return;
                        }
                        ctx.request_repaint();
                    }
                });
            }
            self.jobs = Some(jobs);
        }
        self.jobs.as_ref()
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
        cache.request(Key(1), path.clone());
        cache.request(Key(2), path);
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
}
