//! The drawing panel beside the viewer: the tools, the color and width of
//! lines, the shot's drawings, and the selected drawing's ticks, their
//! spacing and look, and the point it follows (AT28-AT35, AT37).

use eframe::egui::{self, Align, Layout, RichText, Sense, Stroke, StrokeKind, Vec2};

use crate::controls::{BUTTON_HEIGHT, Icon, ToolButton};
use crate::direct::dim;
use crate::project::{
    Drawing, Ease, Kind, MAX_SPACES, MAX_WIDTH, MIN_WIDTH, Project, Rgb, TICK_SIZES, TakeId,
    TickStyle, Ticks,
};
use crate::theme;

use super::super::transport::{COUNT_SIZE, frame_count_value};
use super::super::{AnimationTab, Shown};
use super::follow::live_from;
use super::{SWATCHES, Tool, color32, spacing};

/// Side of a color swatch.
const SWATCH_SIZE: f32 = 20.0;
/// Height of a row of the list of drawings.
const ROW_HEIGHT: f32 = 26.0;
/// The tallest the list of drawings grows before it scrolls.
const LIST_HEIGHT: f32 = 156.0;
/// Width of the value shown beside a slider.
const WIDTH_VALUE_WIDTH: f32 = 48.0;
/// Width of the color picker's sliders.
const PICKER_WIDTH: f32 = 240.0;
/// Width of the labels before a row of controls, so the controls line up.
const LABEL_WIDTH: f32 = 52.0;

/// The name a drawing is listed by.
fn name(drawing: &Drawing) -> String {
    match drawing.kind {
        Kind::Stroke => t!("drawing-name-stroke", number = drawing.id),
        Kind::Line => t!("drawing-name-line", number = drawing.id),
        Kind::Curve => t!("drawing-name-curve", number = drawing.id),
    }
}

/// A label before a row of controls, as wide as the others.
fn row_label(ui: &mut egui::Ui, text: String) {
    ui.add_sized(
        Vec2::new(LABEL_WIDTH, BUTTON_HEIGHT),
        egui::Label::new(dim(text)),
    );
}

fn tick_style_label(style: TickStyle) -> (String, String) {
    match style {
        TickStyle::Lines => (t!("drawing-tick-lines"), t!("drawing-tick-lines-hint")),
        TickStyle::Dots => (t!("drawing-tick-dots"), t!("drawing-tick-dots-hint")),
        TickStyle::Rings => (t!("drawing-tick-rings"), t!("drawing-tick-rings-hint")),
        TickStyle::Chart => (t!("drawing-tick-chart"), t!("drawing-tick-chart-hint")),
    }
}

/// A slider taking the room the value shown beside it leaves, never
/// more, or the panel would widen to fit it, and the slider with it,
/// frame after frame. Returns the slider's response.
fn fitted_slider(
    ui: &mut egui::Ui,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    step: f64,
    shown: String,
) -> egui::Response {
    theme::slider_rail(ui);
    let gap = ui.spacing().item_spacing.x;
    ui.spacing_mut().slider_width =
        (ui.available_width() - WIDTH_VALUE_WIDTH - gap).max(SWATCH_SIZE);
    let slider = egui::Slider::new(value, range)
        .step_by(step)
        .show_value(false)
        .trailing_fill(true);
    let response = ui.add(slider);
    ui.add_sized(
        Vec2::new(WIDTH_VALUE_WIDTH, BUTTON_HEIGHT),
        egui::Label::new(dim(shown)),
    );
    response
}

/// A swatch-sized button running through every hue, opening a picker for
/// a color not among the swatches (AT31). It is outlined while such a color
/// is in use. Returns the color picked, if one was.
fn any_color(ui: &mut egui::Ui, current: Option<Rgb>) -> Option<Rgb> {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(SWATCH_SIZE), Sense::click());
    let mut mesh = egui::Mesh::default();
    let stops = 6;
    for i in 0..=stops {
        let t = i as f32 / stops as f32;
        let hue = egui::ecolor::Hsva::new(t, 0.85, 1.0, 1.0);
        let x = rect.left() + rect.width() * t;
        mesh.colored_vertex(egui::pos2(x, rect.top()), hue.into());
        mesh.colored_vertex(egui::pos2(x, rect.bottom()), hue.into());
        if i > 0 {
            let at = (2 * i) as u32;
            mesh.add_triangle(at - 2, at - 1, at);
            mesh.add_triangle(at - 1, at, at + 1);
        }
    }
    ui.painter().add(egui::Shape::mesh(mesh));
    let custom = current.is_some_and(|c| !SWATCHES.contains(&c));
    let edge = if custom {
        Stroke::new(2.0, theme::text())
    } else if response.hovered() {
        Stroke::new(1.0, theme::text())
    } else {
        Stroke::new(1.0, theme::border())
    };
    ui.painter()
        .rect_stroke(rect.expand(1.0), 3.0, edge, StrokeKind::Outside);
    let response = response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(t!("drawing-custom-color-hint"));
    let mut picked = None;
    egui::Popup::menu(&response)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.spacing_mut().slider_width = PICKER_WIDTH;
            let mut color = color32(current.unwrap_or(SWATCHES[0]));
            if egui::color_picker::color_picker_color32(
                ui,
                &mut color,
                egui::color_picker::Alpha::Opaque,
            ) {
                picked = Some(Rgb([color.r(), color.g(), color.b()]));
            }
        });
    picked
}

/// A row of color swatches, with a button for any other color (AT31,
/// AT37). With `line`, the row starts with a choice of the line's own
/// color, picked while `current` is `None`. Returns the choice made, if one
/// was: a color, or `None` for the line's.
fn color_row(
    ui: &mut egui::Ui,
    label: String,
    current: Option<Rgb>,
    line: bool,
) -> Option<Option<Rgb>> {
    let mut picked = None;
    ui.horizontal(|ui| {
        row_label(ui, label);
        ui.spacing_mut().item_spacing.x = 4.0;
        if line {
            let button = ToolButton::text(t!("drawing-tick-color-line")).toggle(current.is_none());
            if ui
                .add(button)
                .on_hover_text(t!("drawing-tick-color-line-hint"))
                .clicked()
            {
                picked = Some(None);
            }
        }
        for swatch in SWATCHES {
            let (rect, response) = ui.allocate_exact_size(Vec2::splat(SWATCH_SIZE), Sense::click());
            let painter = ui.painter();
            painter.rect_filled(rect, 2.0, color32(swatch));
            let edge = if current == Some(swatch) {
                Stroke::new(2.0, theme::text())
            } else if response.hovered() {
                Stroke::new(1.0, theme::text())
            } else {
                Stroke::new(1.0, theme::border())
            };
            painter.rect_stroke(rect.expand(1.0), 3.0, edge, StrokeKind::Outside);
            if response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(t!("drawing-swatch-hint"))
                .clicked()
            {
                picked = Some(Some(swatch));
            }
        }
        if let Some(color) = any_color(ui, current) {
            picked = Some(Some(color));
        }
    });
    picked
}

impl AnimationTab {
    /// The drawing panel (AT28-AT35). `live_ready` says whether live view
    /// has a frame a point can be picked on.
    pub(in crate::animation) fn drawing_panel(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        take: TakeId,
        shown: Shown,
        live_ready: bool,
    ) {
        let Some(drawings) = self.drawings(project, take).cloned() else {
            return;
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new(t!("drawing-title")).strong());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let shown = !drawings.hidden;
                let (icon, hint) = if shown {
                    (Icon::Eye, t!("drawing-hide-all-hint"))
                } else {
                    (Icon::EyeClosed, t!("drawing-show-all-hint"))
                };
                let button = ToolButton::icon_text(icon, t!("drawing-shown")).toggle(shown);
                if ui.add(button).on_hover_text(hint).clicked()
                    && let Some(drawings) = self.drawings_mut(project, take)
                {
                    drawings.hidden = !drawings.hidden;
                }
            });
        });
        ui.add_space(6.0);
        self.drawing_tools(ui);
        ui.add_space(4.0);
        self.drawing_style(ui, project, take);
        ui.separator();

        theme::scroll_bars(ui);
        egui::ScrollArea::vertical()
            .id_salt("drawing_panel")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                self.drawing_list(ui, project, take);
                ui.separator();
                let selected = self
                    .drawing
                    .selected
                    .and_then(|id| drawings.get(id))
                    .cloned();
                match selected {
                    Some(drawing) => {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(name(&drawing)).strong());
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let remove =
                                    ToolButton::icon_text(Icon::Cross, t!("drawing-remove"));
                                if ui
                                    .add(remove)
                                    .on_hover_text(t!("drawing-remove-hint"))
                                    .clicked()
                                {
                                    self.remove_drawing(project, take, drawing.id);
                                }
                            });
                        });
                        if self.drawing.selected.is_none() {
                            return;
                        }
                        if drawing.kind.is_path() {
                            ui.add_space(4.0);
                            self.drawing_ticks(ui, project, take, &drawing, shown);
                        }
                        ui.separator();
                        self.drawing_follow(ui, project, take, &drawing, shown, live_ready);
                    }
                    None => {
                        ui.add(egui::Label::new(dim(t!("drawing-select-hint"))).wrap());
                    }
                }
            });
    }

    /// The tools, one picked at a time, and what the picked one does.
    fn drawing_tools(&mut self, ui: &mut egui::Ui) {
        let tools = [
            (
                Tool::Select,
                Icon::Pointer,
                t!("drawing-tool-select"),
                t!("drawing-tool-select-hint"),
            ),
            (
                Tool::Pen,
                Icon::Pencil,
                t!("drawing-tool-pen"),
                t!("drawing-tool-pen-hint"),
            ),
            (
                Tool::Line,
                Icon::Line,
                t!("drawing-tool-line"),
                t!("drawing-tool-line-hint"),
            ),
            (
                Tool::Curve,
                Icon::Curve,
                t!("drawing-tool-curve"),
                t!("drawing-tool-curve-hint"),
            ),
        ];
        let mut picked_hint = String::new();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let width = ((ui.available_width() - 6.0) / tools.len() as f32).floor();
            for (tool, icon, label, hint) in tools {
                let on = self.drawing.tool == tool;
                if on {
                    picked_hint.clone_from(&hint);
                }
                let button = ToolButton::icon_text(icon, label)
                    .min_width(width)
                    .toggle(on);
                if ui.add(button).on_hover_text(hint).clicked() {
                    self.drawing.tool = tool;
                    self.drawing.picking = false;
                }
            }
        });
        ui.add(egui::Label::new(dim(picked_hint).size(11.0)).wrap());
    }

    /// The color and width of the selected drawing's line, and of new
    /// drawings (AT31).
    fn drawing_style(&mut self, ui: &mut egui::Ui, project: &Project, take: TakeId) {
        let mut color = self.drawing.color;
        let mut width = self.drawing.width;
        if let Some(Some(picked)) = color_row(ui, t!("drawing-color"), Some(color), false) {
            color = picked;
        }
        ui.horizontal(|ui| {
            row_label(ui, t!("drawing-width"));
            let shown = t!("drawing-width-value", width = format!("{width:.1}"));
            fitted_slider(ui, &mut width, MIN_WIDTH..=MAX_WIDTH, 0.5, shown)
                .on_hover_text(t!("drawing-width-hint"));
        });
        if color != self.drawing.color || width != self.drawing.width {
            self.drawing.color = color;
            self.drawing.width = width;
            if let Some(id) = self.drawing.selected
                && let Some(drawing) = self.drawings_mut(project, take).and_then(|d| d.get_mut(id))
            {
                drawing.color = color;
                drawing.width = width;
            }
        }
    }

    /// The shot's drawings, newest first as they are stacked, each with its
    /// color, whether it follows a point, and buttons to hide and remove it
    /// (AT29, AT30).
    fn drawing_list(&mut self, ui: &mut egui::Ui, project: &Project, take: TakeId) {
        let Some(drawings) = self.drawings(project, take).cloned() else {
            return;
        };
        ui.label(dim(t!("drawing-list")));
        if drawings.items.is_empty() {
            ui.add(egui::Label::new(dim(t!("drawing-none"))).wrap());
            return;
        }
        let mut select = None;
        let mut toggle = None;
        let mut remove = None;
        egui::ScrollArea::vertical()
            .id_salt("drawing_list")
            .max_height(LIST_HEIGHT)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for drawing in drawings.items.iter().rev() {
                    let (rect, response) = ui.allocate_exact_size(
                        Vec2::new(ui.available_width(), ROW_HEIGHT),
                        Sense::click(),
                    );
                    let selected = self.drawing.selected == Some(drawing.id);
                    let painter = ui.painter();
                    if selected {
                        painter.rect_filled(rect, 0.0, ui.visuals().selection.bg_fill);
                    } else if response.hovered() {
                        painter.rect_filled(rect, 0.0, ui.visuals().widgets.hovered.weak_bg_fill);
                    }
                    let swatch = egui::Rect::from_center_size(
                        egui::pos2(rect.left() + 12.0, rect.center().y),
                        Vec2::splat(12.0),
                    );
                    painter.rect_filled(swatch, 2.0, color32(drawing.color));
                    let dimmed = drawing.hidden || drawings.hidden;
                    let text_color = if dimmed {
                        theme::text_dim()
                    } else {
                        theme::text()
                    };
                    let label = painter.layout_no_wrap(
                        name(drawing),
                        egui::TextStyle::Body.resolve(ui.style()),
                        text_color,
                    );
                    let label_at =
                        egui::pos2(rect.left() + 26.0, rect.center().y - label.size().y / 2.0);
                    let label_width = label.size().x;
                    painter.galley(label_at, label, text_color);
                    if drawing.anchor(take.take).is_some() {
                        let icon = egui::Rect::from_center_size(
                            egui::pos2(label_at.x + label_width + 12.0, rect.center().y),
                            Vec2::splat(14.0),
                        );
                        Icon::Target.paint(painter, icon, theme::text_dim());
                    }
                    // The buttons at the row's right, over its click.
                    let buttons = egui::Rect::from_min_max(
                        egui::pos2(rect.right() - 2.0 * BUTTON_HEIGHT, rect.top()),
                        rect.max,
                    );
                    let mut child = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(buttons)
                            .layout(Layout::right_to_left(Align::Center)),
                    );
                    child.spacing_mut().item_spacing.x = 0.0;
                    let remove_button = ToolButton::icon(Icon::Cross, t!("drawing-remove-hint"))
                        .min_width(BUTTON_HEIGHT);
                    if child
                        .add(remove_button)
                        .on_hover_text(t!("drawing-remove-hint"))
                        .clicked()
                    {
                        remove = Some(drawing.id);
                    }
                    let (icon, hint) = if drawing.hidden {
                        (Icon::EyeClosed, t!("drawing-show-one-hint"))
                    } else {
                        (Icon::Eye, t!("drawing-hide-one-hint"))
                    };
                    let eye = ToolButton::icon(icon, hint.clone()).min_width(BUTTON_HEIGHT);
                    if child.add(eye).on_hover_text(hint).clicked() {
                        toggle = Some(drawing.id);
                    }
                    if response.clicked() {
                        select = Some(drawing.id);
                    }
                }
            });
        if let Some(id) = remove {
            self.remove_drawing(project, take, id);
        } else if let Some(id) = toggle {
            if let Some(drawing) = self.drawings_mut(project, take).and_then(|d| d.get_mut(id)) {
                drawing.hidden = !drawing.hidden;
            }
        } else if let Some(id) = select {
            self.drawing.selected = Some(id);
            self.drawing.picking = false;
            if let Some(drawing) = drawings.get(id) {
                self.drawing.color = drawing.color;
                self.drawing.width = drawing.width;
            }
        }
    }

    /// The selected line's or curve's ticks: how many spaces they have,
    /// whether they are numbered, the velocity curve they are spaced by,
    /// and the frame whose tick is marked (AT32-AT34).
    fn drawing_ticks(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        take: TakeId,
        drawing: &Drawing,
        shown: Shown,
    ) {
        let mut ticks = drawing.ticks.clone();
        ui.horizontal(|ui| {
            let on = ticks.is_some();
            let button = ToolButton::icon_text(Icon::Ticks, t!("drawing-ticks")).toggle(on);
            if ui
                .add(button)
                .on_hover_text(t!("drawing-ticks-hint"))
                .clicked()
            {
                ticks = if on { None } else { Some(Ticks::default()) };
            }
            if let Some(ticks) = &mut ticks {
                let mut spaces = ticks.spaces as usize;
                let response = ui
                    .add_sized(
                        COUNT_SIZE,
                        frame_count_value(&mut spaces, 1..=MAX_SPACES as usize),
                    )
                    .on_hover_text(t!("drawing-spaces-hint"));
                if response.changed() {
                    ticks.spaces = spaces as u32;
                }
                let numbers = ToolButton::text(t!("drawing-numbers")).toggle(ticks.numbers);
                if ui
                    .add(numbers)
                    .on_hover_text(t!("drawing-numbers-hint"))
                    .clicked()
                {
                    ticks.numbers = !ticks.numbers;
                }
            }
        });
        if let Some(settings) = &mut ticks {
            // How the ticks look (AT37).
            ui.horizontal(|ui| {
                row_label(ui, t!("drawing-tick-style"));
                ui.spacing_mut().item_spacing.x = 2.0;
                for style in TickStyle::ALL {
                    let (label, hint) = tick_style_label(style);
                    let button = ToolButton::text(label).toggle(settings.style == style);
                    if ui.add(button).on_hover_text(hint).clicked() {
                        settings.style = style;
                    }
                }
            });
            ui.horizontal(|ui| {
                row_label(ui, t!("drawing-tick-size"));
                let shown = t!(
                    "drawing-tick-size-value",
                    size = format!("{:.1}", settings.size)
                );
                let response = fitted_slider(ui, &mut settings.size, TICK_SIZES, 0.1, shown)
                    .interact(Sense::click())
                    .on_hover_text(t!("drawing-tick-size-hint"));
                if response.double_clicked() {
                    settings.size = 1.0;
                }
            });
            if let Some(color) = color_row(ui, t!("drawing-tick-color"), settings.color, true) {
                settings.color = color;
            }
            ui.add_space(6.0);
            ui.label(dim(t!("drawing-spacing")));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(2.0, 2.0);
                for (ease, label, hint) in spacing::presets() {
                    let on = spacing::same(&settings.spacing, &ease);
                    let button = ToolButton::text(label).toggle(on);
                    if ui.add(button).on_hover_text(hint).clicked() {
                        settings.spacing = ease;
                    }
                }
            });
            ui.add_space(4.0);
            let mut ease: Ease = settings.spacing;
            if self
                .drawing
                .graph
                .ui(ui, &mut ease, settings.spaces, color32(drawing.color))
            {
                settings.spacing = ease;
            }
            ui.add_space(6.0);
            // The frame in the viewer, counted from 1.
            let here = match shown {
                Shown::Frame(i) | Shown::Live(i) | Shown::Black(i) => i as u32 + 1,
            };
            ui.horizontal(|ui| {
                let on = settings.first_frame.is_some();
                let button = ToolButton::text(t!("drawing-frame-tick")).toggle(on);
                if ui
                    .add(button)
                    .on_hover_text(t!("drawing-frame-tick-hint"))
                    .clicked()
                {
                    settings.first_frame = if on { None } else { Some(here) };
                }
                if let Some(first) = &mut settings.first_frame {
                    ui.label(dim(t!("drawing-first-frame")));
                    ui.add_sized(
                        COUNT_SIZE,
                        egui::DragValue::new(first).range(1..=99_999).speed(0.1),
                    )
                    .on_hover_text(t!("drawing-first-frame-hint"));
                    let button = ToolButton::text(t!("drawing-first-frame-here"));
                    if ui
                        .add(button)
                        .on_hover_text(t!("drawing-first-frame-here-hint"))
                        .clicked()
                    {
                        *first = here;
                    }
                }
            });
        }
        if ticks != drawing.ticks
            && let Some(drawing) = self
                .drawings_mut(project, take)
                .and_then(|d| d.get_mut(drawing.id))
        {
            drawing.ticks = ticks;
        }
    }

    /// Whether the selected drawing follows a point, how following it is
    /// going, and the buttons to pick the point and to stop (AT35).
    fn drawing_follow(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        take: TakeId,
        drawing: &Drawing,
        shown: Shown,
        live_ready: bool,
    ) {
        ui.label(dim(t!("drawing-follow")));
        let frames = project.take(take).map_or(&[][..], |t| t.frames());
        let point = self.capture_point(frames.len());
        let anchor = drawing.anchor(take.take);
        let (status, warning) = match anchor {
            Some(anchor) => match frames.iter().position(|n| *n == anchor.frame) {
                None => (t!("drawing-anchor-missing"), true),
                Some(at) => {
                    let follow = &self.drawing.follow;
                    let mut distinct = frames.to_vec();
                    distinct.dedup();
                    let done = follow.done(drawing.id, &distinct);
                    match follow.lost_at(drawing.id, frames) {
                        Some(lost) => (t!("drawing-lost-at", frame = lost + 1), true),
                        None if done < distinct.len() => (
                            t!("drawing-following", done = done, total = distinct.len()),
                            false,
                        ),
                        None => (t!("drawing-follows-from", frame = at + 1), false),
                    }
                }
            },
            None => match drawing.follow.first() {
                Some(other) => (t!("drawing-follows-other-take", take = other.take), false),
                None => (t!("drawing-follow-none"), false),
            },
        };
        let text = if warning {
            RichText::new(status).color(theme::brick_hover())
        } else {
            dim(status)
        };
        ui.add(egui::Label::new(text).wrap());
        ui.add_space(4.0);
        // A point is picked on a frame shown, or in live view once there is
        // a frame before it to follow the point from.
        let can_pick = self.playback.is_none()
            && match shown {
                Shown::Frame(_) => true,
                Shown::Live(_) => live_ready && live_from(frames, point).is_some(),
                Shown::Black(_) => false,
            };
        ui.horizontal(|ui| {
            let picking = self.drawing.picking;
            let (label, hint) = if picking {
                (t!("drawing-pick-cancel"), t!("drawing-pick-cancel-hint"))
            } else if can_pick {
                (t!("drawing-pick"), t!("drawing-pick-hint"))
            } else {
                (t!("drawing-pick"), t!("drawing-pick-needs-frame"))
            };
            let button = ToolButton::icon_text(Icon::Target, label).toggle(picking);
            let response = ui
                .add_enabled(can_pick || picking, button)
                .on_hover_text(hint.clone())
                .on_disabled_hover_text(hint);
            if response.clicked() {
                self.drawing.picking = !picking;
                self.drawing.follow.cancel_locating();
            }
            if anchor.is_some() {
                let stop = ToolButton::text(t!("drawing-stop-follow"));
                if ui
                    .add(stop)
                    .on_hover_text(t!("drawing-stop-follow-hint"))
                    .clicked()
                {
                    self.drawing.picking = false;
                    self.stop_following(project, take, drawing.id);
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{Drawings, FrameRate};

    /// The panel's width, drawn frame after frame in a panel that can be
    /// dragged wider, as beside the viewer (AT26, AT28).
    fn widths(tab: &mut AnimationTab, project: &Project, take: TakeId) -> Vec<f32> {
        let ctx = egui::Context::default();
        (0..30)
            .map(|frame| {
                let input = egui::RawInput {
                    time: Some(f64::from(frame) * 0.05),
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        Vec2::new(1440.0, 860.0),
                    )),
                    ..Default::default()
                };
                let mut width = 0.0;
                let mut output = ctx.run_ui(input, |ui| {
                    let widths = f32::from(*super::super::super::XSHEET_WIDTHS.start())
                        ..=f32::from(*super::super::super::XSHEET_WIDTHS.end());
                    width = egui::Panel::right("test_drawing_panel")
                        .resizable(true)
                        .default_size(*widths.start())
                        .size_range(widths)
                        .frame(super::super::super::xsheet::xsheet_frame())
                        .show(ui, |ui| {
                            tab.drawing_panel(ui, project, take, Shown::Live(0), true);
                        })
                        .response
                        .rect
                        .width();
                });
                output.textures_delta.clear();
                width
            })
            .collect()
    }

    #[test]
    fn panel_never_grows_on_its_own() {
        let dir = tempfile::tempdir().unwrap();
        let mut project =
            Project::create(&dir.path().join("Film"), "Film", FrameRate::default()).unwrap();
        let scene = project.add_scene("Scene").unwrap();
        let shot = project.add_shot(scene, "Shot").unwrap();
        let take = project.add_take(shot).unwrap();
        // A ticked curve marking a frame, selected, so every part of the
        // panel shows.
        let curve = Drawing {
            id: 1,
            kind: Kind::Curve,
            color: SWATCHES[0],
            width: 3.0,
            hidden: false,
            points: vec![[0.2, 0.7], [0.2, 0.1], [0.8, 0.1], [0.8, 0.7]],
            ticks: Some(Ticks {
                first_frame: Some(1),
                numbers: true,
                ..Ticks::default()
            }),
            follow: Vec::new(),
        };
        let drawings = Drawings {
            hidden: false,
            items: vec![curve],
        };
        project.set_drawings(shot, drawings).unwrap();
        let mut tab = AnimationTab::default();
        // Nothing selected, then the curve.
        for selected in [None, Some(1)] {
            tab.drawing.selected = selected;
            let widths = widths(&mut tab, &project, take);
            let narrowest = f32::from(*super::super::super::XSHEET_WIDTHS.start());
            assert!(
                widths.iter().all(|w| (w - narrowest).abs() < 0.5),
                "{selected:?}: {widths:?}"
            );
        }
    }
}
