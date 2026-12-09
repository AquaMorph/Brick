//! The main window opens where it was last closed (U11).
//!
//! eframe saves the window's place and size, but only learns its place
//! before it was maximized or made full screen when it saves, every 30
//! seconds and on quit. A window moved to another monitor and maximized in
//! between would open on the monitor it was on before, so the program moves
//! that place to the monitor the window is on. eframe also makes the window
//! before the UI scale (U10) is applied, though it saves the size in points
//! of the UI scale, so the size is set again on the first frame.

use eframe::egui::{self, Pos2, Vec2};
use serde::{Deserialize, Serialize};

/// The key eframe saves the window under.
const KEY: &str = "window";

/// eframe's `WindowGeometry`, field for field.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Geometry {
    /// The top left of the window's frame in physical pixels.
    outer_position_pixels: Option<Pos2>,
    /// The monitor's scale without the UI scale.
    scale_factor: f32,
    /// The inner size in points of the UI scale.
    inner_size_points: Vec2,
}

/// eframe's `WindowSettings`, field for field.
#[derive(Debug, Serialize, Deserialize)]
struct Saved {
    /// The place and size when neither maximized nor full screen.
    normal_geometry: Geometry,
    fullscreen: bool,
    maximized: bool,
}

/// The size the window was last closed at, in points of the UI scale it had
/// then, unless it filled the screen, as eframe restores that size itself.
pub fn saved_size(storage: &dyn eframe::Storage) -> Option<Vec2> {
    let saved: Saved = eframe::get_value(storage, KEY)?;
    (!saved.fullscreen && !saved.maximized).then_some(saved.normal_geometry.inner_size_points)
}

/// Sets the window to `size`, in points of the UI scale, once the scale is
/// applied, as far as the monitor allows.
pub fn restore_size(ctx: &egui::Context, size: Vec2) {
    let monitor = ctx.input(|i| i.viewport().monitor_size);
    let size = monitor.map_or(size, |monitor| size.min(monitor));
    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
}

/// Moves the place eframe just saved for a maximized or full screen window
/// to the monitor it fills, unless it is on it already.
pub fn save(ctx: &egui::Context, storage: &mut dyn eframe::Storage) {
    let Some(mut saved) = eframe::get_value::<Saved>(storage, KEY) else {
        return;
    };
    if !saved.maximized && !saved.fullscreen {
        return;
    }
    let pixels_per_point = ctx.pixels_per_point();
    let (outer, scale_factor) = ctx.input(|i| {
        let viewport = i.viewport();
        (viewport.outer_rect, viewport.native_pixels_per_point)
    });
    let (Some(outer), Some(scale_factor)) = (outer, scale_factor) else {
        return;
    };
    let normal = &mut saved.normal_geometry;
    // The window's frame in physical pixels.
    let filled = outer * pixels_per_point;
    let on_monitor = normal.outer_position_pixels.is_some_and(|pixels| {
        if cfg!(target_os = "macos") {
            // A Mac places windows in points, and a pixel is a different
            // number of points on each monitor.
            (filled / scale_factor).contains(pixels / normal.scale_factor)
        } else {
            filled.contains(pixels)
        }
    });
    if on_monitor {
        return;
    }
    normal.outer_position_pixels = Some(filled.min);
    normal.scale_factor = scale_factor;
    eframe::set_value(storage, KEY, &saved);
}

/// Removes the place eframe saved, so the window opens at its default size
/// where the system puts it (F34).
pub fn forget(storage: &mut dyn eframe::Storage) {
    storage.remove_string(KEY);
}
