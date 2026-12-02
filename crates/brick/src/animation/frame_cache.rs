//! The active take's frames, decoded in the background for the timeline,
//! onion skinning, and playback (AT6).

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;

use eframe::egui;

use crate::images;
use crate::project::Preview;

/// Longest side of a timeline thumbnail, in pixels.
const THUMB_SIDE: u32 = 256;

/// Longest side of a frame decoded for playback, viewing a captured frame,
/// and onion skinning. Playback
/// must keep the project frame rate, so it never uses full resolution frames
/// (AT5).
const PLAY_SIDE: u32 = 1280;

/// How large a decoded frame is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Size {
    Thumb,
    Play,
}

impl Size {
    fn max_side(self) -> u32 {
        match self {
            Size::Thumb => THUMB_SIDE,
            Size::Play => PLAY_SIDE,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct FrameKey {
    number: u32,
    preview: Preview,
    size: Size,
}

impl FrameKey {
    pub(super) fn thumb(number: u32) -> Self {
        Self {
            number,
            preview: Preview::Low,
            size: Size::Thumb,
        }
    }

    pub(super) fn play(number: u32, preview: Preview) -> Self {
        Self {
            number,
            preview,
            size: Size::Play,
        }
    }
}

pub(super) enum Slot {
    Loading,
    Ready(egui::TextureHandle),
    Failed(String),
}

type Job = (FrameKey, PathBuf);

type Decoded = (FrameKey, Result<egui::ColorImage, String>);

/// The active take's frames, decoded on a few background threads and kept as
/// textures for the timeline, onion skinning, and playback (AT6).
pub(super) struct FrameCache {
    slots: HashMap<FrameKey, Slot>,
    jobs: Option<Sender<Job>>,
    sender: Sender<Decoded>,
    receiver: Receiver<Decoded>,
    ctx: Option<egui::Context>,
    /// Tells the decoding threads to skip what is left once the cache is
    /// dropped.
    canceled: Arc<AtomicBool>,
}

impl Default for FrameCache {
    fn default() -> Self {
        let (sender, receiver) = mpsc::channel();
        Self {
            slots: HashMap::new(),
            jobs: None,
            sender,
            receiver,
            ctx: None,
            canceled: Arc::new(AtomicBool::new(false)),
        }
    }
}

impl Drop for FrameCache {
    fn drop(&mut self) {
        self.canceled.store(true, Ordering::Relaxed);
    }
}

impl FrameCache {
    /// Turns decoded frames into textures. Called once per UI frame.
    pub(super) fn receive(&mut self, ctx: &egui::Context) {
        self.ctx = Some(ctx.clone());
        for (key, result) in self.receiver.try_iter() {
            // A frame that is no longer wanted is dropped.
            let Some(slot) = self.slots.get_mut(&key) else {
                continue;
            };
            *slot = match result {
                Ok(image) => Slot::Ready(ctx.load_texture(
                    format!("frame_{}_{:?}_{:?}", key.number, key.preview, key.size),
                    image,
                    egui::TextureOptions::LINEAR,
                )),
                Err(e) => Slot::Failed(e),
            };
        }
    }

    /// Starts decoding a frame unless it is decoded or decoding already.
    pub(super) fn request(&mut self, key: FrameKey, path: PathBuf) {
        if self.slots.contains_key(&key) {
            return;
        }
        let Some(jobs) = self.jobs() else {
            return;
        };
        if jobs.send((key, path)).is_ok() {
            self.slots.insert(key, Slot::Loading);
        }
    }

    pub(super) fn slot(&self, key: FrameKey) -> Option<&Slot> {
        self.slots.get(&key)
    }

    pub(super) fn ready(&self, key: FrameKey) -> Option<&egui::TextureHandle> {
        match self.slots.get(&key)? {
            Slot::Ready(texture) => Some(texture),
            Slot::Loading | Slot::Failed(_) => None,
        }
    }

    /// Whether a frame is decoded, or failed to decode and never will.
    pub(super) fn is_done(&self, key: FrameKey) -> bool {
        matches!(self.slots.get(&key), Some(Slot::Ready(_) | Slot::Failed(_)))
    }

    /// Frees playback size frames that are not in `wanted`, keeping
    /// thumbnails.
    pub(super) fn retain_playback(&mut self, wanted: &HashSet<FrameKey>) {
        self.slots
            .retain(|key, _| key.size == Size::Thumb || wanted.contains(key));
    }

    /// The queue of the decoding threads, started on first use.
    fn jobs(&mut self) -> Option<&Sender<Job>> {
        if self.jobs.is_none() {
            let ctx = self.ctx.clone()?;
            let (jobs, queue) = mpsc::channel::<Job>();
            let queue = Arc::new(Mutex::new(queue));
            let threads = thread::available_parallelism().map_or(2, |n| n.get().clamp(1, 4));
            for _ in 0..threads {
                let queue = Arc::clone(&queue);
                let sender = self.sender.clone();
                let ctx = ctx.clone();
                let canceled = Arc::clone(&self.canceled);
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
                        let result = images::load(&path, key.size.max_side());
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
