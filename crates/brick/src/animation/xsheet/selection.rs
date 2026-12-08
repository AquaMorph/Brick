//! The X-sheet's selection: its menu, copying, cutting, and pasting it as
//! text, and dragging it to move or copy it (AT40).

use super::*;

/// Rows or a block of cells selected (AT40), from the row and column, by
/// its place from the left, where it was started to where it reaches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Selection {
    pub(super) anchor: (usize, usize),
    pub(super) end: (usize, usize),
    /// Whole rows, every column and the rows' tags with them.
    pub(super) whole: bool,
}

impl Selection {
    pub(super) fn cells(anchor: (usize, usize), end: (usize, usize)) -> Self {
        Self {
            anchor,
            end,
            whole: false,
        }
    }

    pub(super) fn rows_from(first: usize, last: usize) -> Self {
        Self {
            anchor: (first, 0),
            end: (last, 0),
            whole: true,
        }
    }

    pub(super) fn rows(&self) -> Range<usize> {
        self.anchor.0.min(self.end.0)..self.anchor.0.max(self.end.0) + 1
    }

    /// The columns, by place from the left, of `count` columns.
    pub(super) fn columns(&self, count: usize) -> Range<usize> {
        if self.whole {
            return 0..count;
        }
        let first = self.anchor.1.min(self.end.1).min(count);
        let last = (self.anchor.1.max(self.end.1) + 1).min(count);
        first..last
    }

    /// Whether it covers the row at `index` in the column at `column`, or
    /// with `None`, the row's frame number.
    pub(super) fn contains(&self, index: usize, column: Option<usize>, count: usize) -> bool {
        self.rows().contains(&index)
            && column.map_or(self.whole, |c| self.columns(count).contains(&c))
    }
}

/// A drag on the X-sheet, carried out when it is let go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Drag {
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

/// Where the top left of `selection`, of `count` columns, lands when it is
/// picked up at `grab` and dragged to `to` (AT40). Whole rows stay in the
/// first column, and cells never go past the last.
pub(super) fn move_target(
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

/// What the selection's menu does (AT40, AT43).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Choice {
    Copy,
    Cut,
    Paste,
    Clear,
    Tag(Option<Tag>),
    InsertRows,
    DeleteRows,
}

/// The selection's menu, for a selection of `rows` rows (AT40).
pub(super) fn selection_menu(
    ui: &mut egui::Ui,
    rows: usize,
    can_paste: bool,
    chosen: &mut Option<Choice>,
) {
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
    /// Carries out a choice from the selection's menu (AT40, AT43).
    pub(super) fn selection_choice(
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
    pub(super) fn paste_block(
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
    pub(super) fn xsheet_clipboard(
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
    pub(super) fn drag_preview(&self, sheet: &XSheet, count: usize, copy: bool) -> Option<XSheet> {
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
    pub(super) fn xsheet_drag(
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
}
