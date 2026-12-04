//! The velocity curve a path's ticks are spaced by, and the graph that
//! edits it (AT33).

use eframe::egui::{self, Color32, Pos2, Rect, Sense, Shape, Stroke, Vec2};

use crate::project::{Ease, Point};
use crate::theme;

/// Height of the graph, its ruler included.
const GRAPH_HEIGHT: f32 = 164.0;
/// Space between the graph's edge and its curve, so the handles at its
/// corners can be grabbed whole.
const GRAPH_PADDING: f32 = 10.0;
/// Width of the ruler at the right of the graph, showing the ticks as they
/// are spaced along the path.
const RULER_WIDTH: f32 = 30.0;
/// Radius of a handle of the curve.
const HANDLE_RADIUS: f32 = 5.0;
/// How near the pointer must be to a handle to grab it.
const GRAB_RADIUS: f32 = 12.0;
/// How many pieces the curves are drawn with.
const PIECES: usize = 48;

/// The spacings offered by name, with their labels (AT33).
pub(super) fn presets() -> [(Ease, String, String); 4] {
    [
        (
            Ease::EVEN,
            t!("drawing-spacing-even"),
            t!("drawing-spacing-even-hint"),
        ),
        (
            Ease::SLOW_OUT,
            t!("drawing-spacing-slow-out"),
            t!("drawing-spacing-slow-out-hint"),
        ),
        (
            Ease::SLOW_IN,
            t!("drawing-spacing-slow-in"),
            t!("drawing-spacing-slow-in-hint"),
        ),
        (
            Ease::SLOW_IN_OUT,
            t!("drawing-spacing-slow-in-out"),
            t!("drawing-spacing-slow-in-out-hint"),
        ),
    ]
}

/// Whether two spacings are the same to the eye.
pub(super) fn same(a: &Ease, b: &Ease) -> bool {
    a.handles
        .iter()
        .flatten()
        .zip(b.handles.iter().flatten())
        .all(|(x, y)| (x - y).abs() < 1e-3)
}

/// The handle of the curve being dragged in the graph.
#[derive(Debug, Default)]
pub(super) struct Graph {
    dragging: Option<usize>,
}

impl Graph {
    /// The velocity curve graph (AT33): the line runs from the first key at
    /// the bottom left to the last at the top right, how far along the
    /// path each frame is, and the shaded area under it is how fast the
    /// path is covered. Its two handles bend the line, and a double click
    /// returns it to even spacing. Each frame's tick is marked on the line,
    /// and the ruler at its right shows the ticks as they are spaced along
    /// the path. Returns whether `ease` was changed.
    pub fn ui(&mut self, ui: &mut egui::Ui, ease: &mut Ease, spaces: u32, color: Color32) -> bool {
        let size = Vec2::new(ui.available_width(), GRAPH_HEIGHT);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let plot = Rect::from_min_max(
            rect.min + Vec2::splat(GRAPH_PADDING),
            Pos2::new(
                rect.right() - RULER_WIDTH - GRAPH_PADDING,
                rect.bottom() - GRAPH_PADDING,
            ),
        );
        let to_screen = |p: Point| {
            Pos2::new(
                plot.left() + p[0] * plot.width(),
                plot.bottom() - p[1] * plot.height(),
            )
        };
        let to_curve = |pos: Pos2| -> Point {
            [
                ((pos.x - plot.left()) / plot.width()).clamp(0.0, 1.0),
                ((plot.bottom() - pos.y) / plot.height()).clamp(0.0, 1.0),
            ]
        };

        let mut changed = false;
        let pointer = response.interact_pointer_pos().or(response.hover_pos());
        let handle_at = |pos: Pos2| {
            (0..2)
                .map(|i| (i, to_screen(ease.handles[i]).distance(pos)))
                .filter(|(_, d)| *d <= GRAB_RADIUS)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(i, _)| i)
        };
        let near = pointer.and_then(handle_at);
        // The handle is the one pressed on, wherever the pointer has moved
        // to by the time the drag starts.
        if response.drag_started() {
            self.dragging = ui.input(|i| i.pointer.press_origin()).and_then(handle_at);
        }
        if response.dragged()
            && let (Some(handle), Some(pos)) = (self.dragging, pointer)
        {
            ease.handles[handle] = to_curve(pos);
            changed = true;
        }
        if response.drag_stopped() {
            self.dragging = None;
        }
        if response.double_clicked() && !same(ease, &Ease::EVEN) {
            *ease = Ease::EVEN;
            changed = true;
        }
        if near.is_some() || self.dragging.is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        }

        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, theme::surface());
        let faint = Stroke::new(1.0, theme::border());
        // A line up from each frame, and the floor and the ceiling.
        let spaces = spaces.max(1);
        if spaces <= 60 {
            for i in 1..spaces {
                let x = plot.left() + plot.width() * i as f32 / spaces as f32;
                painter.line_segment(
                    [Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())],
                    Stroke::new(1.0, theme::border().gamma_multiply(0.45)),
                );
            }
        }
        painter.hline(plot.x_range(), plot.bottom(), faint);
        painter.hline(plot.x_range(), plot.top(), faint);

        // The velocity curve, shaded from the curve fading to the floor,
        // scaled so its fastest fits.
        let speeds: Vec<(f32, f32)> = (0..=PIECES)
            .map(|i| {
                let time = i as f32 / PIECES as f32;
                (time, ease.velocity(time).max(0.0))
            })
            .collect();
        let fastest = speeds.iter().map(|(_, v)| *v).fold(1.0, f32::max) * 1.15;
        let outline: Vec<Pos2> = speeds
            .iter()
            .map(|&(time, speed)| to_screen([time, speed / fastest]))
            .collect();
        let mut shade = egui::Mesh::default();
        let (top, floor) = (color.gamma_multiply(0.22), color.gamma_multiply(0.03));
        for (i, at) in outline.iter().enumerate() {
            shade.colored_vertex(*at, top);
            shade.colored_vertex(Pos2::new(at.x, plot.bottom()), floor);
            if i > 0 {
                let n = (2 * i) as u32;
                shade.add_triangle(n - 2, n - 1, n);
                shade.add_triangle(n - 1, n, n + 1);
            }
        }
        painter.add(Shape::mesh(shade));
        painter.add(Shape::line(
            outline,
            Stroke::new(1.0, color.gamma_multiply(0.45)),
        ));

        // The handles, joined to the keys they leave from.
        let keys = [to_screen([0.0, 0.0]), to_screen([1.0, 1.0])];
        let handles = ease.handles.map(to_screen);
        for (key, handle) in keys.iter().zip(handles) {
            painter.add(Shape::dashed_line(
                &[*key, handle],
                Stroke::new(1.0, theme::text_dim()),
                4.0,
                3.0,
            ));
        }

        // How far along the path each moment is.
        let line: Vec<Pos2> = (0..=PIECES)
            .map(|i| {
                let time = i as f32 / PIECES as f32;
                to_screen([time, ease.distance(time)])
            })
            .collect();
        painter.add(Shape::line(line, Stroke::new(2.0, color)));

        // Each frame's tick on the line, and along the ruler, set apart
        // from the plot by a strip of its own.
        let strip = Rect::from_min_max(
            Pos2::new(plot.right() + GRAPH_PADDING, rect.top()),
            rect.max,
        );
        painter.rect_filled(strip, 0.0, theme::background().gamma_multiply(0.5));
        let ruler = strip.center().x;
        painter.line_segment(
            [
                Pos2::new(ruler, plot.top()),
                Pos2::new(ruler, plot.bottom()),
            ],
            Stroke::new(1.0, theme::text_dim().gamma_multiply(0.6)),
        );
        for i in 0..=spaces {
            let time = i as f32 / spaces as f32;
            let distance = ease.distance(time);
            let on_line = to_screen([time, distance]);
            painter.circle(
                on_line,
                2.5,
                theme::text(),
                Stroke::new(1.0, theme::surface()),
            );
            let y = on_line.y;
            let key = i == 0 || i == spaces;
            let reach = if key { 9.0 } else { 5.0 };
            painter.line_segment(
                [Pos2::new(ruler - reach, y), Pos2::new(ruler + reach, y)],
                Stroke::new(if key { 2.0 } else { 1.5 }, color),
            );
        }

        for (i, handle) in handles.into_iter().enumerate() {
            let hot = self.dragging == Some(i) || (self.dragging.is_none() && near == Some(i));
            let radius = if hot {
                HANDLE_RADIUS + 1.5
            } else {
                HANDLE_RADIUS
            };
            if hot {
                painter.circle_filled(handle, radius + 5.0, color.gamma_multiply(0.2));
            }
            painter.circle(handle, radius, theme::background(), Stroke::new(2.0, color));
        }
        for key in keys {
            painter.rect_filled(
                Rect::from_center_size(key, Vec2::splat(6.0)),
                0.0,
                theme::text(),
            );
        }

        response.on_hover_text(t!("drawing-spacing-graph-hint"));
        if changed {
            *ease = ease.clamped();
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_are_told_apart() {
        let presets = presets();
        for (i, (a, ..)) in presets.iter().enumerate() {
            for (j, (b, ..)) in presets.iter().enumerate() {
                assert_eq!(same(a, b), i == j);
            }
        }
    }

    #[test]
    fn dragging_a_handle_bends_the_curve() {
        let ctx = egui::Context::default();
        let mut graph = Graph::default();
        let mut ease = Ease::EVEN;
        let mut time = 0.0;
        let mut frame = |events: Vec<egui::Event>, graph: &mut Graph, ease: &mut Ease| {
            time += 0.05;
            let input = egui::RawInput {
                time: Some(time),
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0))),
                events,
                ..Default::default()
            };
            let mut rect = Rect::NOTHING;
            let mut output = ctx.run_ui(input, |ui| {
                rect = ui.available_rect_before_wrap();
                graph.ui(ui, ease, 8, Color32::RED);
            });
            output.textures_delta.clear();
            rect
        };
        let area = frame(Vec::new(), &mut graph, &mut ease);
        let plot = Rect::from_min_max(
            area.min + Vec2::splat(GRAPH_PADDING),
            Pos2::new(
                area.right() - RULER_WIDTH - GRAPH_PADDING,
                area.top() + GRAPH_HEIGHT - GRAPH_PADDING,
            ),
        );
        // The first handle sits a third of the way up the diagonal.
        let handle = Pos2::new(
            plot.left() + plot.width() / 3.0,
            plot.bottom() - plot.height() / 3.0,
        );
        let target = Pos2::new(plot.left() + plot.width() / 2.0, plot.bottom());
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(
            vec![egui::Event::PointerMoved(handle)],
            &mut graph,
            &mut ease,
        );
        frame(vec![button(handle, true)], &mut graph, &mut ease);
        for step in 1..=5 {
            let at = handle + (target - handle) * (step as f32 / 5.0);
            frame(vec![egui::Event::PointerMoved(at)], &mut graph, &mut ease);
        }
        frame(vec![button(target, false)], &mut graph, &mut ease);
        assert!((ease.handles[0][0] - 0.5).abs() < 0.02, "{ease:?}");
        assert!(ease.handles[0][1].abs() < 0.02, "{ease:?}");
        // The other handle stays.
        assert!((ease.handles[1][0] - 2.0 / 3.0).abs() < 1e-3, "{ease:?}");
    }
}
