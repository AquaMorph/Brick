//! Showing that the rig is not where the keys put it at the playhead, as
//! after the playhead was moved, which never moves the rig (MC5, MC23).

use eframe::egui::{self, Align, Layout, Rect};

use super::details::{Dot, status_dot};
use super::*;
use brick_camera::Setting;
use brick_moco::{focus_choice, focus_choices};

/// How long the rig is elsewhere before the tab says so, so it does not
/// flash with every step of a drag the rig follows.
const DELAY: f32 = 0.25;

/// The least space between the move and what is said beside it.
const GAP: f32 = 16.0;

/// More than what the button has beside its label, and the text its dot.
const BUTTON_ROOM: f32 = 52.0;
const DOT_ROOM: f32 = 32.0;

/// What of the rig is not where the keys put it at the playhead.
#[derive(Default)]
pub(super) struct Astray {
    /// The names of the axes elsewhere.
    names: Vec<String>,
    /// The frame the rig was last sent to, while the keys still put it
    /// there where it is.
    at: Option<u32>,
    /// Whether every keyed axis that says where it is, and at least one, is
    /// where the keys put it.
    there: bool,
    /// Whether it has been elsewhere for long enough to say so.
    shown: bool,
}

impl Astray {
    /// The names of the axes elsewhere, once that is to be said.
    pub(super) fn names(&self) -> Option<String> {
        self.shown.then(|| self.names.join(", "))
    }

    #[cfg(test)]
    pub(super) fn shown(&self) -> bool {
        self.shown
    }

    /// The frame the rig is at, if it is known to be at one.
    #[cfg(test)]
    pub(super) fn at(&self) -> Option<u32> {
        self.at
    }

    pub(super) fn there(&self) -> bool {
        self.there
    }
}

/// Whether `axis`, now at `now`, is where the keys put it on `frame`, as the
/// camera or the controller has it. `None` where they put it nowhere.
pub(super) fn in_place(
    axis: &Axis,
    moco: &ShotMoco,
    frame: u32,
    now: f32,
    cameras: &Cameras,
) -> Option<bool> {
    let value = axis.clamp(moco.value(axis.id, frame)?);
    Some(match axis.kind {
        AxisKind::Motor => value as i64 == now as i64,
        AxisKind::Focus => focus_choices(cameras)
            .and_then(|choices| focus_choice(choices, value))
            .is_none_or(|at| cameras.settings().get(Setting::Focus) == Some(at)),
    })
}

/// Whether `axis` is where the keys put it on `frame`. A lens whose steps
/// are counted is nowhere known until it is first sent somewhere, so it is
/// not there (C22). `None` where the keys put it nowhere, or a motor does not
/// say where it is.
fn placed(axis: &Axis, moco: &ShotMoco, frame: u32, movers: Movers<'_>) -> Option<bool> {
    match movers.rig.current(axis, movers.cameras) {
        Some(now) => in_place(axis, moco, frame, now, movers.cameras),
        None if axis.kind == AxisKind::Focus && movers.cameras.focus_pace().is_some() => {
            moco.value(axis.id, frame).map(|_| false)
        }
        None => None,
    }
}

/// How wide `text` is on a button or beside one.
fn text_width(ui: &egui::Ui, text: &str) -> f32 {
    let font = egui::TextStyle::Button.resolve(ui.style());
    ui.painter()
        .layout_no_wrap(text.to_owned(), font, theme::text())
        .size()
        .x
}

/// The room the button takes, with its icon and what is around it.
fn button_width(ui: &egui::Ui) -> f32 {
    text_width(ui, &t!("moco-move-rig")) + BUTTON_ROOM
}

/// The room the move leaves at its right, whether or not anything is said,
/// so the button always fits and nothing moves as it comes and goes.
pub(super) fn room(ui: &egui::Ui) -> f32 {
    GAP + button_width(ui)
}

impl MocoTab {
    /// Notes which axes are not where `moco` puts them at the playhead. Not
    /// while the timeline plays or a preview is recorded, when the playhead
    /// is not where the rig is wanted.
    pub(super) fn find_astray(
        &mut self,
        ctx: &egui::Context,
        axes: &[Axis],
        moco: &ShotMoco,
        movers: Movers<'_>,
    ) {
        let Movers { cameras, rig } = movers;
        let mut found = Astray::default();
        if self.timeline.playing.is_none() && !self.previewing() {
            let frame = self.playhead_frame();
            for axis in axes.iter().filter(|axis| rig.reachable(axis, cameras)) {
                match placed(axis, moco, frame, movers) {
                    Some(true) => found.there = true,
                    Some(false) => found.names.push(axis.name.clone()),
                    None => {}
                }
            }
            found.there &= found.names.is_empty();
            let holds = |frame: &u32| {
                axes.iter()
                    .filter(|axis| rig.reachable(axis, cameras))
                    .all(|axis| placed(axis, moco, *frame, movers) != Some(false))
            };
            found.at = rig.frame().filter(holds);
        }
        // On its way it may be about to get there, so it is not said anew.
        let astray = !found.names.is_empty() && (self.astray.shown || !rig.under_way());
        let id = egui::Id::unique("moco_astray");
        let delay = if astray { DELAY } else { 0.0 };
        found.shown = astray && ctx.animate_bool_with_time(id, astray, delay) >= 1.0;
        self.astray = found;
    }

    /// At the right of the bar over the lanes, beside the move in `row`:
    /// where the rig is, and sending it to the playhead. The bar is there
    /// anyway, so nothing moves as this comes and goes. Without room for
    /// both, only the button shows.
    pub(super) fn astray_notice(&mut self, ui: &mut egui::Ui, row: Rect, rig: &Rig) {
        if !self.astray.shown {
            return;
        }
        let here = self.playhead_frame();
        let text = match self.astray.at {
            Some(frame) => t!("moco-rig-at", frame = frame),
            None => t!("moco-rig-astray", frame = here),
        };
        let bar = ui.max_rect();
        let left = (row.right() + GAP).min(bar.right());
        let area = Rect::from_x_y_ranges(left..=bar.right(), row.y_range());
        let ui = &mut ui.new_child(
            egui::UiBuilder::new()
                .id_salt("moco_astray_notice")
                .max_rect(area)
                .layout(Layout::right_to_left(Align::Center)),
        );
        ui.spacing_mut().item_spacing.x = 8.0;
        let both = button_width(ui) + text_width(ui, &text) + DOT_ROOM;
        let going = rig.under_way() && rig.frame() == Some(here);
        let send = ToolButton::icon_text(Icon::MocoRig, t!("moco-move-rig")).primary();
        let hint = keymap::hint(ui.ctx(), Command::MocoMoveRig, t!("moco-move-rig-hint"));
        if ui
            .add_enabled(!going, send)
            .on_hover_text(format!("{text}\n{hint}"))
            .clicked()
        {
            self.send_rig();
        }
        if area.width() >= both {
            ui.label(text).on_hover_text(t!("moco-rig-astray-hint"));
            status_dot(ui, Dot::Lit);
        }
    }
}
