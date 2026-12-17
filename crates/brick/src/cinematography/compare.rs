//! Comparison sources on the left of the viewer, display modes on the right.
use super::test_shots::test_summary;
use super::*;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Mode {
    #[default]
    Side,
    Wipe,
    Difference,
    Flip,
}

pub(super) struct Comparison {
    pub other: Option<u32>,
    pub mode: Mode,
    pub split: f32,
    pub show_b: bool,
    pub images: Images,
}

impl Default for Comparison {
    fn default() -> Self {
        Self {
            other: None,
            mode: Mode::Side,
            split: 0.5,
            show_b: false,
            images: Images::default(),
        }
    }
}

impl Comparison {
    /// Choosing B in the filmstrip or A menu exchanges the two saved tests.
    pub fn select_a(&mut self, previous: u32, number: u32) {
        if self.other == Some(number) {
            self.other = Some(previous);
        }
        self.show_b = false;
    }

    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        a: &mut u32,
        tests: &[TestShot],
        mut preview: impl FnMut(u32) -> Option<egui::Image<'static>>,
    ) {
        // Re-entering Compare with the former B selected in the filmstrip.
        if self.other == Some(*a) {
            self.other = None;
            self.show_b = false;
        }
        egui::Frame::new()
            .fill(theme::surface())
            .inner_margin(egui::Margin::symmetric(8, 6))
            .show(ui, |ui| {
                let room = ui.available_width();
                let sources = (room * 0.46).clamp(260.0, 336.0);
                let width = (sources - 8.0) / 2.0;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let flip = self.mode == Mode::Flip;
                    let mut first = Some(*a);
                    if source(
                        ui,
                        width,
                        None,
                        &mut first,
                        tests,
                        &mut preview,
                        flip.then_some(!self.show_b),
                    ) && let Some(number) = first
                    {
                        self.select_a(*a, number);
                        *a = number;
                    }
                    if source(
                        ui,
                        width,
                        Some(*a),
                        &mut self.other,
                        tests,
                        &mut preview,
                        flip.then_some(self.show_b),
                    ) && flip
                    {
                        self.show_b = true;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| self.modes(ui));
                });
            });
    }

    fn modes(&mut self, ui: &mut egui::Ui) {
        let modes = [
            (
                Mode::Flip,
                Icon::Flip,
                t!("cine-flip"),
                t!("cine-flip-hint"),
            ),
            (
                Mode::Difference,
                Icon::Difference,
                t!("cine-difference"),
                t!("cine-difference-hint"),
            ),
            (
                Mode::Wipe,
                Icon::Wipe,
                t!("cine-wipe"),
                t!("cine-wipe-hint"),
            ),
            (
                Mode::Side,
                Icon::SideBySide,
                t!("cine-side"),
                t!("cine-side"),
            ),
        ];
        ui.spacing_mut().item_spacing.x = 1.0;
        let font = egui::TextStyle::Button.resolve(ui.style());
        // Reserve the icon, padding and gap of each labeled tool button.
        let needed: f32 = modes
            .iter()
            .map(|(_, _, name, _)| {
                ui.painter()
                    .layout_no_wrap(name.clone(), font.clone(), theme::text())
                    .size()
                    .x
                    + 40.0
            })
            .sum();
        let compact = ui.available_width() < needed;
        egui::Frame::new().fill(theme::background()).show(ui, |ui| {
            for (mode, icon, name, hint) in modes {
                let button = if compact {
                    ToolButton::icon(icon, &name).min_width(38.0)
                } else {
                    ToolButton::icon_text(icon, &name)
                };
                let tooltip = if compact { name } else { hint };
                if ui
                    .add(button.toggle(self.mode == mode))
                    .on_hover_text(tooltip)
                    .clicked()
                {
                    self.mode = mode;
                }
            }
        });
    }
}

/// The full field opens the source list. In Flip the name shows the picture
/// immediately and the arrow still opens the list.
fn source(
    ui: &mut egui::Ui,
    width: f32,
    exclude: Option<u32>,
    selected: &mut Option<u32>,
    tests: &[TestShot],
    preview: &mut impl FnMut(u32) -> Option<egui::Image<'static>>,
    shown: Option<bool>,
) -> bool {
    let letter = if exclude.is_some() { "B" } else { "A" };
    let label = |n| t!("cine-source-test", number = n);
    let name = selected.map_or_else(|| t!("cine-live-view"), label);
    let pick = t!("cine-source-pick", letter = letter);
    let title = t!("cine-source", letter = letter, source = &name);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, BUTTON_HEIGHT), Sense::hover());
    let mut end = rect;
    end.min.x = rect.right() - 26.0;
    let mut start = rect;
    start.max.x = end.left();
    let id = ui.scope_id().with(("compare", letter));
    let main = ui
        .interact(start, id, Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let arrow = ui
        .interact(end, id.with("pick"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let active = shown == Some(true);
    main.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), active, &title)
    });
    arrow.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), &pick));
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, theme::background());
    if active || main.hovered() {
        painter.rect_filled(
            start,
            0.0,
            if active {
                theme::brick()
            } else {
                ui.visuals().widgets.hovered.weak_bg_fill
            },
        );
    }
    let badge = Rect::from_min_size(start.min + Vec2::splat(4.0), Vec2::splat(20.0));
    painter.rect_filled(
        badge,
        0.0,
        if active {
            theme::on_brick()
        } else {
            theme::background().lerp_to_gamma(theme::text(), 0.16)
        },
    );
    painter.text(
        badge.center(),
        Align2::CENTER_CENTER,
        letter,
        FontId::proportional(12.0),
        if active {
            theme::brick()
        } else {
            theme::text()
        },
    );
    let text = Rect::from_min_max(
        Pos2::new(badge.right() + 8.0, rect.top()),
        start.right_bottom(),
    );
    painter.with_clip_rect(text).text(
        text.left_center(),
        Align2::LEFT_CENTER,
        &name,
        egui::TextStyle::Button.resolve(ui.style()),
        if active {
            theme::on_brick()
        } else {
            theme::text()
        },
    );
    if arrow.hovered() {
        painter.rect_filled(end, 0.0, ui.visuals().widgets.hovered.weak_bg_fill);
    }
    painter.vline(
        end.left(),
        end.y_range().shrink(5.0),
        Stroke::new(1.0, theme::border()),
    );
    Icon::Collapse.paint(
        painter,
        Rect::from_center_size(end.center(), Vec2::splat(14.0)),
        theme::text(),
    );
    let mut clicked = shown.is_some() && main.clicked();
    let trigger = if shown.is_some() {
        main.on_hover_text(t!("cine-source-show", letter = letter));
        arrow.on_hover_text(pick)
    } else {
        arrow.union(main).on_hover_text(pick)
    };
    egui::Popup::menu(&trigger)
        .anchor(rect)
        .width(width)
        .show(|ui| {
            ui.set_width(width - ui.spacing().menu_margin.sum().x);
            egui::ScrollArea::vertical()
                .auto_shrink([false, true])
                .max_height(260.0)
                .show(ui, |ui| {
                    if exclude.is_some()
                        && ui
                            .selectable_value(selected, None, t!("cine-live-view"))
                            .clicked()
                    {
                        clicked = true;
                        ui.close();
                    }
                    for test in tests.iter().filter(|test| Some(test.number()) != exclude) {
                        let size = Vec2::new(ui.available_width(), 34.0);
                        if !ui.is_rect_visible(Rect::from_min_size(ui.next_widget_position(), size))
                        {
                            ui.allocate_space(size);
                            continue;
                        }
                        let n = test.number();
                        let name = label(n);
                        let chosen = *selected == Some(n);
                        let button = match preview(n) {
                            Some(image) => egui::Button::selectable(chosen, (image, name)).gap(8.0),
                            None => egui::Button::selectable(chosen, name),
                        };
                        if ui
                            .add(button.min_size(size))
                            .on_hover_text(test_summary(test))
                            .clicked()
                        {
                            *selected = Some(n);
                            clicked = true;
                            ui.close();
                        }
                    }
                });
        });
    clicked
}
