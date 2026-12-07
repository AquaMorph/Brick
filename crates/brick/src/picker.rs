//! The project picker shown when no project is open (P2): a card that opens
//! on the title card About Brick does (F16), with the actions to make a new
//! project and open one, and the recent projects below them.

use std::path::Path;

use eframe::egui::{
    self, Align, FontId, Layout, Margin, Pos2, Rect, RichText, Role, Sense, Stroke, StrokeKind,
    UiBuilder, Vec2, WidgetInfo,
    text::{LayoutJob, TextFormat, TextWrapping},
};

use crate::controls::Icon;
use crate::file_menu::FileAction;
use crate::keymap::{self, Command};
use crate::settings::RecentProject;
use crate::{theme, title_card};

/// Width of the card, as wide as About Brick, whose title card it shares.
const WIDTH: f32 = 620.0;
/// Space between the card's edges and what is below its title card.
const MARGIN: i8 = 22;
/// Least space left between the card and the edges of the window.
const GAP: f32 = 16.0;
const BUTTON_HEIGHT: f32 = 44.0;
/// Space between the two buttons.
const BUTTON_GAP: f32 = 12.0;
/// Space between the ends of a button and what it shows.
const BUTTON_PADDING: f32 = 16.0;
const BUTTON_ICON_SIZE: f32 = 18.0;
/// Space between the buttons and the recent projects.
const SECTION_GAP: f32 = 24.0;
const ROW_HEIGHT: f32 = 54.0;
/// Rows shown before the list scrolls.
const VISIBLE_ROWS: usize = 6;
const ROW_PADDING: f32 = 14.0;
/// Size of the captions over the list and of a missing project's mark.
const CAPTION_SIZE: f32 = 11.0;

pub fn ui(ui: &mut egui::Ui, recent: &[RecentProject]) -> Option<FileAction> {
    let area = ui.available_rect_before_wrap();
    // The panel the picker is shown in has no fill of its own (U8).
    ui.painter().rect_filled(area, 0.0, theme::background());
    // The card sits a little above the middle of the window, by its height
    // when it was last laid out.
    let height_id = egui::Id::unique("picker_height");
    let last_height = ui.data(|d| d.get_temp::<f32>(height_id));
    let top = ((area.height() - last_height.unwrap_or(area.height())) * 0.45).max(GAP);
    let border = ui.visuals().window_stroke.width;
    let width = WIDTH.min(area.width() - 2.0 * (GAP + border));
    let card = Rect::from_min_max(
        Pos2::new(area.center().x - width / 2.0 - border, area.top() + top),
        Pos2::new(
            area.center().x + width / 2.0 + border,
            (area.bottom() - GAP).max(area.top() + top),
        ),
    );

    let mut action = None;
    let layout = Layout::top_down(Align::Min);
    let shown = ui.scope_builder(UiBuilder::new().max_rect(card).layout(layout), |ui| {
        title_card::frame(ui.ctx()).show(ui, |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 0.0;
            title_card::show(ui, "picker");
            egui::Frame::new()
                .inner_margin(Margin::same(MARGIN))
                .show(ui, |ui| {
                    action = actions(ui);
                    ui.add_space(SECTION_GAP);
                    if let Some(picked) = recent_list(ui, recent) {
                        action = Some(picked);
                    }
                });
        });
    });

    let height = shown.response.rect.height();
    if last_height.is_none_or(|last| (last - height).abs() > 0.5) {
        ui.data_mut(|d| d.insert_temp(height_id, height));
        // Laid out again before it is painted, so it never shows off center.
        ui.ctx()
            .request_discard("the project picker changed height");
    }
    action
}

/// The buttons to make a new project and to open one, side by side.
fn actions(ui: &mut egui::Ui) -> Option<FileAction> {
    let mut action = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = BUTTON_GAP;
        let size = Vec2::new((ui.available_width() - BUTTON_GAP) / 2.0, BUTTON_HEIGHT);
        let new = t!("picker-new-project");
        if action_button(ui, size, Icon::Plus, &new, Command::NewProject, true).clicked() {
            action = Some(FileAction::New);
        }
        let open = t!("picker-open-project");
        if action_button(ui, size, Icon::Folder, &open, Command::OpenProject, false).clicked() {
            action = Some(FileAction::Open);
        }
    });
    action
}

/// A button `size` large for one of the picker's actions: its icon and
/// label at the left, and at the right the first shortcut of its `command`,
/// as a menu shows it (K5). The `primary` one is filled with the brick
/// accent, as the main button of a dialog is.
fn action_button(
    ui: &mut egui::Ui,
    size: Vec2,
    icon: Icon,
    label: &str,
    command: Command,
    primary: bool,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if !ui.is_rect_visible(rect) {
        return response;
    }

    // Focus from the keyboard lights a button as the pointer does.
    let lit = response.hovered() || response.has_focus() || response.is_pointer_button_down_on();
    let (fill, color) = match (primary, lit) {
        (true, false) => (theme::brick(), theme::on_brick()),
        (true, true) => (theme::brick_hover(), theme::on_brick()),
        (false, false) => (theme::background(), theme::text()),
        (false, true) => (ui.visuals().widgets.hovered.weak_bg_fill, theme::text()),
    };
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, fill);
    if !primary && !lit {
        painter.rect_stroke(
            rect,
            0.0,
            Stroke::new(1.0, theme::border()),
            StrokeKind::Inside,
        );
    }

    let middle = rect.center().y;
    let icon_rect = Rect::from_center_size(
        Pos2::new(
            rect.left() + BUTTON_PADDING + BUTTON_ICON_SIZE / 2.0,
            middle,
        ),
        Vec2::splat(BUTTON_ICON_SIZE),
    );
    icon.paint(painter, icon_rect, color);
    let label = painter.layout_no_wrap(label.to_owned(), FontId::proportional(15.0), color);
    let left = icon_rect.right() + 10.0;
    painter.galley(Pos2::new(left, middle - label.size().y / 2.0), label, color);

    let shortcut = keymap::menu_text(ui.ctx(), command);
    if !shortcut.is_empty() {
        let faint = color.gamma_multiply(0.65);
        let shortcut = painter.layout_no_wrap(shortcut, FontId::proportional(13.0), faint);
        let at = Pos2::new(
            rect.right() - BUTTON_PADDING - shortcut.size().x,
            middle - shortcut.size().y / 2.0,
        );
        painter.galley(at, shortcut, faint);
    }
    response
}

/// The recent projects under a caption, most recent first, in a bordered
/// list that scrolls past its first rows.
fn recent_list(ui: &mut egui::Ui, recent: &[RecentProject]) -> Option<FileAction> {
    ui.label(
        RichText::new(t!("picker-recent").to_uppercase())
            .size(CAPTION_SIZE)
            .color(theme::text_dim()),
    );
    ui.add_space(8.0);
    let mut action = None;
    egui::Frame::new()
        .fill(theme::background())
        .stroke(Stroke::new(1.0, theme::border()))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if recent.is_empty() {
                no_recent(ui);
                return;
            }
            // The list's own scroll bar, solid in the theme's colors so it
            // shows that more is below.
            theme::scroll_bars(ui);
            // In a window too short for them all, as few as one row shows.
            egui::ScrollArea::vertical()
                .max_height(VISIBLE_ROWS as f32 * ROW_HEIGHT)
                .min_scrolled_height(ROW_HEIGHT)
                .show(ui, |ui| {
                    for (i, project) in recent.iter().enumerate() {
                        if let Some(picked) = recent_row(ui, project, i > 0) {
                            action = Some(picked);
                        }
                    }
                });
        });
    action
}

/// What the list shows while it has no projects.
fn no_recent(ui: &mut egui::Ui) {
    ui.add_space(28.0);
    ui.vertical_centered(|ui| {
        ui.label(RichText::new(t!("picker-no-recent")).size(15.0));
        ui.add_space(6.0);
        ui.label(
            RichText::new(t!("picker-no-recent-hint"))
                .size(12.0)
                .color(theme::text_dim()),
        );
    });
    ui.add_space(28.0);
}

/// One recent project: its name over its folder, ruled off from the row
/// above it when `ruled`. The whole row is the button; a project no longer
/// on disk is marked missing and cannot be opened.
fn recent_row(ui: &mut egui::Ui, project: &RecentProject, ruled: bool) -> Option<FileAction> {
    let exists = project.exists();
    let sense = if exists {
        Sense::click()
    } else {
        Sense::hover()
    };
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, ROW_HEIGHT), sense);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, exists, &project.name));
    let response = if exists {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    };
    if !ui.is_rect_visible(rect) {
        return None;
    }

    let painter = ui.painter();
    if exists && (response.hovered() || response.has_focus()) {
        painter.rect_filled(rect, 0.0, theme::surface());
        let mark = Rect::from_min_size(rect.min, Vec2::new(3.0, rect.height()));
        painter.rect_filled(mark, 0.0, theme::brick());
    }
    if ruled {
        let rule = Rect::from_min_size(rect.min, Vec2::new(rect.width(), 1.0));
        painter.rect_filled(rule, 0.0, theme::border());
    }

    let left = rect.left() + ROW_PADDING;
    let mut text_width = rect.width() - 2.0 * ROW_PADDING;
    if !exists {
        let missing = painter.layout_no_wrap(
            t!("picker-missing").to_uppercase(),
            FontId::proportional(CAPTION_SIZE),
            theme::text_dim(),
        );
        let at = Pos2::new(
            rect.right() - ROW_PADDING - missing.size().x,
            rect.center().y - missing.size().y / 2.0,
        );
        text_width -= missing.size().x + ROW_PADDING;
        painter.galley(at, missing, theme::text_dim());
    }
    let name_color = if exists {
        theme::text()
    } else {
        theme::text_dim()
    };
    let name = truncated(ui, &project.name, 15.0, name_color, text_width);
    let folder = display_path(&project.path);
    let path = truncated(ui, &folder, 12.0, theme::text_dim(), text_width);
    // What is cut off shows in full on hover.
    let elided = name.elided || path.elided;
    painter.galley(Pos2::new(left, rect.top() + 9.0), name, name_color);
    painter.galley(Pos2::new(left, rect.top() + 30.0), path, theme::text_dim());
    let response = if elided {
        response.on_hover_text(format!("{}\n{folder}", project.name))
    } else {
        response
    };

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
pub(crate) fn display_path(path: &Path) -> String {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_test::{click, named};

    /// A pass at `time` of the picker listing `recent` in a window of the
    /// smallest size (U4), with the events given. Returns what was picked,
    /// and the output to find widgets in.
    fn pass(
        ctx: &egui::Context,
        recent: &[RecentProject],
        time: f64,
        events: Vec<egui::Event>,
    ) -> (Option<FileAction>, egui::FullOutput) {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 720.0))),
            time: Some(time),
            events,
            ..Default::default()
        };
        let mut picked = None;
        let mut output = ctx.run_ui(input, |ui| picked = super::ui(ui, recent));
        // No renderer takes the textures.
        output.textures_delta.clear();
        (picked, output)
    }

    /// A context that tells screen readers what it draws, as the tests find
    /// widgets by their names.
    fn context() -> egui::Context {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        ctx
    }

    /// Whether `output` painted `text`.
    fn painted(output: &egui::FullOutput, text: &str) -> bool {
        output.shapes.iter().any(|clipped| {
            matches!(&clipped.shape, egui::Shape::Text(shape) if shape.galley.text() == text)
        })
    }

    /// A project on disk in `dir`, at the end of `folders`.
    fn project(dir: &Path, folders: &str, name: &str) -> RecentProject {
        let path = dir.join(folders);
        std::fs::create_dir_all(&path).unwrap();
        std::fs::write(path.join("project.conf"), "").unwrap();
        RecentProject {
            path,
            name: name.to_owned(),
        }
    }

    #[test]
    fn picks_an_action_or_a_recent_project() {
        let dir = tempfile::tempdir().unwrap();
        let film = project(dir.path(), "Film", "Film");
        let recent = [
            film.clone(),
            RecentProject {
                path: dir.path().join("Gone"),
                name: "Gone".to_owned(),
            },
        ];
        let ctx = context();
        let (_, shown) = pass(&ctx, &recent, 0.0, Vec::new());
        // What a click on the widget named `name` picks, over its passes.
        let mut time = 0.0;
        let mut clicked = |name: &str| {
            let at = named(&ctx, &shown, name).rect.center();
            let mut picked = None;
            for events in click(at) {
                time += 0.1;
                picked = pass(&ctx, &recent, time, events).0.or(picked);
            }
            picked
        };
        assert_eq!(clicked(&t!("picker-new-project")), Some(FileAction::New));
        assert_eq!(clicked(&t!("picker-open-project")), Some(FileAction::Open));
        assert_eq!(clicked("Film"), Some(FileAction::OpenRecent(film.path)));
        // A project no longer on disk cannot be opened.
        assert_eq!(clicked("Gone"), None);
    }

    #[test]
    fn shows_what_a_row_cuts_off_in_full_on_hover() {
        let dir = tempfile::tempdir().unwrap();
        let deep = project(dir.path(), &"folder/".repeat(40), "Deep");
        let near = project(dir.path(), "Near", "Near");
        let recent = [deep.clone(), near.clone()];
        let ctx = context();
        let (_, shown) = pass(&ctx, &recent, 0.0, Vec::new());
        // Resting on a row a moment, as long as a tooltip takes to show
        // and fade in.
        let hover = |name: &str, time: f64| {
            let at = named(&ctx, &shown, name).rect.center();
            pass(&ctx, &recent, time, vec![egui::Event::PointerMoved(at)]);
            for wait in [0.1, 1.0, 1.1] {
                pass(&ctx, &recent, time + wait, Vec::new());
            }
            pass(&ctx, &recent, time + 2.0, Vec::new()).1
        };
        let full =
            |project: &RecentProject| format!("{}\n{}", project.name, display_path(&project.path));
        assert!(painted(&hover("Deep", 1.0), &full(&deep)));
        // A row that shows everything has no tooltip.
        assert!(!painted(&hover("Near", 5.0), &full(&near)));
    }

    #[test]
    fn says_so_when_there_are_no_recent_projects() {
        let ctx = context();
        let (_, shown) = pass(&ctx, &[], 0.0, Vec::new());
        assert!(painted(&shown, &t!("picker-no-recent")));
        assert!(painted(&shown, &t!("picker-no-recent-hint")));
    }
}
