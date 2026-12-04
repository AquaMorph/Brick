//! The viewer: the frame playing, a captured frame, or live view (AT9, U6).

use std::collections::HashSet;

use eframe::egui::{self, Color32, FontId, Rect, Sense, Vec2};

use crate::camera::Cameras;
use crate::cinematography::{placeholder, spinner};
use crate::guides;
use crate::project::{Preview, Project, TakeId};
use crate::theme;

use super::frame_cache::{FrameKey, Slot};
use super::playback::End;
use super::{AnimationTab, PANEL_MARGIN, View};

/// How many frames on each side of the one in the viewer are decoded ahead,
/// so stepping through the timeline shows each frame at once (AT9).
const DECODE_AROUND: usize = 8;

/// The timeline positions decoded while the frame at `index` of `len` is in
/// the viewer: it first, then the others nearest first, the next frame
/// before the previous one.
fn around(index: usize, len: usize) -> impl Iterator<Item = usize> {
    (0..=DECODE_AROUND)
        .flat_map(move |d| {
            [
                index.checked_add(d),
                (d > 0).then(|| index.checked_sub(d)).flatten(),
            ]
        })
        .flatten()
        .filter(move |i| *i < len)
}

/// The viewer, framed on every side but the bottom, where the transport bar
/// sits against it.
pub(super) fn viewer_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(theme::background())
        .inner_margin(egui::Margin {
            left: PANEL_MARGIN,
            right: PANEL_MARGIN,
            top: PANEL_MARGIN,
            bottom: 0,
        })
}

/// A label in the top left corner of the viewer.
pub(super) fn tag(painter: &egui::Painter, area: Rect, text: &str, fill: Color32) {
    let galley =
        painter.layout_no_wrap(text.to_owned(), FontId::proportional(11.0), theme::ON_IMAGE);
    let rect = Rect::from_min_size(
        area.min + Vec2::splat(8.0),
        galley.size() + Vec2::new(12.0, 6.0),
    );
    painter.rect_filled(rect, 0.0, fill);
    painter.galley(rect.min + Vec2::new(6.0, 3.0), galley, theme::ON_IMAGE);
}

impl AnimationTab {
    pub(super) fn viewer(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        take: TakeId,
        cameras: &mut Cameras,
        playing: Option<usize>,
    ) {
        let area = ui.available_rect_before_wrap();
        ui.allocate_rect(area, Sense::hover());
        ui.painter().rect_filled(area, 0.0, theme::surface());
        let ctx = ui.ctx().clone();
        let frames = project.take(take).map_or(&[][..], |t| t.frames());

        if let Some(index) = playing
            && let Some(playback) = &self.playback
        {
            let texture = match (playback.frames.get(index), playback.end) {
                (Some(number), _) => self
                    .frames
                    .ready(&FrameKey::play(*number, playback.preview))
                    .cloned(),
                (None, End::Black) => {
                    let last = playback
                        .frames
                        .last()
                        .map(|n| FrameKey::play(*n, playback.preview));
                    return self.paint_black(ui, area, last, project);
                }
                // The newest live view frame, each time it is drawn (AT4).
                (None, End::Live | End::Nothing) => cameras.live_texture(&ctx).cloned(),
            };
            match texture {
                Some(texture) => self.paint_frame(ui, area, &texture, project),
                None => placeholder(
                    ui,
                    area,
                    &t!("anim-missing-frame"),
                    &t!("anim-missing-frame-detail"),
                ),
            }
            return;
        }

        if let Some(black) = self.black {
            return self.paint_black(ui, area, black.last, project);
        }

        if let Some(playback) = &self.playback {
            // Decoding before playback starts (AT6).
            let done = playback
                .frames
                .iter()
                .filter(|n| self.frames.is_done(&FrameKey::play(**n, playback.preview)))
                .count();
            let total = playback.frames.len();
            let rect = Rect::from_center_size(area.center(), Vec2::new(320.0, 60.0));
            ui.painter().rect_filled(rect, 0.0, theme::background());
            ui.put(
                rect.shrink(12.0),
                egui::ProgressBar::new(done as f32 / total.max(1) as f32).text(t!(
                    "anim-preparing",
                    done = done,
                    total = total
                )),
            );
            return;
        }

        match self.view {
            View::Live => self.live(ui, area, project, take, frames, cameras),
            View::Frame(index) => {
                let Some(&number) = frames.get(index) else {
                    return;
                };
                // The frame is shown as playback shows it, from the same
                // decoded frames, so stepping never swaps one preview for
                // another (AT9).
                let preview = self.preview();
                self.decode_around(project, take, frames, index, preview);
                let key = FrameKey::play(number, preview);
                match self.frames.slot(&key) {
                    Some(Slot::Ready(texture)) => {
                        let texture = texture.clone();
                        self.paint_frame(ui, area, &texture, project);
                        self.viewed = Some(key);
                    }
                    Some(Slot::Failed(e)) => {
                        placeholder(ui, area, &t!("anim-frame-unreadable", frame = index + 1), e)
                    }
                    Some(Slot::Loading) | None => {
                        // The frame shown before stays until this one is
                        // decoded, as a late frame does in playback.
                        match self.viewed.and_then(|k| self.frames.ready(&k)).cloned() {
                            Some(texture) => self.paint_frame(ui, area, &texture, project),
                            None => spinner(ui, area),
                        }
                    }
                }
                if index > 0 && frames[index - 1] == number {
                    tag(
                        ui.painter(),
                        area,
                        &t!("anim-tag-hold"),
                        Color32::from_black_alpha(200),
                    );
                }
            }
        }
    }

    /// Decodes the frame at `index` and the frames around it, nearest first,
    /// so stepping through the timeline keeps up (AT9). Frames decoded for
    /// earlier positions are freed once the view moves on.
    fn decode_around(
        &mut self,
        project: &Project,
        take: TakeId,
        frames: &[u32],
        index: usize,
        preview: Preview,
    ) {
        let wanted: Vec<u32> = around(index, frames.len()).map(|i| frames[i]).collect();
        for number in &wanted {
            self.frames.request(
                FrameKey::play(*number, preview),
                project.frame_path(take, *number, preview),
            );
        }
        if self.decoded_around == Some((index, preview)) {
            return;
        }
        self.decoded_around = Some((index, preview));
        let point = self.capture_point(frames.len());
        let onion = &frames[point.saturating_sub(self.onion_frames)..point];
        let keep: HashSet<FrameKey> = wanted
            .iter()
            .map(|n| FrameKey::play(*n, preview))
            .chain(onion.iter().map(|n| FrameKey::play(*n, Preview::Low)))
            .chain(self.viewed)
            .chain(self.black.and_then(|b| b.last))
            .collect();
        self.frames.retain_playback(&keep);
    }

    /// Draws a frame in `area` with the guides over it.
    fn paint_frame(
        &self,
        ui: &egui::Ui,
        area: Rect,
        texture: &egui::TextureHandle,
        project: &Project,
    ) {
        let (frame, uv) = self.place(area, texture, project);
        ui.painter().image(texture.id(), frame, uv, Color32::WHITE);
        self.paint_guides(ui.painter(), frame, uv, Some(texture.id()), project);
    }

    /// The black frame playback ends on, in the place of the frame `last`
    /// played before it (AT7).
    fn paint_black(&self, ui: &egui::Ui, area: Rect, last: Option<FrameKey>, project: &Project) {
        let (frame, uv) = match last.and_then(|key| self.frames.ready(&key)) {
            Some(texture) => self.place(area, texture, project),
            None => (area, super::full_uv()),
        };
        ui.painter().rect_filled(frame, 0.0, Color32::BLACK);
        self.paint_guides(ui.painter(), frame, uv, None, project);
    }

    /// The guides over an image drawn in `frame`, while they are on (AT20),
    /// with a place kept above them for the drawings, which are drawn over
    /// the part `uv` of the picture `texture` shown there (AT29).
    pub(super) fn paint_guides(
        &self,
        painter: &egui::Painter,
        frame: Rect,
        uv: Rect,
        texture: Option<egui::TextureId>,
        project: &Project,
    ) {
        guides::paint(painter, frame, &self.guides.current(project.guides()));
        let placement = super::drawing::Placement { frame, uv, texture };
        self.drawing.mark_placed(painter, placement);
    }

    /// Where an image goes in `area` and the part of it shown there:
    /// cropped to the aspect ratio guide while the guides are on and its
    /// bars are opaque (AT20).
    pub(super) fn place(
        &self,
        area: Rect,
        texture: &egui::TextureHandle,
        project: &Project,
    ) -> (Rect, Rect) {
        self.guides
            .current(project.guides())
            .place(area, texture.aspect_ratio())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_the_viewed_frame_first_then_its_neighbors() {
        let order: Vec<usize> = around(5, 100).take(5).collect();
        assert_eq!(order, vec![5, 6, 4, 7, 3]);
        assert_eq!(around(50, 100).count(), 2 * DECODE_AROUND + 1);
        // Clipped to the take.
        assert_eq!(around(0, 3).collect::<Vec<_>>(), vec![0, 1, 2]);
        assert_eq!(around(2, 3).collect::<Vec<_>>(), vec![2, 1, 0]);
    }
}
