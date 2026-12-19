//! The fitted graph and its frame ruler. Sampling the move for the dots,
//! hover readout and playhead uses the very same timing as playback.

use super::*;
use egui::{Align2, FontId, Painter};

struct Graph {
    area: Rect,
    plot: Rect,
    from: u32,
    span: u32,
    dt: f32,
    percent: bool,
}

impl Graph {
    fn at(&self, x: f32) -> u32 {
        let offset = ((x - self.plot.left()) / self.dt).round() as u32;
        self.from + offset.min(self.span)
    }

    fn x(&self, frame: u32) -> f32 {
        self.plot.left() + self.dt * (frame - self.from) as f32
    }

    fn grid(&self, painter: &Painter, scale: &Scale) {
        let plot = self.plot;
        let faint = Stroke::new(1.0, theme::border().gamma_multiply(0.65));
        let line = Stroke::new(1.0, theme::border());
        painter.rect_stroke(self.area, 0.0, line, egui::StrokeKind::Inside);
        let label = |p, align, text: String| {
            painter.text(
                p,
                align,
                text,
                FontId::proportional(11.0),
                theme::text_dim(),
            );
        };
        let [a, b] = scale.ends;
        for i in 0..=4 {
            let t = i as f32 / 4.0;
            let y = plot.bottom() - t * plot.height();
            painter.hline(plot.x_range(), y, if i % 2 == 0 { line } else { faint });
            let value = egui::lerp(a.min(b)..=a.max(b), t);
            let text = if (a - b).abs() < 1.0 {
                format!("{value:.2}{}", scale.suffix)
            } else if value.fract() != 0.0 {
                format!("{value:.1}{}", scale.suffix)
            } else {
                format!("{value:.0}{}", scale.suffix)
            };
            label(Pos2::new(plot.left() - 10.0, y), Align2::RIGHT_CENTER, text);
        }
        // Bound painting work by the width even for a very long shot.
        let step = if self.percent {
            25
        } else {
            (42.0 / self.dt).ceil().max(1.0) as usize
        };
        for i in (0..self.span)
            .step_by(step)
            .filter(|&i| i == 0 || (self.span - i) as f32 * self.dt >= 36.0)
            .chain([self.span])
        {
            let x = self.x(self.from + i);
            painter.vline(x, plot.y_range(), faint);
            label(
                Pos2::new(x, self.area.bottom() - 11.0),
                Align2::CENTER_CENTER,
                if self.percent {
                    format!("{i}%")
                } else {
                    (self.from + i).to_string()
                },
            );
        }
    }

    // The destination key takes effect on its own frame, even on Hold.
    fn progress(&self, frame: u32, fade: Fade) -> f32 {
        if frame == self.from + self.span {
            1.0
        } else {
            fade.progress((frame - self.from) as f32 / self.span as f32)
        }
    }
}

impl Editor {
    /// Returns the frame scrubbed to and the frame and progress inspected.
    pub(super) fn graph(
        &mut self,
        ui: &mut egui::Ui,
        area: Rect,
        interval: Option<([u32; 2], usize)>,
        fade: &mut Fade,
        scale: &Scale,
    ) -> Response {
        let painter = ui.painter_at(area);
        if area.width() < 100.0 || area.height() < 60.0 {
            return Response::default();
        }
        let plot = Rect::from_min_max(
            area.min + Vec2::new(52.0, 13.0),
            area.max - Vec2::new(22.0, 34.0),
        );
        let [from, to] = interval.map_or([0, 100], |(frames, _)| frames);
        let span = to.saturating_sub(from);
        let graph = Graph {
            area,
            plot,
            from,
            span,
            dt: plot.width() / span.max(1) as f32,
            percent: interval.is_none(),
        };
        let curve = if scale.ends[0] > scale.ends[1] {
            Plot {
                start: plot.left_top(),
                end: plot.right_bottom(),
            }
        } else {
            Plot::rising(plot)
        };
        let mut canvas = area;
        let mut seek = None;
        canvas.max.y -= 22.0;
        let ruler = Rect::from_min_max(canvas.left_bottom(), area.max);
        painter.rect_filled(ruler, 0.0, theme::surface());
        if interval.is_some() {
            let scrub = ui.interact(
                ruler,
                ui.make_persistent_id("curve_ruler"),
                Sense::click_and_drag(),
            );
            if (scrub.is_pointer_button_down_on() || scrub.drag_stopped())
                && let Some(p) = scrub.interact_pointer_pos()
            {
                seek = Some(graph.at(p.x));
            }
            scrub
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(t!("curve-ruler-hint"));
        }
        graph.grid(&painter, scale);
        painter.extend(egui::Shape::dashed_line(
            &[curve.start, curve.end],
            Stroke::new(1.0, theme::text_dim().gamma_multiply(0.5)),
            4.0,
            4.0,
        ));
        let response = ui.interact(
            canvas,
            ui.make_persistent_id("curve_graph"),
            Sense::click_and_drag(),
        );
        response.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::Role::GenericContainer,
                ui.is_enabled(),
                t!("curve-graph"),
            )
        });
        // A reset also applies to mixed keys whose active fade is already Smooth.
        let reset = response.double_clicked();
        if reset {
            *fade = Fade::Smooth;
        }
        let hot = self.interact(ui, &response, curve, fade, false);
        if interval.is_some() && graph.dt >= 8.0 {
            for i in 1..span {
                let t = i as f32 / span as f32;
                let p = curve.point([t, fade.progress(t)]);
                painter.circle(p, 2.8, theme::text(), Stroke::new(1.0, theme::background()));
            }
        }
        let head = interval
            .map(|(_, playhead)| playhead)
            .filter(|f| (from as usize..=to as usize).contains(f));
        if let Some(frame) = head {
            let x = graph.x(frame as u32);
            painter.vline(
                x,
                plot.top()..=canvas.bottom(),
                Stroke::new(1.5, theme::brick_hover()),
            );
        }
        for p in [curve.start, curve.end] {
            painter.rect_filled(
                Rect::from_center_size(p, Vec2::splat(7.0)),
                0.0,
                theme::text(),
            );
        }
        curve.paint_edit(&painter, *fade, hot, false);
        let mut hover = None;
        if interval.is_some()
            && let Some(p) = ui
                .ctx()
                .pointer_hover_pos()
                .filter(|p| area.contains(*p) && ui.rect_contains_pointer(area))
        {
            let frame = graph.at(p.x);
            let progress = graph.progress(frame, *fade);
            hover = Some((frame, progress));
            if hot.is_none() {
                let x = graph.x(frame);
                painter.vline(x, plot.y_range(), Stroke::new(1.0, theme::text_dim()));
                let y = curve.point([0.0, progress]).y;
                painter.circle(
                    Pos2::new(x, y),
                    4.0,
                    theme::brick_hover(),
                    Stroke::new(1.5, theme::text()),
                );
            }
        }
        response.on_hover_text(t!("lighting-fade-graph-hint"));
        Response {
            seek,
            hover,
            edit: reset.then_some(FadePick::To(Fade::Smooth)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_test::{click, named};

    #[test]
    fn a_color_only_fade_uses_progress_and_scrubs_without_editing() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut timeline = LaneTimeline::new(204.0);
        let mut editor = Editor::default();
        let fade = Fade::Hold;
        let mut pass = |events| {
            let input = egui::RawInput {
                events,
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(840.0, 540.0))),
                ..Default::default()
            };
            let mut seek = None;
            let mut output = ctx.run_ui(input, |ui| {
                let segment = Target::Interval {
                    name: "Fill",
                    frames: [12, 30],
                    sides: None,
                    locked: false,
                    fade,
                    property: t!("lighting-intensity"),
                    values: [65.0, 65.0],
                    suffix: "%",
                    summary: &|t| format!("{t:.2}"),
                };
                let response = editor.panel(ui, segment, &mut timeline);
                assert!(response.edit.is_none());
                seek = response.seek;
            });
            output.textures_delta.clear();
            (output, seek)
        };
        let (output, _) = pass(Vec::new());
        assert_eq!(named(&ctx, &output, &t!("curve-progress")).on, Some(true));
        assert!(named(&ctx, &output, &t!("lighting-intensity")).disabled);
        let graph = named(&ctx, &output, &t!("curve-graph")).rect;
        let middle = graph.center_bottom() + Vec2::new(15.0, 10.0);
        let [hover, press, _] = click(middle);
        pass(hover);
        assert_eq!(pass(press).1, Some(21));
        let past = Pos2::new(graph.right() + 10.0, middle.y);
        assert_eq!(pass(vec![egui::Event::PointerMoved(past)]).1, Some(30));
        pass(click(past)[2].clone());
        assert!(!editor.dragging());
    }
}
