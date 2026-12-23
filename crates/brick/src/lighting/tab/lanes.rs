//! The Lighting tab's timeline: the ruler, a lane for each light with its
//! keys, the headers beside them, and dragging keys and boxes across them
//! (LT5, LT7, LT13, LT14).

use super::*;

/// Space above and below the band of a light's lane.
pub(super) const LANE_PADDING: f32 = 9.0;

/// Half the side of a key's mark on its lane.
pub(crate) const KEY_SIZE: f32 = 6.0;

/// The selected keys dragged along their lanes to other frames, and up or
/// down to other intensities, together (LT7, LT14).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Drag {
    /// The key the drag started on.
    pub(super) grabbed: KeyId,
    /// Where the pointer was when the drag started.
    pub(super) origin: Pos2,
    /// The keys dragged, as saved.
    pub(super) keys: Vec<(u32, Key)>,
    /// The keys where they are dragged to, in the same order.
    pub(super) moved: Vec<(u32, Key)>,
    /// How many frames they are moved by.
    pub(super) by: i64,
    /// How much intensity they are given or taken.
    pub(super) lift: f32,
}

/// A box dragged across the lanes, selecting the keys in it (LT13).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Marquee {
    /// Where the pointer was when the drag started.
    pub(super) origin: Pos2,
    /// The keys selected before, kept when Shift or Ctrl was held.
    pub(super) before: BTreeSet<KeyId>,
}

/// What a lane gives back once drawn: where its keys are, for a box to
/// select them, and the key a drag started on, with where.
#[derive(Default)]
pub(super) struct LaneOutput {
    pub(super) marks: Vec<(KeyId, Pos2)>,
    pub(super) grabbed: Option<(KeyId, Pos2)>,
}

impl LightingTab {
    /// Moves the playhead where `response` is pressed or dragged on the
    /// timeline. Pressing stops playback (LT9).
    pub(super) fn scrub_with(&mut self, response: &egui::Response, left: f32) {
        if !response.is_pointer_button_down_on() {
            return;
        }
        let Some(pointer) = response.interact_pointer_pos() else {
            return;
        };
        self.timeline.playing = None;
        self.timeline.playhead = self.timeline.index_at(pointer.x, left);
    }

    /// The ruler and a lane for each light, with the playhead across them,
    /// the keys being dragged, and the box being dragged across them (LT5,
    /// LT13).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn lanes(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        saved: &ShotLighting,
        lighting: &ShotLighting,
        fps: u32,
        span: Span,
        changes: &mut Vec<Change>,
    ) {
        let reach = self.timeline.reach(span.end(), fps);
        let scroll = self.timeline.scroll_area(ui);
        let lights = project.lights();
        let height = RULER_HEIGHT
            + LANE_GAP
            + lights.len() as f32 * (self.lane_height + LANE_GAP)
            + MARKS_HEIGHT;
        let width = HEADER_WIDTH + reach as f32 * self.timeline.zoom;
        let output = scroll.show(ui, |ui| {
            let (area, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
            let left = area.left() + HEADER_WIDTH;
            let clip = ui.clip_rect();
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

            let hovered = self.timeline.hovered(ui, clip, left).filter(|_| {
                self.drag.is_none() && self.marquee.is_none() && !self.curves.dragging()
            });
            self.timeline
                .paint_marks(ui, area, below, left, (span.take, span.planned), hovered);
            // The ruler stays at the top as the lanes scroll under it.
            let ruler = Rect::from_min_size(
                Pos2::new(left, area.top().max(clip.top())),
                Vec2::new(width, RULER_HEIGHT),
            );
            self.ruler(ui, ruler, fps, reach, left, hovered);
            self.headers(ui, project, lighting, lanes_top, ruler);
        });
        self.timeline.scrolled(&output);
    }

    /// The ruler, as the Audio tab's: seconds labeled as far apart as they
    /// fit, frames numbered where they are wide enough, and the playhead's
    /// frame. Pressing or dragging on it moves the playhead (LT5).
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
            egui::Id::unique("lighting_ruler"),
            Sense::click_and_drag(),
        );
        self.scrub_with(&response, left);
        self.timeline
            .paint_ruler(ui, rect, fps, reach, left, hovered);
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
    pub(super) fn light_lane(
        &mut self,
        ui: &mut egui::Ui,
        lane: Rect,
        light: &Light,
        lighting: &ShotLighting,
        left: f32,
        changes: &mut Vec<Change>,
    ) -> LaneOutput {
        let mut out = LaneOutput::default();
        let zoom = self.timeline.zoom;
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

        // The fade the editor shows, from key to key, tinted behind the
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

        let keys = lighting.keys(light.id);
        let keyed = !keys.is_empty();
        let center = |key: &Key| Pos2::new(key_x(key.frame), y(key.look.intensity));
        curves::paint_track(
            &painter,
            graph.bottom(),
            keys.iter().map(|key| (center(key), key.fade, key.look)),
            |a, b, t| color32(hue_of(&a.mix(&b, t))).gamma_multiply(0.55),
        );
        if !keyed && let Some(rest) = light.rest {
            let top = y(rest.intensity);
            painter.rect_filled(
                Rect::from_x_y_ranges(lane.x_range(), top..=graph.bottom()),
                0.0,
                color32(hue_of(&rest)).gamma_multiply(0.22),
            );
            painter.hline(lane.x_range(), top, Stroke::new(1.2, theme::text_dim()));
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

        let locked = self.locked.contains(&light.id);
        let mut on_curve = false;
        if !locked && let Some(gap) = gap {
            let plot = curves::Plot {
                start: center(&gap.from),
                end: center(&gap.to),
            };
            let mut fade = gap.from.fade;
            on_curve = self.curves.lane(ui, &background, &painter, plot, &mut fade);
            // Keep the playhead on this interval until the drag threshold is met.
            if on_curve && background.is_pointer_button_down_on() {
                self.timeline.playing = None;
            }
            if fade != gap.from.fade {
                self.hold(light.id, gap.from.frame, Key { fade, ..gap.from });
            }
        }
        let modifiers = ui.input(|i| i.modifiers);
        let adding = modifiers.shift || modifiers.command;
        if background.clicked()
            && let Some(pointer) = background.interact_pointer_pos()
        {
            self.selected = Some(light.id);
            if !adding || locked {
                self.deselect_keys();
            }
            self.timeline.playing = None;
            self.timeline.playhead = index_at(pointer.x);
        }
        if !locked
            && background.double_clicked()
            && let Some(pointer) = background.interact_pointer_pos()
        {
            self.timeline.playhead = index_at(pointer.x);
            changes.push(self.new_key(light, lighting));
        }
        if !self.curves.dragging()
            && background.drag_started_by(egui::PointerButton::Primary)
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
        if !locked
            && background.secondary_clicked()
            && let Some(pointer) = background.interact_pointer_pos()
        {
            self.selected = Some(light.id);
            self.timeline.playing = None;
            self.timeline.playhead = index_at(pointer.x);
        }
        if !locked {
            background.context_menu(|ui| self.lane_menu(ui, light, lighting, changes));
        }
        background.on_hover_text(if on_curve {
            t!("curve-lane-hint")
        } else if locked {
            t!("lighting-locked")
        } else {
            t!("lighting-lane-hint")
        });

        // The keys in view, over the band.
        let reach = KEY_SIZE * 2.0;
        let dragged: BTreeSet<KeyId> = self
            .drag
            .iter()
            .flat_map(|d| d.moved.iter().map(|(l, k)| (*l, k.frame)))
            .collect();
        for key in keys {
            let center = center(key);
            if center.x < clip.left() - reach || center.x > clip.right() + reach {
                continue;
            }
            if locked {
                paint_key(&painter, center, key.fade, theme::text_dim(), false);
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
                self.timeline.playing = None;
                self.timeline.playhead = key.frame as usize - 1;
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
    pub(super) fn key_menu(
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
        for (label, clip) in [(t!("copy"), Clip::Copy), (t!("cut"), Clip::Cut)] {
            if ui.button(label).clicked() {
                self.clips.push(clip);
                ui.ctx().request_repaint();
                ui.close();
            }
        }
        let remove = if self.picked.len() > 1 {
            t!("lighting-remove-keys")
        } else {
            t!("remove-key")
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
    pub(super) fn lane_menu(
        &mut self,
        ui: &mut egui::Ui,
        light: &Light,
        lighting: &ShotLighting,
        changes: &mut Vec<Change>,
    ) {
        if ui
            .button(t!(
                "lighting-add-key-here",
                frame = self.timeline.playhead + 1
            ))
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

    pub(super) fn select_light_keys_button(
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
    pub(super) fn start_drag(&mut self, saved: &ShotLighting, key: KeyId, origin: Pos2) {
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
    pub(super) fn drag_keys(
        &mut self,
        ui: &egui::Ui,
        project: &Project,
        saved: &ShotLighting,
        changes: &mut Vec<Change>,
    ) {
        let zoom = self.timeline.zoom;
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
                frames = drag.by.unsigned_abs(),
                by = format!("{:+}", drag.by),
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
    pub(super) fn drag_marquee(&mut self, ui: &egui::Ui, marks: &[(KeyId, Pos2)]) {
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
    pub(super) fn headers(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        lighting: &ShotLighting,
        lanes_top: f32,
        ruler: Rect,
    ) {
        let left = ui.clip_rect().left();
        let frame = self.playhead_frame();
        let mut top = lanes_top;
        let devices = project.dmx_devices();
        for light in project.lights() {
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
            let name_y = row.top() + lane_timeline::HEADER_NAME_Y;
            let swatch = Pos2::new(row.right() - 16.0, name_y);
            paint_swatch(painter, swatch, 7.0, look.as_ref());
            let off = self.follow && look.is_some() && self.silenced(light.id);
            let name_color = if off {
                theme::text_dim()
            } else {
                theme::text()
            };
            let summary = if off {
                t!("lighting-preview-off")
            } else {
                look.as_ref()
                    .map_or_else(|| output_short(light, devices), look_summary)
            };
            let lock = lane_timeline::header_button(row, 2);
            let label = |text, size, color, width| {
                let mut job = egui::text::LayoutJob::simple_singleline(
                    text,
                    FontId::proportional(size),
                    color,
                );
                job.wrap = egui::text::TextWrapping::truncate_at_width(width);
                ui.fonts_mut(|fonts| fonts.layout_job(job))
            };
            let left = row.left() + 12.0;
            let name = label(light.name.clone(), 12.5, name_color, swatch.x - 14.0 - left);
            painter.galley(
                Pos2::new(left, name_y - name.size().y / 2.0),
                name,
                name_color,
            );
            let right = row.right() - 8.0;
            let value = label(summary, 11.0, theme::text_dim(), right - lock.right() - 4.0);
            painter.galley(
                Pos2::new(
                    right - value.size().x,
                    lock.center().y - value.size().y / 2.0,
                ),
                value,
                theme::text_dim(),
            );
            response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(format!(
                    "{}\n{}",
                    output_summary(light, devices),
                    t!("lighting-header-hint")
                ));
            let mut controls = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt(("lighting_controls", light.id))
                    .max_rect(row),
            );
            controls.shrink_clip_rect(Rect::from_min_max(
                Pos2::new(row.left(), ruler.bottom()),
                row.max,
            ));
            self.lane_controls(&mut controls, light, look.is_some());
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

    fn lane_controls(&mut self, ui: &mut egui::Ui, light: &Light, controlled: bool) {
        let id = light.id;
        let row = ui.max_rect();
        let button = |ui: &mut egui::Ui, index, icon, active, name: String, hint: String| {
            let tool = ToolButton::icon(icon, format!("{} · {name}", light.name)).toggle(active);
            ui.place(lane_timeline::header_button(row, index), tool)
                .on_hover_text(hint)
                .on_disabled_hover_text(t!("lighting-uncontrolled"))
                .clicked()
        };
        ui.add_enabled_ui(controlled, |ui| {
            let muted = self.muted.contains(&id);
            let (icon, hint) = if muted {
                (Icon::EyeClosed, t!("lighting-unmute-hint"))
            } else {
                (Icon::Eye, t!("lighting-mute-hint"))
            };
            if button(ui, 0, icon, muted, t!("mute"), hint) && !self.muted.remove(&id) {
                self.muted.insert(id);
            }
            if button(
                ui,
                1,
                Icon::FilmLight,
                self.solo.contains(&id),
                t!("solo"),
                t!("lighting-solo-hint"),
            ) && !self.solo.remove(&id)
            {
                self.solo.insert(id);
            }
        });
        let locked = self.locked.contains(&id);
        let (icon, hint) = if locked {
            (Icon::Locked, t!("lighting-unlock-hint"))
        } else {
            (Icon::Unlocked, t!("lighting-lock-hint"))
        };
        if button(ui, 2, icon, locked, t!("lighting-lock"), hint) {
            self.toggle_lock(id);
        }
    }
}
/// A key's mark on its lane, its shape saying how it fades to the next, as
/// timing curves are marked: a square holding, a diamond going at an even
/// pace, a circle easing, and an hourglass on a curve of the user's own
/// (LT5). The key whose details show is ringed.
pub(crate) fn paint_key(
    painter: &egui::Painter,
    center: Pos2,
    fade: Fade,
    fill: Color32,
    ringed: bool,
) {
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
