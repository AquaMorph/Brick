//! Calling where the motors are zero, and undoing it (MC10, MC15). Keys are
//! measured from zero, so one set by mistake would move what every shot
//! keys to somewhere else on the set.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use eframe::egui::{self, Align, Layout};

use super::details::GRID_GAP;
use super::*;
use brick_moco::protocol::Motion;

/// How long a controller is given to say it took a new zero.
const TAKEN: Duration = Duration::from_secs(2);

/// Motors' positions in steps, by their controller's name and their number.
type Positions = BTreeMap<String, BTreeMap<u8, i64>>;

/// A zero set, to undo.
#[derive(Debug, Clone, PartialEq)]
struct Zeroed {
    /// The axis it was set for, or `None` for every motor.
    axis: Option<String>,
    /// Where each motor was as measured from the zero before.
    from: Positions,
}

/// Positions sent to the controllers, until they say they took them.
struct Sent {
    positions: Positions,
    at: Instant,
    /// The zero it set, or `None` when it undid the last.
    set: Option<Zeroed>,
}

/// The zeros set since the program started, the last at the end.
#[derive(Default)]
pub(super) struct Zeros {
    set: Vec<Zeroed>,
    sent: Option<Sent>,
}

/// Where the motors of `positions` are now, or `None` when one is not known.
fn now(positions: &Positions, rig: &Rig) -> Option<Positions> {
    positions
        .iter()
        .map(|(name, motors)| {
            let snapshot = rig.controller(name).ok()?.snapshot();
            let at = motors
                .keys()
                .map(|motor| Some((*motor, *snapshot.positions.get(motor)?)))
                .collect::<Option<_>>()?;
            Some((name.clone(), at))
        })
        .collect()
}

/// Whether every controller is at rest, as they must be to take a zero.
fn at_rest(rig: &Rig) -> bool {
    rig.controllers()
        .all()
        .all(|c| c.snapshot().motion == Motion::Idle)
}

impl Zeros {
    /// Calls where the motors of `groups` are zero, those of `axis` alone
    /// or every motor's.
    pub(super) fn zero(
        &mut self,
        rig: &mut Rig,
        axis: Option<&str>,
        groups: &BTreeMap<String, Vec<u8>>,
    ) {
        let zero: Positions = groups
            .iter()
            .map(|(name, motors)| (name.clone(), motors.iter().map(|m| (*m, 0)).collect()))
            .collect();
        if self.sent.is_some() || !at_rest(rig) {
            return;
        }
        let Some(from) = now(&zero, rig) else {
            return;
        };
        // Zero already, there is nothing to undo.
        if from != zero {
            let set = Zeroed {
                axis: axis.map(str::to_owned),
                from,
            };
            self.send(rig, zero, Some(set));
        }
    }

    /// Measures from the zero before the last again, wherever the motors
    /// went since.
    fn undo(&mut self, rig: &mut Rig) {
        let Some(last) = self.set.last() else {
            return;
        };
        if self.sent.is_some() || !at_rest(rig) {
            return;
        }
        let Some(mut positions) = now(&last.from, rig) else {
            return;
        };
        for (name, motors) in &mut positions {
            for (motor, at) in motors {
                *at += last.from[name][motor];
            }
        }
        self.send(rig, positions, None);
    }

    fn send(&mut self, rig: &mut Rig, positions: Positions, set: Option<Zeroed>) {
        for (name, motors) in &positions {
            if let Ok(controller) = rig.controller(name) {
                controller.set_positions(motors.clone());
            }
        }
        rig.forget();
        self.sent = Some(Sent {
            positions,
            at: Instant::now(),
            set,
        });
    }

    /// Notes what the controllers took, and forgets the zeros of any no
    /// longer connected, as it may start again measuring from elsewhere.
    /// Once they took one, returns what to add to a position measured from
    /// the zero before to measure it from the new one.
    pub(super) fn follow(&mut self, ctx: &egui::Context, rig: &Rig) -> Option<Positions> {
        self.set.retain(|zeroed| now(&zeroed.from, rig).is_some());
        let sent = self.sent.as_ref()?;
        let mut by = None;
        if now(&sent.positions, rig).as_ref() == Some(&sent.positions) {
            match self.sent.take().and_then(|sent| sent.set) {
                Some(zeroed) => {
                    let mut from = zeroed.from.clone();
                    let steps = from.values_mut().flat_map(BTreeMap::values_mut);
                    steps.for_each(|steps| *steps = -*steps);
                    by = Some(from);
                    self.set.push(zeroed);
                }
                None => by = self.set.pop().map(|zeroed| zeroed.from),
            }
        } else if sent.at.elapsed() >= TAKEN {
            // Refused, which an error says.
            self.sent = None;
        }
        ctx.request_repaint_after(Duration::from_millis(20));
        by
    }

    #[cfg(test)]
    pub(super) fn count(&self) -> usize {
        self.set.len()
    }

    /// Follows a controller to its new name.
    pub(super) fn rename(&mut self, from: &str, to: &str) {
        for zeroed in &mut self.set {
            if let Some(motors) = zeroed.from.remove(from) {
                zeroed.from.insert(to.to_owned(), motors);
            }
        }
    }

    /// Which zero was set last, with a button to undo it and one to leave
    /// it at that, once there is one (MC15).
    pub(super) fn show(&mut self, ui: &mut egui::Ui, enabled: bool, rig: &mut Rig) {
        let Some(last) = self.set.last() else {
            return;
        };
        let text = match &last.axis {
            Some(axis) => t!("moco-zeroed-one", name = axis.as_str()),
            None => t!("moco-zeroed-all"),
        };
        let (mut undo, mut dismiss) = (false, false);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = GRID_GAP;
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                dismiss = ui
                    .add(ToolButton::icon(Icon::Cross, t!("dismiss")))
                    .on_hover_text(t!("moco-zero-keep-hint"))
                    .clicked();
                let button = ToolButton::text(t!("moco-undo-zero")).framed();
                undo = ui
                    .add_enabled(enabled && self.sent.is_none(), button)
                    .on_hover_text(t!("moco-undo-zero-hint"))
                    .clicked();
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add(egui::Label::new(RichText::new(text).size(13.0)).truncate());
                });
            });
        });
        if undo {
            self.undo(rig);
        } else if dismiss {
            self.set.clear();
        }
    }
}
