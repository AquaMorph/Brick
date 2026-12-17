//! Captured images decoded on background threads and kept as textures, so
//! large DSLR JPEGs never stall drawing.

use std::cell::Cell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::Duration;

use eframe::egui;

// Share the JPEG workers with the camera. Let running reads finish, but
// hold back new background decodes while a capture uses the cores (R15).
// No wait during exposure, transfer from the camera, or disk writes.
static CAPTURES: Mutex<usize> = Mutex::new(0);
static IDLE: Condvar = Condvar::new();
/// Captures back to back, as in a time-lapse, must not starve the
/// decodes that are waiting. Each waits at most this long.
#[cfg(not(test))]
const CAPTURE_YIELD: Duration = Duration::from_secs(2);
#[cfg(test)]
const CAPTURE_YIELD: Duration = Duration::from_millis(200);

thread_local! {
    /// Captures this thread is processing. It must never wait for itself.
    static HELD: Cell<usize> = const { Cell::new(0) };
}

// Drop decrements the creating thread's HELD counter, so the guard must stay there.
pub(crate) struct ProcessingCapture(std::marker::PhantomData<std::rc::Rc<()>>);

pub(crate) fn processing_capture() -> ProcessingCapture {
    *CAPTURES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) += 1;
    HELD.set(HELD.get() + 1);
    ProcessingCapture(std::marker::PhantomData)
}

impl Drop for ProcessingCapture {
    fn drop(&mut self) {
        HELD.set(HELD.get() - 1);
        let mut busy = CAPTURES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *busy -= 1;
        if *busy == 0 {
            IDLE.notify_all();
        }
    }
}

/// Lets a capture being processed have the cores first, for a while.
fn yield_to_captures() {
    if HELD.get() > 0 {
        return;
    }
    let busy = CAPTURES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    drop(IDLE.wait_timeout_while(busy, CAPTURE_YIELD, |busy| *busy > 0));
}

/// Longest side of a thumbnail, in pixels.
const THUMBNAIL_SIDE: u32 = 256;
/// Longest side of a full size image. Larger images are scaled down to keep
/// texture memory in check; this is still well above screen resolution.
const FULL_SIDE: u32 = 4096;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Size {
    Thumbnail,
    Full,
}

enum Slot {
    Loading {
        _request: crate::background::Request,
    },
    Ready(egui::TextureHandle),
    Failed(String),
}

pub enum Image<'a> {
    Loading,
    Ready(&'a egui::TextureHandle),
    Failed(&'a str),
}

type Decoded = (PathBuf, Size, Result<egui::ColorImage, String>);

pub struct Images {
    thumbnails: HashMap<PathBuf, Slot>,
    /// Only one full size image is kept at a time.
    full: Option<(PathBuf, Slot)>,
    /// Shared with the viewer for peaking, zebras and differences.
    pub full_pixels: Option<Arc<egui::ColorImage>>,
    sender: Sender<Decoded>,
    receiver: Receiver<Decoded>,
}

impl Default for Images {
    fn default() -> Self {
        let (sender, receiver) = mpsc::channel();
        Self {
            thumbnails: HashMap::new(),
            full: None,
            full_pixels: None,
            sender,
            receiver,
        }
    }
}

impl Images {
    /// Frees the thumbnails not in `keep`, such as test shots far off the strip.
    pub fn retain_thumbnails(&mut self, keep: &std::collections::HashSet<PathBuf>) {
        self.thumbnails.retain(|path, _| keep.contains(path));
    }

    pub fn thumbnail(&mut self, ctx: &egui::Context, path: &Path) -> Image<'_> {
        self.receive(ctx);
        if !self.thumbnails.contains_key(path) {
            let slot = self.decode(ctx, path, Size::Thumbnail);
            self.thumbnails.insert(path.to_owned(), slot);
        }
        image(self.thumbnails.get(path))
    }

    pub fn full(&mut self, ctx: &egui::Context, path: &Path) -> Image<'_> {
        self.receive(ctx);
        if self.full.as_ref().is_none_or(|(p, _)| p != path) {
            self.full_pixels = None;
            self.full = Some((path.to_owned(), self.decode(ctx, path, Size::Full)));
        }
        image(self.full.as_ref().map(|(_, slot)| slot))
    }

    fn decode(&self, ctx: &egui::Context, path: &Path, size: Size) -> Slot {
        let max_side = match size {
            Size::Thumbnail => THUMBNAIL_SIDE,
            Size::Full => FULL_SIDE.min(ctx.input(|i| i.max_texture_side) as u32),
        };
        let sender = self.sender.clone();
        let ctx = ctx.clone();
        let path = path.to_owned();
        static READERS: OnceLock<crate::background::Pool> = OnceLock::new();
        let request = READERS
            .get_or_init(|| crate::background::Pool::new(2))
            .request(move || {
                let result = crate::background::guarded(|| load(&path, max_side), Err);
                let _ = sender.send((path, size, result));
                ctx.request_repaint();
            });
        Slot::Loading { _request: request }
    }

    fn receive(&mut self, ctx: &egui::Context) {
        for (path, size, result) in self.receiver.try_iter() {
            let slot = match size {
                Size::Thumbnail => self.thumbnails.get_mut(&path),
                Size::Full => self
                    .full
                    .as_mut()
                    .filter(|(p, _)| p == &path)
                    .map(|(_, slot)| slot),
            };
            let Some(slot) = slot else { continue };
            *slot = match result {
                Ok(image) => {
                    let pixels = Arc::new(image);
                    if size == Size::Full {
                        self.full_pixels = Some(pixels.clone());
                    }
                    Slot::Ready(ctx.load_texture(
                        path.display().to_string(),
                        pixels,
                        egui::TextureOptions::LINEAR,
                    ))
                }
                Err(e) => Slot::Failed(e),
            };
        }
    }
}

fn image(slot: Option<&Slot>) -> Image<'_> {
    match slot {
        None | Some(Slot::Loading { .. }) => Image::Loading,
        Some(Slot::Ready(texture)) => Image::Ready(texture),
        Some(Slot::Failed(e)) => Image::Failed(e),
    }
}

/// Decodes an image, scaled down so neither side is longer than `max_side`.
///
/// A baseline JPEG, as cameras and Brick make, is shrunk as it is decoded,
/// so a large capture is never decoded whole for a small texture. Anything
/// else is decoded whole and then shrunk.
pub fn load(path: &Path, max_side: u32) -> Result<egui::ColorImage, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    decode(&bytes, max_side)
}

pub fn decode(bytes: &[u8], max_side: u32) -> Result<egui::ColorImage, String> {
    yield_to_captures();
    if let Some(rgba) = brick_image::decode_shrunk(bytes, max_side) {
        let size = [rgba.width as usize, rgba.height as usize];
        return Ok(egui::ColorImage::from_rgba_unmultiplied(size, &rgba.pixels));
    }
    let mut image = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    if image.width() > max_side || image.height() > max_side {
        image = image.thumbnail(max_side, max_side);
    }
    let rgba = image.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Ok(egui::ColorImage::from_rgba_unmultiplied(size, &rgba))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn frame(dir: &Path) -> PathBuf {
        let path = dir.join("frame.png");
        image::RgbImage::new(8, 8).save(&path).unwrap();
        path
    }

    #[test]
    fn a_capture_can_load_images_while_it_holds_the_cores() {
        let dir = tempfile::tempdir().unwrap();
        let path = frame(dir.path());
        let _priority = processing_capture();
        let start = Instant::now();
        assert!(load(&path, THUMBNAIL_SIDE).is_ok());
        assert!(start.elapsed() < CAPTURE_YIELD);
    }

    #[test]
    fn back_to_back_captures_delay_a_decode_only_for_a_while() {
        let dir = tempfile::tempdir().unwrap();
        let path = frame(dir.path());
        let (hold, release) = mpsc::channel::<()>();
        let (held, wait) = mpsc::channel();
        let capture = std::thread::spawn(move || {
            let _priority = processing_capture();
            held.send(()).unwrap();
            let _ = release.recv();
        });
        wait.recv().unwrap();
        let start = Instant::now();
        assert!(load(&path, THUMBNAIL_SIDE).is_ok());
        assert!(start.elapsed() >= CAPTURE_YIELD);
        drop(hold);
        capture.join().unwrap();
    }
}
