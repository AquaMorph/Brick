//! The X-sheet beside the viewer: the shot's plan frame by frame, with the
//! active take's frames against it (AT23-AT27), its selection, clipboard,
//! duration lines, columns, and tags (AT40-AT43), and its changes undone
//! with the frame edits (AT44).

use std::ops::Range;

use eframe::egui::{
    self, Align, Align2, Color32, FontId, Layout, Pos2, Rect, RichText, Sense, Stroke, Vec2,
    text::{LayoutJob, TextWrapping},
};

use crate::controls::ToolButton;
use crate::direct::{dim, format_duration};
use crate::keymap::Clip;
use crate::mouths;
use crate::theme;
use brick_project::{
    Block, COLUMN_WIDTHS, Character, Column, ColumnId, Mouth, Project, ShotId, Tag, TakeId, Titles,
    XSheet,
};

use super::edit::Edit;
use super::transport::{COUNT_SIZE, frame_count_value};
use super::{AnimationTab, Shown, View};

mod columns;
mod field;
mod rows;
mod selection;

use columns::*;
use field::{Field, Left};
use rows::*;
use selection::*;

/// The widths the X-sheet panel can be dragged to, its margins included,
/// the narrowest being its default (AT26).
pub const XSHEET_WIDTHS: std::ops::RangeInclusive<u16> = 400..=720;

const ROW_HEIGHT: f32 = 22.0;

/// Width of the frame numbers at the left of the X-sheet.
const NUMBER_WIDTH: f32 = 40.0;

/// Width of the tag column beside the frame numbers (AT43).
const TAG_WIDTH: f32 = 16.0;

/// Width of the exposure column beside the tags (AT24).
const EXPOSURE_WIDTH: f32 = 16.0;

/// Width of a character's mouth column beside the exposures, there while they
/// have mouths marked (AU18), and where many leave room for their drawings
/// only.
const MOUTH_WIDTH: f32 = 48.0;
const NARROW_MOUTH_WIDTH: f32 = 28.0;

/// How wide the mouth columns of `count` characters are together, in an
/// X-sheet `total` wide: never so wide that the columns written in are left
/// less than half.
fn mouths_width(count: usize, total: f32) -> f32 {
    let each = if count > 2 {
        NARROW_MOUTH_WIDTH
    } else {
        MOUTH_WIDTH
    };
    (count as f32 * each).min(total.max(0.0) / 2.0)
}

/// Width of the Audio column, narrow as on a paper exposure sheet.
const AUDIO_WIDTH: f32 = 72.0;

const CAMERA_WIDTH: f32 = 96.0;

/// Width of a column of the shot's own (AT42).
const OWN_WIDTH: f32 = 88.0;

/// The narrowest the Action column, which takes the width the others leave,
/// is made before the others share the width with it (AT42).
const ACTION_MIN: f32 = 96.0;

/// Size of the text in the X-sheet's cells.
const CELL_FONT: f32 = 12.0;

/// Space between a cell's edge and its text.
const CELL_PADDING: f32 = 4.0;

/// How far a duration line is from its cell's left edge (AT41).
const LINE_INSET: f32 = CELL_PADDING + 3.0;

/// The longest planned length offered, in frames.
const MAX_LENGTH: usize = 99_999;

/// What the tab keeps about its X-sheet between frames.
#[derive(Debug, Default)]
pub(super) struct XSheetView {
    editing: Option<Editing>,
    title: Option<TitleEditing>,
    /// The row last scrolled into sight (AT24).
    followed: Option<usize>,
    /// A row to scroll into sight.
    reveal: Option<usize>,
    /// How far the rows are scrolled and how tall their view is, as last
    /// drawn.
    offset: f32,
    viewport: f32,
    selection: Option<Selection>,
    /// The row and column a Shift-click selects from (AT40).
    anchor: Option<(usize, usize)>,
    drag: Option<Drag>,
    /// Where the top of the first row is, and the left and right of each
    /// column, as last drawn, to find the cell under the pointer.
    origin: f32,
    column_x: Vec<egui::Rangef>,
    drawn_columns: Vec<ColumnId>,
    /// The planned length is being dragged or typed.
    length_active: bool,
    /// The widths the columns are drawn at this frame, `None` for a
    /// default, with a resize under way shown (AT42).
    widths: Vec<Option<f32>>,
    /// The width of the mouth columns together, none while no mouth is
    /// marked (AU18).
    mouth_width: f32,
    resize: Option<Resize>,
    /// Where the column titles were last drawn.
    title_strip: Option<Rect>,
    /// A column whose removal waits for the user to confirm it (AT42).
    removing: Option<ColumnId>,
}

impl XSheetView {
    /// The parts of a row that spans `row`, or of the titles above the rows.
    fn row_rects(&self, row: Rect, columns: &[ColumnId]) -> RowRects {
        cell_rects(row, self.mouth_width, columns, &self.widths)
    }

    /// The row and column under `pos`, the row as far as `rows`.
    fn cell_at(&self, pos: Pos2, rows: usize) -> (usize, usize) {
        let row = ((pos.y - self.origin) / ROW_HEIGHT).floor().max(0.0) as usize;
        let column = self
            .column_x
            .iter()
            .position(|x| pos.x < x.max)
            .unwrap_or(self.column_x.len().saturating_sub(1));
        (row.min(rows), column)
    }
}

/// How many rows the X-sheet shows: up to its planned length, the take's
/// frames and the live view row after them, or its last row written in or
/// reached by a duration line, whichever is longest (AT23, AT41).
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

/// The program's own title of a built-in column, used where neither the
/// shot nor Settings gives it one (AT27, F29).
pub fn column_title(column: Column) -> String {
    match column {
        Column::Action => t!("xsheet-action"),
        Column::Audio => t!("xsheet-audio"),
        Column::Camera => t!("xsheet-camera"),
    }
}

/// Paints `tag` as its colored letter on a chip centered in `area`, on the
/// X-sheet and the timeline alike (AT43).
pub(super) fn paint_tag(painter: &egui::Painter, area: Rect, tag: Tag) {
    let chip = Rect::from_center_size(area.center(), Vec2::new(13.0, 14.0));
    painter.rect_filled(chip, 3.0, tag_color(tag));
    painter.text(
        chip.center(),
        Align2::CENTER_CENTER,
        tag_letter(tag),
        FontId::proportional(10.0),
        Color32::from_gray(24),
    );
}

/// The first row two X-sheets differ on, to show where a change undone or
/// redone happened (AT44).
fn first_difference(a: &XSheet, b: &XSheet) -> Option<usize> {
    let mut columns = a.columns();
    for column in b.columns() {
        if !columns.contains(&column) {
            columns.push(column);
        }
    }
    (0..a.written().max(b.written())).find(|&i| {
        a.tag(i) != b.tag(i)
            || columns
                .iter()
                .any(|&c| a.cell(i, c) != b.cell(i, c) || a.lasts(i, c) != b.lasts(i, c))
    })
}

impl AnimationTab {
    /// The X-sheet: its planned length, its column titles, and a row for
    /// every frame (AT23-AT25, AT27, AT40-AT43).
    pub(super) fn xsheet(
        &mut self,
        ui: &mut egui::Ui,
        project: &mut Project,
        take: TakeId,
        shown: Shown,
        errors: &mut Vec<String>,
    ) {
        let shot = take.shot_id();
        let Some((saved, audio)) = project
            .shot(shot)
            .map(|s| (s.xsheet().clone(), s.audio().clone()))
        else {
            return;
        };
        let speakers: Vec<Character> = (audio.characters.iter())
            .filter(|c| !c.mouths.is_empty())
            .cloned()
            .collect();
        self.xsheet_view.mouth_width = mouths_width(speakers.len(), ui.available_width());
        let frames = project
            .take(take)
            .map_or_else(Vec::new, |t| t.frames().to_vec());
        let fps = project.frame_rate().fps();
        let point = self.capture_point(frames.len());
        let columns = saved.columns();

        self.xsheet_view.widths = match &self.xsheet_view.resize {
            Some(resize) if resize.widths.len() == columns.len() => {
                resize.widths.iter().copied().map(Some).collect()
            }
            _ => columns
                .iter()
                .map(|&c| saved.width(c).map(|w| w as f32))
                .collect(),
        };

        self.xsheet_header(ui, project, shot, &saved, fps, errors);
        ui.add_space(6.0);
        self.xsheet_titles(ui, project, shot, &saved, &columns, &speakers, errors);

        // What a drag makes of the X-sheet, shown while it is dragged.
        let copy = ui.input(|i| i.modifiers.alt);
        let preview = self.drag_preview(&saved, columns.len(), copy);
        let sheet = preview.as_ref().unwrap_or(&saved);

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
        let selected_rows = self.xsheet_view.selection.map_or(0, |s| s.rows().end);
        let count = row_count(sheet, frames.len())
            .max(editing_row.map_or(0, |i| i + 1))
            .max(selected_rows)
            .max(audio.last_mouth());

        let mut area = egui::ScrollArea::vertical()
            .id_salt("animation_xsheet_rows")
            .auto_shrink([false, false])
            .scroll_source(egui::scroll_area::ScrollSource {
                drag: egui::scroll_area::DragScroll::Never,
                ..Default::default()
            })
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
        let mut events = Vec::new();
        let output = area.show_rows(ui, ROW_HEIGHT, count, |ui, rows| {
            let first = rows.start;
            for index in rows {
                let (row, _) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), ROW_HEIGHT),
                    Sense::hover(),
                );
                if index == first {
                    self.xsheet_view.origin = row.top() - index as f32 * ROW_HEIGHT;
                    let cells = self.xsheet_view.row_rects(row, &columns).cells;
                    self.xsheet_view.column_x = cells.iter().map(|(_, r)| r.x_range()).collect();
                    self.xsheet_view.drawn_columns.clone_from(&columns);
                }
                let row_id = ui.scope_id().with(("xsheet_row", index));
                self.xsheet_row(
                    ui,
                    row,
                    row_id,
                    index,
                    sheet,
                    &columns,
                    &frames,
                    &speakers,
                    point,
                    fps,
                    current == Some(index),
                    &mut events,
                );
                self.edit_cell(ui, project, shot, row, row_id, index, &columns, errors);
            }
        });
        self.xsheet_view.offset = output.state.clamped_offset().y;
        self.xsheet_view.viewport = output.inner_rect.height();
        // A cell scrolled out of sight has no text field to type in or click
        // away from, so scrolling it there stops editing it (AT25).
        let view = &self.xsheet_view;
        let hidden = |index: usize| {
            let top = index as f32 * ROW_HEIGHT - view.offset;
            top + ROW_HEIGHT <= 0.0 || top >= view.viewport
        };
        if (view.editing.as_ref()).is_some_and(|e| !e.field.focus && hidden(e.index)) {
            self.stop_editing_cell(ui.ctx());
        }
        self.selection_outline(ui, output.inner_rect, columns.len());
        if self.xsheet_view.reveal.is_some() {
            ui.ctx().request_repaint();
        }

        for (index, event) in events {
            self.row_event(
                ui.ctx(),
                project,
                shot,
                &saved,
                &columns,
                frames.len(),
                point,
                index,
                event,
                errors,
            );
        }
        self.xsheet_drag(ui.ctx(), project, shot, count, preview, errors);
        self.xsheet_clipboard(ui.ctx(), project, shot, errors);
        if self.xsheet_idle() {
            self.commit_xsheet(project, shot);
        }
    }

    /// The X-sheet's title, Add Column (AT42), and the planned length.
    fn xsheet_header(
        &mut self,
        ui: &mut egui::Ui,
        project: &mut Project,
        shot: ShotId,
        sheet: &XSheet,
        fps: u32,
        errors: &mut Vec<String>,
    ) {
        let mut add = None;
        let mut length_changed = None;
        ui.horizontal(|ui| {
            ui.label(RichText::new(t!("xsheet-title")).strong());
            ui.add_space(6.0);
            let button = ui
                .add(ToolButton::text(t!("xsheet-add-column")))
                .on_hover_text(t!("xsheet-add-column-hint"));
            if sheet.removed().is_empty() {
                if button.clicked() {
                    add = Some(None);
                }
            } else {
                egui::Popup::menu(&button).show(|ui| {
                    if ui.button(t!("xsheet-new-column")).clicked() {
                        add = Some(None);
                    }
                    ui.separator();
                    for &column in sheet.removed() {
                        let name = default_title(column.into(), &self.xsheet_titles);
                        if ui.button(name).clicked() {
                            add = Some(Some(column));
                        }
                    }
                });
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let mut length = sheet.length() as usize;
                ui.label(dim(format_duration(length, fps)));
                let response = ui
                    .add_sized(COUNT_SIZE, frame_count_value(&mut length, 0..=MAX_LENGTH))
                    .on_hover_text(t!("xsheet-length-hint"));
                self.xsheet_view.length_active = response.dragged() || response.has_focus();
                if response.changed() {
                    length_changed = Some(length as u32);
                }
                ui.label(dim(t!("xsheet-length")));
            });
        });
        if let Some(length) = length_changed {
            self.change_xsheet(project, shot, errors, |s| s.set_length(length));
        }
        match add {
            Some(Some(column)) => {
                self.change_xsheet(project, shot, errors, |s| s.restore_column(column));
                self.commit_xsheet(project, shot);
            }
            Some(None) => {
                let mut added = None;
                self.change_xsheet(project, shot, errors, |s| added = Some(s.add_column()));
                // Named straight away, as one change with adding it.
                if let Some(column) = added
                    && let Some(sheet) = project.shot(shot).map(brick_project::Shot::xsheet)
                {
                    self.stop_editing_cell(ui.ctx());
                    self.xsheet_view.title = Some(title_editing(sheet, column));
                }
            }
            None => {}
        }
    }

    /// Shows what the row at `index`, whose number was clicked, stands for:
    /// live view on the capture point's row, or the frame on it. A row past
    /// the take's frames leaves the viewer as it is (AT24). On another tab
    /// it is the frame its playhead goes to (AT48).
    fn show_row(&mut self, index: usize, point: usize, len: usize) {
        // On another tab, its playhead goes to the row (AT48).
        if self.beside.drawing {
            self.beside.picked = Some(index);
            return;
        }
        self.halt();
        if index == point {
            self.view = View::Live;
            self.follow = true;
        } else if index < len {
            self.view = View::Frame(index);
            self.follow = true;
        }
    }

    /// Whether the X-sheet's dialog is open, which takes the keyboard from
    /// the tab.
    pub(super) fn xsheet_dialog_open(&self) -> bool {
        self.xsheet_view.removing.is_some()
    }

    /// The place from the left of `column` as last drawn.
    fn xsheet_columns_place(&self, column: ColumnId) -> Option<usize> {
        self.xsheet_view
            .drawn_columns
            .iter()
            .position(|&c| c == column)
    }

    /// Changes the shot's X-sheet, remembering how it was before the change
    /// under way so it can be undone as one (AT44).
    fn change_xsheet(
        &mut self,
        project: &mut Project,
        shot: ShotId,
        errors: &mut Vec<String>,
        change: impl FnOnce(&mut XSheet),
    ) {
        let Some(before) = project.shot(shot).map(|s| s.xsheet().clone()) else {
            return;
        };
        let mut after = before.clone();
        change(&mut after);
        if after == before {
            return;
        }
        self.xsheet_before.get_or_insert(before);
        if let Err(e) = project.set_xsheet(shot, after) {
            errors.push(t!("error-save-xsheet", error = e.to_string()));
        }
    }

    /// Ends the change under way to the X-sheet, as one change to undo
    /// (AT44).
    pub(super) fn commit_xsheet(&mut self, project: &Project, shot: ShotId) {
        let Some(before) = self.xsheet_before.take() else {
            return;
        };
        let Some(after) = project.shot(shot).map(|s| s.xsheet().clone()) else {
            return;
        };
        if after != before {
            self.history.push(Edit::XSheet {
                before: Box::new(before),
                after: Box::new(after),
            });
        }
    }

    /// Whether nothing on the X-sheet is under way: no cell or title being
    /// edited, no drag, and the planned length let go (AT44).
    pub(super) fn xsheet_idle(&self) -> bool {
        let view = &self.xsheet_view;
        view.editing.is_none()
            && view.title.is_none()
            && view.drag.is_none()
            && view.resize.is_none()
            && !view.length_active
    }

    /// Shows the X-sheet as an undo or redo left it, where it changed
    /// (AT44).
    pub(super) fn xsheet_changed(&mut self, from: &XSheet, to: &XSheet) {
        let view = &mut self.xsheet_view;
        view.editing = None;
        view.title = None;
        view.drag = None;
        view.selection = None;
        if let Some(index) = first_difference(from, to) {
            view.reveal = Some(index);
        }
    }

    /// Lets go of the cell being edited, keeping what is typed in it, and
    /// of the keyboard focus its text field had.
    fn stop_editing_cell(&mut self, ctx: &egui::Context) {
        let view = &mut self.xsheet_view;
        if view.editing.take().is_some() || view.title.take().is_some() {
            ctx.memory_mut(eframe::egui::Memory::stop_text_input);
        }
    }

    /// Lets go of the cell being edited, for example when another take
    /// becomes active. Its text is already saved.
    pub(super) fn reset_xsheet(&mut self) {
        self.xsheet_view = XSheetView::default();
    }

    /// Whether a cell or column title of the X-sheet is being edited, so
    /// the tab's shortcuts are off (AT25, AT27, K1).
    pub fn editing_xsheet(&self) -> bool {
        self.xsheet_view.editing.is_some() || self.xsheet_view.title.is_some()
    }

    /// Stops editing a cell or column title, keeping what is typed in it.
    pub(super) fn stop_editing_xsheet(&mut self) {
        self.xsheet_view.editing = None;
        self.xsheet_view.title = None;
    }

    /// Whether rows or cells of the X-sheet are selected (AT40).
    pub(super) fn xsheet_selected(&self) -> bool {
        self.xsheet_view.selection.is_some()
    }

    /// Lets go of the X-sheet's selection and any drag of it (AT40).
    pub(super) fn deselect_xsheet(&mut self) {
        self.xsheet_view.selection = None;
        self.xsheet_view.drag = None;
    }

    /// Clears the selected cells, as Delete does while there is a
    /// selection (AT40).
    pub(super) fn clear_xsheet_selection(
        &mut self,
        ctx: &egui::Context,
        project: &mut Project,
        take: TakeId,
        errors: &mut Vec<String>,
    ) {
        self.selection_choice(ctx, project, take.shot_id(), Choice::Clear, errors);
    }
}

/// Draws `text` on one line in `cell`, cut off with an ellipsis where it
/// would come within `room` of the right edge. Returns whether it was.
fn cell_text(painter: &egui::Painter, cell: Rect, text: &str, room: f32, color: Color32) -> bool {
    let font = FontId::proportional(CELL_FONT);
    let mut job = LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = TextWrapping::truncate_at_width(cell.width() - CELL_PADDING - room);
    let galley = painter.layout_job(job);
    let elided = galley.elided;
    let top = cell.center().y - galley.size().y / 2.0;
    painter.galley(egui::pos2(cell.left() + CELL_PADDING, top), galley, color);
    elided
}

#[cfg(test)]
mod tests;
