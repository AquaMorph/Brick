//! The project picker shown when no project is open (P2): a card that opens
//! on the title card About Brick does (F16), with the actions to make a new
//! project and open one, and the recent projects below them, each with its
//! cover, what it holds, and when it was last opened.

use std::path::Path;

use eframe::egui::{
    self, Align, FontId, Layout, Margin, Pos2, Rect, RichText, Role, Sense, Stroke, StrokeKind,
    UiBuilder, Vec2, WidgetInfo,
    text::{LayoutJob, TextFormat, TextWrapping},
};

use crate::controls::Icon;
use crate::file_menu::FileAction;
use crate::images::{Image, Images};
use crate::keymap::{self, Command};
use crate::script_view::format_length;
use crate::settings::{ProjectSummary, RecentProject};
use crate::{theme, title_card, utc};

/// Least width of the card, as wide as About Brick, whose title card it
/// shares.
const WIDTH: f32 = 620.0;
/// Widest the card grows in a large window.
const MAX_WIDTH: f32 = 880.0;
/// Share of the window's width the card takes, between the two widths.
const WIDTH_SHARE: f32 = 0.55;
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
const ROW_HEIGHT: f32 = 92.0;
/// Rows shown before the list scrolls.
const VISIBLE_ROWS: usize = 6;
const ROW_PADDING: f32 = 14.0;
/// Space between a row's edges and its cover, above and below.
const COVER_INSET: f32 = 12.0;
/// The shape of a cover, as wide as a film frame of 16:9.
const COVER_ASPECT: f32 = 16.0 / 9.0;
/// Space between the lines of a row.
const LINE_GAP: f32 = 3.0;
/// Size of the captions over the list and of a missing project's mark.
const CAPTION_SIZE: f32 = 11.0;
/// Size of the button that removes a project from the list.
const REMOVE_SIZE: f32 = 24.0;

/// `covers` holds the projects' covers, loaded away from drawing.
pub fn ui(ui: &mut egui::Ui, recent: &[RecentProject], covers: &mut Images) -> Option<FileAction> {
    // Covers of projects no longer listed are let go.
    let listed = recent.iter().filter_map(cover_path).collect();
    covers.retain_thumbnails(&listed);

    let area = ui.available_rect_before_wrap();
    // The panel the picker is shown in has no fill of its own (U8).
    ui.painter().rect_filled(area, 0.0, theme::background());
    // The card sits a little above the middle of the window, by its height
    // when it was last laid out.
    let height_id = egui::Id::unique("picker_height");
    let last_height = ui.data(|d| d.get_temp::<f32>(height_id));
    let top = ((area.height() - last_height.unwrap_or(area.height())) * 0.45).max(GAP);
    let border = ui.visuals().window_stroke.width;
    // The card grows with the window, so a large one is not left mostly
    // empty.
    let width = (area.width() * WIDTH_SHARE)
        .clamp(WIDTH, MAX_WIDTH)
        .min(area.width() - 2.0 * (GAP + border));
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
                    if let Some(picked) = recent_list(ui, recent, covers) {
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
fn recent_list(
    ui: &mut egui::Ui,
    recent: &[RecentProject],
    covers: &mut Images,
) -> Option<FileAction> {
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
            let now = crate::settings::now();
            // How long ago each was opened keeps counting while the picker
            // waits.
            if recent.iter().any(|r| r.opened.is_some()) {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_secs(60));
            }
            egui::ScrollArea::vertical()
                .max_height(VISIBLE_ROWS as f32 * ROW_HEIGHT)
                .min_scrolled_height(ROW_HEIGHT)
                .show(ui, |ui| {
                    for (i, project) in recent.iter().enumerate() {
                        if let Some(picked) = recent_row(ui, project, i > 0, covers, now) {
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

/// One recent project: its cover beside its name, what it holds, and its
/// folder, with when it was last opened at the right, ruled off from the row
/// above it when `ruled`. The whole row is the button; a project no longer
/// on disk is marked missing and cannot be opened. While the pointer is
/// over it, a button in place of when it was opened removes it from the
/// list, and a right click offers that, opening it, and opening its folder.
fn recent_row(
    ui: &mut egui::Ui,
    project: &RecentProject,
    ruled: bool,
    covers: &mut Images,
    now: u64,
) -> Option<FileAction> {
    let exists = project.exists();
    let width = ui.available_width();
    // A missing project is clicked only for its menu.
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, ROW_HEIGHT), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, exists, &project.name));
    let response = if exists {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    };
    if !ui.is_rect_visible(rect) {
        return None;
    }
    // The remove button over the row takes the pointer from it, so the row
    // counts as pointed at while the pointer is anywhere in it.
    let pointed = ui.rect_contains_pointer(rect);

    let lit = exists && (pointed || response.has_focus());
    if lit {
        ui.painter().rect_filled(rect, 0.0, theme::surface());
        let mark = Rect::from_min_size(rect.min, Vec2::new(3.0, rect.height()));
        ui.painter().rect_filled(mark, 0.0, theme::brick());
    }
    if ruled {
        let rule = Rect::from_min_size(rect.min, Vec2::new(rect.width(), 1.0));
        ui.painter().rect_filled(rule, 0.0, theme::border());
    }

    let cover_height = rect.height() - 2.0 * COVER_INSET;
    let cover = Rect::from_min_size(
        Pos2::new(rect.left() + COVER_INSET, rect.top() + COVER_INSET),
        Vec2::new(cover_height * COVER_ASPECT, cover_height),
    );
    paint_cover(ui, cover, project, covers, exists, lit);

    // At the right: when it was last opened, or that it is missing, or
    // while the row is pointed at, the button that removes it.
    let corner = if pointed {
        None
    } else if exists {
        project
            .opened
            .map(|opened| (opened_text(now, opened), theme::text_dim()))
    } else {
        Some((t!("picker-missing").to_uppercase(), theme::text_dim()))
    };
    let left = cover.right() + ROW_PADDING;
    let mut text_width = rect.right() - ROW_PADDING - left;
    if pointed {
        text_width -= REMOVE_SIZE + ROW_PADDING;
    }
    let corner = corner.map(|(text, color)| {
        let size = if exists { 13.0 } else { CAPTION_SIZE };
        let galley = ui
            .painter()
            .layout_no_wrap(text, FontId::proportional(size), color);
        text_width -= galley.size().x + ROW_PADDING;
        (galley, color)
    });

    let name_color = if exists {
        theme::text()
    } else {
        theme::text_dim()
    };
    let name = truncated(ui, &project.name, 16.0, name_color, text_width);
    let held = project.summary.as_ref().map(summary_text);
    let held = held.map(|held| truncated(ui, &held, 13.0, held_color(), text_width));
    let folder = display_path(&project.path);
    let path = truncated(ui, &folder, 13.0, theme::text_dim(), text_width);
    // What is cut off shows in full on hover.
    let elided = name.elided || path.elided || held.as_ref().is_some_and(|h| h.elided);

    // The lines sit together in the middle of the row.
    let lines = [Some(&name), held.as_ref(), Some(&path)];
    let height: f32 = lines.iter().flatten().map(|g| g.size().y).sum::<f32>()
        + LINE_GAP * (lines.iter().flatten().count() - 1) as f32;
    let mut y = rect.center().y - height / 2.0;
    let name_top = y;
    for (galley, color) in [
        (Some(name.clone()), name_color),
        (held.clone(), held_color()),
        (Some(path), theme::text_dim()),
    ] {
        let Some(galley) = galley else { continue };
        let line_height = galley.size().y;
        ui.painter().galley(Pos2::new(left, y), galley, color);
        y += line_height + LINE_GAP;
    }
    if let Some((galley, color)) = corner {
        // In line with the name, or in the middle of a missing project's row.
        let top = if exists {
            name_top + (name.size().y - galley.size().y) / 2.0
        } else {
            rect.center().y - galley.size().y / 2.0
        };
        let at = Pos2::new(rect.right() - ROW_PADDING - galley.size().x, top);
        ui.painter().galley(at, galley, color);
    }

    let mut action = None;
    if pointed {
        // In line with the name, or in the middle of a missing project's
        // row, where what it replaces was.
        let middle = if exists {
            name_top + name.size().y / 2.0
        } else {
            rect.center().y
        };
        let at = Rect::from_center_size(
            Pos2::new(rect.right() - ROW_PADDING - REMOVE_SIZE / 2.0, middle),
            Vec2::splat(REMOVE_SIZE),
        );
        let id = egui::Id::unique(("picker_remove", &project.path));
        if remove_button(ui, id, at).clicked() {
            action = Some(FileAction::RemoveRecent(project.path.clone()));
        }
    }

    let response = if elided {
        let mut full = project.name.clone();
        if let Some(summary) = &project.summary {
            full = format!("{full}\n{}", summary_text(summary));
        }
        response.on_hover_text(format!("{full}\n{folder}"))
    } else {
        response
    };

    response.context_menu(|ui| {
        if ui
            .add_enabled(exists, egui::Button::new(t!("picker-open")))
            .clicked()
        {
            action = Some(FileAction::OpenRecent(project.path.clone()));
        }
        if ui
            .add_enabled(exists, egui::Button::new(t!("picker-open-folder")))
            .clicked()
        {
            action = Some(FileAction::OpenRecentFolder(project.path.clone()));
        }
        ui.separator();
        if ui.button(t!("picker-remove")).clicked() {
            action = Some(FileAction::RemoveRecent(project.path.clone()));
        }
    });
    if exists && response.clicked() {
        action = Some(FileAction::OpenRecent(project.path.clone()));
    }
    action
}

/// The button at the right of a pointed at row that removes its project
/// from the list, a cross lit while the pointer is on it.
fn remove_button(ui: &mut egui::Ui, id: egui::Id, rect: Rect) -> egui::Response {
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, t!("picker-remove")));
    let response = response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(t!("picker-remove-hint"));
    let color = if response.hovered() || response.has_focus() {
        ui.painter()
            .rect_filled(rect, 0.0, ui.visuals().widgets.hovered.weak_bg_fill);
        theme::text()
    } else {
        theme::text_dim()
    };
    Icon::Cross.paint(ui.painter(), rect.shrink(REMOVE_SIZE * 0.25), color);
    response
}

/// The color of the line saying what a project holds: between the name and
/// the folder.
fn held_color() -> egui::Color32 {
    theme::text_dim().lerp_to_gamma(theme::text(), 0.42)
}

/// Where a recent project's cover is, if it has one.
fn cover_path(project: &RecentProject) -> Option<std::path::PathBuf> {
    project.summary.as_ref()?.cover.clone()
}

/// A recent project's cover in `rect`, square cornered as the rest of the
/// program is (U1), cropped to fill it as a film frame
/// fills the screen. A project with none shows a film strip in its place,
/// and a missing project's cover is faded with its name.
fn paint_cover(
    ui: &mut egui::Ui,
    rect: Rect,
    project: &RecentProject,
    covers: &mut Images,
    exists: bool,
    lit: bool,
) {
    let well = if lit {
        theme::background()
    } else {
        theme::surface()
    };
    ui.painter().rect_filled(rect, 0.0, well);
    let texture = match cover_path(project).filter(|_| exists) {
        Some(path) => match covers.thumbnail(ui.ctx(), &path) {
            Image::Ready(texture) => Some(texture.clone()),
            Image::Loading | Image::Failed(_) => None,
        },
        None => None,
    };
    match texture {
        Some(texture) => {
            let uv = cropped_uv(texture.resolution_vec2(), rect.size());
            let image = egui::Image::new((texture.id(), rect.size())).uv(uv);
            image.paint_at(ui, rect);
        }
        None => {
            let icon = Rect::from_center_size(rect.center(), Vec2::splat(rect.height() * 0.42));
            Icon::Film.paint(ui.painter(), icon, theme::text_dim().gamma_multiply(0.6));
        }
    }
    ui.painter().rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0, theme::border()),
        StrokeKind::Inside,
    );
}

/// The part of an image of `image` size that fills `frame` without
/// stretching it, the middle of its longer side, in texture coordinates.
pub(crate) fn cropped_uv(image: Vec2, frame: Vec2) -> Rect {
    if image.x <= 0.0 || image.y <= 0.0 || frame.x <= 0.0 || frame.y <= 0.0 {
        return Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    }
    let image_aspect = image.x / image.y;
    let frame_aspect = frame.x / frame.y;
    if image_aspect > frame_aspect {
        // Wider than the frame: the sides are cut off.
        let keep = frame_aspect / image_aspect;
        let cut = (1.0 - keep) / 2.0;
        Rect::from_min_max(Pos2::new(cut, 0.0), Pos2::new(1.0 - cut, 1.0))
    } else {
        let keep = image_aspect / frame_aspect;
        let cut = (1.0 - keep) / 2.0;
        Rect::from_min_max(Pos2::new(0.0, cut), Pos2::new(1.0, 1.0 - cut))
    }
}

/// What a project held when it was last closed: its frames, and how much of
/// the film is recorded once it has a length (DT15).
fn summary_text(summary: &ProjectSummary) -> String {
    if summary.frames == 0 {
        return t!("picker-no-frames");
    }
    let frames = t!("picker-frames", count = summary.frames);
    if summary.total > 0.0 {
        t!(
            "picker-held",
            frames = frames,
            length = t!(
                "picker-length",
                recorded = format_length(summary.recorded),
                total = format_length(summary.total)
            )
        )
    } else {
        frames
    }
}

/// When a project was last opened, `opened`, as seen at `now`, both in
/// seconds since the Unix epoch: how long ago for the last month, and its
/// date before that.
pub(crate) fn opened_text(now: u64, opened: u64) -> String {
    const MINUTE: u64 = 60;
    const HOUR: u64 = 60 * MINUTE;
    const DAY: u64 = 24 * HOUR;
    let ago = now.saturating_sub(opened);
    if ago < MINUTE {
        t!("picker-opened-now")
    } else if ago < HOUR {
        t!("picker-opened-minutes", count = ago / MINUTE)
    } else if ago < DAY {
        t!("picker-opened-hours", count = ago / HOUR)
    } else if ago < 2 * DAY {
        t!("picker-opened-yesterday")
    } else if ago < 30 * DAY {
        t!("picker-opened-days", count = ago / DAY)
    } else {
        let (year, month, day, ..) = utc::civil(opened);
        t!(
            "picker-opened-date",
            date = format!("{year:04}-{month:02}-{day:02}")
        )
    }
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
    use crate::ui_test::{click, drawn, named};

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
        let mut covers = Images::default();
        let mut output = ctx.run_ui(input, |ui| picked = super::ui(ui, recent, &mut covers));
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
            opened: None,
            summary: None,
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
                opened: None,
                summary: None,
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
    fn a_pointed_at_row_has_a_button_that_removes_it() {
        let dir = tempfile::tempdir().unwrap();
        let film = project(dir.path(), "Film", "Film");
        let gone = dir.path().join("Gone");
        let recent = [
            film.clone(),
            RecentProject {
                path: gone.clone(),
                name: "Gone".to_owned(),
                opened: None,
                summary: None,
            },
        ];
        let ctx = context();
        let (_, shown) = pass(&ctx, &recent, 0.0, Vec::new());
        let remove = t!("picker-remove");
        // No row is pointed at, so none shows its button.
        assert!(drawn(&ctx, &shown).iter().all(|d| d.name != remove));
        // What clicking the remove button of the row named `name` picks.
        let mut time = 0.0;
        let mut removed = |name: &str| {
            time += 1.0;
            let row = named(&ctx, &shown, name).rect.center();
            let (_, pointed) = pass(&ctx, &recent, time, vec![egui::Event::PointerMoved(row)]);
            let at = named(&ctx, &pointed, &remove).rect.center();
            let mut picked = None;
            for events in click(at) {
                time += 0.1;
                picked = pass(&ctx, &recent, time, events).0.or(picked);
            }
            picked
        };
        assert_eq!(removed("Film"), Some(FileAction::RemoveRecent(film.path)));
        // A missing project, which cannot be opened, can still be removed.
        assert_eq!(removed("Gone"), Some(FileAction::RemoveRecent(gone)));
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

    #[test]
    fn shows_what_a_project_holds_and_when_it_was_opened() {
        let dir = tempfile::tempdir().unwrap();
        let mut film = project(dir.path(), "Film", "Film");
        film.opened = Some(crate::settings::now() - 3 * 86_400);
        film.summary = Some(ProjectSummary {
            cover: None,
            frames: 312,
            recorded: 26.0,
            total: 100.0,
        });
        let ctx = context();
        let (_, shown) = pass(&ctx, &[film], 0.0, Vec::new());
        assert!(painted(&shown, &t!("picker-opened-days", count = 3u64)));
        let held = t!(
            "picker-held",
            frames = t!("picker-frames", count = 312usize),
            length = t!("picker-length", recorded = "0:26", total = "1:40")
        );
        assert!(painted(&shown, &held));
    }

    #[test]
    fn says_what_a_project_holds() {
        let mut summary = ProjectSummary::default();
        assert_eq!(summary_text(&summary), t!("picker-no-frames"));
        summary.frames = 1;
        // Without a film length, only the frames.
        assert_eq!(summary_text(&summary), t!("picker-frames", count = 1usize));
        summary.total = 60.0;
        assert!(summary_text(&summary).ends_with(&t!(
            "picker-length",
            recorded = "0:00",
            total = "1:00"
        )));
    }

    #[test]
    fn says_how_long_ago_a_project_was_opened() {
        let now = 1_800_000_000;
        let ago = |seconds: u64| opened_text(now, now - seconds);
        assert_eq!(ago(0), t!("picker-opened-now"));
        assert_eq!(ago(59), t!("picker-opened-now"));
        assert_eq!(ago(60), t!("picker-opened-minutes", count = 1u64));
        assert_eq!(ago(3_599), t!("picker-opened-minutes", count = 59u64));
        assert_eq!(ago(3_600), t!("picker-opened-hours", count = 1u64));
        assert_eq!(ago(86_400), t!("picker-opened-yesterday"));
        assert_eq!(ago(2 * 86_400), t!("picker-opened-days", count = 2u64));
        assert_eq!(ago(29 * 86_400), t!("picker-opened-days", count = 29u64));
        // 2027-01-15 08:00 UTC, 30 days before.
        assert_eq!(
            ago(30 * 86_400),
            t!("picker-opened-date", date = "2026-12-16")
        );
        // A clock set back never reads as the future.
        assert_eq!(opened_text(now, now + 500), t!("picker-opened-now"));
    }

    #[test]
    fn crops_a_cover_to_fill_its_frame() {
        let frame = Vec2::new(160.0, 90.0);
        // A 4:3 image loses its top and bottom.
        let uv = cropped_uv(Vec2::new(400.0, 300.0), frame);
        assert!((uv.min.x, uv.max.x) == (0.0, 1.0));
        assert!((uv.height() - 0.75).abs() < 1e-5);
        assert!((uv.center().y - 0.5).abs() < 1e-5);
        // A 2.39:1 image loses its sides.
        let uv = cropped_uv(Vec2::new(239.0, 100.0), frame);
        assert!((uv.min.y, uv.max.y) == (0.0, 1.0));
        assert!((uv.width() - (16.0 / 9.0) / 2.39).abs() < 1e-5);
        // An image of no size is shown whole rather than divided by zero.
        let uv = cropped_uv(Vec2::ZERO, frame);
        assert_eq!(uv, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)));
    }
}
