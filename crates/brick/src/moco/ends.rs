//! Calibrating where a motor's travel begins and ends, in the Controllers
//! dialog, by moving it to each (MC17). The two become its soft limits on
//! the controller, and its lane in the project.

use brick_moco::protocol::{AxisConfig, Motion, POSITIONS, config_requests};
use brick_moco::{Controller, SetupState, Snapshot};
use eframe::egui::{self, Align, Layout};

use super::jog::jog_buttons;
use super::*;
use crate::project_settings::{card, divider, primary, secondary, section};

/// Soft limits, the lowest and the highest, in steps.
type Limits = (i64, i64);

/// Width of the buttons at the right of the calibration's rows.
const BUTTON_WIDTH: f32 = 96.0;

/// A controller's motor, by its port and its number.
#[derive(Debug, Clone, PartialEq)]
struct At {
    port: String,
    number: u8,
}

/// What was sent to the controller, until it is done.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Sent {
    /// Limits as wide as they go, to reach past the old ones.
    Lift,
    /// The ends found, `kept` on a board that can save them.
    Save { limits: Limits, kept: bool },
}

/// A calibration under way.
struct Open {
    motor: At,
    jog: Jog,
    begin: Option<i64>,
    end: Option<i64>,
    /// Its limits before, put back unless the ends are saved.
    before: Limits,
    /// Whether the controller may have other limits than those before.
    changed: bool,
    sent: Option<(u64, Sent)>,
    /// Why the controller refused the last sent.
    note: Option<String>,
    /// Whether the dialog showed it since it was last followed.
    shown: bool,
}

/// Limits to put back once the controller can take them.
struct Restore {
    motor: At,
    limits: Limits,
    sent: Option<u64>,
}

/// Ends the controller took, for the dialog's draft.
pub(super) struct Saved {
    motor: At,
    limits: Limits,
    /// Whether the board saved them.
    pub(super) kept: bool,
}

impl Saved {
    /// The motor's number.
    pub(super) fn number(&self) -> u8 {
        self.motor.number
    }

    /// The settings the motor has now.
    pub(super) fn settings(&self) -> [(String, String); 2] {
        settings(self.limits)
    }
}

/// The calibration of a motor's ends, one motor at a time.
#[derive(Default)]
pub(super) struct Ends {
    open: Option<Open>,
    restore: Vec<Restore>,
    saved: Option<Saved>,
}

/// The settings that give a motor its limits.
fn settings((min, max): Limits) -> [(String, String); 2] {
    [("min", min), ("max", max)].map(|(key, at)| (key.to_owned(), at.to_string()))
}

/// The controller on `port`, while it is connected.
fn connected<'a>(port: &str, rig: &'a mut Rig) -> Option<&'a mut Controller> {
    rig.controllers_mut()
        .on_port_mut(port)
        .filter(|c| c.connected())
}

impl Open {
    /// The ends as limits, whichever of them is lower, once both are set
    /// and apart.
    fn limits(&self) -> Option<Limits> {
        let (begin, end) = (self.begin?, self.end?);
        (begin != end).then(|| (begin.min(end), begin.max(end)))
    }
}

impl Ends {
    /// Whether motor `number` of the controller on `port` is calibrated.
    pub(super) fn is_of(&self, port: &str, number: u8) -> bool {
        self.open
            .as_ref()
            .is_some_and(|open| open.motor.port == port && open.motor.number == number)
    }

    /// Whether the controller on `port` may have limits lifted for a
    /// calibration, which must not be saved on it.
    pub(super) fn holds(&self, port: &str) -> bool {
        let open = self.open.iter().map(|open| &open.motor);
        let restore = self.restore.iter().map(|restore| &restore.motor);
        open.chain(restore).any(|motor| motor.port == port)
    }

    /// Starts calibrating the motor `config` is of.
    pub(super) fn start(&mut self, port: &str, config: &AxisConfig) {
        self.close();
        self.open = Some(Open {
            motor: At {
                port: port.to_owned(),
                number: config.axis,
            },
            jog: Jog::default(),
            begin: None,
            end: None,
            before: (config.min, config.max),
            changed: false,
            sent: None,
            note: None,
            shown: true,
        });
    }

    /// Gives the calibration up, putting back limits it lifted.
    fn close(&mut self) {
        if let Some(open) = self.open.take().filter(|open| open.changed) {
            self.restore.push(Restore {
                motor: open.motor,
                limits: open.before,
                sent: None,
            });
        }
    }

    /// Ends saved on the controller on `port` since last asked.
    pub(super) fn take_saved(&mut self, port: &str) -> Option<Saved> {
        self.saved.take_if(|saved| saved.motor.port == port)
    }

    /// Notes what the controllers took: the project's motor has its lane
    /// between the ends saved. A calibration no longer shown, as when
    /// another page is picked, the dialog closed, or the controller lost, is
    /// given up.
    pub(super) fn follow(
        &mut self,
        ctx: &egui::Context,
        axes: &[Axis],
        rig: &mut Rig,
        changes: &mut Vec<Change>,
        errors: &mut Vec<String>,
    ) {
        if let Some(open) = &mut self.open {
            let shown = std::mem::take(&mut open.shown);
            let controller = connected(&open.motor.port, rig);
            let lost = controller.is_none();
            let mut saved = None;
            if let (Some((id, sent)), Some(controller)) = (open.sent, controller) {
                match controller.setup_state(id) {
                    Some(SetupState::Running) => {}
                    Some(SetupState::Failed(why)) => {
                        open.sent = None;
                        if !shown {
                            errors.push(why.clone());
                        }
                        open.note = Some(why);
                    }
                    Some(SetupState::Done) => {
                        open.sent = None;
                        if let Sent::Save { limits, kept } = sent {
                            saved = Some((limits, kept, controller.name()));
                        }
                    }
                    None => open.sent = None,
                }
            }
            let saving = matches!(open.sent, Some((_, Sent::Save { .. })));
            if let Some((limits, kept, name)) = saved {
                for axis in axes {
                    if let Some(motor) = &axis.motor
                        && motor.axis == open.motor.number
                        && name.as_deref() == Some(motor.controller.as_str())
                    {
                        changes.push(Change::SetAxis(Axis {
                            motor: Some(Motor {
                                min: limits.0 as f32,
                                max: limits.1 as f32,
                                ..motor.clone()
                            }),
                            ..axis.clone()
                        }));
                    }
                }
                self.saved = Some(Saved {
                    motor: open.motor.clone(),
                    limits,
                    kept,
                });
                self.open = None;
            } else if lost || (!shown && !saving) {
                self.close();
            }
        }
        self.restore.retain_mut(|restore| {
            let Some(controller) = connected(&restore.motor.port, rig) else {
                restore.sent = None;
                return true;
            };
            match restore.sent.and_then(|id| controller.setup_state(id)) {
                Some(SetupState::Running) => true,
                Some(SetupState::Done) => false,
                Some(SetupState::Failed(why)) => {
                    errors.push(why);
                    false
                }
                None => {
                    // Taken once the motors are at rest.
                    let values = settings(restore.limits);
                    let requests = config_requests(Some(restore.motor.number), &values);
                    restore.sent = Some(controller.setup(requests));
                    true
                }
            }
        });
        if !self.restore.is_empty() || self.open.as_ref().is_some_and(|o| o.sent.is_some()) {
            ctx.request_repaint_after(std::time::Duration::from_millis(30));
        }
    }

    /// The calibration, on the motor's page: moving the motor, each end with
    /// a button setting it where the motor is, and saving them, or leaving
    /// the limits as they were.
    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        rig: &mut Rig,
        snapshot: &Snapshot,
        config: &AxisConfig,
    ) {
        let Some(open) = &mut self.open else {
            return;
        };
        open.shown = true;
        let unit = MotorUnit::of(config);
        let show = |at: i64| match &unit {
            Some(unit) => format!("{} {}", unit.number(at as f64), unit.name),
            None => t!("moco-steps", steps = at.unsigned_abs(), at = at.to_string()),
        };
        let at = snapshot
            .positions
            .get(&config.axis)
            .copied()
            .filter(|_| config.ready);
        let still = rig
            .controllers()
            .all()
            .all(|c| c.snapshot().motion == Motion::Idle);
        let ready = still && open.sent.is_none() && at.is_some();
        if !still {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(30));
        }
        let (mut cancel, mut send, mut asked) = (false, None, None);
        section(ui, &t!("moco-ends"));
        card(ui, |ui| {
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.set_min_height(24.0);
                ui.label(dim(t!("moco-motor-now")));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let text = at.map_or_else(|| "—".to_owned(), show);
                    ui.label(RichText::new(text).size(16.0));
                    if !still && ui.add(secondary(&t!("moco-stop-rig"))).clicked() {
                        rig.stop();
                    }
                });
            });
            ui.add_space(6.0);
            if let Some(at) = at {
                let id = u32::from(config.axis);
                let enabled = (open.sent.is_none(), ready);
                asked = jog_buttons(ui, id, at, config, unit.as_ref(), &mut open.jog, enabled);
            }
            ui.add_space(8.0);
            ui.add(egui::Label::new(dim(t!("moco-ends-help")).size(12.0)).wrap());
            ui.add_space(8.0);
            for (label, set, hint, end) in [
                (
                    t!("moco-ends-begin"),
                    t!("moco-ends-set-begin"),
                    t!("moco-ends-set-begin-hint"),
                    &mut open.begin,
                ),
                (
                    t!("moco-ends-end"),
                    t!("moco-ends-set-end"),
                    t!("moco-ends-set-end-hint"),
                    &mut open.end,
                ),
            ] {
                divider(ui);
                let value = end.map_or_else(|| dim(t!("moco-ends-unset")), |at| show(at).into());
                if row(ui, label.into(), Some(value), &set, &hint, ready) {
                    *end = at;
                    open.note = None;
                }
            }
            if config.limited() {
                divider(ui);
                let limits = t!(
                    "moco-ends-limits",
                    min = show(config.min),
                    max = show(config.max)
                );
                let (lift, hint) = (t!("moco-ends-lift"), t!("moco-ends-lift-hint"));
                if row(ui, dim(limits).size(12.0), None, &lift, &hint, ready) {
                    send = Some(Sent::Lift);
                }
            }
            divider(ui);
            let limits = open.limits();
            let same = open.begin.is_some() && open.begin == open.end;
            let note = open
                .note
                .clone()
                .or_else(|| same.then(|| t!("moco-ends-same")));
            if let Some(note) = note {
                ui.add_space(6.0);
                let text = RichText::new(note).size(12.0).color(theme::brick_hover());
                ui.add(egui::Label::new(text).wrap());
            }
            ui.add_space(10.0);
            ui.allocate_ui_with_layout(
                Vec2::new(ui.available_width(), 30.0),
                Layout::right_to_left(Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if ui
                        .add_enabled(ready && limits.is_some(), primary(&t!("moco-ends-save")))
                        .on_hover_text(t!("moco-ends-save-hint"))
                        .on_disabled_hover_text(t!("moco-ends-save-disabled"))
                        .clicked()
                    {
                        let kept = snapshot.persistent_points;
                        send = limits.map(|limits| Sent::Save { limits, kept });
                    }
                    cancel = ui
                        .add_enabled(open.sent.is_none(), secondary(&t!("cancel")))
                        .on_hover_text(t!("moco-ends-cancel-hint"))
                        .clicked();
                },
            );
            ui.add_space(10.0);
        });
        let controller = connected(&open.motor.port, rig);
        if cancel {
            self.close();
        } else if let (Some(sent), Some(controller)) = (send, controller) {
            let (limits, save) = match sent {
                Sent::Lift => ((*POSITIONS.start(), *POSITIONS.end()), false),
                Sent::Save { limits, kept } => (limits, kept),
            };
            let mut requests = config_requests(Some(config.axis), &settings(limits));
            if save {
                requests.push("save".into());
            }
            open.sent = Some((controller.setup(requests), sent));
            open.changed = true;
            open.note = None;
        } else if let Some(asked) = asked {
            if let Some(controller) = connected(&open.motor.port, rig) {
                asked.send(controller, config.axis);
            }
            rig.forget();
        } else {
            return;
        }
        ui.ctx().request_repaint();
    }
}

/// What a row says, with its value, and its button at the right. Returns
/// whether it was clicked.
fn row(
    ui: &mut egui::Ui,
    label: RichText,
    value: Option<RichText>,
    button: &str,
    hint: &str,
    enabled: bool,
) -> bool {
    ui.horizontal(|ui| {
        ui.set_min_height(42.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let button = secondary(button).min_size(Vec2::new(BUTTON_WIDTH, 30.0));
            let clicked = ui
                .add_enabled(enabled, button)
                .on_hover_text(hint)
                .clicked();
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                ui.add(egui::Label::new(label).wrap());
                if let Some(value) = value {
                    ui.add(egui::Label::new(value).truncate());
                }
            });
            clicked
        })
        .inner
    })
    .inner
}
