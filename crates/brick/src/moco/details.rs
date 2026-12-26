//! The MOCO tab's details at the right: a small monitor of live view, or of
//! the preview at the playhead, where the rig is, and the places all of it
//! is sent together, and under them the selected axis, for a motor where it
//! is and jogging it (MC10), and its key, or where it is at the playhead
//! (MC2-MC6).

use std::collections::BTreeMap;

use eframe::egui::{self, Align, Align2, Color32, Layout, Pos2, Rect, Sense, Stroke};

use super::jog::Keyed;
use super::*;
use crate::audio_tab::preview_size;
use crate::camera::Connection;
use crate::cinematography::{fit, live_monitor};
use crate::controls::{BUTTON_HEIGHT, ICON_BUTTON_WIDTH, dial, position_slider};
use crate::direct::section_title;
use crate::lighting::{VALUE_HEIGHT, VALUE_WIDTH, badge, details_card, field_line};
use brick_moco::Link;
use brick_moco::RigStatus as Status;
use brick_moco::protocol::Motion;
use brick_project::{MOTORS, SETTLE_TIMES, STEPS};

/// The most of the details' height the monitor takes, so the timeline and
/// the keys stay the tab's focus (MC3).
const MONITOR_SHARE: f32 = 0.36;

/// Size of the dial beside the selected axis's name.
const HEADER_DIAL: f32 = 44.0;

/// Width of the button setting home and zero, beside those going there.
const SET_WIDTH: f32 = 48.0;

/// Space between the buttons that set and send the whole rig.
pub(super) const GRID_GAP: f32 = 4.0;

impl MocoTab {
    /// The monitor and where the rig is, above the selected axis and its
    /// key, or where it is at the playhead (MC3-MC5).
    pub(super) fn details(
        &mut self,
        ui: &mut egui::Ui,
        axes: &[Axis],
        moco: &ShotMoco,
        cameras: &mut Cameras,
        rig: &mut Rig,
        changes: &mut Vec<Change>,
    ) {
        self.monitor(ui, cameras);
        ui.add_space(4.0);
        let points = Points::of(axes, rig);
        let busy = self.rig_status(ui, &points, rig);
        self.points(ui, &points, busy, rig);
        ui.add_space(6.0);
        ui.separator();
        ui.add_space(4.0);
        let Some(axis) = self.target_axis(axes).cloned() else {
            ui.add(egui::Label::new(dim(t!("moco-add-axis-first"))).wrap());
            return;
        };
        theme::scroll_panel(ui, |ui| {
            self.axis_header(ui, &axis, moco, Movers { cameras, rig });
            let taking = self.previewing();
            if self.setup {
                ui.add_space(6.0);
                ui.add_enabled_ui(!taking, |ui| {
                    details_card(ui, |ui| self.axis_settings(ui, &axis, rig, changes));
                });
            }
            let frame = self.playhead_frame();
            let all = (points.count() > 1).then(|| jog::pose(axes, moco, rig, frame).map(|_| ()));
            match jog::motor_card(
                ui,
                &axis,
                rig,
                (&mut self.jog, &mut self.zeros),
                (busy, taking),
                all,
            ) {
                Some(Keyed::This(value)) => changes.push(Change::Put {
                    axis: axis.id,
                    from: None,
                    key: MocoKey {
                        frame,
                        value,
                        fade: moco.key(axis.id, frame).map_or(Fade::default(), |k| k.fade),
                    },
                }),
                Some(Keyed::All) => {
                    self.commands.push(Command::MocoKeyAll);
                    ui.ctx().request_repaint();
                }
                None => {}
            }
            ui.add_space(6.0);
            if taking {
                ui.disable();
            }
            let selected = self.key.and_then(|frame| moco.key(axis.id, frame)).copied();
            let movers = Movers { cameras, rig };
            match selected {
                Some(key) => self.key_details(ui, &axis, moco, key, movers, changes),
                None => self.playhead_details(ui, &axis, moco, movers),
            }
        });
    }

    /// The frames the preview took, from the first and up to the last, once
    /// it is done and has some (MC6).
    fn recorded(&self) -> Option<(usize, usize)> {
        self.preview
            .as_ref()
            .filter(|preview| !preview.taking() && preview.at() > preview.from)
            .map(|preview| (preview.from, preview.at()))
    }

    /// Plays the frames the preview took over and over, or stops (MC6).
    fn loop_button(&mut self, ui: &mut egui::Ui) {
        let (Some((from, end)), Some(preview)) = (self.recorded(), &mut self.preview) else {
            return;
        };
        let looping = preview.replay.is_some() && preview.replay == self.timeline.playing;
        let (icon, label, hint) = if looping {
            (Icon::Stop, t!("moco-loop-stop"), t!("moco-loop-stop-hint"))
        } else {
            (
                Icon::Loop,
                t!("moco-loop-preview"),
                t!("moco-loop-preview-hint"),
            )
        };
        if ui
            .add(ToolButton::icon_text(icon, label).framed())
            .on_hover_text(hint)
            .clicked()
        {
            if looping {
                self.timeline.playing = None;
            } else {
                self.timeline.play_from(from, end);
                self.timeline.reveal = true;
            }
            preview.replay = self.timeline.playing;
            ui.ctx().request_repaint();
        }
    }

    /// Live view, framed in brick red (U6), or the frame the preview took
    /// at the playhead, small at the top of the details (MC3, MC6).
    fn monitor(&mut self, ui: &mut egui::Ui, cameras: &mut Cameras) {
        let ctx = ui.ctx().clone();
        let live = cameras.live_texture(&ctx).cloned();
        let playhead = self.timeline.playhead;
        let taking = self
            .preview
            .as_ref()
            .is_some_and(super::preview::Preview::taking);
        let previewed = if taking {
            None
        } else {
            self.preview
                .as_mut()
                .and_then(|preview| preview.texture(&ctx, playhead))
                .cloned()
        };
        ui.horizontal(|ui| {
            ui.label(section_title(&if previewed.is_some() {
                t!("moco-monitor-preview", frame = playhead + 1)
            } else {
                t!("live-view")
            }));
            if let Some((from, end)) = self.recorded() {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        dim(t!("moco-recorded-range", first = from + 1, last = end)).size(12.0),
                    );
                });
            }
        });
        ui.add_space(4.0);
        let shown = previewed.as_ref().or(live.as_ref());
        let aspect = shown.map_or(3.0 / 2.0, eframe::egui::TextureHandle::aspect_ratio);
        let size = preview_size(
            ui.available_width(),
            aspect,
            ui.available_height() * MONITOR_SHARE,
        );
        let (area, _) = ui.allocate_exact_size(size, Sense::hover());
        let painter = ui.painter_at(area);
        painter.rect_filled(area, 0.0, theme::surface());
        if let Some(texture) = &previewed {
            let whole = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
            let frame = fit(area, texture.aspect_ratio());
            painter.image(texture.id(), frame, whole, Color32::WHITE);
            painter.rect_stroke(
                frame,
                0.0,
                Stroke::new(1.0, theme::border()),
                egui::StrokeKind::Inside,
            );
            return;
        }
        live_monitor(&painter, area, live.as_ref(), cameras);
    }

    /// Where the rig is, or how far a preview has got, on one line that
    /// keeps its place, with Stop Rig at its right while a motor moves, or
    /// else looping the preview once there is one, and a band under it for
    /// how far along it is (MC5, MC6, MC9). Returns whether motors have been
    /// moving for long enough to show it.
    fn rig_status(&mut self, ui: &mut egui::Ui, points: &Points, rig: &mut Rig) -> bool {
        let taking = self.preview.as_ref().filter(|preview| preview.taking());
        // A single step is over in a blink, so what shows only while the rig
        // moves fades in rather than flashing with every step.
        let shown = ui.ctx().animate_bool_with_time(
            egui::Id::unique("moco_rig_moving"),
            points.moving,
            0.2,
        );
        let busy = points.moving && shown >= 1.0;
        let mut detail = None;
        let mut progress = None;
        let status = rig.status();
        let (state, text) = if let Some(preview) = taking {
            let (taken, of) = preview.progress();
            progress = Some(taken as f32 / of.max(1) as f32);
            detail = Some(match status {
                Status::Moving { left, .. } => t!(
                    "moco-preview-moving",
                    frame = preview.at() + 1,
                    seconds = format!("{:.1}", left.as_secs_f32())
                ),
                _ => t!("moco-preview-taking", frame = preview.at() + 1),
            });
            (
                Dot::Lit,
                t!("moco-preview-progress", taken = taken, of = of),
            )
        } else {
            match (status, rig.frame()) {
                (Status::Moving { left, total }, Some(frame)) => {
                    let share = left.as_secs_f32() / total.as_secs_f32().max(f32::EPSILON);
                    progress = Some(1.0 - share.clamp(0.0, 1.0));
                    (
                        Dot::Lit,
                        t!(
                            "moco-rig-moving",
                            frame = frame,
                            seconds = format!("{:.1}", left.as_secs_f32())
                        ),
                    )
                }
                (Status::InPosition, Some(frame)) => {
                    (Dot::Full, t!("moco-rig-in-position", frame = frame))
                }
                (Status::Blocked, Some(frame)) => {
                    // Said once, where the notice under it says why.
                    detail = rig.blocked().filter(|why| !points.missing.contains(why));
                    (Dot::Lit, t!("moco-rig-blocked", frame = frame))
                }
                _ if busy => (Dot::Lit, t!("moco-rig-jogging")),
                _ if !points.missing.is_empty() => (Dot::Lit, t!("moco-rig-not-ready")),
                _ => (Dot::Ring, t!("moco-rig-idle")),
            }
        };
        let taking = taking.is_some();
        ui.horizontal(|ui| {
            ui.set_min_height(BUTTON_HEIGHT);
            status_dot(ui, state);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                // Always there while a preview drives the rig from frame to
                // frame, so it is never missed between two of them.
                if points.moving || (taking && !points.groups.is_empty()) {
                    ui.scope(|ui| {
                        if !taking {
                            ui.multiply_opacity(shown);
                        }
                        let stop = ToolButton::icon_text(Icon::Stop, t!("moco-stop-rig"));
                        if ui
                            .add(stop.primary())
                            .on_hover_text(t!("moco-stop-rig-hint"))
                            .clicked()
                        {
                            rig.stop();
                        }
                    });
                } else {
                    self.loop_button(ui);
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add(egui::Label::new(RichText::new(text).size(13.0)).truncate());
                });
            });
        });
        // The band keeps its room at rest, so nothing under it moves.
        let (band, _) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 2.0), Sense::hover());
        if let Some(share) = progress {
            ui.painter().rect_filled(band, 0.0, theme::border());
            let had = egui::vec2(band.width() * share, band.height());
            ui.painter().rect_filled(
                Rect::from_min_size(band.min, had),
                0.0,
                theme::brick_hover(),
            );
        }
        if let Some(detail) = detail {
            ui.add(egui::Label::new(dim(detail).size(12.0)).wrap());
            ui.add_space(2.0);
        }
        if points.moving {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(30));
        }
        busy
    }

    /// Home and zero, which every motor of the rig is set to or sent to
    /// together, or what keeps the rig from them, with the way to the
    /// Controllers dialog (MC9, MC10).
    fn points(&mut self, ui: &mut egui::Ui, points: &Points, busy: bool, rig: &mut Rig) {
        if points.groups.is_empty() {
            return;
        }
        if !points.missing.is_empty() {
            details_card(ui, |ui| {
                for why in &points.missing {
                    ui.add(egui::Label::new(RichText::new(why).size(13.0)).wrap());
                }
                ui.add_space(6.0);
                let open = ToolButton::icon_text(Icon::MocoRig, t!("moco-open-controllers"));
                if ui
                    .add(open.framed().min_width(ui.available_width()))
                    .on_hover_text(t!("moco-controllers-hint"))
                    .clicked()
                {
                    self.controllers = Some(controller::Dialog::new());
                }
            });
            return;
        }
        let taking = self.previewing();
        let enabled = !busy && !taking;
        ui.scope(|ui| {
            points.row(ui, enabled, rig, &mut self.zeros);
            self.zeros.show(ui, enabled, rig);
        });
    }

    /// The selected axis: a dial of where it is along its range, its name,
    /// what moves it, and buttons to change and remove it, and whether the
    /// rig cannot move it now (MC2).
    fn axis_header(&mut self, ui: &mut egui::Ui, axis: &Axis, moco: &ShotMoco, movers: Movers<'_>) {
        let reachable = movers.rig.reachable(axis, movers.cameras);
        let buttons = 2.0 * ICON_BUTTON_WIDTH + GRID_GAP;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = GRID_GAP;
            let range = axis.range();
            let at = movers
                .rig
                .current(axis, movers.cameras)
                .filter(|_| reachable)
                .or_else(|| moco.value(axis.id, self.playhead_frame()));
            let icon = match axis.kind {
                AxisKind::Focus => Icon::Camera,
                AxisKind::Motor => Icon::MocoRig,
            };
            let share = |at| egui::remap_clamp(at, range.clone(), 0.0..=1.0);
            dial(ui, HEADER_DIAL, icon, share(0.0), at.map(share));
            ui.add_space(6.0);
            let width = (ui.available_width() - buttons - GRID_GAP).max(80.0);
            ui.allocate_ui_with_layout(
                egui::vec2(width, HEADER_DIAL),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_width(width);
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.add(
                        egui::Label::new(RichText::new(&axis.name).strong().size(19.0)).truncate(),
                    );
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let (kind, on) = match &axis.motor {
                            Some(motor) => (
                                t!("moco-motor-item", number = motor.axis),
                                if motor.controller.is_empty() {
                                    t!("moco-motor-no-controller-picked")
                                } else {
                                    motor.controller.clone()
                                },
                            ),
                            None => (
                                kind_name(axis.kind),
                                match movers.cameras.connection() {
                                    Connection::Connected(info) | Connection::Connecting(info) => {
                                        info.name.clone()
                                    }
                                    Connection::None | Connection::Lost(..) => {
                                        t!("no-camera-connected")
                                    }
                                },
                            ),
                        };
                        badge(ui, &kind);
                        ui.add(egui::Label::new(dim(on).size(12.0)).truncate());
                    });
                },
            );
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                let remove = t!("moco-remove-axis");
                if ui
                    .add(ToolButton::icon(Icon::Trash, remove.clone()))
                    .on_hover_text(format!("{remove}\n{}", t!("moco-remove-axis-hint")))
                    .clicked()
                {
                    self.removing = Some(axis.id);
                }
                let settings = t!("moco-axis-settings");
                if ui
                    .add(ToolButton::icon(Icon::Pencil, settings.clone()).toggle(self.setup))
                    .on_hover_text(format!("{settings}\n{}", t!("moco-axis-settings-hint")))
                    .clicked()
                {
                    self.setup = !self.setup;
                }
            });
        });
        if !reachable {
            let why = match axis.kind {
                AxisKind::Motor => t!("moco-motor-keys-wait"),
                AxisKind::Focus if !movers.cameras.is_connected() => t!("moco-no-camera"),
                AxisKind::Focus if movers.cameras.drives_focus() => t!("moco-focus-relative"),
                AxisKind::Focus => t!("moco-focus-unsupported"),
            };
            ui.add_space(4.0);
            ui.add(egui::Label::new(dim(why).size(12.0)).wrap());
        }
    }

    /// What is set once for an axis: its name, how long it takes to settle,
    /// and which motor it is (MC2, MC5, MC10).
    fn axis_settings(
        &mut self,
        ui: &mut egui::Ui,
        axis: &Axis,
        rig: &Rig,
        changes: &mut Vec<Change>,
    ) {
        // Every field is as tall as the others, menus included.
        ui.spacing_mut().interact_size.y = VALUE_HEIGHT;
        // The name is saved once typing ends.
        let mut name = match &self.naming {
            Some((id, name)) if *id == axis.id => name.clone(),
            _ => axis.name.clone(),
        };
        let mut done = false;
        field_line(ui, &t!("name"), |ui| {
            let response = ui.add_sized(
                [2.0 * VALUE_WIDTH, VALUE_HEIGHT],
                egui::TextEdit::singleline(&mut name).align(Align2::LEFT_CENTER),
            );
            done = response.lost_focus();
        });
        if done {
            self.naming = None;
            if name.trim() != axis.name {
                changes.push(Change::SetAxis(Axis {
                    name: name.trim().to_owned(),
                    ..axis.clone()
                }));
            }
        } else if name != axis.name {
            self.naming = Some((axis.id, name));
        }
        if let Some(motor) = &axis.motor {
            motor_settings(ui, axis, motor, rig, changes);
        }
        let mut settle = axis.settle;
        field_line(ui, &t!("moco-axis-settle"), |ui| {
            ui.add_sized(
                [VALUE_WIDTH, VALUE_HEIGHT],
                egui::DragValue::new(&mut settle)
                    .range(SETTLE_TIMES)
                    .speed(0.05)
                    .max_decimals(1)
                    .suffix(" s"),
            )
            .on_hover_text(t!("moco-axis-settle-hint"));
        });
        if settle != axis.settle {
            changes.push(Change::SetAxis(Axis {
                settle,
                ..axis.clone()
            }));
        }
    }

    /// The selected key: its frame, its position,
    /// and an action to remove it (MC4).
    fn key_details(
        &mut self,
        ui: &mut egui::Ui,
        axis: &Axis,
        moco: &ShotMoco,
        key: MocoKey,
        movers: Movers<'_>,
        changes: &mut Vec<Change>,
    ) {
        let mut edited = key;
        ui.horizontal(|ui| {
            ui.set_min_height(BUTTON_HEIGHT);
            ui.label(section_title(&t!("key-section")));
            ui.add_space(4.0);
            ui.add_sized(
                [VALUE_WIDTH + 20.0, VALUE_HEIGHT],
                frame_field(&mut edited.frame),
            )
            .on_hover_text(t!("lighting-frame-hint"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let hint = keymap::hint(ui.ctx(), Command::MocoRemove, t!("remove-key-hint"));
                let remove = t!("remove-key");
                if ui
                    .add(ToolButton::icon(Icon::Trash, remove.clone()))
                    .on_hover_text(format!("{remove}\n{hint}"))
                    .clicked()
                {
                    changes.push(Change::Remove {
                        axis: axis.id,
                        frame: key.frame,
                    });
                }
            });
        });
        ui.add_space(4.0);
        value_card(ui, axis, &mut edited.value, movers, None);
        if edited != key {
            self.hold(moco, axis.id, key.frame, edited);
        }
    }

    /// Where the axis is at the playhead with no key selected, with the
    /// same slider as a key's, so changing it keys the axis on the
    /// playhead's frame and selects that key (MC4).
    fn playhead_details(
        &mut self,
        ui: &mut egui::Ui,
        axis: &Axis,
        moco: &ShotMoco,
        movers: Movers<'_>,
    ) {
        let frame = self.playhead_frame();
        let keyed = moco.key(axis.id, frame).copied();
        ui.horizontal(|ui| {
            ui.set_min_height(BUTTON_HEIGHT);
            ui.label(section_title(&t!("frame-number", frame = frame)));
            if keyed.is_none() {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(dim(t!("moco-axis-unkeyed")).size(12.0));
                });
            }
        });
        ui.add_space(4.0);
        let mut key = self.position_key(axis, moco, movers);
        let value = key.value;
        let hint = keyed.is_none().then(|| t!("moco-playhead-hint"));
        value_card(ui, axis, &mut key.value, movers, hint);
        if key.value != value {
            self.hold(moco, axis.id, frame, key);
        }
    }
}

/// The dot leading the line that says where the rig is.
#[derive(Clone, Copy)]
enum Dot {
    /// At rest nowhere in particular.
    Ring,
    /// Where it was sent.
    Full,
    /// On its way, or kept from getting there.
    Lit,
}

fn status_dot(ui: &mut egui::Ui, dot: Dot) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(8.0, BUTTON_HEIGHT), Sense::hover());
    let (center, radius) = (rect.center(), 4.0);
    match dot {
        Dot::Ring => {
            let ring = Stroke::new(1.5, theme::text_dim());
            ui.painter().circle_stroke(center, radius - 0.75, ring);
        }
        Dot::Full => {
            ui.painter().circle_filled(center, radius, theme::text());
        }
        Dot::Lit => {
            ui.painter()
                .circle_filled(center, radius, theme::brick_hover());
        }
    }
}

/// Half of `ui`'s width, less the space between two buttons side by side.
pub(super) fn half_width(ui: &egui::Ui) -> f32 {
    (ui.available_width() - GRID_GAP) / 2.0
}

/// A position in a card, typed and on a slider across the axis's range,
/// which a double click returns to the middle, in whole steps, with a mark
/// over the slider where the rig is now (MC4). It is under one id whether
/// it is a key's or the playhead's, so a slider dragged on the playhead
/// keeps being dragged once its change has keyed the frame.
fn value_card(
    ui: &mut egui::Ui,
    axis: &Axis,
    value: &mut f32,
    movers: Movers<'_>,
    note: Option<String>,
) {
    let id = ui.make_persistent_id("moco_value_card");
    ui.scope_builder(egui::UiBuilder::new().scope_id(id), |ui| {
        details_card(ui, |ui| {
            value_field(ui, axis, value, movers);
            if let Some(note) = note {
                ui.add_space(6.0);
                ui.add(egui::Label::new(dim(note).size(12.0)).wrap());
            }
        });
    });
}

fn value_field(ui: &mut egui::Ui, axis: &Axis, value: &mut f32, movers: Movers<'_>) {
    let unit = MotorUnit::for_axis(axis, movers.rig);
    let range = axis.range();
    let (label, near, far, hint, suffix) = match axis.kind {
        AxisKind::Focus => (
            t!("moco-axis-focus"),
            t!("focus-near"),
            t!("focus-far"),
            t!("moco-focus-field-hint"),
            "%".to_owned(),
        ),
        AxisKind::Motor => (
            t!("moco-motor-position"),
            format_value(axis, *range.start(), unit.as_ref()),
            format_value(axis, *range.end(), unit.as_ref()),
            t!("moco-motor-field-hint"),
            String::new(),
        ),
    };
    // The rail covers the whole range. Keep the number precise even for
    // motors with millions of steps. The row is laid out right to left.
    field_line(ui, &label, |ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        let nudge = |ui: &mut egui::Ui, value: &mut f32, increase: bool| {
            let (label, command) = if increase {
                ("+", Command::MocoIncrease)
            } else {
                ("−", Command::MocoDecrease)
            };
            let next = stepped(axis, *value, command);
            let hint = match (axis.kind, increase) {
                (AxisKind::Focus, true) => t!("moco-focus-plus"),
                (AxisKind::Focus, false) => t!("moco-focus-minus"),
                (AxisKind::Motor, true) => t!("moco-position-plus"),
                (AxisKind::Motor, false) => t!("moco-position-minus"),
            };
            let button = egui::Button::new(label).min_size(Vec2::splat(VALUE_HEIGHT));
            if ui
                .add_enabled(next != *value, button)
                .on_hover_text(keymap::hint(ui.ctx(), command, hint))
                .clicked()
            {
                *value = next;
            }
        };
        nudge(ui, value, true);
        ui.add_sized(
            [VALUE_WIDTH + 20.0, VALUE_HEIGHT],
            MotorUnit::field(
                unit.as_ref(),
                egui::DragValue::new(value)
                    .range(range.clone())
                    .max_decimals(0)
                    .speed(0.25)
                    .suffix(suffix),
            ),
        )
        .on_hover_text(hint);
        nudge(ui, value, false);
    });
    ui.add_space(4.0);
    let now = movers
        .rig
        .current(axis, movers.cameras)
        .filter(|_| movers.rig.reachable(axis, movers.cameras));
    let response = position_slider(ui, value, range, now)
        .interact(Sense::click())
        .on_hover_text(if now.is_some() {
            format!("{}\n{}", t!("moco-value-hint"), t!("moco-value-now-hint"))
        } else {
            t!("moco-value-hint")
        });
    if response.double_clicked() {
        *value = axis.middle();
    }
    ui.horizontal(|ui| {
        ui.label(dim(near).size(11.0));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(dim(far).size(11.0));
        });
    });
    *value = axis.clamp(*value);
}

/// A motor's controller, which of its axes it is, and the steps its lane
/// runs between (MC9, MC10).
fn motor_settings(
    ui: &mut egui::Ui,
    axis: &Axis,
    motor: &Motor,
    rig: &Rig,
    changes: &mut Vec<Change>,
) {
    let mut edited = motor.clone();
    let unit = MotorUnit::for_axis(axis, rig);
    field_line(ui, &t!("moco-motor-controller"), |ui| {
        // The controllers connected by name, and the one it is on.
        let mut names: Vec<String> = rig
            .controllers()
            .all()
            .filter_map(brick_moco::Controller::name)
            .collect();
        if !motor.controller.is_empty() {
            names.push(motor.controller.clone());
        }
        names.sort();
        names.dedup();
        let shown = if motor.controller.is_empty() {
            t!("moco-motor-controller-none")
        } else {
            motor.controller.clone()
        };
        egui::ComboBox::from_id_salt(("moco_motor_controller", axis.id))
            .selected_text(shown)
            .width(VALUE_WIDTH * 2.0)
            .show_ui(ui, |ui| {
                for name in names {
                    let picked = edited.controller == name;
                    if ui.selectable_label(picked, name.as_str()).clicked() {
                        edited.controller = name;
                    }
                }
            })
            .response
            .on_hover_text(t!("moco-motor-controller-hint"));
    });
    field_line(ui, &t!("moco-motor-number"), |ui| {
        ui.add_sized(
            [VALUE_WIDTH, VALUE_HEIGHT],
            egui::DragValue::new(&mut edited.axis).range(MOTORS),
        )
        .on_hover_text(t!("moco-motor-number-hint"));
    });
    // Right to left, as a field's values are laid out: the highest last.
    field_line(ui, &t!("moco-motor-lane"), |ui| {
        let speed = ((motor.max - motor.min) / 200.0).max(1.0);
        ui.add_sized(
            [VALUE_WIDTH, VALUE_HEIGHT],
            MotorUnit::field(
                unit.as_ref(),
                egui::DragValue::new(&mut edited.max)
                    .range(motor.min + 1.0..=*STEPS.end())
                    .max_decimals(0)
                    .speed(speed),
            ),
        )
        .on_hover_text(t!("moco-motor-lane-hint"));
        ui.label(dim(t!("moco-motor-lane-to")));
        ui.add_sized(
            [VALUE_WIDTH, VALUE_HEIGHT],
            MotorUnit::field(
                unit.as_ref(),
                egui::DragValue::new(&mut edited.min)
                    .range(*STEPS.start()..=motor.max - 1.0)
                    .max_decimals(0)
                    .speed(speed),
            ),
        )
        .on_hover_text(t!("moco-motor-lane-hint"));
    });
    if edited != *motor {
        changes.push(Change::SetAxis(Axis {
            motor: Some(edited),
            ..axis.clone()
        }));
    }
}

/// The rig's motors on each controller, and whether they can all be set and
/// sent together (MC10).
pub(super) struct Points {
    /// Each controller's motors, by its name.
    groups: BTreeMap<String, Vec<u8>>,
    /// Where each controller's motors were called home.
    homes: BTreeMap<String, BTreeMap<u8, i64>>,
    /// Why some motors cannot be moved, each reason once.
    pub(super) missing: Vec<String>,
    /// Whether every controller keeps the points when it is unplugged.
    persistent: bool,
    /// Whether every motor has a home its limits let it reach.
    home_ok: bool,
    /// Whether every motor's limits let it reach 0.
    zero_ok: bool,
    pub(super) moving: bool,
}

impl Points {
    pub(super) fn of(axes: &[Axis], rig: &Rig) -> Points {
        let mut points = Points {
            groups: BTreeMap::new(),
            homes: BTreeMap::new(),
            missing: Vec::new(),
            persistent: true,
            home_ok: true,
            zero_ok: true,
            moving: rig
                .controllers()
                .all()
                .any(|c| c.snapshot().motion != Motion::Idle),
        };
        for motor in axes.iter().filter_map(|a| a.motor.as_ref()) {
            points
                .groups
                .entry(motor.controller.clone())
                .or_default()
                .push(motor.axis);
        }
        let mut missing = Vec::new();
        for (name, motors) in &points.groups {
            let snapshot = match rig.controller(name) {
                Ok(controller) => controller.snapshot(),
                Err(why) => {
                    missing.push(why);
                    continue;
                }
            };
            if snapshot.link != Link::Connected {
                missing.push(t!("moco-error-not-connected"));
                continue;
            }
            points.persistent &= snapshot.persistent_points;
            let mut targets = BTreeMap::new();
            for axis in motors {
                let Some(config) = snapshot
                    .axes
                    .get(axis)
                    .filter(|c| c.ready && snapshot.positions.contains_key(axis))
                else {
                    missing.push(t!("moco-motor-not-ready-detail", number = *axis));
                    continue;
                };
                let range = config.min..=config.max;
                points.zero_ok &= range.contains(&0);
                match snapshot.home.get(axis).filter(|at| range.contains(*at)) {
                    Some(&at) => {
                        targets.insert(*axis, at);
                    }
                    None => points.home_ok = false,
                }
            }
            points.homes.insert(name.clone(), targets);
        }
        for why in missing {
            if !points.missing.contains(&why) {
                points.missing.push(why);
            }
        }
        points
    }

    /// How many motors the project has.
    fn count(&self) -> usize {
        self.groups.values().map(Vec::len).sum()
    }

    /// Going to home and to zero, and a menu setting them, so neither is set
    /// by a click meant to go there. They work while `enabled`.
    fn row(&self, ui: &mut egui::Ui, enabled: bool, rig: &mut Rig, zeros: &mut Zeros) {
        ui.spacing_mut().item_spacing = egui::Vec2::splat(GRID_GAP);
        ui.horizontal(|ui| {
            let width = (ui.available_width() - SET_WIDTH - 2.0 * GRID_GAP) / 2.0;
            let zero = self
                .groups
                .iter()
                .map(|(name, motors)| (name.clone(), motors.iter().map(|&a| (a, 0)).collect()))
                .collect();
            for (go, hint, reachable, unreachable, targets) in [
                (
                    t!("moco-go-home"),
                    t!("moco-go-home-hint"),
                    self.home_ok,
                    t!("moco-go-home-disabled"),
                    &self.homes,
                ),
                (
                    t!("moco-go-zero"),
                    t!("moco-go-zero-hint"),
                    self.zero_ok,
                    t!("moco-go-zero-disabled"),
                    &zero,
                ),
            ] {
                let button = ToolButton::text(go).framed().min_width(width);
                let go = ui
                    .add_enabled(enabled && reachable, button)
                    .on_hover_text(hint);
                let go = if reachable {
                    go
                } else {
                    go.on_disabled_hover_text(unreachable)
                };
                // Never taken while a motor moves, even for the moment
                // before the buttons show it.
                if go.clicked() && !self.moving {
                    rig.forget();
                    for (name, targets) in targets {
                        if let Some(controller) = rig.controllers_mut().named_mut(name) {
                            controller.move_to(targets.clone());
                        }
                    }
                    ui.ctx().request_repaint();
                }
            }
            let button = ToolButton::text(t!("moco-set-points"))
                .framed()
                .min_width(SET_WIDTH);
            let set = ui
                .add_enabled(enabled, button)
                .on_hover_text(t!("moco-set-points-hint"));
            egui::Popup::menu(&set).show(|ui| {
                let enabled = enabled && !self.moving;
                if ui
                    .add_enabled(enabled, egui::Button::new(t!("moco-set-home")))
                    .on_hover_text(t!("moco-set-home-hint"))
                    .clicked()
                {
                    for (name, motors) in &self.groups {
                        if let Ok(controller) = rig.controller(name) {
                            controller.set_home(motors.iter().copied());
                        }
                    }
                }
                let zero = egui::Button::new(t!("moco-set-rig-zero"));
                let zero = ui
                    .add_enabled(enabled && self.zero_ok, zero)
                    .on_hover_text(t!("moco-set-rig-zero-hint"));
                let zero = if self.zero_ok {
                    zero
                } else {
                    zero.on_disabled_hover_text(t!("moco-go-zero-disabled"))
                };
                if zero.clicked() {
                    zeros.zero(rig, None, &self.groups);
                }
            });
        });
        if !self.persistent {
            ui.add(egui::Label::new(dim(t!("moco-points-volatile")).size(12.0)).wrap());
        }
    }
}
