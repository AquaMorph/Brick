//! The Audio tab: the active shot's audio files placed on a timeline, its
//! reference video, and the waveform of their mix, with playback to hear
//! them and a preview of the reference video at the playhead (W8,
//! AU1-AU7, AU12).

use std::time::Instant;

use eframe::egui::{
    self, Align, Align2, Color32, FontId, Layout, Pos2, Rect, RichText, Sense, Stroke, Vec2,
};

use crate::animation::{timecode, until_next};
use crate::audio::{self, Peaks};
use crate::cinematography::fit;
use crate::controls::{BUTTON_HEIGHT, Icon, ToolButton};
use crate::direct::{dim, format_duration, panel_frame};
use crate::keymap::{self, Command};
use crate::media::{Cue, ShotMedia, Slot, SoundKey};
use crate::project::{
    Clip, DEFAULT_VOLUME, MAX_VOLUME, Project, Reference, ShotAudio, ShotId, ShotKey,
};
use crate::theme;

/// Height of the ruler over the lanes.
const RULER_HEIGHT: f32 = 22.0;

/// Height of a lane: the reference video, an audio file, or the mix.
const LANE_HEIGHT: f32 = 58.0;

/// Space between lanes.
const LANE_GAP: f32 = 6.0;

/// The points a frame can take on the timeline, and the default.
const ZOOMS: std::ops::RangeInclusive<f32> = 2.0..=48.0;
const DEFAULT_ZOOM: f32 = 12.0;

/// Width of the details at the right.
const DETAILS_WIDTH: f32 = 340.0;

/// Height of the reference video's preview in the details.
const PREVIEW_HEIGHT: f32 = 190.0;

/// The frames before and after a sound a frame field offers.
const FRAME_RANGE: std::ops::RangeInclusive<i32> = -99_999..=99_999;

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

/// What the tab changes in the project, carried out after drawing.
enum Change {
    Clip(Clip),
    Reference(Reference),
    RemoveClip(String),
    RemoveReference,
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
    selected: Option<Item>,
    /// Points a frame takes on the timeline.
    zoom: f32,
    drag: Option<Drag>,
    commands: Vec<Command>,
}

impl Default for AudioTab {
    fn default() -> Self {
        Self {
            shot: None,
            playhead: 0,
            playing: None,
            play_frames: 0,
            selected: None,
            zoom: DEFAULT_ZOOM,
            drag: None,
            commands: Vec::new(),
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
    /// AU12).
    pub fn read_keys(&mut self, ctx: &egui::Context) {
        if ctx.text_edit_focused() || egui::Popup::is_any_open(ctx) {
            return;
        }
        let keymap = keymap::current(ctx);
        let found = ctx
            .input_mut(|input| keymap.consume(input, |command, _| command == Command::PlayAudio));
        self.commands.extend(
            found
                .into_iter()
                .filter(|(_, repeat)| !repeat)
                .map(|(c, _)| c),
        );
    }

    /// Stops playback, for example when another tab is shown.
    pub fn stop(&mut self) {
        self.playing = None;
        self.commands.clear();
        self.drag = None;
    }

    /// What of the shot's audio plays, if anything (AU12).
    pub fn cue(&self) -> Option<Cue> {
        let (from, started) = self.playing?;
        Some(Cue {
            from,
            frames: self.play_frames,
            looping: false,
            started,
        })
    }

    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        project: &mut Project,
        media: &mut ShotMedia,
        errors: &mut Vec<String>,
    ) {
        let active = project
            .active()
            .map(|take| take.shot_id())
            .and_then(|id| Some((id, project.shot(id)?.key())));
        let Some((id, key)) = active else {
            self.shot = None;
            self.stop();
            ui.centered_and_justified(|ui| {
                ui.label(dim(t!("audio-no-take")).size(16.0));
            });
            return;
        };
        if self.shot != Some(key) {
            *self = Self {
                shot: Some(key),
                zoom: self.zoom,
                ..Self::default()
            };
        }
        let fps = project.frame_rate().fps();
        let audio = project
            .shot(id)
            .map(|s| s.audio().clone())
            .unwrap_or_default();
        let end = frames_of(media.mix().end(), fps);
        for command in std::mem::take(&mut self.commands) {
            if command == Command::PlayAudio {
                self.play_stop(end);
            }
        }
        self.advance(ui.ctx(), fps);

        let mut changes = Vec::new();
        egui::Panel::top("audio_toolbar")
            .frame(
                egui::Frame::new()
                    .fill(theme::background())
                    .inner_margin(egui::Margin::symmetric(14, 10)),
            )
            .show(ui, |ui| {
                self.toolbar(ui, project, media, key, &audio, fps, end)
            });
        egui::Panel::right("audio_details")
            .resizable(false)
            .exact_size(DETAILS_WIDTH)
            .frame(panel_frame())
            .show(ui, |ui| self.details(ui, media, &audio, fps, &mut changes));
        egui::CentralPanel::no_frame()
            .frame(panel_frame())
            .show(ui, |ui| {
                if audio.is_empty() && media.importing(key) == 0 {
                    ui.centered_and_justified(|ui| {
                        ui.label(dim(t!("audio-empty")).size(16.0));
                    });
                } else {
                    self.lanes(ui, project, id, media, &audio, fps, &mut changes);
                }
            });
        for change in changes {
            let result = match change {
                Change::Clip(clip) => project.set_audio_clip(id, clip),
                Change::Reference(reference) => project.set_reference_settings(id, reference),
                Change::RemoveClip(file) => {
                    self.selected = None;
                    project.remove_audio_clip(id, &file)
                }
                Change::RemoveReference => {
                    self.selected = None;
                    project.remove_reference(id)
                }
            };
            if let Err(e) = result {
                errors.push(t!("error-save-audio", error = e.to_string()));
            }
        }
    }

    /// Plays from the playhead to the end of the shot's audio, or stops.
    fn play_stop(&mut self, end: usize) {
        if self.playing.is_some() {
            self.playing = None;
        } else if self.playhead < end {
            self.play_frames = end - self.playhead;
            self.playing = Some((self.playhead, Instant::now()));
        }
    }

    /// Moves the playhead with playback, by the clock, and stops at the end.
    fn advance(&mut self, ctx: &egui::Context, fps: u32) {
        let Some((from, started)) = self.playing else {
            return;
        };
        let elapsed = started.elapsed();
        let played = (elapsed.as_secs_f64() * f64::from(fps)).floor() as usize;
        if played >= self.play_frames {
            self.playing = None;
            return;
        }
        self.playhead = from + played;
        ctx.request_repaint_after(until_next(elapsed, fps));
    }

    /// Adding audio and the reference video, playback, the playhead's
    /// position, and the zoom (AU2, AU4, AU12).
    #[allow(clippy::too_many_arguments)]
    fn toolbar(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        media: &mut ShotMedia,
        key: ShotKey,
        audio: &ShotAudio,
        fps: u32,
        end: usize,
    ) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if ui
                .add(ToolButton::icon_text(Icon::Speaker, t!("audio-add")))
                .on_hover_text(t!("audio-add-hint"))
                .clicked()
            {
                let picked = rfd::FileDialog::new()
                    .set_title(t!("audio-add-title"))
                    .add_filter(t!("audio-files"), &AUDIO_EXTENSIONS)
                    .pick_files();
                if let Some(paths) = picked {
                    let frame = i32::try_from(self.playhead + 1).unwrap_or(1);
                    media.import_audio(project, key, paths, frame);
                }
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
            {
                let picked = rfd::FileDialog::new()
                    .set_title(t!("audio-reference-title"))
                    .add_filter(t!("audio-videos"), &VIDEO_EXTENSIONS)
                    .pick_file();
                if let Some(path) = picked {
                    media.import_video(project, key, path);
                    self.selected = Some(Item::Reference);
                }
            }
            let importing = media.importing(key);
            if importing > 0 {
                ui.add_space(8.0);
                ui.spinner();
                ui.label(dim(t!("audio-importing", count = importing)));
            }

            ui.add_space(20.0);
            let playing = self.playing.is_some();
            let (icon, name) = if playing {
                (Icon::Stop, t!("audio-stop"))
            } else {
                (Icon::Play, t!("audio-play"))
            };
            let hint = keymap::hint(ui.ctx(), Command::PlayAudio, t!("audio-play-hint"));
            let play = ToolButton::icon(icon, name).min_width(40.0);
            if ui
                .add_enabled(playing || self.playhead < end, play)
                .on_hover_text(hint)
                .clicked()
            {
                self.play_stop(end);
            }
            ui.add_space(8.0);
            ui.label(RichText::new(timecode(self.playhead, fps)).size(18.0));

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().slider_width = 140.0;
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
                ui.label(dim(t!("audio-zoom")));
            });
        });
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
            let (area, _) = ui.allocate_exact_size(
                Vec2::new(ui.available_width(), PREVIEW_HEIGHT),
                Sense::hover(),
            );
            let painter = ui.painter_at(area);
            painter.rect_filled(area, 0.0, theme::surface());
            let ctx = ui.ctx().clone();
            let status = match media.video() {
                None | Some((Slot::Loading, _)) => Some(t!("reference-reading")),
                Some((Slot::Failed(e), _)) => Some(e.clone()),
                Some((Slot::Ready(_), _)) => None,
            };
            match (status, media.picture(&ctx, self.playhead)) {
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
                    painter.text(
                        area.center(),
                        Align2::CENTER_CENTER,
                        text,
                        FontId::proportional(13.0),
                        theme::text_dim(),
                    );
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
                        volume_field(ui, &mut edited.volume, true);
                    });
                if edited != clip {
                    changes.push(Change::Clip(edited));
                }
                ui.add_space(12.0);
                if theme::destructive_button(
                    ui,
                    t!("audio-remove"),
                    Vec2::new(0.0, BUTTON_HEIGHT),
                    true,
                )
                .on_hover_text(t!("audio-remove-hint"))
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
                        ui.label(t!("audio-its-audio"));
                        let button = ToolButton::text(if edited.audio {
                            t!("audio-included")
                        } else {
                            t!("audio-left-out")
                        })
                        .toggle(edited.audio);
                        if ui
                            .add(button)
                            .on_hover_text(t!("audio-its-audio-hint"))
                            .clicked()
                        {
                            edited.audio = !edited.audio;
                        }
                        ui.end_row();
                        volume_field(ui, &mut edited.volume, edited.audio);
                    });
                match media.sound(&key) {
                    Some(Slot::Failed(e)) => {
                        ui.label(dim(t!("audio-reference-silent", error = e.clone())));
                    }
                    Some(Slot::Loading) => {
                        ui.label(dim(t!("audio-reading")));
                    }
                    _ => {}
                }
                if edited != reference {
                    changes.push(Change::Reference(edited));
                }
                ui.add_space(12.0);
                if theme::destructive_button(
                    ui,
                    t!("audio-remove-reference"),
                    Vec2::new(0.0, BUTTON_HEIGHT),
                    true,
                )
                .on_hover_text(t!("audio-remove-hint"))
                .clicked()
                {
                    changes.push(Change::RemoveReference);
                }
            }
        }
    }

    /// The ruler, a lane for the reference video and for each audio file,
    /// and the mix's waveform, with the playhead across them (AU3, AU7).
    #[allow(clippy::too_many_arguments)]
    fn lanes(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        id: ShotId,
        media: &ShotMedia,
        audio: &ShotAudio,
        fps: u32,
        changes: &mut Vec<Change>,
    ) {
        let take_frames = project
            .active()
            .and_then(|take| project.take(take))
            .map_or(0, |take| take.frames().len());
        let planned = project
            .shot(id)
            .map_or(0, |shot| shot.xsheet().length() as usize);
        // Each lane's sound, where it starts, and how long it runs.
        let mut lanes: Vec<(Item, i32, Option<usize>)> = Vec::new();
        if let Some(reference) = &audio.reference {
            let len = match media.video() {
                Some((Slot::Ready(video), _)) => Some(video.len()),
                _ => media
                    .sound(&SoundKey::Reference(reference.file.clone()))
                    .and_then(Slot::ready)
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
        let fps_frames = fps.max(1) as usize;
        let reach = lanes
            .iter()
            .map(|(_, frame, len)| (*frame - 1).max(0) as usize + len.unwrap_or(fps_frames))
            .chain([take_frames, planned, self.playhead + 1, 10 * fps_frames])
            .max()
            .unwrap_or(0)
            + 2 * fps_frames;
        let zoom = self.zoom;
        let lane_count = lanes.len() + 1;
        let height = RULER_HEIGHT + lane_count as f32 * (LANE_HEIGHT + LANE_GAP);
        let width = reach as f32 * zoom;

        theme::scroll_bars(ui);
        egui::ScrollArea::both()
            .auto_shrink([false, false])
            .scroll_source(egui::scroll_area::ScrollSource {
                drag: egui::scroll_area::DragScroll::Never,
                ..Default::default()
            })
            .show(ui, |ui| {
                let (area, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
                let x = |index: f64| area.left() + index as f32 * zoom;
                let ruler = Rect::from_min_size(area.min, Vec2::new(width, RULER_HEIGHT));
                self.ruler(ui, ruler, fps, reach, x(0.0));
                let mut top = ruler.bottom() + LANE_GAP;
                for (item, frame, len) in &lanes {
                    let lane = Rect::from_min_size(
                        Pos2::new(area.left(), top),
                        Vec2::new(width, LANE_HEIGHT),
                    );
                    self.sound_lane(
                        ui,
                        lane,
                        item,
                        *frame,
                        *len,
                        audio,
                        media,
                        fps,
                        x(0.0),
                        changes,
                    );
                    top += LANE_HEIGHT + LANE_GAP;
                }
                let lane =
                    Rect::from_min_size(Pos2::new(area.left(), top), Vec2::new(width, LANE_HEIGHT));
                mix_lane(ui, lane, media.waveform(), fps, zoom, x(0.0));

                // Where the take's frames end and the planned length, from
                // the X-sheet (AT23).
                let painter = ui.painter_at(area);
                let below = area.top() + RULER_HEIGHT..=area.bottom();
                for (frames, label) in [
                    (take_frames, t!("audio-take-end", count = take_frames)),
                    (planned, t!("audio-planned-end", count = planned)),
                ] {
                    if frames == 0 {
                        continue;
                    }
                    let at = x(frames as f64);
                    painter.vline(at, below.clone(), Stroke::new(1.0, theme::text_dim()));
                    painter.text(
                        Pos2::new(at + 4.0, area.bottom() - 4.0),
                        Align2::LEFT_BOTTOM,
                        label,
                        FontId::proportional(11.0),
                        theme::text_dim(),
                    );
                }
                // The playhead's frame.
                let head = Rect::from_x_y_ranges(
                    x(self.playhead as f64)..=x(self.playhead as f64 + 1.0),
                    area.y_range(),
                );
                painter.rect_filled(head, 0.0, theme::brick().gamma_multiply(0.18));
                painter.vline(
                    head.left(),
                    area.y_range(),
                    Stroke::new(1.5, theme::brick_hover()),
                );
                if self.playing.is_some() {
                    ui.scroll_to_rect(head, None);
                }
            });
    }

    /// The ruler: a tick on every frame where they are far enough apart,
    /// and each second labeled. Clicking or dragging on it moves the
    /// playhead.
    fn ruler(&mut self, ui: &mut egui::Ui, rect: Rect, fps: u32, reach: usize, left: f32) {
        let response = ui.interact(
            rect,
            egui::Id::unique("audio_ruler"),
            Sense::click_and_drag(),
        );
        if (response.clicked() || response.dragged())
            && let Some(pointer) = response.interact_pointer_pos()
        {
            self.playhead = ((pointer.x - left) / self.zoom).max(0.0).floor() as usize;
            self.playing = None;
        }
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, theme::surface());
        let clip = ui.clip_rect();
        let fps = fps.max(1) as usize;
        let first = ((clip.left() - left) / self.zoom).max(0.0) as usize;
        let last = (((clip.right() - left) / self.zoom).ceil() as usize + 1).min(reach);
        for frame in first..last {
            let at = left + frame as f32 * self.zoom;
            if frame % fps == 0 {
                painter.vline(at, rect.y_range(), Stroke::new(1.0, theme::text_dim()));
                painter.text(
                    Pos2::new(at + 3.0, rect.center().y),
                    Align2::LEFT_CENTER,
                    t!("anim-ruler-seconds", seconds = frame / fps),
                    FontId::proportional(10.5),
                    theme::text(),
                );
            } else if self.zoom >= 5.0 {
                painter.vline(
                    at,
                    (rect.bottom() - 5.0)..=rect.bottom(),
                    Stroke::new(1.0, theme::border()),
                );
            }
        }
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
            Item::Clip(file) => (
                Some(SoundKey::Clip(file.clone())),
                audio
                    .clip(file)
                    .map_or(1.0, |c| f32::from(c.volume) / 100.0),
                true,
            ),
        };
        let fill = if *item == Item::Reference {
            theme::surface()
        } else {
            theme::border()
        };
        painter.rect_filled(bar, 3.0, fill);
        if let Some(Slot::Ready(sound)) = key.as_ref().and_then(|k| media.sound(k)) {
            let color = if heard {
                theme::text_dim()
            } else {
                theme::text_dim().gamma_multiply(0.35)
            };
            let peaks = sound.peaks();
            let zoom = self.zoom;
            let fps = f64::from(fps.max(1));
            draw_waveform(
                &painter,
                bar.shrink2(Vec2::new(0.0, 14.0)),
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
        let name = match item {
            Item::Reference => t!(
                "audio-reference-lane",
                file = audio.reference.as_ref().map_or("", |r| r.file.as_str())
            ),
            Item::Clip(file) => file.clone(),
        };
        let label_at = Pos2::new(bar.left().max(lane.left()) + 6.0, bar.top() + 3.0);
        painter.text(
            label_at,
            Align2::LEFT_TOP,
            name,
            FontId::proportional(12.0),
            theme::text(),
        );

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
        response
            .on_hover_cursor(egui::CursorIcon::Grab)
            .on_hover_text(t!("audio-lane-hint"));
    }
}

/// What is selected, as the shot has it now.
enum Selection {
    Clip(Clip),
    Reference(Reference),
}

impl Item {
    /// A name for its widgets' ids.
    fn name(self) -> String {
        match self {
            Item::Reference => String::new(),
            Item::Clip(file) => file,
        }
    }
}

/// The mix of the shot's sounds, from its first frame (AU7).
fn mix_lane(ui: &mut egui::Ui, lane: Rect, peaks: Option<&Peaks>, fps: u32, zoom: f32, left: f32) {
    let painter = ui.painter_at(lane);
    painter.rect_filled(lane, 0.0, theme::surface());
    if let Some(peaks) = peaks {
        let end = left + (peaks.seconds() * f64::from(fps)) as f32 * zoom;
        let area = Rect::from_x_y_ranges(left..=end, lane.y_range()).shrink2(Vec2::new(0.0, 14.0));
        draw_waveform(
            &painter,
            area,
            ui.clip_rect(),
            theme::brick_hover(),
            |from, to| {
                let seconds = |x: f32| f64::from((x - left) / zoom) / f64::from(fps.max(1));
                peaks.between(seconds(from), seconds(to))
            },
        );
    }
    painter.text(
        Pos2::new(
            lane.left().max(ui.clip_rect().left()) + 6.0,
            lane.top() + 3.0,
        ),
        Align2::LEFT_TOP,
        t!("audio-mix"),
        FontId::proportional(12.0),
        theme::text(),
    );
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
        // Nothing to play past the end.
        tab.playhead = 30;
        tab.play_stop(30);
        assert!(tab.cue().is_none());
    }
}
