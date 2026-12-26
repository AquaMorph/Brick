//! The difference view of the Animation tab: live view with the frame before
//! the capture point subtracted, so only what changed since it shows (AT18).
//! Frames are decoded and subtracted on background threads, so the UI never
//! waits for them (AT12).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use eframe::egui;

use crate::camera::Frame;
use crate::images;
use brick_image::Picture;

/// The frame live view is compared against.
enum Reference {
    Loading,
    Ready(Arc<egui::ColorImage>),
    Failed(String),
}

/// Work finished on a background thread, tagged with the frame compared
/// against so results for a frame no longer wanted are dropped.
enum Done {
    Loaded(PathBuf, Result<egui::ColorImage, String>),
    Subtracted(PathBuf, egui::ColorImage),
}

/// What the difference view has to show.
pub enum State<'a> {
    Loading,
    Ready(&'a egui::TextureHandle),
    Failed(&'a str),
}

pub struct Difference {
    /// The frame compared against, by the path of its live view image.
    reference: Option<(PathBuf, Reference)>,
    /// The newest live view frame sent to be subtracted.
    live: Option<Arc<Frame>>,
    /// Whether a subtraction is running. Only one runs at a time and live
    /// view frames that arrive meanwhile are skipped, so the view never
    /// falls behind the camera (CT2).
    busy: bool,
    texture: Option<egui::TextureHandle>,
    sender: Sender<Done>,
    receiver: Receiver<Done>,
}

impl Default for Difference {
    fn default() -> Self {
        let (sender, receiver) = mpsc::channel();
        Self {
            reference: None,
            live: None,
            busy: false,
            texture: None,
            sender,
            receiver,
        }
    }
}

impl Difference {
    /// The difference between the `live` view frame and the frame whose
    /// live view image is at `reference` (P14), updated as new live view
    /// frames arrive.
    pub fn show(&mut self, ctx: &egui::Context, reference: &Path, live: &Arc<Frame>) -> State<'_> {
        self.receive(ctx);
        if self.reference.as_ref().is_none_or(|(p, _)| p != reference) {
            self.load(ctx, reference);
        }
        if let Some((path, Reference::Ready(image))) = &self.reference
            && !self.busy
            && self.live.as_ref().is_none_or(|l| !Arc::ptr_eq(l, live))
        {
            self.live = Some(Arc::clone(live));
            self.busy = true;
            let (path, image, live) = (path.clone(), Arc::clone(image), Arc::clone(live));
            let sender = self.sender.clone();
            let ctx = ctx.clone();
            thread::spawn(move || {
                let difference = subtract(&live, &image);
                let _ = sender.send(Done::Subtracted(path, difference));
                ctx.request_repaint();
            });
        }
        match (&self.reference, &self.texture) {
            (Some((_, Reference::Failed(e))), _) => State::Failed(e),
            (_, Some(texture)) => State::Ready(texture),
            _ => State::Loading,
        }
    }

    /// Starts decoding a new frame to compare against, forgetting the
    /// difference with the old one.
    fn load(&mut self, ctx: &egui::Context, path: &Path) {
        self.reference = Some((path.to_owned(), Reference::Loading));
        self.live = None;
        self.texture = None;
        let sender = self.sender.clone();
        let ctx = ctx.clone();
        let path = path.to_owned();
        let max_side = ctx.input(|i| i.max_texture_side) as u32;
        thread::spawn(move || {
            let result = brick_background::guarded(|| images::load(&path, max_side), Err);
            let _ = sender.send(Done::Loaded(path, result));
            ctx.request_repaint();
        });
    }

    fn receive(&mut self, ctx: &egui::Context) {
        for done in self.receiver.try_iter() {
            match done {
                Done::Loaded(path, result) => {
                    if let Some((wanted, reference)) = &mut self.reference
                        && *wanted == path
                    {
                        *reference = match result {
                            Ok(image) => Reference::Ready(Arc::new(image)),
                            Err(e) => Reference::Failed(e),
                        };
                    }
                }
                Done::Subtracted(path, image) => {
                    self.busy = false;
                    if self.reference.as_ref().is_none_or(|(p, _)| *p != path) {
                        continue;
                    }
                    match &mut self.texture {
                        Some(texture) => texture.set(image, egui::TextureOptions::LINEAR),
                        None => {
                            self.texture = Some(ctx.load_texture(
                                "live_view_difference",
                                image,
                                egui::TextureOptions::LINEAR,
                            ));
                        }
                    }
                }
            }
        }
    }
}

/// The `live` view frame with `reference` subtracted from it.
fn subtract(live: &Frame, reference: &egui::ColorImage) -> egui::ColorImage {
    let [width, height] = reference.resolution();
    let reference = Picture {
        width,
        height,
        pixels: reference.as_raw(),
    };
    let difference = brick_image::subtract(live.picture(), reference);
    // Opaque, so the same with and without its alpha multiplied in.
    egui::ColorImage::from_rgba_premultiplied(
        [difference.width as usize, difference.height as usize],
        &difference.pixels,
    )
}
