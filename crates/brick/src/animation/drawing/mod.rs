//! Reference drawings over the Animation tab's viewer: freehand strokes,
//! straight lines, and curves, with tick marks spaced by a velocity curve,
//! drawn with the drawing panel beside the viewer, and following a point of
//! the picture from frame to frame and in live view (AT28-AT36).

mod follow;
mod geometry;
mod panel;
mod spacing;

use std::collections::HashMap;
use std::sync::Arc;

use eframe::egui::{
    self, Align2, Color32, FontId, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Vec2,
};

use crate::camera::Frame;
use crate::project::{
    Anchor, Drawing, Drawings, Ease, Kind, Point, Preview, Project, Rgb, TakeId, TickStyle, Ticks,
};
use crate::theme;

use super::{AnimationTab, Shown};
use follow::{Follow, Followed, live_from};
pub(super) use geometry::Placement;
use geometry::{Path, Tick, distance_to, line_points, snap_angle, straight_curve, ticks};

/// The colors offered as swatches (AT31).
const SWATCHES: [Rgb; 8] = [
    Rgb([0xff, 0x45, 0x3a]),
    Rgb([0xff, 0x9f, 0x0a]),
    Rgb([0xff, 0xd6, 0x0a]),
    Rgb([0x30, 0xd1, 0x58]),
    Rgb([0x64, 0xd2, 0xff]),
    Rgb([0x0a, 0x84, 0xff]),
    Rgb([0xbf, 0x5a, 0xf2]),
    Rgb([0xff, 0xff, 0xff]),
];

/// The color of new drawings until another is picked: yellow, which shows
/// on most sets and is never mistaken for live view's border (U6).
const DEFAULT_COLOR: Rgb = SWATCHES[2];

/// The width of new drawings' lines until another is picked, in points.
const DEFAULT_WIDTH: f32 = 3.0;

/// How near, in points, the pointer must be to a drawing or a handle to
/// pick it.
const PICK_DISTANCE: f32 = 8.0;

/// How far the pointer must move, in points, to add a point to a freehand
/// stroke.
const STROKE_STEP: f32 = 2.0;

/// A drawing shorter than this, in points, is taken for a slip and not
/// kept.
const MIN_LENGTH: f32 = 4.0;

/// Half the side of a handle's square.
const HANDLE_SIZE: f32 = 4.5;

/// What dragging on the viewer does while the drawing panel is shown
/// (AT29, AT30).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Tool {
    /// Picks drawings, moves them, and moves their handles.
    #[default]
    Select,
    /// Draws freehand.
    Pen,
    Line,
    Curve,
}

/// A drag on the viewer under way.
#[derive(Debug, Clone)]
enum Gesture {
    /// A new drawing being drawn, already among the drawings with this id.
    Draw { id: u32, from: Point },
    /// A drawing being moved, from where the pointer was pressed.
    Move {
        id: u32,
        from: Point,
        original: Vec<Point>,
    },
    /// One of a drawing's points being moved.
    Handle { id: u32, index: usize },
    /// A tick between a path's keys being moved along it, bending its
    /// velocity curve from the one it had when the drag started (AT33).
    Tick {
        id: u32,
        index: usize,
        original: Ease,
    },
}

/// What the viewer shows, for where a followed point is (AT35).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Showing {
    /// A captured frame, by image number.
    Frame(u32),
    Live,
    Nothing,
}

/// What the tab keeps about its drawings between frames.
pub(super) struct DrawingView {
    tool: Tool,
    /// The color and width of the selected drawing, and of new ones.
    color: Rgb,
    width: f32,
    selected: Option<u32>,
    gesture: Option<Gesture>,
    /// The tick of the selected drawing under the pointer, which a drag
    /// moves along its path (AT33).
    hovered_tick: Option<usize>,
    /// The shot's drawings as changed and not yet saved. They are saved,
    /// as one change to undo, once the pointer is let go (AT29, AT36).
    pending: Option<Drawings>,
    /// Waiting for a click on the point the selected drawing is to follow
    /// (AT35).
    picking: bool,
    /// How far the drawing being given a point to follow was moved when
    /// the point was picked in live view, so it stays where it is.
    locating_shift: Point,
    follow: Follow,
    /// How far each drawing was last drawn from where it is saved, kept
    /// while the point it follows is still on its way to the frame shown.
    drawn_offsets: HashMap<u32, Point>,
    graph: spacing::Graph,
    /// Where the viewer drew the picture this frame, and the place in its
    /// painting kept for the drawings, above the guides and below the tags
    /// (AT29).
    placed: std::cell::Cell<Option<(Placement, egui::layers::ShapeIdx)>>,
}

impl Default for DrawingView {
    fn default() -> Self {
        Self {
            tool: Tool::default(),
            color: DEFAULT_COLOR,
            width: DEFAULT_WIDTH,
            selected: None,
            gesture: None,
            hovered_tick: None,
            pending: None,
            picking: false,
            locating_shift: [0.0, 0.0],
            follow: Follow::default(),
            drawn_offsets: HashMap::new(),
            graph: spacing::Graph::default(),
            placed: std::cell::Cell::new(None),
        }
    }
}

fn add(a: Point, b: Point) -> Point {
    [a[0] + b[0], a[1] + b[1]]
}

fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1]]
}

pub(super) fn color32(rgb: Rgb) -> Color32 {
    let [r, g, b] = rgb.0;
    Color32::from_rgb(r, g, b)
}

impl DrawingView {
    /// Forgets the drawings being changed and followed, for example when
    /// another take becomes active.
    pub fn reset(&mut self) {
        *self = Self {
            tool: self.tool,
            color: self.color,
            width: self.width,
            ..Self::default()
        };
    }

    /// Stops a drag under way and picking a point, leaving the drawings as
    /// they were before it.
    pub fn cancel(&mut self) {
        if self.gesture.take().is_some() {
            self.pending = None;
        }
        self.picking = false;
        self.follow.cancel_locating();
    }

    /// Whether a drawing is selected, for the Delete key (AT30).
    pub fn selected(&self) -> Option<u32> {
        self.selected
    }

    /// Notes where the viewer drew the picture, in its painting right after
    /// the guides, keeping a place there for the drawings (AT29).
    pub fn mark_placed(&self, painter: &egui::Painter, placement: Placement) {
        let slot = painter.add(Shape::Noop);
        self.placed.set(Some((placement, slot)));
    }

    /// After an undo or redo of drawings: nothing is left half changed, and
    /// a drawing that is gone is no longer selected.
    pub fn changed_to(&mut self, drawings: &Drawings) {
        self.pending = None;
        self.gesture = None;
        self.picking = false;
        if self.selected.is_some_and(|id| drawings.get(id).is_none()) {
            self.selected = None;
        }
    }
}

impl AnimationTab {
    /// The shot's drawings as they are shown: as being changed, or as
    /// saved.
    pub(super) fn drawings<'a>(
        &'a self,
        project: &'a Project,
        take: TakeId,
    ) -> Option<&'a Drawings> {
        match &self.drawing.pending {
            Some(pending) => Some(pending),
            None => project.shot(take.shot_id()).map(|s| s.drawings()),
        }
    }

    /// The shot's drawings, to change. The change is saved once the pointer
    /// is let go (`save_drawings`).
    pub(super) fn drawings_mut(
        &mut self,
        project: &Project,
        take: TakeId,
    ) -> Option<&mut Drawings> {
        if self.drawing.pending.is_none() {
            let saved = project.shot(take.shot_id())?.drawings().clone();
            self.drawing.pending = Some(saved);
        }
        self.drawing.pending.as_mut()
    }

    /// Follows the points the shot's drawings follow (AT35), and takes a
    /// point picked in live view once it is found on the frame before the
    /// capture point.
    pub(super) fn follow_drawings(
        &mut self,
        ctx: &egui::Context,
        project: &Project,
        take: TakeId,
        live: Option<&Arc<Frame>>,
    ) {
        let point = self.capture_point(super::frame_count(project, take));
        let items = self
            .drawings(project, take)
            .map(|d| d.items.clone())
            .unwrap_or_default();
        self.drawing
            .follow
            .update(ctx, project, take, &items, point, live);
        if let Some((located, found)) = self.drawing.follow.take_located() {
            let shift = self.drawing.locating_shift;
            let anchor = match found {
                // So the drawing stays where it is in live view, where the
                // point is where it was picked.
                Some(on) => Anchor {
                    take: take.take,
                    frame: located.on,
                    point: on,
                    shift: sub(shift, sub(located.picked, on)),
                },
                // Not found on the frame before: followed from where it was
                // picked.
                None => Anchor {
                    take: take.take,
                    frame: located.on,
                    point: located.picked,
                    shift,
                },
            };
            if let Some(drawing) = self
                .drawings_mut(project, take)
                .and_then(|d| d.get_mut(located.drawing))
            {
                drawing.follow.retain(|a| a.take != take.take);
                drawing.follow.push(anchor);
            }
        }
    }

    /// Saves the drawings changed, as one change to undo, once nothing is
    /// being dragged (AT29, AT36).
    pub(super) fn save_drawings(
        &mut self,
        ctx: &egui::Context,
        project: &mut Project,
        take: TakeId,
        errors: &mut Vec<String>,
    ) {
        if self.drawing.gesture.is_some() || ctx.input(|i| i.pointer.any_down()) {
            return;
        }
        let Some(pending) = self.drawing.pending.take() else {
            return;
        };
        let shot = take.shot_id();
        let Some(saved) = project.shot(shot).map(|s| s.drawings().clone()) else {
            return;
        };
        if pending == saved {
            return;
        }
        match project.set_drawings(shot, pending.clone()) {
            Ok(()) => self.history.push(super::edit::Edit::Drawings {
                before: saved,
                after: pending,
            }),
            Err(e) => errors.push(t!("error-save-drawings", error = e.to_string())),
        }
    }

    /// Removes the drawing `id` (AT30).
    pub(super) fn remove_drawing(&mut self, project: &Project, take: TakeId, id: u32) {
        if let Some(drawings) = self.drawings_mut(project, take) {
            drawings.items.retain(|d| d.id != id);
        }
        if self.drawing.selected == Some(id) {
            self.drawing.selected = None;
            self.drawing.picking = false;
        }
    }

    /// What the viewer shows, for where a followed point is.
    fn showing(&self, project: &Project, take: TakeId, shown: Shown) -> Showing {
        let frames = project.take(take).map_or(&[][..], |t| t.frames());
        match shown {
            Shown::Frame(index) => frames
                .get(index)
                .map_or(Showing::Nothing, |n| Showing::Frame(*n)),
            Shown::Live(_) => Showing::Live,
            // The black frame shows the drawings where the frame before it
            // had them.
            Shown::Black(index) => index
                .checked_sub(1)
                .and_then(|i| frames.get(i))
                .map_or(Showing::Nothing, |n| Showing::Frame(*n)),
        }
    }

    /// How far `drawing` is shown from where it is saved, while it follows
    /// a point in the active take, and where the point is (AT35).
    fn offset(
        &mut self,
        drawing: &Drawing,
        take: TakeId,
        frames: &[u32],
        showing: Showing,
    ) -> (Point, Option<Followed>) {
        let Some(anchor) = drawing.anchor(take.take) else {
            return ([0.0, 0.0], None);
        };
        let point = self.capture_point(frames.len());
        let follow = &self.drawing.follow;
        let followed = match showing {
            Showing::Frame(number) => follow.on_frame(drawing.id, number),
            Showing::Live => follow
                .in_live_view(drawing.id)
                .or_else(|| live_from(frames, point).and_then(|n| follow.on_frame(drawing.id, n))),
            Showing::Nothing => None,
        };
        let offset = match followed {
            Some(at) => {
                let offset = add(sub(at.point, anchor.point), anchor.shift);
                self.drawing.drawn_offsets.insert(drawing.id, offset);
                offset
            }
            None => self
                .drawing
                .drawn_offsets
                .get(&drawing.id)
                .copied()
                .unwrap_or(anchor.shift),
        };
        (offset, followed)
    }

    /// Draws the shot's drawings over the picture in the viewer, and, while
    /// `editing`, draws and changes them with the pointer (AT29-AT35).
    pub(super) fn drawing_overlay(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        take: TakeId,
        shown: Shown,
        live: Option<&Arc<Frame>>,
        editing: bool,
    ) {
        let Some((placement, slot)) = self.drawing.placed.take() else {
            return;
        };
        if !editing {
            self.drawing.gesture = None;
            self.drawing.picking = false;
        }
        let frames = project
            .take(take)
            .map_or_else(Vec::new, |t| t.frames().to_vec());
        let showing = self.showing(project, take, shown);
        if editing {
            self.edit_on_viewer(ui, project, take, &frames, placement, showing, live);
        }
        let Some(drawings) = self.drawings(project, take).cloned() else {
            return;
        };
        // The frame, counted from 1, whose tick is marked (AT34).
        let frame_number = match shown {
            Shown::Frame(i) | Shown::Live(i) => Some(i as u32 + 1),
            Shown::Black(_) => None,
        };
        let painter = ui.painter().with_clip_rect(placement.frame);
        let mut shapes = Vec::new();
        if !drawings.hidden {
            for drawing in drawings.items.iter().filter(|d| !d.hidden) {
                let (offset, _) = self.offset(drawing, take, &frames, showing);
                paint_drawing(
                    &painter,
                    &mut shapes,
                    placement,
                    drawing,
                    offset,
                    frame_number,
                );
            }
        }
        // The selected drawing's handles, and the point it follows.
        if editing
            && let Some(drawing) = self.drawing.selected.and_then(|id| drawings.get(id))
            && !drawing.hidden
            && !drawings.hidden
        {
            let (offset, followed) = self.offset(drawing, take, &frames, showing);
            paint_handles(&mut shapes, placement, drawing, offset);
            let held = match self.drawing.gesture {
                Some(Gesture::Tick { id, index, .. }) if id == drawing.id => Some(index),
                Some(_) => None,
                None => self.drawing.hovered_tick,
            };
            if let Some(tick) =
                held.and_then(|i| screen_ticks(placement, drawing, offset)?.1.get(i).copied())
            {
                paint_held_tick(&mut shapes, tick.at, drawing.width);
            }
            if let Some(at) = followed {
                paint_followed(&mut shapes, placement.to_screen(at.point), at.lost);
            }
        }
        painter.set(slot, Shape::Vec(shapes));
        if editing && self.drawing.picking {
            banner(&painter, placement.frame, &t!("drawing-tag-pick"));
        } else if editing && self.drawing.follow.is_locating() {
            banner(&painter, placement.frame, &t!("drawing-tag-locating"));
        }
    }

    /// Draws and changes the drawings with the pointer on the viewer, as
    /// the tool picked says (AT29, AT30), or picks the point a drawing
    /// follows (AT35).
    #[allow(clippy::too_many_arguments)]
    fn edit_on_viewer(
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
        if self.drawing.picking {
            if hovered.is_some() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
            }
            if response.clicked()
                && let Some(pos) = response.interact_pointer_pos()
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

        // What is under the pointer: a handle of the selected drawing, or
        // the topmost drawing shown.
        let handle_at = |tab: &mut Self, pos: Pos2| -> Option<(u32, usize)> {
            let id = tab.drawing.selected?;
            let drawing = drawings.get(id).filter(|d| !d.hidden && !drawings.hidden)?;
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
                .map(|(i, _)| (id, i))
        };
        // A tick between the selected path's keys, which a drag moves
        // along the path (AT33).
        let tick_at = |tab: &mut Self, pos: Pos2| -> Option<(u32, usize)> {
            let id = tab.drawing.selected?;
            let drawing = drawings.get(id).filter(|d| !d.hidden && !drawings.hidden)?;
            let (offset, _) = tab.offset(drawing, take, frames, showing);
            let (_, ticks) = screen_ticks(placement, drawing, offset)?;
            ticks
                .iter()
                .filter(|t| !t.key)
                .map(|t| (t.index, t.at.distance(pos)))
                .filter(|(_, d)| *d <= PICK_DISTANCE)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(i, _)| (id, i))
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
            let handle = handle_at(self, pos).is_some();
            if !handle {
                self.drawing.hovered_tick = tick_at(self, pos).map(|(_, i)| i);
            }
            let cursor = if handle || self.drawing.hovered_tick.is_some() {
                egui::CursorIcon::Grab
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
        }

        if response.drag_started()
            && let Some(origin) = ui.input(|i| i.pointer.press_origin())
        {
            let at = placement.to_picture(origin);
            if let Some((id, index)) = handle_at(self, origin) {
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

        if response.dragged()
            && let Some(pos) = response.interact_pointer_pos()
            && let Some(gesture) = self.drawing.gesture.clone()
        {
            let shift = ui.input(|i| i.modifiers.shift);
            let id = match gesture {
                Gesture::Draw { id, .. }
                | Gesture::Move { id, .. }
                | Gesture::Handle { id, .. }
                | Gesture::Tick { id, .. } => id,
            };
            let offset = drawings
                .get(id)
                .map_or([0.0, 0.0], |d| self.offset(d, take, frames, showing).0);
            let at = placement.to_picture(pos);
            let Some(drawing) = self.drawings_mut(project, take).and_then(|d| d.get_mut(id)) else {
                self.drawing.gesture = None;
                return;
            };
            match gesture {
                Gesture::Draw { from, .. } => match drawing.kind {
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
                Gesture::Move { from, original, .. } => {
                    let by = sub(at, from);
                    drawing.points = original.iter().map(|p| add(*p, by)).collect();
                }
                Gesture::Handle { index, .. } => {
                    if let Some(point) = drawing.points.get_mut(index) {
                        *point = sub(at, offset);
                    }
                }
                Gesture::Tick {
                    index, original, ..
                } => {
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

        // A click picks the drawing under it, or none.
        if response.clicked()
            && let Some(pos) = response.interact_pointer_pos()
        {
            self.drawing.selected = drawing_at(self, pos);
            if let Some(drawing) = self.drawing.selected.and_then(|id| drawings.get(id)) {
                self.drawing.color = drawing.color;
                self.drawing.width = drawing.width;
            }
        }
    }

    /// Makes the selected drawing follow the point picked at `at` on the
    /// picture (AT35). On a captured frame it is followed from there. In
    /// live view it is first found on the frame before the capture point,
    /// as live view itself is never kept, and followed from there.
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
        self.drawing.picking = false;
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
                    });
                }
            }
            Showing::Live => {
                let point = self.capture_point(frames.len());
                if let (Some(on), Some(frame)) = (live_from(frames, point), live) {
                    self.drawing.locating_shift = shift;
                    let path = project.frame_path(take, on, Preview::Low);
                    self.drawing.follow.locate(ctx, id, frame, at, (on, path));
                }
            }
            Showing::Nothing => {}
        }
    }

    /// Stops the selected drawing following a point in the active take,
    /// leaving it where it is shown now (AT35).
    pub(super) fn stop_following(&mut self, project: &Project, take: TakeId, id: u32) {
        let drawn = self.drawing.drawn_offsets.remove(&id);
        if let Some(drawing) = self.drawings_mut(project, take).and_then(|d| d.get_mut(id))
            && let Some(anchor) = drawing.anchor(take.take)
        {
            // Where it is shown in this take becomes where it is saved, and
            // the other takes it follows a point in are left as they are.
            let offset = drawn.unwrap_or(anchor.shift);
            drawing.follow.retain(|a| a.take != take.take);
            drawing.translate(offset);
            for other in &mut drawing.follow {
                other.shift = sub(other.shift, offset);
            }
        }
    }
}

/// A path's line on the screen, and its ticks there, for a drawing that has
/// ticks (AT32).
fn screen_ticks(
    placement: Placement,
    drawing: &Drawing,
    offset: Point,
) -> Option<(Path, Vec<Tick>)> {
    let settings = drawing.ticks.as_ref().filter(|_| drawing.kind.is_path())?;
    let points: Vec<Pos2> = drawing
        .points
        .iter()
        .map(|p| placement.to_screen(add(*p, offset)))
        .collect();
    let path = Path::new(line_points(drawing.kind, &points));
    let ticks = ticks(&path, settings);
    Some((path, ticks))
}

/// A ring around the tick under the pointer or being dragged, showing it
/// can be moved along its path (AT33).
fn paint_held_tick(shapes: &mut Vec<Shape>, at: Pos2, width: f32) {
    let radius = HANDLE_SIZE + 2.0 + width / 2.0;
    shapes.push(Shape::circle_stroke(
        at,
        radius,
        Stroke::new(3.5, Color32::from_black_alpha(140)),
    ));
    shapes.push(Shape::circle_stroke(
        at,
        radius,
        Stroke::new(1.5, Color32::WHITE),
    ));
}

/// The points of a drawing that can be dragged: a line's ends, and a
/// curve's ends and handles (AT30).
fn handles(drawing: &Drawing) -> Vec<usize> {
    match drawing.kind {
        Kind::Stroke => Vec::new(),
        Kind::Line => vec![0, 1],
        Kind::Curve => vec![0, 1, 2, 3],
    }
}

/// A drawing's line, its ticks, and their numbers (AT29, AT32, AT34,
/// AT37).
fn paint_drawing(
    painter: &egui::Painter,
    shapes: &mut Vec<Shape>,
    placement: Placement,
    drawing: &Drawing,
    offset: Point,
    frame_number: Option<u32>,
) {
    let color = color32(drawing.color);
    let points: Vec<Pos2> = drawing
        .points
        .iter()
        .map(|p| placement.to_screen(add(*p, offset)))
        .collect();
    let line = line_points(drawing.kind, &points);
    shapes.push(Shape::line(
        line.clone(),
        Stroke::new(drawing.width + 2.0, EDGE),
    ));
    shapes.push(Shape::line(line.clone(), Stroke::new(drawing.width, color)));
    let Some(settings) = drawing.ticks.as_ref().filter(|_| drawing.kind.is_path()) else {
        return;
    };
    let path = Path::new(line);
    // The tick of the frame in the viewer (AT34).
    let marked = settings
        .first_frame
        .zip(frame_number)
        .and_then(|(first, shown)| shown.checked_sub(first))
        .map(|i| i as usize);
    let color = settings.color.map_or(color, color32);
    for tick in ticks(&path, settings) {
        let reach = paint_tick(shapes, &tick, settings, drawing.width, color);
        if marked == Some(tick.index) {
            shapes.push(Shape::circle_stroke(
                tick.at,
                reach + 3.0,
                Stroke::new(2.0, Color32::WHITE),
            ));
            shapes.push(Shape::circle_stroke(
                tick.at,
                reach + 5.0,
                Stroke::new(2.0, color),
            ));
        }
        if settings.numbers {
            let label = settings
                .first_frame
                .map_or(tick.index as u32 + 1, |f| f + tick.index as u32);
            let galley =
                painter.layout_no_wrap(label.to_string(), FontId::proportional(11.0), color);
            let at = tick.at + tick.across * (reach + 4.0 + galley.size().y / 2.0);
            let rect = Align2::CENTER_CENTER.anchor_size(at, galley.size());
            shapes.push(Shape::rect_filled(
                rect.expand(2.0),
                2.0,
                Color32::from_black_alpha(140),
            ));
            shapes.push(Shape::galley(rect.min, galley, color));
        }
    }
}

/// The faint dark edge under lines and ticks, which keeps them readable on
/// a light picture.
const EDGE: Color32 = Color32::from_black_alpha(90);

/// One tick drawn in its style (AT37), on a line `width` wide. Returns how
/// far it reaches from the path, for its number and its mark (AT34).
fn paint_tick(
    shapes: &mut Vec<Shape>,
    tick: &Tick,
    settings: &Ticks,
    width: f32,
    color: Color32,
) -> f32 {
    let size = settings.size;
    let stroke = (width * 0.75).max(1.5);
    // A shape drawn twice: on its dark edge, then in its color.
    let mut line = |ends: [Pos2; 2], thickness: f32| {
        shapes.push(Shape::line_segment(
            ends,
            Stroke::new(thickness + 2.0, EDGE),
        ));
        shapes.push(Shape::line_segment(ends, Stroke::new(thickness, color)));
    };
    match settings.style {
        TickStyle::Lines => {
            let reach = size
                * if tick.key {
                    9.0 + width
                } else {
                    5.0 + width / 2.0
                };
            line(
                [tick.at - tick.across * reach, tick.at + tick.across * reach],
                stroke,
            );
            reach
        }
        TickStyle::Chart => {
            // Ticks to one side, as on a paper spacing chart, the keys
            // circled.
            let reach = size
                * if tick.key {
                    12.0 + width
                } else {
                    7.0 + width / 2.0
                };
            line([tick.at, tick.at + tick.across * reach], stroke);
            if tick.key {
                let radius = size * (5.0 + width / 2.0);
                shapes.push(Shape::circle_stroke(
                    tick.at,
                    radius,
                    Stroke::new(stroke + 2.0, EDGE),
                ));
                shapes.push(Shape::circle_stroke(
                    tick.at,
                    radius,
                    Stroke::new(stroke, color),
                ));
            }
            reach
        }
        TickStyle::Dots => {
            let radius = size
                * if tick.key {
                    3.5 + width * 0.6
                } else {
                    2.5 + width * 0.4
                };
            shapes.push(Shape::circle_filled(tick.at, radius + 1.0, EDGE));
            shapes.push(Shape::circle_filled(tick.at, radius, color));
            if tick.key {
                let ring = radius + 3.0;
                shapes.push(Shape::circle_stroke(tick.at, ring, Stroke::new(3.5, EDGE)));
                shapes.push(Shape::circle_stroke(tick.at, ring, Stroke::new(1.5, color)));
                ring
            } else {
                radius
            }
        }
        TickStyle::Rings => {
            // About the size of a ball being animated along the path.
            let radius = size * (8.0 + width);
            let thickness = if tick.key { stroke * 1.8 } else { stroke * 0.8 };
            if tick.key {
                shapes.push(Shape::circle_filled(
                    tick.at,
                    radius,
                    color.gamma_multiply(0.18),
                ));
            }
            shapes.push(Shape::circle_stroke(
                tick.at,
                radius,
                Stroke::new(thickness + 2.0, EDGE),
            ));
            shapes.push(Shape::circle_stroke(
                tick.at,
                radius,
                Stroke::new(thickness, color),
            ));
            radius
        }
    }
}

/// The selected drawing's handles (AT30): squares at a line's or curve's
/// ends, circles at a curve's handles joined to its ends, and a dashed box
/// around a freehand stroke.
fn paint_handles(shapes: &mut Vec<Shape>, placement: Placement, drawing: &Drawing, offset: Point) {
    let points: Vec<Pos2> = drawing
        .points
        .iter()
        .map(|p| placement.to_screen(add(*p, offset)))
        .collect();
    let outline = Stroke::new(1.5, Color32::BLACK);
    let fill = Color32::WHITE;
    let square = |shapes: &mut Vec<Shape>, at: Pos2| {
        let rect = Rect::from_center_size(at, Vec2::splat(2.0 * HANDLE_SIZE));
        shapes.push(Shape::rect_filled(rect, 0.0, fill));
        shapes.push(Shape::rect_stroke(rect, 0.0, outline, StrokeKind::Outside));
    };
    match (drawing.kind, points.as_slice()) {
        (Kind::Line, &[a, b]) => {
            square(shapes, a);
            square(shapes, b);
        }
        (Kind::Curve, &[a, b, c, d]) => {
            let arm = Stroke::new(1.0, Color32::from_white_alpha(200));
            shapes.push(Shape::line_segment([a, b], arm));
            shapes.push(Shape::line_segment([d, c], arm));
            for handle in [b, c] {
                shapes.push(Shape::circle_filled(handle, HANDLE_SIZE, fill));
                shapes.push(Shape::circle_stroke(handle, HANDLE_SIZE, outline));
            }
            square(shapes, a);
            square(shapes, d);
        }
        _ => {
            let bounds = Rect::from_points(&points).expand(4.0 + drawing.width / 2.0);
            let corners = [
                bounds.left_top(),
                bounds.right_top(),
                bounds.right_bottom(),
                bounds.left_bottom(),
                bounds.left_top(),
            ];
            shapes.extend(Shape::dashed_line(
                &corners,
                Stroke::new(1.0, Color32::from_white_alpha(220)),
                5.0,
                4.0,
            ));
        }
    }
}

/// The point a drawing follows, as a target, red where it was lost
/// (AT35).
fn paint_followed(shapes: &mut Vec<Shape>, at: Pos2, lost: bool) {
    let color = if lost {
        Color32::from_rgb(0xff, 0x45, 0x3a)
    } else {
        Color32::WHITE
    };
    let edge = Stroke::new(3.0, Color32::from_black_alpha(140));
    let stroke = Stroke::new(1.5, color);
    for s in [edge, stroke] {
        shapes.push(Shape::circle_stroke(at, 7.0, s));
        for direction in [Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y] {
            shapes.push(Shape::line_segment(
                [at + direction * 3.0, at + direction * 12.0],
                s,
            ));
        }
    }
}

/// A label along the bottom of the picture, saying what a click on it does.
fn banner(painter: &egui::Painter, frame: Rect, text: &str) {
    let galley =
        painter.layout_no_wrap(text.to_owned(), FontId::proportional(11.0), theme::ON_IMAGE);
    let rect = Rect::from_min_size(
        Pos2::new(
            frame.left() + 8.0,
            frame.bottom() - 8.0 - galley.size().y - 6.0,
        ),
        galley.size() + Vec2::new(12.0, 6.0),
    );
    painter.rect_filled(rect, 0.0, Color32::from_black_alpha(200));
    painter.galley(rect.min + Vec2::new(6.0, 3.0), galley, theme::ON_IMAGE);
}
