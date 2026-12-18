//! The cameras (C1), from `brick-camera` and `brick-camera-backends`, and
//! the one kept open, whose live view is drawn as a texture.

mod manager;

pub use brick_camera::*;
pub use brick_camera_backends::backends;
#[cfg(all(any(test, feature = "screenshots"), debug_assertions))]
pub use brick_camera_backends::simulated_backend;
pub use manager::{CameraEvent, Cameras, Connection};
