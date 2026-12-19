//! The panel of camera controls at the right of the tab, under the scopes,
//! which can be dragged wider (CT1, CT7, CT14).

use eframe::egui::{self, Align, Color32, Layout, Rect, RichText, Stroke, Vec2};

use crate::camera::exposure::Triangle;
use crate::camera::{
    CameraInfo, Cameras, Connection, Control, FocusDrive, FocusStep, OFF, ON, Orientation, Setting,
    kelvin, kelvin_label,
};
use crate::controls::{BUTTON_HEIGHT, ICON_BUTTON_WIDTH, Icon, ToolButton};
use crate::countdown;
use crate::direct::{dim, panel_frame, section_title};
use crate::keymap::{self, Command};
use crate::scopes::{self, Scope};
use crate::theme;
use brick_project::Project;

use super::exposure::ev_text;
use super::slider::slider_row;
use super::test_shots::test_settings;
use super::{Action, CONTROLS_WIDTHS, CinematographyTab, View, panel};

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
pub(super) const ROW_HEIGHT: f32 = 24.0;
/// The width of the autofocus button, as wide as the transport bar's play
/// button, so it stands out in the middle of the focus steps.
const AUTOFOCUS_WIDTH: f32 = 40.0;
/// The space between the focus steps and the labels beside them.
const LABEL_GAP: f32 = 8.0;
/// The lens focus steps from the largest nearer to the largest farther,
/// with autofocus between them (C13).
const FOCUS_STEPS: [FocusStep; 3] = [FocusStep::Large, FocusStep::Medium, FocusStep::Small];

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

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) enum ImageGroup {
    Capture,
    Image,
    Lens,
}

pub(super) fn image_group(setting: Setting, webcam: bool) -> ImageGroup {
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
pub(super) fn is_slider(setting: Setting) -> bool {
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
pub(super) fn is_switch(control: &Control) -> bool {
    control.choices == [OFF, ON]
}

/// Whether a setting's choices mix presets with color temperatures, as a
/// DSLR's white balance does (CT1).
pub(super) fn has_presets(control: &Control) -> bool {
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
pub(super) fn setting_line(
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

/// The camera controls panel at the right of the tab, which can be dragged
/// wider by its left edge (CT14). `width` starts it, and takes its width once
/// the pointer is let go, so it is saved once for each drag.
pub(super) fn controls_panel(
    ui: &mut egui::Ui,
    width: &mut u16,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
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

/// Space under the test shot button, where a countdown's track is drawn
/// (F26).
const COUNTDOWN_TRACK: f32 = 6.0;

impl CinematographyTab {
    /// The camera picker, settings, and test shot button (C5, CT1, CT5, CT7,
    /// CT9, CT10, CT21).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn controls(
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
            camera_picker(ui, cameras, actions);
        });
        let active = project.active().map(brick_project::TakeId::shot_id);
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
            .map(brick_project::Shot::key)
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
        }
        if cameras.is_connected() {
            let mounted = active_shot
                .and_then(brick_project::Shot::orientation)
                .unwrap_or_else(|| cameras.orientation());
            ui.add_enabled_ui(enabled, |ui| orientation(ui, mounted, actions));
        }

        if let Some(test) = self.view.test().and_then(|n| active_shot?.test(n)) {
            ui.add_space(20.0);
            ui.add_enabled_ui(!self.flicker.running(), |ui| {
                test_settings(
                    ui,
                    test,
                    active_shot.map(brick_project::Shot::camera),
                    actions,
                );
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

    pub(super) fn ev_button(&mut self, ui: &mut egui::Ui, exposure: Option<i32>) {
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

    /// The test shot button docked at the foot of the controls, or the
    /// flicker test's progress while it runs (CT5, CT15, F26). It is outside
    /// the scrolling settings, so it is always in reach.
    pub(super) fn capture_dock(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        cameras: &Cameras,
        actions: &mut Vec<Action>,
    ) {
        let active_shot = project
            .active()
            .map(brick_project::TakeId::shot_id)
            .and_then(|id| project.shot(id));
        let usable = cameras.is_connected() && active_shot.is_some();
        let capturing = cameras.is_capturing();
        let next = active_shot
            .filter(|_| usable)
            .map(brick_project::Shot::next_test);
        egui::Panel::bottom("cinematography_capture")
            .resizable(false)
            .frame(egui::Frame::new().inner_margin(egui::Margin {
                top: 14,
                ..Default::default()
            }))
            .show(ui, |ui| {
                // Laid out in a child of a fixed width, so a row a little
                // too long cannot widen the panel, as the settings, which
                // scroll, never do (CT14).
                let width = ui.available_width();
                let area = Rect::from_min_size(ui.cursor().min, Vec2::new(width, f32::INFINITY));
                let mut dock = ui.new_child(egui::UiBuilder::new().max_rect(area));
                self.dock_contents(&mut dock, next, usable, capturing, actions);
                ui.allocate_space(Vec2::new(width, dock.min_rect().height()));
            });
        self.flicker.advance(usable && !capturing, actions);
    }

    /// The dock's title, with the test shot taken next, and its button.
    fn dock_contents(
        &mut self,
        ui: &mut egui::Ui,
        next: Option<u32>,
        usable: bool,
        capturing: bool,
        actions: &mut Vec<Action>,
    ) {
        ui.horizontal(|ui| {
            ui.label(section_title(&t!("cine-test-shot")));
            // The test shot the button takes, as the scopes name the
            // picture they read.
            if let Some(number) = next {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(dim(t!("cine-test-shot-number", number = number)).size(11.0));
                });
            }
        });
        ui.add_space(4.0);
        if self.flicker.running() {
            self.flicker.progress(ui);
        } else {
            self.capture_button(ui, usable, capturing, actions);
        }
        // Room for the countdown's track, kept so nothing moves.
        ui.add_space(COUNTDOWN_TRACK);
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
        // The delay left, drawn under the button as the flicker test draws
        // its progress (F26).
        if let Some(countdown) = &self.countdown {
            let button = capture.rect.union(arrow.rect);
            let track = Rect::from_min_max(
                button.left_bottom() + Vec2::new(0.0, COUNTDOWN_TRACK - 2.0),
                button.right_bottom() + Vec2::new(0.0, COUNTDOWN_TRACK),
            );
            ui.painter().rect_filled(track, 0.0, theme::border());
            ui.painter().rect_filled(
                track.split_left_right_at_fraction(countdown.remaining()).0,
                0.0,
                theme::brick_hover(),
            );
            ui.ctx().request_repaint();
        }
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
}
