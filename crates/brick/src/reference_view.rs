//! Showing a reference video's pictures (AU10, AU11): decoded from their
//! JPEGs on a thread of their own as they are needed, with the frames after
//! the one shown decoded ahead so playback keeps up (AT1).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use eframe::egui;

use brick_reference::Video;

/// Frames after the one shown decoded ahead.
const AHEAD: usize = 8;

/// The most pictures kept as textures.
const MAX_TEXTURES: usize = 48;

type Job = (u64, usize, Arc<[u8]>);
type Done = (u64, usize, Option<egui::ColorImage>);

pub struct ReferenceView {
    video: Option<Arc<Video>>,
    /// Counts videos shown, so pictures decoded for an earlier one are
    /// dropped.
    generation: u64,
    textures: HashMap<usize, (egui::TextureHandle, u64)>,
    asked: HashSet<usize>,
    /// The picture last shown, kept in sight while the next decodes.
    shown: Option<egui::TextureHandle>,
    /// Counts pictures shown, to forget the longest unused first.
    clock: u64,
    jobs: Option<Sender<Job>>,
    done_sender: Sender<Done>,
    done: Receiver<Done>,
}

impl Default for ReferenceView {
    fn default() -> Self {
        let (done_sender, done) = mpsc::channel();
        Self {
            video: None,
            generation: 0,
            textures: HashMap::new(),
            asked: HashSet::new(),
            shown: None,
            clock: 0,
            jobs: None,
            done_sender,
            done,
        }
    }
}

fn decode(jpeg: &[u8]) -> Option<egui::ColorImage> {
    let image = image::load_from_memory_with_format(jpeg, image::ImageFormat::Jpeg).ok()?;
    let rgba = image.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Some(egui::ColorImage::from_rgba_unmultiplied(
        size,
        rgba.as_raw(),
    ))
}

impl ReferenceView {
    /// Forgets the pictures of the video shown before once `video` is
    /// another, or none.
    pub fn follow(&mut self, video: Option<&Arc<Video>>) {
        let same = match (&self.video, video) {
            (Some(shown), Some(video)) => Arc::ptr_eq(shown, video),
            (None, None) => true,
            _ => false,
        };
        if !same {
            self.video = video.cloned();
            self.generation += 1;
            self.textures.clear();
            self.asked.clear();
            self.shown = None;
        }
    }

    /// The picture shown `index` frames after `video` starts, or `None`
    /// when the video does not run over that frame. Until it is decoded the
    /// picture shown before stays.
    pub fn picture(
        &mut self,
        ctx: &egui::Context,
        video: &Arc<Video>,
        index: Option<usize>,
    ) -> Option<egui::TextureHandle> {
        self.follow(Some(video));
        self.receive(ctx);
        let index = index.filter(|&i| i < video.len())?;
        self.clock += 1;
        for ahead in index..(index + AHEAD).min(video.len()) {
            self.ask(ctx, video, ahead);
        }
        if let Some((texture, used)) = self.textures.get_mut(&index) {
            *used = self.clock;
            self.shown = Some(texture.clone());
        }
        self.forget(index);
        self.shown.clone()
    }

    fn ask(&mut self, ctx: &egui::Context, video: &Video, index: usize) {
        if self.textures.contains_key(&index) || !self.asked.insert(index) {
            return;
        }
        let Some(jpeg) = video.frame(index) else {
            return;
        };
        let jobs = self.jobs.get_or_insert_with(|| {
            let (jobs, asked) = mpsc::channel::<Job>();
            let done = self.done_sender.clone();
            let ctx = ctx.clone();
            thread::spawn(move || {
                while let Ok((generation, index, jpeg)) = asked.recv() {
                    let image = brick_background::guarded(|| decode(&jpeg), |_| None);
                    if done.send((generation, index, image)).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                }
            });
            jobs
        });
        let _ = jobs.send((self.generation, index, jpeg.clone()));
    }

    fn receive(&mut self, ctx: &egui::Context) {
        for (generation, index, image) in self.done.try_iter() {
            if generation != self.generation {
                continue;
            }
            // One that cannot be decoded stays asked for, so it is not tried
            // again and again.
            if let Some(image) = image {
                self.asked.remove(&index);
                let texture = ctx.load_texture(
                    format!("reference_{generation}_{index}"),
                    image,
                    egui::TextureOptions::LINEAR,
                );
                self.textures.insert(index, (texture, self.clock));
            }
        }
    }

    /// Lets go of the longest unused pictures beyond [`MAX_TEXTURES`],
    /// keeping the ones from `index` on that are decoded ahead.
    fn forget(&mut self, index: usize) {
        while self.textures.len() > MAX_TEXTURES {
            let oldest = self
                .textures
                .iter()
                .filter(|(i, _)| !(index..index + AHEAD).contains(*i))
                .min_by_key(|(_, (_, used))| *used)
                .map(|(i, _)| *i);
            match oldest {
                Some(i) => {
                    self.textures.remove(&i);
                }
                None => break,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn a_picture_that_cannot_be_decoded_is_tried_once() {
        let ctx = egui::Context::default();
        let mut view = ReferenceView::default();
        let video = Arc::new(Video::new(vec![Arc::from(&b"not a jpeg"[..])]));
        assert!(view.picture(&ctx, &video, Some(0)).is_none());
        // Wait for the answer, then hand it back to be received.
        let answer = view.done.recv_timeout(Duration::from_secs(10)).unwrap();
        view.done_sender.send(answer).unwrap();
        assert!(view.picture(&ctx, &video, Some(0)).is_none());
        assert!(view.asked.contains(&0));
        // Pictures are decoded in the order asked for, so the next one done
        // is this one unless the first was asked for again.
        let next = (view.generation, 1, Arc::from(&b"not a jpeg"[..]));
        view.jobs.as_ref().unwrap().send(next).unwrap();
        let (_, index, _) = view.done.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!(index, 1, "decoded again");
    }

    #[test]
    fn pictures_are_let_go_with_their_video() {
        let ctx = egui::Context::default();
        let mut view = ReferenceView::default();
        let video = Arc::new(Video::new(vec![Arc::from(&b"not a jpeg"[..])]));
        view.picture(&ctx, &video, Some(0));
        view.follow(Some(&video));
        assert!(view.asked.contains(&0), "the same video keeps them");
        view.follow(None);
        assert!(view.asked.is_empty());
        assert!(view.video.is_none());
    }
}
