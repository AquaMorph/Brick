//! The timeline: frame edit controls, the ruler, and a card for every frame
//! and live view, with holds linked to their frame, and the shot's audio
//! under them (AT9, AT10, AT13, AT16, AT21, AT22, AU9).

use eframe::egui::{
    self, Align, Align2, Color32, FontId, Layout, Pos2, Rect, RichText, Sense, Stroke, Vec2,
};

use crate::camera::Cameras;
use crate::cinematography::fit;
use crate::controls::{BUTTON_HEIGHT, Icon, ToolButton};
use crate::direct::dim;
use crate::keymap::{self, Command};
use crate::theme;
use brick_audio::Peaks;
use brick_project::{Preview, Project, Tag, TakeId};

use std::ops::Range;

/// Sorted starts of image runs, split at the live card on lookup.
#[derive(Default)]
pub(super) struct Runs {
    version: Option<(u64, TakeId)>,
    starts: Vec<usize>,
}

impl Runs {
    fn refresh(&mut self, project: &Project, take: TakeId) {
        let key = Some((project.sequence_version(), take));
        if self.version == key {
            return;
        }
        self.version = key;
        let frames = project.take(take).map_or(&[][..], |t| t.frames());
        self.starts.clear();
        self.starts.push(0);
        self.starts.extend(
            frames
                .windows(2)
                .enumerate()
                .filter_map(|(i, p)| (p[0] != p[1]).then_some(i + 1)),
        );
        self.starts.push(frames.len());
    }
    fn at(&self, index: usize, point: usize) -> Range<usize> {
        let end = self.starts.partition_point(|&i| i <= index);
        if end == self.starts.len() {
            return index..index;
        }
        let run = self.starts[end - 1]..self.starts[end];
        if index < point {
            run.start..run.end.min(point)
        } else {
            run.start.max(point)..run.end
        }
    }
}

/// The live card replaces one gap and has a fixed width at every zoom.
struct Strip {
    pitch: f32,
    point: usize,
    len: usize,
}
const LIVE_EXTRA: f32 = THUMB_SIZE.x + GAP_WIDTH;
impl Strip {
    fn gap(&self, i: usize) -> f32 {
        i as f32 * self.pitch + if i > self.point { LIVE_EXTRA } else { 0.0 }
    }
    fn rect(&self, origin: Pos2, card: Card) -> Rect {
        let (left, width) = match card {
            Card::Live => (self.gap(self.point), LIVE_EXTRA + GAP_WIDTH),
            Card::Frame(i) => (
                self.gap(i + 1) - self.pitch + GAP_WIDTH,
                self.pitch - GAP_WIDTH,
            ),
        };
        Rect::from_min_size(origin + Vec2::new(left, 0.), Vec2::new(width, CARD_HEIGHT))
    }
    fn visible(&self, left: f32, right: f32) -> Range<usize> {
        let first = (((left - LIVE_EXTRA) / self.pitch) as usize).saturating_sub(1);
        let end = (right / self.pitch) as usize + 3;
        first.min(self.len)..end.min(self.len + 1)
    }
}

use super::frame_cache::{FrameKey, Slot, THUMB_PRIORITY};
use super::waveform::{
    DEFAULT_WAVE_HEIGHT, WAVE_GAP, WAVE_HEIGHTS, WaveSlot, wave_open, waveform_strip,
};
use super::xsheet::paint_tag;
use super::{AnimationTab, PANEL_MARGIN, Shown, View, full_uv};

/// Size of a frame in the timeline at its widest, the default width.
const THUMB_SIZE: Vec2 = Vec2::new(108.0, 72.0);

/// The widths the timeline's frames can be set to, narrower to fit more
/// frames in view (AT21).
pub const FRAME_WIDTHS: std::ops::RangeInclusive<u16> = 32..=THUMB_SIZE.x as u16;

const FRAME_WIDTH_SLIDER: f32 = 120.0;

/// How far into the waveform its top edge can be grabbed to make it
/// taller or shorter, besides the gap above it (AU9).
const WAVE_GRAB: f32 = 3.0;

/// Width of the gap between frames, which can be clicked to pick the frame
/// beside it (AT9), or dropped on to move a frame (AT10) or the live view
/// card, and with it the capture point (AT13), there.
const GAP_WIDTH: f32 = 12.0;

/// Height of the ruler above the frames in the timeline (AT16).
const RULER_HEIGHT: f32 = 18.0;

/// Size of the frame numbers on the timeline's ruler.
const RULER_FONT: f32 = 10.5;

/// Height of a card in the timeline: its part of the ruler over its image.
const CARD_HEIGHT: f32 = RULER_HEIGHT + THUMB_SIZE.y;

/// Height of the timeline panel's content: the frame edit controls, the
/// cards, and the scroll bar below them.
pub(super) const TIMELINE_HEIGHT: f32 = BUTTON_HEIGHT + 6.0 + CARD_HEIGHT + theme::SCROLL_BAR_SPACE;

/// The drag payload of the live view card, dragged to move the capture
/// point (AT13).
#[derive(Debug, Clone, Copy)]
struct LiveDrag;

/// Whether a frame or the live view card is being dragged over `response`.
fn dropping_on(response: &egui::Response) -> bool {
    response.dnd_hover_payload::<usize>().is_some()
        || response.dnd_hover_payload::<LiveDrag>().is_some()
}

/// The frame a click at `x` in the gap before frame `gap`, drawn in `rect`,
/// picks: the one on the side of the gap clicked, or the only one beside it.
fn frame_beside_gap(gap: usize, len: usize, rect: Rect, x: f32) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let after = gap == 0 || (gap < len && x > rect.center().x);
    Some(if after { gap } else { gap - 1 })
}

/// What of type `T` is dropped on `response` this frame. Unlike egui's
/// `dnd_release_payload`, it leaves a payload of another type alone, so
/// the frame and the live view card can each be dropped on the same place.
fn dropped<T: std::any::Any + Send + Sync>(response: &egui::Response) -> Option<std::sync::Arc<T>> {
    response.dnd_hover_payload::<T>()?;
    response.dnd_release_payload::<T>()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Card {
    Frame(usize),
    Live,
}

/// A frame's thumbnail in the timeline.
#[derive(Debug, Clone, Copy)]
struct FrameCard {
    /// Timeline position.
    index: usize,
    number: u32,
    /// Repeats the frame before it (AT10).
    held: bool,
    /// It has holds, or is one (AT22).
    in_run: bool,
    /// The first of its frame's holds, where their label goes (AT22).
    first_hold: bool,
    /// The frame after it is one of its holds, joined to it (AT22).
    joined_right: bool,
    /// The last of a frame and its holds, whose right quarter is the hold
    /// handle (AT22).
    handle: bool,
    /// Its hold handle is being dragged (AT22).
    resizing: bool,
    /// Picked up with the frame being dragged to a new place.
    lifted: bool,
    /// The second that starts at this frame, if one does (AT16).
    second: Option<usize>,
    /// Shown in the viewer.
    current: bool,
    selected: bool,
    /// Its row's tag on the X-sheet (AT43).
    tag: Option<Tag>,
}

/// A drag out of the hold handle of a frame's last hold (AT22).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct HoldDrag {
    /// Timeline position of the frame being held.
    start: usize,
    /// How many frames the frame and its holds took when the drag started.
    len: usize,
    /// Where the drag started.
    origin: f32,
    /// How many frames they take when the drag is let go.
    to: usize,
}

/// The share of a frame, at its right, that is its hold handle (AT22).
const HOLD_HANDLE: f32 = 0.25;

/// Whether `x` is on the hold handle of the frame drawn in `rect` (AT22).
fn on_hold_handle(rect: Rect, x: f32) -> bool {
    x >= rect.right() - rect.width() * HOLD_HANDLE && x <= rect.right()
}

/// How many frames a frame and its `len` frames make after the end of
/// their hold handle is dragged `dx` across frames `width` wide: one more
/// or less for each frame's width, gap included, counting from half way
/// across, and never fewer than the frame itself (AT22).
fn run_length_dragged(len: usize, dx: f32, width: f32) -> usize {
    let frames = (dx / (width + GAP_WIDTH)).round();
    if frames >= 0.0 {
        len + frames as usize
    } else {
        len.saturating_sub((-frames) as usize).max(1)
    }
}

/// Outlines `rect` as part of a strip of a frame and its holds: always
/// along its top and bottom, and on a side only where the strip ends
/// (AT22).
fn strip_outline(
    painter: &egui::Painter,
    rect: Rect,
    open_left: bool,
    open_right: bool,
    color: Color32,
) {
    let rect = rect.shrink(0.5);
    let stroke = Stroke::new(1.0, color);
    painter.hline(rect.x_range(), rect.top(), stroke);
    painter.hline(rect.x_range(), rect.bottom(), stroke);
    if !open_left {
        painter.vline(rect.left(), rect.y_range(), stroke);
    }
    if !open_right {
        painter.vline(rect.right(), rect.y_range(), stroke);
    }
}

/// Space between a frame's holds' outline and their arrow and label.
const HOLD_ARROW_INSET: f32 = 6.0;

/// Text size of the label giving how long a frame is held (AT22).
const HOLD_LABEL_SIZE: f32 = 13.0;

/// Draws the part of a frame's holds' arrow from `from` to `to` at `y`,
/// with its head at `to` on the last of them (AT22).
fn hold_arrow(painter: &egui::Painter, from: f32, to: f32, y: f32, head: bool) {
    let stroke = Stroke::new(2.0, theme::text_dim());
    painter.hline(from..=to, y, stroke);
    if head {
        painter.add(egui::Shape::convex_polygon(
            vec![
                Pos2::new(to + 8.0, y),
                Pos2::new(to, y - 6.0),
                Pos2::new(to, y + 6.0),
            ],
            theme::text_dim(),
            Stroke::NONE,
        ));
    }
}

/// Labels a frame's holds, drawn in `area`, with how many frames the frame
/// is `held` for (AT22). The label sits on the middle of their arrow,
/// breaking it like a dimension line, or in their top corner when they are
/// too narrow for that.
fn hold_label(painter: &egui::Painter, area: Rect, held: usize) {
    let galley = painter.layout_no_wrap(
        t!("anim-hold-length", count = held),
        FontId::proportional(HOLD_LABEL_SIZE),
        theme::text(),
    );
    let pad = Vec2::new(8.0, 2.0);
    let size = galley.size() + pad * 2.0;
    // Room for the arrow either side of it, and its head.
    let room = area.width() - 2.0 * HOLD_ARROW_INSET - 28.0;
    let backing = if size.x <= room {
        Rect::from_center_size(area.center() - Vec2::new(4.0, 0.0), size)
    } else {
        Rect::from_min_size(area.min + Vec2::new(HOLD_ARROW_INSET - pad.x, 4.0), size)
    };
    painter.rect_filled(backing, size.y / 2.0, theme::border());
    painter.galley(backing.min + pad, galley, theme::text());
}

/// Draws the frame's holds a hold drag makes, ending at the frame in `rect`,
/// within the timeline's visible `clip` (AT22). Holds added are drawn as
/// holds over what they push along, holds removed are faded, and a label at
/// the new end says how long the frame is held.
fn hold_drag_preview(ctx: &egui::Context, clip: Rect, rect: Rect, drag: HoldDrag, width: f32) {
    let painter = ctx
        .layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::unique("hold_drag"),
        ))
        .with_clip_rect(clip);
    let pitch = width + GAP_WIDTH;
    let end = rect.right() + (drag.to as f32 - drag.len as f32) * pitch;
    if drag.to > drag.len {
        // Holds already there are drawn again, so the arrow runs on to the
        // new end.
        let (left, from) = if drag.len == 1 {
            (
                rect.right() - 1.0,
                rect.right() + GAP_WIDTH + HOLD_ARROW_INSET,
            )
        } else {
            (rect.left(), rect.left())
        };
        let area = Rect::from_x_y_ranges(left..=end, rect.y_range());
        painter.rect_filled(area, 0.0, theme::border());
        hold_arrow(
            &painter,
            from,
            end - HOLD_ARROW_INSET - 14.0,
            rect.center().y,
            true,
        );
        strip_outline(&painter, area, true, false, theme::brick_hover());
    } else if drag.to < drag.len {
        let area = Rect::from_x_y_ranges(end..=rect.right(), rect.y_range());
        painter.rect_filled(area, 0.0, theme::background().gamma_multiply(0.85));
    }
    painter.vline(
        end - 1.0,
        rect.y_range(),
        Stroke::new(2.0, theme::brick_hover()),
    );

    let galley = painter.layout_no_wrap(
        t!("anim-hold-length", count = drag.to),
        FontId::proportional(HOLD_LABEL_SIZE),
        theme::on_brick(),
    );
    let pad = Vec2::new(10.0, 3.0);
    let size = galley.size() + pad * 2.0;
    let label = Rect::from_center_size(Pos2::new(end - 1.0, rect.top()), size);
    painter.rect_filled(label, size.y / 2.0, theme::brick_hover());
    painter.galley(label.min + pad, galley, theme::on_brick());
}

/// A choice from a frame's context menu.
enum MenuChoice {
    Hold(usize),
    Remove(usize),
    CaptureAfter(usize),
    Replace(usize),
}

pub(super) fn timeline_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(theme::background())
        .inner_margin(egui::Margin::symmetric(PANEL_MARGIN, PANEL_MARGIN))
}

/// Where a timeline frame's image is drawn in `rect`, and the part of the
/// image shown there. The image is the size it is in a frame of the widest
/// width, and a narrower frame crops its sides, keeping its middle (AT21).
pub(super) fn cropped(rect: Rect, aspect: f32) -> (Rect, Rect) {
    let widest = Rect::from_center_size(rect.center(), Vec2::new(THUMB_SIZE.x, rect.height()));
    let full = fit(widest, aspect);
    let shown = full.intersect(rect);
    if !full.is_positive() || !shown.is_positive() {
        return (shown, full_uv());
    }
    let uv = |p: Pos2| ((p - full.min) / full.size()).to_pos2();
    (shown, Rect::from_min_max(uv(shown.min), uv(shown.max)))
}

/// The slider that sets the width of the timeline's frames (AT21). A double
/// click returns it to the widest, its default. `editing` holds the width
/// while the slider is dragged, so the settings are saved once when it is
/// let go. Returns the width to save, if one was settled on.
fn frame_width_slider(
    ui: &mut egui::Ui,
    saved: u16,
    editing: &mut Option<u16>,
) -> (egui::Response, Option<u16>) {
    let mut width = editing.unwrap_or(saved);
    ui.spacing_mut().slider_width = FRAME_WIDTH_SLIDER;
    let slider = egui::Slider::new(&mut width, FRAME_WIDTHS)
        .show_value(false)
        .trailing_fill(true);
    // A slider only senses drags, so it never reports a double click
    // without sensing clicks as well.
    let mut response = ui
        .add(slider)
        .interact(Sense::click())
        .on_hover_text(t!("anim-frame-width-hint"));
    if response.double_clicked() {
        width = *FRAME_WIDTHS.end();
        response.mark_changed();
    }
    if response.dragged() {
        *editing = Some(width);
        return (response, None);
    }
    *editing = None;
    let settled = (width != saved).then_some(width);
    (response, settled)
}

/// The waveform's height when its top edge, at `from` high, is dragged
/// `up` (down where negative), within the heights offered (AU9).
fn dragged_wave_height(from: u16, up: f32) -> u16 {
    let (low, high) = (*WAVE_HEIGHTS.start(), *WAVE_HEIGHTS.end());
    (f32::from(from) + up)
        .round()
        .clamp(f32::from(low), f32::from(high)) as u16
}

/// The part of the waveform under the card laid out in `rect` at timeline
/// `position` (AU9). A frame's part reaches halfway into the gaps beside it,
/// and the live view card, which has its gaps inside it, gives their outer
/// halves to the frames beside it, so the parts meet and the waveform runs
/// unbroken.
fn wave_slot(rect: Rect, position: usize, live: bool) -> WaveSlot {
    let reach = if live { -GAP_WIDTH } else { GAP_WIDTH } / 2.0;
    WaveSlot {
        left: rect.left() - reach,
        right: rect.right() + reach,
        position,
        live,
    }
}

/// The second that starts at timeline position `index` at `fps`, if one
/// does. The first second is not marked, as the ruler starts there (AT16).
fn second_mark(index: usize, fps: u32) -> Option<usize> {
    let fps = fps.max(1) as usize;
    (index > 0 && index.is_multiple_of(fps)).then_some(index / fps)
}

/// Splits a timeline card into its ruler and the image below it.
fn split_ruler(cell: Rect) -> (Rect, Rect) {
    let ruler = Rect::from_min_size(cell.min, Vec2::new(cell.width(), RULER_HEIGHT));
    let image = Rect::from_min_max(Pos2::new(cell.left(), ruler.bottom()), cell.max);
    (ruler, image)
}

/// A card's part of the ruler, with its label marked as the playhead when
/// the card is in the viewer (AT16).
fn ruler_label(painter: &egui::Painter, ruler: Rect, text: String, color: Color32, current: bool) {
    painter.rect_filled(ruler, 0.0, theme::surface());
    let color = if current { theme::on_brick() } else { color };
    let galley = painter.layout_no_wrap(text, FontId::proportional(RULER_FONT), color);
    if current {
        let flag = Rect::from_center_size(
            ruler.center(),
            Vec2::new(galley.size().x + 12.0, ruler.height()),
        );
        painter.rect_filled(flag, 0.0, theme::brick());
    }
    painter.galley(ruler.center() - galley.size() / 2.0, galley, color);
}

/// An explicit scope keeps widget IDs stable when scrolling changes how
/// many earlier cards are laid out. A salt alone still includes that count.
fn card_scope(ui: &egui::Ui, gap: usize) -> egui::UiBuilder {
    egui::UiBuilder::new().scope_id(ui.scope_id().with(("timeline_card", gap)))
}

/// The gap before a frame. Clicking it picks the frame on the side clicked
/// (AT9), dropping a frame on it moves the frame there (AT10), and dropping
/// the live view card on it moves the capture point there (AT13).
/// A `linked` gap, between a frame and its holds, is drawn joining them,
/// with their `arrow` through it when it is between two holds (AT22).
fn gap_slot(ui: &mut egui::Ui, linked: bool, arrow: bool) -> egui::Response {
    let (cell, response) =
        ui.allocate_exact_size(Vec2::new(GAP_WIDTH, CARD_HEIGHT), Sense::click());
    if !ui.is_rect_visible(cell) {
        return response;
    }
    let (ruler, rect) = split_ruler(cell);
    ui.painter().rect_filled(ruler, 0.0, theme::surface());
    let painter = ui.painter_at(rect);
    if linked {
        // Fills the gap so the frame and its holds read as one strip,
        // outlined along its top and bottom. A move into it lands after
        // the holds, so it shows no drop line.
        painter.rect_filled(rect, 0.0, theme::border());
        if arrow {
            hold_arrow(&painter, rect.left(), rect.right(), rect.center().y, false);
        }
        strip_outline(&painter, rect, true, true, theme::text_dim());
        return response.on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    let x = rect.center().x;
    let line = |color, width| {
        painter.line_segment(
            [Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())],
            Stroke::new(width, color),
        );
    };
    if dropping_on(&response) {
        line(theme::brick_hover(), 3.0);
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

impl AnimationTab {
    /// The frame edit controls, then the ruler over thumbnails of every frame with the capture
    /// point among them (AT9, AT10, AT11, AT13, AT16, AT21), and the
    /// `waveform` of the shot's audio under them while it is `shown`, as
    /// tall as `wave_height`, which dragging its top edge sets (AU9).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn timeline(
        &mut self,
        ui: &mut egui::Ui,
        project: &mut Project,
        take: TakeId,
        cameras: &mut Cameras,
        errors: &mut Vec<String>,
        shown: Shown,
        frame_width: &mut u16,
        waveform: Option<&Peaks>,
        wave_shown: &mut bool,
        wave_height: &mut u16,
    ) {
        self.runs.refresh(project, take);
        let len = super::frame_count(project, take);
        let point = self.capture_point(len);
        let fps = project.frame_rate().fps();
        let selected = match self.view {
            View::Frame(i) if self.playback.is_none() => Some(i),
            _ => None,
        };

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let undo = ToolButton::icon(Icon::Undo, t!("undo"));
            if ui
                .add_enabled(!self.history.undo.is_empty(), undo)
                .on_hover_text(keymap::hint(ui.ctx(), Command::Undo, t!("undo")))
                .clicked()
            {
                self.undo(project, take, errors);
            }
            let redo = ToolButton::icon(Icon::Redo, t!("redo"));
            if ui
                .add_enabled(!self.history.redo.is_empty(), redo)
                .on_hover_text(keymap::hint(ui.ctx(), Command::Redo, t!("redo")))
                .clicked()
            {
                self.redo(project, take, errors);
            }
            ui.add_space(6.0);
            ui.separator();
            ui.add_space(6.0);
            ui.add_enabled_ui(selected.is_some(), |ui| {
                let index = selected.unwrap_or(0);
                if ui
                    .add(ToolButton::text(t!("anim-hold")))
                    .on_hover_text(t!("anim-hold-hint"))
                    .clicked()
                {
                    self.hold(project, take, index, errors);
                }
                // A frame moves with its holds, past the frame and holds
                // beside it (AT22).
                let run = self.runs.at(index, point);
                if ui
                    .add_enabled(run.start > 0, ToolButton::text(t!("anim-move-left")))
                    .on_hover_text(t!("anim-move-left-hint"))
                    .clicked()
                {
                    let gap = self.runs.at(run.start - 1, point).start;
                    self.move_frame(project, take, index, gap, errors);
                }
                if ui
                    .add_enabled(run.end < len, ToolButton::text(t!("anim-move-right")))
                    .on_hover_text(t!("anim-move-right-hint"))
                    .clicked()
                {
                    let gap = self.runs.at(run.end, point).end;
                    self.move_frame(project, take, index, gap, errors);
                }
                if ui
                    .add(ToolButton::text(t!("anim-replace")))
                    .on_hover_text(keymap::hint(
                        ui.ctx(),
                        Command::Replace,
                        t!("anim-replace-hint"),
                    ))
                    .clicked()
                {
                    self.start_replace(project, take, index);
                }
                if ui
                    .add(ToolButton::text(t!("anim-remove")))
                    .on_hover_text(keymap::hint(
                        ui.ctx(),
                        Command::Remove,
                        t!("anim-remove-hint"),
                    ))
                    .clicked()
                {
                    self.remove(project, take, index, errors);
                }
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (response, settled) =
                    frame_width_slider(ui, *frame_width, &mut self.frame_width_drag);
                if response.changed() {
                    // The frame in the viewer stays in sight as the frames
                    // get narrower or wider.
                    self.follow = true;
                }
                if let Some(width) = settled {
                    *frame_width = width;
                }
                ui.add_space(6.0);
                ui.label(dim(t!("anim-frame-width")))
                    .on_hover_text(t!("anim-frame-width-hint"));
                if waveform.is_some() {
                    ui.add_space(10.0);
                    ui.separator();
                    ui.add_space(10.0);
                    let (name, hint) = if *wave_shown {
                        (t!("anim-hide-waveform"), t!("anim-hide-waveform-hint"))
                    } else {
                        (t!("anim-show-waveform"), t!("anim-show-waveform-hint"))
                    };
                    // On while the waveform is shown.
                    let button = ToolButton::icon(Icon::Waveform, name).toggle(*wave_shown);
                    if ui.add(button).on_hover_text(hint).clicked() {
                        *wave_shown = !*wave_shown;
                    }
                }
                if let Some(frame) = self.replacing_frame() {
                    ui.add_space(10.0);
                    ui.separator();
                    ui.add_space(10.0);
                    let taken = self.replacing.is_some_and(|r| r.taken);
                    if ui
                        .add_enabled(!taken, ToolButton::text(t!("cancel")))
                        .on_hover_text(t!("anim-replace-cancel-hint"))
                        .clicked()
                    {
                        self.cancel_replace();
                        self.stop_capturing();
                    }
                    ui.label(
                        RichText::new(t!("anim-replacing", frame = frame))
                            .color(theme::brick_hover()),
                    );
                } else if self.capture_at.is_some() {
                    ui.add_space(10.0);
                    ui.separator();
                    ui.add_space(10.0);
                    if ui
                        .add(ToolButton::text(t!("anim-capture-at-end")))
                        .on_hover_text(t!("anim-capture-at-end-hint"))
                        .clicked()
                    {
                        self.capture_at = None;
                        self.stop_capturing();
                    }
                    ui.label(
                        RichText::new(t!("anim-capturing-before", frame = point + 1))
                            .color(theme::brick_hover()),
                    );
                }
            });
        });
        ui.add_space(6.0);

        // Toolbar edits may have changed the order.
        self.runs.refresh(project, take);
        let frames = project.take(take).map_or(&[][..], |t| t.frames());
        let len = frames.len();
        let point = self.capture_point(len);
        let tags = project
            .shot(take.shot_id())
            .map(brick_project::Shot::xsheet);
        let width = f32::from(self.frame_width_drag.unwrap_or(*frame_width));
        let strip = Strip {
            pitch: width + GAP_WIDTH,
            point,
            len,
        };
        let ctx = ui.ctx().clone();
        // The black frame playback ends on is no card's (AT7).
        let current = match shown {
            Shown::Frame(i) => Some(Card::Frame(i)),
            Shown::Live(_) => Some(Card::Live),
            Shown::Black(_) => None,
        };
        // The timeline keeps the playing frame in sight.
        if self.playback.as_ref().is_some_and(|p| p.started.is_some()) {
            self.follow = true;
        }

        let mut clicked = None;
        let mut moved = None;
        let mut capture_moved = None;
        let mut menu = None;
        let mut held = None;
        let mut hold_labels = Vec::new();
        // Where each card is, for the waveform under them (AU9).
        let mut slots = Vec::new();
        // The scroll bar has its own strip below the frames, so grabbing it
        // never picks up a frame, and the mouse wheel scrolls sideways.
        theme::scroll_bars(ui);
        ui.style_mut().always_scroll_the_only_direction = true;
        egui::ScrollArea::horizontal()
            .auto_shrink([false, true])
            .scroll_source(egui::scroll_area::ScrollSource {
                drag: egui::scroll_area::DragScroll::Never,
                ..Default::default()
            })
            .show(ui, |ui| {
                // The waveform and the gap above it slide open and shut
                // together, as the panel does (AU9).
                let open = waveform.map_or(0.0, |_| wave_open(ui.ctx(), *wave_shown));
                ui.spacing_mut().item_spacing.y = WAVE_GAP * open;
                // A drag of its edge ends if it is hidden part way through.
                if open < 1.0 {
                    self.wave_height_drag = None;
                }
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    let origin = ui.cursor().min;
                    let clip = ui.clip_rect();
                    let range = strip.visible(clip.left() - origin.x, clip.right() - origin.x);
                    ui.set_min_size(Vec2::new(strip.gap(len + 1) - width, CARD_HEIGHT));
                    if self.follow
                        && let Some(card) = current
                    {
                        let target = strip.rect(origin, card);
                        if self.playback.as_ref().is_some_and(|p| p.started.is_some()) {
                            ui.scroll_to_rect_animation(
                                target,
                                None,
                                egui::style::ScrollAnimation::none(),
                            );
                        } else {
                            ui.scroll_to_rect(target, None);
                        }
                    }
                    let dragged =
                        egui::DragAndDrop::payload::<usize>(&ctx).map(|p| self.runs.at(*p, point));
                    let mut thumbs = std::collections::HashSet::new();
                    // Preserve the waveform's actual start and end even
                    // when the first or last card is outside the viewport.
                    if range.start > 0 {
                        let first = if point == 0 {
                            Card::Live
                        } else {
                            Card::Frame(0)
                        };
                        slots.push(wave_slot(strip.rect(origin, first), 0, point == 0));
                    }
                    ui.add_space(strip.gap(range.start));
                    for gap in range.clone() {
                        ui.scope_builder(card_scope(ui, gap), |ui| {
                            if gap == point {
                                let response =
                                    self.live_card(ui, cameras, current == Some(Card::Live));
                                slots.push(wave_slot(response.rect, point, true));
                                if let Some(from) = dropped::<usize>(&response) {
                                    moved = Some((*from, gap));
                                }
                                if response.clicked() {
                                    clicked = Some(Card::Live);
                                }
                            } else {
                                // Between a frame and its holds the gap is drawn
                                // linking them (AT22).
                                let linked =
                                    gap > 0 && gap < frames.len() && frames[gap - 1] == frames[gap];
                                let arrow = linked && gap >= 2 && frames[gap - 2] == frames[gap];
                                let response = gap_slot(ui, linked, arrow);
                                if let Some(from) = dropped::<usize>(&response) {
                                    moved = Some((*from, gap));
                                }
                                if dropped::<LiveDrag>(&response).is_some() {
                                    capture_moved = Some(gap);
                                }
                                if response.clicked()
                                    && let Some(pointer) = response.interact_pointer_pos()
                                    && let Some(frame) = frame_beside_gap(
                                        gap,
                                        frames.len(),
                                        response.rect,
                                        pointer.x,
                                    )
                                {
                                    clicked = Some(Card::Frame(frame));
                                }
                            }
                            let Some(&number) = frames.get(gap) else {
                                return;
                            };
                            let run = self.runs.at(gap, point);
                            if run.start == gap {
                                thumbs.insert(FrameKey::thumb(number));
                            }
                            let card = FrameCard {
                                index: gap,
                                number,
                                held: gap > run.start,
                                in_run: run.len() > 1,
                                first_hold: gap == run.start + 1,
                                joined_right: gap + 1 < run.end,
                                handle: gap + 1 == run.end,
                                resizing: self
                                    .hold_drag
                                    .is_some_and(|d| gap + 1 == run.end && d.start == run.start),
                                lifted: dragged.as_ref().is_some_and(|run| run.contains(&gap)),
                                second: second_mark(gap, fps),
                                current: current == Some(Card::Frame(gap)),
                                selected: selected == Some(gap),
                                tag: tags.and_then(|sheet| sheet.tag(gap)),
                            };
                            let response = self.thumbnail(ui, &ctx, project, take, card, width);
                            slots.push(wave_slot(response.rect, gap, false));
                            if card.first_hold || (gap == range.start && card.held) {
                                let (_, image) =
                                    split_ruler(strip.rect(origin, Card::Frame(run.start + 1)));
                                hold_labels.push((image, run.len() - 1));
                            }
                            // A drag from the hold handle of a frame's last hold
                            // makes it longer or shorter instead of moving it
                            // (AT22).
                            let last = gap + 1 == run.end;
                            let on_handle = |x: f32| last && on_hold_handle(response.rect, x);
                            if response.drag_started()
                                && let Some(origin) = ctx
                                    .input(|i| i.pointer.press_origin())
                                    .filter(|p| on_handle(p.x))
                            {
                                self.hold_drag = Some(HoldDrag {
                                    start: run.start,
                                    len: run.len(),
                                    origin: origin.x,
                                    to: run.len(),
                                });
                            }
                            let holding =
                                self.hold_drag.is_some_and(|d| last && d.start == run.start);
                            if holding {
                                if let Some(pointer) = ctx.pointer_latest_pos()
                                    && let Some(drag) = &mut self.hold_drag
                                {
                                    drag.to = run_length_dragged(
                                        drag.len,
                                        pointer.x - drag.origin,
                                        width,
                                    );
                                    hold_drag_preview(
                                        &ctx,
                                        ui.clip_rect(),
                                        response.rect,
                                        *drag,
                                        width,
                                    );
                                }
                                ctx.set_cursor_icon(egui::CursorIcon::ResizeColumn);
                                if response.drag_stopped() {
                                    held = self.hold_drag.take();
                                }
                            } else {
                                response.dnd_set_drag_payload(gap);
                                if response.hovered()
                                    && egui::DragAndDrop::payload::<usize>(&ctx).is_none()
                                    && ctx.pointer_latest_pos().is_some_and(|p| on_handle(p.x))
                                {
                                    ctx.set_cursor_icon(egui::CursorIcon::ResizeColumn);
                                }
                            }
                            // Dropped on a frame: before or after it and its
                            // holds, whichever half the pointer is over.
                            let after = || {
                                response
                                    .interact_pointer_pos()
                                    .or(ctx.pointer_latest_pos())
                                    .is_some_and(|p| p.x > response.rect.center().x)
                            };
                            if let Some(from) = dropped::<usize>(&response) {
                                moved = Some((*from, if after() { run.end } else { run.start }));
                            }
                            if dropped::<LiveDrag>(&response).is_some() {
                                capture_moved = Some(if after() { run.end } else { run.start });
                            }
                            if response.clicked() {
                                clicked = Some(Card::Frame(gap));
                            }
                            // A frame captured now could take the place of the one
                            // the menu is about.
                            if response.secondary_clicked() {
                                self.stop_capturing();
                            }
                            response.context_menu(|ui| {
                                if ui.button(t!("anim-hold-frame")).clicked() {
                                    menu = Some(MenuChoice::Hold(gap));
                                }
                                if ui.button(t!("anim-capture-after")).clicked() {
                                    menu = Some(MenuChoice::CaptureAfter(gap));
                                }
                                if ui.button(t!("anim-replace-frame")).clicked() {
                                    menu = Some(MenuChoice::Replace(gap));
                                }
                                ui.separator();
                                if ui.button(t!("anim-remove-frame")).clicked() {
                                    menu = Some(MenuChoice::Remove(gap));
                                }
                            });
                        });
                    }
                    // Keep a viewport's width of decoded neighbors on either
                    // side, so scrolling back does not read them again.
                    let margin = range.len();
                    let near = range.start.saturating_sub(margin)..(range.end + margin).min(len);
                    thumbs.extend(frames[near].iter().map(|&n| FrameKey::thumb(n)));
                    self.frames.retain_thumbnails(&thumbs);
                    if range.end < len || (point == len && range.end == len) {
                        let last = if point == len {
                            Card::Live
                        } else {
                            Card::Frame(len - 1)
                        };
                        slots.push(wave_slot(
                            strip.rect(origin, last),
                            if point == len { len } else { len - 1 },
                            point == len,
                        ));
                    }
                    // Labeled last, so the label of a frame's holds runs over
                    // all of them (AT22).
                    for (first, holds) in hold_labels.drain(..) {
                        let right = first.left() + holds as f32 * (width + GAP_WIDTH) - GAP_WIDTH;
                        let area = Rect::from_x_y_ranges(first.left()..=right, first.y_range());
                        let painter = ui.painter().with_clip_rect(ui.clip_rect().intersect(area));
                        hold_label(&painter, area, holds + 1);
                    }
                    if frames.is_empty() {
                        ui.add_space(12.0);
                        ui.label(dim(t!("anim-no-frames")));
                    }
                });
                if let Some(peaks) = waveform.filter(|_| open > 0.0) {
                    let current = match shown {
                        Shown::Frame(i) => Some((i, false)),
                        Shown::Live(i) => Some((i, true)),
                        Shown::Black(_) => None,
                    };
                    let top = ui.cursor().top();
                    waveform_strip(
                        ui,
                        peaks,
                        fps,
                        &slots,
                        width + GAP_WIDTH,
                        f32::from(self.wave_height_drag.unwrap_or(*wave_height)) * open,
                        current,
                    );
                    // Its top edge, with the gap above it, is dragged to
                    // make it taller or shorter, once it is fully open.
                    if open >= 1.0 {
                        let clip = ui.clip_rect();
                        let edge =
                            Rect::from_x_y_ranges(clip.x_range(), top - WAVE_GAP..=top + WAVE_GRAB);
                        self.wave_edge(ui, edge, wave_height);
                    }
                }
            });
        self.follow = false;
        // A frame captured during a drag could move the ones picked up.
        if self.hold_drag.is_some()
            || egui::DragAndDrop::has_payload_of_type::<usize>(&ctx)
            || egui::DragAndDrop::has_payload_of_type::<LiveDrag>(&ctx)
        {
            self.stop_capturing();
        }
        // A hold drag whose frame went away, or whose release was missed,
        // ends without changing anything.
        if self.hold_drag.is_some() && !ctx.input(|i| i.pointer.primary_down()) {
            self.hold_drag = None;
        }

        if let Some(drag) = held
            && drag.to != drag.len
        {
            let run = drag.start..drag.start + drag.len;
            self.resize_run(project, take, run, drag.to, errors);
        }
        if let Some((from, gap)) = moved {
            self.move_frame(project, take, from, gap, errors);
        }
        if let Some(gap) = capture_moved {
            self.capture_at = (gap < len).then_some(gap);
            self.view = View::Live;
            self.halt();
            self.stop_capturing();
        }
        if clicked.is_some() {
            self.halt();
            self.stop_capturing();
        }
        match clicked {
            Some(Card::Frame(i)) => {
                self.view = if selected == Some(i) {
                    View::Live
                } else {
                    View::Frame(i)
                };
            }
            Some(Card::Live) => self.view = View::Live,
            None => {}
        }
        match menu {
            Some(MenuChoice::Hold(i)) => self.hold(project, take, i, errors),
            Some(MenuChoice::Remove(i)) => self.remove(project, take, i, errors),
            Some(MenuChoice::Replace(i)) => self.start_replace(project, take, i),
            Some(MenuChoice::CaptureAfter(i)) => {
                self.cancel_replace();
                self.capture_at = (i + 1 < len).then_some(i + 1);
                self.view = View::Live;
                self.halt();
                self.stop_capturing();
            }
            None => {}
        }
    }

    /// The waveform's top edge, in `edge`, dragged to make it taller or
    /// shorter and saved as `saved` when let go, or double clicked to
    /// return it to its default height (AU9).
    fn wave_edge(&mut self, ui: &mut egui::Ui, edge: Rect, saved: &mut u16) {
        let response = ui
            .interact(
                edge,
                egui::Id::unique("animation_waveform_edge"),
                Sense::click_and_drag(),
            )
            .on_hover_text(t!("anim-waveform-resize-hint"));
        let ctx = ui.ctx();
        if response.dragged()
            && let (Some(origin), Some(pointer)) = (
                ctx.input(|i| i.pointer.press_origin()),
                ctx.pointer_latest_pos(),
            )
        {
            self.wave_height_drag = Some(dragged_wave_height(*saved, origin.y - pointer.y));
        }
        if response.drag_stopped() {
            if let Some(height) = self.wave_height_drag.take() {
                *saved = height;
            }
        } else if !response.dragged() {
            self.wave_height_drag = None;
        }
        if response.double_clicked() {
            *saved = DEFAULT_WAVE_HEIGHT;
        }
        let active = response.dragged() || response.hovered();
        if active {
            ctx.set_cursor_icon(egui::CursorIcon::ResizeVertical);
            let y = edge.bottom() - WAVE_GRAB;
            ui.painter().with_clip_rect(ui.clip_rect()).hline(
                edge.x_range(),
                y,
                Stroke::new(2.0, theme::brick_hover()),
            );
        }
    }

    /// The live view card at the capture point (AT13).
    fn live_card(
        &mut self,
        ui: &mut egui::Ui,
        cameras: &mut Cameras,
        current: bool,
    ) -> egui::Response {
        let size = Vec2::new(THUMB_SIZE.x + GAP_WIDTH * 2.0, CARD_HEIGHT);
        let (cell, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        response.dnd_set_drag_payload(LiveDrag);
        if !ui.is_rect_visible(cell) {
            return response;
        }
        let (ruler, rect) = split_ruler(cell);
        ruler_label(
            ui.painter(),
            ruler,
            t!("anim-ruler-live"),
            theme::brick_hover(),
            current,
        );
        let card = rect.shrink2(Vec2::new(GAP_WIDTH, 0.0));
        let dropping = response.dnd_hover_payload::<usize>().is_some();
        let lifted = egui::DragAndDrop::has_payload_of_type::<LiveDrag>(ui.ctx());
        let painter = ui.painter_at(rect);
        painter.rect_filled(card, 0.0, theme::background());
        let ctx = ui.ctx().clone();
        if let Some(texture) = cameras.live_texture(&ctx) {
            painter.image(
                texture.id(),
                fit(card, texture.aspect_ratio()),
                full_uv(),
                Color32::WHITE,
            );
        }
        let stroke = if current || dropping {
            Stroke::new(2.0, theme::brick_hover())
        } else {
            Stroke::new(1.0, theme::brick())
        };
        if lifted {
            painter.rect_filled(card, 0.0, Color32::from_black_alpha(160));
        }
        painter.rect_stroke(card, 0.0, stroke, egui::StrokeKind::Inside);
        response
            .on_hover_cursor(egui::CursorIcon::Grab)
            .on_hover_text(t!("anim-live-card-hint"))
    }

    fn thumbnail(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        project: &Project,
        take: TakeId,
        card: FrameCard,
        width: f32,
    ) -> egui::Response {
        let (cell, response) =
            ui.allocate_exact_size(Vec2::new(width, CARD_HEIGHT), Sense::click_and_drag());
        if !ui.is_rect_visible(cell) {
            return response;
        }
        let (ruler, rect) = split_ruler(cell);
        let number = ui.painter().layout_no_wrap(
            (card.index + 1).to_string(),
            FontId::proportional(RULER_FONT),
            theme::text_dim(),
        );
        // The second's label comes first, and on a narrow frame the frame's
        // number gives way to it unless the frame is in the viewer (AT21).
        let mut number_shown = true;
        let mut seconds_label = None;
        if let Some(seconds) = card.second {
            // The tick sits in the gap before the frame, where the second
            // starts.
            let x = ruler.left() - GAP_WIDTH / 2.0;
            let label = ui.painter().layout_no_wrap(
                t!("anim-ruler-seconds", seconds = seconds),
                FontId::proportional(10.0),
                theme::text(),
            );
            let end = x + 3.0 + label.size().x;
            number_shown = card.current || end + 4.0 < ruler.center().x - number.size().x / 2.0;
            seconds_label = Some((x, label));
        }
        if number_shown {
            ruler_label(
                ui.painter(),
                ruler,
                (card.index + 1).to_string(),
                theme::text_dim(),
                card.current,
            );
        } else {
            ui.painter().rect_filled(ruler, 0.0, theme::surface());
        }
        if let Some((x, label)) = seconds_label {
            ui.painter().line_segment(
                [Pos2::new(x, ruler.top()), Pos2::new(x, ruler.bottom())],
                Stroke::new(1.0, theme::text_dim()),
            );
            let top = ruler.center().y - label.size().y / 2.0;
            ui.painter()
                .galley(Pos2::new(x + 3.0, top), label, theme::text());
        }

        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, theme::background());
        let key = FrameKey::thumb(card.number);
        if card.held {
            // A hold shows no image of its own: it is part of the block
            // that extends its frame, with an arrow to where it ends
            // (AT22).
            painter.rect_filled(rect, 0.0, theme::border());
            let from = if card.first_hold {
                rect.left() + HOLD_ARROW_INSET
            } else {
                rect.left()
            };
            let to = if card.handle {
                // Clear of the grip on the hold handle.
                rect.right() - HOLD_ARROW_INSET - 14.0
            } else {
                rect.right()
            };
            hold_arrow(&painter, from, to, rect.center().y, card.handle);
        } else {
            self.frames.request(
                key,
                project.frame_path(take, card.number, Preview::Low),
                THUMB_PRIORITY,
            );
        }
        // Left empty until the frame just captured reaches it (AT49).
        let landing = !card.held && self.landing.on(card.number, rect);
        match self.frames.slot(&key) {
            _ if card.held || landing => {}
            Some(Slot::Ready(texture)) => {
                let (shown, uv) = cropped(rect, texture.aspect_ratio());
                painter.image(texture.id(), shown, uv, Color32::WHITE);
            }
            Some(Slot::Failed(_)) => {
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    t!("anim-missing"),
                    FontId::proportional(12.0),
                    theme::text_dim(),
                );
            }
            _ => {
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    t!("loading"),
                    FontId::proportional(12.0),
                    theme::text_dim(),
                );
            }
        }
        if let Some(tag) = card.tag {
            let corner = Rect::from_min_size(rect.min + Vec2::splat(3.0), Vec2::splat(14.0));
            paint_tag(&painter, corner, tag);
        }
        if card.lifted {
            painter.rect_filled(rect, 0.0, Color32::from_black_alpha(160));
        }

        // Dropping a frame on this one puts it on the side the pointer is.
        if dropping_on(&response)
            && let Some(pointer) = ctx.pointer_latest_pos()
        {
            let x = if pointer.x > rect.center().x {
                rect.right() - 1.5
            } else {
                rect.left() + 1.5
            };
            painter.line_segment(
                [Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())],
                Stroke::new(3.0, theme::brick_hover()),
            );
        }

        let hovered = response.hovered();
        if card.current || card.selected {
            painter.rect_stroke(
                rect,
                0.0,
                Stroke::new(2.0, theme::text()),
                egui::StrokeKind::Inside,
            );
        } else {
            let color = if hovered || card.in_run {
                theme::text_dim()
            } else {
                theme::border()
            };
            // A frame and its holds share one outline, open where they
            // join (AT22).
            strip_outline(&painter, rect, card.held, card.joined_right, color);
        }

        // A grip shows where the hold handle is (AT22).
        let on_handle = ctx
            .pointer_latest_pos()
            .is_some_and(|p| hovered && on_hold_handle(rect, p.x));
        if card.handle && (card.resizing || on_handle) && !card.lifted {
            let grip = Rect::from_center_size(
                Pos2::new(rect.right() - 5.0, rect.center().y),
                Vec2::new(4.0, rect.height() * 0.4),
            );
            painter.rect_filled(grip, 2.0, theme::brick_hover());
        }
        response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(t!(
                "anim-frame-card-hint",
                frame = card.index + 1,
                image = format!("{:06}", card.number)
            ))
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::Modifiers;

    use super::*;

    #[test]
    fn scrolling_keeps_the_same_frame_interaction_id() {
        let ctx = egui::Context::default();
        let frame_id = |first: usize| {
            let mut id = None;
            let output = ctx.run_ui(Default::default(), |ui| {
                ui.horizontal(|ui| {
                    for gap in first..=3 {
                        ui.scope_builder(card_scope(ui, gap), |ui| {
                            gap_slot(ui, false, false);
                            let (_, response) =
                                ui.allocate_exact_size(THUMB_SIZE, Sense::click_and_drag());
                            id = Some(response.id);
                        });
                    }
                });
            });
            output.drop_without_applying_deltas();
            id.unwrap()
        };
        assert_eq!(frame_id(0), frame_id(1));
    }

    #[test]
    fn viewport_work_is_bounded_and_the_live_card_replaces_one_gap() {
        for point in [0, 1234, 100_000] {
            let strip = Strip {
                pitch: 44.,
                point,
                len: 100_000,
            };
            let live = strip.rect(Pos2::ZERO, Card::Live);
            for x in [0., live.left(), 200_000., strip.gap(strip.len) - 800.] {
                let range = strip.visible(x, x + 800.);
                assert!(range.len() < 28);
                if live.right() > x && live.left() < x + 800. {
                    assert!(range.contains(&point));
                }
            }
            if point > 0 {
                assert_eq!(
                    strip.rect(Pos2::ZERO, Card::Frame(point - 1)).right(),
                    live.left()
                );
            }
            if point < strip.len {
                assert_eq!(
                    strip.rect(Pos2::ZERO, Card::Frame(point)).left(),
                    live.right()
                );
            }
        }
    }

    #[test]
    fn indexed_holds_are_split_at_the_capture_point() {
        let frames = [1, 1, 2, 2, 2, 2, 3];
        let runs = Runs {
            version: None,
            starts: vec![0, 2, 6, 7],
        };
        for point in 0..=frames.len() {
            for i in 0..=frames.len() {
                assert_eq!(
                    runs.at(i, point),
                    super::super::edit::run_at(&frames, i, point)
                );
            }
        }
    }

    #[test]
    fn waveform_is_taller_when_its_top_is_dragged_up() {
        assert_eq!(dragged_wave_height(40, 20.0), 60);
        assert_eq!(dragged_wave_height(40, -10.4), 30);
        assert_eq!(dragged_wave_height(40, 5000.0), *WAVE_HEIGHTS.end());
        assert_eq!(dragged_wave_height(40, -5000.0), *WAVE_HEIGHTS.start());
    }

    #[test]
    fn waveform_parts_meet_across_the_gaps() {
        // A gap, a frame, the live view card with its gaps, then a frame.
        let width = 60.0;
        let frame = |left: f32| Rect::from_min_size(Pos2::new(left, 0.0), Vec2::new(width, 90.0));
        let first = frame(GAP_WIDTH);
        let live = Rect::from_min_size(
            Pos2::new(first.right(), 0.0),
            Vec2::new(THUMB_SIZE.x + 2.0 * GAP_WIDTH, 90.0),
        );
        let second = frame(live.right());
        let slots = [
            wave_slot(first, 0, false),
            wave_slot(live, 1, true),
            wave_slot(second, 2, false),
        ];
        for pair in slots.windows(2) {
            assert_eq!(pair[0].right, pair[1].left);
        }
        // Each frame's part is as wide as the frames are apart, so the audio
        // still to come lines up with them.
        assert_eq!(slots[2].right - slots[2].left, width + GAP_WIDTH);
    }

    #[test]
    fn hold_handle_is_the_right_quarter_of_a_frame() {
        let card = Rect::from_min_size(Pos2::new(100.0, 0.0), Vec2::new(108.0, 72.0));
        assert!(!on_hold_handle(card, 100.0));
        assert!(!on_hold_handle(card, 180.0));
        assert!(on_hold_handle(card, 181.0));
        assert!(on_hold_handle(card, 208.0));
        assert!(!on_hold_handle(card, 209.0));
    }

    #[test]
    fn dragging_the_live_card_moves_the_capture_point() {
        use crate::camera::{Capture, Original};
        use brick_project::FrameRate;
        let dir = tempfile::tempdir().unwrap();
        let mut project =
            Project::create(&dir.path().join("Film"), "Film", FrameRate::default()).unwrap();
        let scene = project.add_scene("Scene").unwrap();
        let shot = project.add_shot(scene, "Shot").unwrap();
        let take = project.add_take(shot).unwrap();
        for i in 0..4 {
            let capture = Capture {
                orientation: Default::default(),
                full: Original {
                    extension: "cr3".into(),
                    data: vec![1; 8],
                },
                high_res: vec![1; 4],
            };
            project.add_frame_now(take, i, &capture, None).unwrap();
        }
        let ctx = egui::Context::default();
        // No camera: the test must not depend on the hardware it runs on.
        let mut cameras = Cameras::with_backends(&ctx, None, Vec::new());
        let mut tab = AnimationTab::default();
        let mut time = 0.0;
        let mut frame = |events: Vec<egui::Event>, tab: &mut AnimationTab| {
            time += 0.05;
            let input = egui::RawInput {
                time: Some(time),
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 720.0))),
                events,
                ..Default::default()
            };
            let (mut width, mut shown, mut height) = (64, false, 40);
            let mut errors = Vec::new();
            let len = project.take(take).unwrap().frames().len();
            let view = tab.shown(None, len);
            let mut output = ctx.run_ui(input, |ui| {
                tab.timeline(
                    ui,
                    &mut project,
                    take,
                    &mut cameras,
                    &mut errors,
                    view,
                    &mut width,
                    None,
                    &mut shown,
                    &mut height,
                );
            });
            output.textures_delta.clear();
            assert!(errors.is_empty(), "{errors:?}");
        };
        frame(Vec::new(), &mut tab);
        frame(Vec::new(), &mut tab);
        let mut cards: Vec<Rect> = ctx.viewport(|v| {
            v.prev_pass
                .widgets
                .layers()
                .flat_map(|(_, w)| w.iter())
                .filter(|w| w.sense.senses_drag() && (w.rect.height() - CARD_HEIGHT).abs() < 0.5)
                .map(|w| w.rect)
                .collect()
        });
        cards.sort_by(|a, b| a.left().total_cmp(&b.left()));
        assert_eq!(cards.len(), 5, "{cards:?}");
        // The live card is last; drop it on the left half of the second frame.
        let from = cards[4].center();
        let to = Pos2::new(cards[1].left() + 4.0, cards[1].center().y);
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(vec![egui::Event::PointerMoved(from)], &mut tab);
        frame(vec![button(from, true)], &mut tab);
        let mid = from - Vec2::new(30.0, 0.0);
        frame(vec![egui::Event::PointerMoved(mid)], &mut tab);
        frame(vec![egui::Event::PointerMoved(to)], &mut tab);
        frame(vec![egui::Event::PointerMoved(to)], &mut tab);
        frame(vec![button(to, false)], &mut tab);
        frame(Vec::new(), &mut tab);
        assert_eq!(tab.capture_at, Some(1));
    }

    #[test]
    fn clicking_a_gap_picks_the_frame_on_that_side() {
        let gap = Rect::from_min_size(Pos2::new(100.0, 0.0), Vec2::new(GAP_WIDTH, CARD_HEIGHT));
        let (left, right) = (gap.left() + 1.0, gap.right() - 1.0);
        assert_eq!(frame_beside_gap(2, 5, gap, left), Some(1));
        assert_eq!(frame_beside_gap(2, 5, gap, right), Some(2));
        // The gaps at either end have only one frame beside them.
        assert_eq!(frame_beside_gap(0, 5, gap, left), Some(0));
        assert_eq!(frame_beside_gap(5, 5, gap, right), Some(4));
        assert_eq!(frame_beside_gap(0, 0, gap, right), None);
    }

    #[test]
    fn hold_drag_counts_the_frames_dragged_either_way() {
        let width = 108.0;
        let pitch = width + GAP_WIDTH;
        assert_eq!(run_length_dragged(1, 0.0, width), 1);
        assert_eq!(run_length_dragged(1, 0.4 * pitch, width), 1);
        assert_eq!(run_length_dragged(1, 0.6 * pitch, width), 2);
        assert_eq!(run_length_dragged(1, 3.0 * pitch, width), 4);
        assert_eq!(run_length_dragged(4, -2.0 * pitch, width), 2);
        // The frame itself always stays.
        assert_eq!(run_length_dragged(4, -9.0 * pitch, width), 1);
        // Narrow frames take less dragging per hold.
        assert_eq!(run_length_dragged(1, 3.0 * (36.0 + GAP_WIDTH), 36.0), 4);
    }

    #[test]
    fn narrow_frames_crop_the_sides_of_their_image() {
        let card =
            |width: f32| Rect::from_center_size(Pos2::new(100.0, 50.0), Vec2::new(width, 72.0));
        // At the widest a 3:2 image fills the frame uncropped.
        let (shown, uv) = cropped(card(THUMB_SIZE.x), 1.5);
        assert_eq!(shown, card(THUMB_SIZE.x));
        assert_eq!(uv, full_uv());
        // A frame half as wide shows the middle half of the image, at the
        // same height.
        let (shown, uv) = cropped(card(54.0), 1.5);
        assert_eq!(shown, card(54.0));
        assert!(
            (uv.min.x - 0.25).abs() < 1e-4 && (uv.max.x - 0.75).abs() < 1e-4,
            "{uv:?}"
        );
        assert_eq!((uv.min.y, uv.max.y), (0.0, 1.0));
        // A wide image keeps the height it has at the widest.
        let (shown, uv) = cropped(card(54.0), 16.0 / 9.0);
        assert!((shown.height() - THUMB_SIZE.x * 9.0 / 16.0).abs() < 1e-3);
        assert_eq!(shown.width(), 54.0);
        assert!(uv.min.x > 0.0 && uv.max.x < 1.0);
    }

    #[test]
    fn frame_width_is_saved_when_let_go_and_resets_on_double_click() {
        let ctx = egui::Context::default();
        let mut time = 0.0;
        let mut editing = None;
        // Runs one UI frame and returns the slider and the width it settled on.
        let mut frame = |events: Vec<egui::Event>, saved: u16, editing: &mut Option<u16>| {
            time += 0.05;
            let input = egui::RawInput {
                time: Some(time),
                events,
                ..Default::default()
            };
            let mut result = (Rect::NOTHING, None);
            let mut output = ctx.run_ui(input, |ui| {
                let (response, settled) = frame_width_slider(ui, saved, editing);
                result = (response.rect, settled);
            });
            // No renderer takes the font texture.
            output.textures_delta.clear();
            result
        };
        let widest = *FRAME_WIDTHS.end();
        let (slider, _) = frame(Vec::new(), widest, &mut editing);
        let at = Pos2::new(slider.left() + 2.0, slider.center().y);
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(vec![egui::Event::PointerMoved(at)], widest, &mut editing);
        frame(vec![button(true)], widest, &mut editing);
        let (_, settled) = frame(vec![button(false)], widest, &mut editing);
        let narrow = settled.expect("a click settles on a width");
        assert!(narrow < widest - 40, "{narrow}");
        assert!(FRAME_WIDTHS.contains(&narrow));
        frame(vec![button(true)], narrow, &mut editing);
        let (_, settled) = frame(vec![button(false)], narrow, &mut editing);
        assert_eq!(settled, Some(widest));
        assert_eq!(editing, None);
    }

    #[test]
    fn ruler_marks_where_each_second_starts() {
        assert_eq!(second_mark(0, 12), None);
        assert_eq!(second_mark(11, 12), None);
        assert_eq!(second_mark(12, 12), Some(1));
        assert_eq!(second_mark(13, 12), None);
        assert_eq!(second_mark(24, 12), Some(2));
        assert_eq!(second_mark(30, 30), Some(1));
        assert_eq!(second_mark(16, 8), Some(2));
    }
}
