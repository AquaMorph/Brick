//! The Animation tab: live view with onion skinning or the difference from
//! the previous frame (AT8, AT18), composition guides (AT20), capture, the
//! timeline, frame edits with undo, playback, and the transport bar and ruler
//! (W5, AT1-AT20, K1, K2).

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Align2, Color32, FontId, Layout, Pos2, Rect, RichText, Sense, Stroke, Vec2,
};

use serde::{Deserialize, Serialize};

use crate::camera::{Cameras, Connection};
use crate::cinematography::{fit, placeholder, spinner};
use crate::controls::{BUTTON_HEIGHT, Icon, PICK_WIDTH, ToolButton};
use crate::countdown::{self, Countdown};
use crate::difference::{self, Difference};
use crate::direct::dim;
use crate::guides::{self, Guides, GuidesControl};
use crate::images::{self, Image, Images};
use crate::keymap::{self, Command, Group};
use crate::project::{Preview, Project, ShotKey, TakeId, TrashedImage};
use crate::theme;

/// Size of a frame in the timeline at its widest, the default width.
const THUMB_SIZE: Vec2 = Vec2::new(108.0, 72.0);
/// The widths the timeline's frames can be set to, narrower to fit more
/// frames in view (AT21).
pub const FRAME_WIDTHS: std::ops::RangeInclusive<u16> = 32..=THUMB_SIZE.x as u16;
/// Width of the slider that sets the width of the timeline's frames.
const FRAME_WIDTH_SLIDER: f32 = 120.0;
/// Width of the gap between frames, which can be clicked to move the capture
/// point there (AT13) or dropped on to move a frame there (AT10).
const GAP_WIDTH: f32 = 12.0;
/// Height of the ruler above the frames in the timeline (AT16).
const RULER_HEIGHT: f32 = 18.0;
/// Size of the frame numbers on the timeline's ruler.
const RULER_FONT: f32 = 10.5;
/// Height of a card in the timeline: its part of the ruler over its image.
const CARD_HEIGHT: f32 = RULER_HEIGHT + THUMB_SIZE.y;
/// Height of the timeline panel's content: the frame edit controls, the
/// cards, and the scroll bar below them.
const TIMELINE_HEIGHT: f32 = BUTTON_HEIGHT + 6.0 + CARD_HEIGHT + theme::SCROLL_BAR_SPACE;
/// Height of the transport bar's content (AT14).
const TRANSPORT_HEIGHT: f32 = 36.0;
/// Width of the play button, wider than the other transport buttons.
const PLAY_WIDTH: f32 = 40.0;
/// Width of the capture button, which keeps its size while capturing.
const CAPTURE_WIDTH: f32 = 132.0;
/// Space between the groups of controls in the transport bar.
const BAR_GROUP_GAP: f32 = 20.0;
/// Size of a frame count the user can drag or type (AT7, AT8).
const COUNT_SIZE: Vec2 = Vec2::new(76.0, 22.0);
/// Longest side of a timeline thumbnail, in pixels.
const THUMB_SIDE: u32 = 256;
/// Longest side of a frame decoded for playback and onion skinning. Playback
/// must keep the project frame rate, so it never uses full resolution frames
/// (AT5).
const PLAY_SIDE: u32 = 1280;
/// The most frames onion skinning can show (AT8).
const MAX_ONION_FRAMES: usize = 5;
/// The most recent frames playback can be limited to (AT7).
const MAX_LIMIT_FRAMES: usize = 9999;
/// How strongly onion skin frames can show over live view (AT8).
const ONION_OPACITY: std::ops::RangeInclusive<f32> = 0.1..=0.9;
/// The onion skin opacity at first, and after a double click on its slider:
/// the middle of its range.
const DEFAULT_ONION_OPACITY: f32 = 0.5;
/// How much fainter each older onion skin frame is than the one after it.
const ONION_FALLOFF: f32 = 0.6;

/// Width of the overlays listed in the overlay menu.
const OVERLAY_MENU_WIDTH: f32 = 180.0;

/// What the tab keeps in the application settings rather than the project
/// (P11).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Remembered {
    /// Whether the timeline is collapsed (AT17).
    pub timeline_collapsed: bool,
    /// The overlay last picked, shown when the overlay is turned on (AT18).
    pub overlay: Overlay,
    /// The width of the timeline's frames, within `FRAME_WIDTHS` (AT21).
    pub frame_width: u16,
}

impl Default for Remembered {
    fn default() -> Self {
        Self {
            timeline_collapsed: false,
            overlay: Overlay::default(),
            frame_width: *FRAME_WIDTHS.end(),
        }
    }
}

/// What is shown over live view while the overlay is on (AT8, AT18).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Overlay {
    #[default]
    Onion,
    Difference,
}

impl Overlay {
    const ALL: [Overlay; 2] = [Overlay::Onion, Overlay::Difference];

    fn icon(self) -> Icon {
        match self {
            Overlay::Onion => Icon::Onion,
            Overlay::Difference => Icon::Difference,
        }
    }

    fn label(self) -> String {
        match self {
            Overlay::Onion => t!("anim-onion"),
            Overlay::Difference => t!("anim-difference"),
        }
    }

    fn hint(self) -> String {
        match self {
            Overlay::Onion => t!("anim-onion-hint"),
            Overlay::Difference => t!("anim-difference-hint"),
        }
    }
}

/// Requests from the tab that the app carries out.
pub enum Action {
    /// Capture a frame into the active take at this timeline position (AT2,
    /// AT13).
    Capture { at: usize },
}

/// What the viewer shows when nothing is playing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum View {
    #[default]
    Live,
    /// A captured frame, by timeline position (AT9).
    Frame(usize),
}

/// One change to a take's frame order, kept so it can be undone (AT11).
struct Edit {
    before: Vec<u32>,
    after: Vec<u32>,
    /// Images moved to the trash by the last time this edit was done or
    /// undone, put back when it is undone or redone.
    trashed: Vec<TrashedImage>,
}

/// The undo and redo history of the active take (AT11).
#[derive(Default)]
struct History {
    undo: Vec<Edit>,
    redo: Vec<Edit>,
}

impl History {
    fn push(&mut self, edit: Edit) {
        self.undo.push(edit);
        self.redo.clear();
    }
}

/// Frames playing back, or being decoded so they can (AT6).
struct Playback {
    /// Image numbers in playback order, holds included.
    frames: Vec<u32>,
    /// Timeline position of the first frame.
    first: usize,
    preview: Preview,
    /// What plays after the captured frames.
    end: End,
    /// When the first frame was shown. `None` while frames are decoding.
    started: Option<Instant>,
}

impl Playback {
    fn len(&self) -> usize {
        self.frames.len() + usize::from(self.end != End::Nothing)
    }
}

/// What plays after the captured frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum End {
    Nothing,
    /// Live view (AT4). It is drawn from the camera as it plays, not kept
    /// from when playback started, so a change made while looping shows
    /// straight away.
    Live,
    /// A black frame, so each pass of a loop is easy to tell apart, held
    /// when playback finishes (AT7).
    Black,
}

/// The black frame a finished playback ended on (AT7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Black {
    /// Its timeline position: the capture point.
    at: usize,
    /// The frame played before it, whose size it takes.
    last: Option<FrameKey>,
}

/// The position in a clip of `len` frames to show `elapsed` after it
/// started, or `None` once a clip that does not loop has finished (AT6,
/// AT7). Timing comes only from the clock, never from how often the UI
/// draws, so a slow redraw skips a frame instead of slowing playback down.
pub(crate) fn position(elapsed: Duration, fps: u32, len: usize, looping: bool) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let index = (elapsed.as_secs_f64() * f64::from(fps)).floor() as usize;
    if index < len {
        Some(index)
    } else if looping {
        Some(index % len)
    } else {
        None
    }
}

/// The timeline positions `first..end` to play from a take of `len` frames
/// with the capture point at `point`, and whether the live view frame plays
/// after them. Playback starts at the `selected` frame when there is one
/// (AT19), otherwise at the start of the take or of the last `limit` frames
/// (AT7). It ends at the capture point and the live view frame (AT4), or at
/// the end of the take when the selected frame is past the capture point.
pub(crate) fn play_range(
    len: usize,
    point: usize,
    selected: Option<usize>,
    limit: Option<usize>,
) -> (usize, usize, bool) {
    let point = point.min(len);
    match selected {
        Some(i) if i < point => (i, point, true),
        Some(i) if i < len => (i, len, false),
        _ => (limit.map_or(0, |n| point.saturating_sub(n)), point, true),
    }
}

/// What plays after the captured frames, when playback ends at the capture
/// point (`at_point`). The default playback ends on what the camera sees, so
/// the next frame can be judged before it is captured (AT4), when there is a
/// camera frame (`live`). Playing the last frames can end on `black` instead
/// (AT7), which needs no camera, so it plays in high resolution too.
pub(crate) fn play_end(at_point: bool, black: bool, preview: Preview, live: bool) -> End {
    if !at_point {
        End::Nothing
    } else if black {
        End::Black
    } else if matches!(preview, Preview::Low) && live {
        End::Live
    } else {
        End::Nothing
    }
}

/// How long until the frame after the one at `elapsed` is due.
pub(crate) fn until_next(elapsed: Duration, fps: u32) -> Duration {
    let index = (elapsed.as_secs_f64() * f64::from(fps)).floor();
    Duration::from_secs_f64((index + 1.0) / f64::from(fps)).saturating_sub(elapsed)
}

pub struct AnimationTab {
    /// The take everything below belongs to, by its shot's key and its take
    /// number, so the tab resets when another take becomes active.
    take: Option<(ShotKey, u32)>,
    view: View,
    /// Where the next capture is inserted. `None` is the end (AT13).
    capture_at: Option<usize>,
    /// Whether the overlay picked in `overlay` is shown over live view.
    overlay_on: bool,
    overlay: Overlay,
    onion_frames: usize,
    onion_opacity: f32,
    /// The difference view's frames, while it is shown (AT18).
    difference: Option<Difference>,
    /// The guides' toggle and menu. The guides themselves are the
    /// project's (AT20).
    guides: GuidesControl,
    looping: bool,
    limit: bool,
    limit_frames: usize,
    /// Whether playback ends on black instead of live view (AT7).
    end_black: bool,
    /// The black frame playback ended on, held in the viewer until the
    /// user does something else (AT7).
    black: Option<Black>,
    high_res: bool,
    history: History,
    playback: Option<Playback>,
    frames: FrameCache,
    images: Images,
    commands: Vec<Command>,
    /// Scroll the timeline to the frame being shown.
    follow: bool,
    /// The frame width while its slider is dragged, saved when it is let go
    /// (AT21).
    frame_width_drag: Option<u16>,
    /// A drag out of a frame's hold handle, adding holds (AT22).
    hold_drag: Option<HoldDrag>,
    /// The seconds a capture waits, picked in Settings (F26).
    capture_delay: u8,
    /// A capture waiting for its delay to run out (F26).
    countdown: Option<Countdown>,
}

impl Default for AnimationTab {
    fn default() -> Self {
        Self {
            take: None,
            view: View::Live,
            capture_at: None,
            overlay_on: false,
            overlay: Overlay::default(),
            onion_frames: 1,
            onion_opacity: DEFAULT_ONION_OPACITY,
            difference: None,
            guides: GuidesControl::default(),
            looping: false,
            limit: false,
            limit_frames: 12,
            end_black: false,
            black: None,
            high_res: false,
            history: History::default(),
            playback: None,
            frames: FrameCache::default(),
            images: Images::default(),
            commands: Vec::new(),
            follow: false,
            frame_width_drag: None,
            hold_drag: None,
            capture_delay: 0,
            countdown: None,
        }
    }
}

impl AnimationTab {
    /// Reads the tab's keyboard shortcuts before any widget can react to the
    /// keys, so they work without focusing a control (K1). Nothing is read
    /// while a text field has focus, or while a menu is open so its own keys
    /// keep working.
    pub fn read_keys(&mut self, ctx: &egui::Context) {
        if ctx.text_edit_focused() || egui::Popup::is_any_open(ctx) {
            return;
        }
        let keymap = keymap::current(ctx);
        let found = ctx.input_mut(|input| {
            keymap.consume(input, |command, _| command.group() == Group::Animation)
        });
        for (command, repeat) in found {
            if !repeat || command.repeats() {
                self.commands.push(command);
            }
        }
    }

    /// Forgets the undo and redo history, for example once the trash it
    /// restores images from has been emptied (AT11, P8).
    pub fn clear_history(&mut self) {
        self.history = History::default();
    }

    /// Stops playback, and a capture counting down, for example when
    /// another tab is shown (F9, F26).
    pub fn stop(&mut self) {
        self.halt();
        self.commands.clear();
        self.countdown = None;
    }

    /// The seconds a capture waits before it is taken (F26).
    pub fn set_capture_delay(&mut self, seconds: u8) {
        self.capture_delay = seconds;
    }

    /// Records a frame captured into `take` at position `at`, so the capture
    /// can be undone, and moves the capture point after it (AT11, AT13).
    pub fn captured(
        &mut self,
        project: &Project,
        take: TakeId,
        at: usize,
        before: Vec<u32>,
        after: Vec<u32>,
    ) {
        if self.take != take_key(project, take) {
            return;
        }
        self.history.push(Edit {
            before,
            after,
            trashed: Vec::new(),
        });
        if self.capture_at.is_some() {
            self.capture_at = Some(at + 1);
        }
        self.view = View::Live;
        self.follow = true;
    }

    /// Draws the tab. `remembered` holds what the tab keeps in the
    /// application settings, which the tab changes when the user asks.
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        project: &mut Project,
        cameras: &mut Cameras,
        errors: &mut Vec<String>,
        actions: &mut Vec<Action>,
        remembered: &mut Remembered,
    ) {
        let Some(take) = project.active() else {
            if self.take.is_some() {
                self.reset(None);
            }
            ui.centered_and_justified(|ui| {
                ui.label(dim(t!("anim-no-take")).size(16.0));
            });
            return;
        };
        let key = take_key(project, take);
        if key != self.take {
            self.reset(key);
        }
        let ctx = ui.ctx().clone();
        self.frames.receive(&ctx);
        self.overlay = remembered.overlay;
        let frame_width = &mut remembered.frame_width;
        let collapsed = &mut remembered.timeline_collapsed;

        for command in std::mem::take(&mut self.commands) {
            if command == Command::Timeline {
                *collapsed = !*collapsed;
                // Expanding shows the frame in the viewer.
                self.follow |= !*collapsed;
                continue;
            }
            self.command(command, project, take, cameras, errors, actions);
        }
        self.clamp(project, take);
        if self.countdown.is_some_and(|c| c.done(&ctx)) {
            self.countdown = None;
            self.take_capture(project, take, cameras, errors, actions);
        }
        let fps = project.frame_rate().fps();
        let playing = self.advance(&ctx, fps);
        let shown = self.shown(playing, frame_count(project, take));

        // The timeline, its frame edit controls with it, slides away
        // entirely when collapsed (AT17).
        let hidden = egui::Panel::bottom("animation_timeline_collapsed")
            .resizable(false)
            .show_separator_line(false)
            .exact_size(0.0)
            .frame(egui::Frame::NONE);
        let full = egui::Panel::bottom("animation_timeline")
            .resizable(false)
            .exact_size(TIMELINE_HEIGHT + 2.0 * f32::from(PANEL_MARGIN))
            .frame(timeline_frame());
        let mut expanded = !*collapsed;
        egui::Panel::show_switched(ui, &mut expanded, hidden, full, |ui, expanded| {
            if expanded {
                self.timeline(ui, project, take, cameras, errors, shown, frame_width);
            }
        });

        let len = frame_count(project, take);
        // The guides are the project's, shared with the Cinematography tab
        // (AT20).
        let saved = project.guides();
        let mut guides = saved;
        egui::Panel::bottom("animation_transport")
            .resizable(false)
            .show_separator_line(false)
            .exact_size(TRANSPORT_HEIGHT + 2.0 * f32::from(BAR_MARGIN))
            .frame(transport_frame())
            .show(ui, |ui| {
                self.transport(ui, fps, len, shown, cameras, !*collapsed, &mut guides)
            });
        if guides != saved
            && let Err(e) = project.set_guides(guides)
        {
            errors.push(t!("error-save-guides", error = e.to_string()));
        }

        egui::CentralPanel::no_frame()
            .frame(viewer_frame())
            .show(ui, |ui| self.viewer(ui, project, take, cameras, playing));
        remembered.overlay = self.overlay;
        // The difference view's frames are freed while it is not shown.
        if !self.overlay_on || self.overlay != Overlay::Difference {
            self.difference = None;
        }
    }

    /// Stops playback and lets go of the black frame it ended on, so the
    /// viewer shows the view again.
    fn halt(&mut self) {
        self.playback = None;
        self.black = None;
    }

    /// Forgets everything about the previous take.
    fn reset(&mut self, take: Option<(ShotKey, u32)>) {
        self.take = take;
        self.view = View::Live;
        self.capture_at = None;
        self.countdown = None;
        self.history = History::default();
        self.halt();
        self.frames = FrameCache::default();
        self.images = Images::default();
        // Open on the capture point, where animating carries on.
        self.follow = true;
    }

    /// Keeps the view and capture point inside the timeline after it changed.
    fn clamp(&mut self, project: &Project, take: TakeId) {
        let len = frame_count(project, take);
        if let View::Frame(i) = self.view
            && i >= len
        {
            self.view = if len == 0 {
                View::Live
            } else {
                View::Frame(len - 1)
            };
        }
        if self.capture_at.is_some_and(|at| at >= len) {
            self.capture_at = None;
        }
    }

    /// Where the next capture goes (AT13).
    fn capture_point(&self, len: usize) -> usize {
        self.capture_at.map_or(len, |at| at.min(len))
    }

    #[allow(clippy::too_many_arguments)]
    fn command(
        &mut self,
        command: Command,
        project: &mut Project,
        take: TakeId,
        cameras: &mut Cameras,
        errors: &mut Vec<String>,
        actions: &mut Vec<Action>,
    ) {
        let len = frame_count(project, take);
        let point = self.capture_point(len);
        // Doing anything else stops a capture counting down (F26).
        if command != Command::Capture {
            self.countdown = None;
        }
        match command {
            Command::Capture => self.capture(project, take, cameras, errors, actions),
            Command::PlayStop => {
                if self.playback.is_some() {
                    self.halt();
                } else {
                    self.black = None;
                    self.play(project, take, cameras);
                }
            }
            Command::Previous => {
                self.halt();
                self.view = match self.view {
                    View::Live if point > 0 => View::Frame(point - 1),
                    View::Frame(i) if i > 0 => View::Frame(i - 1),
                    view => view,
                };
                self.follow = true;
            }
            Command::Next => {
                self.halt();
                self.view = match self.view {
                    View::Frame(i) if i + 1 < len => View::Frame(i + 1),
                    View::Frame(_) => View::Live,
                    View::Live => View::Live,
                };
                self.follow = true;
            }
            Command::First | Command::Last if len > 0 => {
                self.halt();
                self.view = View::Frame(if command == Command::First {
                    0
                } else {
                    len - 1
                });
                self.follow = true;
            }
            Command::First | Command::Last => {}
            Command::Live => {
                self.halt();
                self.view = View::Live;
                self.follow = true;
            }
            Command::Remove => {
                if let View::Frame(i) = self.view {
                    self.remove(project, take, i, errors);
                }
            }
            Command::Overlay => self.overlay_on = !self.overlay_on,
            Command::Guides => {
                let mut guides = project.guides();
                guides.shown = !guides.shown;
                if let Err(e) = project.set_guides(guides) {
                    errors.push(t!("error-save-guides", error = e.to_string()));
                }
            }
            Command::Loop => self.looping = !self.looping,
            Command::HighRes => {
                self.high_res = !self.high_res;
                self.halt();
            }
            Command::Undo => self.undo(project, take, errors),
            Command::Redo => self.redo(project, take, errors),
            // Handled in `ui`, which holds whether the timeline is collapsed.
            Command::Timeline => {}
            // Not the Animation tab's.
            _ => {}
        }
    }

    /// Captures a frame, or with a delay picked in Settings starts counting
    /// down to it in live view. Capturing again while it counts down stops
    /// it (F26).
    fn capture(
        &mut self,
        project: &Project,
        take: TakeId,
        cameras: &Cameras,
        errors: &mut Vec<String>,
        actions: &mut Vec<Action>,
    ) {
        if !cameras.is_connected() {
            self.countdown = None;
            errors.push(t!("anim-no-camera"));
            return;
        }
        if countdown::press(&mut self.countdown, self.capture_delay) {
            self.take_capture(project, take, cameras, errors, actions);
        } else if self.countdown.is_some() {
            // Counting down in live view, so the set can be seen.
            self.halt();
            self.view = View::Live;
        }
    }

    /// Takes the frame at the capture point as it is now (AT13).
    fn take_capture(
        &mut self,
        project: &Project,
        take: TakeId,
        cameras: &Cameras,
        errors: &mut Vec<String>,
        actions: &mut Vec<Action>,
    ) {
        self.halt();
        if !cameras.is_connected() {
            errors.push(t!("anim-no-camera"));
            return;
        }
        if cameras.is_capturing() {
            return;
        }
        self.view = View::Live;
        let at = self.capture_point(frame_count(project, take));
        actions.push(Action::Capture { at });
    }

    // Frame edits (AT10, AT11)

    /// Changes the frame order and records the change so it can be undone.
    fn edit(
        &mut self,
        project: &mut Project,
        take: TakeId,
        errors: &mut Vec<String>,
        change: impl FnOnce(&mut Vec<u32>),
    ) -> bool {
        let Some(before) = project.take(take).map(|t| t.frames().to_vec()) else {
            return false;
        };
        let mut after = before.clone();
        change(&mut after);
        if after == before {
            return false;
        }
        self.halt();
        match project.set_frames(take, after.clone()) {
            Ok(trashed) => {
                self.history.push(Edit {
                    before,
                    after,
                    trashed,
                });
                true
            }
            Err(e) => {
                errors.push(t!("error-change-frames", error = e.to_string()));
                false
            }
        }
    }

    /// Removes the frame at `index`, moving its image to the trash unless a
    /// hold still shows it (P8).
    fn remove(
        &mut self,
        project: &mut Project,
        take: TakeId,
        index: usize,
        errors: &mut Vec<String>,
    ) {
        let point = self.capture_point(frame_count(project, take));
        if self.edit(project, take, errors, |frames| {
            if index < frames.len() {
                frames.remove(index);
            }
        }) && self.capture_at.is_some()
            && index < point
        {
            self.capture_at = Some(point - 1);
        }
    }

    /// Holds the frame at `index` one frame longer by repeating its image
    /// (AT10).
    fn hold(
        &mut self,
        project: &mut Project,
        take: TakeId,
        index: usize,
        errors: &mut Vec<String>,
    ) {
        let frames = frames_of(project, take);
        let run = run_at(&frames, index, self.capture_point(frames.len()));
        let len = run.len() + 1;
        self.resize_run(project, take, run, len, errors);
    }

    /// Makes the run of a frame and its holds at `run` `len` frames long,
    /// adding or removing holds at its end, as one edit to undo (AT22).
    fn resize_run(
        &mut self,
        project: &mut Project,
        take: TakeId,
        run: Range<usize>,
        len: usize,
        errors: &mut Vec<String>,
    ) {
        let point = self.capture_point(frame_count(project, take));
        let (start, old) = (run.start, run.clone());
        if self.edit(project, take, errors, |frames| {
            resize_run(frames, run, len);
        }) {
            if self.capture_at.is_some() {
                self.capture_at = Some(point_after_resize(point, old, len));
            }
            self.view = View::Frame(start + len.max(1) - 1);
            self.follow = true;
        }
    }

    /// Moves the frame at `from`, with its holds (AT22), into the gap before
    /// position `gap`. A gap between two of another frame's holds is taken
    /// as the gap after them, so a move never splits a frame from its holds.
    fn move_frame(
        &mut self,
        project: &mut Project,
        take: TakeId,
        from: usize,
        gap: usize,
        errors: &mut Vec<String>,
    ) {
        let frames = frames_of(project, take);
        let point = self.capture_point(frames.len());
        let run = run_at(&frames, from, point);
        let gap = run_edge(&frames, gap, point);
        if run.is_empty() || (run.start..=run.end).contains(&gap) || gap > frames.len() {
            return;
        }
        let start = if gap > run.start {
            gap - run.len()
        } else {
            gap
        };
        let offset = from - run.start;
        let moved = run.clone();
        if self.edit(project, take, errors, |frames| {
            let numbers: Vec<u32> = frames.drain(moved).collect();
            frames.splice(start..start, numbers);
        }) {
            if self.capture_at.is_some() {
                self.capture_at = Some(point_after_move(point, run, gap));
            }
            self.view = View::Frame(start + offset);
            self.follow = true;
        }
    }

    fn undo(&mut self, project: &mut Project, take: TakeId, errors: &mut Vec<String>) {
        let Some(mut edit) = self.history.undo.pop() else {
            return;
        };
        match self.step(project, take, &mut edit, false) {
            Ok(()) => self.history.redo.push(edit),
            Err(e) => {
                errors.push(t!("error-undo", error = e.to_string()));
                self.history.undo.push(edit);
            }
        }
    }

    fn redo(&mut self, project: &mut Project, take: TakeId, errors: &mut Vec<String>) {
        let Some(mut edit) = self.history.redo.pop() else {
            return;
        };
        match self.step(project, take, &mut edit, true) {
            Ok(()) => self.history.undo.push(edit),
            Err(e) => {
                errors.push(t!("error-redo", error = e.to_string()));
                self.history.redo.push(edit);
            }
        }
    }

    /// Undoes or redoes one edit: puts back the images it moved to the trash
    /// and restores the frame order from the other side of it.
    fn step(
        &mut self,
        project: &mut Project,
        take: TakeId,
        edit: &mut Edit,
        forward: bool,
    ) -> Result<(), String> {
        let (from, to) = if forward {
            (&edit.before, &edit.after)
        } else {
            (&edit.after, &edit.before)
        };
        if project.take(take).map(|t| t.frames()) != Some(from.as_slice()) {
            self.history = History::default();
            return Err(t!("error-history-out-of-date"));
        }
        self.halt();
        project
            .restore_images(take, &mut edit.trashed)
            .map_err(|e| e.to_string())?;
        edit.trashed = project
            .set_frames(take, to.clone())
            .map_err(|e| e.to_string())?;
        // Show where the change happened.
        let changed = from.iter().zip(to).position(|(a, b)| a != b);
        let index = changed.unwrap_or(from.len().min(to.len()));
        self.view = if to.is_empty() {
            View::Live
        } else {
            View::Frame(index.min(to.len() - 1))
        };
        self.follow = true;
        Ok(())
    }

    // Playback (AT1, AT3-AT7)

    /// Starts decoding the frames to play. Playback starts once all of them
    /// are in memory (AT6).
    fn play(&mut self, project: &Project, take: TakeId, cameras: &Cameras) {
        let Some(all) = project.take(take).map(|t| t.frames()) else {
            return;
        };
        let selected = match self.view {
            View::Frame(i) => Some(i),
            View::Live => None,
        };
        let limit = self.limit.then_some(self.limit_frames);
        let (first, end, with_live) =
            play_range(all.len(), self.capture_point(all.len()), selected, limit);
        let frames = all[first..end].to_vec();
        let preview = if self.high_res {
            Preview::High
        } else {
            Preview::Low
        };
        // The default playback ends on what the camera sees, so the next
        // frame can be judged before it is captured (AT4).
        let end = play_end(
            with_live,
            self.end_black,
            preview,
            cameras.live_frame().is_some(),
        );
        if frames.is_empty() && end == End::Nothing {
            return;
        }
        let wanted: HashSet<FrameKey> =
            frames.iter().map(|n| FrameKey::play(*n, preview)).collect();
        self.frames.retain_playback(&wanted);
        for number in &frames {
            let path = project.frame_path(take, *number, preview);
            self.frames.request(FrameKey::play(*number, preview), path);
        }
        self.playback = Some(Playback {
            frames,
            first,
            preview,
            end,
            started: None,
        });
        // The view is left as it is, so playback returns to the selected
        // frame, or to live view, when it ends (AT19).
    }

    /// Advances playback by the clock and returns what to show: the playback
    /// position, or `None` when nothing is playing.
    fn advance(&mut self, ctx: &egui::Context, fps: u32) -> Option<usize> {
        let playback = self.playback.as_mut()?;
        let Some(started) = playback.started else {
            let ready = playback
                .frames
                .iter()
                .all(|n| self.frames.is_done(FrameKey::play(*n, playback.preview)));
            if ready {
                playback.started = Some(Instant::now());
                ctx.request_repaint();
            }
            return None;
        };
        let elapsed = started.elapsed();
        match position(elapsed, fps, playback.len(), self.looping) {
            Some(index) => {
                ctx.request_repaint_after(until_next(elapsed, fps));
                Some(index)
            }
            None => {
                // Ending on black stays on black (AT7).
                self.black = (playback.end == End::Black).then(|| Black {
                    at: playback.first + playback.frames.len(),
                    last: playback
                        .frames
                        .last()
                        .map(|n| FrameKey::play(*n, playback.preview)),
                });
                self.playback = None;
                self.follow = true;
                None
            }
        }
    }

    // Drawing

    /// What the viewer shows: the frame playing, or the view when nothing
    /// is.
    fn shown(&self, playing: Option<usize>, len: usize) -> Shown {
        if let Some(index) = playing
            && let Some(playback) = &self.playback
        {
            return match playback.frames.get(index) {
                Some(_) => Shown::Frame(playback.first + index),
                None if playback.end == End::Black => {
                    Shown::Black(playback.first + playback.frames.len())
                }
                None => Shown::Live(playback.first + playback.frames.len()),
            };
        }
        if let Some(black) = self.black {
            return Shown::Black(black.at);
        }
        match self.view {
            View::Frame(index) => Shown::Frame(index),
            View::Live => Shown::Live(self.capture_point(len)),
        }
    }

    /// The bar under the viewer: the position readout and the playback
    /// options beside it, the transport controls with the play button in
    /// the centre of the window, and the live view overlay and capture button
    /// (AT14). Buttons queue the same commands as their shortcuts.
    #[allow(clippy::too_many_arguments)]
    fn transport(
        &mut self,
        ui: &mut egui::Ui,
        fps: u32,
        len: usize,
        shown: Shown,
        cameras: &Cameras,
        expanded: bool,
        guides: &mut Guides,
    ) {
        let bar = ui.max_rect();
        let mut command = None;
        let readout_end = readout(ui.painter(), bar, fps, shown);

        let options =
            Rect::from_min_max(Pos2::new(readout_end + BAR_GROUP_GAP, bar.top()), bar.max);
        let options_end = ui
            .scope_builder(
                egui::UiBuilder::new()
                    .max_rect(options)
                    .layout(Layout::left_to_right(Align::Center)),
                |ui| self.playback_options(ui, &mut command),
            )
            .response
            .rect
            .right();

        let right_start = ui
            .scope_builder(
                egui::UiBuilder::new()
                    .max_rect(bar)
                    .layout(Layout::right_to_left(Align::Center)),
                |ui| self.capture_controls(ui, cameras, expanded, guides, &mut command),
            )
            .response
            .rect
            .left();

        // The play button sits in the centre of the window, kept clear of
        // the groups beside it where the window is narrow. Where it is in
        // its group and how wide the group is are measured as they are
        // drawn and used to place them from the next frame on.
        let layout_id = egui::Id::unique("animation_transport_layout");
        let measured = ui.data(|d| d.get_temp::<(f32, f32)>(layout_id));
        let (play_offset, width) = measured.unwrap_or((0.0, 0.0));
        let centre = ui.ctx().content_rect().center().x;
        let left = (centre - play_offset)
            .min(right_start - BAR_GROUP_GAP - width)
            .max(options_end + BAR_GROUP_GAP);
        let controls = Rect::from_min_max(Pos2::new(left, bar.top()), bar.max);
        let (group, play_centre) = {
            let inner = ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(controls)
                    .layout(Layout::left_to_right(Align::Center)),
                |ui| self.transport_controls(ui, len, shown, &mut command),
            );
            (inner.response.rect, inner.inner)
        };
        let used = (play_centre - group.left(), group.width());
        match measured {
            // The first time the bar is shown, it is drawn again at once in
            // its place. egui gives the second pass no input, so nothing
            // happens twice.
            None => ui.ctx().request_discard("centre the play button"),
            Some((offset, width))
                if (offset - used.0).abs() > 0.5 || (width - used.1).abs() > 0.5 =>
            {
                ui.ctx().request_repaint()
            }
            Some(_) => {}
        }
        ui.data_mut(|d| d.insert_temp(layout_id, used));

        if let Some(command) = command {
            self.commands.push(command);
            ui.ctx().request_repaint();
        }
    }

    /// The guides and the live view overlay, onion skinning or the
    /// difference view, each with its menu, the capture button, and the
    /// button collapsing or expanding the timeline, at the right of the
    /// transport bar (AT2, AT8, AT14, AT17, AT18, AT20).
    fn capture_controls(
        &mut self,
        ui: &mut egui::Ui,
        cameras: &Cameras,
        expanded: bool,
        guides: &mut Guides,
        command: &mut Option<Command>,
    ) {
        ui.spacing_mut().item_spacing.x = 4.0;
        // The right to left layout puts the timeline's button last.
        let (icon, name, hint) = if expanded {
            (
                Icon::Collapse,
                t!("anim-hide-timeline"),
                t!("anim-hide-timeline-hint"),
            )
        } else {
            (
                Icon::Expand,
                t!("anim-show-timeline"),
                t!("anim-show-timeline-hint"),
            )
        };
        let hint = keymap::hint(ui.ctx(), Command::Timeline, hint);
        if ui
            .add(ToolButton::icon(icon, name).min_width(BUTTON_HEIGHT))
            .on_hover_text(hint)
            .clicked()
        {
            *command = Some(Command::Timeline);
        }
        let label = if let Some(countdown) = &self.countdown {
            t!("capture-countdown", seconds = countdown.left())
        } else if cameras.is_capturing() {
            t!("anim-capturing")
        } else {
            t!("anim-capture")
        };
        let capture = ToolButton::icon_text(Icon::Capture, label)
            .primary()
            .min_width(CAPTURE_WIDTH);
        if ui
            .add_enabled(cameras.is_connected(), capture)
            .on_hover_text(keymap::hint(
                ui.ctx(),
                Command::Capture,
                t!("anim-capture-hint"),
            ))
            .on_disabled_hover_text(t!("anim-capture-disabled"))
            .clicked()
        {
            *command = Some(Command::Capture);
        }

        ui.add_space(BAR_GROUP_GAP);
        // The overlay's toggle, with the arrow beside it opening a menu that
        // picks the overlay and holds onion skinning's settings, so they
        // take no room in the bar. The right to left layout puts the arrow
        // first.
        ui.spacing_mut().item_spacing.x = 0.0;
        let pick = ToolButton::icon(Icon::Collapse, t!("anim-overlay-pick"))
            .min_width(PICK_WIDTH)
            .toggle(self.overlay_on);
        let pick = ui.add(pick).on_hover_text(t!("anim-overlay-pick"));
        let toggle = ToolButton::icon_text(self.overlay.icon(), self.overlay.label())
            .toggle(self.overlay_on);
        let hint = keymap::hint(ui.ctx(), Command::Overlay, self.overlay.hint());
        let toggle = ui.add(toggle).on_hover_text(hint);
        if toggle.clicked() {
            *command = Some(Command::Overlay);
        }
        // The menu lines up with the toggle and its arrow as one button,
        // its right edge on theirs, and stays open while its settings are
        // changed.
        let button = toggle.rect.union(pick.rect);
        egui::Popup::menu(&pick)
            .anchor(button)
            .align(egui::RectAlign::BOTTOM_END)
            .align_alternatives(&[egui::RectAlign::TOP_END])
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| self.overlay_menu(ui));

        ui.add_space(4.0);
        // The guides' toggle and menu, laid out the same way as the
        // overlay's.
        let hint = keymap::hint(ui.ctx(), Command::Guides, t!("anim-guides-hint"));
        self.guides.ui(ui, guides, hint);
    }

    /// The overlay menu: which overlay the toggle shows, and onion
    /// skinning's opacity and number of frames (AT8, AT18).
    fn overlay_menu(&mut self, ui: &mut egui::Ui) {
        ui.spacing_mut().item_spacing.y = 2.0;
        for overlay in Overlay::ALL {
            let item = ToolButton::icon_text(overlay.icon(), overlay.label())
                .min_width(OVERLAY_MENU_WIDTH)
                .toggle(self.overlay == overlay);
            if ui.add(item).on_hover_text(overlay.hint()).clicked() {
                // Picking an overlay shows it.
                self.overlay = overlay;
                self.overlay_on = true;
            }
        }
        ui.separator();
        ui.add_enabled_ui(self.overlay == Overlay::Onion, |ui| {
            egui::Grid::new("animation_onion_settings")
                .num_columns(2)
                .spacing(Vec2::new(8.0, 6.0))
                .show(ui, |ui| {
                    ui.label(t!("anim-onion-opacity"));
                    ui.spacing_mut().slider_width = COUNT_SIZE.x;
                    // The rail would vanish into the menu's own fill.
                    theme::slider_rail(ui);
                    opacity_slider(ui, &mut self.onion_opacity)
                        .on_hover_text(t!("anim-opacity-hint"));
                    ui.end_row();
                    ui.label(t!("anim-onion-frames"));
                    ui.add_sized(
                        COUNT_SIZE,
                        frame_count_value(&mut self.onion_frames, 0..=MAX_ONION_FRAMES),
                    )
                    .on_hover_text(t!("anim-onion-frames-hint"));
                    ui.end_row();
                });
        });
    }

    /// The menu of the toggle for playing only the last frames: how many it
    /// plays, which turns the toggle on, and whether playback ends on black
    /// instead of live view, which is a setting of its own (AT7).
    fn last_menu(&mut self, ui: &mut egui::Ui) {
        let grid = egui::Grid::new("animation_last_settings")
            .num_columns(2)
            .spacing(Vec2::new(8.0, 6.0))
            .show(ui, |ui| {
                ui.label(t!("anim-last-frames"));
                let count = ui
                    .add_sized(
                        COUNT_SIZE,
                        frame_count_value(&mut self.limit_frames, 1..=MAX_LIMIT_FRAMES),
                    )
                    .on_hover_text(t!("anim-last-frames-hint"));
                if count.changed() {
                    self.limit = true;
                }
                ui.end_row();
            });
        ui.separator();
        // As wide as the count above it, so the menu keeps its width.
        let black = ToolButton::text(t!("anim-last-black"))
            .min_width(grid.response.rect.width())
            .toggle(self.end_black);
        if ui
            .add(black)
            .on_hover_text(t!("anim-last-black-hint"))
            .clicked()
        {
            self.end_black = !self.end_black;
        }
    }

    /// Steps through the take, plays it, and returns to live view (AT3,
    /// AT14). Returns where the play button's centre is.
    fn transport_controls(
        &mut self,
        ui: &mut egui::Ui,
        len: usize,
        shown: Shown,
        command: &mut Option<Command>,
    ) -> f32 {
        let mut play_centre = ui.cursor().left();
        ui.spacing_mut().item_spacing.x = 2.0;
        let playing = self.playback.is_some();
        let steps = [
            (
                Icon::First,
                t!("shortcut-first-frame"),
                t!("anim-first-hint"),
                Command::First,
            ),
            (
                Icon::Previous,
                t!("shortcut-previous-frame"),
                t!("anim-previous-hint"),
                Command::Previous,
            ),
            (
                if playing { Icon::Stop } else { Icon::Play },
                t!("shortcut-play-stop"),
                t!("anim-play-hint"),
                Command::PlayStop,
            ),
            (
                Icon::Next,
                t!("shortcut-next-frame"),
                t!("anim-next-hint"),
                Command::Next,
            ),
            (
                Icon::Last,
                t!("shortcut-last-frame"),
                t!("anim-last-frame-hint"),
                Command::Last,
            ),
        ];
        for (icon, name, hint, step) in steps {
            let play = step == Command::PlayStop;
            let button = ToolButton::icon(icon, name).min_width(if play {
                PLAY_WIDTH
            } else {
                BUTTON_HEIGHT
            });
            // Playing with no frames still plays the live view frame (AT4).
            let hint = keymap::hint(ui.ctx(), step, hint);
            let response = ui.add_enabled(play || len > 0, button).on_hover_text(hint);
            if play {
                play_centre = response.rect.center().x;
            }
            if response.clicked() {
                *command = Some(step);
            }
        }
        ui.add_space(4.0);
        let live = matches!(shown, Shown::Live(_)) && !playing;
        if ui
            .add(ToolButton::text(t!("anim-live")).toggle(live))
            .on_hover_text(keymap::hint(ui.ctx(), Command::Live, t!("anim-live-hint")))
            .clicked()
        {
            *command = Some(Command::Live);
        }
        play_centre
    }

    /// How playback plays: looping, only the last frames, and in high
    /// resolution (AT5, AT7, AT14).
    fn playback_options(&mut self, ui: &mut egui::Ui, command: &mut Option<Command>) {
        ui.spacing_mut().item_spacing.x = 2.0;
        let looping = ToolButton::icon(Icon::Loop, t!("anim-loop")).toggle(self.looping);
        if ui
            .add(looping)
            .on_hover_text(keymap::hint(ui.ctx(), Command::Loop, t!("anim-loop-hint")))
            .clicked()
        {
            *command = Some(Command::Loop);
        }
        // The toggle for playing only the last frames, with the arrow
        // beside it opening a menu that sets how many, so the count takes no
        // room in the bar.
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let toggle = ui
                .add(ToolButton::icon_text(Icon::LastFrames, t!("anim-last")).toggle(self.limit))
                .on_hover_text(t!("anim-last-hint", count = self.limit_frames));
            if toggle.clicked() {
                self.limit = !self.limit;
            }
            let pick = ToolButton::icon(Icon::Collapse, t!("anim-last-pick"))
                .min_width(PICK_WIDTH)
                .toggle(self.limit);
            let pick = ui.add(pick).on_hover_text(t!("anim-last-pick"));
            // The menu lines up with the toggle and its arrow as one button,
            // its left edge on theirs, and stays open while the count is
            // changed.
            let button = toggle.rect.union(pick.rect);
            egui::Popup::menu(&pick)
                .anchor(button)
                .align(egui::RectAlign::BOTTOM_START)
                .align_alternatives(&[egui::RectAlign::TOP_START])
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| self.last_menu(ui));
        });
        ui.add_space(4.0);
        let high_res = ToolButton::icon(Icon::HighRes, t!("anim-high-res")).toggle(self.high_res);
        if ui
            .add(high_res)
            .on_hover_text(keymap::hint(
                ui.ctx(),
                Command::HighRes,
                t!("anim-high-res-hint"),
            ))
            .clicked()
        {
            *command = Some(Command::HighRes);
        }
    }

    fn viewer(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        take: TakeId,
        cameras: &mut Cameras,
        playing: Option<usize>,
    ) {
        let area = ui.available_rect_before_wrap();
        ui.allocate_rect(area, Sense::hover());
        ui.painter().rect_filled(area, 0.0, theme::surface());
        let ctx = ui.ctx().clone();
        let frames = project.take(take).map_or(&[][..], |t| t.frames());

        if let Some(index) = playing
            && let Some(playback) = &self.playback
        {
            let texture = match (playback.frames.get(index), playback.end) {
                (Some(number), _) => self
                    .frames
                    .ready(FrameKey::play(*number, playback.preview))
                    .cloned(),
                (None, End::Black) => {
                    let last = playback
                        .frames
                        .last()
                        .map(|n| FrameKey::play(*n, playback.preview));
                    return self.paint_black(ui, area, last, project);
                }
                // The newest live view frame, each time it is drawn (AT4).
                (None, End::Live | End::Nothing) => cameras.live_texture(&ctx).cloned(),
            };
            match texture {
                Some(texture) => {
                    let (frame, uv) = self.place(area, &texture, project);
                    ui.painter().image(texture.id(), frame, uv, Color32::WHITE);
                    self.paint_guides(ui.painter(), frame, project);
                }
                None => placeholder(
                    ui,
                    area,
                    &t!("anim-missing-frame"),
                    &t!("anim-missing-frame-detail"),
                ),
            }
            return;
        }

        if let Some(black) = self.black {
            return self.paint_black(ui, area, black.last, project);
        }

        if let Some(playback) = &self.playback {
            // Decoding before playback starts (AT6).
            let done = playback
                .frames
                .iter()
                .filter(|n| self.frames.is_done(FrameKey::play(**n, playback.preview)))
                .count();
            let total = playback.frames.len();
            let rect = Rect::from_center_size(area.center(), Vec2::new(320.0, 60.0));
            ui.painter().rect_filled(rect, 0.0, theme::background());
            ui.put(
                rect.shrink(12.0),
                egui::ProgressBar::new(done as f32 / total.max(1) as f32).text(t!(
                    "anim-preparing",
                    done = done,
                    total = total
                )),
            );
            return;
        }

        match self.view {
            View::Live => self.live(ui, area, project, take, frames, cameras),
            View::Frame(index) => {
                let Some(&number) = frames.get(index) else {
                    return;
                };
                let path = project.frame_path(take, number, Preview::High);
                match self.images.full(&ctx, &path) {
                    Image::Ready(texture) => {
                        let texture = texture.clone();
                        let (frame, uv) = self.place(area, &texture, project);
                        ui.painter().image(texture.id(), frame, uv, Color32::WHITE);
                        self.paint_guides(ui.painter(), frame, project);
                    }
                    Image::Failed(e) => {
                        placeholder(ui, area, &t!("anim-frame-unreadable", frame = index + 1), e)
                    }
                    Image::Loading => {
                        // The live view frame stands in until the full image
                        // is decoded.
                        let low = FrameKey::play(number, Preview::Low);
                        self.frames
                            .request(low, project.frame_path(take, number, Preview::Low));
                        match self.frames.ready(low) {
                            Some(texture) => {
                                let (frame, uv) = self.place(area, texture, project);
                                ui.painter().image(texture.id(), frame, uv, Color32::WHITE);
                                self.paint_guides(ui.painter(), frame, project);
                            }
                            None => spinner(ui, area),
                        }
                    }
                }
                if index > 0 && frames[index - 1] == number {
                    tag(
                        ui.painter(),
                        area,
                        &t!("anim-tag-hold"),
                        Color32::from_black_alpha(200),
                    );
                }
            }
        }
    }

    /// The black frame playback ends on, in the place of the frame `last`
    /// played before it (AT7).
    fn paint_black(&self, ui: &egui::Ui, area: Rect, last: Option<FrameKey>, project: &Project) {
        let frame = match last.and_then(|key| self.frames.ready(key)) {
            Some(texture) => self.place(area, texture, project).0,
            None => area,
        };
        ui.painter().rect_filled(frame, 0.0, Color32::BLACK);
        self.paint_guides(ui.painter(), frame, project);
    }

    /// The guides over an image drawn in `frame`, while they are on (AT20).
    fn paint_guides(&self, painter: &egui::Painter, frame: Rect, project: &Project) {
        guides::paint(painter, frame, &self.guides.current(project.guides()));
    }

    /// Where an image goes in `area` and the part of it shown there:
    /// cropped to the aspect ratio guide while the guides are on and its
    /// bars are opaque (AT20).
    fn place(&self, area: Rect, texture: &egui::TextureHandle, project: &Project) -> (Rect, Rect) {
        self.guides
            .current(project.guides())
            .place(area, texture.aspect_ratio())
    }

    /// Live view with the earlier frames onion skinned over it (AT8), or
    /// the difference from the frame before the capture point (AT18).
    fn live(
        &mut self,
        ui: &mut egui::Ui,
        area: Rect,
        project: &Project,
        take: TakeId,
        frames: &[u32],
        cameras: &mut Cameras,
    ) {
        let ctx = ui.ctx().clone();
        let Some(texture) = cameras.live_texture(&ctx) else {
            match cameras.connection() {
                Connection::Connecting(_) => spinner(ui, area),
                Connection::Lost(info, reason) => placeholder(
                    ui,
                    area,
                    &t!("cine-live-lost", name = info.name.as_str()),
                    &t!("cine-live-lost-detail", reason = reason.as_str()),
                ),
                Connection::None | Connection::Connected(_) => placeholder(
                    ui,
                    area,
                    &t!("anim-no-live-view"),
                    &t!("anim-no-live-view-detail"),
                ),
            }
            return;
        };
        let texture = texture.clone();
        // The difference and onion skins are live view sized, so they are
        // cropped the same way.
        let (frame, uv) = self.place(area, &texture, project);
        let point = self.capture_point(frames.len());
        let mut parts = Vec::new();

        let previous = point.checked_sub(1).map(|i| (i, frames[i]));
        let difference = self.overlay_on && self.overlay == Overlay::Difference;
        match (difference, previous, cameras.live_frame()) {
            (true, Some((index, number)), Some(live)) => {
                let path = project.frame_path(take, number, Preview::Low);
                let difference = self.difference.get_or_insert_with(Difference::default);
                match difference.show(&ctx, &path, live) {
                    difference::State::Ready(shown) => {
                        ui.painter().image(shown.id(), frame, uv, Color32::WHITE);
                    }
                    difference::State::Loading => {
                        ui.painter().rect_filled(frame, 0.0, Color32::BLACK);
                        spinner(ui, frame);
                    }
                    difference::State::Failed(e) => {
                        ui.painter().rect_filled(frame, 0.0, Color32::BLACK);
                        placeholder(
                            ui,
                            frame,
                            &t!("anim-frame-unreadable", frame = index + 1),
                            e,
                        );
                    }
                }
                parts.push(t!("anim-tag-difference", frame = index + 1));
            }
            (true, None, _) => {
                // Nothing to subtract, so live view shows as it is.
                ui.painter().image(texture.id(), frame, uv, Color32::WHITE);
                parts.push(t!("anim-tag-difference-none"));
            }
            _ => {
                ui.painter().image(texture.id(), frame, uv, Color32::WHITE);
            }
        }

        let painter = ui.painter();
        if self.overlay_on && self.overlay == Overlay::Onion && self.onion_frames > 0 {
            let earlier = &frames[point.saturating_sub(self.onion_frames)..point];
            // The oldest first, so the newest is drawn on top.
            for (age, number) in earlier.iter().rev().enumerate().rev() {
                let key = FrameKey::play(*number, Preview::Low);
                self.frames
                    .request(key, project.frame_path(take, *number, Preview::Low));
                if let Some(skin) = self.frames.ready(key) {
                    let alpha = self.onion_opacity * ONION_FALLOFF.powi(age as i32);
                    let tint = Color32::from_white_alpha((alpha * 255.0).round() as u8);
                    painter.image(skin.id(), frame, uv, tint);
                }
            }
        }

        self.paint_guides(painter, frame, project);
        theme::live_border(painter, frame);
        if let Some(countdown) = &self.countdown {
            countdown.paint(painter, frame);
        }

        // Live view is told apart by its border (U6), so the tag only
        // shows what the view compares against and what the next capture
        // does.
        if cameras.is_capturing() {
            parts.push(t!("anim-tag-capturing"));
        }
        if self.capture_at.is_some() {
            parts.push(t!("anim-tag-inserts-at", frame = point + 1));
        }
        if !parts.is_empty() {
            tag(painter, area, &parts.join("  ·  "), theme::brick());
        }
    }

    /// The frame edit controls, then the ruler over thumbnails of every frame with the capture
    /// point among them (AT9, AT10, AT11, AT13, AT16, AT21).
    #[allow(clippy::too_many_arguments)]
    fn timeline(
        &mut self,
        ui: &mut egui::Ui,
        project: &mut Project,
        take: TakeId,
        cameras: &mut Cameras,
        errors: &mut Vec<String>,
        shown: Shown,
        frame_width: &mut u16,
    ) {
        let frames = project
            .take(take)
            .map_or_else(Vec::new, |t| t.frames().to_vec());
        let fps = project.frame_rate().fps();
        let point = self.capture_point(frames.len());
        let selected = match self.view {
            View::Frame(i) if self.playback.is_none() => Some(i),
            _ => None,
        };

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let undo = ToolButton::icon(Icon::Undo, t!("anim-undo"));
            if ui
                .add_enabled(!self.history.undo.is_empty(), undo)
                .on_hover_text(keymap::hint(ui.ctx(), Command::Undo, t!("anim-undo")))
                .clicked()
            {
                self.undo(project, take, errors);
            }
            let redo = ToolButton::icon(Icon::Redo, t!("anim-redo"));
            if ui
                .add_enabled(!self.history.redo.is_empty(), redo)
                .on_hover_text(keymap::hint(ui.ctx(), Command::Redo, t!("anim-redo")))
                .clicked()
            {
                self.redo(project, take, errors);
            }
            ui.add_space(6.0);
            ui.separator();
            ui.add_space(6.0);
            ui.add_enabled_ui(selected.is_some(), |ui| {
                let index = selected.unwrap_or(0);
                if ui
                    .add(ToolButton::text(t!("anim-hold")))
                    .on_hover_text(t!("anim-hold-hint"))
                    .clicked()
                {
                    self.hold(project, take, index, errors);
                }
                // A frame moves with its holds, past the frame and holds
                // beside it (AT22).
                let run = run_at(&frames, index, point);
                if ui
                    .add_enabled(run.start > 0, ToolButton::text(t!("anim-move-left")))
                    .on_hover_text(t!("anim-move-left-hint"))
                    .clicked()
                {
                    let gap = run_at(&frames, run.start - 1, point).start;
                    self.move_frame(project, take, index, gap, errors);
                }
                if ui
                    .add_enabled(
                        run.end < frames.len(),
                        ToolButton::text(t!("anim-move-right")),
                    )
                    .on_hover_text(t!("anim-move-right-hint"))
                    .clicked()
                {
                    let gap = run_at(&frames, run.end, point).end;
                    self.move_frame(project, take, index, gap, errors);
                }
                if ui
                    .add(ToolButton::text(t!("anim-remove")))
                    .on_hover_text(keymap::hint(
                        ui.ctx(),
                        Command::Remove,
                        t!("anim-remove-hint"),
                    ))
                    .clicked()
                {
                    self.remove(project, take, index, errors);
                }
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (response, settled) =
                    frame_width_slider(ui, *frame_width, &mut self.frame_width_drag);
                if response.changed() {
                    // The frame in the viewer stays in sight as the frames
                    // get narrower or wider.
                    self.follow = true;
                }
                if let Some(width) = settled {
                    *frame_width = width;
                }
                ui.label(dim(t!("anim-frame-width")))
                    .on_hover_text(t!("anim-frame-width-hint"));
                ui.add_space(6.0);
                if self.capture_at.is_some() {
                    if ui
                        .add(ToolButton::text(t!("anim-capture-at-end")))
                        .on_hover_text(t!("anim-capture-at-end-hint"))
                        .clicked()
                    {
                        self.capture_at = None;
                    }
                    ui.label(
                        RichText::new(t!("anim-capturing-before", frame = point + 1))
                            .color(theme::brick_hover()),
                    );
                }
            });
        });
        ui.add_space(6.0);

        let width = f32::from(self.frame_width_drag.unwrap_or(*frame_width));
        let ctx = ui.ctx().clone();
        // The black frame playback ends on is no card's (AT7).
        let current = match shown {
            Shown::Frame(i) => Some(Card::Frame(i)),
            Shown::Live(_) => Some(Card::Live),
            Shown::Black(_) => None,
        };
        // The timeline keeps the playing frame in sight.
        if self.playback.as_ref().is_some_and(|p| p.started.is_some()) {
            self.follow = true;
        }

        let mut clicked = None;
        let mut moved = None;
        let mut gap_clicked = None;
        let mut menu = None;
        let mut held = None;
        let mut hold_labels = Vec::new();
        // The scroll bar has its own strip below the frames, so grabbing it
        // never picks up a frame, and the mouse wheel scrolls sideways.
        theme::scroll_bars(ui);
        ui.style_mut().always_scroll_the_only_direction = true;
        egui::ScrollArea::horizontal()
            .auto_shrink([false, true])
            .scroll_source(egui::scroll_area::ScrollSource {
                drag: egui::scroll_area::DragScroll::Never,
                ..Default::default()
            })
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    for gap in 0..=frames.len() {
                        if gap == point {
                            let response = self.live_card(ui, cameras, current == Some(Card::Live));
                            if let Some(from) = response.dnd_release_payload::<usize>() {
                                moved = Some((*from, gap));
                            }
                            if response.clicked() {
                                clicked = Some(Card::Live);
                            }
                        } else {
                            // Between a frame and its holds the gap is drawn
                            // linking them (AT22).
                            let linked =
                                gap > 0 && gap < frames.len() && frames[gap - 1] == frames[gap];
                            let arrow = linked && gap >= 2 && frames[gap - 2] == frames[gap];
                            let response = gap_slot(ui, linked, arrow);
                            if let Some(from) = response.dnd_release_payload::<usize>() {
                                moved = Some((*from, gap));
                            }
                            if response.clicked() {
                                gap_clicked = Some(gap);
                            }
                        }
                        let Some(&number) = frames.get(gap) else {
                            continue;
                        };
                        let run = run_at(&frames, gap, point);
                        let card = FrameCard {
                            index: gap,
                            number,
                            held: gap > run.start,
                            in_run: run.len() > 1,
                            first_hold: gap == run.start + 1,
                            joined_right: gap + 1 < run.end,
                            handle: gap + 1 == run.end,
                            resizing: self
                                .hold_drag
                                .is_some_and(|d| gap + 1 == run.end && d.start == run.start),
                            lifted: egui::DragAndDrop::payload::<usize>(&ctx)
                                .is_some_and(|p| run_at(&frames, *p, point).contains(&gap)),
                            second: second_mark(gap, fps),
                            current: current == Some(Card::Frame(gap)),
                            selected: selected == Some(gap),
                        };
                        let response = self.thumbnail(ui, &ctx, project, take, card, width);
                        if card.first_hold {
                            let (_, image) = split_ruler(response.rect);
                            hold_labels.push((image, run.len() - 1));
                        }
                        // A drag from the hold handle of a frame's last hold
                        // makes it longer or shorter instead of moving it
                        // (AT22).
                        let last = gap + 1 == run.end;
                        let on_handle = |x: f32| last && on_hold_handle(response.rect, x);
                        if response.drag_started()
                            && let Some(origin) = ctx
                                .input(|i| i.pointer.press_origin())
                                .filter(|p| on_handle(p.x))
                        {
                            self.hold_drag = Some(HoldDrag {
                                start: run.start,
                                len: run.len(),
                                origin: origin.x,
                                to: run.len(),
                            });
                        }
                        let holding = self.hold_drag.is_some_and(|d| last && d.start == run.start);
                        if holding {
                            if let Some(pointer) = ctx.pointer_latest_pos()
                                && let Some(drag) = &mut self.hold_drag
                            {
                                drag.to =
                                    run_length_dragged(drag.len, pointer.x - drag.origin, width);
                                hold_drag_preview(
                                    &ctx,
                                    ui.clip_rect(),
                                    response.rect,
                                    *drag,
                                    width,
                                );
                            }
                            ctx.set_cursor_icon(egui::CursorIcon::ResizeColumn);
                            if response.drag_stopped() {
                                held = self.hold_drag.take();
                            }
                        } else {
                            response.dnd_set_drag_payload(gap);
                            if response.hovered()
                                && egui::DragAndDrop::payload::<usize>(&ctx).is_none()
                                && ctx.pointer_latest_pos().is_some_and(|p| on_handle(p.x))
                            {
                                ctx.set_cursor_icon(egui::CursorIcon::ResizeColumn);
                            }
                        }
                        if let Some(from) = response.dnd_release_payload::<usize>() {
                            // Dropped on a frame: before or after it and its
                            // holds, whichever half the pointer is over.
                            let after = response
                                .interact_pointer_pos()
                                .or(ctx.pointer_latest_pos())
                                .is_some_and(|p| p.x > response.rect.center().x);
                            moved = Some((*from, if after { run.end } else { run.start }));
                        }
                        if response.clicked() {
                            clicked = Some(Card::Frame(gap));
                        }
                        response.context_menu(|ui| {
                            if ui.button(t!("anim-hold-frame")).clicked() {
                                menu = Some(MenuChoice::Hold(gap));
                            }
                            if ui.button(t!("anim-capture-after")).clicked() {
                                menu = Some(MenuChoice::CaptureAfter(gap));
                            }
                            ui.separator();
                            if ui.button(t!("anim-remove-frame")).clicked() {
                                menu = Some(MenuChoice::Remove(gap));
                            }
                        });
                    }
                    // Labelled last, so the label of a frame's holds runs over
                    // all of them (AT22).
                    for (first, holds) in hold_labels.drain(..) {
                        let right = first.left() + holds as f32 * (width + GAP_WIDTH) - GAP_WIDTH;
                        let area = Rect::from_x_y_ranges(first.left()..=right, first.y_range());
                        let painter = ui.painter().with_clip_rect(ui.clip_rect().intersect(area));
                        hold_label(&painter, area, holds + 1);
                    }
                    if frames.is_empty() {
                        ui.add_space(12.0);
                        ui.label(dim(t!("anim-no-frames")));
                    }
                });
            });
        self.follow = false;
        // A hold drag whose frame went away, or whose release was missed,
        // ends without changing anything.
        if self.hold_drag.is_some() && !ctx.input(|i| i.pointer.primary_down()) {
            self.hold_drag = None;
        }

        if let Some(drag) = held
            && drag.to != drag.len
        {
            let run = drag.start..drag.start + drag.len;
            self.resize_run(project, take, run, drag.to, errors);
        }
        if let Some((from, gap)) = moved {
            self.move_frame(project, take, from, gap, errors);
        }
        if let Some(gap) = gap_clicked {
            self.capture_at = (gap < frames.len()).then_some(gap);
            self.view = View::Live;
            self.halt();
        }
        match clicked {
            Some(Card::Frame(i)) => {
                self.halt();
                self.view = if selected == Some(i) {
                    View::Live
                } else {
                    View::Frame(i)
                };
            }
            Some(Card::Live) => {
                self.halt();
                self.view = View::Live;
            }
            None => {}
        }
        match menu {
            Some(MenuChoice::Hold(i)) => self.hold(project, take, i, errors),
            Some(MenuChoice::Remove(i)) => self.remove(project, take, i, errors),
            Some(MenuChoice::CaptureAfter(i)) => {
                self.capture_at = (i + 1 < frames.len()).then_some(i + 1);
                self.view = View::Live;
                self.halt();
            }
            None => {}
        }
    }

    /// The live view card at the capture point (AT13).
    fn live_card(
        &mut self,
        ui: &mut egui::Ui,
        cameras: &mut Cameras,
        current: bool,
    ) -> egui::Response {
        let size = Vec2::new(THUMB_SIZE.x + GAP_WIDTH * 2.0, CARD_HEIGHT);
        let (cell, response) = ui.allocate_exact_size(size, Sense::click());
        if self.follow && current {
            response.scroll_to_me(None);
        }
        if !ui.is_rect_visible(cell) {
            return response;
        }
        let (ruler, rect) = split_ruler(cell);
        ruler_label(
            ui.painter(),
            ruler,
            t!("anim-ruler-live"),
            theme::brick_hover(),
            current,
        );
        let card = rect.shrink2(Vec2::new(GAP_WIDTH, 0.0));
        let dropping = response.dnd_hover_payload::<usize>().is_some();
        let painter = ui.painter_at(rect);
        painter.rect_filled(card, 0.0, theme::background());
        let ctx = ui.ctx().clone();
        if let Some(texture) = cameras.live_texture(&ctx) {
            painter.image(
                texture.id(),
                fit(card, texture.aspect_ratio()),
                full_uv(),
                Color32::WHITE,
            );
        }
        let stroke = if current || dropping {
            Stroke::new(2.0, theme::brick_hover())
        } else {
            Stroke::new(1.0, theme::brick())
        };
        painter.rect_stroke(card, 0.0, stroke, egui::StrokeKind::Inside);
        response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(t!("anim-live-card-hint"))
    }

    fn thumbnail(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        project: &Project,
        take: TakeId,
        card: FrameCard,
        width: f32,
    ) -> egui::Response {
        let (cell, response) =
            ui.allocate_exact_size(Vec2::new(width, CARD_HEIGHT), Sense::click_and_drag());
        if self.follow && card.current {
            response.scroll_to_me(None);
        }
        if !ui.is_rect_visible(cell) {
            return response;
        }
        let (ruler, rect) = split_ruler(cell);
        let number = ui.painter().layout_no_wrap(
            (card.index + 1).to_string(),
            FontId::proportional(RULER_FONT),
            theme::text_dim(),
        );
        // The second's label comes first, and on a narrow frame the frame's
        // number gives way to it unless the frame is in the viewer (AT21).
        let mut number_shown = true;
        let mut seconds_label = None;
        if let Some(seconds) = card.second {
            // The tick sits in the gap before the frame, where the second
            // starts.
            let x = ruler.left() - GAP_WIDTH / 2.0;
            let label = ui.painter().layout_no_wrap(
                t!("anim-ruler-seconds", seconds = seconds),
                FontId::proportional(10.0),
                theme::text(),
            );
            let end = x + 3.0 + label.size().x;
            number_shown = card.current || end + 4.0 < ruler.center().x - number.size().x / 2.0;
            seconds_label = Some((x, label));
        }
        if number_shown {
            ruler_label(
                ui.painter(),
                ruler,
                (card.index + 1).to_string(),
                theme::text_dim(),
                card.current,
            );
        } else {
            ui.painter().rect_filled(ruler, 0.0, theme::surface());
        }
        if let Some((x, label)) = seconds_label {
            ui.painter().line_segment(
                [Pos2::new(x, ruler.top()), Pos2::new(x, ruler.bottom())],
                Stroke::new(1.0, theme::text_dim()),
            );
            let top = ruler.center().y - label.size().y / 2.0;
            ui.painter()
                .galley(Pos2::new(x + 3.0, top), label, theme::text());
        }

        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, theme::background());
        let key = FrameKey::thumb(card.number);
        if card.held {
            // A hold shows no image of its own: it is part of the block
            // that extends its frame, with an arrow to where it ends
            // (AT22).
            painter.rect_filled(rect, 0.0, theme::border());
            let from = if card.first_hold {
                rect.left() + HOLD_ARROW_INSET
            } else {
                rect.left()
            };
            let to = if card.handle {
                // Clear of the grip on the hold handle.
                rect.right() - HOLD_ARROW_INSET - 14.0
            } else {
                rect.right()
            };
            hold_arrow(&painter, from, to, rect.center().y, card.handle);
        } else {
            self.frames
                .request(key, project.frame_path(take, card.number, Preview::Low));
        }
        match self.frames.slot(key) {
            _ if card.held => {}
            Some(Slot::Ready(texture)) => {
                let (shown, uv) = cropped(rect, texture.aspect_ratio());
                painter.image(texture.id(), shown, uv, Color32::WHITE);
            }
            Some(Slot::Failed) => {
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    t!("anim-missing"),
                    FontId::proportional(12.0),
                    theme::text_dim(),
                );
            }
            _ => {
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    t!("loading"),
                    FontId::proportional(12.0),
                    theme::text_dim(),
                );
            }
        }
        if card.lifted {
            painter.rect_filled(rect, 0.0, Color32::from_black_alpha(160));
        }

        // Dropping a frame on this one puts it on the side the pointer is.
        if response.dnd_hover_payload::<usize>().is_some()
            && let Some(pointer) = ctx.pointer_latest_pos()
        {
            let x = if pointer.x > rect.center().x {
                rect.right() - 1.5
            } else {
                rect.left() + 1.5
            };
            painter.line_segment(
                [Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())],
                Stroke::new(3.0, theme::brick_hover()),
            );
        }

        let hovered = response.hovered();
        if card.current || card.selected {
            painter.rect_stroke(
                rect,
                0.0,
                Stroke::new(2.0, theme::text()),
                egui::StrokeKind::Inside,
            );
        } else {
            let color = if hovered || card.in_run {
                theme::text_dim()
            } else {
                theme::border()
            };
            // A frame and its holds share one outline, open where they
            // join (AT22).
            strip_outline(&painter, rect, card.held, card.joined_right, color);
        }

        // A grip shows where the hold handle is (AT22).
        let on_handle = ctx
            .pointer_latest_pos()
            .is_some_and(|p| hovered && on_hold_handle(rect, p.x));
        if card.handle && (card.resizing || on_handle) && !card.lifted {
            let grip = Rect::from_center_size(
                Pos2::new(rect.right() - 5.0, rect.center().y),
                Vec2::new(4.0, rect.height() * 0.4),
            );
            painter.rect_filled(grip, 2.0, theme::brick_hover());
        }
        response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(t!(
                "anim-frame-card-hint",
                frame = card.index + 1,
                image = format!("{:06}", card.number)
            ))
    }
}

/// What the viewer shows, for the readout and the timeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shown {
    /// The frame at this timeline position.
    Frame(usize),
    /// Live view standing at this timeline position: where the next capture
    /// goes, or after the frames playing (AT4).
    Live(usize),
    /// The black frame playback ends on, at this timeline position (AT7).
    /// It is not live view, so nothing shows live view as picked.
    Black(usize),
}

/// A card in the timeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Card {
    Frame(usize),
    Live,
}

/// A frame's thumbnail in the timeline.
#[derive(Debug, Clone, Copy)]
struct FrameCard {
    /// Timeline position.
    index: usize,
    /// Image number.
    number: u32,
    /// Repeats the frame before it (AT10).
    held: bool,
    /// It has holds, or is one (AT22).
    in_run: bool,
    /// The first of its frame's holds, where their label goes (AT22).
    first_hold: bool,
    /// The frame after it is one of its holds, joined to it (AT22).
    joined_right: bool,
    /// The last of a frame and its holds, whose right quarter is the hold
    /// handle (AT22).
    handle: bool,
    /// Its hold handle is being dragged (AT22).
    resizing: bool,
    /// Picked up with the frame being dragged to a new place.
    lifted: bool,
    /// The second that starts at this frame, if one does (AT16).
    second: Option<usize>,
    /// Shown in the viewer.
    current: bool,
    selected: bool,
}

/// A drag out of the hold handle of a frame's last hold (AT22).
#[derive(Debug, Clone, Copy, PartialEq)]
struct HoldDrag {
    /// Timeline position of the frame being held.
    start: usize,
    /// How many frames the frame and its holds took when the drag started.
    len: usize,
    /// Where the drag started.
    origin: f32,
    /// How many frames they take when the drag is let go.
    to: usize,
}

/// The share of a frame, at its right, that is its hold handle (AT22).
const HOLD_HANDLE: f32 = 0.25;

/// Whether `x` is on the hold handle of the frame drawn in `rect` (AT22).
fn on_hold_handle(rect: Rect, x: f32) -> bool {
    x >= rect.right() - rect.width() * HOLD_HANDLE && x <= rect.right()
}

/// The timeline positions of the frame at `index` and its holds, the frames
/// right beside it that repeat its image (AT10, AT22). The capture point
/// (AT13) splits them, so live view is never inside them.
fn run_at(frames: &[u32], index: usize, point: usize) -> Range<usize> {
    let Some(&number) = frames.get(index) else {
        return index..index;
    };
    let (low, high) = if index < point {
        (0, point.min(frames.len()))
    } else {
        (point, frames.len())
    };
    let start = frames[low..index]
        .iter()
        .rposition(|&n| n != number)
        .map_or(low, |i| low + i + 1);
    let end = frames[index..high]
        .iter()
        .position(|&n| n != number)
        .map_or(high, |i| index + i);
    start..end
}

/// The gap a move into `gap` uses: a gap between a frame and its holds is
/// taken as the gap after them (AT22).
fn run_edge(frames: &[u32], gap: usize, point: usize) -> usize {
    if gap == 0 || gap >= frames.len() || gap == point || frames[gap - 1] != frames[gap] {
        gap
    } else {
        run_at(frames, gap, point).end
    }
}

/// How many frames a frame and its `len` frames make after the end of
/// their hold handle is dragged `dx` across frames `width` wide: one more
/// or less for each frame's width, gap included, counting from half way
/// across, and never fewer than the frame itself (AT22).
fn run_length_dragged(len: usize, dx: f32, width: f32) -> usize {
    let frames = (dx / (width + GAP_WIDTH)).round();
    if frames >= 0.0 {
        len + frames as usize
    } else {
        len.saturating_sub((-frames) as usize).max(1)
    }
}

/// Makes the frame and holds at `run` `len` frames long by adding or
/// removing holds at their end (AT10). The frame itself always stays.
fn resize_run(frames: &mut Vec<u32>, run: Range<usize>, len: usize) {
    let Some(&number) = frames.get(run.start) else {
        return;
    };
    let len = len.max(1);
    let end = run.end.min(frames.len());
    if len < run.len() {
        frames.drain(run.start + len..end);
    } else {
        frames.splice(end..end, std::iter::repeat_n(number, len - run.len()));
    }
}

/// Where the capture point (AT13) is after the frames at `run` are made
/// `len` frames long. The capture point is never inside them (`run_at`).
fn point_after_resize(point: usize, run: Range<usize>, len: usize) -> usize {
    if point >= run.end {
        point + len - run.len()
    } else {
        point
    }
}

/// Where the capture point (AT13) is after the frames at `run` move into
/// `gap`. Moved into the capture point, they go on the side of it they came
/// from.
fn point_after_move(point: usize, run: Range<usize>, gap: usize) -> usize {
    let n = run.len();
    let before = point >= run.end;
    let left = if before { point - n } else { point };
    let at = if gap >= run.end { gap - n } else { gap };
    if left > at || (left == at && before) {
        left + n
    } else {
        left
    }
}

/// Outlines `rect` as part of a strip of a frame and its holds: always
/// along its top and bottom, and on a side only where the strip ends
/// (AT22).
fn strip_outline(
    painter: &egui::Painter,
    rect: Rect,
    open_left: bool,
    open_right: bool,
    color: Color32,
) {
    let rect = rect.shrink(0.5);
    let stroke = Stroke::new(1.0, color);
    painter.hline(rect.x_range(), rect.top(), stroke);
    painter.hline(rect.x_range(), rect.bottom(), stroke);
    if !open_left {
        painter.vline(rect.left(), rect.y_range(), stroke);
    }
    if !open_right {
        painter.vline(rect.right(), rect.y_range(), stroke);
    }
}

/// Space between a frame's holds' outline and their arrow and label.
const HOLD_ARROW_INSET: f32 = 6.0;
/// Text size of the label giving how long a frame is held (AT22).
const HOLD_LABEL_SIZE: f32 = 13.0;

/// Draws the part of a frame's holds' arrow from `from` to `to` at `y`,
/// with its head at `to` on the last of them (AT22).
fn hold_arrow(painter: &egui::Painter, from: f32, to: f32, y: f32, head: bool) {
    let stroke = Stroke::new(2.0, theme::text_dim());
    painter.hline(from..=to, y, stroke);
    if head {
        painter.add(egui::Shape::convex_polygon(
            vec![
                Pos2::new(to + 8.0, y),
                Pos2::new(to, y - 6.0),
                Pos2::new(to, y + 6.0),
            ],
            theme::text_dim(),
            Stroke::NONE,
        ));
    }
}

/// Labels a frame's holds, drawn in `area`, with how many frames the frame
/// is `held` for (AT22). The label sits on the middle of their arrow,
/// breaking it like a dimension line, or in their top corner when they are
/// too narrow for that.
fn hold_label(painter: &egui::Painter, area: Rect, held: usize) {
    let galley = painter.layout_no_wrap(
        t!("anim-hold-length", count = held),
        FontId::proportional(HOLD_LABEL_SIZE),
        theme::text(),
    );
    let pad = Vec2::new(8.0, 2.0);
    let size = galley.size() + pad * 2.0;
    // Room for the arrow either side of it, and its head.
    let room = area.width() - 2.0 * HOLD_ARROW_INSET - 28.0;
    let backing = if size.x <= room {
        Rect::from_center_size(area.center() - Vec2::new(4.0, 0.0), size)
    } else {
        Rect::from_min_size(area.min + Vec2::new(HOLD_ARROW_INSET - pad.x, 4.0), size)
    };
    painter.rect_filled(backing, size.y / 2.0, theme::border());
    painter.galley(backing.min + pad, galley, theme::text());
}

/// Draws the frame's holds a hold drag makes, ending at the frame in `rect`,
/// within the timeline's visible `clip` (AT22). Holds added are drawn as
/// holds over what they push along, holds removed are faded, and a label at
/// the new end says how long the frame is held.
fn hold_drag_preview(ctx: &egui::Context, clip: Rect, rect: Rect, drag: HoldDrag, width: f32) {
    let painter = ctx
        .layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::unique("hold_drag"),
        ))
        .with_clip_rect(clip);
    let pitch = width + GAP_WIDTH;
    let end = rect.right() + (drag.to as f32 - drag.len as f32) * pitch;
    if drag.to > drag.len {
        // Holds already there are drawn again, so the arrow runs on to the
        // new end.
        let (left, from) = if drag.len == 1 {
            (
                rect.right() - 1.0,
                rect.right() + GAP_WIDTH + HOLD_ARROW_INSET,
            )
        } else {
            (rect.left(), rect.left())
        };
        let area = Rect::from_x_y_ranges(left..=end, rect.y_range());
        painter.rect_filled(area, 0.0, theme::border());
        hold_arrow(
            &painter,
            from,
            end - HOLD_ARROW_INSET - 14.0,
            rect.center().y,
            true,
        );
        strip_outline(&painter, area, true, false, theme::brick_hover());
    } else if drag.to < drag.len {
        let area = Rect::from_x_y_ranges(end..=rect.right(), rect.y_range());
        painter.rect_filled(area, 0.0, theme::background().gamma_multiply(0.85));
    }
    painter.vline(
        end - 1.0,
        rect.y_range(),
        Stroke::new(2.0, theme::brick_hover()),
    );

    let galley = painter.layout_no_wrap(
        t!("anim-hold-length", count = drag.to),
        FontId::proportional(HOLD_LABEL_SIZE),
        theme::on_brick(),
    );
    let pad = Vec2::new(10.0, 3.0);
    let size = galley.size() + pad * 2.0;
    let label = Rect::from_center_size(Pos2::new(end - 1.0, rect.top()), size);
    painter.rect_filled(label, size.y / 2.0, theme::brick_hover());
    painter.galley(label.min + pad, galley, theme::on_brick());
}

/// A choice from a frame's context menu.
enum MenuChoice {
    Hold(usize),
    Remove(usize),
    CaptureAfter(usize),
}

/// Space around the timeline and the viewer.
const PANEL_MARGIN: i8 = 14;
/// Space above and below the transport bar's controls.
const BAR_MARGIN: i8 = 8;

/// The viewer, framed on every side but the bottom, where the transport bar
/// sits against it.
fn viewer_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(theme::background())
        .inner_margin(egui::Margin {
            left: PANEL_MARGIN,
            right: PANEL_MARGIN,
            top: PANEL_MARGIN,
            bottom: 0,
        })
}

fn transport_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(theme::background())
        .inner_margin(egui::Margin::symmetric(PANEL_MARGIN, BAR_MARGIN))
}

fn timeline_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(theme::background())
        .inner_margin(egui::Margin::symmetric(PANEL_MARGIN, PANEL_MARGIN))
}

/// Identifies a take by its shot's key and its take number, which stay the
/// same while shots are renamed or reordered.
fn take_key(project: &Project, take: TakeId) -> Option<(ShotKey, u32)> {
    Some((project.shot(take.shot_id())?.key(), take.take))
}

fn frame_count(project: &Project, take: TakeId) -> usize {
    project.take(take).map_or(0, |t| t.frames().len())
}

/// The take's frame order, holds included.
fn frames_of(project: &Project, take: TakeId) -> Vec<u32> {
    project
        .take(take)
        .map_or_else(Vec::new, |t| t.frames().to_vec())
}

fn full_uv() -> Rect {
    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0))
}

/// Where a timeline frame's image is drawn in `rect`, and the part of the
/// image shown there. The image is the size it is in a frame of the widest
/// width, and a narrower frame crops its sides, keeping its middle (AT21).
fn cropped(rect: Rect, aspect: f32) -> (Rect, Rect) {
    let widest = Rect::from_center_size(rect.center(), Vec2::new(THUMB_SIZE.x, rect.height()));
    let full = fit(widest, aspect);
    let shown = full.intersect(rect);
    if !full.is_positive() || !shown.is_positive() {
        return (shown, full_uv());
    }
    let uv = |p: Pos2| ((p - full.min) / full.size()).to_pos2();
    (shown, Rect::from_min_max(uv(shown.min), uv(shown.max)))
}

/// The slider that sets the width of the timeline's frames (AT21). A double
/// click returns it to the widest, its default. `editing` holds the width
/// while the slider is dragged, so the settings are saved once when it is
/// let go. Returns the width to save, if one was settled on.
fn frame_width_slider(
    ui: &mut egui::Ui,
    saved: u16,
    editing: &mut Option<u16>,
) -> (egui::Response, Option<u16>) {
    let mut width = editing.unwrap_or(saved);
    ui.spacing_mut().slider_width = FRAME_WIDTH_SLIDER;
    let slider = egui::Slider::new(&mut width, FRAME_WIDTHS)
        .show_value(false)
        .trailing_fill(true);
    // A slider only senses drags, so it never reports a double click
    // without sensing clicks as well.
    let mut response = ui
        .add(slider)
        .interact(Sense::click())
        .on_hover_text(t!("anim-frame-width-hint"));
    if response.double_clicked() {
        width = *FRAME_WIDTHS.end();
        response.mark_changed();
    }
    if response.dragged() {
        *editing = Some(width);
        return (response, None);
    }
    *editing = None;
    let settled = (width != saved).then_some(width);
    (response, settled)
}

/// A number of frames to drag or type, shown as "12 frames" (AT7, AT8).
/// The onion skin opacity slider (AT8). A double click returns it to its
/// default.
fn opacity_slider(ui: &mut egui::Ui, opacity: &mut f32) -> egui::Response {
    let slider = egui::Slider::new(opacity, ONION_OPACITY)
        .show_value(false)
        .trailing_fill(true);
    // A slider only senses drags, so it never reports a double click
    // without sensing clicks as well.
    let mut response = ui.add(slider).interact(Sense::click());
    if response.double_clicked() {
        *opacity = DEFAULT_ONION_OPACITY;
        response.mark_changed();
    }
    response
}

fn frame_count_value(
    value: &mut usize,
    range: std::ops::RangeInclusive<usize>,
) -> egui::DragValue<'_> {
    egui::DragValue::new(value)
        .range(range)
        .speed(0.1)
        .custom_formatter(|n, _| t!("count-frames", count = n as usize))
        .custom_parser(parse_count)
}

/// The number in a frame count typed by the user, with or without the words
/// around it, so "12 frames" reads back as 12.
fn parse_count(text: &str) -> Option<f64> {
    let digits: String = text.chars().filter(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// The timecode of the frame at timeline position `index`, as hours,
/// minutes, seconds, and frames at `fps` (AT15).
fn timecode(index: usize, fps: u32) -> String {
    let fps = fps.max(1) as usize;
    let seconds = index / fps;
    let two = |n: usize| format!("{n:02}");
    t!(
        "anim-timecode",
        hours = two(seconds / 3600),
        minutes = two(seconds / 60 % 60),
        seconds = two(seconds % 60),
        frames = two(index % fps)
    )
}

/// The second that starts at timeline position `index` at `fps`, if one
/// does. The first second is not marked, as the ruler starts there (AT16).
fn second_mark(index: usize, fps: u32) -> Option<usize> {
    let fps = fps.max(1) as usize;
    (index > 0 && index.is_multiple_of(fps)).then_some(index / fps)
}

/// The position readout at the left of the transport bar: the timecode of
/// what the viewer shows (AT15). Returns where it ends.
///
/// It is set in the interface's font rather than a monospace one, with every
/// digit centred in a cell as wide as the widest digit so the readout does
/// not shift as the numbers change.
fn readout(painter: &egui::Painter, bar: Rect, fps: u32, shown: Shown) -> f32 {
    let index = match shown {
        Shown::Frame(index) | Shown::Live(index) | Shown::Black(index) => index,
    };
    let font = FontId::proportional(26.0);
    let glyph = |c: char| painter.layout_no_wrap(c.to_string(), font.clone(), theme::text());
    let digit_width = ('0'..='9').map(|c| glyph(c).size().x).fold(0.0, f32::max);
    let mut x = bar.left();
    for c in timecode(index, fps).chars() {
        let galley = glyph(c);
        let width = if c.is_ascii_digit() {
            digit_width
        } else {
            galley.size().x
        };
        let top = bar.center().y - galley.size().y / 2.0;
        let left = x + (width - galley.size().x) / 2.0;
        painter.galley(Pos2::new(left, top), galley, theme::text());
        x += width;
    }
    x
}

/// Splits a timeline card into its ruler and the image below it.
fn split_ruler(cell: Rect) -> (Rect, Rect) {
    let ruler = Rect::from_min_size(cell.min, Vec2::new(cell.width(), RULER_HEIGHT));
    let image = Rect::from_min_max(Pos2::new(cell.left(), ruler.bottom()), cell.max);
    (ruler, image)
}

/// A card's part of the ruler, with its label marked as the playhead when
/// the card is in the viewer (AT16).
fn ruler_label(painter: &egui::Painter, ruler: Rect, text: String, color: Color32, current: bool) {
    painter.rect_filled(ruler, 0.0, theme::surface());
    let color = if current { theme::on_brick() } else { color };
    let galley = painter.layout_no_wrap(text, FontId::proportional(RULER_FONT), color);
    if current {
        let flag = Rect::from_center_size(
            ruler.center(),
            Vec2::new(galley.size().x + 12.0, ruler.height()),
        );
        painter.rect_filled(flag, 0.0, theme::brick());
    }
    painter.galley(ruler.center() - galley.size() / 2.0, galley, color);
}

/// The gap before a frame. Clicking it moves the capture point there (AT13)
/// and dropping a frame on it moves the frame there (AT10).
/// A `linked` gap, between a frame and its holds, is drawn joining them,
/// with their `arrow` through it when it is between two holds (AT22).
fn gap_slot(ui: &mut egui::Ui, linked: bool, arrow: bool) -> egui::Response {
    let (cell, response) =
        ui.allocate_exact_size(Vec2::new(GAP_WIDTH, CARD_HEIGHT), Sense::click());
    if !ui.is_rect_visible(cell) {
        return response;
    }
    let (ruler, rect) = split_ruler(cell);
    ui.painter().rect_filled(ruler, 0.0, theme::surface());
    let painter = ui.painter_at(rect);
    if linked {
        // Fills the gap so the frame and its holds read as one strip,
        // outlined along its top and bottom. A move into it lands after
        // the holds, so it shows no drop line.
        painter.rect_filled(rect, 0.0, theme::border());
        if arrow {
            hold_arrow(&painter, rect.left(), rect.right(), rect.center().y, false);
        }
        strip_outline(&painter, rect, true, true, theme::text_dim());
        return response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(t!("anim-gap-hint"));
    }
    let x = rect.center().x;
    let line = |color, width| {
        painter.line_segment(
            [Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())],
            Stroke::new(width, color),
        );
    };
    if response.dnd_hover_payload::<usize>().is_some() {
        line(theme::brick_hover(), 3.0);
    } else if response.hovered() {
        line(theme::text_dim(), 1.0);
    }
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(t!("anim-gap-hint"))
}

/// A label in the top left corner of the viewer.
fn tag(painter: &egui::Painter, area: Rect, text: &str, fill: Color32) {
    let galley =
        painter.layout_no_wrap(text.to_owned(), FontId::proportional(11.0), theme::ON_IMAGE);
    let rect = Rect::from_min_size(
        area.min + Vec2::splat(8.0),
        galley.size() + Vec2::new(12.0, 6.0),
    );
    painter.rect_filled(rect, 0.0, fill);
    painter.galley(rect.min + Vec2::new(6.0, 3.0), galley, theme::ON_IMAGE);
}

/// How large a decoded frame is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Size {
    Thumb,
    Play,
}

impl Size {
    fn max_side(self) -> u32 {
        match self {
            Size::Thumb => THUMB_SIDE,
            Size::Play => PLAY_SIDE,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct FrameKey {
    number: u32,
    preview: Preview,
    size: Size,
}

impl FrameKey {
    fn thumb(number: u32) -> Self {
        Self {
            number,
            preview: Preview::Low,
            size: Size::Thumb,
        }
    }

    fn play(number: u32, preview: Preview) -> Self {
        Self {
            number,
            preview,
            size: Size::Play,
        }
    }
}

enum Slot {
    Loading,
    Ready(egui::TextureHandle),
    Failed,
}

type Job = (FrameKey, PathBuf);
type Decoded = (FrameKey, Result<egui::ColorImage, String>);

/// The active take's frames, decoded on a few background threads and kept as
/// textures for the timeline, onion skinning, and playback (AT6).
struct FrameCache {
    slots: HashMap<FrameKey, Slot>,
    jobs: Option<Sender<Job>>,
    sender: Sender<Decoded>,
    receiver: Receiver<Decoded>,
    ctx: Option<egui::Context>,
    /// Tells the decoding threads to skip what is left once the cache is
    /// dropped.
    cancelled: Arc<AtomicBool>,
}

impl Default for FrameCache {
    fn default() -> Self {
        let (sender, receiver) = mpsc::channel();
        Self {
            slots: HashMap::new(),
            jobs: None,
            sender,
            receiver,
            ctx: None,
            cancelled: Arc::new(AtomicBool::new(false)),
        }
    }
}

impl Drop for FrameCache {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

impl FrameCache {
    /// Turns decoded frames into textures. Called once per UI frame.
    fn receive(&mut self, ctx: &egui::Context) {
        self.ctx = Some(ctx.clone());
        for (key, result) in self.receiver.try_iter() {
            // A frame that is no longer wanted is dropped.
            let Some(slot) = self.slots.get_mut(&key) else {
                continue;
            };
            *slot = match result {
                Ok(image) => Slot::Ready(ctx.load_texture(
                    format!("frame_{}_{:?}_{:?}", key.number, key.preview, key.size),
                    image,
                    egui::TextureOptions::LINEAR,
                )),
                Err(_) => Slot::Failed,
            };
        }
    }

    /// Starts decoding a frame unless it is decoded or decoding already.
    fn request(&mut self, key: FrameKey, path: PathBuf) {
        if self.slots.contains_key(&key) {
            return;
        }
        let Some(jobs) = self.jobs() else {
            return;
        };
        if jobs.send((key, path)).is_ok() {
            self.slots.insert(key, Slot::Loading);
        }
    }

    fn slot(&self, key: FrameKey) -> Option<&Slot> {
        self.slots.get(&key)
    }

    fn ready(&self, key: FrameKey) -> Option<&egui::TextureHandle> {
        match self.slots.get(&key)? {
            Slot::Ready(texture) => Some(texture),
            Slot::Loading | Slot::Failed => None,
        }
    }

    /// Whether a frame is decoded, or failed to decode and never will.
    fn is_done(&self, key: FrameKey) -> bool {
        matches!(self.slots.get(&key), Some(Slot::Ready(_) | Slot::Failed))
    }

    /// Frees playback frames that are not in `wanted`, keeping thumbnails.
    fn retain_playback(&mut self, wanted: &HashSet<FrameKey>) {
        self.slots
            .retain(|key, _| key.size == Size::Thumb || wanted.contains(key));
    }

    /// The queue of the decoding threads, started on first use.
    fn jobs(&mut self) -> Option<&Sender<Job>> {
        if self.jobs.is_none() {
            let ctx = self.ctx.clone()?;
            let (jobs, queue) = mpsc::channel::<Job>();
            let queue = Arc::new(Mutex::new(queue));
            let threads = thread::available_parallelism().map_or(2, |n| n.get().clamp(1, 4));
            for _ in 0..threads {
                let queue = Arc::clone(&queue);
                let sender = self.sender.clone();
                let ctx = ctx.clone();
                let cancelled = Arc::clone(&self.cancelled);
                thread::spawn(move || {
                    loop {
                        let job = match queue.lock() {
                            Ok(queue) => queue.recv(),
                            Err(_) => return,
                        };
                        let Ok((key, path)) = job else {
                            return;
                        };
                        if cancelled.load(Ordering::Relaxed) {
                            continue;
                        }
                        let result = images::load(&path, key.size.max_side());
                        if sender.send((key, result)).is_err() {
                            return;
                        }
                        ctx.request_repaint();
                    }
                });
            }
            self.jobs = Some(jobs);
        }
        self.jobs.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::{Key, Modifiers};

    use super::*;

    #[test]
    fn default_onion_opacity_is_the_middle_of_its_range() {
        let middle = (ONION_OPACITY.start() + ONION_OPACITY.end()) / 2.0;
        assert!((DEFAULT_ONION_OPACITY - middle).abs() < f32::EPSILON);
    }

    #[test]
    fn double_click_resets_the_onion_opacity() {
        let ctx = egui::Context::default();
        let mut opacity = 0.8;
        let mut time = 0.0;
        // Runs one UI frame and returns where the slider is.
        let mut frame = |events: Vec<egui::Event>, opacity: &mut f32| {
            time += 0.05;
            let input = egui::RawInput {
                time: Some(time),
                events,
                ..Default::default()
            };
            let mut slider = Rect::NOTHING;
            let mut output = ctx.run_ui(input, |ui| {
                slider = opacity_slider(ui, opacity).rect;
            });
            // No renderer takes the font texture.
            output.textures_delta.clear();
            slider
        };
        let slider = frame(Vec::new(), &mut opacity);
        // Near the low end, so the clicks themselves move the handle away
        // from the default.
        let at = Pos2::new(slider.left() + 12.0, slider.center().y);
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(vec![egui::Event::PointerMoved(at)], &mut opacity);
        frame(vec![button(true)], &mut opacity);
        frame(vec![button(false)], &mut opacity);
        assert!(opacity < DEFAULT_ONION_OPACITY - 0.1, "{opacity}");
        frame(vec![button(true)], &mut opacity);
        frame(vec![button(false)], &mut opacity);
        assert_eq!(opacity, DEFAULT_ONION_OPACITY);
    }

    #[test]
    fn hold_handle_is_the_right_quarter_of_a_frame() {
        let card = Rect::from_min_size(Pos2::new(100.0, 0.0), Vec2::new(108.0, 72.0));
        assert!(!on_hold_handle(card, 100.0));
        assert!(!on_hold_handle(card, 180.0));
        assert!(on_hold_handle(card, 181.0));
        assert!(on_hold_handle(card, 208.0));
        assert!(!on_hold_handle(card, 209.0));
    }

    #[test]
    fn hold_drag_counts_the_frames_dragged_either_way() {
        let width = 108.0;
        let pitch = width + GAP_WIDTH;
        assert_eq!(run_length_dragged(1, 0.0, width), 1);
        assert_eq!(run_length_dragged(1, 0.4 * pitch, width), 1);
        assert_eq!(run_length_dragged(1, 0.6 * pitch, width), 2);
        assert_eq!(run_length_dragged(1, 3.0 * pitch, width), 4);
        assert_eq!(run_length_dragged(4, -2.0 * pitch, width), 2);
        // The frame itself always stays.
        assert_eq!(run_length_dragged(4, -9.0 * pitch, width), 1);
        // Narrow frames take less dragging per hold.
        assert_eq!(run_length_dragged(1, 3.0 * (36.0 + GAP_WIDTH), 36.0), 4);
    }

    #[test]
    fn holds_are_linked_to_their_frame() {
        let frames = [1, 2, 2, 2, 3, 3];
        assert_eq!(run_at(&frames, 0, 6), 0..1);
        assert_eq!(run_at(&frames, 1, 6), 1..4);
        assert_eq!(run_at(&frames, 3, 6), 1..4);
        assert_eq!(run_at(&frames, 5, 6), 4..6);
        // The capture point splits them.
        assert_eq!(run_at(&frames, 1, 2), 1..2);
        assert_eq!(run_at(&frames, 3, 2), 2..4);
        // A move into the gap between holds goes after them.
        assert_eq!(run_edge(&frames, 2, 6), 4);
        assert_eq!(run_edge(&frames, 1, 6), 1);
        assert_eq!(run_edge(&frames, 2, 2), 2);
    }

    #[test]
    fn holds_grow_and_shrink_at_their_end() {
        let mut frames = vec![1, 2, 3];
        resize_run(&mut frames, 1..2, 4);
        assert_eq!(frames, [1, 2, 2, 2, 2, 3]);
        resize_run(&mut frames, 1..5, 2);
        assert_eq!(frames, [1, 2, 2, 3]);
        // The frame itself always stays.
        resize_run(&mut frames, 1..3, 0);
        assert_eq!(frames, [1, 2, 3]);
        // A frame that is not there is not held.
        resize_run(&mut frames, 9..10, 2);
        assert_eq!(frames, [1, 2, 3]);
    }

    #[test]
    fn capture_point_follows_resized_and_moved_holds() {
        // Frames before the capture point push it along.
        assert_eq!(point_after_resize(5, 1..3, 4), 7);
        assert_eq!(point_after_resize(3, 1..3, 1), 2);
        // Frames after it leave it where it is.
        assert_eq!(point_after_resize(1, 1..3, 4), 1);
        // [a a b | c] moving a's to the end: [b | c a a]
        assert_eq!(point_after_move(3, 0..2, 4), 1);
        // [a | b b c] moving b's to the start: [b b a | c]
        assert_eq!(point_after_move(1, 1..3, 0), 3);
        // Moved into the capture point, they stay on their side of it.
        assert_eq!(point_after_move(3, 0..2, 3), 3);
        assert_eq!(point_after_move(1, 1..3, 1), 1);
        // Moves on one side of it leave it alone.
        assert_eq!(point_after_move(4, 0..1, 3), 4);
    }

    #[test]
    fn narrow_frames_crop_the_sides_of_their_image() {
        let card =
            |width: f32| Rect::from_center_size(Pos2::new(100.0, 50.0), Vec2::new(width, 72.0));
        // At the widest a 3:2 image fills the frame uncropped.
        let (shown, uv) = cropped(card(THUMB_SIZE.x), 1.5);
        assert_eq!(shown, card(THUMB_SIZE.x));
        assert_eq!(uv, full_uv());
        // A frame half as wide shows the middle half of the image, at the
        // same height.
        let (shown, uv) = cropped(card(54.0), 1.5);
        assert_eq!(shown, card(54.0));
        assert!(
            (uv.min.x - 0.25).abs() < 1e-4 && (uv.max.x - 0.75).abs() < 1e-4,
            "{uv:?}"
        );
        assert_eq!((uv.min.y, uv.max.y), (0.0, 1.0));
        // A wide image keeps the height it has at the widest.
        let (shown, uv) = cropped(card(54.0), 16.0 / 9.0);
        assert!((shown.height() - THUMB_SIZE.x * 9.0 / 16.0).abs() < 1e-3);
        assert_eq!(shown.width(), 54.0);
        assert!(uv.min.x > 0.0 && uv.max.x < 1.0);
    }

    #[test]
    fn frame_width_is_saved_when_let_go_and_resets_on_double_click() {
        let ctx = egui::Context::default();
        let mut time = 0.0;
        let mut editing = None;
        // Runs one UI frame and returns the slider and the width it settled on.
        let mut frame = |events: Vec<egui::Event>, saved: u16, editing: &mut Option<u16>| {
            time += 0.05;
            let input = egui::RawInput {
                time: Some(time),
                events,
                ..Default::default()
            };
            let mut result = (Rect::NOTHING, None);
            let mut output = ctx.run_ui(input, |ui| {
                let (response, settled) = frame_width_slider(ui, saved, editing);
                result = (response.rect, settled);
            });
            // No renderer takes the font texture.
            output.textures_delta.clear();
            result
        };
        let widest = *FRAME_WIDTHS.end();
        let (slider, _) = frame(Vec::new(), widest, &mut editing);
        let at = Pos2::new(slider.left() + 2.0, slider.center().y);
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(vec![egui::Event::PointerMoved(at)], widest, &mut editing);
        frame(vec![button(true)], widest, &mut editing);
        let (_, settled) = frame(vec![button(false)], widest, &mut editing);
        let narrow = settled.expect("a click settles on a width");
        assert!(narrow < widest - 40, "{narrow}");
        assert!(FRAME_WIDTHS.contains(&narrow));
        frame(vec![button(true)], narrow, &mut editing);
        let (_, settled) = frame(vec![button(false)], narrow, &mut editing);
        assert_eq!(settled, Some(widest));
        assert_eq!(editing, None);
    }

    #[test]
    fn playback_ends_on_live_view_or_black() {
        // Live view after the frames, when the camera has a frame (AT4).
        assert_eq!(play_end(true, false, Preview::Low, true), End::Live);
        assert_eq!(play_end(true, false, Preview::Low, false), End::Nothing);
        assert_eq!(play_end(true, false, Preview::High, true), End::Nothing);
        // Black instead, with or without a camera, in either mode (AT7).
        assert_eq!(play_end(true, true, Preview::Low, true), End::Black);
        assert_eq!(play_end(true, true, Preview::Low, false), End::Black);
        assert_eq!(play_end(true, true, Preview::High, true), End::Black);
        // Nothing after frames past the capture point (AT19).
        assert_eq!(play_end(false, true, Preview::Low, true), End::Nothing);
        assert_eq!(play_end(false, false, Preview::Low, true), End::Nothing);

        let tab = AnimationTab {
            playback: Some(Playback {
                frames: vec![1, 2],
                first: 0,
                preview: Preview::Low,
                end: End::Black,
                started: Some(Instant::now()),
            }),
            ..Default::default()
        };
        // The black frame takes one frame after the captured ones.
        assert_eq!(tab.playback.as_ref().map(Playback::len), Some(3));
        assert_eq!(tab.shown(Some(2), 2), Shown::Black(2));
    }

    #[test]
    fn ending_on_black_is_its_own_setting() {
        let ctx = egui::Context::default();
        let mut tab = AnimationTab::default();
        let mut time = 0.0;
        let mut frame = |events: Vec<egui::Event>, tab: &mut AnimationTab| {
            time += 0.05;
            let input = egui::RawInput {
                time: Some(time),
                events,
                ..Default::default()
            };
            let mut menu = Rect::NOTHING;
            let mut output = ctx.run_ui(input, |ui| {
                menu = ui
                    .scope(|ui| {
                        // A popup is as wide as what it holds.
                        ui.set_max_width(0.0);
                        tab.last_menu(ui);
                    })
                    .response
                    .rect;
            });
            output.textures_delta.clear();
            menu
        };
        let menu = frame(Vec::new(), &mut tab);
        assert!(!tab.end_black);
        // The toggle is the menu's last row.
        let at = Pos2::new(menu.center().x, menu.bottom() - 8.0);
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(vec![egui::Event::PointerMoved(at)], &mut tab);
        frame(vec![button(true)], &mut tab);
        frame(vec![button(false)], &mut tab);
        assert!(tab.end_black);
        // It leaves playing only the last frames as it was.
        assert!(!tab.limit);
    }

    #[test]
    fn changing_the_last_frames_count_turns_the_limit_on() {
        let ctx = egui::Context::default();
        let mut tab = AnimationTab::default();
        let before = tab.limit_frames;
        let mut time = 0.0;
        // Runs one UI frame of the menu and returns where its count is.
        let mut frame = |events: Vec<egui::Event>, tab: &mut AnimationTab| {
            time += 0.05;
            let input = egui::RawInput {
                time: Some(time),
                events,
                ..Default::default()
            };
            let mut menu = Rect::NOTHING;
            let mut output = ctx.run_ui(input, |ui| {
                menu = ui
                    .scope(|ui| {
                        // A popup is as wide as what it holds.
                        ui.set_max_width(0.0);
                        tab.last_menu(ui);
                    })
                    .response
                    .rect;
            });
            output.textures_delta.clear();
            menu
        };
        let menu = frame(Vec::new(), &mut tab);
        assert!(!tab.limit);
        // The count is the right hand column of the menu's first row.
        let at = Pos2::new(
            menu.right() - COUNT_SIZE.x / 2.0,
            menu.top() + COUNT_SIZE.y / 2.0,
        );
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(vec![egui::Event::PointerMoved(at)], &mut tab);
        frame(vec![button(at, true)], &mut tab);
        let to = at + Vec2::new(60.0, 0.0);
        frame(vec![egui::Event::PointerMoved(to)], &mut tab);
        frame(vec![button(to, false)], &mut tab);
        assert!(tab.limit_frames > before, "{}", tab.limit_frames);
        assert!(tab.limit);
    }

    fn ms(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    #[test]
    fn playback_follows_the_clock() {
        // 12 fps: a new frame every 83.3 ms.
        assert_eq!(position(ms(0), 12, 3, false), Some(0));
        assert_eq!(position(ms(83), 12, 3, false), Some(0));
        assert_eq!(position(ms(84), 12, 3, false), Some(1));
        assert_eq!(position(ms(249), 12, 3, false), Some(2));
        assert_eq!(position(ms(250), 12, 3, false), None);
        // A late redraw skips frames instead of slowing down (AT1).
        assert_eq!(position(ms(200), 12, 10, false), Some(2));
        assert_eq!(position(ms(10), 12, 0, true), None);
    }

    #[test]
    fn playback_starts_at_the_selected_frame() {
        // Nothing selected: the whole take up to the capture point, or its
        // last frames, then live view (AT4, AT7).
        assert_eq!(play_range(10, 10, None, None), (0, 10, true));
        assert_eq!(play_range(10, 6, None, Some(4)), (2, 6, true));
        assert_eq!(play_range(10, 3, None, Some(4)), (0, 3, true));
        // A selected frame starts playback, even with the limit on (AT19).
        assert_eq!(play_range(10, 10, Some(4), None), (4, 10, true));
        assert_eq!(play_range(10, 10, Some(1), Some(4)), (1, 10, true));
        // Past the capture point it plays to the end of the take, without
        // the live view frame, which belongs at the capture point.
        assert_eq!(play_range(10, 5, Some(7), None), (7, 10, false));
        assert_eq!(play_range(10, 5, Some(5), None), (5, 10, false));
        // A selection outside the take is ignored.
        assert_eq!(play_range(3, 3, Some(5), None), (0, 3, true));
    }

    #[test]
    fn finished_playback_returns_to_the_selected_frame() {
        let ctx = egui::Context::default();
        let mut tab = AnimationTab {
            view: View::Frame(2),
            playback: Some(Playback {
                frames: vec![3, 4],
                first: 2,
                preview: Preview::Low,
                end: End::Nothing,
                started: Some(Instant::now() - Duration::from_secs(1)),
            }),
            ..Default::default()
        };
        assert_eq!(tab.advance(&ctx, 12), None);
        assert!(tab.playback.is_none());
        assert_eq!(tab.view, View::Frame(2));
    }

    #[test]
    fn finished_playback_stays_on_black() {
        let ctx = egui::Context::default();
        let mut tab = AnimationTab {
            view: View::Frame(2),
            playback: Some(Playback {
                frames: vec![3, 4],
                first: 2,
                preview: Preview::Low,
                end: End::Black,
                started: Some(Instant::now() - Duration::from_secs(1)),
            }),
            ..Default::default()
        };
        assert_eq!(tab.advance(&ctx, 12), None);
        assert!(tab.playback.is_none());
        // The black frame stays in the viewer, at the capture point, in
        // the place of the frame before it.
        assert_eq!(
            tab.black,
            Some(Black {
                at: 4,
                last: Some(FrameKey::play(4, Preview::Low)),
            })
        );
        assert_eq!(tab.shown(None, 6), Shown::Black(4));
        // Until the user does something else.
        tab.halt();
        assert_eq!(tab.shown(None, 6), Shown::Frame(2));
    }

    #[test]
    fn looping_starts_over() {
        assert_eq!(position(ms(250), 12, 3, true), Some(0));
        assert_eq!(position(ms(1000), 24, 5, true), Some(4));
        assert_eq!(position(ms(1000), 30, 30, true), Some(0));
    }

    #[test]
    fn repaints_when_the_next_frame_is_due() {
        assert_eq!(until_next(ms(0), 8), ms(125));
        assert_eq!(until_next(ms(100), 8), ms(25));
        assert_eq!(until_next(ms(125), 8), ms(125));
    }

    #[test]
    fn timecode_counts_frames_at_the_frame_rate() {
        assert_eq!(timecode(0, 12), "00:00:00:00");
        assert_eq!(timecode(11, 12), "00:00:00:11");
        assert_eq!(timecode(12, 12), "00:00:01:00");
        assert_eq!(timecode(25, 24), "00:00:01:01");
        assert_eq!(timecode(60 * 15 + 7, 15), "00:01:00:07");
        assert_eq!(timecode(3600 * 30 + 29, 30), "01:00:00:29");
        assert_eq!(timecode(8 * 59, 8), "00:00:59:00");
    }

    #[test]
    fn ruler_marks_where_each_second_starts() {
        assert_eq!(second_mark(0, 12), None);
        assert_eq!(second_mark(11, 12), None);
        assert_eq!(second_mark(12, 12), Some(1));
        assert_eq!(second_mark(13, 12), None);
        assert_eq!(second_mark(24, 12), Some(2));
        assert_eq!(second_mark(30, 30), Some(1));
        assert_eq!(second_mark(16, 8), Some(2));
    }

    #[test]
    fn readout_follows_what_the_viewer_shows() {
        let mut tab = AnimationTab::default();
        // Live view stands where the next capture goes (AT13).
        assert_eq!(tab.shown(None, 10), Shown::Live(10));
        tab.capture_at = Some(4);
        assert_eq!(tab.shown(None, 10), Shown::Live(4));
        tab.view = View::Frame(2);
        assert_eq!(tab.shown(None, 10), Shown::Frame(2));

        // Playing the last three frames before the capture point, then the
        // live view frame (AT4, AT7).
        tab.playback = Some(Playback {
            frames: vec![2, 3, 4],
            first: 1,
            preview: Preview::Low,
            end: End::Live,
            started: Some(Instant::now()),
        });
        // Live view takes one frame after the captured ones.
        assert_eq!(tab.playback.as_ref().map(Playback::len), Some(4));
        assert_eq!(tab.shown(Some(0), 10), Shown::Frame(1));
        assert_eq!(tab.shown(Some(2), 10), Shown::Frame(3));
        assert_eq!(tab.shown(Some(3), 10), Shown::Live(4));
        // Decoding before playback starts shows the view.
        assert_eq!(tab.shown(None, 10), Shown::Frame(2));
    }

    #[test]
    fn frame_counts_read_back_what_they_show() {
        for count in [1, 5, 12, 120] {
            let shown = t!("count-frames", count = count);
            assert_eq!(parse_count(&shown), Some(count as f64), "{shown}");
        }
        assert_eq!(parse_count(" 7 "), Some(7.0));
        assert_eq!(parse_count("frames"), None);
    }

    /// The commands the tab reads from one key press.
    fn press(ctx: &egui::Context, key: Key, modifiers: Modifiers) -> Vec<Command> {
        let mut tab = AnimationTab::default();
        let input = egui::RawInput {
            events: vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            }],
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| tab.read_keys(ui.ctx()));
        output.textures_delta.clear();
        // Let the key go, or egui reads the next press of it as a repeat.
        let release = egui::RawInput {
            events: vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed: false,
                repeat: false,
                modifiers,
            }],
            ..Default::default()
        };
        let mut output = ctx.run_ui(release, |_| {});
        output.textures_delta.clear();
        tab.commands
    }

    #[test]
    fn shortcuts_match_k2() {
        let ctx = egui::Context::default();
        let none = Modifiers::NONE;
        let key = |k| press(&ctx, k, none);
        assert_eq!(key(Key::Enter), [Command::Capture]);
        assert_eq!(key(Key::Space), [Command::PlayStop]);
        assert_eq!(key(Key::ArrowLeft), [Command::Previous]);
        assert_eq!(key(Key::ArrowRight), [Command::Next]);
        assert_eq!(key(Key::Home), [Command::First]);
        assert_eq!(key(Key::End), [Command::Last]);
        assert_eq!(key(Key::Escape), [Command::Live]);
        assert_eq!(key(Key::Delete), [Command::Remove]);
        assert_eq!(key(Key::O), [Command::Overlay]);
        assert_eq!(key(Key::G), [Command::Guides]);
        assert_eq!(key(Key::L), [Command::Loop]);
        assert_eq!(key(Key::H), [Command::HighRes]);
        assert_eq!(key(Key::T), [Command::Timeline]);
        assert_eq!(key(Key::A), []);
        let command = Modifiers::COMMAND;
        assert_eq!(press(&ctx, Key::Z, command), [Command::Undo]);
        assert_eq!(
            press(&ctx, Key::Z, command.plus(Modifiers::SHIFT)),
            [Command::Redo]
        );
        // File menu shortcuts are left alone (F10).
        assert_eq!(press(&ctx, Key::O, command), []);
        assert_eq!(press(&ctx, Key::Enter, Modifiers::ALT), []);
    }

    #[test]
    fn shortcuts_follow_the_keymap() {
        let ctx = egui::Context::default();
        let mut keymap = keymap::Keymap::default();
        let space = keymap::Shortcut::key(Key::Space);
        keymap.remove(Command::PlayStop, space);
        keymap
            .add(Command::PlayStop, keymap::Shortcut::key(Key::K))
            .unwrap();
        keymap
            .add(Command::PlayStop, keymap::Shortcut::key(Key::P))
            .unwrap();
        keymap::install(&ctx, keymap);
        assert_eq!(press(&ctx, Key::K, Modifiers::NONE), [Command::PlayStop]);
        assert_eq!(press(&ctx, Key::P, Modifiers::NONE), [Command::PlayStop]);
        assert_eq!(press(&ctx, Key::Space, Modifiers::NONE), []);
    }
}
