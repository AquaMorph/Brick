//! The Cinematography tab: live view, camera settings for the active shot,
//! test shots, and the scopes (W4, CT1-CT21).

mod compare;
mod flicker;
mod monitor;
mod panel;
use compare::{Comparison, Mode};
pub(crate) use monitor::Monitor;
use monitor::{Effect, Pixels, Processor};
use std::ops::RangeInclusive;

use eframe::egui::{
    self, Align, Align2, Color32, FontId, Layout, Pos2, Rect, RichText, Sense, Stroke, Vec2,
};

use crate::camera::exposure::{Change, Scale, Triangle, format_stops, partner, thirds};
use crate::camera::{
    CameraInfo, CameraSettings, Cameras, Connection, Control, FocusDrive, FocusStep, OFF, ON,
    Orientation, Setting, kelvin, kelvin_label,
};
use crate::controls::{BUTTON_HEIGHT, ICON_BUTTON_WIDTH, Icon, ToolButton};
use crate::countdown::{self, Countdown};
use crate::direct::{dim, panel_frame, section_title};
use crate::guides::{self, Guides, GuidesControl};
use crate::images::{Image, Images};
use crate::keymap::{self, Command};
use crate::project::{Project, ShotId, ShotKey, TestShot};
use crate::scopes::{self, Scope, Scopes};
use crate::theme;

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
/// Width of a third of a stop on the exposure rulers.
const THIRD_WIDTH: f32 = 16.0;
const RULER_HEIGHT: f32 = 42.0;
/// Height of the gap between rulers that trades the two (CT10).
const PAIR_HEIGHT: f32 = 24.0;
/// Width of the lock beside each exposure ruler.
const LOCK_WIDTH: f32 = 22.0;
/// The color temperature picked when a DSLR's white balance is switched to
/// Color temperature, where the camera offers it (C12).
const PICKED_KELVIN: u32 = 5600;
/// The share of the panel a camera setting's value takes, so the lists of
/// every setting line up down the panel.
const VALUE_SHARE: f32 = 0.5;
/// The narrowest a camera setting's value column gets.
const VALUE_MIN_WIDTH: f32 = 142.0;
/// Two rails, each at least 197 points wide, with a gutter between them.
const PAIRED_WIDTH: f32 = 420.0;
const GUTTER: f32 = 26.0;
/// The height of a row of camera settings, the height of a list in it.
const ROW_HEIGHT: f32 = 24.0;
/// Slider height controls the diameter of egui's round handle.
const SLIDER_HEIGHT: f32 = 16.0;
/// Thickness of both solid and color temperature rails.
const RAIL_HEIGHT: f32 = 3.0;
/// Width of the outline around a color temperature rail.
const RAIL_OUTLINE_WIDTH: f32 = 1.0;
/// Distance the default tick extends above and below the rail center.
const TICK_RADIUS: f32 = 5.0;
/// egui places a circular handle one radius inside the slider bounds.
const HANDLE_RADIUS_SHARE: f32 = 1.0 / 2.5;
/// Blend a little text color into the border so neutral rails stay visible.
const RAIL_CONTRAST: f32 = 0.12;
/// Stroke widths of the default tick and its outline over the Kelvin gradient.
const TICK_WIDTH: f32 = 1.5;
const TICK_OUTLINE_WIDTH: f32 = 3.0;
/// The width of the autofocus button, as wide as the transport bar's play
/// button, so it stands out in the middle of the focus steps.
const AUTOFOCUS_WIDTH: f32 = 40.0;
/// The space between the focus steps and the labels beside them.
const LABEL_GAP: f32 = 8.0;
/// The lens focus steps from the largest nearer to the largest farther,
/// with autofocus between them (C13).
const FOCUS_STEPS: [FocusStep; 3] = [FocusStep::Large, FocusStep::Medium, FocusStep::Small];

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
}

impl Default for Remembered {
    fn default() -> Self {
        Self {
            monitor: Monitor::default(),
            scope: Scope::default(),
            scopes_collapsed: false,
            scopes_height: scopes::DEFAULT_SCOPE_HEIGHT,
            controls_width: *CONTROLS_WIDTHS.start(),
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
        if ctx.text_edit_focused() || egui::Popup::is_any_open(ctx) {
            return;
        }
        let keymap = keymap::current(ctx);
        let found = ctx.input_mut(|input| {
            keymap.consume(input, |command, _| command == Command::CaptureTestShot)
        });
        self.capture_key = found.iter().any(|(_, repeat)| !repeat);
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
        self.view = View::Test(number);
    }

    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        cameras: &mut Cameras,
        remembered: &mut Remembered,
        actions: &mut Vec<Action>,
    ) {
        if self.zoom < 1.0 {
            self.zoom = 1.0;
            self.focus = Pos2::new(0.5, 0.5);
        }
        let shot = project.active().map(|take| take.shot_id());
        let key = shot.and_then(|id| project.shot(id)).map(|s| s.key());
        if key != self.shot {
            self.shot = key;
            self.compare = Comparison::default();
            self.flicker = Default::default();
            self.processors = Default::default();
            self.view = View::Live;
        }
        let tests = shot
            .and_then(|id| project.shot(id))
            .map_or(&[][..], |s| s.tests());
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
        let scope = &mut remembered.scope;
        let collapsed = &mut remembered.scopes_collapsed;
        let height = &mut remembered.scopes_height;
        controls_panel(ui, &mut remembered.controls_width, |ui| {
            // A solid bar in a strip of its own, so it never covers the
            // controls it scrolls. The controls keep the theme's own widget
            // colors, which the bar's colors would otherwise replace.
            let visuals = ui.visuals().clone();
            theme::scroll_bars(ui);
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    *ui.visuals_mut() = visuals;
                    self.controls(ui, project, cameras, scope, collapsed, height, actions)
                });
        });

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

        egui::CentralPanel::no_frame()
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
                self.viewer(ui, project, shot, cameras, monitor);
            });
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
            let live = ToolButton::text(t!("cine-live-view")).toggle(self.view == View::Live);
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
                    t!("cine-zoom-fit")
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
                    .on_hover_text(t!("cine-zoom"));
            } else {
                ui.label(dim(t!("cine-zoom")));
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
                .on_disabled_hover_text(t!("cine-depth-of-field-disabled"));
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
            let (mut frame, crop) = guides.place(rect, texture.aspect_ratio());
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
                    clip.max.x = x
                } else {
                    clip.min.x = x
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
        let half = 0.5 / self.zoom;
        let zoomed = Rect::from_center_size(self.focus, Vec2::splat(half * 2.0));
        let uv = Rect::from_min_size(
            crop.min + zoomed.min.to_vec2() * crop.size(),
            zoomed.size() * crop.size(),
        );
        painter.image(texture.id(), frame, uv, Color32::WHITE);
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
        let (_, crop) = guides.place(Rect::from_min_size(Pos2::ZERO, Vec2::splat(1.0)), aspect);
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

    /// The active shot's test shots, oldest first (CT5, CT6).
    fn test_strip(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        shot: Option<ShotId>,
        tests: &[TestShot],
        keep: &mut std::collections::HashSet<std::path::PathBuf>,
    ) {
        ui.add_space(6.0);
        let Some(shot) = shot else {
            ui.allocate_ui(Vec2::new(ui.available_width(), THUMB_SIZE.y), |ui| {
                ui.label(dim(t!("cine-test-shots-no-take")));
            });
            return;
        };
        if tests.is_empty() {
            ui.allocate_ui(Vec2::new(ui.available_width(), THUMB_SIZE.y), |ui| {
                ui.label(dim(t!("cine-test-shots-none")));
            });
            return;
        }
        let ctx = ui.ctx().clone();
        // A solid bar in a strip of its own below the test shots, so it never
        // covers them. The thumbnails keep the theme's own widget colors,
        // which the bar's colors would otherwise replace.
        let visuals = ui.visuals().clone();
        theme::scroll_bars(ui);
        egui::ScrollArea::horizontal()
            .stick_to_right(true)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                *ui.visuals_mut() = visuals;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let mut visible: Option<std::ops::RangeInclusive<usize>> = None;
                    for (index, test) in tests.iter().enumerate() {
                        let number = test.number();
                        let (rect, response) = ui.allocate_exact_size(THUMB_SIZE, Sense::click());
                        if !ui.is_rect_visible(rect) {
                            continue;
                        }
                        visible = Some(visible.map_or(index..=index, |v| *v.start()..=index));
                        let painter = ui.painter_at(rect);
                        painter.rect_filled(rect, 0.0, theme::background());
                        let path = project.test_shot_path(shot, number);
                        match self.images.thumbnail(&ctx, &path) {
                            Image::Ready(texture) => {
                                let frame = fit(rect, texture.aspect_ratio());
                                let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
                                painter.image(texture.id(), frame, uv, Color32::WHITE);
                            }
                            Image::Loading => {
                                painter.text(
                                    rect.center(),
                                    Align2::CENTER_CENTER,
                                    t!("loading"),
                                    FontId::proportional(12.0),
                                    theme::text_dim(),
                                );
                            }
                            Image::Failed(_) => {
                                painter.text(
                                    rect.center(),
                                    Align2::CENTER_CENTER,
                                    t!("cine-unreadable"),
                                    FontId::proportional(12.0),
                                    theme::text_dim(),
                                );
                            }
                        }
                        let label = painter.layout_no_wrap(
                            number.to_string(),
                            FontId::proportional(11.0),
                            theme::ON_IMAGE,
                        );
                        let tag = Rect::from_min_size(
                            Pos2::new(rect.left(), rect.bottom() - label.size().y - 4.0),
                            label.size() + Vec2::new(8.0, 4.0),
                        );
                        painter.rect_filled(tag, 0.0, Color32::from_black_alpha(180));
                        painter.galley(tag.min + Vec2::new(4.0, 2.0), label, theme::ON_IMAGE);

                        let selected = self.view.test() == Some(number);
                        if let View::Compare(a) = self.view {
                            let source = if number == a {
                                Some("A")
                            } else if self.compare.other == Some(number) {
                                Some("B")
                            } else {
                                None
                            };
                            if let Some(letter) = source {
                                let badge = Rect::from_min_size(
                                    rect.min + Vec2::splat(5.0),
                                    Vec2::splat(19.0),
                                );
                                painter.rect_filled(badge, 0.0, Color32::from_black_alpha(215));
                                painter.text(
                                    badge.center(),
                                    Align2::CENTER_CENTER,
                                    letter,
                                    FontId::proportional(12.0),
                                    theme::ON_IMAGE,
                                );
                            }
                        }
                        let stroke = if selected {
                            Stroke::new(2.0, theme::brick_hover())
                        } else if response.hovered() {
                            Stroke::new(1.0, theme::text_dim())
                        } else {
                            Stroke::new(1.0, theme::border())
                        };
                        painter.rect_stroke(rect, 0.0, stroke, egui::StrokeKind::Inside);
                        let response = response
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(test_summary(test));
                        if response.clicked() {
                            self.view = match self.view {
                                View::Compare(a) => {
                                    self.compare.select_a(a, number);
                                    View::Compare(number)
                                }
                                _ if selected => View::Live,
                                _ => View::Test(number),
                            };
                        }
                    }
                    // Keep a strip's width of decoded neighbors on either
                    // side, so scrolling back does not read them again.
                    let neighbors = visible.map_or(0..0, |v| {
                        let margin = v.end() - v.start() + 1;
                        v.start().saturating_sub(margin)..(v.end() + margin + 1).min(tests.len())
                    });
                    keep.extend(
                        tests[neighbors]
                            .iter()
                            .map(|test| project.test_shot_path(shot, test.number())),
                    );
                });
            });
    }

    /// The camera picker, settings, and test shot button (C5, CT1, CT5, CT7,
    /// CT9, CT10, CT21).
    #[allow(clippy::too_many_arguments)]
    fn controls(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        cameras: &Cameras,
        scope: &mut Scope,
        scopes_collapsed: &mut bool,
        scopes_height: &mut u16,
        actions: &mut Vec<Action>,
    ) {
        ui.add_enabled_ui(!self.flicker.running(), |ui| {
            camera_picker(ui, cameras, actions)
        });
        let active = project.active().map(|take| take.shot_id());
        let active_shot = active.and_then(|id| project.shot(id));

        let usable = cameras.is_connected() && active_shot.is_some();
        self.flicker.results(ui, project.frame_rate().fps());
        // The test shot shown full size, or live view (CT12, CT13).
        ui.add_space(20.0);
        let live = cameras.live_frame().filter(|_| cameras.is_connected());
        let source = match (self.visible_test(), active) {
            (Some(n), Some(shot)) => Some(scopes::Source::Test(n, project.test_shot_path(shot, n))),
            (Some(_), None) => None,
            _ => live.map(|_| scopes::Source::Live),
        };
        let guides = self.guides.current(project.guides());
        self.scopes.ui(
            ui,
            scope,
            scopes_collapsed,
            scopes_height,
            source,
            live,
            &guides,
        );

        ui.add_space(20.0);

        let settings = cameras.settings();
        let triangle = Triangle::new(cameras.controls());

        // The reference starts as the shot's exposure with this camera.
        let context = active_shot
            .map(|shot| shot.key())
            .zip(connected_info(cameras.connection()).map(|info| info.id.clone()));
        if self.reference_for != context {
            self.reference_for = context;
            self.reference = None;
            self.drag = None;
            self.slider = None;
        }
        let exposure = triangle.exposure(settings);
        if self.reference.is_none() && usable {
            self.reference = exposure;
        }

        let enabled = usable && !self.flicker.running();
        self.settings_title(ui, &triangle, exposure, enabled);
        if cameras.controls().is_empty() {
            ui.label(dim(t!("cine-settings-no-camera")));
        } else {
            ui.add_enabled_ui(enabled, |ui| {
                self.camera_settings(ui, cameras, &triangle, exposure, actions);
                if cameras.drives_focus() {
                    let live = cameras
                        .live_frame()
                        .map(|f| f.width as f32 / f.height as f32);
                    let point = live.map(|aspect| self.focus_point(aspect, &project.guides()));
                    lens_focus(ui, point, actions);
                }
            });
            if active_shot.is_none() {
                ui.add_space(4.0);
                ui.label(dim(t!("cine-settings-no-take")));
            }
        }
        if cameras.is_connected() {
            let mounted = active_shot
                .and_then(|shot| shot.orientation())
                .unwrap_or_else(|| cameras.orientation());
            ui.add_enabled_ui(enabled, |ui| orientation(ui, mounted, actions));
        }

        ui.add_space(20.0);
        ui.label(section_title(&t!("cine-test-shot")));
        ui.add_space(4.0);
        let capturing = cameras.is_capturing();
        if self.flicker.running() {
            self.flicker.progress(ui);
        } else {
            self.capture_button(ui, usable, capturing, actions);
        }
        self.flicker.advance(usable && !capturing, actions);

        if let Some(test) = self.view.test().and_then(|n| active_shot?.test(n)) {
            ui.add_space(20.0);
            ui.add_enabled_ui(!self.flicker.running(), |ui| {
                test_settings(ui, test, active_shot.map(|s| s.camera()), actions);
            });
        }
    }

    fn settings_title(
        &mut self,
        ui: &mut egui::Ui,
        triangle: &Triangle,
        exposure: Option<i32>,
        enabled: bool,
    ) {
        ui.horizontal(|ui| {
            ui.label(RichText::new(t!("cine-camera-settings")).font(panel::bold(21.0)));
            if triangle.scales().len() > 1 {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_enabled_ui(enabled, |ui| self.ev_button(ui, exposure));
                });
            }
        });
        ui.add_space(11.0);
    }

    fn ev_button(&mut self, ui: &mut egui::Ui, exposure: Option<i32>) {
        let offset = exposure
            .zip(self.reference)
            .map(|(now, reference)| now - reference);
        let text = offset.map_or_else(|| t!("cine-ev-unknown"), ev_text);
        let color = if offset.unwrap_or(0) == 0 {
            theme::text()
        } else {
            panel::ink()
        };
        let button = egui::Button::new(RichText::new(text).color(color).size(12.0))
            .corner_radius(panel::CORNER)
            .stroke(Stroke::new(1.0, theme::border()))
            .min_size(Vec2::new(55.0, 26.0));
        if ui.add(button).on_hover_text(t!("cine-ev-hint")).clicked() {
            self.reference = exposure;
        }
    }

    fn camera_settings(
        &mut self,
        ui: &mut egui::Ui,
        cameras: &Cameras,
        triangle: &Triangle,
        exposure: Option<i32>,
        actions: &mut Vec<Action>,
    ) {
        if !triangle.scales().is_empty() {
            self.exposure(ui, triangle, cameras, exposure, actions);
        }
        let mut others: Vec<_> = cameras
            .controls()
            .iter()
            .filter(|c| triangle.scale(c.setting).is_none())
            .collect();
        let webcam = others.iter().any(|c| c.setting == Setting::FrameAveraging);
        let group = |c: &&Control| image_group(c.setting, webcam);
        others.sort_by_key(group);
        for controls in others.chunk_by(|a, b| group(a) == group(b)) {
            let toggle = controls.iter().copied().find_map(|c| {
                let value = cameras.settings().get(c.setting)?;
                is_switch(c).then_some((c, value == ON))
            });
            let mut fields: Vec<_> = controls
                .iter()
                .copied()
                .filter(|c| toggle.is_none_or(|(t, _)| t.setting != c.setting))
                .collect();
            let section = group(&controls[0]);
            panel::section(
                ui,
                section,
                toggle,
                !fields.is_empty(),
                actions,
                |ui, actions| {
                    let mut draw = |ui: &mut egui::Ui, control: &Control| {
                        let value = cameras.settings().get(control.setting);
                        ui.push_id(control.setting, |ui| {
                            if has_presets(control) {
                                white_balance_rows(ui, control, value, &mut self.slider, actions);
                            } else if is_slider(control.setting) {
                                slider_row(ui, control, true, value, &mut self.slider, actions);
                            } else {
                                // A switch with no reading stays a list showing an unknown value.
                                setting_row(ui, control, value, actions);
                            }
                        });
                    };
                    if webcam && ui.available_width() >= PAIRED_WIDTH && fields.len() > 1 {
                        // Keep the color column aligned even on cameras missing a slider.
                        for row in [
                            [Setting::Gain, Setting::WhiteBalance],
                            [Setting::Brightness, Setting::Tint],
                            [Setting::Contrast, Setting::Saturation],
                            [Setting::Sharpness, Setting::Vibrance],
                            [Setting::Focus, Setting::Zoom],
                        ] {
                            let pair = row.map(|setting| {
                                fields
                                    .iter()
                                    .position(|c| c.setting == setting && !has_presets(c))
                                    .map(|i| fields.remove(i))
                            });
                            if pair.iter().all(Option::is_none) {
                                continue;
                            }
                            ui.scope(|ui| {
                                ui.spacing_mut().item_spacing.x = GUTTER;
                                ui.columns(2, |cols| {
                                    for (column, control) in cols.iter_mut().zip(pair) {
                                        if let Some(control) = control {
                                            draw(column, control);
                                        }
                                    }
                                });
                            });
                        }
                    }
                    for control in fields {
                        draw(ui, control);
                    }
                },
            );
        }
    }

    fn capture_button(
        &mut self,
        ui: &mut egui::Ui,
        usable: bool,
        capturing: bool,
        actions: &mut Vec<Action>,
    ) {
        let counting = self.countdown.is_some();
        let label = if let Some(countdown) = &self.countdown {
            t!("capture-countdown", seconds = countdown.left())
        } else if capturing {
            t!("cine-capturing")
        } else {
            t!("cine-capture-test-shot")
        };
        let ready = usable && (!capturing || counting);
        let (capture, arrow) = ui
            .allocate_ui_with_layout(
                Vec2::new(ui.available_width(), BUTTON_HEIGHT),
                Layout::right_to_left(Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    let arrow = ui
                        .add_enabled(
                            ready && !counting,
                            ToolButton::icon(Icon::Collapse, t!("cine-flicker-menu")).primary(),
                        )
                        .on_hover_text(t!("cine-flicker-menu"))
                        .on_disabled_hover_text(t!("cine-flicker-disabled"));
                    let button = ToolButton::icon_text(Icon::Capture, label)
                        .primary()
                        .min_width(ui.available_width());
                    let capture = ui
                        .add_enabled(ready, button)
                        .on_hover_text(keymap::hint(
                            ui.ctx(),
                            Command::CaptureTestShot,
                            t!("cine-capture-test-shot"),
                        ))
                        .on_disabled_hover_text(t!("cine-capture-test-shot-disabled"));
                    ui.painter().vline(
                        arrow.rect.left(),
                        arrow.rect.y_range().shrink(5.0),
                        Stroke::new(1.0, theme::on_brick().gamma_multiply(0.4)),
                    );
                    (capture, arrow)
                },
            )
            .inner;
        self.flicker.menu(&arrow, capture.rect.union(arrow.rect));
        if !self.flicker.running()
            && (capture.clicked() || (std::mem::take(&mut self.capture_key) && ready))
        {
            // Capturing again while it counts down stops it (F26).
            if countdown::press(&mut self.countdown, self.capture_delay) {
                actions.push(Action::TestShot);
            } else if self.countdown.is_some()
                && let View::Test(_) = self.view
            {
                // Counting down in live view, so the set can be seen.
                self.view = View::Live;
            }
        }
        if self.countdown.is_some_and(|c| c.done(ui.ctx())) {
            self.countdown = None;
            if usable && !capturing {
                actions.push(Action::TestShot);
            }
        }
    }

    /// Read the gesture before painting either row. A grip sits below its
    /// first ruler, but both values need the same pointer sample this frame.
    fn ruler_drag(
        &mut self,
        ui: &egui::Ui,
        id: egui::Id,
        triangle: &Triangle,
        settings: &CameraSettings,
        lock: Option<Setting>,
        actions: &mut Vec<Action>,
    ) -> Option<Drag> {
        let ctx = ui.ctx();
        if !ui.is_enabled() {
            self.drag = None;
            return None;
        }
        if let Some(start) = ctx.drag_started_id() {
            let scales = triangle.scales();
            self.drag = scales.iter().enumerate().find_map(|(i, scale)| {
                let setting = scale.setting;
                let other = if start == id.with(setting) {
                    lock.and_then(|locked| partner(locked, setting))
                } else if start == id.with(("pair", setting)) {
                    Some(scales.get(i + 1)?.setting)
                } else {
                    return None;
                };
                let (low, high) = triangle.reach(settings, setting, other)?;
                Some(Drag {
                    id: start,
                    last_x: ctx.input(|i| i.pointer.press_origin())?.x,
                    setting,
                    partner: other,
                    px: 0.0,
                    reach: (low as f32 * THIRD_WIDTH, high as f32 * THIRD_WIDTH),
                })
            });
        }
        let mut drag = self.drag.take()?;
        let released = ctx.drag_stopped_id() == Some(drag.id);
        if !released && !ctx.is_being_dragged(drag.id) {
            return None;
        }
        if let Some(pos) = ctx.input(|i| i.pointer.interact_pos()) {
            // Include motion before the drag threshold and on release. At
            // the limit, reversing direction should respond immediately.
            let delta = pos.x - drag.last_x;
            drag.px = (drag.px - direction(drag.setting) * delta).clamp(drag.reach.0, drag.reach.1);
            drag.last_x = pos.x;
        }
        if released {
            if let Some(now) = settings
                .get(drag.setting)
                .and_then(|v| thirds(drag.setting, v))
            {
                let target = now + (drag.px / THIRD_WIDTH).round() as i32;
                commit(
                    triangle,
                    settings,
                    drag.setting,
                    target,
                    drag.partner,
                    actions,
                );
            }
        } else {
            self.drag = Some(drag);
        }
        Some(drag)
    }

    /// Each exposure value opens its own menu next to a ruler. All the
    /// rulers share the same center and scale of stops (CT9, CT10).
    fn exposure(
        &mut self,
        ui: &mut egui::Ui,
        triangle: &Triangle,
        cameras: &Cameras,
        exposure: Option<i32>,
        actions: &mut Vec<Action>,
    ) {
        let settings = cameras.settings();
        let scales = triangle.scales();
        let single = scales.len() == 1;
        let lock = if triangle.is_complete() {
            self.lock
        } else {
            None
        };
        let partner_of = |setting| lock.and_then(|locked| partner(locked, setting));
        let current = |setting| settings.get(setting).and_then(|v| thirds(setting, v));

        let id = ui.make_persistent_id("exposure-rulers");
        let drag = self.ruler_drag(ui, id, triangle, settings, lock, actions);
        // While a ruler is dragged, show where it would land.
        let preview: Option<Change> = drag.and_then(|drag| {
            let target = current(drag.setting)? + (drag.px / THIRD_WIDTH).round() as i32;
            triangle.nearest(settings, drag.setting, target, drag.partner)
        });
        let shown = |setting| {
            preview
                .iter()
                .flatten()
                .find(|(s, _)| *s == setting)
                .map(|(_, v)| v.as_str())
                .or_else(|| settings.get(setting))
        };

        // A single shutter ruler gets the full width. With multiple rulers,
        // line the menus up in a fixed column so changing a value never
        // shifts a ruler or its lock.
        let gap = ui.spacing().item_spacing.x;
        let value_width = if ui.available_width() < 340.0 {
            84.0
        } else {
            108.0
        };
        let inset = if single { 0.0 } else { value_width + gap };
        let show_locks = triangle.is_complete();
        let lock_width = if show_locks { LOCK_WIDTH + gap } else { 0.0 };
        let width = ui.available_width() - lock_width - inset;
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let mut highlight_next = false;
            for (i, scale) in scales.iter().enumerate() {
                let setting = scale.setting;
                let locked = lock == Some(setting);
                let Some(control) = cameras.controls().iter().find(|c| c.setting == setting) else {
                    continue;
                };
                let value = shown(setting).unwrap_or("—");
                let menu = |ui: &mut egui::Ui, actions: &mut Vec<Action>| {
                    let trigger = if single {
                        panel::single_value(ui, control, value)
                    } else {
                        ui.add_enabled_ui(!locked, |ui| {
                            panel::exposure_value(ui, setting, value, value_width)
                        })
                        .inner
                    };
                    exposure_choices(
                        &trigger,
                        control,
                        triangle,
                        settings,
                        partner_of(setting),
                        actions,
                    );
                };
                if single {
                    ui.horizontal(|ui| {
                        menu(ui, actions);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            self.ev_button(ui, exposure)
                        });
                    });
                    ui.add_space(8.0);
                }
                // The dragged ruler follows the pointer and its partner moves
                // the opposite amount of light.
                let offset = match drag {
                    Some(drag) if drag.setting == setting => drag.px,
                    Some(drag) if drag.partner == Some(setting) => -drag.px,
                    _ => 0.0,
                };
                let ruler_rect = ui
                    .horizontal(|ui| {
                        if !single {
                            menu(ui, actions);
                        }
                        let response = ruler(
                            ui,
                            id.with(setting),
                            width,
                            scale,
                            current(setting),
                            offset,
                            locked,
                        );
                        let response = response.on_hover_text(if locked {
                            t!("cine-ruler-locked", setting = setting.label())
                        } else {
                            t!("cine-ruler-drag", setting = setting.in_sentence())
                        });
                        if !locked {
                            let partner = partner_of(setting);
                            // Clicking a value on the ruler picks it.
                            if response.clicked()
                                && let Some(now) = current(setting)
                                && let Some(pos) = response.interact_pointer_pos()
                            {
                                let along = direction(setting) * (pos.x - response.rect.center().x);
                                let target = now + (along / THIRD_WIDTH).round() as i32;
                                commit(triangle, settings, setting, target, partner, actions);
                            }
                        }
                        if show_locks && lock_button(ui, locked, setting).clicked() {
                            self.lock = if locked { None } else { Some(setting) };
                            self.drag = None;
                        }
                        response.rect
                    })
                    .inner;
                if highlight_next || (!locked && lock.is_some()) {
                    panel::mark_pair(ui, ruler_rect, highlight_next || offset != 0.0);
                }
                highlight_next = false;

                // The gap to the next ruler trades the two at the same
                // exposure, the way a lock on the third does (CT10).
                let Some(next) = scales.get(i + 1).map(|s| s.setting) else {
                    continue;
                };
                let usable = lock != Some(setting)
                    && lock != Some(next)
                    && current(setting).is_some()
                    && current(next).is_some();
                let (_, row) = ui.allocate_space(Vec2::new(ui.available_width(), PAIR_HEIGHT));
                if !usable {
                    continue;
                }
                let rect =
                    Rect::from_min_size(row.min + Vec2::X * inset, Vec2::new(width, PAIR_HEIGHT));
                let pair_id = id.with(("pair", setting));
                let third = partner(setting, next).filter(|_| show_locks);
                let linked = lock.is_some() && lock == third;
                let steps = triangle.trade_steps(settings, setting, next);
                let interaction =
                    panel::pair_strip(ui, pair_id, rect, [setting, next], third, linked, steps);
                if interaction.highlight && !linked {
                    panel::mark_pair(ui, ruler_rect, true);
                    highlight_next = true;
                }
                if interaction.toggle {
                    self.lock = if linked { None } else { third };
                }
                if let Some(target) = interaction.target {
                    commit(triangle, settings, setting, target, Some(next), actions);
                }
            }
        });
    }
}

#[derive(Clone, Copy)]
enum Pane {
    Live,
    Test(u32),
}

/// The camera picker (C5).
fn camera_picker(ui: &mut egui::Ui, cameras: &Cameras, actions: &mut Vec<Action>) {
    ui.label(section_title(&t!("cine-camera")));
    ui.add_space(4.0);
    let current = cameras.selected();
    let selected = current.map_or_else(|| t!("cine-no-camera"), |info| info.name.clone());
    egui::ComboBox::from_id_salt("cinematography_camera")
        .selected_text(selected)
        .width(ui.available_width())
        .show_ui(ui, |ui| {
            let mut any = false;
            for info in cameras.available() {
                any = true;
                let is_current = current.is_some_and(|c| c.id == info.id);
                if ui.selectable_label(is_current, &info.name).clicked() && !is_current {
                    actions.push(Action::Connect(info.id.clone()));
                }
            }
            if !any {
                ui.label(dim(t!("cine-no-cameras")));
            }
        });
    // A connected camera needs no line of its own: the picker names it and the
    // status bar shows its state (U3).
    let (state, color) = match cameras.connection() {
        Connection::None if cameras.available().next().is_none() => {
            (t!("cine-no-cameras"), theme::text_dim())
        }
        Connection::None => (t!("cine-choose-camera"), theme::text_dim()),
        Connection::Connecting(_) => (t!("cine-connecting"), theme::text_dim()),
        Connection::Connected(_) => return,
        Connection::Lost(_, reason) => (
            t!("cine-disconnected", reason = reason.as_str()),
            theme::brick_hover(),
        ),
    };
    ui.add_space(4.0);
    ui.label(RichText::new(state).color(color));
}

fn connected_info(connection: &Connection) -> Option<&CameraInfo> {
    match connection {
        Connection::None => None,
        Connection::Connecting(info) | Connection::Connected(info) | Connection::Lost(info, _) => {
            Some(info)
        }
    }
}

/// Applies the change that brings `setting` closest to `target` thirds, if
/// anything changes.
fn commit(
    triangle: &Triangle,
    settings: &CameraSettings,
    setting: Setting,
    target: i32,
    partner: Option<Setting>,
    actions: &mut Vec<Action>,
) {
    if let Some(change) = triangle.nearest(settings, setting, target, partner)
        && change
            .iter()
            .any(|(s, v)| settings.get(*s) != Some(v.as_str()))
    {
        apply(actions, &change);
    }
}

/// Keep long lists usable even when the panel is near the screen edge.
fn exposure_choices(
    trigger: &egui::Response,
    control: &Control,
    triangle: &Triangle,
    settings: &CameraSettings,
    partner: Option<Setting>,
    actions: &mut Vec<Action>,
) {
    let setting = control.setting;
    egui::Popup::menu(trigger)
        .width(trigger.rect.width().max(96.0))
        .show(|ui| {
            egui::ScrollArea::vertical()
                .max_height(280.0)
                .animated(false)
                .show(ui, |ui| {
                    for choice in &control.choices {
                        let change = triangle.change_to(settings, setting, choice, partner);
                        let selected = Some(choice.as_str()) == settings.get(setting);
                        let item = egui::Button::selectable(selected, choice);
                        let response = ui.add_enabled(change.is_some(), item);
                        if selected && trigger.clicked() {
                            response.scroll_to_me(Some(Align::Center));
                        }
                        if response.clicked() {
                            if !selected && let Some(change) = change {
                                apply(actions, &change);
                            }
                            ui.close();
                        }
                    }
                });
        });
}

/// Which way a ruler gets brighter: right for aperture, left for shutter
/// speed and ISO. Neighboring rulers run opposite ways, so two traded at the
/// same exposure slide the same way under the pointer (CT10).
fn direction(setting: Setting) -> f32 {
    if setting == Setting::Aperture {
        1.0
    } else {
        -1.0
    }
}

/// A value as short as it can be written on a ruler: `60` for 1/60, `5.6`
/// for f/5.6.
fn ruler_label(value: &str) -> &str {
    value
        .strip_prefix("1/")
        .or_else(|| value.strip_prefix("f/"))
        .unwrap_or(value)
}

fn apply(actions: &mut Vec<Action>, change: &Change) {
    actions.extend(
        change
            .iter()
            .map(|(setting, value)| Action::Set(*setting, value.clone())),
    );
}

/// One exposure setting as a ruler of stops sliding under the center line.
/// Every ruler uses the same scale, so a third of a stop is the same width on
/// each. `offset` is how much brighter it has been dragged, in points.
fn ruler(
    ui: &mut egui::Ui,
    id: egui::Id,
    width: f32,
    scale: &Scale,
    current: Option<i32>,
    offset: f32,
    locked: bool,
) -> egui::Response {
    let sense = if locked || current.is_none() {
        Sense::hover()
    } else {
        Sense::click_and_drag()
    };
    let (_, rect) = ui.allocate_space(Vec2::new(width, RULER_HEIGHT));
    let response = ui.interact(rect, id, sense);
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, panel::CORNER, theme::surface());
    let Some(now) = current else {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            t!("cine-ruler-auto"),
            FontId::proportional(12.0),
            panel::secondary(),
        );
        return response;
    };
    let dir = direction(scale.setting);
    let x = |t: f32| rect.center().x + dir * ((t - now as f32) * THIRD_WIDTH - offset);
    let base = rect.bottom() - 4.0;
    let (low, high) = scale.range();
    // Keep the entire scale visible, shading the part past either limit.
    let (a, b) = (x(low as f32 - 0.5), x(high as f32 + 0.5));
    for outside in [rect.left()..=a.min(b), a.max(b)..=rect.right()] {
        if outside.end() > outside.start() {
            painter.rect_filled(
                Rect::from_x_y_ranges(outside, rect.y_range()),
                panel::CORNER,
                theme::surface().lerp_to_gamma(theme::text(), 0.035),
            );
        }
    }
    // One stop on either side of the selected value can still be a
    // fractional stop (e.g. f/5 next to f/7.1). Keep that cadence while
    // dragging, so the marks move with the pointer.
    let major = |t: i32| (t - now).rem_euclid(3) == 0;
    for t in low..=high {
        let x = x(t as f32);
        if !(rect.left()..=rect.right()).contains(&x) {
            continue;
        }
        let whole = major(t);
        let (height, color) = if whole {
            (11.0, panel::secondary())
        } else {
            (5.0, theme::text_dim())
        };
        if (x - rect.center().x).abs() < 1.0 {
            continue;
        }
        painter.line_segment(
            [Pos2::new(x, base - height), Pos2::new(x, base)],
            Stroke::new(1.0, color),
        );
    }
    let mut labeled = None;
    for (t, value) in scale.steps() {
        if !major(*t) || labeled == Some(*t) {
            continue;
        }
        labeled = Some(*t);
        let at = x(*t as f32);
        if !rect.x_range().contains(at) {
            continue;
        }
        let centered = (at - rect.center().x).abs() < THIRD_WIDTH * 0.5;
        let color = if centered {
            theme::text()
        } else {
            panel::secondary()
        };
        let text = painter.layout_no_wrap(
            ruler_label(value).to_owned(),
            if centered {
                panel::bold(11.0)
            } else {
                FontId::proportional(11.0)
            },
            color,
        );
        if rect
            .x_range()
            .shrink(text.size().x * 0.5 + 1.0)
            .contains(at)
        {
            painter.galley(
                Pos2::new(at - text.size().x * 0.5, rect.top() + 5.0),
                text,
                color,
            );
        }
    }
    painter.vline(
        rect.center().x,
        base - 15.0..=base,
        Stroke::new(1.5, panel::ink()),
    );
    if locked {
        painter.rect_filled(rect, panel::CORNER, theme::surface().linear_multiply(0.55));
    } else if response.hovered() || response.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    }
    response
}

/// A padlock that locks one exposure setting (CT10).
fn lock_button(ui: &mut egui::Ui, locked: bool, setting: Setting) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(LOCK_WIDTH, RULER_HEIGHT), Sense::click());
    let icon = if locked { Icon::Locked } else { Icon::Unlocked };
    let color = if locked || response.hovered() || response.has_focus() {
        theme::text()
    } else {
        panel::secondary()
    };
    icon.paint(
        ui.painter(),
        Rect::from_center_size(rect.center(), Vec2::splat(17.0)),
        color,
    );
    let hint = if locked {
        t!("cine-unlock", setting = setting.in_sentence())
    } else {
        t!("cine-lock", setting = setting.in_sentence())
    };
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), locked, &hint)
    });
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(hint)
}

/// An exposure difference in stops, such as `+1 1/3 EV`.
fn ev_text(offset: i32) -> String {
    let sign = if offset < 0 { "-" } else { "+" };
    t!("cine-ev", stops = format!("{sign}{}", format_stops(offset)))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum ImageGroup {
    Capture,
    Image,
    Lens,
}

fn image_group(setting: Setting, webcam: bool) -> ImageGroup {
    match setting {
        Setting::Resolution | Setting::FrameAveraging if webcam => ImageGroup::Capture,
        Setting::Focus | Setting::Zoom | Setting::FieldOfView | Setting::ShowMode => {
            ImageGroup::Lens
        }
        _ => ImageGroup::Image,
    }
}

/// Whether a setting outside the exposure triangle is shown as a slider. Its
/// choices run in order along one scale, so a slider fits it better than a
/// list (CT1).
fn is_slider(setting: Setting) -> bool {
    matches!(
        setting,
        Setting::Gain
            | Setting::WhiteBalance
            | Setting::Tint
            | Setting::Focus
            | Setting::Zoom
            | Setting::Brightness
            | Setting::Contrast
            | Setting::Saturation
            | Setting::Vibrance
            | Setting::Sharpness
    )
}

/// Whether a setting is either off or on, such as a webcam's HDR, so a
/// switch fits it better than a list (CT1).
fn is_switch(control: &Control) -> bool {
    control.choices == [OFF, ON]
}

/// Whether a setting's choices mix presets with color temperatures, as a
/// DSLR's white balance does (CT1).
fn has_presets(control: &Control) -> bool {
    control.setting == Setting::WhiteBalance && control.choices.iter().any(|c| kelvin(c).is_none())
}

/// A DSLR's white balance: a list of its presets and Color temperature,
/// with a slider across the color temperatures while one is used (CT1).
fn white_balance_rows(
    ui: &mut egui::Ui,
    control: &Control,
    value: Option<&str>,
    held: &mut Option<(Setting, usize)>,
    actions: &mut Vec<Action>,
) {
    let (kelvins, presets): (Vec<String>, Vec<String>) = control
        .choices
        .iter()
        .cloned()
        .partition(|c| kelvin(c).is_some());
    let on_kelvin = value.is_some_and(|v| kelvin(v).is_some());
    let color_temperature = t!("cine-color-temperature");
    let shown = if on_kelvin {
        color_temperature.as_str()
    } else {
        value.unwrap_or("—")
    };
    setting_line(ui, control.setting.label(), |ui, width| {
        egui::ComboBox::from_id_salt(("cinematography_setting", control.setting))
            .selected_text(shown)
            .truncate()
            .width(width)
            .show_ui(ui, |ui| {
                for preset in &presets {
                    let current = value == Some(preset.as_str());
                    if ui.selectable_label(current, preset).clicked() && !current {
                        actions.push(Action::Set(control.setting, preset.clone()));
                    }
                }
                if !kelvins.is_empty()
                    && ui.selectable_label(on_kelvin, &color_temperature).clicked()
                    && !on_kelvin
                {
                    let picked = kelvin_label(PICKED_KELVIN);
                    let picked = if kelvins.contains(&picked) {
                        picked
                    } else {
                        kelvins[kelvins.len() / 2].clone()
                    };
                    actions.push(Action::Set(control.setting, picked));
                }
            });
    });
    if on_kelvin {
        // Picking Color temperature starts at the same place (CT1).
        let picked = kelvin_label(PICKED_KELVIN);
        let temperatures = Control {
            setting: control.setting,
            default: kelvins.contains(&picked).then_some(picked),
            choices: kelvins,
        };
        // The list above names it, so the slider needs no label of its own.
        slider_row(ui, &temperatures, false, value, held, actions);
    }
}

/// The switches that turn live view and captures the way the camera is
/// mounted (C19).
/// Collapsible like the sections above it (CT1).
fn orientation(ui: &mut egui::Ui, mounted: Orientation, actions: &mut Vec<Action>) {
    let id = ui.make_persistent_id(("camera-section", "orientation"));
    panel::collapsible(
        ui,
        t!("cine-orientation"),
        id,
        None,
        true,
        actions,
        |ui, actions| orientation_switches(ui, mounted, actions),
    );
}

fn orientation_switches(ui: &mut egui::Ui, mounted: Orientation, actions: &mut Vec<Action>) {
    let idle = theme::text_dim();
    let upside_down = ui
        .push_id("upside_down", |ui| {
            crate::controls::switch_row(ui, t!("cine-upside-down"), mounted.upside_down, idle)
        })
        .inner
        .on_hover_text(t!("cine-upside-down-hint"));
    if upside_down.clicked() {
        actions.push(Action::Orientation(Orientation {
            upside_down: !mounted.upside_down,
            ..mounted
        }));
    }
    let mirrored = ui
        .push_id("mirrored", |ui| {
            crate::controls::switch_row(ui, t!("cine-mirrored"), mounted.mirrored, idle)
        })
        .inner
        .on_hover_text(t!("cine-mirrored-hint"));
    if mirrored.clicked() {
        actions.push(Action::Orientation(Orientation {
            mirrored: !mounted.mirrored,
            ..mounted
        }));
    }
}

/// The buttons that drive a DSLR's lens focus nearer and farther, and
/// autofocus on `point` (C13). They work while live view runs.
fn lens_focus(ui: &mut egui::Ui, point: Option<(f32, f32)>, actions: &mut Vec<Action>) {
    ui.add_space(8.0);
    ui.separator();
    ui.label(RichText::new(t!("cine-lens-focus")).font(panel::bold(16.0)));
    ui.add_space(4.0);
    let count = |step| match step {
        FocusStep::Small => 1,
        FocusStep::Medium => 2,
        FocusStep::Large => 3,
    };
    let hint = |step| match step {
        FocusStep::Small => t!("cine-focus-small"),
        FocusStep::Medium => t!("cine-focus-medium"),
        FocusStep::Large => t!("cine-focus-large"),
    };
    // A compact group like the transport bar's (AT14): the steps nearer,
    // autofocus in the middle, and the steps farther, largest at the ends,
    // between labels saying which way each end drives the lens, and
    // centered in the panel.
    let (near, far) = (t!("cine-focus-near"), t!("cine-focus-far"));
    let font = egui::TextStyle::Body.resolve(ui.style());
    let text_width = |text: &str| {
        ui.painter()
            .layout_no_wrap(text.to_owned(), font.clone(), Color32::PLACEHOLDER)
            .size()
            .x
    };
    let gap = 2.0;
    let buttons = 2 * FOCUS_STEPS.len();
    let button_width = buttons as f32 * (ICON_BUTTON_WIDTH + gap) + AUTOFOCUS_WIDTH;
    let group = text_width(&near) + text_width(&far) + 2.0 * LABEL_GAP + button_width;
    ui.add_enabled_ui(point.is_some(), |ui| {
        let row = Vec2::new(ui.available_width(), BUTTON_HEIGHT);
        ui.allocate_ui_with_layout(row, Layout::left_to_right(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = gap;
            let labels = ui.available_width() >= group;
            let width = if labels { group } else { button_width };
            ui.add_space(((ui.available_width() - width) / 2.0).max(0.0));
            if labels {
                ui.label(dim(near));
                ui.add_space(LABEL_GAP - gap);
            }
            for step in FOCUS_STEPS {
                let name = t!("cine-focus-nearer", step = hint(step));
                let button = ToolButton::icon(Icon::Nearer(count(step)), name.clone());
                if ui.add(button).on_hover_text(name).clicked() {
                    actions.push(Action::Focus(FocusDrive::Near(step)));
                }
            }
            let auto = ui
                .add(ToolButton::text(t!("cine-autofocus")).min_width(AUTOFOCUS_WIDTH))
                .on_hover_text(t!("cine-autofocus-hint"));
            if auto.clicked()
                && let Some((x, y)) = point
            {
                actions.push(Action::Focus(FocusDrive::Auto(x, y)));
            }
            for step in FOCUS_STEPS.into_iter().rev() {
                let name = t!("cine-focus-farther", step = hint(step));
                let button = ToolButton::icon(Icon::Farther(count(step)), name.clone());
                if ui.add(button).on_hover_text(name).clicked() {
                    actions.push(Action::Focus(FocusDrive::Far(step)));
                }
            }
            if labels {
                ui.add_space(LABEL_GAP - gap);
                ui.label(dim(far));
            }
        });
    })
    .response
    .on_disabled_hover_text(t!("cine-lens-focus-disabled"));
}

/// A slider across a setting's choices. While it is dragged the choice under
/// the pointer is shown, and the setting changes when it is released, so the
/// camera and the shot are not changed at every step of the drag. A double
/// click goes back to the setting's default, where it has one (CT1).
fn slider_row(
    ui: &mut egui::Ui,
    control: &Control,
    label: bool,
    value: Option<&str>,
    held: &mut Option<(Setting, usize)>,
    actions: &mut Vec<Action>,
) {
    let Some(last) = control.choices.len().checked_sub(1) else {
        return;
    };
    let current = value.and_then(|v| control.choices.iter().position(|c| c == v));
    let mut index = match *held {
        Some((setting, index)) if setting == control.setting => index.min(last),
        _ => current.unwrap_or(0),
    };
    let shown = match (*held, current) {
        (Some((setting, _)), _) if setting == control.setting => Some(index),
        (_, current) => current,
    };
    let shown = shown.map_or("—", |i| control.choices[i].as_str());
    ui.spacing_mut().item_spacing.y = 0.0;
    ui.spacing_mut().interact_size.y = 18.0;
    ui.horizontal(|ui| {
        if label {
            ui.label(control.setting.label());
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let color = if held.is_some_and(|(s, _)| s == control.setting) {
                panel::ink()
            } else if control.default.as_deref() == Some(shown) {
                panel::secondary()
            } else {
                theme::text()
            };
            ui.label(RichText::new(shown).monospace().size(12.0).color(color));
        });
    });
    ui.spacing_mut().slider_width = ui.available_width();
    let response = colored_slider(ui, control, &mut index, last);
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_label(control.setting.label());
        node.set_value(shown);
    });
    let response = match &control.default {
        Some(default) => {
            response.on_hover_text(t!("cine-slider-default", value = default.as_str()))
        }
        None => response,
    };
    // The slider only senses drags, so a double click is read from the
    // pointer. It takes the place of the clicks before it, which may have
    // moved the slider.
    let reset = control.default.as_ref().filter(|_| {
        response.enabled()
            && response.contains_pointer()
            && ui.input(|i| {
                i.pointer
                    .button_double_clicked(egui::PointerButton::Primary)
            })
    });
    if let Some(default) = reset {
        if held.is_some_and(|(setting, _)| setting == control.setting) {
            *held = None;
        }
        actions.push(Action::Set(control.setting, default.clone()));
        return;
    }
    if response.dragged() {
        *held = Some((control.setting, index));
    }
    // A click on the track or a key press changes it without a drag.
    let done = response.drag_stopped() || (response.changed() && !response.dragged());
    if done {
        if held.is_some_and(|(setting, _)| setting == control.setting) {
            *held = None;
        }
        if current != Some(index) {
            actions.push(Action::Set(control.setting, control.choices[index].clone()));
        }
    }
}

/// A slider across `0..=last` as wide as the spacing's slider width. A
/// color temperature slider is the same slider with its rail colored (CT1):
/// the rail is painted in a slot reserved below the slider, which draws no
/// rail of its own.
fn colored_slider(
    ui: &mut egui::Ui,
    control: &Control,
    index: &mut usize,
    last: usize,
) -> egui::Response {
    let temperatures: Option<Vec<u32>> = control.choices.iter().map(|c| kelvin(c)).collect();
    let temperatures = temperatures.filter(|t| t.len() > 1);
    // A rail colored by what each value does to the picture (CT1), from
    // the first choice at 0 to the last at 1.
    let gradient: Option<Box<dyn Fn(f32) -> Color32>> = match temperatures {
        Some(temperatures) => {
            let first = temperatures[0] as f32;
            let end = temperatures[temperatures.len() - 1] as f32;
            Some(Box::new(move |share| {
                white_balance_tint(egui::lerp(first..=end, share))
            }))
        }
        None if control.setting == Setting::Tint && last > 0 => Some(Box::new(tint_cast)),
        None if matches!(control.setting, Setting::Saturation | Setting::Vibrance) => {
            let vibrance = control.setting == Setting::Vibrance;
            Some(Box::new(move |t| {
                let hue = egui::ecolor::Hsva::new(
                    0.75 * (1.0 - t),
                    if vibrance { 0.48 } else { 0.8 },
                    1.0,
                    1.0,
                );
                Color32::from_gray(142).lerp_to_gamma(hue.into(), t.sqrt())
            }))
        }
        None => None,
    };
    let rail = ui.painter().add(egui::Shape::Noop);
    let tick = ui.painter().add(egui::Shape::Noop);
    let response = ui
        .scope(|ui| {
            ui.spacing_mut().slider_rail_height = 0.0;
            ui.spacing_mut().interact_size.y = SLIDER_HEIGHT;
            let widgets = &mut ui.visuals_mut().widgets;
            for widget in [
                &mut widgets.inactive,
                &mut widgets.hovered,
                &mut widgets.active,
            ] {
                widget.bg_fill = theme::text();
                widget.fg_stroke = Stroke::new(1.0, theme::background());
            }
            ui.add(
                egui::Slider::new(index, 0..=last)
                    .show_value(false)
                    .handle_shape(egui::style::HandleShape::Circle),
            )
        })
        .inner;
    // Match egui's circular handle travel, including its inset at both ends.
    let travel = response
        .rect
        .x_range()
        .shrink(response.rect.height() * HANDLE_RADIUS_SHARE);
    let x = |i: usize| egui::lerp(travel, i as f32 / last.max(1) as f32);
    let rect = Rect::from_center_size(
        response.rect.center(),
        Vec2::new(travel.span(), RAIL_HEIGHT),
    );
    let default = control
        .default
        .as_ref()
        .and_then(|d| control.choices.iter().position(|c| c == d));
    // Painter::set applies the UI's disabled opacity to every shape, including meshes.
    let base = if let Some(gradient) = &gradient {
        // An outline keeps the white middle and pale ends of the gradient
        // from melting into a light panel (U8).
        egui::Shape::Vec(vec![
            gradient_rail(rect, gradient),
            egui::Shape::rect_stroke(
                rect,
                0.0,
                Stroke::new(RAIL_OUTLINE_WIDTH, theme::border()),
                egui::StrokeKind::Outside,
            ),
        ])
    } else {
        egui::Shape::rect_filled(
            rect,
            2.0,
            theme::border().lerp_to_gamma(theme::text(), RAIL_CONTRAST),
        )
    };
    let span = slider_fill(default, *index);
    let shape = if span.is_empty() || gradient.is_some() {
        base
    } else {
        let fill = Rect::from_x_y_ranges(x(span.start)..=x(span.end), rect.y_range());
        egui::Shape::Vec(vec![
            base,
            egui::Shape::rect_filled(fill, 2.0, theme::brick_hover()),
        ])
    };
    ui.painter().set(rail, shape);
    let hot = response.dragged() || response.hovered() || response.has_focus();
    ui.painter().circle_filled(
        Pos2::new(x(*index), rect.center().y),
        3.5,
        if hot {
            panel::ink()
        } else {
            theme::background()
        },
    );
    if let Some(default) = default.filter(|&d| d != *index) {
        let center = Pos2::new(x(default), rect.center().y);
        let offset = Vec2::new(0.0, TICK_RADIUS);
        let mark = [center - offset, center + offset];
        ui.painter().set(
            tick,
            egui::Shape::Vec(vec![
                egui::Shape::line_segment(
                    mark,
                    Stroke::new(TICK_OUTLINE_WIDTH, theme::background()),
                ),
                egui::Shape::line_segment(mark, Stroke::new(TICK_WIDTH, theme::text())),
            ]),
        );
    }
    response
}

/// The intervals between the handle and the default, or the minimum if unknown.
fn slider_fill(default: Option<usize>, index: usize) -> std::ops::Range<usize> {
    let origin = default.unwrap_or(0);
    origin.min(index)..origin.max(index)
}

/// How many bands a colored rail's colors are drawn in.
const RAIL_BANDS: usize = 48;
/// The color temperature a white balance leaves the picture neutral at, in
/// the middle of the rail's colors.
const NEUTRAL_KELVIN: f32 = 6500.0;

/// The rail of a slider over `rect` colored by what each value does to the
/// picture, `color` giving it from the first choice at 0 to the last at 1
/// (CT1). A color temperature slider's runs from blue through white to
/// amber, as a white balance set below the light turns the picture blue
/// and one set above turns it amber, and a tint slider's from green
/// through white to magenta. It is flat and square like every other rail
/// (U1), and faded like one while the slider is disabled.
fn gradient_rail(rect: Rect, color: impl Fn(f32) -> Color32) -> egui::Shape {
    let mut mesh = egui::Mesh::default();
    for band in 0..=RAIL_BANDS {
        let share = band as f32 / RAIL_BANDS as f32;
        let x = egui::lerp(rect.left()..=rect.right(), share);
        let color = color(share);
        let top = mesh.vertices.len() as u32;
        mesh.colored_vertex(Pos2::new(x, rect.top()), color);
        mesh.colored_vertex(Pos2::new(x, rect.bottom()), color);
        if band > 0 {
            mesh.add_triangle(top - 2, top - 1, top);
            mesh.add_triangle(top - 1, top, top + 1);
        }
    }
    egui::Shape::mesh(mesh)
}

/// The tint a white balance of `kelvin` gives a picture of neutral light:
/// the color of light as much cooler than neutral as the white balance is
/// warmer, so a low white balance tints blue and a high one amber.
fn white_balance_tint(kelvin: f32) -> Color32 {
    light_color(NEUTRAL_KELVIN * NEUTRAL_KELVIN / kelvin.max(1.0))
}

/// The green a tint of 0% turns a neutral picture, and the magenta 100% does.
const TINT_GREEN: Color32 = Color32::from_rgb(120, 220, 120);
const TINT_MAGENTA: Color32 = Color32::from_rgb(225, 120, 225);

/// The cast a tint `share` of the way along its range gives a neutral
/// picture: green at the start, none in the middle, and magenta at the end,
/// as a Logitech webcam's tint does.
fn tint_cast(share: f32) -> Color32 {
    let (cast, amount) = if share < 0.5 {
        (TINT_GREEN, 1.0 - share * 2.0)
    } else {
        (TINT_MAGENTA, share * 2.0 - 1.0)
    };
    Color32::WHITE.lerp_to_gamma(cast, amount.clamp(0.0, 1.0))
}

/// The color of light at a color temperature in Kelvin, as sRGB, following
/// Tanner Helland's fit of the blackbody colors: orange at 2000 K, white
/// near 6600 K, and blue above.
fn light_color(kelvin: f32) -> Color32 {
    let t = (kelvin / 100.0).clamp(10.0, 400.0);
    let red = if t <= 66.0 {
        255.0
    } else {
        329.698_73 * (t - 60.0).powf(-0.133_204_76)
    };
    let green = if t <= 66.0 {
        99.470_8 * t.ln() - 161.119_57
    } else {
        288.122_17 * (t - 60.0).powf(-0.075_514_85)
    };
    let blue = if t >= 66.0 {
        255.0
    } else if t <= 19.0 {
        0.0
    } else {
        138.517_73 * (t - 10.0).ln() - 305.044_8
    };
    let channel = |c: f32| c.round().clamp(0.0, 255.0) as u8;
    Color32::from_rgb(channel(red), channel(green), channel(blue))
}

/// Short numeric choices stay visible. Use a menu for longer lists and
/// unreadable settings, where the dash distinguishes unknown from off.
fn setting_row(
    ui: &mut egui::Ui,
    control: &Control,
    value: Option<&str>,
    actions: &mut Vec<Action>,
) {
    let value = value.unwrap_or("—");
    let label = setting_line(ui, control.setting.label(), |ui, width| {
        if matches!(
            control.setting,
            Setting::FrameAveraging | Setting::FieldOfView
        ) && control.choices.iter().any(|c| c == value)
        {
            panel::choices(ui, width, control, value, actions);
            return;
        }
        let combo = egui::ComboBox::from_id_salt(("cinematography_setting", control.setting))
            .selected_text(value)
            .truncate()
            .width(width)
            .show_ui(ui, |ui| {
                for choice in &control.choices {
                    if ui.selectable_label(choice == value, choice).clicked() && choice != value {
                        actions.push(Action::Set(control.setting, choice.clone()));
                    }
                }
            });
        if control.setting == Setting::FrameAveraging {
            combo
                .response
                .on_hover_text(t!("cine-frame-averaging-hint"));
        }
    });
    if control.setting == Setting::FrameAveraging {
        label.on_hover_text(t!("cine-frame-averaging-hint"));
    }
}

/// A row of the camera settings: `label` at the left and the value that
/// `add_value` adds at the right, given the width every value column has so
/// the lists line up down the panel. Returns the label.
fn setting_line(
    ui: &mut egui::Ui,
    label: impl Into<String>,
    add_value: impl FnOnce(&mut egui::Ui, f32),
) -> egui::Response {
    let gutter = if ui.available_width() >= PAIRED_WIDTH {
        GUTTER
    } else {
        0.0
    };
    let width = ((ui.available_width() - gutter) * VALUE_SHARE).max(VALUE_MIN_WIDTH);
    ui.horizontal(|ui| {
        ui.set_min_height(ROW_HEIGHT);
        let label = ui.label(label.into());
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let width = width.min(ui.available_width());
            ui.set_max_width(width);
            add_value(ui, width);
        });
        label
    })
    .inner
}

/// The camera settings a test shot was taken with, and the button that makes
/// them the shot's settings (CT11).
fn test_settings(
    ui: &mut egui::Ui,
    test: &TestShot,
    shot: Option<&CameraSettings>,
    actions: &mut Vec<Action>,
) {
    ui.label(section_title(&t!(
        "cine-test-shot-number",
        number = test.number()
    )));
    ui.add_space(4.0);
    let recorded = test.camera();
    if recorded.is_empty() {
        ui.label(dim(t!("cine-test-no-settings")));
        return;
    }
    let changes = shot.map_or_else(Vec::new, |shot| changed_settings(recorded, shot));
    for setting in Setting::ALL {
        let Some(value) = recorded.get(setting) else {
            continue;
        };
        ui.horizontal(|ui| {
            ui.label(dim(setting.label()));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let text = RichText::new(value);
                if changes.contains(&setting) {
                    ui.label(text.color(theme::brick_hover()).strong())
                        .on_hover_text(match shot.and_then(|s| s.get(setting)) {
                            Some(value) => t!("cine-test-shot-uses", value = value),
                            None => t!("cine-test-shot-uses-camera"),
                        });
                } else {
                    ui.label(text);
                }
            });
        });
    }
    ui.add_space(6.0);
    let button =
        egui::Button::new(t!("cine-use-settings")).min_size(Vec2::new(ui.available_width(), 30.0));
    let response = ui
        .add_enabled(!changes.is_empty(), button)
        .on_hover_text(t!("cine-use-settings-hint"))
        .on_disabled_hover_text(t!("cine-use-settings-disabled"));
    if response.clicked() {
        actions.push(Action::UseTestSettings(test.number()));
    }
}

/// The settings `recorded` would change if it became the shot's settings.
fn changed_settings(recorded: &CameraSettings, shot: &CameraSettings) -> Vec<Setting> {
    Setting::ALL
        .into_iter()
        .filter(|s| recorded.get(*s).is_some_and(|v| shot.get(*s) != Some(v)))
        .collect()
}

/// A test shot's number and the settings it was taken with, for its tooltip.
fn test_summary(test: &TestShot) -> String {
    let mut text = t!("cine-test-shot-number", number = test.number());
    for setting in Setting::ALL {
        if let Some(value) = test.camera().get(setting) {
            text.push('\n');
            text.push_str(&t!(
                "cine-setting-value",
                setting = setting.label(),
                value = value
            ));
        }
    }
    text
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

fn live_placeholder(ui: &mut egui::Ui, rect: Rect, connection: &Connection) {
    match connection {
        Connection::None => placeholder(
            ui,
            rect,
            &t!("cine-live-no-camera"),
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

/// The camera controls panel at the right of the tab, which can be dragged
/// wider by its left edge (CT14). `width` starts it, and takes its width once
/// the pointer is let go, so it is saved once for each drag.
fn controls_panel(ui: &mut egui::Ui, width: &mut u16, add_contents: impl FnOnce(&mut egui::Ui)) {
    let range = f32::from(*CONTROLS_WIDTHS.start())..=f32::from(*CONTROLS_WIDTHS.end());
    let shown = egui::Panel::right("cinematography_controls")
        .resizable(true)
        .default_size(f32::from(*width))
        .size_range(range)
        .frame(panel_frame())
        .show(ui, add_contents)
        .response
        .rect
        .width();
    if !ui.input(|i| i.pointer.any_down()) {
        // In range, so the cast cannot overflow.
        *width = (shown.round() as u16).clamp(*CONTROLS_WIDTHS.start(), *CONTROLS_WIDTHS.end());
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::{Key, Modifiers};

    use super::*;

    #[test]
    fn controls_panel_is_dragged_wider_and_saved_when_let_go() {
        let ctx = egui::Context::default();
        let mut time = 0.0;
        // Runs one UI frame and returns the panel's contents, which fill it
        // as the tab's scroll area does.
        let mut frame = |events: Vec<egui::Event>, width: &mut u16| {
            time += 0.05;
            let input = egui::RawInput {
                time: Some(time),
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 720.0))),
                events,
                ..Default::default()
            };
            let mut shown = Rect::NOTHING;
            let mut output = ctx.run_ui(input, |ui| {
                controls_panel(ui, width, |ui| {
                    shown = ui.max_rect();
                    ui.allocate_space(ui.available_size());
                });
            });
            // No renderer takes the font texture.
            output.textures_delta.clear();
            shown
        };
        let mut width = *CONTROLS_WIDTHS.start();
        let panel = frame(Vec::new(), &mut width);
        let edge = Pos2::new(1280.0 - f32::from(width), panel.center().y);
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(vec![egui::Event::PointerMoved(edge)], &mut width);
        frame(vec![button(edge, true)], &mut width);
        let to = edge - Vec2::new(120.0, 0.0);
        frame(vec![egui::Event::PointerMoved(to)], &mut width);
        // Not saved while the edge is held.
        assert_eq!(width, *CONTROLS_WIDTHS.start());
        frame(vec![button(to, false)], &mut width);
        frame(Vec::new(), &mut width);
        assert_eq!(width, *CONTROLS_WIDTHS.start() + 120);

        // Never past the widest, however far it is dragged.
        let edge = Pos2::new(1280.0 - f32::from(width), panel.center().y);
        let to = Pos2::new(10.0, edge.y);
        frame(vec![egui::Event::PointerMoved(edge)], &mut width);
        frame(vec![button(edge, true)], &mut width);
        frame(vec![egui::Event::PointerMoved(to)], &mut width);
        frame(vec![button(to, false)], &mut width);
        frame(Vec::new(), &mut width);
        assert_eq!(width, *CONTROLS_WIDTHS.end());

        // A saved width starts a new panel at it.
        let ctx = egui::Context::default();
        let mut width = 400;
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            controls_panel(ui, &mut width, |ui| {
                ui.allocate_space(ui.available_size());
            });
        });
        output.textures_delta.clear();
        assert_eq!(width, 400);
    }

    #[test]
    fn enter_captures_a_test_shot() {
        let ctx = egui::Context::default();
        let key = |key, modifiers, repeat| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat,
            modifiers,
        };
        let enter = |repeat| key(Key::Enter, Modifiers::NONE, repeat);
        let mut tab = CinematographyTab::default();
        let read = |events: Vec<egui::Event>, tab: &mut CinematographyTab| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut left = 0;
            let mut output = ctx.run_ui(input, |ui| {
                tab.read_keys(ui.ctx());
                left = ui.input(|i| i.events.len());
            });
            output.textures_delta.clear();
            left
        };
        // Lets a key go, or egui reads the next press of it as a repeat.
        let release = |key| {
            let input = egui::RawInput {
                events: vec![egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: false,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                }],
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |_| {});
            output.textures_delta.clear();
        };
        // The key is taken before any widget sees it.
        assert_eq!(read(vec![enter(false)], &mut tab), 0);
        assert!(tab.capture_key);
        // Holding it down does not take a test shot each repeat.
        assert_eq!(read(vec![enter(true)], &mut tab), 0);
        assert!(!tab.capture_key);
        assert_eq!(read(Vec::new(), &mut tab), 0);
        assert!(!tab.capture_key);
        release(Key::Enter);
        // Other keys are left for the widgets.
        for (other, modifiers) in [
            (Key::Enter, Modifiers::ALT),
            (Key::Enter, Modifiers::COMMAND),
            (Key::Space, Modifiers::NONE),
        ] {
            assert_eq!(read(vec![key(other, modifiers, false)], &mut tab), 1);
            assert!(!tab.capture_key);
            release(other);
        }

        // The key follows the keymap (K3).
        let mut keymap = keymap::Keymap::default();
        keymap.remove(Command::CaptureTestShot, keymap::Shortcut::key(Key::Enter));
        keymap
            .add(Command::CaptureTestShot, keymap::Shortcut::key(Key::Space))
            .unwrap();
        keymap::install(&ctx, keymap);
        assert_eq!(read(vec![enter(false)], &mut tab), 1);
        assert!(!tab.capture_key);
        release(Key::Enter);
        let space = key(Key::Space, Modifiers::NONE, false);
        assert_eq!(read(vec![space], &mut tab), 0);
        assert!(tab.capture_key);
    }

    #[test]
    fn neighboring_rulers_slide_together() {
        // Traded, one gets brighter by what the other loses. Neighboring
        // rulers run opposite ways, so both move the same way on screen.
        let moved = |setting, brighter: f32| -direction(setting) * brighter;
        let px = 26.0;
        assert_eq!(
            moved(Setting::ShutterSpeed, px),
            moved(Setting::Aperture, -px)
        );
        assert_eq!(moved(Setting::Aperture, px), moved(Setting::Iso, -px));
    }

    /// A DSLR's white balance is a list of presets, with a slider for the
    /// color temperature, and a webcam's only a slider (CT1).
    #[test]
    fn dslr_white_balance_lists_presets() {
        let control = |choices: &[&str]| Control {
            setting: Setting::WhiteBalance,
            choices: choices.iter().map(|c| (*c).to_owned()).collect(),
            default: None,
        };
        assert!(has_presets(&control(&["Auto", "Daylight", "5600 K"])));
        assert!(!has_presets(&control(&["2800 K", "5600 K"])));
    }

    /// C13: autofocus aims at the middle of the magnified area, or of the
    /// picture.
    #[test]
    fn autofocus_aims_at_the_magnified_area() {
        let mut tab = CinematographyTab {
            zoom: 1.0,
            ..Default::default()
        };
        let guides = Guides::default();
        assert_eq!(tab.focus_point(1.5, &guides), (0.5, 0.5));
        tab.zoom = 5.0;
        tab.focus = Pos2::new(0.3, 0.7);
        assert_eq!(tab.focus_point(1.5, &guides), (0.3, 0.7));
        // A test shot shown full size is magnified, not live view.
        tab.view = View::Test(1);
        assert_eq!(tab.focus_point(1.5, &guides), (0.5, 0.5));
    }

    /// Color temperature rails show what the white balance does to the
    /// picture, as the simulated camera does it: blue below neutral, white
    /// at it, and amber above (CT1).
    #[test]
    fn white_balance_tints_as_the_picture_turns() {
        let low = white_balance_tint(2800.0);
        assert!(low.b() == 255 && low.r() < 200, "{low:?}");
        let neutral = white_balance_tint(NEUTRAL_KELVIN);
        assert!(neutral.r() > 240 && neutral.g() > 240 && neutral.b() > 230);
        let high = white_balance_tint(10000.0);
        assert!(high.r() == 255 && high.b() < high.r(), "{high:?}");
    }

    #[test]
    fn slider_fill_tracks_deviation_in_either_direction() {
        assert_eq!(slider_fill(Some(5), 5), 5..5);
        assert_eq!(slider_fill(Some(5), 2), 2..5);
        assert_eq!(slider_fill(Some(5), 9), 5..9);
        assert_eq!(slider_fill(None, 3), 0..3);
    }

    #[test]
    fn webcam_groups_leave_dslr_settings_together() {
        assert_eq!(image_group(Setting::Resolution, false), ImageGroup::Image);
        assert_eq!(image_group(Setting::WhiteBalance, false), ImageGroup::Image);
        assert_eq!(image_group(Setting::Resolution, true), ImageGroup::Capture);
        assert_eq!(
            image_group(Setting::FrameAveraging, true),
            ImageGroup::Capture
        );
        assert_eq!(image_group(Setting::Gain, true), ImageGroup::Image);
        assert_eq!(image_group(Setting::Focus, true), ImageGroup::Lens);
        assert_eq!(image_group(Setting::Zoom, true), ImageGroup::Lens);
        assert_eq!(image_group(Setting::FieldOfView, true), ImageGroup::Lens);
        assert_eq!(image_group(Setting::ShowMode, true), ImageGroup::Lens);
        assert_eq!(image_group(Setting::Hdr, true), ImageGroup::Image);
        assert_eq!(image_group(Setting::Tint, true), ImageGroup::Image);
        assert_eq!(image_group(Setting::Vibrance, true), ImageGroup::Image);
    }

    #[test]
    fn ordered_image_settings_are_sliders() {
        assert!(is_slider(Setting::Gain));
        assert!(is_slider(Setting::WhiteBalance));
        assert!(is_slider(Setting::Focus));
        assert!(is_slider(Setting::Zoom));
        assert!(is_slider(Setting::Sharpness));
        assert!(is_slider(Setting::Tint));
        assert!(is_slider(Setting::Vibrance));
        assert!(!is_slider(Setting::Resolution));
        assert!(!is_slider(Setting::FieldOfView));
        assert!(!is_slider(Setting::Hdr));
    }

    #[test]
    fn off_and_on_settings_are_switches() {
        let control = |choices: &[&str]| Control {
            setting: Setting::Hdr,
            choices: choices.iter().map(|c| (*c).to_owned()).collect(),
            default: None,
        };
        assert!(is_switch(&control(&[OFF, ON])));
        assert!(!is_switch(&control(&[ON, OFF])));
        assert!(!is_switch(&control(&["90°", "78°", "65°"])));
    }

    #[test]
    fn tint_runs_from_green_to_magenta() {
        assert_eq!(tint_cast(0.0), TINT_GREEN);
        assert_eq!(tint_cast(0.5), Color32::WHITE);
        assert_eq!(tint_cast(1.0), TINT_MAGENTA);
        let greenish = tint_cast(0.25);
        assert!(greenish.g() > greenish.r() && greenish.r() > TINT_GREEN.r());
        let magentaish = tint_cast(0.75);
        assert!(magentaish.r() > magentaish.g() && magentaish.g() > TINT_MAGENTA.g());
    }

    #[test]
    fn ruler_labels_are_short() {
        assert_eq!(ruler_label("1/125"), "125");
        assert_eq!(ruler_label("f/5.6"), "5.6");
        assert_eq!(ruler_label("1\"3"), "1\"3");
        assert_eq!(ruler_label("400"), "400");
    }

    #[test]
    fn changed_settings_ignore_unrecorded_ones() {
        let mut recorded = CameraSettings::default();
        recorded.set(Setting::Iso, Some("200".into()));
        recorded.set(Setting::Aperture, Some("f/8".into()));
        let mut shot = CameraSettings::default();
        shot.set(Setting::Iso, Some("200".into()));
        shot.set(Setting::ShutterSpeed, Some("1/60".into()));
        assert_eq!(changed_settings(&recorded, &shot), [Setting::Aperture]);
        shot.set(Setting::Aperture, Some("f/8".into()));
        assert!(changed_settings(&recorded, &shot).is_empty());
    }

    #[test]
    fn fit_keeps_aspect_ratio() {
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(300.0, 100.0));
        let frame = fit(rect, 1.5);
        assert_eq!(frame.size(), Vec2::new(150.0, 100.0));
        assert_eq!(frame.center(), rect.center());
        let frame = fit(rect, 4.0);
        assert_eq!(frame.size(), Vec2::new(300.0, 75.0));
    }
}
