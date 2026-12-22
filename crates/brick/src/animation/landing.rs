//! A captured frame going from the viewer to its card in the timeline
//! (AT49).

use eframe::egui::{self, Rect};

use crate::camera::Cameras;
use crate::landing::Picture;
use brick_project::{Preview, Project, TakeId};

use super::frame_cache::{FrameKey, Slot};
use super::timeline::cropped;
use super::{AnimationTab, View};

impl AnimationTab {
    /// Whether a frame is on its way to its card (AT49).
    #[cfg(test)]
    pub fn is_landing(&self) -> bool {
        self.landing.number().is_some()
    }

    /// The image to keep decoded for the frame on its way.
    pub(super) fn landing_key(&self) -> Option<FrameKey> {
        let number = self.landing.number()?;
        Some(FrameKey::play(number, Preview::Low))
    }

    /// Draws the frame on its way from the viewer, `area`, to its card, over
    /// everything else in the tab. It gives way to anything else the viewer
    /// shows, and to live view gone black for a capture, which nothing may
    /// light (C18).
    pub(super) fn paint_landing(
        &mut self,
        ui: &egui::Ui,
        area: Rect,
        project: &Project,
        take: TakeId,
        cameras: &Cameras,
    ) {
        let shown = self.view == View::Live
            && self.playback.is_none()
            && self.black.is_none()
            && !cameras.is_blacked_out();
        let mut landing = std::mem::take(&mut self.landing);
        landing.paint(ui, shown, |number, card| {
            let key = FrameKey::play(number, Preview::Low);
            let path = project.frame_path(take, number, Preview::Low);
            self.frames.request(key, path, 0);
            // The card's own image has to be ready too, to take over from it.
            let thumb = FrameKey::thumb(number);
            match (self.frames.slot(&key), self.frames.slot(&thumb)) {
                (Some(Slot::Failed(_)), _) | (_, Some(Slot::Failed(_))) => Picture::Failed,
                (Some(Slot::Ready(texture)), Some(Slot::Ready(_))) => Picture::Ready {
                    texture: texture.id(),
                    from: self.place(area, texture, project),
                    to: cropped(card, texture.aspect_ratio()),
                },
                _ => Picture::Loading,
            }
        });
        self.landing = landing;
    }
}
