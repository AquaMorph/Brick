//! The MOCO tab: motion control. The rig's axes, which the user adds, each
//! with a lane of keys on a timeline of the active shot, a small monitor of
//! live view, moving the rig to a frame and previewing a move at the pace
//! the rig can keep, and undo for changes to the keys (W11). An
//! axis is the lens's focus where the camera sets it digitally (MC2), or a
//! motor of a Brick MOCO controller (MC9, MC10).

use std::collections::BTreeSet;
use std::ops::RangeInclusive;

use eframe::egui::{self, Align, Layout, RichText, Vec2};

use crate::animation::{BAR_MARGIN, Beside, Sidebar, TRANSPORT_HEIGHT, transport_frame};
use crate::camera::Cameras;
use crate::controls::{Icon, ToolButton};
use crate::curves::{self, Side, shown_side};
use crate::direct::{details_panel, dim, no_take, panel_frame};
use crate::empty;
use crate::keymap::{self, Clip, Command, Group, take_clips};
use crate::lane_timeline::{
    self, KeyedCommands, KeyedHints, LaneDrag, LaneTimeline, history_buttons, lane_height_of,
};
use crate::nudge::{self, Nudged};
use crate::theme;
use brick_project::{
    Axis, AxisKind, Fade, MOTORS, MocoKey, Motor, Project, ShotId, ShotKey, ShotMoco,
};

mod astray;
mod controller;
mod coverage;
mod details;
mod ends;
mod follow;
mod jog;
mod keys;
mod lane;
mod lane_controls;
mod movement;
mod plan;
mod preview;
mod reach;
mod recording;
mod units;
mod zero;

pub use brick_moco::{Rig, RigStatus};

use brick_moco::Plan;
use brick_ui::motion::{ProgressMotion, TabMotion};

use astray::Astray;
use controller::add_motor_menu;
use ends::Ends;
use follow::{Follow, Hand};
use jog::Jog;
use keys::{Marquee, Moving, Placed};
use lane::Drag;
use lane_controls::Ask;
use preview::Preview;
use recording::{Pace, Recording};
use zero::Zeros;

/// The widths the details at the right can take (MC3), and the most of the
/// room beside the timeline.
pub const DETAILS_WIDTHS: RangeInclusive<u16> = 280..=900;
const DETAILS_SHARE: f32 = 0.6;

/// The most of that room they take to show live view large, and the least
/// they do, wider than they are at first.
const LARGE_SHARE: f32 = 0.45;
const LARGE_LEAST: f32 = 400.0;

/// Width of the column at the left of the timeline naming each axis and
/// moving it by hand, pinned as the lanes scroll across.
const HEADER_WIDTH: f32 = 236.0;

/// The heights the lanes can be dragged to, all together (MC3).
pub const LANE_HEIGHTS: RangeInclusive<u16> = 38..=200;

const FRAMES: RangeInclusive<u32> = 1..=99_999;

/// The MOCO tab's layout, saved with the application settings (P11, MC3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Remembered {
    /// The width of the details, within [`DETAILS_WIDTHS`].
    pub details_width: u16,
    /// The height of every lane, within [`LANE_HEIGHTS`].
    pub lane_height: u16,
    /// Whether the rig follows changes to the keys (MC18).
    pub follow: bool,
    /// What the panel beside the details shows: the X-sheet (AT48) or
    /// the notes (DT16).
    pub side: Sidebar,
}

impl Default for Remembered {
    fn default() -> Self {
        Self {
            details_width: 320,
            lane_height: 72,
            follow: true,
            side: Sidebar::None,
        }
    }
}

struct MotorUnit {
    name: String,
    scale: f64,
    /// How many decimals a position shows. It is the same for every one, so
    /// a number does not change length as the motor moves (MC10).
    decimals: usize,
}

impl MotorUnit {
    fn for_axis(axis: &Axis, rig: &Rig) -> Option<Self> {
        let motor = axis.motor.as_ref()?;
        let snapshot = rig.snapshot(motor)?;
        Self::of(snapshot.axes.get(&motor.axis)?).filter(|_| axis.kind == AxisKind::Motor)
    }

    /// The unit its controller gives a motor (MF11).
    fn of(config: &brick_moco::protocol::AxisConfig) -> Option<Self> {
        let name = config.unit.as_deref()?.trim();
        let scale = config.scale;
        (!name.is_empty() && scale.is_finite() && scale > 0.0).then(|| Self {
            name: name.to_owned(),
            scale,
            decimals: jog::decimals(config, name),
        })
    }

    /// A position as it is shown, which may be the same for steps near each
    /// other.
    fn number(&self, steps: f64) -> String {
        let text = format!("{:.*}", self.decimals, steps.round() / self.scale);
        // Just below zero is zero, without a sign that comes and goes.
        match text.strip_prefix('-') {
            Some(zero) if zero.bytes().all(|b| matches!(b, b'0' | b'.')) => zero.to_owned(),
            _ => text,
        }
    }

    /// A position told from the steps beside it, for where the last of them
    /// matters, as a limit that refuses what is past it.
    fn exact(&self, steps: f64) -> String {
        // As few decimals as that takes, so one sent to 5 cm says so, though
        // no whole step is exactly there.
        let steps = steps.round();
        let most = self.scale.log10().ceil().max(2.0) as usize;
        let text = |decimals| format!("{:.*}", decimals, steps / self.scale);
        (self.decimals..most)
            .map(text)
            .find(|text| self.parse(text) == Some(steps))
            .unwrap_or_else(|| text(most.max(self.decimals)))
    }

    fn parse(&self, text: &str) -> Option<f64> {
        let steps = text.trim().replace('−', "-").parse::<f64>().ok()? * self.scale;
        steps.is_finite().then(|| steps.round())
    }

    /// `field`, which holds `value` in steps, showing it in the unit.
    fn field<'a>(
        unit: Option<&'a Self>,
        value: f64,
        field: egui::DragValue<'a>,
    ) -> egui::DragValue<'a> {
        match unit {
            Some(u) => field
                .custom_formatter(move |v, _| u.number(v))
                // Clicking in and out again leaves the step it was at, not
                // the one nearest what is shown.
                .custom_parser(move |s| {
                    let unchanged = s.trim() == u.number(value);
                    if unchanged { Some(value) } else { u.parse(s) }
                })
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

/// What to call motor `number` of the controller on `port`: its axis's name in
/// the project, or else its own on the controller, or its number.
fn motor_name(axes: &[Axis], rig: &Rig, port: &str, number: u8) -> String {
    let controller = rig.controllers().on_port(port);
    let on = controller.and_then(brick_moco::Controller::name);
    let axis = axes.iter().find(|axis| {
        axis.motor
            .as_ref()
            .is_some_and(|m| m.axis == number && on.as_ref() == Some(&m.controller))
    });
    axis.map(|axis| axis.name.clone())
        .or_else(|| controller?.snapshot().axes.get(&number)?.name.clone())
        .unwrap_or_else(|| t!("moco-motor-item", number = number))
}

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
    /// Puts keys of several axes, by id, in place as one change, keeping
    /// the axis selected (MC14).
    PutAll(Vec<(u32, MocoKey)>),
    /// Takes keys away, then puts keys in place, any already on their frames
    /// replaced, as one change, leaving what is selected as it is.
    Keys {
        remove: Vec<KeyId>,
        put: Vec<Placed>,
    },
    /// Takes away an axis's key on a frame.
    Remove {
        axis: u32,
        frame: u32,
    },
    AddAxis(Axis),
    SetAxis(Axis),
    /// Has an axis left where it is whatever its keys say, or follow them
    /// again (MC30).
    Disable {
        axis: u32,
        disabled: bool,
    },
    RemoveAxis(u32),
    /// Moves an axis's lane to be the one at `to` (MC3).
    MoveAxis {
        axis: u32,
        to: usize,
    },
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

impl Held {
    /// The change saving it.
    fn put(self) -> Change {
        Change::Put {
            axis: self.axis,
            from: Some(self.from),
            key: self.key,
        }
    }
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
    nudged: Nudged<BTreeSet<KeyId>>,
}

impl History {
    fn record(&mut self, edit: Edit) {
        self.undo.push(edit);
        self.redo.clear();
        self.nudged.end();
    }

    /// Records moving what was at `from` to `to` a step at a time, as one
    /// change with the last when it goes on with it.
    fn nudge(&mut self, edit: Edit, from: &BTreeSet<KeyId>, to: BTreeSet<KeyId>) {
        if self.nudged.goes_on(from)
            && let Some(last) = self.undo.last_mut()
        {
            last.after = edit.after;
            self.redo.clear();
            // Back where it started, there is nothing to undo.
            if last.after == last.before {
                self.undo.pop();
                self.nudged.end();
                return;
            }
        } else {
            self.record(edit);
        }
        self.nudged.moved(to);
    }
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
    /// Every key selected, while there are several, the one whose details
    /// show among them (MC24). Empty otherwise.
    picked: BTreeSet<KeyId>,
    marquee: Option<Marquee>,
    /// Several keys being changed in the details or on the curve, saved once
    /// let go as `held` is (MC25).
    moving: Option<Moving>,
    /// What the clipboard's keys asked for, and the keys last copied on the
    /// tab, as text (MC26).
    clips: Vec<Clip>,
    copied: Option<String>,
    /// How many frames the lanes' menus put in or take out (MC27).
    room: u32,
    /// Where the lanes last drew each key in view.
    #[cfg(test)]
    drawn: Vec<(KeyId, egui::Pos2)>,
    drag: Option<Drag>,
    /// The axis whose lane is dragged among the others, by id (MC3).
    lane_drag: Option<LaneDrag<u32>>,
    side: Side,
    curves: curves::Editor,
    held: Option<Held>,
    /// Whether `held` is being stepped with a key, and is saved once the
    /// key is let go (MC4).
    stepping: bool,
    /// Whether what changes this frame is the selected key moved a step at a
    /// time (MC4).
    nudging: bool,
    commands: Vec<Command>,
    /// Moving motors by hand (MC10).
    jog: Jog,
    /// What the lanes' controls asked of the rig while drawing.
    asked: Vec<Ask>,
    /// Whether motors have been moving for long enough to show it.
    busy: bool,
    /// Steps being kept on controllers, by the controller's name and the
    /// change's id.
    keeping: Vec<(String, u64)>,
    /// The height of the lanes, as remembered or as dragged (MC3).
    lane_height: f32,
    /// The height the lanes are being dragged to, until let go of.
    resizing: Option<f32>,
    /// The zeros and positions set, which can be undone (MC15, MC20).
    zeros: Zeros,
    /// Calibrating where a motor's travel begins and ends (MC17).
    ends: Ends,
    history: History,
    /// The shot's keys as the tab last left them, to notice a change made
    /// without it, such as an axis removed with its keys (MC7).
    known: Option<ShotMoco>,
    /// The ids of the axes there were then.
    known_axes: Vec<u32>,
    /// The frames previewed of the shot's move, and taking them (MC6).
    preview: Preview,
    /// Which frames Record records (MC6).
    recording: Recording,
    /// The highlight of its draft sliding between the choices (MC29).
    pace_motion: TabMotion<Pace>,
    /// Stop Preview filling as frames are recorded (MC6).
    stop_motion: ProgressMotion,
    /// What the move asks of the rig, before it is run (MC28).
    plan: Plan,
    /// Asked to send the rig to the playhead's frame (MC5).
    move_rig: bool,
    /// What of the rig is not where the keys put it at the playhead (MC23).
    astray: Astray,
    /// The rig following changes to the keys (MC18).
    follow: Follow,
    /// The key a motor run from its lane takes with it (MC18).
    hand: Option<Hand>,
    /// Whether a frame is being captured, or waits to be, which keeps the
    /// rig (MC8).
    capturing: bool,
    /// The width the details are to take, and the one they had before live
    /// view was made large (MC3).
    widen: Option<u16>,
    narrow: Option<u16>,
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
            picked: BTreeSet::new(),
            marquee: None,
            moving: None,
            clips: Vec::new(),
            copied: None,
            room: 1,
            #[cfg(test)]
            drawn: Vec::new(),
            drag: None,
            lane_drag: None,
            side: Side::default(),
            curves: curves::Editor::default(),
            held: None,
            stepping: false,
            nudging: false,
            commands: Vec::new(),
            jog: Jog::default(),
            asked: Vec::new(),
            busy: false,
            keeping: Vec::new(),
            lane_height: f32::from(Remembered::default().lane_height),
            resizing: None,
            zeros: Zeros::default(),
            ends: Ends::default(),
            history: History::default(),
            known: None,
            known_axes: Vec::new(),
            preview: Preview::default(),
            recording: Recording::default(),
            pace_motion: TabMotion::default(),
            stop_motion: ProgressMotion::default(),
            plan: Plan::default(),
            move_rig: false,
            astray: Astray::default(),
            follow: Follow::default(),
            hand: None,
            capturing: false,
            widen: None,
            narrow: None,
            removing: None,
            naming: None,
            setup: false,
            controllers: None,
            retry_rig: false,
        }
    }
}

impl MocoTab {
    /// Reads the tab's keyboard shortcuts (MC4, MC6, MC7), and the
    /// clipboard's (MC26). Stepping repeats while its key is held.
    pub fn read_keys(&mut self, ctx: &egui::Context) {
        if ctx.text_edit_focused() || egui::Popup::is_any_open(ctx) || self.removing.is_some() {
            return;
        }
        let keymap = keymap::current(ctx);
        let (found, clips) =
            ctx.input_mut(|input| (keymap.pressed(input, Group::Moco), take_clips(input)));
        self.commands.extend(found);
        self.clips.extend(clips);
    }

    /// Stops playback, a drag, a box, and a preview being taken, for example when
    /// another tab is shown.
    pub fn stop(&mut self) {
        self.timeline.playing = None;
        self.commands.clear();
        self.clips.clear();
        self.marquee = None;
        if self.curves.end_drag() {
            self.drop_held();
        }
        self.drag = None;
        self.lane_drag = None;
        self.jog = self.jog.fresh();
        self.move_rig = false;
        self.follow.halt();
        self.hand = None;
        self.preview.stop();
    }

    /// Says whether a frame is being captured or waits to be, on whatever
    /// tab, so changing keys leaves the rig to it (MC8, MC18).
    pub fn set_capturing(&mut self, capturing: bool) {
        self.capturing = capturing;
    }

    /// Whether a preview is taking its frames (MC6).
    pub fn previewing(&self) -> bool {
        self.preview.taking()
    }

    /// Goes on with a preview being taken: its next frame is kept once the
    /// rig is in position there (MC6). It draws nothing, so a preview also
    /// goes on while the window is not drawn.
    pub fn record_next(&mut self, cameras: &mut Cameras, rig: &mut Rig, errors: &mut Vec<String>) {
        // Stopping the rig stops the preview moving it.
        if rig.stopped() {
            self.preview.stop();
        }
        // A preview the rig cannot keep up with stops, saying why (MC9).
        if self.preview.taking()
            && let Some(why) = rig.blocked()
        {
            self.preview.stop();
            errors.push(why);
        }
        let Some(at) = self.preview.at() else {
            return;
        };
        let taking = self.preview.step(rig, cameras);
        self.timeline.playhead = self.preview.at().unwrap_or(at);
        self.timeline.reveal = true;
        if !taking && let Some(range) = self.recorded() {
            // Taken: it plays at the frame rate, as it will look.
            self.timeline.play_from(range.start, range.end);
        }
    }

    /// Whether the timeline is playing.
    #[cfg(test)]
    pub fn playing(&self) -> bool {
        self.timeline.playing.is_some()
    }

    /// How many frames the preview has taken, of how many, if there is one.
    #[cfg(test)]
    pub fn preview_progress(&self) -> Option<(usize, usize)> {
        self.preview.progress()
    }

    /// Whether Record is set to record a draft.
    #[cfg(test)]
    pub fn drafting(&self) -> bool {
        self.recording.pace != Pace::Every
    }

    /// How many of the shot's first `frames` have an up to date preview.
    #[cfg(test)]
    pub fn previewed(&self, frames: usize) -> usize {
        self.preview.count(frames)
    }

    /// The keys last copied on the tab, as text.
    #[cfg(test)]
    pub fn copied(&self) -> Option<&str> {
        self.copied.as_deref()
    }

    /// Where the key on `frame` of the `lane`th axis keyed was last drawn.
    #[cfg(test)]
    pub fn key_at(&self, frame: u32, lane: usize) -> egui::Pos2 {
        let on_frame = self.drawn.iter().filter(|((_, f), _)| *f == frame);
        on_frame.map(|(_, at)| *at).nth(lane).expect("a key there")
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

    /// Selects an axis's key on `frame` alone and moves the playhead to it.
    fn select(&mut self, axis: u32, frame: u32) {
        self.axis = Some(axis);
        self.key = Some(frame);
        self.picked.clear();
        self.timeline.go_to(frame as usize - 1);
    }

    /// Selects the axis of the lane above or below, as clicking its header
    /// does, unless something is being changed (MC3).
    fn select_beside(&mut self, axes: &[Axis], moco: &ShotMoco, below: bool) {
        if self.gesturing() {
            return;
        }
        let ids = axes.iter().map(|axis| axis.id);
        if let Some(axis) = lane_timeline::lane_beside(ids, self.axis.as_ref(), below)
            && self.axis != Some(axis)
        {
            self.axis = Some(axis);
            self.deselect_keys();
            self.follow_frame(moco);
        }
        self.timeline.reveal_lane = true;
    }

    /// The axis selected, which keys are added to. One is selected whenever
    /// the project has any.
    fn target_axis<'a>(&self, axes: &'a [Axis]) -> Option<&'a Axis> {
        axes.iter().find(|axis| self.axis == Some(axis.id))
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
        let new_shot = self.shot != Some(shot_key);
        if new_shot {
            *self = Self {
                shot: Some(shot_key),
                timeline: self.timeline.fresh(),
                curves: self.curves.fresh(),
                axis: self.axis,
                setup: self.setup,
                jog: self.jog.fresh(),
                zeros: std::mem::take(&mut self.zeros),
                ends: std::mem::take(&mut self.ends),
                keeping: std::mem::take(&mut self.keeping),
                capturing: self.capturing,
                narrow: self.narrow,
                recording: self.recording.fresh(),
                copied: self.copied.take(),
                room: self.room,
                ..Self::default()
            };
        }
        if self.axis.is_some_and(|axis| project.axis(axis).is_none()) {
            self.axis = None;
            self.deselect_keys();
            self.drop_held();
            self.drag = None;
        }
        // Lanes dragged taller or shorter keep their height once let go
        // (MC3).
        if !ui.input(|i| i.pointer.any_down())
            && let Some(height) = self.resizing.take()
        {
            remembered.lane_height = lane_height_of(height, LANE_HEIGHTS);
        }
        self.lane_height = self.resizing.unwrap_or(f32::from(remembered.lane_height));
        self.follow.on = remembered.follow;
        self.catch_up(project, id);
        // Undo and redo first, so the tab shows what they leave.
        let mut commands = std::mem::take(&mut self.commands);
        if self.curves.dragging() {
            if commands.contains(&Command::MocoDeselect) {
                self.curves.end_drag();
                self.drop_held();
            }
            commands.clear();
            self.clips.clear();
        }
        // A recording is of the keys as they were when it started.
        if self.previewing() {
            commands.retain(|command| !edits_keys(*command));
        }
        // Whatever comes after a position stepped with a held key finds it
        // saved.
        if self.stepping
            && commands.iter().any(|command| step_of(*command).is_none())
            && let Some(held) = self.held.take()
        {
            self.apply(project, id, vec![held.put()], errors);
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
                remembered.side.toggle(Sidebar::XSheet);
                false
            }
            Command::MocoNotes => {
                remembered.side.toggle(Sidebar::Notes);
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
        let mut changes = Vec::new();
        self.carry_key(&axes, &saved, rig, &mut changes);
        let moco = self.holding(&saved);
        if new_shot || self.axis.is_none() {
            self.axis = self.axis.or_else(|| axes.first().map(|axis| axis.id));
            self.follow_frame(&moco);
        }
        self.settle_picked(&moco);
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
        // Frames previewed of other keys are out of date, and a loop of
        // them ends (MC6, MC19).
        self.preview.compare(&moco, &axes, span.end());
        if let Some((from, _)) = self.looping()
            && !(self.preview).all_shown(from..from + self.timeline.play_frames)
        {
            self.timeline.playing = None;
        }
        for (command, by) in nudge::steps(commands, Command::MocoEarlier, Command::MocoLater) {
            if by != 0 {
                self.move_keys(by, &moco, &mut changes);
                continue;
            }
            if command == Command::MocoKeyAll {
                match jog::pose(&axes, &moco, rig, self.playhead_frame()) {
                    Ok(keys) => changes.push(Change::PutAll(keys)),
                    Err(why) => errors.push(why),
                }
                continue;
            }
            let movers = Movers { cameras, rig };
            self.run(command, span, &axes, &moco, movers, &mut changes);
        }
        self.clipboard(ui.ctx(), &axes, &moco, rig, &mut changes, errors);
        let moco = self.holding(&saved);
        if self.previewing() {
            self.timeline.playing = None;
        }
        let looping = self.looping().is_some();
        let playing = self.timeline.playing.is_some();
        self.timeline.advance_playback(ui.ctx(), fps, looping);
        if playing || self.previewing() {
            self.follow_frame(&moco);
        }
        self.find_astray(ui.ctx(), &axes, &moco, Movers { cameras, rig });
        self.plan.prepare(&axes, &moco, span.end(), rig, cameras);
        let playhead_then = self.timeline.playhead;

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
                let follow = &mut remembered.follow;
                self.transport_bar(ui, fps, span, &axes, &moco, follow);
            });
        // The X-sheet at the right of the details, above the transport bar
        // as on the Animation tab, its frame numbers moving the playhead
        // (AT48).
        let playhead = self.timeline.playhead;
        let shown = &mut remembered.side;
        if let Some(row) = xsheet.show(ui, "moco_xsheet", project, playhead, shown, errors) {
            self.seek(row, &moco);
        }
        // Pressing the curve can end a field edit before the pointer
        // travels far enough to start a drag. Save the field separately
        // so Escape during the drag only cancels the curve.
        let finishing_field = (self.held.is_some() || self.moving.is_some())
            && ui.input(|i| i.pointer.primary_pressed());
        // The details are as wide as their left edge is dragged, saved once
        // let go (MC3).
        if self.previewing() {
            // Nothing is held or typed while a preview drives the rig.
            self.jog = self.jog.fresh();
        }
        self.jog.follow(|id| {
            let axis = axes.iter().find(|axis| axis.id == id);
            axis.is_some_and(|axis| !axis.disabled && jog::Ready::of(axis, rig).is_some())
        });
        if let Some(by) = self.zeros.follow(ui.ctx(), rig) {
            self.preview.rezero(&by);
        }
        self.ends.follow(ui.ctx(), &axes, rig, &mut changes, errors);
        self.follow_kept(rig, errors);
        let width = &mut remembered.details_width;
        let share = |share: f32| {
            let most = f32::from(*DETAILS_WIDTHS.end());
            (ui.available_width() * share).clamp(f32::from(*DETAILS_WIDTHS.start()), most) as u16
        };
        let most = share(LARGE_SHARE);
        let widths = match self.widen.take() {
            Some(width) => width..=width,
            None => *DETAILS_WIDTHS.start()..=share(DETAILS_SHARE),
        };
        let had = *width;
        details_panel(ui, "moco_details", width, widths, |ui| {
            let tall = ui.available_height();
            if let Some(axis) = self.target_axis(&axes) {
                let movers = Movers { cameras, rig };
                self.record_panel(ui, axis, &axes, &moco, movers, span.end());
            }
            let widths = (had, most);
            self.details(ui, &axes, &moco, cameras, rig, &mut changes, widths, tall);
        });
        if let Some(axis) = self.target_axis(&axes) {
            egui::Panel::top("moco_move")
                .frame(
                    egui::Frame::new()
                        .fill(theme::surface())
                        .inner_margin(egui::Margin::symmetric(10, 6)),
                )
                .show(ui, |ui| {
                    let movers = Movers { cameras, rig };
                    let room = (ui.available_width() - astray::room(ui)).max(0.0);
                    let row = ui.scope(|ui| {
                        ui.set_max_width(room);
                        self.movement(ui, axis, &moco, movers, fps, &mut changes)
                    });
                    let row = row.inner;
                    self.astray_notice(ui, row, rig);
                });
            if moco.keys(axis.id).len() >= 2 || self.several() {
                self.curve_panel(ui, &axes, &moco, rig);
            }
        }
        egui::CentralPanel::no_frame()
            .frame(panel_frame())
            .show(ui, |ui| {
                if axes.is_empty() {
                    let (message, detail) = (t!("moco-empty"), t!("moco-empty-detail"));
                    empty::show(ui, "moco", message, detail, |ui| {
                        empty::buttons(ui, |ui| {
                            if ui
                                .add(
                                    ToolButton::icon_text(Icon::Camera, t!("moco-add-focus"))
                                        .primary(),
                                )
                                .on_hover_text(t!("moco-axis-focus-hint"))
                                .clicked()
                            {
                                changes.push(Change::AddAxis(Axis::new(
                                    AxisKind::Focus,
                                    kind_name(AxisKind::Focus),
                                )));
                            }
                            let motor = ui
                                .add(
                                    ToolButton::icon_text(Icon::MocoRig, t!("moco-add-motor"))
                                        .framed(),
                                )
                                .on_hover_text(t!("moco-axis-motor-hint"));
                            egui::Popup::menu(&motor).show(|ui| {
                                add_motor_menu(ui, &axes, rig, &mut changes, self);
                            });
                        });
                    });
                } else {
                    let movers = Movers { cameras, rig };
                    self.lanes(ui, &saved, &moco, &axes, movers, fps, span, &mut changes);
                }
            });
        self.carry_out(ui.ctx(), &axes, &moco, cameras, rig, &mut changes);
        self.confirm_removal(ui.ctx(), project, &mut changes);

        // The rig goes to the playhead's frame when asked, and a preview
        // takes its next frame once the rig is in position there (MC5,
        // MC6).
        let placing = !self.previewing() && self.zeros.ready(rig);
        if let Some(dialog) = &mut self.controllers {
            match dialog.show(ui.ctx(), rig, &mut self.ends, placing) {
                Some(controller::DialogAction::Place { port, number, at }) => {
                    let name = motor_name(&axes, rig, &port, number);
                    self.zeros.place(rig, &port, number, at, name);
                    ui.ctx().request_repaint();
                }
                Some(controller::DialogAction::Close) => self.controllers = None,
                // The project's motors stay on the controller renamed.
                Some(controller::DialogAction::Renamed { from, to }) => {
                    self.zeros.rename(&from, &to);
                    self.preview.rename(&from, &to);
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
            self.follow.settle();
        }
        self.record_next(cameras, rig, errors);
        if self.previewing() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(16));
        }
        // What was said of the rig is of the frame the playhead was on.
        if self.timeline.playhead != playhead_then {
            ui.ctx().request_repaint();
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
        // Stepping with a key held down is one edit too.
        let stepping =
            self.stepping && ui.input(|i| i.keys_down.iter().any(|key| !keymap::is_modifier(*key)));
        if ((released && !stepping) || finishing_field) && !ui.ctx().text_edit_focused() {
            if let Some(held) = self.held.take() {
                changes.insert(0, held.put());
            }
            if let Some(change) = self.moving.take().and_then(Moving::change) {
                changes.insert(0, change);
            }
        }
        let stay = Self::note_keyed(&changes, rig) || self.hand.is_some();
        self.fit_lanes(project, rig, &changes, errors);
        self.apply(project, id, changes, errors);
        if let Some(shot) = project.shot(id) {
            let shown = self.holding(shot.moco());
            self.follow_keys(ui.ctx(), project.axes(), shown, stay, cameras, rig);
        }
    }

    /// A key owns the move to the next key. With no key selected, edit
    /// the move under the playhead without creating a new key there.
    fn interval(&self, moco: &ShotMoco, axis: u32) -> Option<[MocoKey; 2]> {
        if self.axis != Some(axis) {
            return None;
        }
        let keys = moco.keys(axis);
        // Several selected keys are not of one move.
        let key = self.key.filter(|_| !self.several());
        let at = key.unwrap_or_else(|| self.playhead_frame());
        let next = keys.partition_point(|k| k.frame <= at);
        let incoming =
            key.is_some() && shown_side(self.side, next > 1, next < keys.len()) == Side::In;
        let end = if incoming { next.checked_sub(1)? } else { next };
        Some([*keys.get(end.checked_sub(1)?)?, *keys.get(end)?])
    }

    fn curve_panel(&mut self, ui: &mut egui::Ui, axes: &[Axis], moco: &ShotMoco, rig: &Rig) {
        if self.several() {
            self.selection_curve(ui, moco);
        } else if let Some(axis) = axes.iter().find(|a| self.axis == Some(a.id))
            && let Some([from, to]) = self.interval(moco, axis.id)
        {
            let keys = moco.keys(axis.id);
            let locked = self.previewing().then(|| t!("moco-recording"));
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
                locked,
            };
            let response = self.curves.panel(ui, target, &mut self.timeline);
            if let Some(frame) = response.seek {
                self.seek(frame as usize - 1, moco);
                self.side = if frame == to.frame {
                    Side::In
                } else {
                    Side::Out
                };
            }
            if let Some(edit) = response.edit {
                self.hold_fade(axis.id, from, edit.apply(from.fade));
            }
        } else {
            self.curves.panel(
                ui,
                curves::Target::Empty { needs_keys: false },
                &mut self.timeline,
            );
        }
    }

    fn hold_fade(&mut self, axis: u32, key: MocoKey, fade: Fade) {
        if fade != key.fade {
            self.stepping = false;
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
        if let Some(moving) = &self.moving {
            moving.show(&mut moco);
        }
        if let Some(hand) = &self.hand {
            moco.set_key(hand.axis, hand.key);
        }
        if let Some(drag) = &self.drag {
            drag.keys.show(&mut moco);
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
        self.stepping = false;
        self.select(axis, key.frame);
    }

    /// A new key of `axis` at the playhead, where the axis is there, or
    /// where it is now when the shot has no keys for it, or else in the
    /// middle of its range, so adding it moves nothing until it is changed
    /// (MC4).
    fn new_key(&self, axis: &Axis, moco: &ShotMoco, movers: Movers<'_>) -> Change {
        Change::Put {
            axis: axis.id,
            from: None,
            key: self.position_key(axis, moco, movers),
        }
    }

    fn position_key(&self, axis: &Axis, moco: &ShotMoco, movers: Movers<'_>) -> MocoKey {
        let frame = self.playhead_frame();
        let value = moco
            .value(axis.id, frame)
            .or_else(|| movers.rig.current(axis, movers.cameras))
            .unwrap_or_else(|| axis.middle());
        let fade = moco
            .key(axis.id, frame)
            .map_or(Fade::default(), |key| key.fade);
        MocoKey {
            frame,
            value: reach::keyable(axis, movers.rig, value),
            fade,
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
        let nudged = match (std::mem::take(&mut self.nudging), changes.as_slice()) {
            (true, [Change::Keys { remove, put }]) => {
                Some((remove.iter().copied().collect(), keys::ids(put)))
            }
            _ => None,
        };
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
                    // Adding a key while the timeline plays leaves it
                    // playing.
                    if from != Some(key.frame) {
                        self.axis = Some(axis);
                        self.key = Some(key.frame);
                        self.picked.clear();
                    }
                    keyed = true;
                }
                Change::PutAll(keys) => {
                    for (axis, key) in keys {
                        moco.set_key(axis, key);
                        if self.axis == Some(axis) {
                            self.key = Some(key.frame);
                        }
                        keyed = true;
                    }
                }
                Change::Keys { remove, put } => {
                    for (axis, frame) in remove {
                        keyed |= moco.remove_key(axis, frame).is_some();
                    }
                    for (axis, key) in put {
                        moco.set_key(axis, key);
                        keyed = true;
                    }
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
                Change::Disable { axis, disabled } => {
                    let Some(axis) = project.axis(axis).cloned() else {
                        continue;
                    };
                    if let Err(e) = project.set_axis(Axis { disabled, ..axis }) {
                        errors.push(t!("error-save-axis", error = e.to_string()));
                    }
                }
                Change::MoveAxis { axis, to } => {
                    if let Err(e) = project.move_axis(axis, to) {
                        errors.push(t!("error-save-axis", error = e.to_string()));
                    }
                }
                Change::RemoveAxis(axis) => {
                    if let Err(e) = project.remove_axis(axis) {
                        errors.push(t!("error-remove-axis", error = e.to_string()));
                    }
                    moco.retain(|a| a != axis);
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
            let edit = Edit {
                before,
                after: after.clone(),
            };
            match nudged {
                Some((from, to)) => self.history.nudge(edit, &from, to),
                None => self.history.record(edit),
            }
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
            self.drop_held();
            self.drag = None;
            self.marquee = None;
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
        self.history.nudged.end();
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
        self.drop_held();
        self.drag = None;
        self.marquee = None;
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
            None => self.deselect_keys(),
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
            Command::MocoNext => (self.timeline.playhead + 1).min(*FRAMES.end() as usize - 1),
            Command::MocoLast => end.saturating_sub(1),
            Command::MocoPreviousKey => return self.go_to_key(axes, moco, false),
            Command::MocoNextKey => return self.go_to_key(axes, moco, true),
            Command::MocoLaneAbove => return self.select_beside(axes, moco, false),
            Command::MocoLaneBelow => return self.select_beside(axes, moco, true),
            Command::MocoIncrease | Command::MocoDecrease if self.several() => {
                let by = step_of(command).unwrap_or_default();
                return self.step_keys(by, axes, moco, changes);
            }
            Command::MocoIncrease | Command::MocoDecrease => {
                if let Some(axis) = self.target_axis(axes)
                    && self.drag.is_none()
                    && self.marquee.is_none()
                    && self.moving.is_none()
                    && (self.held.is_none() || self.stepping)
                {
                    let mut key = match self.held {
                        Some(held) => held.key,
                        None => self.position_key(axis, moco, movers),
                    };
                    let next = stepped(axis, key.value, command);
                    if next != key.value {
                        key.value = next;
                        self.hold(moco, axis.id, key.frame, key);
                        self.stepping = true;
                    }
                }
                return;
            }
            Command::MocoMoveRig => {
                if movable(axes, moco, movers) && !self.previewing() {
                    self.send_rig();
                }
                return;
            }
            Command::MocoAddKey => {
                if let Some(axis) = self.target_axis(axes) {
                    changes.push(self.new_key(axis, moco, movers));
                }
                return;
            }
            Command::MocoRemove => return self.remove_chosen(changes),
            Command::MocoSelectAll => return self.pick_all(moco),
            Command::MocoDeselect => {
                if !self.cancel_drag() && self.lane_drag.take().is_none() && !self.cancel_marquee()
                {
                    self.deselect_keys();
                }
                return;
            }
            _ => return,
        };
        self.seek(to, moco);
    }

    /// Asks for the rig to go to the playhead's frame (MC5).
    fn send_rig(&mut self) {
        self.timeline.playing = None;
        self.move_rig = true;
    }

    /// The frame of the selected axis's previous or next key from the
    /// playhead, with the axis.
    fn key_beyond(&self, axes: &[Axis], moco: &ShotMoco, next: bool) -> Option<KeyId> {
        let at = self.playhead_frame();
        let axis = self.target_axis(axes)?.id;
        let mut frames = moco.keys(axis).iter().map(|key| key.frame);
        let frame = if next {
            frames.find(|frame| *frame > at)
        } else {
            frames.rfind(|frame| *frame < at)
        };
        frame.map(|frame| (axis, frame))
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
            add_axis_menu(&button, axes, movers.rig, changes, self);
            let Some(axis) = self.target_axis(axes) else {
                self.controllers_button(ui, movers.rig);
                return;
            };
            let taking = self.previewing();
            let keyed = moco.key(axis.id, self.playhead_frame()).is_some();
            let hint = keymap::hint(ui.ctx(), Command::MocoAddKey, t!("moco-add-key-hint"));
            if ui
                .add_enabled(
                    !keyed && !taking,
                    ToolButton::icon_text(Icon::Keyframe, t!("add-key")),
                )
                .on_hover_text(hint)
                .on_disabled_hover_text(if taking {
                    t!("moco-recording")
                } else {
                    t!("moco-already-keyed")
                })
                .clicked()
            {
                changes.push(self.new_key(axis, moco, movers));
            }
            let hint = keymap::hint(
                ui.ctx(),
                Command::MocoRemove,
                if self.several() {
                    t!("shortcut-lighting-remove")
                } else {
                    t!("remove-key-hint")
                },
            );
            if ui
                .add_enabled(
                    self.key.is_some() && !taking,
                    ToolButton::icon_text(Icon::Trash, t!("remove-key")),
                )
                .on_hover_text(hint)
                .on_disabled_hover_text(if taking {
                    t!("moco-recording")
                } else {
                    t!("moco-remove-key-disabled")
                })
                .clicked()
            {
                self.remove_chosen(changes);
            }
            ui.add_space(12.0);
            self.controllers_button(ui, movers.rig);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.timeline.zoom_controls(ui, span.end());
            });
        });
    }

    /// The bar under the timeline, laid out as the Lighting tab's (LT9):
    /// the playhead's position, the transport controls with the play button
    /// in the center of the window, and at the right whether the rig follows
    /// the keys, and undo and redo (MC6, MC7, MC18).
    #[allow(clippy::too_many_arguments)]
    fn transport_bar(
        &mut self,
        ui: &mut egui::Ui,
        fps: u32,
        span: Span,
        axes: &[Axis],
        moco: &ShotMoco,
        follow: &mut bool,
    ) {
        let playhead = self.timeline.playhead;
        lane_timeline::transport_bar(
            ui,
            self,
            "moco_transport_layout",
            fps,
            playhead,
            Some(span.end()).filter(|&end| end > 0),
            ui.ctx().content_rect().center().x,
            |tab, ui| {
                let taking = tab.previewing();
                let undo = (Command::MocoUndo, !taking && tab.can_step(false));
                let redo = (Command::MocoRedo, !taking && tab.can_step(true));
                tab.commands.extend(history_buttons(ui, undo, redo));
                ui.add_space(12.0);
                let hint = if *follow {
                    t!("moco-follow-on-hint")
                } else {
                    t!("moco-follow-off-hint")
                };
                let button = ToolButton::icon_text(Icon::Target, t!("moco-follow")).toggle(*follow);
                if ui.add(button).on_hover_text(hint).clicked() {
                    *follow = !*follow;
                }
            },
            |tab, ui| tab.transport(ui, span, axes, moco),
        );
    }

    /// The buttons going to the first frame, the previous key, a frame back,
    /// playing, a frame on, the next key, and to the end (MC6). Returns
    /// where the play button's center is.
    fn transport(&mut self, ui: &mut egui::Ui, span: Span, axes: &[Axis], moco: &ShotMoco) -> f32 {
        let keys = (
            self.key_beyond(axes, moco, false).is_some(),
            self.key_beyond(axes, moco, true).is_some(),
        );
        let steps = (
            self.timeline.playhead > 0,
            self.playhead_frame() < *FRAMES.end(),
        );
        let (play_center, clicked) = lane_timeline::keyed_transport(
            ui,
            &self.timeline,
            span.end(),
            steps,
            keys,
            KeyedCommands {
                first: Command::MocoFirst,
                previous_key: Command::MocoPreviousKey,
                previous: Command::MocoPrevious,
                play: Command::PlayMoco,
                next: Command::MocoNext,
                next_key: Command::MocoNextKey,
                last: Command::MocoLast,
            },
            KeyedHints {
                previous_key: t!("moco-previous-key-hint"),
                play: t!("moco-play-hint"),
                next_key: t!("moco-next-key-hint"),
            },
        );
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
        let answer = crate::project_settings::confirm_removal(
            ctx,
            "moco_remove",
            &t!("moco-remove-axis-title", name = axis.name.as_str()),
            &t!("remove-keys-detail"),
            t!("moco-remove-axis"),
            110.0,
        );
        if answer.is_some() {
            self.removing = None;
        }
        if answer == Some(true) {
            changes.push(Change::RemoveAxis(id));
        }
    }
}

/// How far a command steps the position, if it does (MC4).
fn step_of(command: Command) -> Option<f32> {
    match command {
        Command::MocoIncrease => Some(1.0),
        Command::MocoDecrease => Some(-1.0),
        _ => None,
    }
}

/// `value` after a command steps it, within the axis's range (MC4).
fn stepped(axis: &Axis, value: f32, command: Command) -> f32 {
    axis.clamp(value + step_of(command).unwrap_or_default())
}

/// Whether a command changes the shot's keys, which a recording is of.
fn edits_keys(command: Command) -> bool {
    matches!(
        command,
        Command::MocoUndo
            | Command::MocoRedo
            | Command::MocoAddKey
            | Command::MocoKeyAll
            | Command::MocoRemove
            | Command::MocoEarlier
            | Command::MocoLater
            | Command::MocoIncrease
            | Command::MocoDecrease
    )
}

/// Whether the rig can be sent anywhere: an axis it can move is keyed.
fn movable(axes: &[Axis], moco: &ShotMoco, movers: Movers<'_>) -> bool {
    axes.iter()
        .any(|a| a.follows(moco) && movers.rig.reachable(a, movers.cameras))
}

/// Why the move cannot be recorded, if it cannot: there is no live view,
/// nothing keyed can be moved, or a keyed motor cannot, which would stop the
/// recording (MC6, MC9). A focus the camera cannot set is passed over.
fn record_refused(axes: &[Axis], moco: &ShotMoco, movers: Movers<'_>) -> Option<String> {
    if !movers.cameras.is_connected() {
        return Some(t!("moco-preview-camera"));
    }
    let reachable = |axis: &Axis| movers.rig.reachable(axis, movers.cameras);
    let keyed = || axes.iter().filter(|a| a.follows(moco));
    if keyed().next().is_none() && axes.iter().any(|a| !moco.keys(a.id).is_empty()) {
        return Some(t!("moco-record-disabled"));
    }
    if let Some(axis) = keyed().find(|a| a.kind == AxisKind::Motor && !reachable(a)) {
        return Some(t!("moco-record-motor", name = axis.name.as_str()));
    }
    (!keyed().any(reachable)).then(|| t!("moco-rig-disabled"))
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
fn add_axis_menu(
    button: &egui::Response,
    axes: &[Axis],
    rig: &Rig,
    changes: &mut Vec<Change>,
    tab: &mut MocoTab,
) {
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
                        add_motor_menu(ui, axes, rig, changes, tab);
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
