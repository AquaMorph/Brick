//! The Audio tab's details at the right: the reference video's picture at
//! the playhead, and under it the selected sound's settings (AU3-AU6).

use super::*;
use crate::controls::{SWITCH_SIZE, paint_switch};

/// The most of the details' height the reference video's preview takes.
pub(super) const PREVIEW_SHARE: f32 = 0.5;

/// The frames before and after a sound a frame field offers.
pub(super) const FRAME_RANGE: std::ops::RangeInclusive<i32> = -99_999..=99_999;

impl AudioTab {
    /// The selected sound's settings, under the reference video's picture
    /// at the playhead and the chart of mouths (AU3-AU6, AU18).
    pub(super) fn details(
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
                Some((Slot::Loading { .. }, progress)) => Some(progress),
                _ => None,
            };
            let status = match media.video() {
                None | Some((Slot::Loading { .. }, _)) => Some(t!("reference-reading")),
                Some((Slot::Failed(e), _)) => Some(e.clone()),
                Some((Slot::Ready(_), _)) => None,
            };
            let picture = media.picture(&ctx, self.timeline.playhead);
            // As wide as the details, as tall as the video's shape makes it,
            // to half their height (AU17).
            let aspect = picture
                .as_ref()
                .map_or(16.0 / 9.0, eframe::egui::TextureHandle::aspect_ratio);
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
                    let text = status.unwrap_or_else(|| media.no_picture(self.timeline.playhead));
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
            ui.label(dim(t!("frame-number", frame = self.timeline.playhead + 1)));
            ui.add_space(10.0);
            ui.separator();
            ui.add_space(6.0);
        }

        let selected = match &self.selected {
            Some(Item::Clip(file)) => audio.clip(file).cloned().map(Selection::Clip),
            Some(Item::Reference) => audio.reference.clone().map(Selection::Reference),
            None => None,
        };
        // The chart scrolls with the settings under it, so a small window
        // has room for them.
        theme::scroll_panel(ui, |ui| {
            if !audio.is_empty() {
                self.mouth_chart(ui, audio, changes);
            }
            match selected {
                Some(Selection::Clip(clip)) => self.clip_details(ui, media, clip, fps, changes),
                Some(Selection::Reference(reference)) => {
                    self.reference_details(ui, media, reference, fps, changes);
                }
                // Never what is selected on the timeline.
                Some(Selection::Character(..)) | None => {
                    ui.label(dim(t!("audio-select-hint")));
                }
            }
        });
    }

    /// An audio file's details: its name and length, its waveform, where it
    /// sits in the shot, and how loud it plays (AU3, AU5, AU6).
    fn clip_details(
        &mut self,
        ui: &mut egui::Ui,
        media: &ShotMedia,
        clip: Clip,
        fps: u32,
        changes: &mut Vec<Change>,
    ) {
        let slot = media.sound(&SoundKey::Clip(clip.file.clone()));
        let sound = match slot {
            Some(Slot::Ready(sound)) => Some(sound.clone()),
            _ => None,
        };
        let len = sound
            .as_ref()
            .map(|sound| frames_of(sound.frames() as u64, fps));
        let status = match slot {
            Some(Slot::Ready(_)) => Status::Length(len.unwrap_or(0)),
            Some(Slot::Failed(e)) => Status::Failed(e.clone()),
            _ => Status::Reading,
        };
        let mut edited = clip.clone();
        if header(
            ui,
            Icon::Waveform,
            &clip.file,
            &status,
            edited.heard,
            fps,
            t!("audio-remove"),
        ) {
            changes.push(Change::RemoveClip(clip.file.clone()));
        }
        ui.add_space(12.0);
        let item = Item::Clip(clip.file.clone());
        let peaks = sound.as_ref().map(|sound| sound.peaks());
        let audible = edited.heard && (self.solo.is_empty() || self.solo.contains(&item));
        self.overview(ui, peaks, edited.frame, len, edited.volume, audible, None);
        placement(ui, &mut edited.frame, len);
        level(
            ui,
            t!("audio-heard"),
            t!("audio-heard-hint"),
            &mut edited.heard,
            &mut edited.volume,
        );
        if edited != clip {
            self.hold(Selection::Clip(edited), changes);
        }
    }

    /// The reference video's details: its name and length, the waveform of
    /// its own audio, where it sits in the shot, and whether its audio is
    /// heard and how loud (AU3-AU6).
    fn reference_details(
        &mut self,
        ui: &mut egui::Ui,
        media: &ShotMedia,
        reference: Reference,
        fps: u32,
        changes: &mut Vec<Change>,
    ) {
        let status = match media.video() {
            Some((Slot::Ready(video), _)) => Status::Length(video.len()),
            Some((Slot::Failed(e), _)) => Status::Failed(e.clone()),
            _ => Status::Reading,
        };
        let len = match &status {
            Status::Length(frames) => Some(*frames),
            _ => None,
        };
        let mut edited = reference.clone();
        if header(
            ui,
            Icon::Film,
            &reference.file,
            &status,
            edited.audio,
            fps,
            t!("audio-remove-reference"),
        ) {
            changes.push(Change::RemoveReference);
        }
        ui.add_space(12.0);
        // Why its audio can't be heard, where its waveform would be.
        let (peaks, note) = match media.sound(&SoundKey::Reference(reference.file.clone())) {
            Some(Slot::Ready(sound)) if sound.frames() == 0 => {
                (None, Some(t!("audio-reference-no-sound")))
            }
            Some(Slot::Ready(sound)) => (Some(sound.peaks()), None),
            Some(Slot::Failed(e)) => (None, Some(t!("audio-reference-silent", error = e.clone()))),
            Some(Slot::Loading { .. }) | None => (None, Some(t!("audio-reading"))),
        };
        let audible =
            edited.audio && (self.solo.is_empty() || self.solo.contains(&Item::Reference));
        self.overview(ui, peaks, edited.frame, len, edited.volume, audible, note);
        placement(ui, &mut edited.frame, len);
        level(
            ui,
            t!("audio-its-audio"),
            t!("audio-its-audio-hint"),
            &mut edited.audio,
            &mut edited.volume,
        );
        if edited != reference {
            self.hold(Selection::Reference(edited), changes);
        }
    }

    /// The whole sound's waveform, at the volume it plays, brick red while
    /// it is heard and faint while it is not, with the playhead across it
    /// where the shot's playhead falls within it. Pressing or dragging on
    /// it moves the playhead there, hearing each frame, as on the ruler
    /// (AU13). `note` is shown in place of a waveform it doesn't have.
    #[allow(clippy::too_many_arguments)]
    fn overview(
        &mut self,
        ui: &mut egui::Ui,
        peaks: Option<&Peaks>,
        start: i32,
        len: Option<usize>,
        volume: u16,
        audible: bool,
        note: Option<String>,
    ) {
        let (area, response) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), OVERVIEW_HEIGHT),
            Sense::click_and_drag(),
        );
        let painter = ui.painter_at(area);
        painter.rect_filled(area, 0.0, theme::surface());
        // The line a sound as loud as can be played reaches, top and bottom.
        let wave = area.shrink2(Vec2::new(0.0, 8.0));
        for y in [wave.top(), wave.bottom()] {
            painter.hline(
                area.x_range(),
                y,
                Stroke::new(1.0, theme::border().gamma_multiply(0.7)),
            );
        }
        painter.hline(
            area.x_range(),
            wave.center().y,
            Stroke::new(1.0, theme::border()),
        );
        let len = len.filter(|&len| len > 0);
        match (peaks, len) {
            (Some(peaks), Some(len)) if !peaks.is_empty() => {
                let gain = f32::from(volume) / 100.0;
                let seconds = peaks.seconds() as f32;
                let color = if audible {
                    theme::brick_hover()
                } else {
                    theme::text_dim().gamma_multiply(0.35)
                };
                // Where turning it up makes it louder than can be played,
                // so it clips, its columns are capped in the text color.
                let clipped = if audible { theme::text() } else { color };
                let half_height = wave.height() / 2.0;
                let width = COLUMN - 1.0;
                let mut x = wave.left();
                while x < wave.right() {
                    let at = |x: f32| (x - wave.left()) / wave.width() * seconds;
                    let peak = peaks.between(at(x).into(), at(x + COLUMN).into()) * gain;
                    let half = (peak.min(1.0) * half_height).max(0.5);
                    let column = x + COLUMN / 2.0;
                    let (top, bottom) = (wave.center().y - half, wave.center().y + half);
                    painter.vline(column, top..=bottom, Stroke::new(width, color));
                    if peak > 1.0 {
                        let stroke = Stroke::new(width, clipped);
                        painter.vline(column, top..=(top + CLIP_CAP), stroke);
                        painter.vline(column, (bottom - CLIP_CAP)..=bottom, stroke);
                    }
                    x += COLUMN;
                }
                // The playhead, where it falls within the sound.
                let first = i64::from(start) - 1;
                let at_frame =
                    |index: f32| wave.left() + (index - first as f32) / len as f32 * wave.width();
                let playhead = self.timeline.playhead as i64;
                if (first..first + len as i64).contains(&playhead) {
                    let x = at_frame(playhead as f32 + 0.5);
                    painter.vline(x, area.y_range(), Stroke::new(2.0, theme::text()));
                }
                // The frame under the pointer, to press on.
                let pointer = response
                    .interact_pointer_pos()
                    .or_else(|| response.hover_pos());
                let under = pointer.map(|pointer| {
                    let offset = ((pointer.x - wave.left()) / wave.width() * len as f32)
                        .floor()
                        .clamp(0.0, len as f32 - 1.0) as i64;
                    first + offset
                });
                if let Some(index) = under {
                    if !response.is_pointer_button_down_on() {
                        painter.vline(
                            at_frame(index as f32 + 0.5),
                            area.y_range(),
                            Stroke::new(1.0, theme::text_dim()),
                        );
                    }
                    if let Ok(index) = usize::try_from(index) {
                        // A click quick enough to be let go within one
                        // frame is never seen held down.
                        if response.is_pointer_button_down_on() || response.clicked() {
                            self.scrub_to(ui, index);
                        }
                        response
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(format!(
                                "{}\n{}",
                                t!("frame-number", frame = index + 1),
                                t!("audio-overview-hint")
                            ));
                    }
                }
            }
            _ => {
                painter.text(
                    area.center(),
                    Align2::CENTER_CENTER,
                    note.unwrap_or_else(|| t!("audio-reading")),
                    FontId::proportional(12.5),
                    theme::text_dim(),
                );
            }
        }
    }
}

/// Height of a sound's waveform in its details.
const OVERVIEW_HEIGHT: f32 = 64.0;

/// Width of each column of a waveform in a sound's details.
const COLUMN: f32 = 3.0;

/// Length of the caps marking where a waveform in a sound's details clips.
const CLIP_CAP: f32 = 3.0;

/// Width of the labels at the left of the rows in a sound's details.
const LABEL_WIDTH: f32 = 112.0;

/// Width of the field a volume is typed in, at the right of its slider.
const VALUE_WIDTH: f32 = 56.0;

/// Whether a sound is read yet, and how long it is in frames.
enum Status {
    Reading,
    Length(usize),
    Failed(String),
}

/// A sound's heading: a tile marking its kind, lit while it is heard, its
/// name, its format and length, and a button to remove it named `remove`.
/// Returns whether that button was clicked.
fn header(
    ui: &mut egui::Ui,
    icon: Icon,
    file: &str,
    status: &Status,
    heard: bool,
    fps: u32,
    remove: String,
) -> bool {
    let mut removed = false;
    ui.horizontal_top(|ui| {
        let (tile, _) = ui.allocate_exact_size(Vec2::splat(TILE), Sense::hover());
        ui.painter().rect_filled(tile, 0.0, theme::surface());
        ui.painter().rect_stroke(
            tile,
            0.0,
            Stroke::new(1.0, theme::border()),
            egui::StrokeKind::Inside,
        );
        let mark = if heard {
            theme::brick_hover()
        } else {
            theme::text_dim()
        };
        icon.paint(
            ui.painter(),
            Rect::from_center_size(tile.center(), Vec2::splat(20.0)),
            mark,
        );
        ui.add_space(4.0);
        let width = (ui.available_width() - BUTTON_HEIGHT - 8.0).max(80.0);
        ui.allocate_ui_with_layout(
            Vec2::new(width, TILE),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing.y = 3.0;
                ui.add(egui::Label::new(RichText::new(file).strong().size(17.0)).truncate());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if let Some(format) = std::path::Path::new(file)
                        .extension()
                        .and_then(|e| e.to_str())
                    {
                        badge(ui, &format.to_uppercase());
                    }
                    let text = match status {
                        Status::Reading => dim(t!("audio-reading")),
                        Status::Length(frames) => dim(t!(
                            "audio-length",
                            length = format_duration(*frames, fps),
                            frames = *frames
                        )),
                        Status::Failed(e) => RichText::new(e).color(theme::brick_hover()),
                    };
                    ui.add(egui::Label::new(text.size(12.0)).truncate());
                });
            },
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
            removed = ui
                .add(ToolButton::icon(Icon::Trash, remove))
                .on_hover_text(keymap::hint(
                    ui.ctx(),
                    Command::AudioRemove,
                    t!("audio-remove-hint"),
                ))
                .clicked();
        });
    });
    removed
}

/// Size of the tile at the left of a sound's heading.
const TILE: f32 = 40.0;

/// A small bordered tag naming a sound's format.
fn badge(ui: &mut egui::Ui, text: &str) {
    egui::Frame::new()
        .stroke(Stroke::new(1.0, theme::border()))
        .inner_margin(egui::Margin::symmetric(4, 0))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(10.0).strong().color(theme::text()));
        });
}

/// A heading in small capitals above a card of rows.
fn section(ui: &mut egui::Ui, title: String, content: impl FnOnce(&mut egui::Ui)) {
    ui.add_space(16.0);
    ui.label(crate::direct::section_title(&title));
    ui.add_space(6.0);
    egui::Frame::new()
        .fill(theme::background())
        .stroke(Stroke::new(1.0, theme::border()))
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 6.0;
            content(ui);
        });
}

/// A row with `label` at its left, dimmed while it is not `enabled`, and
/// `control` after it.
fn row(ui: &mut egui::Ui, label: String, enabled: bool, control: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.set_min_height(BUTTON_HEIGHT);
        let color = if enabled {
            theme::text_dim()
        } else {
            theme::text_dim().gamma_multiply(0.5)
        };
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(LABEL_WIDTH, BUTTON_HEIGHT), Sense::hover());
        let galley =
            ui.painter()
                .layout_no_wrap(label, egui::TextStyle::Body.resolve(ui.style()), color);
        let at = Pos2::new(rect.left(), rect.center().y - galley.size().y / 2.0);
        ui.painter().with_clip_rect(rect).galley(at, galley, color);
        control(ui);
    });
}

/// Where a sound sits in the shot: the frame it starts on, which can be
/// before the shot's first, and the frame it ends on once it is read (AU3).
fn placement(ui: &mut egui::Ui, frame: &mut i32, len: Option<usize>) {
    // The frames at the right of the card, in a column with the volume
    // field below.
    let size = [VALUE_WIDTH, BUTTON_HEIGHT - 6.0];
    section(ui, t!("audio-placement"), |ui| {
        row(ui, t!("audio-starts"), true, |ui| {
            at_right(ui, |ui| {
                ui.add_sized(
                    size,
                    egui::DragValue::new(frame).range(FRAME_RANGE).speed(0.2),
                )
                .on_hover_text(t!("audio-starts-hint"));
            });
        });
        if let Some(len) = len.filter(|&len| len > 0) {
            row(ui, t!("audio-ends"), true, |ui| {
                let end = i64::from(*frame) + len as i64 - 1;
                at_right(ui, |ui| {
                    ui.add_sized(size, egui::Label::new(dim(end.to_string())))
                        .on_hover_text(t!("audio-ends-hint"));
                });
            });
        }
    });
}

/// Lays out `content` from the right of the row.
fn at_right(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui)) {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), content);
}

/// Whether a sound is heard, a switch named `heard_label`, and how loud
/// it plays, from 0% to 200%, back to as recorded on a double click on its
/// slider (AU5, AU6).
fn level(
    ui: &mut egui::Ui,
    heard_label: String,
    heard_hint: String,
    heard: &mut bool,
    volume: &mut u16,
) {
    section(ui, t!("audio-level"), |ui| {
        let on = *heard;
        let (rect, response) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), BUTTON_HEIGHT),
            Sense::click(),
        );
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, &heard_label)
        });
        let lit = response.hovered();
        let color = if lit {
            theme::text()
        } else {
            theme::text_dim()
        };
        let galley = ui.painter().layout_no_wrap(
            heard_label,
            egui::TextStyle::Body.resolve(ui.style()),
            color,
        );
        let at = Pos2::new(rect.left(), rect.center().y - galley.size().y / 2.0);
        ui.painter().galley(at, galley, color);
        let track = Rect::from_center_size(
            Pos2::new(rect.right() - SWITCH_SIZE.x / 2.0, rect.center().y),
            SWITCH_SIZE,
        );
        paint_switch(ui, track, response.id, on, lit);
        if response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(heard_hint)
            .clicked()
        {
            *heard = !on;
        }
        row(ui, t!("volume"), on, |ui| {
            ui.add_enabled_ui(on, |ui| volume_slider(ui, volume));
        });
    });
}

/// How loud a sound plays, a slider marked at 100%, as recorded, where a
/// double click returns it, beside a field to type it in (AU6).
fn volume_slider(ui: &mut egui::Ui, volume: &mut u16) {
    theme::slider_rail(ui);
    let gap = ui.spacing().item_spacing.x;
    ui.spacing_mut().slider_width = (ui.available_width() - VALUE_WIDTH - gap).max(40.0);
    let slider = egui::Slider::new(volume, 0..=MAX_VOLUME)
        .show_value(false)
        .trailing_fill(true);
    let response = ui
        .add(slider)
        .interact(Sense::click())
        .on_hover_text(t!("audio-volume-hint"))
        .on_disabled_hover_text(t!("audio-volume-left-out-hint"));
    // A tick above and below the rail at 100%, the middle of the range.
    let tick = response.rect.center().x;
    let rail = response.rect.center().y;
    let reach = response.rect.height() / 2.0;
    let color = if ui.is_enabled() {
        theme::text_dim()
    } else {
        theme::border()
    };
    for (from, to) in [
        (rail - reach - 4.0, rail - reach),
        (rail + reach, rail + reach + 4.0),
    ] {
        ui.painter().vline(tick, from..=to, Stroke::new(1.0, color));
    }
    if response.double_clicked() {
        *volume = DEFAULT_VOLUME;
    }
    ui.add_sized(
        [VALUE_WIDTH, BUTTON_HEIGHT - 6.0],
        egui::DragValue::new(volume)
            .range(0..=MAX_VOLUME)
            .speed(0.5)
            .suffix("%")
            .custom_parser(parse_percent),
    )
    .on_hover_text(t!("audio-header-volume-hint"));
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
