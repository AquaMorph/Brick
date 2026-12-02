//! The viewer: the frame playing, a captured frame, or live view (AT9, U6).

use eframe::egui::{self, Color32, FontId, Rect, Sense, Vec2};

use crate::camera::Cameras;
use crate::cinematography::{placeholder, spinner};
use crate::guides;
use crate::images::Image;
use crate::project::{Preview, Project, TakeId};
use crate::theme;

use super::frame_cache::FrameKey;
use super::playback::End;
use super::{AnimationTab, PANEL_MARGIN, View};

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
                    .ready(FrameKey::play(*number, playback.preview))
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
                Some(texture) => {
                    let (frame, uv) = self.place(area, &texture, project);
                    ui.painter().image(texture.id(), frame, uv, Color32::WHITE);
                    self.paint_guides(ui.painter(), frame, project);
                }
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
                .filter(|n| self.frames.is_done(FrameKey::play(**n, playback.preview)))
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
                let path = project.frame_path(take, number, Preview::High);
                match self.images.full(&ctx, &path) {
                    Image::Ready(texture) => {
                        let texture = texture.clone();
                        let (frame, uv) = self.place(area, &texture, project);
                        ui.painter().image(texture.id(), frame, uv, Color32::WHITE);
                        self.paint_guides(ui.painter(), frame, project);
                    }
                    Image::Failed(e) => {
                        placeholder(ui, area, &t!("anim-frame-unreadable", frame = index + 1), e)
                    }
                    Image::Loading => {
                        // The live view frame stands in until the full image
                        // is decoded.
                        let low = FrameKey::play(number, Preview::Low);
                        self.frames
                            .request(low, project.frame_path(take, number, Preview::Low));
                        match self.frames.ready(low) {
                            Some(texture) => {
                                let (frame, uv) = self.place(area, texture, project);
                                ui.painter().image(texture.id(), frame, uv, Color32::WHITE);
                                self.paint_guides(ui.painter(), frame, project);
                            }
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

    /// The black frame playback ends on, in the place of the frame `last`
    /// played before it (AT7).
    fn paint_black(&self, ui: &egui::Ui, area: Rect, last: Option<FrameKey>, project: &Project) {
        let frame = match last.and_then(|key| self.frames.ready(key)) {
            Some(texture) => self.place(area, texture, project).0,
            None => area,
        };
        ui.painter().rect_filled(frame, 0.0, Color32::BLACK);
        self.paint_guides(ui.painter(), frame, project);
    }

    /// The guides over an image drawn in `frame`, while they are on (AT20).
    pub(super) fn paint_guides(&self, painter: &egui::Painter, frame: Rect, project: &Project) {
        guides::paint(painter, frame, &self.guides.current(project.guides()));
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
