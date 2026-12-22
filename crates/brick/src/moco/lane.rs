//! The MOCO tab's timeline: the ruler, a lane for each axis of the rig with
//! its keys, the headers beside them, and dragging keys along them (MC3,
//! MC4).

use eframe::egui::{self, Align2, FontId, Pos2, Rect, Sense, Stroke, Vec2};

use super::*;
use crate::curves::fade_label;
use crate::lane_timeline::{MARKS_HEIGHT, RULER_HEIGHT};
use crate::lighting::{KEY_SIZE, paint_key};

/// Height of an axis's lane.
const LANE_HEIGHT: f32 = 88.0;

/// Space between lanes, and between the ruler and the first.
const LANE_GAP: f32 = 6.0;

/// Space above and below the line of a lane.
const LANE_PADDING: f32 = 10.0;

/// A key dragged along its lane to another frame, and up or down to
/// another position (MC4).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Drag {
    pub(super) axis: u32,
    /// The key as saved.
    pub(super) key: MocoKey,
    /// Where the pointer was when the drag started.
    pub(super) origin: Pos2,
    /// The key where it is dragged to.
    pub(super) moved: MocoKey,
}

impl MocoTab {
    /// Moves the playhead where `response` is pressed or dragged on the
    /// timeline. Pressing stops playback (MC3).
    fn scrub_with(&mut self, response: &egui::Response, left: f32) {
        if !response.is_pointer_button_down_on() {
            return;
        }
        let Some(pointer) = response.interact_pointer_pos() else {
            return;
        };
        self.timeline.playing = None;
        self.timeline.playhead = self.timeline.index_at(pointer.x, left);
    }

    /// The ruler and a lane for each axis, with the playhead across them
    /// and the key being dragged (MC3, MC4).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn lanes(
        &mut self,
        ui: &mut egui::Ui,
        saved: &ShotMoco,
        moco: &ShotMoco,
        axes: &[Axis],
        movers: Movers<'_>,
        fps: u32,
        span: Span,
        changes: &mut Vec<Change>,
    ) {
        let reach = self.timeline.reach(span.end(), fps);
        let scroll = self.timeline.scroll_area(ui);
        let height =
            RULER_HEIGHT + LANE_GAP + axes.len() as f32 * (LANE_HEIGHT + LANE_GAP) + MARKS_HEIGHT;
        let width = HEADER_WIDTH + reach as f32 * self.timeline.zoom;
        let output = scroll.show(ui, |ui| {
            let (area, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
            let left = area.left() + HEADER_WIDTH;
            let clip = ui.clip_rect();
            let below = Rect::from_min_max(Pos2::new(left, area.top() + RULER_HEIGHT), area.max);
            let mut top = below.top() + LANE_GAP;
            let mut rows = Vec::new();
            for axis in axes {
                let lane = Rect::from_min_size(
                    Pos2::new(left, top),
                    Vec2::new(width - HEADER_WIDTH, LANE_HEIGHT),
                );
                self.lane(ui, lane, axis, saved, moco, movers, left, changes);
                rows.push((axis, lane));
                top += LANE_HEIGHT + LANE_GAP;
            }
            self.drag_key(ui, saved, axes, movers.rig, changes);

            let hovered = self
                .timeline
                .hovered(ui, clip, left)
                .filter(|_| self.drag.is_none() && !self.curves.dragging());
            self.timeline
                .paint_marks(ui, area, below, left, (span.take, span.planned), hovered);
            // The ruler stays at the top as the lanes scroll under it.
            let ruler = Rect::from_min_size(
                Pos2::new(left, area.top().max(clip.top())),
                Vec2::new(width, RULER_HEIGHT),
            );
            let response = ui.interact(
                ruler,
                egui::Id::unique("moco_ruler"),
                Sense::click_and_drag(),
            );
            self.scrub_with(&response, left);
            self.timeline
                .paint_ruler(ui, ruler, fps, reach, left, hovered);
            response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(t!("lighting-ruler-hint"));
            for (axis, lane) in rows {
                if lane.bottom() > ruler.bottom() {
                    self.header(ui, lane, axis, moco, movers);
                }
            }
        });
        self.timeline.scrolled(&output);
    }

    /// An axis's lane: a line as high as the axis's position, frame by
    /// frame, over a band beneath it, and its keys on it, each marked by
    /// its fade. A click on the lane selects the axis and moves the
    /// playhead there, and a double click adds a key there. A click on a
    /// key selects it, and a drag moves it (MC3, MC4).
    #[allow(clippy::too_many_arguments)]
    fn lane(
        &mut self,
        ui: &mut egui::Ui,
        lane: Rect,
        axis: &Axis,
        saved: &ShotMoco,
        moco: &ShotMoco,
        movers: Movers<'_>,
        left: f32,
        changes: &mut Vec<Change>,
    ) {
        let zoom = self.timeline.zoom;
        let clip = ui.clip_rect();
        let selected = self.axis == Some(axis.id);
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
        let range = axis.range();
        let graph = lane.shrink2(Vec2::new(0.0, LANE_PADDING));
        let y = |value: f32| {
            let share = (value - range.start()) / (range.end() - range.start());
            graph.bottom() - share * graph.height()
        };
        let index_at = |x: f32| ((x - left) / zoom).max(0.0).floor() as usize;
        let key_x = |frame: u32| left + (frame as f32 - 0.5) * zoom;

        let background = ui.interact(
            lane.intersect(clip),
            egui::Id::unique(("moco_lane", axis.id)),
            Sense::click_and_drag(),
        );
        if background.clicked()
            && let Some(pointer) = background.interact_pointer_pos()
        {
            self.axis = Some(axis.id);
            self.key = None;
            self.timeline.playing = None;
            self.timeline.playhead = index_at(pointer.x);
        }
        if background.double_clicked()
            && let Some(pointer) = background.interact_pointer_pos()
        {
            self.timeline.playhead = index_at(pointer.x);
            changes.push(self.new_key(axis, moco, movers));
        }

        let keys = moco.keys(axis.id);
        if keys.is_empty() {
            background.on_hover_text(t!("moco-lane-hint"));
            painter.text(
                Pos2::new(clip.left().max(lane.left()) + 8.0, lane.top() + 6.0),
                Align2::LEFT_TOP,
                t!("moco-lane-empty"),
                FontId::proportional(11.0),
                theme::text_dim(),
            );
            return;
        }

        let center = |key: &MocoKey| Pos2::new(key_x(key.frame), y(key.value));
        let fill = theme::brick().gamma_multiply(0.18);
        curves::paint_track(
            &painter,
            graph.bottom(),
            keys.iter().map(|key| (center(key), key.fade, ())),
            |_, _, _| fill,
        );
        let mut on_curve = false;
        if let Some([from, to]) = self.interval(moco, axis.id) {
            let plot = curves::Plot {
                start: center(&from),
                end: center(&to),
            };
            painter.rect_filled(
                Rect::from_x_y_ranges(plot.start.x..=plot.end.x, lane.y_range()),
                0.0,
                theme::brick().gamma_multiply(0.12),
            );
            let mut fade = from.fade;
            on_curve = self.curves.lane(ui, &background, &painter, plot, &mut fade);
            // Keep the playhead on this interval until the drag threshold is met.
            if on_curve && background.is_pointer_button_down_on() {
                self.timeline.playing = None;
            }
            self.hold_fade(axis.id, from, fade);
        }
        background.on_hover_text(if on_curve {
            t!("curve-lane-hint")
        } else {
            t!("moco-lane-hint")
        });

        let unit = MotorUnit::for_axis(axis, movers.rig);
        // The keys in view, over the line.
        let reach = KEY_SIZE * 2.0;
        for key in keys {
            let center = center(key);
            if center.x < clip.left() - reach || center.x > clip.right() + reach {
                continue;
            }
            let response = ui.interact(
                Rect::from_center_size(center, Vec2::splat(KEY_SIZE * 2.0 + 6.0)).intersect(clip),
                egui::Id::unique(("moco_key", axis.id, key.frame)),
                Sense::click_and_drag(),
            );
            let shown = selected && self.key == Some(key.frame);
            let fill = if shown {
                theme::brick_hover()
            } else if response.hovered() {
                theme::text()
            } else {
                theme::text_dim()
            };
            paint_key(&painter, center, key.fade, fill, shown);
            if response.clicked() {
                self.select(axis.id, key.frame);
            }
            if response.drag_started()
                && let Some(origin) = ui.input(|i| i.pointer.press_origin())
                && let Some(saved) = saved.key(axis.id, key.frame)
            {
                self.held = None;
                self.axis = Some(axis.id);
                self.key = Some(key.frame);
                self.drag = Some(Drag {
                    axis: axis.id,
                    key: *saved,
                    origin,
                    moved: *saved,
                });
            }
            let tooltip = t!(
                "moco-key-tooltip",
                frame = key.frame,
                value = format_value(axis, key.value, unit.as_ref()),
                fade = fade_label(key.fade).0
            );
            response
                .on_hover_cursor(egui::CursorIcon::Grab)
                .on_hover_text(tooltip);
        }
    }

    /// Follows the pointer with the key being dragged, along its lane to
    /// other frames, never onto another key, and up or down to another
    /// position, only one of the two while Shift is held; once let go it is
    /// one change (MC4).
    fn drag_key(
        &mut self,
        ui: &egui::Ui,
        saved: &ShotMoco,
        axes: &[Axis],
        rig: &Rig,
        changes: &mut Vec<Change>,
    ) {
        let zoom = self.timeline.zoom;
        let Some(drag) = self.drag.as_mut() else {
            return;
        };
        let Some(axis) = axes.iter().find(|a| a.id == drag.axis) else {
            self.drag = None;
            return;
        };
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
            let range = axis.range();
            let graph = LANE_HEIGHT - 2.0 * LANE_PADDING;
            let lift = -delta.y / graph * (range.end() - range.start());
            let frame = (i64::from(drag.key.frame) + by)
                .clamp(i64::from(*FRAMES.start()), i64::from(*FRAMES.end()));
            let frame = u32::try_from(frame).unwrap_or(drag.key.frame);
            // Another key's frame is passed over, never landed on.
            if frame == drag.key.frame || saved.key(drag.axis, frame).is_none() {
                drag.moved.frame = frame;
            }
            drag.moved.value = axis.clamp(drag.key.value + lift);
        }
        let drag = *drag;
        self.key = Some(drag.moved.frame);
        if ui.input(|i| !i.pointer.primary_down()) {
            self.drag = None;
            if drag.moved != drag.key {
                changes.push(Change::Put {
                    axis: drag.axis,
                    from: Some(drag.key.frame),
                    key: drag.moved,
                });
            }
            return;
        }
        self.timeline.playhead = drag.moved.frame as usize - 1;
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        egui::Tooltip::always_open(
            ui.ctx().clone(),
            ui.layer_id(),
            egui::Id::unique("moco_drag"),
            egui::PopupAnchor::Pointer,
        )
        .show(|ui| {
            ui.label(t!(
                "moco-drag-tooltip",
                frame = drag.moved.frame,
                value = format_value(
                    axis,
                    drag.moved.value,
                    MotorUnit::for_axis(axis, rig).as_ref()
                )
            ));
        });
    }

    /// An axis's header, at the left of its lane, pinned as the timeline
    /// scrolls across: its name, where it is at the playhead, and whether
    /// the rig can move it now. Clicking it selects the axis (MC2, MC3).
    fn header(
        &mut self,
        ui: &egui::Ui,
        lane: Rect,
        axis: &Axis,
        moco: &ShotMoco,
        movers: Movers<'_>,
    ) {
        let row = Rect::from_min_size(
            Pos2::new(ui.clip_rect().left(), lane.top()),
            Vec2::new(HEADER_WIDTH, lane.height()),
        );
        let response = ui.interact(
            row,
            egui::Id::unique(("moco_header", axis.id)),
            Sense::click(),
        );
        if response.clicked() {
            self.axis = Some(axis.id);
            self.key = None;
        }
        let selected = self.axis == Some(axis.id);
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
        let name_y = row.top() + lane_timeline::HEADER_NAME_Y;
        painter.text(
            Pos2::new(row.left() + 12.0, name_y),
            Align2::LEFT_CENTER,
            axis.name.as_str(),
            FontId::proportional(13.0),
            theme::text(),
        );
        let at = match moco.value(axis.id, self.playhead_frame()) {
            Some(value) => {
                format_value(axis, value, MotorUnit::for_axis(axis, movers.rig).as_ref())
            }
            None => t!("moco-axis-unkeyed"),
        };
        painter.text(
            Pos2::new(row.left() + 12.0, name_y + 22.0),
            Align2::LEFT_CENTER,
            at,
            FontId::proportional(12.0),
            theme::text_dim(),
        );
        if !movers.rig.reachable(axis, movers.cameras) {
            painter.text(
                Pos2::new(row.left() + 12.0, name_y + 42.0),
                Align2::LEFT_CENTER,
                match axis.kind {
                    AxisKind::Focus => t!("moco-axis-unreachable"),
                    AxisKind::Motor => t!("moco-motor-unreachable"),
                },
                FontId::proportional(11.0),
                theme::text_dim(),
            );
        }
        response.on_hover_text(t!("moco-header-hint"));
    }
}
