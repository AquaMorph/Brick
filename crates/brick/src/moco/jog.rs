//! Moving a motor by hand: where it is, typed to send it elsewhere, and
//! the buttons that move it a distance for each click, or run it while they
//! are held (MC10); and keying where the rig's motors are (MC14).

use std::collections::BTreeMap;

use eframe::egui::{self, Key, Stroke};

use super::details::{GRID_GAP, Points};
use super::*;
use crate::controls::{SEGMENT_HEIGHT, segmented_with_hints};
use crate::number_field;
use brick_moco::protocol::{AxisConfig, config_requests};
use brick_moco::{Controller, Link};

/// How long a button is pressed before it runs the motor rather than moving
/// it a distance, in seconds.
const HOLD: f64 = 0.35;

/// How many of the distance picked a held button covers in a second, as far
/// as the motor's top speed goes.
const DISTANCES_A_SECOND: f64 = 4.0;

/// Width of the buttons either side of the distances.
const JOG_WIDTH: f32 = 34.0;

/// Width of the menu picking how far a lane's buttons move its motor.
const MENU_WIDTH: f32 = 280.0;

/// How far a click moves a motor.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Distance {
    Steps(i64),
    /// In the motor's unit, as the controller gives it (MF11).
    Units(f64),
}

/// The distances offered for a motor without a unit.
const STEPS_ONLY: [Distance; 4] = [
    Distance::Steps(1),
    Distance::Steps(10),
    Distance::Steps(100),
    Distance::Steps(1000),
];

/// The distances offered for a motor, shortest first, and which of them is
/// picked until another is: what suits its unit, scale, and travel, or whole
/// steps without a unit (MC10).
fn offered(config: &AxisConfig, unit: Option<&MotorUnit>) -> (Vec<Distance>, usize) {
    let travel = config.max.saturating_sub(config.min);
    let (mut distances, usual) = match unit {
        Some(unit) => {
            let (jogs, usual) = units::jogs(config, &unit.name);
            let jogs = jogs.into_iter().map(Distance::Units);
            let distances = std::iter::once(Distance::Steps(1)).chain(jogs).collect();
            (distances, Distance::Units(usual))
        }
        None => (STEPS_ONLY.to_vec(), Distance::Steps(100)),
    };
    distances.retain(|d| *d == Distance::Steps(1) || d.steps(config.scale) <= travel);
    // The longest no longer than the usual, when that is left out, or the
    // shortest in the unit.
    let most = usual.steps(config.scale);
    let picked = distances
        .iter()
        .rposition(|d| d.steps(config.scale) <= most)
        .unwrap_or(0);
    let shortest = usize::from(unit.is_some() && distances.len() > 1);
    (distances, picked.max(shortest))
}

impl Distance {
    /// The nearest whole steps, at least one.
    fn steps(self, scale: f64) -> i64 {
        match self {
            Distance::Steps(steps) => steps,
            Distance::Units(units) => (units * scale).round().max(1.0) as i64,
        }
    }

    /// Its number alone, as it is picked.
    fn number(self) -> String {
        match self {
            Distance::Steps(steps) => steps.to_string(),
            Distance::Units(units) => units.to_string(),
        }
    }

    /// With what it is in.
    fn text(self, unit: Option<&MotorUnit>) -> String {
        match (self, unit) {
            (Distance::Units(_), Some(unit)) => format!("{} {}", self.number(), unit.name),
            _ => {
                let steps = self.steps(1.0);
                t!("moco-steps", steps = steps, at = steps.to_string())
            }
        }
    }
}

/// Which of the two distances a lane's buttons move by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Size {
    Small,
    Large,
}

/// The distances a lane's buttons move by until others are picked: the one
/// picked elsewhere until another is, and the next longer, or the two
/// longest.
fn usual_pair(usual: usize, count: usize) -> [usize; 2] {
    let last = count.saturating_sub(1);
    let large = (usual + 1).min(last);
    [usual.min(large.saturating_sub(1)), large]
}

/// The small and large distance the controller keeps for a motor, each if it
/// was set (MF11).
type Kept = [Option<Distance>; 2];

fn kept(config: &AxisConfig, in_unit: bool) -> Kept {
    ["small", "large"].map(|key| {
        let (_, value) = config.fields.iter().find(|(k, _)| k == key)?;
        let value = value
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite() && *v > 0.0)?;
        Some(if !in_unit {
            Distance::Steps(value.round().max(1.0) as i64)
        } else if (value * config.scale).round() <= 1.0 {
            // As it is offered, rather than as a fraction of the unit.
            Distance::Steps(1)
        } else {
            Distance::Units(value)
        })
    })
}

/// How many decimals a motor's positions show in `unit`: as many as suit it,
/// or more for a distance the controller keeps that is finer (MC10).
pub(super) fn decimals(config: &AxisConfig, unit: &str) -> usize {
    let kept = kept(config, true).into_iter().flatten();
    kept.filter_map(|distance| match distance {
        Distance::Units(units) => Some(units.to_string().split_once('.')?.1.len().min(4)),
        Distance::Steps(_) => None,
    })
    .fold(units::decimals(config, unit), usize::max)
}

/// The distances offered in a lane, those the controller keeps among them,
/// and which two its buttons move by until others are picked (MC10).
fn lane_offered(
    config: &AxisConfig,
    unit: Option<&MotorUnit>,
    kept: Kept,
) -> (Vec<Distance>, [usize; 2]) {
    let (mut distances, usual) = offered(config, unit);
    let usual_distance = distances[usual];
    for distance in kept.into_iter().flatten() {
        if !distances.contains(&distance) {
            distances.push(distance);
        }
    }
    distances.sort_by_key(|d| d.steps(config.scale));
    let index = |of: Distance| distances.iter().position(|d| *d == of).unwrap_or(0);
    let last = distances.len().saturating_sub(1);
    let usual = index(usual_distance);
    let pair = match kept.map(|distance| distance.map(index)) {
        // Whichever was called which, the small one is never the longer.
        [Some(a), Some(b)] => [a.min(b), a.max(b)],
        [Some(small), None] => [small, (small + 1).min(last)],
        [None, Some(large)] => [usual.min(large.saturating_sub(1)), large],
        [None, None] => usual_pair(usual, distances.len()),
    };
    (distances, pair)
}

/// What the controller is to keep for `distance`, or none when it cannot
/// hold it closely enough to move as far (MF11).
fn to_keep(distance: Distance, config: &AxisConfig, unit: Option<&MotorUnit>) -> Option<String> {
    let value = match (distance, unit) {
        (Distance::Units(units), _) => units,
        (Distance::Steps(steps), Some(_)) => steps as f64 / config.scale,
        (Distance::Steps(steps), None) => steps as f64,
    };
    let text = format!("{value:.4}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    let held: f64 = text.parse().ok()?;
    let scale = unit.map_or(1.0, |_| config.scale);
    let same = (held * scale).round().max(1.0) as i64 == distance.steps(config.scale);
    (same && (0.0001..=1_000_000.0).contains(&held)).then(|| text.to_owned())
}

/// The distances picked for a lane's buttons.
#[derive(Debug, Clone, PartialEq)]
struct Pair {
    picked: [Distance; 2],
    /// The unit they were picked in.
    unit: Option<String>,
    /// What the controller kept then. Once it keeps others, those are used.
    kept: Kept,
}

/// A motor being moved by hand.
pub(super) struct Moved<'a> {
    /// Tells it from others a [`Jog`] moves.
    pub axis: u32,
    /// What it is called where others show beside it, for its buttons'
    /// names.
    pub name: Option<&'a str>,
    /// Where it is, in steps.
    pub at: i64,
    /// Where it was called home, within its limits.
    pub home: Option<i64>,
    pub config: &'a AxisConfig,
    pub unit: Option<&'a MotorUnit>,
    /// Whether its buttons can be used.
    pub enabled: bool,
    /// Whether every motor is at rest, as one is before it is moved.
    pub still: bool,
}

impl Moved<'_> {
    /// The name of a control of it saying `what`.
    fn named(&self, what: &str) -> String {
        match self.name {
            Some(name) => format!("{name} · {what}"),
            None => what.to_owned(),
        }
    }
}

/// A jog button pressed and not let go yet.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Press {
    axis: u32,
    /// Which of the motor's buttons it is: the size of its step and its way.
    button: (Size, bool),
    /// How far a click of it moves the motor.
    steps: i64,
    /// When it was pressed, in egui's time.
    since: f64,
    /// Whether it was held long enough to run the motor.
    running: bool,
}

/// How motors are moved by hand, for as long as the shot shows.
#[derive(Debug, Default, Clone, PartialEq)]
pub(super) struct Jog {
    /// The distance picked for each axis, by id, and the unit it was picked
    /// in.
    distances: BTreeMap<u32, (Distance, Option<String>)>,
    /// The small and large distance picked for each axis's lane.
    pairs: BTreeMap<u32, Pair>,
    press: Option<Press>,
    /// The axis whose position is being typed, what is typed, and why it
    /// was not taken.
    typing: Option<(u32, String, Option<String>)>,
}

impl Jog {
    /// Lets go of whatever is pressed or typed, keeping the distances.
    pub(super) fn fresh(&self) -> Jog {
        Jog {
            distances: self.distances.clone(),
            pairs: self.pairs.clone(),
            ..Jog::default()
        }
    }

    /// Lets go of what was pressed or typed for an axis `movable` says
    /// cannot be moved, as once its controller is gone.
    pub(super) fn follow(&mut self, movable: impl Fn(u32) -> bool) {
        self.press = self.press.filter(|press| movable(press.axis));
        self.typing = self.typing.take().filter(|(id, ..)| movable(*id));
    }

    /// Whether a button of `axis` is pressed or its position typed, so its
    /// controls must be drawn even out of sight.
    pub(super) fn uses(&self, axis: u32) -> bool {
        self.press.is_some_and(|press| press.axis == axis)
            || self.typing.as_ref().is_some_and(|(id, ..)| *id == axis)
    }

    /// The button of `axis` held until now, which is let go of once the
    /// pointer is, and what that asks for.
    fn held(&mut self, ui: &egui::Ui, axis: u32) -> (Option<Press>, Option<Asked>) {
        let held = self.press.filter(|press| press.axis == axis);
        // A window no longer in front is not told of the button let go.
        let down = ui.input(|i| i.pointer.primary_down() && i.focused);
        let Some(press) = held.filter(|_| !down) else {
            return (held, None);
        };
        self.press = None;
        (held, press.running.then_some(Asked::LetGo))
    }

    /// A button moving a motor `distance` one way, no farther than its
    /// limits, for each click. `held` is what [`Jog::held`] gave.
    fn button(
        &mut self,
        ui: &mut egui::Ui,
        motor: &Moved<'_>,
        (size, up): (Size, bool),
        distance: Distance,
        held: Option<Press>,
        button: egui::Button<'_>,
    ) -> (egui::Response, Option<Asked>) {
        let Moved { at, config, .. } = *motor;
        let steps = distance.steps(config.scale);
        let to = if up {
            at.saturating_add(steps).min(config.max)
        } else {
            at.saturating_sub(steps).max(config.min)
        };
        // One past its limits only comes back.
        let room = if up { to > at } else { to < at };
        let this = held.filter(|press| press.button == (size, up));
        let sign = if up { "+" } else { "−" };
        let moves = format!("{sign}{}", distance.text(motor.unit));
        let name = motor.named(&moves);
        // Held, it stays as it is while the motor runs.
        let enabled = motor.enabled && room || this.is_some();
        let response = ui.add_enabled(enabled, button);
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::accesskit::Role::Button, enabled, &name)
        });
        let clicked = response.clicked() && this.is_none_or(|press| !press.running);
        let asked = (clicked && motor.still && room).then_some(Asked::To(to));
        let (now, pressed) = ui.input(|i| (i.time, i.pointer.primary_pressed()));
        if pressed && motor.still && response.is_pointer_button_down_on() {
            self.press = Some(Press {
                axis: motor.axis,
                button: (size, up),
                steps,
                since: now,
                running: false,
            });
        }
        let response = response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(format!("{moves}\n{}", t!("moco-jog-hint")))
            .on_disabled_hover_text(t!("moco-nudge-disabled"));
        (response, asked)
    }

    /// Runs the motor once a button of it was held for long enough.
    fn run(&mut self, ui: &egui::Ui, motor: &Moved<'_>) -> Option<Asked> {
        let press = self.press.as_mut().filter(|p| p.axis == motor.axis)?;
        let now = ui.input(|i| i.time);
        if !press.running && motor.still && now - press.since >= HOLD {
            press.running = true;
        }
        // Drawn often enough that it is not taken as let go of.
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(50));
        let speed = run_speed(press.steps, motor.config);
        let (_, up) = press.button;
        press
            .running
            .then_some(Asked::Run(if up { speed } else { -speed }))
    }

    /// The buttons moving a motor in its lane's header: a large and a small
    /// step back, where it is, and a small and a large step on, each
    /// `button` in size and `field` where it is (MC10).
    pub(super) fn lane_buttons(
        &mut self,
        ui: &mut egui::Ui,
        motor: &Moved<'_>,
        button: Vec2,
        field: Vec2,
    ) -> Option<Asked> {
        let kept = kept(motor.config, motor.unit.is_some());
        let (distances, usual) = lane_offered(motor.config, motor.unit, kept);
        let named = motor.unit.map(|unit| unit.name.clone());
        // Those picked in another unit, or no longer offered, are not kept
        // to.
        let mut pair = self
            .pairs
            .get(&motor.axis)
            .filter(|pair| pair.unit == named && pair.kept == kept)
            .and_then(|pair| {
                let index = |of: Distance| distances.iter().position(|d| *d == of);
                Some([index(pair.picked[0])?, index(pair.picked[1])?])
            })
            .unwrap_or(usual);
        // Firmware from before it kept them does not name them (MF14).
        let can_keep = motor.config.fields.iter().any(|(key, _)| key == "small");
        let before = pair;
        let label = |index: usize| match distances[index] {
            // Told from the units beside it.
            Distance::Steps(_) if motor.unit.is_some() => t!("moco-jog-step"),
            distance => distance.number(),
        };
        let options: Vec<_> = (0..distances.len()).map(|i| (i, label(i))).collect();
        let (held, mut asked) = self.held(ui, motor.axis);
        for (size, up) in [
            (Size::Large, false),
            (Size::Small, false),
            (Size::Small, true),
            (Size::Large, true),
        ] {
            if (size, up) == (Size::Small, true) {
                let typed = self.readout(ui, motor, field);
                asked = asked.or(typed);
            }
            let index = pair[usize::from(size == Size::Large)];
            let sign = if up { "+" } else { "−" };
            let text = RichText::new(format!("{sign}{}", label(index))).size(11.0);
            let look = egui::Button::new(text)
                .stroke(Stroke::new(1.0, theme::border()))
                .min_size(button);
            let (response, moved) =
                self.button(ui, motor, (size, up), distances[index], held, look);
            asked = asked.or(moved);
            let response = response.on_hover_text(t!("moco-jog-pick-hint"));
            egui::Popup::context_menu(&response)
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| {
                    ui.set_width(MENU_WIDTH);
                    for (at, title) in [t!("moco-jog-small"), t!("moco-jog-large")]
                        .into_iter()
                        .enumerate()
                    {
                        ui.label(dim(title).size(12.0));
                        segmented_with_hints(ui, MENU_WIDTH, &mut pair[at], &options, None, |i| {
                            Some(t!(
                                "moco-jog-distance-hint",
                                distance = distances[i].text(motor.unit)
                            ))
                        });
                        // The small one is never the longer.
                        if at == 0 {
                            pair[1] = pair[1].max(pair[0]);
                        } else {
                            pair[0] = pair[0].min(pair[1]);
                        }
                    }
                    if can_keep {
                        let picked = pair.map(|index| distances[index]);
                        let keep = picked.map(|d| to_keep(d, motor.config, motor.unit));
                        let new = picked.map(Some) != kept;
                        let [small, large] = keep;
                        let steps = small.zip(large).filter(|_| new);
                        let button = egui::Button::new(t!("moco-jog-keep"))
                            .fill(theme::background())
                            .stroke(Stroke::new(1.0, theme::border()));
                        let size = egui::vec2(MENU_WIDTH, SEGMENT_HEIGHT);
                        let clicked = ui
                            .add_enabled_ui(steps.is_some() && motor.still, |ui| {
                                ui.add_sized(size, button)
                            })
                            .inner
                            .on_hover_text(t!("moco-jog-keep-hint"))
                            .clicked();
                        if let Some((small, large)) = steps.filter(|_| clicked) {
                            asked = Some(Asked::Keep { small, large });
                            ui.close();
                        }
                    }
                });
        }
        if pair != before {
            let picked = pair.map(|index| distances[index]);
            let pair = Pair {
                picked,
                unit: named,
                kept,
            };
            self.pairs.insert(motor.axis, pair);
        }
        asked.or(self.run(ui, motor))
    }

    /// Where a motor is, which a click lets the user type elsewhere, over a
    /// band showing where that is between its soft limits. Returns where to
    /// send it, only once Enter is pressed, as clicking away must not move
    /// the rig (MC10).
    pub(super) fn readout(
        &mut self,
        ui: &mut egui::Ui,
        motor: &Moved<'_>,
        size: Vec2,
    ) -> Option<Asked> {
        let Moved {
            at, config, unit, ..
        } = *motor;
        let steps = |at: i64| t!("moco-steps", steps = at.unsigned_abs(), at = at.to_string());
        let show = |at: i64| match unit {
            Some(unit) => format!("{} {}", unit.number(at as f64), unit.name),
            None => steps(at),
        };
        let exact = |at: i64| match unit {
            Some(unit) => format!("{} {}", unit.exact(at as f64), unit.name),
            None => steps(at),
        };
        let id = go_to_field();
        let typing = self.typing.as_mut().filter(|(id, ..)| *id == motor.axis);
        let Some((_, text, why)) = typing else {
            let shown = egui::Button::new(RichText::new(show(at)).size(12.0))
                .fill(theme::background())
                .truncate()
                .min_size(size);
            let response = ui
                .add_enabled_ui(motor.enabled, |ui| ui.add_sized(size, shown))
                .inner
                .on_hover_cursor(egui::CursorIcon::Text)
                .on_hover_text(format!(
                    "{}\n{}",
                    t!("moco-motor-now-at", steps = steps(at)),
                    t!("moco-go-to-hint")
                ));
            response.widget_info(|| {
                let role = egui::accesskit::Role::Button;
                egui::WidgetInfo::labeled(role, motor.enabled, motor.named(&show(at)))
            });
            if response.clicked() {
                self.typing = Some((motor.axis, String::new(), None));
                ui.ctx().memory_mut(|m| m.request_focus(id));
            }
            if config.limited() {
                travel(ui, response.rect, motor);
            }
            return None;
        };
        if let Some(unit) = unit {
            number_field::toggle_unit(ui.ctx(), id, text, &unit.name);
        }
        let field = ui.add_sized(
            size,
            egui::TextEdit::singleline(text)
                .id(id)
                .font(egui::FontId::proportional(12.0))
                .align(egui::Align2::LEFT_CENTER)
                .margin(egui::Margin::symmetric(4, 0))
                .hint_text(show(at)),
        );
        number_field::mark(&field);
        if field.changed() {
            *why = None;
        }
        let note = why.clone().unwrap_or_else(|| t!("moco-go-to-typing"));
        egui::Tooltip::always_open(
            ui.ctx().clone(),
            ui.layer_id(),
            egui::Id::unique("moco_go_to_note"),
            egui::PopupAnchor::ParentRect(field.rect),
        )
        .show(|ui| ui.label(note));
        if !field.lost_focus() {
            return None;
        }
        if !ui.input(|i| i.key_pressed(Key::Enter)) || text.trim().is_empty() {
            self.typing = None;
            return None;
        }
        let to = typed_steps(text, unit).filter(|to| (config.min..=config.max).contains(to));
        if to.is_none() {
            *why = Some(t!(
                "moco-go-to-outside",
                min = exact(config.min),
                max = exact(config.max)
            ));
        }
        // It stays open until it is taken, as while the motor still moves.
        let Some(to) = to.filter(|_| motor.still) else {
            field.request_focus();
            return None;
        };
        self.typing = None;
        ui.ctx().memory_mut(|m| m.surrender_focus(id));
        Some(Asked::To(to))
    }
}

/// A band along the bottom of `rect` for a motor's travel between its soft
/// limits, with ticks at its home and at zero and a mark where it is.
fn travel(ui: &egui::Ui, rect: egui::Rect, motor: &Moved<'_>) {
    let Moved {
        at, home, config, ..
    } = *motor;
    let band = egui::Rect::from_min_max(
        egui::pos2(rect.left(), rect.bottom() - 2.0),
        rect.right_bottom(),
    );
    let limits = config.min as f32..=config.max as f32;
    let x = |at: i64| egui::remap_clamp(at as f32, limits.clone(), band.left()..=band.right());
    let painter = ui.painter();
    painter.rect_filled(band, 0.0, theme::border());
    let zero = Some(0).filter(|at| (config.min..=config.max).contains(at));
    for point in [home, zero].into_iter().flatten() {
        painter.vline(
            x(point),
            band.y_range(),
            Stroke::new(1.0, theme::text_dim()),
        );
    }
    let mark = band.bottom() - 4.0..=band.bottom();
    painter.vline(x(at), mark, Stroke::new(3.0, theme::brick_hover()));
}

/// What moving a motor by hand asks for.
pub(super) enum Asked {
    /// Moving it to a position, in steps.
    To(i64),
    /// Running it at a speed, in steps a second.
    Run(i64),
    /// Letting go of a button that ran it.
    LetGo,
    /// Keeping the small and large step on its controller (MF11).
    Keep { small: String, large: String },
}

impl Asked {
    /// Asks it of motor `number` of `controller`. Returns the id of a change
    /// to its settings, to follow it.
    pub(super) fn send(self, controller: &mut Controller, number: u8) -> Option<u64> {
        match self {
            Asked::To(to) => {
                controller.move_to(BTreeMap::from([(number, to)]));
            }
            Asked::Run(speed) => controller.jog(BTreeMap::from([(number, speed)])),
            Asked::LetGo => controller.jog(BTreeMap::new()),
            Asked::Keep { small, large } => {
                let values = [("small".to_owned(), small), ("large".to_owned(), large)];
                let mut requests = config_requests(Some(number), &values);
                if controller.snapshot().persistent_points {
                    requests.push("save".into());
                }
                return Some(controller.setup(requests));
            }
        }
        None
    }
}

/// A motor its controller can move.
pub(super) struct Ready {
    pub motor: Motor,
    pub config: AxisConfig,
    /// Where it is, in steps.
    pub at: i64,
    /// Where it was called home, within its limits.
    pub home: Option<i64>,
}

impl Ready {
    /// The motor of `axis`, while its controller can move it.
    pub(super) fn of(axis: &Axis, rig: &Rig) -> Option<Ready> {
        let motor = axis.motor.clone()?;
        let snapshot = rig.snapshot(&motor).filter(|s| s.link == Link::Connected)?;
        let config = snapshot.axes.get(&motor.axis).filter(|c| c.ready)?.clone();
        let at = *snapshot.positions.get(&motor.axis)?;
        let home = snapshot.home.get(&motor.axis).copied();
        Some(Ready {
            home: home.filter(|at| (config.min..=config.max).contains(at)),
            motor,
            config,
            at,
        })
    }
}

/// The field a position is typed in, for a test to type in it.
pub(super) fn go_to_field() -> egui::Id {
    egui::Id::unique("moco_go_to")
}

/// A position typed in the motor's unit, or in steps, as whole steps. The
/// unit may be typed after it.
fn typed_steps(text: &str, unit: Option<&MotorUnit>) -> Option<i64> {
    let steps = match unit {
        Some(unit) => {
            let text = text.trim();
            unit.parse(text.strip_suffix(unit.name.as_str()).unwrap_or(text))?
        }
        None => text.trim().replace('−', "-").parse::<f64>().ok()?.round(),
    };
    steps.is_finite().then_some(steps as i64)
}

/// The distances to pick from, and a button either way that moves the motor
/// as far as the one picked, stopping at its limits, or runs it for as long
/// as it is held (MC10). `axis` tells the motor from others `jog` moves.
pub(super) fn jog_buttons(
    ui: &mut egui::Ui,
    axis: u32,
    at: i64,
    config: &AxisConfig,
    unit: Option<&MotorUnit>,
    jog: &mut Jog,
    (enabled, still): (bool, bool),
) -> Option<Asked> {
    let (distances, usual) = offered(config, unit);
    let named = unit.map(|unit| unit.name.clone());
    // One picked in another unit, or no longer offered, is not kept to.
    let mut picked = jog
        .distances
        .get(&axis)
        .filter(|(_, unit)| *unit == named)
        .and_then(|(picked, _)| distances.iter().position(|d| d == picked))
        .unwrap_or(usual);
    let options: Vec<(usize, String)> = distances
        .iter()
        .enumerate()
        .map(|(index, distance)| {
            // Told from the units beside it.
            let label = if unit.is_some() && matches!(distance, Distance::Steps(_)) {
                t!("moco-jog-step")
            } else {
                distance.number()
            };
            (index, label)
        })
        .collect();
    let distance = distances[picked];
    let motor = Moved {
        axis,
        name: None,
        at,
        home: None,
        config,
        unit,
        enabled,
        still,
    };
    let (held, mut asked) = jog.held(ui, axis);
    let mut button = |ui: &mut egui::Ui, jog: &mut Jog, up: bool| {
        let sign = if up { "+" } else { "−" };
        let look = egui::Button::new(RichText::new(sign).size(18.0))
            .stroke(Stroke::new(1.0, theme::border()))
            .min_size(egui::vec2(JOG_WIDTH, SEGMENT_HEIGHT));
        let (_, moved) = jog.button(ui, &motor, (Size::Small, up), distance, held, look);
        asked = asked.take().or(moved);
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = GRID_GAP;
        let width = ui.available_width() - 2.0 * (JOG_WIDTH + GRID_GAP);
        button(ui, jog, false);
        if segmented_with_hints(ui, width, &mut picked, &options, None, |index| {
            Some(t!(
                "moco-jog-distance-hint",
                distance = distances[index].text(unit)
            ))
        }) {
            jog.distances.insert(axis, (distances[picked], named));
        }
        button(ui, jog, true);
    });
    asked.or(jog.run(ui, &motor))
}

/// How fast a held button runs a motor whose click moves it `steps`, in
/// steps a second, never over its top speed (MF11).
fn run_speed(steps: i64, config: &AxisConfig) -> i64 {
    ((steps as f64 * DISTANCES_A_SECOND) as i64).clamp(1, config.top_speed())
}

/// The keys putting every motor of the rig not disabled on `frame` where it
/// is now, each keeping the fade of a key already there, or why they cannot
/// be set (MC14).
pub(super) fn pose(
    axes: &[Axis],
    moco: &ShotMoco,
    rig: &Rig,
    frame: u32,
) -> Result<Vec<(u32, MocoKey)>, String> {
    let points = Points::of(axes, rig);
    if let Some(why) = points.missing.first() {
        return Err(why.clone());
    }
    if points.moving {
        return Err(t!("moco-key-all-moving"));
    }
    axes.iter()
        .filter(|axis| !axis.disabled)
        .filter_map(|axis| Some((axis, Ready::of(axis, rig)?.at as f32)))
        .map(|(axis, value)| {
            if reach::keyable(axis, rig, value) != value {
                return Err(t!("moco-key-all-outside", name = axis.name.as_str()));
            }
            let fade = moco.key(axis.id, frame).map_or(Fade::default(), |k| k.fade);
            Ok((axis.id, MocoKey { frame, value, fade }))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(words: &str) -> AxisConfig {
        let words: Vec<String> = words.split(' ').map(str::to_owned).collect();
        AxisConfig::parse(&words).unwrap()
    }

    #[test]
    fn distances_are_whole_steps_of_the_motor() {
        assert_eq!(Distance::Units(10.0).steps(80.0), 800);
        assert_eq!(Distance::Units(0.1).steps(17.7778), 2);
        assert_eq!(Distance::Units(0.1).steps(1.0), 1, "never none");
        assert_eq!(Distance::Steps(100).steps(80.0), 100);
    }

    #[test]
    fn the_distances_offered_suit_the_motor() {
        let of = |words: &str| {
            let config = config(words);
            let (distances, picked) = offered(&config, MotorUnit::of(&config).as_ref());
            let numbers: Vec<_> = distances.iter().map(|d| d.number()).collect();
            (numbers.join(" "), distances[picked].number())
        };
        let is = |all: &str, picked: &str| (all.to_owned(), picked.to_owned());
        assert_eq!(
            of("axis=1 ready=1 scale=80 unit=mm"),
            is("1 0.1 1 10 50", "1")
        );
        assert_eq!(
            of("axis=1 ready=1 scale=2032 unit=in"),
            is("1 0.01 0.1 1 5", "0.1")
        );
        // The usual is shorter than a step, so the next is picked.
        assert_eq!(of("axis=1 ready=1 scale=1 unit=mm"), is("1 10 50", "10"));
        assert_eq!(of("axis=1 ready=1 scale=1"), is("1 10 100 1000", "100"));
        assert_eq!(of("axis=1 ready=1 scale=1 min=0 max=50"), is("1 10", "10"));
    }

    /// MC10: a lane's buttons move by the usual distance and the next.
    #[test]
    fn a_lane_moves_by_two_distances() {
        assert_eq!(usual_pair(2, 5), [2, 3]);
        assert_eq!(usual_pair(4, 5), [3, 4], "the usual is the longest");
        assert_eq!(usual_pair(0, 1), [0, 0], "only one is offered");
    }

    /// MC10, MF11: the steps the controller keeps are offered among the
    /// rest and used, until others are kept.
    #[test]
    fn a_lane_moves_by_the_distances_kept_on_the_controller() {
        let of = |words: &str| {
            let config = config(words);
            let unit = MotorUnit::of(&config);
            let kept = kept(&config, unit.is_some());
            let (distances, pair) = lane_offered(&config, unit.as_ref(), kept);
            pair.map(|index| distances[index].number()).join(" ")
        };
        let mm = "axis=1 ready=1 scale=80 unit=mm";
        assert_eq!(of(&format!("{mm} small=- large=-")), "1 10");
        assert_eq!(of(&format!("{mm} small=0.5 large=25")), "0.5 25");
        assert_eq!(of(&format!("{mm} small=25 large=0.5")), "0.5 25");
        assert_eq!(of(&format!("{mm} small=0.5 large=-")), "0.5 1");
        assert_eq!(of(&format!("{mm} small=- large=0.5")), "0.1 0.5");
        assert_eq!(
            of("axis=1 ready=1 scale=1 unit=- small=30 large=300"),
            "30 300"
        );
    }

    /// MC10: the decimals suit the unit, not the motor's resolution, unless
    /// the controller keeps a finer distance.
    #[test]
    fn positions_show_the_decimals_their_unit_needs() {
        let of = |text: &str| MotorUnit::of(&config(text)).unwrap().decimals;
        assert_eq!(of("axis=1 ready=1 scale=22755.57 unit=cm"), 2);
        assert_eq!(of("axis=1 ready=1 scale=17.7778 unit=deg"), 1);
        assert_eq!(of("axis=1 ready=1 scale=17.7778 unit=deg small=0.0562"), 1);
        assert_eq!(of("axis=1 ready=1 scale=800 unit=mm small=0.05"), 2);
        let turns = "axis=1 ready=1 speed=20000 scale=80000 min=0";
        assert_eq!(of(&format!("{turns} max=160000 unit=m")), 3);
        assert_eq!(of("axis=1 ready=1 scale=1 min=0 max=160000 unit=x"), 0);
        assert_eq!(of("axis=1 ready=1 scale=10 min=5 max=5 unit=x"), 1);
    }

    #[test]
    fn a_distance_is_kept_only_as_closely_as_it_moves() {
        let config = config("axis=1 ready=1 scale=17.7778 unit=deg");
        let unit = MotorUnit::of(&config);
        let keep = |distance| to_keep(distance, &config, unit.as_ref());
        assert_eq!(keep(Distance::Units(0.1)).as_deref(), Some("0.1"));
        assert_eq!(keep(Distance::Steps(1)).as_deref(), Some("0.0562"));
        assert_eq!(keep(Distance::Units(2_000_000.0)), None);
        let fine = AxisConfig {
            scale: 100_000.0,
            ..config.clone()
        };
        assert_eq!(to_keep(Distance::Steps(1), &fine, unit.as_ref()), None);
        assert_eq!(
            to_keep(Distance::Steps(100), &config, None).as_deref(),
            Some("100")
        );
    }

    #[test]
    fn a_held_button_runs_no_faster_than_the_motor_can() {
        let config = config("axis=1 ready=1 speed=6000");
        assert_eq!(run_speed(1, &config), 4);
        assert_eq!(run_speed(800, &config), 3200);
        assert_eq!(run_speed(4000, &config), 6000);
    }

    #[test]
    fn a_position_is_typed_with_or_without_its_unit() {
        let unit = MotorUnit {
            name: "mm".into(),
            scale: 80.0,
            decimals: 1,
        };
        assert_eq!(typed_steps(" 12.5 ", Some(&unit)), Some(1000));
        assert_eq!(typed_steps("−12.5 mm", Some(&unit)), Some(-1000));
        assert_eq!(typed_steps("250", None), Some(250));
        assert_eq!(typed_steps("far", None), None);
        assert_eq!(typed_steps("inf", None), None);
    }
}
