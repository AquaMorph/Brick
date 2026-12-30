//! The Lighting tab: the project's lights, each with a lane of keys on a
//! timeline of the active shot, a small live view to watch the set as the
//! lights change, playback through the keys at the project frame rate, and
//! undo for changes to the keys (W9). Keys are selected one or
//! many at a time, by clicking, with Shift or Ctrl held, or by dragging a
//! box around them, and moved, changed, copied, and pasted together
//! (LT13-LT15).

use std::collections::BTreeSet;
use std::ops::RangeInclusive;

use eframe::egui::{
    self, Align, Align2, Color32, FontId, Layout, Pos2, Rect, RichText, Sense, Shape, Stroke, Vec2,
};

use crate::animation::{BAR_MARGIN, Beside, Sidebar, TRANSPORT_HEIGHT, transport_frame};
use crate::audio_tab::preview_size;
use crate::camera::Cameras;
use crate::cinematography::live_monitor;
use crate::controls::{BUTTON_HEIGHT, Icon, ToolButton};
use crate::curves::{self, FadePick, Side, fade_label, shown_side};
use crate::direct::{details_panel, dim, no_take, panel_frame};
use crate::empty;
use crate::keymap::{self, Clip, Command, Group, take_clips};
use crate::lane_timeline::{
    self, KeyedCommands, KeyedHints, LaneDrag, LaneTimeline, MARKS_HEIGHT, RULER_HEIGHT,
    history_buttons, lane_height_of,
};
use crate::nudge::{self, Nudged};
use crate::theme;
use brick_project::{
    Abilities, Color, DmxDevice, Fade, Fixture, Key, Light, Look, MAX_INTENSITY, Output, Project,
    ShotId, ShotKey, ShotLighting,
};

mod details;
mod keys;
mod lanes;

pub(super) use details::abilities_summary;
use details::*;
pub(crate) use details::{badge, details_card};
use keys::*;
use lanes::*;
pub(crate) use lanes::{KEY_SIZE, paint_key};

use super::devices::{DevicesAction, DevicesDialog};
use super::dialog::{DialogAction, LightDialog};
use super::home_assistant::HomeAssistantSettings;
use super::look::{
    FIELD_GAP, VALUE_HEIGHT, VALUE_WIDTH, color32, format_intensity, glow_swatch, hue_of,
    look_fields, look_summary, paint_swatch,
};

/// The heights a light's lane can take, room for its header's name and
/// buttons at the least (LT8, LT16).
pub const LANE_HEIGHTS: RangeInclusive<u16> = 56..=200;

const LANE_GAP: f32 = 6.0;

/// Width of the column at the left of the timeline, with each light's name
/// and look at the playhead, pinned as the lanes scroll across.
const HEADER_WIDTH: f32 = 204.0;

/// The widths the details at the right can take (LT8).
pub const DETAILS_WIDTHS: RangeInclusive<u16> = 300..=720;

/// The Lighting tab's layout, saved with the application settings (P11,
/// LT8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Remembered {
    /// The width of the details, within [`DETAILS_WIDTHS`].
    pub details_width: u16,
    /// The height of the lanes, within [`LANE_HEIGHTS`].
    pub lane_height: u16,
    /// Whether the lights follow the playhead.
    pub follow: bool,
    /// Whether the stops, whites, and gels show in a key's card.
    pub presets_shown: bool,
    /// What the panel beside the details shows: the X-sheet (AT48) or
    /// the notes (DT16).
    pub side: Sidebar,
}

impl Default for Remembered {
    fn default() -> Self {
        Self {
            // Room for the presets' labels beside the scroll bar.
            details_width: 354,
            lane_height: 58,
            follow: true,
            presets_shown: true,
            side: Sidebar::None,
        }
    }
}

/// A light's key, by the light's id and the key's frame.
type KeyId = (u32, u32);

/// A key being changed in the details, from pressing a slider or field
/// until it is let go or typing in it ends, shown on the timeline and on
/// the lights meanwhile and saved once then (LT7).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Held {
    light: u32,
    /// The frame it is on as saved.
    from: u32,
    key: Key,
}

/// A light's fade from one of its keys to the next: the frames between
/// them, which the first key's fade carries the light across (LT6).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Gap {
    light: u32,
    /// The key the fade leaves, which holds it.
    from: Key,
    /// The key the fade arrives at.
    to: Key,
}

/// The fade of `light` that `frame` falls in: from its key on or before
/// the frame to its next key after it, if it has both.
fn gap_at(lighting: &ShotLighting, light: u32, frame: u32) -> Option<Gap> {
    let keys = lighting.keys(light);
    let after = keys.partition_point(|key| key.frame <= frame);
    Some(Gap {
        light,
        from: *keys.get(after.checked_sub(1)?)?,
        to: *keys.get(after)?,
    })
}

/// The fades into and out of `light`'s key on `frame`.
fn key_gaps(lighting: &ShotLighting, light: u32, frame: u32) -> (Option<Gap>, Option<Gap>) {
    (
        gap_at(lighting, light, frame.saturating_sub(1)),
        gap_at(lighting, light, frame),
    )
}

/// What the tab changes in the project, carried out after drawing.
enum Change {
    /// Puts a light's key in place and selects it.
    Key {
        light: u32,
        key: Key,
    },
    /// Takes keys away, then puts keys in place, any already on their
    /// frames replaced, as one change.
    Keys {
        remove: Vec<KeyId>,
        put: Vec<(u32, Key)>,
    },
    /// Replaces the DMX devices (LT18).
    SetDevices(Vec<DmxDevice>),
    AddLight(Light),
    SetLight(Light),
    RemoveLight(u32),
    /// Moves a light's lane to be the one at `to` (LT5).
    MoveLight {
        light: u32,
        to: usize,
    },
}

/// One change to a shot's keys, kept so it can be undone (LT10).
struct Edit {
    before: ShotLighting,
    after: ShotLighting,
}

/// The undo and redo history of the shot's keys (LT10).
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

/// How far the shot reaches, in frames from its first (LT9).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Span {
    /// The last frame any light has a key on.
    keys: usize,
    /// The frames of the active take.
    take: usize,
    /// The X-sheet's planned length (AT23).
    planned: usize,
}

impl Span {
    /// Where playback stops: the furthest of the three.
    fn end(self) -> usize {
        self.keys.max(self.take).max(self.planned)
    }
}

pub struct LightingTab {
    /// The shot everything below belongs to.
    shot: Option<ShotKey>,
    /// The playhead, playback, and how the timeline is zoomed and scrolled
    /// (LT5, LT9).
    timeline: LaneTimeline,
    /// The light selected, by id, whose details show.
    selected: Option<u32>,
    /// The selected light's key whose details show, by its frame. Always
    /// one of [`Self::picked`].
    key: Option<u32>,
    /// Every key selected, of any light (LT13).
    picked: BTreeSet<KeyId>,
    /// Temporary lane controls for the current shot (LT16).
    solo: BTreeSet<u32>,
    muted: BTreeSet<u32>,
    locked: BTreeSet<u32>,
    /// The height of the lanes, as remembered or being dragged to.
    lane_height: f32,
    /// The height the lanes are being dragged to, until let go (LT8).
    resizing: Option<f32>,
    drag: Option<Drag>,
    /// The light whose lane is dragged among the others, by id (LT5).
    lane_drag: Option<LaneDrag<u32>>,
    marquee: Option<Marquee>,
    held: Vec<Held>,
    /// The keys last copied in the tab, for Paste in a lane's menu (LT15).
    copied: Option<String>,
    /// Clipboard commands not carried out yet.
    clips: Vec<Clip>,
    commands: Vec<Command>,
    /// Whether what changes this frame is the selected keys moved a step at
    /// a time (LT14).
    nudging: bool,
    history: History,
    /// The shot's keys as the tab last left them, to notice what changed
    /// without it, such as a light removed with its keys (LT10).
    known: Option<ShotLighting>,
    /// The ids of the lights there were then.
    known_lights: Vec<u32>,
    /// The keys as shown, with keys being dragged or changed, which the
    /// lights follow (LT8).
    shown: Option<ShotLighting>,
    /// Whether the lights follow the playhead (LT8).
    follow: bool,
    /// The dialog adding or changing a light (LT2).
    dialog: Option<LightDialog>,
    /// The dialog holding the DMX devices, over any other (LT18).
    devices: Option<DevicesDialog>,
    /// A light waiting for its removal to be confirmed (LT2).
    removing: Option<u32>,
    /// Whether the stops, whites, and gels are left out of the key's card.
    presets_hidden: bool,
    /// Which of the selected key's fades shows (LT7).
    side: Side,
    curves: curves::Editor,
}

impl Default for LightingTab {
    fn default() -> Self {
        Self {
            shot: None,
            timeline: LaneTimeline::new(HEADER_WIDTH),
            selected: None,
            key: None,
            picked: BTreeSet::new(),
            solo: BTreeSet::new(),
            muted: BTreeSet::new(),
            locked: BTreeSet::new(),
            lane_height: f32::from(Remembered::default().lane_height),
            resizing: None,
            drag: None,
            lane_drag: None,
            marquee: None,
            held: Vec::new(),
            copied: None,
            clips: Vec::new(),
            commands: Vec::new(),
            nudging: false,
            history: History::default(),
            known: None,
            known_lights: Vec::new(),
            shown: None,
            follow: Remembered::default().follow,
            dialog: None,
            devices: None,
            removing: None,
            presets_hidden: !Remembered::default().presets_shown,
            side: Side::default(),
            curves: curves::Editor::default(),
        }
    }
}

impl LightingTab {
    /// Reads the tab's keyboard shortcuts, as the Audio tab does (K1, LT7,
    /// LT9), and the clipboard's (LT15). Stepping and moving keys repeat
    /// while their key is held.
    pub fn read_keys(&mut self, ctx: &egui::Context) {
        if ctx.text_edit_focused() || egui::Popup::is_any_open(ctx) || self.dialog_open() {
            return;
        }
        let keymap = keymap::current(ctx);
        let (found, clips) =
            ctx.input_mut(|input| (keymap.pressed(input, Group::Lighting), take_clips(input)));
        self.commands.extend(found);
        self.clips.extend(clips);
    }

    /// Stops playback, a drag, and a box, for example when another tab is
    /// shown.
    pub fn stop(&mut self) {
        self.timeline.playing = None;
        self.commands.clear();
        self.clips.clear();
        if self.curves.end_drag() {
            self.held.clear();
        }
        self.drag = None;
        self.lane_drag = None;
        self.marquee = None;
    }

    /// Whether a dialog of the tab is open, which takes the keyboard.
    pub fn dialog_open(&self) -> bool {
        self.dialog.is_some() || self.devices.is_some() || self.removing.is_some()
    }

    /// Look and curve editing start from the same member of a selection.
    fn template_key(&self, keys: &[(u32, Key)]) -> Option<Key> {
        keys.iter()
            .find(|(l, k)| Some(*l) == self.selected && Some(k.frame) == self.key)
            .or(keys.first())
            .map(|(_, key)| *key)
    }

    /// The frame, one based, and the keys the lights follow, while they
    /// follow the playhead (LT8).
    fn followed(&self) -> Option<(u32, &ShotLighting)> {
        if !self.follow {
            return None;
        }
        let frame = u32::try_from(self.timeline.playhead + 1).unwrap_or(u32::MAX);
        Some((frame, self.shown.as_ref()?))
    }

    /// Only the Lighting preview is isolated. Animation uses the shot's
    /// original looks, and lights left alone still receive no command.
    pub fn preview_looks(&self, project: &Project) -> Option<Vec<(u32, Option<Look>)>> {
        let (frame, lighting) = self.followed()?;
        let mut looks = super::looks(project, lighting, frame);
        for (id, look) in &mut looks {
            if self.silenced(*id)
                && let Some(look) = look
            {
                look.intensity = 0.0;
            }
        }
        Some(looks)
    }

    fn silenced(&self, id: u32) -> bool {
        self.muted.contains(&id) || (!self.solo.is_empty() && !self.solo.contains(&id))
    }

    fn toggle_lock(&mut self, id: u32) {
        if !self.locked.remove(&id) {
            self.locked.insert(id);
            self.held.retain(|held| held.light != id);
            let picked = std::mem::take(&mut self.picked);
            self.select_keys(picked);
        }
    }

    /// Selects one key alone, and its light.
    fn select_only(&mut self, light: u32, frame: u32) {
        self.selected = Some(light);
        self.key = Some(frame);
        self.picked = BTreeSet::from([(light, frame)]);
    }

    /// Selects a key besides those selected, or deselects it when it is
    /// one of them (LT13).
    fn toggle_key(&mut self, light: u32, frame: u32) {
        if self.picked.remove(&(light, frame)) {
            if (self.selected, self.key) == (Some(light), Some(frame)) {
                self.key = None;
                if let Some(&(other, at)) = self.picked.iter().next() {
                    self.selected = Some(other);
                    self.key = Some(at);
                }
            }
        } else {
            self.picked.insert((light, frame));
            self.selected = Some(light);
            self.key = Some(frame);
        }
    }

    /// Selects the light `id`, as clicking the header of its lane does
    /// (LT5), for the screenshots (B22).
    #[cfg(all(feature = "screenshots", debug_assertions))]
    pub fn select_light(&mut self, id: u32) {
        self.selected = Some(id);
        self.deselect_keys();
    }

    /// Selects the light of the lane above or below, as clicking its header
    /// does, unless something is being changed (LT5).
    fn select_beside(&mut self, project: &Project, lighting: &ShotLighting, below: bool) {
        if self.drag.is_some()
            || self.lane_drag.is_some()
            || self.marquee.is_some()
            || !self.held.is_empty()
        {
            return;
        }
        let lights = project.lights().iter().map(|light| light.id);
        if let Some(light) = lane_timeline::lane_beside(lights, self.selected.as_ref(), below)
            && self.selected != Some(light)
        {
            self.selected = Some(light);
            self.deselect_keys();
            self.follow_frame(lighting);
        }
        self.timeline.reveal_lane = true;
    }

    /// Deselects every key, leaving the light selected.
    fn deselect_keys(&mut self) {
        self.key = None;
        self.picked.clear();
    }

    /// Selects `picked`, the key whose details show kept where it is one
    /// of them, or else the first of them.
    fn select_keys(&mut self, picked: BTreeSet<KeyId>) {
        self.picked = picked
            .into_iter()
            .filter(|(id, _)| !self.locked.contains(id))
            .collect();
        let shown = self.selected.zip(self.key);
        if shown.is_none_or(|shown| !self.picked.contains(&shown)) {
            self.key = None;
            if let Some(&(light, frame)) = self.picked.iter().next() {
                self.selected = Some(light);
                self.key = Some(frame);
            }
        }
    }

    /// The selected keys as `lighting` has them, in light and frame order.
    fn picked_keys(&self, lighting: &ShotLighting) -> Vec<(u32, Key)> {
        self.picked
            .iter()
            .filter_map(|&(light, frame)| lighting.key(light, frame).map(|key| (light, *key)))
            .collect()
    }

    /// Selects the selected light's key the playhead has moved onto, or none
    /// between its keys. Several selected keys stay selected, as does what
    /// is being changed (LT13).
    fn follow_frame(&mut self, lighting: &ShotLighting) {
        if self.picked.len() > 1
            || self.drag.is_some()
            || self.marquee.is_some()
            || !self.held.is_empty()
        {
            return;
        }
        let frame = self.playhead_frame();
        match self.selected {
            Some(light)
                if !self.locked.contains(&light) && lighting.key(light, frame).is_some() =>
            {
                self.select_only(light, frame);
            }
            _ => self.deselect_keys(),
        }
    }

    /// The frame, one based, the playhead is on.
    fn playhead_frame(&self) -> u32 {
        u32::try_from(self.timeline.playhead + 1).unwrap_or(1)
    }

    /// Holds `key` as `light`'s key now on `frame` until it is let go,
    /// beside any other key held (LT7).
    fn hold(&mut self, light: u32, frame: u32, key: Key) {
        match self
            .held
            .iter_mut()
            .find(|held| held.light == light && held.key.frame == frame)
        {
            Some(held) => held.key = key,
            None => self.held.push(Held {
                light,
                from: frame,
                key,
            }),
        }
    }

    /// The fade the timeline marks and the editor shows (LT7): with a key
    /// selected alone, the one into it or out of it as picked, or else the
    /// one the playhead is in on the selected light.
    fn shown_gap(&self, lighting: &ShotLighting) -> Option<Gap> {
        if self.picked.len() > 1 {
            return None;
        }
        let light = self.selected?;
        // Keep the panel open and the lane under the pointer while a
        // single key is retimed, including when it passes another key.
        let moving = self.drag.as_ref().and_then(|drag| drag.moved.first());
        let Some(frame) = moving.map(|(_, key)| key.frame).or(self.key) else {
            return gap_at(lighting, light, self.playhead_frame());
        };
        let (into, out) = key_gaps(lighting, light, frame);
        match shown_side(self.side, into.is_some(), out.is_some()) {
            Side::In => into,
            Side::Out => out,
        }
    }

    /// The keys whose fades the Fade menus set (LT14): every selected key
    /// when there are several, or else the one holding the fade shown.
    fn fade_targets(&self, lighting: &ShotLighting) -> Vec<(u32, Key)> {
        if self.picked.len() > 1 {
            return self.picked_keys(lighting);
        }
        self.shown_gap(lighting)
            .filter(|gap| !self.locked.contains(&gap.light))
            .map(|gap| (gap.light, gap.from))
            .into_iter()
            .collect()
    }

    fn curve_panel(&mut self, ui: &mut egui::Ui, project: &Project, lighting: &ShotLighting) {
        if self.picked.len() > 1 {
            let keys = self
                .drag
                .as_ref()
                .map_or_else(|| self.picked_keys(lighting), |d| d.moved.clone());
            if let Some(template) = self.template_key(&keys) {
                let target = curves::Target::Selection {
                    count: keys.len(),
                    fade: template.fade,
                    mixed: keys.iter().any(|(_, k)| k.fade != template.fade),
                };
                if let Some(edit) = self.curves.panel(ui, target, &mut self.timeline).edit {
                    for (light, key) in keys {
                        let fade = edit.apply(key.fade);
                        if key.fade != fade {
                            self.hold(light, key.frame, Key { fade, ..key });
                        }
                    }
                }
                return;
            }
        }
        let Some(gap) = self.shown_gap(lighting) else {
            let needs_keys = match self.selected {
                Some(id) => lighting.keys(id).len() < 2,
                None => lighting.tracks.iter().all(|track| track.keys.len() < 2),
            };
            self.curves
                .panel(ui, curves::Target::Empty { needs_keys }, &mut self.timeline);
            return;
        };
        let keys = lighting.keys(gap.light);
        let sides = self.key.map(|frame| curves::Sides {
            picked: &mut self.side,
            into: keys.first().is_some_and(|k| k.frame < frame),
            out: keys.last().is_some_and(|k| k.frame > frame),
        });
        let locked = self.locked.contains(&gap.light);
        let target = curves::Target::Interval {
            name: project.light(gap.light).map_or("", |light| &light.name),
            frames: [gap.from.frame, gap.to.frame],
            sides,
            values: [gap.from.look.intensity, gap.to.look.intensity],
            suffix: "%",
            property: t!("lighting-intensity"),
            summary: &|t| look_summary(&gap.from.look.mix(&gap.to.look, t)),
            fade: gap.from.fade,
            locked: locked.then(|| t!("lighting-locked")),
        };
        let response = self.curves.panel(ui, target, &mut self.timeline);
        if let Some(frame) = response.seek {
            // Keep the same interval in view even at its far endpoint.
            if self.key.is_none() && !locked {
                self.select_only(gap.light, gap.from.frame);
                self.side = Side::Out;
            }
            self.timeline.go_to(frame as usize - 1);
        }
        if !locked && let Some(edit) = response.edit {
            let fade = edit.apply(gap.from.fade);
            if fade != gap.from.fade {
                self.hold(gap.light, gap.from.frame, Key { fade, ..gap.from });
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        project: &mut Project,
        cameras: &mut Cameras,
        server: &HomeAssistantSettings,
        xsheet: &mut Beside<'_>,
        errors: &mut Vec<String>,
        remembered: &mut Remembered,
    ) {
        self.follow = remembered.follow;
        let active = project
            .active()
            .map(brick_project::TakeId::shot_id)
            .and_then(|id| Some((id, project.shot(id)?.key())));
        let Some((id, shot_key)) = active else {
            self.shot = None;
            self.shown = None;
            self.stop();
            no_take(ui, t!("lighting-no-take"));
            return;
        };
        if self.shot != Some(shot_key) {
            *self = Self {
                shot: Some(shot_key),
                timeline: self.timeline.fresh(),
                follow: self.follow,
                dialog: self.dialog.take(),
                devices: self.devices.take(),
                copied: self.copied.take(),
                curves: self.curves.fresh(),
                ..Self::default()
            };
        }
        // After a new shot clears the tab, so the choice outlasts it.
        self.presets_hidden = !remembered.presets_shown;
        // Lanes dragged taller or shorter keep their height once let go
        // (LT8).
        if !ui.input(|i| i.pointer.any_down())
            && let Some(height) = self.resizing.take()
        {
            remembered.lane_height = lane_height_of(height, LANE_HEIGHTS);
        }
        self.lane_height = self.resizing.unwrap_or(f32::from(remembered.lane_height));
        self.catch_up(project, id);
        // Undo and redo first, so the tab shows what they leave.
        let mut commands = std::mem::take(&mut self.commands);
        if self.curves.dragging() {
            if commands.contains(&Command::LightingDeselect) {
                self.curves.end_drag();
                self.held.clear();
            }
            commands.clear();
            self.clips.clear();
        }
        commands.retain(|command| match command {
            Command::LightingUndo => {
                self.step(project, id, false, errors);
                false
            }
            Command::LightingRedo => {
                self.step(project, id, true, errors);
                false
            }
            Command::LightingXSheet => {
                remembered.side.toggle(Sidebar::XSheet);
                false
            }
            Command::LightingNotes => {
                remembered.side.toggle(Sidebar::Notes);
                false
            }
            _ => true,
        });
        let fps = project.frame_rate().fps();
        let saved = project
            .shot(id)
            .map(|s| s.lighting().clone())
            .unwrap_or_default();
        // A light or key that has gone is no longer selected.
        if self
            .selected
            .is_some_and(|light| project.light(light).is_none())
        {
            self.selected = None;
            self.key = None;
            self.held.clear();
            self.drag = None;
        }
        let lighting = self.holding(&saved);
        if self.drag.is_none() {
            self.picked
                .retain(|&(light, frame)| lighting.key(light, frame).is_some());
            if let (Some(light), Some(frame)) = (self.selected, self.key)
                && !self.picked.contains(&(light, frame))
            {
                self.key = None;
            }
        }
        let span = Span {
            keys: lighting.last_frame() as usize,
            take: project
                .active()
                .and_then(|take| project.take(take))
                .map_or(0, |take| take.frames().len()),
            planned: project
                .shot(id)
                .map_or(0, |shot| shot.xsheet().length() as usize),
        };
        let mut changes = Vec::new();
        for (command, by) in
            nudge::steps(commands, Command::LightingEarlier, Command::LightingLater)
        {
            if by != 0 {
                self.move_picked(by, project, &lighting, &mut changes);
                continue;
            }
            self.run(command, span, &lighting);
            self.edit_selected(command, project, &lighting, &mut changes);
        }
        self.clipboard(ui.ctx(), project, &lighting, &mut changes);
        let playing = self.timeline.playing.is_some();
        self.timeline.advance(ui.ctx(), fps);
        if playing && self.timeline.playing.is_none() {
            self.follow_frame(&lighting);
        }

        egui::Panel::top("lighting_toolbar")
            .frame(
                egui::Frame::new()
                    .fill(theme::background())
                    .inner_margin(egui::Margin::symmetric(14, 10)),
            )
            .show(ui, |ui| {
                self.toolbar(ui, project, server, &lighting, span, &mut changes);
            });
        egui::Panel::bottom("lighting_transport")
            .resizable(false)
            .show_separator_line(false)
            .exact_size(TRANSPORT_HEIGHT + 2.0 * f32::from(BAR_MARGIN))
            .frame(transport_frame())
            .show(ui, |ui| {
                self.transport_bar(ui, fps, span, &lighting, remembered);
            });
        // The X-sheet at the right of the details, above the transport bar
        // as on the Animation tab, its frame numbers moving the playhead
        // (AT48).
        let playhead = self.timeline.playhead;
        let shown = &mut remembered.side;
        if let Some(row) = xsheet.show(ui, "lighting_xsheet", project, playhead, shown, errors) {
            self.timeline.go_to(row);
            self.follow_frame(&lighting);
        }
        // Pressing the curve can end a field edit before the pointer
        // travels far enough to start a drag. Save the field separately
        // so Escape during the drag only cancels the curve.
        let finishing_field = !self.held.is_empty() && ui.input(|i| i.pointer.primary_pressed());
        // The details are as wide as their left edge is dragged, saved once
        // let go (LT8).
        let width = &mut remembered.details_width;
        details_panel(ui, "lighting_details", width, DETAILS_WIDTHS, |ui| {
            self.details(ui, project, cameras, server, &lighting, &mut changes);
            remembered.presets_shown = !self.presets_hidden;
        });
        self.curve_panel(ui, project, &lighting);
        egui::CentralPanel::no_frame()
            .frame(panel_frame())
            .show(ui, |ui| {
                if project.lights().is_empty() {
                    let (message, detail) = (t!("lighting-empty"), t!("lighting-empty-detail"));
                    empty::show(ui, "lighting", message, detail, |ui| {
                        if ui
                            .button(t!("lighting-add-light"))
                            .on_hover_text(t!("lighting-add-light-hint"))
                            .clicked()
                        {
                            self.dialog = Some(LightDialog::add(server.clone()));
                        }
                    });
                } else {
                    self.lanes(ui, project, &saved, &lighting, fps, span, &mut changes);
                }
            });
        self.show_dialogs(ui.ctx(), project, &mut changes);

        // A gesture in the details or on the curve is one edit (LT7, LT10).
        let released = !ui.input(|i| i.pointer.any_down());
        if self.curves.dragging() {
            self.timeline.playing = None;
            if released {
                self.curves.end_drag();
            }
        }
        if (released || finishing_field) && !ui.ctx().text_edit_focused() && !self.held.is_empty() {
            let held = std::mem::take(&mut self.held);
            changes.insert(
                0,
                Change::Keys {
                    remove: held.iter().map(|h| (h.light, h.from)).collect(),
                    put: held.iter().map(|h| (h.light, h.key)).collect(),
                },
            );
        }
        self.apply(project, id, &saved, changes, errors);
        let current = project
            .shot(id)
            .map(|s| s.lighting().clone())
            .unwrap_or_default();
        // Removing a soloed light or its last look must not black out
        // the rest of the set.
        let controlled = |id: &u32| {
            project
                .light(*id)
                .is_some_and(|light| light.rest.is_some() || !current.keys(*id).is_empty())
        };
        self.solo.retain(controlled);
        self.muted.retain(controlled);
        self.locked.retain(|id| project.light(*id).is_some());
        self.shown = Some(self.holding(&current));
    }

    /// Carries out the changes asked for while drawing, and records the
    /// change to the keys so it can be undone (LT10).
    fn apply(
        &mut self,
        project: &mut Project,
        id: ShotId,
        saved: &ShotLighting,
        changes: Vec<Change>,
        errors: &mut Vec<String>,
    ) {
        let nudged = match (std::mem::take(&mut self.nudging), changes.as_slice()) {
            (true, [Change::Keys { remove, put }]) => Some((
                remove.iter().copied().collect(),
                put.iter().map(|(l, k)| (*l, k.frame)).collect(),
            )),
            _ => None,
        };
        let mut lighting = saved.clone();
        let mut keyed = false;
        for change in changes {
            match change {
                Change::Key { light, key } => {
                    if !self.locked.contains(&light) {
                        lighting.set_key(light, key);
                        self.select_only(light, key.frame);
                        keyed = true;
                    }
                }
                Change::Keys { remove, put } => {
                    for (light, frame) in remove {
                        if !self.locked.contains(&light) {
                            keyed |= lighting.remove_key(light, frame).is_some();
                        }
                    }
                    for (light, key) in put {
                        if self.locked.contains(&light) {
                            continue;
                        }
                        lighting.set_key(light, key);
                        keyed = true;
                    }
                }
                Change::SetDevices(devices) => {
                    if let Err(e) = project.set_dmx_devices(devices) {
                        errors.push(t!("error-save-dmx-devices", error = e.to_string()));
                    }
                }
                Change::AddLight(light) => match project.add_light(light) {
                    Ok(id) => {
                        self.selected = Some(id);
                        self.deselect_keys();
                    }
                    Err(e) => errors.push(t!("error-save-light", error = e.to_string())),
                },
                Change::SetLight(light) => {
                    if let Err(e) = project.set_light(light) {
                        errors.push(t!("error-save-light", error = e.to_string()));
                    }
                }
                Change::MoveLight { light, to } => {
                    if let Err(e) = project.move_light(light, to) {
                        errors.push(t!("error-save-light", error = e.to_string()));
                    }
                }
                Change::RemoveLight(light) => {
                    if let Err(e) = project.remove_light(light) {
                        errors.push(t!("error-remove-light", error = e.to_string()));
                    }
                    self.picked.retain(|(l, _)| *l != light);
                    if self.selected == Some(light) {
                        self.selected = None;
                        self.key = None;
                    }
                }
            }
        }
        if !keyed {
            return;
        }
        // Never the keys of a light removed meanwhile (LT2).
        lighting.retain(|light| project.light(light).is_some());
        let before = project
            .shot(id)
            .map(|s| s.lighting().clone())
            .unwrap_or_default();
        if let Err(e) = project.set_lighting(id, lighting) {
            errors.push(t!("error-save-lighting", error = e.to_string()));
            return;
        }
        let after = project
            .shot(id)
            .map(|s| s.lighting().clone())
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

    /// `saved` with the keys being changed in the details or dragged.
    fn holding(&self, saved: &ShotLighting) -> ShotLighting {
        let mut lighting = saved.clone();
        for held in &self.held {
            lighting.remove_key(held.light, held.from);
        }
        for held in &self.held {
            lighting.set_key(held.light, held.key);
        }
        if let Some(drag) = &self.drag {
            for (light, key) in &drag.keys {
                lighting.remove_key(*light, key.frame);
            }
            for (light, key) in &drag.moved {
                lighting.set_key(*light, *key);
            }
        }
        lighting
    }

    /// Notices a change to the shot's keys made without the tab, such as a
    /// light removed with its keys, which can't be undone, so the history
    /// before it is forgotten (LT2, LT10).
    fn catch_up(&mut self, project: &Project, id: ShotId) {
        let Some(current) = project.shot(id).map(|s| s.lighting().clone()) else {
            return;
        };
        // One removed without keys here may still have some in the history.
        let ids: Vec<u32> = project.lights().iter().map(|i| i.id).collect();
        let removed = std::mem::replace(&mut self.known_lights, ids)
            .iter()
            .any(|id| !self.known_lights.contains(id));
        if self
            .known
            .replace(current.clone())
            .is_some_and(|known| known != current || removed)
        {
            self.history = History::default();
            self.held.clear();
            self.drag = None;
        }
    }

    /// Keep a multi-light edit atomic until every affected lane is unlocked.
    fn can_step(&self, forward: bool) -> bool {
        let stack = if forward {
            &self.history.redo
        } else {
            &self.history.undo
        };
        stack.last().is_some_and(|edit| {
            self.locked
                .iter()
                .all(|&id| edit.before.keys(id) == edit.after.keys(id))
        })
    }

    /// Undoes, or redoes when `forward`, one change to the keys (LT10).
    fn step(&mut self, project: &mut Project, id: ShotId, forward: bool, errors: &mut Vec<String>) {
        if !self.can_step(forward) {
            return;
        }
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
        if project.shot(id).map(brick_project::Shot::lighting) != Some(from) {
            self.history = History::default();
            errors.push(t!("error-lighting-history-out-of-date"));
            return;
        }
        self.held.clear();
        self.drag = None;
        self.marquee = None;
        if let Err(e) = project.set_lighting(id, to.clone()) {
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
        // Select the key that changed, when it is still there.
        if let Some((light, frame)) = changed_key(from, to) {
            self.select_only(light, frame);
            self.side = Side::Out;
            self.timeline.playhead = frame as usize - 1;
            self.timeline.reveal = true;
        }
        self.known = Some(to.clone());
        if forward {
            self.history.undo.push(edit);
        } else {
            self.history.redo.push(edit);
        }
    }

    /// Runs a transport command from a shortcut or the transport buttons
    /// (LT9).
    fn run(&mut self, command: Command, span: Span, lighting: &ShotLighting) {
        let end = span.end();
        let to = match command {
            Command::PlayLighting => {
                self.timeline.play_stop(end);
                if self.timeline.playing.is_none() {
                    self.follow_frame(lighting);
                }
                return;
            }
            Command::LightingFirst if self.timeline.playing.is_some() => {
                self.timeline.play_from(0, end);
                return;
            }
            Command::LightingFirst => 0,
            Command::LightingPrevious => self.timeline.playhead.saturating_sub(1),
            Command::LightingNext => {
                (self.timeline.playhead + 1).min(end.saturating_sub(1).max(self.timeline.playhead))
            }
            Command::LightingLast => end.saturating_sub(1),
            _ => return,
        };
        self.timeline.go_to(to);
        self.follow_frame(lighting);
    }

    /// Adding a light, the DMX devices, adding a key, the fade of the selected keys, and the
    /// zoom (LT2, LT7, LT14, LT18).
    fn toolbar(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        server: &HomeAssistantSettings,
        lighting: &ShotLighting,
        span: Span,
        changes: &mut Vec<Change>,
    ) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if ui
                .add(ToolButton::icon_text(
                    Icon::FilmLight,
                    t!("lighting-add-light"),
                ))
                .on_hover_text(t!("lighting-add-light-hint"))
                .clicked()
            {
                self.dialog = Some(LightDialog::add(server.clone()));
            }
            if ui
                .add(ToolButton::text(t!("lighting-devices-button")))
                .on_hover_text(t!("lighting-devices-hint"))
                .clicked()
            {
                self.devices = Some(DevicesDialog::new(project.dmx_devices()));
            }
            let light = self.selected.and_then(|id| project.light(id));
            let hint = keymap::hint(
                ui.ctx(),
                Command::LightingAddKey,
                t!("lighting-add-key-hint"),
            );
            if ui
                .add_enabled(
                    light.is_some_and(|l| !self.locked.contains(&l.id)),
                    ToolButton::icon_text(Icon::Keyframe, t!("add-key")),
                )
                .on_hover_text(hint)
                .on_disabled_hover_text(if light.is_some() {
                    t!("lighting-locked")
                } else {
                    t!("lighting-add-key-disabled")
                })
                .clicked()
                && let Some(light) = light
            {
                changes.push(self.new_key(light, lighting));
            }
            let count = self.picked.len();
            let fades = !self.fade_targets(lighting).is_empty();
            let button = ui
                .add_enabled(fades, ToolButton::text(t!("lighting-fade")))
                .on_hover_text(t!("lighting-fade-menu-hint"))
                .on_disabled_hover_text(t!("lighting-fade-menu-disabled"));
            egui::Popup::menu(&button).show(|ui| {
                self.fade_menu(ui, lighting, changes);
            });
            if count > 1 {
                ui.add_space(8.0);
                ui.label(dim(t!("lighting-keys-selected", count = count)));
            }

            self.timeline.zoom_controls(ui, span.end());
        });
    }

    /// The bar under the timeline, laid out as the Audio tab's (AU12): the
    /// playhead's position, the transport controls with the play button in
    /// the center of the window, and at the right whether the lights follow
    /// the playhead, and undo and redo (LT8-LT10).
    fn transport_bar(
        &mut self,
        ui: &mut egui::Ui,
        fps: u32,
        span: Span,
        lighting: &ShotLighting,
        remembered: &mut Remembered,
    ) {
        let playhead = self.timeline.playhead;
        lane_timeline::transport_bar(
            ui,
            self,
            "lighting_transport_layout",
            fps,
            playhead,
            Some(span.end()).filter(|&end| end > 0),
            ui.ctx().content_rect().center().x,
            |tab, ui| {
                let undo = (Command::LightingUndo, tab.can_step(false));
                let redo = (Command::LightingRedo, tab.can_step(true));
                tab.commands.extend(history_buttons(ui, undo, redo));
                ui.add_space(12.0);
                let hint = if remembered.follow {
                    t!("lighting-follow-on-hint")
                } else {
                    t!("lighting-follow-off-hint")
                };
                let button = ToolButton::icon_text(Icon::FilmLight, t!("lighting-follow"))
                    .toggle(remembered.follow);
                if ui.add(button).on_hover_text(hint).clicked() {
                    remembered.follow = !remembered.follow;
                    tab.follow = remembered.follow;
                }
            },
            |tab, ui| tab.transport(ui, span, lighting),
        );
    }

    /// The buttons going to the first frame, the previous key, a frame back,
    /// playing, a frame on, the next key, and to the end (LT9). Returns
    /// where the play button's center is.
    fn transport(&mut self, ui: &mut egui::Ui, span: Span, lighting: &ShotLighting) -> f32 {
        let keys = (
            self.key_beyond(lighting, false).is_some(),
            self.key_beyond(lighting, true).is_some(),
        );
        let moves = span.end() > 0 || self.timeline.playhead > 0;
        let (play_center, clicked) = lane_timeline::keyed_transport(
            ui,
            &self.timeline,
            span.end(),
            (moves, moves),
            keys,
            KeyedCommands {
                first: Command::LightingFirst,
                previous_key: Command::LightingPreviousKey,
                previous: Command::LightingPrevious,
                play: Command::PlayLighting,
                next: Command::LightingNext,
                next_key: Command::LightingNextKey,
                last: Command::LightingLast,
            },
            KeyedHints {
                previous_key: t!("lighting-previous-key-hint"),
                play: t!("lighting-play-hint"),
                next_key: t!("lighting-next-key-hint"),
            },
        );
        match clicked {
            Some(Command::LightingPreviousKey) => self.go_to_key(lighting, false),
            Some(Command::LightingNextKey) => self.go_to_key(lighting, true),
            Some(command) => self.run(command, span, lighting),
            None => {}
        }
        play_center
    }

    /// The light dialog, the DMX devices, and the confirmation before a light is removed
    /// (LT2).
    fn show_dialogs(&mut self, ctx: &egui::Context, project: &Project, changes: &mut Vec<Change>) {
        if let Some(dialog) = &mut self.dialog {
            match dialog.show(ctx, project.dmx_devices(), self.devices.is_some()) {
                None => {}
                Some(DialogAction::Devices) => {
                    self.devices = Some(DevicesDialog::new(project.dmx_devices()));
                }
                Some(DialogAction::Cancel) => self.dialog = None,
                Some(DialogAction::Save(light)) => {
                    if project.light(light.id).is_some() {
                        changes.push(Change::SetLight(light));
                    } else {
                        changes.push(Change::AddLight(light));
                    }
                    self.dialog = None;
                }
            }
        }
        if let Some(dialog) = &mut self.devices {
            match dialog.show(ctx, project.lights()) {
                None => {}
                Some(DevicesAction::Cancel) => self.devices = None,
                Some(DevicesAction::Save(devices)) => {
                    changes.push(Change::SetDevices(devices));
                    self.devices = None;
                }
            }
        }
        let Some(id) = self.removing else {
            return;
        };
        let Some(light) = project.light(id) else {
            self.removing = None;
            return;
        };
        let answer = crate::project_settings::confirm_removal(
            ctx,
            "lighting_remove",
            &t!("lighting-remove-title", name = light.name.as_str()),
            &t!("remove-keys-detail"),
            t!("lighting-remove-light"),
            110.0,
        );
        if answer.is_some() {
            self.removing = None;
        }
        if answer == Some(true) {
            changes.push(Change::RemoveLight(id));
        }
    }
}

/// The key a change from `from` to `to` changed, if `to` still has it: the
/// first key `to` has that `from` does not have as it is.
fn changed_key(from: &ShotLighting, to: &ShotLighting) -> Option<(u32, u32)> {
    to.tracks.iter().find_map(|track| {
        track
            .keys
            .iter()
            .find(|key| from.key(track.light, key.frame) != Some(key))
            .map(|key| (track.light, key.frame))
    })
}

#[cfg(test)]
mod tests;
