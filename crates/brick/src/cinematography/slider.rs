//! Sliders for the camera controls that are not rulers, with rails colored
//! by what they change, such as white balance (CT1).

use eframe::egui::{self, Align, Color32, Layout, Pos2, Rect, RichText, Stroke, Vec2};

use crate::camera::{Control, Setting, kelvin};
use crate::theme;

use super::{Action, panel};

/// Slider height controls the diameter of egui's round handle.
const SLIDER_HEIGHT: f32 = 16.0;
/// Thickness of both solid and color temperature rails.
const RAIL_HEIGHT: f32 = 3.0;
/// Width of the outline around a color temperature rail.
const RAIL_OUTLINE_WIDTH: f32 = 1.0;
/// Distance the default tick extends above and below the rail center.
const TICK_RADIUS: f32 = 5.0;
/// egui places a circular handle one radius inside the slider bounds.
const HANDLE_RADIUS_SHARE: f32 = 1.0 / 2.5;
/// Blend a little text color into the border so neutral rails stay visible.
const RAIL_CONTRAST: f32 = 0.12;
/// Stroke widths of the default tick and its outline over the Kelvin gradient.
const TICK_WIDTH: f32 = 1.5;
const TICK_OUTLINE_WIDTH: f32 = 3.0;

/// A slider across a setting's choices. While it is dragged the choice under
/// the pointer is shown, and the setting changes when it is released, so the
/// camera and the shot are not changed at every step of the drag. A double
/// click goes back to the setting's default, where it has one (CT1).
pub(super) fn slider_row(
    ui: &mut egui::Ui,
    control: &Control,
    label: bool,
    value: Option<&str>,
    held: &mut Option<(Setting, usize)>,
    actions: &mut Vec<Action>,
) {
    let Some(last) = control.choices.len().checked_sub(1) else {
        return;
    };
    let current = value.and_then(|v| control.choices.iter().position(|c| c == v));
    let mut index = match *held {
        Some((setting, index)) if setting == control.setting => index.min(last),
        _ => current.unwrap_or(0),
    };
    let shown = match (*held, current) {
        (Some((setting, _)), _) if setting == control.setting => Some(index),
        (_, current) => current,
    };
    let shown = shown.map_or("—", |i| control.choices[i].as_str());
    ui.spacing_mut().item_spacing.y = 0.0;
    ui.spacing_mut().interact_size.y = 18.0;
    ui.horizontal(|ui| {
        if label {
            ui.label(control.setting.label());
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let color = if held.is_some_and(|(s, _)| s == control.setting) {
                panel::ink()
            } else if control.default.as_deref() == Some(shown) {
                panel::secondary()
            } else {
                theme::text()
            };
            ui.label(RichText::new(shown).monospace().size(12.0).color(color));
        });
    });
    ui.spacing_mut().slider_width = ui.available_width();
    let response = colored_slider(ui, control, &mut index, last);
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_label(control.setting.label());
        node.set_value(shown);
    });
    let response = match &control.default {
        Some(default) => {
            response.on_hover_text(t!("cine-slider-default", value = default.as_str()))
        }
        None => response,
    };
    // The slider only senses drags, so a double click is read from the
    // pointer. It takes the place of the clicks before it, which may have
    // moved the slider.
    let reset = control.default.as_ref().filter(|_| {
        response.enabled()
            && response.contains_pointer()
            && ui.input(|i| {
                i.pointer
                    .button_double_clicked(egui::PointerButton::Primary)
            })
    });
    if let Some(default) = reset {
        if held.is_some_and(|(setting, _)| setting == control.setting) {
            *held = None;
        }
        actions.push(Action::Set(control.setting, default.clone()));
        return;
    }
    if response.dragged() {
        *held = Some((control.setting, index));
    }
    // A click on the track or a key press changes it without a drag.
    let done = response.drag_stopped() || (response.changed() && !response.dragged());
    if done {
        if held.is_some_and(|(setting, _)| setting == control.setting) {
            *held = None;
        }
        if current != Some(index) {
            actions.push(Action::Set(control.setting, control.choices[index].clone()));
        }
    }
}

/// A slider across `0..=last` as wide as the spacing's slider width. A
/// color temperature slider is the same slider with its rail colored (CT1):
/// the rail is painted in a slot reserved below the slider, which draws no
/// rail of its own.
fn colored_slider(
    ui: &mut egui::Ui,
    control: &Control,
    index: &mut usize,
    last: usize,
) -> egui::Response {
    let temperatures: Option<Vec<u32>> = control.choices.iter().map(|c| kelvin(c)).collect();
    let temperatures = temperatures.filter(|t| t.len() > 1);
    // A rail colored by what each value does to the picture (CT1), from
    // the first choice at 0 to the last at 1.
    let gradient: Option<Box<dyn Fn(f32) -> Color32>> = match temperatures {
        Some(temperatures) => {
            let first = temperatures[0] as f32;
            let end = temperatures[temperatures.len() - 1] as f32;
            Some(Box::new(move |share| {
                white_balance_tint(egui::lerp(first..=end, share))
            }))
        }
        None if control.setting == Setting::Tint && last > 0 => Some(Box::new(tint_cast)),
        None if matches!(control.setting, Setting::Saturation | Setting::Vibrance) => {
            let vibrance = control.setting == Setting::Vibrance;
            Some(Box::new(move |t| {
                let hue = egui::ecolor::Hsva::new(
                    0.75 * (1.0 - t),
                    if vibrance { 0.48 } else { 0.8 },
                    1.0,
                    1.0,
                );
                Color32::from_gray(142).lerp_to_gamma(hue.into(), t.sqrt())
            }))
        }
        None => None,
    };
    let rail = ui.painter().add(egui::Shape::Noop);
    let tick = ui.painter().add(egui::Shape::Noop);
    let response = ui
        .scope(|ui| {
            ui.spacing_mut().slider_rail_height = 0.0;
            ui.spacing_mut().interact_size.y = SLIDER_HEIGHT;
            let widgets = &mut ui.visuals_mut().widgets;
            for widget in [
                &mut widgets.inactive,
                &mut widgets.hovered,
                &mut widgets.active,
            ] {
                widget.bg_fill = theme::text();
                widget.fg_stroke = Stroke::new(1.0, theme::background());
            }
            ui.add(
                egui::Slider::new(index, 0..=last)
                    .show_value(false)
                    .handle_shape(egui::style::HandleShape::Circle),
            )
        })
        .inner;
    // Match egui's circular handle travel, including its inset at both ends.
    let travel = response
        .rect
        .x_range()
        .shrink(response.rect.height() * HANDLE_RADIUS_SHARE);
    let x = |i: usize| egui::lerp(travel, i as f32 / last.max(1) as f32);
    let rect = Rect::from_center_size(
        response.rect.center(),
        Vec2::new(travel.span(), RAIL_HEIGHT),
    );
    let default = control
        .default
        .as_ref()
        .and_then(|d| control.choices.iter().position(|c| c == d));
    // Painter::set applies the UI's disabled opacity to every shape, including meshes.
    let base = if let Some(gradient) = &gradient {
        // An outline keeps the white middle and pale ends of the gradient
        // from melting into a light panel (U8).
        egui::Shape::Vec(vec![
            gradient_rail(rect, gradient),
            egui::Shape::rect_stroke(
                rect,
                0.0,
                Stroke::new(RAIL_OUTLINE_WIDTH, theme::border()),
                egui::StrokeKind::Outside,
            ),
        ])
    } else {
        egui::Shape::rect_filled(
            rect,
            2.0,
            theme::border().lerp_to_gamma(theme::text(), RAIL_CONTRAST),
        )
    };
    let span = slider_fill(default, *index);
    let shape = if span.is_empty() || gradient.is_some() {
        base
    } else {
        let fill = Rect::from_x_y_ranges(x(span.start)..=x(span.end), rect.y_range());
        egui::Shape::Vec(vec![
            base,
            egui::Shape::rect_filled(fill, 2.0, theme::brick_hover()),
        ])
    };
    ui.painter().set(rail, shape);
    let hot = response.dragged() || response.hovered() || response.has_focus();
    ui.painter().circle_filled(
        Pos2::new(x(*index), rect.center().y),
        3.5,
        if hot {
            panel::ink()
        } else {
            theme::background()
        },
    );
    if let Some(default) = default.filter(|&d| d != *index) {
        let center = Pos2::new(x(default), rect.center().y);
        let offset = Vec2::new(0.0, TICK_RADIUS);
        let mark = [center - offset, center + offset];
        ui.painter().set(
            tick,
            egui::Shape::Vec(vec![
                egui::Shape::line_segment(
                    mark,
                    Stroke::new(TICK_OUTLINE_WIDTH, theme::background()),
                ),
                egui::Shape::line_segment(mark, Stroke::new(TICK_WIDTH, theme::text())),
            ]),
        );
    }
    response
}

/// The intervals between the handle and the default, or the minimum if unknown.
pub(super) fn slider_fill(default: Option<usize>, index: usize) -> std::ops::Range<usize> {
    let origin = default.unwrap_or(0);
    origin.min(index)..origin.max(index)
}

/// How many bands a colored rail's colors are drawn in.
const RAIL_BANDS: usize = 48;
/// The color temperature a white balance leaves the picture neutral at, in
/// the middle of the rail's colors.
pub(super) const NEUTRAL_KELVIN: f32 = 6500.0;

/// The rail of a slider over `rect` colored by what each value does to the
/// picture, `color` giving it from the first choice at 0 to the last at 1
/// (CT1). A color temperature slider's runs from blue through white to
/// amber, as a white balance set below the light turns the picture blue
/// and one set above turns it amber, and a tint slider's from green
/// through white to magenta. It is flat and square like every other rail
/// (U1), and faded like one while the slider is disabled.
fn gradient_rail(rect: Rect, color: impl Fn(f32) -> Color32) -> egui::Shape {
    let mut mesh = egui::Mesh::default();
    for band in 0..=RAIL_BANDS {
        let share = band as f32 / RAIL_BANDS as f32;
        let x = egui::lerp(rect.left()..=rect.right(), share);
        let color = color(share);
        let top = mesh.vertices.len() as u32;
        mesh.colored_vertex(Pos2::new(x, rect.top()), color);
        mesh.colored_vertex(Pos2::new(x, rect.bottom()), color);
        if band > 0 {
            mesh.add_triangle(top - 2, top - 1, top);
            mesh.add_triangle(top - 1, top, top + 1);
        }
    }
    egui::Shape::mesh(mesh)
}

/// The tint a white balance of `kelvin` gives a picture of neutral light:
/// the color of light as much cooler than neutral as the white balance is
/// warmer, so a low white balance tints blue and a high one amber.
pub(super) fn white_balance_tint(kelvin: f32) -> Color32 {
    light_color(NEUTRAL_KELVIN * NEUTRAL_KELVIN / kelvin.max(1.0))
}

/// The green a tint of 0% turns a neutral picture, and the magenta 100% does.
pub(super) const TINT_GREEN: Color32 = Color32::from_rgb(120, 220, 120);
pub(super) const TINT_MAGENTA: Color32 = Color32::from_rgb(225, 120, 225);

/// The cast a tint `share` of the way along its range gives a neutral
/// picture: green at the start, none in the middle, and magenta at the end,
/// as a Logitech webcam's tint does.
pub(super) fn tint_cast(share: f32) -> Color32 {
    let (cast, amount) = if share < 0.5 {
        (TINT_GREEN, 1.0 - share * 2.0)
    } else {
        (TINT_MAGENTA, share * 2.0 - 1.0)
    };
    Color32::WHITE.lerp_to_gamma(cast, amount.clamp(0.0, 1.0))
}

/// The color of light at a color temperature in Kelvin, as sRGB, following
/// Tanner Helland's fit of the blackbody colors: orange at 2000 K, white
/// near 6600 K, and blue above.
fn light_color(kelvin: f32) -> Color32 {
    let t = (kelvin / 100.0).clamp(10.0, 400.0);
    let red = if t <= 66.0 {
        255.0
    } else {
        329.698_73 * (t - 60.0).powf(-0.133_204_76)
    };
    let green = if t <= 66.0 {
        99.470_8 * t.ln() - 161.119_57
    } else {
        288.122_17 * (t - 60.0).powf(-0.075_514_85)
    };
    let blue = if t >= 66.0 {
        255.0
    } else if t <= 19.0 {
        0.0
    } else {
        138.517_73 * (t - 10.0).ln() - 305.044_8
    };
    let channel = |c: f32| c.round().clamp(0.0, 255.0) as u8;
    Color32::from_rgb(channel(red), channel(green), channel(blue))
}
