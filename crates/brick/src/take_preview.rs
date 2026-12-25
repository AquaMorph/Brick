//! Plays a take inside its card on the Direct tab while the pointer is over
//! it (DT8).

use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Instant;

use eframe::egui::{self, Rect, Vec2};

use crate::animation::{position, until_next};
use crate::cinematography::fit;
use crate::frame_cache::{CacheKey, FrameCache};
use crate::theme;
use brick_project::{Preview, Project, TakeId};

/// Longest side of a decoded preview frame, in pixels. The preview only
/// fills a card, so it stays small.
const PREVIEW_SIDE: u32 = 320;
/// The longest a preview plays, in seconds. Longer takes are sampled evenly
/// so the preview still covers the whole take while its memory stays small.
const PREVIEW_SECONDS: usize = 5;
/// Height of the bar along the bottom of the thumbnail showing decoding
/// progress and then the playback position.
const BAR_HEIGHT: f32 = 3.0;

/// A frame decoded for the preview, by its image file and the hover it was
/// requested for, so one still decoding when the pointer left is not shown
/// the next time, when its file may have changed.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Key {
    path: PathBuf,
    hover: u64,
}

impl CacheKey for Key {
    fn max_side(&self, _play_side: u32) -> u32 {
        PREVIEW_SIDE
    }
}

/// The hovered take's frames, decoded on background threads. Only one take
/// is kept at a time, and its frames are freed as soon as the pointer
/// leaves it.
#[derive(Default)]
pub struct TakePreview {
    take: Option<TakeId>,
    /// Frame paths in playback order, holds included, at most
    /// [`PREVIEW_SECONDS`] long.
    frames: Vec<Key>,
    cache: FrameCache<Key>,
    /// Counts hovers.
    hover: u64,
    /// When the first frame was shown. `None` while frames are decoding.
    started: Option<Instant>,
    /// Whether a card asked for the preview since the last `begin`.
    shown: bool,
}

impl TakePreview {
    /// Called before the take cards are drawn.
    pub fn begin(&mut self, ctx: &egui::Context) {
        self.shown = false;
        self.cache.receive(ctx);
    }

    /// Called after the take cards are drawn. Frees the frames once no card
    /// is hovered.
    pub fn finish(&mut self) {
        if !self.shown && self.take.is_some() {
            self.clear();
        }
    }

    /// Paints the hovered take over its thumbnail, or decoding progress
    /// while its frames are loading. Playback starts once every frame is
    /// decoded, so it never stutters (AT6).
    pub fn show(&mut self, ui: &egui::Ui, project: &Project, id: TakeId, area: Rect) {
        self.shown = true;
        let Some(take) = project.take(id) else {
            return;
        };
        if self.take != Some(id) {
            self.clear();
            self.take = Some(id);
        }
        let max = PREVIEW_SECONDS * project.frame_rate().fps() as usize;
        let frames: Vec<Key> = sample(take.frames(), max)
            .into_iter()
            .map(|number| Key {
                path: project.frame_path(id, number, Preview::Low),
                hover: self.hover,
            })
            .collect();
        if frames != self.frames {
            self.frames = frames;
            self.started = None;
            self.cache.retain(|key| self.frames.contains(key));
        }
        if self.frames.is_empty() {
            return;
        }
        let wanted = self
            .frames
            .iter()
            .map(|key| (key.clone(), key.path.clone()));
        self.cache.request_all(wanted);

        let painter = ui.painter_at(area);
        // A held frame is decoded once however often it plays.
        let distinct: HashSet<&Key> = self.frames.iter().collect();
        let done = distinct
            .iter()
            .filter(|key| self.cache.is_done(key))
            .count();
        if done < distinct.len() {
            // Still decoding: the card keeps its thumbnail and shows progress.
            progress_bar(&painter, area, done as f32 / distinct.len() as f32);
            return;
        }

        let fps = project.frame_rate().fps();
        let started = *self.started.get_or_insert_with(Instant::now);
        let elapsed = started.elapsed();
        let index = position(elapsed, fps, self.frames.len(), true).unwrap_or(0);
        ui.ctx().request_repaint_after(until_next(elapsed, fps));
        painter.rect_filled(area, 0.0, theme::background());
        // A frame that cannot be read leaves the thumbnail blank for its turn
        // rather than stalling playback.
        if let Some(texture) = self.cache.ready(&self.frames[index]) {
            let size = texture.resolution_vec2();
            painter.image(
                texture.id(),
                fit(area, size.x / size.y),
                Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        }
        progress_bar(
            &painter,
            area,
            (index + 1) as f32 / self.frames.len() as f32,
        );
    }

    fn clear(&mut self) {
        self.take = None;
        self.frames.clear();
        self.cache.retain(|_| false);
        self.hover += 1;
        self.started = None;
    }
}

/// At most `max` of `frames`, spread evenly from the first to the last and
/// kept in order.
fn sample(frames: &[u32], max: usize) -> Vec<u32> {
    if frames.len() <= max {
        return frames.to_vec();
    }
    if max <= 1 {
        return frames.iter().take(max).copied().collect();
    }
    (0..max)
        .map(|i| frames[i * (frames.len() - 1) / (max - 1)])
        .collect()
}

/// A thin bar along the bottom of `area`, filled to `fraction`.
fn progress_bar(painter: &egui::Painter, area: Rect, fraction: f32) {
    let track = Rect::from_min_max(
        egui::pos2(area.left(), area.bottom() - BAR_HEIGHT),
        area.right_bottom(),
    );
    painter.rect_filled(track, 0.0, theme::border());
    let filled = Rect::from_min_size(
        track.min,
        Vec2::new(track.width() * fraction.clamp(0.0, 1.0), track.height()),
    );
    painter.rect_filled(filled, 0.0, theme::brick_hover());
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;
    use std::time::Duration;

    use image::codecs::jpeg::JpegEncoder;

    use super::*;
    use crate::camera::Capture;
    use brick_project::FrameRate;

    fn jpeg() -> Vec<u8> {
        let mut jpeg = Vec::new();
        JpegEncoder::new(Cursor::new(&mut jpeg))
            .encode(&[200; 16 * 9 * 3], 16, 9, image::ExtendedColorType::Rgb8)
            .unwrap();
        jpeg
    }

    /// Draws one UI frame, hovering `hovered` if given.
    fn draw(
        ctx: &egui::Context,
        preview: &mut TakePreview,
        project: &Project,
        hovered: Option<TakeId>,
    ) {
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            preview.begin(ui.ctx());
            if let Some(id) = hovered {
                let area = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(220.0, 124.0));
                preview.show(ui, project, id, area);
            }
            preview.finish();
        });
        // No renderer takes the textures in a test.
        output.textures_delta.clear();
    }

    #[test]
    fn long_takes_are_sampled_evenly() {
        let short: Vec<u32> = (1..=5).collect();
        assert_eq!(sample(&short, 10), short);
        let long: Vec<u32> = (1..=1000).collect();
        let sampled = sample(&long, 60);
        assert_eq!(sampled.len(), 60);
        assert_eq!(sampled.first(), Some(&1));
        assert_eq!(sampled.last(), Some(&1000));
        assert!(sampled.windows(2).all(|w| w[0] < w[1]));
        assert_eq!(sample(&long, 1), vec![1]);
        assert!(sample(&long, 0).is_empty());
    }

    #[test]
    fn plays_once_every_frame_is_decoded_and_frees_them_on_leave() {
        let dir = tempfile::tempdir().unwrap();
        let mut project =
            Project::create(&dir.path().join("p"), "P", FrameRate::default()).unwrap();
        let scene = project.add_scene("Scene").unwrap();
        let shot = project.add_shot(scene, "Shot").unwrap();
        let take = project.add_take(shot).unwrap();
        let capture = Capture::from_jpeg(jpeg()).unwrap();
        project.add_frame_now(take, 0, &capture, None).unwrap();
        project
            .add_frame_now(take, 1, &capture, Some(&jpeg()))
            .unwrap();
        // A held frame plays twice but is decoded once (AT10).
        project.set_frames(take, vec![1, 2, 2]).unwrap();

        let ctx = egui::Context::default();
        let mut preview = TakePreview::default();
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            draw(&ctx, &mut preview, &project, Some(take));
            if preview.started.is_some() {
                break;
            }
            assert!(Instant::now() < deadline, "frames never decoded");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(preview.frames.len(), 3);
        let shown = preview.frames.clone();
        assert!(shown.iter().all(|key| preview.cache.ready(key).is_some()));

        draw(&ctx, &mut preview, &project, None);
        assert_eq!(preview.take, None);
        assert!(shown.iter().all(|key| preview.cache.slot(key).is_none()));
    }
}
