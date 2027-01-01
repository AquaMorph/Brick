//! Moving the rig from the timeline: the controls in each lane's header,
//! which move its axis by hand, send it to its Home and to zero, and key it
//! where it is, and those in the corner over them, for every motor at once
//! (MC10, MC14).

use std::collections::BTreeMap;

use eframe::egui::{self, Align, Align2, FontId, Layout, Pos2, Rect, Stroke, Vec2};

use super::details::Points;
use super::jog::{Asked, Moved, Ready};
use super::*;
use brick_camera::Setting;
use brick_moco::protocol::Motion;
use brick_moco::{SetupState, choice_focus, focus_choices, focus_step};

/// The buttons moving an axis a step, and where it is between them.
const STEP: Vec2 = Vec2::new(34.0, 24.0);
const FIELD: Vec2 = Vec2::new(74.0, 24.0);

/// Home, zero, and setting a key.
const POINT: Vec2 = Vec2::splat(24.0);

/// Space between two buttons, and between the steps and the points.
const GAP: f32 = 2.0;
const GROUP_GAP: f32 = 6.0;

/// Space between a header's two rows, and the lane height below which there
/// is only room for one, without the steps.
const ROW_GAP: f32 = 4.0;
const TWO_ROWS: f32 = 2.0 * STEP.y + ROW_GAP + 2.0;

/// Space at either end of a header.
const LEFT: f32 = 12.0;
const RIGHT: f32 = 6.0;

/// The button disabling an axis, beside the others, with its gap.
const DISABLE_WIDTH: f32 = POINT.x + GAP;

/// The most space above a header's controls, however tall its lane is.
const TOP: f32 = 10.0;

const POINTS_WIDTH: f32 = 3.0 * POINT.x + 2.0 * GAP;
const STEPS_WIDTH: f32 = 4.0 * STEP.x + FIELD.x + 4.0 * GAP;
const ONE_ROW_WIDTH: f32 = FIELD.x + GROUP_GAP + POINTS_WIDTH;

/// The steps focus is moved by, in percent.
const FOCUS_STEPS: [f32; 2] = [1.0, 10.0];

/// Each controller's motors, by its name.
type Motors = BTreeMap<String, Vec<u8>>;

/// What the lanes' controls ask of the rig, carried out after drawing.
pub(super) enum Ask {
    /// Moving the motor of the axis with this id by hand.
    Jog(u32, Motor, Asked),
    /// Sending motors to positions, in steps, by their controller's name:
    /// that of one axis, by id, or all of them.
    Go(Option<u32>, BTreeMap<String, BTreeMap<u8, i64>>),
    SetHome(Motors),
    /// Calling where motors are zero, those of the axis named or all.
    SetZero(Option<String>, Motors),
    /// Setting the camera's focus, the axis with this id, to a choice of it.
    Focus(u32, String),
}

/// A place motors are sent to by a click, and called where they are from a
/// menu, so neither is set by a click meant to go there (MC10).
struct Place {
    icon: Icon,
    name: String,
    /// What a click does.
    hint: String,
    /// Why they cannot be sent there, when they cannot.
    out_of_reach: Option<String>,
    set: String,
    set_hint: String,
}

enum Picked {
    Go,
    Set,
}

impl Place {
    /// The button, whose menu opens on a right click, or on any click while
    /// there is nowhere to go.
    fn show(self, ui: &mut egui::Ui) -> Option<Picked> {
        let ok = self.out_of_reach.is_none();
        let response = icon_button(ui, self.icon, &self.name, ok, false);
        let hint = self.out_of_reach.unwrap_or(self.hint);
        let response = response.on_hover_text(format!("{}\n{hint}", self.name));
        let open = response.secondary_clicked() || (!ok && response.clicked());
        let set = egui::Popup::from_response(&response)
            .open_memory(open.then_some(egui::SetOpenCommand::Bool(true)))
            .show(|ui| ui.button(self.set).on_hover_text(self.set_hint).clicked())
            .is_some_and(|shown| shown.inner);
        if set {
            egui::Popup::close_all(ui.ctx());
            Some(Picked::Set)
        } else {
            (ok && response.clicked()).then_some(Picked::Go)
        }
    }
}

/// A small framed button with `icon`, dim unless `ready`, and filled with
/// the brick accent when `lit`.
fn icon_button(
    ui: &mut egui::Ui,
    icon: Icon,
    name: &str,
    ready: bool,
    lit: bool,
) -> egui::Response {
    let mut button = egui::Button::new("")
        .stroke(Stroke::new(1.0, theme::border()))
        .min_size(POINT);
    if lit && ui.is_enabled() {
        button = button.fill(theme::brick());
    }
    let response = ui.add(button);
    let enabled = ui.is_enabled();
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Button, enabled, name));
    let color = if !enabled {
        theme::text_dim().gamma_multiply(0.6)
    } else if !ready {
        theme::text_dim()
    } else if lit {
        theme::on_brick()
    } else {
        theme::text()
    };
    let square = Rect::from_center_size(response.rect.center(), Vec2::splat(14.0));
    icon.paint(ui.painter(), square, color);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The button setting a key, `lit` when it would change where the axis is
/// keyed, saying why while it is `refused`. Returns whether it was clicked.
fn key_button(
    ui: &mut egui::Ui,
    name: &str,
    hint: &str,
    lit: bool,
    refused: Option<String>,
) -> bool {
    let mut hint = format!("{name}\n{hint}");
    if lit {
        hint = format!("{hint}\n{}", t!("moco-lane-off-key"));
    }
    ui.add_enabled_ui(refused.is_none(), |ui| {
        icon_button(ui, Icon::Keyframe, name, true, lit)
    })
    .inner
    .on_hover_text(hint)
    .on_disabled_hover_text(refused.unwrap_or_default())
    .clicked()
}

/// A `width` at the right of `row` to lay controls out in, from its left,
/// drawn only within `clip`.
fn controls_ui(
    ui: &mut egui::Ui,
    id: impl egui::AsIdSalt,
    row: Rect,
    clip: Rect,
    width: f32,
) -> egui::Ui {
    let right = row.right() - RIGHT;
    let area = Rect::from_x_y_ranges(right - width..=right, row.y_range());
    let mut ui = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(id)
            .max_rect(area)
            .layout(Layout::left_to_right(Align::Center)),
    );
    ui.shrink_clip_rect(clip);
    let spacing = ui.spacing_mut();
    spacing.item_spacing.x = GAP;
    spacing.button_padding = Vec2::ZERO;
    spacing.interact_size.y = STEP.y;
    ui
}

/// A lane's name, or the corner's, cut short where the controls start.
fn name(ui: &egui::Ui, row: Rect, clip: Rect, text: &str, color: egui::Color32, controls: f32) {
    let width = row.width() - LEFT - GROUP_GAP - controls - RIGHT;
    let mut job = egui::text::LayoutJob::simple_singleline(
        text.to_owned(),
        FontId::proportional(13.0),
        color,
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(width);
    let painter = ui.painter().with_clip_rect(clip.intersect(ui.clip_rect()));
    let galley = painter.layout_job(job);
    let at = Pos2::new(row.left() + LEFT, row.center().y - galley.size().y / 2.0);
    painter.galley(at, galley, color);
}

/// Where the camera's focus is.
fn focus_field(ui: &mut egui::Ui, axis: &Axis, now: f32) {
    let (rect, response) = ui.allocate_exact_size(FIELD, egui::Sense::hover());
    ui.painter().rect_filled(rect, 0.0, theme::background());
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        format_value(axis, now, None),
        FontId::proportional(12.0),
        theme::text(),
    );
    response.on_hover_text(t!("moco-focus-now"));
}

impl MocoTab {
    /// Whether every motor is at rest, as they must be to be moved by hand.
    fn still(&self, rig: &Rig) -> bool {
        !self.previewing()
            && rig
                .controllers()
                .all()
                .all(|c| c.snapshot().motion == Motion::Idle)
    }

    /// An axis's name in its header `row` and, while the rig can move it,
    /// its controls, or else where it is at the playhead and that it cannot.
    /// The steps are in a second row, left out when the lane is too short
    /// for one (MC2, MC3, MC10).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn lane_controls(
        &mut self,
        ui: &mut egui::Ui,
        row: Rect,
        clip: Rect,
        axis: &Axis,
        moco: &ShotMoco,
        movers: Movers<'_>,
        changes: &mut Vec<Change>,
    ) {
        // At the top of a tall lane, and in the middle of a short one.
        let line = |rows: f32, at: f32| {
            let content = rows * STEP.y + (rows - 1.0) * ROW_GAP;
            let above = ((row.height() - content) / 2.0).min(TOP);
            let top = row.top() + above + at * (STEP.y + ROW_GAP);
            Rect::from_min_size(Pos2::new(row.left(), top), Vec2::new(row.width(), STEP.y))
        };
        let (row, below) = if row.height() < TWO_ROWS {
            (line(1.0, 0.0), None)
        } else {
            (line(2.0, 0.0), Some(line(2.0, 1.0)))
        };
        // One row has room for the button or for the name, so there it shows
        // only under the pointer, or to enable the axis again.
        let header = below.map_or(row, |below| row.union(below));
        let switch =
            below.is_some() || axis.disabled || ui.rect_contains_pointer(header.intersect(clip));
        let reachable = movers.rig.reachable(axis, movers.cameras);
        let movable = !axis.disabled
            && reachable
            && match axis.kind {
                AxisKind::Motor => Ready::of(axis, movers.rig).is_some(),
                AxisKind::Focus => movers.rig.current(axis, movers.cameras).is_some(),
            };
        if !movable {
            self.out_of_reach(
                ui,
                (row, below),
                clip,
                axis,
                moco,
                movers,
                switch.then_some(changes),
            );
            return;
        }
        let width = match (below, axis.kind) {
            (None, _) => ONE_ROW_WIDTH,
            (Some(_), AxisKind::Motor) => POINTS_WIDTH,
            (Some(_), AxisKind::Focus) => POINT.x,
        };
        let width = width + if switch { DISABLE_WIDTH } else { 0.0 };
        name(ui, row, clip, &axis.name, theme::text(), width);
        let mut steps = below.map(|below| {
            let id = ("moco_lane_steps", axis.id);
            controls_ui(ui, id, below, clip, STEPS_WIDTH)
        });
        let steps = steps.as_mut();
        let id = ("moco_lane_controls", axis.id);
        let ui = &mut controls_ui(ui, id, row, clip, width);
        if switch {
            self.disable_button(ui, axis, changes);
        }
        let shown = match (axis.kind, Ready::of(axis, movers.rig)) {
            (AxisKind::Motor, Some(ready)) => {
                self.motor_controls(ui, steps, axis, &ready, movers);
                Some(ready.at as f32)
            }
            (AxisKind::Motor, None) => None,
            (AxisKind::Focus, _) => movers.rig.current(axis, movers.cameras).inspect(|now| {
                self.focus_controls(ui, steps, axis, *now, movers);
            }),
        };
        let Some(now) = shown else {
            return;
        };
        let frame = self.playhead_frame();
        let refused = if self.previewing() {
            Some(t!("moco-recording"))
        } else if self.busy {
            Some(t!("moco-set-keyframe-moving"))
        } else {
            (reach::keyable(axis, movers.rig, now) != now).then(|| t!("moco-set-keyframe-outside"))
        };
        let in_place = astray::in_place(axis, moco, frame, now, movers.cameras);
        let lit = in_place == Some(false) && self.timeline.playing.is_none();
        let (label, hint) = (
            format!("{} · {}", axis.name, t!("moco-lane-key")),
            match axis.kind {
                AxisKind::Motor => t!("moco-set-keyframe-hint"),
                AxisKind::Focus => t!("moco-lane-key-focus-hint"),
            },
        );
        if key_button(ui, &label, &hint, lit, refused) && self.still(movers.rig) {
            changes.push(Change::Put {
                axis: axis.id,
                from: None,
                key: MocoKey {
                    frame,
                    value: now,
                    fade: moco.key(axis.id, frame).map_or(Fade::default(), |k| k.fade),
                },
            });
        }
    }

    /// The button that disables an axis, or enables it again, neither of
    /// which moves the rig. Not while a preview is recorded, which is of the
    /// axes as they were when it started (MC30).
    fn disable_button(&self, ui: &mut egui::Ui, axis: &Axis, changes: &mut Vec<Change>) {
        let (action, hint) = if axis.disabled {
            (t!("moco-axis-enable"), t!("moco-axis-enable-hint"))
        } else {
            (t!("moco-axis-disable"), t!("moco-axis-disable-hint"))
        };
        let name = format!("{} · {action}", axis.name);
        let clicked = ui
            .add_enabled_ui(!self.previewing(), |ui| {
                icon_button(ui, Icon::Power, &name, !axis.disabled, false)
            })
            .inner
            .on_hover_text(format!("{name}\n{hint}"))
            .on_disabled_hover_text(t!("moco-recording"))
            .clicked();
        if clicked {
            changes.push(Change::Disable {
                axis: axis.id,
                disabled: !axis.disabled,
            });
        }
    }

    /// The name of an axis disabled or that the rig cannot move, where it is
    /// keyed at the playhead, and that it cannot be moved. In one row there is
    /// only room for the last of these beside the name. With `changes`, the
    /// button that disables it is at the right.
    #[allow(clippy::too_many_arguments)]
    fn out_of_reach(
        &self,
        ui: &mut egui::Ui,
        (row, below): (Rect, Option<Rect>),
        clip: Rect,
        axis: &Axis,
        moco: &ShotMoco,
        movers: Movers<'_>,
        changes: Option<&mut Vec<Change>>,
    ) {
        // The position lines up with the button, or with the end of the row.
        let mut end = LEFT;
        if let Some(changes) = changes {
            end = RIGHT + POINT.x + GROUP_GAP;
            let id = ("moco_lane_controls", axis.id);
            let ui = &mut controls_ui(ui, id, row, clip, POINT.x);
            self.disable_button(ui, axis, changes);
        }
        let rig = movers.rig;
        let at = match moco.value(axis.id, self.playhead_frame()) {
            Some(value) => format_value(axis, value, MotorUnit::for_axis(axis, rig).as_ref()),
            None => t!("moco-axis-unkeyed"),
        };
        let why = match axis.kind {
            _ if axis.disabled => t!("moco-axis-disabled"),
            AxisKind::Focus => t!("moco-axis-unreachable"),
            AxisKind::Motor => t!("moco-motor-unreachable"),
        };
        let painter = ui.painter().with_clip_rect(clip.intersect(ui.clip_rect()));
        let (font, dim) = (FontId::proportional(12.0), theme::text_dim());
        let taken;
        if let Some(below) = below {
            let left = below.left_center() + Vec2::new(LEFT, 0.0);
            painter.text(left, Align2::LEFT_CENTER, why, font.clone(), dim);
            let right = row.right_center() - Vec2::new(end, 0.0);
            let at = painter.text(right, Align2::RIGHT_CENTER, at, font, dim);
            taken = at.width() + end - RIGHT;
        } else {
            let right = row.right_center() - Vec2::new(end, 0.0);
            let why = painter.text(right, Align2::RIGHT_CENTER, why, font, dim);
            taken = why.width() + end - RIGHT;
        }
        let color = if axis.disabled { dim } else { theme::text() };
        name(ui, row, clip, &axis.name, color, taken);
    }

    /// Moving a motor by hand, by `steps` if there is room for them, and its
    /// Home and zero (MC10).
    fn motor_controls(
        &mut self,
        ui: &mut egui::Ui,
        steps: Option<&mut egui::Ui>,
        axis: &Axis,
        ready: &Ready,
        movers: Movers<'_>,
    ) {
        let unit = MotorUnit::for_axis(axis, movers.rig);
        let still = self.still(movers.rig);
        let enabled = !self.busy && !self.previewing();
        let moved = Moved {
            axis: axis.id,
            name: Some(&axis.name),
            at: ready.at,
            home: ready.home,
            config: &ready.config,
            unit: unit.as_ref(),
            enabled,
            still,
        };
        let motor = &ready.motor;
        let asked = if let Some(steps) = steps {
            self.jog.lane_buttons(steps, &moved, STEP, FIELD)
        } else {
            let typed = self.jog.readout(ui, &moved, FIELD);
            ui.add_space(GROUP_GAP - GAP);
            typed
        };
        if let Some(asked) = asked {
            self.asked.push(Ask::Jog(axis.id, motor.clone(), asked));
        }
        let this = || Motors::from([(motor.controller.clone(), vec![motor.axis])]);
        let go = |at: i64| {
            let to = BTreeMap::from([(motor.axis, at)]);
            Ask::Go(
                Some(axis.id),
                BTreeMap::from([(motor.controller.clone(), to)]),
            )
        };
        let zero = (ready.config.min..=ready.config.max).contains(&0);
        let places = [
            (
                Place {
                    icon: Icon::Home,
                    name: format!("{} · {}", axis.name, t!("moco-go-home")),
                    hint: t!("moco-lane-home-hint"),
                    out_of_reach: ready.home.is_none().then(|| t!("moco-lane-home-unset")),
                    set: t!("moco-set-home"),
                    set_hint: t!("moco-lane-set-home-hint"),
                },
                ready.home.unwrap_or_default(),
                Ask::SetHome(this()),
            ),
            (
                Place {
                    icon: Icon::Zero,
                    name: format!("{} · {}", axis.name, t!("moco-go-zero")),
                    hint: t!("moco-lane-zero-hint"),
                    out_of_reach: (!zero).then(|| t!("moco-lane-zero-outside")),
                    set: t!("moco-motor-zero"),
                    set_hint: t!("moco-motor-zero-hint"),
                },
                0,
                Ask::SetZero(Some(axis.name.clone()), this()),
            ),
        ];
        for (place, at, set) in places {
            let picked = ui.add_enabled_ui(enabled, |ui| place.show(ui)).inner;
            match picked.filter(|_| still) {
                Some(Picked::Go) => self.asked.push(go(at)),
                Some(Picked::Set) => self.asked.push(set),
                None => {}
            }
        }
    }

    /// Moving the camera's focus by hand, `now` where it is, by `steps` if
    /// there is room for them (MC2, MC10).
    fn focus_controls(
        &mut self,
        ui: &mut egui::Ui,
        steps: Option<&mut egui::Ui>,
        axis: &Axis,
        now: f32,
        movers: Movers<'_>,
    ) {
        let Some(ui) = steps else {
            focus_field(ui, axis, now);
            // Its key stands in line with the motors'.
            ui.add_space(GROUP_GAP + 2.0 * POINT.x + GAP);
            return;
        };
        let choices = focus_choices(movers.cameras).unwrap_or_default();
        let enabled = !self.previewing();
        let [small, large] = FOCUS_STEPS;
        for by in [-large, -small, small, large] {
            if by == small {
                focus_field(ui, axis, now);
            }
            let to = focus_step(choices, now, by);
            let sign = if by > 0.0 { "+" } else { "−" };
            let text = format!("{sign}{}", by.abs());
            let name = format!(
                "{} · {}",
                axis.name,
                t!("moco-focus-step", by = text.clone())
            );
            let button = egui::Button::new(RichText::new(text).size(11.0))
                .stroke(Stroke::new(1.0, theme::border()))
                .min_size(STEP);
            let enabled = enabled && to.is_some();
            let response = ui.add_enabled(enabled, button);
            response.widget_info(|| {
                egui::WidgetInfo::labeled(egui::accesskit::Role::Button, enabled, &name)
            });
            let clicked = response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(t!("moco-focus-step-hint"))
                .on_disabled_hover_text(t!("moco-focus-end"))
                .clicked();
            if let Some(to) = to.filter(|_| clicked) {
                self.asked.push(Ask::Focus(axis.id, to.to_owned()));
            }
        }
    }

    /// Home, zero, and setting a key for every motor of the project at once,
    /// in the corner beside the `ruler`, once there is more than one (MC10,
    /// MC14).
    pub(super) fn all_motors(
        &mut self,
        ui: &mut egui::Ui,
        ruler: Rect,
        axes: &[Axis],
        moco: &ShotMoco,
        movers: Movers<'_>,
    ) {
        let row = Rect::from_min_size(
            Pos2::new(ui.clip_rect().left(), ruler.top()),
            Vec2::new(HEADER_WIDTH, ruler.height()),
        );
        let painter = ui.painter();
        painter.rect_filled(row, 0.0, theme::surface());
        painter.hline(
            row.x_range(),
            row.bottom() - 0.5,
            Stroke::new(1.0, theme::border()),
        );
        let points = Points::of(axes, movers.rig);
        if points.count() < 2 {
            return;
        }
        let all = t!("moco-all-motors");
        name(ui, row, row, &all, theme::text_dim(), POINTS_WIDTH);
        let ui = &mut controls_ui(ui, "moco_all_motors", row, row, POINTS_WIDTH);
        let still = self.still(movers.rig);
        let ready = points.missing.is_empty();
        let enabled = ready && !self.busy && !self.previewing();
        let zero = points
            .groups
            .iter()
            .map(|(name, motors)| (name.clone(), motors.iter().map(|&a| (a, 0)).collect()))
            .collect();
        let places = [
            (
                Place {
                    icon: Icon::Home,
                    name: format!("{all} · {}", t!("moco-go-home")),
                    hint: t!("moco-go-home-hint"),
                    out_of_reach: (!points.home_ok).then(|| t!("moco-go-home-disabled")),
                    set: t!("moco-set-home"),
                    set_hint: t!("moco-set-home-hint"),
                },
                points.homes.clone(),
                Ask::SetHome(points.groups.clone()),
            ),
            (
                Place {
                    icon: Icon::Zero,
                    name: format!("{all} · {}", t!("moco-go-zero")),
                    hint: t!("moco-go-zero-hint"),
                    out_of_reach: (!points.zero_ok).then(|| t!("moco-go-zero-disabled")),
                    set: t!("moco-set-rig-zero"),
                    set_hint: t!("moco-set-rig-zero-hint"),
                },
                zero,
                Ask::SetZero(None, points.groups.clone()),
            ),
        ];
        for (place, targets, set) in places {
            let picked = ui.add_enabled_ui(enabled, |ui| place.show(ui)).inner;
            match picked.filter(|_| still) {
                Some(Picked::Go) => self.asked.push(Ask::Go(None, targets)),
                Some(Picked::Set) => self.asked.push(set),
                None => {}
            }
        }
        // Shown as it was for the moment a single step takes.
        let refused = if self.previewing() {
            Some(t!("moco-recording"))
        } else {
            jog::pose(axes, moco, movers.rig, self.playhead_frame())
                .err()
                .filter(|_| still || !enabled)
        };
        let hint = keymap::hint(ui.ctx(), Command::MocoKeyAll, t!("moco-key-all-hint"));
        let label = format!("{all} · {}", t!("moco-lane-key"));
        if key_button(ui, &label, &hint, false, refused) && still {
            self.commands.push(Command::MocoKeyAll);
            ui.ctx().request_repaint();
        }
    }

    /// Says why steps sent to a controller to keep were refused.
    pub(super) fn follow_kept(&mut self, rig: &Rig, errors: &mut Vec<String>) {
        self.keeping.retain(|(name, id)| {
            let Ok(controller) = rig.controller(name) else {
                return false;
            };
            match controller.setup_state(*id) {
                Some(SetupState::Running) => true,
                Some(SetupState::Failed(why)) => {
                    errors.push(why);
                    false
                }
                Some(SetupState::Done) | None => false,
            }
        });
    }

    /// Carries out what the lanes' controls asked of the rig.
    pub(super) fn carry_out(
        &mut self,
        ctx: &egui::Context,
        axes: &[Axis],
        moco: &ShotMoco,
        cameras: &mut Cameras,
        rig: &mut Rig,
        changes: &mut Vec<Change>,
    ) {
        for ask in std::mem::take(&mut self.asked) {
            match ask {
                Ask::Jog(axis, motor, asked) => {
                    // Keeping its steps moves nothing.
                    if !matches!(asked, Asked::Keep { .. }) {
                        rig.moved_by_hand(axis);
                    }
                    match &asked {
                        Asked::To(to) => {
                            changes.extend(self.key_moved(axis, *to as f32, moco, rig));
                        }
                        Asked::Run(_) => self.run_key(axis, moco, rig),
                        Asked::LetGo => self.let_key_go(axis),
                        Asked::Keep { .. } => {}
                    }
                    if let Some(controller) = rig.controllers_mut().named_mut(&motor.controller)
                        && let Some(id) = asked.send(controller, motor.axis)
                    {
                        self.keeping.push((motor.controller, id));
                    }
                }
                Ask::Go(axis, targets) => {
                    match axis {
                        Some(axis) => rig.moved_by_hand(axis),
                        // All of them put away are not a pose to keep.
                        None => {
                            rig.forget();
                            let motors = axes.iter().filter(|a| a.kind == AxisKind::Motor);
                            motors.for_each(|axis| rig.keyed(axis.id));
                        }
                    }
                    for (name, targets) in targets {
                        if let Some(controller) = rig.controllers_mut().named_mut(&name) {
                            controller.move_to(targets);
                        }
                    }
                }
                Ask::SetHome(motors) => {
                    for (name, motors) in motors {
                        if let Ok(controller) = rig.controller(&name) {
                            controller.set_home(motors.into_iter());
                        }
                    }
                }
                Ask::SetZero(axis, motors) => self.zeros.zero(rig, axis.as_deref(), &motors),
                Ask::Focus(axis, label) => {
                    rig.moved_by_hand(axis);
                    if let Some(focus) = choice_focus(&label) {
                        changes.extend(self.key_moved(axis, focus.round(), moco, rig));
                    }
                    cameras.set(Setting::Focus, &label);
                }
            }
            ctx.request_repaint();
        }
    }
}
