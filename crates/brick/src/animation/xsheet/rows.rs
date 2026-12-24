//! The X-sheet's rows: each frame's number, tag, exposure, and cells, typing
//! in a cell, and what a press, click, or drag on a row does (AT23-AT25,
//! AT40, AT41, AT43).

use super::*;

/// A cell being edited (AT25).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Editing {
    /// Row, by timeline position.
    pub(super) index: usize,
    pub(super) column: ColumnId,
    /// The text as typed.
    pub(super) text: String,
    /// What the cell held before, put back by Escape.
    pub(super) original: String,
    /// The text field still has to take the keyboard focus.
    pub(super) focus: bool,
}

/// How a take's frame stands on a row of the X-sheet (AT24).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Exposure {
    /// No frame is captured for the row.
    None,
    /// A frame, with holds after it when `held` is true.
    Frame { held: bool },
    /// A hold of the frame above, with more holds after it when `more` is
    /// true.
    Hold { more: bool },
}

/// How the take's frames stand on the row at timeline position `index`.
pub(super) fn exposure(frames: &[u32], index: usize) -> Exposure {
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

/// Where the parts of a row are.
pub(super) struct RowRects {
    pub(super) number: Rect,
    pub(super) tag: Rect,
    pub(super) exposure: Rect,
    /// No width while the shot has no mouths marked (AU18).
    pub(super) mouth: Rect,
    pub(super) cells: Vec<(ColumnId, Rect)>,
}

/// The parts of a row that spans `row`: its frame number, its tag, its
/// exposure, its mouths, `mouth` wide together (AU18), and each of `columns`, `widths`
/// wide where their edges were dragged (AT24, AT42, AT43).
pub(super) fn cell_rects(
    row: Rect,
    mouth: f32,
    columns: &[ColumnId],
    widths: &[Option<f32>],
) -> RowRects {
    let number = Rect::from_min_size(row.min, Vec2::new(NUMBER_WIDTH, row.height()));
    let tag = Rect::from_min_size(
        egui::pos2(number.right(), row.top()),
        Vec2::new(TAG_WIDTH, row.height()),
    );
    let exposure = Rect::from_min_size(
        egui::pos2(tag.right(), row.top()),
        Vec2::new(EXPOSURE_WIDTH, row.height()),
    );
    let mouth = Rect::from_min_size(
        egui::pos2(exposure.right(), row.top()),
        Vec2::new(mouth, row.height()),
    );
    let widths = column_widths(row.right() - mouth.right(), columns, widths);
    let mut left = mouth.right();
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
    RowRects {
        number,
        tag,
        exposure,
        mouth,
        cells,
    }
}

/// The cells of `count` characters' mouths, sharing `area` (AU18).
pub(super) fn mouth_cells(area: Rect, count: usize) -> impl Iterator<Item = Rect> {
    let width = area.width() / count.max(1) as f32;
    (0..count).map(move |place| {
        Rect::from_min_size(
            egui::pos2(area.left() + place as f32 * width, area.top()),
            Vec2::new(width, area.height()),
        )
    })
}

/// The color a tag is shown in (AT43).
pub(super) fn tag_color(tag: Tag) -> Color32 {
    match tag {
        Tag::Key => Color32::from_rgb(232, 176, 52),
        Tag::Breakdown => Color32::from_rgb(92, 160, 220),
        Tag::Inbetween => Color32::from_rgb(132, 184, 116),
    }
}

pub(super) fn tag_letter(tag: Tag) -> String {
    match tag {
        Tag::Key => t!("xsheet-tag-key-letter"),
        Tag::Breakdown => t!("xsheet-tag-breakdown-letter"),
        Tag::Inbetween => t!("xsheet-tag-inbetween-letter"),
    }
}

pub(super) fn tag_name(tag: Option<Tag>) -> String {
    match tag {
        Some(Tag::Key) => t!("xsheet-tag-key"),
        Some(Tag::Breakdown) => t!("xsheet-tag-breakdown"),
        Some(Tag::Inbetween) => t!("xsheet-tag-inbetween"),
        None => t!("xsheet-tag-none"),
    }
}

/// What was done on a row of the X-sheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RowEvent {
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

impl AnimationTab {
    /// Draws a row of the X-sheet from `sheet`, and adds what was done on
    /// it to `events`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn xsheet_row(
        &self,
        ui: &egui::Ui,
        row: Rect,
        row_id: egui::Id,
        index: usize,
        sheet: &XSheet,
        columns: &[ColumnId],
        frames: &[u32],
        speakers: &[Character],
        point: usize,
        fps: u32,
        current: bool,
        events: &mut Vec<(usize, RowEvent)>,
    ) {
        let mut push = |event| events.push((index, event));
        let painter = ui.painter_at(row);
        let RowRects {
            number,
            tag: tag_cell,
            exposure: exposure_cell,
            mouth: mouth_cell,
            cells,
        } = self.xsheet_view.row_rects(row, columns);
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
                t!("show-frame", frame = index + 1)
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

        // Each character's mouth, drawn on the frame it is marked on, with a
        // line down the rows it is held for (AU18).
        let frame = u32::try_from(index + 1).unwrap_or(u32::MAX);
        for (cell, speaker) in mouth_cells(mouth_cell, speakers.len()).zip(speakers) {
            painter.vline(cell.left() + 0.5, row.y_range(), divider);
            let Some(mark) = speaker.mouth_at(frame) else {
                continue;
            };
            let size = (cell.width() - 6.0).clamp(4.0, 18.0);
            let picture = Rect::from_center_size(
                egui::pos2(cell.left() + 3.0 + size / 2.0, cell.center().y),
                Vec2::splat(size),
            );
            let starts = mark.frame == frame;
            if starts {
                mouths::paint(&painter, picture, mark.mouth, theme::text());
                // Its letters where they fit.
                if cell.width() >= MOUTH_WIDTH - 1.0 {
                    painter.text(
                        egui::pos2(picture.right() + 3.0, cell.center().y),
                        Align2::LEFT_CENTER,
                        mouths::letters(mark.mouth),
                        FontId::proportional(10.0),
                        theme::text(),
                    );
                }
            } else if mark.mouth != Mouth::Rest {
                painter.vline(picture.center().x, row.y_range(), line);
            }
            let id = row_id.with(("mouth", speaker.id));
            let response = ui.interact(cell, id, Sense::hover());
            if starts {
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Label, true, mouths::on_frame(mark))
                });
            }
            response.on_hover_text(format!("{}: {}", speaker.name, mouths::name(mark.mouth)));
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
    pub(super) fn selection_outline(&self, ui: &egui::Ui, clip: Rect, count: usize) {
        let view = &self.xsheet_view;
        let painter = ui.painter().with_clip_rect(clip);
        let area = |rows: Range<usize>, columns: Range<usize>, whole: bool| {
            let left = if whole {
                view.column_x
                    .first()
                    .map(|x| x.min - NUMBER_WIDTH - TAG_WIDTH - EXPOSURE_WIDTH - view.mouth_width)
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

    /// The text field of the cell being edited, if it is on this row. The
    /// text is saved as it is typed; Enter edits the cell below, Tab and
    /// Shift+Tab the cell beside it, and Escape puts back what the cell
    /// held (AT25).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn edit_cell(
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
        if (self.xsheet_view.editing.as_ref()).is_none_or(|e| e.index != index) {
            return;
        }
        let cells = self.xsheet_view.row_rects(row, columns).cells;
        let Some(editing) = self.xsheet_view.editing.as_mut() else {
            return;
        };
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
    pub(super) fn row_event(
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
}
