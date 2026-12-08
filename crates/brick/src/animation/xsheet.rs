//! The X-sheet beside the viewer: the shot's plan frame by frame, with the
//! active take's frames against it (AT23-AT27), its selection, clipboard,
//! duration lines, columns, and tags (AT40-AT43), and its changes undone
//! with the frame edits (AT44).

use std::ops::Range;

use eframe::egui::{
    self, Align, Align2, Color32, FontId, Key, Layout, Modifiers, Pos2, Rect, RichText, Sense,
    Stroke, Vec2,
    text::{LayoutJob, TextWrapping},
};

use crate::controls::ToolButton;
use crate::direct::{dim, format_duration};
use crate::project::{
    Block, COLUMN_WIDTHS, Column, ColumnId, Project, ShotId, Tag, TakeId, Titles, XSheet,
};
use crate::theme;

use super::edit::Edit;
use super::transport::{COUNT_SIZE, frame_count_value};
use super::{AnimationTab, PANEL_MARGIN, Shown, View};

/// The widths the X-sheet panel can be dragged to, its margins included,
/// the narrowest being its default (AT26).
pub const XSHEET_WIDTHS: std::ops::RangeInclusive<u16> = 400..=720;

/// Height of a row of the X-sheet.
const ROW_HEIGHT: f32 = 22.0;

/// Width of the frame numbers at the left of the X-sheet.
const NUMBER_WIDTH: f32 = 40.0;

/// Width of the tag column beside the frame numbers (AT43).
const TAG_WIDTH: f32 = 16.0;

/// Width of the exposure column beside the tags (AT24).
const EXPOSURE_WIDTH: f32 = 16.0;

/// Width of the Audio column, narrow as on a paper exposure sheet.
const AUDIO_WIDTH: f32 = 72.0;

/// Width of the Camera column.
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

/// A cell being edited (AT25).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Editing {
    /// Row, by timeline position.
    index: usize,
    column: ColumnId,
    /// The text as typed.
    text: String,
    /// What the cell held before, put back by Escape.
    original: String,
    /// The text field still has to take the keyboard focus.
    focus: bool,
}

/// A column title being edited (AT27).
#[derive(Debug, Clone, PartialEq, Eq)]
struct TitleEditing {
    column: ColumnId,
    /// The shot's own title as typed, empty for the default.
    text: String,
    /// The shot's own title before, put back by Escape.
    original: String,
    /// The text field still has to take the keyboard focus.
    focus: bool,
}

/// Rows or a block of cells selected (AT40), from the row and column, by
/// its place from the left, where it was started to where it reaches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Selection {
    anchor: (usize, usize),
    end: (usize, usize),
    /// Whole rows, every column and the rows' tags with them.
    whole: bool,
}

impl Selection {
    fn cells(anchor: (usize, usize), end: (usize, usize)) -> Self {
        Self {
            anchor,
            end,
            whole: false,
        }
    }

    fn rows_from(first: usize, last: usize) -> Self {
        Self {
            anchor: (first, 0),
            end: (last, 0),
            whole: true,
        }
    }

    fn rows(&self) -> Range<usize> {
        self.anchor.0.min(self.end.0)..self.anchor.0.max(self.end.0) + 1
    }

    /// The columns, by place from the left, of `count` columns.
    fn columns(&self, count: usize) -> Range<usize> {
        if self.whole {
            return 0..count;
        }
        let first = self.anchor.1.min(self.end.1).min(count);
        let last = (self.anchor.1.max(self.end.1) + 1).min(count);
        first..last
    }

    /// Whether it covers the row at `index` in the column at `column`, or
    /// with `None`, the row's frame number.
    fn contains(&self, index: usize, column: Option<usize>, count: usize) -> bool {
        self.rows().contains(&index)
            && column.map_or(self.whole, |c| self.columns(count).contains(&c))
    }
}

/// A drag on the X-sheet, carried out when it is let go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Drag {
    /// Selecting rows or cells (AT40).
    Select,
    /// Moving the selection, picked up at `grab` and over `to`, each a row
    /// and a column by place (AT40).
    Move {
        grab: (usize, usize),
        to: (usize, usize),
    },
    /// Drawing a cell's duration line (AT41).
    Lasts {
        index: usize,
        column: ColumnId,
        lasts: u32,
    },
}

/// A clipboard command, from Ctrl+C, Ctrl+X, and Ctrl+V (Cmd on macOS),
/// which the system sends as such rather than as keys (AT40).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Clip {
    Copy,
    Cut,
    Paste(String),
}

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
    resize: Option<Resize>,
    /// Where the column titles were last drawn.
    title_strip: Option<Rect>,
    /// A column whose removal waits for the user to confirm it (AT42).
    removing: Option<ColumnId>,
}

/// The edge between two columns being dragged (AT42).
#[derive(Debug, Clone, PartialEq)]
struct Resize {
    /// The column left of the edge, by its place.
    left: usize,
    /// Where the pointer was when the drag started.
    origin: f32,
    /// The columns' widths as drawn when it started.
    start: Vec<f32>,
    /// Their widths as dragged so far.
    widths: Vec<f32>,
}

impl Resize {
    /// The widths with the edge dragged `dx` across: the column left of it
    /// as much wider as the one right of it is narrower, neither narrower
    /// than a column can be (AT42).
    fn dragged(&self, dx: f32) -> Vec<f32> {
        let mut widths = self.start.clone();
        let (Some(&left), Some(&right)) =
            (self.start.get(self.left), self.start.get(self.left + 1))
        else {
            return widths;
        };
        let narrowest = *COLUMN_WIDTHS.start() as f32;
        let pair = left + right;
        let new_left = (left + dx).clamp(
            narrowest.min(pair / 2.0),
            (pair - narrowest).max(pair / 2.0),
        );
        widths[self.left] = new_left;
        widths[self.left + 1] = pair - new_left;
        widths
    }
}

impl XSheetView {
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

/// The width a column has until its edge is dragged, or `None` for the
/// Action column, which takes the width the others leave (AT42).
fn default_width(column: ColumnId) -> Option<f32> {
    match column {
        ColumnId::Builtin(Column::Action) => None,
        ColumnId::Builtin(Column::Audio) => Some(AUDIO_WIDTH),
        ColumnId::Builtin(Column::Camera) => Some(CAMERA_WIDTH),
        ColumnId::Own(_) => Some(OWN_WIDTH),
    }
}

/// How wide each of `columns` is across `total`, given the widths `stored`
/// for those whose edges were dragged. The Action column, until it is given
/// a width, takes what the others leave; where that is too little, or every
/// column has a width, they share the width in proportion (AT42).
fn column_widths(total: f32, columns: &[ColumnId], stored: &[Option<f32>]) -> Vec<f32> {
    let total = total.max(0.0);
    let preferred: Vec<Option<f32>> = columns
        .iter()
        .enumerate()
        .map(|(i, &c)| stored.get(i).copied().flatten().or(default_width(c)))
        .collect();
    let fixed: f32 = preferred.iter().flatten().sum();
    let (flexible, scale) = if preferred.iter().any(Option::is_none) {
        let width = (total - fixed).max(ACTION_MIN.min(total));
        let scale = if fixed > 0.0 {
            ((total - width) / fixed).clamp(0.0, 1.0)
        } else {
            1.0
        };
        (width, scale)
    } else if fixed > 0.0 {
        (0.0, total / fixed)
    } else {
        (0.0, 1.0)
    };
    preferred
        .iter()
        .map(|p| p.map_or(flexible, |w| w * scale))
        .collect()
}

/// The parts of a row that spans `row`: its frame number, its tag, its
/// exposure, and each of `columns`, `widths` wide where their edges were
/// dragged (AT24, AT42, AT43).
fn cell_rects(
    row: Rect,
    columns: &[ColumnId],
    widths: &[Option<f32>],
) -> (Rect, Rect, Rect, Vec<(ColumnId, Rect)>) {
    let number = Rect::from_min_size(row.min, Vec2::new(NUMBER_WIDTH, row.height()));
    let tag = Rect::from_min_size(
        egui::pos2(number.right(), row.top()),
        Vec2::new(TAG_WIDTH, row.height()),
    );
    let exposure = Rect::from_min_size(
        egui::pos2(tag.right(), row.top()),
        Vec2::new(EXPOSURE_WIDTH, row.height()),
    );
    let widths = column_widths(row.right() - exposure.right(), columns, widths);
    let mut left = exposure.right();
    let count = columns.len();
    let cells = columns
        .iter()
        .zip(widths)
        .enumerate()
        .map(|(i, (&column, width))| {
            // The last column reaches the row's end whatever rounding left.
            let right = if i + 1 == count {
                row.right()
            } else {
                left + width
            };
            let rect =
                Rect::from_min_max(egui::pos2(left, row.top()), egui::pos2(right, row.bottom()));
            left = right;
            (column, rect)
        })
        .collect();
    (number, tag, exposure, cells)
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

/// The title a column shows when the shot gives it none: the default picked
/// in Settings, or the program's own, or Untitled for a column of the
/// shot's own (AT27, AT42, F29).
fn default_title(column: ColumnId, defaults: &Titles) -> String {
    match column {
        ColumnId::Builtin(builtin) => match defaults.get(builtin) {
            "" => column_title(builtin),
            title => title.to_owned(),
        },
        ColumnId::Own(_) => t!("xsheet-untitled"),
    }
}

/// The title a column shows: the shot's own, or its default (AT27).
fn shown_title(column: ColumnId, sheet: &XSheet, defaults: &Titles) -> String {
    match sheet.title(column) {
        "" => default_title(column, defaults),
        title => title.to_owned(),
    }
}

/// The color a tag is shown in (AT43).
fn tag_color(tag: Tag) -> Color32 {
    match tag {
        Tag::Key => Color32::from_rgb(232, 176, 52),
        Tag::Breakdown => Color32::from_rgb(92, 160, 220),
        Tag::Inbetween => Color32::from_rgb(132, 184, 116),
    }
}

fn tag_letter(tag: Tag) -> String {
    match tag {
        Tag::Key => t!("xsheet-tag-key-letter"),
        Tag::Breakdown => t!("xsheet-tag-breakdown-letter"),
        Tag::Inbetween => t!("xsheet-tag-inbetween-letter"),
    }
}

fn tag_name(tag: Option<Tag>) -> String {
    match tag {
        Some(Tag::Key) => t!("xsheet-tag-key"),
        Some(Tag::Breakdown) => t!("xsheet-tag-breakdown"),
        Some(Tag::Inbetween) => t!("xsheet-tag-inbetween"),
        None => t!("xsheet-tag-none"),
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

/// Where the top left of `selection`, of `count` columns, lands when it is
/// picked up at `grab` and dragged to `to` (AT40). Whole rows stay in the
/// first column, and cells never go past the last.
fn move_target(
    selection: Selection,
    grab: (usize, usize),
    to: (usize, usize),
    count: usize,
) -> (usize, usize) {
    let rows = selection.rows();
    let columns = selection.columns(count);
    let row = (rows.start + to.0).saturating_sub(grab.0);
    let column = if selection.whole {
        0
    } else {
        (columns.start + to.1)
            .saturating_sub(grab.1)
            .min(count.saturating_sub(columns.len()))
    };
    (row, column)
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

/// What was done on a row of the X-sheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RowEvent {
    /// The frame number clicked.
    Number {
        shift: bool,
    },
    /// A cell clicked, by its column's place from the left.
    Cell {
        column: usize,
        shift: bool,
    },
    /// The tag column clicked (AT43).
    Tag,
    /// A drag started on the frame number (`None`) or a cell.
    Drag {
        column: Option<usize>,
    },
    /// A drag started on a cell's duration handle (AT41).
    Lasts {
        column: ColumnId,
    },
    /// A cell's duration handle double clicked (AT41).
    ClearLasts {
        column: ColumnId,
    },
    /// The frame number (`None`) or a cell right-clicked, opening the
    /// selection's menu.
    Menu {
        column: Option<usize>,
    },
    Choice(Choice),
}

/// What the selection's menu does (AT40, AT43).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Choice {
    Copy,
    Cut,
    Paste,
    Clear,
    Tag(Option<Tag>),
    InsertRows,
    DeleteRows,
}

/// The selection's menu, for a selection of `rows` rows (AT40).
fn selection_menu(ui: &mut egui::Ui, rows: usize, can_paste: bool, chosen: &mut Option<Choice>) {
    let mut item = |ui: &mut egui::Ui, text: String, enabled: bool, choice: Choice| {
        let response = ui.add_enabled(enabled, egui::Button::new(text));
        let response = if choice == Choice::Paste {
            response.on_hover_text(t!("xsheet-paste-hint"))
        } else {
            response
        };
        if response.clicked() {
            *chosen = Some(choice);
        }
    };
    item(ui, t!("xsheet-cut"), true, Choice::Cut);
    item(ui, t!("xsheet-copy"), true, Choice::Copy);
    item(ui, t!("xsheet-paste"), can_paste, Choice::Paste);
    item(ui, t!("xsheet-clear"), true, Choice::Clear);
    ui.separator();
    ui.menu_button(t!("xsheet-tag"), |ui| {
        for tag in Tag::ALL.into_iter().map(Some).chain([None]) {
            item(ui, tag_name(tag), true, Choice::Tag(tag));
        }
    });
    ui.separator();
    item(
        ui,
        t!("xsheet-insert-rows", count = rows),
        true,
        Choice::InsertRows,
    );
    item(
        ui,
        t!("xsheet-delete-rows", count = rows),
        true,
        Choice::DeleteRows,
    );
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
        let Some(saved) = project.shot(shot).map(|s| s.xsheet().clone()) else {
            return;
        };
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
        self.xsheet_titles(ui, project, shot, &saved, &columns, errors);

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
            .max(selected_rows);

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
                    let (_, _, _, cells) = cell_rects(row, &columns, &self.xsheet_view.widths);
                    self.xsheet_view.column_x = cells.iter().map(|(_, r)| r.x_range()).collect();
                    self.xsheet_view.drawn_columns = columns.clone();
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

    /// The X-sheet's title, Add column (AT42), and the planned length.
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
                    && let Some(sheet) = project.shot(shot).map(|s| s.xsheet())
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
    /// the take's frames leaves the viewer as it is (AT24).
    fn show_row(&mut self, index: usize, point: usize, len: usize) {
        self.halt();
        if index == point {
            self.view = View::Live;
            self.follow = true;
        } else if index < len {
            self.view = View::Frame(index);
            self.follow = true;
        }
    }

    /// The column titles, lined up with the cells under them. Clicking a
    /// column's title edits it as the shot's own: saved as it is typed,
    /// Enter or a click elsewhere stops editing, Tab and Shift+Tab edit the
    /// title beside it, and Escape puts back what it was. An empty title
    /// shows the default (AT27). Its menu renames or removes it (AT42).
    fn xsheet_titles(
        &mut self,
        ui: &mut egui::Ui,
        project: &mut Project,
        shot: ShotId,
        sheet: &XSheet,
        columns: &[ColumnId],
        errors: &mut Vec<String>,
    ) {
        let (strip, _) = ui.allocate_exact_size(
            Vec2::new(ui.available_width() - theme::SCROLL_BAR_SPACE, ROW_HEIGHT),
            Sense::hover(),
        );
        self.xsheet_view.title_strip = Some(strip);
        let (number, _, _, cells) = cell_rects(strip, columns, &self.xsheet_view.widths);
        let font = FontId::proportional(CELL_FONT);
        let painter = ui.painter_at(strip);
        painter.text(
            egui::pos2(number.right() - CELL_PADDING, number.center().y),
            Align2::RIGHT_CENTER,
            t!("xsheet-frame"),
            font.clone(),
            theme::text_dim(),
        );
        painter.hline(
            strip.x_range(),
            strip.bottom() - 0.5,
            Stroke::new(1.0, theme::border()),
        );
        let mut clicked = None;
        let mut removed = None;
        let removable = columns.len() > 1;
        for &(column, rect) in &cells {
            if self
                .xsheet_view
                .title
                .as_ref()
                .is_some_and(|e| e.column == column)
            {
                self.edit_title(ui, project, shot, rect, column, errors);
                continue;
            }
            let id = ui.scope_id().with(("xsheet_title", column));
            let hint = match column {
                ColumnId::Builtin(_) => t!("xsheet-title-hint"),
                ColumnId::Own(_) => t!("xsheet-own-title-hint"),
            };
            let response = ui
                .interact(rect, id, Sense::click())
                .on_hover_cursor(egui::CursorIcon::Text)
                .on_hover_text(hint);
            // A button that removes it, while the pointer is over it (AT42).
            let cross = Rect::from_center_size(
                egui::pos2(rect.right() - 11.0, rect.center().y),
                Vec2::splat(16.0),
            );
            let cross_shown = removable
                && self.xsheet_view.resize.is_none()
                && rect.width() > 48.0
                && response.contains_pointer();
            if cross_shown {
                let button = ui
                    .interact(cross, id.with("remove"), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(t!("xsheet-remove-column"));
                let color = if button.hovered() {
                    theme::brick_hover()
                } else {
                    theme::text_dim()
                };
                let mark = Rect::from_center_size(cross.center(), Vec2::splat(7.0));
                let stroke = Stroke::new(1.5, color);
                painter.line_segment([mark.left_top(), mark.right_bottom()], stroke);
                painter.line_segment([mark.right_top(), mark.left_bottom()], stroke);
                if button.clicked() {
                    removed = Some(column);
                }
            }
            let mut job = LayoutJob::simple_singleline(
                shown_title(column, sheet, &self.xsheet_titles),
                font.clone(),
                theme::text_dim(),
            );
            let room = if cross_shown { 18.0 } else { 0.0 };
            job.wrap = TextWrapping::truncate_at_width(rect.width() - 2.0 * CELL_PADDING - room);
            let galley = painter.layout_job(job);
            let top = rect.center().y - galley.size().y / 2.0;
            painter.galley(
                egui::pos2(rect.left() + CELL_PADDING, top),
                galley,
                theme::text_dim(),
            );
            if response.hovered() {
                painter.rect_stroke(
                    rect.shrink(0.5),
                    0.0,
                    Stroke::new(1.0, theme::text_dim()),
                    egui::StrokeKind::Inside,
                );
            }
            if response.clicked() {
                clicked = Some(column);
            }
            response.context_menu(|ui| {
                if ui.button(t!("xsheet-rename-column")).clicked() {
                    clicked = Some(column);
                }
                if ui
                    .add_enabled(removable, egui::Button::new(t!("xsheet-remove-column")))
                    .on_disabled_hover_text(t!("xsheet-remove-last-column-hint"))
                    .clicked()
                {
                    removed = Some(column);
                }
            });
        }
        self.resize_columns(ui, project, shot, &cells, errors);
        if let Some(column) = clicked {
            self.stop_editing_cell(ui.ctx());
            self.commit_xsheet(project, shot);
            self.xsheet_view.title = Some(title_editing(sheet, column));
        }
        if let Some(column) = removed {
            self.stop_editing_cell(ui.ctx());
            self.xsheet_view.removing = Some(column);
        }
        self.confirm_remove_column(ui.ctx(), project, shot, sheet, errors);
    }

    /// Asks the user to confirm removing a column, with everything written
    /// in it, before it is removed (AT42).
    fn confirm_remove_column(
        &mut self,
        ctx: &egui::Context,
        project: &mut Project,
        shot: ShotId,
        sheet: &XSheet,
        errors: &mut Vec<String>,
    ) {
        let Some(column) = self.xsheet_view.removing else {
            return;
        };
        if !sheet.columns().contains(&column) || sheet.columns().len() <= 1 {
            self.xsheet_view.removing = None;
            return;
        }
        let name = shown_title(column, sheet, &self.xsheet_titles);
        let written = (0..sheet.written())
            .filter(|&i| !sheet.cell(i, column).is_empty())
            .count();
        let frame = egui::Frame::window(&ctx.global_style()).inner_margin(egui::Margin::same(22));
        let modal = egui::Modal::new(egui::Id::unique("xsheet_remove_column"))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width(420.0);
                ui.label(
                    RichText::new(t!("xsheet-remove-title", name = name.as_str()))
                        .size(17.0)
                        .strong(),
                );
                ui.add_space(10.0);
                ui.label(dim(t!("xsheet-remove-detail", count = written)));
                ui.add_space(18.0);
                let mut answer = None;
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if theme::destructive_button(
                        ui,
                        t!("xsheet-remove-column"),
                        Vec2::new(130.0, 30.0),
                        true,
                    )
                    .clicked()
                    {
                        answer = Some(true);
                    }
                    if ui
                        .add(crate::project_settings::secondary(&t!("cancel")))
                        .clicked()
                    {
                        answer = Some(false);
                    }
                });
                answer
            });
        match modal.inner {
            Some(true) => {
                self.xsheet_view.removing = None;
                self.stop_editing_xsheet();
                self.xsheet_view.selection = None;
                self.change_xsheet(project, shot, errors, |s| s.remove_column(column));
                self.commit_xsheet(project, shot);
            }
            Some(false) => self.xsheet_view.removing = None,
            None if modal.should_close() => self.xsheet_view.removing = None,
            None => {}
        }
    }

    /// Whether the X-sheet's dialog is open, which takes the keyboard from
    /// the tab.
    pub(super) fn xsheet_dialog_open(&self) -> bool {
        self.xsheet_view.removing.is_some()
    }

    /// The edges between the column titles, dragged to make the column on
    /// one side wider and the other narrower, and double clicked to return
    /// every column to its default width. The widths are saved, as one
    /// change, when the edge is let go (AT42, AT44).
    fn resize_columns(
        &mut self,
        ui: &egui::Ui,
        project: &mut Project,
        shot: ShotId,
        cells: &[(ColumnId, Rect)],
        errors: &mut Vec<String>,
    ) {
        let ctx = ui.ctx().clone();
        let mut reset = false;
        for (left, pair) in cells.windows(2).enumerate() {
            let x = pair[0].1.right();
            let edge = Rect::from_x_y_ranges(x - 4.0..=x + 4.0, pair[0].1.y_range());
            let id = ui.scope_id().with(("xsheet_edge", left));
            let response = ui
                .interact(edge, id, Sense::click_and_drag())
                .on_hover_cursor(egui::CursorIcon::ResizeColumn)
                .on_hover_text(t!("xsheet-resize-hint"));
            let active = self
                .xsheet_view
                .resize
                .as_ref()
                .is_some_and(|r| r.left == left);
            if response.hovered() || active {
                ui.painter()
                    .vline(x, edge.y_range(), Stroke::new(2.0, theme::brick_hover()));
            }
            if response.double_clicked() {
                reset = true;
            } else if response.drag_started()
                && let Some(origin) = ctx.input(|i| i.pointer.press_origin())
            {
                let start: Vec<f32> = cells.iter().map(|(_, r)| r.width()).collect();
                self.stop_editing_cell(&ctx);
                self.xsheet_view.resize = Some(Resize {
                    left,
                    origin: origin.x,
                    widths: start.clone(),
                    start,
                });
            }
        }
        if reset {
            self.xsheet_view.resize = None;
            self.change_xsheet(project, shot, errors, XSheet::reset_widths);
            self.commit_xsheet(project, shot);
            return;
        }
        let Some(resize) = &mut self.xsheet_view.resize else {
            return;
        };
        if ctx.input(|i| i.pointer.primary_down()) {
            if let Some(pointer) = ctx.pointer_latest_pos() {
                resize.widths = resize.dragged(pointer.x - resize.origin);
            }
            ctx.set_cursor_icon(egui::CursorIcon::ResizeColumn);
            ctx.request_repaint();
            return;
        }
        let Some(resize) = self.xsheet_view.resize.take() else {
            return;
        };
        if resize.widths == resize.start {
            return;
        }
        let widths: Vec<(ColumnId, u32)> = cells
            .iter()
            .zip(&resize.widths)
            .map(|((column, _), width)| (*column, width.round() as u32))
            .collect();
        self.change_xsheet(project, shot, errors, |s| s.set_widths(widths));
        self.commit_xsheet(project, shot);
    }

    /// The text field of the column title being edited (AT27).
    fn edit_title(
        &mut self,
        ui: &mut egui::Ui,
        project: &mut Project,
        shot: ShotId,
        rect: Rect,
        column: ColumnId,
        errors: &mut Vec<String>,
    ) {
        let hint = default_title(column, &self.xsheet_titles);
        let Some(editing) = self.xsheet_view.title.as_mut() else {
            return;
        };
        let id = ui.scope_id().with(("xsheet_title_edit", column));
        let just_focused = editing.focus;
        let (enter, escape, tab, back_tab) = if !just_focused {
            ui.input_mut(|i| {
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
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, theme::surface());
        painter.rect_stroke(
            rect.shrink(0.5),
            0.0,
            Stroke::new(1.0, theme::brick()),
            egui::StrokeKind::Inside,
        );
        let field = egui::TextEdit::singleline(&mut editing.text)
            .id(id)
            .hint_text(hint)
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
        let typed = response.changed().then(|| editing.text.clone());
        let original = editing.original.clone();
        let next = if escape {
            ui.memory_mut(|m| m.surrender_focus(id));
            None
        } else if enter {
            ui.memory_mut(|m| m.surrender_focus(id));
            None
        } else if tab || back_tab {
            Some(column)
        } else if !just_focused && !response.has_focus() {
            None
        } else {
            if let Some(text) = typed {
                self.change_xsheet(project, shot, errors, |s| s.set_title(column, &text));
            }
            return;
        };
        if let Some(text) = typed {
            self.change_xsheet(project, shot, errors, |s| s.set_title(column, &text));
        }
        if escape {
            self.change_xsheet(project, shot, errors, |s| s.set_title(column, &original));
        }
        let Some(sheet) = project.shot(shot).map(|s| s.xsheet().clone()) else {
            self.xsheet_view.title = None;
            return;
        };
        self.xsheet_view.title = next.map(|column| {
            // Each title is a change of its own (AT44).
            let beside = sheet.beside(column, back_tab).unwrap_or(column);
            title_editing(&sheet, beside)
        });
        if next.is_some() {
            self.commit_xsheet(project, shot);
        }
    }

    /// Draws a row of the X-sheet from `sheet`, and adds what was done on
    /// it to `events`.
    #[allow(clippy::too_many_arguments)]
    fn xsheet_row(
        &self,
        ui: &egui::Ui,
        row: Rect,
        row_id: egui::Id,
        index: usize,
        sheet: &XSheet,
        columns: &[ColumnId],
        frames: &[u32],
        point: usize,
        fps: u32,
        current: bool,
        events: &mut Vec<(usize, RowEvent)>,
    ) {
        let mut push = |event| events.push((index, event));
        let painter = ui.painter_at(row);
        let (number, tag_cell, exposure_cell, cells) =
            cell_rects(row, columns, &self.xsheet_view.widths);
        let live = index == point;
        let captured = index < frames.len();
        let count = columns.len();
        let selection = self.xsheet_view.selection;
        let shift = ui.input(|i| i.modifiers.shift);
        if current {
            painter.rect_filled(row, 0.0, theme::brick().gamma_multiply(0.35));
        }
        // The selection, shaded (AT40).
        let shade = theme::brick_hover().gamma_multiply(0.22);
        if let Some(selection) = selection {
            if selection.contains(index, None, count) {
                painter.rect_filled(row, 0.0, shade);
            } else if selection.rows().contains(&index) {
                for (place, (_, rect)) in cells.iter().enumerate() {
                    if selection.columns(count).contains(&place) {
                        painter.rect_filled(*rect, 0.0, shade);
                    }
                }
            }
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

        // The frame number, and the live view row's mark (AT24). Dragging
        // down the numbers selects rows (AT40).
        let clickable = live || captured;
        let response = ui.interact(number, row_id.with("number"), Sense::click_and_drag());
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
        let response = if clickable {
            let hint = if live {
                t!("xsheet-live-hint", frame = index + 1)
            } else {
                t!("xsheet-frame-hint", frame = index + 1)
            };
            response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(hint)
        } else {
            response
        };
        if response.clicked() {
            push(RowEvent::Number { shift });
        }
        if response.drag_started() {
            push(RowEvent::Drag { column: None });
        }
        if response.secondary_clicked() {
            push(RowEvent::Menu { column: None });
        }
        let mut chosen = None;
        let rows = selection.map_or(1, |s| s.rows().len());
        let can_paste = self.xsheet_copied.is_some();
        response.context_menu(|ui| selection_menu(ui, rows, can_paste, &mut chosen));

        // The row's tag, which a click runs through (AT43).
        let tag_response = ui
            .interact(tag_cell, row_id.with("tag"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(t!("xsheet-tag-hint"));
        if let Some(tag) = sheet.tag(index) {
            paint_tag(&painter, tag_cell, tag);
        } else if tag_response.hovered() {
            painter.rect_stroke(
                Rect::from_center_size(tag_cell.center(), Vec2::new(13.0, 14.0)),
                3.0,
                Stroke::new(1.0, theme::text_dim()),
                egui::StrokeKind::Inside,
            );
        }
        if tag_response.clicked() {
            push(RowEvent::Tag);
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
        // hover (AT25), with their duration lines and handles (AT41).
        let editing = self.xsheet_view.editing.as_ref();
        let dragging_lasts = match self.xsheet_view.drag {
            Some(Drag::Lasts {
                index: i, column, ..
            }) if i == index => Some(column),
            _ => None,
        };
        for (place, &(column, rect)) in cells.iter().enumerate() {
            let line_x = rect.left() + LINE_INSET;
            // A line from a cell above running over this one.
            if let Some(end) = sheet.line(index, column) {
                let bottom = if end { rect.center().y } else { row.bottom() };
                painter.vline(line_x, row.top()..=bottom, line);
                if end {
                    painter.hline(line_x - 3.0..=line_x + 3.0, bottom, line);
                }
            }
            if editing.is_some_and(|e| e.index == index && e.column == column) {
                continue;
            }
            let response = ui.interact(rect, row_id.with(column), Sense::click_and_drag());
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
                // Its own line starts under its text.
                if sheet.lasts(index, column) > 0 {
                    painter.vline(line_x, rect.center().y + 7.0..=row.bottom(), line);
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
                push(RowEvent::Cell {
                    column: place,
                    shift,
                });
            }
            if response.drag_started() {
                push(RowEvent::Drag {
                    column: Some(place),
                });
            }
            if response.secondary_clicked() {
                push(RowEvent::Menu {
                    column: Some(place),
                });
            }
            response.context_menu(|ui| selection_menu(ui, rows, can_paste, &mut chosen));

            // The handle that draws its duration line (AT41), over the
            // cell so it takes the pointer first, only where a line can be
            // drawn or changed.
            if sheet.can_last(index, column) || dragging_lasts == Some(column) {
                let handle = Rect::from_center_size(
                    egui::pos2(line_x, rect.bottom() - 4.0),
                    Vec2::new(12.0, 8.0),
                );
                let grip = ui
                    .interact(
                        handle,
                        row_id.with(("lasts", column)),
                        Sense::click_and_drag(),
                    )
                    .on_hover_cursor(egui::CursorIcon::ResizeVertical)
                    .on_hover_text(t!("xsheet-lasts-hint"));
                let held = dragging_lasts == Some(column);
                if response.contains_pointer() || held {
                    let color = if grip.hovered() || held {
                        theme::brick_hover()
                    } else {
                        theme::text_dim()
                    };
                    painter.circle_filled(handle.center(), 3.0, color);
                }
                if grip.double_clicked() {
                    push(RowEvent::ClearLasts { column });
                } else if grip.drag_started() {
                    push(RowEvent::Lasts { column });
                }
            }
        }
        if let Some(choice) = chosen {
            push(RowEvent::Choice(choice));
        }
    }

    /// Outlines the selection, and while one is dragged, where its cells
    /// land or how long the line drawn makes its note last (AT40, AT41).
    fn selection_outline(&self, ui: &egui::Ui, clip: Rect, count: usize) {
        let view = &self.xsheet_view;
        let painter = ui.painter().with_clip_rect(clip);
        let area = |rows: Range<usize>, columns: Range<usize>, whole: bool| {
            let left = if whole {
                view.column_x
                    .first()
                    .map(|x| x.min - NUMBER_WIDTH - TAG_WIDTH - EXPOSURE_WIDTH)
            } else {
                view.column_x.get(columns.start).map(|x| x.min)
            };
            let right = view
                .column_x
                .get(columns.end.saturating_sub(1))
                .map(|x| x.max);
            let (Some(left), Some(right)) = (left, right) else {
                return None;
            };
            let top = view.origin + rows.start as f32 * ROW_HEIGHT;
            let bottom = view.origin + rows.end as f32 * ROW_HEIGHT;
            Some(Rect::from_min_max(
                egui::pos2(left, top),
                egui::pos2(right, bottom),
            ))
        };
        let stroke = Stroke::new(1.5, theme::brick_hover());
        if let Some(selection) = view.selection {
            let (rows, columns) = match view.drag {
                Some(Drag::Move { grab, to }) => {
                    let (row, column) = move_target(selection, grab, to, count);
                    let rows = selection.rows();
                    let width = selection.columns(count).len();
                    (row..row + rows.len(), column..column + width)
                }
                _ => (selection.rows(), selection.columns(count)),
            };
            if let Some(rect) = area(rows, columns, selection.whole) {
                painter.rect_stroke(rect, 0.0, stroke, egui::StrokeKind::Inside);
            }
        }
        if let Some(Drag::Lasts {
            index,
            column,
            lasts,
        }) = view.drag
            && let Some(place) = self.xsheet_columns_place(column)
            && let Some(x) = view.column_x.get(place)
        {
            let y = view.origin + (index as f32 + lasts as f32 + 0.5) * ROW_HEIGHT;
            let galley = painter.layout_no_wrap(
                t!("xsheet-lasts", count = lasts as usize),
                FontId::proportional(11.0),
                theme::text(),
            );
            let pad = Vec2::new(6.0, 2.0);
            let backing = Rect::from_min_size(
                egui::pos2(x.min + LINE_INSET + 8.0, y - galley.size().y / 2.0 - pad.y),
                galley.size() + pad * 2.0,
            );
            painter.rect_filled(backing, backing.height() / 2.0, theme::border());
            painter.galley(backing.min + pad, galley, theme::text());
        }
    }

    /// The place from the left of `column` as last drawn.
    fn xsheet_columns_place(&self, column: ColumnId) -> Option<usize> {
        self.xsheet_view
            .drawn_columns
            .iter()
            .position(|&c| c == column)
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
        columns: &[ColumnId],
        errors: &mut Vec<String>,
    ) {
        let Some(editing) = self.xsheet_view.editing.as_mut() else {
            return;
        };
        if editing.index != index {
            return;
        }
        let (_, _, _, cells) = cell_rects(row, columns, &self.xsheet_view.widths);
        let Some(&(column, rect)) = cells.iter().find(|(c, _)| *c == editing.column) else {
            // Its column was removed.
            self.xsheet_view.editing = None;
            return;
        };
        let id = row_id.with(("edit", column));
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
        let typed = response.changed().then(|| editing.text.clone());
        let original = editing.original.clone();
        if let Some(text) = typed {
            self.change_xsheet(project, shot, errors, |s| s.set_cell(index, column, &text));
        }
        let next = if escape {
            self.change_xsheet(project, shot, errors, |s| {
                s.set_cell(index, column, &original);
            });
            ui.memory_mut(|m| m.surrender_focus(id));
            None
        } else if enter {
            Some((index + 1, column))
        } else if tab || back_tab {
            let beside = project
                .shot(shot)
                .and_then(|s| s.xsheet().beside(column, back_tab))
                .unwrap_or(column);
            Some((index, beside))
        } else if !just_focused && !response.has_focus() {
            // Clicked elsewhere: the text is already saved.
            None
        } else {
            return;
        };
        // Each cell is a change of its own (AT44).
        if next.is_some() {
            self.commit_xsheet(project, shot);
        }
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
        if let Some((index, column)) = next {
            self.xsheet_view.reveal = Some(index);
            if let Some(place) = columns.iter().position(|&c| c == column) {
                self.xsheet_view.anchor = Some((index, place));
            }
        }
    }

    /// Carries out what was done on the row at `index` (AT24, AT25,
    /// AT40-AT43).
    #[allow(clippy::too_many_arguments)]
    fn row_event(
        &mut self,
        ctx: &egui::Context,
        project: &mut Project,
        shot: ShotId,
        sheet: &XSheet,
        columns: &[ColumnId],
        len: usize,
        point: usize,
        index: usize,
        event: RowEvent,
        errors: &mut Vec<String>,
    ) {
        let count = columns.len();
        let selection = self.xsheet_view.selection;
        let inside = |column| selection.is_some_and(|s| s.contains(index, column, count));
        match event {
            RowEvent::Number { shift: true } => {
                let from = self.xsheet_view.anchor.map_or(index, |(row, _)| row);
                self.xsheet_view.selection = Some(Selection::rows_from(from, index));
                self.stop_editing_cell(ctx);
            }
            RowEvent::Number { shift: false } => {
                self.xsheet_view.selection = None;
                self.xsheet_view.anchor = Some((index, 0));
                self.show_row(index, point, len);
            }
            RowEvent::Cell {
                column,
                shift: true,
            } => {
                let from = self.xsheet_view.anchor.unwrap_or((index, column));
                self.xsheet_view.selection = Some(Selection::cells(from, (index, column)));
                self.stop_editing_cell(ctx);
            }
            RowEvent::Cell {
                column,
                shift: false,
            } => {
                self.xsheet_view.selection = None;
                self.xsheet_view.anchor = Some((index, column));
                self.xsheet_view.title = None;
                let Some(&id) = columns.get(column) else {
                    return;
                };
                let text = sheet.cell(index, id).to_owned();
                // Each cell is a change of its own, even where the one
                // edited before let go of its text field first (AT44).
                self.commit_xsheet(project, shot);
                self.xsheet_view.editing = Some(Editing {
                    index,
                    column: id,
                    original: text.clone(),
                    text,
                    focus: true,
                });
            }
            RowEvent::Tag => {
                let tag = Tag::next(sheet.tag(index));
                self.change_xsheet(project, shot, errors, |s| s.set_tag(index, tag));
                self.commit_xsheet(project, shot);
            }
            RowEvent::Drag { column } => {
                if inside(column) {
                    let at = (index, column.unwrap_or(0));
                    self.xsheet_view.drag = Some(Drag::Move { grab: at, to: at });
                } else {
                    self.xsheet_view.selection = Some(match column {
                        None => Selection::rows_from(index, index),
                        Some(c) => Selection::cells((index, c), (index, c)),
                    });
                    self.xsheet_view.anchor = Some((index, column.unwrap_or(0)));
                    self.xsheet_view.drag = Some(Drag::Select);
                }
                self.stop_editing_cell(ctx);
            }
            RowEvent::Lasts { column } => {
                self.xsheet_view.drag = Some(Drag::Lasts {
                    index,
                    column,
                    lasts: sheet.lasts(index, column),
                });
                self.stop_editing_cell(ctx);
            }
            RowEvent::ClearLasts { column } => {
                self.change_xsheet(project, shot, errors, |s| s.set_lasts(index, column, 0));
                self.commit_xsheet(project, shot);
            }
            RowEvent::Menu { column } => {
                if !inside(column) {
                    self.xsheet_view.selection = Some(match column {
                        None => Selection::rows_from(index, index),
                        Some(c) => Selection::cells((index, c), (index, c)),
                    });
                    self.xsheet_view.anchor = Some((index, column.unwrap_or(0)));
                }
                self.stop_editing_cell(ctx);
            }
            RowEvent::Choice(choice) => self.selection_choice(ctx, project, shot, choice, errors),
        }
    }

    /// Carries out a choice from the selection's menu (AT40, AT43).
    fn selection_choice(
        &mut self,
        ctx: &egui::Context,
        project: &mut Project,
        shot: ShotId,
        choice: Choice,
        errors: &mut Vec<String>,
    ) {
        let Some(sheet) = project.shot(shot).map(|s| s.xsheet().clone()) else {
            return;
        };
        let Some(selection) = self.xsheet_view.selection else {
            return;
        };
        let count = sheet.columns().len();
        let rows = selection.rows();
        let columns = selection.columns(count);
        let whole = selection.whole;
        match choice {
            Choice::Copy | Choice::Cut => {
                let block = sheet.block(rows.clone(), columns.clone(), whole);
                let text = block.to_text();
                ctx.copy_text(text.clone());
                self.xsheet_copied = Some((text, block));
                if choice == Choice::Cut {
                    self.change_xsheet(project, shot, errors, |s| s.clear(rows, columns, whole));
                }
            }
            Choice::Paste => {
                if let Some((_, block)) = self.xsheet_copied.clone() {
                    self.paste_block(project, shot, &block, rows.start, columns.start, errors);
                }
            }
            Choice::Clear => {
                self.change_xsheet(project, shot, errors, |s| s.clear(rows, columns, whole));
            }
            Choice::Tag(tag) => {
                self.change_xsheet(project, shot, errors, |s| {
                    for index in rows {
                        s.set_tag(index, tag);
                    }
                });
            }
            Choice::InsertRows => {
                self.change_xsheet(project, shot, errors, |s| {
                    s.insert_rows(rows.start, rows.len());
                });
            }
            Choice::DeleteRows => {
                self.change_xsheet(project, shot, errors, |s| s.delete_rows(rows));
                self.xsheet_view.selection = None;
            }
        }
        self.commit_xsheet(project, shot);
    }

    /// Writes `block` with its top left on the row at `index` in the column
    /// at `column`, and selects what it covers (AT40).
    fn paste_block(
        &mut self,
        project: &mut Project,
        shot: ShotId,
        block: &Block,
        index: usize,
        column: usize,
        errors: &mut Vec<String>,
    ) {
        if block.rows.is_empty() {
            return;
        }
        self.change_xsheet(project, shot, errors, |s| s.put(index, column, block));
        let count = project.shot(shot).map_or(0, |s| s.xsheet().columns().len());
        let last = (column + block.width().max(1) - 1).min(count.saturating_sub(1));
        self.xsheet_view.selection = Some(Selection {
            anchor: (index, column),
            end: (index + block.rows.len() - 1, last),
            whole: block.whole && column == 0,
        });
        self.xsheet_view.reveal = Some(index);
    }

    /// Copies, cuts, and pastes with the clipboard (AT40). What the X-sheet
    /// copied pastes back as it was, with its duration lines and tags; other
    /// text is read as a spreadsheet's cells.
    fn xsheet_clipboard(
        &mut self,
        ctx: &egui::Context,
        project: &mut Project,
        shot: ShotId,
        errors: &mut Vec<String>,
    ) {
        for clip in std::mem::take(&mut self.xsheet_clips) {
            match clip {
                Clip::Copy => self.selection_choice(ctx, project, shot, Choice::Copy, errors),
                Clip::Cut => self.selection_choice(ctx, project, shot, Choice::Cut, errors),
                Clip::Paste(text) => {
                    let count = project.shot(shot).map_or(0, |s| s.xsheet().columns().len());
                    let at = match self.xsheet_view.selection {
                        Some(s) => Some((s.rows().start, s.columns(count).start)),
                        None => self.xsheet_view.anchor,
                    };
                    let Some((index, column)) = at else {
                        continue;
                    };
                    let text = text.replace("\r\n", "\n");
                    let block = match &self.xsheet_copied {
                        Some((copied, block)) if *copied == text => Some(block.clone()),
                        _ => Block::from_text(&text),
                    };
                    if let Some(block) = block {
                        self.paste_block(project, shot, &block, index, column, errors);
                        self.commit_xsheet(project, shot);
                    }
                }
            }
        }
    }

    /// What the drag under way makes of `sheet`, of `count` columns: the
    /// selection moved, or copied with `copy`, or a duration line drawn
    /// (AT40, AT41). `None` while it changes nothing.
    fn drag_preview(&self, sheet: &XSheet, count: usize, copy: bool) -> Option<XSheet> {
        let mut preview = sheet.clone();
        match self.xsheet_view.drag? {
            Drag::Select => return None,
            Drag::Move { grab, to } => {
                let selection = self.xsheet_view.selection?;
                let rows = selection.rows();
                let columns = selection.columns(count);
                let (row, column) = move_target(selection, grab, to, count);
                if (row, column) == (rows.start, columns.start) {
                    return None;
                }
                preview.move_block(rows, columns, selection.whole, row, column, copy);
            }
            Drag::Lasts {
                index,
                column,
                lasts,
            } => preview.set_lasts(index, column, lasts),
        }
        (preview != *sheet).then_some(preview)
    }

    /// Follows the pointer while a drag is under way, scrolling the rows to
    /// keep it in sight, and carries the drag out when it is let go (AT40,
    /// AT41).
    fn xsheet_drag(
        &mut self,
        ctx: &egui::Context,
        project: &mut Project,
        shot: ShotId,
        rows: usize,
        preview: Option<XSheet>,
        errors: &mut Vec<String>,
    ) {
        let Some(mut drag) = self.xsheet_view.drag else {
            return;
        };
        if !ctx.input(|i| i.pointer.primary_down()) {
            self.xsheet_view.drag = None;
            let Some(preview) = preview else {
                return;
            };
            if let Drag::Move { grab, to } = drag
                && let Some(selection) = self.xsheet_view.selection
            {
                // The selection goes with what moved.
                let count = preview.columns().len();
                let (row, column) = move_target(selection, grab, to, count);
                let height = selection.rows().len();
                let width = selection.columns(count).len();
                self.xsheet_view.selection = Some(Selection {
                    anchor: (row, column),
                    end: (row + height - 1, column + width.max(1) - 1),
                    whole: selection.whole,
                });
            }
            self.change_xsheet(project, shot, errors, |s| *s = preview);
            self.commit_xsheet(project, shot);
            return;
        }
        let Some(pos) = ctx.pointer_latest_pos() else {
            return;
        };
        let (row, column) = self.xsheet_view.cell_at(pos, rows);
        match &mut drag {
            Drag::Select => {
                if let Some(selection) = &mut self.xsheet_view.selection {
                    selection.end = (row, column);
                }
            }
            Drag::Move { to, .. } => *to = (row, column),
            Drag::Lasts { index, lasts, .. } => {
                *lasts = u32::try_from(row.saturating_sub(*index)).unwrap_or(u32::MAX);
            }
        }
        if !matches!(drag, Drag::Lasts { .. }) {
            ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
        } else {
            ctx.set_cursor_icon(egui::CursorIcon::ResizeVertical);
        }
        self.xsheet_view.drag = Some(drag);
        self.xsheet_view.reveal = Some(row);
        ctx.request_repaint();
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
            ctx.memory_mut(|m| m.stop_text_input());
        }
    }

    /// Lets go of the cell being edited, for example when another take
    /// becomes active. Its text is already saved.
    pub(super) fn reset_xsheet(&mut self) {
        self.xsheet_view = XSheetView::default();
    }

    /// Whether a cell or column title of the X-sheet is being edited, so
    /// the tab's shortcuts are off (AT25, AT27, K1).
    pub(super) fn editing_xsheet(&self) -> bool {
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

/// Starts editing a column's title, from the shot's own.
fn title_editing(sheet: &XSheet, column: ColumnId) -> TitleEditing {
    let text = sheet.title(column).to_owned();
    TitleEditing {
        column,
        original: text.clone(),
        text,
        focus: true,
    }
}

#[cfg(test)]
mod tests {
    use crate::project::FrameRate;

    use super::*;

    const ACTION: ColumnId = ColumnId::Builtin(Column::Action);
    const AUDIO: ColumnId = ColumnId::Builtin(Column::Audio);
    const CAMERA: ColumnId = ColumnId::Builtin(Column::Camera);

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

    /// A project with one shot and one take of it.
    fn shot() -> (tempfile::TempDir, Project, ShotId, TakeId) {
        let dir = tempfile::tempdir().unwrap();
        let mut project =
            Project::create(&dir.path().join("Film"), "Film", FrameRate::default()).unwrap();
        let scene = project.add_scene("Scene").unwrap();
        let shot = project.add_shot(scene, "Shot").unwrap();
        let take = project.add_take(shot).unwrap();
        (dir, project, shot, take)
    }

    fn sheet(project: &Project, shot: ShotId) -> XSheet {
        project.shot(shot).unwrap().xsheet().clone()
    }

    fn editing_at(index: usize, column: ColumnId) -> Editing {
        Editing {
            index,
            column,
            text: String::new(),
            original: String::new(),
            focus: true,
        }
    }

    #[test]
    fn cells_save_as_typed_and_keys_move_between_them() {
        let (_dir, mut project, shot, take) = shot();
        let ctx = egui::Context::default();
        let mut tab = AnimationTab::default();
        let cell =
            |project: &Project, index, column| sheet(project, shot).cell(index, column).to_owned();
        let editing = |tab: &AnimationTab| {
            tab.xsheet_view
                .editing
                .as_ref()
                .map(|e| (e.index, e.column))
        };

        tab.xsheet_view.editing = Some(editing_at(0, ACTION));
        frame(&ctx, &mut tab, &mut project, take, Vec::new());
        assert!(ctx.text_edit_focused());
        let text = vec![egui::Event::Text("lift".into())];
        frame(&ctx, &mut tab, &mut project, take, text);
        // Saved as it is typed.
        assert_eq!(cell(&project, 0, ACTION), "lift");

        // Enter edits the cell below.
        frame(
            &ctx,
            &mut tab,
            &mut project,
            take,
            key(Key::Enter, Modifiers::NONE),
        );
        assert_eq!(editing(&tab), Some((1, ACTION)));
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
        assert_eq!(editing(&tab), Some((1, AUDIO)));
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
        assert_eq!(editing(&tab), Some((1, ACTION)));
        assert_eq!(cell(&project, 1, AUDIO), "OO");
        frame(&ctx, &mut tab, &mut project, take, Vec::new());

        // Escape puts back what the cell held and stops editing.
        let text = vec![egui::Event::Text("oops".into())];
        frame(&ctx, &mut tab, &mut project, take, text);
        assert_eq!(cell(&project, 1, ACTION), "oops");
        frame(
            &ctx,
            &mut tab,
            &mut project,
            take,
            key(Key::Escape, Modifiers::NONE),
        );
        assert_eq!(cell(&project, 1, ACTION), "");
        assert_eq!(editing(&tab), None);
        frame(&ctx, &mut tab, &mut project, take, Vec::new());
        assert!(!ctx.text_edit_focused());
        assert_eq!(cell(&project, 0, ACTION), "lift");

        // Each cell written is one change to undo, and the one put back
        // by Escape is none (AT44).
        assert_eq!(tab.history.undo.len(), 2);
        let mut errors = Vec::new();
        tab.undo(&mut project, take, &mut errors);
        assert_eq!(cell(&project, 1, AUDIO), "");
        assert_eq!(cell(&project, 0, ACTION), "lift");
        tab.undo(&mut project, take, &mut errors);
        assert_eq!(cell(&project, 0, ACTION), "");
        tab.redo(&mut project, take, &mut errors);
        assert_eq!(cell(&project, 0, ACTION), "lift");
        assert!(errors.is_empty(), "{errors:?}");
    }

    #[test]
    fn titles_are_the_shots_then_settings_then_the_programs() {
        let mut sheet = XSheet::default();
        let mut defaults = Titles::default();
        assert_eq!(shown_title(AUDIO, &sheet, &defaults), "Audio");
        defaults.set(Column::Audio, "Sound");
        assert_eq!(shown_title(AUDIO, &sheet, &defaults), "Sound");
        sheet.set_title(Column::Audio, "Lip sync");
        assert_eq!(shown_title(AUDIO, &sheet, &defaults), "Lip sync");
        assert_eq!(shown_title(ACTION, &sheet, &defaults), "Action");
        // A column of the shot's own, untitled until it is named.
        let own = sheet.add_column();
        assert_eq!(shown_title(own, &sheet, &defaults), "Untitled");
        sheet.set_title(own, "Eyes");
        assert_eq!(shown_title(own, &sheet, &defaults), "Eyes");
    }

    #[test]
    fn titles_save_as_typed_and_escape_puts_them_back() {
        let (_dir, mut project, shot, take) = shot();
        let ctx = egui::Context::default();
        let mut tab = AnimationTab::default();
        let title = |project: &Project, column| sheet(project, shot).title(column).to_owned();
        let editing = |tab: &AnimationTab| tab.xsheet_view.title.as_ref().map(|e| e.column);

        tab.xsheet_view.title = Some(title_editing(&XSheet::default(), AUDIO));
        frame(&ctx, &mut tab, &mut project, take, Vec::new());
        assert!(ctx.text_edit_focused());
        assert!(tab.editing_xsheet());
        let text = vec![egui::Event::Text("Sound".into())];
        frame(&ctx, &mut tab, &mut project, take, text);
        assert_eq!(title(&project, AUDIO), "Sound");

        // Tab edits the title beside it.
        frame(
            &ctx,
            &mut tab,
            &mut project,
            take,
            key(Key::Tab, Modifiers::NONE),
        );
        assert_eq!(editing(&tab), Some(CAMERA));
        frame(&ctx, &mut tab, &mut project, take, Vec::new());
        let text = vec![egui::Event::Text("Cam".into())];
        frame(&ctx, &mut tab, &mut project, take, text);
        assert_eq!(title(&project, CAMERA), "Cam");

        // Escape puts back what it was and stops editing.
        frame(
            &ctx,
            &mut tab,
            &mut project,
            take,
            key(Key::Escape, Modifiers::NONE),
        );
        assert_eq!(title(&project, CAMERA), "");
        assert_eq!(editing(&tab), None);

        // Enter keeps it.
        tab.xsheet_view.title = Some(title_editing(&sheet(&project, shot), ACTION));
        frame(&ctx, &mut tab, &mut project, take, Vec::new());
        let text = vec![egui::Event::Text("Move".into())];
        frame(&ctx, &mut tab, &mut project, take, text);
        frame(
            &ctx,
            &mut tab,
            &mut project,
            take,
            key(Key::Enter, Modifiers::NONE),
        );
        assert_eq!(editing(&tab), None);
        assert_eq!(title(&project, ACTION), "Move");
        assert_eq!(title(&project, AUDIO), "Sound");
        frame(&ctx, &mut tab, &mut project, take, Vec::new());
        // Each title is a change of its own (AT44).
        assert_eq!(tab.history.undo.len(), 2);
    }

    #[test]
    fn copied_cells_paste_back_with_their_lines() {
        let (_dir, mut project, shot, take) = shot();
        let ctx = egui::Context::default();
        let mut tab = AnimationTab::default();
        let mut start = XSheet::default();
        start.set_cell(0, Column::Action, "walk");
        start.set_lasts(0, Column::Action, 3);
        start.set_cell(0, Column::Audio, "OO");
        project.set_xsheet(shot, start).unwrap();

        tab.xsheet_view.selection = Some(Selection::cells((0, 0), (0, 1)));
        tab.xsheet_clips.push(Clip::Copy);
        frame(&ctx, &mut tab, &mut project, take, Vec::new());
        let (text, _) = tab.xsheet_copied.clone().unwrap();
        assert_eq!(text, "walk\tOO\n");

        // Pasted on row 10, as the clipboard gives it back.
        tab.xsheet_view.selection = Some(Selection::cells((10, 0), (10, 0)));
        tab.xsheet_clips
            .push(Clip::Paste(text.replace('\n', "\r\n")));
        frame(&ctx, &mut tab, &mut project, take, Vec::new());
        let pasted = sheet(&project, shot);
        assert_eq!(pasted.cell(10, ACTION), "walk");
        assert_eq!(pasted.lasts(10, ACTION), 3);
        assert_eq!(pasted.cell(10, AUDIO), "OO");
        // What was pasted is selected.
        assert_eq!(
            tab.xsheet_view.selection,
            Some(Selection::cells((10, 0), (10, 1)))
        );

        // Text from elsewhere is read as a spreadsheet's cells.
        tab.xsheet_view.selection = Some(Selection::cells((20, 1), (20, 1)));
        tab.xsheet_clips
            .push(Clip::Paste("AH\tpush in\textra\nM".into()));
        frame(&ctx, &mut tab, &mut project, take, Vec::new());
        let pasted = sheet(&project, shot);
        assert_eq!(pasted.cell(20, AUDIO), "AH");
        assert_eq!(pasted.cell(20, CAMERA), "push in");
        assert_eq!(pasted.cell(21, AUDIO), "M");

        // Cutting clears the selection's cells, and each is one change.
        tab.xsheet_view.selection = Some(Selection::rows_from(20, 21));
        tab.xsheet_clips.push(Clip::Cut);
        frame(&ctx, &mut tab, &mut project, take, Vec::new());
        assert_eq!(sheet(&project, shot).cell(20, AUDIO), "");
        assert_eq!(tab.history.undo.len(), 3);
        let mut errors = Vec::new();
        tab.undo(&mut project, take, &mut errors);
        assert_eq!(sheet(&project, shot).cell(21, AUDIO), "M");
        // Undoing lets go of the selection and shows where it changed.
        assert_eq!(tab.xsheet_view.selection, None);
        assert_eq!(tab.xsheet_view.reveal, Some(20));
    }

    #[test]
    fn delete_clears_the_selection_as_one_change() {
        let (_dir, mut project, shot, take) = shot();
        let ctx = egui::Context::default();
        let mut tab = AnimationTab::default();
        let mut start = XSheet::default();
        start.set_cell(2, Column::Camera, "pan");
        start.set_tag(3, Some(Tag::Key));
        project.set_xsheet(shot, start.clone()).unwrap();
        tab.xsheet_view.selection = Some(Selection::rows_from(2, 3));
        let mut errors = Vec::new();
        tab.clear_xsheet_selection(&ctx, &mut project, take, &mut errors);
        assert!(sheet(&project, shot).is_empty());
        tab.undo(&mut project, take, &mut errors);
        assert_eq!(sheet(&project, shot), start);
        assert!(errors.is_empty(), "{errors:?}");
    }

    #[test]
    fn letting_go_of_a_drag_moves_the_selection() {
        let (_dir, mut project, shot, take) = shot();
        let ctx = egui::Context::default();
        let mut tab = AnimationTab::default();
        let mut start = XSheet::default();
        start.set_cell(0, Column::Action, "walk");
        project.set_xsheet(shot, start).unwrap();

        // Picked up on row 1 and let go on row 5.
        tab.xsheet_view.selection = Some(Selection::cells((0, 0), (0, 0)));
        tab.xsheet_view.drag = Some(Drag::Move {
            grab: (0, 0),
            to: (4, 1),
        });
        frame(&ctx, &mut tab, &mut project, take, Vec::new());
        let moved = sheet(&project, shot);
        assert_eq!(moved.cell(0, ACTION), "");
        assert_eq!(moved.cell(4, AUDIO), "walk");
        assert_eq!(tab.xsheet_view.drag, None);
        assert_eq!(
            tab.xsheet_view.selection,
            Some(Selection::cells((4, 1), (4, 1)))
        );
        assert_eq!(tab.history.undo.len(), 1);

        // A duration line drawn down from it.
        tab.xsheet_view.drag = Some(Drag::Lasts {
            index: 4,
            column: AUDIO,
            lasts: 6,
        });
        frame(&ctx, &mut tab, &mut project, take, Vec::new());
        assert_eq!(sheet(&project, shot).lasts(4, AUDIO), 6);
        assert_eq!(tab.history.undo.len(), 2);
    }

    #[test]
    fn clicking_another_cell_starts_a_change_of_its_own() {
        let (_dir, mut project, shot, _) = shot();
        let ctx = egui::Context::default();
        let mut tab = AnimationTab::default();
        let mut errors = Vec::new();
        // Typed in a cell whose text field has already let go.
        tab.change_xsheet(&mut project, shot, &mut errors, |s| {
            s.set_cell(0, Column::Action, "walk");
        });
        let saved = sheet(&project, shot);
        let columns = saved.columns();
        tab.row_event(
            &ctx,
            &mut project,
            shot,
            &saved,
            &columns,
            0,
            0,
            5,
            RowEvent::Cell {
                column: 1,
                shift: false,
            },
            &mut errors,
        );
        assert_eq!(tab.history.undo.len(), 1);
        assert_eq!(
            tab.xsheet_view
                .editing
                .as_ref()
                .map(|e| (e.index, e.column)),
            Some((5, AUDIO))
        );
        assert!(errors.is_empty(), "{errors:?}");
    }

    #[test]
    fn a_new_column_is_named_as_one_change() {
        let (_dir, mut project, shot, take) = shot();
        let ctx = egui::Context::default();
        let mut tab = AnimationTab::default();
        let mut errors = Vec::new();
        let mut added = None;
        tab.change_xsheet(&mut project, shot, &mut errors, |s| {
            added = Some(s.add_column());
        });
        let own = added.unwrap();
        tab.xsheet_view.title = Some(title_editing(&sheet(&project, shot), own));
        frame(&ctx, &mut tab, &mut project, take, Vec::new());
        let text = vec![egui::Event::Text("Eyes".into())];
        frame(&ctx, &mut tab, &mut project, take, text);
        frame(
            &ctx,
            &mut tab,
            &mut project,
            take,
            key(Key::Enter, Modifiers::NONE),
        );
        frame(&ctx, &mut tab, &mut project, take, Vec::new());
        assert_eq!(sheet(&project, shot).title(own), "Eyes");
        assert_eq!(tab.history.undo.len(), 1);
        tab.undo(&mut project, take, &mut errors);
        assert_eq!(sheet(&project, shot).columns(), [ACTION, AUDIO, CAMERA]);
        assert!(errors.is_empty(), "{errors:?}");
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
    fn a_row_number_shows_its_frame_or_live_view() {
        let mut tab = AnimationTab::default();
        // [1 | 2 3], with the plan running past them.
        tab.show_row(2, 1, 3);
        assert_eq!(tab.view, View::Frame(2));
        tab.show_row(1, 1, 3);
        assert_eq!(tab.view, View::Live);
        tab.show_row(0, 1, 3);
        assert_eq!(tab.view, View::Frame(0));
        // Rows with no frame on them show nothing new.
        tab.show_row(3, 1, 3);
        assert_eq!(tab.view, View::Frame(0));
        tab.show_row(9, 1, 3);
        assert_eq!(tab.view, View::Frame(0));
        // At the end of the take, the row after its frames is live view.
        tab.show_row(3, 3, 3);
        assert_eq!(tab.view, View::Live);
    }

    #[test]
    fn rows_reach_the_longest_of_plan_take_writing_and_lines() {
        let mut sheet = XSheet::default();
        // The take's frames and the live view row after them.
        assert_eq!(row_count(&sheet, 0), 1);
        assert_eq!(row_count(&sheet, 10), 11);
        sheet.set_length(48);
        assert_eq!(row_count(&sheet, 10), 48);
        assert_eq!(row_count(&sheet, 60), 61);
        sheet.set_cell(99, Column::Action, "bow");
        assert_eq!(row_count(&sheet, 60), 100);
        sheet.set_lasts(99, Column::Action, 20);
        assert_eq!(row_count(&sheet, 60), 120);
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
        let layouts = [
            vec![ACTION, AUDIO, CAMERA],
            vec![ACTION, AUDIO, CAMERA, ColumnId::Own(1), ColumnId::Own(2)],
            vec![AUDIO, ColumnId::Own(1)],
        ];
        for columns in layouts {
            let (number, tag, exposure, cells) = cell_rects(row, &columns, &[]);
            assert_eq!(number.left(), row.left());
            assert_eq!(tag.left(), number.right());
            assert_eq!(exposure.left(), tag.right());
            let mut left = exposure.right();
            for (_, rect) in &cells {
                assert!((rect.left() - left).abs() < 0.01, "{columns:?}");
                assert!(rect.width() > 0.0);
                left = rect.right();
            }
            assert_eq!(left, row.right());
        }
    }

    /// The pointer moved to `pos`, pressed or let go there.
    fn pointer(pos: Pos2, pressed: Option<bool>) -> Vec<egui::Event> {
        let mut events = vec![egui::Event::PointerMoved(pos)];
        if let Some(pressed) = pressed {
            events.push(egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            });
        }
        events
    }

    #[test]
    fn the_cross_on_a_title_removes_its_column() {
        let (_dir, mut project, shot, take) = shot();
        let ctx = egui::Context::default();
        let mut tab = AnimationTab::default();
        let mut start = XSheet::default();
        start.set_cell(0, Column::Audio, "OO");
        project.set_xsheet(shot, start).unwrap();
        frame(&ctx, &mut tab, &mut project, take, Vec::new());
        let audio = tab.xsheet_view.column_x[1];
        let cross = egui::pos2(
            audio.max - 11.0,
            tab.xsheet_view.title_strip.unwrap().center().y,
        );
        frame(&ctx, &mut tab, &mut project, take, pointer(cross, None));
        frame(
            &ctx,
            &mut tab,
            &mut project,
            take,
            pointer(cross, Some(true)),
        );
        frame(
            &ctx,
            &mut tab,
            &mut project,
            take,
            pointer(cross, Some(false)),
        );
        frame(&ctx, &mut tab, &mut project, take, Vec::new());
        // Nothing is removed until it is confirmed.
        assert_eq!(tab.xsheet_view.removing, Some(AUDIO));
        assert!(tab.dialog_open());
        assert_eq!(sheet(&project, shot).columns(), [ACTION, AUDIO, CAMERA]);

        // Escape cancels it.
        let escape = key(Key::Escape, Modifiers::NONE);
        frame(&ctx, &mut tab, &mut project, take, escape);
        frame(&ctx, &mut tab, &mut project, take, Vec::new());
        assert_eq!(tab.xsheet_view.removing, None);
        assert_eq!(sheet(&project, shot).columns(), [ACTION, AUDIO, CAMERA]);
        assert!(tab.history.undo.is_empty());

        // Remove Column, the red button at the dialog's bottom right,
        // removes it.
        tab.xsheet_view.removing = Some(AUDIO);
        frame(&ctx, &mut tab, &mut project, take, Vec::new());
        frame(&ctx, &mut tab, &mut project, take, Vec::new());
        let area = ctx
            .memory(|m| m.area_rect(egui::Id::unique("xsheet_remove_column")))
            .unwrap();
        let button = egui::pos2(area.right() - 22.0 - 65.0, area.bottom() - 22.0 - 15.0);
        for pressed in [None, Some(true), Some(false)] {
            frame(&ctx, &mut tab, &mut project, take, pointer(button, pressed));
        }
        frame(&ctx, &mut tab, &mut project, take, Vec::new());
        assert_eq!(tab.xsheet_view.removing, None);
        let removed = sheet(&project, shot);
        assert_eq!(removed.columns(), [ACTION, CAMERA]);
        assert_eq!(removed.cell(0, AUDIO), "");
        // Not editing its title, and undone as one change.
        assert!(!tab.editing_xsheet());
        assert_eq!(tab.history.undo.len(), 1);
        let mut errors = Vec::new();
        tab.undo(&mut project, take, &mut errors);
        assert_eq!(sheet(&project, shot).cell(0, AUDIO), "OO");
    }

    #[test]
    fn dragging_the_edge_between_titles_resizes_both_columns() {
        let (_dir, mut project, shot, take) = shot();
        let ctx = egui::Context::default();
        let mut tab = AnimationTab::default();
        frame(&ctx, &mut tab, &mut project, take, Vec::new());
        let action = tab.xsheet_view.column_x[0];
        let y = tab.xsheet_view.title_strip.unwrap().center().y;
        let edge = egui::pos2(action.max, y);
        let moves = [
            pointer(edge, None),
            pointer(edge, Some(true)),
            pointer(edge - Vec2::new(20.0, 0.0), None),
            pointer(edge - Vec2::new(40.0, 0.0), None),
        ];
        for events in moves {
            frame(&ctx, &mut tab, &mut project, take, events);
        }
        // Shown while it is dragged, and saved only once it is let go.
        assert!(tab.xsheet_view.resize.is_some());
        assert_eq!(sheet(&project, shot).width(AUDIO), None);
        let released = pointer(edge - Vec2::new(40.0, 0.0), Some(false));
        frame(&ctx, &mut tab, &mut project, take, released);
        let resized = sheet(&project, shot);
        let width = action.max - action.min;
        assert_eq!(resized.width(ACTION), Some((width - 40.0).round() as u32));
        assert_eq!(resized.width(AUDIO), Some(AUDIO_WIDTH as u32 + 40));
        assert_eq!(resized.width(CAMERA), Some(CAMERA_WIDTH as u32));
        assert_eq!(tab.history.undo.len(), 1);
        // Drawn at those widths.
        frame(&ctx, &mut tab, &mut project, take, Vec::new());
        let audio = tab.xsheet_view.column_x[1];
        assert!((audio.max - audio.min - (AUDIO_WIDTH + 40.0)).abs() < 1.0);
    }

    #[test]
    fn an_edge_stops_before_a_column_is_too_narrow() {
        let resize = Resize {
            left: 0,
            origin: 0.0,
            start: vec![100.0, 60.0, 80.0],
            widths: Vec::new(),
        };
        assert_eq!(resize.dragged(20.0), [120.0, 40.0, 80.0]);
        assert_eq!(resize.dragged(200.0), [136.0, 24.0, 80.0]);
        assert_eq!(resize.dragged(-200.0), [24.0, 136.0, 80.0]);
    }

    #[test]
    fn widths_given_are_kept_in_proportion() {
        // Every column given a width: they share what there is.
        let columns = [ACTION, AUDIO];
        let widths = column_widths(300.0, &columns, &[Some(100.0), Some(50.0)]);
        assert_eq!(widths, [200.0, 100.0]);
        // Only some: Action still takes what the others leave.
        let widths = column_widths(300.0, &columns, &[None, Some(120.0)]);
        assert_eq!(widths, [180.0, 120.0]);
    }

    #[test]
    fn action_takes_what_is_left_until_the_columns_share() {
        let widths = column_widths(400.0, &[ACTION, AUDIO, CAMERA], &[]);
        assert_eq!(
            widths,
            [
                400.0 - AUDIO_WIDTH - CAMERA_WIDTH,
                AUDIO_WIDTH,
                CAMERA_WIDTH
            ]
        );
        // Too narrow: Action keeps its narrowest and the others share
        // the rest.
        let columns = [ACTION, AUDIO, ColumnId::Own(1), ColumnId::Own(2)];
        let widths = column_widths(300.0, &columns, &[]);
        assert_eq!(widths[0], ACTION_MIN);
        assert!((widths.iter().sum::<f32>() - 300.0).abs() < 0.01);
        assert!(widths[1] < AUDIO_WIDTH);
        // Without Action, the columns share it all.
        let widths = column_widths(320.0, &[AUDIO, CAMERA], &[]);
        assert!((widths.iter().sum::<f32>() - 320.0).abs() < 0.01);
    }

    #[test]
    fn selections_cover_rows_or_blocks() {
        let rows = Selection::rows_from(5, 2);
        assert_eq!(rows.rows(), 2..6);
        assert_eq!(rows.columns(4), 0..4);
        assert!(rows.contains(3, None, 4));
        assert!(rows.contains(3, Some(3), 4));
        let block = Selection::cells((4, 2), (1, 1));
        assert_eq!(block.rows(), 1..5);
        assert_eq!(block.columns(4), 1..3);
        assert!(!block.contains(2, None, 4));
        assert!(!block.contains(2, Some(0), 4));
        // A column removed since leaves it narrower.
        assert_eq!(block.columns(2), 1..2);
    }

    #[test]
    fn moved_blocks_stay_on_the_sheet() {
        let block = Selection::cells((2, 1), (3, 2));
        // Dragged down three rows and one column left.
        assert_eq!(move_target(block, (2, 1), (5, 0), 4), (5, 0));
        // Never above the first row or past the last column.
        assert_eq!(move_target(block, (3, 1), (0, 3), 4), (0, 2));
        // Whole rows stay in the first column.
        let rows = Selection::rows_from(4, 4);
        assert_eq!(move_target(rows, (4, 0), (8, 2), 4), (8, 0));
    }

    #[test]
    fn differences_are_found_on_their_row() {
        let mut a = XSheet::default();
        a.set_cell(3, Column::Action, "walk");
        let mut b = a.clone();
        assert_eq!(first_difference(&a, &b), None);
        b.set_tag(7, Some(Tag::Key));
        assert_eq!(first_difference(&a, &b), Some(7));
        b.set_lasts(3, Column::Action, 2);
        assert_eq!(first_difference(&a, &b), Some(3));
    }
}
