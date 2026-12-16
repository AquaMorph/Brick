//! Typography, disclosures and short option lists in the camera inspector.
use super::{Action, Control, ImageGroup, OFF, ON, theme};
use eframe::egui::{
    self, Align2, Color32, FontId, Rect, Sense, Stroke, Ui, Vec2,
    collapsing_header::CollapsingState,
};

/// Keep a slight edge on fields and controls against the black background.
pub(super) const CORNER: egui::CornerRadius = egui::CornerRadius::same(2);

pub(super) fn bold(size: f32) -> FontId {
    FontId::new(
        size,
        egui::FontFamily::Name(crate::markdown::BOLD_FAMILY.into()),
    )
}

/// A brighter tint of brick for fine strokes against a dark background.
pub(super) fn ink() -> Color32 {
    if theme::background().intensity() < 0.5 {
        Color32::from_rgb(255, 99, 76)
    } else {
        theme::brick()
    }
}

pub(super) fn secondary() -> Color32 {
    theme::text_dim().lerp_to_gamma(theme::text(), 0.42)
}

fn field() -> Color32 {
    theme::surface().lerp_to_gamma(theme::text(), 0.07)
}

/// The single webcam readout is centered above its full-width ruler.
pub(super) fn single_value(ui: &mut Ui, control: &Control, value: &str) -> egui::Response {
    let compact = ui.available_width() < 340.0;
    let font = bold(if compact { 21.0 } else { 28.0 });
    let center = ui.available_rect_before_wrap().center().x;
    ui.set_min_height(font.size + 9.0);
    ui.spacing_mut().button_padding.x = if compact { 3.0 } else { 6.0 };
    ui.spacing_mut().item_spacing.x = if compact { 4.0 } else { 8.0 };
    ui.label(
        egui::RichText::new(control.setting.label())
            .size(12.0)
            .color(secondary()),
    );
    let width = control
        .choices
        .iter()
        .map(|v| {
            ui.painter()
                .layout_no_wrap(v.clone(), font.clone(), theme::text())
                .size()
                .x
        })
        .fold(0.0, f32::max)
        + 2.0 * ui.spacing().button_padding.x;
    ui.add_space((center - width * 0.5 - ui.cursor().left()).max(0.0));
    let bounds = Vec2::new(width, font.size + 9.0);
    ui.add(
        egui::Button::new(egui::RichText::new(value).font(font))
            .corner_radius(CORNER)
            .frame_when_inactive(false)
            .min_size(bounds),
    )
    .on_hover_text(control.setting.label())
}

/// A labeled menu aligned with its ruler. The entire column is clickable.
pub(super) fn exposure_value(
    ui: &mut Ui,
    setting: super::Setting,
    value: &str,
    width: f32,
) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(width, super::RULER_HEIGHT), Sense::click());
    let name = setting.label();
    let hot = response.hovered() || response.has_focus();
    let painter = ui.painter();
    let color = if hot { ink() } else { secondary() };
    painter.text(
        rect.left_top() + Vec2::Y * 2.0,
        Align2::LEFT_TOP,
        &name,
        FontId::proportional(11.0),
        color,
    );
    let at = rect.left_bottom() - Vec2::Y * 13.0;
    painter.text(
        at,
        Align2::LEFT_CENTER,
        value,
        bold(if width < 90.0 { 16.0 } else { 18.0 }),
        theme::text(),
    );
    super::Icon::Collapse.paint(
        painter,
        Rect::from_center_size(at + Vec2::X * (width - 10.0), Vec2::splat(11.0)),
        color,
    );
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Button,
            ui.is_enabled(),
            if setting == super::Setting::Iso {
                t!("cine-iso-value", value = value)
            } else {
                format!("{name} {value}")
            },
        )
    });
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub(super) fn section(
    ui: &mut Ui,
    group: ImageGroup,
    toggle: Option<(&Control, bool)>,
    has_fields: bool,
    actions: &mut Vec<Action>,
    body: impl FnOnce(&mut Ui, &mut Vec<Action>),
) {
    let name = match group {
        ImageGroup::Capture => t!("cine-capture-settings"),
        ImageGroup::Image => t!("cine-image"),
        ImageGroup::Lens => t!("cine-lens"),
    };
    let id = ui.make_persistent_id(("camera-section", group));
    collapsible(ui, name, id, toggle, has_fields, actions, body);
}

/// A section of the camera panel headed by `name`, whose body collapses
/// when the heading is clicked, and stays as it was left under `id` (CT1).
/// `toggle` is a switch kept in the heading, collapsed or not.
pub(super) fn collapsible(
    ui: &mut Ui,
    name: String,
    id: egui::Id,
    toggle: Option<(&Control, bool)>,
    has_fields: bool,
    actions: &mut Vec<Action>,
    body: impl FnOnce(&mut Ui, &mut Vec<Action>),
) {
    let mut state = CollapsingState::load_with_default_open(ui.ctx(), id, true);
    ui.add_space(8.0);
    ui.separator();
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        if !has_fields {
            ui.label(egui::RichText::new(&name).font(bold(16.0)));
        } else {
            let font = bold(16.0);
            let text = ui
                .painter()
                .layout_no_wrap(name.clone(), font, theme::text());
            let (rect, response) =
                ui.allocate_exact_size(Vec2::new(text.size().x + 24.0, 24.0), Sense::click());
            let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
            if response.clicked() {
                state.toggle(ui);
            }
            response.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::DisclosureTriangle, ui.is_enabled(), &name)
            });
            ui.ctx()
                .accesskit_node_builder(response.id, |node| node.set_expanded(state.is_open()));
            let hot = response.hovered() || response.has_focus();
            let at = rect.left_center() - Vec2::Y * text.size().y * 0.5;
            ui.painter().galley(at, text, theme::text());
            let center = rect.right_center() - Vec2::X * 10.0;
            let dir = Vec2::angled(state.openness(ui.ctx()) * std::f32::consts::FRAC_PI_2);
            ui.painter().add(egui::Shape::line(
                vec![
                    center - dir * 2.0 - dir.rot90() * 4.0,
                    center + dir * 2.0,
                    center - dir * 2.0 + dir.rot90() * 4.0,
                ],
                Stroke::new(1.5, if hot { ink() } else { secondary() }),
            ));
        }
        if let Some((control, on)) = toggle {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if switch(ui, control, on) {
                    actions.push(Action::Set(
                        control.setting,
                        if on { OFF } else { ON }.to_owned(),
                    ));
                }
            });
        }
    });
    if !has_fields {
        return;
    }
    state.show_body_unindented(ui, |ui| {
        ui.add_space(4.0);
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
        ui.spacing_mut().interact_size.y = 27.0;
        ui.spacing_mut().button_padding.x = 8.0;
        let widgets = &mut ui.visuals_mut().widgets;
        widgets.inactive.weak_bg_fill = field();
        for w in [
            &mut widgets.inactive,
            &mut widgets.hovered,
            &mut widgets.open,
            &mut widgets.active,
        ] {
            w.corner_radius = CORNER;
        }
        body(ui, actions);
    });
}

fn switch(ui: &mut Ui, control: &Control, on: bool) -> bool {
    let name = control.setting.label();
    let label = ui
        .painter()
        .layout_no_wrap(name.clone(), FontId::proportional(12.0), secondary());
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(label.size().x + 42.0, 24.0), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), on, &name)
    });
    let t = ui.ctx().animate_bool_with_time(response.id, on, 0.12);
    let center = rect.right_center() - Vec2::X * 16.0;
    let track = Rect::from_center_size(center, Vec2::new(32.0, 18.0));
    let off = field().lerp_to_gamma(theme::text(), 0.22);
    ui.painter()
        .rect_filled(track, CORNER, off.lerp_to_gamma(theme::brick_hover(), t));
    if response.hovered() || response.has_focus() {
        ui.painter().rect_stroke(
            track,
            CORNER,
            Stroke::new(1.0, ink()),
            egui::StrokeKind::Outside,
        );
    }
    let knob = Rect::from_center_size(center + Vec2::X * (14.0 * t - 7.0), Vec2::splat(12.0));
    ui.painter().rect_filled(knob, 1.0, Color32::WHITE);
    ui.painter().galley(
        rect.left_center() - Vec2::Y * label.size().y * 0.5,
        label,
        secondary(),
    );
    response.clicked()
}

/// Show every short option, with a single keyboard-focusable button per value.
pub(super) fn choices(
    ui: &mut Ui,
    width: f32,
    control: &Control,
    value: &str,
    actions: &mut Vec<Action>,
) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 28.0), Sense::hover());
    ui.painter().rect_filled(rect, CORNER, field());
    let width = (width - 4.0) / control.choices.len() as f32;
    for (i, choice) in control.choices.iter().enumerate() {
        let cell = Rect::from_min_size(
            rect.min + Vec2::new(2.0 + i as f32 * width, 2.0),
            Vec2::new(width, 24.0),
        );
        let active = choice == value;
        let response = ui
            .interact(
                cell,
                ui.scope_id().with((control.setting, i)),
                Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::RadioButton, ui.is_enabled(), active, choice)
        });
        if response.clicked() && !active {
            actions.push(Action::Set(control.setting, choice.clone()));
        }
        let hot = response.hovered() || response.has_focus();
        if active || hot {
            ui.painter().rect_filled(
                cell,
                1.0,
                if hot {
                    theme::brick_hover()
                } else {
                    theme::brick()
                },
            );
        }
        ui.painter().text(
            cell.center(),
            Align2::CENTER_CENTER,
            choice,
            FontId::proportional(12.0),
            if hot || active {
                theme::on_brick()
            } else {
                theme::text()
            },
        );
        if control.setting == super::Setting::FrameAveraging {
            response.on_hover_text(t!("cine-frame-averaging-hint"));
        }
    }
}

pub(super) struct PairInteraction {
    pub highlight: bool,
    pub toggle: bool,
    pub target: Option<i32>,
}

/// The two step buttons move the scales in the same direction as a drag.
/// The space between them is a single large grab target.
pub(super) fn pair_strip(
    ui: &mut Ui,
    id: egui::Id,
    rect: Rect,
    [first, second]: [super::Setting; 2],
    third: Option<super::Setting>,
    linked: bool,
    steps: [Option<i32>; 2],
) -> PairInteraction {
    let grip = rect.shrink2(Vec2::new(24.0, 0.0));
    let response = ui.interact(grip, id, Sense::click_and_drag());
    let first_name = first.in_sentence();
    let second_name = second.in_sentence();
    let hint = match third {
        None => t!("cine-ruler-trade", first = first_name, second = second_name),
        Some(_) if linked => t!(
            "cine-ruler-unlink",
            first = first_name,
            second = second_name
        ),
        Some(other) => t!(
            "cine-ruler-link",
            first = first_name,
            second = second_name,
            other = other.in_sentence()
        ),
    };
    response.widget_info(|| {
        if third.is_some() {
            egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), linked, &hint)
        } else {
            egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), &hint)
        }
    });
    // The full strip accepts drags. Only the chain toggles a persistent link.
    let chain = Rect::from_center_size(grip.center(), Vec2::new(36.0, grip.height()));
    let over_chain = third.is_some() && response.hover_pos().is_some_and(|p| chain.contains(p));
    let mut interaction = PairInteraction {
        highlight: response.hovered() || response.dragged() || response.has_focus(),
        toggle: third.is_some()
            && response.clicked()
            && (!response.clicked_by(egui::PointerButton::Primary)
                || response
                    .interact_pointer_pos()
                    .is_some_and(|p| chain.contains(p))),
        target: None,
    };
    let dragging = response.dragged();
    response
        .on_hover_cursor(if dragging {
            egui::CursorIcon::Grabbing
        } else if over_chain {
            egui::CursorIcon::PointingHand
        } else {
            egui::CursorIcon::Grab
        })
        .on_hover_text(if over_chain {
            hint
        } else {
            t!(
                "cine-ruler-trade",
                first = first.in_sentence(),
                second = second.in_sentence()
            )
        });
    let painter = ui.painter();
    for (right, sign) in [(false, -1.0), (true, 1.0)] {
        let center = rect.center() + Vec2::X * sign * (rect.width() * 0.5 - 12.0);
        let button = Rect::from_center_size(center, Vec2::splat(24.0));
        let brighter = sign * super::direction(first) < 0.0;
        // Bare booleans collide with egui's numbered tooltips on the grip.
        let step_id = id.with(("step", right));
        let target = steps[usize::from(brighter)];
        let sense = if target.is_some() {
            Sense::click()
        } else if ui.memory(|m| m.has_focus(step_id)) {
            // Preserve the tab position after stepping to the limit.
            Sense::focusable_noninteractive()
        } else {
            Sense::hover()
        };
        let step = ui.interact(button, step_id, sense);
        let hint = if right {
            t!(
                "cine-ruler-step-right",
                first = first.in_sentence(),
                second = second.in_sentence()
            )
        } else {
            t!(
                "cine-ruler-step-left",
                first = first.in_sentence(),
                second = second.in_sentence()
            )
        };
        step.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::Role::Button,
                ui.is_enabled() && target.is_some(),
                &hint,
            )
        });
        if step.clicked() {
            interaction.target = target;
        }
        let hot = step.has_focus() || (target.is_some() && step.hovered());
        interaction.highlight |= hot;
        let color = if hot {
            theme::text()
        } else if target.is_some() {
            secondary()
        } else {
            theme::border()
        };
        if target.is_some() {
            step.on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(hint);
        }
        let dx = Vec2::X * sign * 2.0;
        let dy = Vec2::Y * 3.5;
        painter.add(egui::Shape::line(
            vec![center - dx - dy, center + dx, center - dx + dy],
            Stroke::new(1.5, color),
        ));
    }
    let color = if linked {
        ink()
    } else if interaction.highlight {
        theme::text()
    } else {
        secondary()
    };
    let c = grip.center();
    for sign in [-1.0, 1.0] {
        let at = c + Vec2::X * sign * 5.0;
        painter.rect_stroke(
            Rect::from_center_size(at, Vec2::new(10.0, 8.0)),
            4.0,
            Stroke::new(1.5, color),
            egui::StrokeKind::Middle,
        );
        let start = c.x + sign * 17.0;
        let end = c.x + sign * grip.width() * 0.5;
        painter.hline(
            start.min(end)..=start.max(end),
            c.y,
            Stroke::new(
                1.0,
                if interaction.highlight {
                    theme::text_dim()
                } else {
                    theme::border()
                },
            ),
        );
    }
    painter.hline(c.x - 5.0..=c.x + 5.0, c.y, Stroke::new(1.5, color));
    interaction
}

/// A neutral wash keeps the ticks and values legible on both themes.
pub(super) fn mark_pair(ui: &Ui, rect: Rect, hot: bool) {
    let tint = theme::text().linear_multiply(if hot { 0.09 } else { 0.05 });
    ui.painter().rect_filled(rect, CORNER, tint);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::Setting;

    #[test]
    fn stepping_to_the_limit_keeps_keyboard_focus() {
        let ctx = egui::Context::default();
        let id = egui::Id::unique("exposure-pair");
        let step = id.with(("step", true));
        let rect = Rect::from_min_size(egui::pos2(40.0, 40.0), Vec2::new(240.0, 24.0));
        for steps in [[Some(-19), Some(-17)], [Some(-19), None]] {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                pair_strip(
                    ui,
                    id,
                    rect,
                    [Setting::ShutterSpeed, Setting::Aperture],
                    Some(Setting::Iso),
                    false,
                    steps,
                );
                if steps[1].is_some() {
                    ui.memory_mut(|m| m.request_focus(step));
                }
            });
            output.textures_delta.clear();
            assert!(ctx.memory(|m| m.has_focus(step)));
        }
    }

    #[test]
    fn pair_tooltip_can_open_with_both_step_buttons_enabled() {
        let ctx = egui::Context::default();
        let id = egui::Id::unique("exposure-pair");
        let rect = Rect::from_min_size(egui::pos2(40.0, 40.0), Vec2::new(240.0, 24.0));
        ctx.memory_mut(|m| m.set_everything_is_visible(true));
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            pair_strip(
                ui,
                id,
                rect,
                [Setting::ShutterSpeed, Setting::Aperture],
                Some(Setting::Iso),
                false,
                [Some(-19), Some(-17)],
            );
        });
        output.textures_delta.clear();

        assert!(egui::Tooltip::was_tooltip_open_last_frame(&ctx, id));
    }
}
