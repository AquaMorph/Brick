//! Captured images decoded on background threads and kept as textures, so
//! large DSLR JPEGs never stall drawing.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Condvar, Mutex, OnceLock};

use eframe::egui;

// Share the JPEG workers with the camera. Let running reads finish, but
// hold back new background decodes while a capture uses the cores (R15).
// No wait during exposure, transfer from the camera, or disk writes.
static CAPTURES: Mutex<usize> = Mutex::new(0);
static IDLE: Condvar = Condvar::new();

pub(crate) struct ProcessingCapture;

pub(crate) fn processing_capture() -> ProcessingCapture {
    *CAPTURES.lock().unwrap() += 1;
    ProcessingCapture
}

impl Drop for ProcessingCapture {
    fn drop(&mut self) {
        let mut busy = CAPTURES.lock().unwrap();
        *busy -= 1;
        if *busy == 0 {
            IDLE.notify_all();
        }
    }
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
    sender: Sender<Decoded>,
    receiver: Receiver<Decoded>,
}

impl Default for Images {
    fn default() -> Self {
        let (sender, receiver) = mpsc::channel();
        Self {
            thumbnails: HashMap::new(),
            full: None,
            sender,
            receiver,
        }
    }
}

impl Images {
    /// Discard obsolete test shots as soon as they leave the strip.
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
                let result = load(&path, max_side);
                let _ = sender.send((path, size, result));
                ctx.request_repaint();
            });
        Slot::Loading { _request: request }
    }

    fn receive(&mut self, ctx: &egui::Context) {
        for (path, size, result) in self.receiver.try_iter() {
            if match size {
                Size::Thumbnail => !self.thumbnails.contains_key(&path),
                Size::Full => self.full.as_ref().is_none_or(|(p, _)| *p != path),
            } {
                continue;
            }
            let slot = match result {
                Ok(image) => Slot::Ready(ctx.load_texture(
                    path.display().to_string(),
                    image,
                    egui::TextureOptions::LINEAR,
                )),
                Err(e) => Slot::Failed(e),
            };
            match size {
                Size::Thumbnail => {
                    if let Some(entry) = self.thumbnails.get_mut(&path) {
                        *entry = slot;
                    }
                }
                // A full image that is no longer wanted is dropped.
                Size::Full => {
                    if let Some((wanted, entry)) = &mut self.full
                        && *wanted == path
                    {
                        *entry = slot;
                    }
                }
            }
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
    drop(
        IDLE.wait_while(CAPTURES.lock().unwrap(), |busy| *busy > 0)
            .unwrap(),
    );
    if let Some(rgba) = brick_image::decode_shrunk(&bytes, max_side) {
        let size = [rgba.width as usize, rgba.height as usize];
        return Ok(egui::ColorImage::from_rgba_unmultiplied(size, &rgba.pixels));
    }
    let mut image = image::load_from_memory(&bytes).map_err(|e| e.to_string())?;
    if image.width() > max_side || image.height() > max_side {
        image = image.thumbnail(max_side, max_side);
    }
    let rgba = image.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Ok(egui::ColorImage::from_rgba_unmultiplied(size, &rgba))
}
