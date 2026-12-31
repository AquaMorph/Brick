//! The Cinematography tab: live view, camera settings for the active shot,
//! test shots, and the scopes (W4).

mod compare;
mod controls;
mod exposure;
mod flicker;
mod monitor;
mod panel;
mod slider;
mod test_shots;

use compare::{Comparison, Mode};
use controls::{ImageGroup, ROW_HEIGHT, setting_line};
use exposure::{RULER_HEIGHT, direction};
pub(crate) use monitor::Monitor;
use monitor::{Effect, Pixels, Processor};

use std::ops::RangeInclusive;

use eframe::egui::{
    self, Align, Align2, Color32, FontId, Layout, Pos2, Rect, RichText, Sense, Stroke, Vec2,
};

use crate::animation::{Beside, Sidebar};
use crate::camera::{Cameras, Connection, Control, FocusDrive, OFF, ON, Orientation, Setting};
use crate::controls::{BUTTON_HEIGHT, Icon, ToolButton};
use crate::countdown::Countdown;
use crate::direct::{details_panel, dim, no_take, panel_frame, section_title};
use crate::guides::{self, Guides, GuidesControl};
use crate::images::{Image, Images};
use crate::keymap::{self, Command};
use crate::landing::{Landing, Picture};
use crate::scopes::{self, Scope, Scopes};
use crate::theme;
use brick_project::{Project, ShotId, ShotKey, TestShot};

/// Magnification steps for checking focus (CT3).
const ZOOM_LEVELS: [f32; 4] = [1.0, 2.0, 5.0, 10.0];
/// The zoom a double click jumps to.
const FOCUS_ZOOM: f32 = 5.0;
/// Size of a test shot in the strip along the bottom.
const THUMB_SIZE: Vec2 = Vec2::new(150.0, 100.0);
/// Height of the test shot strip, with its title and the scroll bar in its
/// own strip below the test shots.
const TEST_STRIP_HEIGHT: f32 = THUMB_SIZE.y + 58.0 + theme::SCROLL_BAR_SPACE;
/// Widths the camera controls panel can be dragged to, the narrowest being
/// the default (CT14).
pub const CONTROLS_WIDTHS: RangeInclusive<u16> = 300..=640;

/// What the viewer shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum View {
    #[default]
    Live,
    /// A test shot full size (CT6).
    Test(u32),
    /// A test shot beside live view (CT6).
    Compare(u32),
}

impl View {
    fn test(self) -> Option<u32> {
        match self {
            View::Live => None,
            View::Test(n) | View::Compare(n) => Some(n),
        }
    }
}

/// What the tab keeps in the application settings rather than the project
/// (P11).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Remembered {
    /// Monitoring aids and their visibility (CT18).
    pub monitor: Monitor,
    /// The scope shown (CT13).
    pub scope: Scope,
    /// Whether the scopes are collapsed and switched off (CT16).
    pub scopes_collapsed: bool,
    /// The height of the scopes' graph, within `SCOPE_HEIGHTS` (CT21).
    pub scopes_height: u16,
    /// The width of the camera controls panel, within `CONTROLS_WIDTHS`
    /// (CT14).
    pub controls_width: u16,
    /// Whether the notes are shown beside the viewer (DT16).
    pub notes_shown: bool,
}

impl Default for Remembered {
    fn default() -> Self {
        Self {
            monitor: Monitor::default(),
            scope: Scope::default(),
            scopes_collapsed: false,
            scopes_height: scopes::DEFAULT_SCOPE_HEIGHT,
            controls_width: *CONTROLS_WIDTHS.start(),
            notes_shown: false,
        }
    }
}

/// Requests from the tab that the app carries out.
pub enum Action {
    /// Take a test shot for the active shot (CT5).
    TestShot,
    Flicker,
    /// Use the camera with this id (C5).
    Connect(String),
    /// Change a camera setting of the active shot (CT7).
    Set(Setting, String),
    /// Make the settings a test shot was taken with the active shot's
    /// settings (CT11).
    UseTestSettings(u32),
    /// Change the project's composition guides (CT4).
    Guides(Guides),
    /// Move the lens's focus (C13).
    Focus(FocusDrive),
    /// Turn live view and captures the way the camera is mounted for the
    /// active shot (C19).
    Orientation(Orientation),
}

#[derive(Default)]
pub struct CinematographyTab {
    view: View,
    /// Preview slider changes immediately and save once on release.
    monitor_drag: Option<Monitor>,
    picking_color: bool,
    processors: [Processor; 2],
    compare: Comparison,
    flicker: flicker::Flicker,
    zoom: f32,
    /// The magnified point, from 0 to 1 across and down the image.
    focus: Pos2,
    /// The guides' toggle and menu. The guides themselves are the
    /// project's (CT4).
    guides: GuidesControl,
    images: Images,
    /// The test shot just taken, on its way to the strip (CT22).
    landing: Landing,
    /// The shot the test shots belong to, so the view resets when the active
    /// shot changes.
    shot: Option<ShotKey>,
    /// The exposure the EV readout compares against, in thirds of a stop.
    reference: Option<i32>,
    /// The shot and camera the reference was taken with.
    reference_for: Option<(ShotKey, String)>,
    /// The exposure setting held still while the other two trade (CT10).
    /// Nothing is locked by default.
    lock: Option<Setting>,
    drag: Option<Drag>,
    /// A setting slider being dragged, with the index of the choice under the
    /// pointer. The setting changes when it is released.
    slider: Option<(Setting, usize)>,
    /// The scopes of live view or the test shot shown (CT12, CT13).
    scopes: Scopes,
    /// The capture key was pressed this frame (CT15).
    capture_key: bool,
    /// Whether the shortcut that shows and hides the notes was pressed
    /// (DT16).
    notes_key: bool,
    /// The seconds a test shot waits, picked in Settings (F26).
    capture_delay: u8,
    /// A test shot waiting for its delay to run out (F26).
    countdown: Option<Countdown>,
    /// Whether live view previews the depth of field (CT17).
    depth_of_field: bool,
}

/// An exposure ruler being dragged (CT9, CT10).
#[derive(Clone, Copy)]
struct Drag {
    /// The ruler or link that owns the gesture until release.
    id: egui::Id,
    /// The previous pointer position, in screen points along the ruler.
    last_x: f32,
    setting: Setting,
    /// The setting that moves the other way to keep the exposure.
    partner: Option<Setting>,
    /// How much brighter the setting has been dragged, in points. The
    /// partner is that much darker.
    px: f32,
    /// How far it can go darker and brighter before it, or the partner,
    /// runs out of values, in points.
    reach: (f32, f32),
}

impl CinematographyTab {
    /// Reads the capture key before any widget can react to it, so it works
    /// without focusing a control (CT15). Nothing is read while a text field
    /// has focus, or while a menu is open so its own keys keep working.
    pub fn read_keys(&mut self, ctx: &egui::Context) {
        self.capture_key = false;
        self.notes_key = false;
        if ctx.text_edit_focused() || egui::Popup::is_any_open(ctx) {
            return;
        }
        let keymap = keymap::current(ctx);
        let found = ctx.input_mut(|input| {
            keymap.consume(input, |command, _| {
                command == Command::CaptureTestShot || command == Command::CinematographyNotes
            })
        });
        let pressed = |wanted| {
            found
                .iter()
                .any(|&(command, repeat)| command == wanted && !repeat)
        };
        self.capture_key = pressed(Command::CaptureTestShot);
        self.notes_key = pressed(Command::CinematographyNotes);
    }

    /// The seconds a test shot waits before it is taken (F26).
    pub fn set_capture_delay(&mut self, seconds: u8) {
        self.capture_delay = seconds;
    }

    /// Stops a test shot counting down, for example when another tab is
    /// shown (F26).
    pub fn cancel_countdown(&mut self) {
        self.countdown = None;
        self.stop_flicker();
    }

    /// Whether pictures are being taken one after another, or the delay
    /// before a test shot is about to run out, so nothing may light the set
    /// (CL3).
    pub fn about_to_capture(&self) -> bool {
        self.flicker.running() || self.countdown.is_some_and(|c| c.nearly_done())
    }

    /// Whether the delay before a test shot is running (F26).
    pub fn counting_down(&self) -> bool {
        self.countdown.is_some()
    }

    /// Whether the delay before a test shot has just run out, so it is taken
    /// (F26).
    pub fn countdown_done(&mut self, ctx: &egui::Context) -> bool {
        self.countdown.take_if(|c| c.done(ctx)).is_some()
    }

    pub fn stop_flicker(&mut self) {
        self.flicker.stop();
    }
    pub fn flicker_frame(&mut self, ctx: &egui::Context, jpeg: Vec<u8>) {
        self.flicker.frame(ctx, jpeg);
    }

    /// Whether live view is to preview the depth of field (CT17).
    pub fn depth_of_field_preview(&self) -> bool {
        self.depth_of_field
    }

    /// Shows a test shot that was just taken.
    pub fn show_test(&mut self, number: u32) {
        // Nothing moves over a comparison (CT22).
        if matches!(self.view, View::Compare(_)) {
            self.landing.clear();
        } else {
            self.landing.land(number);
        }
        self.view = View::Test(number);
    }

    /// Whether a test shot is on its way to the strip (CT22).
    #[cfg(test)]
    pub fn is_landing(&self) -> bool {
        self.landing.number().is_some()
    }

    /// Draws a copy of the test shot just taken on its way from the viewer,
    /// `area`, to the strip, over everything else in the tab, while the
    /// viewer shows that test shot and no capture is under way, which
    /// nothing may light (CT22, C18).
    fn paint_landing(
        &mut self,
        ui: &egui::Ui,
        area: Rect,
        project: &Project,
        shot: Option<ShotId>,
        cameras: &Cameras,
    ) {
        let mut landing = std::mem::take(&mut self.landing);
        let shown =
            landing.number().map(View::Test) == Some(self.view) && !cameras.is_blacked_out();
        landing.paint(ui, shown, |number, card| {
            let Some(shot) = shot else {
                return Picture::Failed;
            };
            let path = project.test_shot_path(shot, number);
            // The strip's own image has to be ready too, to take over from
            // it.
            match self.images.thumbnail(ui.ctx(), &path) {
                Image::Ready(_) => {}
                Image::Loading => return Picture::Loading,
                Image::Failed(_) => return Picture::Failed,
            }
            let (texture, aspect) = match self.images.full(ui.ctx(), &path) {
                Image::Ready(texture) => (texture.id(), texture.aspect_ratio()),
                Image::Loading => return Picture::Loading,
                Image::Failed(_) => return Picture::Failed,
            };
            let guides = self.guides.current(project.guides());
            let (frame, crop) = guides::place_guided(&guides, area, aspect);
            let whole = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
            Picture::Ready {
                texture,
                from: (frame, self.magnified(crop)),
                to: (fit(card, aspect), whole),
            }
        });
        self.landing = landing;
    }

    #[allow(clippy::too_many_arguments)]
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        project: &mut Project,
        cameras: &mut Cameras,
        beside: &mut Beside<'_>,
        remembered: &mut Remembered,
        errors: &mut Vec<String>,
        actions: &mut Vec<Action>,
    ) {
        if self.zoom < 1.0 {
            self.zoom = 1.0;
            self.focus = Pos2::new(0.5, 0.5);
        }
        let shot = project.active().map(brick_project::TakeId::shot_id);
        let key = shot
            .and_then(|id| project.shot(id))
            .map(brick_project::Shot::key);
        self.landing.drawn(ui.ctx());
        if key != self.shot {
            self.shot = key;
            self.landing.clear();
            self.compare = Comparison::default();
            self.flicker = Default::default();
            self.processors = Default::default();
            self.view = View::Live;
        }
        // Settings and test shots belong to the active take's shot (CT5,
        // CT7), so without one there is nothing to show.
        if key.is_none() {
            self.cancel_countdown();
            no_take(ui, t!("cine-no-take"));
            return;
        }
        // A copy, as the notes beside the controls change the project.
        let tests = shot
            .and_then(|id| project.shot(id))
            .map_or_else(Vec::new, |s| s.tests().to_vec());
        let tests = &tests[..];
        if self
            .view
            .test()
            .is_some_and(|n| !tests.iter().any(|t| t.number() == n))
        {
            self.view = View::Live;
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape))
            && !ui.ctx().egui_wants_keyboard_input()
            && !egui::Popup::is_any_open(ui.ctx())
        {
            self.view = View::Live;
        }

        if !cameras.is_connected() && self.flicker.running() {
            self.stop_flicker();
        }
        self.flicker.poll(ui.ctx());
        // The notes at the far right, past the camera controls, as on the
        // other tabs (DT16).
        if std::mem::take(&mut self.notes_key) {
            remembered.notes_shown = !remembered.notes_shown;
        }
        let mut side = if remembered.notes_shown {
            Sidebar::Notes
        } else {
            Sidebar::None
        };
        beside.show(ui, "cinematography_notes", project, 0, &mut side, errors);
        remembered.notes_shown = side == Sidebar::Notes;
        let scope = &mut remembered.scope;
        let collapsed = &mut remembered.scopes_collapsed;
        let height = &mut remembered.scopes_height;
        // The camera controls (CT14).
        details_panel(
            ui,
            "cinematography_controls",
            &mut remembered.controls_width,
            CONTROLS_WIDTHS,
            |ui| {
                // The test shot button is docked below the settings, so it is
                // in reach however far they scroll (CT5).
                self.capture_dock(ui, project, cameras, actions);
                // In a child of the room left, so settings a little too wide
                // cannot widen the panel beside the dock.
                let rest = ui.available_rect_before_wrap();
                let mut settings = ui.new_child(egui::UiBuilder::new().max_rect(rest));
                theme::scroll_panel(&mut settings, |ui| {
                    self.controls(ui, project, cameras, scope, collapsed, height, actions);
                });
                ui.allocate_rect(rest, Sense::hover());
            },
        );

        // The strip and the comparison menus share a thumbnail cache.
        let mut keep = std::collections::HashSet::new();
        egui::Panel::bottom("cinematography_tests")
            .resizable(false)
            .exact_size(TEST_STRIP_HEIGHT)
            .frame(panel_frame())
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(section_title(&t!("cine-test-shots")));
                    ui.label(dim(tests.len().to_string()).size(11.0));
                });
                self.test_strip(ui, project, shot, tests, &mut keep);
            });

        let viewer = egui::CentralPanel::no_frame()
            .frame(panel_frame())
            .show(ui, |ui| {
                let mut monitor = self.monitor_drag.take().unwrap_or(remembered.monitor);
                self.toolbar(ui, project, cameras, &mut monitor, actions);
                if monitor != remembered.monitor && ui.input(|i| i.pointer.primary_down()) {
                    self.monitor_drag = Some(monitor);
                } else {
                    remembered.monitor = monitor;
                }
                ui.add_space(6.0);
                if let View::Compare(ref mut a) = self.view {
                    let ctx = ui.ctx().clone();
                    self.compare.ui(ui, a, tests, |n| {
                        let path = project.test_shot_path(shot?, n);
                        keep.insert(path.clone());
                        let Image::Ready(texture) = self.images.thumbnail(&ctx, &path) else {
                            return None;
                        };
                        let size = fit(
                            Rect::from_min_size(Pos2::ZERO, Vec2::new(44.0, 28.0)),
                            texture.aspect_ratio(),
                        )
                        .size();
                        Some(egui::Image::new((texture.id(), size)))
                    });
                }
                let area = ui.available_rect_before_wrap();
                self.viewer(ui, project, shot, cameras, monitor);
                area
            })
            .inner;
        // Drawn last, over the edge of the strip it crosses (CT22).
        self.paint_landing(ui, viewer, project, shot, cameras);
        self.images.retain_thumbnails(&keep);
    }

    fn toolbar(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        cameras: &Cameras,
        monitor: &mut Monitor,
        actions: &mut Vec<Action>,
    ) {
        let compact = ui.available_width() < 750.0;
        ui.horizontal_wrapped(|ui| {
            // The same buttons as the guides' toggle, so the bar is one
            // height.
            let test = self.view.test();
            let live = ToolButton::text(t!("live-view")).toggle(self.view == View::Live);
            if ui.add(live).clicked() {
                self.view = View::Live;
            }
            let compare =
                ToolButton::text(t!("cine-compare")).toggle(matches!(self.view, View::Compare(_)));
            let compare = ui
                .add_enabled(test.is_some(), compare)
                .on_hover_text(t!("cine-compare-hint"))
                .on_disabled_hover_text(t!("cine-compare-disabled"));
            if compare.clicked()
                && let Some(n) = test
            {
                self.view = match self.view {
                    View::Compare(_) => View::Test(n),
                    _ => View::Compare(n),
                };
            }

            ui.separator();
            let zoom_label = |level: f32| {
                if level == 1.0 {
                    t!("zoom-fit")
                } else {
                    t!("cine-zoom-level", level = level)
                }
            };
            let mut zoom = self.zoom;
            if compact {
                egui::ComboBox::from_id_salt("cine-zoom")
                    .selected_text(zoom_label(zoom))
                    .width(62.0)
                    .show_ui(ui, |ui| {
                        for level in ZOOM_LEVELS {
                            ui.selectable_value(&mut zoom, level, zoom_label(level));
                        }
                    })
                    .response
                    .on_hover_text(t!("zoom"));
            } else {
                ui.label(dim(t!("zoom")));
                for level in ZOOM_LEVELS {
                    let button = ToolButton::text(zoom_label(level)).toggle(zoom == level);
                    if ui.add(button).clicked() {
                        zoom = level;
                    }
                }
            }
            if zoom != self.zoom {
                self.zoom = zoom;
                self.clamp_focus();
            }

            ui.separator();
            // CT17: live view at the aperture the picture is taken at.
            let usable = cameras.previews_depth_of_field();
            let preview =
                ToolButton::text(t!("cine-depth-of-field")).toggle(self.depth_of_field && usable);
            let preview = ui
                .add_enabled(usable, preview)
                .on_hover_text(t!("cine-depth-of-field-hint"))
                .on_disabled_hover_text(t!("camera-depth-of-field-unsupported"));
            if preview.clicked() {
                self.depth_of_field = !self.depth_of_field;
            }

            ui.separator();
            // The same toggle and menu as the Animation tab's (AT20).
            let saved = project.guides();
            let mut guides = saved;
            self.guides.ui(ui, &mut guides, t!("cine-guides-hint"));
            monitor.menu(ui, &mut self.picking_color);
            if guides != saved {
                actions.push(Action::Guides(guides));
            }
        });
    }

    fn viewer(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        shot: Option<ShotId>,
        cameras: &mut Cameras,
        monitor: Monitor,
    ) {
        let area = ui.available_rect_before_wrap();
        let response = ui.allocate_rect(area, Sense::click_and_drag());
        ui.painter().rect_filled(area, 0.0, theme::surface());

        let ctx = ui.ctx().clone();
        let comparing = matches!(self.view, View::Compare(_));
        if !comparing {
            self.processors[1] = Default::default();
        }
        let mode = if comparing {
            self.compare.mode
        } else {
            Mode::Side
        };
        let b = self.compare.other.map_or(Pane::Live, Pane::Test);
        let panes = match self.view {
            View::Live => vec![(0, area, Pane::Live)],
            View::Test(n) => vec![(0, area, Pane::Test(n))],
            View::Compare(n) => match mode {
                Mode::Side => {
                    let mut left = area;
                    left.max.x = area.center().x - 3.0;
                    let mut right = area;
                    right.min.x = area.center().x + 3.0;
                    ui.painter().rect_filled(
                        Rect::from_x_y_ranges(left.right()..=right.left(), area.y_range()),
                        0.0,
                        theme::background(),
                    );
                    vec![(0, left, Pane::Test(n)), (1, right, b)]
                }
                Mode::Flip if self.compare.show_b => vec![(1, area, b)],
                Mode::Flip => vec![(0, area, Pane::Test(n))],
                Mode::Wipe | Mode::Difference => vec![(0, area, Pane::Test(n)), (1, area, b)],
            },
        };
        let guides = self.guides.current(project.guides());
        let mut hovered_frame = None;
        let mut wipe_frame = None;
        for (index, rect, pane) in panes {
            let live = matches!(pane, Pane::Live);
            let black = live && cameras.is_blacked_out();
            let (mut texture, pixels) = match pane {
                Pane::Live => {
                    let Some(texture) = cameras.live_texture(&ctx).cloned() else {
                        live_placeholder(ui, rect, cameras.connection());
                        continue;
                    };
                    (texture, cameras.live_frame().cloned().map(Pixels::Live))
                }
                Pane::Test(n) => {
                    let Some(shot) = shot else { continue };
                    let images = if index == 0 {
                        &mut self.images
                    } else {
                        &mut self.compare.images
                    };
                    let path = project.test_shot_path(shot, n);
                    match images.full(&ctx, &path) {
                        Image::Ready(texture) => (
                            texture.clone(),
                            images.full_pixels.clone().map(Pixels::Test),
                        ),
                        Image::Failed(e) => {
                            placeholder(ui, rect, &t!("cine-test-unreadable", number = n), e);
                            if mode == Mode::Difference {
                                break;
                            }
                            continue;
                        }
                        Image::Loading => {
                            spinner(ui, rect);
                            if mode == Mode::Difference {
                                break;
                            }
                            continue;
                        }
                    }
                }
            };
            let effect = if mode == Mode::Difference {
                if index == 0 {
                    continue;
                }
                self.images.full_pixels.clone().map(Effect::Difference)
            } else {
                monitor.aids().map(Effect::Mark)
            };
            let mut mask = None;
            if !black && let (Some(pixels), Some(effect)) = (pixels, effect) {
                if let Some(processed) = self.processors[index].texture(&ctx, pixels, effect) {
                    if mode == Mode::Difference {
                        texture = processed;
                    } else {
                        mask = Some(processed);
                    }
                } else if mode == Mode::Difference {
                    spinner(ui, rect);
                    continue;
                }
            } else {
                self.processors[index] = Default::default();
            }
            let (mut frame, crop) = guides::place_guided(&guides, rect, texture.aspect_ratio());
            let mut painter = ui.painter_at(rect);
            if mode == Mode::Wipe {
                frame = *wipe_frame.get_or_insert(frame);
                if response.dragged()
                    && let Some(pos) = response.interact_pointer_pos()
                {
                    self.compare.split = ((pos.x - frame.left()) / frame.width()).clamp(0.0, 1.0);
                }

                let x = frame.left() + frame.width() * self.compare.split;
                let mut clip = frame;
                if index == 0 {
                    clip.max.x = x;
                } else {
                    clip.min.x = x;
                }
                painter = painter.with_clip_rect(clip);
            }
            self.paint(&painter, frame, &texture, crop);
            if let Some(mask) = mask {
                self.paint(&painter, frame, &mask, crop);
            }
            if !black {
                self.overlays(&painter, frame, &guides);
            }
            if live {
                theme::live_border(&painter, frame);
                if let Some(countdown) = &self.countdown {
                    countdown.paint(&painter, frame);
                }
            }
            if !matches!(mode, Mode::Difference | Mode::Wipe) {
                pane_label(ui.painter(), rect, pane, self.zoom);
            }
            if response.hover_pos().is_some_and(|p| frame.contains(p)) {
                hovered_frame = Some(frame);
            }
        }
        if let Some(frame) = wipe_frame {
            let x = frame.left() + frame.width() * self.compare.split;
            ui.painter()
                .vline(x, frame.y_range(), Stroke::new(2.0, Color32::WHITE));
            let handle =
                Rect::from_center_size(Pos2::new(x, frame.center().y), Vec2::new(28.0, 26.0));
            let painter = ui.painter_at(frame);
            painter.rect_filled(handle, 0.0, Color32::from_black_alpha(220));
            Icon::Wipe.paint(&painter, handle.shrink(4.0), theme::ON_IMAGE);
            response
                .clone()
                .on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
        }
        // Double click to magnify a point, drag to move around (CT3).
        if let Some(frame) = hovered_frame
            && response.double_clicked()
            && let Some(pos) = response.interact_pointer_pos()
        {
            if self.zoom == 1.0 {
                self.zoom = FOCUS_ZOOM;
                self.focus = ((pos - frame.min) / frame.size()).to_pos2();
            } else {
                self.zoom = 1.0;
            }
            self.clamp_focus();
        }
        if self.zoom > 1.0 && wipe_frame.is_none() {
            if response.dragged()
                && let Some(frame) = hovered_frame
            {
                self.focus -= response.drag_delta() / frame.size() / self.zoom;
                self.clamp_focus();
            }
            response.on_hover_cursor(egui::CursorIcon::Grab);
        }
    }

    /// Apply the same magnification and focus to both sides of a comparison.
    fn paint(
        &self,
        painter: &egui::Painter,
        frame: Rect,
        texture: &egui::TextureHandle,
        crop: Rect,
    ) {
        painter.image(texture.id(), frame, self.magnified(crop), Color32::WHITE);
    }

    /// The part of a picture shown while it is magnified, of the part `crop`
    /// shown when it is not (CT3).
    fn magnified(&self, crop: Rect) -> Rect {
        let zoomed = Rect::from_center_size(self.focus, Vec2::splat(1.0 / self.zoom));
        Rect::from_min_size(
            crop.min + zoomed.min.to_vec2() * crop.size(),
            zoomed.size() * crop.size(),
        )
    }

    /// Composition overlays (CT4). They describe the whole frame, so they are
    /// hidden while magnified.
    fn overlays(&self, painter: &egui::Painter, frame: Rect, guides: &Guides) {
        if self.zoom <= 1.0 {
            guides::paint(painter, frame, guides);
        }
    }

    /// The point autofocus focuses on, from 0 to 1 across and down live view
    /// `aspect` wide for its height: the middle of the magnified area, or of
    /// the picture when live view is not magnified (C13). The picture is the
    /// part the aspect ratio guide frames while its bars crop it (CT4).
    fn focus_point(&self, aspect: f32, saved: &Guides) -> (f32, f32) {
        let guides = self.guides.current(*saved);
        let (_, crop) = guides::place_guided(
            &guides,
            Rect::from_min_size(Pos2::ZERO, Vec2::splat(1.0)),
            aspect,
        );
        // Only live view, alone or beside a test shot, is magnified live.
        let magnified = self.zoom > 1.0 && self.visible_test().is_none();
        let shown = if magnified {
            self.focus
        } else {
            Pos2::new(0.5, 0.5)
        };
        let point = crop.min + shown.to_vec2() * crop.size();
        (point.x, point.y)
    }

    fn visible_test(&self) -> Option<u32> {
        match self.view {
            View::Live => None,
            View::Test(n) => Some(n),
            View::Compare(n) if self.compare.mode == Mode::Flip && !self.compare.show_b => Some(n),
            View::Compare(_) => self.compare.other,
        }
    }

    fn clamp_focus(&mut self) {
        let half = 0.5 / self.zoom;
        self.focus.x = self.focus.x.clamp(half, 1.0 - half);
        self.focus.y = self.focus.y.clamp(half, 1.0 - half);
    }
}

#[derive(Clone, Copy)]
enum Pane {
    Live,
    Test(u32),
}

/// The largest rect with `aspect` (width / height) centered in `rect`.
pub(crate) fn fit(rect: Rect, aspect: f32) -> Rect {
    let size = if rect.width() / rect.height() > aspect {
        Vec2::new(rect.height() * aspect, rect.height())
    } else {
        Vec2::new(rect.width(), rect.width() / aspect)
    };
    Rect::from_center_size(rect.center(), size)
}

/// Draws live view in `area` as a small monitor, framed in brick red (U6),
/// or why there is none.
pub(crate) fn live_monitor(
    painter: &egui::Painter,
    area: Rect,
    live: Option<&egui::TextureHandle>,
    cameras: &Cameras,
) {
    if let Some(texture) = live {
        let frame = fit(area, texture.aspect_ratio());
        let whole = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        painter.image(texture.id(), frame, whole, Color32::WHITE);
        theme::live_border(painter, frame);
        return;
    }
    let text = match cameras.connection() {
        Connection::None => t!("no-camera-connected"),
        Connection::Lost(info, _) => t!("cine-live-lost", name = info.name.as_str()),
        Connection::Connecting(_) | Connection::Connected(_) => t!("lighting-camera-starting"),
    };
    painter.text(
        area.center(),
        Align2::CENTER_CENTER,
        text,
        FontId::proportional(13.0),
        theme::text_dim(),
    );
}

/// Tags a pane with its test shot number and the magnification. Live view
/// is told apart by its border (U6), so it only gets a tag when magnified.
fn pane_label(painter: &egui::Painter, rect: Rect, pane: Pane, zoom: f32) {
    let mut parts = Vec::new();
    if let Pane::Test(n) = pane {
        parts.push(t!("cine-pane-test", number = n));
    }
    if zoom > 1.0 {
        parts.push(t!("cine-zoom-level", level = zoom));
    }
    if parts.is_empty() {
        return;
    }
    let text = parts.join("  ·  ");
    let galley = painter.layout_no_wrap(text, FontId::proportional(11.0), theme::ON_IMAGE);
    let tag = Rect::from_min_size(
        rect.min + Vec2::splat(8.0),
        galley.size() + Vec2::new(12.0, 6.0),
    );
    painter.rect_filled(tag, 0.0, Color32::from_black_alpha(200));
    painter.galley(tag.min + Vec2::new(6.0, 3.0), galley, theme::ON_IMAGE);
}

pub(crate) fn live_placeholder(ui: &mut egui::Ui, rect: Rect, connection: &Connection) {
    match connection {
        Connection::None => placeholder(
            ui,
            rect,
            &t!("no-camera-connected"),
            &t!("cine-live-no-camera-detail"),
        ),
        Connection::Connecting(_) | Connection::Connected(_) => spinner(ui, rect),
        Connection::Lost(info, reason) => placeholder(
            ui,
            rect,
            &t!("cine-live-lost", name = info.name.as_str()),
            &t!("cine-live-lost-detail", reason = reason.as_str()),
        ),
    }
}

pub(crate) fn placeholder(ui: &egui::Ui, rect: Rect, title: &str, detail: &str) {
    let painter = ui.painter_at(rect);
    painter.text(
        rect.center() - Vec2::Y * 12.0,
        Align2::CENTER_CENTER,
        title,
        FontId::proportional(17.0),
        theme::text(),
    );
    painter.text(
        rect.center() + Vec2::Y * 14.0,
        Align2::CENTER_CENTER,
        detail,
        FontId::proportional(13.0),
        theme::text_dim(),
    );
}

pub(crate) fn spinner(ui: &mut egui::Ui, rect: Rect) {
    let size = Vec2::splat(28.0);
    ui.put(
        Rect::from_center_size(rect.center(), size),
        egui::Spinner::new().size(28.0),
    );
}

#[cfg(test)]
mod tests;
