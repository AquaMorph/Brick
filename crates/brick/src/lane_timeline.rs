//! The timeline the Audio and Lighting tabs share: a ruler over lanes that
//! scroll across, a playhead moved by playback at the project frame rate,
//! zooming with a slider, by pinching, or by scrolling with Ctrl (Cmd on
//! macOS) held, and a transport bar with its play button in the center of
//! the window (AU3, AU12, AU13, LT5, LT9). Each tab draws its own lanes and
//! headers in it.

use std::ops::{Range, RangeInclusive};
use std::time::Instant;

use eframe::egui::{
    self, Align, Align2, Color32, FontId, Layout, Pos2, Rect, Sense, Stroke, TextStyle, Vec2,
};

use crate::animation::{BAR_GROUP_GAP, READOUT_SIZE, readout, until_next};
use crate::controls::{BUTTON_HEIGHT, Icon, ToolButton};
use crate::direct::dim;
use crate::keymap::{self, Command};
use crate::theme;

/// Height of the ruler over the lanes: the seconds in its upper half, the
/// frames and the playhead's frame in its lower half.
pub const RULER_HEIGHT: f32 = 34.0;

/// Height of the strip under the last lane, where the ends of the take and
/// of the planned length are labeled clear of what is on the lanes.
pub const MARKS_HEIGHT: f32 = 16.0;

/// How near the top or bottom of the lanes in view one dragged by its
/// header scrolls them, and how fast, in points a second.
const DRAG_EDGE: f32 = 16.0;
const DRAG_SCROLL: f32 = 500.0;

/// How near a header's bottom edge the pointer resizes the lanes.
const RESIZE_EDGE: f32 = 6.0;

/// Space between a mark's line and its label, and between two labels.
const MARK_GAP: f32 = 4.0;
const MARK_LABEL_GAP: f32 = 10.0;

/// The lane's name sits above a row of icon buttons and the current
/// volume or light setting, even when the lane is stretched taller.
pub const HEADER_NAME_Y: f32 = 14.0;

pub fn header_button(row: Rect, index: usize) -> Rect {
    Rect::from_min_size(
        Pos2::new(
            row.left() + 8.0 + index as f32 * (BUTTON_HEIGHT + 2.0),
            row.top() + 26.0,
        ),
        Vec2::splat(BUTTON_HEIGHT),
    )
}

/// The points a frame can take on the timeline, and the default.
pub const ZOOMS: RangeInclusive<f32> = 2.0..=48.0;
pub const DEFAULT_ZOOM: f32 = 12.0;

/// Room kept between the playhead and the edge of the view when a key moves
/// it out of sight (AU13).
pub const REVEAL_MARGIN: f32 = 48.0;

/// While playing, once the playhead passes this part of the view's width,
/// the view turns a page to put it at [`FOLLOW_START`] (AU12).
const FOLLOW_EDGE: f32 = 0.85;
const FOLLOW_START: f32 = 0.1;

/// Width of the play button, wider than the other transport buttons, as on
/// the Animation tab.
const PLAY_WIDTH: f32 = 40.0;

/// Where the playhead is, playback, and how the timeline is zoomed and
/// scrolled.
#[derive(Debug, Clone, PartialEq)]
pub struct LaneTimeline {
    /// The timeline position, from 0, the playhead is on.
    pub playhead: usize,
    /// The position playback started from and when.
    pub playing: Option<(usize, Instant)>,
    /// How many frames playback runs for.
    pub play_frames: usize,
    /// Points a frame takes on the timeline.
    pub zoom: f32,
    /// How far the timeline is scrolled across, and how wide its view is,
    /// as last drawn.
    pub scroll: f32,
    pub view: f32,
    /// Where to scroll the timeline across to when it is next drawn.
    pub scroll_to: Option<f32>,
    /// Whether to bring the playhead into view when the timeline is next
    /// drawn.
    pub reveal: bool,
    /// How far the lanes are scrolled down, and how tall their view is, as
    /// last drawn.
    down: f32,
    tall: f32,
    /// Whether to bring the lane selected into view when the timeline is
    /// next drawn.
    pub reveal_lane: bool,
    /// Width of the column at the left of the timeline heading each lane,
    /// pinned as the lanes scroll across.
    header_width: f32,
}

/// The lane above the one `selected`, or `below` it, stopping at the ends.
/// With none selected it is the last, or the first.
pub fn lane_beside<T: PartialEq>(
    lanes: impl IntoIterator<Item = T>,
    selected: Option<&T>,
    below: bool,
) -> Option<T> {
    let mut lanes: Vec<T> = lanes.into_iter().collect();
    let last = lanes.len().checked_sub(1)?;
    let at = selected.and_then(|selected| lanes.iter().position(|lane| lane == selected));
    let to = match (at, below) {
        (Some(at), true) => (at + 1).min(last),
        (Some(at), false) => at.saturating_sub(1),
        (None, true) => 0,
        (None, false) => last,
    };
    Some(lanes.swap_remove(to))
}

/// A lane dragged by its header to another place among the others, which
/// make room for it meanwhile (AU3, LT5, MC3).
#[derive(Debug, Clone, PartialEq)]
pub struct LaneDrag<T> {
    lane: T,
    /// How far down the lane the pointer holds it.
    grip: f32,
    /// The place it is dragged to, once the pointer is followed.
    to: Option<usize>,
}

impl<T> LaneDrag<T> {
    /// A drag of `lane`, if one started on its header, drawn in `row`.
    pub fn start(ui: &egui::Ui, header: &egui::Response, lane: T, row: Rect) -> Option<Self> {
        if !header.drag_started_by(egui::PointerButton::Primary) {
            return None;
        }
        let origin = ui.input(|i| i.pointer.press_origin())?;
        Some(Self {
            lane,
            grip: origin.y - row.top(),
            to: None,
        })
    }

    /// Puts the lane dragged where it is dragged to among `lanes`, or ends
    /// the drag when it is no longer one of them. `is` finds it.
    pub fn arrange<L>(drag: &mut Option<Self>, lanes: &mut Vec<L>, is: impl Fn(&L, &T) -> bool) {
        let Some(LaneDrag { lane, to, .. }) = drag else {
            return;
        };
        match (lanes.iter().position(|l| is(l, lane)), *to) {
            (Some(from), Some(to)) => brick_project::move_to(lanes, from, to),
            (Some(_), None) => {}
            (None, _) => *drag = None,
        }
    }

    /// Follows the pointer with the lane dragged, one of `count` lanes
    /// `pitch` apart from `lanes_top` down, scrolling them near the ends of
    /// the view, whose top is covered down to `shown_from`. Once let go,
    /// ends the drag and returns the lane and its new place.
    pub fn follow(
        drag: &mut Option<Self>,
        ui: &egui::Ui,
        (lanes_top, pitch, count): (f32, f32, usize),
        shown_from: f32,
    ) -> Option<(T, usize)> {
        let held = drag.as_mut()?;
        if let Some(pointer) = ui.ctx().pointer_latest_pos() {
            let place = ((pointer.y - held.grip - lanes_top) / pitch).round();
            // Clamped first, so the cast cannot overflow.
            let to = place.clamp(0.0, count.saturating_sub(1) as f32) as usize;
            if held.to.replace(to) != Some(to) {
                ui.ctx().request_repaint();
            }
            let speed = if pointer.y < shown_from + DRAG_EDGE {
                DRAG_SCROLL
            } else if pointer.y > ui.clip_rect().bottom() - DRAG_EDGE {
                -DRAG_SCROLL
            } else {
                0.0
            };
            if speed != 0.0 {
                let by = speed * ui.input(|i| i.stable_dt).min(0.1);
                let animation = egui::style::ScrollAnimation::none();
                ui.scroll_with_delta_animation(Vec2::new(0.0, by), animation);
                ui.ctx().request_repaint();
            }
        }
        if ui.input(|i| i.pointer.primary_down()) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            return None;
        }
        let LaneDrag { lane, to, .. } = drag.take()?;
        Some((lane, to?))
    }
}

/// The part of a lane's header `row` under `shown_from`, where what is
/// pinned over the lanes ends, so only what is in sight takes the pointer.
pub fn header_in_view(row: Rect, shown_from: f32) -> Rect {
    row.with_min_y(row.top().max(shown_from).min(row.bottom()))
}

impl LaneTimeline {
    pub fn new(header_width: f32) -> Self {
        Self {
            playhead: 0,
            playing: None,
            play_frames: 0,
            zoom: DEFAULT_ZOOM,
            scroll: 0.0,
            view: 0.0,
            scroll_to: None,
            reveal: false,
            down: 0.0,
            tall: 0.0,
            reveal_lane: false,
            header_width,
        }
    }

    /// A timeline for another shot, zoomed as this one.
    pub fn fresh(&self) -> Self {
        Self {
            zoom: self.zoom,
            ..Self::new(self.header_width)
        }
    }

    /// Moves the playhead to `to`, stopping playback, and brings it into
    /// view.
    pub fn go_to(&mut self, to: usize) {
        self.playing = None;
        self.playhead = to;
        self.reveal = true;
    }

    /// Plays from the playhead to `end`, or stops. From the last frame, or
    /// past it, it starts over from the first.
    pub fn play_stop(&mut self, end: usize) {
        if self.playing.take().is_some() {
            return;
        }
        let from = if self.playhead + 1 >= end {
            0
        } else {
            self.playhead
        };
        self.play_from(from, end);
        self.reveal = true;
    }

    /// Plays from timeline position `from` to `end`, if there is anything
    /// to play there. Returns whether it plays.
    pub fn play_from(&mut self, from: usize, end: usize) -> bool {
        self.playhead = from;
        self.playing = None;
        if from < end {
            self.play_frames = end - from;
            self.playing = Some((from, Instant::now()));
        }
        self.playing.is_some()
    }

    /// Moves the playhead with playback, by the clock, and stops on the
    /// last frame.
    pub fn advance(&mut self, ctx: &egui::Context, fps: u32) {
        self.advance_playback(ctx, fps, false);
    }

    /// Moves the playhead with playback, by the clock; looping starts over
    /// at the first frame played instead of stopping on the last (MC6).
    pub fn advance_playback(&mut self, ctx: &egui::Context, fps: u32, looping: bool) {
        let Some((from, started)) = self.playing else {
            return;
        };
        let elapsed = started.elapsed();
        let played = (elapsed.as_secs_f64() * f64::from(fps)).floor() as usize;
        if looping && self.play_frames > 0 {
            self.playhead = from + played % self.play_frames;
        } else if played >= self.play_frames {
            self.playing = None;
            self.playhead = from + self.play_frames.saturating_sub(1);
            return;
        } else {
            self.playhead = from + played;
        }
        ctx.request_repaint_after(until_next(elapsed, fps));
    }

    /// Sets how wide frames are, keeping the frame `anchor` points from the
    /// left of the view where it is (AU13).
    pub fn zoom_to(&mut self, zoom: f32, anchor: f32) {
        let zoom = zoom.clamp(*ZOOMS.start(), *ZOOMS.end());
        let frame = (anchor + self.scroll) / self.zoom;
        self.zoom = zoom;
        self.scroll = (frame * zoom - anchor).max(0.0);
        self.scroll_to = Some(self.scroll);
    }

    /// Where on the view a zoom from the toolbar keeps still: the playhead
    /// when it is in sight, or else the middle of the view.
    fn zoom_anchor(&self) -> f32 {
        let head = (self.playhead as f32 + 0.5) * self.zoom - self.scroll;
        if (0.0..=self.view).contains(&head) {
            head
        } else {
            self.view / 2.0
        }
    }

    /// Zooms so `frames` fit the view, from the first frame (AU13).
    pub fn fit(&mut self, frames: usize) {
        if self.view <= 0.0 {
            return;
        }
        let frames = frames.max(1) as f32;
        self.zoom = (self.view * 0.97 / frames).clamp(*ZOOMS.start(), *ZOOMS.end());
        self.scroll = 0.0;
        self.scroll_to = Some(0.0);
    }

    /// Where the timeline has to scroll across to for the playhead: a page
    /// on while playing once it nears the right of the view, or just into
    /// view after a key moved it (AU12, AU13).
    pub fn follow(&mut self) -> Option<f32> {
        let reveal = std::mem::take(&mut self.reveal);
        if self.view <= 0.0 {
            return None;
        }
        let left = self.playhead as f32 * self.zoom;
        let right = left + self.zoom;
        let (start, end) = (self.scroll, self.scroll + self.view);
        if self.playing.is_some() {
            (left < start || right > start + self.view * FOLLOW_EDGE)
                .then(|| (left - self.view * FOLLOW_START).max(0.0))
        } else if reveal {
            let margin = REVEAL_MARGIN.min(self.view / 4.0);
            if left < start + margin {
                Some((left - margin).max(0.0))
            } else if right > end - margin {
                Some(right + margin - self.view)
            } else {
                None
            }
        } else {
            None
        }
    }

    /// How far down the lanes have to scroll for the selected one, which is
    /// at `lane` from the top of the timeline, after a key selected it: just
    /// into view, clear of the `pinned` part at the top.
    fn follow_lane(&mut self, lane: Option<Range<f32>>, pinned: f32) -> Option<f32> {
        if !std::mem::take(&mut self.reveal_lane) || self.tall <= 0.0 {
            return None;
        }
        let lane = lane?;
        if lane.start < self.down + pinned {
            Some((lane.start - pinned).max(0.0))
        } else if lane.end > self.down + self.tall {
            // One taller than the view shows from its top.
            Some((lane.end - self.tall).min(lane.start - pinned).max(0.0))
        } else {
            None
        }
    }

    /// The timeline position at `x`, on a timeline starting at `left`.
    pub fn index_at(&self, x: f32, left: f32) -> usize {
        ((x - left) / self.zoom).max(0.0).floor() as usize
    }

    /// How many frames the timeline runs to: past the shot's `frames` and
    /// the playhead, ten seconds at the least, and two seconds more to drop
    /// things into.
    pub fn reach(&self, frames: usize, fps: u32) -> usize {
        let fps = fps.max(1) as usize;
        frames.max(self.playhead + 1).max(10 * fps) + 2 * fps
    }

    /// The area the lanes scroll across in, zooming around the pointer
    /// first where it is pinched or scrolled with Ctrl (Cmd on macOS)
    /// held, and scrolled to where the playhead has to be seen, and the
    /// lane selected, which is at `lane` from the top, under the `pinned`
    /// part that stays there.
    pub fn scroll_area(
        &mut self,
        ui: &mut egui::Ui,
        lane: Option<Range<f32>>,
        pinned: f32,
    ) -> egui::ScrollArea {
        let view = ui.max_rect();
        if ui.rect_contains_pointer(view) {
            let delta = ui.input(eframe::egui::InputState::zoom_delta);
            if delta != 1.0
                && let Some(pointer) = ui.ctx().pointer_hover_pos()
            {
                self.zoom_to(
                    self.zoom * delta,
                    pointer.x - view.left() - self.header_width,
                );
            }
        }
        theme::scroll_bars(ui);
        let mut scroll = egui::ScrollArea::both()
            .auto_shrink([false, false])
            .scroll_source(egui::scroll_area::ScrollSource {
                drag: egui::scroll_area::DragScroll::Never,
                ..Default::default()
            });
        let follow = self.follow();
        if let Some(offset) = self.scroll_to.take().or(follow) {
            scroll = scroll.horizontal_scroll_offset(offset);
        }
        if let Some(offset) = self.follow_lane(lane, pinned) {
            scroll = scroll.vertical_scroll_offset(offset);
        }
        scroll
    }

    /// Notes how far the lanes were scrolled and how large their view was.
    pub fn scrolled<R>(&mut self, output: &egui::scroll_area::ScrollAreaOutput<R>) {
        let offset = output.state.clamped_offset();
        (self.scroll, self.down) = (offset.x, offset.y);
        self.tall = output.inner_rect.height();
        self.view = (output.inner_rect.width() - self.header_width).max(0.0);
    }

    /// The frame under the pointer, other than the playhead's, while it is
    /// over the lanes' `clip` past the headers, to see where a click puts
    /// the playhead.
    pub fn hovered(&self, ui: &egui::Ui, clip: Rect, left: f32) -> Option<usize> {
        let headers = clip.left() + self.header_width;
        ui.ctx()
            .pointer_hover_pos()
            .filter(|p| clip.contains(*p) && p.x >= headers && ui.rect_contains_pointer(clip))
            .map(|p| self.index_at(p.x, left))
            .filter(|index| *index != self.playhead)
    }

    /// Draws over the lanes `below` the ruler: where the take's frames end
    /// and the planned length of the X-sheet (AT23), labeled in the
    /// strip at the bottom of `area` ([`MARKS_HEIGHT`]), a line on the frame under the pointer, and the playhead.
    pub fn paint_marks(
        &self,
        ui: &egui::Ui,
        area: Rect,
        below: Rect,
        left: f32,
        (take, planned): (usize, usize),
        hovered: Option<usize>,
    ) {
        let x = |index: f64| left + index as f32 * self.zoom;
        let painter = ui.painter_at(area);
        let marks: Vec<_> = [
            (take, t!("audio-take-end", count = take)),
            (planned, t!("audio-planned-end", count = planned)),
        ]
        .into_iter()
        .filter(|(frames, _)| *frames > 0)
        .map(|(frames, label)| {
            let font = FontId::proportional(11.0);
            let galley = painter.layout_no_wrap(label, font, theme::text_dim());
            (x(frames as f64), galley)
        })
        .collect();
        let mut starts: Vec<f32> = marks.iter().map(|(at, _)| at + MARK_GAP).collect();
        if let [(take_at, take), (planned_at, planned)] = marks.as_slice() {
            let (take, planned) = (take.size().x, planned.size().x);
            starts = if take_at <= planned_at {
                let (first, second) = label_starts((*take_at, take), (*planned_at, planned), left);
                vec![first, second]
            } else {
                let (first, second) = label_starts((*planned_at, planned), (*take_at, take), left);
                vec![second, first]
            };
        }
        for ((at, galley), start) in marks.into_iter().zip(starts) {
            painter.vline(at, below.y_range(), Stroke::new(1.0, theme::text_dim()));
            let top = area.bottom() - f32::midpoint(MARKS_HEIGHT, galley.size().y);
            painter.galley(Pos2::new(start, top), galley, theme::text_dim());
        }
        if let Some(index) = hovered {
            painter.vline(
                x(index as f64 + 0.5),
                below.y_range(),
                Stroke::new(1.0, theme::text_dim().gamma_multiply(0.5)),
            );
        }
        let head = Rect::from_x_y_ranges(
            x(self.playhead as f64)..=x(self.playhead as f64 + 1.0),
            below.y_range(),
        );
        painter.rect_filled(head, 0.0, theme::brick().gamma_multiply(0.18));
        painter.vline(
            head.center().x,
            below.y_range(),
            Stroke::new(1.5, theme::brick_hover()),
        );
    }

    /// Moves the playhead where `response` is pressed or dragged. Pressing
    /// stops playback (LT9, MC3).
    pub fn scrub(&mut self, response: &egui::Response, left: f32) -> bool {
        if response.is_pointer_button_down_on()
            && let Some(pointer) = response.interact_pointer_pos()
        {
            self.playing = None;
            self.playhead = self.index_at(pointer.x, left);
            return true;
        }
        false
    }

    /// The ruler, which moves the playhead where it is pressed or dragged.
    /// Returns whether it moved it.
    #[allow(clippy::too_many_arguments)]
    pub fn ruler(
        &mut self,
        ui: &egui::Ui,
        id: &'static str,
        rect: Rect,
        fps: u32,
        reach: usize,
        left: f32,
        hovered: Option<usize>,
    ) -> bool {
        let response = ui.interact(rect, egui::Id::unique(id), Sense::click_and_drag());
        let scrubbed = self.scrub(&response, left);
        self.paint_ruler(ui, rect, fps, reach, left, hovered);
        response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(t!("lighting-ruler-hint"));
        scrubbed
    }

    /// Draws the ruler in `rect`: the seconds labeled as far apart as they
    /// fit, a tick on every frame and their numbers where frames are wide
    /// enough, the frame under the pointer, and the playhead's frame.
    pub fn paint_ruler(
        &self,
        ui: &egui::Ui,
        rect: Rect,
        fps: u32,
        reach: usize,
        left: f32,
        hovered: Option<usize>,
    ) {
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, theme::surface());
        painter.hline(
            rect.x_range(),
            rect.bottom() - 0.5,
            Stroke::new(1.0, theme::border()),
        );
        let zoom = self.zoom;
        let clip = ui.clip_rect();
        let fps = fps.max(1) as usize;
        let first = ((clip.left() - left) / zoom).max(0.0) as usize;
        let last = ((((clip.right() - left) / zoom).ceil().max(0.0)) as usize + 1).min(reach);
        let seconds = labeled_seconds(fps, zoom);
        let numbers = numbered_frames(zoom);
        for frame in first..last {
            let at = left + frame as f32 * zoom;
            if frame.is_multiple_of(fps) {
                let second = frame / fps;
                let labeled = second.is_multiple_of(seconds);
                let top = if labeled { rect.top() } else { rect.center().y };
                painter.vline(at, top..=rect.bottom(), Stroke::new(1.0, theme::text_dim()));
                if labeled {
                    painter.text(
                        Pos2::new(at + 4.0, rect.top() + 2.0),
                        Align2::LEFT_TOP,
                        t!("anim-ruler-seconds", seconds = second),
                        FontId::proportional(11.0),
                        theme::text(),
                    );
                }
            } else if zoom >= 4.0 {
                painter.vline(
                    at,
                    (rect.bottom() - 4.0)..=rect.bottom(),
                    Stroke::new(1.0, theme::border()),
                );
            }
            if numbers.is_some_and(|n| (frame + 1).is_multiple_of(n)) {
                painter.text(
                    Pos2::new(at + zoom / 2.0, rect.bottom() - 10.0),
                    Align2::CENTER_CENTER,
                    (frame + 1).to_string(),
                    FontId::proportional(9.5),
                    theme::text_dim(),
                );
            }
        }
        let center = |index: usize| left + (index as f32 + 0.5) * zoom;
        if let Some(index) = hovered {
            flag(
                &painter,
                rect,
                center(index),
                index,
                theme::border(),
                theme::text(),
            );
        }
        flag(
            &painter,
            rect,
            center(self.playhead),
            self.playhead,
            theme::brick(),
            theme::on_brick(),
        );
    }

    /// The zoom slider, which a double click returns to its default, and a
    /// Fit button zooming so `frames` fit the view, at the right of a
    /// toolbar (AU3, AU13).
    pub fn zoom_controls(&mut self, ui: &mut egui::Ui, frames: usize) {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui
                .add_enabled(frames > 0, ToolButton::text(t!("zoom-fit")))
                .on_hover_text(t!("audio-fit-hint"))
                .clicked()
            {
                self.fit(frames);
            }
            ui.add_space(8.0);
            ui.spacing_mut().slider_width = 140.0;
            let before = self.zoom;
            let anchor = self.zoom_anchor();
            let slider = egui::Slider::new(&mut self.zoom, ZOOMS)
                .show_value(false)
                .trailing_fill(true);
            let mut response = ui
                .add(slider)
                .interact(Sense::click())
                .on_hover_text(t!("audio-zoom-hint"));
            if response.double_clicked() {
                self.zoom = DEFAULT_ZOOM;
                response.mark_changed();
            }
            if self.zoom != before {
                let zoom = self.zoom;
                self.zoom = before;
                self.zoom_to(zoom, anchor);
            }
            ui.label(dim(t!("zoom")));
        });
    }
}

/// The background of a lane's header, marked at its left edge when selected.
pub fn paint_header(painter: &egui::Painter, row: Rect, selected: bool, hovered: bool) {
    let fill = if selected {
        theme::border()
    } else if hovered {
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
}

/// The bottom edge of a lane's header, which resizes every lane, and puts
/// them back to `default` on a double click (LT8, AU17). `height` is what
/// they are now. Returns the height they are dragged to.
pub fn resize_edge(
    ui: &egui::Ui,
    id: egui::Id,
    row: Rect,
    height: f32,
    default: u16,
    heights: RangeInclusive<u16>,
) -> Option<f32> {
    let edge = Rect::from_x_y_ranges(
        row.x_range(),
        (row.bottom() - RESIZE_EDGE / 2.0)..=(row.bottom() + RESIZE_EDGE / 2.0),
    );
    let edge = ui
        .interact(edge, id, Sense::click_and_drag())
        .on_hover_cursor(egui::CursorIcon::ResizeVertical);
    if edge.hovered() || edge.dragged() {
        ui.painter().hline(
            row.x_range(),
            row.bottom(),
            Stroke::new(2.0, theme::brick_hover()),
        );
    }
    if edge.double_clicked() {
        Some(f32::from(default))
    } else if edge.dragged() {
        let range = f32::from(*heights.start())..=f32::from(*heights.end());
        Some((height + edge.drag_delta().y).clamp(*range.start(), *range.end()))
    } else {
        None
    }
}

/// `delta` along only the axis it is longer on, for a drag with Shift held.
pub fn one_axis(delta: Vec2) -> Vec2 {
    if delta.x.abs() >= delta.y.abs() {
        Vec2::new(delta.x, 0.0)
    } else {
        Vec2::new(0.0, delta.y)
    }
}

/// The bar under the timeline, laid out as the Animation tab's transport
/// bar (AT14): at its left the playhead's position as a timecode and as its
/// frame of `end` if there is one, then the transport controls `tab` draws
/// with `controls`, which returns where its play button's center is, put so
/// that button sits at `center` across the window, and what `tab` draws with
/// `right` at the right, from right to left. `id` tells the bar apart from
/// other tabs'.
#[allow(clippy::too_many_arguments)]
pub fn transport_bar<T>(
    ui: &mut egui::Ui,
    tab: &mut T,
    id: &'static str,
    fps: u32,
    playhead: usize,
    end: Option<usize>,
    center: f32,
    right: impl FnOnce(&mut T, &mut egui::Ui),
    controls: impl FnOnce(&mut T, &mut egui::Ui) -> f32,
) {
    let bar = ui.max_rect();
    let readout_end = readout(ui.painter(), bar, fps, playhead, READOUT_SIZE);
    let position = match end {
        Some(0) => t!("frame-position", frame = 0, frames = 0),
        Some(end) => t!("frame-position", frame = playhead + 1, frames = end),
        None => t!("frame-number", frame = playhead + 1),
    };
    let end = end.unwrap_or(1);
    // As wide as the longest position the shot can have, so the controls
    // beside it never move as the playhead does.
    let widest = t!("frame-position", frame = end, frames = end);
    let width = ui
        .painter()
        .layout_no_wrap(widest, TextStyle::Body.resolve(ui.style()), theme::text())
        .size()
        .x;
    let label = Rect::from_min_size(
        Pos2::new(readout_end + 12.0, bar.top()),
        Vec2::new(width, bar.height()),
    );
    ui.put(label, egui::Label::new(dim(position)).selectable(false));

    let right_start = ui
        .scope_builder(
            egui::UiBuilder::new()
                .max_rect(bar)
                .layout(Layout::right_to_left(Align::Center)),
            |ui| right(tab, ui),
        )
        .response
        .rect
        .left();

    // The play button is kept clear of the groups beside it where the window
    // is narrow.
    // Where it is in its group and how wide the group is are measured as
    // they are drawn and used from the next frame on.
    let layout_id = egui::Id::unique(id);
    let measured = ui.data(|d| d.get_temp::<(f32, f32)>(layout_id));
    let (play_offset, group_width) = measured.unwrap_or((0.0, 0.0));
    let left = (center - play_offset)
        .min(right_start - BAR_GROUP_GAP - group_width)
        .max(label.right() + BAR_GROUP_GAP);
    let rect = Rect::from_min_max(Pos2::new(left, bar.top()), bar.max);
    let inner = ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| controls(tab, ui),
    );
    let group = inner.response.rect;
    let used = (inner.inner - group.left(), group.width());
    match measured {
        None => ui.ctx().request_discard("center the play button"),
        Some((offset, width)) if (offset - used.0).abs() > 0.5 || (width - used.1).abs() > 0.5 => {
            ui.ctx().request_repaint();
        }
        Some(_) => {}
    }
    ui.data_mut(|d| d.insert_temp(layout_id, used));
}

/// A transport button: its icon, name, hint, command, and whether it can be
/// pressed.
pub type TransportButton = (Icon, String, String, Command, bool);

/// The transport buttons, the one running `play` wider than the others, as
/// on the Animation tab. Returns where the play button's center is, and the
/// command of the button clicked.
pub fn transport_buttons(
    ui: &mut egui::Ui,
    buttons: impl IntoIterator<Item = TransportButton>,
    play: Command,
) -> (f32, Option<Command>) {
    let mut play_center = ui.cursor().left();
    let mut clicked = None;
    ui.spacing_mut().item_spacing.x = 2.0;
    for (icon, name, hint, command, enabled) in buttons {
        let button = ToolButton::icon(icon, name).min_width(if command == play {
            PLAY_WIDTH
        } else {
            BUTTON_HEIGHT
        });
        let hint = keymap::hint(ui.ctx(), command, hint);
        let response = ui.add_enabled(enabled, button).on_hover_text(hint);
        if command == play {
            play_center = response.rect.center().x;
        }
        if response.clicked() {
            clicked = Some(command);
            ui.ctx().request_repaint();
        }
    }
    (play_center, clicked)
}

/// The commands of a tab whose lanes have keys, as its transport buttons
/// run them.
pub struct KeyedCommands {
    pub first: Command,
    pub previous_key: Command,
    pub previous: Command,
    pub play: Command,
    pub next: Command,
    pub next_key: Command,
    pub last: Command,
}

/// What the previous key, play, and next key buttons do, as their tooltips
/// say it.
pub struct KeyedHints {
    pub previous_key: String,
    pub play: String,
    pub next_key: String,
}

/// The buttons going to the first frame, the previous key, a frame back,
/// playing, a frame on, the next key, and to the `end` (LT9, MC6). `steps`
/// is whether the playhead can go a frame back and a frame on, and `keys`
/// is whether there is a key before the playhead and one after it. Returns
/// where the play button's center is and the command clicked.
pub fn keyed_transport(
    ui: &mut egui::Ui,
    timeline: &LaneTimeline,
    end: usize,
    steps: (bool, bool),
    keys: (bool, bool),
    run: KeyedCommands,
    hints: KeyedHints,
) -> (f32, Option<Command>) {
    let moves = end > 0 || timeline.playhead > 0;
    let play = if timeline.playing.is_some() {
        (
            Icon::Stop,
            t!("audio-stop"),
            t!("audio-stop-hint"),
            run.play,
            true,
        )
    } else {
        (Icon::Play, t!("play"), hints.play, run.play, end > 0)
    };
    let buttons: [TransportButton; 7] = [
        (
            Icon::First,
            t!("first-frame"),
            t!("first-frame-hint"),
            run.first,
            moves,
        ),
        (
            Icon::PreviousKey,
            t!("shortcut-lighting-previous-key"),
            hints.previous_key,
            run.previous_key,
            keys.0,
        ),
        (
            Icon::Previous,
            t!("previous-frame"),
            t!("step-back-hint"),
            run.previous,
            steps.0,
        ),
        play,
        (
            Icon::Next,
            t!("next-frame"),
            t!("step-forward-hint"),
            run.next,
            steps.1,
        ),
        (
            Icon::NextKey,
            t!("shortcut-lighting-next-key"),
            hints.next_key,
            run.next_key,
            keys.1,
        ),
        (
            Icon::Last,
            t!("shortcut-lighting-last"),
            t!("lighting-last-hint"),
            run.last,
            end > 0,
        ),
    ];
    transport_buttons(ui, buttons, run.play)
}

/// Undo and redo, at the right of the transport bar, each with its command
/// and whether there is anything to undo or redo. The right to left layout
/// puts redo first. Returns the command of the button clicked.
pub fn history_buttons(
    ui: &mut egui::Ui,
    (undo, can_undo): (Command, bool),
    (redo, can_redo): (Command, bool),
) -> Option<Command> {
    ui.spacing_mut().item_spacing.x = 2.0;
    let mut clicked = None;
    for (icon, label, command, enabled) in [
        (Icon::Redo, t!("redo"), redo, can_redo),
        (Icon::Undo, t!("undo"), undo, can_undo),
    ] {
        let hint = keymap::hint(ui.ctx(), command, label.clone());
        if ui
            .add_enabled(enabled, ToolButton::icon(icon, label))
            .on_hover_text(hint)
            .clicked()
        {
            clicked = Some(command);
            ui.ctx().request_repaint();
        }
    }
    clicked
}

/// A lane height dragged to, as saved: whole points within `heights`.
pub fn lane_height_of(height: f32, heights: RangeInclusive<u16>) -> u16 {
    // Clamped first, so the cast cannot overflow.
    height
        .round()
        .clamp(f32::from(*heights.start()), f32::from(*heights.end())) as u16
}

/// Every how many seconds the ruler labels, so the labels stay apart.
fn labeled_seconds(fps: usize, zoom: f32) -> usize {
    let second = fps as f32 * zoom;
    [1, 2, 5, 10, 15, 30, 60, 120, 300]
        .into_iter()
        .find(|n| *n as f32 * second >= 40.0)
        .unwrap_or(600)
}

/// Every how many frames the ruler numbers them, when frames are wide
/// enough for it.
fn numbered_frames(zoom: f32) -> Option<usize> {
    [1, 2, 5, 10].into_iter().find(|n| *n as f32 * zoom >= 24.0)
}

/// A frame's number in a tag on the lower half of the ruler, centered on
/// `x`: the playhead's, or the frame under the pointer.
fn flag(painter: &egui::Painter, ruler: Rect, x: f32, index: usize, fill: Color32, text: Color32) {
    let galley = painter.layout_no_wrap((index + 1).to_string(), FontId::proportional(11.0), text);
    let size = galley.size() + Vec2::new(10.0, 2.0);
    let rect = Rect::from_center_size(Pos2::new(x, ruler.bottom() - 1.0 - size.y / 2.0), size);
    painter.rect_filled(rect, 3.0, fill);
    painter.galley(rect.center() - galley.size() / 2.0, galley, text);
}

/// Where the labels of two marks start, each mark given as where it is and
/// how wide its label is, the `first` no further on than the `second`. Each
/// is at the right of its mark. Where they would run into each other the
/// first goes to the left of its mark, or, with no room for it after `left`,
/// the second starts after it.
fn label_starts(first: (f32, f32), second: (f32, f32), left: f32) -> (f32, f32) {
    let (start, next) = (first.0 + MARK_GAP, second.0 + MARK_GAP);
    let end = start + first.1 + MARK_LABEL_GAP;
    let before = first.0 - MARK_GAP - first.1;
    if end <= next {
        (start, next)
    } else if before >= left {
        (before, next)
    } else {
        (start, end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn timeline() -> LaneTimeline {
        LaneTimeline::new(0.0)
    }

    #[test]
    fn preview_loops_within_the_recorded_range() {
        let mut timeline = timeline();
        let ctx = egui::Context::default();
        timeline.play_from(7, 10);
        timeline.playing = Some((
            7,
            Instant::now()
                .checked_sub(std::time::Duration::from_secs(7))
                .unwrap(),
        ));
        timeline.advance_playback(&ctx, 1, true);
        assert_eq!(timeline.playhead, 8);
        assert!(timeline.playing.is_some());
        timeline.advance(&ctx, 1);
        assert_eq!(timeline.playhead, 9);
        assert!(timeline.playing.is_none());
    }

    #[test]
    fn a_lane_a_key_selects_is_scrolled_into_view() {
        // Lanes 100 to 300 points down are in view, under a ruler of 40.
        let timeline = LaneTimeline {
            down: 100.0,
            tall: 200.0,
            reveal_lane: true,
            ..timeline()
        };
        let to = |lane: Range<f32>| timeline.clone().follow_lane(Some(lane), 40.0);
        assert_eq!(to(150.0..200.0), None);
        assert_eq!(to(120.0..170.0), Some(80.0), "under the ruler");
        assert_eq!(to(40.0..90.0), Some(0.0), "the first");
        assert_eq!(to(280.0..330.0), Some(130.0), "below");
        assert_eq!(to(310.0..500.0), Some(270.0), "taller than the view");
        // Only once, so the lanes can be scrolled away from it.
        let mut timeline = timeline;
        assert!(timeline.follow_lane(Some(0.0..90.0), 40.0).is_some());
        assert_eq!(timeline.follow_lane(Some(0.0..90.0), 40.0), None);
    }

    #[test]
    fn zooming_keeps_the_anchor_still() {
        let mut timeline = LaneTimeline {
            zoom: 10.0,
            scroll: 200.0,
            view: 600.0,
            ..timeline()
        };
        // The frame 100 points into the view is frame 30.
        timeline.zoom_to(20.0, 100.0);
        assert_eq!(timeline.zoom, 20.0);
        assert_eq!(timeline.scroll_to, Some(500.0));
        assert_eq!((100.0 + timeline.scroll) / timeline.zoom, 30.0);
        // Zooming is kept to its range, and never scrolls before the start.
        timeline.zoom_to(1000.0, 0.0);
        assert_eq!(timeline.zoom, *ZOOMS.end());
        timeline.zoom_to(0.1, 0.0);
        assert_eq!(timeline.zoom, *ZOOMS.start());
        assert!(timeline.scroll >= 0.0);
    }

    #[test]
    fn fitting_shows_the_whole_shot() {
        let mut timeline = LaneTimeline {
            view: 1000.0,
            scroll: 300.0,
            ..timeline()
        };
        timeline.fit(50);
        assert!(50.0 * timeline.zoom <= 1000.0);
        assert!(50.0 * timeline.zoom > 900.0);
        assert_eq!(timeline.scroll_to, Some(0.0));
    }

    #[test]
    fn playback_turns_pages_to_follow_the_playhead() {
        let mut timeline = LaneTimeline {
            zoom: 10.0,
            view: 1000.0,
            playing: Some((0, Instant::now())),
            ..timeline()
        };
        timeline.playhead = 50;
        assert_eq!(timeline.follow(), None);
        // Past 85% of the view, the playhead goes to 10% of it.
        timeline.playhead = 85;
        assert_eq!(timeline.follow(), Some(750.0));
        // Scrolled away from it, the view comes back.
        timeline.scroll = 3000.0;
        timeline.playhead = 10;
        assert_eq!(timeline.follow(), Some(0.0));
    }

    #[test]
    fn keys_bring_the_playhead_into_view() {
        let mut timeline = LaneTimeline {
            zoom: 10.0,
            view: 1000.0,
            playhead: 200,
            ..timeline()
        };
        // Not asked to, the view stays.
        assert_eq!(timeline.follow(), None);
        timeline.reveal = true;
        assert_eq!(timeline.follow(), Some(2010.0 + REVEAL_MARGIN - 1000.0));
        assert!(!timeline.reveal);
        timeline.playhead = 5;
        timeline.reveal = true;
        assert_eq!(timeline.follow(), None);
    }

    #[test]
    fn lane_heights_are_saved_whole_and_in_range() {
        assert_eq!(lane_height_of(80.4, 56..=200), 80);
        assert_eq!(lane_height_of(1.0, 56..=200), 56);
        assert_eq!(lane_height_of(9000.0, 56..=200), 200);
    }

    #[test]
    fn mark_labels_stay_apart() {
        // Far apart, each is at the right of its mark.
        assert_eq!(
            label_starts((200.0, 80.0), (400.0, 90.0), 100.0),
            (204.0, 404.0)
        );
        // Close together or on the same frame, the first is at the left.
        assert_eq!(
            label_starts((200.0, 80.0), (220.0, 90.0), 100.0),
            (116.0, 224.0)
        );
        assert_eq!(
            label_starts((200.0, 80.0), (200.0, 90.0), 100.0),
            (116.0, 204.0)
        );
        // With no room there, the second is after it.
        assert_eq!(
            label_starts((112.0, 80.0), (124.0, 90.0), 100.0),
            (116.0, 206.0)
        );
    }

    #[test]
    fn ruler_labels_stay_apart() {
        assert_eq!(labeled_seconds(24, 12.0), 1);
        assert_eq!(labeled_seconds(12, 2.0), 2);
        assert_eq!(labeled_seconds(24, 0.1), 30);
        assert_eq!(numbered_frames(48.0), Some(1));
        assert_eq!(numbered_frames(12.0), Some(2));
        assert_eq!(numbered_frames(5.0), Some(5));
        assert_eq!(numbered_frames(2.0), None);
    }
}
