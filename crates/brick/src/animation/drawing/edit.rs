//! Drawing and editing on the viewer with the drawing tools, and placing a
//! followed point by hand (AT29, AT30, AT35, AT38).

use std::sync::Arc;

use eframe::egui::{self, Pos2, Sense};

use crate::camera::Frame;
use crate::project::{Anchor, Drawing, Kind, Point, Preview, Project, TakeId};
use crate::track::Quality;

use super::AnimationTab;
use super::follow::{Followed, Setting, Source};
use super::geometry::Placement;
use super::geometry::{Path, distance_to, line_points, snap_angle, straight_curve};
use super::paint::{TARGET_REACH, handles, screen_ticks, trail_at};
use super::{Gesture, MIN_LENGTH, PICK_DISTANCE, STROKE_STEP, Showing, Tool, add, sub};

impl AnimationTab {
    /// Draws and changes the drawings with the pointer on the viewer, as
    /// the tool picked says (AT29, AT30), picks the point a drawing follows
    /// (AT35), and places it by hand (AT38).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn edit_on_viewer(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        take: TakeId,
        frames: &[u32],
        placement: Placement,
        showing: Showing,
        live: Option<&Arc<Frame>>,
    ) {
        let id = egui::Id::unique("animation_drawing_overlay");
        let response = ui.interact(placement.frame, id, Sense::click_and_drag());
        let Some(drawings) = self.drawings(project, take).cloned() else {
            return;
        };
        let hovered = response.hover_pos();
        self.drawing.pointer = hovered;
        if self.drawing.picking {
            if let Some(pos) = hovered {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
                // How well the point under the pointer can be followed, to
                // show before it is picked.
                let source = match showing {
                    Showing::Frame(number) => Some(Source::Frame(project.frame_path(
                        take,
                        number,
                        Preview::Low,
                    ))),
                    Showing::Live => live.map(|frame| Source::Live(Arc::clone(frame))),
                    Showing::Nothing => None,
                };
                if let Some(source) = source {
                    let at = placement.to_picture(pos);
                    self.drawing.follow.probe(ui.ctx(), source, at);
                }
            }
            // A spot with nothing to follow is not taken; the banner says
            // why.
            if response.clicked()
                && let Some(pos) = response.interact_pointer_pos()
                && self.pick_quality(placement, pos) != Some(Quality::Plain)
            {
                self.pick_point(
                    ui.ctx(),
                    project,
                    take,
                    frames,
                    placement.to_picture(pos),
                    showing,
                    live,
                );
            }
            return;
        }

        // The selected drawing, while it is shown.
        let selected = self
            .drawing
            .selected
            .and_then(|id| drawings.get(id))
            .filter(|d| !d.hidden && !drawings.hidden)
            .cloned();
        // The target of the point the selected drawing follows, on a
        // captured frame or in live view, which a drag places by hand
        // (AT38): the drawing, the frame, none in live view, and where the
        // point is.
        let target_at = |tab: &mut Self, pos: Pos2| -> Option<(u32, Option<u32>, Followed)> {
            let drawing = selected.as_ref()?;
            let number = match showing {
                Showing::Frame(number) => Some(number),
                Showing::Live if live.is_some() => None,
                Showing::Live | Showing::Nothing => return None,
            };
            let (_, followed) = tab.offset(drawing, take, frames, showing);
            let followed = followed?;
            (placement.to_screen(followed.point).distance(pos) <= TARGET_REACH)
                .then_some((drawing.id, number, followed))
        };
        // A frame's dot on the path the point takes, which a click shows
        // (AT38).
        let trail = selected
            .as_ref()
            .map_or_else(Vec::new, |d| self.trail(d, frames, showing));
        // What is under the pointer: a handle of the selected drawing, or
        // the topmost drawing shown.
        let handle_at = |tab: &mut Self, pos: Pos2| -> Option<(u32, usize)> {
            let drawing = selected.as_ref()?;
            let (offset, _) = tab.offset(drawing, take, frames, showing);
            handles(drawing)
                .into_iter()
                .map(|i| {
                    (
                        i,
                        placement
                            .to_screen(add(drawing.points[i], offset))
                            .distance(pos),
                    )
                })
                .filter(|(_, d)| *d <= PICK_DISTANCE)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(i, _)| (drawing.id, i))
        };
        // A tick between the selected path's keys, which a drag moves
        // along the path (AT33).
        let tick_at = |tab: &mut Self, pos: Pos2| -> Option<(u32, usize)> {
            let drawing = selected.as_ref()?;
            let (offset, _) = tab.offset(drawing, take, frames, showing);
            let (_, ticks) = screen_ticks(placement, drawing, offset)?;
            ticks
                .iter()
                .filter(|t| !t.key)
                .map(|t| (t.index, t.at.distance(pos)))
                .filter(|(_, d)| *d <= PICK_DISTANCE)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(i, _)| (drawing.id, i))
        };
        let drawing_at = |tab: &mut Self, pos: Pos2| -> Option<u32> {
            if drawings.hidden {
                return None;
            }
            drawings
                .items
                .iter()
                .rev()
                .filter(|d| !d.hidden)
                .find_map(|drawing| {
                    let (offset, _) = tab.offset(drawing, take, frames, showing);
                    let points: Vec<Pos2> = drawing
                        .points
                        .iter()
                        .map(|p| placement.to_screen(add(*p, offset)))
                        .collect();
                    let line = line_points(drawing.kind, &points);
                    let reach = PICK_DISTANCE + drawing.width / 2.0;
                    (distance_to(&line, pos) <= reach).then_some(drawing.id)
                })
        };

        self.drawing.hovered_tick = None;
        if let Some(pos) = hovered
            && self.drawing.gesture.is_none()
        {
            let target = target_at(self, pos).is_some();
            let handle = !target && handle_at(self, pos).is_some();
            let dot = (!target && !handle)
                .then(|| trail_at(placement, &trail, pos))
                .flatten();
            if !target && !handle && dot.is_none() {
                self.drawing.hovered_tick = tick_at(self, pos).map(|(_, i)| i);
            }
            let cursor = if target || handle || self.drawing.hovered_tick.is_some() {
                egui::CursorIcon::Grab
            } else if dot.is_some() {
                egui::CursorIcon::PointingHand
            } else if self.drawing.tool == Tool::Select {
                if drawing_at(self, pos).is_some() {
                    egui::CursorIcon::Move
                } else {
                    egui::CursorIcon::Default
                }
            } else {
                egui::CursorIcon::Crosshair
            };
            ui.ctx().set_cursor_icon(cursor);
            if let Some(index) = dot
                && let Some((_, followed)) = trail.iter().find(|(i, _)| *i == Some(index))
            {
                let frame = index + 1;
                let text = if followed.placed {
                    t!("drawing-trail-frame-placed", frame = frame)
                } else if followed.lost {
                    t!("drawing-trail-frame-lost", frame = frame)
                } else {
                    t!("drawing-trail-frame", frame = frame)
                };
                response.clone().on_hover_text_at_pointer(text);
            }
        }
        if matches!(self.drawing.gesture, Some(Gesture::Target { .. })) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }

        if response.drag_started()
            && let Some(origin) = ui.input(|i| i.pointer.press_origin())
        {
            let at = placement.to_picture(origin);
            if let Some((id, frame, followed)) = target_at(self, origin) {
                self.drawing.gesture = Some(Gesture::Target {
                    id,
                    frame,
                    grab: origin - placement.to_screen(followed.point),
                    at: followed.point,
                });
            } else if let Some((id, index)) = handle_at(self, origin) {
                self.drawing.gesture = Some(Gesture::Handle { id, index });
            } else if let Some((id, index)) = tick_at(self, origin)
                && let Some(ticks) = drawings.get(id).and_then(|d| d.ticks.as_ref())
            {
                self.drawing.gesture = Some(Gesture::Tick {
                    id,
                    index,
                    original: ticks.spacing,
                });
            } else if self.drawing.tool == Tool::Select {
                self.drawing.selected = drawing_at(self, origin);
                if let Some(id) = self.drawing.selected
                    && let Some(drawing) = drawings.get(id)
                {
                    self.drawing.gesture = Some(Gesture::Move {
                        id,
                        from: at,
                        original: drawing.points.clone(),
                    });
                    self.drawing.color = drawing.color;
                    self.drawing.width = drawing.width;
                }
            } else {
                let kind = match self.drawing.tool {
                    Tool::Pen => Kind::Stroke,
                    Tool::Line => Kind::Line,
                    _ => Kind::Curve,
                };
                let (color, width) = (self.drawing.color, self.drawing.width);
                if let Some(drawings) = self.drawings_mut(project, take) {
                    let id = drawings.next_id();
                    let points = match kind {
                        Kind::Curve => straight_curve(at, at),
                        _ => vec![at, at],
                    };
                    drawings.items.push(Drawing {
                        id,
                        kind,
                        color,
                        width,
                        hidden: false,
                        points,
                        ticks: None,
                        follow: Vec::new(),
                    });
                    // A new drawing shows, even with the others hidden.
                    drawings.hidden = false;
                    self.drawing.selected = Some(id);
                    self.drawing.gesture = Some(Gesture::Draw { id, from: at });
                }
            }
        }

        // The target follows the pointer, and is placed where it is let go,
        // as one change to undo (AT38).
        if let Some(Gesture::Target {
            id,
            frame,
            grab,
            at,
        }) = self.drawing.gesture
        {
            if response.dragged()
                && let Some(pos) = response.interact_pointer_pos()
            {
                let at = placement.to_picture(pos - grab);
                self.drawing.gesture = Some(Gesture::Target {
                    id,
                    frame,
                    grab,
                    at,
                });
            } else if response.drag_stopped() {
                self.drawing.gesture = None;
                match (frame, live) {
                    (Some(frame), _) => self.place_point(project, take, id, frame, at),
                    (None, Some(picture)) => {
                        let ctx = ui.ctx().clone();
                        self.set_in_live_view(
                            &ctx,
                            project,
                            take,
                            frames,
                            id,
                            at,
                            picture,
                            Setting::Place,
                        );
                    }
                    (None, None) => {}
                }
            }
        }

        if response.dragged()
            && let Some(pos) = response.interact_pointer_pos()
            && let Some(gesture) = self.drawing.gesture.clone()
        {
            let shift = ui.input(|i| i.modifiers.shift);
            let id = match gesture {
                Gesture::Draw { id, .. }
                | Gesture::Move { id, .. }
                | Gesture::Handle { id, .. }
                | Gesture::Tick { id, .. }
                | Gesture::Target { id, .. } => id,
            };
            let offset = drawings
                .get(id)
                .map_or([0.0, 0.0], |d| self.offset(d, take, frames, showing).0);
            let at = placement.to_picture(pos);
            let target = matches!(gesture, Gesture::Target { .. });
            let drawing = (!target)
                .then(|| self.drawings_mut(project, take).and_then(|d| d.get_mut(id)))
                .flatten();
            match (gesture, drawing) {
                (Gesture::Target { .. }, _) => {}
                (_, None) => self.drawing.gesture = None,
                (Gesture::Draw { from, .. }, Some(drawing)) => match drawing.kind {
                    Kind::Stroke => {
                        let last = drawing.points.last().copied().unwrap_or(from);
                        let moved = placement.to_screen(last).distance(pos);
                        if drawing.points.len() == 2 && drawing.points[0] == drawing.points[1] {
                            drawing.points[1] = at;
                        } else if moved >= STROKE_STEP {
                            drawing.points.push(at);
                        }
                    }
                    Kind::Line => {
                        let end = if shift {
                            let start = placement.to_screen(from);
                            placement.to_picture(snap_angle(start, pos))
                        } else {
                            at
                        };
                        drawing.points = vec![from, end];
                    }
                    Kind::Curve => drawing.points = straight_curve(from, at),
                },
                (Gesture::Move { from, original, .. }, Some(drawing)) => {
                    let by = sub(at, from);
                    drawing.points = original.iter().map(|p| add(*p, by)).collect();
                }
                (Gesture::Handle { index, .. }, Some(drawing)) => {
                    if let Some(point) = drawing.points.get_mut(index) {
                        *point = sub(at, offset);
                    }
                }
                (
                    Gesture::Tick {
                        index, original, ..
                    },
                    Some(drawing),
                ) => {
                    let path = screen_ticks(placement, drawing, offset).map(|(path, _)| path);
                    if let Some(path) = path.filter(|p| p.length() > 0.0)
                        && let Some(ticks) = drawing.ticks.as_mut()
                    {
                        let along = path.along(pos) / path.length();
                        let along = if ticks.reversed { 1.0 - along } else { along };
                        let time = index as f32 / ticks.spaces.max(1) as f32;
                        ticks.spacing = original.through(time, along);
                    }
                }
            }
        }

        if response.drag_stopped()
            && let Some(Gesture::Draw { id, .. }) = self.drawing.gesture.take()
        {
            // A drawing too small to see is taken for a slip.
            let too_small = self
                .drawings(project, take)
                .and_then(|d| d.get(id))
                .is_some_and(|d| {
                    let points: Vec<Pos2> =
                        d.points.iter().map(|p| placement.to_screen(*p)).collect();
                    Path::new(line_points(d.kind, &points)).length() < MIN_LENGTH
                });
            if too_small {
                self.remove_drawing(project, take, id);
            }
        }
        if !response.dragged() && !response.drag_started() {
            self.drawing.gesture = None;
        }

        // A double click on a target placed by hand follows the point there
        // again (AT38).
        if response.double_clicked()
            && let Some(pos) = response.interact_pointer_pos()
            && let Some((id, Some(frame), followed)) = target_at(self, pos)
            && followed.placed
        {
            self.unplace_point(project, take, id, Some(frame));
        }
        // A click on the target leaves everything as it is, one on a dot of
        // the path shows its frame, and one elsewhere picks the drawing
        // under it, or none.
        if response.clicked()
            && let Some(pos) = response.interact_pointer_pos()
            && target_at(self, pos).is_none()
        {
            if let Some(index) = trail_at(placement, &trail, pos) {
                self.show_frame(index);
                return;
            }
            self.drawing.selected = drawing_at(self, pos);
            if let Some(drawing) = self.drawing.selected.and_then(|id| drawings.get(id)) {
                self.drawing.color = drawing.color;
                self.drawing.width = drawing.width;
            }
        }
    }

    /// Makes the selected drawing follow the point picked at `at` on the
    /// picture (AT35). On a captured frame it is followed from there. In
    /// live view, which is never kept, it is found on the frame before the
    /// capture point and followed from there, or set on the frame the next
    /// capture takes.
    #[allow(clippy::too_many_arguments)]
    fn pick_point(
        &mut self,
        ctx: &egui::Context,
        project: &Project,
        take: TakeId,
        frames: &[u32],
        at: Point,
        showing: Showing,
        live: Option<&Arc<Frame>>,
    ) {
        self.drawing.stop_picking();
        let Some(id) = self.drawing.selected else {
            return;
        };
        let Some(drawing) = self
            .drawings(project, take)
            .and_then(|d| d.get(id))
            .cloned()
        else {
            return;
        };
        // Picking never moves the drawing.
        let (shift, _) = self.offset(&drawing, take, frames, showing);
        match showing {
            Showing::Frame(number) => {
                if let Some(drawing) = self.drawings_mut(project, take).and_then(|d| d.get_mut(id))
                {
                    drawing.follow.retain(|a| a.take != take.take);
                    drawing.follow.push(Anchor {
                        take: take.take,
                        frame: number,
                        point: at,
                        shift,
                        keys: Vec::new(),
                    });
                }
            }
            Showing::Live => {
                if let Some(picture) = live {
                    self.drawing.locating_shift = shift;
                    self.set_in_live_view(
                        ctx,
                        project,
                        take,
                        frames,
                        id,
                        at,
                        picture,
                        Setting::Pick,
                    );
                }
            }
            Showing::Nothing => {}
        }
    }

    /// Places the point the drawing `id` follows at `at` on the frame
    /// `frame` by hand, where following it went astray (AT38).
    pub(super) fn place_point(
        &mut self,
        project: &Project,
        take: TakeId,
        id: u32,
        frame: u32,
        at: Point,
    ) {
        if let Some(anchor) = self
            .drawings_mut(project, take)
            .and_then(|d| d.get_mut(id))
            .and_then(|d| d.follow.iter_mut().find(|a| a.take == take.take))
        {
            anchor.place(frame, at);
        }
    }
}
