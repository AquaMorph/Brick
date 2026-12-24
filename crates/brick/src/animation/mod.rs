//! The Animation tab: live view with onion skinning or the difference from
//! the previous frame (AT8, AT18), composition guides (AT20), capture, the
//! timeline, frame edits with undo, playback, and the transport bar and ruler
//! (W5, AT1-AT20, K1, K2), with the shot's audio heard as it plays and seen
//! under the timeline, its reference video beside it (AU8-AU11), and
//! reference drawings over the viewer (AT28-AT38).

use eframe::egui::{self, Pos2, Rect};

use crate::camera::Cameras;
use crate::countdown::{self, Countdown};
use crate::difference::Difference;
use crate::direct::no_take;
use crate::guides::GuidesControl;
use crate::keymap::{self, Command, Group};
use crate::media::{Cue, ShotMedia};
use crate::notes_panel::NotesPanel;
use brick_project::{Block, Preview, Project, ShotKey, TakeId, Titles, XSheet};

mod beside;
mod drawing;
mod edit;
mod frame_cache;
mod landing;
mod overlay;
mod playback;
mod reference;
mod replace;
mod rig;
mod series;
mod timeline;
mod transport;
mod viewer;
mod waveform;
mod xsheet;

pub use beside::{Beside, SidePanel};
pub use overlay::Overlay;
pub(crate) use playback::{position, until_next};
pub use replace::Replaces;
pub use rig::RigMove;
pub use timeline::FRAME_WIDTHS;
pub(crate) use transport::{
    BAR_GROUP_GAP, BAR_MARGIN, READOUT_SIZE, TRANSPORT_HEIGHT, readout, transport_frame,
};
pub use xsheet::{XSHEET_WIDTHS, column_title};

use drawing::DrawingView;
use edit::History;
use frame_cache::{FrameCache, FrameKey};
use overlay::DEFAULT_ONION_OPACITY;
use playback::{Black, Playback};
use series::{FramesDialog, LONG_PRESS, Series};
use timeline::{HoldDrag, TIMELINE_HEIGHT, timeline_frame};
use viewer::viewer_frame;
pub use waveform::{DEFAULT_WAVE_HEIGHT, WAVE_HEIGHTS};
use waveform::{WAVE_GAP, wave_open};
use xsheet::{Clip, XSheetView, xsheet_frame};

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
    /// Whether the X-sheet is shown (AT26).
    pub xsheet_shown: bool,
    /// The width of the X-sheet, within `XSHEET_WIDTHS` (AT26), which the
    /// reference video takes when it is in its place (AU10).
    pub xsheet_width: u16,
    /// Whether the reference video is shown (AU10).
    pub reference_shown: bool,
    /// Whether the reference video is in a window of its own rather than
    /// in the X-sheet's place (AU11).
    pub reference_window: bool,
    /// Whether playback is heard (AU8).
    pub muted: bool,
    /// Whether the waveform under the timeline is shown (AU9).
    pub waveform_shown: bool,
    /// The height of the waveform, within `WAVE_HEIGHTS` (AU9).
    pub waveform_height: u16,
    /// Whether the drawing panel is shown in the X-sheet's place (AT28).
    pub drawing_shown: bool,
    /// Whether the notes are shown in the X-sheet's place (DT16).
    pub notes_shown: bool,
}

impl Default for Remembered {
    fn default() -> Self {
        Self {
            timeline_collapsed: false,
            overlay: Overlay::default(),
            frame_width: *FRAME_WIDTHS.end(),
            xsheet_shown: false,
            xsheet_width: *XSHEET_WIDTHS.start(),
            reference_shown: false,
            reference_window: false,
            muted: false,
            waveform_shown: true,
            waveform_height: DEFAULT_WAVE_HEIGHT,
            drawing_shown: false,
            notes_shown: false,
        }
    }
}

/// What the panel at the right of the viewer shows (AT26, AT28, AU10).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sidebar {
    None,
    XSheet,
    Reference,
    Drawing,
    Notes,
}

impl Remembered {
    /// What the panel at the right of the viewer shows. The reference
    /// video, while it is not in its own window, the drawing panel, and the
    /// notes take the X-sheet's place (AT28, AU10, DT16).
    pub fn sidebar(&self) -> Sidebar {
        if self.reference_shown && !self.reference_window {
            Sidebar::Reference
        } else if self.drawing_shown {
            Sidebar::Drawing
        } else if self.notes_shown {
            Sidebar::Notes
        } else if self.xsheet_shown {
            Sidebar::XSheet
        } else {
            Sidebar::None
        }
    }

    /// Shows or hides the X-sheet, in the place of the reference video or
    /// the drawing panel if one is there (AT26, AT28, AU10).
    pub fn toggle_xsheet(&mut self) {
        let shown = self.sidebar() != Sidebar::XSheet;
        self.xsheet_shown = shown;
        if shown {
            self.drawing_shown = false;
            self.notes_shown = false;
            if self.sidebar() == Sidebar::Reference {
                self.reference_shown = false;
            }
        }
    }

    /// Shows or hides the drawing panel, in the place of the X-sheet or the
    /// reference video if one is there (AT28).
    pub fn toggle_drawing(&mut self) {
        let shown = self.sidebar() != Sidebar::Drawing;
        self.drawing_shown = shown;
        if shown {
            self.xsheet_shown = false;
            self.notes_shown = false;
            if self.sidebar() == Sidebar::Reference {
                self.reference_shown = false;
            }
        }
    }

    /// Shows or hides the reference video. Beside the viewer it takes the
    /// place of the X-sheet or the drawing panel (AT28, AU10, AU11).
    pub fn toggle_reference(&mut self) {
        self.reference_shown = !self.reference_shown;
        if self.reference_shown && !self.reference_window {
            self.xsheet_shown = false;
            self.drawing_shown = false;
            self.notes_shown = false;
        }
    }

    /// Shows or hides the notes, in the place of the X-sheet, the drawing
    /// panel, or the reference video if one is there (DT16).
    pub fn toggle_notes(&mut self) {
        let shown = self.sidebar() != Sidebar::Notes;
        self.notes_shown = shown;
        if shown {
            self.xsheet_shown = false;
            self.drawing_shown = false;
            if self.sidebar() == Sidebar::Reference {
                self.reference_shown = false;
            }
        }
    }

    /// Shows the reference video in a window of its own, or beside the
    /// viewer in the place of the X-sheet or the drawing panel (AT28, AU10,
    /// AU11).
    pub fn show_reference_in(&mut self, window: bool) {
        self.reference_window = window;
        self.reference_shown = true;
        if !window {
            self.xsheet_shown = false;
            self.drawing_shown = false;
            self.notes_shown = false;
        }
    }
}

/// Requests from the tab that the app carries out.
pub enum Action {
    /// Capture a frame into the active take at this timeline position (AT2,
    /// AT13), in place of the frame `replace` and its holds just after it,
    /// when there is one (AT47).
    Capture {
        at: usize,
        replace: Option<Replaces>,
    },
}

/// What the viewer shows when nothing is playing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum View {
    #[default]
    Live,
    /// A captured frame, by timeline position (AT9).
    Frame(usize),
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
    /// The captured frame the viewer last drew, kept in sight while the
    /// next one stepped to is decoded (AT9).
    viewed: Option<FrameKey>,
    /// What the frames kept decoded while nothing plays were last chosen
    /// for, and from which preview (AT6, AT9).
    kept: std::collections::HashSet<FrameKey>,
    commands: Vec<Command>,
    /// When the shortcut that removes the previous frame was last pressed,
    /// in egui's input time, waiting for the second press (AT39).
    remove_tap: Option<f64>,
    /// Scroll the timeline to the frame being shown.
    follow: bool,
    /// The frame width while its slider is dragged, saved when it is let go
    /// (AT21).
    frame_width_drag: Option<u16>,
    /// The waveform's height while its slider is dragged (AU9).
    wave_height_drag: Option<u16>,
    /// A drag out of a frame's hold handle, adding holds (AT22).
    hold_drag: Option<HoldDrag>,
    runs: timeline::Runs,
    /// The seconds a capture waits, picked in Settings (F26).
    capture_delay: u8,
    /// A capture waiting for its delay to run out (F26).
    countdown: Option<Countdown>,
    /// Frames being captured one after another (AT45).
    series: Option<Series>,
    /// How many frames a series picked from the Capture menu, or typed,
    /// captures, before it starts (AT45, AT46).
    start_series: Option<u32>,
    /// Whether no capture is waiting for the lights or the camera, so the
    /// next frame of a series can be taken (AT45).
    capture_ready: bool,
    /// When the capture key was pressed, in egui's input time, while it is
    /// held to tell a press from a long press (AT46).
    capture_press: Option<f64>,
    /// The dialog asking how many frames to capture (AT46).
    frames_dialog: Option<FramesDialog>,
    /// The count the dialog last took, which it opens on next (AT46).
    last_series: u32,
    /// The X-sheet's cell being edited and where it is scrolled (AT23-AT26).
    xsheet_view: XSheetView,
    /// The X-sheet's width as last drawn, so it is saved only once it
    /// stops changing, not while it slides in or out (AT26).
    xsheet_drawn: f32,
    /// The default X-sheet column titles, picked in Settings (F29).
    xsheet_titles: Titles,
    /// The X-sheet as it was before the change under way, to undo it as
    /// one (AT44).
    xsheet_before: Option<XSheet>,
    /// What the X-sheet last copied, as text and as it was, so it pastes
    /// back with what text cannot hold (AT40).
    xsheet_copied: Option<(String, Block)>,
    /// Clipboard commands for the X-sheet (AT40).
    xsheet_clips: Vec<Clip>,
    /// Whether the X-sheet's selected cells are to be cleared, from another
    /// tab's shortcut (AT48).
    xsheet_clear: bool,
    /// The X-sheet as another tab shows it beside its details (AT48).
    beside: beside::Host,
    /// What the panel at the right of the viewer showed last, kept in it
    /// while it slides away.
    sidebar_drawn: Sidebar,
    /// When the panel at the right of the viewer last switched from one
    /// panel to another, in seconds of egui's clock, so the new one fades
    /// in.
    sidebar_switched: f64,
    /// The panel whose place the panel beside the viewer last took, which
    /// says the side it slides in from.
    sidebar_from: Sidebar,
    /// The drawings being drawn and changed, and the points they follow
    /// (AT28-AT38).
    drawing: DrawingView,
    /// A frame being captured again in its place (AT47).
    replacing: Option<replace::Replace>,
    /// The frame just captured, on its way to its card (AT49).
    landing: crate::landing::Landing,
    /// The MOCO rig on its way into position (MC8).
    rig: Option<RigMove>,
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
            viewed: None,
            kept: Default::default(),
            commands: Vec::new(),
            remove_tap: None,
            follow: false,
            frame_width_drag: None,
            wave_height_drag: None,
            hold_drag: None,
            runs: Default::default(),
            capture_delay: 0,
            countdown: None,
            series: None,
            start_series: None,
            capture_ready: false,
            capture_press: None,
            frames_dialog: None,
            last_series: Self::DEFAULT_SERIES,
            xsheet_view: XSheetView::default(),
            xsheet_drawn: 0.0,
            xsheet_titles: Titles::default(),
            xsheet_before: None,
            xsheet_copied: None,
            xsheet_clips: Vec::new(),
            xsheet_clear: false,
            beside: beside::Host::default(),
            sidebar_drawn: Sidebar::XSheet,
            sidebar_switched: f64::NEG_INFINITY,
            sidebar_from: Sidebar::XSheet,
            drawing: DrawingView::default(),
            replacing: None,
            landing: Default::default(),
            rig: None,
        }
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

/// Space around the timeline and the viewer.
const PANEL_MARGIN: i8 = 14;

/// The most seconds between the two presses that remove the previous frame
/// (AT39).
const DOUBLE_TAP: f64 = 0.5;

/// Seconds a panel taking another's place beside the viewer takes to fade
/// in, as long as a tab switch (U12).
const SIDEBAR_SWITCH: f32 = 0.15;

/// How opaque the panel beside the viewer is at `now`, having taken another
/// panel's place at `since`: it fades in, quick at first and slowing to a
/// stop (U12).
fn switch_opacity(since: f64, now: f64) -> f32 {
    let t = ((now - since) as f32 / SIDEBAR_SWITCH).clamp(0.0, 1.0);
    egui::emath::easing::cubic_out(t)
}

/// Points a panel beside the viewer slides in from as it takes another's
/// place.
const SIDEBAR_SLIDE: f32 = 24.0;

impl Sidebar {
    /// Where the panel's button is in the tab bar, from the left (U3).
    fn place(self) -> i8 {
        match self {
            Sidebar::None => 0,
            Sidebar::Reference => 1,
            Sidebar::Drawing => 2,
            Sidebar::XSheet => 3,
            Sidebar::Notes => 4,
        }
    }
}

/// How far across the panel beside the viewer is drawn, `progress` of the
/// way through taking the place of `from`: it comes in from the side its
/// button is on, from `from`'s, as the tab bar's highlight moves (U12).
fn switch_offset(from: Sidebar, to: Sidebar, progress: f32) -> f32 {
    let side = f32::from((to.place() - from.place()).signum());
    side * SIDEBAR_SLIDE * (1.0 - progress)
}

/// Draws `add_contents` moved `dx` points across, kept within where it would
/// have been drawn. Only what is drawn moves, not where it is laid out or
/// clicked, which a slide this short and quick never shows.
fn slid<R>(ui: &mut egui::Ui, dx: f32, add_contents: impl FnOnce(&mut egui::Ui) -> R) -> R {
    use egui::layers::ShapeIdx;
    let layer = ui.layer_id();
    let bounds = ui.clip_rect();
    let start = ui.ctx().graphics(|g| {
        g.get(layer)
            .map_or(ShapeIdx(0), egui::layers::PaintList::next_idx)
    });
    let inner = add_contents(ui);
    if dx != 0.0 {
        let move_by = egui::emath::TSTransform::from_translation(egui::vec2(dx, 0.0));
        ui.ctx().graphics_mut(|g| {
            let list = g.entry(layer);
            for i in start.0..list.next_idx().0 {
                list.mutate_shape(ShapeIdx(i), |shape| {
                    shape.transform(move_by);
                    shape.clip_rect = shape.clip_rect.intersect(bounds);
                });
            }
        });
    }
    inner
}

/// Takes the clipboard commands out of `input`, for the X-sheet (AT40).
fn take_clips(input: &mut egui::InputState) -> Vec<Clip> {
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
    clips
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

impl AnimationTab {
    /// Reads the tab's keyboard shortcuts before any widget can react to the
    /// keys, so they work without focusing a control (K1). Nothing is read
    /// while a text field has focus, or while a menu is open so its own keys
    /// keep working. A cell of the X-sheet being edited counts as a text
    /// field even as Escape takes its focus away, so Escape is the cell's
    /// (AT25).
    pub fn read_keys(&mut self, ctx: &egui::Context) {
        self.read_capture_press(ctx);
        if ctx.text_edit_focused() || self.editing_xsheet() || egui::Popup::is_any_open(ctx) {
            return;
        }
        let keymap = keymap::current(ctx);
        let (found, clips) = ctx.input_mut(|input| {
            let found = keymap.consume(input, |command, _| command.group() == Group::Animation);
            // The clipboard's, for the X-sheet (AT40).
            (found, take_clips(input))
        });
        self.xsheet_clips.extend(clips);
        let now = ctx.input(|input| input.time);
        for (command, repeat) in found
            .into_iter()
            .chain(crate::controllers::commands(ctx, &keymap.controllers))
        {
            if repeat && !command.repeats() {
                continue;
            }
            if command == Command::RemovePrevious {
                // Pressed twice in quick succession, so one stray press
                // never removes a frame (AT39).
                match self.remove_tap.take() {
                    Some(tapped) if now - tapped <= DOUBLE_TAP => self.commands.push(command),
                    _ => self.remove_tap = Some(now),
                }
                continue;
            }
            self.remove_tap = None;
            // Captures once the key is let go, unless it is held long
            // enough to ask how many frames to capture (AT46). Stopping a
            // countdown or a series is at once.
            if command == Command::Capture && self.countdown.is_none() && self.series.is_none() {
                if self.capture_press.is_none() {
                    self.capture_press = Some(now);
                    ctx.request_repaint_after_secs(LONG_PRESS as f32);
                }
                continue;
            }
            self.commands.push(command);
        }
    }

    /// Selects a drawing, as clicking it in the panel does.
    #[cfg(test)]
    pub fn select_drawing(&mut self, id: u32) {
        self.drawing.select(id);
    }

    /// Whether a dialog of the tab is open, which takes the keyboard, such
    /// as the one confirming a column of the X-sheet is removed (AT42).
    pub fn dialog_open(&self) -> bool {
        self.xsheet_dialog_open() || self.frames_dialog.is_some()
    }

    /// Forgets the undo and redo history, for example once the trash it
    /// restores images from has been emptied (AT11, P8).
    pub fn clear_history(&mut self) {
        self.history = History::default();
    }

    /// Stops playback, and a capture counting down, for example when
    /// another tab is shown (F9, F26), and lets go of the X-sheet's cell
    /// being edited.
    pub fn stop(&mut self) {
        self.stop_playing();
        self.stop_xsheet();
    }

    /// Stops playback and a capture counting down, leaving the X-sheet as
    /// it is, for another tab that shows it (F9, F26, AT48).
    pub fn stop_playing(&mut self) {
        self.halt();
        self.commands.clear();
        self.remove_tap = None;
        self.countdown = None;
        self.series = None;
        self.start_series = None;
        self.capture_press = None;
        self.drawing.cancel();
    }

    /// Lets go of the X-sheet's cell being edited, keeping what is typed
    /// in it, and of the clipboard commands waiting for it.
    pub fn stop_xsheet(&mut self) {
        self.xsheet_clips.clear();
        self.xsheet_clear = false;
        self.stop_editing_xsheet();
    }

    /// The seconds a capture waits before it is taken (F26).
    pub fn set_capture_delay(&mut self, seconds: u8) {
        self.capture_delay = seconds;
    }

    /// The longest side of a frame decoded for playback, viewing a captured
    /// frame, and onion skinning, picked in Settings (F38).
    pub fn set_play_side(&mut self, side: u32) {
        self.frames.set_play_side(side);
    }

    /// The default X-sheet column titles, picked in Settings (F29).
    pub fn set_xsheet_titles(&mut self, titles: Titles) {
        self.xsheet_titles = titles;
    }

    /// The timeline position, from 0, of the frame the next capture takes
    /// in the active take (AT13), which the lights are set for (LT11).
    pub fn capture_index(&self, project: &Project) -> Option<usize> {
        let take = project.active()?;
        if take_key(project, take) != self.take {
            // Another take is active, whose capture point starts at its end.
            return Some(frame_count(project, take));
        }
        Some(self.capture_point(frame_count(project, take)))
    }

    /// What of the shot's audio plays with the frames playing, if any
    /// (AU8).
    pub fn cue(&self) -> Option<Cue> {
        let playback = self.playback.as_ref()?;
        Some(Cue {
            from: playback.first,
            frames: playback.len(),
            looping: self.looping,
            started: playback.started?,
        })
    }

    /// Draws the tab. `remembered` holds what the tab keeps in the
    /// application settings, which the tab changes when the user asks.
    #[allow(clippy::too_many_arguments)]
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        project: &mut Project,
        cameras: &mut Cameras,
        media: &mut ShotMedia,
        notes: &mut NotesPanel,
        errors: &mut Vec<String>,
        actions: &mut Vec<Action>,
        remembered: &mut Remembered,
    ) {
        let Some(take) = project.active() else {
            if self.take.is_some() {
                self.reset(None);
            }
            // Nothing to capture into.
            self.frames_dialog = None;
            self.start_series = None;
            no_take(ui, t!("anim-no-take"));
            return;
        };
        let key = take_key(project, take);
        if key != self.take {
            self.reset(key);
        }
        let ctx = ui.ctx().clone();
        self.frames.receive(&ctx);
        self.landing.drawn(&ctx);
        self.overlay = remembered.overlay;
        // A change to the X-sheet ends when nothing on it is under way, so
        // undo takes it back whole (AT44).
        if self.xsheet_idle() {
            self.commit_xsheet(project, take.shot_id());
        }
        if let Some(count) = self.frames_dialog(&ctx, project.frame_rate().fps()) {
            self.start_series = Some(count);
        }
        if let Some(count) = self.start_series.take() {
            self.begin_series(count, project, take, cameras, errors, actions);
        }

        for command in std::mem::take(&mut self.commands) {
            if command == Command::Timeline {
                remembered.timeline_collapsed = !remembered.timeline_collapsed;
                // Expanding shows the frame in the viewer.
                self.follow |= !remembered.timeline_collapsed;
                continue;
            }
            if command == Command::XSheet {
                remembered.toggle_xsheet();
                continue;
            }
            if command == Command::Reference {
                remembered.toggle_reference();
                continue;
            }
            if command == Command::Drawing {
                remembered.toggle_drawing();
                continue;
            }
            if command == Command::Notes {
                remembered.toggle_notes();
                continue;
            }
            // While the drawing panel is shown, the selected drawing is
            // removed rather than the frame (AT30).
            if command == Command::Remove
                && remembered.sidebar() == Sidebar::Drawing
                && let Some(id) = self.drawing.selected()
            {
                self.remove_drawing(project, take, id);
                continue;
            }
            // While the X-sheet has a selection, its cells are cleared
            // rather than the frame removed (AT40).
            if command == Command::Remove
                && remembered.sidebar() == Sidebar::XSheet
                && self.xsheet_selected()
            {
                self.clear_xsheet_selection(&ctx, project, take, errors);
                continue;
            }
            if command == Command::Live {
                self.drawing.cancel();
                self.deselect_xsheet();
            }
            if command == Command::Mute {
                remembered.muted = !remembered.muted;
                continue;
            }
            self.command(command, project, take, cameras, errors, actions);
        }
        let frame_width = &mut remembered.frame_width;
        let collapsed = &mut remembered.timeline_collapsed;
        self.clamp(project, take);
        self.check_replace(project, take);
        if self.countdown.is_some_and(|c| c.done(&ctx)) {
            self.countdown = None;
            self.take_capture(project, take, cameras, errors, actions);
        }
        self.continue_series(project, take, cameras, errors, actions);
        let fps = project.frame_rate().fps();
        let playing = self.advance(&ctx, fps);
        let shown = self.shown(playing, frame_count(project, take));
        // Points drawings follow are followed into live view while it is
        // shown (AT35).
        let live = matches!(shown, Shown::Live(_))
            .then(|| cameras.live_frame().cloned())
            .flatten();
        self.follow_drawings(&ctx, project, take, live.as_ref());

        // The timeline, its frame edit controls with it, slides away
        // entirely when collapsed (AT17).
        let hidden = egui::Panel::bottom("animation_timeline_collapsed")
            .resizable(false)
            .show_separator_line(false)
            .exact_size(0.0)
            .frame(egui::Frame::NONE);
        // The waveform of the shot's audio under the frames, when it has
        // any (AU9).
        let waveform = media.waveform();
        let wave_shown = &mut remembered.waveform_shown;
        let wave_height = &mut remembered.waveform_height;
        // It slides open and shut rather than jumping.
        let wave = match waveform {
            Some(_) => {
                let height = f32::from(self.wave_height_drag.unwrap_or(*wave_height));
                (WAVE_GAP + height) * wave_open(&ctx, *wave_shown)
            }
            None => 0.0,
        };
        let full = egui::Panel::bottom("animation_timeline")
            .resizable(false)
            .exact_size(TIMELINE_HEIGHT + wave + 2.0 * f32::from(PANEL_MARGIN))
            .frame(timeline_frame());
        let mut expanded = !*collapsed;
        egui::Panel::show_switched(ui, &mut expanded, hidden, full, |ui, expanded| {
            if expanded {
                self.timeline(
                    ui,
                    project,
                    take,
                    cameras,
                    errors,
                    shown,
                    frame_width,
                    waveform,
                    wave_shown,
                    wave_height,
                );
            }
        });

        let len = frame_count(project, take);
        // The guides are the project's, shared with the Cinematography tab
        // (AT20).
        let saved = project.guides();
        let mut guides = saved;
        // The transport bar can show or hide the drawings too (AT29).
        let drawings_saved = self.drawings(project, take).map(|d| !d.hidden);
        let mut drawings_shown = drawings_saved;
        let has_audio = !media.mix().is_empty();
        egui::Panel::bottom("animation_transport")
            .resizable(false)
            .show_separator_line(false)
            .exact_size(TRANSPORT_HEIGHT + 2.0 * f32::from(BAR_MARGIN))
            .frame(transport_frame())
            .show(ui, |ui| {
                let muted = has_audio.then_some(remembered.muted);
                self.transport(
                    ui,
                    fps,
                    len,
                    shown,
                    cameras,
                    !remembered.timeline_collapsed,
                    &mut guides,
                    &mut drawings_shown,
                    muted,
                );
            });
        if drawings_shown != drawings_saved
            && let Some(shown) = drawings_shown
            && let Some(drawings) = self.drawings_mut(project, take)
        {
            drawings.hidden = !shown;
        }
        if guides != saved
            && let Err(e) = project.set_guides(guides)
        {
            errors.push(t!("error-save-guides", error = e.to_string()));
        }

        // The X-sheet, or the reference video in its place, beside the
        // viewer, above the transport bar, slides in and out as the
        // timeline does (AT26, AU10).
        let sidebar = remembered.sidebar();
        let now = ui.input(|i| i.time);
        // One panel taking another's place, while the sidebar is open,
        // slides in from the side of its button and fades in, as a tab
        // does (U12).
        if sidebar != Sidebar::None && sidebar != self.sidebar_drawn && self.xsheet_drawn > 0.0 {
            self.sidebar_switched = now;
            self.sidebar_from = self.sidebar_drawn;
        }
        if sidebar != Sidebar::None {
            self.sidebar_drawn = sidebar;
        }
        let fade = switch_opacity(self.sidebar_switched, now);
        let slide = switch_offset(self.sidebar_from, self.sidebar_drawn, fade);
        if fade < 1.0 {
            ui.ctx().request_repaint();
        }
        let drawing = self.sidebar_drawn;
        let hidden = egui::Panel::right("animation_xsheet_hidden")
            .resizable(false)
            .show_separator_line(false)
            .exact_size(0.0)
            .frame(egui::Frame::NONE);
        // It can be dragged wider by its left edge (AT26).
        let widths = f32::from(*XSHEET_WIDTHS.start())..=f32::from(*XSHEET_WIDTHS.end());
        let full = egui::Panel::right("animation_xsheet")
            .resizable(true)
            .default_size(f32::from(remembered.xsheet_width))
            .size_range(widths.clone())
            .frame(xsheet_frame());
        let open = sidebar != Sidebar::None;
        let mut still_open = open;
        let drawn =
            egui::Panel::show_switched(ui, &mut still_open, hidden, full, |ui, expanded| {
                if !expanded {
                    return;
                }
                ui.multiply_opacity(fade);
                slid(ui, slide, |ui| match drawing {
                    Sidebar::Reference => self.reference_panel(ui, project, media, shown),
                    Sidebar::Drawing => {
                        let live_ready = cameras.live_frame().is_some();
                        self.drawing_panel(ui, project, take, shown, live_ready);
                    }
                    Sidebar::Notes => notes.contents(ui, project, errors),
                    _ => self.xsheet(ui, project, take, shown, errors),
                });
            })
            .response
            .rect
            .width();
        // Dragged shut.
        if open && !still_open {
            match sidebar {
                Sidebar::Reference => remembered.reference_shown = false,
                Sidebar::Drawing => remembered.drawing_shown = false,
                Sidebar::Notes => remembered.notes_shown = false,
                _ => remembered.xsheet_shown = false,
            }
        }
        if sidebar != Sidebar::XSheet {
            self.reset_xsheet();
            self.xsheet_clips.clear();
        }
        // The width is saved once the pointer is let go and the panel has
        // stopped sliding.
        let settled = drawn == self.xsheet_drawn && !ui.input(|i| i.pointer.any_down());
        if open && settled && widths.contains(&drawn) {
            // In range, so the cast cannot overflow.
            remembered.xsheet_width = drawn.round() as u16;
        }
        self.xsheet_drawn = drawn;

        // The drawings are drawn and changed on the viewer while the drawing
        // panel is shown and nothing plays (AT29).
        let editing = sidebar == Sidebar::Drawing && self.playback.is_none() && playing.is_none();
        let viewer = egui::CentralPanel::no_frame()
            .frame(viewer_frame())
            .show(ui, |ui| {
                let area = ui.available_rect_before_wrap();
                self.viewer(ui, project, take, cameras, playing);
                let live = cameras.live_frame().cloned();
                self.drawing_overlay(ui, project, take, shown, live.as_ref(), editing);
                area
            })
            .inner;
        // Drawn last, over the transport bar it crosses (AT49).
        self.paint_landing(ui, viewer, project, take, cameras);
        self.save_drawings(&ctx, project, take, errors);
        // The reference video in a window of its own (AU11).
        if remembered.reference_shown && remembered.reference_window {
            let ctx = ui.ctx().clone();
            if !reference::reference_window(&ctx, project, media, shown) {
                remembered.reference_shown = false;
            }
        }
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
        self.replacing = None;
        self.landing.clear();
        self.countdown = None;
        self.series = None;
        self.frames_dialog = None;
        self.history = History::default();
        self.runs = Default::default();
        self.xsheet_before = None;
        self.halt();
        self.frames = FrameCache::new(self.frames.play_side());
        self.viewed = None;
        self.kept.clear();
        self.reset_xsheet();
        self.drawing.reset();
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

    /// The preview playback and the viewer show captured frames from: the
    /// live view frame, or the high resolution preview while high
    /// resolution playback is on (AT5, AT9).
    fn preview(&self) -> Preview {
        if self.high_res {
            Preview::High
        } else {
            Preview::Low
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
        // Doing anything else stops a capture counting down, and a series
        // of captures (F26, AT45).
        let capture = matches!(command, Command::Capture | Command::CaptureFrames(_));
        if !capture {
            self.countdown = None;
            self.series = None;
        }
        match command {
            // Capturing during a series stops it (AT45).
            _ if capture && self.series.is_some() => {
                self.series = None;
                self.countdown = None;
            }
            Command::Capture => self.capture(project, take, cameras, errors, actions),
            Command::CaptureFrames(count) => {
                let count = u32::from(count);
                self.begin_series(count, project, take, cameras, errors, actions);
            }
            Command::CaptureCustom => self.ask_frames(),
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
                // In live view, it stops replacing a frame (AT47).
                if self.view == View::Live && self.playback.is_none() {
                    self.cancel_replace();
                }
                self.halt();
                self.view = View::Live;
                self.follow = true;
            }
            Command::Replace => match self.view {
                View::Frame(i) if self.playback.is_none() => self.start_replace(project, take, i),
                _ => self.cancel_replace(),
            },
            Command::Remove => {
                if let View::Frame(i) = self.view {
                    self.remove(project, take, i, errors);
                }
            }
            Command::RemovePrevious if point > 0 => {
                self.halt();
                self.remove(project, take, point - 1, errors);
                // In live view, the frame removed is the one onion
                // skinning and the difference view compare with.
                self.view = View::Live;
                self.follow = true;
            }
            Command::RemovePrevious => {}
            Command::Overlay => self.overlay_on = !self.overlay_on,
            Command::Guides => {
                let mut guides = project.guides();
                guides.shown = !guides.shown;
                if let Err(e) = project.set_guides(guides) {
                    errors.push(t!("error-save-guides", error = e.to_string()));
                }
            }
            Command::Loop => self.looping = !self.looping,
            // Playback goes on in the other preview (AT5).
            Command::HighRes => {
                self.high_res = !self.high_res;
                let preview = self.preview();
                if let Some(playback) = &mut self.playback {
                    let paths = playback
                        .frames
                        .iter()
                        .map(|n| project.frame_path(take, *n, preview))
                        .collect();
                    playback.switch_preview(preview, paths);
                } else {
                    self.halt();
                }
            }
            Command::Undo => self.undo(project, take, errors),
            Command::Redo => self.redo(project, take, errors),
            // Handled in `ui`, which holds whether the timeline is collapsed
            // and the X-sheet shown.
            Command::Timeline | Command::XSheet => {}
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
            self.series = None;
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
            self.series = None;
            errors.push(t!("anim-no-camera"));
            return;
        }
        // One capture at a time, also while it waits for the lights or the
        // rig, so none is counted that is not taken.
        if cameras.is_capturing() || !self.capture_ready {
            return;
        }
        self.view = View::Live;
        // A frame replaced is captured once, in its place (AT47).
        if let Some(replace) = &mut self.replacing {
            if replace.taken {
                return;
            }
            replace.taken = true;
            self.series = None;
            actions.push(Action::Capture {
                at: replace.at,
                replace: Some(replace.replaces),
            });
            self.capture_ready = false;
            return;
        }
        let at = self.capture_point(frame_count(project, take));
        actions.push(Action::Capture { at, replace: None });
        // The app takes it after this frame, so no other is taken first.
        self.capture_ready = false;
        self.series_taken();
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::{Key, Modifiers};

    use super::*;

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
        // The capture key captures once it is let go (AT46).
        let mut output = ctx.run_ui(release, |ui| tab.read_keys(ui.ctx()));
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
        // One press of Backspace does nothing; see
        // `backspace_twice_removes_the_previous_frame`.
        assert_eq!(key(Key::Backspace), []);
        assert_eq!(key(Key::O), [Command::Overlay]);
        assert_eq!(key(Key::G), [Command::Guides]);
        assert_eq!(key(Key::L), [Command::Loop]);
        assert_eq!(key(Key::H), [Command::HighRes]);
        assert_eq!(key(Key::T), [Command::Timeline]);
        assert_eq!(key(Key::X), [Command::XSheet]);
        assert_eq!(key(Key::D), [Command::Drawing]);
        assert_eq!(key(Key::A), []);
        let command = Modifiers::COMMAND;
        assert_eq!(press(&ctx, Key::Z, command), [Command::Undo]);
        assert_eq!(
            press(&ctx, Key::Z, command.plus(Modifiers::SHIFT)),
            [Command::Redo]
        );
        // File menu shortcuts are left alone (F10).
        assert_eq!(press(&ctx, Key::O, command), []);
        // Enter with Alt asks how many frames to capture, and a digit
        // alone does nothing, so a stray press never starts a series (F40).
        assert_eq!(
            press(&ctx, Key::Enter, Modifiers::ALT),
            [Command::CaptureCustom]
        );
        assert_eq!(
            press(&ctx, Key::Num4, Modifiers::ALT),
            [Command::CaptureFrames(4)]
        );
        assert_eq!(key(Key::Num4), []);
    }

    /// The commands `tab` has read after `key` is pressed and let go at
    /// `time` seconds.
    fn tap(ctx: &egui::Context, tab: &mut AnimationTab, key: Key, time: f64) -> Vec<Command> {
        for pressed in [true, false] {
            let input = egui::RawInput {
                time: Some(time),
                events: vec![egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                }],
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| tab.read_keys(ui.ctx()));
            output.textures_delta.clear();
        }
        std::mem::take(&mut tab.commands)
    }

    #[test]
    fn backspace_twice_removes_the_previous_frame() {
        let ctx = egui::Context::default();
        let mut tab = AnimationTab::default();
        let backspace = |tab: &mut AnimationTab, time| tap(&ctx, tab, Key::Backspace, time);
        assert_eq!(backspace(&mut tab, 1.0), []);
        assert_eq!(backspace(&mut tab, 1.3), [Command::RemovePrevious]);
        // A third press starts over rather than removing another frame.
        assert_eq!(backspace(&mut tab, 1.5), []);
        // Too slow.
        assert_eq!(backspace(&mut tab, 3.0), []);
        assert_eq!(backspace(&mut tab, 3.0 + DOUBLE_TAP + 0.1), []);
        assert_eq!(
            backspace(&mut tab, 3.0 + DOUBLE_TAP + 0.2),
            [Command::RemovePrevious]
        );
        // Another key between the presses starts over.
        assert_eq!(backspace(&mut tab, 10.0), []);
        assert_eq!(tap(&ctx, &mut tab, Key::O, 10.1), [Command::Overlay]);
        assert_eq!(backspace(&mut tab, 10.2), []);
    }

    #[test]
    fn panels_beside_the_viewer_take_each_others_place() {
        let mut remembered = Remembered::default();
        assert_eq!(remembered.sidebar(), Sidebar::None);
        remembered.toggle_xsheet();
        assert_eq!(remembered.sidebar(), Sidebar::XSheet);
        remembered.toggle_drawing();
        assert_eq!(remembered.sidebar(), Sidebar::Drawing);
        assert!(!remembered.xsheet_shown);
        remembered.toggle_reference();
        assert_eq!(remembered.sidebar(), Sidebar::Reference);
        assert!(!remembered.drawing_shown);
        remembered.toggle_drawing();
        assert_eq!(remembered.sidebar(), Sidebar::Drawing);
        assert!(!remembered.reference_shown);
        remembered.toggle_drawing();
        assert_eq!(remembered.sidebar(), Sidebar::None);
        remembered.toggle_notes();
        assert_eq!(remembered.sidebar(), Sidebar::Notes);
        assert!(!remembered.drawing_shown);
        remembered.toggle_xsheet();
        assert_eq!(remembered.sidebar(), Sidebar::XSheet);
        assert!(!remembered.notes_shown);
        remembered.toggle_reference();
        remembered.toggle_notes();
        assert_eq!(remembered.sidebar(), Sidebar::Notes);
        assert!(!remembered.reference_shown && !remembered.xsheet_shown);
        remembered.toggle_notes();
        assert_eq!(remembered.sidebar(), Sidebar::None);
        // A reference video in its own window leaves the drawing panel be.
        remembered.toggle_drawing();
        remembered.show_reference_in(true);
        assert_eq!(remembered.sidebar(), Sidebar::Drawing);
    }

    #[test]
    fn a_panel_taking_anothers_place_fades_in() {
        assert_eq!(switch_opacity(f64::NEG_INFINITY, 0.0), 1.0);
        assert_eq!(switch_opacity(10.0, 10.0), 0.0);
        let halfway = switch_opacity(10.0, 10.0 + f64::from(SIDEBAR_SWITCH) / 2.0);
        assert!(halfway > 0.5 && halfway < 1.0, "eases out: {halfway}");
        assert_eq!(switch_opacity(10.0, 10.0 + f64::from(SIDEBAR_SWITCH)), 1.0);
    }

    #[test]
    fn a_panel_slides_in_from_the_side_of_its_button() {
        // The drawing panel's button is left of the X-sheet's.
        let from_left = switch_offset(Sidebar::XSheet, Sidebar::Drawing, 0.0);
        assert_eq!(from_left, -SIDEBAR_SLIDE);
        let from_right = switch_offset(Sidebar::Reference, Sidebar::XSheet, 0.0);
        assert_eq!(from_right, SIDEBAR_SLIDE);
        let halfway = switch_offset(Sidebar::Reference, Sidebar::XSheet, 0.5);
        assert_eq!(halfway, SIDEBAR_SLIDE / 2.0);
        assert_eq!(switch_offset(Sidebar::XSheet, Sidebar::Drawing, 1.0), 0.0);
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
