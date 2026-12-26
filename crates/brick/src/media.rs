//! The active shot's sounds and reference video, with the video's pictures
//! as textures, shared by the Audio and Animation tabs (AU1-AU12).

use std::ops::{Deref, DerefMut};
use std::sync::Arc;
use std::time::Duration;

use eframe::egui;

use crate::reference_view::ReferenceView;
use brick_media::ShotMedia;
use brick_project::Project;

/// How often a reference video's progress is redrawn while it is read.
const PROGRESS_REDRAW: Duration = Duration::from_millis(100);

pub struct Media {
    shot: ShotMedia,
    view: ReferenceView,
}

impl Media {
    /// Redraws `ctx` when something finished in the background.
    pub fn new(ctx: &egui::Context) -> Self {
        let ctx = ctx.clone();
        Self {
            shot: ShotMedia::new(Arc::new(move || ctx.request_repaint())),
            view: ReferenceView::default(),
        }
    }

    /// Keeps up with the active shot, as [`ShotMedia::update`] does, and
    /// lets go of the pictures of a video it no longer has.
    pub fn update(
        &mut self,
        ctx: &egui::Context,
        project: &mut Project,
        errors: &mut Vec<String>,
    ) -> bool {
        let import_failed = self.shot.update(project, errors);
        self.view.follow(self.shot.ready_video());
        // The reading thread says only when it is done, so its progress
        // bar is redrawn as it goes.
        if self.shot.is_reading_video() {
            ctx.request_repaint_after(PROGRESS_REDRAW);
        }
        import_failed
    }

    /// The reference video's picture shown on the shot's frame at timeline
    /// position `index`, or `None` where the video does not run (AU10).
    pub fn picture(&mut self, ctx: &egui::Context, index: usize) -> Option<egui::TextureHandle> {
        let video = self.shot.ready_video()?;
        self.view.picture(ctx, video, self.shot.picture_at(index))
    }
}

impl Deref for Media {
    type Target = ShotMedia;

    fn deref(&self) -> &ShotMedia {
        &self.shot
    }
}

impl DerefMut for Media {
    fn deref_mut(&mut self) -> &mut ShotMedia {
        &mut self.shot
    }
}
