//! The drawing panel beside the viewer: the tools, the color and width of
//! lines, the shot's drawings, and the selected drawing's ticks, their
//! spacing and look, and the point it follows (AT28-AT35, AT37, AT38).
//!
//! The panel keeps the brick accent for what is picked: the tool, a
//! choice among tiles, a switch that is on. Everything else is drawn in the
//! theme's surface and text colors, so the accent always means something.

use eframe::egui::{
    self, Align, Color32, Layout, Margin, Pos2, Rect, Response, RichText, Role, Sense, Stroke,
    StrokeKind, TextStyle, Vec2, WidgetInfo,
};

use crate::controls::{BUTTON_HEIGHT, Icon, ToolButton};
use crate::direct::{dim, section_title};
use crate::project::{
    Drawing, Ease, Kind, MAX_SPACES, MAX_WIDTH, MIN_WIDTH, Project, Rgb, TICK_SIZES, TakeId,
    TickStyle, Ticks,
};
use crate::theme;

use super::super::transport::{COUNT_SIZE, frame_count_value};
use super::super::{AnimationTab, Shown};
use super::{SWATCHES, Tool, color32, spacing};

/// The narrowest a slider gets.
const MIN_SLIDER: f32 = 20.0;
/// Height of a row of the list of drawings.
const ROW_HEIGHT: f32 = 34.0;
/// The tallest the list of drawings grows before it scrolls.
const LIST_HEIGHT: f32 = 6.0 * ROW_HEIGHT;
/// Width of the value shown beside a slider.
const VALUE_WIDTH: f32 = 48.0;
/// Width of the color picker's sliders.
const PICKER_WIDTH: f32 = 240.0;
/// Width of the labels before a row of controls, so the controls line up.
const LABEL_WIDTH: f32 = 60.0;
/// Room between the sections of the panel.
const SECTION_GAP: f32 = 18.0;
/// Space between tiles.
const TILE_GAP: f32 = 2.0;
/// Size of a switch's track.
const SWITCH_SIZE: Vec2 = Vec2::new(30.0, 16.0);
/// Side of the square an icon is drawn in outside a button.
const ICON_SIDE: f32 = 16.0;

/// The name a drawing is listed by.
fn name(drawing: &Drawing) -> String {
    match drawing.kind {
        Kind::Stroke => t!("drawing-name-stroke", number = drawing.id),
        Kind::Line => t!("drawing-name-line", number = drawing.id),
        Kind::Curve => t!("drawing-name-curve", number = drawing.id),
    }
}

/// The icon of the tool a drawing of `kind` is drawn with.
fn kind_icon(kind: Kind) -> Icon {
    match kind {
        Kind::Stroke => Icon::Pencil,
        Kind::Line => Icon::Line,
        Kind::Curve => Icon::Curve,
    }
}

/// Explanatory text, a step quieter than other dim text.
fn hint(text: impl Into<String>) -> RichText {
    dim(text).size(12.5)
}

/// A section's title in small capitals, with `right` added at its right.
fn section_header(ui: &mut egui::Ui, title: &str, right: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.set_min_height(BUTTON_HEIGHT);
        ui.label(section_title(title));
        ui.with_layout(Layout::right_to_left(Align::Center), right);
    });
}

/// A label before a row of controls, as wide as the others and set at
/// their left, so the controls after it line up.
fn row_label(ui: &mut egui::Ui, text: String) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(LABEL_WIDTH, BUTTON_HEIGHT), Sense::hover());
    let galley =
        ui.painter()
            .layout_no_wrap(text, TextStyle::Body.resolve(ui.style()), theme::text_dim());
    let at = Pos2::new(rect.left(), rect.center().y - galley.size().y / 2.0);
    ui.painter()
        .with_clip_rect(rect)
        .galley(at, galley, theme::text_dim());
}

/// Fills `rect` as a switch that is `on` or off, `lit` while hovered: a
/// flat track with a square knob that slides across and turns the track
/// brick red as it goes.
fn paint_switch(ui: &egui::Ui, rect: Rect, id: egui::Id, on: bool, lit: bool) {
    let how_on = ui.ctx().animate_bool_with_time(id, on, 0.12);
    let off_track = if lit {
        theme::text_dim().gamma_multiply(0.6)
    } else {
        theme::border()
    };
    let on_track = if lit {
        theme::brick_hover()
    } else {
        theme::brick()
    };
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, off_track.lerp_to_gamma(on_track, how_on));
    let knob = rect.height() - 6.0;
    let left = rect.left() + 3.0 + knob / 2.0;
    let right = rect.right() - 3.0 - knob / 2.0;
    let center = Pos2::new(left + (right - left) * how_on, rect.center().y);
    let color = theme::text_dim().lerp_to_gamma(theme::on_brick(), how_on);
    painter.rect_filled(
        Rect::from_center_size(center, Vec2::splat(knob)),
        0.0,
        color,
    );
}

/// A switch alone, named `name` for screen readers. Returns its response,
/// clicked when it is flipped.
fn switch(ui: &mut egui::Ui, on: bool, name: String) -> Response {
    let (rect, response) = ui.allocate_exact_size(SWITCH_SIZE, Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, enabled, on, &name));
    paint_switch(ui, rect, response.id, on, response.hovered());
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A row with `label` at its left and a switch at its right. A click
/// anywhere on the row flips it. Returns its response.
fn switch_row(ui: &mut egui::Ui, label: String, on: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), BUTTON_HEIGHT),
        Sense::click(),
    );
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, enabled, on, &label));
    let lit = response.hovered();
    let color = if lit {
        theme::text()
    } else {
        theme::text_dim()
    };
    let galley = ui
        .painter()
        .layout_no_wrap(label, TextStyle::Body.resolve(ui.style()), color);
    let at = Pos2::new(rect.left(), rect.center().y - galley.size().y / 2.0);
    ui.painter().galley(at, galley, color);
    let track = Rect::from_center_size(
        Pos2::new(rect.right() - SWITCH_SIZE.x / 2.0, rect.center().y),
        SWITCH_SIZE,
    );
    paint_switch(ui, track, response.id, on, lit);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A button set on the surface color, so it reads as a button rather than
/// a label, `width` wide.
fn boxed_button(ui: &mut egui::Ui, button: ToolButton, width: f32, enabled: bool) -> Response {
    egui::Frame::new()
        .fill(theme::surface())
        .show(ui, |ui| ui.add_enabled(enabled, button.min_width(width)))
        .inner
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
) -> Response {
    theme::slider_rail(ui);
    let gap = ui.spacing().item_spacing.x;
    ui.spacing_mut().slider_width = (ui.available_width() - VALUE_WIDTH - gap).max(MIN_SLIDER);
    let slider = egui::Slider::new(value, range)
        .step_by(step)
        .show_value(false)
        .trailing_fill(true);
    let response = ui.add(slider);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(VALUE_WIDTH, BUTTON_HEIGHT), Sense::hover());
    let galley = ui.painter().layout_no_wrap(
        shown,
        TextStyle::Body.resolve(ui.style()),
        theme::text_dim(),
    );
    let at = Pos2::new(
        rect.right() - galley.size().x,
        rect.center().y - galley.size().y / 2.0,
    );
    ui.painter().galley(at, galley, theme::text_dim());
    response
}

/// Inset of a bar of tiles, the tools or the colors, from its edge.
const BAR_INSET: i8 = 2;
/// Inset of a color from the edge of its tile.
const CHIP_INSET: f32 = 4.0;

/// A tile of a bar of colors, `width` wide, named `name` for screen
/// readers. It is filled with the brick accent while `chosen`, as a picked
/// tool is, and lit while hovered. Returns its rect and response.
fn color_tile(ui: &mut egui::Ui, width: f32, chosen: bool, name: &str) -> (Rect, Response) {
    let height = BUTTON_HEIGHT - 2.0 * f32::from(BAR_INSET);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::selected(Role::Button, enabled, chosen, name));
    let lit = response.hovered() || response.is_pointer_button_down_on();
    let fill = if chosen {
        theme::brick()
    } else if lit {
        theme::border()
    } else {
        theme::surface()
    };
    ui.painter().rect_filled(rect, 0.0, fill);
    (
        rect,
        response.on_hover_cursor(egui::CursorIcon::PointingHand),
    )
}

/// Sets a color's chip, `chip`, off from the brick of a chosen tile with a
/// thin line of the background, so a red chip still reads on it.
fn chip_edge(painter: &egui::Painter, chip: Rect, chosen: bool) {
    if chosen {
        painter.rect_stroke(
            chip,
            0.0,
            Stroke::new(1.0, theme::background()),
            StrokeKind::Outside,
        );
    }
}

/// A tile running through every hue, opening a picker for a color not
/// among the swatches (AT31). It is chosen while such a color is in use.
/// Returns the color picked, if one was.
fn any_color(ui: &mut egui::Ui, width: f32, current: Option<Rgb>) -> Option<Rgb> {
    let custom = current.is_some_and(|c| !SWATCHES.contains(&c));
    let name = t!("drawing-custom-color-hint");
    let (rect, response) = color_tile(ui, width, custom, &name);
    let chip = rect.shrink(CHIP_INSET);
    let mut mesh = egui::Mesh::default();
    let stops = 6;
    for i in 0..=stops {
        let t = i as f32 / stops as f32;
        let hue = egui::ecolor::Hsva::new(t, 0.85, 1.0, 1.0);
        let x = chip.left() + chip.width() * t;
        mesh.colored_vertex(egui::pos2(x, chip.top()), hue.into());
        mesh.colored_vertex(egui::pos2(x, chip.bottom()), hue.into());
        if i > 0 {
            let at = (2 * i) as u32;
            mesh.add_triangle(at - 2, at - 1, at);
            mesh.add_triangle(at - 1, at, at + 1);
        }
    }
    ui.painter().add(egui::Shape::mesh(mesh));
    chip_edge(ui.painter(), chip, custom);
    let response = response.on_hover_text(name);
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

/// A bar of color swatches across the rest of the row, ending in a tile
/// for any other color (AT31, AT37), set in the surface like the bar of
/// tools. With `line`, `current` is `None` while the line's own color is
/// used, shown as that color picked, and picking the line's color goes
/// back to following it. Returns the choice made, if one was: a color, or
/// `None` for the line's.
fn color_row(
    ui: &mut egui::Ui,
    label: String,
    current: Option<Rgb>,
    line: Option<Rgb>,
) -> Option<Option<Rgb>> {
    let mut picked = None;
    let shown = current.or(line);
    let choose = |color: Rgb| (line != Some(color)).then_some(color);
    ui.horizontal(|ui| {
        row_label(ui, label);
        egui::Frame::new()
            .fill(theme::surface())
            .inner_margin(Margin::same(BAR_INSET))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.x = TILE_GAP;
                let room = ui.available_width();
                let count = SWATCHES.len() as f32 + 1.0;
                let width = ((room - TILE_GAP * (count - 1.0)) / count).max(1.0);
                for swatch in SWATCHES {
                    let chosen = shown == Some(swatch);
                    let (rect, response) =
                        color_tile(ui, width, chosen, &t!("drawing-swatch-hint"));
                    let chip = rect.shrink(CHIP_INSET);
                    ui.painter().rect_filled(chip, 0.0, color32(swatch));
                    chip_edge(ui.painter(), chip, chosen);
                    if response.on_hover_text(t!("drawing-swatch-hint")).clicked() {
                        picked = Some(choose(swatch));
                    }
                }
                if let Some(color) = any_color(ui, width, shown) {
                    picked = Some(choose(color));
                }
            });
    });
    picked
}

/// One of a set of choices shown as tiles.
struct Tile {
    label: String,
    hint: String,
    chosen: bool,
}

/// Choices as tiles side by side across the width of `ui`, `columns` to a
/// row, each a small picture of what it does drawn by `glyph` with the
/// tile's index, above its name when `stacked`, before it otherwise. The
/// chosen tile is filled with the brick accent. Returns the index of the
/// tile clicked, if one was.
fn tiles(
    ui: &mut egui::Ui,
    group: &str,
    columns: usize,
    height: f32,
    stacked: bool,
    items: &[Tile],
    glyph: impl Fn(usize, &egui::Painter, Rect, Color32),
) -> Option<usize> {
    let mut clicked = None;
    let columns = columns.max(1);
    let width = ui.available_width();
    let tile_width = (width - TILE_GAP * (columns - 1) as f32) / columns as f32;
    let font = TextStyle::Body.resolve(ui.style());
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = TILE_GAP;
        for (row, chunk) in items.chunks(columns).enumerate() {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
            for (column, item) in chunk.iter().enumerate() {
                let index = row * columns + column;
                let tile = Rect::from_min_size(
                    Pos2::new(
                        rect.left() + column as f32 * (tile_width + TILE_GAP),
                        rect.top(),
                    ),
                    Vec2::new(tile_width, height),
                );
                let response =
                    ui.interact(tile, ui.scope_id().with((group, index)), Sense::click());
                let enabled = ui.is_enabled();
                response.widget_info(|| {
                    WidgetInfo::selected(Role::Button, enabled, item.chosen, &item.label)
                });
                let lit = response.hovered() || response.is_pointer_button_down_on();
                let (fill, text, art) = if item.chosen {
                    (theme::brick(), theme::on_brick(), theme::on_brick())
                } else if lit {
                    (theme::border(), theme::text(), theme::text())
                } else {
                    (theme::surface(), theme::text(), theme::text_dim())
                };
                let painter = ui.painter().with_clip_rect(tile);
                painter.rect_filled(tile, 0.0, fill);
                let galley = painter.layout_no_wrap(item.label.clone(), font.clone(), text);
                let label_at = if stacked {
                    let art_rect = Rect::from_min_max(
                        Pos2::new(tile.left() + 12.0, tile.top() + 8.0),
                        Pos2::new(tile.right() - 12.0, tile.center().y + 2.0),
                    );
                    glyph(index, &painter, art_rect, art);
                    Pos2::new(
                        tile.center().x - galley.size().x / 2.0,
                        tile.bottom() - 7.0 - galley.size().y,
                    )
                } else {
                    let art_rect = Rect::from_min_size(
                        Pos2::new(tile.left() + 10.0, tile.top() + 8.0),
                        Vec2::new(40.0, height - 16.0),
                    );
                    glyph(index, &painter, art_rect, art);
                    Pos2::new(
                        art_rect.right() + 10.0,
                        tile.center().y - galley.size().y / 2.0,
                    )
                };
                painter.galley(label_at, galley, text);
                if response
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(&item.hint)
                    .clicked()
                {
                    clicked = Some(index);
                }
            }
        }
    });
    clicked
}

fn tick_style_label(style: TickStyle) -> (String, String) {
    match style {
        TickStyle::Lines => (t!("drawing-tick-lines"), t!("drawing-tick-lines-hint")),
        TickStyle::Dots => (t!("drawing-tick-dots"), t!("drawing-tick-dots-hint")),
        TickStyle::Rings => (t!("drawing-tick-rings"), t!("drawing-tick-rings-hint")),
        TickStyle::Chart => (t!("drawing-tick-chart"), t!("drawing-tick-chart-hint")),
    }
}

/// A small picture of ticks drawn in `style` along a level path across
/// `rect`, five of them, the keys at the ends.
fn paint_tick_style(style: TickStyle, painter: &egui::Painter, rect: Rect, color: Color32) {
    let y = rect.center().y;
    let count = 5;
    let span = rect.width().min(64.0);
    let left = rect.center().x - span / 2.0;
    let xs: Vec<f32> = (0..count)
        .map(|i| left + span * i as f32 / (count - 1) as f32)
        .collect();
    let path = Stroke::new(1.5, color);
    let faint = Stroke::new(1.0, color.gamma_multiply(0.5));
    let key = |i: usize| i == 0 || i == count - 1;
    match style {
        TickStyle::Lines => {
            painter.line_segment([Pos2::new(xs[0], y), Pos2::new(xs[count - 1], y)], path);
            for (i, &x) in xs.iter().enumerate() {
                let reach = if key(i) { 7.0 } else { 4.0 };
                painter.line_segment([Pos2::new(x, y - reach), Pos2::new(x, y + reach)], path);
            }
        }
        TickStyle::Dots => {
            painter.line_segment([Pos2::new(xs[0], y), Pos2::new(xs[count - 1], y)], faint);
            for (i, &x) in xs.iter().enumerate() {
                let at = Pos2::new(x, y);
                if key(i) {
                    painter.circle_filled(at, 2.5, color);
                    painter.circle_stroke(at, 5.0, Stroke::new(1.2, color));
                } else {
                    painter.circle_filled(at, 2.0, color);
                }
            }
        }
        TickStyle::Rings => {
            painter.line_segment([Pos2::new(xs[0], y), Pos2::new(xs[count - 1], y)], faint);
            for (i, &x) in xs.iter().enumerate() {
                let width = if key(i) { 1.8 } else { 1.0 };
                painter.circle_stroke(Pos2::new(x, y), 4.5, Stroke::new(width, color));
            }
        }
        TickStyle::Chart => {
            let y = y + 3.0;
            painter.line_segment([Pos2::new(xs[0], y), Pos2::new(xs[count - 1], y)], path);
            for (i, &x) in xs.iter().enumerate() {
                let reach = if key(i) { 8.0 } else { 5.0 };
                painter.line_segment([Pos2::new(x, y), Pos2::new(x, y - reach)], path);
                if key(i) {
                    painter.circle_stroke(Pos2::new(x, y), 4.0, Stroke::new(1.2, color));
                }
            }
        }
    }
}

/// A small spacing chart of `ease`: a level line across `rect` with a tick
/// for each of six frames, as far along it as `ease` puts them, so the
/// picture is the spacing itself.
fn paint_spacing(ease: &Ease, painter: &egui::Painter, rect: Rect, color: Color32) {
    let y = rect.center().y;
    let spaces = 6;
    painter.line_segment(
        [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
        Stroke::new(1.0, color.gamma_multiply(0.6)),
    );
    for i in 0..=spaces {
        let distance = ease.distance(i as f32 / spaces as f32);
        let x = rect.left() + rect.width() * distance;
        let reach = if i == 0 || i == spaces { 6.0 } else { 4.0 };
        painter.line_segment(
            [Pos2::new(x, y - reach), Pos2::new(x, y + reach)],
            Stroke::new(1.5, color),
        );
    }
}

/// Paints `icon` in a square as tall as a button, at the next place in `ui`.
fn icon_label(ui: &mut egui::Ui, icon: Icon, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ICON_SIDE, BUTTON_HEIGHT), Sense::hover());
    let square = Rect::from_center_size(rect.center(), Vec2::splat(ICON_SIDE));
    icon.paint(ui.painter(), square, color);
}

impl AnimationTab {
    /// The drawing panel (AT28-AT35, AT38). `live_ready` says whether live
    /// view has a frame a point can be picked on.
    pub(in crate::animation) fn drawing_panel(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        take: TakeId,
        shown: Shown,
        live_ready: bool,
    ) {
        // Laid out in a child held to the panel's width, and only that width
        // claimed from the panel. Widgets made as wide as the room left are
        // snapped to whole pixels and, at a fractional display scale, can end
        // a fraction of a point past it; the panel would widen to fit them,
        // the widgets with it, frame after frame.
        let rect = ui.available_rect_before_wrap();
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(*ui.layout()));
        child.set_clip_rect(rect.intersect(ui.clip_rect()));
        self.drawing_panel_contents(&mut child, project, take, shown, live_ready);
        let used =
            Rect::from_min_size(rect.min, Vec2::new(rect.width(), child.min_rect().height()));
        ui.advance_cursor_after_rect(used);
    }

    /// What [`Self::drawing_panel`] shows, laid out in `ui`.
    fn drawing_panel_contents(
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
            ui.set_min_height(BUTTON_HEIGHT);
            ui.label(RichText::new(t!("drawing-title")).size(15.0).strong());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let shown = !drawings.hidden;
                let (icon, label, hint) = if shown {
                    (Icon::Eye, t!("drawing-shown"), t!("drawing-hide-all-hint"))
                } else {
                    (
                        Icon::EyeClosed,
                        t!("drawing-hidden"),
                        t!("drawing-show-all-hint"),
                    )
                };
                let button = ToolButton::icon_text(icon, label);
                if ui.add(button).on_hover_text(hint).clicked()
                    && let Some(drawings) = self.drawings_mut(project, take)
                {
                    drawings.hidden = !drawings.hidden;
                }
            });
        });
        ui.add_space(8.0);
        self.drawing_tools(ui);
        ui.add_space(10.0);
        self.drawing_style(ui, project, take);
        ui.add_space(SECTION_GAP);

        theme::scroll_bars(ui);
        egui::ScrollArea::vertical()
            .id_salt("drawing_panel")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                self.drawing_list(ui, project, take);
                let selected = self
                    .drawing
                    .selected
                    .and_then(|id| drawings.get(id))
                    .cloned();
                let Some(drawing) = selected else {
                    return;
                };
                ui.add_space(SECTION_GAP);
                if drawing.kind.is_path() {
                    self.drawing_ticks(ui, project, take, &drawing, shown);
                    ui.add_space(SECTION_GAP);
                }
                self.drawing_follow(ui, project, take, &drawing, shown, live_ready);
                ui.add_space(SECTION_GAP);
            });
    }

    /// The tools, one picked at a time, as one bar across the panel.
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
        egui::Frame::new()
            .fill(theme::surface())
            .inner_margin(Margin::same(BAR_INSET))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = TILE_GAP;
                    let count = tools.len() as f32;
                    let width = ((ui.available_width() - TILE_GAP * (count - 1.0)) / count).floor();
                    for (tool, icon, label, hint) in tools {
                        let on = self.drawing.tool == tool;
                        let button = ToolButton::icon_text(icon, label)
                            .min_width(width)
                            .toggle(on);
                        if ui.add(button).on_hover_text(hint).clicked() {
                            self.drawing.tool = tool;
                            self.drawing.picking = false;
                            // A drawing tool starts something new, so
                            // nothing stays selected (AT30).
                            if tool != Tool::Select {
                                self.drawing.selected = None;
                            }
                        }
                    }
                });
            });
    }

    /// The color and width of the selected drawing's line, and of new
    /// drawings (AT31).
    fn drawing_style(&mut self, ui: &mut egui::Ui, project: &Project, take: TakeId) {
        let mut color = self.drawing.color;
        let mut width = self.drawing.width;
        if let Some(Some(picked)) = color_row(ui, t!("drawing-color"), Some(color), None) {
            color = picked;
        }
        ui.horizontal(|ui| {
            row_label(ui, t!("drawing-width"));
            let shown = t!("drawing-width-value", width = format!("{width:.1}"));
            fitted_slider(ui, &mut width, MIN_WIDTH..=MAX_WIDTH, 0.5, shown)
                .on_hover_text(t!("drawing-width-hint"));
        });
        self.restyle(project, take, color, width);
    }

    /// Makes `color` and `width` those of new drawings and of the selected
    /// drawing, once either of them changes (AT31).
    fn restyle(&mut self, project: &Project, take: TakeId, color: Rgb, width: f32) {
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
    /// (AT29, AT30), and a mark when it has ticks. The buttons show on the row under the pointer and the
    /// selected one, and a hidden drawing's closed eye always shows.
    fn drawing_list(&mut self, ui: &mut egui::Ui, project: &Project, take: TakeId) {
        let Some(drawings) = self.drawings(project, take).cloned() else {
            return;
        };
        section_header(ui, &t!("drawing-list"), |ui| {
            if !drawings.items.is_empty() {
                ui.label(dim(drawings.items.len().to_string()));
            }
        });
        ui.add_space(2.0);
        if drawings.items.is_empty() {
            egui::Frame::new()
                .fill(theme::surface())
                .inner_margin(Margin::symmetric(16, 18))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.vertical_centered(|ui| {
                        let (rect, _) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::hover());
                        Icon::Pencil.paint(ui.painter(), rect, theme::text_dim());
                        ui.add_space(6.0);
                        ui.add(egui::Label::new(hint(t!("drawing-none"))).wrap());
                    });
                });
            return;
        }
        let mut select = None;
        let mut toggle = None;
        let mut remove = None;
        egui::Frame::new()
            .stroke(Stroke::new(1.0, theme::border()))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("drawing_list")
                    .max_height(LIST_HEIGHT)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        for (i, drawing) in drawings.items.iter().rev().enumerate() {
                            let (rect, response) = ui.allocate_exact_size(
                                Vec2::new(ui.available_width(), ROW_HEIGHT),
                                Sense::click(),
                            );
                            let selected = self.drawing.selected == Some(drawing.id);
                            let under = ui.rect_contains_pointer(rect);
                            let painter = ui.painter();
                            if i > 0 {
                                painter.hline(
                                    rect.x_range(),
                                    rect.top(),
                                    Stroke::new(1.0, theme::border()),
                                );
                            }
                            if selected {
                                painter.rect_filled(rect, 0.0, theme::surface());
                                let mut bar = rect;
                                bar.set_width(3.0);
                                painter.rect_filled(bar, 0.0, theme::brick());
                            } else if under {
                                painter.rect_filled(
                                    rect,
                                    0.0,
                                    theme::surface().gamma_multiply(0.7),
                                );
                            }
                            let dimmed = drawing.hidden || drawings.hidden;
                            let fade = if dimmed { 0.4 } else { 1.0 };
                            let icon = Rect::from_center_size(
                                Pos2::new(rect.left() + 20.0, rect.center().y),
                                Vec2::splat(ICON_SIDE),
                            );
                            kind_icon(drawing.kind).paint(
                                painter,
                                icon,
                                color32(drawing.color).gamma_multiply(fade),
                            );
                            let text_color = if dimmed {
                                theme::text_dim()
                            } else {
                                theme::text()
                            };
                            let label = painter.layout_no_wrap(
                                name(drawing),
                                TextStyle::Body.resolve(ui.style()),
                                text_color,
                            );
                            let label_at = Pos2::new(
                                rect.left() + 38.0,
                                rect.center().y - label.size().y / 2.0,
                            );
                            let label_width = label.size().x;
                            painter.galley(label_at, label, text_color);
                            // Marks for ticks and a point followed.
                            let marks = [
                                (drawing.ticks.is_some(), Icon::Ticks),
                                (drawing.anchor(take.take).is_some(), Icon::Target),
                            ];
                            let mut x = label_at.x + label_width + 14.0;
                            for (_, icon) in marks.into_iter().filter(|(on, _)| *on) {
                                let square = Rect::from_center_size(
                                    Pos2::new(x, rect.center().y),
                                    Vec2::splat(13.0),
                                );
                                icon.paint(painter, square, theme::text_dim());
                                x += 20.0;
                            }
                            // The buttons at the row's right, over its click,
                            // each in a fixed slot so the eyes line up whether
                            // or not a row shows its remove button.
                            let mut slot = |n: f32| {
                                let right = rect.right() - 4.0 - n * BUTTON_HEIGHT;
                                ui.new_child(
                                    egui::UiBuilder::new()
                                        .max_rect(Rect::from_min_max(
                                            Pos2::new(right - BUTTON_HEIGHT, rect.top()),
                                            Pos2::new(right, rect.bottom()),
                                        ))
                                        .layout(Layout::right_to_left(Align::Center)),
                                )
                            };
                            let busy = under || selected;
                            if busy {
                                let remove_button =
                                    ToolButton::icon(Icon::Cross, t!("drawing-remove-hint"))
                                        .min_width(BUTTON_HEIGHT);
                                if slot(0.0)
                                    .add(remove_button)
                                    .on_hover_text(t!("drawing-remove-hint"))
                                    .clicked()
                                {
                                    remove = Some(drawing.id);
                                }
                            }
                            if busy || drawing.hidden {
                                let (icon, hint) = if drawing.hidden {
                                    (Icon::EyeClosed, t!("drawing-show-one-hint"))
                                } else {
                                    (Icon::Eye, t!("drawing-hide-one-hint"))
                                };
                                let eye =
                                    ToolButton::icon(icon, hint.clone()).min_width(BUTTON_HEIGHT);
                                if slot(1.0).add(eye).on_hover_text(hint).clicked() {
                                    toggle = Some(drawing.id);
                                }
                            }
                            if response
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                select = Some(drawing.id);
                            }
                        }
                    });
            });
        if self.drawing.selected.is_none() {
            ui.add_space(8.0);
            ui.add(egui::Label::new(hint(t!("drawing-select-hint"))).wrap());
        }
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
    /// whether they are numbered, how they look, the velocity curve they
    /// are spaced by, and the frame whose tick is marked (AT32-AT34, AT37).
    fn drawing_ticks(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        take: TakeId,
        drawing: &Drawing,
        shown: Shown,
    ) {
        let mut ticks = drawing.ticks.clone();
        section_header(ui, &t!("drawing-ticks"), |ui| {
            let on = ticks.is_some();
            if switch(ui, on, t!("drawing-ticks"))
                .on_hover_text(t!("drawing-ticks-hint"))
                .clicked()
            {
                ticks = if on { None } else { Some(Ticks::default()) };
            }
        });
        match &mut ticks {
            None => {
                ui.add(egui::Label::new(hint(t!("drawing-ticks-hint"))).wrap());
            }
            Some(settings) => self.tick_settings(ui, drawing, settings, shown),
        }
        if ticks != drawing.ticks
            && let Some(drawing) = self
                .drawings_mut(project, take)
                .and_then(|d| d.get_mut(drawing.id))
        {
            drawing.ticks = ticks;
        }
    }

    /// The settings of ticks that are on, changed in place.
    fn tick_settings(
        &mut self,
        ui: &mut egui::Ui,
        drawing: &Drawing,
        settings: &mut Ticks,
        shown: Shown,
    ) {
        ui.horizontal(|ui| {
            row_label(ui, t!("drawing-spaces"));
            let mut spaces = settings.spaces as usize;
            let response = ui
                .add_sized(
                    COUNT_SIZE,
                    frame_count_value(&mut spaces, 1..=MAX_SPACES as usize),
                )
                .on_hover_text(t!("drawing-spaces-hint"));
            if response.changed() {
                settings.spaces = spaces as u32;
            }
        });
        if switch_row(ui, t!("drawing-numbers"), settings.numbers)
            .on_hover_text(t!("drawing-numbers-hint"))
            .clicked()
        {
            settings.numbers = !settings.numbers;
        }
        if switch_row(ui, t!("drawing-reverse"), settings.reversed)
            .on_hover_text(t!("drawing-reverse-hint"))
            .clicked()
        {
            settings.reversed = !settings.reversed;
        }
        // The frame in the viewer, counted from 1 (AT34).
        let here = match shown {
            Shown::Frame(i) | Shown::Live(i) | Shown::Black(i) => i as u32 + 1,
        };
        let on = settings.first_frame.is_some();
        if switch_row(ui, t!("drawing-frame-tick"), on)
            .on_hover_text(t!("drawing-frame-tick-hint"))
            .clicked()
        {
            settings.first_frame = if on { None } else { Some(here) };
        }
        if let Some(first) = &mut settings.first_frame {
            ui.horizontal(|ui| {
                ui.set_min_height(BUTTON_HEIGHT);
                ui.label(dim(t!("drawing-first-frame")));
                ui.add_sized(
                    COUNT_SIZE,
                    egui::DragValue::new(first).range(1..=99_999).speed(0.1),
                )
                .on_hover_text(t!("drawing-first-frame-hint"));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let button = ToolButton::text(t!("drawing-first-frame-here"));
                    let at_here = *first == here;
                    if boxed_button(ui, button, 0.0, !at_here)
                        .on_hover_text(t!("drawing-first-frame-here-hint"))
                        .clicked()
                    {
                        *first = here;
                    }
                });
            });
        }
        ui.add_space(6.0);

        // How the ticks look (AT37).
        let styles: Vec<Tile> = TickStyle::ALL
            .iter()
            .map(|&style| {
                let (label, hint) = tick_style_label(style);
                Tile {
                    label,
                    hint,
                    chosen: settings.style == style,
                }
            })
            .collect();
        let picked = tiles(
            ui,
            "tick_style",
            4,
            52.0,
            true,
            &styles,
            |i, painter, rect, color| {
                paint_tick_style(TickStyle::ALL[i], painter, rect, color);
            },
        );
        if let Some(i) = picked {
            settings.style = TickStyle::ALL[i];
        }
        ui.add_space(4.0);
        if let Some(color) = color_row(
            ui,
            t!("drawing-tick-color"),
            settings.color,
            Some(drawing.color),
        ) {
            settings.color = color;
        }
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

        // The velocity curve the ticks are spaced by (AT33).
        ui.add_space(SECTION_GAP);
        section_header(ui, &t!("drawing-spacing"), |_| {});
        let presets = spacing::presets();
        let choices: Vec<Tile> = presets
            .iter()
            .map(|(ease, label, hint)| Tile {
                label: label.clone(),
                hint: hint.clone(),
                chosen: spacing::same(&settings.spacing, ease),
            })
            .collect();
        let picked = tiles(
            ui,
            "spacing",
            2,
            34.0,
            false,
            &choices,
            |i, painter, rect, color| {
                paint_spacing(&presets[i].0, painter, rect, color);
            },
        );
        if let Some(i) = picked {
            settings.spacing = presets[i].0;
        }
        ui.add_space(6.0);
        let mut ease: Ease = settings.spacing;
        if self
            .drawing
            .graph
            .ui(ui, &mut ease, settings.spaces, color32(drawing.color))
        {
            settings.spacing = ease;
        }
    }

    /// Whether the selected drawing follows a point, how following it is
    /// going, and the buttons to pick the point and to stop, to show a
    /// frame it was lost on, and to follow it again where it was placed by
    /// hand (AT35, AT38).
    fn drawing_follow(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        take: TakeId,
        drawing: &Drawing,
        shown: Shown,
        live_ready: bool,
    ) {
        section_header(ui, &t!("drawing-follow"), |_| {});
        let frames = project.take(take).map_or(&[][..], |t| t.frames());
        let anchor = drawing.anchor(take.take);
        let follow = &self.drawing.follow;
        // The frames the point was placed on that are still in the take,
        // the one it was picked on first, and those it is lost on.
        let placed: Vec<u32> = anchor.map_or_else(Vec::new, |a| {
            a.placed()
                .map(|(frame, _)| frame)
                .filter(|frame| frames.contains(frame))
                .collect()
        });
        let lost = follow.lost(drawing.id, frames);
        // Whether the point was set in live view on the frame the next
        // capture takes.
        let next = project.take(take).map(|t| t.next_frame());
        let waiting = anchor.is_some_and(|a| a.placed().any(|(frame, _)| Some(frame) == next));

        /// How following the point is going, which colors the note.
        #[derive(PartialEq)]
        enum State {
            None,
            Working,
            Following,
            Trouble,
        }
        let (status, state) = match anchor {
            Some(_) if placed.is_empty() && waiting => {
                (t!("drawing-follows-next-capture"), State::Following)
            }
            Some(_) if placed.is_empty() => (t!("drawing-anchor-missing"), State::Trouble),
            Some(_) => {
                let progress = follow.progress(drawing.id);
                let first = frames.iter().position(|n| *n == placed[0]).unwrap_or(0) + 1;
                if progress.working {
                    (
                        t!(
                            "drawing-following",
                            done = progress.done,
                            total = progress.total
                        ),
                        State::Working,
                    )
                } else if let Some(at) = lost.first() {
                    (
                        t!("drawing-lost", count = lost.len(), frame = at + 1),
                        State::Trouble,
                    )
                } else if placed.len() > 1 {
                    (
                        t!(
                            "drawing-follows-corrected",
                            frame = first,
                            count = placed.len() - 1
                        ),
                        State::Following,
                    )
                } else {
                    (t!("drawing-follows-from", frame = first), State::Following)
                }
            }
            None => match drawing.follow.first() {
                Some(other) => (
                    t!("drawing-follows-other-take", take = other.take),
                    State::None,
                ),
                None => (t!("drawing-follow-none"), State::None),
            },
        };
        let (icon_color, text) = match state {
            State::None => (theme::text_dim(), hint(status)),
            State::Working => (theme::text(), RichText::new(status)),
            State::Following => (color32(drawing.color), RichText::new(status)),
            State::Trouble => (
                theme::brick_hover(),
                RichText::new(status).color(theme::brick_hover()),
            ),
        };
        let note = egui::Frame::new()
            .fill(theme::surface())
            .inner_margin(Margin {
                left: 12,
                right: 12,
                top: 6,
                bottom: 6,
            })
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    icon_label(ui, Icon::Target, icon_color);
                    ui.add(egui::Label::new(text).wrap());
                });
            })
            .response;
        if state == State::Trouble {
            let mut bar = note.rect;
            bar.set_width(3.0);
            ui.painter().rect_filled(bar, 0.0, theme::brick());
        }
        if state == State::Working {
            ui.ctx().request_repaint();
        }
        ui.add_space(6.0);

        // A point is picked on a frame shown, or in live view, before any
        // frame is captured too.
        let can_pick = self.playback.is_none()
            && match shown {
                Shown::Frame(_) => true,
                Shown::Live(_) => live_ready,
                Shown::Black(_) => false,
            };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = TILE_GAP;
            let picking = self.drawing.picking;
            let (label, hint) = if picking {
                (t!("drawing-pick-cancel"), t!("drawing-pick-cancel-hint"))
            } else if can_pick {
                (t!("drawing-pick"), t!("drawing-pick-hint"))
            } else {
                (t!("drawing-pick"), t!("drawing-pick-needs-picture"))
            };
            let buttons = if anchor.is_some() { 2.0 } else { 1.0 };
            let width = ((ui.available_width() - TILE_GAP * (buttons - 1.0)) / buttons).floor();
            let button = ToolButton::icon_text(Icon::Target, label).toggle(picking);
            let response = boxed_button(ui, button, width, can_pick || picking)
                .on_hover_text(hint.clone())
                .on_disabled_hover_text(hint);
            if response.clicked() {
                if picking {
                    self.drawing.stop_picking();
                } else {
                    self.drawing.stop_picking();
                    self.drawing.picking = true;
                }
            }
            if anchor.is_some() {
                let stop = ToolButton::icon_text(Icon::Cross, t!("drawing-stop-follow"));
                if boxed_button(ui, stop, width, true)
                    .on_hover_text(t!("drawing-stop-follow-hint"))
                    .clicked()
                {
                    self.drawing.stop_picking();
                    self.stop_following(project, take, drawing.id);
                }
            }
        });
        let Some(anchor) = anchor.filter(|_| !placed.is_empty()) else {
            return;
        };

        // The next frame the point is lost on after the one shown, and the
        // correction on the frame shown, or all of them (AT38).
        let index = match shown {
            Shown::Frame(i) => Some(i),
            Shown::Live(_) | Shown::Black(_) => None,
        };
        let next_lost = lost
            .iter()
            .copied()
            .find(|i| index.is_none_or(|at| *i > at))
            .or(lost.first().copied());
        let corrected_here = index
            .and_then(|i| frames.get(i))
            .filter(|n| anchor.keys.iter().any(|k| k.frame == **n))
            .copied();
        let corrections = placed.len() > 1;
        let buttons = usize::from(next_lost.is_some()) + usize::from(corrections);
        if buttons > 0 {
            ui.add_space(TILE_GAP);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = TILE_GAP;
                let count = buttons as f32;
                let width = ((ui.available_width() - TILE_GAP * (count - 1.0)) / count).floor();
                if let Some(at) = next_lost {
                    let show =
                        ToolButton::icon_text(Icon::Next, t!("drawing-show-lost", frame = at + 1));
                    if boxed_button(ui, show, width, self.playback.is_none())
                        .on_hover_text(t!("drawing-show-lost-hint"))
                        .clicked()
                    {
                        self.show_frame(at);
                    }
                }
                if let Some(frame) = corrected_here {
                    let remove = ToolButton::icon_text(Icon::Cross, t!("drawing-uncorrect"));
                    if boxed_button(ui, remove, width, true)
                        .on_hover_text(t!("drawing-uncorrect-hint"))
                        .clicked()
                    {
                        self.unplace_point(project, take, drawing.id, Some(frame));
                    }
                } else if corrections {
                    let clear = ToolButton::icon_text(Icon::Cross, t!("drawing-clear-corrections"));
                    if boxed_button(ui, clear, width, true)
                        .on_hover_text(t!("drawing-clear-corrections-hint"))
                        .clicked()
                    {
                        self.unplace_point(project, take, drawing.id, None);
                    }
                }
            });
        }
        ui.add_space(6.0);
        ui.add(egui::Label::new(hint(t!("drawing-follow-hint"))).wrap());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{Anchor, Drawings, FrameRate};

    /// The panel's width, drawn frame after frame in a panel that can be
    /// dragged wider, as beside the viewer (AT26, AT28), at `scale` pixels
    /// to the point.
    fn widths(tab: &mut AnimationTab, project: &Project, take: TakeId, scale: f32) -> Vec<f32> {
        let ctx = egui::Context::default();
        ctx.set_pixels_per_point(scale);
        (0..200)
            .map(|frame| {
                let viewport = egui::ViewportInfo {
                    native_pixels_per_point: Some(scale),
                    ..Default::default()
                };
                let input = egui::RawInput {
                    time: Some(f64::from(frame) * 0.05),
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        Vec2::new(1440.0, 860.0),
                    )),
                    viewports: std::iter::once((egui::ViewportId::ROOT, viewport)).collect(),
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
    fn a_new_color_or_width_restyles_the_selected_drawing() {
        let dir = tempfile::tempdir().unwrap();
        let mut project =
            Project::create(&dir.path().join("Film"), "Film", FrameRate::default()).unwrap();
        let scene = project.add_scene("Scene").unwrap();
        let shot = project.add_shot(scene, "Shot").unwrap();
        let take = project.add_take(shot).unwrap();
        let line = Drawing {
            id: 1,
            kind: Kind::Line,
            color: SWATCHES[0],
            width: 3.0,
            hidden: false,
            points: vec![[0.1, 0.1], [0.3, 0.2]],
            ticks: None,
            follow: Vec::new(),
        };
        let drawings = Drawings {
            hidden: false,
            items: vec![line],
        };
        project.set_drawings(shot, drawings).unwrap();
        let mut tab = AnimationTab::default();
        tab.drawing.selected = Some(1);
        let (color, width) = (tab.drawing.color, tab.drawing.width);
        // A color neither the line nor new drawings have yet, so picking it
        // changes both.
        let other = *SWATCHES
            .iter()
            .find(|c| **c != color && **c != SWATCHES[0])
            .unwrap();
        let style = |tab: &mut AnimationTab| {
            let drawing = tab.drawings_mut(&project, take).unwrap().get(1).unwrap();
            (drawing.color, drawing.width)
        };

        // Only the color picked.
        tab.restyle(&project, take, other, width);
        assert_eq!(style(&mut tab), (other, width));
        // Only the width.
        tab.restyle(&project, take, other, width + 2.0);
        assert_eq!(style(&mut tab), (other, width + 2.0));
        // New drawings take them too.
        assert_eq!((tab.drawing.color, tab.drawing.width), (other, width + 2.0));
    }

    #[test]
    fn panel_never_grows_on_its_own() {
        let dir = tempfile::tempdir().unwrap();
        let mut project =
            Project::create(&dir.path().join("Film"), "Film", FrameRate::default()).unwrap();
        let scene = project.add_scene("Scene").unwrap();
        let shot = project.add_shot(scene, "Shot").unwrap();
        let take = project.add_take(shot).unwrap();
        // A ticked curve marking a frame and following a point, selected,
        // so every part of the panel shows.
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
            follow: vec![Anchor {
                take: take.take,
                frame: 1,
                point: [0.5, 0.5],
                shift: [0.0, 0.0],
                keys: Vec::new(),
            }],
        };
        let drawings = Drawings {
            hidden: false,
            items: vec![curve],
        };
        project.set_drawings(shot, drawings).unwrap();
        let mut tab = AnimationTab::default();
        // Nothing selected, then the curve, at whole and fractional display
        // scales: at 150% widgets snapped to pixels once crept past the
        // panel's edge and widened it a little more every frame.
        for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
            for selected in [None, Some(1)] {
                tab.drawing.selected = selected;
                let widths = widths(&mut tab, &project, take, scale);
                let narrowest = f32::from(*super::super::super::XSHEET_WIDTHS.start());
                assert!(
                    widths.iter().all(|w| (w - narrowest).abs() < 0.5),
                    "{scale} {selected:?}: {widths:?}"
                );
            }
        }
    }
}
