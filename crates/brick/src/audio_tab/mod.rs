//! The Audio tab: the active shot's audio files placed on a timeline, its
//! reference video, and the waveform of their mix, with playback to hear
//! them, a preview of the reference video at the playhead, and undo for
//! changes to them (W8, AU1-AU7, AU12-AU14), and the mouths its dialogue is
//! spoken with (AU18).

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, Vec2};

use crate::animation::{BAR_MARGIN, Beside, Sidebar, TRANSPORT_HEIGHT, transport_frame};
use crate::cinematography::fit;
use crate::controls::{BUTTON_HEIGHT, Icon, ToolButton};
use crate::direct::{details_panel, dim, format_duration, no_take, panel_frame};
use crate::empty;
use crate::file_dialog;
use crate::keymap::{self, Command, Group};
use crate::lane_timeline::{
    self, LaneDrag, LaneTimeline, MARKS_HEIGHT, RULER_HEIGHT, TransportButton, history_buttons,
    lane_height_of, transport_buttons,
};
use crate::media::Media;
use crate::nudge::{self, Nudged};
use crate::theme;
use brick_audio::{self as audio, Peaks};
use brick_media::{Cue, Slot, SoundKey};
use brick_project::{
    Clip, DEFAULT_VOLUME, MAX_VOLUME, Project, Reference, ShotAudio, ShotId, ShotKey, TrashedAudio,
};

mod adding;
mod details;
mod lanes;
mod mouths;

use adding::*;
pub(crate) use details::preview_size;
use details::*;
use lanes::*;
use mouths::*;

/// The heights a lane, the reference video's or an audio file's, can
/// take, room for its header's name and buttons at the least (AU17).
pub const LANE_HEIGHTS: std::ops::RangeInclusive<u16> = 56..=200;

const LANE_GAP: f32 = 6.0;

/// Width of the column at the left of the timeline, with each lane's name,
/// mute and solo, pinned as the lanes scroll across.
const HEADER_WIDTH: f32 = 176.0;

/// The widths the details at the right can take (AU17).
pub const DETAILS_WIDTHS: std::ops::RangeInclusive<u16> = 300..=720;

/// The Audio tab's layout, saved with the application settings (P11,
/// AU17).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Remembered {
    /// The width of the details, within [`DETAILS_WIDTHS`].
    pub details_width: u16,
    /// The height of the lanes, within [`LANE_HEIGHTS`].
    pub lane_height: u16,
    /// What the panel beside the details shows: the X-sheet (AT48) or
    /// the notes (DT16).
    pub side: Sidebar,
}

impl Default for Remembered {
    fn default() -> Self {
        Self {
            details_width: 340,
            lane_height: 58,
            side: Sidebar::None,
        }
    }
}

/// How long the output stays open after a frame is heard while scrubbing,
/// so the next one is heard at once (AU13).
const SCRUB_HOLD: Duration = Duration::from_millis(1500);

#[derive(Debug, Clone, PartialEq, Eq)]
enum Item {
    Reference,
    Clip(String),
}

/// One change to a shot's audio, kept so it can be undone (AU14).
struct Edit {
    before: ShotAudio,
    after: ShotAudio,
    /// Files moved to the trash by the last time this change was done or
    /// undone, brought back when it is undone or redone.
    trashed: Vec<TrashedAudio>,
}

/// A shot's audio at one time (AU14).
#[derive(Clone, PartialEq)]
struct Known {
    audio: ShotAudio,
    /// Which file the reference video's name is of, as a video may replace
    /// one of the same name.
    reference: u64,
}

impl Known {
    fn of(shot: &brick_project::Shot) -> Self {
        let audio = shot.audio().clone();
        let reference = audio
            .reference
            .as_ref()
            .map_or(0, |reference| shot.media_version(&reference.file));
        Self { audio, reference }
    }
}

/// The undo and redo history of the shot's audio (AU14).
#[derive(Default)]
struct History {
    undo: Vec<Edit>,
    redo: Vec<Edit>,
    /// The sound moved, and the frame it was left on.
    nudged: Nudged<(Item, i32)>,
}

impl History {
    fn record(&mut self, edit: Edit) {
        self.undo.push(edit);
        self.redo.clear();
        self.nudged.end();
    }

    /// Records moving what was at `from` to `to` a step at a time, as one
    /// change with the last when it goes on with it.
    fn nudge(&mut self, edit: Edit, from: &(Item, i32), to: (Item, i32)) {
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

/// What the tab changes in the project, carried out after drawing.
enum Change {
    Clip(Clip),
    Reference(Reference),
    RemoveClip(String),
    RemoveReference,
    /// Moves a sound's lane to be the one at a place (AU3).
    MoveLane(Item, usize),
    /// Something about the characters and their mouths (AU18).
    Character(CharacterChange),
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
    /// The last frame a mouth is marked on (AU18).
    mouths: usize,
}

impl Span {
    /// The frames the timeline has to show.
    fn frames(self) -> usize {
        self.end.max(self.take).max(self.planned).max(self.mouths)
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
    /// The playhead, playback, and how the timeline is zoomed and scrolled
    /// (AU3, AU12, AU13).
    timeline: LaneTimeline,
    /// The frame last heard while scrubbing, and when (AU13).
    scrub: Option<(usize, Instant)>,
    /// Whether each frame the playhead is stepped or dragged to is heard,
    /// as picked in Settings (F30).
    scrub_audio: bool,
    /// Whether playback paused while the playhead is held, to go on from
    /// where it is let go (AU13).
    resume: bool,
    selected: Option<Item>,
    drag: Option<Drag>,
    /// The mouth being dragged to another frame (AU18).
    mouth_drag: Option<MouthDrag>,
    /// The sound whose lane is dragged among the others (AU3).
    lane_drag: Option<LaneDrag<Item>>,
    /// The character whose band is dragged among the others, by id (AU18).
    band_drag: Option<LaneDrag<u32>>,
    /// The character picked, whose mouths are marked, by id (AU18).
    speaker: Option<u32>,
    /// A character was just added, so their name takes the keyboard.
    name_new: bool,
    commands: Vec<Command>,
    /// Whether what changes this frame is the selected sound moved a step at
    /// a time (AU16).
    nudging: bool,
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
    known: Option<Known>,
    /// The system's dialog for choosing files to add to a shot, while it is
    /// open.
    picking: Option<Picking>,
}

impl Default for AudioTab {
    fn default() -> Self {
        Self {
            shot: None,
            timeline: LaneTimeline::new(HEADER_WIDTH),
            scrub: None,
            scrub_audio: true,
            resume: false,
            selected: None,
            drag: None,
            mouth_drag: None,
            lane_drag: None,
            band_drag: None,
            speaker: None,
            name_new: false,
            commands: Vec::new(),
            nudging: false,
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

/// How many frames at `fps` a sound of `frames` at the mixing rate covers,
/// a part of a frame counting as one.
fn frames_of(frames: u64, fps: u32) -> usize {
    let per_frame = audio::frames_at_rate(1, fps).max(1) as u64;
    frames.div_ceil(per_frame) as usize
}

impl AudioTab {
    /// Reads the tab's keyboard shortcuts, as the Animation tab does (K1,
    /// AU12, AU13). Stepping repeats while its key is held.
    pub fn read_keys(&mut self, ctx: &egui::Context) {
        if ctx.text_edit_focused() || egui::Popup::is_any_open(ctx) {
            return;
        }
        let keymap = keymap::current(ctx);
        self.commands
            .extend(ctx.input_mut(|input| keymap.pressed(input, Group::Audio)));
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
        self.timeline.playing = None;
        self.scrub = None;
        self.resume = false;
        self.commands.clear();
        self.drag = None;
        self.mouth_drag = None;
        self.lane_drag = None;
        self.band_drag = None;
    }

    /// Saves the settings still being typed, as when another tab or shot is
    /// shown, or the project is closed or copied, before typing them ends
    /// (AU6).
    pub fn commit(&mut self, project: &mut Project, errors: &mut Vec<String>) {
        let Some(held) = self.held.take() else {
            return;
        };
        let Some(id) = self.shot.and_then(|key| project.find_shot(key)) else {
            return;
        };
        let Some(now) = project.shot(id).map(Known::of) else {
            return;
        };
        let same_video = self
            .known
            .as_ref()
            .is_none_or(|k| k.reference == now.reference);
        let before = now.audio;
        let result = match held {
            Selection::Clip(clip) if before.clip(&clip.file).is_some() => {
                project.set_audio_clip(id, clip)
            }
            Selection::Reference(edited)
                if same_video
                    && (before.reference.as_ref()).is_some_and(|r| r.file == edited.file) =>
            {
                project.set_reference_settings(id, edited)
            }
            Selection::Character(character, name) => {
                let mut characters = before.characters.clone();
                CharacterChange::Rename { character, name }.apply(&mut characters);
                project.set_characters(id, characters)
            }
            // Its sound was removed meanwhile.
            _ => return,
        };
        if let Err(e) = result {
            errors.push(t!("error-save-audio", error = e.to_string()));
        }
        self.record(project, id, before, Vec::new(), None);
    }

    /// Adds what the tab changed in the shot's audio since `before` to the
    /// history (AU14), as moving a sound from one frame to another where it
    /// was `nudged` (AU16).
    fn record(
        &mut self,
        project: &Project,
        id: ShotId,
        before: ShotAudio,
        trashed: Vec<TrashedAudio>,
        nudged: Option<((Item, i32), (Item, i32))>,
    ) {
        let Some(after) = project.shot(id).map(Known::of) else {
            return;
        };
        if after.audio != before {
            let edit = Edit {
                before,
                after: after.audio.clone(),
                trashed,
            };
            match nudged {
                Some((from, to)) => self.history.nudge(edit, &from, to),
                None => self.history.record(edit),
            }
            self.known = Some(after);
        }
    }

    /// What of the shot's audio plays, if anything: playback, or the frame
    /// last stepped or scrubbed to (AU12, AU13).
    pub fn cue(&self) -> Option<Cue> {
        if let Some((from, started)) = self.timeline.playing {
            return Some(Cue {
                from,
                frames: self.timeline.play_frames,
                looping: false,
                started: started.into(),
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
            started: (at + SCRUB_HOLD).into(),
        })
    }

    /// Draws the tab, with `xsheet` beside its details while it is shown
    /// (AT48).
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        project: &mut Project,
        media: &mut Media,
        xsheet: &mut Beside<'_>,
        errors: &mut Vec<String>,
        remembered: &mut Remembered,
    ) {
        let active = project
            .active()
            .map(brick_project::TakeId::shot_id)
            .and_then(|id| Some((id, project.shot(id)?.key())));
        let tab = ui.max_rect();
        let dropped = dropped_files(ui);
        let Some((id, key)) = active else {
            self.shot = None;
            self.stop();
            if !dropped.is_empty() {
                errors.push(t!("audio-no-take"));
            }
            no_take(ui, t!("audio-no-take"));
            return;
        };
        if self.shot != Some(key) {
            self.commit(project, errors);
            *self = Self {
                shot: Some(key),
                timeline: self.timeline.fresh(),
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
            remembered.lane_height = lane_height_of(height, LANE_HEIGHTS);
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
            Command::AudioXSheet => {
                remembered.side.toggle(Sidebar::XSheet);
                false
            }
            Command::AudioNotes => {
                remembered.side.toggle(Sidebar::Notes);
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
            mouths: audio.last_mouth(),
        };
        let mut changes = Vec::new();
        for (command, by) in nudge::steps(commands, Command::AudioEarlier, Command::AudioLater) {
            if by != 0 {
                self.move_selected(by, &audio, &mut changes);
                continue;
            }
            self.run(command, span);
            match command {
                Command::AudioMouth(mouth) if !audio.is_empty() => {
                    changes.push(Change::Character(CharacterChange::Mark {
                        character: self.speaker(&audio),
                        frame: self.playhead_frame(),
                        mouth,
                    }));
                }
                Command::AudioPreviousCharacter => self.step_speaker(&audio, false),
                Command::AudioNextCharacter => self.step_speaker(&audio, true),
                Command::AudioLaneAbove => self.select_beside(&lanes, false),
                Command::AudioLaneBelow => self.select_beside(&lanes, true),
                _ => {}
            }
            self.edit_selected(command, &audio, &mut changes);
        }
        // Playback held by the playhead goes on once it is let go (AU13).
        if self.resume && !ui.input(|i| i.pointer.any_down()) {
            self.resume = false;
            self.play_from(self.timeline.playhead, span.end);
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
        // The X-sheet at the right of the details, above the transport bar
        // as on the Animation tab, its frame numbers moving the playhead
        // (AT48).
        let playhead = self.timeline.playhead;
        let shown = &mut remembered.side;
        if let Some(row) = xsheet.show(ui, "audio_xsheet", project, playhead, shown, errors) {
            self.timeline.playing = None;
            self.resume = false;
            self.hear(row);
            self.timeline.reveal = true;
        }
        // The details are as wide as their left edge is dragged, saved once
        // let go (AU17).
        let width = &mut remembered.details_width;
        details_panel(ui, "audio_details", width, DETAILS_WIDTHS, |ui| {
            self.details(ui, media, &audio, fps, &mut changes);
        });
        egui::CentralPanel::no_frame()
            .frame(panel_frame())
            .show(ui, |ui| {
                if audio.is_empty() && media.importing(key) == 0 {
                    let (message, detail) = (t!("audio-empty"), t!("audio-empty-detail"));
                    empty::show(ui, "audio", message, detail, |ui| {
                        if ui
                            .button(t!("audio-add"))
                            .on_hover_text(t!("audio-add-hint"))
                            .clicked()
                        {
                            self.pick_sounds(ui.ctx(), key);
                        }
                    });
                } else {
                    self.lanes(ui, &lanes, media, &audio, fps, span, &mut changes);
                }
            });
        drop_overlay(ui, tab, self.timeline.playhead);
        // Held settings are saved once the slider or field is let go, or
        // typing in it ends, as one change (AU6, AU14).
        let letting_go = !ui.input(|i| i.pointer.any_down()) && !ui.ctx().text_edit_focused();
        if letting_go && let Some(held) = self.held.take() {
            changes.insert(0, held.into());
        }
        let nudged = match (std::mem::take(&mut self.nudging), changes.as_slice()) {
            (true, [Change::Clip(to)]) => saved.clip(&to.file).map(|from| {
                let item = || Item::Clip(to.file.clone());
                ((item(), from.frame), (item(), to.frame))
            }),
            (true, [Change::Reference(to)]) => (saved.reference.as_ref())
                .map(|from| ((Item::Reference, from.frame), (Item::Reference, to.frame))),
            _ => None,
        };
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
                Change::MoveLane(item, to) => {
                    let file = match &item {
                        Item::Reference => None,
                        Item::Clip(file) => Some(file.as_str()),
                    };
                    project.move_audio_lane(id, file, to)
                }
                Change::Character(change) => {
                    // From the characters as the change before left them.
                    let mut characters = (project.shot(id))
                        .map(|shot| shot.audio().characters.clone())
                        .unwrap_or_default();
                    let naming = matches!(change, CharacterChange::Add);
                    if let Some(added) = change.apply(&mut characters) {
                        self.speaker = Some(added);
                        self.name_new = naming;
                    }
                    project.set_characters(id, characters)
                }
            };
            if let Err(e) = result {
                errors.push(t!("error-save-audio", error = e.to_string()));
            }
        }
        self.record(project, id, saved, trashed, nudged);
    }

    /// Holds settings until they are let go. Any held for something else are
    /// saved now, as when a slider is pressed straight from a field.
    fn hold(&mut self, settings: Selection, changes: &mut Vec<Change>) {
        if let Some(before) = self.held.take()
            && !before.is_of(&settings)
        {
            changes.push(before.into());
        }
        self.held = Some(settings);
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
            Some(Selection::Character(character, name)) => audio
                .characters
                .iter_mut()
                .find(|c| c.id == character)
                .map(|slot| {
                    slot.name.clone_from(&name);
                    Selection::Character(character, name)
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
        let Some(current) = project.shot(id).map(Known::of) else {
            return;
        };
        let Some(known) = self.known.replace(current.clone()) else {
            return;
        };
        if known == current {
            return;
        }
        // Settings typed for a reference video replaced since are not the
        // new one's, though it may have the same name (AU6).
        if known.reference != current.reference {
            self.held
                .take_if(|held| matches!(held, Selection::Reference(_)));
        }
        let clips_kept = known
            .audio
            .clips
            .iter()
            .all(|clip| current.audio.clip(&clip.file).is_some());
        let reference_kept = known.audio.reference.as_ref().is_none_or(|reference| {
            known.reference == current.reference
                && (current.audio.reference.as_ref()).is_some_and(|r| r.file == reference.file)
        });
        if clips_kept && reference_kept {
            self.history.record(Edit {
                before: known.audio,
                after: current.audio,
                trashed: Vec::new(),
            });
        } else {
            self.history = History::default();
        }
    }

    fn undo(&mut self, project: &mut Project, id: ShotId, errors: &mut Vec<String>) {
        self.history.nudged.end();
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
        self.history.nudged.end();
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
        if project.shot(id).map(brick_project::Shot::audio) != Some(&from) {
            self.history = History::default();
            return Err(t!("error-audio-history-out-of-date"));
        }
        self.drag = None;
        self.mouth_drag = None;
        self.lane_drag = None;
        self.band_drag = None;
        self.held = None;
        edit.trashed = project
            .restore_audio(id, to.clone(), &mut edit.trashed)
            .map_err(|e| e.to_string())?;
        if let Some((character, frame)) = changed_character(&from.characters, &to.characters) {
            // Show whose mouths changed, and where (AU18).
            self.speaker = Some(character);
            if let Some(frame) = frame
                && self.timeline.playing.is_none()
            {
                self.timeline.playhead = frame as usize - 1;
                self.timeline.reveal = true;
            }
        } else if from.characters == to.characters {
            // Select what changed, when it is still there. Characters in
            // another order leave the sound selected.
            self.selected = changed(&from, &to).or_else(|| moved_lane(&from, &to));
        }
        self.known = project.shot(id).map(Known::of);
        Ok(())
    }

    /// Runs a command from a shortcut or the transport buttons (AU12,
    /// AU13).
    fn run(&mut self, command: Command, span: Span) {
        let to = match command {
            Command::PlayAudio => return self.play_stop(span.end),
            // Going to the first frame keeps playing from there.
            Command::AudioFirst if self.timeline.playing.is_some() => {
                return self.play_from(0, span.end);
            }
            Command::AudioFirst => 0,
            Command::AudioPrevious => self.timeline.playhead.saturating_sub(1),
            Command::AudioNext => (self.timeline.playhead + 1)
                .min(span.frames().saturating_sub(1).max(self.timeline.playhead)),
            Command::AudioLast => span.end.saturating_sub(1),
            _ => return,
        };
        self.timeline.playing = None;
        self.resume = false;
        self.hear(to);
        self.timeline.reveal = true;
    }

    /// Selects the sound of the lane above or below, as clicking its header
    /// does, unless one is being dragged (AU16).
    fn select_beside(&mut self, lanes: &[Lane], below: bool) {
        if self.drag.is_some() || self.lane_drag.is_some() {
            return;
        }
        let items = lanes.iter().map(|(item, _, _)| item);
        if let Some(item) =
            lane_timeline::lane_beside(items, self.selected.as_ref().as_ref(), below)
        {
            self.selected = Some(item.clone());
        }
        self.timeline.reveal_lane = true;
    }

    /// Runs a shortcut on the selected sound: removing it, moving it a
    /// frame earlier or later, or deselecting it, which first cancels a
    /// drag in progress (AU16).
    fn edit_selected(&mut self, command: Command, audio: &ShotAudio, changes: &mut Vec<Change>) {
        if command == Command::AudioDeselect {
            if self.drag.take().is_none()
                && self.mouth_drag.take().is_none()
                && self.lane_drag.take().is_none()
                && self.band_drag.take().is_none()
            {
                self.selected = None;
            }
            return;
        }
        match (&self.selected, command) {
            (_, Command::AudioEarlier) => self.move_selected(-1, audio, changes),
            (_, Command::AudioLater) => self.move_selected(1, audio, changes),
            (Some(Item::Clip(file)), Command::AudioRemove) if audio.clip(file).is_some() => {
                changes.push(Change::RemoveClip(file.clone()));
            }
            (Some(Item::Reference), Command::AudioRemove) if audio.reference.is_some() => {
                changes.push(Change::RemoveReference);
            }
            _ => {}
        }
    }

    /// Moves the selected sound `by` frames later, or earlier (AU16).
    fn move_selected(&mut self, by: i64, audio: &ShotAudio, changes: &mut Vec<Change>) {
        if self.drag.is_some() {
            return;
        }
        let moved = |frame: i32| {
            let to = i64::from(frame) + by;
            i32::try_from(to)
                .unwrap_or(frame)
                .clamp(*FRAME_RANGE.start(), *FRAME_RANGE.end())
        };
        self.nudging = true;
        match &self.selected {
            Some(Item::Clip(file)) => {
                if let Some(clip) = audio.clip(file).cloned() {
                    changes.push(Change::Clip(Clip {
                        frame: moved(clip.frame),
                        ..clip
                    }));
                }
            }
            Some(Item::Reference) => {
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
    /// Playback held by the playhead stops too (AU13).
    fn play_stop(&mut self, end: usize) {
        if std::mem::take(&mut self.resume) {
            self.timeline.playing = None;
            return;
        }
        let was_playing = self.timeline.playing.is_some();
        self.timeline.play_stop(end);
        if !was_playing && self.timeline.playing.is_some() {
            self.scrub = None;
        }
    }

    /// Plays from timeline position `from` to `end`, if there is anything
    /// to play there.
    fn play_from(&mut self, from: usize, end: usize) {
        if self.timeline.play_from(from, end) {
            self.scrub = None;
        }
    }

    /// Moves the playhead to `index` and plays its frame's sound, unless
    /// that is turned off in Settings (AU13, F30).
    fn hear(&mut self, index: usize) {
        self.timeline.playhead = index;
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
        self.timeline.advance(ctx, fps);
    }

    /// Asks for audio files to add to the shot with `key` on the frame of
    /// the playhead, unless files are being picked already (AU2).
    fn pick_sounds(&mut self, ctx: &egui::Context, key: ShotKey) {
        if self.picking.is_some() {
            return;
        }
        let picker = rfd::AsyncFileDialog::new()
            .set_title(t!("audio-add-title"))
            .add_filter(t!("audio-files"), &AUDIO_EXTENSIONS);
        self.picking = Some(Picking::Sounds {
            shot: key,
            frame: i32::try_from(self.timeline.playhead + 1).unwrap_or(1),
            dialog: file_dialog::pick_files(ctx, picker),
        });
    }

    /// Adding audio and the reference video, and the zoom (AU2, AU4, AU13).
    fn toolbar(
        &mut self,
        ui: &mut egui::Ui,
        media: &Media,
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
            {
                self.pick_sounds(ui.ctx(), key);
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
                    .set_title(t!("reference-window-title"))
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

            self.timeline.zoom_controls(ui, span.frames());
        });
    }

    /// The bar under the timeline, laid out as the Animation tab's
    /// transport bar (AT14): the playhead's position as a timecode and as a
    /// frame of the audio, the transport controls with the play button in
    /// the center of the window, and undo and redo (AU12, AU13, AU14).
    fn transport_bar(&mut self, ui: &mut egui::Ui, fps: u32, span: Span) {
        let playhead = self.timeline.playhead;
        lane_timeline::transport_bar(
            ui,
            self,
            "audio_transport_layout",
            fps,
            playhead,
            Some(span.end).filter(|&end| end > 0),
            ui.ctx().content_rect().center().x,
            |tab, ui| {
                let undo = (Command::AudioUndo, !tab.history.undo.is_empty());
                let redo = (Command::AudioRedo, !tab.history.redo.is_empty());
                tab.commands.extend(history_buttons(ui, undo, redo));
            },
            |tab, ui| tab.transport(ui, span),
        );
    }

    /// The buttons going to the first frame, a frame back, playing, a frame
    /// on, and to the end, as on the Animation tab (AU12, AU13). Returns
    /// where the play button's center is.
    fn transport(&mut self, ui: &mut egui::Ui, span: Span) -> f32 {
        let playing = self.timeline.playing.is_some() || self.resume;
        let moves = span.frames() > 0 || self.timeline.playhead > 0;
        let buttons: [TransportButton; 5] = [
            (
                Icon::First,
                t!("first-frame"),
                t!("first-frame-hint"),
                Command::AudioFirst,
                moves,
            ),
            (
                Icon::Previous,
                t!("previous-frame"),
                t!("audio-previous-hint"),
                Command::AudioPrevious,
                moves,
            ),
            if playing {
                (
                    Icon::Stop,
                    t!("audio-stop"),
                    t!("audio-stop-hint"),
                    Command::PlayAudio,
                    true,
                )
            } else {
                (
                    Icon::Play,
                    t!("play"),
                    t!("audio-play-hint"),
                    Command::PlayAudio,
                    span.end > 0,
                )
            },
            (
                Icon::Next,
                t!("next-frame"),
                t!("audio-next-hint"),
                Command::AudioNext,
                moves,
            ),
            (
                Icon::Last,
                t!("shortcut-audio-last"),
                t!("audio-last-hint"),
                Command::AudioLast,
                span.end > 0,
            ),
        ];
        let (play_center, clicked) = transport_buttons(ui, buttons, Command::PlayAudio);
        if let Some(command) = clicked {
            self.run(command, span);
        }
        play_center
    }
}

/// What is selected, as the shot has it now.
#[derive(Debug, Clone, PartialEq)]
enum Selection {
    Clip(Clip),
    Reference(Reference),
    /// A character, by id, and the name typed for them (AU18).
    Character(u32, String),
}

impl Selection {
    /// Whether both are settings of the same thing.
    fn is_of(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Clip(a), Self::Clip(b)) => a.file == b.file,
            (Self::Reference(_), Self::Reference(_)) => true,
            (Self::Character(a, _), Self::Character(b, _)) => a == b,
            _ => false,
        }
    }
}

impl From<Selection> for Change {
    fn from(settings: Selection) -> Self {
        match settings {
            Selection::Clip(clip) => Change::Clip(clip),
            Selection::Reference(reference) => Change::Reference(reference),
            Selection::Character(character, name) => {
                Change::Character(CharacterChange::Rename { character, name })
            }
        }
    }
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

/// The sound a change from `from` to `to` changed, if `to` still has it:
/// the reference video, or else the first audio file changed.
fn changed(from: &ShotAudio, to: &ShotAudio) -> Option<Item> {
    // Which lane it is on changes with the others' too.
    let settings = |audio: &ShotAudio| {
        let reference = audio.reference.clone();
        reference.map(|r| Reference { lane: 0, ..r })
    };
    if to.reference.is_some() && settings(to) != settings(from) {
        return Some(Item::Reference);
    }
    to.clips
        .iter()
        .find(|clip| from.clip(&clip.file) != Some(clip))
        .map(|clip| Item::Clip(clip.file.clone()))
}

/// The sound whose lane a change from `from` to `to` moved among the others,
/// if that is what it did (AU3).
fn moved_lane(from: &ShotAudio, to: &ShotAudio) -> Option<Item> {
    let (from, to) = (from.lanes(), to.lanes());
    if from == to {
        return None;
    }
    let moved = to.iter().find(|lane| {
        let others = |all: &[Option<&str>]| -> Vec<Option<String>> {
            (all.iter().filter(|other| other != lane))
                .map(|other| other.map(str::to_owned))
                .collect()
        };
        from.contains(lane) && others(&from) == others(&to)
    })?;
    Some(moved.map_or(Item::Reference, |file| Item::Clip(file.to_owned())))
}

/// The lanes of the shot's sounds, the reference video's among the audio
/// files' where it was put.
fn lanes_of(audio: &ShotAudio, media: &Media, fps: u32) -> Vec<Lane> {
    let mut lanes = Vec::new();
    for clip in &audio.clips {
        let len = media
            .sound(&SoundKey::Clip(clip.file.clone()))
            .and_then(Slot::ready)
            .map(|s| frames_of(s.frames() as u64, fps));
        lanes.push((Item::Clip(clip.file.clone()), clip.frame, len));
    }
    if let Some(reference) = &audio.reference {
        let len = match media.video() {
            Some((Slot::Ready(video), _)) => Some(video.len()),
            _ => media
                .sound(&SoundKey::Reference(reference.file.clone()))
                .and_then(Slot::ready)
                .filter(|s| s.frames() > 0)
                .map(|s| frames_of(s.frames() as u64, fps)),
        };
        let place = reference.lane.min(lanes.len());
        lanes.insert(place, (Item::Reference, reference.frame, len));
    }
    lanes
}

#[cfg(test)]
mod tests;
