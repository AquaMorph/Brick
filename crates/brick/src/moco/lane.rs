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

/// The selected keys dragged along their lanes to other frames, or up or
/// down to other positions (MC4, MC25).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Drag {
    /// Which of the keys the pointer has.
    grabbed: usize,
    /// Where the pointer was when the drag started.
    origin: Pos2,
    pub(super) keys: Moving,
    /// How many frames they have moved.
    by: i64,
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
            let mut marks = Vec::new();
            for &axis in &shown {
                let lane = Rect::from_min_size(
                    Pos2::new(left, top),
                    Vec2::new(width - HEADER_WIDTH, self.lane_height),
                );
                self.lane(
                    ui, lane, axis, saved, moco, movers, left, &mut marks, changes,
                );
                rows.push((axis, lane));
                top += self.lane_height + LANE_GAP;
            }
            self.drag_keys(ui, saved, axes, movers.rig, changes);
            self.drag_marquee(ui, &marks);
            #[cfg(test)]
            {
                self.drawn = marks;
            }

            let hovered = self.timeline.hovered(ui, clip, left).filter(|_| {
                self.drag.is_none()
                    && self.lane_drag.is_none()
                    && self.marquee.is_none()
                    && !self.curves.dragging()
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
            self.coverage_header(ui, coverage, span.end());
        });
        self.timeline.scrolled(&output);
    }

    /// An axis's lane: a line as high as the axis's position, frame by
    /// frame, over a band beneath it, and its keys on it, each marked by
    /// its fade, whose places are added to `marks`. A click on the lane
    /// selects the axis and moves the playhead there, a double click adds a
    /// key there, and a drag draws a box around keys. A click on a key
    /// selects it, and a drag moves it and those selected with it (MC3, MC4,
    /// MC24).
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
        marks: &mut Vec<(KeyId, Pos2)>,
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
        self.lane_clicked(ui, &background, axis, moco, movers, left, changes);

        let keys = moco.keys(axis.id);
        if keys.is_empty() {
            self.start_marquee(ui, &background);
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
        self.paint_past(&painter, lane, axis, left, y);
        let mut on_curve = false;
        if !self.several()
            && let Some([from, to]) = self.interval(moco, axis.id)
        {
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
        self.start_marquee(ui, &background);
        background.on_hover_text(if on_curve {
            t!("curve-lane-hint")
        } else {
            t!("moco-lane-hint")
        });

        let unit = MotorUnit::for_axis(axis, movers.rig);
        // The keys in view, over the line.
        let reach = KEY_SIZE * 2.0;
        let chosen = match &self.drag {
            Some(drag) => keys::ids(&drag.keys.to),
            None => self.chosen(),
        };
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
            let id = (axis.id, key.frame);
            marks.push((id, center));
            let shown = selected && self.key == Some(key.frame);
            let fill = if chosen.contains(&id) {
                theme::brick_hover()
            } else if response.hovered() {
                theme::text()
            } else {
                theme::text_dim()
            };
            paint_key(&painter, center, key.fade, fill, shown);
            if response.clicked() {
                if keys::adding(ui) {
                    self.toggle_key(axis.id, key.frame);
                    self.timeline.go_to(key.frame as usize - 1);
                } else {
                    self.select(axis.id, key.frame);
                }
            }
            if response.secondary_clicked() && !chosen.contains(&id) {
                self.select(axis.id, key.frame);
            }
            response.context_menu(|ui| self.key_menu(ui, axis.id, moco, changes));
            if response.drag_started()
                && let Some(origin) = ui.input(|i| i.pointer.press_origin())
            {
                self.start_drag(saved, id, origin);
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

    /// Starts dragging the selected keys from `key`, selecting it alone first
    /// unless it is one of them (MC25).
    fn start_drag(&mut self, saved: &ShotMoco, key: KeyId, origin: Pos2) {
        let chosen = self.chosen();
        let chosen = if chosen.contains(&key) {
            chosen
        } else {
            [key].into()
        };
        self.pick(chosen, Some(key));
        self.drop_held();
        self.marquee = None;
        let keys = self.chosen_keys(saved);
        let grabbed = (keys.iter()).position(|(axis, k)| (*axis, k.frame) == key);
        self.drag = grabbed.map(|grabbed| Drag {
            grabbed,
            origin,
            keys: Moving {
                from: keys.clone(),
                to: keys,
            },
            by: 0,
        });
    }

    /// Gives a drag up, with the key it started on selected and the playhead
    /// back on it. Returns whether there was one.
    pub(super) fn cancel_drag(&mut self) -> bool {
        let Some(drag) = self.drag.take() else {
            return false;
        };
        if let Some((axis, key)) = drag.keys.from.get(drag.grabbed) {
            self.axis = Some(*axis);
            self.key = Some(key.frame);
            self.timeline.go_to(key.frame as usize - 1);
        }
        true
    }

    /// Follows the pointer with the keys being dragged, along their lanes to
    /// other frames, never onto another key, and up or down to other
    /// positions, only one of the two for several keys or while Shift is
    /// held; once let go it is one change (MC4, MC25).
    fn drag_keys(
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
        let several = drag.keys.from.len() > 1;
        if let Some(pointer) = ui.ctx().pointer_latest_pos() {
            let mut delta = pointer - drag.origin;
            // A slip of the hand while retiming a move must not change where
            // it puts the rig.
            if several || ui.input(|i| i.modifiers.shift) {
                delta = lane_timeline::one_axis(delta);
            }
            let from = &drag.keys.from;
            // Alone, a key stops at the ends.
            let mut by = (delta.x / zoom).round() as i64;
            if let [(_, key)] = from.as_slice() {
                let frame = i64::from(key.frame);
                by = by.clamp(
                    i64::from(*FRAMES.start()) - frame,
                    i64::from(*FRAMES.end()) - frame,
                );
            }
            let lift = -delta.y / (self.lane_height - 2.0 * LANE_PADDING);
            // Another key's frame is passed over, never landed on.
            let moved = [by, drag.by]
                .into_iter()
                .find_map(|by| Some((by, Moving::shifted(saved, from, by)?)));
            if let Some((by, moving)) = moved {
                drag.by = by;
                drag.keys = moving.lifted(axes, lift);
            }
        }
        let grabbed = drag.keys.to.get(drag.grabbed).copied();
        let Some((axis, key, shown)) = grabbed.and_then(|(id, key)| {
            let axis = axes.iter().find(|axis| axis.id == id)?;
            Some((id, key, axis))
        }) else {
            self.drag = None;
            return;
        };
        self.axis = Some(axis);
        self.key = Some(key.frame);
        if ui.input(|i| !i.pointer.primary_down()) {
            if let Some(drag) = self.drag.take() {
                self.pick(keys::ids(&drag.keys.to), Some((axis, key.frame)));
                changes.extend(drag.keys.change());
            }
            return;
        }
        let value = || format_value(shown, key.value, MotorUnit::for_axis(shown, rig).as_ref());
        let text = if several {
            let count = drag.keys.to.len();
            if drag.by == 0 {
                t!("moco-drag-keys-value", count = count, value = value())
            } else {
                t!(
                    "moco-drag-keys-frames",
                    count = count,
                    frames = drag.by.unsigned_abs(),
                    by = format!("{:+}", drag.by)
                )
            }
        } else {
            t!("moco-drag-tooltip", frame = key.frame, value = value())
        };
        self.timeline.playhead = key.frame as usize - 1;
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        egui::Tooltip::always_open(
            ui.ctx().clone(),
            ui.layer_id(),
            egui::Id::unique("moco_drag"),
            egui::PopupAnchor::Pointer,
        )
        .show(|ui| {
            ui.label(text);
        });
    }

    /// An axis's header, at the left of its lane, pinned as the timeline
    /// scrolls across: its name and moving it by hand. Clicking it selects
    /// the axis, a double click every key of it, and dragging it moves its lane among the others (MC2, MC3).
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
            self.deselect_keys();
            self.follow_frame(moco);
        }
        if response.double_clicked() {
            self.pick_axis_keys(axis.id, moco);
        }
        self.lane_drag = drag.or(self.lane_drag.take());
        let selected = self.axis == Some(axis.id);
        lane_timeline::paint_header(ui.painter(), row, selected, response.hovered());
        let mut hint = format!("{}\n{}", axis.name, t!("moco-header-hint"));
        // A DSLR's lens that has yet to be sent somewhere (C22).
        if axis.kind == AxisKind::Focus
            && movers.rig.reachable(axis, movers.cameras)
            && movers.rig.current(axis, movers.cameras).is_none()
        {
            hint = format!("{hint}\n{}", t!("moco-focus-unknown-hint"));
        }
        response.on_hover_text(hint);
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
