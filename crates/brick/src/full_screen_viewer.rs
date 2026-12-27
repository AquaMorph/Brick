//! The viewer filling a monitor of its own, picked from View > Full Screen
//! Viewer (U15).

use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, Event, Sense};
use winit::window::Window;

use crate::animation::AnimationTab;
use crate::camera::Cameras;
use crate::cinematography::live_placeholder;
use crate::guides;
use crate::theme;
use brick_project::Project;

/// How often the connected monitors are looked at again.
const LOOK_EVERY: Duration = Duration::from_secs(1);

/// A monitor connected to the computer.
#[derive(Debug, Clone, PartialEq)]
struct Monitor {
    /// Its place in winit's list of monitors.
    index: usize,
    /// What the system calls it, which it is remembered by.
    name: String,
    /// Its size in physical pixels.
    pixels: [u32; 2],
    /// Its top left and size in points, before the UI scale.
    place: egui::Rect,
    /// Whether the main window is on it.
    main: bool,
}

/// An entry of View > Full Screen Viewer (U15).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    /// The monitor it picks, or `None` for Off.
    pub monitor: Option<String>,
    pub label: String,
    pub checked: bool,
    pub enabled: bool,
}

/// The connected monitors, and the window that fills the one picked.
#[derive(Default)]
pub struct FullScreenViewer {
    monitors: Vec<Monitor>,
    looked: Option<Instant>,
    /// Whether the window was shown last frame.
    open: bool,
    /// Whether the menu bar and Dock were asked to hide, as the window is
    /// laid over the monitor they are on.
    bars_hidden: bool,
    /// The keys pressed and let go in the window, for the main window.
    keys: Vec<Event>,
}

impl FullScreenViewer {
    /// Looks for the monitors connected, now and then. `window` is the main
    /// window.
    pub fn look(&mut self, window: &Window) {
        if self.looked.is_some_and(|at| at.elapsed() < LOOK_EVERY) {
            return;
        }
        self.looked = Some(Instant::now());
        let main = window.current_monitor();
        self.monitors = window
            .available_monitors()
            .enumerate()
            .map(|(index, monitor)| {
                let size = monitor.size();
                let position = monitor.position();
                let scale = monitor.scale_factor() as f32;
                Monitor {
                    index,
                    name: name(&monitor, index),
                    pixels: [size.width, size.height],
                    place: egui::Rect::from_min_size(
                        egui::pos2(position.x as f32, position.y as f32) / scale,
                        egui::vec2(size.width as f32, size.height as f32) / scale,
                    ),
                    main: main.as_ref() == Some(&monitor),
                }
            })
            .collect();
    }

    /// The entries of the menu, with `picked` checked. The monitor the main
    /// window is on is left out, as the viewer would cover it.
    pub fn choices(&self, picked: Option<&str>) -> Vec<Choice> {
        let mut choices = vec![Choice {
            monitor: None,
            label: t!("menu-viewer-off"),
            checked: picked.is_none(),
            enabled: true,
        }];
        let mut listed = false;
        for monitor in &self.monitors {
            let checked = picked == Some(monitor.name.as_str());
            if monitor.main && !checked {
                continue;
            }
            listed |= checked;
            let [width, height] = monitor.pixels;
            choices.push(Choice {
                monitor: Some(monitor.name.clone()),
                label: t!(
                    "menu-viewer-monitor",
                    name = monitor.name.as_str(),
                    width = width.to_string(),
                    height = height.to_string()
                ),
                checked,
                enabled: true,
            });
        }
        // The one picked is shown while it is not connected.
        if let Some(name) = picked.filter(|_| !listed) {
            choices.push(Choice {
                monitor: Some(name.to_owned()),
                label: t!("menu-viewer-disconnected", name = name),
                checked: true,
                enabled: false,
            });
        }
        if choices.len() == 1 {
            choices.push(Choice {
                monitor: None,
                label: t!("menu-viewer-no-monitor"),
                checked: false,
                enabled: false,
            });
        }
        choices
    }

    /// The monitor to fill: the one `picked`, while it is connected. The
    /// window never opens over the main window, but stays when the main
    /// window is moved under it.
    fn target(&self, picked: Option<&str>) -> Option<&Monitor> {
        let picked = picked?;
        self.monitors
            .iter()
            .find(|m| m.name == picked)
            .filter(|m| !m.main || self.open)
    }

    /// Whether the viewer fills a monitor, given the one `picked`.
    pub fn is_shown(&self, picked: Option<&str>) -> bool {
        self.target(picked).is_some()
    }

    /// Fills the monitor `picked` with what `contents` draws. Returns false
    /// once the user closes the window.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        picked: Option<&str>,
        mut contents: impl FnMut(&mut egui::Ui),
    ) -> bool {
        let Some(monitor) = self.target(picked).cloned() else {
            self.close();
            if picked.is_some() {
                // Nothing says when a monitor is plugged in.
                ctx.request_repaint_after(LOOK_EVERY);
            }
            return true;
        };
        let builder = egui::ViewportBuilder::default()
            .with_title(t!("viewer-window-title"))
            .with_decorations(false)
            // The keyboard stays with the main window.
            .with_active(false);
        let full_screen = can_go_full_screen();
        // The first monitor has them, at the origin.
        self.hide_bars(!full_screen && monitor.place.min == egui::Pos2::ZERO);
        let builder = if full_screen {
            builder.with_monitor(monitor.index)
        } else {
            let zoom = ctx.zoom_factor();
            builder
                .with_position(monitor.place.min / zoom)
                .with_inner_size(monitor.place.size() / zoom)
        };
        // Another monitor gets another window, as some systems do not move
        // one that is full screen.
        let id = egui::ViewportId::from_hash_of(("brick_full_screen_viewer", &monitor.name));
        self.open = true;
        let (closed, keys) = ctx.show_viewport_immediate(id, builder, |ui, class| {
            egui::CentralPanel::no_frame().show(ui, &mut contents);
            // Drawn within the main window, which reads its own keys, where
            // there are no other windows.
            if class == egui::ViewportClass::EmbeddedWindow {
                return (false, Vec::new());
            }
            ui.input(|i| {
                let keys = i.events.iter().filter(|e| matches!(e, Event::Key { .. }));
                (i.viewport().close_requested(), keys.cloned().collect())
            })
        });
        if !keys.is_empty() {
            self.keys.extend(keys);
            ctx.request_repaint();
        }
        !closed
    }

    /// Notes that the window is no longer shown.
    pub fn close(&mut self) {
        self.open = false;
        self.hide_bars(false);
    }

    /// Hides the menu bar and Dock of macOS until the pointer is where they
    /// are, or shows them again.
    fn hide_bars(&mut self, hidden: bool) {
        if self.bars_hidden == hidden {
            return;
        }
        self.bars_hidden = hidden;
        #[cfg(target_os = "macos")]
        if let Some(main_thread) = objc2::MainThreadMarker::new() {
            use objc2_app_kit::{NSApplication, NSApplicationPresentationOptions as Options};
            let options = if hidden {
                Options::AutoHideMenuBar | Options::AutoHideDock
            } else {
                Options::Default
            };
            NSApplication::sharedApplication(main_thread).setPresentationOptions(options);
        }
    }

    /// The keys pressed in the window since last asked, so the program's
    /// shortcuts work whichever of its windows the system gives the
    /// keyboard to.
    pub fn take_keys(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.keys)
    }
}

/// Draws the Animation tab's viewer in `ui` while that tab is given and
/// has a take, and otherwise live view with the project's guides, all of it
/// surrounded by black, so nothing but the picture lights the set.
pub fn contents(
    ui: &mut egui::Ui,
    project: &Project,
    animation: Option<&mut AnimationTab>,
    cameras: &mut Cameras,
) {
    let area = ui.available_rect_before_wrap();
    ui.allocate_rect(area, Sense::hover());
    // Filled once it is known whether there is a picture or a message,
    // whose text is in the theme's colors.
    let under = ui.painter().add(egui::Shape::Noop);
    let drawn = animation.and_then(|tab| tab.full_screen(ui, area, project, cameras));
    let picture = drawn.unwrap_or_else(|| live(ui, area, project, cameras));
    let fill = if picture {
        Color32::BLACK
    } else {
        theme::surface()
    };
    ui.painter()
        .set(under, egui::Shape::rect_filled(area, 0.0, fill));
}

/// Draws live view in `area`, or why there is none. Returns whether there
/// is one.
fn live(ui: &mut egui::Ui, area: egui::Rect, project: &Project, cameras: &mut Cameras) -> bool {
    let ctx = ui.ctx().clone();
    let Some(texture) = cameras.live_texture(&ctx).cloned() else {
        live_placeholder(ui, area, cameras.connection());
        return false;
    };
    let shown = project.guides();
    let (frame, uv) = guides::place_guided(&shown, area, texture.aspect_ratio());
    let painter = ui.painter();
    painter.image(texture.id(), frame, uv, Color32::WHITE);
    // Nothing is drawn over live view gone black for a capture (C18).
    if !cameras.is_blacked_out() {
        guides::paint(painter, frame, &shown);
    }
    theme::live_border(painter, frame);
    true
}

/// Whether a window can go full screen on one monitor and leave the others
/// as they are. A Mac set not to give each display its own Spaces blacks
/// out the others, so there the window is laid over the monitor instead.
fn can_go_full_screen() -> bool {
    #[cfg(target_os = "macos")]
    return objc2::MainThreadMarker::new()
        .is_none_or(objc2_app_kit::NSScreen::screensHaveSeparateSpaces);
    #[cfg(not(target_os = "macos"))]
    true
}

/// What the system calls `monitor`.
fn name(monitor: &winit::monitor::MonitorHandle, index: usize) -> String {
    #[cfg(target_os = "macos")]
    if let Some(name) = screen_name(monitor) {
        return name;
    }
    match monitor.name() {
        // Windows names them as devices, such as `\\.\DISPLAY1`.
        Some(name) => name.trim_start_matches(r"\\.\").to_owned(),
        None => t!("viewer-monitor-number", number = index + 1),
    }
}

/// The name macOS shows for `monitor`, as winit only gives its model
/// number. Monitors of the same model are numbered.
#[cfg(target_os = "macos")]
fn screen_name(monitor: &winit::monitor::MonitorHandle) -> Option<String> {
    use objc2_foundation::{NSNumber, ns_string};
    use winit::platform::macos::MonitorHandleExtMacOS as _;
    let screens = objc2_app_kit::NSScreen::screens(objc2::MainThreadMarker::new()?);
    let screen = screens.iter().find(|screen| {
        screen
            .deviceDescription()
            .objectForKey(ns_string!("NSScreenNumber"))
            .and_then(|id| id.downcast::<NSNumber>().ok())
            .is_some_and(|id| id.as_u32() == monitor.native_id())
    })?;
    Some(screen.localizedName().to_string())
}

#[cfg(test)]
impl FullScreenViewer {
    /// The monitors `names`, the main window on the first, never looked for
    /// again.
    pub fn with_monitors(names: &[&str]) -> Self {
        let monitors = names.iter().enumerate().map(|(index, name)| Monitor {
            index,
            name: (*name).to_owned(),
            pixels: [1920, 1080],
            place: egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920.0, 1080.0)),
            main: index == 0,
        });
        Self {
            monitors: monitors.collect(),
            ..Self::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(viewer: &FullScreenViewer, picked: Option<&str>) -> Vec<(String, bool, bool)> {
        viewer
            .choices(picked)
            .into_iter()
            .map(|c| (c.label, c.checked, c.enabled))
            .collect()
    }

    #[test]
    fn lists_the_monitors_the_main_window_is_not_on() {
        let viewer = FullScreenViewer::with_monitors(&["Desk", "Set"]);
        let set = "Set  —  1920 × 1080".to_owned();
        assert_eq!(
            labels(&viewer, None),
            [("Off".into(), true, true), (set.clone(), false, true)]
        );
        assert_eq!(
            labels(&viewer, Some("Set")),
            [("Off".into(), false, true), (set.clone(), true, true)]
        );
        // One picked and unplugged stays checked, and cannot be picked.
        assert_eq!(
            labels(&viewer, Some("Gone")),
            [
                ("Off".into(), false, true),
                (set, false, true),
                ("Gone  —  Not Connected".into(), true, false)
            ]
        );
        let alone = FullScreenViewer::with_monitors(&["Desk"]);
        assert_eq!(
            labels(&alone, None),
            [
                ("Off".into(), true, true),
                ("No Other Monitor".into(), false, false)
            ]
        );
    }

    #[test]
    fn never_opens_over_the_main_window() {
        let mut viewer = FullScreenViewer::with_monitors(&["Desk", "Set"]);
        assert!(!viewer.is_shown(None));
        assert!(!viewer.is_shown(Some("Desk")));
        assert!(!viewer.is_shown(Some("Gone")));
        assert!(viewer.is_shown(Some("Set")));
        // It stays when the main window is moved under it.
        viewer.open = true;
        assert!(viewer.is_shown(Some("Desk")));
    }
}
