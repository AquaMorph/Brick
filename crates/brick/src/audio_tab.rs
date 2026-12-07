//! The Audio tab: the active shot's audio files placed on a timeline, its
//! reference video, and the waveform of their mix, with playback to hear
//! them, a preview of the reference video at the playhead, and undo for
//! changes to them (W8, AU1-AU7, AU12-AU14).

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Align2, Color32, FontId, Layout, Pos2, Rect, RichText, Sense, Stroke, TextStyle,
    Vec2,
};

use crate::animation::{
    BAR_GROUP_GAP, BAR_MARGIN, READOUT_SIZE, TRANSPORT_HEIGHT, readout, transport_frame, until_next,
};
use crate::audio::{self, Peaks};
use crate::cinematography::fit;
use crate::controls::{BUTTON_HEIGHT, Icon, ToolButton};
use crate::direct::{dim, format_duration, panel_frame};
use crate::file_dialog;
use crate::keymap::{self, Command, Group};
use crate::media::{Cue, ShotMedia, Slot, SoundKey};
use crate::project::{
    Clip, DEFAULT_VOLUME, MAX_VOLUME, Project, Reference, ShotAudio, ShotId, ShotKey, TrashedAudio,
};
use crate::theme;

/// Height of the ruler over the lanes: the seconds in its upper half, the
/// frames and the playhead's frame in its lower half.
const RULER_HEIGHT: f32 = 34.0;

/// The heights a lane, the reference video's or an audio file's, can
/// take, room for its header's name and buttons at the least (AU17).
pub const LANE_HEIGHTS: std::ops::RangeInclusive<u16> = 56..=200;

/// Height of the mix's band, pinned under the ruler.
const MIX_HEIGHT: f32 = 52.0;

/// Space between lanes.
const LANE_GAP: f32 = 6.0;

/// Width of the column at the left of the timeline, with each lane's name,
/// mute and solo, pinned as the lanes scroll across.
const HEADER_WIDTH: f32 = 176.0;

/// The points a frame can take on the timeline, and the default.
const ZOOMS: std::ops::RangeInclusive<f32> = 2.0..=48.0;
const DEFAULT_ZOOM: f32 = 12.0;

/// The widths the details at the right can take (AU17).
pub const DETAILS_WIDTHS: std::ops::RangeInclusive<u16> = 300..=720;

/// The most of the details' height the reference video's preview takes.
const PREVIEW_SHARE: f32 = 0.5;

/// Height of the edge at the bottom of a lane's header that is dragged to
/// resize the lanes (AU17).
const RESIZE_EDGE: f32 = 6.0;

/// The Audio tab's layout, saved with the application settings (P11,
/// AU17).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Remembered {
    /// The width of the details, within [`DETAILS_WIDTHS`].
    pub details_width: u16,
    /// The height of the lanes, within [`LANE_HEIGHTS`].
    pub lane_height: u16,
}

impl Default for Remembered {
    fn default() -> Self {
        Self {
            details_width: 340,
            lane_height: 58,
        }
    }
}

/// The frames before and after a sound a frame field offers.
const FRAME_RANGE: std::ops::RangeInclusive<i32> = -99_999..=99_999;

/// How long the output stays open after a frame is heard while scrubbing,
/// so the next one is heard at once (AU13).
const SCRUB_HOLD: Duration = Duration::from_millis(1500);

/// Room kept between the playhead and the edge of the view when a key moves
/// it out of sight (AU13).
const REVEAL_MARGIN: f32 = 48.0;

/// While playing, once the playhead passes this part of the view's width,
/// the view turns a page to put it at [`FOLLOW_START`] (AU12).
const FOLLOW_EDGE: f32 = 0.85;
const FOLLOW_START: f32 = 0.1;

/// Width of the play button, wider than the other transport buttons, as on
/// the Animation tab.
const PLAY_WIDTH: f32 = 40.0;

/// Audio file extensions offered when adding audio (AU2).
const AUDIO_EXTENSIONS: [&str; 12] = [
    "wav", "wave", "mp3", "flac", "ogg", "oga", "m4a", "aac", "aif", "aiff", "aifc", "caf",
];

/// Video file extensions offered for a reference video (AU4).
const VIDEO_EXTENSIONS: [&str; 3] = ["mp4", "mov", "m4v"];

/// Something on the timeline.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Item {
    Reference,
    Clip(String),
}

/// A sound being dragged along the timeline (AU3).
#[derive(Debug, Clone, PartialEq)]
struct Drag {
    item: Item,
    /// The frame it started on.
    from: i32,
    /// Where the pointer was when the drag started.
    origin: f32,
    /// The frame it starts on where it is dragged to.
    to: i32,
}

/// One change to a shot's audio, kept so it can be undone (AU14).
struct Edit {
    before: ShotAudio,
    after: ShotAudio,
    /// Files moved to the trash by the last time this change was done or
    /// undone, brought back when it is undone or redone.
    trashed: Vec<TrashedAudio>,
}

/// The undo and redo history of the shot's audio (AU14).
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

/// What the tab changes in the project, carried out after drawing.
enum Change {
    Clip(Clip),
    Reference(Reference),
    RemoveClip(String),
    RemoveReference,
}

/// A lane's sound, the frame it starts on, and how many frames it runs for
/// once it is read.
type Lane = (Item, i32, Option<usize>);

/// How far the shot reaches, in frames from its first.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Span {
    /// The end of the shot's audio, where playback stops (AU12): the
    /// furthest any sound reaches, muted or not, so muting or soloing
    /// sounds never shortens it (AU5, AU15).
    end: usize,
    /// The frames of the active take.
    take: usize,
    /// The X-sheet's planned length (AT23).
    planned: usize,
}

impl Span {
    /// The frames the timeline has to show.
    fn frames(self) -> usize {
        self.end.max(self.take).max(self.planned)
    }
}

/// The furthest frame from the shot's first that any lane's sound reaches,
/// once it is read.
fn sounds_end(lanes: &[Lane]) -> usize {
    lanes
        .iter()
        .filter_map(|(_, frame, len)| {
            let end = i64::from(*frame) - 1 + i64::try_from((*len)?).ok()?;
            usize::try_from(end).ok()
        })
        .max()
        .unwrap_or(0)
}

pub struct AudioTab {
    /// The shot everything below belongs to.
    shot: Option<ShotKey>,
    /// The timeline position, from 0, the playhead is on.
    playhead: usize,
    /// The position playback started from and when (AU12).
    playing: Option<(usize, Instant)>,
    /// How many frames playback runs for.
    play_frames: usize,
    /// The frame last heard while scrubbing, and when (AU13).
    scrub: Option<(usize, Instant)>,
    /// Whether each frame the playhead is stepped or dragged to is heard,
    /// as picked in Settings (F30).
    scrub_audio: bool,
    /// Whether playback paused while the playhead is held, to go on from
    /// where it is let go (AU13).
    resume: bool,
    selected: Option<Item>,
    /// Points a frame takes on the timeline.
    zoom: f32,
    drag: Option<Drag>,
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
    /// A sound's settings being changed in its details, from pressing a
    /// slider or field until it is let go or typing in it ends, shown on
    /// the timeline meanwhile and saved once then (AU6).
    held: Option<Selection>,
    /// The sounds soloed, heard alone while any are, on this tab only and
    /// never saved (AU15).
    solo: Vec<Item>,
    /// The lanes' height as drawn: the one saved, or the one they are
    /// being dragged to (AU17).
    lane_height: f32,
    /// The height the lanes are being dragged to, saved once let go.
    resizing: Option<f32>,
    /// The shot's audio as the tab last left it, to notice what changed
    /// without it, such as an audio file done being added (AU14).
    known: Option<ShotAudio>,
    /// The system's dialog for choosing files to add to a shot, while it is
    /// open.
    picking: Option<Picking>,
}

impl Default for AudioTab {
    fn default() -> Self {
        Self {
            shot: None,
            playhead: 0,
            playing: None,
            play_frames: 0,
            scrub: None,
            scrub_audio: true,
            resume: false,
            selected: None,
            zoom: DEFAULT_ZOOM,
            drag: None,
            scroll: 0.0,
            view: 0.0,
            scroll_to: None,
            reveal: false,
            commands: Vec::new(),
            history: History::default(),
            held: None,
            solo: Vec::new(),
            lane_height: f32::from(Remembered::default().lane_height),
            resizing: None,
            known: None,
            picking: None,
        }
    }
}

/// What is being chosen in the system's dialog, and the shot it is for.
enum Picking {
    /// Sounds, placed from `frame` (AU2).
    Sounds {
        shot: ShotKey,
        frame: i32,
        dialog: file_dialog::Pending<Vec<PathBuf>>,
    },
    /// The reference video (AU9).
    Reference {
        shot: ShotKey,
        dialog: file_dialog::Pending<PathBuf>,
    },
}

/// How many frames at `fps` a sound of `frames` at the mixing rate covers,
/// a part of a frame counting as one.
fn frames_of(frames: u64, fps: u32) -> usize {
    let per_frame = audio::frames_at_rate(1, fps).max(1) as u64;
    frames.div_ceil(per_frame) as usize
}

impl AudioTab {
    /// Adds what was chosen in the system's dialog once it is closed, to the
    /// shot it was opened for.
    fn poll_picking(&mut self, project: &Project, media: &mut ShotMedia, current: ShotKey) {
        match &mut self.picking {
            None => {}
            Some(Picking::Sounds {
                shot,
                frame,
                dialog,
            }) => {
                let Some(answer) = dialog.poll() else {
                    return;
                };
                if let Some(paths) = answer {
                    media.import_audio(project, *shot, paths, *frame);
                }
                self.picking = None;
            }
            Some(Picking::Reference { shot, dialog }) => {
                let Some(answer) = dialog.poll() else {
                    return;
                };
                if let Some(path) = answer {
                    media.import_video(project, *shot, path);
                    if *shot == current {
                        self.selected = Some(Item::Reference);
                    }
                }
                self.picking = None;
            }
        }
    }

    /// Reads the tab's keyboard shortcuts, as the Animation tab does (K1,
    /// AU12, AU13). Stepping repeats while its key is held.
    pub fn read_keys(&mut self, ctx: &egui::Context) {
        if ctx.text_edit_focused() || egui::Popup::is_any_open(ctx) {
            return;
        }
        let keymap = keymap::current(ctx);
        let found = ctx
            .input_mut(|input| keymap.consume(input, |command, _| command.group() == Group::Audio));
        self.commands.extend(
            found
                .into_iter()
                .filter(|(command, repeat)| !repeat || command.repeats())
                .map(|(c, _)| c),
        );
    }

    /// Whether each frame the playhead is stepped or dragged to is heard
    /// (AU13, F30).
    pub fn set_scrub_audio(&mut self, on: bool) {
        self.scrub_audio = on;
        if !on {
            self.scrub = None;
        }
    }

    /// Forgets the undo and redo history, for example once the trash it
    /// brings files back from has been emptied (AU14, P8).
    pub fn clear_history(&mut self) {
        self.history = History::default();
    }

    /// Stops playback, for example when another tab is shown.
    pub fn stop(&mut self) {
        self.playing = None;
        self.scrub = None;
        self.resume = false;
        self.commands.clear();
        self.drag = None;
    }

    /// What of the shot's audio plays, if anything: playback, or the frame
    /// last stepped or scrubbed to (AU12, AU13).
    pub fn cue(&self) -> Option<Cue> {
        if let Some((from, started)) = self.playing {
            return Some(Cue {
                from,
                frames: self.play_frames,
                looping: false,
                started,
            });
        }
        let (from, at) = self.scrub.filter(|(_, at)| at.elapsed() < SCRUB_HOLD)?;
        // A start still to come is heard from its beginning as soon as the
        // output is ready, so the frame is heard whole however long the
        // output takes to open.
        Some(Cue {
            from,
            frames: 1,
            looping: false,
            started: at + SCRUB_HOLD,
        })
    }

    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        project: &mut Project,
        media: &mut ShotMedia,
        errors: &mut Vec<String>,
        remembered: &mut Remembered,
    ) {
        let active = project
            .active()
            .map(|take| take.shot_id())
            .and_then(|id| Some((id, project.shot(id)?.key())));
        let tab = ui.max_rect();
        let dropped = dropped_files(ui.ctx());
        let Some((id, key)) = active else {
            self.shot = None;
            self.stop();
            if !dropped.is_empty() {
                errors.push(t!("error-drop-no-take"));
            }
            ui.centered_and_justified(|ui| {
                ui.label(dim(t!("audio-no-take")).size(16.0));
            });
            return;
        };
        if self.shot != Some(key) {
            *self = Self {
                shot: Some(key),
                zoom: self.zoom,
                scrub_audio: self.scrub_audio,
                // Files chosen for the shot left go to it all the same.
                picking: self.picking.take(),
                ..Self::default()
            };
        }
        self.poll_picking(project, media, key);
        // Lanes dragged taller or shorter keep their height once let go
        // (AU17).
        if !ui.input(|i| i.pointer.any_down())
            && let Some(height) = self.resizing.take()
        {
            remembered.lane_height = lane_height_of(height);
        }
        self.lane_height = self.resizing.unwrap_or(f32::from(remembered.lane_height));
        self.catch_up(project, id);
        self.take_drops(dropped, project, media, key, errors);
        // Undo and redo first, so the tab shows what they leave.
        let mut commands = std::mem::take(&mut self.commands);
        commands.retain(|command| match command {
            Command::AudioUndo => {
                self.undo(project, id, errors);
                false
            }
            Command::AudioRedo => {
                self.redo(project, id, errors);
                false
            }
            _ => true,
        });
        let fps = project.frame_rate().fps();
        let saved = project
            .shot(id)
            .map(|s| s.audio().clone())
            .unwrap_or_default();
        // What the shot has, with the settings held in the details.
        let audio = self.holding(&saved);
        // Solo follows the sounds the shot still has (AU15).
        self.solo.retain(|item| match item {
            Item::Reference => audio.reference.is_some(),
            Item::Clip(file) => audio.clip(file).is_some(),
        });
        media.set_solo(self.solo.iter().filter_map(|i| i.key(&audio)).collect());
        let lanes = lanes_of(&audio, media, fps);
        let span = Span {
            end: sounds_end(&lanes),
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
            self.edit_selected(command, &audio, &mut changes);
        }
        // Playback held by the playhead goes on once it is let go (AU13).
        if self.resume && !ui.input(|i| i.pointer.any_down()) {
            self.resume = false;
            self.play_from(self.playhead, span.end);
        }
        self.advance(ui.ctx(), fps);

        egui::Panel::top("audio_toolbar")
            .frame(
                egui::Frame::new()
                    .fill(theme::background())
                    .inner_margin(egui::Margin::symmetric(14, 10)),
            )
            .show(ui, |ui| self.toolbar(ui, media, key, &audio, span));
        // The transport bar under everything else, as on the Animation tab
        // (AT14, AU12).
        egui::Panel::bottom("audio_transport")
            .resizable(false)
            .show_separator_line(false)
            .exact_size(TRANSPORT_HEIGHT + 2.0 * f32::from(BAR_MARGIN))
            .frame(transport_frame())
            .show(ui, |ui| self.transport_bar(ui, fps, span));
        // The details are as wide as their left edge is dragged, saved once
        // let go (AU17).
        let widths = f32::from(*DETAILS_WIDTHS.start())..=f32::from(*DETAILS_WIDTHS.end());
        let shown = egui::Panel::right("audio_details")
            .resizable(true)
            .default_size(f32::from(remembered.details_width))
            .size_range(widths)
            .frame(panel_frame())
            .show(ui, |ui| self.details(ui, media, &audio, fps, &mut changes))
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
                if audio.is_empty() && media.importing(key) == 0 {
                    ui.centered_and_justified(|ui| {
                        ui.label(dim(t!("audio-empty")).size(16.0));
                    });
                } else {
                    self.lanes(ui, &lanes, media, &audio, fps, span, &mut changes);
                }
            });
        drop_overlay(ui.ctx(), tab, self.playhead);
        // Held settings are saved once the slider or field is let go, or
        // typing in it ends, as one change (AU6, AU14).
        let letting_go = !ui.input(|i| i.pointer.any_down()) && !ui.ctx().text_edit_focused();
        if letting_go && let Some(held) = self.held.take() {
            changes.insert(
                0,
                match held {
                    Selection::Clip(clip) => Change::Clip(clip),
                    Selection::Reference(reference) => Change::Reference(reference),
                },
            );
        }
        let mut trashed = Vec::new();
        for change in changes {
            let result = match change {
                Change::Clip(clip) => project.set_audio_clip(id, clip),
                Change::Reference(reference) => project.set_reference_settings(id, reference),
                Change::RemoveClip(file) => {
                    self.selected = None;
                    project
                        .remove_audio_clip(id, &file)
                        .map(|files| trashed.extend(files))
                }
                Change::RemoveReference => {
                    self.selected = None;
                    project
                        .remove_reference(id)
                        .map(|files| trashed.extend(files))
                }
            };
            if let Err(e) = result {
                errors.push(t!("error-save-audio", error = e.to_string()));
            }
        }
        let after = project.shot(id).map(|s| s.audio().clone());
        if let Some(after) = after.filter(|after| *after != saved) {
            self.history.record(Edit {
                before: saved,
                after: after.clone(),
                trashed,
            });
            self.known = Some(after);
        }
    }

    /// Adds the files dropped on the tab: audio files starting on the frame
    /// of the playhead, as Add Audio does, and a video as the reference
    /// video (AU2, AU4).
    fn take_drops(
        &mut self,
        dropped: Vec<PathBuf>,
        project: &Project,
        media: &mut ShotMedia,
        key: ShotKey,
        errors: &mut Vec<String>,
    ) {
        if dropped.is_empty() {
            return;
        }
        let drops = Drops::sort(dropped);
        for path in &drops.other {
            errors.push(t!("error-drop-not-audio", file = file_name(path)));
        }
        match drops.videos.as_slice() {
            [] => {}
            [video] => {
                media.import_video(project, key, video.clone());
                self.selected = Some(Item::Reference);
            }
            _ => errors.push(t!("error-drop-videos")),
        }
        if !drops.audio.is_empty() {
            let frame = i32::try_from(self.playhead + 1).unwrap_or(1);
            media.import_audio(project, key, drops.audio, frame);
        }
    }

    /// `saved` with the settings held in the details, while the shot still
    /// has their sound (AU6).
    fn holding(&mut self, saved: &ShotAudio) -> ShotAudio {
        let mut audio = saved.clone();
        let held = match self.held.take() {
            Some(Selection::Clip(clip)) => audio
                .clips
                .iter_mut()
                .find(|c| c.file == clip.file)
                .map(|slot| {
                    *slot = clip.clone();
                    Selection::Clip(clip)
                }),
            Some(Selection::Reference(reference)) => audio
                .reference
                .as_mut()
                .filter(|r| r.file == reference.file)
                .map(|slot| {
                    *slot = reference.clone();
                    Selection::Reference(reference)
                }),
            None => None,
        };
        self.held = held;
        audio
    }

    /// Records what changed in the shot's audio since the tab last left it,
    /// such as audio files or a reference video done being added, so it can
    /// be undone too. A change that took a file away without the tab, as a
    /// replaced reference video does, can't be undone, and the history
    /// before it is forgotten (AU14).
    fn catch_up(&mut self, project: &Project, id: ShotId) {
        let Some(current) = project.shot(id).map(|s| s.audio().clone()) else {
            return;
        };
        let Some(known) = self.known.replace(current.clone()) else {
            return;
        };
        if known == current {
            return;
        }
        let clips_kept = known
            .clips
            .iter()
            .all(|clip| current.clip(&clip.file).is_some());
        let reference_kept = known.reference.as_ref().is_none_or(|reference| {
            current
                .reference
                .as_ref()
                .is_some_and(|r| r.file == reference.file)
        });
        if clips_kept && reference_kept {
            self.history.record(Edit {
                before: known,
                after: current,
                trashed: Vec::new(),
            });
        } else {
            self.history = History::default();
        }
    }

    fn undo(&mut self, project: &mut Project, id: ShotId, errors: &mut Vec<String>) {
        let Some(mut edit) = self.history.undo.pop() else {
            return;
        };
        match self.step(project, id, &mut edit, false) {
            Ok(()) => self.history.redo.push(edit),
            Err(e) => {
                errors.push(t!("error-undo", error = e));
                self.history.undo.push(edit);
            }
        }
    }

    fn redo(&mut self, project: &mut Project, id: ShotId, errors: &mut Vec<String>) {
        let Some(mut edit) = self.history.redo.pop() else {
            return;
        };
        match self.step(project, id, &mut edit, true) {
            Ok(()) => self.history.undo.push(edit),
            Err(e) => {
                errors.push(t!("error-redo", error = e));
                self.history.redo.push(edit);
            }
        }
    }

    /// Undoes or redoes one change: brings back the files it moved to the
    /// trash, and sets the shot's audio to the other side of it (AU14).
    fn step(
        &mut self,
        project: &mut Project,
        id: ShotId,
        edit: &mut Edit,
        forward: bool,
    ) -> Result<(), String> {
        let (from, to) = if forward {
            (edit.before.clone(), edit.after.clone())
        } else {
            (edit.after.clone(), edit.before.clone())
        };
        if project.shot(id).map(|s| s.audio()) != Some(&from) {
            self.history = History::default();
            return Err(t!("error-audio-history-out-of-date"));
        }
        self.drag = None;
        self.held = None;
        edit.trashed = project
            .restore_audio(id, to.clone(), &mut edit.trashed)
            .map_err(|e| e.to_string())?;
        // Select what changed, when it is still there.
        self.selected = changed(&from, &to);
        self.known = Some(to);
        Ok(())
    }

    /// Runs a command from a shortcut or the transport buttons (AU12,
    /// AU13).
    fn run(&mut self, command: Command, span: Span) {
        let to = match command {
            Command::PlayAudio => return self.play_stop(span.end),
            // Going to the first frame keeps playing from there.
            Command::AudioFirst if self.playing.is_some() => {
                return self.play_from(0, span.end);
            }
            Command::AudioFirst => 0,
            Command::AudioPrevious => self.playhead.saturating_sub(1),
            Command::AudioNext => {
                (self.playhead + 1).min(span.frames().saturating_sub(1).max(self.playhead))
            }
            Command::AudioLast => span.end.saturating_sub(1),
            _ => return,
        };
        self.playing = None;
        self.resume = false;
        self.hear(to);
        self.reveal = true;
    }

    /// Runs a shortcut on the selected sound: removing it, moving it a
    /// frame earlier or later, or deselecting it, which first cancels a
    /// drag in progress (AU16).
    fn edit_selected(&mut self, command: Command, audio: &ShotAudio, changes: &mut Vec<Change>) {
        if command == Command::AudioDeselect {
            if self.drag.take().is_none() {
                self.selected = None;
            }
            return;
        }
        let by = match command {
            Command::AudioEarlier => -1,
            Command::AudioLater => 1,
            Command::AudioRemove => 0,
            _ => return,
        };
        let moved = |frame: i32| (frame + by).clamp(*FRAME_RANGE.start(), *FRAME_RANGE.end());
        match (&self.selected, command) {
            (Some(Item::Clip(file)), Command::AudioRemove) if audio.clip(file).is_some() => {
                changes.push(Change::RemoveClip(file.clone()));
            }
            (Some(Item::Reference), Command::AudioRemove) if audio.reference.is_some() => {
                changes.push(Change::RemoveReference);
            }
            (Some(Item::Clip(file)), _) => {
                if let Some(clip) = audio.clip(file).cloned() {
                    changes.push(Change::Clip(Clip {
                        frame: moved(clip.frame),
                        ..clip
                    }));
                }
            }
            (Some(Item::Reference), _) => {
                if let Some(reference) = audio.reference.clone() {
                    changes.push(Change::Reference(Reference {
                        frame: moved(reference.frame),
                        ..reference
                    }));
                }
            }
            _ => {}
        }
    }

    /// Plays from the playhead to the end of the shot's audio, or stops.
    /// From the last frame, or past it, it starts over from the first.
    fn play_stop(&mut self, end: usize) {
        if self.playing.take().is_some() || self.resume {
            self.resume = false;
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

    /// Plays from timeline position `from` to `end`, if there is anything
    /// to play there.
    fn play_from(&mut self, from: usize, end: usize) {
        self.playhead = from;
        self.playing = None;
        if from < end {
            self.play_frames = end - from;
            self.playing = Some((from, Instant::now()));
            self.scrub = None;
        }
    }

    /// Moves the playhead to `index` and plays its frame's sound, unless
    /// that is turned off in Settings (AU13, F30).
    fn hear(&mut self, index: usize) {
        self.playhead = index;
        if self.scrub_audio {
            self.scrub = Some((index, Instant::now()));
        }
    }

    /// Moves the playhead with playback, by the clock, and stops on the
    /// last frame. Lets the output close a while after scrubbing ends.
    fn advance(&mut self, ctx: &egui::Context, fps: u32) {
        if let Some((_, at)) = self.scrub {
            let left = SCRUB_HOLD.saturating_sub(at.elapsed());
            if left.is_zero() {
                self.scrub = None;
            } else {
                ctx.request_repaint_after(left);
            }
        }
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
    /// left of the view where it is (AU13).
    fn zoom_to(&mut self, zoom: f32, anchor: f32) {
        let zoom = zoom.clamp(*ZOOMS.start(), *ZOOMS.end());
        let frame = (anchor + self.scroll) / self.zoom;
        self.zoom = zoom;
        self.scroll = (frame * zoom - anchor).max(0.0);
        self.scroll_to = Some(self.scroll);
    }

    /// Where on the view a zoom from the toolbar keeps still: the playhead
    /// when it is in sight, or else the middle of the view.
    fn zoom_anchor(&self) -> f32 {
        let head = (self.playhead as f32 + 0.5) * self.zoom - self.scroll;
        if (0.0..=self.view).contains(&head) {
            head
        } else {
            self.view / 2.0
        }
    }

    /// Zooms so the whole shot fits the view, from its first frame (AU13).
    fn fit(&mut self, span: Span) {
        if self.view <= 0.0 {
            return;
        }
        let frames = span.frames().max(1) as f32;
        self.zoom = (self.view * 0.97 / frames).clamp(*ZOOMS.start(), *ZOOMS.end());
        self.scroll = 0.0;
        self.scroll_to = Some(0.0);
    }

    /// Where the timeline has to scroll across to for the playhead: a page
    /// on while playing once it nears the right of the view, or just into
    /// view after a key moved it (AU12, AU13).
    fn follow(&mut self) -> Option<f32> {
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
    /// timeline: pressing pauses playback until it is let go, and every
    /// frame dragged over is heard (AU3, AU13).
    fn scrub_with(&mut self, ui: &egui::Ui, response: &egui::Response, left: f32) {
        if !response.is_pointer_button_down_on() {
            return;
        }
        let Some(pointer) = response.interact_pointer_pos() else {
            return;
        };
        let index = ((pointer.x - left) / self.zoom).max(0.0).floor() as usize;
        if ui.input(|i| i.pointer.any_pressed()) {
            if self.playing.take().is_some() {
                self.resume = true;
            }
            if self.resume {
                self.playhead = index;
            } else {
                self.hear(index);
            }
        } else if index != self.playhead {
            self.hear(index);
        }
    }

    /// Adding audio and the reference video, and the zoom (AU2, AU4, AU13).
    fn toolbar(
        &mut self,
        ui: &mut egui::Ui,
        media: &ShotMedia,
        key: ShotKey,
        audio: &ShotAudio,
        span: Span,
    ) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if ui
                .add(ToolButton::icon_text(Icon::Speaker, t!("audio-add")))
                .on_hover_text(t!("audio-add-hint"))
                .clicked()
                && self.picking.is_none()
            {
                let picker = rfd::AsyncFileDialog::new()
                    .set_title(t!("audio-add-title"))
                    .add_filter(t!("audio-files"), &AUDIO_EXTENSIONS);
                self.picking = Some(Picking::Sounds {
                    shot: key,
                    frame: i32::try_from(self.playhead + 1).unwrap_or(1),
                    dialog: file_dialog::pick_files(ui.ctx(), picker),
                });
            }
            let label = if audio.reference.is_some() {
                t!("audio-replace-reference")
            } else {
                t!("audio-set-reference")
            };
            if ui
                .add(ToolButton::icon_text(Icon::Film, label))
                .on_hover_text(t!("audio-reference-hint"))
                .clicked()
                && self.picking.is_none()
            {
                let picker = rfd::AsyncFileDialog::new()
                    .set_title(t!("audio-reference-title"))
                    .add_filter(t!("audio-videos"), &VIDEO_EXTENSIONS);
                self.picking = Some(Picking::Reference {
                    shot: key,
                    dialog: file_dialog::pick_file(ui.ctx(), picker),
                });
            }
            let importing = media.importing(key);
            if importing > 0 {
                ui.add_space(8.0);
                ui.spinner();
                ui.label(dim(t!("audio-importing", count = importing)));
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add_enabled(span.frames() > 0, ToolButton::text(t!("audio-fit")))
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

    /// The bar under the timeline, laid out as the Animation tab's
    /// transport bar (AT14): the playhead's position as a timecode and as a
    /// frame of the audio, the transport controls with the play button in
    /// the center of the window, and undo and redo (AU12, AU13, AU14).
    fn transport_bar(&mut self, ui: &mut egui::Ui, fps: u32, span: Span) {
        let bar = ui.max_rect();
        let readout_end = readout(ui.painter(), bar, fps, self.playhead, READOUT_SIZE);
        let position = if span.end > 0 {
            t!(
                "audio-position",
                frame = self.playhead + 1,
                frames = span.end
            )
        } else {
            t!("audio-frame", frame = self.playhead + 1)
        };
        // As wide as the longest position the audio can have, so the
        // controls beside it never move as the playhead does.
        let widest = t!(
            "audio-position",
            frame = span.end.max(1),
            frames = span.end.max(1)
        );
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
                |ui| self.history_buttons(ui),
            )
            .response
            .rect
            .left();

        // The play button sits in the center of the window, as on the
        // Animation tab, kept clear of the groups beside it where the window
        // is narrow. Where it is in its group and how wide the group is are
        // measured as they are drawn and used from the next frame on.
        let layout_id = egui::Id::unique("audio_transport_layout");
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
            |ui| self.transport(ui, span),
        );
        let group = inner.response.rect;
        let used = (inner.inner - group.left(), group.width());
        match measured {
            None => ui.ctx().request_discard("center the audio play button"),
            Some((offset, width))
                if (offset - used.0).abs() > 0.5 || (width - used.1).abs() > 0.5 =>
            {
                ui.ctx().request_repaint();
            }
            Some(_) => {}
        }
        ui.data_mut(|d| d.insert_temp(layout_id, used));
    }

    /// Undo and redo, at the right of the transport bar (AU14). The right
    /// to left layout puts redo first.
    fn history_buttons(&mut self, ui: &mut egui::Ui) {
        ui.spacing_mut().item_spacing.x = 2.0;
        for (icon, label, command, enabled) in [
            (
                Icon::Redo,
                t!("audio-redo"),
                Command::AudioRedo,
                !self.history.redo.is_empty(),
            ),
            (
                Icon::Undo,
                t!("audio-undo"),
                Command::AudioUndo,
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

    /// The buttons going to the first frame, a frame back, playing, a frame
    /// on, and to the end, as on the Animation tab (AU12, AU13). Returns
    /// where the play button's center is.
    fn transport(&mut self, ui: &mut egui::Ui, span: Span) -> f32 {
        let playing = self.playing.is_some() || self.resume;
        let buttons = [
            (
                Icon::First,
                t!("shortcut-audio-first"),
                t!("audio-first-hint"),
                Command::AudioFirst,
            ),
            (
                Icon::Previous,
                t!("shortcut-previous-frame"),
                t!("audio-previous-hint"),
                Command::AudioPrevious,
            ),
            if playing {
                (
                    Icon::Stop,
                    t!("audio-stop"),
                    t!("audio-stop-hint"),
                    Command::PlayAudio,
                )
            } else {
                (
                    Icon::Play,
                    t!("audio-play"),
                    t!("audio-play-hint"),
                    Command::PlayAudio,
                )
            },
            (
                Icon::Next,
                t!("shortcut-next-frame"),
                t!("audio-next-hint"),
                Command::AudioNext,
            ),
            (
                Icon::Last,
                t!("shortcut-audio-last"),
                t!("audio-last-hint"),
                Command::AudioLast,
            ),
        ];
        let mut play_center = ui.cursor().left();
        ui.spacing_mut().item_spacing.x = 2.0;
        for (icon, name, hint, command) in buttons {
            let play = command == Command::PlayAudio;
            let button = ToolButton::icon(icon, name).min_width(if play {
                PLAY_WIDTH
            } else {
                BUTTON_HEIGHT
            });
            let enabled = match command {
                Command::PlayAudio => playing || span.end > 0,
                Command::AudioLast => span.end > 0,
                _ => span.frames() > 0 || self.playhead > 0,
            };
            let hint = keymap::hint(ui.ctx(), command, hint);
            let response = ui.add_enabled(enabled, button).on_hover_text(hint);
            if play {
                play_center = response.rect.center().x;
            }
            if response.clicked() {
                self.run(command, span);
                ui.ctx().request_repaint();
            }
        }
        play_center
    }

    /// The selected sound's settings, under the reference video's picture
    /// at the playhead (AU3-AU6).
    fn details(
        &mut self,
        ui: &mut egui::Ui,
        media: &mut ShotMedia,
        audio: &ShotAudio,
        fps: u32,
        changes: &mut Vec<Change>,
    ) {
        if audio.reference.is_some() {
            ui.label(RichText::new(t!("reference-title")).strong());
            ui.add_space(4.0);
            let ctx = ui.ctx().clone();
            // How far reading it has got, while it is read.
            let reading = match media.video() {
                None => Some(0.0),
                Some((Slot::Loading, progress)) => Some(progress),
                _ => None,
            };
            let status = match media.video() {
                None | Some((Slot::Loading, _)) => Some(t!("reference-reading")),
                Some((Slot::Failed(e), _)) => Some(e.clone()),
                Some((Slot::Ready(_), _)) => None,
            };
            let picture = media.picture(&ctx, self.playhead);
            // As wide as the details, as tall as the video's shape makes it,
            // to half their height (AU17).
            let aspect = picture.as_ref().map_or(16.0 / 9.0, |t| t.aspect_ratio());
            let size = preview_size(
                ui.available_width(),
                aspect,
                ui.available_height() * PREVIEW_SHARE,
            );
            let (area, _) = ui.allocate_exact_size(size, Sense::hover());
            let painter = ui.painter_at(area);
            painter.rect_filled(area, 0.0, theme::surface());
            match (status, picture) {
                (None, Some(texture)) => {
                    let rect = fit(area, texture.aspect_ratio());
                    painter.image(
                        texture.id(),
                        rect,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }
                (status, _) => {
                    let text = status.unwrap_or_else(|| media.no_picture(self.playhead));
                    // While it is read, the text sits above a bar of how far
                    // reading has got.
                    let center = match reading {
                        Some(_) => area.center() - Vec2::new(0.0, 10.0),
                        None => area.center(),
                    };
                    painter.text(
                        center,
                        Align2::CENTER_CENTER,
                        text,
                        FontId::proportional(13.0),
                        theme::text_dim(),
                    );
                    if let Some(progress) = reading {
                        let width = (area.width() * 0.6).min(240.0);
                        let bar = Rect::from_center_size(
                            area.center() + Vec2::new(0.0, 10.0),
                            Vec2::new(width, 6.0),
                        );
                        ui.put(bar, egui::ProgressBar::new(progress).desired_height(6.0));
                    }
                }
            }
            ui.label(dim(t!("audio-frame", frame = self.playhead + 1)));
            ui.add_space(10.0);
            ui.separator();
            ui.add_space(6.0);
        }

        let selected = match &self.selected {
            Some(Item::Clip(file)) => audio.clip(file).cloned().map(Selection::Clip),
            Some(Item::Reference) => audio.reference.clone().map(Selection::Reference),
            None => None,
        };
        let Some(selected) = selected else {
            ui.label(dim(t!("audio-select-hint")));
            return;
        };
        match selected {
            Selection::Clip(clip) => {
                let key = SoundKey::Clip(clip.file.clone());
                ui.label(RichText::new(&clip.file).strong().size(15.0));
                sound_state(ui, media.sound(&key), fps);
                ui.add_space(8.0);
                let mut edited = clip.clone();
                egui::Grid::new("audio_clip")
                    .num_columns(2)
                    .spacing(Vec2::new(10.0, 8.0))
                    .show(ui, |ui| {
                        start_field(ui, &mut edited.frame);
                        heard_field(
                            ui,
                            t!("audio-heard"),
                            &mut edited.heard,
                            t!("audio-heard-hint"),
                        );
                        volume_field(ui, &mut edited.volume, edited.heard);
                    });
                if edited != clip {
                    self.held = Some(Selection::Clip(edited));
                }
                ui.add_space(12.0);
                if theme::destructive_button(
                    ui,
                    t!("audio-remove"),
                    Vec2::new(0.0, BUTTON_HEIGHT),
                    true,
                )
                .on_hover_text(keymap::hint(
                    ui.ctx(),
                    Command::AudioRemove,
                    t!("audio-remove-hint"),
                ))
                .clicked()
                {
                    changes.push(Change::RemoveClip(clip.file));
                }
            }
            Selection::Reference(reference) => {
                let key = SoundKey::Reference(reference.file.clone());
                ui.label(RichText::new(&reference.file).strong().size(15.0));
                if let Some((Slot::Ready(video), _)) = media.video() {
                    ui.label(dim(t!(
                        "audio-length",
                        length = format_duration(video.len(), fps),
                        frames = video.len()
                    )));
                }
                ui.add_space(8.0);
                let mut edited = reference.clone();
                egui::Grid::new("audio_reference")
                    .num_columns(2)
                    .spacing(Vec2::new(10.0, 8.0))
                    .show(ui, |ui| {
                        start_field(ui, &mut edited.frame);
                        heard_field(
                            ui,
                            t!("audio-its-audio"),
                            &mut edited.audio,
                            t!("audio-its-audio-hint"),
                        );
                        volume_field(ui, &mut edited.volume, edited.audio);
                    });
                match media.sound(&key) {
                    Some(Slot::Ready(sound)) if sound.frames() == 0 => {
                        ui.label(dim(t!("audio-reference-no-sound")));
                    }
                    Some(Slot::Failed(e)) => {
                        ui.label(dim(t!("audio-reference-silent", error = e.clone())));
                    }
                    Some(Slot::Loading) => {
                        ui.label(dim(t!("audio-reading")));
                    }
                    _ => {}
                }
                if edited != reference {
                    self.held = Some(Selection::Reference(edited));
                }
                ui.add_space(12.0);
                if theme::destructive_button(
                    ui,
                    t!("audio-remove-reference"),
                    Vec2::new(0.0, BUTTON_HEIGHT),
                    true,
                )
                .on_hover_text(keymap::hint(
                    ui.ctx(),
                    Command::AudioRemove,
                    t!("audio-remove-hint"),
                ))
                .clicked()
                {
                    changes.push(Change::RemoveReference);
                }
            }
        }
    }

    /// The ruler, the mix's waveform pinned under it, and a lane for the
    /// reference video and for each audio file, with the playhead across
    /// them (AU3, AU7, AU13).
    #[allow(clippy::too_many_arguments)]
    fn lanes(
        &mut self,
        ui: &mut egui::Ui,
        lanes: &[Lane],
        media: &ShotMedia,
        audio: &ShotAudio,
        fps: u32,
        span: Span,
        changes: &mut Vec<Change>,
    ) {
        let fps_frames = fps.max(1) as usize;
        let reach = span.frames().max(self.playhead + 1).max(10 * fps_frames) + 2 * fps_frames;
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
        let height = RULER_HEIGHT
            + MIX_HEIGHT
            + LANE_GAP
            + lanes.len() as f32 * (self.lane_height + LANE_GAP);
        let width = HEADER_WIDTH + reach as f32 * zoom;

        theme::scroll_bars(ui);
        let mut scroll = egui::ScrollArea::both()
            .auto_shrink([false, false])
            .scroll_source(egui::scroll_area::ScrollSource {
                drag: egui::scroll_area::DragScroll::Never,
                ..Default::default()
            });
        let follow = self.follow();
        if let Some(offset) = self.scroll_to.take().or(follow) {
            scroll = scroll.horizontal_scroll_offset(offset);
        }
        let output = scroll.show(ui, |ui| {
            let (area, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
            // The timeline starts after the header column.
            let left = area.left() + HEADER_WIDTH;
            let x = |index: f64| left + index as f32 * zoom;
            let clip = ui.clip_rect();
            let headers = clip.left() + HEADER_WIDTH;
            // Pressing or dragging where there is no sound moves the
            // playhead, as on the ruler.
            let below = Rect::from_min_max(Pos2::new(left, area.top() + RULER_HEIGHT), area.max);
            let background = ui.interact(
                below,
                egui::Id::unique("audio_timeline"),
                Sense::click_and_drag(),
            );
            self.scrub_with(ui, &background, left);

            let lanes_top = below.top() + MIX_HEIGHT + LANE_GAP;
            let mut top = lanes_top;
            for (item, frame, len) in lanes {
                let lane =
                    Rect::from_min_size(Pos2::new(left, top), Vec2::new(width, self.lane_height));
                self.sound_lane(
                    ui, lane, item, *frame, *len, audio, media, fps, left, changes,
                );
                top += self.lane_height + LANE_GAP;
            }
            // The mix stays under the ruler as the lanes scroll under it,
            // over them, so a lane hidden there can't be dragged.
            let mix = Rect::from_min_size(
                Pos2::new(left, area.top().max(clip.top()) + RULER_HEIGHT),
                Vec2::new(width, MIX_HEIGHT),
            );
            self.mix_band(ui, mix, media.waveform(), fps, left);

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
            // The frame under the pointer, to see where a click puts the
            // playhead.
            let hovered = ui
                .ctx()
                .pointer_hover_pos()
                .filter(|p| clip.contains(*p) && p.x >= headers && ui.rect_contains_pointer(clip))
                .filter(|_| self.drag.is_none())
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
            self.headers(ui, lanes, audio, lanes_top, ruler, mix, changes);
        });
        self.scroll = output.state.clamped_offset().x;
        self.view = (output.inner_rect.width() - HEADER_WIDTH).max(0.0);
    }

    /// The ruler: the seconds labeled as far apart as they fit, a tick on
    /// every frame and their numbers where frames are wide enough, and the
    /// playhead's frame. Pressing or dragging on it moves the playhead
    /// (AU3, AU13).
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
            egui::Id::unique("audio_ruler"),
            Sense::click_and_drag(),
        );
        self.scrub_with(ui, &response, left);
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
            .on_hover_text(t!("audio-ruler-hint"));
    }

    /// A lane with a sound on it, dragged along to change where it starts
    /// (AU3).
    #[allow(clippy::too_many_arguments)]
    fn sound_lane(
        &mut self,
        ui: &mut egui::Ui,
        lane: Rect,
        item: &Item,
        frame: i32,
        len: Option<usize>,
        audio: &ShotAudio,
        media: &ShotMedia,
        fps: u32,
        left: f32,
        changes: &mut Vec<Change>,
    ) {
        let dragging = self.drag.as_ref().filter(|d| d.item == *item);
        let frame = dragging.map_or(frame, |d| d.to);
        let len = len.unwrap_or(fps.max(1) as usize);
        let start = left + (frame - 1) as f32 * self.zoom;
        let bar = Rect::from_x_y_ranges(
            start..=(start + len as f32 * self.zoom).max(start + 2.0),
            lane.y_range(),
        );
        let painter = ui.painter_at(lane);
        painter.rect_filled(lane, 0.0, theme::background());
        let visible = bar.intersect(lane);
        let id = egui::Id::unique(("audio_lane", item.clone().name()));
        let response = if visible.is_positive() {
            ui.interact(visible, id, Sense::click_and_drag())
        } else {
            ui.interact(Rect::NOTHING, id, Sense::hover())
        };
        let selected = self.selected.as_ref() == Some(item);

        // Its sound, as loud as it plays.
        let (key, gain, heard) = match item {
            Item::Reference => {
                let reference = audio.reference.as_ref();
                (
                    reference.map(|r| SoundKey::Reference(r.file.clone())),
                    reference.map_or(1.0, |r| f32::from(r.volume) / 100.0),
                    reference.is_some_and(|r| r.audio),
                )
            }
            Item::Clip(file) => {
                let clip = audio.clip(file);
                (
                    Some(SoundKey::Clip(file.clone())),
                    clip.map_or(1.0, |c| f32::from(c.volume) / 100.0),
                    clip.is_some_and(|c| c.heard),
                )
            }
        };
        let soloed = self.solo.contains(item);
        // Drawn faint when muted, or while other sounds are soloed (AU5,
        // AU15).
        let audible = heard && (self.solo.is_empty() || soloed);
        let fill = if *item == Item::Reference {
            theme::surface()
        } else {
            theme::border()
        };
        painter.rect_filled(bar, 3.0, fill);
        if let Some(Slot::Ready(sound)) = key.as_ref().and_then(|k| media.sound(k)) {
            let color = if audible {
                theme::text_dim()
            } else {
                theme::text_dim().gamma_multiply(0.35)
            };
            let peaks = sound.peaks();
            let zoom = self.zoom;
            let fps = f64::from(fps.max(1));
            draw_waveform(
                &painter,
                bar.shrink2(Vec2::new(0.0, 6.0)),
                ui.clip_rect(),
                color,
                |from, to| {
                    // Seconds into the sound at `x`.
                    let seconds = |x: f32| f64::from((x - start) / zoom) / fps;
                    peaks.between(seconds(from), seconds(to)) * gain
                },
            );
        }
        let stroke = if selected || dragging.is_some() {
            Stroke::new(2.0, theme::brick_hover())
        } else {
            Stroke::new(1.0, theme::text_dim().gamma_multiply(0.6))
        };
        painter.rect_stroke(bar, 3.0, stroke, egui::StrokeKind::Inside);
        if response.clicked() {
            self.selected = Some(item.clone());
        }
        if response.drag_started()
            && let Some(origin) = response.interact_pointer_pos()
        {
            self.selected = Some(item.clone());
            self.drag = Some(Drag {
                item: item.clone(),
                from: frame,
                origin: origin.x,
                to: frame,
            });
        }
        if let Some(drag) = self.drag.as_mut().filter(|d| d.item == *item) {
            if let Some(pointer) = ui.ctx().pointer_latest_pos() {
                let moved = ((pointer.x - drag.origin) / self.zoom).round() as i32;
                drag.to = (drag.from + moved).clamp(*FRAME_RANGE.start(), *FRAME_RANGE.end());
            }
            if response.drag_stopped() || !ui.input(|i| i.pointer.primary_down()) {
                let drag = self.drag.take();
                if let Some(drag) = drag.filter(|d| d.to != d.from) {
                    match item {
                        Item::Reference => {
                            if let Some(reference) = audio.reference.clone() {
                                changes.push(Change::Reference(Reference {
                                    frame: drag.to,
                                    ..reference
                                }));
                            }
                        }
                        Item::Clip(file) => {
                            if let Some(clip) = audio.clip(file).cloned() {
                                changes.push(Change::Clip(Clip {
                                    frame: drag.to,
                                    ..clip
                                }));
                            }
                        }
                    }
                }
            } else {
                response.show_tooltip_text(t!("audio-starts-on", frame = drag.to));
            }
        }
        let cursor = if self.drag.is_some() {
            egui::CursorIcon::Grabbing
        } else {
            egui::CursorIcon::Grab
        };
        response
            .on_hover_cursor(cursor)
            .on_hover_text(t!("audio-lane-hint"));
    }

    /// The column at the left of the timeline, pinned as it scrolls
    /// across: a header for the mix, and for each lane its sound's name,
    /// volume, and mute and solo buttons (AU5, AU15). Clicking a lane's
    /// header selects its sound.
    #[allow(clippy::too_many_arguments)]
    fn headers(
        &mut self,
        ui: &mut egui::Ui,
        lanes: &[Lane],
        audio: &ShotAudio,
        lanes_top: f32,
        ruler: Rect,
        mix: Rect,
        changes: &mut Vec<Change>,
    ) {
        let left = ui.clip_rect().left();
        let column = |rect: Rect| Rect::from_x_y_ranges(left..=left + HEADER_WIDTH, rect.y_range());
        let mut top = lanes_top;
        // Lanes scrolled up under the mix are hidden by it.
        let shown_from = mix.bottom();
        for (item, _, _) in lanes {
            let row = column(Rect::from_min_size(
                Pos2::new(left, top),
                Vec2::new(HEADER_WIDTH, self.lane_height),
            ));
            top += self.lane_height + LANE_GAP;
            if row.bottom() <= shown_from {
                continue;
            }
            self.lane_header(ui, row, item, audio, row.top() >= shown_from, changes);
        }
        // The mix's header, and the corner over it beside the ruler.
        let painter = ui.painter();
        let mix_header = column(mix);
        painter.rect_filled(mix_header, 0.0, theme::surface());
        painter.hline(
            mix_header.x_range(),
            mix_header.bottom() - 1.0,
            Stroke::new(2.0, theme::border()),
        );
        let icon = Rect::from_center_size(
            Pos2::new(mix_header.left() + 20.0, mix_header.center().y),
            Vec2::splat(16.0),
        );
        Icon::Waveform.paint(painter, icon, theme::text_dim());
        painter.text(
            Pos2::new(icon.right() + 8.0, mix_header.center().y),
            Align2::LEFT_CENTER,
            t!("audio-mix"),
            FontId::proportional(13.0),
            theme::text_dim(),
        );
        let corner = column(ruler);
        painter.rect_filled(corner, 0.0, theme::surface());
        painter.hline(
            corner.x_range(),
            corner.bottom() - 0.5,
            Stroke::new(1.0, theme::border()),
        );
        // The column's edge, from the ruler to the last lane.
        painter.vline(
            left + HEADER_WIDTH - 0.5,
            ruler.top()..=top.max(mix.bottom()),
            Stroke::new(1.0, theme::border()),
        );
    }

    /// A lane's header: its sound's name and volume, and mute and solo
    /// buttons when `buttons` (AU5, AU15).
    fn lane_header(
        &mut self,
        ui: &mut egui::Ui,
        row: Rect,
        item: &Item,
        audio: &ShotAudio,
        buttons: bool,
        changes: &mut Vec<Change>,
    ) {
        let (name, icon, volume, heard) = match item {
            Item::Reference => {
                let reference = audio.reference.as_ref();
                (
                    reference.map_or_else(String::new, |r| r.file.clone()),
                    Some(Icon::Film),
                    reference.map_or(DEFAULT_VOLUME, |r| r.volume),
                    reference.is_some_and(|r| r.audio),
                )
            }
            Item::Clip(file) => {
                let clip = audio.clip(file);
                (
                    file.clone(),
                    None,
                    clip.map_or(DEFAULT_VOLUME, |c| c.volume),
                    clip.is_some_and(|c| c.heard),
                )
            }
        };
        let soloed = self.solo.contains(item);
        let selected = self.selected.as_ref() == Some(item);
        let id = egui::Id::unique(("audio_header", item.clone().name()));
        let response = ui.interact(row, id, Sense::click());
        if response.clicked() {
            self.selected = Some(item.clone());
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
        let text = if heard {
            theme::text()
        } else {
            theme::text_dim()
        };
        // Its kind and name on the upper row, cut short to fit.
        // The reference video is marked as one; an audio file needs no mark.
        let name_y = row.top() + 14.0;
        let mut name_left = row.left() + 12.0;
        if let Some(icon) = icon {
            let icon_rect =
                Rect::from_center_size(Pos2::new(name_left + 7.0, name_y), Vec2::splat(14.0));
            icon.paint(painter, icon_rect, theme::text_dim());
            name_left = icon_rect.right() + 7.0;
        }
        let mut job =
            egui::text::LayoutJob::simple_singleline(name, FontId::proportional(12.5), text);
        job.wrap = egui::text::TextWrapping::truncate_at_width(row.right() - 8.0 - name_left);
        let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
        painter.galley(
            Pos2::new(name_left, name_y - galley.size().y / 2.0),
            galley,
            text,
        );
        // Its volume, beside the buttons, which stay under its name however
        // tall the lane is.
        let buttons_top = row.top() + 26.0;
        let lower = buttons_top + BUTTON_HEIGHT / 2.0;
        painter.text(
            Pos2::new(row.right() - 10.0, lower),
            Align2::RIGHT_CENTER,
            format!("{volume}%"),
            FontId::proportional(11.0),
            theme::text_dim(),
        );
        response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(t!("audio-header-hint"));
        // Its bottom edge resizes every lane, back to the default on a
        // double click (AU17).
        let edge = Rect::from_x_y_ranges(
            row.x_range(),
            (row.bottom() - RESIZE_EDGE / 2.0)..=(row.bottom() + RESIZE_EDGE / 2.0),
        );
        let edge = ui
            .interact(
                edge,
                egui::Id::unique(("audio_lane_edge", item.clone().name())),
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
        if !buttons {
            return;
        }
        let at = |n: f32| {
            Rect::from_min_size(
                Pos2::new(row.left() + 8.0 + n * (BUTTON_HEIGHT + 2.0), buttons_top),
                Vec2::splat(BUTTON_HEIGHT),
            )
        };
        let (mute_icon, mute_hint) = if heard {
            (Icon::Speaker, t!("audio-mute-hint"))
        } else {
            (Icon::Muted, t!("audio-unmute-hint"))
        };
        let mute = ToolButton::icon(mute_icon, t!("audio-mute")).toggle(!heard);
        if ui.put(at(0.0), mute).on_hover_text(mute_hint).clicked() {
            match item {
                Item::Reference => {
                    if let Some(reference) = audio.reference.clone() {
                        changes.push(Change::Reference(Reference {
                            audio: !reference.audio,
                            ..reference
                        }));
                    }
                }
                Item::Clip(file) => {
                    if let Some(clip) = audio.clip(file).cloned() {
                        changes.push(Change::Clip(Clip {
                            heard: !clip.heard,
                            ..clip
                        }));
                    }
                }
            }
        }
        let solo = ToolButton::icon(Icon::Headphones, t!("audio-solo")).toggle(soloed);
        if ui
            .put(at(1.0), solo)
            .on_hover_text(t!("audio-solo-hint"))
            .clicked()
        {
            if soloed {
                self.solo.retain(|i| i != item);
            } else {
                self.solo.push(item.clone());
            }
        }
    }

    /// The mix's waveform (AU7), on a band of its own across the timeline
    /// rather than a bar, set apart from the lanes: it follows the sounds
    /// rather than being moved itself. Pressing or dragging on it
    /// moves the playhead, as on the ruler.
    fn mix_band(
        &mut self,
        ui: &mut egui::Ui,
        band: Rect,
        peaks: Option<&Peaks>,
        fps: u32,
        left: f32,
    ) {
        let response = ui.interact(band, egui::Id::unique("audio_mix"), Sense::click_and_drag());
        self.scrub_with(ui, &response, left);
        let zoom = self.zoom;
        let clip = ui.clip_rect();
        let painter = ui.painter_at(band);
        painter.rect_filled(band, 0.0, theme::surface());
        // Faint diagonal hatching, to set it apart from the lanes.
        let hatch = Stroke::new(1.0, theme::border().gamma_multiply(0.6));
        let step = 10.0;
        // From the first line that reaches into view, on the band's grid so
        // the lines scroll with it.
        let skipped = ((clip.left() - band.height() - band.left()) / step)
            .floor()
            .max(-1.0);
        let mut x = band.left() + skipped * step;
        while x < clip.right().min(band.right()) {
            painter.line_segment(
                [
                    Pos2::new(x, band.bottom()),
                    Pos2::new(x + band.height(), band.top()),
                ],
                hatch,
            );
            x += step;
        }
        if let Some(peaks) = peaks {
            let end = left + (peaks.seconds() * f64::from(fps)) as f32 * zoom;
            let area =
                Rect::from_x_y_ranges(left..=end, band.y_range()).shrink2(Vec2::new(0.0, 12.0));
            draw_waveform(&painter, area, clip, theme::brick_hover(), |from, to| {
                let seconds = |x: f32| f64::from((x - left) / zoom) / f64::from(fps.max(1));
                peaks.between(seconds(from), seconds(to))
            });
        }
        painter.hline(
            band.x_range(),
            band.bottom() - 1.0,
            Stroke::new(2.0, theme::border()),
        );
        response
            .on_hover_cursor(egui::CursorIcon::Default)
            .on_hover_text(t!("audio-mix-hint"));
    }
}

/// What is selected, as the shot has it now.
#[derive(Debug, Clone, PartialEq)]
enum Selection {
    Clip(Clip),
    Reference(Reference),
}

impl Item {
    /// Its sound, while the shot has it.
    fn key(&self, audio: &ShotAudio) -> Option<SoundKey> {
        match self {
            Item::Reference => audio
                .reference
                .as_ref()
                .map(|r| SoundKey::Reference(r.file.clone())),
            Item::Clip(file) => audio.clip(file).map(|c| SoundKey::Clip(c.file.clone())),
        }
    }

    /// A name for its widgets' ids.
    fn name(self) -> String {
        match self {
            Item::Reference => String::new(),
            Item::Clip(file) => file,
        }
    }
}

/// The size of the reference video's preview: `width` across, as tall as
/// a picture of `aspect` makes it, to `max_height` at most (AU17).
pub(crate) fn preview_size(width: f32, aspect: f32, max_height: f32) -> Vec2 {
    let aspect = if aspect.is_finite() && aspect > 0.0 {
        aspect
    } else {
        16.0 / 9.0
    };
    Vec2::new(width, (width / aspect).min(max_height.max(80.0)))
}

/// A lane height dragged to, as saved: whole points within those offered.
fn lane_height_of(height: f32) -> u16 {
    // Clamped first, so the cast cannot overflow.
    height.round().clamp(
        f32::from(*LANE_HEIGHTS.start()),
        f32::from(*LANE_HEIGHTS.end()),
    ) as u16
}

/// Files dropped on the tab, by what they are added as (AU2, AU4).
#[derive(Debug, Default, PartialEq)]
struct Drops {
    audio: Vec<PathBuf>,
    videos: Vec<PathBuf>,
    /// Neither, such as a folder or an image.
    other: Vec<PathBuf>,
}

impl Drops {
    /// Sorts files by their extension, as the file pickers offer them.
    fn sort(paths: Vec<PathBuf>) -> Self {
        let mut drops = Self::default();
        for path in paths {
            let extension = path
                .extension()
                .map(|e| e.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            let list = if path.is_dir() {
                &mut drops.other
            } else if AUDIO_EXTENSIONS.contains(&extension.as_str()) {
                &mut drops.audio
            } else if VIDEO_EXTENSIONS.contains(&extension.as_str()) {
                &mut drops.videos
            } else {
                &mut drops.other
            };
            list.push(path);
        }
        drops
    }
}

/// The files dropped on the window this frame.
fn dropped_files(ctx: &egui::Context) -> Vec<PathBuf> {
    ctx.input(|i| {
        i.raw
            .dropped_files
            .iter()
            .map(|file| file.path().to_owned())
            .collect()
    })
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// While files are dragged over the window, says over the tab what
/// dropping them does (AU2).
fn drop_overlay(ctx: &egui::Context, tab: Rect, playhead: usize) {
    if ctx.input(|i| i.raw.hovered_files.is_empty()) {
        return;
    }
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::unique("audio_drop"),
    ));
    let area = tab.shrink(8.0);
    painter.rect_filled(area, 6.0, theme::background().gamma_multiply(0.85));
    painter.rect_stroke(
        area,
        6.0,
        Stroke::new(2.0, theme::brick_hover()),
        egui::StrokeKind::Inside,
    );
    painter.text(
        area.center(),
        Align2::CENTER_CENTER,
        t!("audio-drop", frame = playhead + 1),
        FontId::proportional(16.0),
        theme::text(),
    );
}

/// The sound a change from `from` to `to` changed, if `to` still has it:
/// the reference video, or else the first audio file changed.
fn changed(from: &ShotAudio, to: &ShotAudio) -> Option<Item> {
    if to.reference.is_some() && to.reference != from.reference {
        return Some(Item::Reference);
    }
    to.clips
        .iter()
        .find(|clip| from.clip(&clip.file) != Some(clip))
        .map(|clip| Item::Clip(clip.file.clone()))
}

/// The lanes of the shot's sounds: the reference video, then each audio
/// file.
fn lanes_of(audio: &ShotAudio, media: &ShotMedia, fps: u32) -> Vec<Lane> {
    let mut lanes = Vec::new();
    if let Some(reference) = &audio.reference {
        let len = match media.video() {
            Some((Slot::Ready(video), _)) => Some(video.len()),
            _ => media
                .sound(&SoundKey::Reference(reference.file.clone()))
                .and_then(Slot::ready)
                .filter(|s| s.frames() > 0)
                .map(|s| frames_of(s.frames() as u64, fps)),
        };
        lanes.push((Item::Reference, reference.frame, len));
    }
    for clip in &audio.clips {
        let len = media
            .sound(&SoundKey::Clip(clip.file.clone()))
            .and_then(Slot::ready)
            .map(|s| frames_of(s.frames() as u64, fps));
        lanes.push((Item::Clip(clip.file.clone()), clip.frame, len));
    }
    lanes
}

/// Every how many seconds the ruler labels, so the labels stay apart.
pub(crate) fn labeled_seconds(fps: usize, zoom: f32) -> usize {
    let second = fps as f32 * zoom;
    [1, 2, 5, 10, 15, 30, 60, 120, 300]
        .into_iter()
        .find(|n| *n as f32 * second >= 40.0)
        .unwrap_or(600)
}

/// Every how many frames the ruler numbers them, when frames are wide
/// enough for it.
pub(crate) fn numbered_frames(zoom: f32) -> Option<usize> {
    [1, 2, 5, 10].into_iter().find(|n| *n as f32 * zoom >= 24.0)
}

/// A frame's number in a tag on the lower half of the ruler, centered on
/// `x`: the playhead's, or the frame under the pointer.
pub(crate) fn flag(
    painter: &egui::Painter,
    ruler: Rect,
    x: f32,
    index: usize,
    fill: Color32,
    text: Color32,
) {
    let galley = painter.layout_no_wrap((index + 1).to_string(), FontId::proportional(11.0), text);
    let size = galley.size() + Vec2::new(10.0, 2.0);
    let rect = Rect::from_center_size(Pos2::new(x, ruler.bottom() - 1.0 - size.y / 2.0), size);
    painter.rect_filled(rect, 3.0, fill);
    painter.galley(rect.center() - galley.size() / 2.0, galley, text);
}

/// Draws a waveform across `area`, in columns, each as loud as `peak`
/// says between its left and right, only where `clip` shows it.
fn draw_waveform(
    painter: &egui::Painter,
    area: Rect,
    clip: Rect,
    color: Color32,
    peak: impl Fn(f32, f32) -> f32,
) {
    const COLUMN: f32 = 2.0;
    let half_height = area.height() / 2.0;
    let mut x = area.left().max(clip.left() - COLUMN);
    let right = area.right().min(clip.right() + COLUMN);
    while x < right {
        let half = (peak(x, x + COLUMN).min(1.0) * half_height).max(0.5);
        painter.vline(
            x + COLUMN / 2.0,
            (area.center().y - half)..=(area.center().y + half),
            Stroke::new(COLUMN - 0.5, color),
        );
        x += COLUMN;
    }
}

/// Whether a sound is read yet, and how long it is.
fn sound_state(ui: &mut egui::Ui, slot: Option<&Slot<std::sync::Arc<audio::Sound>>>, fps: u32) {
    match slot {
        Some(Slot::Ready(sound)) => {
            let frames = frames_of(sound.frames() as u64, fps);
            ui.label(dim(t!(
                "audio-length",
                length = format_duration(frames, fps),
                frames = frames
            )));
        }
        Some(Slot::Failed(e)) => {
            ui.label(RichText::new(e).color(theme::brick_hover()));
        }
        _ => {
            ui.label(dim(t!("audio-reading")));
        }
    }
}

/// The frame a sound starts on, which can be before the shot's first
/// (AU3).
fn start_field(ui: &mut egui::Ui, frame: &mut i32) {
    ui.label(t!("audio-starts"));
    ui.add(egui::DragValue::new(frame).range(FRAME_RANGE).speed(0.2))
        .on_hover_text(t!("audio-starts-hint"));
    ui.end_row();
}

/// Whether a sound is part of the shot's audio, Heard or Left out (AU5).
fn heard_field(ui: &mut egui::Ui, label: String, heard: &mut bool, hint: String) {
    ui.label(label);
    let button = ToolButton::text(if *heard {
        t!("audio-included")
    } else {
        t!("audio-left-out")
    })
    .toggle(*heard);
    if ui.add(button).on_hover_text(hint).clicked() {
        *heard = !*heard;
    }
    ui.end_row();
}

/// How loud a sound plays, in percent, back to as recorded on a double
/// click (AU6).
fn volume_field(ui: &mut egui::Ui, volume: &mut u16, enabled: bool) {
    ui.add_enabled(enabled, egui::Label::new(t!("audio-volume")));
    ui.spacing_mut().slider_width = 150.0;
    let slider = egui::Slider::new(volume, 0..=MAX_VOLUME)
        .trailing_fill(true)
        .suffix("%");
    let response = ui
        .add_enabled(enabled, slider)
        .interact(Sense::click())
        .on_hover_text(t!("audio-volume-hint"));
    if response.double_clicked() {
        *volume = DEFAULT_VOLUME;
    }
    ui.end_row();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sounds_cover_whole_frames() {
        // 24 fps: 2000 frames at 48 kHz each.
        assert_eq!(frames_of(2000, 24), 1);
        assert_eq!(frames_of(2001, 24), 2);
        assert_eq!(frames_of(0, 24), 0);
        assert_eq!(frames_of(48_000, 12), 12);
    }

    fn span(end: usize) -> Span {
        Span {
            end,
            ..Span::default()
        }
    }

    #[test]
    fn playback_runs_from_the_playhead_to_the_end() {
        let mut tab = AudioTab {
            playhead: 10,
            ..AudioTab::default()
        };
        tab.play_stop(30);
        let cue = tab.cue().unwrap();
        assert_eq!((cue.from, cue.frames, cue.looping), (10, 20, false));
        tab.play_stop(30);
        assert!(tab.cue().is_none());
        // Nothing to play without audio.
        tab.play_stop(0);
        assert!(tab.cue().is_none());
    }

    #[test]
    fn playback_from_the_end_starts_over() {
        for playhead in [29, 30, 45] {
            let mut tab = AudioTab {
                playhead,
                ..AudioTab::default()
            };
            tab.play_stop(30);
            let cue = tab.cue().unwrap();
            assert_eq!((cue.from, cue.frames), (0, 30));
            assert_eq!(tab.playhead, 0);
        }
    }

    #[test]
    fn stepping_hears_each_frame() {
        let mut tab = AudioTab {
            playhead: 5,
            ..AudioTab::default()
        };
        tab.run(Command::AudioNext, span(30));
        assert_eq!(tab.playhead, 6);
        let cue = tab.cue().unwrap();
        assert_eq!((cue.from, cue.frames, cue.looping), (6, 1, false));
        // The frame is heard from its start, however late the output opens.
        assert!(cue.started > Instant::now());
        tab.run(Command::AudioPrevious, span(30));
        tab.run(Command::AudioPrevious, span(30));
        assert_eq!(tab.cue().unwrap().from, 4);
        tab.run(Command::AudioLast, span(30));
        assert_eq!(tab.playhead, 29);
        // Stepping on stops at the end of what the timeline shows.
        tab.run(Command::AudioNext, span(30));
        assert_eq!(tab.playhead, 29);
        let longer = Span {
            take: 40,
            ..span(30)
        };
        tab.run(Command::AudioNext, longer);
        assert_eq!(tab.playhead, 30);
        tab.run(Command::AudioFirst, span(30));
        assert_eq!(tab.playhead, 0);
        tab.run(Command::AudioPrevious, span(30));
        assert_eq!(tab.playhead, 0);
    }

    #[test]
    fn stepping_stops_playback_but_going_to_the_start_plays_on() {
        let mut tab = AudioTab {
            playhead: 10,
            ..AudioTab::default()
        };
        tab.play_stop(30);
        tab.run(Command::AudioFirst, span(30));
        let cue = tab.cue().unwrap();
        assert_eq!((cue.from, cue.frames), (0, 30));
        tab.run(Command::AudioNext, span(30));
        assert!(tab.playing.is_none());
        assert_eq!(tab.cue().unwrap().frames, 1);
    }

    #[test]
    fn scrubbing_ends_after_a_while() {
        let mut tab = AudioTab::default();
        tab.hear(3);
        assert!(tab.cue().is_some());
        tab.scrub = Some((3, Instant::now() - SCRUB_HOLD));
        assert!(tab.cue().is_none());
    }

    #[test]
    fn scrubbing_can_be_kept_silent() {
        let mut tab = AudioTab::default();
        tab.set_scrub_audio(false);
        tab.run(Command::AudioNext, span(30));
        assert_eq!(tab.playhead, 1);
        assert!(tab.cue().is_none());
        // Playback is still heard.
        tab.play_stop(30);
        assert!(tab.cue().is_some());
    }

    #[test]
    fn zooming_keeps_the_anchor_still() {
        let mut tab = AudioTab {
            zoom: 10.0,
            scroll: 200.0,
            view: 600.0,
            ..AudioTab::default()
        };
        // The frame 100 points into the view is frame 30.
        tab.zoom_to(20.0, 100.0);
        assert_eq!(tab.zoom, 20.0);
        assert_eq!(tab.scroll_to, Some(500.0));
        assert_eq!((100.0 + tab.scroll) / tab.zoom, 30.0);
        // Zooming is kept to its range, and never scrolls before the start.
        tab.zoom_to(1000.0, 0.0);
        assert_eq!(tab.zoom, *ZOOMS.end());
        tab.zoom_to(0.1, 0.0);
        assert_eq!(tab.zoom, *ZOOMS.start());
        assert!(tab.scroll >= 0.0);
    }

    #[test]
    fn fitting_shows_the_whole_shot() {
        let mut tab = AudioTab {
            view: 1000.0,
            scroll: 300.0,
            ..AudioTab::default()
        };
        tab.fit(Span {
            planned: 50,
            ..span(40)
        });
        assert!(50.0 * tab.zoom <= 1000.0);
        assert!(50.0 * tab.zoom > 900.0);
        assert_eq!(tab.scroll_to, Some(0.0));
    }

    #[test]
    fn playback_turns_pages_to_follow_the_playhead() {
        let mut tab = AudioTab {
            zoom: 10.0,
            view: 1000.0,
            playing: Some((0, Instant::now())),
            ..AudioTab::default()
        };
        tab.playhead = 50;
        assert_eq!(tab.follow(), None);
        // Past 85% of the view, the playhead goes to 10% of it.
        tab.playhead = 85;
        assert_eq!(tab.follow(), Some(750.0));
        // Scrolled away from it, the view comes back.
        tab.scroll = 3000.0;
        tab.playhead = 10;
        assert_eq!(tab.follow(), Some(0.0));
    }

    #[test]
    fn keys_bring_the_playhead_into_view() {
        let mut tab = AudioTab {
            zoom: 10.0,
            view: 1000.0,
            playhead: 200,
            ..AudioTab::default()
        };
        // Not asked to, the view stays.
        assert_eq!(tab.follow(), None);
        tab.reveal = true;
        assert_eq!(tab.follow(), Some(2010.0 + REVEAL_MARGIN - 1000.0));
        assert!(!tab.reveal);
        tab.playhead = 5;
        tab.reveal = true;
        assert_eq!(tab.follow(), None);
    }

    fn with_clip(volume: u16) -> ShotAudio {
        ShotAudio {
            reference: None,
            clips: vec![Clip {
                file: "line.wav".into(),
                frame: 1,
                volume,
                heard: true,
            }],
        }
    }

    #[test]
    fn held_settings_show_until_saved() {
        let saved = with_clip(100);
        let mut tab = AudioTab {
            held: Some(Selection::Clip(Clip {
                frame: 9,
                ..with_clip(150).clips[0].clone()
            })),
            ..AudioTab::default()
        };
        let shown = tab.holding(&saved);
        assert_eq!((shown.clips[0].frame, shown.clips[0].volume), (9, 150));
        assert!(tab.held.is_some());
        // Gone from the shot, as by undoing its adding, they are dropped.
        assert_eq!(tab.holding(&ShotAudio::default()), ShotAudio::default());
        assert!(tab.held.is_none());
        let reference = Reference {
            file: "walk.mp4".into(),
            frame: 1,
            audio: true,
            volume: 100,
        };
        tab.held = Some(Selection::Reference(Reference {
            file: "run.mp4".into(),
            ..reference.clone()
        }));
        let saved = ShotAudio {
            reference: Some(reference),
            clips: Vec::new(),
        };
        // A video replaced since is not given the settings.
        assert_eq!(tab.holding(&saved), saved);
        assert!(tab.held.is_none());
    }

    #[test]
    fn undoing_selects_what_changed() {
        let reference = Reference {
            file: "walk.mp4".into(),
            frame: 1,
            audio: true,
            volume: 100,
        };
        let mut moved = with_clip(100);
        moved.reference = Some(reference.clone());
        let mut before = moved.clone();
        before.clips[0].frame = 5;
        assert_eq!(
            changed(&moved, &before),
            Some(Item::Clip("line.wav".into()))
        );
        before.reference = Some(Reference {
            audio: false,
            ..reference
        });
        assert_eq!(changed(&moved, &before), Some(Item::Reference));
        // Nothing to select once it is gone.
        assert_eq!(changed(&moved, &ShotAudio::default()), None);
    }

    #[test]
    fn a_removed_sound_comes_back_on_undo_and_goes_again_on_redo() {
        let dir = tempfile::tempdir().unwrap();
        let mut project = Project::create(
            &dir.path().join("p"),
            "P",
            crate::project::FrameRate::default(),
        )
        .unwrap();
        let scene = project.add_scene("Scene").unwrap();
        let shot = project.add_shot(scene, "Shot").unwrap();
        let take = project.add_take(shot).unwrap();
        project.set_active(Some(take)).unwrap();
        let staged = project.import_dir().join("line.wav");
        std::fs::create_dir_all(project.import_dir()).unwrap();
        std::fs::write(&staged, audio::wav(audio::RATE, 1, &[9000; 4800])).unwrap();
        project
            .add_audio_clip(shot, &staged, "line.wav", 5)
            .unwrap();
        let file = project.audio_path(shot, "line.wav");
        assert!(file.exists());

        let ctx = egui::Context::default();
        let mut media = ShotMedia::default();
        let mut tab = AudioTab::default();
        // Draws the tab once with `commands` given, as the shortcuts and the
        // transport bar's buttons give them.
        let mut frame = |tab: &mut AudioTab, project: &mut Project, commands: &[Command]| {
            tab.commands.extend_from_slice(commands);
            let mut errors = Vec::new();
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                tab.ui(
                    ui,
                    project,
                    &mut media,
                    &mut errors,
                    &mut Remembered::default(),
                );
            });
            output.textures_delta.clear();
            assert!(errors.is_empty(), "{errors:?}");
        };
        let clips = |project: &Project| project.shot(shot).unwrap().audio().clips.len();
        frame(&mut tab, &mut project, &[]);
        tab.selected = Some(Item::Clip("line.wav".into()));
        frame(&mut tab, &mut project, &[Command::AudioRemove]);
        assert_eq!(clips(&project), 0);
        // In the trash (P8).
        assert!(!file.exists());

        frame(&mut tab, &mut project, &[Command::AudioUndo]);
        assert_eq!(clips(&project), 1);
        assert!(file.exists());
        // Selected again, on the frame it was on.
        assert_eq!(tab.selected, Some(Item::Clip("line.wav".into())));
        assert_eq!(project.shot(shot).unwrap().audio().clips[0].frame, 5);

        frame(&mut tab, &mut project, &[Command::AudioRedo]);
        assert_eq!(clips(&project), 0);
        assert!(!file.exists());
        // Each undo brings back what the redo before it trashed.
        frame(&mut tab, &mut project, &[Command::AudioUndo]);
        assert_eq!(clips(&project), 1);
        assert!(file.exists());
    }

    #[test]
    fn dropped_files_are_sorted_by_what_they_are() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("takes.wav");
        std::fs::create_dir(&folder).unwrap();
        let paths: Vec<PathBuf> = ["line.WAV", "song.m4a", "walk.MOV", "notes.txt", "readme"]
            .into_iter()
            .map(PathBuf::from)
            .chain([folder.clone()])
            .collect();
        assert_eq!(
            Drops::sort(paths),
            Drops {
                audio: vec!["line.WAV".into(), "song.m4a".into()],
                videos: vec!["walk.MOV".into()],
                // A folder is never added, whatever its name.
                other: vec!["notes.txt".into(), "readme".into(), folder],
            }
        );
    }

    #[test]
    fn the_audio_ends_where_the_furthest_sound_does() {
        let clip = |name: &str| Item::Clip(name.into());
        let lanes = vec![
            (clip("a.wav"), 1, Some(24)),
            // Starting before the shot, only its later part counts.
            (clip("b.wav"), -10, Some(30)),
            // Not read yet.
            (clip("c.wav"), 1, None),
            // Over before the shot starts.
            (clip("d.wav"), -40, Some(10)),
        ];
        assert_eq!(sounds_end(&lanes), 24);
        let mut later = lanes.clone();
        later.push((Item::Reference, 21, Some(12)));
        assert_eq!(sounds_end(&later), 32);
        assert_eq!(sounds_end(&[]), 0);
    }

    #[test]
    fn a_muted_soloed_sound_still_plays_the_whole_audio() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("p");
        let mut project =
            Project::create(&root, "P", crate::project::FrameRate::default()).unwrap();
        let scene = project.add_scene("Scene").unwrap();
        let shot = project.add_shot(scene, "Shot").unwrap();
        let take = project.add_take(shot).unwrap();
        project.set_active(Some(take)).unwrap();
        for (name, seconds, frame) in [("a.wav", 1.0, 1), ("b.wav", 3.0, 1)] {
            let len = (f64::from(audio::RATE) * seconds) as usize;
            let dir = project.import_dir().join(name);
            std::fs::create_dir_all(&dir).unwrap();
            let staged = dir.join(name);
            std::fs::write(&staged, audio::wav(audio::RATE, 1, &vec![9000; len])).unwrap();
            project.add_audio_clip(shot, &staged, name, frame).unwrap();
        }
        let ctx = egui::Context::default();
        let mut media = ShotMedia::default();
        let mut tab = AudioTab::default();
        let mut errors = Vec::new();
        let mut frame = |tab: &mut AudioTab, media: &mut ShotMedia, project: &mut Project| {
            for _ in 0..3 {
                media.update(&ctx, project, &mut errors);
                let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                    tab.ui(ui, project, media, &mut errors, &mut Remembered::default())
                });
                output.textures_delta.clear();
                std::thread::sleep(Duration::from_millis(20));
            }
        };
        for _ in 0..50 {
            frame(&mut tab, &mut media, &mut project);
            if media.mix().sources.len() == 2 {
                break;
            }
        }
        assert_eq!(media.mix().sources.len(), 2);
        assert_eq!(media.mix().end(), u64::from(audio::RATE) * 3);
        // Soloing the short one mixes only it (AU15).
        tab.solo = vec![Item::Clip("a.wav".into())];
        frame(&mut tab, &mut media, &mut project);
        assert_eq!(media.mix().end(), u64::from(audio::RATE));
        // Muted too, nothing is heard, yet the tab plays to the end of
        // the furthest sound, never stopped by silence (AU12).
        let mut clip = project.shot(shot).unwrap().audio().clips[0].clone();
        clip.heard = false;
        project.set_audio_clip(shot, clip).unwrap();
        frame(&mut tab, &mut media, &mut project);
        assert!(media.mix().is_empty());
        tab.commands.push(Command::PlayAudio);
        frame(&mut tab, &mut media, &mut project);
        let cue = tab.cue().expect("plays");
        assert_eq!(cue.frames, 72);
    }

    #[test]
    fn shortcuts_edit_the_selected_sound() {
        let audio = with_clip(100);
        let clip = || Item::Clip("line.wav".into());
        let mut tab = AudioTab::default();
        let mut changes = Vec::new();
        // Nothing selected, nothing changes.
        tab.edit_selected(Command::AudioLater, &audio, &mut changes);
        assert!(changes.is_empty());
        tab.selected = Some(clip());
        tab.edit_selected(Command::AudioLater, &audio, &mut changes);
        tab.edit_selected(Command::AudioEarlier, &audio, &mut changes);
        tab.edit_selected(Command::AudioRemove, &audio, &mut changes);
        assert!(matches!(&changes[0], Change::Clip(c) if c.frame == 2));
        assert!(matches!(&changes[1], Change::Clip(c) if c.frame == 0));
        assert!(matches!(&changes[2], Change::RemoveClip(f) if f == "line.wav"));
        // Escape cancels a drag first, and deselects after.
        tab.drag = Some(Drag {
            item: clip(),
            from: 1,
            origin: 0.0,
            to: 9,
        });
        tab.edit_selected(Command::AudioDeselect, &audio, &mut changes);
        assert!(tab.drag.is_none());
        assert_eq!(tab.selected, Some(clip()));
        tab.edit_selected(Command::AudioDeselect, &audio, &mut changes);
        assert_eq!(tab.selected, None);
        assert_eq!(changes.len(), 3);
    }

    #[test]
    fn moving_a_sound_takes_alt_with_the_arrow() {
        let keymap = keymap::Keymap::default();
        let audio = |command: Command| command.group() == Group::Audio;
        let left = egui::Key::ArrowLeft;
        assert_eq!(
            keymap.find(keymap::Shortcut::key(left), audio),
            Some(Command::AudioPrevious)
        );
        assert_eq!(
            keymap.find(keymap::Shortcut::key(left).with_alt(), audio),
            Some(Command::AudioEarlier)
        );
        assert!(Command::AudioLater.repeats());
    }

    #[test]
    fn the_preview_takes_the_details_width_and_the_videos_shape() {
        // Wide video: as tall as its shape makes it.
        assert_eq!(
            preview_size(320.0, 16.0 / 9.0, 400.0),
            Vec2::new(320.0, 180.0)
        );
        // Upright video: kept to the share of the height it may take.
        assert_eq!(
            preview_size(320.0, 9.0 / 16.0, 300.0),
            Vec2::new(320.0, 300.0)
        );
        // A picture not read yet is taken as wide.
        assert_eq!(preview_size(320.0, f32::NAN, 400.0).y, 180.0);
    }

    #[test]
    fn lane_heights_are_saved_whole_and_in_range() {
        assert_eq!(lane_height_of(80.4), 80);
        assert_eq!(lane_height_of(1.0), *LANE_HEIGHTS.start());
        assert_eq!(lane_height_of(9000.0), *LANE_HEIGHTS.end());
    }

    #[test]
    fn ruler_labels_stay_apart() {
        assert_eq!(labeled_seconds(24, 12.0), 1);
        assert_eq!(labeled_seconds(12, 2.0), 2);
        assert_eq!(labeled_seconds(24, 0.1), 30);
        assert_eq!(numbered_frames(48.0), Some(1));
        assert_eq!(numbered_frames(12.0), Some(2));
        assert_eq!(numbered_frames(5.0), Some(5));
        assert_eq!(numbered_frames(2.0), None);
    }
}
