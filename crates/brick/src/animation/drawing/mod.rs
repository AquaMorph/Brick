//! Reference drawings over the Animation tab's viewer: freehand strokes,
//! straight lines, and curves, with tick marks spaced by a velocity curve,
//! drawn with the drawing panel beside the viewer, and following a point of
//! the picture from frame to frame and in live view, placed by hand where
//! following it goes astray (AT28-AT38).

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
use crate::track::Quality;

use super::{AnimationTab, Shown, View};
use follow::{Follow, Followed, Setting, Source, live_from};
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

/// How near, in points, the pointer must be to the target of a followed
/// point to drag it (AT38).
const TARGET_REACH: f32 = 12.0;

/// How far, across or down and from 0 to 1, a point set in live view for
/// the next capture must have moved by the time it is captured to be moved
/// on the frame captured: less is the camera's noise (AT35).
const SETTLE_MOVE: f32 = 0.0005;

/// The side of the magnifier shown while a point is placed, in points, and
/// how many times larger it shows the picture than the viewer does (AT35,
/// AT38).
const LOUPE_SIDE: f32 = 132.0;
const LOUPE_ZOOM: f32 = 4.0;

/// The colors of the target while picking a point (AT35), by how well the
/// point under the pointer can be followed: a corner or a mark, little
/// detail, and nothing to follow.
const GOOD: Color32 = Color32::from_rgb(0x30, 0xd1, 0x58);
const WEAK: Color32 = Color32::from_rgb(0xff, 0x9f, 0x0a);
const LOST: Color32 = Color32::from_rgb(0xff, 0x45, 0x3a);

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
            .update(ctx, project, take, &items, point, live);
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
                    .locate(ctx, id, setting, picture, at, (on, path));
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
        let Some(number) = project.take(take).map(|t| t.next_frame()) else {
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
        let placed = |at: Point| Followed {
            point: at,
            lost: false,
            placed: true,
        };
        let followed = match (showing, dragged) {
            // Where the target is being dragged to (AT38).
            (Showing::Frame(number), Some((Some(frame), at))) if frame == number => {
                Some(placed(at))
            }
            (Showing::Live, Some((None, at))) => Some(placed(at)),
            (Showing::Frame(number), _) => follow.on_frame(drawing.id, number),
            // Where it was let go while it is still being found.
            (Showing::Live, _) => follow
                .placing(drawing.id)
                .map(placed)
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

    /// Draws and changes the drawings with the pointer on the viewer, as
    /// the tool picked says (AT29, AT30), picks the point a drawing follows
    /// (AT35), and places it by hand (AT38).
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
    fn place_point(&mut self, project: &Project, take: TakeId, id: u32, frame: u32, at: Point) {
        if let Some(anchor) = self
            .drawings_mut(project, take)
            .and_then(|d| d.get_mut(id))
            .and_then(|d| d.follow.iter_mut().find(|a| a.take == take.take))
        {
            anchor.place(frame, at);
        }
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

/// A target at `at` in `color` for the point a drawing follows (AT35): a
/// ring with ticks out from it, with a dot at its middle where the point
/// was placed rather than followed (AT38).
fn paint_target(shapes: &mut Vec<Shape>, at: Pos2, color: Color32, placed: bool) {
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
    if placed {
        shapes.push(Shape::circle_filled(
            at,
            2.5,
            Color32::from_black_alpha(140),
        ));
        shapes.push(Shape::circle_filled(at, 1.5, color));
    }
}

/// The dot of the path the point takes under `pos`, by its frame's
/// timeline position (AT38).
fn trail_at(placement: Placement, trail: &[(Option<usize>, Followed)], pos: Pos2) -> Option<usize> {
    trail
        .iter()
        .filter_map(|(index, followed)| {
            let distance = placement.to_screen(followed.point).distance(pos);
            Some((index.as_ref().copied()?, distance))
        })
        .filter(|(_, d)| *d <= PICK_DISTANCE)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// The path the point a drawing follows takes through the take (AT38): a
/// faint line through where it is on each frame, with a dot at each, a red
/// ring where it is lost, and a diamond where it was placed. The dot of the
/// frame at `hovered` is larger.
fn paint_trail(
    shapes: &mut Vec<Shape>,
    placement: Placement,
    trail: &[(Option<usize>, Followed)],
    hovered: Option<usize>,
) {
    if trail.len() < 2 {
        return;
    }
    let points: Vec<Pos2> = trail
        .iter()
        .map(|(_, f)| placement.to_screen(f.point))
        .collect();
    shapes.push(Shape::line(points.clone(), Stroke::new(3.0, EDGE)));
    shapes.push(Shape::line(
        points.clone(),
        Stroke::new(1.0, Color32::from_white_alpha(150)),
    ));
    for ((index, followed), at) in trail.iter().zip(points) {
        let grow = if index.is_some() && *index == hovered {
            1.5
        } else {
            1.0
        };
        if followed.placed {
            let r = 4.0 * grow;
            let diamond = vec![
                at - Vec2::Y * r,
                at + Vec2::X * r,
                at + Vec2::Y * r,
                at - Vec2::X * r,
            ];
            shapes.push(Shape::convex_polygon(
                diamond,
                Color32::WHITE,
                Stroke::new(1.0, Color32::BLACK),
            ));
        } else if followed.lost {
            let r = 3.0 * grow;
            shapes.push(Shape::circle_stroke(at, r, Stroke::new(3.0, EDGE)));
            shapes.push(Shape::circle_stroke(at, r, Stroke::new(1.5, LOST)));
        } else {
            let r = 2.0 * grow;
            shapes.push(Shape::circle_filled(at, r + 1.0, EDGE));
            shapes.push(Shape::circle_filled(at, r, Color32::from_white_alpha(230)));
        }
    }
}

/// A magnifier beside `pointer` showing the picture around `at`, a point
/// on it, `LOUPE_ZOOM` times larger than the viewer shows it, with a cross
/// at its middle in `color`, so a point is placed exactly (AT35, AT38).
fn paint_loupe(
    painter: &egui::Painter,
    placement: Placement,
    at: Point,
    pointer: Pos2,
    color: Color32,
) {
    let Some(texture) = placement.texture else {
        return;
    };
    let frame = placement.frame;
    let side = LOUPE_SIDE
        .min(frame.width() / 2.5)
        .min(frame.height() / 2.5);
    if side < 48.0 {
        return;
    }
    // Above and to the right of the pointer, or wherever there is room.
    let gap = 28.0;
    let mut min = Pos2::new(pointer.x + gap, pointer.y - gap - side);
    if min.x + side > frame.right() {
        min.x = pointer.x - gap - side;
    }
    if min.y < frame.top() {
        min.y = pointer.y + gap;
    }
    min.x = min
        .x
        .clamp(frame.left(), (frame.right() - side).max(frame.left()));
    min.y = min
        .y
        .clamp(frame.top(), (frame.bottom() - side).max(frame.top()));
    let rect = Rect::from_min_size(min, Vec2::splat(side));
    // The part of the picture shown, and of that what is on the picture,
    // so its edge shows as an edge rather than smeared.
    let span = Vec2::new(
        side / LOUPE_ZOOM * placement.uv.width() / frame.width(),
        side / LOUPE_ZOOM * placement.uv.height() / frame.height(),
    );
    let uv = Rect::from_center_size(Pos2::new(at[0], at[1]), span);
    let shown = uv.intersect(Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)));
    painter.rect_filled(rect, 0.0, Color32::BLACK);
    if shown.is_positive() {
        let to_rect = |p: Pos2| {
            rect.min
                + Vec2::new(
                    (p.x - uv.min.x) / uv.width() * side,
                    (p.y - uv.min.y) / uv.height() * side,
                )
        };
        let inner = Rect::from_min_max(to_rect(shown.min), to_rect(shown.max));
        painter.image(texture, inner, shown, Color32::WHITE);
    }
    let center = rect.center();
    for stroke in [
        Stroke::new(3.0, Color32::from_black_alpha(140)),
        Stroke::new(1.0, color),
    ] {
        for direction in [Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y] {
            painter.line_segment(
                [center + direction * 5.0, center + direction * 16.0],
                stroke,
            );
        }
    }
    painter.rect_stroke(
        rect,
        0.0,
        Stroke::new(3.0, Color32::from_black_alpha(160)),
        StrokeKind::Outside,
    );
    painter.rect_stroke(rect, 0.0, Stroke::new(1.0, color), StrokeKind::Outside);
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

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use eframe::egui::{Event, Modifiers, PointerButton, RawInput};

    use super::*;
    use crate::camera::{Capture, Original};
    use crate::project::FrameRate;

    /// The viewer's picture in these tests: 640 by 360 points, at the top
    /// left, so a point of the picture is as many points across as pixels.
    fn placement() -> Placement {
        Placement {
            frame: Rect::from_min_size(Pos2::ZERO, Vec2::new(640.0, 360.0)),
            uv: Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            texture: None,
        }
    }

    /// Where the ball is on the frame at timeline position `i`, in pixels.
    fn ball(i: usize) -> [f32; 2] {
        [200.0 + 6.5 * i as f32, 180.0 + 2.5 * i as f32]
    }

    /// A live view image as a JPEG: a marked ball at `at` over a still
    /// marked backdrop, with a plain card in its bottom right corner.
    fn picture(at: [f32; 2]) -> Vec<u8> {
        let image = image::RgbImage::from_fn(640, 360, |x, y| {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let (dx, dy) = (fx - at[0], fy - at[1]);
            let v = if fx > 560.0 && fy > 290.0 {
                // A plain card in the corner, with nothing to follow.
                128.0
            } else if dx * dx + dy * dy < 45.0 * 45.0 {
                140.0
                    + 60.0 * (dx * 0.31).sin() * (dy * 0.23).cos()
                    + 40.0 * ((dx - dy) * 0.17).sin()
            } else {
                110.0
                    + 45.0 * (fx * 0.043).sin() * (fy * 0.061).cos()
                    + 30.0 * ((fx + fy) * 0.029).sin()
            };
            let v = v.clamp(0.0, 255.0) as u8;
            image::Rgb([v, v, v])
        });
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 95)
            .encode_image(&image)
            .unwrap();
        jpeg
    }

    /// A live view frame of the ball at `at`.
    fn live(at: [f32; 2]) -> Arc<Frame> {
        let image = image::load_from_memory(&picture(at)).unwrap().to_rgba8();
        Arc::new(Frame {
            width: image.width(),
            height: image.height(),
            rgba: image.into_raw(),
        })
    }

    fn capture_of(at: [f32; 2]) -> Capture {
        Capture {
            orientation: Default::default(),
            full: Original {
                extension: "cr3".into(),
                data: vec![1; 8],
            },
            high_res: picture(at),
        }
    }

    struct Viewer {
        _dir: tempfile::TempDir,
        project: Project,
        take: TakeId,
        tab: AnimationTab,
        ctx: egui::Context,
        time: f64,
        /// The live view frame, while live view is shown.
        live: Option<Arc<Frame>>,
    }

    impl Viewer {
        /// A take of eight frames of the ball moving, and a line that
        /// follows the ball from the first frame, selected, with the frame
        /// at `shown` in the viewer.
        fn new(shown: usize) -> Viewer {
            let mut viewer = Viewer::with(8, true);
            viewer.tab.view = View::Frame(shown);
            viewer
        }

        /// A take of `frames` frames of the ball moving, and a line,
        /// selected, that follows the ball from the first frame while
        /// `follows`, with live view in the viewer.
        fn with(frames: usize, follows: bool) -> Viewer {
            let dir = tempfile::tempdir().unwrap();
            let mut project =
                Project::create(&dir.path().join("Film"), "Film", FrameRate::default()).unwrap();
            let scene = project.add_scene("Scene").unwrap();
            let shot = project.add_shot(scene, "Shot").unwrap();
            let take = project.add_take(shot).unwrap();
            let mut first = 0;
            for i in 0..frames {
                let number = project
                    .add_frame_now(take, i, &capture_of(ball(i)), Some(&picture(ball(i))))
                    .unwrap();
                if i == 0 {
                    first = number;
                }
            }
            let start = ball(0);
            let follow = follows
                .then(|| Anchor {
                    take: take.take,
                    frame: first,
                    point: [start[0] / 640.0, start[1] / 360.0],
                    shift: [0.0, 0.0],
                    keys: Vec::new(),
                })
                .into_iter()
                .collect();
            let line = Drawing {
                id: 1,
                kind: Kind::Line,
                color: SWATCHES[0],
                width: 3.0,
                hidden: false,
                points: vec![[0.1, 0.1], [0.3, 0.2]],
                ticks: None,
                follow,
            };
            let drawings = Drawings {
                hidden: false,
                items: vec![line],
            };
            project.set_drawings(shot, drawings).unwrap();
            let mut tab = AnimationTab::default();
            tab.drawing.selected = Some(1);
            tab.view = View::Live;
            Viewer {
                _dir: dir,
                project,
                take,
                tab,
                ctx: egui::Context::default(),
                time: 0.0,
                live: Some(live(ball(frames))),
            }
        }

        /// Draws frames until `done` says to stop.
        fn wait(&mut self, mut done: impl FnMut(&Viewer) -> bool) {
            let started = Instant::now();
            loop {
                self.frame(Vec::new());
                if done(self) {
                    return;
                }
                assert!(
                    started.elapsed() < Duration::from_secs(20),
                    "live {:?} follows {:?} quality {:?}",
                    self.in_live_view(),
                    self.drawings().get(1).map(|d| d.follow.clone()),
                    self.tab.drawing.follow.probed()
                );
                std::thread::sleep(Duration::from_millis(10));
            }
        }

        /// Where the point is in live view, in pixels.
        fn in_live_view(&self) -> Option<[f32; 2]> {
            let at = self.tab.drawing.follow.in_live_view(1)?;
            Some([at.point[0] * 640.0, at.point[1] * 360.0])
        }

        /// Draws the viewer's drawings once, with these pointer events.
        fn frame(&mut self, events: Vec<Event>) {
            self.time += 0.05;
            let input = RawInput {
                time: Some(self.time),
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 500.0))),
                events,
                ..Default::default()
            };
            let (project, take, tab) = (&self.project, self.take, &mut self.tab);
            let len = project.take(take).unwrap().frames().len();
            let shown = tab.shown(None, len);
            let ctx = self.ctx.clone();
            let live = self
                .live
                .as_ref()
                .filter(|_| matches!(shown, Shown::Live(_)));
            let mut output = ctx.run_ui(input, |ui| {
                tab.follow_drawings(&ctx, project, take, live);
                tab.drawing.mark_placed(ui.painter(), placement());
                tab.drawing_overlay(ui, project, take, shown, live, true);
            });
            output.textures_delta.clear();
            let mut errors = Vec::new();
            self.tab
                .save_drawings(&self.ctx, &mut self.project, self.take, &mut errors);
            assert!(errors.is_empty(), "{errors:?}");
        }

        /// Draws frames until the point is followed through every frame.
        fn settle(&mut self) {
            let started = Instant::now();
            loop {
                self.frame(Vec::new());
                let progress = self.tab.drawing.follow.progress(1);
                if !progress.working && progress.total > 0 && progress.done == progress.total {
                    return;
                }
                assert!(started.elapsed() < Duration::from_secs(60), "{progress:?}");
                std::thread::sleep(Duration::from_millis(10));
            }
        }

        fn frames(&self) -> Vec<u32> {
            self.project.take(self.take).unwrap().frames().to_vec()
        }

        /// Where the point is on the frame at timeline position `i`, in
        /// pixels.
        fn on(&self, i: usize) -> Followed {
            let number = self.frames()[i];
            self.tab.drawing.follow.on_frame(1, number).unwrap()
        }

        fn drag(&mut self, from: Pos2, to: Pos2) {
            let button = |pos, pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            self.frame(vec![Event::PointerMoved(from)]);
            self.frame(vec![button(from, true)]);
            let mid = from + (to - from) / 2.0;
            self.frame(vec![Event::PointerMoved(mid)]);
            self.frame(vec![Event::PointerMoved(to)]);
            self.frame(vec![Event::PointerMoved(to)]);
            self.frame(vec![button(to, false)]);
            self.frame(Vec::new());
        }

        fn click(&mut self, at: Pos2) {
            let button = |pressed| Event::PointerButton {
                pos: at,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            self.frame(vec![Event::PointerMoved(at)]);
            self.frame(vec![button(true)]);
            self.frame(vec![button(false)]);
            self.frame(Vec::new());
        }

        fn drawings(&self) -> Drawings {
            let shot = self.take.shot_id();
            self.project.shot(shot).unwrap().drawings().clone()
        }

        fn anchor(&self) -> Anchor {
            let drawings = self.drawings();
            drawings
                .get(1)
                .unwrap()
                .anchor(self.take.take)
                .unwrap()
                .clone()
        }
    }

    #[test]
    fn a_point_followed_through_the_take_stays_on_the_ball() {
        let mut viewer = Viewer::new(3);
        viewer.settle();
        for i in 0..8 {
            let at = viewer.on(i);
            assert!(!at.lost, "{i}: {at:?}");
            let off = [
                at.point[0] * 640.0 - ball(i)[0],
                at.point[1] * 360.0 - ball(i)[1],
            ];
            assert!(off[0].abs() < 0.3 && off[1].abs() < 0.3, "{i}: {off:?}");
        }
    }

    #[test]
    fn dragging_the_target_places_the_point_by_hand() {
        let mut viewer = Viewer::new(3);
        viewer.settle();
        let target = placement().to_screen(viewer.on(3).point);
        let moved = target + Vec2::new(14.0, -8.0);
        viewer.drag(target + Vec2::new(2.0, 1.0), moved + Vec2::new(2.0, 1.0));
        // Placed on the frame shown, where the target was let go, as one
        // change to undo.
        let anchor = viewer.anchor();
        assert_eq!(anchor.keys.len(), 1, "{anchor:?}");
        assert_eq!(anchor.keys[0].frame, viewer.frames()[3]);
        let placed = placement().to_screen(anchor.keys[0].point);
        assert!(placed.distance(moved) < 0.01, "{placed:?} {moved:?}");
        // Followed from there too, the frame itself kept where it was put.
        viewer.settle();
        let at = viewer.on(3);
        assert!(at.placed);
        assert_eq!(at.point, anchor.keys[0].point);
        // One change to undo, and to redo (AT36, AT38).
        assert_eq!(viewer.tab.history.undo.len(), 1);
        let mut errors = Vec::new();
        viewer
            .tab
            .undo(&mut viewer.project, viewer.take, &mut errors);
        assert!(viewer.anchor().keys.is_empty());
        viewer
            .tab
            .redo(&mut viewer.project, viewer.take, &mut errors);
        assert_eq!(viewer.anchor().keys, anchor.keys);
        assert!(errors.is_empty(), "{errors:?}");
    }

    #[test]
    fn a_tick_under_the_pointer_shows_it_can_be_dragged() {
        let mut viewer = Viewer::with(8, false);
        // The selected line, marked with ticks.
        let shot = viewer.take.shot_id();
        let mut drawings = viewer.drawings();
        drawings.items[0].ticks = Some(Ticks::default());
        viewer.project.set_drawings(shot, drawings.clone()).unwrap();
        let (_, ticks) = screen_ticks(placement(), &drawings.items[0], [0.0, 0.0]).unwrap();
        let tick = ticks.iter().find(|t| !t.key).unwrap();
        viewer.frame(vec![Event::PointerMoved(tick.at)]);
        viewer.frame(vec![Event::PointerMoved(tick.at)]);
        // It is shown held, under a hand that can grab it.
        assert_eq!(viewer.tab.drawing.hovered_tick, Some(tick.index));
        // Away from it, nothing is.
        viewer.frame(vec![Event::PointerMoved(Pos2::new(600.0, 40.0))]);
        assert_eq!(viewer.tab.drawing.hovered_tick, None);
    }

    #[test]
    fn clicking_a_dot_of_the_path_shows_its_frame() {
        let mut viewer = Viewer::new(3);
        viewer.settle();
        let dot = placement().to_screen(viewer.on(6).point);
        viewer.click(dot);
        assert_eq!(viewer.tab.view, View::Frame(6));
        // The drawing stays selected.
        assert_eq!(viewer.tab.drawing.selected, Some(1));
    }

    #[test]
    fn picking_says_how_well_a_point_can_be_followed() {
        let mut viewer = Viewer::new(3);
        viewer.settle();
        viewer.tab.drawing.picking = true;
        let hover = |viewer: &mut Viewer, at: Pos2| -> Quality {
            let started = Instant::now();
            loop {
                viewer.frame(vec![Event::PointerMoved(at)]);
                if let Some(quality) = viewer.tab.pick_quality(placement(), at) {
                    return quality;
                }
                assert!(started.elapsed() < Duration::from_secs(30));
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        let card = Pos2::new(600.0, 325.0);
        assert_eq!(hover(&mut viewer, card), Quality::Plain);
        // A click there is not taken.
        viewer.click(card);
        assert!(viewer.tab.drawing.picking);
        assert_eq!(viewer.anchor().frame, viewer.frames()[0]);
        // On the ball, it is, and the point is followed from the frame shown.
        let on_ball = Pos2::new(ball(3)[0] + 10.0, ball(3)[1] - 5.0);
        assert_eq!(hover(&mut viewer, on_ball), Quality::Good);
        viewer.click(on_ball);
        assert!(!viewer.tab.drawing.picking);
        let anchor = viewer.anchor();
        assert_eq!(anchor.frame, viewer.frames()[3]);
        assert!(placement().to_screen(anchor.point).distance(on_ball) < 0.01);
    }

    fn near(a: [f32; 2], b: [f32; 2], within: f32) -> bool {
        (a[0] - b[0]).abs() < within && (a[1] - b[1]).abs() < within
    }

    #[test]
    fn a_point_picked_in_live_view_before_any_capture_is_followed() {
        let mut viewer = Viewer::with(0, false);
        let start = ball(0);
        viewer.tab.drawing.picking = true;
        let on_ball = Pos2::new(start[0], start[1]);
        viewer.frame(vec![Event::PointerMoved(on_ball)]);
        viewer.wait(|v| v.tab.pick_quality(placement(), on_ball) == Some(Quality::Good));
        viewer.click(on_ball);
        // Picked on the frame the next capture takes, without moving the
        // drawing.
        let next = viewer.project.take(viewer.take).unwrap().next_frame();
        let anchor = viewer.anchor();
        assert_eq!(anchor.frame, next);
        assert_eq!(anchor.shift, [0.0, 0.0]);
        assert!(placement().to_screen(anchor.point).distance(on_ball) < 0.01);
        // Live view follows the ball as it is moved, before any capture.
        let moved = [start[0] + 21.0, start[1] + 9.0];
        viewer.live = Some(live(moved));
        viewer.wait(|v| v.in_live_view().is_some_and(|at| near(at, moved, 0.5)));
        // Captured there: the point is found on the frame captured, and the
        // drawing moved with it.
        let (project, take) = (&mut viewer.project, viewer.take);
        let number = project
            .add_frame_now(take, 0, &capture_of(moved), Some(&picture(moved)))
            .unwrap();
        assert_eq!(number, next);
        viewer.wait(|v| v.anchor().shift != [0.0, 0.0]);
        let anchor = viewer.anchor();
        let point = [anchor.point[0] * 640.0, anchor.point[1] * 360.0];
        assert!(near(point, moved, 0.5), "{point:?}");
        let shift = [anchor.shift[0] * 640.0, anchor.shift[1] * 360.0];
        assert!(near(shift, [21.0, 9.0], 0.5), "{shift:?}");
        viewer.wait(|v| v.tab.drawing.follow.on_frame(1, number).is_some());
    }

    #[test]
    fn dragging_the_target_in_live_view_places_the_point() {
        let mut viewer = Viewer::with(8, true);
        viewer.wait(|v| v.in_live_view().is_some_and(|at| near(at, ball(8), 0.5)));
        let target =
            placement().to_screen(viewer.tab.drawing.follow.in_live_view(1).unwrap().point);
        let moved = target + Vec2::new(12.0, -6.0);
        viewer.drag(target, moved);
        // Found on the frame before the capture point, and placed there by
        // hand.
        viewer.wait(|v| !v.anchor().keys.is_empty());
        let anchor = viewer.anchor();
        assert_eq!(anchor.keys[0].frame, viewer.frames()[7]);
        let placed = [
            anchor.keys[0].point[0] * 640.0,
            anchor.keys[0].point[1] * 360.0,
        ];
        let expected = [ball(7)[0] + 12.0, ball(7)[1] - 6.0];
        assert!(near(placed, expected, 0.5), "{placed:?} {expected:?}");
        // Live view shows it where it was let go.
        let shown = viewer.in_live_view().unwrap();
        assert!(near(shown, [moved.x, moved.y], 0.5), "{shown:?}");
    }

    #[test]
    fn a_point_placed_in_live_view_that_is_not_found_waits_for_the_next_capture() {
        let mut viewer = Viewer::with(4, true);
        viewer.wait(|v| v.in_live_view().is_some());
        // The ball is gone from where it was, and the point set on a plain
        // card where nothing on the frame before looks like it.
        viewer.tab.drawing.picking = true;
        let card = Pos2::new(600.0, 325.0);
        let picture = viewer.live.clone().unwrap();
        let (project, take, frames) = (&viewer.project, viewer.take, viewer.frames());
        viewer.tab.set_in_live_view(
            &viewer.ctx.clone(),
            project,
            take,
            &frames,
            1,
            placement().to_picture(card),
            &picture,
            Setting::Place,
        );
        viewer.wait(|v| !v.tab.drawing.follow.is_locating());
        let anchor = viewer.anchor();
        let next = viewer.project.take(viewer.take).unwrap().next_frame();
        assert_eq!(anchor.keys.len(), 1, "{anchor:?}");
        assert_eq!(anchor.keys[0].frame, next);
    }
}
