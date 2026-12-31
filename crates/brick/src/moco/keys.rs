//! Changing several of the MOCO tab's keys at once: selecting them, moving,
//! stretching, and reversing them, making room among the keys of every
//! axis, and copying and pasting them as text (MC24-MC27).

use std::collections::BTreeSet;

use eframe::egui::{Pos2, Rect, Stroke};
use serde::{Deserialize, Serialize};

use super::*;
use crate::controls::BUTTON_HEIGHT;
use crate::direct::section_title;
use crate::keymap::Clip;
use crate::lighting::details_card;

/// The first line of keys copied as text, so only keys are pasted (MC26).
const CLIPBOARD_HEADER: &str = "# Brick MOCO keys";

/// The most frames put in or taken out at once (MC27).
const MOST_ROOM: u32 = 9_999;

/// A key, with the axis it is of, by id.
pub(super) type Placed = (u32, MocoKey);

pub(super) fn ids(keys: &[Placed]) -> BTreeSet<KeyId> {
    keys.iter().map(|(axis, key)| (*axis, key.frame)).collect()
}

/// Keys going from where they are saved to where they are changed to, in the
/// same order.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Moving {
    pub from: Vec<Placed>,
    pub to: Vec<Placed>,
}

impl Moving {
    /// `from` with each key's frame as `frame` puts it, or `None` where one
    /// would leave the frames a key can be on, or land on another key of its
    /// axis, whether that moves too or not.
    fn retimed(moco: &ShotMoco, from: &[Placed], frame: impl Fn(u32) -> i64) -> Option<Self> {
        let moving = ids(from);
        let to = from
            .iter()
            .map(|&(axis, key)| {
                let frame = u32::try_from(frame(key.frame))
                    .ok()
                    .filter(|frame| FRAMES.contains(frame))?;
                let taken = !moving.contains(&(axis, frame)) && moco.key(axis, frame).is_some();
                (!taken).then_some((axis, MocoKey { frame, ..key }))
            })
            .collect::<Option<Vec<_>>>()?;
        (ids(&to).len() == to.len()).then(|| Self {
            from: from.to_vec(),
            to,
        })
    }

    /// `from` moved `by` frames.
    pub(super) fn shifted(moco: &ShotMoco, from: &[Placed], by: i64) -> Option<Self> {
        Self::retimed(moco, from, |frame| i64::from(frame) + by)
    }

    /// `from` over the frames from `start` to `end`, those between spread as
    /// they were, to the nearest frame. Keys all on one frame only move.
    fn fitted(moco: &ShotMoco, from: &[Placed], start: u32, end: u32) -> Option<Self> {
        let (first, last) = ends(from)?;
        if last > first && end <= start {
            return None;
        }
        let by = (f64::from(end) - f64::from(start)) / f64::from((last - first).max(1));
        Self::retimed(moco, from, |frame| {
            i64::from(start) + (f64::from(frame - first) * by).round() as i64
        })
    }

    /// `from` played backward over the same frames: each key where it was
    /// from the other end, and each way from one to the next turned around.
    /// The way on from the last of an axis's stays as it was.
    fn reversed(moco: &ShotMoco, from: &[Placed]) -> Option<Self> {
        let (start, end) = ends(from)?;
        if start == end {
            return None;
        }
        let mut moving = Self::retimed(moco, from, |frame| {
            i64::from(start) + i64::from(end) - i64::from(frame)
        })?;
        for (axis, key) in &mut moving.to {
            let was = start + end - key.frame;
            let of_axis = || from.iter().filter(|(a, _)| a == axis).map(|(_, key)| key);
            let before = of_axis()
                .filter(|k| k.frame < was)
                .max_by_key(|k| k.frame)
                .map(|k| k.fade.reversed());
            let last = || of_axis().max_by_key(|k| k.frame).map(|k| k.fade);
            if let Some(fade) = before.or_else(last) {
                key.fade = fade;
            }
        }
        Some(moving)
    }

    /// With each key's position `lift` of its axis's range higher, and within
    /// it. Where one would go past an end of its range, all go only as far as
    /// keeps the shape of the move.
    pub(super) fn lifted(mut self, axes: &[Axis], lift: f32) -> Self {
        let ranged = |id: u32| {
            let range = axes.iter().find(|axis| axis.id == id)?.range();
            Some((*range.start(), *range.end()))
        };
        let mut lift = lift;
        for (axis, key) in &self.from {
            if let Some((low, high)) = ranged(*axis) {
                let span = high - low;
                let least = ((low - key.value) / span).min(0.0);
                let most = ((high - key.value) / span).max(0.0);
                lift = lift.clamp(least, most);
            }
        }
        if lift != 0.0 {
            for ((id, key), (_, from)) in self.to.iter_mut().zip(&self.from) {
                if let Some(axis) = axes.iter().find(|axis| axis.id == *id)
                    && let Some((low, high)) = ranged(*id)
                {
                    key.value = axis.clamp(from.value + (lift * (high - low)).round());
                }
            }
        }
        self
    }

    /// Puts the keys where they go to in `moco`.
    pub(super) fn show(&self, moco: &mut ShotMoco) {
        for (axis, key) in &self.from {
            moco.remove_key(*axis, key.frame);
        }
        for (axis, key) in &self.to {
            moco.set_key(*axis, *key);
        }
    }

    /// Whether any key goes to another frame.
    pub(super) fn to_other_frames(&self) -> bool {
        self.from
            .iter()
            .zip(&self.to)
            .any(|((_, from), (_, to))| from.frame != to.frame)
    }

    /// The change saving it, if it changes anything.
    pub(super) fn change(self) -> Option<Change> {
        (self.from != self.to).then(|| Change::Keys {
            remove: ids(&self.from).into_iter().collect(),
            put: self.to,
        })
    }
}

/// The first and last frames of `keys`.
fn ends(keys: &[Placed]) -> Option<(u32, u32)> {
    let frames = || keys.iter().map(|(_, key)| key.frame);
    Some((frames().min()?, frames().max()?))
}

/// The keys of every axis from `at` on moved `count` frames later, making
/// room, or `None` with none there or no room for them (MC27).
fn room_made(moco: &ShotMoco, at: u32, count: u32) -> Option<Change> {
    let later = keys_from(moco, at);
    Moving::shifted(moco, &later, i64::from(count))?.change()
}

/// `count` frames from `at` on taken out, with the keys on them, and the keys
/// of every axis after them that much earlier, or `None` with no keys from
/// there on (MC27).
fn room_closed(moco: &ShotMoco, at: u32, count: u32) -> Option<Change> {
    let later = keys_from(moco, at);
    if later.is_empty() {
        return None;
    }
    let put = later
        .iter()
        .filter(|(_, key)| key.frame - at >= count)
        .map(|&(axis, key)| {
            let frame = key.frame - count;
            (axis, MocoKey { frame, ..key })
        })
        .collect();
    Some(Change::Keys {
        remove: ids(&later).into_iter().collect(),
        put,
    })
}

fn keys_from(moco: &ShotMoco, at: u32) -> Vec<Placed> {
    let all = moco.tracks.iter().flat_map(|track| {
        let keys = track.keys.iter().filter(|key| key.frame >= at);
        keys.map(|key| (track.axis, *key))
    });
    all.collect()
}

/// An axis keys were copied from. A project numbers its axes its own way, so
/// another's are told by their name and kind.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct CopiedAxis {
    id: u32,
    name: String,
    kind: AxisKind,
}

/// Keys on the clipboard, their frames counted from the first of them on
/// frame 1 (MC26).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Copied {
    axes: Vec<CopiedAxis>,
    keys: ShotMoco,
}

impl Copied {
    fn of(keys: &[Placed], axes: &[Axis]) -> Self {
        let first = ends(keys).map_or(1, |(first, _)| first);
        let mut moco = ShotMoco::default();
        for (axis, key) in keys {
            let frame = key.frame - first + 1;
            moco.set_key(*axis, MocoKey { frame, ..*key });
        }
        let axes = axes.iter().filter(|a| !moco.keys(a.id).is_empty());
        Self {
            axes: axes
                .map(|axis| CopiedAxis {
                    id: axis.id,
                    name: axis.name.clone(),
                    kind: axis.kind,
                })
                .collect(),
            keys: moco,
        }
    }

    fn to_text(&self) -> String {
        let body = toml::to_string(self).unwrap_or_default();
        format!("{CLIPBOARD_HEADER}\n{body}")
    }

    /// The keys in text copied by [`Copied::to_text`], if it is that.
    fn from_text(text: &str) -> Option<Self> {
        let body = text.trim_start().strip_prefix(CLIPBOARD_HEADER)?;
        let mut copied: Self = toml::from_str(body).ok()?;
        copied.keys.tidy();
        // Every key is of an axis it says.
        let known: BTreeSet<u32> = copied.axes.iter().map(|axis| axis.id).collect();
        copied.keys.retain(|axis| known.contains(&axis));
        (!copied.keys.is_empty()).then_some(copied)
    }

    /// The axis of `axes` each one copied goes onto, by its id there: one
    /// axis's keys onto the one `selected` when it is of the same kind, or
    /// else each onto the axis of the same name and kind. The second holds
    /// the names of those with none.
    fn onto<'a>(
        &self,
        axes: &'a [Axis],
        selected: Option<&'a Axis>,
    ) -> (Vec<(u32, &'a Axis)>, Vec<String>) {
        let (mut onto, mut missing) = (Vec::<(u32, &Axis)>::new(), Vec::new());
        let copied = || (self.axes.iter()).filter(|axis| !self.keys.keys(axis.id).is_empty());
        let alone = copied().count() == 1;
        for from in copied() {
            let taken = |id| onto.iter().any(|(_, axis)| axis.id == id);
            let named = axes
                .iter()
                .filter(|a| a.name == from.name && a.kind == from.kind && !taken(a.id))
                .min_by_key(|a| a.id != from.id);
            let axis = selected
                .filter(|axis| alone && axis.kind == from.kind)
                .or(named);
            match axis {
                Some(axis) => onto.push((from.id, axis)),
                None => missing.push(from.name.clone()),
            }
        }
        (onto, missing)
    }
}

/// A box dragged across the lanes, selecting the keys in it (MC24).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Marquee {
    /// Where the pointer was when the drag started.
    origin: Pos2,
    /// The keys selected before, kept when Shift or Ctrl was held.
    before: BTreeSet<KeyId>,
    /// The selection as it was, put back when the drag is canceled.
    prior: (BTreeSet<KeyId>, Option<u32>, Option<u32>),
}

/// Whether a click or box adds to the selection.
pub(super) fn adding(ui: &egui::Ui) -> bool {
    ui.input(|i| i.modifiers.shift || i.modifiers.command)
}

impl MocoTab {
    /// Whether more than one key is selected.
    pub(super) fn several(&self) -> bool {
        self.picked.len() > 1
    }

    /// Every key selected.
    pub(super) fn chosen(&self) -> BTreeSet<KeyId> {
        if self.several() {
            return self.picked.clone();
        }
        self.axis.zip(self.key).into_iter().collect()
    }

    /// The selected keys as `moco` has them, in axis and frame order.
    pub(super) fn chosen_keys(&self, moco: &ShotMoco) -> Vec<Placed> {
        let keys = self.chosen().into_iter();
        keys.filter_map(|(axis, frame)| moco.key(axis, frame).map(|key| (axis, *key)))
            .collect()
    }

    /// Selects `keys`, the details showing `active`, or else the key they
    /// show already, or the first, whichever is one of them.
    pub(super) fn pick(&mut self, keys: BTreeSet<KeyId>, active: Option<KeyId>) {
        let shown = active
            .filter(|key| keys.contains(key))
            .or_else(|| self.axis.zip(self.key).filter(|key| keys.contains(key)))
            .or_else(|| keys.first().copied());
        self.key = shown.map(|(_, frame)| frame);
        if let Some((axis, _)) = shown {
            self.axis = Some(axis);
        }
        self.picked = if keys.len() > 1 {
            keys
        } else {
            BTreeSet::new()
        };
    }

    /// Selects a key besides those selected, or deselects it when it is one
    /// of them (MC24).
    pub(super) fn toggle_key(&mut self, axis: u32, frame: u32) {
        let mut keys = self.chosen();
        if keys.remove(&(axis, frame)) {
            self.pick(keys, None);
        } else {
            keys.insert((axis, frame));
            self.pick(keys, Some((axis, frame)));
        }
    }

    pub(super) fn deselect_keys(&mut self) {
        self.key = None;
        self.picked.clear();
    }

    pub(super) fn pick_axis_keys(&mut self, axis: u32, moco: &ShotMoco) {
        let keys = moco.keys(axis).iter().map(|key| (axis, key.frame));
        self.pick(keys.collect(), None);
    }

    pub(super) fn pick_all(&mut self, moco: &ShotMoco) {
        self.pick(ids(&keys_from(moco, 0)), None);
    }

    /// Lets go of keys that have gone, and of several selected once another
    /// key or axis was selected in their place.
    pub(super) fn settle_picked(&mut self, moco: &ShotMoco) {
        if self.drag.is_some() {
            return;
        }
        if let (Some(axis), Some(frame)) = (self.axis, self.key)
            && moco.key(axis, frame).is_none()
        {
            self.key = None;
        }
        self.picked
            .retain(|&(axis, frame)| moco.key(axis, frame).is_some());
        let shown = self.axis.zip(self.key);
        if !self.several() || shown.is_none_or(|key| !self.picked.contains(&key)) {
            self.picked.clear();
        }
    }

    /// Whether keys are being dragged or changed, or a box selects them.
    pub(super) fn gesturing(&self) -> bool {
        self.drag.is_some()
            || self.lane_drag.is_some()
            || self.marquee.is_some()
            || self.held.is_some()
            || self.moving.is_some()
    }

    /// Drops what is being changed in the details or on the curve.
    pub(super) fn drop_held(&mut self) {
        self.held = None;
        self.moving = None;
    }

    /// Holds several keys as changed in the details until they are let go,
    /// keeping them selected, and the playhead with the key the details show
    /// when it is on it.
    fn hold_keys(&mut self, moving: Moving) {
        let before = self.moving.as_ref().map_or(&moving.from, |held| &held.to);
        let shown = self.axis.zip(self.key);
        let at = before
            .iter()
            .position(|(axis, key)| shown == Some((*axis, key.frame)));
        let to = at.and_then(|at| moving.to.get(at));
        let to = to.map(|(axis, key)| (*axis, key.frame));
        if let (Some((_, from)), Some((_, to))) = (shown, to)
            && from == self.playhead_frame()
            && from != to
        {
            self.timeline.go_to(to as usize - 1);
        }
        self.pick(ids(&moving.to), to);
        self.stepping = false;
        self.held = None;
        self.moving = Some(moving);
    }

    /// The selected keys as they are saved, while they are changed too.
    fn base_keys(&self, moco: &ShotMoco) -> Vec<Placed> {
        match &self.moving {
            Some(moving) => moving.from.clone(),
            None => self.chosen_keys(moco),
        }
    }

    /// Changes the way on from every selected key at once (MC25).
    pub(super) fn selection_curve(&mut self, ui: &mut egui::Ui, moco: &ShotMoco) {
        let keys = self.chosen_keys(moco);
        let shown = self.axis.zip(self.key);
        let template = keys
            .iter()
            .find(|(axis, key)| shown == Some((*axis, key.frame)))
            .or(keys.first());
        let Some(&(_, template)) = template else {
            return;
        };
        let target = curves::Target::Selection {
            count: keys.len(),
            fade: template.fade,
            mixed: keys.iter().any(|(_, key)| key.fade != template.fade),
        };
        let edit = self.curves.panel(ui, target, &mut self.timeline).edit;
        // The keys of a recording stay as they are.
        if let Some(edit) = edit.filter(|_| !self.previewing()) {
            let to: Vec<Placed> = keys
                .iter()
                .map(|&(axis, key)| {
                    let fade = edit.apply(key.fade);
                    (axis, MocoKey { fade, ..key })
                })
                .collect();
            if to != keys {
                let from = self.base_keys(moco);
                self.hold_keys(Moving { from, to });
            }
        }
    }

    /// Moves the selected keys `steps` frames later, or earlier, passing over
    /// the other keys of their axes as a drag does (MC4, MC25).
    pub(super) fn move_keys(&mut self, steps: i64, moco: &ShotMoco, changes: &mut Vec<Change>) {
        let keys = self.chosen_keys(moco);
        let Some((first, last)) = ends(&keys) else {
            return;
        };
        if self.gesturing() {
            return;
        }
        // How far each can go with every key still on a frame there is.
        let room = i64::from(*FRAMES.start()) - i64::from(first)
            ..=i64::from(*FRAMES.end()) - i64::from(last);
        let (mut by, mut moved) = (0, None);
        for _ in 0..steps.abs() {
            let mut to = by + steps.signum();
            while room.contains(&to) {
                if let Some(moving) = Moving::shifted(moco, &keys, to) {
                    (by, moved) = (to, Some(moving));
                    break;
                }
                to += steps.signum();
            }
        }
        let Some(moving) = moved else {
            return;
        };
        let along = |frame: u32| u32::try_from(i64::from(frame) + by).unwrap_or(frame);
        // The playhead goes with a key alone, as in a drag.
        if let Some(frame) = self.key
            && (!self.several() || frame == self.playhead_frame())
            && self.timeline.playing.is_none()
        {
            self.timeline.go_to(along(frame) as usize - 1);
        }
        let shown = self.axis.zip(self.key.map(along));
        self.pick(ids(&moving.to), shown);
        self.nudging = true;
        changes.extend(moving.change());
    }

    /// Moves the positions of several selected keys by one step, unless that
    /// takes one past the end of its axis's range (MC25).
    pub(super) fn step_keys(
        &mut self,
        by: f32,
        axes: &[Axis],
        moco: &ShotMoco,
        changes: &mut Vec<Change>,
    ) {
        if self.gesturing() {
            return;
        }
        let from = self.chosen_keys(moco);
        let to: Option<Vec<Placed>> = from
            .iter()
            .map(|&(id, key)| {
                let value = key.value + by;
                let axis = axes.iter().find(|axis| axis.id == id)?;
                (axis.clamp(value) == value).then_some((id, MocoKey { value, ..key }))
            })
            .collect();
        if let Some(to) = to {
            self.nudging = true;
            changes.extend(Moving { from, to }.change());
        }
    }

    /// Takes away the selected keys.
    pub(super) fn remove_chosen(&self, changes: &mut Vec<Change>) {
        if self.several() {
            changes.push(Change::Keys {
                remove: self.chosen().into_iter().collect(),
                put: Vec::new(),
            });
        } else if let (Some(axis), Some(frame)) = (self.axis, self.key) {
            changes.push(Change::Remove { axis, frame });
        }
    }

    /// Carries out copying, cutting, and pasting keys (MC26). A recording's
    /// keys are only copied.
    pub(super) fn clipboard(
        &mut self,
        ctx: &egui::Context,
        axes: &[Axis],
        moco: &ShotMoco,
        rig: &Rig,
        changes: &mut Vec<Change>,
        errors: &mut Vec<String>,
    ) {
        for clip in std::mem::take(&mut self.clips) {
            if self.gesturing() {
                continue;
            }
            match clip {
                Clip::Copy | Clip::Cut => {
                    let keys = self.chosen_keys(moco);
                    if keys.is_empty() {
                        continue;
                    }
                    let text = Copied::of(&keys, axes).to_text();
                    ctx.copy_text(text.clone());
                    self.copied = Some(text);
                    if clip == Clip::Cut && !self.previewing() {
                        self.remove_chosen(changes);
                    }
                }
                Clip::Paste(text) => {
                    if !self.previewing() {
                        self.paste(&text, axes, rig, changes, errors);
                    }
                }
            }
        }
    }

    /// Pastes keys copied as text at the playhead, as far as their axes go,
    /// in place of any on their frames, and selects them (MC26).
    pub(super) fn paste(
        &mut self,
        text: &str,
        axes: &[Axis],
        rig: &Rig,
        changes: &mut Vec<Change>,
        errors: &mut Vec<String>,
    ) {
        let Some(copied) = Copied::from_text(text) else {
            return;
        };
        let (onto, missing) = copied.onto(axes, self.target_axis(axes));
        if !missing.is_empty() {
            errors.push(t!("error-moco-paste", names = missing.join(", ")));
        }
        let offset = self.playhead_frame() - 1;
        let mut put = Vec::new();
        for (from, axis) in onto {
            for key in copied.keys.keys(from) {
                let frame = key.frame.saturating_add(offset);
                if FRAMES.contains(&frame) {
                    let value = reach::keyable(axis, rig, key.value);
                    put.push((
                        axis.id,
                        MocoKey {
                            frame,
                            value,
                            ..*key
                        },
                    ));
                }
            }
        }
        if put.is_empty() {
            return;
        }
        let keys = ids(&put);
        let shown = keys.iter().find(|(axis, _)| self.axis == Some(*axis));
        let shown = shown.or(keys.first()).copied();
        self.pick(keys, shown);
        changes.push(Change::Keys {
            remove: Vec::new(),
            put,
        });
    }

    /// Starts a box from a drag on a lane, away from its keys and the curve
    /// being shaped (MC24).
    pub(super) fn start_marquee(&mut self, ui: &egui::Ui, lane: &egui::Response) {
        if !self.curves.dragging()
            && lane.drag_started_by(egui::PointerButton::Primary)
            && let Some(origin) = ui.input(|i| i.pointer.press_origin())
        {
            self.marquee = Some(Marquee {
                origin,
                before: if adding(ui) {
                    self.chosen()
                } else {
                    BTreeSet::new()
                },
                prior: (self.picked.clone(), self.axis, self.key),
            });
        }
    }

    /// Gives a box up, with the selection as it was before it. Returns
    /// whether there was one.
    pub(super) fn cancel_marquee(&mut self) -> bool {
        let Some(marquee) = self.marquee.take() else {
            return false;
        };
        (self.picked, self.axis, self.key) = marquee.prior;
        true
    }

    /// Follows the pointer with the box dragged across the lanes, selecting
    /// the keys in it, where `marks` says they are.
    pub(super) fn drag_marquee(&mut self, ui: &egui::Ui, marks: &[(KeyId, Pos2)]) {
        let Some(marquee) = &self.marquee else {
            return;
        };
        let Some(pointer) = ui.ctx().pointer_latest_pos() else {
            return;
        };
        let rect = Rect::from_two_pos(marquee.origin, pointer);
        let mut keys = marquee.before.clone();
        let boxed = marks.iter().filter(|(_, at)| rect.contains(*at));
        keys.extend(boxed.map(|(key, _)| *key));
        let painter = ui.painter();
        painter.rect_filled(rect, 0.0, theme::brick().gamma_multiply(0.1));
        painter.rect_stroke(
            rect,
            0.0,
            Stroke::new(1.0, theme::brick_hover()),
            egui::StrokeKind::Inside,
        );
        self.pick(keys, None);
        if ui.input(|i| !i.pointer.primary_down()) {
            self.marquee = None;
        }
    }

    /// Copy, Cut, and Reverse Move, for a key's menu, and removing the
    /// selected keys and selecting every key of the axis (MC24-MC26).
    pub(super) fn key_menu(
        &mut self,
        ui: &mut egui::Ui,
        axis: u32,
        moco: &ShotMoco,
        changes: &mut Vec<Change>,
    ) {
        for (label, clip) in [(t!("copy"), Clip::Copy), (t!("cut"), Clip::Cut)] {
            if ui.button(label).clicked() {
                self.clips.push(clip);
                ui.ctx().request_repaint();
                ui.close();
            }
        }
        let remove = if self.several() {
            t!("lighting-remove-keys")
        } else {
            t!("remove-key")
        };
        if ui.button(remove).clicked() {
            self.remove_chosen(changes);
            ui.close();
        }
        ui.separator();
        self.reverse_button(ui, moco, changes);
        self.axis_keys_button(ui, axis, moco);
    }

    fn axis_keys_button(&mut self, ui: &mut egui::Ui, axis: u32, moco: &ShotMoco) {
        let button = egui::Button::new(t!("moco-select-axis-keys"));
        let keyed = !moco.keys(axis).is_empty();
        if ui.add_enabled(keyed, button).clicked() {
            self.pick_axis_keys(axis, moco);
            ui.close();
        }
    }

    fn reverse_button(&mut self, ui: &mut egui::Ui, moco: &ShotMoco, changes: &mut Vec<Change>) {
        let reversed = Moving::reversed(moco, &self.base_keys(moco));
        let button = egui::Button::new(t!("moco-reverse"));
        if ui
            .add_enabled(reversed.is_some(), button)
            .on_hover_text(t!("moco-reverse-hint"))
            .on_disabled_hover_text(t!("moco-reverse-disabled"))
            .clicked()
            && let Some(moving) = reversed
        {
            // The details keep the key at the playhead, if one lands there.
            let at = self.axis.map(|axis| (axis, self.playhead_frame()));
            self.pick(ids(&moving.to), at);
            changes.extend(moving.change());
            ui.close();
        }
    }

    /// A lane's menu, on the frame clicked: adding a key, pasting the keys
    /// last copied, selecting every key of its axis, and putting in or taking
    /// out frames on every axis (MC24, MC26, MC27).
    pub(super) fn lane_menu(
        &mut self,
        ui: &mut egui::Ui,
        axis: &Axis,
        moco: &ShotMoco,
        movers: Movers<'_>,
        changes: &mut Vec<Change>,
    ) {
        let frame = self.playhead_frame();
        let add = egui::Button::new(t!("lighting-add-key-here", frame = frame));
        let keyed = moco.key(axis.id, frame).is_some();
        if ui.add_enabled(!keyed, add).clicked() {
            changes.push(self.new_key(axis, moco, movers));
            ui.close();
        }
        let paste = egui::Button::new(t!("lighting-paste-keys"));
        if ui
            .add_enabled(self.copied.is_some(), paste)
            .on_hover_text(t!("lighting-paste-keys-hint"))
            .clicked()
            && let Some(text) = self.copied.clone()
        {
            // One axis's keys go onto the lane clicked.
            self.axis = Some(axis.id);
            self.deselect_keys();
            self.clips.push(Clip::Paste(text));
            ui.ctx().request_repaint();
            ui.close();
        }
        self.axis_keys_button(ui, axis.id, moco);
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(dim(t!("moco-room")));
            let field = egui::DragValue::new(&mut self.room)
                .range(1..=MOST_ROOM)
                .speed(0.1);
            ui.add(field).on_hover_text(t!("moco-room-hint"));
            let count = self.room;
            for (label, hint, change) in [
                (
                    t!("moco-room-insert"),
                    t!("moco-room-insert-hint", frame = frame, count = count),
                    room_made(moco, frame, count),
                ),
                (
                    t!("moco-room-remove"),
                    t!("moco-room-remove-hint", frame = frame, count = count),
                    room_closed(moco, frame, count),
                ),
            ] {
                if ui
                    .add_enabled(change.is_some(), egui::Button::new(label))
                    .on_hover_text(hint)
                    .on_disabled_hover_text(t!("moco-room-disabled", frame = frame))
                    .clicked()
                {
                    changes.extend(change);
                    self.deselect_keys();
                    ui.close();
                }
            }
        });
    }

    /// Several selected keys: how many, the frames they run over, which moves
    /// or stretches them, and reversing, copying, and removing them (MC25,
    /// MC26).
    pub(super) fn keys_details(
        &mut self,
        ui: &mut egui::Ui,
        moco: &ShotMoco,
        changes: &mut Vec<Change>,
    ) {
        let keys = self.chosen_keys(moco);
        let Some((first, last)) = ends(&keys) else {
            return;
        };
        let axes: BTreeSet<u32> = keys.iter().map(|(axis, _)| *axis).collect();
        ui.horizontal(|ui| {
            ui.set_min_height(BUTTON_HEIGHT);
            ui.label(section_title(&t!(
                "moco-keys-section",
                count = keys.len(),
                axes = axes.len()
            )));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let remove = t!("lighting-remove-keys");
                let hint = keymap::hint(
                    ui.ctx(),
                    Command::MocoRemove,
                    t!("shortcut-lighting-remove"),
                );
                if ui
                    .add(ToolButton::icon(Icon::Trash, remove.clone()))
                    .on_hover_text(format!("{remove}\n{hint}"))
                    .clicked()
                {
                    self.remove_chosen(changes);
                }
            });
        });
        ui.add_space(4.0);
        details_card(ui, |ui| {
            let (mut start, mut end) = (first, last);
            ui.horizontal(|ui| {
                ui.set_min_height(BUTTON_HEIGHT);
                ui.label(t!("moco-keys-frames"));
                let field = |ui: &mut egui::Ui, frame: &mut u32, least: u32, hint: String| {
                    let field = egui::DragValue::new(frame)
                        .range(least..=*FRAMES.end())
                        .speed(0.2);
                    ui.add_sized([64.0, BUTTON_HEIGHT], field)
                        .on_hover_text(hint)
                        .changed()
                };
                let moved = field(ui, &mut start, 1, t!("moco-keys-first-hint"));
                ui.label(dim("–"));
                let stretched = ui
                    .add_enabled_ui(first != last, |ui| {
                        field(ui, &mut end, first + 1, t!("moco-keys-last-hint"))
                    })
                    .inner;
                // The first takes the last along, and the last goes alone. From
                // the keys as saved, so spreading them never adds up.
                let moving = if moved {
                    let end = u32::try_from(i64::from(last) + i64::from(start) - i64::from(first));
                    end.ok().map(|end| (start, end))
                } else {
                    stretched.then_some((first, end))
                };
                let moving = moving.and_then(|(start, end)| {
                    Moving::fitted(moco, &self.base_keys(moco), start, end)
                });
                if let Some(moving) = moving {
                    self.hold_keys(moving);
                }
            });
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                self.reverse_button(ui, moco, changes);
                if ui.button(t!("copy")).clicked() {
                    self.clips.push(Clip::Copy);
                    ui.ctx().request_repaint();
                }
            });
            ui.add_space(6.0);
            ui.add(egui::Label::new(dim(t!("moco-keys-hint")).size(12.0)).wrap());
        });
    }

    /// Takes a click on a lane away from its keys: it selects the axis and
    /// moves the playhead there, keeping the keys selected with Shift or Ctrl
    /// held. A right click opens the lane's menu on the frame (MC3, MC24).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn lane_clicked(
        &mut self,
        ui: &egui::Ui,
        lane: &egui::Response,
        axis: &Axis,
        moco: &ShotMoco,
        movers: Movers<'_>,
        left: f32,
        changes: &mut Vec<Change>,
    ) {
        let menu = lane.secondary_clicked();
        if (lane.clicked() || menu)
            && let Some(pointer) = lane.interact_pointer_pos()
        {
            self.timeline.playing = None;
            self.timeline.playhead = self
                .timeline
                .index_at(pointer.x, left)
                .min(*FRAMES.end() as usize - 1);
            let keep = self.several() && (menu || adding(ui));
            if !keep {
                self.axis = Some(axis.id);
                self.deselect_keys();
                self.follow_frame(moco);
            }
            if lane.double_clicked() {
                changes.push(self.new_key(axis, moco, movers));
            }
        }
        // It stays open while the number of frames is typed.
        egui::Popup::context_menu(lane)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| self.lane_menu(ui, axis, moco, movers, changes));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(frame: u32, value: f32, fade: Fade) -> MocoKey {
        MocoKey { frame, value, fade }
    }

    fn axis(id: u32, name: &str, kind: AxisKind) -> Axis {
        Axis {
            id,
            ..Axis::new(kind, name.into())
        }
    }

    /// Two focus-like axes keyed on frames 1, 5, and 11, and 5.
    fn moco() -> ShotMoco {
        let mut moco = ShotMoco::default();
        moco.set_key(1, key(1, 10.0, Fade::Linear));
        moco.set_key(1, key(5, 50.0, Fade::SlowIn));
        moco.set_key(1, key(11, 90.0, Fade::Hold));
        moco.set_key(2, key(5, 95.0, Fade::Smooth));
        moco
    }

    fn all(moco: &ShotMoco) -> Vec<Placed> {
        keys_from(moco, 0)
    }

    fn frames(keys: &[Placed]) -> Vec<KeyId> {
        keys.iter().map(|(axis, key)| (*axis, key.frame)).collect()
    }

    fn after(moco: &ShotMoco, moving: &Moving) -> ShotMoco {
        let mut moco = moco.clone();
        moving.show(&mut moco);
        moco
    }

    #[test]
    fn keys_move_together_and_never_onto_another() {
        let moco = moco();
        let two = &all(&moco)[..2];
        assert_eq!(
            frames(&Moving::shifted(&moco, two, 4).unwrap().to),
            [(1, 5), (1, 9)]
        );
        assert!(Moving::shifted(&moco, two, 6).is_none(), "onto frame 11");
        assert!(Moving::shifted(&moco, two, -1).is_none(), "off the start");
    }

    #[test]
    fn keys_are_stretched_and_squeezed_over_their_frames() {
        let moco = moco();
        let keys = all(&moco);
        let to = |start, end| Moving::fitted(&moco, &keys, start, end).map(|m| frames(&m.to));
        assert_eq!(to(1, 21).unwrap(), [(1, 1), (1, 9), (1, 21), (2, 9)]);
        assert_eq!(to(4, 14).unwrap(), [(1, 4), (1, 8), (1, 14), (2, 8)]);
        // Three keys of an axis need three frames.
        assert!(to(1, 3).is_some());
        assert!(to(1, 2).is_none());
        assert!(to(3, 3).is_none());
    }

    #[test]
    fn a_move_reversed_runs_the_other_way_at_every_frame() {
        let mut moco = moco();
        moco.set_key(1, key(11, 90.0, Fade::Linear));
        let keys = all(&moco);
        let back = after(&moco, &Moving::reversed(&moco, &keys).unwrap());
        for axis in [1, 2] {
            for frame in 1..=11 {
                let (was, is) = (moco.value(axis, 12 - frame), back.value(axis, frame));
                assert!((was.unwrap() - is.unwrap()).abs() < 0.1, "{axis} {frame}");
            }
        }
        // The way on from its last key is no part of the move.
        assert_eq!(back.key(1, 11).unwrap().fade, Fade::Linear);
        let again = Moving::reversed(&back, &all(&back)).unwrap();
        assert_eq!(after(&back, &again), moco);
        assert!(Moving::reversed(&moco, &keys[..1]).is_none());
    }

    #[test]
    fn keys_lifted_keep_the_shape_of_the_move() {
        let moco = moco();
        let axes = [
            axis(1, "Focus", AxisKind::Focus),
            axis(2, "Other", AxisKind::Focus),
        ];
        let still = Moving::shifted(&moco, &all(&moco), 0).unwrap();
        let values = |lift| -> Vec<f32> {
            let moving = still.clone().lifted(&axes, lift);
            moving.to.iter().map(|(_, key)| key.value).collect()
        };
        assert_eq!(values(-0.05), [5.0, 45.0, 85.0, 90.0]);
        // The highest is at the end of its range after 5%.
        assert_eq!(values(0.5), [15.0, 55.0, 95.0, 100.0]);
        assert_eq!(values(0.0), [10.0, 50.0, 90.0, 95.0]);
    }

    #[test]
    fn frames_are_put_in_and_taken_out_on_every_axis() {
        let moco = moco();
        let run = |change: Option<Change>| {
            let Some(Change::Keys { remove, put }) = change else {
                panic!("nothing changed");
            };
            let mut moco = moco.clone();
            for (axis, frame) in remove {
                moco.remove_key(axis, frame);
            }
            for (axis, key) in put {
                moco.set_key(axis, key);
            }
            frames(&all(&moco))
        };
        assert_eq!(
            run(room_made(&moco, 5, 3)),
            [(1, 1), (1, 8), (1, 14), (2, 8)]
        );
        assert_eq!(
            run(room_closed(&moco, 2, 3)),
            [(1, 1), (1, 2), (1, 8), (2, 2)]
        );
        // Those on the frames taken out go with them.
        assert_eq!(run(room_closed(&moco, 4, 2)), [(1, 1), (1, 9)]);
        assert_eq!(room_made(&moco, 12, 3), None);
        assert_eq!(room_closed(&moco, 12, 3), None);
        assert_eq!(room_made(&moco, 5, 99_999), None);
    }

    #[test]
    fn keys_copied_go_onto_axes_of_the_same_name_and_kind() {
        let moco = moco();
        let here = [
            axis(1, "Pan", AxisKind::Motor),
            axis(2, "Tilt", AxisKind::Motor),
        ];
        let copied = Copied::of(&all(&moco), &here);
        assert_eq!(Copied::from_text(&copied.to_text()), Some(copied.clone()));
        assert_eq!(Copied::from_text("frame = 1"), None);
        // Another project numbers its axes otherwise.
        let there = [
            axis(1, "Tilt", AxisKind::Motor),
            axis(2, "Slide", AxisKind::Motor),
            axis(3, "Pan", AxisKind::Focus),
        ];
        let (onto, missing) = copied.onto(&there, Some(&there[1]));
        let onto: Vec<_> = onto.iter().map(|(from, axis)| (*from, axis.id)).collect();
        assert_eq!((onto, missing), (vec![(2, 1)], vec!["Pan".to_owned()]));
        // One axis's go onto the one selected, unless it is of another kind.
        let one = Copied::of(&all(&moco)[..3], &here);
        let onto = |selected| {
            one.onto(&there, Some(selected))
                .0
                .first()
                .map(|(_, a)| a.id)
        };
        assert_eq!(onto(&there[1]), Some(2));
        assert_eq!(onto(&there[2]), None);
    }

    #[test]
    fn keys_are_added_to_the_selection_and_taken_out() {
        let mut tab = MocoTab::default();
        tab.select(1, 5);
        assert_eq!(tab.chosen(), [(1, 5)].into());
        tab.toggle_key(2, 5);
        assert_eq!((tab.axis, tab.key, tab.picked.len()), (Some(2), Some(5), 2));
        tab.toggle_key(2, 5);
        assert_eq!(tab.chosen(), [(1, 5)].into());
        assert!(!tab.several());
        tab.pick_all(&moco());
        assert_eq!((tab.axis, tab.key, tab.picked.len()), (Some(1), Some(5), 4));
        // The playhead passing leaves several selected.
        tab.seek(20, &moco());
        assert_eq!(tab.picked.len(), 4);
        // Selecting another axis lets go of them.
        tab.axis = Some(3);
        tab.settle_picked(&moco());
        assert!(!tab.several());
    }
}
