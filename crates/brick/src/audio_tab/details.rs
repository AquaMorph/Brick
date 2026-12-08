//! The Audio tab's details at the right: the reference video's picture at
//! the playhead, and under it the selected sound's settings (AU3-AU6).

use super::*;

/// The most of the details' height the reference video's preview takes.
pub(super) const PREVIEW_SHARE: f32 = 0.5;

/// The frames before and after a sound a frame field offers.
pub(super) const FRAME_RANGE: std::ops::RangeInclusive<i32> = -99_999..=99_999;

impl AudioTab {
    /// The selected sound's settings, under the reference video's picture
    /// at the playhead (AU3-AU6).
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
                Some((Slot::Loading, progress)) => Some(progress),
                _ => None,
            };
            let status = match media.video() {
                None | Some((Slot::Loading, _)) => Some(t!("reference-reading")),
                Some((Slot::Failed(e), _)) => Some(e.clone()),
                Some((Slot::Ready(_), _)) => None,
            };
            let picture = media.picture(&ctx, self.timeline.playhead);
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
            ui.label(dim(t!("audio-frame", frame = self.timeline.playhead + 1)));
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

/// Whether a sound is read yet, and how long it is.
pub(super) fn sound_state(
    ui: &mut egui::Ui,
    slot: Option<&Slot<std::sync::Arc<audio::Sound>>>,
    fps: u32,
) {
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
pub(super) fn start_field(ui: &mut egui::Ui, frame: &mut i32) {
    ui.label(t!("audio-starts"));
    ui.add(egui::DragValue::new(frame).range(FRAME_RANGE).speed(0.2))
        .on_hover_text(t!("audio-starts-hint"));
    ui.end_row();
}

/// Whether a sound is part of the shot's audio, Heard or Left out (AU5).
pub(super) fn heard_field(ui: &mut egui::Ui, label: String, heard: &mut bool, hint: String) {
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
pub(super) fn volume_field(ui: &mut egui::Ui, volume: &mut u16, enabled: bool) {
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
