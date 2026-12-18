//! The Export tab's preview: what is exported played back with its sound,
//! and a filmstrip of its takes to move through it, with the shots left out
//! shown where they would play (EX11, EX12).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Align2, Color32, CursorIcon, FontId, Layout, Pos2, Rect, Sense, Stroke, Vec2,
};

use crate::animation::{
    BAR_GROUP_GAP, BAR_MARGIN, READOUT_SIZE, TRANSPORT_HEIGHT, readout, transport_frame, until_next,
};
use crate::cinematography::{fit, placeholder, spinner};
use crate::controls::{BUTTON_HEIGHT, Icon, ToolButton};
use crate::direct::{dim, panel_frame};
use crate::frame_cache::{CacheKey, FrameCache, Slot};
use crate::keymap::{self, Command, Group};
use crate::media;
use crate::project::{Preview as Resolution, Project, ShotId, TakeId};
use crate::theme;
use brick_audio::{self as audio, Mix, Peaks, Player, Segment, Sound};

use super::Action;
use super::sequence::{Part, Plan, Scope};

/// Longest side of a filmstrip thumbnail, in pixels. A frame in the viewer
/// takes the side picked in Settings (F38).
const THUMB_SIDE: u32 = 256;
/// How far ahead of the frame playing frames are decoded.
const AHEAD: Duration = Duration::from_millis(1500);
/// The longest playback waits for its first frames before it starts, so a
/// slow disk delays it only so long; frames not decoded in time are skipped
/// so the picture stays with the sound (EX11).
const START_WAIT: Duration = Duration::from_secs(1);
/// How many frames on each side of the one shown are decoded, so stepping
/// shows each at once.
const AROUND: usize = 4;
/// Height of the filmstrip's thumbnails.
const STRIP_HEIGHT: f32 = 56.0;
/// Height of the waveform under them.
const WAVE_HEIGHT: f32 = 28.0;
/// Width of a shot left out of the filmstrip (EX12).
const MISSING_WIDTH: f32 = 28.0;
/// Width of the columns the waveform is drawn in.
const WAVE_COLUMN: f32 = 2.0;
/// Width of the play button, wider than the other transport buttons.
const PLAY_WIDTH: f32 = 40.0;
/// Space inside the panels around the viewer and the filmstrip.
const MARGIN: i8 = 14;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Size {
    Thumb,
    Play,
}

/// A frame decoded for the preview: its image file, and how large.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Key {
    path: PathBuf,
    size: Size,
}

impl CacheKey for Key {
    fn max_side(&self, play_side: u32) -> u32 {
        match self.size {
            Size::Thumb => THUMB_SIDE,
            Size::Play => play_side,
        }
    }
}

/// Playback of the preview.
#[derive(Debug, Clone, Copy)]
struct Playing {
    /// The position playback started from, or started over from.
    from: usize,
    /// When the frame at `from` was shown. `None` while the first frames
    /// are decoding.
    started: Option<Instant>,
    /// When play was pressed.
    asked: Instant,
    /// Whether it has started over from the first frame (EX11).
    looped: bool,
}

/// Where playback is `elapsed` after the frame at `from` of `len` was
/// shown at `fps`: the position, and whether it has gone past the last
/// frame. `None` once playback that does not loop has ended.
fn play_position(
    from: usize,
    elapsed: Duration,
    fps: u32,
    len: usize,
    looping: bool,
) -> Option<(usize, bool)> {
    let at = from + (elapsed.as_secs_f64() * f64::from(fps.max(1))).floor() as usize;
    if at < len {
        Some((at, false))
    } else if looping && len > 0 {
        Some(((at - len) % len, true))
    } else {
        None
    }
}

#[derive(Default)]
pub struct Preview {
    /// The frame shown, from 0.
    position: usize,
    playing: Option<Playing>,
    looping: bool,
    muted: bool,
    frames: FrameCache<Key>,
    /// The frame drawn last, kept in the viewer while the next is decoded.
    last: Option<egui::TextureHandle>,
    audio: FilmAudio,
    commands: Vec<Command>,
    /// What the preview shows, so it starts at the top when the user picks
    /// something else.
    scope: Option<Scope>,
}

impl Preview {
    /// How loud its audio plays, 1 being as mixed (F36).
    pub fn set_playback_gain(&mut self, gain: f32) {
        self.audio.player.set_gain(gain);
    }

    /// The longest side of a frame in the viewer (F38).
    pub fn set_play_side(&mut self, side: u32) {
        self.frames.set_play_side(side);
    }

    /// Reads the preview's shortcuts (EX11).
    pub fn read_keys(&mut self, ctx: &egui::Context) {
        if ctx.text_edit_focused() || egui::Popup::is_any_open(ctx) {
            return;
        }
        let keymap = keymap::current(ctx);
        let found = ctx.input_mut(|input| {
            keymap.consume(input, |command, _| command.group() == Group::Export)
        });
        self.commands.extend(
            found
                .into_iter()
                .filter(|(command, repeat)| !repeat || command.repeats())
                .map(|(c, _)| c),
        );
    }

    /// Stops playback, for example when another tab is shown.
    pub fn stop(&mut self) {
        self.playing = None;
        self.commands.clear();
        self.audio.follow(None);
    }

    /// The viewer, its transport bar, and the filmstrip, filling `ui`.
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        plan: &Plan,
        scope: Scope,
        errors: &mut Vec<String>,
    ) -> Option<Action> {
        let ctx = ui.ctx().clone();
        let len = plan.frames.len();
        let fps = project.frame_rate().fps();
        if self.scope != Some(scope) {
            self.scope = Some(scope);
            self.position = 0;
            self.playing = None;
            self.last = None;
        }
        self.position = self.position.min(len.saturating_sub(1));
        if len == 0 {
            self.playing = None;
        }
        self.frames.receive(&ctx);
        self.audio.update(&ctx, project, plan, errors);
        self.run_commands(len);
        self.advance(&ctx, project, plan, fps);

        let mut action = None;
        let mut wanted = Vec::new();
        egui::Panel::bottom("export_strip")
            .frame(panel_frame().inner_margin(egui::Margin {
                left: MARGIN,
                right: MARGIN,
                top: 0,
                bottom: MARGIN,
            }))
            .show(ui, |ui| {
                action = self.filmstrip(ui, project, plan, fps, &mut wanted);
            });
        egui::Panel::bottom("export_transport")
            .exact_size(TRANSPORT_HEIGHT + 2.0 * f32::from(BAR_MARGIN))
            .frame(transport_frame())
            .show(ui, |ui| self.transport_bar(ui, fps, len));
        egui::CentralPanel::no_frame()
            .frame(
                egui::Frame::new()
                    .fill(theme::background())
                    .inner_margin(egui::Margin {
                        left: MARGIN,
                        right: MARGIN,
                        top: MARGIN,
                        bottom: 0,
                    }),
            )
            .show(ui, |ui| self.viewer(ui, project, plan));

        self.decode(project, plan, fps, wanted);
        let cue = self.cue(len);
        self.audio.follow(cue);
        action
    }

    fn run_commands(&mut self, len: usize) {
        let last = len.saturating_sub(1);
        for command in std::mem::take(&mut self.commands) {
            match command {
                Command::ExportPlay => self.toggle_play(len),
                Command::ExportFirst => self.go(0),
                Command::ExportPrevious => self.go(self.position.saturating_sub(1)),
                Command::ExportNext => self.go((self.position + 1).min(last)),
                Command::ExportLast => self.go(last),
                _ => {}
            }
        }
    }

    fn toggle_play(&mut self, len: usize) {
        if self.playing.take().is_some() || len == 0 {
            return;
        }
        // Playing from the last frame plays from the first.
        if self.position + 1 >= len {
            self.position = 0;
        }
        self.playing = Some(Playing {
            from: self.position,
            started: None,
            asked: Instant::now(),
            looped: false,
        });
    }

    /// Shows the frame at `position`, stopping playback.
    fn go(&mut self, position: usize) {
        self.playing = None;
        self.position = position;
    }

    /// Moves playback on by the clock (EX11). Playback starts once the first
    /// frames are decoded, or after waiting [`START_WAIT`] for them.
    fn advance(&mut self, ctx: &egui::Context, project: &Project, plan: &Plan, fps: u32) {
        let len = plan.frames.len();
        let Some(playing) = &mut self.playing else {
            return;
        };
        let Some(started) = playing.started else {
            let first = (playing.from..len)
                .take(ahead(fps) / 2)
                .filter_map(|i| frame_path(project, plan, i, Resolution::Low));
            let ready = first
                .map(|path| Key {
                    path,
                    size: Size::Play,
                })
                .all(|key| self.frames.is_done(&key));
            if ready || playing.asked.elapsed() >= START_WAIT {
                playing.started = Some(Instant::now());
            }
            ctx.request_repaint_after(Duration::from_millis(20));
            return;
        };
        let elapsed = started.elapsed();
        match play_position(playing.from, elapsed, fps, len, self.looping) {
            Some((at, false)) => {
                self.position = at;
                ctx.request_repaint_after(until_next(elapsed, fps));
            }
            Some((at, true)) => {
                // Starting over: playback goes on from the first frame, by
                // the same clock, so the sound starts over with it.
                let first_pass =
                    Duration::from_secs_f64((len - playing.from) as f64 / f64::from(fps.max(1)));
                playing.from = 0;
                playing.started = Some(started + first_pass);
                playing.looped = true;
                self.position = at;
                ctx.request_repaint();
            }
            None => {
                self.position = len.saturating_sub(1);
                self.playing = None;
            }
        }
    }

    /// What of the sound plays (EX11).
    fn cue(&self, len: usize) -> Option<media::Cue> {
        let playing = self.playing?;
        let started = playing.started?;
        if self.muted || len == 0 {
            return None;
        }
        Some(media::Cue {
            from: playing.from,
            frames: len - playing.from,
            looping: playing.looped,
            started: started.into(),
        })
    }

    /// Decodes the frames shown and about to be, and the filmstrip's
    /// thumbnails, and frees the others.
    fn decode(&mut self, project: &Project, plan: &Plan, fps: u32, thumbs: Vec<PathBuf>) {
        let len = plan.frames.len();
        let mut keys = Vec::new();
        let play = |path| Key {
            path,
            size: Size::Play,
        };
        if self.playing.is_some() {
            let ahead = ahead(fps).min(len);
            for i in 0..ahead {
                let index = (self.position + i) % len.max(1);
                if !self.looping && self.position + i >= len {
                    break;
                }
                keys.extend(frame_path(project, plan, index, Resolution::Low).map(play));
            }
        } else if len > 0 {
            // The frame shown in high resolution, its neighbors ready to
            // step to, and the frame shown before it is.
            keys.extend(frame_path(project, plan, self.position, Resolution::High).map(play));
            for i in around(self.position, len) {
                keys.extend(frame_path(project, plan, i, Resolution::Low).map(play));
            }
        }
        keys.extend(thumbs.into_iter().map(|path| Key {
            path,
            size: Size::Thumb,
        }));
        let wanted: HashSet<Key> = keys.iter().cloned().collect();
        self.frames.retain(|key| wanted.contains(key));
        // The frames shown and played first, then the filmstrip's.
        self.frames.request_all(keys.into_iter().map(|key| {
            let path = key.path.clone();
            (key, path)
        }));
    }

    // The viewer

    fn viewer(&mut self, ui: &mut egui::Ui, project: &Project, plan: &Plan) {
        let area = ui.available_rect_before_wrap();
        ui.painter().rect_filled(area, 0.0, Color32::BLACK);
        if plan.frames.is_empty() {
            let detail = if plan.skipped.is_empty() {
                t!("export-preview-empty-detail")
            } else {
                t!("export-preview-empty-skipped")
            };
            placeholder(ui, area, &t!("export-preview-empty"), &detail);
            return;
        }
        let low = frame_path(project, plan, self.position, Resolution::Low).map(|path| Key {
            path,
            size: Size::Play,
        });
        let high = frame_path(project, plan, self.position, Resolution::High).map(|path| Key {
            path,
            size: Size::Play,
        });
        let still = if self.playing.is_some() { None } else { high };
        let ready = still
            .iter()
            .chain(low.iter())
            .find_map(|key| self.frames.ready(key))
            .cloned();
        let failed = low.as_ref().and_then(|key| match self.frames.slot(key) {
            Some(Slot::Failed(e)) => Some(e.clone()),
            _ => None,
        });
        if let Some(texture) = ready {
            self.last = Some(texture);
        } else if failed.is_some() {
            self.last = None;
        }
        match (&self.last, failed) {
            (_, Some(error)) => placeholder(ui, area, &t!("export-preview-unreadable"), &error),
            (Some(texture), None) => {
                let rect = fit(area, texture.aspect_ratio());
                ui.painter().image(
                    texture.id(),
                    rect,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
            (None, None) => spinner(ui, area),
        }
        if let Some(label) = part_label(project, plan, self.position) {
            tag(ui.painter(), area, &label);
        }
    }

    // The transport bar

    /// The position as a timecode and in frames, the transport controls in
    /// the center, and looping and the sound at the right (EX11).
    fn transport_bar(&mut self, ui: &mut egui::Ui, fps: u32, len: usize) {
        let bar = ui.max_rect();
        let readout_end = readout(ui.painter(), bar, fps, self.position, READOUT_SIZE);
        let position = t!(
            "export-position",
            frame = (self.position + 1).min(len),
            frames = len
        );
        let widest = t!("export-position", frame = len.max(1), frames = len.max(1));
        let width = ui
            .painter()
            .layout_no_wrap(
                widest,
                egui::TextStyle::Body.resolve(ui.style()),
                theme::text(),
            )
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
                |ui| self.options(ui),
            )
            .response
            .rect
            .left();

        // The play button sits in the center of the viewer, kept clear of
        // the groups beside it where it is narrow. The group's width is
        // measured as it is drawn and used from the next frame on.
        let layout_id = egui::Id::unique("export_transport_layout");
        let measured = ui.data(|d| d.get_temp::<(f32, f32)>(layout_id));
        let (play_offset, group_width) = measured.unwrap_or((0.0, 0.0));
        let left = (bar.center().x - play_offset)
            .min(right_start - BAR_GROUP_GAP - group_width)
            .max(label.right() + BAR_GROUP_GAP);
        let controls = Rect::from_min_max(Pos2::new(left, bar.top()), bar.max);
        let inner = ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(controls)
                .layout(Layout::left_to_right(Align::Center)),
            |ui| self.controls(ui, len),
        );
        let group = inner.response.rect;
        let used = (inner.inner - group.left(), group.width());
        match measured {
            None => ui.ctx().request_discard("center the export play button"),
            Some((offset, width))
                if (offset - used.0).abs() > 0.5 || (width - used.1).abs() > 0.5 =>
            {
                ui.ctx().request_repaint();
            }
            Some(_) => {}
        }
        ui.data_mut(|d| d.insert_temp(layout_id, used));
    }

    /// The buttons going to the first frame, a frame back, playing, a frame
    /// on, and to the last frame. Returns where the play button's center
    /// is.
    fn controls(&mut self, ui: &mut egui::Ui, len: usize) -> f32 {
        ui.spacing_mut().item_spacing.x = 2.0;
        let mut play_center = ui.cursor().left();
        let playing = self.playing.is_some();
        let buttons = [
            (
                Icon::First,
                t!("shortcut-first-frame"),
                t!("export-first-hint"),
                Command::ExportFirst,
            ),
            (
                Icon::Previous,
                t!("shortcut-previous-frame"),
                t!("export-previous-hint"),
                Command::ExportPrevious,
            ),
            (
                if playing { Icon::Stop } else { Icon::Play },
                t!("shortcut-play-stop"),
                t!("export-play-hint"),
                Command::ExportPlay,
            ),
            (
                Icon::Next,
                t!("shortcut-next-frame"),
                t!("export-next-hint"),
                Command::ExportNext,
            ),
            (
                Icon::Last,
                t!("shortcut-last-frame"),
                t!("export-last-hint"),
                Command::ExportLast,
            ),
        ];
        for (icon, name, hint, command) in buttons {
            let play = command == Command::ExportPlay;
            let button = ToolButton::icon(icon, name).min_width(if play {
                PLAY_WIDTH
            } else {
                BUTTON_HEIGHT
            });
            let hint = keymap::hint(ui.ctx(), command, hint);
            let response = ui.add_enabled(len > 0, button).on_hover_text(hint);
            if play {
                play_center = response.rect.center().x;
            }
            if response.clicked() {
                self.commands.push(command);
                ui.ctx().request_repaint();
            }
        }
        play_center
    }

    /// Looping, and hearing the sound, at the right of the transport bar.
    /// The right to left layout puts the sound first.
    fn options(&mut self, ui: &mut egui::Ui) {
        ui.spacing_mut().item_spacing.x = 2.0;
        if self.audio.has_sound() {
            let (icon, name, hint) = if self.muted {
                (Icon::Muted, t!("anim-unmute"), t!("export-unmute-hint"))
            } else {
                (Icon::Speaker, t!("anim-mute"), t!("export-mute-hint"))
            };
            if ui
                .add(ToolButton::icon(icon, name).toggle(!self.muted))
                .on_hover_text(hint)
                .clicked()
            {
                self.muted = !self.muted;
            }
        }
        if self.audio.is_loading() {
            ui.add(egui::Spinner::new().size(14.0))
                .on_hover_text(t!("export-reading-sound"));
        }
        let looping = ToolButton::icon(Icon::Loop, t!("anim-loop")).toggle(self.looping);
        if ui
            .add(looping)
            .on_hover_text(t!("export-loop-hint"))
            .clicked()
        {
            self.looping = !self.looping;
        }
    }

    // The filmstrip

    /// The filmstrip: each take as wide as it plays, the shots left out
    /// between them, the waveform of the sound under them, and the playhead
    /// (EX12). Dragging along it moves the playhead; clicking a shot left
    /// out shows it on the Direct tab. Adds the thumbnails it shows to
    /// `thumbs`.
    fn filmstrip(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        plan: &Plan,
        fps: u32,
        thumbs: &mut Vec<PathBuf>,
    ) -> Option<Action> {
        let waveform = self.audio.waveform();
        let wave = if waveform.is_some() {
            WAVE_HEIGHT + 2.0
        } else {
            0.0
        };
        let width = ui.available_width();
        let (rect, response) = ui.allocate_exact_size(
            Vec2::new(width, STRIP_HEIGHT + wave),
            Sense::click_and_drag(),
        );
        let strip = Strip::new(&plan.parts, plan.frames.len(), rect.x_range());
        let tiles = Rect::from_min_size(rect.min, Vec2::new(rect.width(), STRIP_HEIGHT));
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, theme::surface());

        let shown = strip.part_at_frame(self.position);
        for (index, span) in strip.spans.iter().enumerate() {
            let area = Rect::from_x_y_ranges(span.left + 1.0..=span.right - 1.0, tiles.y_range());
            match span.part {
                Part::Take { take, len, .. } => {
                    self.tiles(&painter, project, take, area, len, thumbs);
                    let border = if shown == Some(index) {
                        Stroke::new(2.0, theme::brick())
                    } else {
                        Stroke::new(1.0, theme::border())
                    };
                    painter.rect_stroke(area, 0.0, border, egui::StrokeKind::Inside);
                    let number = format!("{}.{}", take.scene + 1, take.shot + 1);
                    small_tag(&painter, area, &number);
                }
                Part::Missing(_) => missing(&painter, area),
            }
        }
        if let Some(peaks) = &waveform {
            let band = Rect::from_x_y_ranges(rect.x_range(), tiles.bottom() + 2.0..=rect.bottom());
            draw_waveform(&painter, &strip, peaks, fps, band);
        }
        if !plan.frames.is_empty() {
            let x = strip.x_of(self.position);
            painter.vline(x, rect.y_range(), Stroke::new(2.0, theme::brick()));
            let top = Pos2::new(x, rect.top());
            painter.add(egui::Shape::convex_polygon(
                vec![
                    top + Vec2::new(-5.0, 0.0),
                    top + Vec2::new(5.0, 0.0),
                    top + Vec2::new(0.0, 6.0),
                ],
                theme::brick(),
                Stroke::NONE,
            ));
        }

        let mut action = None;
        let hovered = response
            .hover_pos()
            .and_then(|pos| strip.span_at(pos.x))
            .map(|i| strip.spans[i].part);
        match hovered {
            Some(Part::Missing(id)) => {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                let response = response.clone().on_hover_text_at_pointer(t!(
                    "export-missing-hint",
                    shot = shot_label(project, id)
                ));
                if response.clicked() {
                    action = Some(Action::ShowShot(id));
                }
            }
            Some(Part::Take { take, .. }) if !response.dragged() => {
                let label = format!(
                    "{}  ·  {}",
                    shot_label(project, take.shot_id()),
                    t!("take-name", number = take.take)
                );
                response.clone().on_hover_text_at_pointer(label);
            }
            _ => {}
        }
        let pressed_on_take = !matches!(hovered, Some(Part::Missing(_)));
        if (response.dragged() || (response.is_pointer_button_down_on() && pressed_on_take))
            && let Some(pos) = response.interact_pointer_pos()
            && let Some(frame) = strip.frame_at(pos.x)
        {
            self.go(frame);
        }
        action
    }

    /// A take's thumbnails across `area`, each the frame playing where it
    /// is.
    fn tiles(
        &self,
        painter: &egui::Painter,
        project: &Project,
        take: TakeId,
        area: Rect,
        len: usize,
        thumbs: &mut Vec<PathBuf>,
    ) {
        let Some(numbers) = project.take(take).map(crate::project::Take::frames) else {
            return;
        };
        if len == 0 || area.width() <= 0.0 || !painter.clip_rect().intersects(area) {
            return;
        }
        let tile_width = (area.height() * 1.5).max(8.0);
        let count = (area.width() / tile_width).ceil() as usize;
        let frames_per_tile = len.div_ceil(count.max(1));
        let painter = painter.with_clip_rect(painter.clip_rect().intersect(area));
        for tile in 0..count {
            let left = area.left() + tile as f32 * tile_width;
            let along = (left - area.left()) / area.width();
            let offset = ((along * len as f32) as usize).min(len - 1);
            let Some(&number) = numbers.get(offset) else {
                continue;
            };
            let path = project.frame_path(take, number, Resolution::Low);
            let cell = Rect::from_min_size(
                Pos2::new(left, area.top()),
                Vec2::new(tile_width, area.height()),
            );
            // Until the tile's own frame is decoded it shows the nearest one
            // that is, which is kept, so resizing the strip, which moves
            // which frame each tile shows, does not blank the tiles.
            let shown = self.thumb(&path).map(|t| (t, None)).or_else(|| {
                near(offset, len, frames_per_tile).find_map(|offset| {
                    let number = *numbers.get(offset)?;
                    let path = project.frame_path(take, number, Resolution::Low);
                    self.thumb(&path).map(|t| (t, Some(path)))
                })
            });
            if let Some((texture, fallback)) = shown {
                painter.image(
                    texture.id(),
                    cell,
                    cover(texture.aspect_ratio(), 1.5),
                    Color32::WHITE,
                );
                thumbs.extend(fallback);
            }
            thumbs.push(path);
        }
    }

    fn thumb(&self, path: &Path) -> Option<&egui::TextureHandle> {
        self.frames.ready(&Key {
            path: path.to_path_buf(),
            size: Size::Thumb,
        })
    }
}

/// How many frames ahead of the one playing are decoded.
fn ahead(fps: u32) -> usize {
    ((AHEAD.as_secs_f64() * f64::from(fps)).ceil() as usize).max(8)
}

/// The positions decoded while the frame at `index` of `len` is shown, it
/// first, then the others nearest first.
fn around(index: usize, len: usize) -> impl Iterator<Item = usize> {
    (0..=AROUND)
        .flat_map(move |d| {
            [
                index.checked_add(d),
                (d > 0).then(|| index.checked_sub(d)).flatten(),
            ]
        })
        .flatten()
        .filter(move |i| *i < len)
}

/// The offsets within `reach` of `offset` in a take of `len` frames, nearest
/// first, `offset` left out.
fn near(offset: usize, len: usize, reach: usize) -> impl Iterator<Item = usize> {
    (1..=reach)
        .flat_map(move |d| [offset.checked_sub(d), offset.checked_add(d)])
        .flatten()
        .filter(move |i| *i < len)
}

/// The image file of the frame at position `index` of `plan`.
fn frame_path(
    project: &Project,
    plan: &Plan,
    index: usize,
    resolution: Resolution,
) -> Option<PathBuf> {
    let (take, offset) = plan.locate(index)?;
    let number = *project.take(take)?.frames().get(offset)?;
    Some(project.frame_path(take, number, resolution))
}

/// "1.2  Scene  /  Shot  ·  Take 3", for the frame at `index`.
fn part_label(project: &Project, plan: &Plan, index: usize) -> Option<String> {
    let (take, _) = plan.locate(index)?;
    Some(format!(
        "{}  ·  {}",
        shot_label(project, take.shot_id()),
        t!("take-name", number = take.take)
    ))
}

/// "1.2  Scene  /  Shot".
fn shot_label(project: &Project, id: ShotId) -> String {
    let name = match (project.scene(id.scene), project.shot(id)) {
        (Some(scene), Some(shot)) => format!("{}  /  {}", scene.name(), shot.name()),
        _ => String::new(),
    };
    format!("{}.{}  {}", id.scene + 1, id.shot + 1, name)
}

/// The part of an image of `aspect` that fills a cell of `cell_aspect`,
/// cut evenly from its sides or its top and bottom.
fn cover(aspect: f32, cell_aspect: f32) -> Rect {
    if aspect > cell_aspect {
        let w = cell_aspect / aspect;
        Rect::from_min_max(
            Pos2::new((1.0 - w) / 2.0, 0.0),
            Pos2::new(f32::midpoint(1.0, w), 1.0),
        )
    } else {
        let h = aspect / cell_aspect;
        Rect::from_min_max(
            Pos2::new(0.0, (1.0 - h) / 2.0),
            Pos2::new(1.0, f32::midpoint(1.0, h)),
        )
    }
}

/// A label in the top left corner of the viewer.
fn tag(painter: &egui::Painter, area: Rect, text: &str) {
    let galley =
        painter.layout_no_wrap(text.to_owned(), FontId::proportional(12.0), theme::ON_IMAGE);
    let rect = Rect::from_min_size(
        area.min + Vec2::splat(8.0),
        galley.size() + Vec2::new(12.0, 6.0),
    );
    painter.rect_filled(rect, 0.0, Color32::from_black_alpha(170));
    painter.galley(rect.min + Vec2::new(6.0, 3.0), galley, theme::ON_IMAGE);
}

/// A shot's number in the top left corner of its take in the filmstrip,
/// where there is room for it.
fn small_tag(painter: &egui::Painter, area: Rect, text: &str) {
    let galley =
        painter.layout_no_wrap(text.to_owned(), FontId::proportional(10.0), theme::ON_IMAGE);
    let size = galley.size() + Vec2::new(8.0, 4.0);
    if size.x + 4.0 > area.width() {
        return;
    }
    let rect = Rect::from_min_size(area.min + Vec2::splat(2.0), size);
    painter.rect_filled(rect, 0.0, Color32::from_black_alpha(170));
    painter.galley(rect.min + Vec2::new(4.0, 2.0), galley, theme::ON_IMAGE);
}

/// A shot left out: hatched, in the color of the tree's warnings (EX12).
fn missing(painter: &egui::Painter, area: Rect) {
    let color = theme::brick_hover();
    painter.rect_filled(area, 0.0, color.gamma_multiply(0.18));
    let hatch = painter.with_clip_rect(painter.clip_rect().intersect(area));
    let step = 7.0;
    let mut x = area.left() - area.height();
    while x < area.right() {
        hatch.line_segment(
            [
                Pos2::new(x, area.bottom()),
                Pos2::new(x + area.height(), area.top()),
            ],
            Stroke::new(1.5, color.gamma_multiply(0.7)),
        );
        x += step;
    }
    painter.rect_stroke(area, 0.0, Stroke::new(1.0, color), egui::StrokeKind::Inside);
    painter.text(
        area.center(),
        Align2::CENTER_CENTER,
        "!",
        FontId::proportional(15.0),
        color,
    );
}

/// The waveform of the sound under the takes it is heard with.
fn draw_waveform(painter: &egui::Painter, strip: &Strip, peaks: &Peaks, fps: u32, band: Rect) {
    let fps = f64::from(fps.max(1));
    let half_height = band.height() / 2.0 - 1.0;
    let painter = painter.with_clip_rect(painter.clip_rect().intersect(band));
    for span in &strip.spans {
        let Part::Take { start, len, .. } = span.part else {
            continue;
        };
        if len == 0 {
            continue;
        }
        let per_frame = (span.right - span.left) / len as f32;
        let mut x = brick_audio::first_column(span.left, painter.clip_rect().left(), WAVE_COLUMN);
        let right = span.right.min(painter.clip_rect().right());
        while x < right {
            let along = f64::from((x - span.left) / per_frame);
            let from = (start as f64 + along) / fps;
            let step = f64::from(WAVE_COLUMN / per_frame) / fps;
            let peak = peaks.between(from, from + step);
            let half = (peak * half_height).max(0.5);
            painter.vline(
                x + WAVE_COLUMN / 2.0,
                (band.center().y - half)..=(band.center().y + half),
                Stroke::new(WAVE_COLUMN - 0.5, theme::text_dim()),
            );
            x += WAVE_COLUMN;
        }
    }
}

/// Where each part of the plan is across the filmstrip: takes as wide as
/// they play, and the shots left out a narrow gap each (EX12).
#[derive(Debug, Clone, PartialEq)]
struct Strip {
    spans: Vec<Span>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Span {
    part: Part,
    left: f32,
    right: f32,
}

impl Strip {
    fn new(parts: &[Part], frames: usize, range: egui::Rangef) -> Self {
        let width = range.span().max(0.0);
        let missing = parts
            .iter()
            .filter(|p| matches!(p, Part::Missing(_)))
            .count();
        // The shots left out never take more than half the strip, or all of
        // it when nothing plays.
        let room = if frames == 0 { width } else { width / 2.0 };
        let gap = if missing == 0 {
            0.0
        } else {
            MISSING_WIDTH.min(room / missing as f32)
        };
        let per_frame = if frames == 0 {
            0.0
        } else {
            (width - gap * missing as f32) / frames as f32
        };
        let mut x = range.min;
        let spans = parts
            .iter()
            .map(|&part| {
                let w = match part {
                    Part::Take { len, .. } => len as f32 * per_frame,
                    Part::Missing(_) => gap,
                };
                let span = Span {
                    part,
                    left: x,
                    right: x + w,
                };
                x += w;
                span
            })
            .collect();
        Strip { spans }
    }

    /// Which span `x` is in.
    fn span_at(&self, x: f32) -> Option<usize> {
        self.spans
            .iter()
            .position(|s| x >= s.left && x < s.right)
            .or_else(|| {
                let last = self.spans.len().checked_sub(1)?;
                (x >= self.spans[last].right).then_some(last)
            })
            .or_else(|| (!self.spans.is_empty() && x < self.spans[0].left).then_some(0))
    }

    /// Which span holds the frame at position `frame`.
    fn part_at_frame(&self, frame: usize) -> Option<usize> {
        self.spans.iter().position(|s| match s.part {
            Part::Take { start, len, .. } => (start..start + len).contains(&frame),
            Part::Missing(_) => false,
        })
    }

    /// The middle of the frame at position `frame`.
    fn x_of(&self, frame: usize) -> f32 {
        let Some(span) = self.part_at_frame(frame).map(|i| self.spans[i]) else {
            return self.spans.first().map_or(0.0, |s| s.left);
        };
        let Part::Take { start, len, .. } = span.part else {
            return span.left;
        };
        let per_frame = (span.right - span.left) / len.max(1) as f32;
        span.left + ((frame - start) as f32 + 0.5) * per_frame
    }

    /// The frame shown at `x`: the frame there, or past a shot left out,
    /// the first frame after it, or the last before it at the end.
    fn frame_at(&self, x: f32) -> Option<usize> {
        let index = self.span_at(x)?;
        let span = self.spans[index];
        if let Part::Take { start, len, .. } = span.part
            && len > 0
        {
            let per_frame = (span.right - span.left) / len as f32;
            let offset = ((x - span.left) / per_frame).floor().max(0.0) as usize;
            return Some(start + offset.min(len - 1));
        }
        let next = self.spans[index..].iter().find_map(|s| match s.part {
            Part::Take { start, len, .. } if len > 0 => Some(start),
            _ => None,
        });
        next.or_else(|| {
            self.spans[..index].iter().rev().find_map(|s| match s.part {
                Part::Take { start, len, .. } if len > 0 => Some(start + len - 1),
                _ => None,
            })
        })
    }
}

// The sound

/// A sound placed in what is exported: a shot's audio file or the audio of
/// its reference video, where its shot's take plays, cut off where the take
/// ends (EX11).
#[derive(Debug, Clone, PartialEq)]
struct Placed {
    path: PathBuf,
    revision: (crate::project::ShotKey, u64),
    /// Where it starts, in frames at [`audio::RATE`] from the first frame
    /// exported.
    offset: i64,
    /// In percent of how it was recorded (AU6).
    volume: u16,
    /// The interval covered by this take, in frames at [`audio::RATE`].
    cut: std::ops::Range<i64>,
    /// Whether it is a reference video, which may have no sound.
    video: bool,
}

/// Where each shot's sounds are heard in what `plan` exports: each shot's
/// audio from the first frame of its take, as the Animation tab plays it
/// (AU7), cut off where the take ends so it never plays over the next
/// shot.
fn arrange(project: &Project, plan: &Plan) -> Vec<Placed> {
    let fps = project.frame_rate().fps();
    let mut placed = Vec::new();
    for part in &plan.parts {
        let Part::Take { take, start, len } = *part else {
            continue;
        };
        let shot = take.shot_id();
        let Some(entry) = project.shot(shot) else {
            continue;
        };
        let audio = entry.audio();
        let at = |frame: i32| audio::frames_at_rate(start as i64 + i64::from(frame) - 1, fps);
        let cut = at(1)..audio::frames_at_rate((start + len) as i64, fps);
        for clip in audio.clips.iter().filter(|c| c.heard) {
            placed.push(Placed {
                path: project.audio_path(shot, &clip.file),
                revision: (entry.key(), entry.media_version(&clip.file)),
                offset: at(clip.frame),
                volume: clip.volume,
                cut: cut.clone(),
                video: false,
            });
        }
        if let Some(reference) = audio.reference.as_ref().filter(|r| r.audio) {
            placed.push(Placed {
                path: project.reference_path(shot, &reference.file),
                revision: (entry.key(), entry.media_version(&reference.file)),
                offset: at(reference.frame),
                volume: reference.volume,
                cut,
                video: true,
            });
        }
    }
    placed
}

enum Done {
    Sound(
        PathBuf,
        (crate::project::ShotKey, u64),
        Result<Arc<Sound>, String>,
    ),
    Waveform(u64, Arc<Peaks>),
}

/// The sound of what is exported, read in the background, mixed, and
/// played with the preview (EX11).
struct FilmAudio {
    /// Only the current selection owns decoded sounds.
    revisions: HashMap<PathBuf, (crate::project::ShotKey, u64)>,
    sounds: HashMap<PathBuf, media::Slot<Arc<Sound>>>,
    /// The sounds placed, as mixed.
    mixed: Vec<Placed>,
    /// Whether every sound placed is read, or failed to be.
    loading: bool,
    mix: Mix,
    /// Counts the mixes, so the waveform and what plays follow the latest.
    version: u64,
    waveform: Option<(u64, Arc<Peaks>)>,
    /// The waveform job for the mix of this version. Replaced when the
    /// mix changes, which skips the old job if it has not started yet.
    making: Option<(u64, brick_background::Request)>,
    player: Player,
    cue: Option<media::Cue>,
    played: u64,
    fps: u32,
    sender: Sender<Done>,
    receiver: Receiver<Done>,
}

impl Default for FilmAudio {
    fn default() -> Self {
        let (sender, receiver) = mpsc::channel();
        Self {
            revisions: HashMap::new(),
            sounds: HashMap::new(),
            mixed: Vec::new(),
            loading: false,
            mix: Mix::default(),
            version: 0,
            waveform: None,
            making: None,
            player: Player::default(),
            cue: None,
            played: 0,
            fps: 0,
            sender,
            receiver,
        }
    }
}

impl FilmAudio {
    fn update(
        &mut self,
        ctx: &egui::Context,
        project: &Project,
        plan: &Plan,
        errors: &mut Vec<String>,
    ) {
        errors.extend(self.player.errors());
        self.fps = project.frame_rate().fps();
        let placed = arrange(project, plan);
        let wanted: HashMap<_, _> = placed
            .iter()
            .map(|p| (p.path.clone(), p.revision))
            .collect();
        self.sounds.retain(|path, _| {
            wanted.contains_key(path) && wanted.get(path) == self.revisions.get(path)
        });
        self.revisions = wanted;
        while let Ok(done) = self.receiver.try_recv() {
            match done {
                Done::Sound(path, revision, result) => {
                    if self.revisions.get(&path) != Some(&revision) {
                        continue;
                    }
                    let slot = match result {
                        Ok(sound) => media::Slot::Ready(sound),
                        Err(e) => {
                            errors.push(t!(
                                "export-error-sound",
                                path = path.display().to_string(),
                                error = e.clone()
                            ));
                            media::Slot::Failed(e)
                        }
                    };
                    self.sounds.insert(path, slot);
                }
                Done::Waveform(version, peaks) => {
                    if self.making.as_ref().is_some_and(|(v, _)| *v == version) {
                        self.making = None;
                    }
                    if version == self.version {
                        self.waveform = Some((version, peaks));
                    }
                }
            }
        }

        for sound in &placed {
            if self.sounds.contains_key(&sound.path) {
                continue;
            }
            let path = sound.path.clone();
            let video = sound.video;
            let revision = sound.revision;
            let sender = self.sender.clone();
            let ctx = ctx.clone();
            let request = audio::workers().request(move || {
                let result = brick_background::guarded(
                    || {
                        if video {
                            audio::decode_video(&path)
                        } else {
                            audio::decode(&path)
                        }
                    },
                    Err,
                );
                let result = result.map(Arc::new);
                let _ = sender.send(Done::Sound(path, revision, result));
                ctx.request_repaint();
            });
            self.sounds
                .insert(sound.path.clone(), media::Slot::loading(request));
        }
        self.loading = placed
            .iter()
            .any(|p| matches!(self.sounds.get(&p.path), Some(media::Slot::Loading { .. })));
        let ready: Vec<Placed> = placed
            .into_iter()
            .filter(|p| matches!(self.sounds.get(&p.path), Some(media::Slot::Ready(_))))
            .collect();
        if ready != self.mixed {
            let sources = ready
                .iter()
                .filter_map(|p| {
                    let sound = self.sounds.get(&p.path)?.ready()?.clone();
                    Some(audio::Source {
                        sound,
                        offset: p.offset,
                        gain: f32::from(p.volume) / 100.0,
                        cut: Some(p.cut.clone()),
                    })
                })
                .collect();
            self.mixed = ready;
            self.mix = Mix { sources };
            self.version += 1;
            self.waveform = None;
            self.making = None;
        }
        // Keep one waveform job queued at a time, for the latest mix.
        if self.making.is_some() || self.loading || self.waveform.is_some() || self.mix.is_empty() {
            return;
        }
        let version = self.version;
        let mix = self.mix.clone();
        let sender = self.sender.clone();
        let ctx = ctx.clone();
        let request = audio::workers().request(move || {
            // An empty waveform still ends the job, so the next mix can start.
            let peaks = brick_background::guarded(|| mix.peaks(), |_| Default::default());
            let _ = sender.send(Done::Waveform(version, Arc::new(peaks)));
            ctx.request_repaint();
        });
        self.making = Some((version, request));
    }

    /// Whether there is anything to hear.
    fn has_sound(&self) -> bool {
        !self.mix.is_empty()
    }

    /// Whether sounds are still being read.
    fn is_loading(&self) -> bool {
        self.loading
    }

    /// The waveform of the mix, once it is made.
    fn waveform(&self) -> Option<Arc<Peaks>> {
        self.waveform
            .as_ref()
            .filter(|(version, _)| *version == self.version)
            .map(|(_, peaks)| peaks.clone())
    }

    /// Plays `cue`, or stops with `None`. Asking for what already plays
    /// changes nothing, unless the mix changed since.
    fn follow(&mut self, cue: Option<media::Cue>) {
        if cue == self.cue && (cue.is_none() || self.played == self.version) {
            return;
        }
        self.cue = cue;
        self.played = self.version;
        let Some(cue) = cue else {
            self.player.stop();
            return;
        };
        let fps = self.fps.max(1);
        let segment = Segment {
            from: audio::frames_at_rate(cue.from as i64, fps),
            len: audio::frames_at_rate(cue.frames as i64, fps).max(0) as u64,
            looping: cue.looping,
            started: cue.started,
        };
        self.player.play(self.mix.clone(), segment);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shot(shot: usize) -> ShotId {
        ShotId { scene: 0, shot }
    }

    fn take(shot: usize, start: usize, len: usize) -> Part {
        Part::Take {
            take: self::shot(shot).take(1),
            start,
            len,
        }
    }

    #[test]
    fn takes_are_as_wide_as_they_play_and_shots_left_out_are_gaps() {
        // 100 points: a gap of 28, and 72 for 6 frames, 12 a frame.
        let parts = [take(0, 0, 2), Part::Missing(shot(1)), take(2, 2, 4)];
        let strip = Strip::new(&parts, 6, egui::Rangef::new(0.0, 100.0));
        let edges: Vec<(f32, f32)> = strip.spans.iter().map(|s| (s.left, s.right)).collect();
        assert_eq!(edges, [(0.0, 24.0), (24.0, 52.0), (52.0, 100.0)]);
        assert_eq!(strip.x_of(0), 6.0);
        assert_eq!(strip.x_of(2), 58.0);
        assert_eq!(strip.frame_at(13.0), Some(1));
        assert_eq!(strip.frame_at(99.0), Some(5));
        // Over a shot left out, the frame after it.
        assert_eq!(strip.frame_at(30.0), Some(2));
        // Past either end, the first or last frame.
        assert_eq!(strip.frame_at(-5.0), Some(0));
        assert_eq!(strip.frame_at(150.0), Some(5));
        assert_eq!(strip.part_at_frame(3), Some(2));
    }

    #[test]
    fn pressing_a_shot_left_out_shows_it_and_leaves_the_playhead() {
        use crate::camera::{Capture, Original};
        let dir = tempfile::tempdir().unwrap();
        let mut project = Project::create(
            &dir.path().join("Film"),
            "Film",
            crate::project::FrameRate::default(),
        )
        .unwrap();
        let scene = project.add_scene("One").unwrap();
        let mut ids = Vec::new();
        for name in ["Wide", "Close", "Insert"] {
            ids.push(project.add_shot(scene, name).unwrap());
        }
        for &id in [ids[0], ids[2]].iter() {
            let take = project.add_take(id).unwrap();
            for at in 0..2 {
                let capture = Capture {
                    orientation: Default::default(),
                    full: Original {
                        extension: "cr3".into(),
                        data: vec![1; 8],
                    },
                    high_res: vec![1; 4],
                };
                project.add_frame_now(take, at, &capture, None).unwrap();
            }
            project.set_chosen_take(id, Some(take.take)).unwrap();
        }
        // The close up has no take chosen, so the film leaves it out.
        let plan = Plan::new(&project, Scope::Film);
        assert!(matches!(plan.parts[1], Part::Missing(id) if id == ids[1]));

        let ctx = egui::Context::default();
        let mut preview = Preview::default();
        let mut time = 0.0;
        // Draws the filmstrip once, giving back what it asks for and the
        // area it was drawn at the top of.
        let mut pass = |preview: &mut Preview, events| {
            time += 0.05;
            let input = egui::RawInput {
                time: Some(time),
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 720.0))),
                events,
                ..Default::default()
            };
            let (mut action, mut area) = (None, Rect::NOTHING);
            let mut output = ctx.run_ui(input, |ui| {
                area = ui.available_rect_before_wrap();
                action = preview.filmstrip(ui, &project, &plan, 24, &mut Vec::new());
            });
            output.textures_delta.clear();
            (action, area)
        };
        let (_, area) = pass(&mut preview, Vec::new());
        let strip = Strip::new(&plan.parts, plan.frames.len(), area.x_range());
        let y = area.top() + STRIP_HEIGHT / 2.0;
        let middle = |span: &Span| Pos2::new(f32::midpoint(span.left, span.right), y);

        let [hover, press, release] = crate::ui_test::click(middle(&strip.spans[1]));
        pass(&mut preview, hover);
        assert_eq!(pass(&mut preview, press).0, None);
        // Held down on it, the playhead stays where it is.
        assert_eq!(preview.position, 0);
        assert_eq!(
            pass(&mut preview, release).0,
            Some(Action::ShowShot(ids[1]))
        );
        assert_eq!(preview.position, 0);

        // Pressed on a take, the playhead goes to the frame there (EX11).
        let [hover, press, release] = crate::ui_test::click(middle(&strip.spans[2]));
        pass(&mut preview, hover);
        pass(&mut preview, press);
        pass(&mut preview, release);
        assert_eq!(strip.part_at_frame(preview.position), Some(2));
    }

    #[test]
    fn shots_left_out_never_crowd_out_the_takes() {
        let parts: Vec<Part> = (0..10)
            .map(|i| Part::Missing(shot(i)))
            .chain([take(10, 0, 5)])
            .collect();
        let strip = Strip::new(&parts, 5, egui::Rangef::new(0.0, 100.0));
        let last = strip.spans.last().unwrap();
        assert_eq!((last.left, last.right), (50.0, 100.0));
        // A gap at the end leads back to the last frame.
        let parts = [take(0, 0, 2), Part::Missing(shot(1))];
        let strip = Strip::new(&parts, 2, egui::Rangef::new(0.0, 100.0));
        assert_eq!(strip.frame_at(90.0), Some(1));
        // With nothing to play there is no frame to move to.
        let strip = Strip::new(&[Part::Missing(shot(0))], 0, egui::Rangef::new(0.0, 100.0));
        assert_eq!(strip.frame_at(50.0), None);
    }

    fn ms(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    #[test]
    fn playback_follows_the_clock_and_starts_over_at_the_end() {
        // 12 fps: a frame every 83.3 ms.
        assert_eq!(play_position(2, ms(0), 12, 10, false), Some((2, false)));
        assert_eq!(play_position(2, ms(84), 12, 10, false), Some((3, false)));
        assert_eq!(play_position(2, ms(667), 12, 10, false), None);
        // Looping goes on from the first frame, not from where it started.
        assert_eq!(play_position(8, ms(250), 12, 10, true), Some((1, true)));
        assert_eq!(play_position(0, ms(0), 12, 0, true), None);
    }

    #[test]
    fn decodes_the_frame_shown_first_then_its_neighbors() {
        assert_eq!(around(5, 100).take(3).collect::<Vec<_>>(), [5, 6, 4]);
        assert_eq!(around(0, 2).collect::<Vec<_>>(), [0, 1]);
        assert!(ahead(1) >= 8);
        assert_eq!(ahead(24), 36);
    }

    #[test]
    fn stand_ins_for_a_thumbnail_are_its_nearest_frames_in_the_take() {
        assert_eq!(near(3, 10, 2).collect::<Vec<_>>(), [2, 4, 1, 5]);
        assert_eq!(near(0, 3, 4).collect::<Vec<_>>(), [1, 2]);
    }

    #[test]
    fn thumbnails_fill_their_cell() {
        // A wide image is cut at its sides, a tall one at top and bottom.
        let wide = cover(3.0, 1.5);
        assert_eq!((wide.left(), wide.right()), (0.25, 0.75));
        let tall = cover(0.75, 1.5);
        assert_eq!((tall.top(), tall.bottom()), (0.25, 0.75));
        assert_eq!(
            cover(1.5, 1.5),
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0))
        );
    }

    #[test]
    fn changing_the_export_selection_finishes_only_the_current_mix() {
        let dir = tempfile::tempdir().unwrap();
        let rate = crate::project::FrameRate::try_from(12).unwrap();
        let mut project = Project::create(&dir.path().join("Film"), "Film", rate).unwrap();
        let scene = project.add_scene("Scene").unwrap();
        for index in 0..4 {
            let id = project.add_shot(scene, &format!("Shot {index}")).unwrap();
            let staged = dir.path().join("line.wav");
            let mut samples = vec![8192; 96_000];
            // The prefix before the cut should never be heard.
            samples[..4000].fill(0);
            std::fs::write(&staged, audio::wav(audio::RATE, 1, &samples)).unwrap();
            project.add_audio_clip(id, &staged, "line.wav", 0).unwrap();
        }
        let all = Plan {
            parts: (0..4).map(|i| take(i, 12 * i, 12)).collect(),
            ..Plan::default()
        };
        let last = Plan {
            parts: vec![take(3, 12, 12)],
            ..Plan::default()
        };
        let mut film = FilmAudio::default();
        let mut errors = Vec::new();
        let ctx = egui::Context::default();
        for _ in 0..16 {
            film.update(&ctx, &project, &all, &mut errors);
            film.update(&ctx, &project, &last, &mut errors);
        }
        let start = std::time::Instant::now();
        while film.waveform().is_none() {
            assert!(errors.is_empty(), "{errors:?}");
            assert!(
                start.elapsed() < std::time::Duration::from_secs(10),
                "mix stalled"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
            film.update(&ctx, &project, &last, &mut errors);
        }
        assert_eq!(film.sounds.len(), 1);
        assert_eq!(film.mix.sources.len(), 1);
        assert!(film.making.is_none());
        let mut out = [0.0; 4];
        film.mix.add_to(i64::from(audio::RATE) - 1, &mut out);
        assert_eq!(&out[..2], &[0., 0.]);
        assert!((out[2] - 0.25).abs() < 0.001);
    }

    #[test]
    fn each_shots_audio_starts_with_its_take_and_stops_at_its_end() {
        use crate::project::{Clip, FrameRate};

        let dir = tempfile::tempdir().unwrap();
        let rate = FrameRate::try_from(12).unwrap();
        let mut project = Project::create(&dir.path().join("Film"), "Film", rate).unwrap();
        let scene = project.add_scene("Scene").unwrap();
        let first = project.add_shot(scene, "One").unwrap();
        let second = project.add_shot(scene, "Two").unwrap();
        let staged = dir.path().join("line.wav");
        std::fs::write(&staged, audio::wav(audio::RATE, 1, &[0; 16])).unwrap();
        let file = project
            .add_audio_clip(second, &staged, "line.wav", 3)
            .unwrap();
        let clip = project
            .shot(second)
            .unwrap()
            .audio()
            .clip(&file)
            .unwrap()
            .clone();
        project
            .set_audio_clip(second, Clip { volume: 50, ..clip })
            .unwrap();
        let plan = Plan {
            parts: vec![
                Part::Take {
                    take: first.take(1),
                    start: 0,
                    len: 24,
                },
                Part::Take {
                    take: second.take(1),
                    start: 24,
                    len: 12,
                },
            ],
            ..Plan::default()
        };
        let second_at = |frames: i64| audio::frames_at_rate(frames, 12);
        assert_eq!(
            arrange(&project, &plan),
            [Placed {
                path: project.audio_path(second, &file),
                revision: (
                    project.shot(second).unwrap().key(),
                    project.shot(second).unwrap().media_version(&file)
                ),
                // Frame 3 of the second shot, which starts two seconds in.
                offset: second_at(24 + 2),
                volume: 50,
                cut: second_at(24)..second_at(36),
                video: false,
            }]
        );
        // Muted sounds are not heard (AU5).
        let clip = project
            .shot(second)
            .unwrap()
            .audio()
            .clip(&file)
            .unwrap()
            .clone();
        project
            .set_audio_clip(
                second,
                Clip {
                    heard: false,
                    ..clip
                },
            )
            .unwrap();
        assert!(arrange(&project, &plan).is_empty());
    }
}
