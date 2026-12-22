//! The strip of test shots under live view, and the camera settings each
//! was taken with (CT5, CT6, CT11).

use eframe::egui::{
    self, Align, Align2, Color32, FontId, Layout, Pos2, Rect, RichText, Sense, Stroke, Vec2,
};

use crate::camera::{CameraSettings, Setting};
use crate::direct::{dim, section_title};
use crate::images::Image;
use crate::theme;
use brick_project::{Project, ShotId, TestShot};

use super::{Action, CinematographyTab, THUMB_SIZE, View, fit};

/// The camera settings a test shot was taken with, and the button that makes
/// them the shot's settings (CT11).
pub(super) fn test_settings(
    ui: &mut egui::Ui,
    test: &TestShot,
    shot: Option<&CameraSettings>,
    actions: &mut Vec<Action>,
) {
    ui.label(section_title(&t!(
        "cine-test-shot-number",
        number = test.number()
    )));
    ui.add_space(4.0);
    let recorded = test.camera();
    if recorded.is_empty() {
        ui.label(dim(t!("cine-test-no-settings")));
        return;
    }
    let changes = shot.map_or_else(Vec::new, |shot| changed_settings(recorded, shot));
    for setting in Setting::ALL {
        let Some(value) = recorded.get(setting) else {
            continue;
        };
        ui.horizontal(|ui| {
            ui.label(dim(setting.label()));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let text = RichText::new(value);
                if changes.contains(&setting) {
                    ui.label(text.color(theme::brick_hover()).strong())
                        .on_hover_text(match shot.and_then(|s| s.get(setting)) {
                            Some(value) => t!("cine-test-shot-uses", value = value),
                            None => t!("cine-test-shot-uses-camera"),
                        });
                } else {
                    ui.label(text);
                }
            });
        });
    }
    ui.add_space(6.0);
    let button =
        egui::Button::new(t!("cine-use-settings")).min_size(Vec2::new(ui.available_width(), 30.0));
    let response = ui
        .add_enabled(!changes.is_empty(), button)
        .on_hover_text(t!("cine-use-settings-hint"))
        .on_disabled_hover_text(t!("cine-use-settings-disabled"));
    if response.clicked() {
        actions.push(Action::UseTestSettings(test.number()));
    }
}

/// The settings `recorded` would change if it became the shot's settings.
pub(super) fn changed_settings(recorded: &CameraSettings, shot: &CameraSettings) -> Vec<Setting> {
    Setting::ALL
        .into_iter()
        .filter(|s| recorded.get(*s).is_some_and(|v| shot.get(*s) != Some(v)))
        .collect()
}

/// A test shot's number and the settings it was taken with, for its tooltip.
pub(super) fn test_summary(test: &TestShot) -> String {
    let mut text = t!("cine-test-shot-number", number = test.number());
    for setting in Setting::ALL {
        if let Some(value) = test.camera().get(setting) {
            text.push('\n');
            text.push_str(&t!(
                "cine-setting-value",
                setting = setting.label(),
                value = value
            ));
        }
    }
    text
}

impl CinematographyTab {
    /// The active shot's test shots, oldest first (CT5, CT6).
    pub(super) fn test_strip(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        shot: Option<ShotId>,
        tests: &[TestShot],
        keep: &mut std::collections::HashSet<std::path::PathBuf>,
    ) {
        ui.add_space(6.0);
        // The tab shows no test shots without an active take.
        let Some(shot) = shot else {
            return;
        };
        if tests.is_empty() {
            ui.allocate_ui(Vec2::new(ui.available_width(), THUMB_SIZE.y), |ui| {
                ui.label(dim(t!("cine-test-shots-none")));
            });
            return;
        }
        let ctx = ui.ctx().clone();
        // A solid bar in a strip of its own below the test shots, so it never
        // covers them. The thumbnails keep the theme's own widget colors,
        // which the bar's colors would otherwise replace.
        let visuals = ui.visuals().clone();
        theme::scroll_bars(ui);
        egui::ScrollArea::horizontal()
            .stick_to_right(true)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                *ui.visuals_mut() = visuals;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let mut visible: Option<std::ops::RangeInclusive<usize>> = None;
                    for (index, test) in tests.iter().enumerate() {
                        let number = test.number();
                        let (rect, response) = ui.allocate_exact_size(THUMB_SIZE, Sense::click());
                        if !ui.is_rect_visible(rect) {
                            continue;
                        }
                        visible = Some(visible.map_or(index..=index, |v| *v.start()..=index));
                        let painter = ui.painter_at(rect);
                        painter.rect_filled(rect, 0.0, theme::background());
                        let path = project.test_shot_path(shot, number);
                        // Left empty until the test shot just taken reaches
                        // it (CT22).
                        let landing = self.landing.on(number, rect);
                        match self.images.thumbnail(&ctx, &path) {
                            _ if landing => {}
                            Image::Ready(texture) => {
                                let frame = fit(rect, texture.aspect_ratio());
                                let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
                                painter.image(texture.id(), frame, uv, Color32::WHITE);
                            }
                            Image::Loading => {
                                painter.text(
                                    rect.center(),
                                    Align2::CENTER_CENTER,
                                    t!("loading"),
                                    FontId::proportional(12.0),
                                    theme::text_dim(),
                                );
                            }
                            Image::Failed(_) => {
                                painter.text(
                                    rect.center(),
                                    Align2::CENTER_CENTER,
                                    t!("cine-unreadable"),
                                    FontId::proportional(12.0),
                                    theme::text_dim(),
                                );
                            }
                        }
                        let label = painter.layout_no_wrap(
                            number.to_string(),
                            FontId::proportional(11.0),
                            theme::ON_IMAGE,
                        );
                        let tag = Rect::from_min_size(
                            Pos2::new(rect.left(), rect.bottom() - label.size().y - 4.0),
                            label.size() + Vec2::new(8.0, 4.0),
                        );
                        painter.rect_filled(tag, 0.0, Color32::from_black_alpha(180));
                        painter.galley(tag.min + Vec2::new(4.0, 2.0), label, theme::ON_IMAGE);

                        let selected = self.view.test() == Some(number);
                        if let View::Compare(a) = self.view {
                            let source = if number == a {
                                Some("A")
                            } else if self.compare.other == Some(number) {
                                Some("B")
                            } else {
                                None
                            };
                            if let Some(letter) = source {
                                let badge = Rect::from_min_size(
                                    rect.min + Vec2::splat(5.0),
                                    Vec2::splat(19.0),
                                );
                                painter.rect_filled(badge, 0.0, Color32::from_black_alpha(215));
                                painter.text(
                                    badge.center(),
                                    Align2::CENTER_CENTER,
                                    letter,
                                    FontId::proportional(12.0),
                                    theme::ON_IMAGE,
                                );
                            }
                        }
                        let stroke = if selected {
                            Stroke::new(2.0, theme::brick_hover())
                        } else if response.hovered() {
                            Stroke::new(1.0, theme::text_dim())
                        } else {
                            Stroke::new(1.0, theme::border())
                        };
                        painter.rect_stroke(rect, 0.0, stroke, egui::StrokeKind::Inside);
                        let response = response
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(test_summary(test));
                        if response.clicked() {
                            self.view = match self.view {
                                View::Compare(a) => {
                                    self.compare.select_a(a, number);
                                    View::Compare(number)
                                }
                                _ if selected => View::Live,
                                _ => View::Test(number),
                            };
                        }
                    }
                    // Keep a strip's width of decoded neighbors on either
                    // side, so scrolling back does not read them again.
                    let neighbors = visible.map_or(0..0, |v| {
                        let margin = v.end() - v.start() + 1;
                        v.start().saturating_sub(margin)..(v.end() + margin + 1).min(tests.len())
                    });
                    keep.extend(
                        tests[neighbors]
                            .iter()
                            .map(|test| project.test_shot_path(shot, test.number())),
                    );
                });
            });
    }
}
