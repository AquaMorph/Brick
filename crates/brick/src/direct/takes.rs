//! The takes of the selected shot as cards, each with its thumbnail, played
//! while the pointer is over it, and its frame count and duration (DT4-DT6,
//! DT8).

use std::path::Path;

use eframe::egui::{self, Align, Align2, FontId, Layout, Rect, RichText, Sense, Stroke, Vec2};

use crate::empty;
use crate::theme;
use brick_project::{Project, TakeId};

use super::{Action, DirectTab, Selection, dim, format_duration, section_title};

/// Least width of a take card in the take grid.
const CARD_MIN_WIDTH: f32 = 220.0;

/// Widest a take card grows, about as wide as a live view frame, which its
/// thumbnail is, at two pixels to the point.
const CARD_MAX_WIDTH: f32 = 360.0;

/// Space between take cards.
const CARD_GAP: f32 = 12.0;

/// Height of the text area below a take card's thumbnail.
const CARD_TEXT_HEIGHT: f32 = 54.0;

/// Paints a small label ending at `right` and returns its left edge.
pub(super) fn badge(
    painter: &egui::Painter,
    right: f32,
    top: f32,
    text: &str,
    filled: bool,
) -> f32 {
    let galley = painter.layout_no_wrap(
        text.to_owned(),
        FontId::proportional(10.0),
        if filled {
            theme::on_brick()
        } else {
            theme::brick_hover()
        },
    );
    let size = galley.size() + Vec2::new(10.0, 4.0);
    let rect = Rect::from_min_size(egui::pos2(right - size.x, top + 1.0), size);
    if filled {
        painter.rect_filled(rect, 0.0, theme::brick());
    } else {
        painter.rect_stroke(
            rect,
            0.0,
            Stroke::new(1.0, theme::brick_hover()),
            egui::StrokeKind::Inside,
        );
    }
    painter.galley(rect.min + Vec2::new(5.0, 2.0), galley, theme::on_brick());
    rect.left()
}

/// The width of each of `takes` cards in a grid `width` wide: as many as
/// fit at their least width share each row, growing to fill it, and a few
/// takes grow as far as their widest rather than leave the grid empty.
pub(super) fn card_width(width: f32, takes: usize) -> f32 {
    let fit = ((width + CARD_GAP) / (CARD_MIN_WIDTH + CARD_GAP))
        .floor()
        .max(1.0);
    let columns = fit.min(takes.max(1) as f32);
    ((width + CARD_GAP) / columns - CARD_GAP)
        .clamp(CARD_MIN_WIDTH, CARD_MAX_WIDTH)
        .min(width)
}

/// A `file://` URI the egui image loader can read.
fn file_uri(path: &Path) -> String {
    if cfg!(windows) {
        format!("file:///{}", path.display())
    } else {
        format!("file://{}", path.display())
    }
}

impl DirectTab {
    pub(super) fn takes(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        actions: &mut Vec<Action>,
    ) {
        if let Selection::Scene(scene) = self.selection
            && self.scene_script(ui, project, scene)
        {
            return;
        }
        let Some(shot_id) = self.selection.shot() else {
            self.takes_placeholder(ui, project, actions);
            return;
        };
        let (Some(scene), Some(shot)) = (project.scene(shot_id.scene), project.shot(shot_id))
        else {
            return;
        };

        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(section_title(&t!("takes")));
                ui.label(
                    RichText::new(format!("{}  /  {}", scene.name(), shot.name()))
                        .size(18.0)
                        .strong(),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button(t!("direct-new-take")).clicked() {
                    actions.push(Action::AddTake(shot_id));
                }
            });
        });
        ui.add_space(12.0);

        if shot.takes().is_empty() {
            let (message, detail) = (t!("direct-no-takes"), t!("direct-no-takes-detail"));
            empty::show(ui, "direct_takes", message, detail, |ui| {
                if ui.button(t!("direct-new-take")).clicked() {
                    actions.push(Action::AddTake(shot_id));
                }
            });
            return;
        }

        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                let width = card_width(ui.available_width(), shot.takes().len());
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(CARD_GAP);
                    for take in shot.takes().iter().rev() {
                        let id = shot_id.take(take.number());
                        self.take_card(ui, project, id, width, actions);
                    }
                });
            });
    }

    fn takes_placeholder(&self, ui: &mut egui::Ui, project: &Project, actions: &mut Vec<Action>) {
        match self.selection.scene() {
            None if project.scenes().is_empty() => {
                let (message, detail) = (t!("direct-no-scenes"), t!("direct-no-scenes-detail"));
                empty::show(ui, "direct_scenes", message, detail, |ui| {
                    empty::buttons(ui, |ui| {
                        if ui.button(t!("direct-add-scene")).clicked() {
                            actions.push(Action::AddScene);
                        }
                        if ui
                            .button(t!("direct-import-script"))
                            .on_hover_text(t!("direct-import-script-hint"))
                            .clicked()
                        {
                            actions.push(Action::ImportScript);
                        }
                    });
                });
                return;
            }
            Some(scene) if project.scene(scene).is_some_and(|s| s.shots().is_empty()) => {
                let (message, detail) = (t!("direct-no-shots"), t!("direct-no-shots-detail"));
                empty::show(ui, "direct_shots", message, detail, |ui| {
                    if ui.button(t!("direct-add-shot")).clicked() {
                        actions.push(Action::AddShot(scene));
                    }
                    self.script_note(ui, project, scene);
                });
                return;
            }
            _ => {}
        }
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.35);
            match self.selection.scene() {
                Some(scene) if self.selection == Selection::Scene(scene) => {
                    ui.label(dim(t!("direct-select-shot")).size(16.0));
                    self.script_note(ui, project, scene);
                }
                _ => {
                    ui.label(dim(t!("direct-select-shot")).size(16.0));
                }
            }
        });
    }

    /// A card `width` wide showing a take's thumbnail, frame count, and
    /// duration (DT5). Hovering it plays the take (DT8).
    fn take_card(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        id: TakeId,
        width: f32,
        actions: &mut Vec<Action>,
    ) {
        let Some(take) = project.take(id) else {
            return;
        };
        let thumb_height = (width * 9.0 / 16.0).round();
        let (rect, response) = ui.allocate_exact_size(
            Vec2::new(width, thumb_height + CARD_TEXT_HEIGHT),
            Sense::click(),
        );
        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
        let selected = self.selection == Selection::Take(id);
        let is_active = project.active() == Some(id);
        let is_chosen = project
            .shot(id.shot_id())
            .and_then(brick_project::Shot::chosen_take)
            == Some(id.take);

        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, theme::surface());

        let thumb_rect = Rect::from_min_size(rect.min, Vec2::new(width, thumb_height));
        painter.rect_filled(thumb_rect, 0.0, theme::background());
        match project.take_thumbnail(id) {
            Some(path) => {
                let uri = file_uri(&path);
                // A take removed and made again, or a first frame undone
                // and captured again, is a new image at the same path.
                let written = (std::fs::metadata(&path).ok())
                    .and_then(|meta| Some((meta.modified().ok()?, meta.len())));
                if self.thumbnails.insert(uri.clone(), written) != Some(written) {
                    ui.ctx().forget_image(&uri);
                }
                let image = egui::Image::new(uri).show_loading_spinner(true);
                let size = image
                    .load_and_calc_size(ui, thumb_rect.size())
                    .unwrap_or(thumb_rect.size());
                image.paint_at(ui, Rect::from_center_size(thumb_rect.center(), size));
            }
            None => {
                painter.text(
                    thumb_rect.center(),
                    Align2::CENTER_CENTER,
                    t!("no-frames"),
                    FontId::proportional(13.0),
                    theme::text_dim(),
                );
            }
        }
        if response.hovered() {
            self.preview.show(ui, project, id, thumb_rect);
        }

        let text_top = thumb_rect.bottom() + 10.0;
        let left = rect.left() + 10.0;
        painter.text(
            egui::pos2(left, text_top),
            Align2::LEFT_TOP,
            t!("take-name", number = id.take),
            FontId::proportional(15.0),
            theme::text(),
        );
        let frames = take.frames().len();
        painter.text(
            egui::pos2(left, text_top + 22.0),
            Align2::LEFT_TOP,
            format!(
                "{}  ·  {}",
                t!("count-frames", count = frames),
                format_duration(frames, project.frame_rate().fps())
            ),
            FontId::proportional(13.0),
            theme::text_dim(),
        );

        let mut badge_right = rect.right() - 10.0;
        if is_chosen {
            badge_right = badge(
                &painter,
                badge_right,
                text_top,
                &t!("direct-badge-chosen"),
                false,
            ) - 6.0;
        }
        if is_active {
            badge(
                &painter,
                badge_right,
                text_top,
                &t!("direct-badge-active"),
                true,
            );
        }

        let stroke = if selected {
            Stroke::new(2.0, theme::brick_hover())
        } else if response.hovered() {
            Stroke::new(1.0, theme::text_dim())
        } else {
            Stroke::new(1.0, theme::border())
        };
        painter.rect_stroke(rect, 0.0, stroke, egui::StrokeKind::Inside);

        if response.clicked() {
            actions.push(Action::Select(Selection::Take(id)));
        }
        if response.double_clicked() {
            actions.push(Action::SetActive(id));
        }
        response.context_menu(|ui| {
            if ui
                .add_enabled(!is_active, egui::Button::new(t!("direct-make-active")))
                .clicked()
            {
                actions.push(Action::SetActive(id));
            }
            let chosen_label = if is_chosen {
                t!("direct-clear-chosen")
            } else {
                t!("direct-mark-chosen")
            };
            if ui.button(chosen_label).clicked() {
                actions.push(Action::SetChosen(
                    id.shot_id(),
                    (!is_chosen).then_some(id.take),
                ));
            }
            ui.separator();
            if ui.button(t!("direct-remove-take")).clicked() {
                actions.push(Action::AskRemove(Selection::Take(id)));
            }
        });
    }
}
