//! The same Bézier in a value lane (which may run downhill) and in the
//! fitted progress graph. A gesture always starts from the saved shape,
//! so returning the pointer to its starting point restores it exactly.

use super::*;
use brick_project::Ease;
use egui::{CursorIcon, Painter, PointerButton, Response, Shape, epaint::CubicBezierShape};

#[derive(Clone, Copy)]
pub struct Plot {
    pub start: Pos2,
    pub end: Pos2,
}

#[derive(Clone, Copy)]
pub(super) enum Grab {
    Handle(usize),
    Bend(f32),
}

#[derive(Clone, Copy)]
pub(super) struct Drag {
    id: egui::Id,
    origin: Pos2,
    plot: Plot,
    grab: Grab,
    ease: Ease,
}

impl Drag {
    fn moved(self, pointer: Pos2, shift: bool) -> Fade {
        let mut delta = pointer - self.origin;
        let mut size = self.plot.end - self.plot.start;
        // With a shallow change in a small lane, the drag threshold alone
        // could otherwise push a handle all the way to the other value.
        if size.y.abs() >= 1.0 && size.y.abs() < 36.0 {
            size.y = 36.0 * size.y.signum();
        }
        let mut ease = self.ease;
        match self.grab {
            Grab::Handle(i) => {
                if shift {
                    if delta.x.abs() >= delta.y.abs() {
                        delta.y = 0.0;
                    } else {
                        delta.x = 0.0;
                    }
                }
                ease.handles[i][0] += delta.x / size.x;
                // A change of color alone has no vertical scale in the lane.
                if size.y.abs() >= 1.0 {
                    ease.handles[i][1] += delta.y / size.y;
                }
            }
            Grab::Bend(time) => {
                ease = ease.through(time, ease.distance(time) + delta.y / size.y);
            }
        }
        Fade::from_ease(ease)
    }
}

impl Plot {
    pub(super) fn rising(rect: Rect) -> Self {
        Self {
            start: rect.left_bottom(),
            end: rect.right_top(),
        }
    }

    pub(super) fn point(self, [x, y]: [f32; 2]) -> Pos2 {
        self.start + (self.end - self.start) * Vec2::new(x, y)
    }

    pub(super) fn paint(self, painter: &Painter, fade: Fade, stroke: Stroke) {
        let (a, b) = (self.start, self.end);
        if a.x > painter.clip_rect().right() || b.x < painter.clip_rect().left() {
            return;
        }
        match fade.ease() {
            None => {
                painter.add(Shape::line(vec![a, Pos2::new(b.x, a.y), b], stroke));
            }
            Some(ease) => {
                let [out, into] = ease.handles.map(|h| self.point(h));
                painter.add(CubicBezierShape::from_points_stroke(
                    [a, out, into, b],
                    false,
                    Color32::TRANSPARENT,
                    stroke,
                ));
            }
        }
    }

    // Leave space around the actual keys for retiming, even with a
    // collapsed tangent (Slow in / Slow out) or a very short interval.
    fn clear(self, at: Pos2) -> bool {
        at.distance(self.start) > 14.0 && at.distance(self.end) > 14.0
    }

    fn hit(self, pos: Pos2, ease: Ease, lane: bool) -> Option<Grab> {
        let size = self.end - self.start;
        if size.x < 1.0 || (lane && !self.clear(pos)) {
            return None;
        }
        let nearest = ease
            .handles
            .iter()
            .map(|&h| self.point(h))
            .enumerate()
            .filter(|(_, at)| !lane || self.clear(*at))
            .map(|(i, at)| (i, at.distance(pos)))
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((i, d)) = nearest
            && d <= 10.0
        {
            return Some(Grab::Handle(i));
        }
        let t = (pos.x - self.start.x) / size.x;
        if !(0.01..0.99).contains(&t) || size.y.abs() < 1.0 {
            return None;
        }
        let at = self.point([t, ease.distance(t)]);
        (at.distance(pos) <= 7.0).then_some(Grab::Bend(t))
    }

    fn handles(self, painter: &Painter, ease: Ease, hot: Option<Grab>, lane: bool) {
        let edge = theme::background();
        for (i, h) in ease.handles.into_iter().enumerate() {
            let p = self.point(h);
            if lane && !self.clear(p) {
                continue;
            }
            let active = matches!(hot, Some(Grab::Handle(j)) if i == j);
            let line = [if i == 0 { self.start } else { self.end }, p];
            painter.line_segment(line, Stroke::new(3.0, edge.gamma_multiply(0.7)));
            painter.line_segment(line, Stroke::new(1.2, theme::brick_hover()));
            if active {
                painter.circle_filled(p, 10.0, theme::brick_hover().gamma_multiply(0.3));
            }
            let r = if lane { 4.0 } else { 5.0 };
            painter.circle_filled(p, r + 1.5, edge);
            painter.circle(
                p,
                r,
                if active { theme::brick_hover() } else { edge },
                Stroke::new(1.8, theme::text()),
            );
        }
    }
}

/// Fill to the curve, including the vertical edge of a Hold. Sample only
/// the visible portion, even when the next key is thousands of frames away.
pub fn paint_track<T: Copy>(
    painter: &Painter,
    floor: f32,
    keys: impl Iterator<Item = (Pos2, Fade, T)>,
    color: impl Fn(T, T, f32) -> Color32,
) {
    let stroke = Stroke::new(1.4, theme::text());
    let clip = painter.clip_rect();
    let level = |left: f32, right: f32, y, value| {
        let range = left..=right;
        painter.rect_filled(
            Rect::from_x_y_ranges(range.clone(), y..=floor),
            0.0,
            color(value, value, 0.0),
        );
        painter.hline(range, y, stroke);
    };
    let mut previous: Option<(Pos2, Fade, T)> = None;
    for (end, fade, to) in keys {
        if let Some((start, outgoing, from)) = previous {
            let plot = Plot { start, end };
            let left = start.x.max(clip.left());
            let right = end.x.min(clip.right());
            if right > left {
                let steps = if outgoing == Fade::Hold {
                    1
                } else {
                    ((right - left) / 3.0).ceil() as u32
                };
                let mut mesh = egui::Mesh::default();
                for i in 0..=steps {
                    let x = egui::lerp(left..=right, i as f32 / steps as f32);
                    let t = (x - start.x) / (end.x - start.x);
                    let progress = outgoing.progress(t);
                    let fill = color(from, to, progress);
                    mesh.colored_vertex(plot.point([t, progress]), fill);
                    mesh.colored_vertex(Pos2::new(x, floor), fill);
                    if i > 0 {
                        let j = i * 2;
                        mesh.add_triangle(j - 2, j - 1, j);
                        mesh.add_triangle(j - 1, j + 1, j);
                    }
                }
                painter.add(Shape::mesh(mesh));
                plot.paint(painter, outgoing, stroke);
            }
        } else if end.x > clip.left() {
            level(clip.left(), end.x.min(clip.right()), end.y, to);
        }
        if end.x > clip.right() {
            return;
        }
        previous = Some((end, fade, to));
    }
    if let Some((last, _, value)) = previous {
        level(last.x.max(clip.left()), clip.right(), last.y, value);
    }
}

impl Editor {
    /// Use the lane's existing response so clicks, double clicks and the
    /// selection box still work everywhere outside a curve gesture.
    pub fn lane(
        &mut self,
        ui: &egui::Ui,
        response: &Response,
        painter: &Painter,
        plot: Plot,
        fade: &mut Fade,
    ) -> bool {
        let hot = self.interact(ui, response, plot, fade, true);
        plot.paint(
            painter,
            *fade,
            Stroke::new(4.0, theme::background().gamma_multiply(0.7)),
        );
        plot.paint_edit(painter, *fade, hot, true);
        hot.is_some()
    }

    pub(super) fn interact(
        &mut self,
        ui: &egui::Ui,
        response: &Response,
        plot: Plot,
        fade: &mut Fade,
        lane: bool,
    ) -> Option<Grab> {
        let near = response
            .hover_pos()
            .and_then(|p| plot.hit(p, fade.ease()?, lane));
        if response.drag_started_by(PointerButton::Primary)
            && let Some(origin) = ui.input(|i| i.pointer.press_origin())
            && let Some(ease) = fade.ease()
            && let Some(grab) = plot.hit(origin, ease, lane)
        {
            self.drag = Some(Drag {
                id: response.id,
                origin,
                plot,
                grab,
                ease,
            });
        }
        let drag = self.drag.filter(|d| d.id == response.id);
        if let Some(drag) = drag
            && let Some(pos) = ui.ctx().pointer_latest_pos()
        {
            let moved = drag.moved(pos, ui.input(|i| i.modifiers.shift));
            if *fade != moved {
                *fade = moved;
                ui.ctx().request_repaint();
            }
        }
        let hot = drag.map(|d| d.grab).or(near);
        if let Some(grab) = hot {
            ui.ctx().set_cursor_icon(match grab {
                Grab::Bend(_) => CursorIcon::ResizeVertical,
                Grab::Handle(_) if drag.is_some() => CursorIcon::Grabbing,
                Grab::Handle(_) => CursorIcon::Grab,
            });
        }
        hot
    }
}

impl Plot {
    pub(super) fn paint_edit(self, painter: &Painter, fade: Fade, hot: Option<Grab>, lane: bool) {
        self.paint(painter, fade, Stroke::new(2.0, theme::text()));
        if let Some(ease) = fade.ease() {
            self.handles(painter, ease, hot, lane);
            if let Some(Grab::Bend(t)) = hot {
                painter.circle(
                    self.point([t, ease.distance(t)]),
                    4.5,
                    theme::brick_hover(),
                    Stroke::new(1.5, theme::text()),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dragging_a_handle_preserves_the_offset_and_the_other_handle() {
        let plot = Plot {
            start: Pos2::new(10.0, 20.0),
            end: Pos2::new(310.0, 120.0),
        };
        let ease = Fade::Smooth.ease().unwrap();
        let origin = plot.point(ease.handles[0]) + Vec2::new(3.0, 2.0);
        let drag = Drag {
            id: egui::Id::unique("handle"),
            origin,
            plot,
            ease,
            grab: plot.hit(origin, ease, true).unwrap(),
        };
        let at = origin + Vec2::new(30.0, 40.0);
        let free = drag.moved(at, false).ease().unwrap();
        assert!((free.handles[0][0] - (1.0 / 3.0 + 0.1)).abs() < 0.0001);
        assert_eq!(free.handles[0][1], 0.4);
        assert_eq!(free.handles[1], ease.handles[1]);
        assert_eq!(
            drag.moved(at, true).ease().unwrap().handles[0],
            [1.0 / 3.0, 0.4]
        );
        assert_eq!(
            drag.moved(origin + Vec2::splat(600.0), false)
                .ease()
                .unwrap()
                .handles[0],
            [1.0, 1.0]
        );
        assert_eq!(drag.moved(origin, false), Fade::Smooth);
    }

    #[test]
    fn collapsed_handles_leave_keys_grabbable_and_flat_fades_keep_their_height() {
        let plot = Plot {
            start: Pos2::ZERO,
            end: Pos2::new(120.0, 0.0),
        };
        let ease = Fade::SlowIn.ease().unwrap();
        assert!(plot.hit(plot.start, ease, true).is_none());
        assert!(matches!(
            plot.hit(plot.start, ease, false),
            Some(Grab::Handle(0))
        ));
        let origin = plot.point(ease.handles[1]);
        let drag = Drag {
            id: egui::Id::unique("flat"),
            origin,
            plot,
            ease,
            grab: plot.hit(origin, ease, true).unwrap(),
        };
        let moved = drag
            .moved(origin + Vec2::new(24.0, -50.0), false)
            .ease()
            .unwrap();
        assert!((moved.handles[1][0] - 0.78).abs() < 0.0001);
        assert_eq!(moved.handles[1][1], 1.0);
        assert!(plot.hit(Pos2::new(32.0, 0.0), ease, true).is_none());
    }
}
