//! The MOCO tab's timeline: the ruler, a lane for each axis of the rig with
//! its keys, the headers beside them, and dragging keys along them (MC3,
//! MC4).

use eframe::egui::{self, Align2, FontId, Pos2, Rect, Sense, Stroke, Vec2};

use super::coverage::COVERAGE_HEIGHT;
use super::*;
use crate::curves::fade_label;
use crate::lane_timeline::{MARKS_HEIGHT, RULER_HEIGHT};
use crate::lighting::{KEY_SIZE, paint_key};

/// Space between lanes, and between the ruler and the first.
const LANE_GAP: f32 = 6.0;

/// Space above and below the line of a lane.
const LANE_PADDING: f32 = 7.0;

/// A key dragged along its lane to another frame, and up or down to
/// another position (MC4).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Drag {
    pub(super) axis: u32,
    pub(super) key: MocoKey,
    /// Where the pointer was when the drag started.
    pub(super) origin: Pos2,
    pub(super) moved: MocoKey,
}

impl MocoTab {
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
        // As they are while one is dragged.
        let mut shown: Vec<&Axis> = axes.iter().collect();
        LaneDrag::arrange(&mut self.lane_drag, &mut shown, |axis, id| axis.id == *id);
        let reach = self.timeline.reach(span.end(), fps);
        let pinned = RULER_HEIGHT + COVERAGE_HEIGHT + LANE_GAP;
        let selected = (shown.iter().position(|axis| self.axis == Some(axis.id))).map(|at| {
            let top = pinned + at as f32 * (self.lane_height + LANE_GAP);
            top..top + self.lane_height
        });
        let scroll = self.timeline.scroll_area(ui, selected, pinned);
        let height = pinned + axes.len() as f32 * (self.lane_height + LANE_GAP) + MARKS_HEIGHT;
        let width = HEADER_WIDTH + reach as f32 * self.timeline.zoom;
        let output = scroll.show(ui, |ui| {
            let (area, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
            let left = area.left() + HEADER_WIDTH;
            let clip = ui.clip_rect();
            let below = Rect::from_min_max(Pos2::new(left, area.top() + RULER_HEIGHT), area.max);
            let lanes_top = area.top() + pinned;
            let mut top = lanes_top;
            let mut rows = Vec::new();
            for &axis in &shown {
                let lane = Rect::from_min_size(
                    Pos2::new(left, top),
                    Vec2::new(width - HEADER_WIDTH, self.lane_height),
                );
                self.lane(ui, lane, axis, saved, moco, movers, left, changes);
                rows.push((axis, lane));
                top += self.lane_height + LANE_GAP;
            }
            self.drag_key(ui, saved, axes, movers.rig, changes);

            let hovered = self.timeline.hovered(ui, clip, left).filter(|_| {
                self.drag.is_none() && self.lane_drag.is_none() && !self.curves.dragging()
            });
            self.timeline
                .paint_marks(ui, area, below, left, (span.take, span.planned), hovered);
            // The ruler stays at the top as the lanes scroll under it.
            let ruler = Rect::from_min_size(
                Pos2::new(left, area.top().max(clip.top())),
                Vec2::new(width, RULER_HEIGHT),
            );
            if self
                .timeline
                .ruler(ui, "moco_ruler", ruler, fps, reach, left, hovered)
            {
                self.timeline.playhead = self.timeline.playhead.min(*FRAMES.end() as usize - 1);
                self.follow_frame(moco);
            }
            // So does the bar under it, saying which frames are previewed.
            let coverage = Rect::from_min_size(
                ruler.left_bottom(),
                Vec2::new(ruler.width(), COVERAGE_HEIGHT),
            );
            self.coverage(ui, coverage, span.end(), moco);
            for (axis, lane) in rows {
                if lane.bottom() > coverage.bottom() || self.jog.uses(axis.id) {
                    self.header(ui, lane, coverage.bottom(), axis, moco, movers, changes);
                }
            }
            let places = (lanes_top, self.lane_height + LANE_GAP, axes.len());
            if let Some((axis, to)) =
                LaneDrag::follow(&mut self.lane_drag, ui, places, coverage.bottom())
            {
                changes.push(Change::MoveAxis { axis, to });
            }
            self.all_motors(ui, ruler, axes, moco, movers);
            self.coverage_header(ui, coverage, span.end(), axes, moco, movers);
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
        let key_x = |frame: u32| left + (frame as f32 - 0.5) * zoom;

        // The keys stay as they are while a preview records them.
        let sense = if self.previewing() {
            Sense::hover()
        } else {
            Sense::click_and_drag()
        };
        let background = ui.interact(
            lane.intersect(clip),
            egui::Id::unique(("moco_lane", axis.id)),
            sense,
        );
        if background.clicked()
            && let Some(pointer) = background.interact_pointer_pos()
        {
            self.axis = Some(axis.id);
            self.timeline.playing = None;
            self.timeline.playhead = self
                .timeline
                .index_at(pointer.x, left)
                .min(*FRAMES.end() as usize - 1);
            self.follow_frame(moco);
            if background.double_clicked() {
                changes.push(self.new_key(axis, moco, movers));
            }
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
                sense,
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
                delta = lane_timeline::one_axis(delta);
            }
            let by = (delta.x / zoom).round() as i64;
            let range = axis.range();
            let graph = self.lane_height - 2.0 * LANE_PADDING;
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
    /// scrolls across: its name and moving it by hand. Clicking it selects
    /// the axis, and dragging it moves its lane among the others (MC2, MC3).
    #[allow(clippy::too_many_arguments)]
    fn header(
        &mut self,
        ui: &mut egui::Ui,
        lane: Rect,
        top: f32,
        axis: &Axis,
        moco: &ShotMoco,
        movers: Movers<'_>,
        changes: &mut Vec<Change>,
    ) {
        let row = Rect::from_min_size(
            Pos2::new(ui.clip_rect().left(), lane.top()),
            Vec2::new(HEADER_WIDTH, lane.height()),
        );
        let response = ui.interact(
            lane_timeline::header_in_view(row, top),
            egui::Id::unique(("moco_header", axis.id)),
            Sense::click_and_drag(),
        );
        let drag = LaneDrag::start(ui, &response, axis.id, row);
        if response.clicked() || drag.is_some() {
            self.axis = Some(axis.id);
            self.follow_frame(moco);
        }
        self.lane_drag = drag.or(self.lane_drag.take());
        let selected = self.axis == Some(axis.id);
        lane_timeline::paint_header(ui.painter(), row, selected, response.hovered());
        response.on_hover_text(format!("{}\n{}", axis.name, t!("moco-header-hint")));
        // Under the ruler as the lanes scroll.
        let clip = Rect::from_min_max(Pos2::new(row.left(), top), row.max);
        self.lane_controls(ui, row, clip, axis, moco, movers, changes);
        if row.bottom() <= top {
            return;
        }
        // Its bottom edge resizes every lane, back to the default on a
        // double click (MC3).
        let height = self.resizing.unwrap_or(self.lane_height);
        self.resizing = lane_timeline::resize_edge(
            ui,
            egui::Id::unique(("moco_lane_edge", axis.id)),
            row,
            height,
            Remembered::default().lane_height,
            LANE_HEIGHTS,
        )
        .or(self.resizing);
    }
}
