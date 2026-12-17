//! Shutter speed, aperture, and ISO as rulers on one scale of stops, one of
//! which can be locked (CT9, CT10).

use eframe::egui::{self, Align, Align2, FontId, Layout, Pos2, Rect, Sense, Stroke, Vec2};

use crate::camera::exposure::{Change, Scale, Triangle, format_stops, partner, thirds};
use crate::camera::{CameraSettings, Cameras, Control, Setting};
use crate::controls::Icon;
use crate::theme;

use super::{Action, CinematographyTab, Drag, panel};

/// Width of a third of a stop on the exposure rulers.
const THIRD_WIDTH: f32 = 16.0;
pub(super) const RULER_HEIGHT: f32 = 42.0;
/// Height of the gap between rulers that trades the two (CT10).
const PAIR_HEIGHT: f32 = 24.0;
/// Width of the lock beside each exposure ruler.
const LOCK_WIDTH: f32 = 22.0;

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
pub(super) fn direction(setting: Setting) -> f32 {
    if setting == Setting::Aperture {
        1.0
    } else {
        -1.0
    }
}

/// A value as short as it can be written on a ruler: `60` for 1/60, `5.6`
/// for f/5.6.
pub(super) fn ruler_label(value: &str) -> &str {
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
pub(super) fn ruler(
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
pub(super) fn ev_text(offset: i32) -> String {
    let sign = if offset < 0 { "-" } else { "+" };
    t!("cine-ev", stops = format!("{sign}{}", format_stops(offset)))
}

impl CinematographyTab {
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
    pub(super) fn exposure(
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
                            self.ev_button(ui, exposure);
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
