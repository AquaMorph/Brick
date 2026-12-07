//! The project picker shown when no project is open (P2).

use std::path::Path;

use eframe::egui::{
    self, FontId, RichText, Role, Sense, Stroke, Vec2, WidgetInfo,
    text::{LayoutJob, TextFormat, TextWrapping},
};

use crate::file_menu::FileAction;
use crate::settings::RecentProject;
use crate::{icon, theme};

/// The width of the column everything is laid out in, at most.
const WIDTH: f32 = 460.0;
const ICON_SIZE: f32 = 64.0;
const BUTTON_HEIGHT: f32 = 40.0;
const ROW_HEIGHT: f32 = 54.0;
/// Rows shown before the list scrolls.
const VISIBLE_ROWS: usize = 6;
const ROW_PADDING: f32 = 14.0;

pub fn ui(ui: &mut egui::Ui, recent: &[RecentProject]) -> Option<FileAction> {
    let mut action = None;
    let width = WIDTH.min(ui.available_width() - 32.0);
    let shown_rows = recent.len().clamp(1, VISIBLE_ROWS) as f32;
    // Roughly the height of everything below, so the column sits in the
    // middle of the window rather than hanging from the top.
    let content = ICON_SIZE + 84.0 + BUTTON_HEIGHT + 56.0 + shown_rows * ROW_HEIGHT;
    let top = ((ui.available_height() - content) * 0.45).max(24.0);

    ui.vertical_centered(|ui| {
        ui.add_space(top);
        ui.add(egui::Image::new(&icon_texture(ui.ctx())).fit_to_exact_size(Vec2::splat(ICON_SIZE)));
        ui.add_space(14.0);
        ui.label(RichText::new(t!("app-name")).size(30.0).strong());
        ui.add_space(32.0);

        ui.allocate_ui(Vec2::new(width, ui.available_height()), |ui| {
            ui.set_width(width);
            ui.horizontal(|ui| {
                let half = Vec2::new((width - ui.spacing().item_spacing.x) / 2.0, BUTTON_HEIGHT);
                let new = egui::Button::new(
                    RichText::new(t!("picker-new-project"))
                        .strong()
                        .color(theme::on_brick()),
                )
                .fill(theme::brick())
                .min_size(half);
                if ui.add(new).clicked() {
                    action = Some(FileAction::New);
                }
                let open = egui::Button::new(t!("picker-open-project"))
                    .fill(theme::surface())
                    .stroke(Stroke::new(1.0, theme::border()))
                    .min_size(half);
                if ui.add(open).clicked() {
                    action = Some(FileAction::Open);
                }
            });

            ui.add_space(36.0);
            // Left aligned in the centered column. A `with_layout` here would
            // take the whole remaining height and push the list off screen.
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(t!("picker-recent").to_uppercase())
                        .size(11.0)
                        .color(theme::text_dim()),
                );
            });
            ui.add_space(6.0);
            let (line, _) = ui.allocate_exact_size(Vec2::new(width, 1.0), Sense::hover());
            ui.painter().rect_filled(line, 0.0, theme::border());

            if recent.is_empty() {
                ui.add_space(16.0);
                ui.label(RichText::new(t!("picker-no-recent")).color(theme::text_dim()));
                return;
            }
            egui::ScrollArea::vertical()
                .max_height(VISIBLE_ROWS as f32 * ROW_HEIGHT)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for project in recent {
                        if let Some(picked) = recent_row(ui, project, width) {
                            action = Some(picked);
                        }
                    }
                });
        });
    });
    action
}

/// The program icon (U7) as a texture, made once and kept for the session.
fn icon_texture(ctx: &egui::Context) -> egui::TextureHandle {
    let id = egui::Id::unique("picker_icon");
    if let Some(texture) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return texture;
    }
    // Twice the drawn size so it stays sharp on high DPI displays (U4).
    let size = (ICON_SIZE * 2.0) as u32;
    let image = egui::ColorImage::from_rgba_unmultiplied([size as usize; 2], &icon::rgba(size));
    let texture = ctx.load_texture("picker_icon", image, egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, texture.clone()));
    texture
}

/// One recent project: its name over its folder, left aligned. The whole
/// row is the button; a project no longer on disk is shown but cannot be
/// opened.
fn recent_row(ui: &mut egui::Ui, project: &RecentProject, width: f32) -> Option<FileAction> {
    let exists = project.exists();
    let sense = if exists {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, ROW_HEIGHT), sense);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, exists, &project.name));
    let response = if exists {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    };

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if response.hovered() && exists {
            painter.rect_filled(rect, 0.0, theme::surface());
            painter.rect_filled(
                egui::Rect::from_min_size(rect.min, Vec2::new(3.0, rect.height())),
                0.0,
                theme::brick(),
            );
        }
        let text_width = rect.width() - 2.0 * ROW_PADDING;
        let left = rect.left() + ROW_PADDING;
        let name_color = if exists {
            theme::text()
        } else {
            theme::text_dim()
        };
        let name = truncated(ui, &project.name, 15.0, name_color, text_width);
        painter.galley(egui::pos2(left, rect.top() + 9.0), name, name_color);

        let path = if exists {
            display_path(&project.path)
        } else {
            t!("picker-missing", path = display_path(&project.path))
        };
        let path = truncated(ui, &path, 12.0, theme::text_dim(), text_width);
        painter.galley(egui::pos2(left, rect.top() + 30.0), path, theme::text_dim());
    }

    let separator = egui::Rect::from_min_max(
        egui::pos2(rect.left(), rect.bottom() - 1.0),
        rect.right_bottom(),
    );
    ui.painter().rect_filled(separator, 0.0, theme::border());

    response
        .clicked()
        .then(|| FileAction::OpenRecent(project.path.clone()))
}

/// `text` on one line, cut off with an ellipsis when wider than `width`.
fn truncated(
    ui: &egui::Ui,
    text: &str,
    size: f32,
    color: egui::Color32,
    width: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = LayoutJob::single_section(
        text.to_owned(),
        TextFormat::simple(FontId::proportional(size), color),
    );
    job.wrap = TextWrapping::truncate_at_width(width);
    ui.fonts_mut(|fonts| fonts.layout_job(job))
}

/// `path` with the home folder shortened to `~`, as file managers show it.
fn display_path(path: &Path) -> String {
    let home = directories::BaseDirs::new().map(|dirs| dirs.home_dir().to_owned());
    match home
        .as_deref()
        .and_then(|home| path.strip_prefix(home).ok())
    {
        Some(rest) if !rest.as_os_str().is_empty() => {
            format!("~{}{}", std::path::MAIN_SEPARATOR, rest.display())
        }
        _ => path.display().to_string(),
    }
}
