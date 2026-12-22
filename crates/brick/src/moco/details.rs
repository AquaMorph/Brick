//! The MOCO tab's details at the right: a small monitor of live view, or of
//! the preview at the playhead, where the rig is, and under them the
//! selected axis and its key, or where it is at the playhead (MC2-MC6),
//! and for a motor, jogging it and saying where it is (MC10).

use eframe::egui::{self, Align, Align2, Color32, FontId, Layout, Pos2, Rect, Sense, Stroke};

use super::rig::Status;
use super::*;
use crate::audio_tab::preview_size;
use crate::camera::Connection;
use crate::cinematography::fit;
use crate::controls::rail_slider;
use crate::direct::section_title;
use crate::lighting::{VALUE_HEIGHT, VALUE_WIDTH, field_line};
use brick_moco::Link;
use brick_project::{MOTORS, SETTLE_TIMES, STEPS};

/// The most of the details' height the monitor takes, so the timeline and
/// the keys stay the tab's focus (MC3).
const MONITOR_SHARE: f32 = 0.36;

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
        ui.add_space(6.0);
        self.rig_status(ui, rig);
        if !self
            .preview
            .as_ref()
            .is_some_and(super::preview::Preview::taking)
        {
            rig_points(ui, axes, rig);
        }
        if let Some(preview) = &mut self.preview
            && !preview.taking()
            && preview.at() > preview.from
        {
            ui.horizontal(|ui| {
                let looping = preview.replay.is_some() && preview.replay == self.timeline.playing;
                let (icon, label, hint) = if looping {
                    (Icon::Stop, t!("moco-loop-stop"), t!("moco-loop-stop-hint"))
                } else {
                    (
                        Icon::Play,
                        t!("moco-loop-preview"),
                        t!("moco-loop-preview-hint"),
                    )
                };
                if ui
                    .add(ToolButton::icon_text(icon, label))
                    .on_hover_text(hint)
                    .clicked()
                {
                    if looping {
                        self.timeline.playing = None;
                    } else {
                        self.timeline.play_from(preview.from, preview.at());
                        self.timeline.reveal = true;
                    }
                    preview.replay = self.timeline.playing;
                    ui.ctx().request_repaint();
                }
                ui.label(dim(t!(
                    "moco-recorded-range",
                    first = preview.from + 1,
                    last = preview.at()
                )));
            });
        }
        ui.add_space(8.0);
        ui.separator();
        ui.add_space(6.0);
        let Some(axis) = self
            .axis
            .and_then(|id| axes.iter().find(|a| a.id == id))
            .cloned()
        else {
            ui.add(
                egui::Label::new(dim(if axes.is_empty() {
                    t!("moco-add-axis-first")
                } else {
                    t!("moco-select-axis")
                }))
                .wrap(),
            );
            return;
        };
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if axis.kind == AxisKind::Motor {
                    if let Some(value) = motor_controls(ui, &axis, rig) {
                        let frame = self.playhead_frame();
                        changes.push(Change::Put {
                            axis: axis.id,
                            from: None,
                            key: MocoKey {
                                frame,
                                value,
                                fade: moco.key(axis.id, frame).map_or(Fade::default(), |k| k.fade),
                            },
                        });
                    }
                    ui.add_space(12.0);
                }
                self.axis_details(ui, &axis, cameras, rig, changes);
                ui.add_space(16.0);
                let selected = self.key.and_then(|frame| moco.key(axis.id, frame)).copied();
                match selected {
                    Some(key) => self.key_details(ui, &axis, moco, key, rig, changes),
                    None => self.playhead_details(ui, &axis, moco, Movers { cameras, rig }),
                }
            });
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
        let whole = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        if let Some(texture) = &previewed {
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
        match &live {
            Some(texture) => {
                let frame = fit(area, texture.aspect_ratio());
                painter.image(texture.id(), frame, whole, Color32::WHITE);
                theme::live_border(&painter, frame);
            }
            None => {
                let text = match cameras.connection() {
                    Connection::None => t!("no-camera-connected"),
                    Connection::Lost(info, _) => t!("cine-live-lost", name = info.name.as_str()),
                    Connection::Connecting(_) | Connection::Connected(_) => {
                        t!("lighting-camera-starting")
                    }
                };
                painter.text(
                    area.center(),
                    Align2::CENTER_CENTER,
                    text,
                    FontId::proportional(13.0),
                    theme::text_dim(),
                );
            }
        }
    }

    /// Where the rig is, or how far a preview has got (MC5, MC6).
    fn rig_status(&self, ui: &mut egui::Ui, rig: &Rig) {
        let text = match &self.preview {
            Some(preview) if preview.taking() => {
                let (taken, of) = preview.progress();
                let waiting = match rig.status() {
                    Status::Moving { left, .. } => {
                        t!(
                            "moco-preview-moving",
                            seconds = format!("{:.1}", left.as_secs_f32())
                        )
                    }
                    _ => t!("moco-preview-taking"),
                };
                t!(
                    "moco-preview-progress",
                    frame = preview.at() + 1,
                    taken = taken,
                    of = of,
                    waiting = waiting
                )
            }
            _ => match (rig.status(), rig.frame()) {
                (Status::Moving { left, .. }, Some(frame)) => t!(
                    "moco-rig-moving",
                    frame = frame,
                    seconds = format!("{:.1}", left.as_secs_f32())
                ),
                (Status::InPosition, Some(frame)) => t!("moco-rig-in-position", frame = frame),
                (Status::Blocked, Some(frame)) => t!(
                    "moco-rig-blocked",
                    frame = frame,
                    why = rig.blocked().unwrap_or_default()
                ),
                _ => t!("moco-rig-idle"),
            },
        };
        ui.add(egui::Label::new(dim(text).size(12.0)).wrap());
    }

    /// The selected axis: its name, whether the rig can move it now, how
    /// long it takes to settle, and an action to remove it (MC2, MC5).
    fn axis_details(
        &mut self,
        ui: &mut egui::Ui,
        axis: &Axis,
        cameras: &Cameras,
        rig: &Rig,
        changes: &mut Vec<Change>,
    ) {
        ui.horizontal(|ui| {
            ui.label(section_title(&t!("moco-axis-section")));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let remove = t!("moco-remove-axis");
                if ui
                    .add(ToolButton::icon(Icon::Trash, remove.clone()))
                    .on_hover_text(format!("{remove}\n{}", t!("moco-remove-axis-hint")))
                    .clicked()
                {
                    self.removing = Some(axis.id);
                }
            });
        });
        ui.add_space(6.0);
        // The name is saved once typing ends.
        let mut name = match &self.naming {
            Some((id, name)) if *id == axis.id => name.clone(),
            _ => axis.name.clone(),
        };
        let mut done = false;
        field_line(ui, &t!("name"), |ui| {
            let response = ui.add_sized(
                [2.0 * VALUE_WIDTH, VALUE_HEIGHT],
                egui::TextEdit::singleline(&mut name),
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
        if let Some(motor) = &axis.motor {
            motor_settings(ui, axis, motor, rig, changes);
        }
        ui.add_space(4.0);
        let reach = match axis.kind {
            AxisKind::Motor => motor_reach(axis, rig),
            AxisKind::Focus => {
                if rig.reachable(axis, cameras) {
                    t!("moco-focus-digital")
                } else if !cameras.is_connected() {
                    t!("moco-no-camera")
                } else if cameras.drives_focus() {
                    t!("moco-focus-relative")
                } else {
                    t!("moco-focus-unsupported")
                }
            }
        };
        ui.add(egui::Label::new(dim(reach).size(12.0)).wrap());
    }

    /// The selected key: its frame, its position,
    /// and an action to remove it (MC4).
    fn key_details(
        &mut self,
        ui: &mut egui::Ui,
        axis: &Axis,
        moco: &ShotMoco,
        key: MocoKey,
        rig: &Rig,
        changes: &mut Vec<Change>,
    ) {
        let mut edited = key;
        ui.horizontal(|ui| {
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
        ui.add_space(8.0);
        value_field(ui, axis, &mut edited.value, rig);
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
        ui.label(section_title(&t!("frame-number", frame = frame)));
        ui.add_space(8.0);
        let keyed = moco.key(axis.id, frame).copied();
        let value = axis.clamp(
            moco.value(axis.id, frame)
                .or_else(|| movers.rig.current(axis, movers.cameras))
                .unwrap_or_else(|| axis.middle()),
        );
        let mut edited = value;
        value_field(ui, axis, &mut edited, movers.rig);
        ui.add_space(8.0);
        ui.add(egui::Label::new(dim(t!("moco-playhead-hint"))).wrap());
        if edited != value {
            let key = MocoKey {
                frame,
                value: edited,
                fade: keyed.map_or(Fade::default(), |key| key.fade),
            };
            self.hold(moco, axis.id, frame, key);
        }
    }
}

/// A position on a slider across the axis's range, which a double click
/// returns to the middle, and typed beside it, in whole steps (MC4).
fn value_field(ui: &mut egui::Ui, axis: &Axis, value: &mut f32, rig: &Rig) {
    let unit = MotorUnit::for_axis(axis, rig);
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
    // A motor's range may be thousands of steps, dragged across in a few
    // hundred points.
    let speed = ((range.end() - range.start()) / 200.0).max(0.5);
    field_line(ui, &label, |ui| {
        ui.add_sized(
            [VALUE_WIDTH, VALUE_HEIGHT],
            MotorUnit::field(
                unit.as_ref(),
                egui::DragValue::new(value)
                    .range(range.clone())
                    .max_decimals(0)
                    .speed(speed)
                    .suffix(suffix),
            ),
        )
        .on_hover_text(hint);
    });
    ui.horizontal(|ui| {
        ui.label(dim(near).size(11.0));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(dim(far).size(11.0));
            let slider = egui::Slider::new(value, range).step_by(1.0);
            let response = rail_slider(ui, slider, |_| theme::brick())
                .interact(Sense::click())
                .on_hover_text(t!("moco-value-hint"));
            if response.double_clicked() {
                *value = axis.middle();
            }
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

/// Whether the controller can move a motor, and where it is (MC10).
fn motor_reach(axis: &Axis, rig: &Rig) -> String {
    let Some(motor) = &axis.motor else {
        return String::new();
    };
    let snapshot = match rig.controller(&motor.controller) {
        Ok(controller) => controller.snapshot(),
        Err(why) => return t!("moco-motor-not-connected", why = why),
    };
    if snapshot.link != Link::Connected {
        return t!(
            "moco-motor-not-connected",
            why = t!("moco-error-not-connected")
        );
    }
    let config = snapshot.axes.get(&motor.axis);
    if !config.is_some_and(|c| c.ready) {
        return t!("moco-motor-not-ready-detail", number = motor.axis);
    }
    let Some(at) = snapshot.positions.get(&motor.axis) else {
        return String::new();
    };
    // In the controller's units, where it has them (MF11).
    match MotorUnit::for_axis(axis, rig) {
        Some(unit) => t!(
            "moco-motor-at-unit",
            number = motor.axis,
            steps = at.unsigned_abs(),
            at = at.to_string(),
            value = unit.number(*at as f64),
            unit = unit.name.as_str()
        ),
        None => t!(
            "moco-motor-at",
            number = motor.axis,
            steps = at.unsigned_abs(),
            at = at.to_string()
        ),
    }
}

/// Send each board one coordinated move, only when every motor can participate.
fn rig_points(ui: &mut egui::Ui, axes: &[Axis], rig: &mut Rig) {
    use std::collections::BTreeMap;
    let mut groups = BTreeMap::new();
    for motor in axes.iter().filter_map(|a| a.motor.as_ref()) {
        groups
            .entry(motor.controller.as_str())
            .or_insert_with(Vec::new)
            .push(motor.axis);
    }
    if groups.is_empty() {
        return;
    }
    let moving = rig
        .controllers()
        .all()
        .any(|c| c.snapshot().motion != brick_moco::protocol::Motion::Idle);
    if moving {
        if ui
            .add(ToolButton::icon_text(Icon::Stop, t!("moco-stop-rig")))
            .on_hover_text(t!("moco-stop-rig-hint"))
            .clicked()
        {
            for controller in rig.controllers().all() {
                controller.stop();
            }
            rig.forget();
        }
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(30));
        return;
    }
    let mut ready = true;
    let mut persistent = true;
    let mut home_ok = true;
    let mut zero_ok = true;
    let mut homes = BTreeMap::new();
    for (&name, motors) in &groups {
        let Ok(controller) = rig.controller(name) else {
            ready = false;
            break;
        };
        let snapshot = controller.snapshot();
        persistent &= snapshot.persistent_points;
        let mut targets = BTreeMap::new();
        for axis in motors {
            let Some(config) = snapshot.axes.get(axis) else {
                ready = false;
                break;
            };
            ready &= config.ready && snapshot.positions.contains_key(axis);
            let range = config.min..=config.max;
            zero_ok &= range.contains(&0);
            if let Some(&at) = snapshot.home.get(axis).filter(|at| range.contains(*at)) {
                targets.insert(*axis, at);
            } else {
                home_ok = false;
            }
        }
        homes.insert(name, targets);
    }
    if ready && !persistent {
        ui.label(dim(t!("moco-points-volatile")));
    }
    for (home, set, go, hint, valid) in [
        (
            true,
            t!("moco-set-home"),
            t!("moco-go-home"),
            t!("moco-set-home-hint"),
            home_ok,
        ),
        (
            false,
            t!("moco-set-rig-zero"),
            t!("moco-go-zero"),
            t!("moco-set-rig-zero-hint"),
            zero_ok,
        ),
    ] {
        ui.horizontal(|ui| {
            if ui
                .add_enabled(ready && (home || valid), ToolButton::text(set))
                .on_hover_text(hint)
                .clicked()
            {
                for (&name, motors) in &groups {
                    if let Ok(controller) = rig.controller(name) {
                        if home {
                            controller.set_home(motors.iter().copied());
                        } else {
                            controller.set_positions(motors.iter().map(|&a| (a, 0)).collect());
                        }
                    }
                }
                if !home {
                    rig.forget();
                }
            }
            if ui
                .add_enabled(ready && valid, ToolButton::text(go))
                .clicked()
            {
                rig.forget();
                for (&name, motors) in &groups {
                    if let Some(controller) = rig.controllers_mut().named_mut(name) {
                        let targets = if home {
                            homes[name].clone()
                        } else {
                            motors.iter().map(|&a| (a, 0)).collect()
                        };
                        controller.move_to(targets);
                    }
                }
                ui.ctx().request_repaint();
            }
        });
    }
}

/// Return the live position when the animator sets a key (MC10).
fn motor_controls(ui: &mut egui::Ui, axis: &Axis, rig: &mut Rig) -> Option<f32> {
    let motor = axis.motor.as_ref()?;
    let snapshot = rig.snapshot(motor);
    let config = snapshot
        .as_ref()
        .filter(|s| s.link == Link::Connected)
        .and_then(|s| s.axes.get(&motor.axis))
        .filter(|c| c.ready);
    let moving = rig
        .controllers()
        .all()
        .any(|c| c.snapshot().motion != brick_moco::protocol::Motion::Idle);
    let idle = config.is_some() && !moving;
    let position = snapshot
        .as_ref()
        .and_then(|s| s.positions.get(&motor.axis))
        .copied();
    ui.horizontal(|ui| {
        if ui
            .add_enabled(idle, ToolButton::text(t!("moco-motor-zero")))
            .on_hover_text(t!("moco-motor-zero-hint"))
            .clicked()
            && let Ok(controller) = rig.controller(&motor.controller)
        {
            controller.set_positions(std::collections::BTreeMap::from([(motor.axis, 0)]));
            rig.forget();
        }
    });
    ui.add_space(6.0);
    let mut keyed = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        ui.spacing_mut().button_padding.x = 1.0;
        let width = (ui.available_width() - 12.0) / 9.0;
        let font = (width / 2.5).clamp(9.0, 13.0);
        for amount in [-50_i64, -25, -1, 0, 1, 25, 50] {
            if amount == 0 {
                let value = position.map(|p| p as f32).filter(|p| axis.clamp(*p) == *p);
                let button = egui::Button::new(
                    egui::RichText::new(t!("moco-set-keyframe"))
                        .size(font)
                        .strong(),
                )
                .min_size(egui::vec2(width * 3.0, 32.0));
                if ui
                    .add_enabled(idle && value.is_some(), button)
                    .on_hover_text(t!("moco-add-key-hint"))
                    .clicked()
                {
                    keyed = value;
                }
                continue;
            }
            let tick = amount.abs() == 1;
            let label = if tick {
                format!("{amount:+}")
            } else {
                format!("{amount:+}%")
            };
            let steps = if tick {
                1
            } else {
                (config.map_or(1.0, |c| c.scale) * amount.abs() as f64 / 100.0)
                    .round()
                    .max(1.0) as i64
            } * amount.signum();
            let target = position
                .and_then(|at| at.checked_add(steps))
                .filter(|at| config.is_some_and(|c| (c.min..=c.max).contains(at)));
            let button = egui::Button::new(egui::RichText::new(label).size(font))
                .min_size(egui::vec2(width, 32.0));
            if ui
                .add_enabled(idle && target.is_some(), button)
                .on_hover_text(t!(
                    "moco-nudge-hint",
                    steps = steps.unsigned_abs(),
                    at = format!("{steps:+}")
                ))
                .clicked()
                && let Some(at) = target
                && let Some(controller) = rig.controllers_mut().named_mut(&motor.controller)
            {
                controller.move_to(std::collections::BTreeMap::from([(motor.axis, at)]));
                rig.forget();
            }
        }
    });
    keyed
}
