//! Brick, a stop motion animation program. The program is this library,
//! which `main.rs` runs, so its fuzz targets can reach its code (B12).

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
mod file_dialog;
mod file_menu;
mod frame_cache;
mod guides;
mod help;
mod icon;
mod images;
mod keymap;
mod lane_timeline;
mod lighting;
mod lockup;
mod logging;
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
mod sound_effects;
mod take_preview;
mod theme;
mod title_card;
mod track;
mod ui_scale;
#[cfg(any(test, feature = "screenshots"))]
// The screenshots (B22) click only by name.
#[cfg_attr(not(test), allow(dead_code))]
mod ui_test;
mod utc;
mod window;

#[cfg(feature = "fuzzing")]
pub mod fuzz;

// The screenshots of the website (B22), drawn with the simulated camera,
// which only development builds have (C9).
#[cfg(all(feature = "screenshots", debug_assertions))]
pub use app::{icons, screenshots};
#[cfg(all(feature = "screenshots", not(debug_assertions)))]
compile_error!("the screenshots need the simulated camera of development builds (C9)");

use std::path::PathBuf;

use eframe::{egui, egui_wgpu, wgpu};

use project::{FrameRate, Project};

/// Minimum supported window size (U4).
pub const MIN_WINDOW_SIZE: egui::Vec2 = egui::vec2(1280.0, 720.0);

/// The graphics API quickest to start on each platform (R14). Each takes
/// tens of milliseconds to start, Vulkan on Linux the longest, as it loads
/// every driver installed.
#[cfg(target_os = "windows")]
const QUICKEST: wgpu::Backends = wgpu::Backends::DX12;
#[cfg(target_os = "macos")]
const QUICKEST: wgpu::Backends = wgpu::Backends::METAL;
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
const QUICKEST: wgpu::Backends = wgpu::Backends::GL;

/// Runs the program.
pub fn main() -> eframe::Result {
    // A copy of the program started only to develop a RAW file (EX10).
    develop::run_if_asked();
    logging::start();
    // Only the quickest graphics API to start is tried, and the others only
    // if it cannot draw the window (R14), unless `WGPU_BACKEND` names some.
    if let Some(asked) = wgpu::Backends::from_env() {
        return run(asked);
    }
    match run(QUICKEST) {
        Err(eframe::Error::Wgpu(e)) => {
            logging::info(&format!("Falling back from {QUICKEST:?}: {e}"));
            run((wgpu::Backends::PRIMARY | wgpu::Backends::GL).difference(QUICKEST))
        }
        result => result,
    }
}

/// Runs the program in a window drawn with one of `backends`.
fn run(backends: wgpu::Backends) -> eframe::Result {
    let mut setup = egui_wgpu::WgpuSetupCreateNew::without_display_handle();
    setup.instance_descriptor.backends = backends;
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
        wgpu_options: egui_wgpu::WgpuConfiguration {
            wgpu_setup: setup.into(),
            ..Default::default()
        },
        ..Default::default()
    };

    eframe::run_native(
        "Brick",
        options,
        Box::new(|cc| {
            install(&cc.egui_ctx);
            let mut app = app::BrickApp::new(&cc.egui_ctx, open_from_args());
            app.restore_window_size(cc.storage.and_then(window::saved_size));
            Ok(Box::new(app))
        }),
    )
}

/// Readies `ctx` for the program to be made with it: what loads images and
/// the fonts.
fn install(ctx: &egui::Context) {
    egui_extras::install_image_loaders(ctx);
    markdown::install_fonts(ctx);
}

/// The window's icon, which the build script draws (`build.rs`).
fn window_icon() -> egui::IconData {
    let size = if cfg!(target_os = "macos") {
        icon::MACOS_SIZE
    } else {
        icon::SIZE
    };
    egui::IconData {
        width: size,
        height: size,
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
