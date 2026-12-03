//! The X-sheet beside the viewer: the shot's plan frame by frame, with the
//! active take's frames against it (AT23-AT26).

use eframe::egui::{
    self, Align, Align2, FontId, Key, Layout, Modifiers, Rect, RichText, Sense, Stroke, Vec2,
    text::{LayoutJob, TextWrapping},
};

use crate::direct::{dim, format_duration};
use crate::project::{Column, Project, ShotId, TakeId, XSheet};
use crate::theme;

use super::transport::{COUNT_SIZE, frame_count_value};
use super::{AnimationTab, PANEL_MARGIN, Shown, View};

/// The widths the X-sheet panel can be dragged to, its margins included,
/// the narrowest being its default (AT26).
pub const XSHEET_WIDTHS: std::ops::RangeInclusive<u16> = 400..=720;

/// Height of a row of the X-sheet.
const ROW_HEIGHT: f32 = 22.0;

/// Width of the frame numbers at the left of the X-sheet.
const NUMBER_WIDTH: f32 = 40.0;

/// Width of the exposure column beside the frame numbers (AT24).
const EXPOSURE_WIDTH: f32 = 16.0;

/// Width of the Dialogue column, narrow as on a paper exposure sheet.
const DIALOGUE_WIDTH: f32 = 72.0;

/// Width of the Camera column. The Action column takes the rest.
const CAMERA_WIDTH: f32 = 96.0;

/// Size of the text in the X-sheet's cells.
const CELL_FONT: f32 = 12.0;

/// Space between a cell's edge and its text.
const CELL_PADDING: f32 = 4.0;

/// The longest planned length offered, in frames.
const MAX_LENGTH: usize = 99_999;

/// A cell being edited (AT25).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Editing {
    /// Row, by timeline position.
    index: usize,
    column: Column,
    /// The text as typed.
    text: String,
    /// What the cell held before, put back by Escape.
    original: String,
    /// The text field still has to take the keyboard focus.
    focus: bool,
}

/// What the tab keeps about its X-sheet between frames.
#[derive(Debug, Default)]
pub(super) struct XSheetView {
    editing: Option<Editing>,
    /// The row last scrolled into sight (AT24).
    followed: Option<usize>,
    /// A row to scroll into sight.
    reveal: Option<usize>,
    /// How far the rows are scrolled and how tall their view is, as last
    /// drawn.
    offset: f32,
    viewport: f32,
}

/// How a take's frame stands on a row of the X-sheet (AT24).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Exposure {
    /// No frame is captured for the row.
    None,
    /// A frame, with holds after it when `held` is true.
    Frame { held: bool },
    /// A hold of the frame above, with more holds after it when `more` is
    /// true.
    Hold { more: bool },
}

/// How the take's frames stand on the row at timeline position `index`.
fn exposure(frames: &[u32], index: usize) -> Exposure {
    let Some(&number) = frames.get(index) else {
        return Exposure::None;
    };
    let next_same = frames.get(index + 1) == Some(&number);
    if index > 0 && frames[index - 1] == number {
        Exposure::Hold { more: next_same }
    } else {
        Exposure::Frame { held: next_same }
    }
}

/// How many rows the X-sheet shows: up to its planned length, the take's
/// frames and the live view row after them, or its last row written in,
/// whichever is longest (AT23).
fn row_count(xsheet: &XSheet, frames: usize) -> usize {
    (xsheet.length() as usize)
        .max(frames + 1)
        .max(xsheet.written())
}

/// Where rows `ROW_HEIGHT` tall are scrolled to keep row `index` in sight,
/// moving them as little as needed.
fn offset_to_show(index: usize, offset: f32, viewport: f32) -> f32 {
    let top = index as f32 * ROW_HEIGHT;
    let bottom = top + ROW_HEIGHT;
    if top < offset {
        top
    } else if bottom > offset + viewport {
        (bottom - viewport).max(0.0)
    } else {
        offset
    }
}

/// The left and right of each column of a row that spans `row`.
fn cell_rects(row: Rect) -> (Rect, Rect, [(Column, Rect); 3]) {
    let number = Rect::from_min_size(row.min, Vec2::new(NUMBER_WIDTH, row.height()));
    let exposure = Rect::from_min_size(
        egui::pos2(number.right(), row.top()),
        Vec2::new(EXPOSURE_WIDTH, row.height()),
    );
    let camera = Rect::from_min_max(egui::pos2(row.right() - CAMERA_WIDTH, row.top()), row.max);
    let dialogue = Rect::from_min_max(
        egui::pos2(camera.left() - DIALOGUE_WIDTH, row.top()),
        egui::pos2(camera.left(), row.bottom()),
    );
    let action = Rect::from_min_max(
        egui::pos2(exposure.right(), row.top()),
        egui::pos2(dialogue.left(), row.bottom()),
    );
    (
        number,
        exposure,
        [
            (Column::Action, action),
            (Column::Dialogue, dialogue),
            (Column::Camera, camera),
        ],
    )
}

fn column_title(column: Column) -> String {
    match column {
        Column::Action => t!("xsheet-action"),
        Column::Dialogue => t!("xsheet-dialogue"),
        Column::Camera => t!("xsheet-camera"),
    }
}

pub(super) fn xsheet_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(theme::background())
        .inner_margin(egui::Margin {
            left: PANEL_MARGIN,
            right: PANEL_MARGIN,
            top: PANEL_MARGIN,
            bottom: 0,
        })
}

impl AnimationTab {
    /// The X-sheet: its planned length, its column titles, and a row for
    /// every frame (AT23-AT25).
    pub(super) fn xsheet(
        &mut self,
        ui: &mut egui::Ui,
        project: &mut Project,
        take: TakeId,
        shown: Shown,
        errors: &mut Vec<String>,
    ) {
        let shot = take.shot_id();
        let Some(sheet) = project.shot(shot).map(|s| s.xsheet().clone()) else {
            return;
        };
        let frames = project
            .take(take)
            .map_or_else(Vec::new, |t| t.frames().to_vec());
        let fps = project.frame_rate().fps();
        let point = self.capture_point(frames.len());

        ui.horizontal(|ui| {
            ui.label(RichText::new(t!("xsheet-title")).strong());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let mut length = sheet.length() as usize;
                ui.label(dim(format_duration(length, fps)));
                let response = ui
                    .add_sized(COUNT_SIZE, frame_count_value(&mut length, 0..=MAX_LENGTH))
                    .on_hover_text(t!("xsheet-length-hint"));
                if response.changed()
                    && let Err(e) = project.set_xsheet_length(shot, length as u32)
                {
                    errors.push(t!("error-save-xsheet", error = e.to_string()));
                }
                ui.label(dim(t!("xsheet-length")));
            });
        });
        ui.add_space(6.0);

        // The column titles, lined up with the cells under them.
        let (titles, _) = ui.allocate_exact_size(
            Vec2::new(ui.available_width() - theme::SCROLL_BAR_SPACE, ROW_HEIGHT),
            Sense::hover(),
        );
        let painter = ui.painter();
        let (number, _, cells) = cell_rects(titles);
        let font = FontId::proportional(CELL_FONT);
        let title = |rect: Rect, text: String, align: Align2| {
            let x = match align {
                Align2::RIGHT_CENTER => rect.right() - CELL_PADDING,
                _ => rect.left() + CELL_PADDING,
            };
            painter.text(
                egui::pos2(x, rect.center().y),
                align,
                text,
                font.clone(),
                theme::text_dim(),
            );
        };
        title(number, t!("xsheet-frame"), Align2::RIGHT_CENTER);
        for (column, rect) in cells {
            title(rect, column_title(column), Align2::LEFT_CENTER);
        }
        painter.hline(
            titles.x_range(),
            titles.bottom() - 0.5,
            Stroke::new(1.0, theme::border()),
        );

        // The row of what the viewer shows. The black frame playback ends
        // on is no row's (AT7).
        let current = match shown {
            Shown::Frame(i) | Shown::Live(i) => Some(i),
            Shown::Black(_) => None,
        };
        if current != self.xsheet_view.followed {
            self.xsheet_view.followed = current;
            self.xsheet_view.reveal = self.xsheet_view.reveal.or(current);
        }
        let editing_row = self.xsheet_view.editing.as_ref().map(|e| e.index);
        let count = row_count(&sheet, frames.len()).max(editing_row.map_or(0, |i| i + 1));

        let mut area = egui::ScrollArea::vertical()
            .id_salt("animation_xsheet_rows")
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible);
        // The view's height is known once the rows have been drawn, so a row
        // is scrolled to from then on.
        if self.xsheet_view.viewport > 0.0
            && let Some(row) = self.xsheet_view.reveal.take()
        {
            let view = &self.xsheet_view;
            area = area.vertical_scroll_offset(offset_to_show(row, view.offset, view.viewport));
        }
        theme::scroll_bars(ui);
        ui.spacing_mut().item_spacing.y = 0.0;
        let mut clicked_number = None;
        let mut clicked_cell = None;
        let output = area.show_rows(ui, ROW_HEIGHT, count, |ui, rows| {
            for index in rows {
                let (row, _) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), ROW_HEIGHT),
                    Sense::hover(),
                );
                let row_id = ui.scope_id().with(("xsheet_row", index));
                if let Some(click) = self.xsheet_row(
                    ui,
                    row,
                    row_id,
                    index,
                    &sheet,
                    &frames,
                    point,
                    fps,
                    current == Some(index),
                ) {
                    match click {
                        RowClick::Number => clicked_number = Some(index),
                        RowClick::Cell(column) => clicked_cell = Some((index, column)),
                    }
                }
                self.edit_cell(ui, project, shot, row, row_id, index, errors);
            }
        });
        self.xsheet_view.offset = output.state.clamped_offset().y;
        self.xsheet_view.viewport = output.inner_rect.height();
        if self.xsheet_view.reveal.is_some() {
            ui.ctx().request_repaint();
        }

        if let Some(index) = clicked_number {
            self.halt();
            if index == point {
                self.view = View::Live;
                self.follow = true;
            } else if index < frames.len() {
                self.view = View::Frame(index);
                self.follow = true;
            }
        }
        if let Some((index, column)) = clicked_cell {
            let text = sheet.cell(index, column).to_owned();
            self.xsheet_view.editing = Some(Editing {
                index,
                column,
                original: text.clone(),
                text,
                focus: true,
            });
        }
    }

    /// Draws a row of the X-sheet, and returns what on it was clicked.
    #[allow(clippy::too_many_arguments)]
    fn xsheet_row(
        &self,
        ui: &egui::Ui,
        row: Rect,
        row_id: egui::Id,
        index: usize,
        sheet: &XSheet,
        frames: &[u32],
        point: usize,
        fps: u32,
        current: bool,
    ) -> Option<RowClick> {
        let painter = ui.painter_at(row);
        let (number, exposure_cell, cells) = cell_rects(row);
        let live = index == point;
        let captured = index < frames.len();
        if current {
            painter.rect_filled(row, 0.0, theme::brick().gamma_multiply(0.35));
        }
        // A heavier line where each second starts at the frame rate.
        let second = fps > 0 && index > 0 && index.is_multiple_of(fps as usize);
        if second {
            painter.hline(
                row.x_range(),
                row.top() + 1.0,
                Stroke::new(2.0, theme::text_dim()),
            );
        }
        painter.hline(
            row.x_range(),
            row.bottom() - 0.5,
            Stroke::new(1.0, theme::border()),
        );
        let divider = Stroke::new(1.0, theme::border());
        for (_, rect) in &cells {
            painter.vline(rect.left() + 0.5, row.y_range(), divider);
        }

        // The frame number, and the live view row's mark (AT24).
        let mut clicked = None;
        let clickable = live || captured;
        let response = ui.interact(
            number,
            row_id.with("number"),
            if clickable {
                Sense::click()
            } else {
                Sense::hover()
            },
        );
        if live {
            let bar = Rect::from_min_size(number.min, Vec2::new(3.0, number.height()));
            painter.rect_filled(bar, 0.0, theme::brick());
        }
        let color = if live {
            theme::brick_hover()
        } else if captured || second || current {
            theme::text()
        } else {
            theme::text_dim()
        };
        painter.text(
            egui::pos2(number.right() - CELL_PADDING, number.center().y),
            Align2::RIGHT_CENTER,
            (index + 1).to_string(),
            FontId::proportional(CELL_FONT),
            color,
        );
        if clickable {
            let hint = if live {
                t!("xsheet-live-hint", frame = index + 1)
            } else {
                t!("xsheet-frame-hint", frame = index + 1)
            };
            let response = response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(hint);
            if response.clicked() {
                clicked = Some(RowClick::Number);
            }
        }

        // The exposure column: a mark for each frame and a line down its
        // holds, as a paper exposure sheet draws them (AT24).
        let center = exposure_cell.center();
        let mark = Rect::from_center_size(center, Vec2::splat(7.0));
        let line = Stroke::new(1.5, theme::text_dim());
        match exposure(frames, index) {
            Exposure::None => {}
            Exposure::Frame { held } => {
                painter.rect_filled(mark, 1.0, theme::text_dim());
                if held {
                    painter.vline(center.x, mark.bottom()..=row.bottom(), line);
                }
            }
            Exposure::Hold { more } => {
                let end = if more { row.bottom() } else { center.y };
                painter.vline(center.x, row.top()..=end, line);
                if !more {
                    painter.hline(center.x - 3.0..=center.x + 3.0, end, line);
                }
            }
        }
        if live && !captured {
            painter.rect_stroke(
                mark,
                1.0,
                Stroke::new(1.5, theme::brick()),
                egui::StrokeKind::Inside,
            );
        }

        // The cells, cut short where they are too long and shown whole on
        // hover (AT25).
        let editing = self.xsheet_view.editing.as_ref();
        for (column, rect) in cells {
            if editing.is_some_and(|e| e.index == index && e.column == column) {
                continue;
            }
            let response = ui.interact(rect, row_id.with(column_id(column)), Sense::click());
            let text = sheet.cell(index, column);
            if !text.is_empty() {
                let mut job = LayoutJob::simple_singleline(
                    text.to_owned(),
                    FontId::proportional(CELL_FONT),
                    theme::text(),
                );
                job.wrap = TextWrapping::truncate_at_width(rect.width() - 2.0 * CELL_PADDING);
                let galley = painter.layout_job(job);
                let elided = galley.elided;
                let top = rect.center().y - galley.size().y / 2.0;
                painter.galley(
                    egui::pos2(rect.left() + CELL_PADDING, top),
                    galley,
                    theme::text(),
                );
                if elided {
                    response.clone().on_hover_text(text);
                }
            }
            if response.hovered() {
                painter.rect_stroke(
                    rect.shrink(0.5),
                    0.0,
                    Stroke::new(1.0, theme::text_dim()),
                    egui::StrokeKind::Inside,
                );
            }
            if response.clicked() {
                clicked = Some(RowClick::Cell(column));
            }
        }
        clicked
    }

    /// The text field of the cell being edited, if it is on this row. The
    /// text is saved as it is typed; Enter edits the cell below, Tab and
    /// Shift+Tab the cell beside it, and Escape puts back what the cell
    /// held (AT25).
    #[allow(clippy::too_many_arguments)]
    fn edit_cell(
        &mut self,
        ui: &mut egui::Ui,
        project: &mut Project,
        shot: ShotId,
        row: Rect,
        row_id: egui::Id,
        index: usize,
        errors: &mut Vec<String>,
    ) {
        let Some(editing) = self.xsheet_view.editing.as_mut() else {
            return;
        };
        if editing.index != index {
            return;
        }
        let (_, _, cells) = cell_rects(row);
        let Some(&(column, rect)) = cells.iter().find(|(c, _)| *c == editing.column) else {
            return;
        };
        let id = row_id.with(("edit", column_id(column)));
        let just_focused = editing.focus;
        // The keys that move between cells, taken before the text field
        // sees them, once it has been shown. egui lets go of the focus as
        // Escape is pressed, so Escape is read whatever has the focus.
        let (enter, escape, tab, back_tab) = if !just_focused {
            ui.input_mut(|i| {
                // Shift+Tab first, as Tab alone matches it too.
                let back_tab = i.consume_key(Modifiers::SHIFT, Key::Tab);
                (
                    i.consume_key(Modifiers::NONE, Key::Enter),
                    i.consume_key(Modifiers::NONE, Key::Escape),
                    i.consume_key(Modifiers::NONE, Key::Tab),
                    back_tab,
                )
            })
        } else {
            (false, false, false, false)
        };
        let painter = ui.painter_at(row);
        painter.rect_filled(rect, 0.0, theme::surface());
        painter.rect_stroke(
            rect.shrink(0.5),
            0.0,
            Stroke::new(1.0, theme::brick()),
            egui::StrokeKind::Inside,
        );
        let field = egui::TextEdit::singleline(&mut editing.text)
            .id(id)
            .font(FontId::proportional(CELL_FONT))
            .frame(egui::Frame::NONE)
            .margin(Vec2::new(CELL_PADDING, 0.0))
            .align(Align2::LEFT_CENTER)
            .lock_focus(true)
            .desired_width(rect.width());
        let response = ui.put(rect, field);
        if just_focused {
            response.request_focus();
            editing.focus = false;
        }
        let save = |project: &mut Project, text: &str, errors: &mut Vec<String>| {
            if let Err(e) = project.set_xsheet_cell(shot, index, column, text) {
                errors.push(t!("error-save-xsheet", error = e.to_string()));
            }
        };
        if response.changed() {
            save(project, &editing.text, errors);
        }
        let next = if escape {
            save(project, &editing.original, errors);
            ui.memory_mut(|m| m.surrender_focus(id));
            None
        } else if enter {
            Some((index + 1, column))
        } else if tab || back_tab {
            Some((index, column.beside(back_tab).unwrap_or(column)))
        } else if !just_focused && !response.has_focus() {
            // Clicked elsewhere: the text is already saved.
            None
        } else {
            return;
        };
        self.xsheet_view.editing = next.map(|(index, column)| {
            let text = project
                .shot(shot)
                .map(|s| s.xsheet().cell(index, column).to_owned())
                .unwrap_or_default();
            Editing {
                index,
                column,
                original: text.clone(),
                text,
                focus: true,
            }
        });
        if let Some((index, _)) = next {
            self.xsheet_view.reveal = Some(index);
        }
    }

    /// Lets go of the cell being edited, for example when another take
    /// becomes active. Its text is already saved.
    pub(super) fn reset_xsheet(&mut self) {
        self.xsheet_view = XSheetView::default();
    }

    /// Whether a cell of the X-sheet is being edited, so the tab's
    /// shortcuts are off (AT25, K1).
    pub(super) fn editing_xsheet(&self) -> bool {
        self.xsheet_view.editing.is_some()
    }

    /// Stops editing a cell, keeping what is typed in it.
    pub(super) fn stop_editing_xsheet(&mut self) {
        self.xsheet_view.editing = None;
    }
}

/// What was clicked on a row of the X-sheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RowClick {
    Number,
    Cell(Column),
}

fn column_id(column: Column) -> &'static str {
    match column {
        Column::Action => "action",
        Column::Dialogue => "dialogue",
        Column::Camera => "camera",
    }
}

#[cfg(test)]
mod tests {
    use crate::project::FrameRate;

    use super::*;

    /// Runs the X-sheet for one UI frame with `events`.
    fn frame(
        ctx: &egui::Context,
        tab: &mut AnimationTab,
        project: &mut Project,
        take: TakeId,
        events: Vec<egui::Event>,
    ) {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(400.0, 600.0),
            )),
            events,
            ..Default::default()
        };
        let mut errors = Vec::new();
        let mut output = ctx.run_ui(input, |ui| {
            tab.xsheet(ui, project, take, Shown::Live(0), &mut errors);
        });
        output.textures_delta.clear();
        assert!(errors.is_empty(), "{errors:?}");
    }

    fn key(key: Key, modifiers: Modifiers) -> Vec<egui::Event> {
        vec![egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }]
    }

    #[test]
    fn cells_save_as_typed_and_keys_move_between_them() {
        let dir = tempfile::tempdir().unwrap();
        let mut project =
            Project::create(&dir.path().join("Film"), "Film", FrameRate::default()).unwrap();
        let scene = project.add_scene("Scene").unwrap();
        let shot = project.add_shot(scene, "Shot").unwrap();
        let take = project.add_take(shot).unwrap();
        let ctx = egui::Context::default();
        let mut tab = AnimationTab::default();
        let cell = |project: &Project, index, column| {
            project
                .shot(shot)
                .unwrap()
                .xsheet()
                .cell(index, column)
                .to_owned()
        };
        let editing = |tab: &AnimationTab| {
            tab.xsheet_view
                .editing
                .as_ref()
                .map(|e| (e.index, e.column))
        };

        tab.xsheet_view.editing = Some(Editing {
            index: 0,
            column: Column::Action,
            text: String::new(),
            original: String::new(),
            focus: true,
        });
        frame(&ctx, &mut tab, &mut project, take, Vec::new());
        assert!(ctx.text_edit_focused());
        let text = vec![egui::Event::Text("lift".into())];
        frame(&ctx, &mut tab, &mut project, take, text);
        // Saved as it is typed.
        assert_eq!(cell(&project, 0, Column::Action), "lift");

        // Enter edits the cell below.
        frame(
            &ctx,
            &mut tab,
            &mut project,
            take,
            key(Key::Enter, Modifiers::NONE),
        );
        assert_eq!(editing(&tab), Some((1, Column::Action)));
        frame(&ctx, &mut tab, &mut project, take, Vec::new());
        assert!(ctx.text_edit_focused());

        // Tab edits the cell beside it, and Shift+Tab goes back.
        frame(
            &ctx,
            &mut tab,
            &mut project,
            take,
            key(Key::Tab, Modifiers::NONE),
        );
        assert_eq!(editing(&tab), Some((1, Column::Dialogue)));
        frame(&ctx, &mut tab, &mut project, take, Vec::new());
        let text = vec![egui::Event::Text("OO".into())];
        frame(&ctx, &mut tab, &mut project, take, text);
        frame(
            &ctx,
            &mut tab,
            &mut project,
            take,
            key(Key::Tab, Modifiers::SHIFT),
        );
        assert_eq!(editing(&tab), Some((1, Column::Action)));
        assert_eq!(cell(&project, 1, Column::Dialogue), "OO");
        frame(&ctx, &mut tab, &mut project, take, Vec::new());

        // Escape puts back what the cell held and stops editing.
        let text = vec![egui::Event::Text("oops".into())];
        frame(&ctx, &mut tab, &mut project, take, text);
        assert_eq!(cell(&project, 1, Column::Action), "oops");
        frame(
            &ctx,
            &mut tab,
            &mut project,
            take,
            key(Key::Escape, Modifiers::NONE),
        );
        assert_eq!(cell(&project, 1, Column::Action), "");
        assert_eq!(editing(&tab), None);
        frame(&ctx, &mut tab, &mut project, take, Vec::new());
        assert!(!ctx.text_edit_focused());
        assert_eq!(cell(&project, 0, Column::Action), "lift");
    }

    #[test]
    fn holds_run_down_from_their_frame() {
        let frames = [1, 2, 2, 2, 3, 4, 4];
        assert_eq!(exposure(&frames, 0), Exposure::Frame { held: false });
        assert_eq!(exposure(&frames, 1), Exposure::Frame { held: true });
        assert_eq!(exposure(&frames, 2), Exposure::Hold { more: true });
        assert_eq!(exposure(&frames, 3), Exposure::Hold { more: false });
        assert_eq!(exposure(&frames, 4), Exposure::Frame { held: false });
        assert_eq!(exposure(&frames, 6), Exposure::Hold { more: false });
        assert_eq!(exposure(&frames, 7), Exposure::None);
    }

    #[test]
    fn rows_reach_the_longest_of_plan_take_and_writing() {
        let mut sheet = XSheet::default();
        // The take's frames and the live view row after them.
        assert_eq!(row_count(&sheet, 0), 1);
        assert_eq!(row_count(&sheet, 10), 11);
        sheet.set_length(48);
        assert_eq!(row_count(&sheet, 10), 48);
        assert_eq!(row_count(&sheet, 60), 61);
        sheet.set_cell(99, Column::Action, "bow");
        assert_eq!(row_count(&sheet, 60), 100);
    }

    #[test]
    fn scrolling_keeps_a_row_in_sight_moving_as_little_as_needed() {
        let viewport = ROW_HEIGHT * 10.0;
        // Already in sight.
        assert_eq!(offset_to_show(3, 0.0, viewport), 0.0);
        // Below: it becomes the last row in sight.
        assert_eq!(offset_to_show(12, 0.0, viewport), ROW_HEIGHT * 3.0);
        // Above: it becomes the first.
        assert_eq!(
            offset_to_show(2, ROW_HEIGHT * 5.0, viewport),
            ROW_HEIGHT * 2.0
        );
    }

    #[test]
    fn columns_fill_the_row_without_overlapping() {
        let row = Rect::from_min_size(egui::pos2(10.0, 0.0), Vec2::new(360.0, ROW_HEIGHT));
        let (number, exposure, cells) = cell_rects(row);
        assert_eq!(number.left(), row.left());
        assert_eq!(exposure.left(), number.right());
        let mut left = exposure.right();
        for (_, rect) in cells {
            assert_eq!(rect.left(), left);
            assert!(rect.width() > 0.0);
            left = rect.right();
        }
        assert_eq!(left, row.right());
    }
}
