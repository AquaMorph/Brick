//! The MOCO tab: motion control. The rig's axes, which the user adds, each
//! with a lane of keys on a timeline of the active shot, a small monitor of
//! live view, moving the rig to a frame and previewing a move at the pace
//! the rig can keep, and undo for changes to the keys (W11, MC1-MC10). An
//! axis is the lens's focus where the camera sets it digitally (MC2), or a
//! motor of a Brick MOCO controller (MC9, MC10).

use std::ops::RangeInclusive;

use eframe::egui::{self, Align, Layout, RichText, Vec2};

use crate::animation::{BAR_MARGIN, Beside, SidePanel, TRANSPORT_HEIGHT, transport_frame};
use crate::camera::Cameras;
use crate::controls::{Icon, ToolButton};
use crate::curves::{self, Side, shown_side};
use crate::direct::{dim, no_take, panel_frame};
use crate::empty;
use crate::keymap::{self, Command, Group};
use crate::lane_timeline::{
    self, LaneTimeline, TransportButton, history_buttons, transport_buttons,
};
use crate::theme;
use brick_project::{
    Axis, AxisKind, Fade, MOTORS, MocoKey, Motor, Project, ShotId, ShotKey, ShotMoco,
};

mod controller;
mod details;
mod lane;
mod preview;
mod rig;

pub use rig::{Rig, Status as RigStatus};

use controller::add_motor_menu;
use lane::Drag;
use preview::Preview;

/// The widths the details at the right can take (MC3).
pub const DETAILS_WIDTHS: RangeInclusive<u16> = 280..=600;

/// Width of the column at the left of the timeline naming each axis,
/// pinned as the lanes scroll across.
const HEADER_WIDTH: f32 = 180.0;

/// The frames a key can be put on.
const FRAMES: RangeInclusive<u32> = 1..=99_999;

/// The MOCO tab's layout, saved with the application settings (P11, MC3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Remembered {
    /// The width of the details, within [`DETAILS_WIDTHS`].
    pub details_width: u16,
    /// What the panel beside the details shows: the X-sheet (AT48) or
    /// the notes (DT16).
    pub side: SidePanel,
}

impl Default for Remembered {
    fn default() -> Self {
        Self {
            details_width: 320,
            side: SidePanel::None,
        }
    }
}

struct MotorUnit {
    name: String,
    scale: f64,
}

impl MotorUnit {
    fn for_axis(axis: &Axis, rig: &Rig) -> Option<Self> {
        let motor = axis.motor.as_ref()?;
        let snapshot = rig.snapshot(motor)?;
        let config = snapshot.axes.get(&motor.axis)?;
        let name = config.unit.as_deref()?.trim();
        let scale = config.scale;
        (axis.kind == AxisKind::Motor && !name.is_empty() && scale.is_finite() && scale > 0.0).then(
            || Self {
                name: name.to_owned(),
                scale,
            },
        )
    }

    fn number(&self, steps: f64) -> String {
        // Keep enough decimals to distinguish adjacent steps.
        let decimals = self.scale.log10().ceil().max(2.0) as usize;
        format!("{:.*}", decimals, steps.round() / self.scale)
    }

    fn parse(&self, text: &str) -> Option<f64> {
        let steps = text.trim().replace('−', "-").parse::<f64>().ok()? * self.scale;
        steps.is_finite().then(|| steps.round())
    }

    fn field<'a>(unit: Option<&'a Self>, field: egui::DragValue<'a>) -> egui::DragValue<'a> {
        match unit {
            Some(u) => field
                .custom_formatter(move |v, _| u.number(v))
                .custom_parser(move |s| u.parse(s))
                .suffix(format!(" {}", u.name)),
            None => field,
        }
    }
}

fn format_value(axis: &Axis, value: f32, unit: Option<&MotorUnit>) -> String {
    match (axis.kind, unit) {
        (AxisKind::Focus, _) => format!("{}%", value.round()),
        (AxisKind::Motor, Some(u)) => format!("{} {}", u.number(value.into()), u.name),
        (AxisKind::Motor, None) => {
            let at = value.round() as i64;
            t!("moco-steps", steps = at.unsigned_abs(), at = at.to_string())
        }
    }
}

/// What an axis of `kind` is called.
fn kind_name(kind: AxisKind) -> String {
    match kind {
        AxisKind::Focus => t!("moco-axis-focus"),
        AxisKind::Motor => t!("moco-axis-motor"),
    }
}

/// What moves the rig: the camera, for its focus, and the controller, for
/// its motors (MC2, MC9).
#[derive(Clone, Copy)]
struct Movers<'a> {
    cameras: &'a Cameras,
    rig: &'a Rig,
}

/// An axis's key, by the axis's id and the key's frame.
type KeyId = (u32, u32);

/// What the tab changes, carried out after drawing.
#[derive(Debug, Clone, PartialEq)]
enum Change {
    /// Puts an axis's key in place, moving it from `from` when it was
    /// elsewhere, and selects it.
    Put {
        axis: u32,
        from: Option<u32>,
        key: MocoKey,
    },
    /// Takes away an axis's key on a frame.
    Remove {
        axis: u32,
        frame: u32,
    },
    AddAxis(Axis),
    SetAxis(Axis),
    RemoveAxis(u32),
}

/// A key being changed in the details, from pressing a slider or field
/// until it is let go or typing in it ends, shown on the timeline meanwhile
/// and saved once then (MC4).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Held {
    axis: u32,
    /// The frame it is on as saved.
    from: u32,
    key: MocoKey,
}

/// One change to a shot's keys, kept so it can be undone (MC7).
struct Edit {
    before: ShotMoco,
    after: ShotMoco,
}

/// The undo and redo history of the shot's keys (MC7).
#[derive(Default)]
struct History {
    undo: Vec<Edit>,
    redo: Vec<Edit>,
}

/// How far the shot reaches, in frames from its first (MC6).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Span {
    /// The last frame keyed.
    keys: usize,
    /// The frames of the active take.
    take: usize,
    /// The X-sheet's planned length (AT23).
    planned: usize,
}

impl Span {
    /// Where playback and a preview stop: the furthest of the three.
    fn end(self) -> usize {
        self.keys.max(self.take).max(self.planned)
    }
}

pub struct MocoTab {
    /// The shot everything below belongs to.
    shot: Option<ShotKey>,
    /// The playhead, playback, and how the timeline is zoomed and scrolled
    /// (MC3, MC6).
    timeline: LaneTimeline,
    /// The axis selected, by id, whose details show.
    axis: Option<u32>,
    /// The selected axis's key whose details show, by its frame.
    key: Option<u32>,
    drag: Option<Drag>,
    side: Side,
    curves: curves::Editor,
    held: Option<Held>,
    commands: Vec<Command>,
    history: History,
    /// The shot's keys as the tab last left them, to notice a change made
    /// without it, such as an axis removed with its keys (MC7).
    known: Option<ShotMoco>,
    /// The ids of the axes there were then.
    known_axes: Vec<u32>,
    /// The move being previewed, or last previewed (MC6).
    preview: Option<Preview>,
    /// Asked to send the rig to the playhead's frame (MC5).
    move_rig: bool,
    /// An axis waiting for its removal to be confirmed (MC2).
    removing: Option<u32>,
    /// An axis's name as it is typed, until typing ends.
    naming: Option<(u32, String)>,
    /// Whether the selected axis's settings show under its name (MC2).
    setup: bool,
    /// The Controllers dialog, while it is open (MC9, MC11).
    controllers: Option<controller::Dialog>,
    /// Whether a move that failed may be sent again, as the user asked
    /// for one (MC9).
    retry_rig: bool,
}

impl Default for MocoTab {
    fn default() -> Self {
        Self {
            shot: None,
            timeline: LaneTimeline::new(HEADER_WIDTH),
            axis: None,
            key: None,
            drag: None,
            side: Side::default(),
            curves: curves::Editor::default(),
            held: None,
            commands: Vec::new(),
            history: History::default(),
            known: None,
            known_axes: Vec::new(),
            preview: None,
            move_rig: false,
            removing: None,
            naming: None,
            setup: false,
            controllers: None,
            retry_rig: false,
        }
    }
}

impl MocoTab {
    /// Reads the tab's keyboard shortcuts (MC4, MC6, MC7). Stepping
    /// repeats while its key is held.
    pub fn read_keys(&mut self, ctx: &egui::Context) {
        if ctx.text_edit_focused() || egui::Popup::is_any_open(ctx) || self.removing.is_some() {
            return;
        }
        let keymap = keymap::current(ctx);
        let found = ctx
            .input_mut(|input| keymap.consume(input, |command, _| command.group() == Group::Moco));
        self.commands.extend(
            found
                .into_iter()
                .filter(|(command, repeat)| !repeat || command.repeats())
                .map(|(c, _)| c),
        );
    }

    /// Stops playback, a drag, and a preview being taken, for example when
    /// another tab is shown.
    pub fn stop(&mut self) {
        self.timeline.playing = None;
        self.commands.clear();
        if self.curves.end_drag() {
            self.held = None;
        }
        self.drag = None;
        self.move_rig = false;
        if let Some(preview) = &mut self.preview {
            preview.stop();
        }
    }

    /// Whether a preview is taking its frames (MC6).
    pub fn previewing(&self) -> bool {
        self.preview.as_ref().is_some_and(Preview::taking)
    }

    /// How many frames the preview has taken, of how many, if there is one.
    #[cfg(test)]
    pub fn preview_progress(&self) -> Option<(usize, usize)> {
        self.preview.as_ref().map(Preview::progress)
    }

    /// Selects a key and opens the Controllers dialog over it.
    #[cfg(test)]
    pub fn open_controllers(&mut self, axis: Option<u32>, key: Option<u32>) {
        (self.axis, self.key) = (axis, key);
        self.controllers = Some(controller::Dialog::new());
    }

    /// Whether a dialog of the tab is open, which takes the keyboard.
    pub fn dialog_open(&self) -> bool {
        self.removing.is_some() || self.controllers.is_some()
    }

    /// The frame, one based, the playhead is on.
    fn playhead_frame(&self) -> u32 {
        u32::try_from(self.timeline.playhead + 1).unwrap_or(1)
    }

    /// Selects an axis's key on `frame` and moves the playhead to it.
    fn select(&mut self, axis: u32, frame: u32) {
        self.axis = Some(axis);
        self.key = Some(frame);
        self.timeline.go_to(frame as usize - 1);
    }

    /// The axis keys are added to: the one selected, or the only one.
    fn target_axis<'a>(&self, axes: &'a [Axis]) -> Option<&'a Axis> {
        match self.axis {
            Some(id) => axes.iter().find(|axis| axis.id == id),
            None if axes.len() == 1 => axes.first(),
            None => None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        project: &mut Project,
        cameras: &mut Cameras,
        rig: &mut Rig,
        xsheet: &mut Beside<'_>,
        errors: &mut Vec<String>,
        remembered: &mut Remembered,
    ) {
        let active = project
            .active()
            .map(brick_project::TakeId::shot_id)
            .and_then(|id| Some((id, project.shot(id)?.key())));
        let Some((id, shot_key)) = active else {
            self.shot = None;
            self.stop();
            no_take(ui, t!("moco-no-take"));
            return;
        };
        if self.shot != Some(shot_key) {
            *self = Self {
                shot: Some(shot_key),
                timeline: self.timeline.fresh(),
                curves: self.curves.fresh(),
                axis: self.axis,
                setup: self.setup,
                ..Self::default()
            };
        }
        if self.axis.is_some_and(|axis| project.axis(axis).is_none()) {
            self.axis = None;
            self.key = None;
            self.held = None;
            self.drag = None;
        }
        self.catch_up(project, id);
        // Undo and redo first, so the tab shows what they leave.
        let mut commands = std::mem::take(&mut self.commands);
        if self.curves.dragging() {
            if commands.contains(&Command::MocoDeselect) {
                self.curves.end_drag();
                self.held = None;
            }
            commands.clear();
        }
        commands.retain(|command| match command {
            Command::MocoUndo => {
                self.step(project, id, false, errors);
                false
            }
            Command::MocoRedo => {
                self.step(project, id, true, errors);
                false
            }
            Command::MocoXSheet => {
                remembered.side.toggle(SidePanel::XSheet);
                false
            }
            Command::MocoNotes => {
                remembered.side.toggle(SidePanel::Notes);
                false
            }
            _ => true,
        });
        let fps = project.frame_rate().fps();
        let axes = project.axes().to_vec();
        let saved = project
            .shot(id)
            .map(|s| s.moco().clone())
            .unwrap_or_default();
        let moco = self.holding(&saved);
        // A key that has gone is no longer selected.
        if self.drag.is_none()
            && let (Some(axis), Some(frame)) = (self.axis, self.key)
            && moco.key(axis, frame).is_none()
        {
            self.key = None;
        }
        // A preview of other keys or axes is of no use any longer.
        if self
            .preview
            .as_ref()
            .is_some_and(|preview| !preview.is_of(&moco, &axes))
        {
            if self.preview.as_ref().and_then(|p| p.replay) == self.timeline.playing {
                self.timeline.playing = None;
            }
            self.preview = None;
        }
        let span = Span {
            keys: moco.last_frame() as usize,
            take: project
                .active()
                .and_then(|take| project.take(take))
                .map_or(0, |take| take.frames().len()),
            planned: project
                .shot(id)
                .map_or(0, |shot| shot.xsheet().length() as usize),
        };
        let mut changes = Vec::new();
        for command in commands {
            let movers = Movers { cameras, rig };
            self.run(command, span, &axes, &moco, movers, &mut changes);
        }
        if self.previewing() {
            self.timeline.playing = None;
        }
        let looping = self.timeline.playing.is_some()
            && self.preview.as_ref().and_then(|p| p.replay) == self.timeline.playing;
        self.timeline.advance_playback(ui.ctx(), fps, looping);

        egui::Panel::top("moco_toolbar")
            .frame(
                egui::Frame::new()
                    .fill(theme::background())
                    .inner_margin(egui::Margin::symmetric(14, 10)),
            )
            .show(ui, |ui| {
                let movers = Movers { cameras, rig };
                self.toolbar(ui, &axes, &moco, movers, span, &mut changes);
            });
        egui::Panel::bottom("moco_transport")
            .resizable(false)
            .show_separator_line(false)
            .exact_size(TRANSPORT_HEIGHT + 2.0 * f32::from(BAR_MARGIN))
            .frame(transport_frame())
            .show(ui, |ui| {
                let movers = Movers { cameras, rig };
                self.transport_bar(ui, fps, span, &axes, &moco, movers);
            });
        // The X-sheet at the right of the details, above the transport bar
        // as on the Animation tab, its frame numbers moving the playhead
        // (AT48).
        let playhead = self.timeline.playhead;
        let shown = &mut remembered.side;
        if let Some(row) = xsheet.show(ui, "moco_xsheet", project, playhead, shown, errors) {
            self.timeline.go_to(row);
        }
        // Pressing the curve can end a field edit before the pointer
        // travels far enough to start a drag. Save the field separately
        // so Escape during the drag only cancels the curve.
        let finishing_field = self.held.is_some() && ui.input(|i| i.pointer.primary_pressed());
        // The details are as wide as their left edge is dragged, saved once
        // let go (MC3).
        let widths = f32::from(*DETAILS_WIDTHS.start())..=f32::from(*DETAILS_WIDTHS.end());
        let shown = egui::Panel::right("moco_details")
            .resizable(true)
            .default_size(f32::from(remembered.details_width))
            .size_range(widths)
            .frame(panel_frame())
            .show(ui, |ui| {
                self.details(ui, &axes, &moco, cameras, rig, &mut changes);
            })
            .response
            .rect
            .width();
        if !ui.input(|i| i.pointer.any_down()) {
            // In range, so the cast cannot overflow.
            remembered.details_width =
                (shown.round() as u16).clamp(*DETAILS_WIDTHS.start(), *DETAILS_WIDTHS.end());
        }
        self.curve_panel(ui, &axes, &moco, rig);
        egui::CentralPanel::no_frame()
            .frame(panel_frame())
            .show(ui, |ui| {
                if axes.is_empty() {
                    let (message, detail) = (t!("moco-empty"), t!("moco-empty-detail"));
                    empty::show(ui, "moco", message, detail, |ui| {
                        let button = ui
                            .button(t!("moco-add-axis"))
                            .on_hover_text(t!("moco-add-axis-hint"));
                        add_axis_menu(&button, &axes, rig, &mut changes);
                    });
                } else {
                    let movers = Movers { cameras, rig };
                    self.lanes(ui, &saved, &moco, &axes, movers, fps, span, &mut changes);
                }
            });
        self.confirm_removal(ui.ctx(), project, &mut changes);

        // The rig goes to the playhead's frame when asked, and a preview
        // takes its next frame once the rig is in position there (MC5,
        // MC6).
        if let Some(dialog) = &mut self.controllers {
            match dialog.show(ui.ctx(), rig) {
                Some(controller::DialogAction::Close) => self.controllers = None,
                // The project's motors stay on the controller renamed.
                Some(controller::DialogAction::Renamed { from, to }) => {
                    if let Err(e) = project.rename_controller(&from, &to) {
                        errors.push(t!("error-save-axis", error = e.to_string()));
                    }
                }
                None => {}
            }
        }
        if std::mem::take(&mut self.retry_rig) {
            rig.retry();
        }
        if std::mem::take(&mut self.move_rig) {
            rig.retry();
            rig.move_to(cameras, &axes, &moco, self.playhead_frame());
        }
        // Stopping the rig stops the preview moving it.
        if rig.stopped()
            && let Some(preview) = &mut self.preview
        {
            preview.stop();
        }
        // A preview the rig cannot keep up with stops, saying why (MC9).
        if let Some(preview) = &mut self.preview
            && preview.taking()
            && let Some(why) = rig.blocked()
        {
            preview.stop();
            errors.push(why);
        }
        if let Some(preview) = &mut self.preview
            && preview.taking()
        {
            let taking = preview.step(rig, cameras);
            self.timeline.playhead = preview.at().min(preview.end - 1);
            self.timeline.reveal = true;
            if taking {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(16));
            } else {
                // Taken: it plays at the frame rate, as it will look.
                let (from, end) = (preview.from, preview.at());
                self.timeline.play_from(from, end);
            }
        }
        // The controller's positions and connection show as they change.
        if rig.frame().is_some() && !rig.settled()
            || rig.controllers().all().any(|c| {
                let s = c.snapshot();
                s.link != brick_moco::Link::Connected
                    || s.motion != brick_moco::protocol::Motion::Idle
            })
        {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(50));
        }

        // A gesture in the details or on the curve is one edit (MC4, MC7).
        let released = !ui.input(|i| i.pointer.any_down());
        if self.curves.dragging() {
            self.timeline.playing = None;
            if released {
                self.curves.end_drag();
            }
        }
        if (released || finishing_field)
            && !ui.ctx().text_edit_focused()
            && let Some(held) = self.held.take()
        {
            changes.insert(
                0,
                Change::Put {
                    axis: held.axis,
                    from: Some(held.from),
                    key: held.key,
                },
            );
        }
        self.apply(project, id, changes, errors);
    }

    /// A key owns the move to the next key. With no key selected, edit
    /// the move under the playhead without creating a new key there.
    fn interval(&self, moco: &ShotMoco, axis: u32) -> Option<[MocoKey; 2]> {
        if self.axis != Some(axis) {
            return None;
        }
        let keys = moco.keys(axis);
        let at = self.key.unwrap_or_else(|| self.playhead_frame());
        let next = keys.partition_point(|k| k.frame <= at);
        let incoming =
            self.key.is_some() && shown_side(self.side, next > 1, next < keys.len()) == Side::In;
        let end = if incoming { next.checked_sub(1)? } else { next };
        Some([*keys.get(end.checked_sub(1)?)?, *keys.get(end)?])
    }

    fn curve_panel(&mut self, ui: &mut egui::Ui, axes: &[Axis], moco: &ShotMoco, rig: &Rig) {
        if let Some(axis) = axes.iter().find(|a| self.axis == Some(a.id))
            && let Some([from, to]) = self.interval(moco, axis.id)
        {
            let keys = moco.keys(axis.id);
            let sides = self.key.map(|frame| curves::Sides {
                picked: &mut self.side,
                into: keys.first().is_some_and(|k| k.frame < frame),
                out: keys.last().is_some_and(|k| k.frame > frame),
            });
            let unit = MotorUnit::for_axis(axis, rig);
            let target = curves::Target::Interval {
                name: &axis.name,
                frames: [from.frame, to.frame],
                sides,
                values: [from.value, to.value]
                    .map(|v| (f64::from(v) / unit.as_ref().map_or(1.0, |u| u.scale)) as f32),
                suffix: match axis.kind {
                    AxisKind::Focus => "%",
                    AxisKind::Motor => "",
                },
                property: match &unit {
                    Some(u) => format!("{} ({})", kind_name(axis.kind), u.name),
                    None => kind_name(axis.kind),
                },
                summary: &|t| {
                    format_value(axis, egui::lerp(from.value..=to.value, t), unit.as_ref())
                },
                fade: from.fade,
                locked: false,
            };
            let response = self.curves.panel(ui, target, &mut self.timeline);
            if let Some(frame) = response.seek {
                if self.key.is_none() {
                    self.key = Some(from.frame);
                    self.side = Side::Out;
                }
                self.timeline.go_to(frame as usize - 1);
            }
            if let Some(edit) = response.edit {
                self.hold_fade(axis.id, from, edit.apply(from.fade));
            }
        } else {
            let needs_keys = match self.axis {
                Some(id) => moco.keys(id).len() < 2,
                None => moco.tracks.iter().all(|track| track.keys.len() < 2),
            };
            self.curves
                .panel(ui, curves::Target::Empty { needs_keys }, &mut self.timeline);
        }
    }

    fn hold_fade(&mut self, axis: u32, key: MocoKey, fade: Fade) {
        if fade != key.fade {
            self.held = Some(Held {
                axis,
                from: key.frame,
                key: MocoKey { fade, ..key },
            });
        }
    }

    /// `saved` with the key being changed in the details or dragged.
    fn holding(&self, saved: &ShotMoco) -> ShotMoco {
        let mut moco = saved.clone();
        if let Some(held) = &self.held {
            moco.remove_key(held.axis, held.from);
            moco.set_key(held.axis, held.key);
        }
        if let Some(drag) = &self.drag {
            moco.remove_key(drag.axis, drag.key.frame);
            moco.set_key(drag.axis, drag.moved);
        }
        moco
    }

    /// Holds `key`, the axis's key now on `from`, as changed in the details
    /// until it is let go, keeping it selected. It stays on its frame
    /// rather than land on another key (MC4).
    fn hold(&mut self, moco: &ShotMoco, axis: u32, from: u32, mut key: MocoKey) {
        if key.frame != from && moco.key(axis, key.frame).is_some() {
            key.frame = from;
        }
        let from = self
            .held
            .filter(|held| held.axis == axis)
            .map_or(from, |held| held.from);
        self.held = Some(Held { axis, from, key });
        self.axis = Some(axis);
        self.key = Some(key.frame);
    }

    /// A new key of `axis` at the playhead, where the axis is there, or
    /// where it is now when the shot has no keys for it, or else in the
    /// middle of its range, so adding it moves nothing until it is changed
    /// (MC4).
    fn new_key(&self, axis: &Axis, moco: &ShotMoco, movers: Movers<'_>) -> Change {
        let frame = self.playhead_frame();
        let value = moco
            .value(axis.id, frame)
            .or_else(|| movers.rig.current(axis, movers.cameras))
            .unwrap_or_else(|| axis.middle());
        let fade = moco
            .key(axis.id, frame)
            .map_or(Fade::default(), |key| key.fade);
        Change::Put {
            axis: axis.id,
            from: None,
            key: MocoKey {
                frame,
                value: axis.clamp(value),
                fade,
            },
        }
    }

    /// Carries out the changes asked for while drawing, and records the
    /// change to the keys so it can be undone (MC7).
    fn apply(
        &mut self,
        project: &mut Project,
        id: ShotId,
        changes: Vec<Change>,
        errors: &mut Vec<String>,
    ) {
        if changes.is_empty() {
            return;
        }
        let before = project
            .shot(id)
            .map(|s| s.moco().clone())
            .unwrap_or_default();
        let mut moco = before.clone();
        let mut keyed = false;
        for change in changes {
            match change {
                Change::Put { axis, from, key } => {
                    if let Some(from) = from {
                        // Never onto another key.
                        if from != key.frame && moco.key(axis, key.frame).is_some() {
                            continue;
                        }
                        moco.remove_key(axis, from);
                    }
                    moco.set_key(axis, key);
                    // An in-place edit can belong to the previous key
                    // (In), or the playhead. Keep that selection intact.
                    if from != Some(key.frame) {
                        self.axis = Some(axis);
                        self.key = Some(key.frame);
                    }
                    keyed = true;
                }
                Change::Remove { axis, frame } => {
                    keyed |= moco.remove_key(axis, frame).is_some();
                    if (self.axis, self.key) == (Some(axis), Some(frame)) {
                        self.key = None;
                    }
                }
                Change::AddAxis(axis) => match project.add_axis(axis) {
                    Ok(axis) => {
                        self.axis = Some(axis);
                        self.key = None;
                    }
                    Err(e) => errors.push(t!("error-save-axis", error = e.to_string())),
                },
                Change::SetAxis(axis) => {
                    if let Err(e) = project.set_axis(axis) {
                        errors.push(t!("error-save-axis", error = e.to_string()));
                    }
                }
                Change::RemoveAxis(axis) => {
                    if let Err(e) = project.remove_axis(axis) {
                        errors.push(t!("error-remove-axis", error = e.to_string()));
                    }
                    moco.retain_axes(|a| a != axis);
                    if self.axis == Some(axis) {
                        self.axis = None;
                        self.key = None;
                    }
                }
            }
        }
        if !keyed {
            return;
        }
        let before = project
            .shot(id)
            .map(|s| s.moco().clone())
            .unwrap_or_default();
        if let Err(e) = project.set_moco(id, moco) {
            errors.push(t!("error-save-moco", error = e.to_string()));
            return;
        }
        let after = project
            .shot(id)
            .map(|s| s.moco().clone())
            .unwrap_or_default();
        if after != before {
            self.history.undo.push(Edit {
                before,
                after: after.clone(),
            });
            self.history.redo.clear();
            self.known = Some(after);
        }
    }

    /// Notices a change to the shot's keys made without the tab, such as
    /// an axis removed with its keys, which can't be undone, so the history
    /// before it is forgotten (MC7).
    fn catch_up(&mut self, project: &Project, id: ShotId) {
        let Some(current) = project.shot(id).map(|s| s.moco().clone()) else {
            return;
        };
        // One removed without keys here may still have some in the history.
        let ids: Vec<u32> = project.axes().iter().map(|i| i.id).collect();
        let removed = std::mem::replace(&mut self.known_axes, ids)
            .iter()
            .any(|id| !self.known_axes.contains(id));
        if self
            .known
            .replace(current.clone())
            .is_some_and(|known| known != current || removed)
        {
            self.history = History::default();
            self.held = None;
            self.drag = None;
        }
    }

    fn can_step(&self, forward: bool) -> bool {
        if forward {
            !self.history.redo.is_empty()
        } else {
            !self.history.undo.is_empty()
        }
    }

    /// Undoes, or redoes when `forward`, one change to the keys, selecting
    /// the key it changed and moving the playhead to it (MC7).
    fn step(&mut self, project: &mut Project, id: ShotId, forward: bool, errors: &mut Vec<String>) {
        let edit = if forward {
            self.history.redo.pop()
        } else {
            self.history.undo.pop()
        };
        let Some(edit) = edit else {
            return;
        };
        let (from, to) = if forward {
            (&edit.before, &edit.after)
        } else {
            (&edit.after, &edit.before)
        };
        if project.shot(id).map(brick_project::Shot::moco) != Some(from) {
            self.history = History::default();
            errors.push(t!("error-moco-history-out-of-date"));
            return;
        }
        self.held = None;
        self.drag = None;
        if let Err(e) = project.set_moco(id, to.clone()) {
            errors.push(if forward {
                t!("error-redo", error = e.to_string())
            } else {
                t!("error-undo", error = e.to_string())
            });
            if forward {
                self.history.redo.push(edit);
            } else {
                self.history.undo.push(edit);
            }
            return;
        }
        match changed_key(from, to) {
            Some((axis, frame)) => {
                self.side = Side::Out;
                self.select(axis, frame);
            }
            None => self.key = None,
        }
        self.known = Some(to.clone());
        if forward {
            self.history.undo.push(edit);
        } else {
            self.history.redo.push(edit);
        }
    }

    /// Runs a command from a shortcut or a button (MC4, MC6).
    fn run(
        &mut self,
        command: Command,
        span: Span,
        axes: &[Axis],
        moco: &ShotMoco,
        movers: Movers<'_>,
        changes: &mut Vec<Change>,
    ) {
        let end = span.end();
        let to = match command {
            Command::PlayMoco => return self.timeline.play_stop(end),
            Command::MocoFirst if self.timeline.playing.is_some() => {
                self.timeline.play_from(0, end);
                return;
            }
            Command::MocoFirst => 0,
            Command::MocoPrevious => self.timeline.playhead.saturating_sub(1),
            Command::MocoNext => {
                (self.timeline.playhead + 1).min(end.saturating_sub(1).max(self.timeline.playhead))
            }
            Command::MocoLast => end.saturating_sub(1),
            Command::MocoPreviousKey => return self.go_to_key(axes, moco, false),
            Command::MocoNextKey => return self.go_to_key(axes, moco, true),
            Command::MocoAddKey => {
                if let Some(axis) = self.target_axis(axes) {
                    changes.push(self.new_key(axis, moco, movers));
                }
                return;
            }
            Command::MocoRemove => {
                if let (Some(axis), Some(frame)) = (self.axis, self.key) {
                    changes.push(Change::Remove { axis, frame });
                }
                return;
            }
            Command::MocoDeselect => {
                if self.drag.take().is_none() {
                    self.key = None;
                }
                return;
            }
            _ => return,
        };
        self.timeline.go_to(to);
    }

    /// The frame of the previous or next key from the playhead, of the
    /// selected axis, or any axis without one selected, with its axis.
    fn key_beyond(&self, axes: &[Axis], moco: &ShotMoco, next: bool) -> Option<KeyId> {
        let at = self.playhead_frame();
        let keys = axes
            .iter()
            .filter(|axis| self.axis.is_none_or(|selected| selected == axis.id))
            .flat_map(|axis| moco.keys(axis.id).iter().map(|key| (axis.id, key.frame)));
        if next {
            keys.filter(|(_, frame)| *frame > at)
                .min_by_key(|(_, frame)| *frame)
        } else {
            keys.filter(|(_, frame)| *frame < at)
                .max_by_key(|(_, frame)| *frame)
        }
    }

    /// Moves the playhead to the previous or next key, selecting it (MC6).
    fn go_to_key(&mut self, axes: &[Axis], moco: &ShotMoco, next: bool) {
        if let Some((axis, frame)) = self.key_beyond(axes, moco, next) {
            self.select(axis, frame);
        }
    }

    /// Adding an axis and a key, removing a key, and the zoom (MC2-MC4).
    fn toolbar(
        &mut self,
        ui: &mut egui::Ui,
        axes: &[Axis],
        moco: &ShotMoco,
        movers: Movers<'_>,
        span: Span,
        changes: &mut Vec<Change>,
    ) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let button = ui
                .add(ToolButton::icon_text(Icon::Plus, t!("moco-add-axis")))
                .on_hover_text(t!("moco-add-axis-hint"));
            add_axis_menu(&button, axes, movers.rig, changes);
            let target = self.target_axis(axes);
            let hint = keymap::hint(ui.ctx(), Command::MocoAddKey, t!("moco-add-key-hint"));
            if ui
                .add_enabled(
                    target.is_some(),
                    ToolButton::icon_text(Icon::Keyframe, t!("add-key")),
                )
                .on_hover_text(hint)
                .on_disabled_hover_text(if axes.is_empty() {
                    t!("moco-add-key-no-axis")
                } else {
                    t!("moco-add-key-disabled")
                })
                .clicked()
                && let Some(axis) = target
            {
                changes.push(self.new_key(axis, moco, movers));
            }
            let hint = keymap::hint(ui.ctx(), Command::MocoRemove, t!("remove-key-hint"));
            if ui
                .add_enabled(
                    self.key.is_some(),
                    ToolButton::icon_text(Icon::Trash, t!("remove-key")),
                )
                .on_hover_text(hint)
                .on_disabled_hover_text(t!("moco-remove-key-disabled"))
                .clicked()
                && let (Some(axis), Some(frame)) = (self.axis, self.key)
            {
                changes.push(Change::Remove { axis, frame });
            }
            ui.add_space(12.0);
            self.controllers_button(ui, movers.rig);
            self.timeline.zoom_controls(ui, span.end());
        });
    }

    /// The bar under the timeline, laid out as the Lighting tab's (LT9):
    /// the playhead's position, the transport controls with the play button
    /// in the center of the window, and at the right moving the rig to the
    /// playhead, previewing the move, and undo and redo (MC5-MC7).
    fn transport_bar(
        &mut self,
        ui: &mut egui::Ui,
        fps: u32,
        span: Span,
        axes: &[Axis],
        moco: &ShotMoco,
        movers: Movers<'_>,
    ) {
        let playhead = self.timeline.playhead;
        // A preview needs live view; moving the rig, an axis it can move.
        let movable = axes.iter().any(|axis| {
            !moco.keys(axis.id).is_empty() && movers.rig.reachable(axis, movers.cameras)
        });
        let previewable = movable && movers.cameras.is_connected();
        lane_timeline::transport_bar(
            ui,
            self,
            "moco_transport_layout",
            fps,
            playhead,
            Some(span.end()).filter(|&end| end > 0),
            ui.ctx().content_rect().center().x,
            |tab, ui| {
                let undo = (Command::MocoUndo, tab.can_step(false));
                let redo = (Command::MocoRedo, tab.can_step(true));
                tab.commands.extend(history_buttons(ui, undo, redo));
                ui.add_space(12.0);
                let taking = tab.preview.as_ref().is_some_and(Preview::taking);
                if taking {
                    if ui
                        .add(ToolButton::icon_text(Icon::Stop, t!("moco-preview-stop")))
                        .on_hover_text(t!("moco-preview-stop-hint"))
                        .clicked()
                        && let Some(preview) = &mut tab.preview
                    {
                        preview.stop();
                    }
                } else if ui
                    .add_enabled(
                        previewable && span.end() > 0,
                        ToolButton::icon_text(Icon::Film, t!("moco-preview")),
                    )
                    .on_hover_text(t!("moco-preview-hint"))
                    .on_disabled_hover_text(t!("moco-rig-disabled"))
                    .clicked()
                {
                    let end = span.end();
                    let from = if tab.timeline.playhead + 1 >= end {
                        0
                    } else {
                        tab.timeline.playhead
                    };
                    tab.timeline.playing = None;
                    tab.retry_rig = true;
                    tab.preview = Some(Preview::start(from, end, moco, axes));
                }
                if ui
                    .add_enabled(
                        movable && !taking,
                        ToolButton::icon_text(Icon::MocoRig, t!("moco-move-rig")),
                    )
                    .on_hover_text(t!("moco-move-rig-hint"))
                    .on_disabled_hover_text(t!("moco-rig-disabled"))
                    .clicked()
                {
                    tab.timeline.playing = None;
                    tab.move_rig = true;
                }
            },
            |tab, ui| tab.transport(ui, span, axes, moco),
        );
    }

    /// The buttons going to the first frame, the previous key, a frame back,
    /// playing, a frame on, the next key, and to the end (MC6). Returns
    /// where the play button's center is.
    fn transport(&mut self, ui: &mut egui::Ui, span: Span, axes: &[Axis], moco: &ShotMoco) -> f32 {
        let playing = self.timeline.playing.is_some();
        let end = span.end();
        let moves = end > 0 || self.timeline.playhead > 0;
        let buttons: [TransportButton; 7] = [
            (
                Icon::First,
                t!("first-frame"),
                t!("first-frame-hint"),
                Command::MocoFirst,
                moves,
            ),
            (
                Icon::PreviousKey,
                t!("shortcut-lighting-previous-key"),
                t!("moco-previous-key-hint"),
                Command::MocoPreviousKey,
                self.key_beyond(axes, moco, false).is_some(),
            ),
            (
                Icon::Previous,
                t!("previous-frame"),
                t!("step-back-hint"),
                Command::MocoPrevious,
                moves,
            ),
            if playing {
                (
                    Icon::Stop,
                    t!("audio-stop"),
                    t!("audio-stop-hint"),
                    Command::PlayMoco,
                    true,
                )
            } else {
                (
                    Icon::Play,
                    t!("play"),
                    t!("moco-play-hint"),
                    Command::PlayMoco,
                    end > 0,
                )
            },
            (
                Icon::Next,
                t!("next-frame"),
                t!("step-forward-hint"),
                Command::MocoNext,
                moves,
            ),
            (
                Icon::NextKey,
                t!("shortcut-lighting-next-key"),
                t!("moco-next-key-hint"),
                Command::MocoNextKey,
                self.key_beyond(axes, moco, true).is_some(),
            ),
            (
                Icon::Last,
                t!("shortcut-lighting-last"),
                t!("lighting-last-hint"),
                Command::MocoLast,
                end > 0,
            ),
        ];
        let (play_center, clicked) = transport_buttons(ui, buttons, Command::PlayMoco);
        if let Some(command) = clicked {
            self.commands.push(command);
        }
        play_center
    }

    /// The confirmation before an axis is removed with its keys in every
    /// shot (MC2).
    fn confirm_removal(
        &mut self,
        ctx: &egui::Context,
        project: &Project,
        changes: &mut Vec<Change>,
    ) {
        let Some(id) = self.removing else {
            return;
        };
        let Some(axis) = project.axis(id) else {
            self.removing = None;
            return;
        };
        let frame = egui::Frame::window(&ctx.global_style()).inner_margin(egui::Margin::same(22));
        let modal = egui::Modal::new(egui::Id::unique("moco_remove"))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width(420.0);
                ui.label(
                    RichText::new(t!("moco-remove-axis-title", name = axis.name.as_str()))
                        .size(17.0)
                        .strong(),
                );
                ui.add_space(10.0);
                ui.label(dim(t!("moco-remove-axis-detail")));
                ui.add_space(18.0);
                let mut answer = None;
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if theme::destructive_button(
                        ui,
                        t!("moco-remove-axis"),
                        Vec2::new(110.0, 30.0),
                        true,
                    )
                    .clicked()
                    {
                        answer = Some(true);
                    }
                    if ui
                        .add(crate::project_settings::secondary(&t!("cancel")))
                        .clicked()
                    {
                        answer = Some(false);
                    }
                });
                answer
            });
        match modal.inner {
            Some(true) => {
                changes.push(Change::RemoveAxis(id));
                self.removing = None;
            }
            Some(false) => self.removing = None,
            None if modal.should_close() => self.removing = None,
            None => {}
        }
    }
}

/// The key a change from `from` to `to` changed, if `to` still has it.
fn changed_key(from: &ShotMoco, to: &ShotMoco) -> Option<KeyId> {
    to.tracks.iter().find_map(|track| {
        track
            .keys
            .iter()
            .find(|key| from.key(track.axis, key.frame) != Some(key))
            .map(|key| (track.axis, key.frame))
    })
}

/// Room for a key's frame typed in the details.
fn frame_field(frame: &mut u32) -> egui::DragValue<'_> {
    egui::DragValue::new(frame)
        .range(FRAMES)
        .speed(0.2)
        .prefix(format!("{} ", t!("lighting-frame")))
}

/// The menu under the Add Axis `button`: the kinds of axes, and for a motor
/// the controllers' motors (MC2).
fn add_axis_menu(button: &egui::Response, axes: &[Axis], rig: &Rig, changes: &mut Vec<Change>) {
    egui::Popup::menu(button).show(|ui| {
        for kind in AxisKind::ALL {
            match kind {
                AxisKind::Focus => {
                    let taken = axes.iter().any(|axis| axis.kind == kind);
                    if ui
                        .add_enabled(!taken, egui::Button::new(t!("moco-axis-focus")))
                        .on_hover_text(t!("moco-axis-focus-hint"))
                        .on_disabled_hover_text(t!("moco-axis-added"))
                        .clicked()
                    {
                        changes.push(Change::AddAxis(Axis::new(kind, kind_name(kind))));
                    }
                }
                AxisKind::Motor => {
                    ui.menu_button(t!("moco-axis-motor"), |ui| {
                        add_motor_menu(ui, axes, rig, changes);
                    })
                    .response
                    .on_hover_text(t!("moco-axis-motor-hint"));
                }
            }
        }
    });
}

#[cfg(test)]
mod tests;
