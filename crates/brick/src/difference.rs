//! The difference view of the Animation tab: live view with the frame before
//! the capture point subtracted, so only what changed since it shows (AT18).
//! Frames are decoded and subtracted on background threads, so the UI never
//! waits for them (AT12).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use eframe::egui::{self, Color32};

use crate::camera::Frame;
use crate::images;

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

/// Subtracts `reference` from the `live` view frame, channel by channel, so
/// what is the same in both is black and what changed shows in the colors
/// of how much it changed. A reference of another size is stretched over the
/// live view frame.
pub fn subtract(live: &Frame, reference: &egui::ColorImage) -> egui::ColorImage {
    let (width, height) = (live.width as usize, live.height as usize);
    let [ref_width, ref_height] = reference.resolution();
    if width == 0
        || height == 0
        || ref_width == 0
        || ref_height == 0
        || live.rgba.len() < width * height * 4
    {
        return egui::ColorImage::filled([width, height], Color32::BLACK);
    }
    let mut pixels = Vec::with_capacity(width * height);
    let columns: Vec<usize> = (0..width).map(|x| x * ref_width / width).collect();
    for (y, row) in live.rgba.chunks_exact(width * 4).take(height).enumerate() {
        let ref_y = y * ref_height / height;
        let ref_row = &reference.pixels()[ref_y * ref_width..(ref_y + 1) * ref_width];
        for (pixel, &x) in row.as_chunks::<4>().0.iter().zip(&columns) {
            let old = ref_row[x];
            pixels.push(Color32::from_rgb(
                pixel[0].abs_diff(old.r()),
                pixel[1].abs_diff(old.g()),
                pixel[2].abs_diff(old.b()),
            ));
        }
    }
    egui::ColorImage::new([width, height], pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(width: u32, height: u32, rgb: &[[u8; 3]]) -> Frame {
        Frame {
            width,
            height,
            rgba: rgb.iter().flat_map(|&[r, g, b]| [r, g, b, 255]).collect(),
        }
    }

    fn image(size: [usize; 2], rgb: &[[u8; 3]]) -> egui::ColorImage {
        let pixels = rgb
            .iter()
            .map(|&[r, g, b]| Color32::from_rgb(r, g, b))
            .collect();
        egui::ColorImage::new(size, pixels)
    }

    #[test]
    fn nothing_changed_is_black() {
        let rgb = [[10, 200, 30], [255, 0, 128]];
        let difference = subtract(&frame(2, 1, &rgb), &image([2, 1], &rgb));
        assert_eq!(difference.resolution(), [2, 1]);
        assert!(difference.pixels().iter().all(|p| *p == Color32::BLACK));
    }

    #[test]
    fn changes_show_how_much_they_changed() {
        let live = frame(2, 1, &[[100, 100, 100], [0, 50, 255]]);
        let old = image([2, 1], &[[100, 100, 100], [40, 20, 255]]);
        let difference = subtract(&live, &old);
        assert_eq!(difference.pixels()[0], Color32::BLACK);
        // Darker and brighter both show.
        assert_eq!(difference.pixels()[1], Color32::from_rgb(40, 30, 0));
    }

    #[test]
    fn a_reference_of_another_size_is_stretched() {
        let live = frame(4, 2, &[[200, 0, 0]; 8]);
        // Left half red, right half black.
        let old = image([2, 1], &[[200, 0, 0], [0, 0, 0]]);
        let difference = subtract(&live, &old);
        assert_eq!(difference.resolution(), [4, 2]);
        for row in difference.pixels().chunks(4) {
            assert_eq!(row[0], Color32::BLACK);
            assert_eq!(row[1], Color32::BLACK);
            assert_eq!(row[2], Color32::from_rgb(200, 0, 0));
            assert_eq!(row[3], Color32::from_rgb(200, 0, 0));
        }
    }

    #[test]
    fn an_empty_reference_gives_black() {
        let live = frame(2, 1, &[[1, 2, 3], [4, 5, 6]]);
        let difference = subtract(&live, &egui::ColorImage::filled([0, 0], Color32::BLACK));
        assert_eq!(difference.resolution(), [2, 1]);
    }
}
