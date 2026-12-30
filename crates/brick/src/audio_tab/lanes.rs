//! The Audio tab's timeline: the ruler, the mix's waveform pinned under it,
//! a lane for the reference video and for each audio file, and the headers
//! beside them (AU3, AU5-AU7, AU13, AU15, AU17).

use brick_project::Character;

use super::*;

/// Width of the volume field in a lane's header (AU3).
const VOLUME_WIDTH: f32 = 48.0;

/// The number in a volume typed by the user, with or without its percent
/// sign, so "80%" reads back as 80 and a negative number as 0.
pub(super) fn parse_percent(text: &str) -> Option<f64> {
    let digits: String = text.chars().filter(char::is_ascii_digit).collect();
    let number: f64 = digits.parse().ok()?;
    Some(if text.trim_start().starts_with('-') {
        0.0
    } else {
        number
    })
}

/// Height of the mix's band, pinned under the ruler.
pub(super) const MIX_HEIGHT: f32 = 52.0;

/// A sound being dragged along the timeline (AU3).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Drag {
    pub(super) item: Item,
    /// The frame it started on.
    pub(super) from: i32,
    /// Where the pointer was when the drag started.
    pub(super) origin: f32,
    /// The frame it starts on where it is dragged to.
    pub(super) to: i32,
}

impl AudioTab {
    /// Moves the playhead where `response` is pressed or dragged on the
    /// timeline: pressing pauses playback until it is let go, and every
    /// frame dragged over is heard (AU3, AU13).
    pub(super) fn scrub_with(&mut self, ui: &egui::Ui, response: &egui::Response, left: f32) {
        if !response.is_pointer_button_down_on() {
            return;
        }
        let Some(pointer) = response.interact_pointer_pos() else {
            return;
        };
        self.scrub_to(ui, self.timeline.index_at(pointer.x, left));
    }

    /// Moves the playhead to `index` while the pointer is pressed or
    /// dragged there: pressing pauses playback until it is let go, and
    /// every frame dragged over is heard (AU13).
    pub(super) fn scrub_to(&mut self, ui: &egui::Ui, index: usize) {
        if ui.input(|i| i.pointer.any_pressed()) {
            if self.timeline.playing.take().is_some() {
                self.resume = true;
            }
            if self.resume {
                self.timeline.playhead = index;
            } else {
                self.hear(index);
            }
        } else if index != self.timeline.playhead {
            self.hear(index);
        }
    }

    /// The ruler, the mix's waveform pinned under it, and a lane for the
    /// reference video and for each audio file, with the playhead across
    /// them (AU3, AU7, AU13).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn lanes(
        &mut self,
        ui: &mut egui::Ui,
        lanes: &[Lane],
        media: &Media,
        audio: &ShotAudio,
        fps: u32,
        span: Span,
        changes: &mut Vec<Change>,
    ) {
        // The lanes and the bands as they are while one is dragged.
        let mut lanes = lanes.to_vec();
        LaneDrag::arrange(&mut self.lane_drag, &mut lanes, |lane, item| {
            lane.0 == *item
        });
        let lanes = lanes.as_slice();
        // A band for each character, or the one the first is marked on.
        let mut bands: Vec<Option<&Character>> = if audio.characters.is_empty() {
            vec![None]
        } else {
            audio.characters.iter().map(Some).collect()
        };
        LaneDrag::arrange(&mut self.band_drag, &mut bands, |band, id| {
            band.is_some_and(|character| character.id == *id)
        });
        let reach = self.timeline.reach(span.frames(), fps);
        let pinned = RULER_HEIGHT + MIX_HEIGHT + LANE_GAP;
        let selected = (lanes.iter())
            .position(|(item, _, _)| self.selected.as_ref() == Some(item))
            .map(|at| {
                let top = pinned
                    + bands.len() as f32 * MOUTHS_HEIGHT
                    + at as f32 * (self.lane_height + LANE_GAP);
                top..top + self.lane_height
            });
        let scroll = self.timeline.scroll_area(ui, selected, pinned);
        let height = RULER_HEIGHT
            + MIX_HEIGHT
            + bands.len() as f32 * MOUTHS_HEIGHT
            + LANE_GAP
            + lanes.len() as f32 * (self.lane_height + LANE_GAP)
            + MARKS_HEIGHT;
        let width = HEADER_WIDTH + reach as f32 * self.timeline.zoom;
        let output = scroll.show(ui, |ui| {
            let (area, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
            // The timeline starts after the header column.
            let left = area.left() + HEADER_WIDTH;
            let clip = ui.clip_rect();
            // Pressing or dragging where there is no sound moves the
            // playhead, as on the ruler.
            let below = Rect::from_min_max(Pos2::new(left, area.top() + RULER_HEIGHT), area.max);
            let background = ui.interact(
                below,
                egui::Id::unique("audio_timeline"),
                Sense::click_and_drag(),
            );
            self.scrub_with(ui, &background, left);

            // The mouths right under the mix, in line with what they are
            // marked for (AU18).
            let mouths_top = below.top() + MIX_HEIGHT;
            for (place, &character) in bands.iter().enumerate() {
                let band = Rect::from_min_size(
                    Pos2::new(left, mouths_top + place as f32 * MOUTHS_HEIGHT),
                    Vec2::new(width, MOUTHS_HEIGHT),
                );
                self.mouth_band(ui, band, character, span.frames(), left, changes);
            }
            let lanes_top = mouths_top + bands.len() as f32 * MOUTHS_HEIGHT + LANE_GAP;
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

            let hovered = self.timeline.hovered(ui, clip, left).filter(|_| {
                self.drag.is_none()
                    && self.mouth_drag.is_none()
                    && self.lane_drag.is_none()
                    && self.band_drag.is_none()
            });
            self.timeline
                .paint_marks(ui, area, below, left, (span.take, span.planned), hovered);
            // The ruler stays at the top as the lanes scroll under it.
            let ruler = Rect::from_min_size(
                Pos2::new(left, area.top().max(clip.top())),
                Vec2::new(width, RULER_HEIGHT),
            );
            self.ruler(ui, ruler, fps, reach, left, hovered);
            self.headers(
                ui, lanes, &bands, audio, mouths_top, lanes_top, ruler, mix, changes,
            );
            let places = (lanes_top, self.lane_height + LANE_GAP, lanes.len());
            if let Some((item, to)) =
                LaneDrag::follow(&mut self.lane_drag, ui, places, mix.bottom())
            {
                changes.push(Change::MoveLane(item, to));
            }
            let places = (mouths_top, MOUTHS_HEIGHT, bands.len());
            if let Some((character, to)) =
                LaneDrag::follow(&mut self.band_drag, ui, places, mix.bottom())
            {
                changes.push(Change::Character(CharacterChange::Reorder {
                    character,
                    to,
                }));
            }
        });
        self.timeline.scrolled(&output);
    }

    /// The ruler: the seconds labeled as far apart as they fit, a tick on
    /// every frame and their numbers where frames are wide enough, and the
    /// playhead's frame. Pressing or dragging on it moves the playhead
    /// (AU3, AU13).
    pub(super) fn ruler(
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
        self.timeline
            .paint_ruler(ui, rect, fps, reach, left, hovered);
        response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(t!("audio-ruler-hint"));
    }

    /// A lane with a sound on it, dragged along to change where it starts
    /// (AU3).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn sound_lane(
        &mut self,
        ui: &mut egui::Ui,
        lane: Rect,
        item: &Item,
        frame: i32,
        len: Option<usize>,
        audio: &ShotAudio,
        media: &Media,
        fps: u32,
        left: f32,
        changes: &mut Vec<Change>,
    ) {
        let dragging = self.drag.as_ref().filter(|d| d.item == *item);
        let frame = dragging.map_or(frame, |d| d.to);
        let len = len.unwrap_or(fps.max(1) as usize);
        let start = left + (frame - 1) as f32 * self.timeline.zoom;
        let bar = Rect::from_x_y_ranges(
            start..=(start + len as f32 * self.timeline.zoom).max(start + 2.0),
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
            let zoom = self.timeline.zoom;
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
                let moved = ((pointer.x - drag.origin) / self.timeline.zoom).round() as i32;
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
    /// across: a header for the mix and the mouths, and for each lane its sound's name,
    /// volume, and mute and solo buttons (AU5, AU15). Clicking a lane's
    /// header selects its sound, and dragging it moves the lane among the
    /// others (AU3).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn headers(
        &mut self,
        ui: &mut egui::Ui,
        lanes: &[Lane],
        bands: &[Option<&Character>],
        audio: &ShotAudio,
        mouths_top: f32,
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
        let speaker = self.speaker(audio);
        for (place, &character) in bands.iter().enumerate() {
            let row = column(Rect::from_min_size(
                Pos2::new(left, mouths_top + place as f32 * MOUTHS_HEIGHT),
                Vec2::new(HEADER_WIDTH, MOUTHS_HEIGHT),
            ));
            if row.bottom() > shown_from {
                let picked = character.is_some() && character.map(|c| c.id) == speaker;
                self.mouth_header(ui, row, shown_from, character, picked);
            }
        }
        for (item, _, _) in lanes {
            let row = column(Rect::from_min_size(
                Pos2::new(left, top),
                Vec2::new(HEADER_WIDTH, self.lane_height),
            ));
            top += self.lane_height + LANE_GAP;
            if row.bottom() <= shown_from {
                continue;
            }
            self.lane_header(ui, row, item, audio, shown_from, changes);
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
    /// buttons unless its top is above `shown_from` (AU5, AU15).
    pub(super) fn lane_header(
        &mut self,
        ui: &mut egui::Ui,
        row: Rect,
        item: &Item,
        audio: &ShotAudio,
        shown_from: f32,
        changes: &mut Vec<Change>,
    ) {
        let buttons = row.top() >= shown_from;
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
        let in_view = lane_timeline::header_in_view(row, shown_from);
        let response = ui.interact(in_view, id, Sense::click_and_drag());
        let drag = LaneDrag::start(ui, &response, item.clone(), row);
        if response.clicked() || drag.is_some() {
            self.selected = Some(item.clone());
        }
        self.lane_drag = drag.or(self.lane_drag.take());
        let painter = ui.painter();
        lane_timeline::paint_header(painter, row, selected, response.hovered());
        let text = if heard {
            theme::text()
        } else {
            theme::text_dim()
        };
        // Its kind and name on the upper row, cut short to fit.
        // The reference video is marked as one; an audio file needs no mark.
        let name_y = row.top() + lane_timeline::HEADER_NAME_Y;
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
        let mute_rect = lane_timeline::header_button(row, 0);
        let lower = mute_rect.center().y;
        if !buttons {
            painter.text(
                Pos2::new(row.right() - 10.0, lower),
                Align2::RIGHT_CENTER,
                format!("{volume}%"),
                FontId::proportional(11.0),
                theme::text_dim(),
            );
        }
        response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(t!("audio-header-hint"));
        // Its bottom edge resizes every lane, back to the default on a
        // double click (AU17).
        let height = self.resizing.unwrap_or(self.lane_height);
        self.resizing = lane_timeline::resize_edge(
            ui,
            egui::Id::unique(("audio_lane_edge", item.clone().name())),
            row,
            height,
            Remembered::default().lane_height,
            LANE_HEIGHTS,
        )
        .or(self.resizing);
        if !buttons {
            return;
        }
        let (mute_icon, mute_hint) = if heard {
            (Icon::Speaker, t!("audio-mute-hint"))
        } else {
            (Icon::Muted, t!("audio-unmute-hint"))
        };
        let mute = ToolButton::icon(mute_icon, t!("mute")).toggle(!heard);
        if ui.put(mute_rect, mute).on_hover_text(mute_hint).clicked() {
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
        // Its volume can be dragged or typed here as in its details, held
        // until let go so it is saved as one change (AU6).
        let field = Rect::from_min_max(
            Pos2::new(row.right() - 8.0 - VOLUME_WIDTH, lower - 10.0),
            Pos2::new(row.right() - 8.0, lower + 10.0),
        );
        let mut edited = volume;
        ui.scope(|ui| {
            ui.style_mut().override_font_id = Some(FontId::proportional(11.0));
            let value = egui::DragValue::new(&mut edited)
                .range(0..=MAX_VOLUME)
                .speed(0.5)
                .suffix("%")
                .custom_parser(parse_percent);
            ui.add_enabled_ui(heard, |ui| ui.put(field, value))
                .inner
                .on_hover_text(t!("audio-header-volume-hint"))
                .on_disabled_hover_text(t!("audio-volume-left-out-hint"));
        });
        if edited != volume {
            match item {
                Item::Reference => {
                    if let Some(reference) = audio.reference.clone() {
                        let held = Selection::Reference(Reference {
                            volume: edited,
                            ..reference
                        });
                        self.hold(held, changes);
                    }
                }
                Item::Clip(file) => {
                    if let Some(clip) = audio.clip(file).cloned() {
                        let held = Selection::Clip(Clip {
                            volume: edited,
                            ..clip
                        });
                        self.hold(held, changes);
                    }
                }
            }
        }
        let solo = ToolButton::icon(Icon::Headphones, t!("solo")).toggle(soloed);
        if ui
            .put(lane_timeline::header_button(row, 1), solo)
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
    pub(super) fn mix_band(
        &mut self,
        ui: &mut egui::Ui,
        band: Rect,
        peaks: Option<&Peaks>,
        fps: u32,
        left: f32,
    ) {
        let response = ui.interact(band, egui::Id::unique("audio_mix"), Sense::click_and_drag());
        self.scrub_with(ui, &response, left);
        let zoom = self.timeline.zoom;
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
/// Draws a waveform across `area`, in columns, each as loud as `peak`
/// says between its left and right, only where `clip` shows it.
pub(super) fn draw_waveform(
    painter: &egui::Painter,
    area: Rect,
    clip: Rect,
    color: Color32,
    peak: impl Fn(f32, f32) -> f32,
) {
    const COLUMN: f32 = 2.0;
    let half_height = area.height() / 2.0;
    let mut x = brick_audio::first_column(area.left(), clip.left(), COLUMN);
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
