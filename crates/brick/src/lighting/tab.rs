//! The Lighting tab: the project's lights, each with a lane of keys on a
//! timeline of the active shot, a small live view to watch the set as the
//! lights change, playback through the keys at the project frame rate, and
//! undo for changes to the keys (W9, LT1-LT10). Keys are selected one or
//! many at a time, by clicking, with Shift or Ctrl held, or by dragging a
//! box around them, and moved, changed, copied, and pasted together
//! (LT13-LT15).

use std::collections::BTreeSet;
use std::ops::RangeInclusive;
use std::time::Instant;

use eframe::egui::{
    self, Align, Align2, Color32, FontId, Layout, Pos2, Rect, RichText, Sense, Shape, Stroke,
    TextStyle, Vec2,
};

use crate::animation::{
    BAR_GROUP_GAP, BAR_MARGIN, READOUT_SIZE, TRANSPORT_HEIGHT, readout, transport_frame, until_next,
};
use crate::audio_tab::{flag, labeled_seconds, numbered_frames, preview_size};
use crate::camera::{Cameras, Connection};
use crate::cinematography::fit;
use crate::controls::{BUTTON_HEIGHT, Icon, ToolButton};
use crate::direct::{dim, panel_frame};
use crate::keymap::{self, Command, Group};
use crate::project::{
    Abilities, Color, Fade, Key, Light, Look, MAX_INTENSITY, Output, Project, ShotId, ShotKey,
    ShotLighting,
};
use crate::theme;

use super::dialog::{DialogAction, LightDialog};
use super::home_assistant::HomeAssistantSettings;
use super::look::{
    FIELD_GAP, VALUE_HEIGHT, VALUE_WIDTH, color32, fade_editor, fade_label, format_intensity,
    glow_swatch, hue_of, look_fields, look_summary, paint_swatch,
};

/// Height of the ruler over the lanes, as the Audio tab's.
const RULER_HEIGHT: f32 = 34.0;

/// The heights a light's lane can take, room for its header's name and
/// look at the least (LT8).
pub const LANE_HEIGHTS: RangeInclusive<u16> = 48..=200;

/// Height of the edge at the bottom of a light's header that is dragged to
/// resize the lanes (LT8).
const RESIZE_EDGE: f32 = 6.0;

/// Space between lanes.
const LANE_GAP: f32 = 6.0;

/// Space above and below the band of a light's lane.
const LANE_PADDING: f32 = 9.0;

/// Width of the column at the left of the timeline, with each light's name
/// and look at the playhead, pinned as the lanes scroll across.
const HEADER_WIDTH: f32 = 196.0;

/// The points a frame can take on the timeline, and the default.
const ZOOMS: RangeInclusive<f32> = 2.0..=48.0;
const DEFAULT_ZOOM: f32 = 12.0;

/// The widths the details at the right can take (LT8).
pub const DETAILS_WIDTHS: RangeInclusive<u16> = 300..=720;

/// The most of the details' height the live view takes.
const PREVIEW_SHARE: f32 = 0.42;

/// Half the side of a key's mark on its lane.
const KEY_SIZE: f32 = 6.0;

/// The frames a key can be on.
const FRAMES: RangeInclusive<u32> = 1..=99_999;

/// Room kept between the playhead and the edge of the view when a key moves
/// it out of sight.
const REVEAL_MARGIN: f32 = 48.0;

/// While playing, once the playhead passes this part of the view's width,
/// the view turns a page to put it at [`FOLLOW_START`].
const FOLLOW_EDGE: f32 = 0.85;
const FOLLOW_START: f32 = 0.1;

/// Width of the play button, wider than the other transport buttons.
const PLAY_WIDTH: f32 = 40.0;

/// The first line of keys copied as text, so only keys are pasted (LT15).
const CLIPBOARD_HEADER: &str = "# Brick lighting keys";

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
}

impl Default for Remembered {
    fn default() -> Self {
        Self {
            details_width: 340,
            lane_height: 64,
            follow: true,
            presets_shown: true,
        }
    }
}

/// A light's key, by the light's id and the key's frame.
type KeyId = (u32, u32);

/// The selected keys dragged along their lanes to other frames, and up or
/// down to other intensities, together (LT7, LT14).
#[derive(Debug, Clone, PartialEq)]
struct Drag {
    /// The key the drag started on.
    grabbed: KeyId,
    /// Where the pointer was when the drag started.
    origin: Pos2,
    /// The keys dragged, as saved.
    keys: Vec<(u32, Key)>,
    /// The keys where they are dragged to, in the same order.
    moved: Vec<(u32, Key)>,
    /// How many frames they are moved by.
    by: i64,
    /// How much intensity they are given or taken.
    lift: f32,
}

/// A box dragged across the lanes, selecting the keys in it (LT13).
#[derive(Debug, Clone, PartialEq)]
struct Marquee {
    /// Where the pointer was when the drag started.
    origin: Pos2,
    /// The keys selected before, kept when Shift or Ctrl was held.
    before: BTreeSet<KeyId>,
}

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

/// Which of a selected key's two fades its details show: the one from the
/// key before into it, or the one from it to the key after (LT7).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Side {
    In,
    #[default]
    Out,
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

/// The side of a key whose fade shows: the one picked, or the other where
/// the key has only that one.
fn shown_side(picked: Side, into: bool, out: bool) -> Side {
    match picked {
        Side::In if !into && out => Side::Out,
        Side::Out if !out && into => Side::In,
        side => side,
    }
}

/// A clipboard command, from Ctrl+C, Ctrl+X, and Ctrl+V (Cmd on macOS),
/// which the system sends as such rather than as keys (LT15).
#[derive(Debug, Clone, PartialEq)]
enum Clip {
    Copy,
    Cut,
    Paste(String),
}

/// What the tab changes in the project, carried out after drawing.
enum Change {
    /// Puts a light's key in place, moving it from `from` when it was
    /// elsewhere, and selects it.
    Key {
        light: u32,
        from: Option<u32>,
        key: Key,
    },
    /// Takes keys away, then puts keys in place, any already on their
    /// frames replaced, as one change.
    Keys {
        remove: Vec<KeyId>,
        put: Vec<(u32, Key)>,
    },
    AddLight(Light),
    SetLight(Light),
    RemoveLight(u32),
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
}

impl History {
    fn record(&mut self, edit: Edit) {
        self.undo.push(edit);
        self.redo.clear();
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

/// What a lane gives back once drawn: where its keys are, for a box to
/// select them, and the key a drag started on, with where.
#[derive(Default)]
struct LaneOutput {
    marks: Vec<(KeyId, Pos2)>,
    grabbed: Option<(KeyId, Pos2)>,
}

pub struct LightingTab {
    /// The shot everything below belongs to.
    shot: Option<ShotKey>,
    /// The timeline position, from 0, the playhead is on.
    playhead: usize,
    /// The position playback started from and when (LT9).
    playing: Option<(usize, Instant)>,
    /// How many frames playback runs for.
    play_frames: usize,
    /// The light selected, by id, whose details show.
    selected: Option<u32>,
    /// The selected light's key whose details show, by its frame. Always
    /// one of [`Self::picked`].
    key: Option<u32>,
    /// Every key selected, of any light (LT13).
    picked: BTreeSet<KeyId>,
    /// Points a frame takes on the timeline.
    zoom: f32,
    /// The height of the lanes, as remembered or being dragged to.
    lane_height: f32,
    /// The height the lanes are being dragged to, until let go (LT8).
    resizing: Option<f32>,
    drag: Option<Drag>,
    marquee: Option<Marquee>,
    held: Vec<Held>,
    /// The keys last copied in the tab, for Paste in a lane's menu (LT15).
    copied: Option<String>,
    /// Clipboard commands not carried out yet.
    clips: Vec<Clip>,
    /// How far the timeline is scrolled across, and how wide its view is,
    /// as last drawn.
    scroll: f32,
    view: f32,
    /// Where to scroll the timeline across to when it is next drawn.
    scroll_to: Option<f32>,
    /// Whether to bring the playhead into view when the timeline is next
    /// drawn.
    reveal: bool,
    commands: Vec<Command>,
    history: History,
    /// The shot's keys as the tab last left them, to notice what changed
    /// without it, such as a light removed with its keys (LT10).
    known: Option<ShotLighting>,
    /// The keys as shown, with keys being dragged or changed, which the
    /// lights follow (LT8).
    shown: Option<ShotLighting>,
    /// Whether the lights follow the playhead (LT8).
    follow: bool,
    /// The dialog adding or changing a light (LT2).
    dialog: Option<LightDialog>,
    /// A light waiting for its removal to be confirmed (LT2).
    removing: Option<u32>,
    /// Whether the stops, whites, and gels are left out of the key's card.
    presets_hidden: bool,
    /// Which of the selected key's fades shows (LT7).
    side: Side,
}

impl Default for LightingTab {
    fn default() -> Self {
        Self {
            shot: None,
            playhead: 0,
            playing: None,
            play_frames: 0,
            selected: None,
            key: None,
            picked: BTreeSet::new(),
            zoom: DEFAULT_ZOOM,
            lane_height: f32::from(Remembered::default().lane_height),
            resizing: None,
            drag: None,
            marquee: None,
            held: Vec::new(),
            copied: None,
            clips: Vec::new(),
            scroll: 0.0,
            view: 0.0,
            scroll_to: None,
            reveal: false,
            commands: Vec::new(),
            history: History::default(),
            known: None,
            shown: None,
            follow: Remembered::default().follow,
            dialog: None,
            removing: None,
            presets_hidden: !Remembered::default().presets_shown,
            side: Side::default(),
        }
    }
}

/// `lighting` with a light's key put in place, moved from `from` when it
/// was elsewhere, unless another of its keys is where it goes. Returns
/// whether it was put.
fn put_key(lighting: &mut ShotLighting, light: u32, from: Option<u32>, key: Key) -> bool {
    if let Some(from) = from.filter(|from| *from != key.frame) {
        if lighting.key(light, key.frame).is_some() {
            return false;
        }
        lighting.remove_key(light, from);
    }
    lighting.set_key(light, key);
    true
}

/// `keys` moved `by` frames and given `lift` more intensity, each light's
/// on and off where `dims` says it does not dim, or `None` where one would
/// leave the frames a key can be on or land on a key of its light not
/// moving with them (LT14).
fn shifted(
    lighting: &ShotLighting,
    keys: &[(u32, Key)],
    by: i64,
    lift: f32,
    dims: impl Fn(u32) -> bool,
) -> Option<Vec<(u32, Key)>> {
    let moving: BTreeSet<KeyId> = keys.iter().map(|(l, k)| (*l, k.frame)).collect();
    keys.iter()
        .map(|&(light, key)| {
            let frame = u32::try_from(i64::from(key.frame) + by)
                .ok()
                .filter(|frame| FRAMES.contains(frame))?;
            if !moving.contains(&(light, frame)) && lighting.key(light, frame).is_some() {
                return None;
            }
            let mut look = key.look;
            if lift != 0.0 {
                look.intensity = (look.intensity + lift).clamp(0.0, MAX_INTENSITY).round();
                if !dims(light) {
                    look.intensity = if look.intensity >= MAX_INTENSITY / 2.0 {
                        MAX_INTENSITY
                    } else {
                        0.0
                    };
                }
            }
            Some((light, Key { frame, look, ..key }))
        })
        .collect()
}

/// `keys` as text for the clipboard: a TOML table of tracks as
/// `lighting.conf` has them, their frames counted from the first key on
/// frame 1, under a line saying they are lighting keys (LT15).
fn keys_to_text(keys: &[(u32, Key)]) -> String {
    let first = keys.iter().map(|(_, k)| k.frame).min().unwrap_or(1);
    let mut clip = ShotLighting::default();
    for (light, key) in keys {
        clip.set_key(
            *light,
            Key {
                frame: key.frame - first + 1,
                ..*key
            },
        );
    }
    format!(
        "{CLIPBOARD_HEADER}\n{}",
        toml::to_string(&clip).unwrap_or_default()
    )
}

/// The keys in text copied by [`keys_to_text`], if it is that (LT15).
fn keys_from_text(text: &str) -> Option<ShotLighting> {
    let body = text.trim_start().strip_prefix(CLIPBOARD_HEADER)?;
    let mut clip: ShotLighting = toml::from_str(body).ok()?;
    clip.tidy();
    (!clip.is_empty()).then_some(clip)
}

/// What every light of `lights` can show between them: dimming or a color
/// where any can, and every color temperature any takes.
fn combined(lights: impl Iterator<Item = Abilities>) -> Abilities {
    lights.fold(
        Abilities {
            dims: false,
            color: false,
            kelvin: None,
        },
        |all, one| Abilities {
            dims: all.dims || one.dims,
            color: all.color || one.color,
            kelvin: match (all.kelvin, one.kelvin) {
                (Some([a, b]), Some([c, d])) => Some([a.min(c), b.max(d)]),
                (a, b) => a.or(b),
            },
        },
    )
}

impl LightingTab {
    /// Reads the tab's keyboard shortcuts, as the Audio tab does (K1, LT7,
    /// LT9), and the clipboard's (LT15). Stepping and moving keys repeat
    /// while their key is held.
    pub fn read_keys(&mut self, ctx: &egui::Context) {
        if ctx.text_edit_focused() || egui::Popup::is_any_open(ctx) || self.dialog.is_some() {
            return;
        }
        let keymap = keymap::current(ctx);
        let (found, clips) = ctx.input_mut(|input| {
            let found = keymap.consume(input, |command, _| command.group() == Group::Lighting);
            let mut clips = Vec::new();
            input.events.retain(|event| {
                let clip = match event {
                    egui::Event::Copy => Clip::Copy,
                    egui::Event::Cut => Clip::Cut,
                    egui::Event::Paste(text) => Clip::Paste(text.clone()),
                    _ => return true,
                };
                clips.push(clip);
                false
            });
            (found, clips)
        });
        self.commands.extend(
            found
                .into_iter()
                .filter(|(command, repeat)| !repeat || command.repeats())
                .map(|(c, _)| c),
        );
        self.clips.extend(clips);
    }

    /// Stops playback, a drag, and a box, for example when another tab is
    /// shown.
    pub fn stop(&mut self) {
        self.playing = None;
        self.commands.clear();
        self.clips.clear();
        self.drag = None;
        self.marquee = None;
    }

    /// Whether a dialog of the tab is open, which takes the keyboard.
    pub fn dialog_open(&self) -> bool {
        self.dialog.is_some() || self.removing.is_some()
    }

    /// The frame, one based, and the keys the lights follow, while they
    /// follow the playhead (LT8).
    pub fn followed(&self) -> Option<(u32, &ShotLighting)> {
        if !self.follow {
            return None;
        }
        let frame = u32::try_from(self.playhead + 1).unwrap_or(u32::MAX);
        Some((frame, self.shown.as_ref()?))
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

    /// Deselects every key, leaving the light selected.
    fn deselect_keys(&mut self) {
        self.key = None;
        self.picked.clear();
    }

    /// Selects `picked`, the key whose details show kept where it is one
    /// of them, or else the first of them.
    fn select_keys(&mut self, picked: BTreeSet<KeyId>) {
        self.picked = picked;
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

    /// The frame, one based, the playhead is on.
    fn playhead_frame(&self) -> u32 {
        u32::try_from(self.playhead + 1).unwrap_or(1)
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

    /// The fade the details show and the timeline marks (LT7): with a key
    /// selected alone, the one into it or out of it as picked, or else the
    /// one the playhead is in on the selected light.
    fn shown_gap(&self, lighting: &ShotLighting) -> Option<Gap> {
        if self.picked.len() > 1 || self.drag.is_some() {
            return None;
        }
        let light = self.selected?;
        let Some(frame) = self.key else {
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
            .map(|gap| (gap.light, gap.from))
            .into_iter()
            .collect()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        project: &mut Project,
        cameras: &mut Cameras,
        server: &HomeAssistantSettings,
        errors: &mut Vec<String>,
        remembered: &mut Remembered,
    ) {
        self.follow = remembered.follow;
        let active = project
            .active()
            .map(|take| take.shot_id())
            .and_then(|id| Some((id, project.shot(id)?.key())));
        let Some((id, shot_key)) = active else {
            self.shot = None;
            self.shown = None;
            self.stop();
            ui.centered_and_justified(|ui| {
                ui.label(dim(t!("lighting-no-take")).size(16.0));
            });
            return;
        };
        if self.shot != Some(shot_key) {
            *self = Self {
                shot: Some(shot_key),
                zoom: self.zoom,
                follow: self.follow,
                dialog: self.dialog.take(),
                copied: self.copied.take(),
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
            remembered.lane_height = lane_height_of(height);
        }
        self.lane_height = self.resizing.unwrap_or(f32::from(remembered.lane_height));
        self.catch_up(project, id);
        // Undo and redo first, so the tab shows what they leave.
        let mut commands = std::mem::take(&mut self.commands);
        commands.retain(|command| match command {
            Command::LightingUndo => {
                self.step(project, id, false, errors);
                false
            }
            Command::LightingRedo => {
                self.step(project, id, true, errors);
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
        for command in commands {
            self.run(command, span);
            self.edit_selected(command, project, &lighting, &mut changes);
        }
        self.clipboard(ui.ctx(), project, &lighting, &mut changes);
        self.advance(ui.ctx(), fps);

        egui::Panel::top("lighting_toolbar")
            .frame(
                egui::Frame::new()
                    .fill(theme::background())
                    .inner_margin(egui::Margin::symmetric(14, 10)),
            )
            .show(ui, |ui| {
                self.toolbar(ui, project, server, &lighting, span, &mut changes)
            });
        egui::Panel::bottom("lighting_transport")
            .resizable(false)
            .show_separator_line(false)
            .exact_size(TRANSPORT_HEIGHT + 2.0 * f32::from(BAR_MARGIN))
            .frame(transport_frame())
            .show(ui, |ui| {
                self.transport_bar(ui, fps, span, &lighting, remembered)
            });
        // The details are as wide as their left edge is dragged, saved once
        // let go (LT8).
        let widths = f32::from(*DETAILS_WIDTHS.start())..=f32::from(*DETAILS_WIDTHS.end());
        let shown = egui::Panel::right("lighting_details")
            .resizable(true)
            .default_size(f32::from(remembered.details_width))
            .size_range(widths)
            .frame(panel_frame())
            .show(ui, |ui| {
                self.details(ui, project, cameras, server, &lighting, &mut changes);
                remembered.presets_shown = !self.presets_hidden;
            })
            .response
            .rect
            .width();
        if !ui.input(|i| i.pointer.any_down()) {
            // In range, so the cast cannot overflow.
            remembered.details_width =
                (shown.round() as u16).clamp(*DETAILS_WIDTHS.start(), *DETAILS_WIDTHS.end());
        }
        egui::CentralPanel::no_frame()
            .frame(panel_frame())
            .show(ui, |ui| {
                if project.lights().is_empty() {
                    ui.centered_and_justified(|ui| {
                        ui.label(dim(t!("lighting-empty")).size(16.0));
                    });
                } else {
                    self.lanes(ui, project, &saved, &lighting, fps, span, &mut changes);
                }
            });
        self.show_dialogs(ui.ctx(), project, &mut changes);

        // Keys changed in the details are saved once the slider or field is
        // let go, or typing in it ends, as one change (LT7, LT10).
        let letting_go = !ui.input(|i| i.pointer.any_down()) && !ui.ctx().text_edit_focused();
        if letting_go && !self.held.is_empty() {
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
        let mut lighting = saved.clone();
        let mut keyed = false;
        for change in changes {
            match change {
                Change::Key { light, from, key } => {
                    if put_key(&mut lighting, light, from, key) {
                        self.select_only(light, key.frame);
                        keyed = true;
                    }
                }
                Change::Keys { remove, put } => {
                    for (light, frame) in remove {
                        keyed |= lighting.remove_key(light, frame).is_some();
                    }
                    for (light, key) in put {
                        lighting.set_key(light, key);
                        keyed = true;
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
        lighting.retain_lights(|light| project.light(light).is_some());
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
            self.history.record(Edit {
                before,
                after: after.clone(),
            });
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
        if self
            .known
            .replace(current.clone())
            .is_some_and(|known| known != current)
        {
            self.history = History::default();
            self.held.clear();
            self.drag = None;
        }
    }

    /// Undoes, or redoes when `forward`, one change to the keys (LT10).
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
        if project.shot(id).map(|s| s.lighting()) != Some(from) {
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
            self.playhead = frame as usize - 1;
            self.reveal = true;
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
    fn run(&mut self, command: Command, span: Span) {
        let end = span.end();
        let to = match command {
            Command::PlayLighting => return self.play_stop(end),
            Command::LightingFirst if self.playing.is_some() => return self.play_from(0, end),
            Command::LightingFirst => 0,
            Command::LightingPrevious => self.playhead.saturating_sub(1),
            Command::LightingNext => {
                (self.playhead + 1).min(end.saturating_sub(1).max(self.playhead))
            }
            Command::LightingLast => end.saturating_sub(1),
            _ => return,
        };
        self.playing = None;
        self.playhead = to;
        self.reveal = true;
    }

    /// Runs a shortcut on the selection: adding a key for the selected
    /// light at the playhead, selecting every key, going to a key, or on
    /// the selected keys: removing them, moving them a frame earlier or
    /// later, or deselecting them, which first cancels a drag or a box
    /// (LT7, LT13, LT14).
    fn edit_selected(
        &mut self,
        command: Command,
        project: &Project,
        lighting: &ShotLighting,
        changes: &mut Vec<Change>,
    ) {
        match command {
            Command::LightingDeselect => {
                if self.drag.take().is_some() || self.marquee.take().is_some() {
                    return;
                }
                if self.picked.is_empty() && self.key.is_none() {
                    self.selected = None;
                } else {
                    self.deselect_keys();
                }
                return;
            }
            Command::LightingSelectAll => {
                let all = lighting
                    .tracks
                    .iter()
                    .flat_map(|track| track.keys.iter().map(|key| (track.light, key.frame)))
                    .collect();
                self.select_keys(all);
                return;
            }
            Command::LightingPreviousKey => return self.go_to_key(lighting, false),
            Command::LightingNextKey => return self.go_to_key(lighting, true),
            Command::LightingAddKey => {
                if let Some(light) = self.selected.and_then(|id| project.light(id)) {
                    changes.push(self.new_key(light, lighting));
                }
                return;
            }
            _ => {}
        }
        let keys = self.picked_keys(lighting);
        if keys.is_empty() {
            return;
        }
        let ids: Vec<KeyId> = keys.iter().map(|(l, k)| (*l, k.frame)).collect();
        let by = match command {
            Command::LightingRemove => {
                changes.push(Change::Keys {
                    remove: ids,
                    put: Vec::new(),
                });
                return;
            }
            Command::LightingEarlier => -1,
            Command::LightingLater => 1,
            _ => return,
        };
        let dims = |light| project.light(light).is_none_or(|l| l.abilities().dims);
        let Some(moved) = shifted(lighting, &keys, by, 0.0, dims) else {
            return;
        };
        self.key = self.key.map(|frame| (i64::from(frame) + by).max(1) as u32);
        self.picked = moved.iter().map(|(l, k)| (*l, k.frame)).collect();
        changes.push(Change::Keys {
            remove: ids,
            put: moved,
        });
    }

    /// Moves the playhead to the selected light's previous or next key, or
    /// any light's without one selected, and selects that key alone
    /// (LT13).
    fn go_to_key(&mut self, lighting: &ShotLighting, next: bool) {
        let Some(to) = self.key_beyond(lighting, next) else {
            return;
        };
        self.playing = None;
        self.playhead = to as usize - 1;
        self.reveal = true;
        if let Some(light) = self.selected
            && lighting.key(light, to).is_some()
        {
            self.select_only(light, to);
        }
    }

    /// The frame of the selected light's previous or next key from the
    /// playhead, or any light's without one selected.
    fn key_beyond(&self, lighting: &ShotLighting, next: bool) -> Option<u32> {
        let frames: BTreeSet<u32> = match self.selected {
            Some(light) => lighting.keys(light).iter().map(|k| k.frame).collect(),
            None => lighting
                .tracks
                .iter()
                .flat_map(|track| track.keys.iter().map(|k| k.frame))
                .collect(),
        };
        let at = self.playhead_frame();
        if next {
            frames.range(at + 1..).next().copied()
        } else {
            frames.range(..at).next_back().copied()
        }
    }

    /// Carries out copying, cutting, and pasting keys (LT15). Keys are
    /// copied as text, so they can be pasted into another shot, onto
    /// another light, or into another project.
    fn clipboard(
        &mut self,
        ctx: &egui::Context,
        project: &Project,
        lighting: &ShotLighting,
        changes: &mut Vec<Change>,
    ) {
        for clip in std::mem::take(&mut self.clips) {
            match clip {
                Clip::Copy | Clip::Cut => {
                    let keys = self.picked_keys(lighting);
                    if keys.is_empty() {
                        continue;
                    }
                    let text = keys_to_text(&keys);
                    ctx.copy_text(text.clone());
                    self.copied = Some(text);
                    if clip == Clip::Cut {
                        changes.push(Change::Keys {
                            remove: keys.iter().map(|(l, k)| (*l, k.frame)).collect(),
                            put: Vec::new(),
                        });
                    }
                }
                Clip::Paste(text) => self.paste(&text, project, changes),
            }
        }
    }

    /// Pastes keys copied as text at the playhead (LT15): onto the
    /// selected light when they are one light's, or else onto the lights
    /// they were copied from, as each light can show them, in place of any
    /// keys on their frames. The keys pasted are selected.
    fn paste(&mut self, text: &str, project: &Project, changes: &mut Vec<Change>) {
        let Some(clip) = keys_from_text(text) else {
            return;
        };
        let offset = self.playhead_frame() - 1;
        let onto = (clip.tracks.len() == 1)
            .then(|| self.selected.and_then(|id| project.light(id)))
            .flatten();
        let mut put = Vec::new();
        for track in &clip.tracks {
            let Some(light) = onto.or_else(|| project.light(track.light)) else {
                continue;
            };
            let abilities = light.abilities();
            for key in &track.keys {
                let Some(frame) = key
                    .frame
                    .checked_add(offset)
                    .filter(|frame| FRAMES.contains(frame))
                else {
                    continue;
                };
                put.push((
                    light.id,
                    Key {
                        frame,
                        look: key.look.fitted(abilities),
                        ..*key
                    },
                ));
            }
        }
        if put.is_empty() {
            return;
        }
        self.select_keys(put.iter().map(|(l, k)| (*l, k.frame)).collect());
        changes.push(Change::Keys {
            remove: Vec::new(),
            put,
        });
    }

    /// Changes the fades the Fade menus set with `fade` (LT14).
    fn set_fades(
        &self,
        lighting: &ShotLighting,
        fade: impl Fn(Fade) -> Fade,
        changes: &mut Vec<Change>,
    ) {
        let put: Vec<(u32, Key)> = self
            .fade_targets(lighting)
            .into_iter()
            .map(|(light, key)| {
                (
                    light,
                    Key {
                        fade: fade(key.fade),
                        ..key
                    },
                )
            })
            .collect();
        if !put.is_empty() {
            changes.push(Change::Keys {
                remove: Vec::new(),
                put,
            });
        }
    }

    /// A key for `light` at the playhead, looking as the light does there,
    /// so adding it changes nothing until it is changed (LT7).
    fn new_key(&self, light: &Light, lighting: &ShotLighting) -> Change {
        let frame = u32::try_from(self.playhead + 1).unwrap_or(1);
        let look = lighting
            .look(light.id, frame)
            .unwrap_or_else(|| light.first_look());
        Change::Key {
            light: light.id,
            from: None,
            key: Key {
                frame,
                look,
                fade: lighting
                    .key(light.id, frame)
                    .map_or(Fade::default(), |k| k.fade),
            },
        }
    }

    /// Plays from the playhead to the end of the shot, or stops. From the
    /// last frame, or past it, it starts over from the first (LT9).
    fn play_stop(&mut self, end: usize) {
        if self.playing.take().is_some() {
            return;
        }
        let from = if self.playhead + 1 >= end {
            0
        } else {
            self.playhead
        };
        self.play_from(from, end);
        self.reveal = true;
    }

    fn play_from(&mut self, from: usize, end: usize) {
        self.playhead = from;
        self.playing = None;
        if from < end {
            self.play_frames = end - from;
            self.playing = Some((from, Instant::now()));
        }
    }

    /// Moves the playhead with playback, by the clock, and stops on the
    /// last frame (LT9).
    fn advance(&mut self, ctx: &egui::Context, fps: u32) {
        let Some((from, started)) = self.playing else {
            return;
        };
        let elapsed = started.elapsed();
        let played = (elapsed.as_secs_f64() * f64::from(fps)).floor() as usize;
        if played >= self.play_frames {
            self.playing = None;
            self.playhead = from + self.play_frames.saturating_sub(1);
            return;
        }
        self.playhead = from + played;
        ctx.request_repaint_after(until_next(elapsed, fps));
    }

    /// Sets how wide frames are, keeping the frame `anchor` points from the
    /// left of the view where it is.
    fn zoom_to(&mut self, zoom: f32, anchor: f32) {
        let zoom = zoom.clamp(*ZOOMS.start(), *ZOOMS.end());
        let frame = (anchor + self.scroll) / self.zoom;
        self.zoom = zoom;
        self.scroll = (frame * zoom - anchor).max(0.0);
        self.scroll_to = Some(self.scroll);
    }

    /// Where a zoom from the toolbar keeps still: the playhead when it is in
    /// sight, or else the middle of the view.
    fn zoom_anchor(&self) -> f32 {
        let head = (self.playhead as f32 + 0.5) * self.zoom - self.scroll;
        if (0.0..=self.view).contains(&head) {
            head
        } else {
            self.view / 2.0
        }
    }

    /// Zooms so the whole shot fits the view, from its first frame.
    fn fit(&mut self, span: Span) {
        if self.view <= 0.0 {
            return;
        }
        let frames = span.end().max(1) as f32;
        self.zoom = (self.view * 0.97 / frames).clamp(*ZOOMS.start(), *ZOOMS.end());
        self.scroll = 0.0;
        self.scroll_to = Some(0.0);
    }

    /// Where the timeline has to scroll across to for the playhead: a page
    /// on while playing once it nears the right of the view, or just into
    /// view after a key moved it.
    fn follow_playhead(&mut self) -> Option<f32> {
        let reveal = std::mem::take(&mut self.reveal);
        if self.view <= 0.0 {
            return None;
        }
        let left = self.playhead as f32 * self.zoom;
        let right = left + self.zoom;
        let (start, end) = (self.scroll, self.scroll + self.view);
        if self.playing.is_some() {
            (left < start || right > start + self.view * FOLLOW_EDGE)
                .then(|| (left - self.view * FOLLOW_START).max(0.0))
        } else if reveal {
            let margin = REVEAL_MARGIN.min(self.view / 4.0);
            if left < start + margin {
                Some((left - margin).max(0.0))
            } else if right > end - margin {
                Some(right + margin - self.view)
            } else {
                None
            }
        } else {
            None
        }
    }

    /// Moves the playhead where `response` is pressed or dragged on the
    /// timeline. Pressing stops playback (LT9).
    fn scrub_with(&mut self, response: &egui::Response, left: f32) {
        if !response.is_pointer_button_down_on() {
            return;
        }
        let Some(pointer) = response.interact_pointer_pos() else {
            return;
        };
        self.playing = None;
        self.playhead = ((pointer.x - left) / self.zoom).max(0.0).floor() as usize;
    }

    /// Adding a light, adding a key, the fade of the selected keys, and the
    /// zoom (LT2, LT7, LT14).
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
            let light = self.selected.and_then(|id| project.light(id));
            let hint = keymap::hint(
                ui.ctx(),
                Command::LightingAddKey,
                t!("lighting-add-key-hint"),
            );
            if ui
                .add_enabled(
                    light.is_some(),
                    ToolButton::icon_text(Icon::Keyframe, t!("lighting-add-key")),
                )
                .on_hover_text(hint)
                .on_disabled_hover_text(t!("lighting-add-key-disabled"))
                .clicked()
                && let Some(light) = light
            {
                changes.push(self.new_key(light, lighting));
            }
            let count = self.picked.len();
            let fades = !self.fade_targets(lighting).is_empty();
            let button = ui
                .add_enabled(fades, ToolButton::text(t!("lighting-fade-menu")))
                .on_hover_text(t!("lighting-fade-menu-hint"))
                .on_disabled_hover_text(t!("lighting-fade-menu-disabled"));
            egui::Popup::menu(&button).show(|ui| {
                self.fade_menu(ui, lighting, changes);
            });
            if count > 1 {
                ui.add_space(8.0);
                ui.label(dim(t!("lighting-keys-selected", count = count)));
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add_enabled(span.end() > 0, ToolButton::text(t!("audio-fit")))
                    .on_hover_text(t!("audio-fit-hint"))
                    .clicked()
                {
                    self.fit(span);
                }
                ui.add_space(8.0);
                ui.spacing_mut().slider_width = 140.0;
                let before = self.zoom;
                let anchor = self.zoom_anchor();
                let slider = egui::Slider::new(&mut self.zoom, ZOOMS)
                    .show_value(false)
                    .trailing_fill(true);
                let mut response = ui
                    .add(slider)
                    .interact(Sense::click())
                    .on_hover_text(t!("audio-zoom-hint"));
                if response.double_clicked() {
                    self.zoom = DEFAULT_ZOOM;
                    response.mark_changed();
                }
                if self.zoom != before {
                    let zoom = self.zoom;
                    self.zoom = before;
                    self.zoom_to(zoom, anchor);
                }
                ui.label(dim(t!("audio-zoom")));
            });
        });
    }

    /// The fades offered by name, and reversing the fade, in the toolbar's
    /// Fade menu and a key's menu, for the fade the details show, or every
    /// selected key's when there are several (LT14).
    fn fade_menu(&self, ui: &mut egui::Ui, lighting: &ShotLighting, changes: &mut Vec<Change>) {
        let current = match self.fade_targets(lighting).as_slice() {
            [(_, key)] => Some(key.fade),
            _ => None,
        };
        if let Some(pick) = fade_picks(ui, current) {
            self.set_fades(lighting, |fade| pick.apply(fade), changes);
        }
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
        let bar = ui.max_rect();
        let readout_end = readout(ui.painter(), bar, fps, self.playhead, READOUT_SIZE);
        let end = span.end();
        let position = if end > 0 {
            t!("audio-position", frame = self.playhead + 1, frames = end)
        } else {
            t!("audio-frame", frame = self.playhead + 1)
        };
        // As wide as the longest position the shot can have, so the
        // controls beside it never move as the playhead does.
        let widest = t!("audio-position", frame = end.max(1), frames = end.max(1));
        let width = ui
            .painter()
            .layout_no_wrap(widest, TextStyle::Body.resolve(ui.style()), theme::text())
            .size()
            .x;
        let label = Rect::from_min_size(
            Pos2::new(readout_end + 12.0, bar.top()),
            Vec2::new(width, bar.height()),
        );
        ui.put(label, egui::Label::new(dim(position)).selectable(false));

        let right_start = ui
            .scope_builder(
                egui::UiBuilder::new()
                    .max_rect(bar)
                    .layout(Layout::right_to_left(Align::Center)),
                |ui| {
                    self.history_buttons(ui);
                    ui.add_space(12.0);
                    let (name, hint) = if remembered.follow {
                        (t!("lighting-follow"), t!("lighting-follow-on-hint"))
                    } else {
                        (t!("lighting-follow"), t!("lighting-follow-off-hint"))
                    };
                    let button =
                        ToolButton::icon_text(Icon::FilmLight, name).toggle(remembered.follow);
                    if ui.add(button).on_hover_text(hint).clicked() {
                        remembered.follow = !remembered.follow;
                        self.follow = remembered.follow;
                    }
                },
            )
            .response
            .rect
            .left();

        // The play button sits in the center of the window, as on the
        // Animation tab, kept clear of the groups beside it where the window
        // is narrow. Where it is in its group and how wide the group is are
        // measured as they are drawn and used from the next frame on.
        let layout_id = egui::Id::unique("lighting_transport_layout");
        let measured = ui.data(|d| d.get_temp::<(f32, f32)>(layout_id));
        let (play_offset, group_width) = measured.unwrap_or((0.0, 0.0));
        let center = ui.ctx().content_rect().center().x;
        let left = (center - play_offset)
            .min(right_start - BAR_GROUP_GAP - group_width)
            .max(label.right() + BAR_GROUP_GAP);
        let controls = Rect::from_min_max(Pos2::new(left, bar.top()), bar.max);
        let inner = ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(controls)
                .layout(Layout::left_to_right(Align::Center)),
            |ui| self.transport(ui, span, lighting),
        );
        let group = inner.response.rect;
        let used = (inner.inner - group.left(), group.width());
        match measured {
            None => ui.ctx().request_discard("center the lighting play button"),
            Some((offset, width))
                if (offset - used.0).abs() > 0.5 || (width - used.1).abs() > 0.5 =>
            {
                ui.ctx().request_repaint();
            }
            Some(_) => {}
        }
        ui.data_mut(|d| d.insert_temp(layout_id, used));
    }

    /// Undo and redo, at the right of the transport bar (LT10). The right
    /// to left layout puts redo first.
    fn history_buttons(&mut self, ui: &mut egui::Ui) {
        ui.spacing_mut().item_spacing.x = 2.0;
        for (icon, label, command, enabled) in [
            (
                Icon::Redo,
                t!("audio-redo"),
                Command::LightingRedo,
                !self.history.redo.is_empty(),
            ),
            (
                Icon::Undo,
                t!("audio-undo"),
                Command::LightingUndo,
                !self.history.undo.is_empty(),
            ),
        ] {
            let hint = keymap::hint(ui.ctx(), command, label.clone());
            if ui
                .add_enabled(enabled, ToolButton::icon(icon, label))
                .on_hover_text(hint)
                .clicked()
            {
                self.commands.push(command);
                ui.ctx().request_repaint();
            }
        }
    }

    /// The buttons going to the first frame, the previous key, a frame back,
    /// playing, a frame on, the next key, and to the end (LT9). Returns
    /// where the play button's center is.
    fn transport(&mut self, ui: &mut egui::Ui, span: Span, lighting: &ShotLighting) -> f32 {
        let playing = self.playing.is_some();
        let end = span.end();
        let buttons = [
            (
                Icon::First,
                t!("shortcut-first-frame"),
                t!("audio-first-hint"),
                Command::LightingFirst,
            ),
            (
                Icon::PreviousKey,
                t!("shortcut-lighting-previous-key"),
                t!("lighting-previous-key-hint"),
                Command::LightingPreviousKey,
            ),
            (
                Icon::Previous,
                t!("shortcut-previous-frame"),
                t!("lighting-previous-hint"),
                Command::LightingPrevious,
            ),
            if playing {
                (
                    Icon::Stop,
                    t!("audio-stop"),
                    t!("audio-stop-hint"),
                    Command::PlayLighting,
                )
            } else {
                (
                    Icon::Play,
                    t!("audio-play"),
                    t!("lighting-play-hint"),
                    Command::PlayLighting,
                )
            },
            (
                Icon::Next,
                t!("shortcut-next-frame"),
                t!("lighting-next-hint"),
                Command::LightingNext,
            ),
            (
                Icon::NextKey,
                t!("shortcut-lighting-next-key"),
                t!("lighting-next-key-hint"),
                Command::LightingNextKey,
            ),
            (
                Icon::Last,
                t!("shortcut-lighting-last"),
                t!("lighting-last-hint"),
                Command::LightingLast,
            ),
        ];
        let mut play_center = ui.cursor().left();
        ui.spacing_mut().item_spacing.x = 2.0;
        for (icon, name, hint, command) in buttons {
            let play = command == Command::PlayLighting;
            let button = ToolButton::icon(icon, name).min_width(if play {
                PLAY_WIDTH
            } else {
                BUTTON_HEIGHT
            });
            let enabled = match command {
                Command::PlayLighting => playing || end > 0,
                Command::LightingLast => end > 0,
                Command::LightingPreviousKey => self.key_beyond(lighting, false).is_some(),
                Command::LightingNextKey => self.key_beyond(lighting, true).is_some(),
                _ => end > 0 || self.playhead > 0,
            };
            let hint = keymap::hint(ui.ctx(), command, hint);
            let response = ui.add_enabled(enabled, button).on_hover_text(hint);
            if play {
                play_center = response.rect.center().x;
            }
            if response.clicked() {
                match command {
                    Command::LightingPreviousKey => self.go_to_key(lighting, false),
                    Command::LightingNextKey => self.go_to_key(lighting, true),
                    _ => self.run(command, span),
                }
                ui.ctx().request_repaint();
            }
        }
        play_center
    }

    /// Live view above the selected light and its key at the playhead, or
    /// the selected keys (LT7, LT8, LT14).
    fn details(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        cameras: &mut Cameras,
        server: &HomeAssistantSettings,
        lighting: &ShotLighting,
        changes: &mut Vec<Change>,
    ) {
        self.preview(ui, cameras);
        ui.add_space(10.0);
        ui.separator();
        ui.add_space(6.0);

        let Some(light) = self.selected.and_then(|id| project.light(id)).cloned() else {
            ui.label(dim(if project.lights().is_empty() {
                t!("lighting-add-hint")
            } else {
                t!("lighting-select-hint")
            }));
            return;
        };
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                self.light_details(ui, &light, lighting, server, changes);
                ui.add_space(18.0);
                if self.picked.len() > 1 {
                    self.keys_details(ui, project, lighting, changes);
                } else {
                    self.key_details(ui, &light, lighting, changes);
                }
            });
    }

    /// Live view, so the set can be watched as the lights change (LT8).
    fn preview(&self, ui: &mut egui::Ui, cameras: &mut Cameras) {
        let ctx = ui.ctx().clone();
        let texture = cameras.live_texture(&ctx).cloned();
        let aspect = texture.as_ref().map_or(3.0 / 2.0, |t| t.aspect_ratio());
        let size = preview_size(
            ui.available_width(),
            aspect,
            ui.available_height() * PREVIEW_SHARE,
        );
        let (area, _) = ui.allocate_exact_size(size, Sense::hover());
        let painter = ui.painter_at(area);
        painter.rect_filled(area, 0.0, theme::surface());
        match &texture {
            Some(texture) => {
                let frame = fit(area, texture.aspect_ratio());
                painter.image(
                    texture.id(),
                    frame,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
                theme::live_border(&painter, frame);
            }
            None => {
                let text = match cameras.connection() {
                    Connection::None => t!("lighting-no-camera"),
                    Connection::Lost(info, _) => t!("cine-live-lost", name = info.name.as_str()),
                    Connection::Connecting(_) | Connection::Connected(_) => {
                        t!("lighting-camera-starting")
                    }
                };
                painter.text(
                    area.center(),
                    Align2::CENTER_CENTER,
                    text,
                    FontId::proportional(13.0),
                    theme::text_dim(),
                );
            }
        }
    }

    /// The selected light: a swatch glowing as it looks at the playhead, its
    /// name, how it is reached and what it can do, with buttons to key it
    /// at the playhead, change it, and remove it (LT2, LT7).
    fn light_details(
        &mut self,
        ui: &mut egui::Ui,
        light: &Light,
        lighting: &ShotLighting,
        server: &HomeAssistantSettings,
        changes: &mut Vec<Change>,
    ) {
        let frame = u32::try_from(self.playhead + 1).unwrap_or(1);
        let look = lighting.look(light.id, frame).or(light.rest);
        let buttons = 3.0 * BUTTON_HEIGHT + 2.0 * ui.spacing().item_spacing.x;
        ui.horizontal_top(|ui| {
            glow_swatch(ui, look.as_ref(), HEADER_SWATCH);
            ui.add_space(4.0);
            let width = (ui.available_width() - buttons - 8.0).max(80.0);
            ui.allocate_ui_with_layout(
                Vec2::new(width, HEADER_SWATCH),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_width(width);
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.add(
                        egui::Label::new(RichText::new(&light.name).strong().size(19.0)).truncate(),
                    );
                    let (protocol, place) = output_parts(light);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        badge(ui, &protocol);
                        ui.add(egui::Label::new(dim(place).size(12.0)).truncate());
                    })
                    .response
                    .on_hover_text(output_summary(light));
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                        for (part, dot) in abilities_parts(light.abilities(), look.as_ref()) {
                            chip(ui, &part, dot);
                        }
                    });
                },
            );
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                let remove = t!("lighting-remove-light");
                if ui
                    .add(ToolButton::icon(Icon::Trash, remove))
                    .on_hover_text(t!("lighting-remove-light-hint"))
                    .clicked()
                {
                    self.removing = Some(light.id);
                }
                let edit = t!("lighting-edit-light");
                if ui
                    .add(ToolButton::icon(Icon::Pencil, edit.clone()))
                    .on_hover_text(format!("{edit}\n{}", t!("lighting-edit-light-hint")))
                    .clicked()
                {
                    self.dialog = Some(LightDialog::edit(light, server.clone()));
                }
                let add = t!("lighting-add-key");
                if ui
                    .add_enabled(
                        lighting.key(light.id, frame).is_none(),
                        ToolButton::icon(Icon::Keyframe, add.clone()),
                    )
                    .on_hover_text(keymap::hint(
                        ui.ctx(),
                        Command::LightingAddKey,
                        format!("{add}\n{}", t!("lighting-add-key-hint")),
                    ))
                    .on_disabled_hover_text(t!("lighting-add-key-keyed"))
                    .clicked()
                {
                    changes.push(self.new_key(light, lighting));
                }
            });
        });
    }

    /// A toggle beside a key's heading that shows or hides the stops,
    /// whites, and gels in its card.
    fn presets_button(&mut self, ui: &mut egui::Ui) {
        let shown = !self.presets_hidden;
        let (name, hint) = if shown {
            (
                t!("lighting-presets-hide"),
                t!("lighting-presets-hide-hint"),
            )
        } else {
            (
                t!("lighting-presets-show"),
                t!("lighting-presets-show-hint"),
            )
        };
        if ui
            .add(ToolButton::icon(Icon::Tiles, name.clone()).toggle(shown))
            .on_hover_text(format!("{name}\n{hint}"))
            .clicked()
        {
            self.presets_hidden = shown;
        }
    }

    /// The selected key: its frame, intensity, color, and how it fades to
    /// the next, or, without one, how the light looks at the playhead and
    /// how to key it (LT6, LT7).
    fn key_details(
        &mut self,
        ui: &mut egui::Ui,
        light: &Light,
        lighting: &ShotLighting,
        changes: &mut Vec<Change>,
    ) {
        let abilities = light.abilities();
        let selected = self
            .key
            .and_then(|frame| lighting.key(light.id, frame))
            .copied();
        let Some(key) = selected else {
            self.playhead_details(ui, light, lighting);
            return;
        };

        // The key's frame sits beside its heading, as what names the key.
        let mut edited = key;
        ui.horizontal(|ui| {
            ui.set_min_height(BUTTON_HEIGHT);
            ui.label(section_title(&t!("lighting-key-section")));
            ui.add_space(4.0);
            ui.add_sized(
                [VALUE_WIDTH + 20.0, VALUE_HEIGHT],
                egui::DragValue::new(&mut edited.frame)
                    .range(FRAMES)
                    .speed(0.2)
                    .prefix(format!("{} ", t!("lighting-frame"))),
            )
            .on_hover_text(t!("lighting-frame-hint"));
            self.presets_button(ui);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.remove_button(ui, vec![(light.id, key.frame)], changes);
            });
        });
        ui.add_space(4.0);
        look_card(ui, |ui| {
            look_fields(ui, &mut edited.look, abilities, !self.presets_hidden);
        });

        // The fade into the key or out of it, whichever is picked. The one
        // out of it is the key's own; the one into it the key's before.
        ui.add_space(16.0);
        let (into, out) = key_gaps(lighting, light.id, key.frame);
        let side = shown_side(self.side, into.is_some(), out.is_some());
        let mut picked = side;
        match if side == Side::In { into } else { out } {
            Some(gap) => {
                let mut fade = gap.from.fade;
                let sides = (&mut picked, into.is_some(), out.is_some());
                fade_section(ui, &gap, &mut fade, Some(sides));
                if fade != gap.from.fade {
                    match side {
                        Side::Out => edited.fade = fade,
                        Side::In => self.hold(light.id, gap.from.frame, Key { fade, ..gap.from }),
                    }
                }
            }
            None => {
                ui.label(section_title(&t!("lighting-fade")));
                ui.add_space(6.0);
                ui.label(dim(t!("lighting-fade-none")).size(12.0));
            }
        }
        if picked != side {
            self.side = picked;
        }
        self.edit_key(lighting, light.id, key, edited);
    }

    /// Holds a light's selected `key` as `edited` in its details, keeping
    /// it selected. It stays on its frame rather than land on another of
    /// the light's keys (LT7).
    fn edit_key(&mut self, lighting: &ShotLighting, light: u32, key: Key, mut edited: Key) {
        if edited.frame != key.frame && lighting.key(light, edited.frame).is_some() {
            edited.frame = key.frame;
        }
        if edited != key {
            self.hold(light, key.frame, edited);
            self.picked.remove(&(light, key.frame));
            self.picked.insert((light, edited.frame));
            self.key = Some(edited.frame);
        }
    }

    /// The selected light as it looks at the playhead, without a key
    /// selected: the same intensity and color as a key's, so they are
    /// always at hand, and changing them keys the light on the playhead's
    /// frame, or changes its key there (LT7).
    fn playhead_details(&mut self, ui: &mut egui::Ui, light: &Light, lighting: &ShotLighting) {
        let abilities = light.abilities();
        let frame = self.playhead_frame();
        let keyed = lighting.key(light.id, frame).copied();
        let look = keyed
            .map(|key| key.look)
            .or_else(|| lighting.look(light.id, frame))
            .unwrap_or_else(|| light.first_look())
            .fitted(abilities);
        ui.horizontal(|ui| {
            ui.set_min_height(BUTTON_HEIGHT);
            ui.label(section_title(&t!("lighting-playhead-section")));
            ui.add_space(4.0);
            ui.label(dim(format!("{} {frame}", t!("lighting-frame"))));
            self.presets_button(ui);
        });
        ui.add_space(4.0);
        let mut edited = look;
        look_card(ui, |ui| {
            look_fields(ui, &mut edited, abilities, !self.presets_hidden);
        });
        // The fade the playhead is in, held on the key it leaves.
        if let Some(gap) = gap_at(lighting, light.id, frame) {
            ui.add_space(16.0);
            let mut fade = gap.from.fade;
            fade_section(ui, &gap, &mut fade, None);
            if fade != gap.from.fade {
                self.hold(light.id, gap.from.frame, Key { fade, ..gap.from });
            }
        }

        // A change keys the frame, held until let go as a key's change is,
        // and selects the key so its card, with its fade, shows from now on.
        if edited != look {
            self.held = vec![Held {
                light: light.id,
                from: frame,
                key: Key {
                    frame,
                    look: edited,
                    fade: keyed.map_or(Fade::default(), |key| key.fade),
                },
            }];
            self.select_only(light.id, frame);
        }
    }

    /// Several keys selected (LT14): how many, of how many lights, with an
    /// action to remove them, and a look and a fade that change every one
    /// of them. Only what is changed is given to each, so changing the
    /// intensity keeps each key's color, as each key's light can show it.
    fn keys_details(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        lighting: &ShotLighting,
        changes: &mut Vec<Change>,
    ) {
        let keys = self.picked_keys(lighting);
        let Some(&(template_light, template)) = keys
            .iter()
            .find(|(l, k)| Some(*l) == self.selected && Some(k.frame) == self.key)
            .or(keys.first())
        else {
            return;
        };
        let lights: BTreeSet<u32> = keys.iter().map(|(l, _)| *l).collect();
        let abilities = combined(
            lights
                .iter()
                .filter_map(|id| project.light(*id))
                .map(Light::abilities),
        );
        ui.horizontal(|ui| {
            ui.set_min_height(BUTTON_HEIGHT);
            ui.label(section_title(&t!(
                "lighting-keys-section",
                count = keys.len(),
                lights = lights.len()
            )));
            ui.add_space(4.0);
            self.presets_button(ui);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let ids = keys.iter().map(|(l, k)| (*l, k.frame)).collect();
                self.remove_button(ui, ids, changes);
            });
        });
        ui.add_space(4.0);
        let base = Look {
            color: template
                .look
                .color
                .or_else(|| crate::project::default_look(abilities).color),
            ..template.look
        }
        .fitted(abilities);
        let mut look = base;
        details_card(ui, |ui| {
            ui.label(dim(t!("lighting-keys-hint")).size(12.0));
            ui.add_space(FIELD_GAP);
            look_fields(ui, &mut look, abilities, !self.presets_hidden);
        });
        ui.add_space(16.0);
        ui.horizontal(|ui| {
            ui.set_min_height(BUTTON_HEIGHT);
            ui.label(section_title(&t!("lighting-fade")));
            ui.add_space(4.0);
            ui.label(dim(t!("lighting-fade-each")));
        });
        ui.add_space(4.0);
        let next = lighting
            .keys(template_light)
            .iter()
            .find(|k| k.frame > template.frame)
            .copied();
        let mut fade = template.fade;
        details_card(ui, |ui| {
            fade_editor(ui, &mut fade, &template, next.as_ref());
        });

        let intensity = look.intensity != base.intensity;
        let color = look.color != base.color;
        let faded = fade != template.fade;
        if !(intensity || color || faded) {
            return;
        }
        self.held = keys
            .iter()
            .map(|&(light, key)| {
                let mut edited = key;
                if intensity {
                    edited.look.intensity = look.intensity;
                }
                if color {
                    edited.look.color = look.color;
                }
                if faded {
                    edited.fade = fade;
                }
                if let Some(light) = project.light(light) {
                    edited.look = edited.look.fitted(light.abilities());
                }
                let from = self
                    .held
                    .iter()
                    .find(|held| held.light == light && held.key.frame == key.frame)
                    .map_or(key.frame, |held| held.from);
                Held {
                    light,
                    from,
                    key: edited,
                }
            })
            .collect();
    }

    /// The button removing `keys`, naming its shortcut.
    fn remove_button(&self, ui: &mut egui::Ui, keys: Vec<KeyId>, changes: &mut Vec<Change>) {
        let remove = if keys.len() > 1 {
            t!("lighting-remove-keys")
        } else {
            t!("lighting-remove-key")
        };
        let hint = keymap::hint(
            ui.ctx(),
            Command::LightingRemove,
            t!("lighting-remove-key-hint"),
        );
        if ui
            .add(ToolButton::icon(Icon::Trash, remove.clone()))
            .on_hover_text(format!("{remove}\n{hint}"))
            .clicked()
        {
            changes.push(Change::Keys {
                remove: keys,
                put: Vec::new(),
            });
        }
    }

    /// The ruler and a lane for each light, with the playhead across them,
    /// the keys being dragged, and the box being dragged across them (LT5,
    /// LT13).
    #[allow(clippy::too_many_arguments)]
    fn lanes(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        saved: &ShotLighting,
        lighting: &ShotLighting,
        fps: u32,
        span: Span,
        changes: &mut Vec<Change>,
    ) {
        let fps_frames = fps.max(1) as usize;
        let reach = span.end().max(self.playhead + 1).max(10 * fps_frames) + 2 * fps_frames;
        // Pinching, or scrolling with Ctrl (Cmd on macOS) held, zooms around
        // the pointer.
        let view = ui.max_rect();
        if ui.rect_contains_pointer(view) {
            let delta = ui.input(|i| i.zoom_delta());
            if delta != 1.0
                && let Some(pointer) = ui.ctx().pointer_hover_pos()
            {
                self.zoom_to(self.zoom * delta, pointer.x - view.left() - HEADER_WIDTH);
            }
        }
        let zoom = self.zoom;
        let lights = project.lights();
        let height = RULER_HEIGHT + LANE_GAP + lights.len() as f32 * (self.lane_height + LANE_GAP);
        let width = HEADER_WIDTH + reach as f32 * zoom;

        theme::scroll_bars(ui);
        let mut scroll = egui::ScrollArea::both()
            .auto_shrink([false, false])
            .scroll_source(egui::scroll_area::ScrollSource {
                drag: egui::scroll_area::DragScroll::Never,
                ..Default::default()
            });
        let follow = self.follow_playhead();
        if let Some(offset) = self.scroll_to.take().or(follow) {
            scroll = scroll.horizontal_scroll_offset(offset);
        }
        let output = scroll.show(ui, |ui| {
            let (area, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
            let left = area.left() + HEADER_WIDTH;
            let x = |index: f64| left + index as f32 * zoom;
            let clip = ui.clip_rect();
            let headers = clip.left() + HEADER_WIDTH;
            let below = Rect::from_min_max(Pos2::new(left, area.top() + RULER_HEIGHT), area.max);

            let lanes_top = below.top() + LANE_GAP;
            let mut top = lanes_top;
            let mut marks = Vec::new();
            let mut grabbed = None;
            for light in lights {
                let lane =
                    Rect::from_min_size(Pos2::new(left, top), Vec2::new(width, self.lane_height));
                let out = self.light_lane(ui, lane, light, lighting, left, changes);
                marks.extend(out.marks);
                grabbed = grabbed.or(out.grabbed);
                top += self.lane_height + LANE_GAP;
            }
            if let Some((key, origin)) = grabbed {
                self.start_drag(saved, key, origin);
            }
            self.drag_keys(ui, project, saved, changes);
            self.drag_marquee(ui, &marks);

            // Where the take's frames end and the planned length, from the
            // X-sheet (AT23).
            let painter = ui.painter_at(area);
            for (frames, label) in [
                (span.take, t!("audio-take-end", count = span.take)),
                (span.planned, t!("audio-planned-end", count = span.planned)),
            ] {
                if frames == 0 {
                    continue;
                }
                let at = x(frames as f64);
                painter.vline(at, below.y_range(), Stroke::new(1.0, theme::text_dim()));
                painter.text(
                    Pos2::new(at + 4.0, area.bottom() - 4.0),
                    Align2::LEFT_BOTTOM,
                    label,
                    FontId::proportional(11.0),
                    theme::text_dim(),
                );
            }
            // The frame under the pointer, to see where a click goes.
            let hovered = ui
                .ctx()
                .pointer_hover_pos()
                .filter(|p| clip.contains(*p) && p.x >= headers && ui.rect_contains_pointer(clip))
                .filter(|_| self.drag.is_none() && self.marquee.is_none())
                .map(|p| ((p.x - left) / zoom).max(0.0).floor() as usize)
                .filter(|index| *index != self.playhead);
            if let Some(index) = hovered {
                painter.vline(
                    x(index as f64 + 0.5),
                    below.y_range(),
                    Stroke::new(1.0, theme::text_dim().gamma_multiply(0.5)),
                );
            }
            // The playhead's frame.
            let head = Rect::from_x_y_ranges(
                x(self.playhead as f64)..=x(self.playhead as f64 + 1.0),
                below.y_range(),
            );
            painter.rect_filled(head, 0.0, theme::brick().gamma_multiply(0.18));
            painter.vline(
                head.center().x,
                below.y_range(),
                Stroke::new(1.5, theme::brick_hover()),
            );
            // The ruler stays at the top as the lanes scroll under it.
            let ruler = Rect::from_min_size(
                Pos2::new(left, area.top().max(clip.top())),
                Vec2::new(width, RULER_HEIGHT),
            );
            self.ruler(ui, ruler, fps, reach, left, hovered);
            self.headers(ui, lights, lighting, lanes_top, ruler);
        });
        self.scroll = output.state.clamped_offset().x;
        self.view = (output.inner_rect.width() - HEADER_WIDTH).max(0.0);
    }

    /// The ruler, as the Audio tab's: seconds labeled as far apart as they
    /// fit, frames numbered where they are wide enough, and the playhead's
    /// frame. Pressing or dragging on it moves the playhead (LT5).
    fn ruler(
        &mut self,
        ui: &mut egui::Ui,
        rect: Rect,
        fps: u32,
        reach: usize,
        left: f32,
        hovered: Option<usize>,
    ) {
        let response = ui.interact(
            rect,
            egui::Id::unique("lighting_ruler"),
            Sense::click_and_drag(),
        );
        self.scrub_with(&response, left);
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, theme::surface());
        painter.hline(
            rect.x_range(),
            rect.bottom() - 0.5,
            Stroke::new(1.0, theme::border()),
        );
        let zoom = self.zoom;
        let clip = ui.clip_rect();
        let fps = fps.max(1) as usize;
        let first = ((clip.left() - left) / zoom).max(0.0) as usize;
        let last = ((((clip.right() - left) / zoom).ceil().max(0.0)) as usize + 1).min(reach);
        let seconds = labeled_seconds(fps, zoom);
        let numbers = numbered_frames(zoom);
        for frame in first..last {
            let at = left + frame as f32 * zoom;
            if frame.is_multiple_of(fps) {
                let second = frame / fps;
                let labeled = second.is_multiple_of(seconds);
                let top = if labeled { rect.top() } else { rect.center().y };
                painter.vline(at, top..=rect.bottom(), Stroke::new(1.0, theme::text_dim()));
                if labeled {
                    painter.text(
                        Pos2::new(at + 4.0, rect.top() + 2.0),
                        Align2::LEFT_TOP,
                        t!("anim-ruler-seconds", seconds = second),
                        FontId::proportional(11.0),
                        theme::text(),
                    );
                }
            } else if zoom >= 4.0 {
                painter.vline(
                    at,
                    (rect.bottom() - 4.0)..=rect.bottom(),
                    Stroke::new(1.0, theme::border()),
                );
            }
            if numbers.is_some_and(|n| (frame + 1).is_multiple_of(n)) {
                painter.text(
                    Pos2::new(at + zoom / 2.0, rect.bottom() - 10.0),
                    Align2::CENTER_CENTER,
                    (frame + 1).to_string(),
                    FontId::proportional(9.5),
                    theme::text_dim(),
                );
            }
        }
        let center = |index: usize| left + (index as f32 + 0.5) * zoom;
        if let Some(index) = hovered {
            flag(
                &painter,
                rect,
                center(index),
                index,
                theme::border(),
                theme::text(),
            );
        }
        flag(
            &painter,
            rect,
            center(self.playhead),
            self.playhead,
            theme::brick(),
            theme::on_brick(),
        );
        response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(t!("lighting-ruler-hint"));
    }

    /// A light's lane: a band as tall as the light is bright, in its color,
    /// frame by frame, and its keys on it, each marked by its fade. A
    /// click on the lane selects the light and moves the playhead there, a
    /// double click adds a key there, and a drag selects the keys in a box.
    /// A click on a key selects it, with Shift or Ctrl held adds it to the
    /// selection, and a drag moves the selected keys (LT5, LT7, LT13,
    /// LT14).
    fn light_lane(
        &mut self,
        ui: &mut egui::Ui,
        lane: Rect,
        light: &Light,
        lighting: &ShotLighting,
        left: f32,
        changes: &mut Vec<Change>,
    ) -> LaneOutput {
        let mut out = LaneOutput::default();
        let zoom = self.zoom;
        let clip = ui.clip_rect();
        let selected = self.selected == Some(light.id);
        let painter = ui.painter_at(lane);
        painter.rect_filled(lane, 0.0, theme::background());
        if selected {
            painter.rect_stroke(
                lane,
                0.0,
                Stroke::new(1.0, theme::border()),
                egui::StrokeKind::Inside,
            );
        }
        let graph = lane.shrink2(Vec2::new(0.0, LANE_PADDING));
        let y = |intensity: f32| graph.bottom() - intensity / MAX_INTENSITY * graph.height();
        let id = egui::Id::unique(("lighting_lane", light.id));
        let background = ui.interact(lane.intersect(clip), id, Sense::click_and_drag());
        let index_at = |x: f32| ((x - left) / zoom).max(0.0).floor() as usize;
        let key_x = |frame: u32| left + (frame as f32 - 0.5) * zoom;

        // The fade the details show, from key to key, tinted behind the
        // band and bracketed under it (LT7).
        let gap = self.shown_gap(lighting).filter(|gap| gap.light == light.id);
        let span = gap.map(|gap| key_x(gap.from.frame)..=key_x(gap.to.frame));
        if let Some(span) = span.clone() {
            painter.rect_filled(
                Rect::from_x_y_ranges(span, lane.y_range()),
                0.0,
                theme::brick().gamma_multiply(0.12),
            );
        }

        // The light's look on every frame in view, as a band and a line
        // along its top.
        let keys = lighting.keys(light.id);
        let keyed = !keys.is_empty();
        let first = index_at(clip.left().max(lane.left()));
        let last = index_at(clip.right()) + 1;
        let mut line = Vec::new();
        for index in first..=last {
            let frame = u32::try_from(index + 1).unwrap_or(u32::MAX);
            let Some(look) = lighting.look(light.id, frame).or(light.rest) else {
                continue;
            };
            let x0 = left + index as f32 * zoom;
            let top = y(look.intensity);
            let alpha = if keyed { 0.55 } else { 0.22 };
            painter.rect_filled(
                Rect::from_x_y_ranges(x0..=x0 + zoom, top..=graph.bottom()),
                0.0,
                color32(hue_of(&look)).gamma_multiply(alpha),
            );
            line.push(Pos2::new(x0, top));
            line.push(Pos2::new(x0 + zoom, top));
        }
        if line.len() > 1 {
            let color = if keyed {
                theme::text()
            } else {
                theme::text_dim()
            };
            painter.add(Shape::line(line, Stroke::new(1.2, color)));
        }
        if let Some(span) = span {
            let y = lane.bottom() - LANE_PADDING / 2.0;
            let stroke = Stroke::new(2.0, theme::brick_hover());
            painter.add(Shape::line(
                vec![
                    Pos2::new(*span.start(), y - 4.0),
                    Pos2::new(*span.start(), y),
                    Pos2::new(*span.end(), y),
                    Pos2::new(*span.end(), y - 4.0),
                ],
                stroke,
            ));
        }
        if !keyed {
            let text = if light.rest.is_some() {
                t!("lighting-lane-rest")
            } else {
                t!("lighting-lane-left")
            };
            painter.text(
                Pos2::new(clip.left().max(lane.left()) + 8.0, lane.top() + 6.0),
                Align2::LEFT_TOP,
                text,
                FontId::proportional(11.0),
                theme::text_dim(),
            );
        }

        let modifiers = ui.input(|i| i.modifiers);
        let adding = modifiers.shift || modifiers.command;
        if background.clicked()
            && let Some(pointer) = background.interact_pointer_pos()
        {
            self.selected = Some(light.id);
            if !adding {
                self.deselect_keys();
            }
            self.playing = None;
            self.playhead = index_at(pointer.x);
        }
        if background.double_clicked()
            && let Some(pointer) = background.interact_pointer_pos()
        {
            self.playhead = index_at(pointer.x);
            changes.push(self.new_key(light, lighting));
        }
        if background.drag_started()
            && let Some(origin) = ui.input(|i| i.pointer.press_origin())
        {
            self.marquee = Some(Marquee {
                origin,
                before: if adding {
                    self.picked.clone()
                } else {
                    BTreeSet::new()
                },
            });
        }
        if background.secondary_clicked()
            && let Some(pointer) = background.interact_pointer_pos()
        {
            self.selected = Some(light.id);
            self.playing = None;
            self.playhead = index_at(pointer.x);
        }
        background.context_menu(|ui| self.lane_menu(ui, light, lighting, changes));
        background
            .on_hover_cursor(egui::CursorIcon::Default)
            .on_hover_text(t!("lighting-lane-hint"));

        // The keys in view, over the band.
        let reach = KEY_SIZE * 2.0;
        let dragged: BTreeSet<KeyId> = self
            .drag
            .iter()
            .flat_map(|d| d.moved.iter().map(|(l, k)| (*l, k.frame)))
            .collect();
        for key in keys {
            let center = Pos2::new(key_x(key.frame), y(key.look.intensity));
            if center.x < clip.left() - reach || center.x > clip.right() + reach {
                continue;
            }
            let key_id = (light.id, key.frame);
            out.marks.push((key_id, center));
            let chosen = if self.drag.is_some() {
                dragged.contains(&key_id)
            } else {
                self.picked.contains(&key_id)
            };
            let shown = selected && self.key == Some(key.frame);
            let hit = Rect::from_center_size(center, Vec2::splat(KEY_SIZE * 2.0 + 6.0));
            let response = ui.interact(
                hit.intersect(clip),
                egui::Id::unique(("lighting_key", light.id, key.frame)),
                Sense::click_and_drag(),
            );
            let fill = if chosen {
                theme::brick_hover()
            } else if response.hovered() {
                theme::text()
            } else {
                color32(hue_of(&key.look))
            };
            paint_key(&painter, center, key.fade, fill, shown);
            if response.clicked() {
                if adding {
                    self.toggle_key(light.id, key.frame);
                } else {
                    self.select_only(light.id, key.frame);
                }
                self.playing = None;
                self.playhead = key.frame as usize - 1;
            }
            if response.drag_started()
                && let Some(origin) = ui.input(|i| i.pointer.press_origin())
            {
                out.grabbed = Some((key_id, origin));
            }
            if response.secondary_clicked() && !self.picked.contains(&key_id) {
                self.select_only(light.id, key.frame);
            }
            response.context_menu(|ui| self.key_menu(ui, light, lighting, changes));
            let tooltip = t!(
                "lighting-key-tooltip",
                frame = key.frame,
                look = look_summary(&key.look),
                fade = fade_label(key.fade).0
            );
            response
                .on_hover_cursor(egui::CursorIcon::Grab)
                .on_hover_text(tooltip);
        }
        out
    }

    /// A key's menu: its fade, and that of the other selected keys, copying,
    /// cutting, and removing them, and selecting every key of its light
    /// (LT13-LT15).
    fn key_menu(
        &mut self,
        ui: &mut egui::Ui,
        light: &Light,
        lighting: &ShotLighting,
        changes: &mut Vec<Change>,
    ) {
        let heading = match self.fade_targets(lighting).as_slice() {
            [] => None,
            [_] => self.shown_gap(lighting).map(|gap| {
                t!(
                    "lighting-fade-span",
                    from = gap.from.frame,
                    to = gap.to.frame
                )
            }),
            _ => Some(t!("lighting-fade-each")),
        };
        if let Some(heading) = heading {
            ui.label(dim(format!("{} · {heading}", t!("lighting-fade"))).size(11.0));
            self.fade_menu(ui, lighting, changes);
            ui.separator();
        }
        for (label, clip) in [
            (t!("lighting-copy-keys"), Clip::Copy),
            (t!("lighting-cut-keys"), Clip::Cut),
        ] {
            if ui.button(label).clicked() {
                self.clips.push(clip);
                ui.ctx().request_repaint();
                ui.close();
            }
        }
        let remove = if self.picked.len() > 1 {
            t!("lighting-remove-keys")
        } else {
            t!("lighting-remove-key")
        };
        if ui.button(remove).clicked() {
            changes.push(Change::Keys {
                remove: self.picked.iter().copied().collect(),
                put: Vec::new(),
            });
            ui.close();
        }
        ui.separator();
        self.select_light_keys_button(ui, light, lighting);
    }

    /// A lane's menu: adding a key or pasting the keys last copied where
    /// it was clicked, and selecting every key of its light (LT7, LT13,
    /// LT15).
    fn lane_menu(
        &mut self,
        ui: &mut egui::Ui,
        light: &Light,
        lighting: &ShotLighting,
        changes: &mut Vec<Change>,
    ) {
        if ui
            .button(t!("lighting-add-key-here", frame = self.playhead + 1))
            .clicked()
        {
            changes.push(self.new_key(light, lighting));
            ui.close();
        }
        // The fade the frame clicked falls in.
        if let Some(gap) = gap_at(lighting, light.id, self.playhead_frame()) {
            let label = format!(
                "{} · {}",
                t!("lighting-fade"),
                t!(
                    "lighting-fade-span",
                    from = gap.from.frame,
                    to = gap.to.frame
                )
            );
            ui.menu_button(label, |ui| {
                if let Some(pick) = fade_picks(ui, Some(gap.from.fade)) {
                    let fade = pick.apply(gap.from.fade);
                    changes.push(Change::Keys {
                        remove: Vec::new(),
                        put: vec![(light.id, Key { fade, ..gap.from })],
                    });
                }
            });
        }
        let copied = self.copied.clone();
        if ui
            .add_enabled(
                copied.is_some(),
                egui::Button::new(t!("lighting-paste-keys")),
            )
            .on_hover_text(t!("lighting-paste-keys-hint"))
            .clicked()
            && let Some(text) = copied
        {
            self.clips.push(Clip::Paste(text));
            ui.ctx().request_repaint();
            ui.close();
        }
        ui.separator();
        self.select_light_keys_button(ui, light, lighting);
    }

    fn select_light_keys_button(
        &mut self,
        ui: &mut egui::Ui,
        light: &Light,
        lighting: &ShotLighting,
    ) {
        let keys = lighting.keys(light.id);
        if ui
            .add_enabled(
                !keys.is_empty(),
                egui::Button::new(t!("lighting-select-light-keys")),
            )
            .clicked()
        {
            self.selected = Some(light.id);
            self.key = None;
            self.select_keys(keys.iter().map(|k| (light.id, k.frame)).collect());
            ui.close();
        }
    }

    /// Starts dragging the selected keys from `key`, selecting it alone
    /// first unless it is one of them (LT14).
    fn start_drag(&mut self, saved: &ShotLighting, key: KeyId, origin: Pos2) {
        if !self.picked.contains(&key) {
            self.select_only(key.0, key.1);
        }
        self.held.clear();
        self.marquee = None;
        let keys: Vec<(u32, Key)> = self
            .picked
            .iter()
            .filter_map(|&(light, frame)| saved.key(light, frame).map(|k| (light, *k)))
            .collect();
        if keys.is_empty() {
            return;
        }
        self.drag = Some(Drag {
            grabbed: key,
            origin,
            moved: keys.clone(),
            keys,
            by: 0,
            lift: 0.0,
        });
    }

    /// Follows the pointer with the keys being dragged, along their lanes
    /// to other frames, never onto another of their lights' keys, and up or
    /// down to other intensities, only one of the two while Shift is held;
    /// once let go it is one change (LT7, LT14).
    fn drag_keys(
        &mut self,
        ui: &egui::Ui,
        project: &Project,
        saved: &ShotLighting,
        changes: &mut Vec<Change>,
    ) {
        let zoom = self.zoom;
        let lane_height = self.lane_height;
        let Some(drag) = self.drag.as_mut() else {
            return;
        };
        let dims = |light| project.light(light).is_none_or(|l| l.abilities().dims);
        if let Some(pointer) = ui.ctx().pointer_latest_pos() {
            let mut delta = pointer - drag.origin;
            if ui.input(|i| i.modifiers.shift) {
                if delta.x.abs() >= delta.y.abs() {
                    delta.y = 0.0;
                } else {
                    delta.x = 0.0;
                }
            }
            let by = (delta.x / zoom).round() as i64;
            let graph = lane_height - 2.0 * LANE_PADDING;
            let lift = (-delta.y / graph * MAX_INTENSITY).round();
            // Another key's frame is passed over, never landed on.
            if let Some(moved) = shifted(saved, &drag.keys, by, lift, dims) {
                (drag.by, drag.lift, drag.moved) = (by, lift, moved);
            } else if let Some(moved) = shifted(saved, &drag.keys, drag.by, lift, dims) {
                (drag.lift, drag.moved) = (lift, moved);
            }
        }
        let drag = drag.clone();
        if ui.input(|i| !i.pointer.primary_down()) {
            self.drag = None;
            let ids: Vec<KeyId> = drag.keys.iter().map(|(l, k)| (*l, k.frame)).collect();
            let index = ids.iter().position(|id| *id == drag.grabbed);
            self.picked = drag.moved.iter().map(|(l, k)| (*l, k.frame)).collect();
            if let Some(&(light, key)) = index.and_then(|i| drag.moved.get(i)) {
                self.selected = Some(light);
                self.key = Some(key.frame);
            }
            if drag.moved != drag.keys {
                changes.push(Change::Keys {
                    remove: ids,
                    put: drag.moved,
                });
            }
            return;
        }
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        let text = match drag.moved.as_slice() {
            [(_, key)] => t!(
                "lighting-drag-tooltip",
                frame = key.frame,
                intensity = format_intensity(key.look.intensity)
            ),
            keys => t!(
                "lighting-drag-many-tooltip",
                count = keys.len(),
                frames = format!("{:+}", drag.by),
                intensity = format!("{:+}", drag.lift)
            ),
        };
        egui::Tooltip::always_open(
            ui.ctx().clone(),
            ui.layer_id(),
            egui::Id::unique("lighting_drag"),
            egui::PopupAnchor::Pointer,
        )
        .show(|ui| {
            ui.label(text);
        });
    }

    /// Follows the pointer with the box being dragged across the lanes,
    /// selecting the keys in it, besides those selected before when Shift
    /// or Ctrl was held as it started (LT13).
    fn drag_marquee(&mut self, ui: &egui::Ui, marks: &[(KeyId, Pos2)]) {
        let Some(marquee) = &self.marquee else {
            return;
        };
        let Some(pointer) = ui.ctx().pointer_latest_pos() else {
            return;
        };
        let rect = Rect::from_two_pos(marquee.origin, pointer);
        let mut picked = marquee.before.clone();
        picked.extend(
            marks
                .iter()
                .filter(|(_, at)| rect.contains(*at))
                .map(|(id, _)| *id),
        );
        let painter = ui.painter();
        painter.rect_filled(rect, 0.0, theme::brick().gamma_multiply(0.1));
        painter.rect_stroke(
            rect,
            0.0,
            Stroke::new(1.0, theme::brick_hover()),
            egui::StrokeKind::Inside,
        );
        self.select_keys(picked);
        if ui.input(|i| !i.pointer.primary_down()) {
            self.marquee = None;
        }
    }

    /// The column at the left of the timeline, pinned as it scrolls across:
    /// each light's name, how it is reached, and its look at the playhead.
    /// Clicking a header selects its light, and a double click selects
    /// every key of it (LT5, LT13).
    fn headers(
        &mut self,
        ui: &mut egui::Ui,
        lights: &[Light],
        lighting: &ShotLighting,
        lanes_top: f32,
        ruler: Rect,
    ) {
        let left = ui.clip_rect().left();
        let frame = self.playhead_frame();
        let mut top = lanes_top;
        for light in lights {
            let row = Rect::from_min_size(
                Pos2::new(left, top),
                Vec2::new(HEADER_WIDTH, self.lane_height),
            );
            top += self.lane_height + LANE_GAP;
            if row.bottom() <= ruler.bottom() {
                continue;
            }
            let selected = self.selected == Some(light.id);
            let response = ui.interact(
                row,
                egui::Id::unique(("lighting_header", light.id)),
                Sense::click(),
            );
            if response.clicked() {
                self.selected = Some(light.id);
                self.deselect_keys();
            }
            if response.double_clicked() {
                self.select_keys(
                    lighting
                        .keys(light.id)
                        .iter()
                        .map(|k| (light.id, k.frame))
                        .collect(),
                );
            }
            let painter = ui.painter();
            let fill = if selected {
                theme::border()
            } else if response.hovered() {
                theme::surface().gamma_multiply(0.8)
            } else {
                theme::surface()
            };
            painter.rect_filled(row, 0.0, fill);
            if selected {
                painter.rect_filled(
                    Rect::from_min_size(row.min, Vec2::new(3.0, row.height())),
                    0.0,
                    theme::brick_hover(),
                );
            }
            // Its look at the playhead.
            let look = lighting.look(light.id, frame).or(light.rest);
            let swatch_center = Pos2::new(row.right() - 22.0, row.center().y);
            paint_swatch(painter, swatch_center, 9.0, look.as_ref());
            let text_right = swatch_center.x - 16.0;
            let name_left = row.left() + 12.0;
            let summary = look
                .as_ref()
                .map_or_else(|| output_short(light), look_summary);
            for (text, y, size, color) in [
                (
                    light.name.clone(),
                    row.center().y - 10.0,
                    12.5,
                    theme::text(),
                ),
                (summary, row.center().y + 10.0, 11.0, theme::text_dim()),
            ] {
                let mut job = egui::text::LayoutJob::simple_singleline(
                    text,
                    FontId::proportional(size),
                    color,
                );
                job.wrap = egui::text::TextWrapping::truncate_at_width(text_right - name_left);
                let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
                painter.galley(
                    Pos2::new(name_left, y - galley.size().y / 2.0),
                    galley,
                    color,
                );
            }
            response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(format!(
                    "{}\n{}",
                    output_summary(light),
                    t!("lighting-header-hint")
                ));
            // Its bottom edge resizes every lane, back to the default on a
            // double click (LT8).
            let edge = Rect::from_x_y_ranges(
                row.x_range(),
                (row.bottom() - RESIZE_EDGE / 2.0)..=(row.bottom() + RESIZE_EDGE / 2.0),
            );
            let edge = ui
                .interact(
                    edge,
                    egui::Id::unique(("lighting_lane_edge", light.id)),
                    Sense::click_and_drag(),
                )
                .on_hover_cursor(egui::CursorIcon::ResizeVertical);
            if edge.double_clicked() {
                self.resizing = Some(f32::from(Remembered::default().lane_height));
            } else if edge.dragged() {
                let height = self.resizing.unwrap_or(self.lane_height) + edge.drag_delta().y;
                self.resizing = Some(height.clamp(
                    f32::from(*LANE_HEIGHTS.start()),
                    f32::from(*LANE_HEIGHTS.end()),
                ));
            }
            if edge.hovered() || edge.dragged() {
                ui.painter().hline(
                    row.x_range(),
                    row.bottom(),
                    Stroke::new(2.0, theme::brick_hover()),
                );
            }
        }
        // The corner beside the ruler.
        let painter = ui.painter();
        let corner = Rect::from_x_y_ranges(left..=left + HEADER_WIDTH, ruler.y_range());
        painter.rect_filled(corner, 0.0, theme::surface());
        painter.hline(
            corner.x_range(),
            corner.bottom() - 0.5,
            Stroke::new(1.0, theme::border()),
        );
        painter.text(
            Pos2::new(corner.left() + 12.0, corner.center().y),
            Align2::LEFT_CENTER,
            t!("lighting-lights"),
            FontId::proportional(12.0),
            theme::text_dim(),
        );
        painter.vline(
            left + HEADER_WIDTH - 0.5,
            ruler.top()..=top,
            Stroke::new(1.0, theme::border()),
        );
    }

    /// The light dialog and the confirmation before a light is removed
    /// (LT2).
    fn show_dialogs(&mut self, ctx: &egui::Context, project: &Project, changes: &mut Vec<Change>) {
        if let Some(dialog) = &mut self.dialog {
            match dialog.show(ctx) {
                None => {}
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
        let Some(id) = self.removing else {
            return;
        };
        let Some(light) = project.light(id) else {
            self.removing = None;
            return;
        };
        let frame = egui::Frame::window(&ctx.global_style()).inner_margin(egui::Margin::same(22));
        let modal = egui::Modal::new(egui::Id::unique("lighting_remove"))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width(420.0);
                ui.label(
                    RichText::new(t!("lighting-remove-title", name = light.name.as_str()))
                        .size(17.0)
                        .strong(),
                );
                ui.add_space(10.0);
                ui.label(dim(t!("lighting-remove-detail")));
                ui.add_space(18.0);
                let mut answer = None;
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if theme::destructive_button(
                        ui,
                        t!("lighting-remove-light"),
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
                changes.push(Change::RemoveLight(id));
                self.removing = None;
            }
            Some(false) => self.removing = None,
            None if modal.should_close() => self.removing = None,
            None => {}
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

/// A key's mark on its lane, its shape saying how it fades to the next, as
/// timing curves are marked: a square holding, a diamond going at an even
/// pace, a circle easing, and an hourglass on a curve of the user's own
/// (LT5). The key whose details show is ringed.
fn paint_key(painter: &egui::Painter, center: Pos2, fade: Fade, fill: Color32, ringed: bool) {
    let r = KEY_SIZE;
    let edge = Stroke::new(1.5, theme::background());
    let p = |x: f32, y: f32| center + Vec2::new(x, y) * r;
    match fade {
        Fade::Hold => {
            let square = Rect::from_center_size(center, Vec2::splat(r * 1.6));
            painter.rect_filled(square.expand(1.5), 0.0, theme::background());
            painter.rect_filled(square, 0.0, fill);
        }
        Fade::Linear => {
            let diamond = vec![p(0.0, -1.0), p(1.0, 0.0), p(0.0, 1.0), p(-1.0, 0.0)];
            painter.add(Shape::convex_polygon(diamond, fill, edge));
        }
        Fade::Smooth | Fade::SlowOut | Fade::SlowIn => {
            painter.circle(center, r * 0.85, fill, edge);
            // A notch on the side that eases.
            let notch = match fade {
                Fade::SlowOut => Some(-0.45),
                Fade::SlowIn => Some(0.45),
                _ => None,
            };
            if let Some(x) = notch {
                painter.circle_filled(p(x, 0.0), r * 0.22, theme::background());
            }
        }
        Fade::Curve(_) => {
            for points in [
                vec![p(-0.9, -1.0), p(0.9, -1.0), p(0.0, 0.0)],
                vec![p(-0.9, 1.0), p(0.0, 0.0), p(0.9, 1.0)],
            ] {
                painter.add(Shape::convex_polygon(points, fill, edge));
            }
        }
    }
    if ringed {
        painter.circle_stroke(center, r + 3.0, Stroke::new(1.2, theme::text()));
    }
}

/// How a light is reached, in full (LT3, LT4).
pub fn output_summary(light: &Light) -> String {
    match &light.output {
        Output::Dmx(fixture) => t!(
            "lighting-dmx-summary",
            universe = fixture.universe,
            first = fixture.address,
            last = fixture.last_address()
        ),
        Output::HomeAssistant(entity) => {
            t!("lighting-ha-summary", entity = entity.entity.as_str())
        }
    }
}

/// How a light is reached, as a badge naming the protocol and where on it
/// the light is.
fn output_parts(light: &Light) -> (String, String) {
    match &light.output {
        Output::Dmx(fixture) => (
            t!("lighting-dmx-badge"),
            t!(
                "lighting-dmx-place",
                universe = fixture.universe,
                first = fixture.address,
                last = fixture.last_address()
            ),
        ),
        Output::HomeAssistant(entity) => (t!("lighting-ha-badge"), entity.entity.clone()),
    }
}

/// How a light is reached, short enough for its lane's header.
fn output_short(light: &Light) -> String {
    match &light.output {
        Output::Dmx(fixture) => t!(
            "lighting-dmx-short",
            universe = fixture.universe,
            first = fixture.address,
            last = fixture.last_address()
        ),
        Output::HomeAssistant(entity) => entity.entity.clone(),
    }
}

/// What a light can show, in words (LT6).
pub fn abilities_summary(abilities: Abilities) -> String {
    let parts: Vec<String> = abilities_parts(abilities, None)
        .into_iter()
        .map(|(part, _)| part)
        .collect();
    parts.join(" · ")
}

/// What a light can show, a few words for each thing (LT6), each with the
/// colors of the dot its chip leads with: the color `look` has for Color,
/// and the ends of the range for color temperature.
fn abilities_parts(abilities: Abilities, look: Option<&Look>) -> Vec<(String, [Color32; 2])> {
    let white = color32(Color::Kelvin(3_200).rgb());
    let mut parts = vec![if abilities.dims {
        (t!("lighting-dims"), [white; 2])
    } else {
        (t!("lighting-on-off"), [white; 2])
    }];
    if abilities.color {
        let color = match look.and_then(|look| look.color) {
            Some(color @ Color::Rgb(_)) => color32(color.rgb()),
            _ => white,
        };
        parts.push((t!("lighting-color"), [color; 2]));
    }
    if let Some([warm, cool]) = abilities.kelvin {
        let ends = [warm, cool].map(|kelvin| color32(Color::Kelvin(kelvin).rgb()));
        parts.push((t!("lighting-kelvin-range", warm = warm, cool = cool), ends));
    }
    parts
}

/// Size of the glowing swatch beside the selected light's name.
const HEADER_SWATCH: f32 = 44.0;

/// A flat bordered card around a group of the details' fields.
fn details_card(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(theme::background())
        .stroke(Stroke::new(1.0, theme::border()))
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            content(ui);
        });
}

/// The card of a key's or the playhead's intensity and color, under one id
/// whichever it is, so a slider dragged on the playhead keeps being dragged
/// once its change has keyed the frame.
fn look_card(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui)) {
    let id = ui.make_persistent_id("look_card");
    ui.scope_builder(egui::UiBuilder::new().scope_id(id), |ui| {
        details_card(ui, content)
    });
}

/// A fade picked from a menu: one offered by name, or the fade reversed.
#[derive(Debug, Clone, Copy, PartialEq)]
enum FadePick {
    To(Fade),
    Reverse,
}

impl FadePick {
    /// `fade` as picked.
    fn apply(self, fade: Fade) -> Fade {
        match self {
            FadePick::To(to) => to,
            FadePick::Reverse => fade.reversed(),
        }
    }
}

/// The fades offered by name, `current` marked where there is one, and
/// Reverse, as a menu's buttons. Returns the one picked.
fn fade_picks(ui: &mut egui::Ui, current: Option<Fade>) -> Option<FadePick> {
    let mut picked = None;
    for fade in Fade::NAMED {
        let (name, hint) = fade_label(fade);
        let button = egui::Button::selectable(current == Some(fade), name);
        if ui.add(button).on_hover_text(hint).clicked() {
            picked = Some(FadePick::To(fade));
        }
    }
    ui.separator();
    if ui
        .button(t!("lighting-fade-reverse"))
        .on_hover_text(t!("lighting-fade-reverse-hint"))
        .clicked()
    {
        picked = Some(FadePick::Reverse);
    }
    if picked.is_some() {
        ui.close();
    }
    picked
}

/// A fade from one of a light's keys to the next (LT7): headed by the
/// frames it goes between and, for a selected key, In and Out picking the
/// fade into it or out of it, over the fade's editor.
fn fade_section(
    ui: &mut egui::Ui,
    gap: &Gap,
    fade: &mut Fade,
    sides: Option<(&mut Side, bool, bool)>,
) {
    ui.horizontal(|ui| {
        ui.set_min_height(BUTTON_HEIGHT);
        ui.label(section_title(&t!("lighting-fade")));
        ui.add_space(4.0);
        ui.label(dim(t!(
            "lighting-fade-span",
            from = gap.from.frame,
            to = gap.to.frame
        )));
        let Some((side, into, out)) = sides else {
            return;
        };
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            // Right to left, so Out is laid out first.
            for (choice, there, name, hint, none) in [
                (
                    Side::Out,
                    out,
                    t!("lighting-fade-out"),
                    t!("lighting-fade-out-hint"),
                    t!("lighting-fade-out-none"),
                ),
                (
                    Side::In,
                    into,
                    t!("lighting-fade-in"),
                    t!("lighting-fade-in-hint"),
                    t!("lighting-fade-in-none"),
                ),
            ] {
                if ui
                    .add_enabled(there, ToolButton::text(name).toggle(*side == choice))
                    .on_hover_text(hint)
                    .on_disabled_hover_text(none)
                    .clicked()
                {
                    *side = choice;
                }
            }
        });
    });
    ui.add_space(4.0);
    details_card(ui, |ui| {
        fade_editor(ui, fade, &gap.from, Some(&gap.to));
    });
}

/// A small heading in capitals, as the other tabs' panels have.
fn section_title(text: &str) -> RichText {
    crate::direct::section_title(text)
}

/// A small bordered tag, for something a light can do, led by a dot of
/// `dot`'s colors, its left half the first and its right the second.
fn chip(ui: &mut egui::Ui, text: &str, dot: [Color32; 2]) {
    egui::Frame::new()
        .stroke(Stroke::new(1.0, theme::border()))
        .inner_margin(egui::Margin::symmetric(6, 1))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(CHIP_DOT), Sense::hover());
            let center = rect.center();
            let radius = CHIP_DOT / 2.0;
            if dot[0] == dot[1] {
                ui.painter().circle_filled(center, radius, dot[0]);
            } else {
                for (color, side) in dot.into_iter().zip([-1.0, 1.0]) {
                    let half: Vec<Pos2> = (0..=12)
                        .map(|i| {
                            let turn = i as f32 / 12.0 * std::f32::consts::PI;
                            center + Vec2::new(side * turn.sin(), -turn.cos()) * radius
                        })
                        .collect();
                    ui.painter()
                        .add(Shape::convex_polygon(half, color, Stroke::NONE));
                }
            }
            ui.label(dim(text).size(11.0));
        });
}

/// Width of the dot leading an ability's chip.
const CHIP_DOT: f32 = 7.0;

/// A small bordered tag naming the protocol a light is reached by.
fn badge(ui: &mut egui::Ui, text: &str) {
    egui::Frame::new()
        .stroke(Stroke::new(1.0, theme::border()))
        .inner_margin(egui::Margin::symmetric(4, 0))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(10.0).strong().color(theme::text()));
        });
}

/// A lane height dragged to, as saved: whole points within those offered.
fn lane_height_of(height: f32) -> u16 {
    // Clamped first, so the cast cannot overflow.
    height.round().clamp(
        f32::from(*LANE_HEIGHTS.start()),
        f32::from(*LANE_HEIGHTS.end()),
    ) as u16
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{Color, Fixture, Preset};

    #[test]
    fn lane_heights_are_saved_whole_and_in_range() {
        assert_eq!(lane_height_of(80.4), 80);
        assert_eq!(lane_height_of(1.0), *LANE_HEIGHTS.start());
        assert_eq!(lane_height_of(9000.0), *LANE_HEIGHTS.end());
    }

    fn key(frame: u32, intensity: f32) -> Key {
        Key {
            frame,
            look: Look {
                intensity,
                color: None,
            },
            fade: Fade::Linear,
        }
    }

    fn light(id: u32) -> Light {
        Light {
            id,
            name: "Key".into(),
            rest: None,
            output: Output::Dmx(Fixture {
                channels: Preset::Dimmer.channels(),
                ..Fixture::default()
            }),
        }
    }

    fn project_with_lights(count: usize) -> (tempfile::TempDir, Project) {
        let dir = tempfile::tempdir().unwrap();
        let mut project = Project::create(
            &dir.path().join("Film"),
            "Film",
            crate::project::FrameRate::default(),
        )
        .unwrap();
        for _ in 0..count {
            project.add_light(light(0)).unwrap();
        }
        (dir, project)
    }

    #[test]
    fn a_key_edited_in_its_details_never_lands_on_another() {
        let mut lighting = ShotLighting::default();
        lighting.set_key(1, key(1, 10.0));
        lighting.set_key(1, key(5, 50.0));
        let mut tab = LightingTab::default();
        tab.select_only(1, 1);

        // Typed onto the key on frame 5: the new intensity is kept, on the
        // frame it was on.
        tab.edit_key(&lighting, 1, key(1, 10.0), key(5, 20.0));
        let held: Vec<(u32, Key)> = tab.held.iter().map(|h| (h.from, h.key)).collect();
        assert_eq!(held, [(1, key(1, 20.0))]);
        assert_eq!(tab.key, Some(1));

        // Typed onto a free frame, it moves there, still selected.
        tab.edit_key(&lighting, 1, key(1, 20.0), key(3, 20.0));
        let held: Vec<(u32, Key)> = tab.held.iter().map(|h| (h.from, h.key)).collect();
        assert_eq!(held, [(1, key(3, 20.0))]);
        assert_eq!(tab.key, Some(3));
        assert!(tab.picked.contains(&(1, 3)) && !tab.picked.contains(&(1, 1)));
    }

    #[test]
    fn key_changes_are_undone_and_redone_in_turn() {
        let (_dir, mut project) = project_with_lights(1);
        let scene = project.add_scene("Scene").unwrap();
        let shot = project.add_shot(scene, "Shot").unwrap();
        let take = project.add_take(shot).unwrap();
        project.set_active(Some(take)).unwrap();
        let light = project.lights()[0].id;
        let ctx = egui::Context::default();
        // No camera: the test must not depend on the hardware it runs on.
        let mut cameras = Cameras::with_backends(&ctx, None, Vec::new());
        let mut remembered = Remembered::default();
        let mut tab = LightingTab::default();
        // Draws the tab once with `commands` given, as the shortcuts and the
        // transport bar's buttons give them.
        let mut frame = |tab: &mut LightingTab, project: &mut Project, commands: &[Command]| {
            tab.commands.extend_from_slice(commands);
            let mut errors = Vec::new();
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                tab.ui(
                    ui,
                    project,
                    &mut cameras,
                    &HomeAssistantSettings::default(),
                    &mut errors,
                    &mut remembered,
                );
            });
            output.textures_delta.clear();
            assert!(errors.is_empty(), "{errors:?}");
        };
        frame(&mut tab, &mut project, &[]);

        // A key put on frame 3, then made brighter: two changes.
        let mut errors = Vec::new();
        for (from, intensity) in [(None, 40.0), (Some(3), 80.0)] {
            let saved = project.shot(shot).unwrap().lighting().clone();
            let change = Change::Key {
                light,
                from,
                key: key(3, intensity),
            };
            tab.apply(&mut project, shot, &saved, vec![change], &mut errors);
        }
        assert!(errors.is_empty(), "{errors:?}");
        let on_three = |project: &Project| {
            let lighting = project.shot(shot).unwrap().lighting();
            lighting.key(light, 3).map(|key| key.look.intensity)
        };
        assert_eq!(on_three(&project), Some(80.0));

        frame(&mut tab, &mut project, &[Command::LightingUndo]);
        assert_eq!(on_three(&project), Some(40.0));
        frame(&mut tab, &mut project, &[Command::LightingUndo]);
        assert_eq!(on_three(&project), None);
        // Nothing left to undo.
        frame(&mut tab, &mut project, &[Command::LightingUndo]);
        assert_eq!(on_three(&project), None);
        frame(&mut tab, &mut project, &[Command::LightingRedo]);
        assert_eq!(on_three(&project), Some(40.0));
        frame(&mut tab, &mut project, &[Command::LightingRedo]);
        assert_eq!(on_three(&project), Some(80.0));
        // The key that changed is selected, at the playhead.
        assert_eq!((tab.selected, tab.key), (Some(light), Some(3)));
        assert_eq!(tab.playhead, 2);
        // And undone again after the redo.
        frame(&mut tab, &mut project, &[Command::LightingUndo]);
        assert_eq!(on_three(&project), Some(40.0));
    }

    #[test]
    fn a_key_is_never_moved_onto_another() {
        let mut lighting = ShotLighting::default();
        lighting.set_key(1, key(1, 10.0));
        lighting.set_key(1, key(5, 50.0));
        assert!(!put_key(&mut lighting, 1, Some(1), key(5, 20.0)));
        assert_eq!(lighting.key(1, 5).unwrap().look.intensity, 50.0);
        assert!(put_key(&mut lighting, 1, Some(1), key(3, 20.0)));
        let frames: Vec<u32> = lighting.keys(1).iter().map(|k| k.frame).collect();
        assert_eq!(frames, [3, 5]);
    }

    #[test]
    fn keys_move_together_but_never_onto_others() {
        let mut lighting = ShotLighting::default();
        for frame in [2, 3, 6] {
            lighting.set_key(1, key(frame, 50.0));
        }
        lighting.set_key(2, key(4, 50.0));
        let keys = vec![(1, key(2, 50.0)), (1, key(3, 50.0)), (2, key(4, 50.0))];
        let dims = |_| true;
        // Each key moves past where another of the moving keys was.
        let moved = shifted(&lighting, &keys, 1, 10.0, dims).unwrap();
        let frames: Vec<KeyId> = moved.iter().map(|(l, k)| (*l, k.frame)).collect();
        assert_eq!(frames, [(1, 3), (1, 4), (2, 5)]);
        assert!(moved.iter().all(|(_, k)| k.look.intensity == 60.0));
        // Frame 3 lands on the key on frame 6.
        assert!(shifted(&lighting, &keys, 3, 0.0, dims).is_none());
        // And never before the first frame.
        assert!(shifted(&lighting, &keys, -2, 0.0, dims).is_none());
        // A light that does not dim is on or off.
        let off = shifted(&lighting, &keys, 0, -30.0, |_| false).unwrap();
        assert!(off.iter().all(|(_, k)| k.look.intensity == 0.0));
    }

    #[test]
    fn keys_are_copied_as_text_and_pasted_at_the_playhead() {
        let keys = vec![
            (
                1,
                Key {
                    fade: Fade::SlowIn,
                    ..key(10, 30.0)
                },
            ),
            (1, key(14, 80.0)),
            (2, key(12, 50.0)),
        ];
        let text = keys_to_text(&keys);
        assert!(text.starts_with(CLIPBOARD_HEADER), "{text}");
        let clip = keys_from_text(&text).unwrap();
        let frames: Vec<u32> = clip.keys(1).iter().map(|k| k.frame).collect();
        assert_eq!(frames, [1, 5]);
        assert_eq!(clip.keys(1)[0].fade, Fade::SlowIn);
        assert_eq!(clip.keys(2)[0].frame, 3);
        // Other text is never taken for keys.
        assert!(keys_from_text("[[tracks]]\nlight = 1").is_none());
        assert!(keys_from_text("hello").is_none());

        let (_dir, project) = project_with_lights(2);
        let mut tab = LightingTab {
            playhead: 19,
            ..LightingTab::default()
        };
        let mut changes = Vec::new();
        tab.paste(&text, &project, &mut changes);
        let Change::Keys { put, remove } = &changes[0] else {
            panic!("keys");
        };
        assert!(remove.is_empty());
        let pasted: Vec<KeyId> = put.iter().map(|(l, k)| (*l, k.frame)).collect();
        assert_eq!(pasted, [(1, 20), (1, 24), (2, 22)]);
        assert_eq!(tab.picked.len(), 3);

        // One light's keys go onto the selected light, as it can show them.
        let one = keys_to_text(&[(
            1,
            Key {
                look: Look {
                    intensity: 40.0,
                    color: Some(Color::Kelvin(3_200)),
                },
                ..key(7, 0.0)
            },
        )]);
        tab.selected = Some(2);
        tab.playhead = 0;
        let mut changes = Vec::new();
        tab.paste(&one, &project, &mut changes);
        let Change::Keys { put, .. } = &changes[0] else {
            panic!("keys");
        };
        assert_eq!(put[0].0, 2);
        assert_eq!(put[0].1.frame, 1);
        assert_eq!(put[0].1.look.color, None, "a dimmer takes no color");
    }

    #[test]
    fn new_keys_look_as_the_light_does_there() {
        let mut lighting = ShotLighting::default();
        lighting.set_key(1, key(1, 0.0));
        lighting.set_key(1, key(11, 100.0));
        let tab = LightingTab {
            playhead: 5,
            ..LightingTab::default()
        };
        let Change::Key { key, from, .. } = tab.new_key(&light(1), &lighting) else {
            panic!("a key");
        };
        assert_eq!(from, None);
        assert_eq!(key.frame, 6);
        assert!((key.look.intensity - 50.0).abs() < 1e-3);
        // Without keys, the light's own look.
        let Change::Key { key, .. } = tab.new_key(&light(2), &ShotLighting::default()) else {
            panic!("a key");
        };
        assert_eq!(key.look.intensity, MAX_INTENSITY);
    }

    #[test]
    fn playback_runs_to_the_end_of_the_shot_and_starts_over() {
        let span = Span {
            keys: 30,
            take: 12,
            planned: 0,
        };
        let mut tab = LightingTab {
            playhead: 4,
            ..LightingTab::default()
        };
        tab.run(Command::PlayLighting, span);
        assert_eq!(tab.playing.map(|(from, _)| from), Some(4));
        assert_eq!(tab.play_frames, 26);
        tab.run(Command::PlayLighting, span);
        assert!(tab.playing.is_none());
        tab.run(Command::LightingLast, span);
        assert_eq!(tab.playhead, 29);
        tab.run(Command::PlayLighting, span);
        assert_eq!(tab.playing.map(|(from, _)| from), Some(0));
    }

    #[test]
    fn shortcuts_edit_the_selected_keys() {
        let mut lighting = ShotLighting::default();
        lighting.set_key(1, key(4, 60.0));
        lighting.set_key(1, key(9, 20.0));
        lighting.set_key(2, key(4, 10.0));
        let (_dir, project) = project_with_lights(2);
        let mut tab = LightingTab::default();
        tab.select_only(1, 4);
        let mut changes = Vec::new();
        tab.edit_selected(Command::LightingLater, &project, &lighting, &mut changes);
        let Change::Keys { remove, put } = &changes[0] else {
            panic!("keys");
        };
        assert_eq!(remove, &[(1, 4)]);
        assert_eq!(put[0].1.frame, 5);
        assert_eq!(tab.key, Some(5));

        // Every key, then all of them removed together.
        tab.edit_selected(
            Command::LightingSelectAll,
            &project,
            &lighting,
            &mut changes,
        );
        assert_eq!(tab.picked.len(), 3);
        tab.edit_selected(Command::LightingRemove, &project, &lighting, &mut changes);
        let Change::Keys { remove, put } = &changes[1] else {
            panic!("keys");
        };
        assert_eq!(remove.len(), 3);
        assert!(put.is_empty());

        tab.edit_selected(Command::LightingDeselect, &project, &lighting, &mut changes);
        assert!(tab.picked.is_empty());
        assert_eq!((tab.selected.is_some(), tab.key), (true, None));
        tab.edit_selected(Command::LightingDeselect, &project, &lighting, &mut changes);
        assert_eq!(tab.selected, None);
    }

    #[test]
    fn the_playhead_goes_from_key_to_key() {
        let mut lighting = ShotLighting::default();
        lighting.set_key(1, key(4, 60.0));
        lighting.set_key(1, key(9, 20.0));
        lighting.set_key(2, key(6, 10.0));
        let mut tab = LightingTab::default();
        tab.go_to_key(&lighting, true);
        assert_eq!(tab.playhead, 3);
        tab.go_to_key(&lighting, true);
        assert_eq!(tab.playhead, 5, "any light's without one selected");
        tab.selected = Some(1);
        tab.go_to_key(&lighting, true);
        assert_eq!(tab.playhead, 8);
        assert_eq!(tab.picked, BTreeSet::from([(1, 9)]));
        tab.go_to_key(&lighting, true);
        assert_eq!(tab.playhead, 8, "no key after the last");
        tab.go_to_key(&lighting, false);
        assert_eq!(tab.playhead, 3);
    }

    #[test]
    fn toggling_keeps_a_key_shown() {
        let mut tab = LightingTab::default();
        tab.select_only(1, 4);
        tab.toggle_key(2, 8);
        assert_eq!((tab.selected, tab.key), (Some(2), Some(8)));
        tab.toggle_key(2, 8);
        assert_eq!((tab.selected, tab.key), (Some(1), Some(4)));
        assert_eq!(tab.picked.len(), 1);
    }

    #[test]
    fn a_frame_falls_in_the_fade_from_the_key_on_or_before_it() {
        let mut lighting = ShotLighting::default();
        for frame in [5, 10, 20] {
            lighting.set_key(1, key(frame, 50.0));
        }
        let ends = |frame| gap_at(&lighting, 1, frame).map(|gap| (gap.from.frame, gap.to.frame));
        assert_eq!(ends(4), None);
        assert_eq!(ends(5), Some((5, 10)));
        assert_eq!(ends(9), Some((5, 10)));
        assert_eq!(ends(10), Some((10, 20)));
        assert_eq!(ends(20), None);
        // A key's fades: into it from the key before, out of it to the next.
        let (into, out) = key_gaps(&lighting, 1, 10);
        assert_eq!(into.map(|gap| gap.from.frame), Some(5));
        assert_eq!(out.map(|gap| gap.to.frame), Some(20));
        let (into, out) = key_gaps(&lighting, 1, 5);
        assert!(into.is_none() && out.is_some());
    }

    #[test]
    fn a_key_shows_the_fade_picked_or_the_one_it_has() {
        assert_eq!(shown_side(Side::In, true, true), Side::In);
        // The last key shows the fade into it, and the first the one out.
        assert_eq!(shown_side(Side::Out, true, false), Side::In);
        assert_eq!(shown_side(Side::In, false, true), Side::Out);
        assert_eq!(shown_side(Side::Out, false, false), Side::Out);
    }

    #[test]
    fn the_fade_menus_set_the_fade_shown() {
        let mut lighting = ShotLighting::default();
        for frame in [5, 10, 20] {
            lighting.set_key(1, key(frame, 50.0));
        }
        let mut tab = LightingTab {
            selected: Some(1),
            playhead: 13,
            ..LightingTab::default()
        };
        let froms = |tab: &LightingTab| -> Vec<u32> {
            tab.fade_targets(&lighting)
                .iter()
                .map(|(_, key)| key.frame)
                .collect()
        };
        // With no key selected, the fade the playhead is in.
        assert_eq!(froms(&tab), [10]);
        // With a key selected, the fade out of it, or into it once picked,
        // which is held by the key before.
        tab.select_only(1, 10);
        assert_eq!(froms(&tab), [10]);
        tab.side = Side::In;
        assert_eq!(froms(&tab), [5]);
        // The last key, with no fade out of it, shows the one into it.
        tab.select_only(1, 20);
        tab.side = Side::Out;
        assert_eq!(froms(&tab), [10]);
        // Every selected key's own fade, with several selected.
        tab.select_keys(BTreeSet::from([(1, 5), (1, 20)]));
        assert_eq!(froms(&tab), [5, 20]);
    }

    #[test]
    fn the_follow_button_turns_following_on_and_off() {
        use crate::ui_test::{click, named};
        let (_dir, mut project) = project_with_lights(1);
        let scene = project.add_scene("Scene").unwrap();
        let shot = project.add_shot(scene, "Shot").unwrap();
        let take = project.add_take(shot).unwrap();
        project.set_active(Some(take)).unwrap();
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        // No camera: the test must not depend on the hardware it runs on.
        let mut cameras = Cameras::with_backends(&ctx, None, Vec::new());
        let mut remembered = Remembered::default();
        let mut tab = LightingTab::default();
        let mut time = 0.0;
        let mut pass = |tab: &mut LightingTab, remembered: &mut Remembered, events| {
            time += 0.05;
            let input = egui::RawInput {
                time: Some(time),
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 720.0))),
                events,
                ..Default::default()
            };
            let mut errors = Vec::new();
            let mut output = ctx.run_ui(input, |ui| {
                tab.ui(
                    ui,
                    &mut project,
                    &mut cameras,
                    &HomeAssistantSettings::default(),
                    &mut errors,
                    remembered,
                );
            });
            output.textures_delta.clear();
            assert!(errors.is_empty(), "{errors:?}");
            output
        };
        let follow = t!("lighting-follow");
        let shown = pass(&mut tab, &mut remembered, Vec::new());
        assert!(remembered.follow);
        assert_eq!(named(&ctx, &shown, &follow).on, Some(true));

        for events in click(named(&ctx, &shown, &follow).rect.center()) {
            pass(&mut tab, &mut remembered, events);
        }
        // The lights stay as they are, and the choice is kept (LT8).
        assert!(!remembered.follow);
        assert!(tab.followed().is_none());
        let shown = pass(&mut tab, &mut remembered, Vec::new());
        assert_eq!(named(&ctx, &shown, &follow).on, Some(false));

        for events in click(named(&ctx, &shown, &follow).rect.center()) {
            pass(&mut tab, &mut remembered, events);
        }
        assert!(remembered.follow);
        assert!(tab.followed().is_some());
    }

    #[test]
    fn the_lights_follow_only_while_asked() {
        let mut tab = LightingTab {
            playhead: 9,
            shown: Some(ShotLighting::default()),
            ..LightingTab::default()
        };
        assert_eq!(tab.followed().map(|(frame, _)| frame), Some(10));
        tab.follow = false;
        assert!(tab.followed().is_none());
    }
}
