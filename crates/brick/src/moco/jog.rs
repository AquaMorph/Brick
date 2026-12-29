//! Moving a motor by hand: where it is, typed to send it elsewhere, and
//! the buttons that move it a distance for each click, or run it while they
//! are held (MC10); and keying where the rig's motors are (MC14).

use std::collections::BTreeMap;

use eframe::egui::{self, Align, Key, Layout, Stroke};

use super::details::{GRID_GAP, Points, half_width};
use super::*;
use crate::controls::{SEGMENT_HEIGHT, segmented_with_hints};
use crate::lighting::{VALUE_HEIGHT, details_card};
use crate::number_field;
use brick_moco::protocol::{AxisConfig, Motion};
use brick_moco::{Controller, Link};

/// How long a button is pressed before it runs the motor rather than moving
/// it a distance, in seconds.
const HOLD: f64 = 0.35;

/// How many of the distance picked a held button covers in a second, as far
/// as the motor's top speed goes.
const DISTANCES_A_SECOND: f64 = 4.0;

/// Width of the buttons either side of the distances.
const JOG_WIDTH: f32 = 34.0;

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

/// A jog button pressed and not let go yet.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Press {
    axis: u32,
    up: bool,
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
            ..Jog::default()
        }
    }

    /// Lets go of what was pressed or typed for an axis other than `axis`,
    /// as once another is selected.
    pub(super) fn follow(&mut self, axis: Option<u32>) {
        self.press = self.press.filter(|press| Some(press.axis) == axis);
        self.typing = self.typing.take().filter(|(id, ..)| Some(*id) == axis);
    }
}

/// What the card asks to be keyed where it is.
pub(super) enum Keyed {
    /// Its motor, at this position.
    This(f32),
    /// Every motor.
    All,
}

/// What moving a motor by hand asks for.
pub(super) enum Asked {
    /// Moving it to a position, in steps.
    To(i64),
    /// Running it at a speed, in steps a second.
    Run(i64),
    /// Letting go of a button that ran it.
    LetGo,
}

impl Asked {
    /// Asks it of motor `number` of `controller`.
    pub(super) fn send(self, controller: &mut Controller, number: u8) {
        match self {
            Asked::To(to) => {
                controller.move_to(BTreeMap::from([(number, to)]));
            }
            Asked::Run(speed) => controller.jog(BTreeMap::from([(number, speed)])),
            Asked::LetGo => controller.jog(BTreeMap::new()),
        }
    }
}

/// A motor the rig can move, in a card: where it is now, moving it by hand,
/// and keying it there, or all of them when the rig has more than one, with
/// why they cannot be in `all` (MC10, MC14). Returns what to key once it is
/// asked to.
pub(super) fn motor_card(
    ui: &mut egui::Ui,
    axis: &Axis,
    rig: &mut Rig,
    (jog, zeros): (&mut Jog, &mut Zeros),
    (busy, taking): (bool, bool),
    all: Option<Result<(), String>>,
) -> Option<Keyed> {
    let card = card_of(axis, rig).filter(|_| !taking);
    if card.is_none() {
        // Nothing is held or typed for a motor that cannot be moved.
        *jog = jog.fresh();
    }
    let (motor, config, at) = card.or_else(|| card_of(axis, rig))?;
    let unit = MotorUnit::for_axis(axis, rig);
    let still = !taking
        && rig
            .controllers()
            .all()
            .all(|c| c.snapshot().motion == Motion::Idle);
    let enabled = !busy && !taking;
    let mut keyed = None;
    let mut asked = None;
    ui.add_space(6.0);
    details_card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let zero = ToolButton::text(t!("moco-motor-zero")).framed();
                if ui
                    .add_enabled(enabled, zero)
                    .on_hover_text(t!("moco-motor-zero-hint"))
                    .clicked()
                    && still
                {
                    let this = BTreeMap::from([(motor.controller.clone(), vec![motor.axis])]);
                    zeros.zero(rig, Some(axis.name.as_str()), &this);
                }
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let to = readout(ui, axis, at, &config, unit.as_ref(), jog, enabled);
                    if let Some(to) = to.filter(|_| still) {
                        jog.typing = None;
                        ui.ctx().memory_mut(|m| m.surrender_focus(go_to_field()));
                        asked = Some(Asked::To(to));
                    }
                });
            });
        });
        if let Some((_, _, why)) = &jog.typing {
            let note = why.clone().unwrap_or_else(|| t!("moco-go-to-typing"));
            ui.add(egui::Label::new(dim(note).size(12.0)).wrap());
        }
        ui.add_space(4.0);
        let moved = jog_buttons(
            ui,
            axis.id,
            at,
            &config,
            unit.as_ref(),
            jog,
            (enabled, still),
        );
        asked = asked.take().or(moved);
        // Within a float's whole steps (MC10).
        let value = at as f32;
        let refused = if axis.clamp(value) != value {
            Some(t!("moco-set-keyframe-outside"))
        } else {
            (!enabled).then(|| t!("moco-set-keyframe-moving"))
        };
        let hint = t!("moco-set-keyframe-hint");
        let Some(all) = all else {
            let key = ToolButton::icon_text(Icon::Keyframe, t!("moco-set-keyframe")).primary();
            let width = ui.available_width();
            if key_button(ui, key, width, hint, refused) && still {
                keyed = Some(Keyed::This(value));
            }
            return;
        };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = GRID_GAP;
            let width = half_width(ui);
            let key = ToolButton::text(t!("moco-key-one")).framed();
            if key_button(ui, key, width, hint, refused) && still {
                keyed = Some(Keyed::This(value));
            }
            // Shown as it was for the moment a single step takes.
            let refused = all.err().filter(|_| still || !enabled);
            let hint = keymap::hint(ui.ctx(), Command::MocoKeyAll, t!("moco-key-all-hint"));
            let key = ToolButton::text(t!("moco-key-all")).primary();
            if key_button(ui, key, width, hint, refused) && still {
                keyed = Some(Keyed::All);
            }
        });
    });
    if let Some(asked) = asked
        && let Some(controller) = rig.controllers_mut().named_mut(&motor.controller)
    {
        asked.send(controller, motor.axis);
        rig.forget();
        ui.ctx().request_repaint();
    }
    keyed
}

/// A button setting keys, `width` wide, saying why while it is `refused`.
/// Returns whether it was clicked.
fn key_button(
    ui: &mut egui::Ui,
    button: ToolButton,
    width: f32,
    hint: String,
    refused: Option<String>,
) -> bool {
    ui.add_enabled(refused.is_none(), button.min_width(width))
        .on_hover_text(hint)
        .on_disabled_hover_text(refused.unwrap_or_default())
        .clicked()
}

/// The motor of `axis`, its settings, and where it is, in steps, while its
/// controller can move it.
fn card_of(axis: &Axis, rig: &Rig) -> Option<(Motor, AxisConfig, i64)> {
    let motor = axis.motor.as_ref()?;
    let snapshot = rig.snapshot(motor).filter(|s| s.link == Link::Connected)?;
    let config = snapshot.axes.get(&motor.axis).filter(|c| c.ready)?;
    let at = *snapshot.positions.get(&motor.axis)?;
    Some((motor.clone(), config.clone(), at))
}

/// Where the motor is, in its unit when it has one, its steps then small
/// above, which a click lets the user type elsewhere. Returns where to send
/// it, only once Enter is pressed, as clicking away must not move the rig
/// (MC10).
fn readout(
    ui: &mut egui::Ui,
    axis: &Axis,
    at: i64,
    config: &AxisConfig,
    unit: Option<&MotorUnit>,
    jog: &mut Jog,
    enabled: bool,
) -> Option<i64> {
    let show = |at: i64| match unit {
        Some(unit) => format!("{} {}", unit.number(at as f64), unit.name),
        None => t!("moco-steps", steps = at.unsigned_abs(), at = at.to_string()),
    };
    let small = match unit {
        Some(_) => t!(
            "moco-motor-now-at",
            steps = t!("moco-steps", steps = at.unsigned_abs(), at = at.to_string())
        ),
        None => t!("moco-motor-now"),
    };
    ui.add(egui::Label::new(dim(small).size(11.0)).truncate());
    let id = go_to_field();
    let size = egui::vec2(ui.available_width(), VALUE_HEIGHT);
    let Some((_, text, why)) = &mut jog.typing else {
        let shown = egui::Button::new(RichText::new(show(at)).size(20.0))
            .fill(theme::surface())
            .truncate()
            .min_size(size);
        if ui
            .add_enabled(enabled, shown)
            .on_hover_cursor(egui::CursorIcon::Text)
            .on_hover_text(t!("moco-go-to-hint"))
            .clicked()
        {
            jog.typing = Some((axis.id, String::new(), None));
            ui.ctx().memory_mut(|m| m.request_focus(id));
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
            .font(egui::FontId::proportional(20.0))
            .hint_text(show(at)),
    );
    number_field::mark(&field);
    if field.changed() {
        *why = None;
    }
    if !field.lost_focus() {
        return None;
    }
    if !ui.input(|i| i.key_pressed(Key::Enter)) || text.trim().is_empty() {
        jog.typing = None;
        return None;
    }
    let to = typed_steps(text, unit).filter(|to| (config.min..=config.max).contains(to));
    if to.is_none() {
        *why = Some(t!(
            "moco-go-to-outside",
            min = show(config.min),
            max = show(config.max)
        ));
    }
    // It stays open until it is taken, as while the motor still moves.
    field.request_focus();
    to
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
    let steps = distance.steps(config.scale);
    let (now, pressed, down) = ui.input(|i| {
        // A window no longer in front is not told of the button let go.
        let down = i.pointer.primary_down() && i.focused;
        (i.time, i.pointer.primary_pressed(), down)
    });
    let mut asked = None;
    let held = jog.press;
    if held.is_some() && !down {
        jog.press = None;
        if held.is_some_and(|press| press.running) {
            asked = Some(Asked::LetGo);
        }
    }
    let mut button = |ui: &mut egui::Ui, up: bool| {
        let to = if up {
            at.saturating_add(steps).min(config.max)
        } else {
            at.saturating_sub(steps).max(config.min)
        };
        // One past its limits only comes back.
        let room = if up { to > at } else { to < at };
        let this = held.filter(|press| press.up == up);
        let sign = if up { "+" } else { "−" };
        let name = format!("{sign}{}", distance.text(unit));
        // Held, it stays as it is while the motor runs.
        let enabled = enabled && room || this.is_some();
        let button = egui::Button::new(RichText::new(sign).size(18.0))
            .stroke(Stroke::new(1.0, theme::border()))
            .min_size(egui::vec2(JOG_WIDTH, SEGMENT_HEIGHT));
        let response = ui.add_enabled(enabled, button);
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::accesskit::Role::Button, enabled, &name)
        });
        let response = response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(format!("{name}\n{}", t!("moco-jog-hint")))
            .on_disabled_hover_text(t!("moco-nudge-disabled"));
        if response.clicked() && still && room && this.is_none_or(|press| !press.running) {
            asked = Some(Asked::To(to));
        }
        if pressed && still && response.is_pointer_button_down_on() {
            jog.press = Some(Press {
                axis,
                up,
                since: now,
                running: false,
            });
        }
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = GRID_GAP;
        let width = ui.available_width() - 2.0 * (JOG_WIDTH + GRID_GAP);
        button(ui, false);
        if segmented_with_hints(ui, width, &mut picked, &options, None, |index| {
            Some(t!(
                "moco-jog-distance-hint",
                distance = distances[index].text(unit)
            ))
        }) {
            jog.distances.insert(axis, (distances[picked], named));
        }
        button(ui, true);
    });
    if let Some(press) = &mut jog.press {
        if !press.running && still && now - press.since >= HOLD {
            press.running = true;
        }
        if press.running {
            let speed = run_speed(steps, config);
            asked = Some(Asked::Run(if press.up { speed } else { -speed }));
        }
        // Drawn often enough that it is not taken as let go of.
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(50));
    }
    asked
}

/// How fast a held button runs a motor whose click moves it `steps`, in
/// steps a second, never over its top speed (MF11).
fn run_speed(steps: i64, config: &AxisConfig) -> i64 {
    ((steps as f64 * DISTANCES_A_SECOND) as i64).clamp(1, config.top_speed())
}

/// The keys putting every motor of the rig on `frame` where it is now, each
/// keeping the fade of a key already there, or why they cannot be set
/// (MC14).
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
        .filter_map(|axis| Some((axis, card_of(axis, rig)?.2 as f32)))
        .map(|(axis, value)| {
            if axis.clamp(value) != value {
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
        };
        assert_eq!(typed_steps(" 12.5 ", Some(&unit)), Some(1000));
        assert_eq!(typed_steps("−12.5 mm", Some(&unit)), Some(-1000));
        assert_eq!(typed_steps("250", None), Some(250));
        assert_eq!(typed_steps("far", None), None);
        assert_eq!(typed_steps("inf", None), None);
    }
}
