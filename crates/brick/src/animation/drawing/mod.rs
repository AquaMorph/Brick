//! Reference drawings over the Animation tab's viewer: freehand strokes,
//! straight lines, and curves, with tick marks spaced by a velocity curve,
//! drawn with the drawing panel beside the viewer, and following a point of
//! the picture from frame to frame and in live view, placed by hand where
//! following it goes astray (AT28-AT38).

mod edit;
mod geometry;
mod paint;
mod panel;
mod spacing;

use std::collections::HashMap;
use std::sync::Arc;

use eframe::egui::{self, Color32, Pos2, Shape, Vec2};

use crate::camera::Frame;
use brick_project::{Anchor, Drawing, Drawings, Ease, Point, Preview, Project, Rgb, TakeId};
use brick_track::Quality;
use brick_track::drawings::{Follow, Followed, Setting, live_from};

use super::{AnimationTab, Shown, View};
pub(super) use geometry::Placement;
use paint::{
    GOOD, LOST, WEAK, banner, paint_drawing, paint_handles, paint_held_tick, paint_loupe,
    paint_target, paint_trail, screen_ticks, trail_at,
};

/// Repaints the window when a point has been followed farther.
fn waker(ctx: &egui::Context) -> impl Fn() + Clone + Send + use<> {
    let ctx = ctx.clone();
    move || ctx.request_repaint()
}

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

/// How far, across or down and from 0 to 1, a point set in live view for
/// the next capture must have moved by the time it is captured to be moved
/// on the frame captured: less is the camera's noise (AT35).
const SETTLE_MOVE: f32 = 0.0005;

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
    /// The target of the point a drawing follows being dragged to where the
    /// point is on the frame `frame`, by image number, or in live view
    /// without one, from `grab` away from it: placed there by hand once let
    /// go (AT38).
    Target {
        id: u32,
        frame: Option<u32>,
        grab: Vec2,
        at: Point,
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
    /// Where the pointer is over the viewer, for the target and magnifier
    /// shown while picking a point (AT35).
    pointer: Option<Pos2>,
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
            pointer: None,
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
        self.stop_picking();
    }

    /// Stops picking a point to follow, and forgets how well the points
    /// under the pointer could be followed (AT35).
    fn stop_picking(&mut self) {
        self.picking = false;
        self.follow.cancel_locating();
        self.follow.forget_probed();
    }

    #[cfg(test)]
    pub fn select(&mut self, id: u32) {
        self.selected = Some(id);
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
        self.stop_picking();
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
            None => project
                .shot(take.shot_id())
                .map(brick_project::Shot::drawings),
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

    /// Follows the points the shot's drawings follow (AT35), and takes the
    /// points set in live view once they are found on a frame (AT38).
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
            .update(&waker(ctx), project, take, &items, point, live);
        for (located, found) in self.drawing.follow.take_located() {
            let id = located.drawing;
            let shift = self.drawing.locating_shift;
            match (located.setting, found) {
                // Found on the frame before the capture point: picked there,
                // so the drawing stays where it is in live view, where the
                // point is where it was picked.
                (Setting::Pick, Some(on)) => {
                    if let Some(drawing) =
                        self.drawings_mut(project, take).and_then(|d| d.get_mut(id))
                    {
                        drawing.follow.retain(|a| a.take != take.take);
                        drawing.follow.push(Anchor {
                            take: take.take,
                            frame: located.on,
                            point: on,
                            shift: sub(shift, sub(located.picked, on)),
                            keys: Vec::new(),
                        });
                    }
                    self.drawing.follow.show_live(id, located.picked);
                }
                // Or placed there by hand, the drawing moving with it.
                (Setting::Place, Some(on)) => {
                    self.place_point(project, take, id, located.on, on);
                    self.drawing.follow.show_live(id, located.picked);
                }
                // Not found there: set on the frame the next capture takes.
                (Setting::Pick | Setting::Place, None) => {
                    self.set_on_next_capture(
                        project,
                        take,
                        id,
                        located.picked,
                        &located.picture,
                        located.setting,
                    );
                }
                // Set on the frame the next capture takes, now captured:
                // moved to where the point is on it, unless it was set
                // elsewhere meanwhile or barely moved.
                (Setting::Settle, Some(on)) => {
                    let moved = (on[0] - located.picked[0])
                        .abs()
                        .max((on[1] - located.picked[1]).abs());
                    let still_there = self
                        .drawings(project, take)
                        .and_then(|d| d.get(id))
                        .and_then(|d| d.anchor(take.take))
                        .is_some_and(|a| a.placed().any(|p| p == (located.on, located.picked)));
                    if still_there && moved > SETTLE_MOVE {
                        self.place_point(project, take, id, located.on, on);
                    }
                }
                (Setting::Settle, None) => {}
            }
        }
    }

    /// Sets the point the drawing `id` follows at `at` in the live view
    /// picture `picture`, picked or placed by hand (AT35, AT38): it is
    /// found on the frame before the capture point and set there, or,
    /// with no frame there, set on the frame the next capture takes.
    #[allow(clippy::too_many_arguments)]
    fn set_in_live_view(
        &mut self,
        ctx: &egui::Context,
        project: &Project,
        take: TakeId,
        frames: &[u32],
        id: u32,
        at: Point,
        picture: &Arc<Frame>,
        setting: Setting,
    ) {
        let point = self.capture_point(frames.len());
        match live_from(frames, point) {
            Some(on) => {
                let path = project.frame_path(take, on, Preview::Low);
                self.drawing
                    .follow
                    .locate(&waker(ctx), id, setting, picture, at, (on, path));
            }
            None => self.set_on_next_capture(project, take, id, at, picture, setting),
        }
    }

    /// Sets the point the drawing `id` follows at `at` in the live view
    /// picture `picture`, picked or placed by hand, on the frame the next
    /// capture takes, holding the picture so live view follows the point
    /// from it until then (AT35, AT38).
    fn set_on_next_capture(
        &mut self,
        project: &Project,
        take: TakeId,
        id: u32,
        at: Point,
        picture: &Arc<Frame>,
        setting: Setting,
    ) {
        let Some(number) = project.take(take).map(brick_project::Take::next_frame) else {
            return;
        };
        let shift = self.drawing.locating_shift;
        let Some(drawing) = self.drawings_mut(project, take).and_then(|d| d.get_mut(id)) else {
            return;
        };
        match setting {
            Setting::Pick => {
                drawing.follow.retain(|a| a.take != take.take);
                drawing.follow.push(Anchor {
                    take: take.take,
                    frame: number,
                    point: at,
                    shift,
                    keys: Vec::new(),
                });
            }
            Setting::Place => match drawing.follow.iter_mut().find(|a| a.take == take.take) {
                Some(anchor) => anchor.place(number, at),
                None => return,
            },
            Setting::Settle => return,
        }
        self.drawing.follow.hold(id, number, picture, at);
        self.drawing.follow.show_live(id, at);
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
        let dragged = match self.drawing.gesture {
            Some(Gesture::Target { id, frame, at, .. }) if id == drawing.id => Some((frame, at)),
            _ => None,
        };
        let followed = match (showing, dragged) {
            // Where the target is being dragged to (AT38).
            (Showing::Frame(number), Some((Some(frame), at))) if frame == number => {
                Some(Followed::placed(at))
            }
            (Showing::Live, Some((None, at))) => Some(Followed::placed(at)),
            (Showing::Frame(number), _) => follow.on_frame(drawing.id, number),
            // Where it was let go while it is still being found.
            (Showing::Live, _) => follow
                .placing(drawing.id)
                .map(Followed::placed)
                .or_else(|| follow.in_live_view(drawing.id))
                .or_else(|| live_from(frames, point).and_then(|n| follow.on_frame(drawing.id, n))),
            (Showing::Nothing, _) => None,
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

    /// Paints the shot's drawings over the picture just drawn, without what
    /// changes them, leaving a change under way in the viewer as it is
    /// (AT29, U15).
    pub(super) fn paint_drawings(
        &mut self,
        ui: &egui::Ui,
        project: &Project,
        take: TakeId,
        shown: Shown,
    ) {
        let Some((placement, slot)) = self.drawing.placed.take() else {
            return;
        };
        let frames = super::frames_of(project, take);
        let showing = self.showing(project, take, shown);
        let Some(drawings) = self.drawings(project, take).cloned() else {
            return;
        };
        let painter = ui.painter().with_clip_rect(placement.frame);
        let shapes = self.drawing_shapes(
            &painter, &drawings, take, &frames, placement, shown, showing,
        );
        painter.set(slot, Shape::Vec(shapes));
    }

    /// The shot's drawings that are not hidden, placed over the picture.
    #[allow(clippy::too_many_arguments)]
    fn drawing_shapes(
        &mut self,
        painter: &egui::Painter,
        drawings: &Drawings,
        take: TakeId,
        frames: &[u32],
        placement: Placement,
        shown: Shown,
        showing: Showing,
    ) -> Vec<Shape> {
        let mut shapes = Vec::new();
        if drawings.hidden {
            return shapes;
        }
        // The frame, counted from 1, whose tick is marked (AT34).
        let frame_number = match shown {
            Shown::Frame(i) | Shown::Live(i) => Some(i as u32 + 1),
            Shown::Black(_) => None,
        };
        for drawing in drawings.items.iter().filter(|d| !d.hidden) {
            let (offset, _) = self.offset(drawing, take, frames, showing);
            paint_drawing(
                painter,
                &mut shapes,
                placement,
                drawing,
                offset,
                frame_number,
            );
        }
        shapes
    }

    /// Draws the shot's drawings over the picture in the viewer, and, while
    /// `editing`, draws and changes them with the pointer (AT29-AT35,
    /// AT38).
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
        let painter = ui.painter().with_clip_rect(placement.frame);
        let mut shapes = self.drawing_shapes(
            &painter, &drawings, take, &frames, placement, shown, showing,
        );
        // The selected drawing's handles, and the point it follows with the
        // path it takes.
        if editing
            && let Some(drawing) = self.drawing.selected.and_then(|id| drawings.get(id))
            && !drawing.hidden
            && !drawings.hidden
        {
            let (offset, followed) = self.offset(drawing, take, &frames, showing);
            let trail = self.trail(drawing, &frames, showing);
            let hovered = self
                .drawing
                .pointer
                .filter(|_| self.drawing.gesture.is_none())
                .and_then(|pos| trail_at(placement, &trail, pos));
            paint_trail(&mut shapes, placement, &trail, hovered);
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
                let color = if at.lost { LOST } else { Color32::WHITE };
                paint_target(&mut shapes, placement.to_screen(at.point), color, at.placed);
            }
        }
        painter.set(slot, Shape::Vec(shapes));
        if !editing {
            return;
        }
        if self.drawing.picking {
            // How well the point under the pointer can be followed, on the
            // target, in a magnifier, and in words (AT35).
            let quality = self
                .drawing
                .pointer
                .and_then(|pos| self.pick_quality(placement, pos));
            let (color, text) = match quality {
                None => (Color32::WHITE, t!("drawing-tag-pick")),
                Some(Quality::Good) => (GOOD, t!("drawing-tag-pick-good")),
                Some(Quality::Weak) => (WEAK, t!("drawing-tag-pick-weak")),
                Some(Quality::Plain) => (LOST, t!("drawing-tag-pick-plain")),
            };
            if let Some(pos) = self.drawing.pointer {
                let mut shapes = Vec::new();
                paint_target(&mut shapes, pos, color, false);
                painter.extend(shapes);
                paint_loupe(&painter, placement, placement.to_picture(pos), pos, color);
            }
            banner(&painter, placement.frame, &text);
        } else if self.drawing.follow.is_locating() {
            banner(&painter, placement.frame, &t!("drawing-tag-locating"));
        } else if let Some(Gesture::Target { frame, at, .. }) = self.drawing.gesture {
            let pos = placement.to_screen(at);
            paint_loupe(&painter, placement, at, pos, Color32::WHITE);
            let text = match frame {
                Some(_) => t!("drawing-tag-correct"),
                None => t!("drawing-tag-correct-live"),
            };
            banner(&painter, placement.frame, &text);
        }
    }

    /// Where the point `drawing` follows is on each of the take's frames,
    /// a frame and its holds once, by timeline position, in the order of
    /// the timeline, with where it is in live view at the capture point
    /// while live view is shown, its position `None` (AT38).
    fn trail(
        &self,
        drawing: &Drawing,
        frames: &[u32],
        showing: Showing,
    ) -> Vec<(Option<usize>, Followed)> {
        let follow = &self.drawing.follow;
        let live = (showing == Showing::Live)
            .then(|| follow.in_live_view(drawing.id))
            .flatten();
        let capture = self.capture_point(frames.len());
        let mut trail = Vec::new();
        for (i, number) in frames.iter().enumerate() {
            if i == capture
                && let Some(live) = live
            {
                trail.push((None, live));
            }
            if i > 0 && frames[i - 1] == *number {
                continue;
            }
            if let Some(followed) = follow.on_frame(drawing.id, *number) {
                trail.push((Some(i), followed));
            }
        }
        if capture >= frames.len()
            && let Some(live) = live
        {
            trail.push((None, live));
        }
        trail
    }

    /// How well the point under the pointer at `pos` can be followed, once
    /// that is known for it (AT35).
    fn pick_quality(&self, placement: Placement, pos: Pos2) -> Option<Quality> {
        let (point, quality) = self.drawing.follow.probed()?;
        (placement.to_screen(point).distance(pos) <= 3.0).then_some(quality)
    }

    /// Shows the frame at timeline position `index` in the viewer (AT9).
    fn show_frame(&mut self, index: usize) {
        self.halt();
        self.view = View::Frame(index);
        self.follow = true;
    }

    /// Forgets where the point the drawing `id` follows was placed by hand
    /// on the frame `frame`, or on every frame but the one it was picked on
    /// without one, so it is followed there again (AT38).
    pub(super) fn unplace_point(
        &mut self,
        project: &Project,
        take: TakeId,
        id: u32,
        frame: Option<u32>,
    ) {
        if let Some(anchor) = self
            .drawings_mut(project, take)
            .and_then(|d| d.get_mut(id))
            .and_then(|d| d.follow.iter_mut().find(|a| a.take == take.take))
        {
            match frame {
                Some(frame) => {
                    anchor.unplace(frame);
                }
                None => anchor.keys.clear(),
            }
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

#[cfg(test)]
mod tests;
