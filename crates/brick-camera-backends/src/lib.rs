//! The kinds of camera Brick drives (C1): Canon DSLRs through the EDSDK,
//! webcams through each platform's video API, and the simulated camera of
//! development builds (C9). Each is a [`Backend`] of `brick-camera`.

#[macro_use]
extern crate brick_i18n;

#[cfg(target_os = "macos")]
mod avfoundation;
mod canon;
#[cfg(target_os = "windows")]
mod mediafoundation;
#[cfg(debug_assertions)]
mod simulated;
#[cfg(test)]
mod speed;
// The simulated camera's crate is only used by development builds, which
// Cargo cannot make a dependency depend on.
#[cfg(not(debug_assertions))]
use brick_simulated as _;
#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
mod uvc;
#[cfg(target_os = "linux")]
mod v4l2;
#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
mod webcam;

// What the backends share, named from each as `super::`.
#[allow(unused_imports)]
use brick_camera::*;

/// Every backend compiled into this build.
// Each backend is compiled in conditionally, so a `vec![]` literal cannot list
// them.
#[allow(unused_mut, clippy::vec_init_then_push)]
pub fn backends() -> Vec<Box<dyn Backend>> {
    let mut backends: Vec<Box<dyn Backend>> = Vec::new();
    #[cfg(target_os = "linux")]
    backends.push(Box::new(v4l2::V4l2Backend));
    #[cfg(target_os = "macos")]
    backends.push(Box::new(avfoundation::AvFoundationBackend));
    #[cfg(target_os = "windows")]
    backends.push(Box::new(mediafoundation::MediaFoundationBackend));
    // R11: without the EDSDK, DSLR support is left out.
    if brick_edsdk::AVAILABLE {
        backends.push(Box::new(canon::CanonBackend));
    }
    #[cfg(debug_assertions)]
    backends.push(Box::new(simulated::SimulatedBackend::default()));
    backends
}

/// The simulated camera's backend alone (C9), for tests.
#[cfg(debug_assertions)]
pub fn simulated_backend() -> Box<dyn Backend> {
    Box::new(simulated::SimulatedBackend::default())
}

/// The simulated camera showing the same pictures every time, for
/// screenshots (B22, B32).
#[cfg(debug_assertions)]
pub fn staged_backend() -> Box<dyn Backend> {
    Box::new(simulated::SimulatedBackend { staged: true })
}
