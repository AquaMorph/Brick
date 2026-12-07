//! Brick, a stop motion animation program.

// Release builds open no console window beside the program on Windows (B7).
// Development builds keep it to show what the program prints.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[macro_use]
mod i18n;

mod about;
mod animation;
mod app;
mod app_settings;
mod audio;
mod audio_tab;
mod awake;
mod camera;
mod cinematography;
mod controls;
mod countdown;
mod develop;
mod difference;
mod direct;
mod export;
mod file_menu;
mod frame_cache;
mod guides;
mod help;
mod icon;
mod images;
mod keymap;
mod lighting;
mod lockup;
mod markdown;
mod media;
mod picker;
mod project;
mod project_dialog;
mod project_settings;
mod raw;
mod reference;
mod scopes;
mod script;
mod script_view;
mod settings;
mod take_preview;
mod theme;
mod title_card;
mod track;
mod ui_scale;
#[cfg(test)]
mod ui_test;

use std::path::PathBuf;

use eframe::egui;

use project::{FrameRate, Project};

/// Minimum supported window size (U4).
pub const MIN_WINDOW_SIZE: egui::Vec2 = egui::vec2(1280.0, 720.0);

fn main() -> eframe::Result {
    // A copy of the program started only to develop a RAW file (EX10).
    develop::run_if_asked();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(t!("app-name"))
            // Names the desktop entry the Linux packages install, so the
            // desktop shows its name and icon for the window.
            .with_app_id("com.aquamorph.brick")
            // Shown by the taskbar or dock instead of egui's logo (U7).
            .with_icon(window_icon())
            .with_inner_size(MIN_WINDOW_SIZE)
            .with_min_inner_size(MIN_WINDOW_SIZE),
        ..Default::default()
    };

    eframe::run_native(
        "Brick",
        options,
        Box::new(|cc| {
            egui_extras::install_image_loaders(&cc.egui_ctx);
            markdown::install_fonts(&cc.egui_ctx);
            Ok(Box::new(app::BrickApp::new(&cc.egui_ctx, open_from_args())))
        }),
    )
}

/// The window's icon, which the build script draws (`build.rs`).
fn window_icon() -> egui::IconData {
    egui::IconData {
        width: icon::SIZE,
        height: icon::SIZE,
        rgba: include_bytes!(concat!(env!("OUT_DIR"), "/icon.rgba")).to_vec(),
    }
}

/// Opens the project folder given on the command line, creating a new
/// project there if it does not hold one yet.
fn open_from_args() -> Option<project::Result<Project>> {
    // Older macOS versions pass `-psn_<id>` to apps opened from the Finder.
    let root = std::env::args_os()
        .nth(1)
        .filter(|arg| !arg.to_string_lossy().starts_with("-psn_"))
        .map(PathBuf::from)?;
    if Project::exists(&root) {
        return Some(Project::open(&root));
    }
    let name = root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| t!("untitled-project"));
    Some(Project::create(&root, &name, FrameRate::default()))
}
