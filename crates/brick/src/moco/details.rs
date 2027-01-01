//! The MOCO tab's details at the right: a small monitor of live view, or of
//! the preview at the playhead, where the rig is, and the places all of it
//! is sent together, and under them the selected axis, for a motor where it
//! is and jogging it (MC10), and its key, or where it is at the playhead
//! (MC2-MC6).

use std::collections::BTreeMap;

use eframe::egui::{self, Align, Align2, Color32, Layout, Pos2, Rect, Sense, Stroke};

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
const MONITOR_SHARE: f32 = 0.48;

/// The height the monitor leaves under it for the selected axis, unless it
/// is enlarged, and the least height it takes itself.
const AXIS_ROOM: f32 = 290.0;
const MONITOR_LEAST: f32 = 120.0;
/// The height it leaves besides for what keeps the motors from moving.
const MISSING_ROOM: f32 = 60.0;

/// Size of the dial beside the selected axis's name.
const HEADER_DIAL: f32 = 44.0;

/// Space between the buttons that set and send the whole rig.
pub(super) const GRID_GAP: f32 = 4.0;

impl MocoTab {
    /// The monitor and where the rig is, above the selected axis and its
    /// key, or where it is at the playhead (MC3-MC5). `widths` are how wide
    /// the details are and the widest they get to show live view large, and
    /// `tall` how tall they are with Record under them.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn details(
        &mut self,
        ui: &mut egui::Ui,
        axes: &[Axis],
        moco: &ShotMoco,
        cameras: &mut Cameras,
        rig: &mut Rig,
        changes: &mut Vec<Change>,
        widths: (u16, u16),
        tall: f32,
    ) {
        let points = Points::of(axes, rig);
        let room = if points.missing.is_empty() {
            AXIS_ROOM
        } else {
            AXIS_ROOM + MISSING_ROOM
        };
        self.monitor(ui, cameras, widths, (tall, room));
        ui.add_space(4.0);
        self.busy = self.rig_status(ui, axes, &points, rig);
        self.points(ui, &points, rig);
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
            ui.add_space(6.0);
            if taking {
                ui.disable();
            }
            if self.several() {
                self.keys_details(ui, moco, changes);
                return;
            }
            let selected = self.key.and_then(|frame| moco.key(axis.id, frame)).copied();
            let movers = Movers { cameras, rig };
            match selected {
                Some(key) => self.key_details(ui, &axis, moco, key, movers, changes),
                None => self.playhead_details(ui, &axis, moco, movers),
            }
        });
    }

    /// Plays the frames the preview took over and over, or stops (MC6).
    fn loop_button(&mut self, ui: &mut egui::Ui) {
        let Some(range) = self.recorded() else {
            return;
        };
        let looping = self.looping().is_some();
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
                self.timeline.play_from(range.start, range.end);
                self.timeline.reveal = true;
            }
            self.preview.replay = self.timeline.playing;
            ui.ctx().request_repaint();
        }
    }

    /// Live view, framed in brick red (U6), or the frame the preview took
    /// at the playhead, at the top of the details (MC3, MC6). Enlarge, or a
    /// click on it, makes the details wide enough to show it large, and
    /// Shrink as they were again.
    fn monitor(
        &mut self,
        ui: &mut egui::Ui,
        cameras: &mut Cameras,
        (now, most): (u16, u16),
        (tall, room): (f32, f32),
    ) {
        let ctx = ui.ctx().clone();
        let live = cameras.live_texture(&ctx).cloned();
        let playhead = self.timeline.playhead;
        let previewed = if self.previewing() {
            None
        } else {
            self.preview.texture(&ctx, playhead).cloned()
        };
        // A draft shows an earlier frame on those it passed over.
        let source = (self.preview.source(playhead))
            .filter(|_| !self.preview.current(playhead))
            .unwrap_or(playhead);
        let shown = previewed.as_ref().or(live.as_ref());
        let aspect = shown.map_or(3.0 / 2.0, eframe::egui::TextureHandle::aspect_ratio);
        // As wide as the picture can be at the height it is given, so none
        // of the timeline's room goes to the sides of it.
        let height = tall * MONITOR_SHARE;
        let large = height * aspect + panel_frame().total_margin().sum().x;
        let large = large.min(f32::from(most)).max(LARGE_LEAST).round() as u16;
        let enlarged = now.saturating_add(1) >= large;
        let height = if enlarged {
            height
        } else {
            let left = ui.available_height() - room;
            height.min(left.max(MONITOR_LEAST))
        };
        let resize = if enlarged {
            t!("moco-monitor-smaller")
        } else {
            t!("moco-monitor-larger")
        };
        let mut clicked = false;
        ui.horizontal(|ui| {
            ui.label(section_title(&if previewed.is_some() {
                t!("moco-monitor-preview", frame = source + 1)
            } else {
                t!("live-view")
            }));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let button = egui::Button::new(RichText::new(&resize).size(12.0)).small();
                clicked = ui
                    .add(button)
                    .on_hover_text(t!("moco-monitor-hint"))
                    .clicked();
                if let Some(range) = self.recorded() {
                    let (first, last) = (range.start + 1, range.end);
                    let range = dim(if self.preview.draft(range) {
                        t!("moco-draft-range", first = first, last = last)
                    } else {
                        t!("moco-recorded-range", first = first, last = last)
                    });
                    ui.add(egui::Label::new(range.size(12.0)).truncate());
                }
            });
        });
        ui.add_space(4.0);
        let size = preview_size(ui.available_width(), aspect, height);
        let (area, response) = ui.allocate_exact_size(size, Sense::click());
        let cursor = if enlarged {
            egui::CursorIcon::ZoomOut
        } else {
            egui::CursorIcon::ZoomIn
        };
        if response.on_hover_cursor(cursor).clicked() || clicked {
            let usual = Remembered::default().details_width;
            self.widen = Some(if enlarged {
                self.narrow.take().unwrap_or(usual)
            } else {
                self.narrow = Some(now);
                large
            });
            ui.ctx().request_repaint();
        }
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

    /// Where the rig is, or the frame a preview is taking, on one line that
    /// keeps its place, with Stop Rig at its right while a motor moves, or
    /// else looping the preview once there is one, and a band under it for
    /// how far along a move is (MC5, MC6, MC9). Returns whether motors have been
    /// moving for long enough to show it.
    fn rig_status(
        &mut self,
        ui: &mut egui::Ui,
        axes: &[Axis],
        points: &Points,
        rig: &mut Rig,
    ) -> bool {
        let taking = self.preview.at();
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
        let mut why = None;
        let status = rig.status();
        let here = self.playhead_frame();
        let (state, text) = if let Some(at) = taking {
            detail = Some(match status {
                Status::Moving { left, .. } => t!(
                    "moco-preview-moving",
                    seconds = format!("{:.1}", left.as_secs_f32())
                ),
                _ => t!("moco-preview-taking"),
            });
            (Dot::Lit, t!("moco-preview-frame", frame = at + 1))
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
                (Status::Blocked, Some(frame)) => {
                    // Said once, where the notice under it says why.
                    detail = rig.blocked().filter(|why| !points.missing.contains(why));
                    (Dot::Lit, t!("moco-rig-blocked", frame = frame))
                }
                _ if busy => (Dot::Lit, t!("moco-rig-jogging")),
                (_, None) if !points.missing.is_empty() => (Dot::Lit, t!("moco-rig-not-ready")),
                _ if let Some(names) = self.astray.names() => {
                    why = Some(if rig.left_out().is_empty() {
                        t!("moco-rig-astray-hint")
                    } else {
                        t!("moco-rig-left-out-hint")
                    });
                    (
                        Dot::Lit,
                        t!("moco-rig-astray-axes", frame = here, names = names),
                    )
                }
                (Status::InPosition, Some(frame)) if !rig.left_out().is_empty() => {
                    let left = axes.iter().filter(|a| rig.left_out().contains(&a.id));
                    let names: Vec<&str> = left.map(|a| a.name.as_str()).collect();
                    why = Some(t!("moco-rig-left-out-hint"));
                    (
                        Dot::Lit,
                        t!("moco-rig-left-out", frame = frame, names = names.join(", ")),
                    )
                }
                (Status::InPosition, Some(frame)) => {
                    // The keys may put it in one place on both frames.
                    let frame = if self.astray.there() { here } else { frame };
                    (Dot::Full, t!("moco-rig-in-position", frame = frame))
                }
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
                            self.follow.halt();
                        }
                    });
                } else {
                    self.loop_button(ui);
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let line = egui::Label::new(RichText::new(text).size(13.0)).truncate();
                    let line = ui.add(line);
                    if let Some(why) = why {
                        line.on_hover_text(why);
                    }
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

    /// What keeps the rig's motors from being moved, with the way to the
    /// Controllers dialog, or else the last zero set, to undo it (MC9, MC10,
    /// MC15).
    fn points(&mut self, ui: &mut egui::Ui, points: &Points, rig: &mut Rig) {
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
        if !points.persistent {
            ui.add(egui::Label::new(dim(t!("moco-points-volatile")).size(12.0)).wrap());
        }
        let enabled = !self.busy && !self.previewing();
        self.zeros.show(ui, enabled, rig);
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
        if axis.disabled {
            ui.add_space(4.0);
            ui.add(egui::Label::new(dim(t!("moco-axis-disabled-detail")).size(12.0)).wrap());
        } else if !reachable {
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
pub(super) enum Dot {
    /// At rest nowhere in particular.
    Ring,
    /// Where it was sent.
    Full,
    /// On its way, or kept from getting there.
    Lit,
}

pub(super) fn status_dot(ui: &mut egui::Ui, dot: Dot) {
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
    // Typed, it goes past the lane, which then grows to hold it (MC10).
    let reach = reach::reach(axis, movers.rig);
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
            // To the step, which its unit may round.
            format!(
                "{}\n{}",
                t!("moco-motor-field-hint"),
                format_value(axis, *value, None)
            ),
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
                f64::from(*value),
                egui::DragValue::new(value)
                    .range(reach)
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
    // Past the lane until it is let go of, when the lane grows to hold it.
    let rail = range.start().min(*value)..=range.end().max(*value);
    let response = position_slider(ui, value, rail, now)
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
    *value = reach::keyable(axis, movers.rig, *value);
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
                f64::from(motor.max),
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
                f64::from(motor.min),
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
    pub(super) groups: BTreeMap<String, Vec<u8>>,
    /// Where each controller's motors were called home.
    pub(super) homes: BTreeMap<String, BTreeMap<u8, i64>>,
    /// Why some motors cannot be moved, each reason once.
    pub(super) missing: Vec<String>,
    /// Whether every controller keeps the points when it is unplugged.
    pub(super) persistent: bool,
    /// Whether every motor has a home its limits let it reach.
    pub(super) home_ok: bool,
    /// Whether every motor's limits let it reach 0.
    pub(super) zero_ok: bool,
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
        // One disabled holds the others up no longer (MC30).
        let enabled = axes.iter().filter(|axis| !axis.disabled);
        for motor in enabled.filter_map(|a| a.motor.as_ref()) {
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
    pub(super) fn count(&self) -> usize {
        self.groups.values().map(Vec::len).sum()
    }
}
