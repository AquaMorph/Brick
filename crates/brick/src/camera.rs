//! The cameras (C1), from `brick-camera` and `brick-camera-backends`, with
//! the live view of the one kept open drawn as a texture.

use std::ops::{Deref, DerefMut};
use std::sync::Arc;

use eframe::egui;

pub use brick_camera::*;
pub use brick_camera_backends::backends;
#[cfg(all(test, debug_assertions))]
pub use brick_camera_backends::simulated_backend;

/// The connected cameras and the one kept open, as
/// [`brick_camera::Cameras`] keeps them, with its live view as a texture.
pub struct Cameras {
    cameras: brick_camera::Cameras,
    live_texture: Option<egui::TextureHandle>,
    /// The black shown in live view's place while a capture runs, the size
    /// of live view (C18).
    black_texture: Option<egui::TextureHandle>,
}

impl Cameras {
    /// Starts looking for cameras. `preferred` is the last used camera, which
    /// is opened as soon as it is found (C5). Repaints `ctx` when something
    /// happened.
    pub fn new(ctx: &egui::Context, preferred: Option<String>) -> Self {
        Self::with_backends(ctx, preferred, backends())
    }

    /// [`Cameras::new`] with only the cameras `backends` find.
    pub fn with_backends(
        ctx: &egui::Context,
        preferred: Option<String>,
        backends: Vec<Box<dyn Backend>>,
    ) -> Self {
        let ctx = ctx.clone();
        let wake = Arc::new(move || ctx.request_repaint());
        Self {
            cameras: brick_camera::Cameras::new(wake, preferred, backends),
            live_texture: None,
            black_texture: None,
        }
    }

    /// The newest live view frame as a texture, or black the same size
    /// while a capture runs and live view is blacked out (C18). Live view
    /// keeps arriving meanwhile, so the newest frame shows once it is done.
    pub fn live_texture(&mut self, ctx: &egui::Context) -> Option<&egui::TextureHandle> {
        if let Some(frame) = self.cameras.new_live_frame() {
            let size = [frame.width as usize, frame.height as usize];
            let image = egui::ColorImage::from_rgba_unmultiplied(size, &frame.rgba);
            match &mut self.live_texture {
                Some(texture) => texture.set(image, egui::TextureOptions::LINEAR),
                None => {
                    self.live_texture =
                        Some(ctx.load_texture("live_view", image, egui::TextureOptions::LINEAR));
                }
            }
        } else if self.cameras.live_frame().is_none() {
            // The camera it was of is closed.
            self.live_texture = None;
            self.black_texture = None;
        }
        if !self.cameras.is_connected() {
            return None;
        }
        if !self.cameras.is_blacked_out() {
            return self.live_texture.as_ref();
        }
        let size = self.live_texture.as_ref()?.resolution();
        if self
            .black_texture
            .as_ref()
            .is_none_or(|t| t.resolution() != size)
        {
            let image = egui::ColorImage::filled(size, egui::Color32::BLACK);
            self.black_texture =
                Some(ctx.load_texture("live_view_black", image, egui::TextureOptions::LINEAR));
        }
        self.black_texture.as_ref()
    }
}

impl Deref for Cameras {
    type Target = brick_camera::Cameras;

    fn deref(&self) -> &brick_camera::Cameras {
        &self.cameras
    }
}

impl DerefMut for Cameras {
    fn deref_mut(&mut self) -> &mut brick_camera::Cameras {
        &mut self.cameras
    }
}

#[cfg(test)]
mod tests {
    use std::thread;
    use std::time::{Duration, Instant};

    use super::*;

    const ID: &str = "fake";

    /// A camera whose live view is always gray.
    struct Gray;

    impl Camera for Gray {
        fn controls(&self) -> Vec<Control> {
            Vec::new()
        }

        fn settings(&self) -> CameraSettings {
            CameraSettings::default()
        }

        fn set(&mut self, _: Setting, _: &str) -> Result<()> {
            Ok(())
        }

        fn set_live_view(&mut self, _: bool) -> Result<()> {
            Ok(())
        }

        fn live_view(&mut self) -> Result<Frame> {
            thread::sleep(Duration::from_millis(1));
            Ok(Frame {
                width: 4,
                height: 2,
                rgba: vec![128; 4 * 2 * 4],
            })
        }

        fn capture(&mut self) -> Result<Capture> {
            Err(Error::Failed("no film".into()))
        }
    }

    struct Port;

    impl Backend for Port {
        fn detect(&mut self) -> Vec<CameraInfo> {
            vec![CameraInfo {
                id: ID.into(),
                name: "Fake".into(),
            }]
        }

        fn open(&mut self, _: &str) -> Result<Box<dyn Camera>> {
            Ok(Box::new(Gray))
        }
    }

    /// C18: while a capture runs live view is black, the size live view
    /// is, unless Settings shows it as it is (F37).
    #[test]
    fn live_view_is_black_while_capturing() {
        let ctx = egui::Context::default();
        let mut cameras = Cameras::with_backends(&ctx, Some(ID.into()), vec![Box::new(Port)]);
        cameras.set_live_view(true);
        let deadline = Instant::now() + Duration::from_secs(5);
        let live = loop {
            cameras.poll();
            if let Some(texture) = cameras.live_texture(&ctx) {
                break texture.clone();
            }
            assert!(Instant::now() < deadline, "timed out");
            thread::sleep(Duration::from_millis(1));
        };

        // The capture runs until the cameras are next polled.
        assert!(cameras.capture(false));
        let black = cameras.live_texture(&ctx).unwrap().clone();
        assert_ne!(black.id(), live.id());
        assert_eq!(black.resolution(), live.resolution());

        cameras.set_black_while_capturing(false);
        assert_eq!(cameras.live_texture(&ctx).unwrap().id(), live.id());

        // A closed camera's live view is let go of.
        cameras.close_and_wait(Duration::from_secs(5));
        assert!(cameras.live_texture(&ctx).is_none());
        assert!(cameras.live_texture.is_none() && cameras.black_texture.is_none());
    }
}
