//! A shot's X-sheet: its plan, frame by frame, saved in `shot.conf` (AT23,
//! AT40-AT43, P12).

use std::collections::BTreeMap;
use std::ops::Range;

use serde::{Deserialize, Serialize};

use super::*;

/// The longest a duration line runs, in rows (AT41).
const MAX_LASTS: u32 = 99_999;

/// The widths a column can be given, in points (AT42).
pub const COLUMN_WIDTHS: std::ops::RangeInclusive<u32> = 24..=2000;

/// A built-in column of the X-sheet to write in (AT23).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Column {
    /// What moves on the frame.
    Action,
    /// The sounds heard on the frame, such as the dialogue spoken on it.
    Audio,
    /// Camera moves and other instructions.
    Camera,
}

impl Column {
    /// The built-in columns from left to right.
    pub const ALL: [Column; 3] = [Column::Action, Column::Audio, Column::Camera];

    /// The key its cells have in `shot.conf`.
    fn key(self) -> &'static str {
        match self {
            Column::Action => "action",
            Column::Audio => "audio",
            Column::Camera => "camera",
        }
    }
}

/// A column of a shot's X-sheet: a built-in one, or one the shot added
/// (AT42).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ColumnId {
    Builtin(Column),
    /// A column of the shot's own, by its id.
    Own(u32),
}

impl From<Column> for ColumnId {
    fn from(column: Column) -> Self {
        ColumnId::Builtin(column)
    }
}

impl ColumnId {
    /// The key its cells have in `shot.conf`.
    fn key(self) -> String {
        match self {
            ColumnId::Builtin(column) => column.key().to_owned(),
            ColumnId::Own(id) => format!("column{id}"),
        }
    }

    fn from_key(key: &str) -> Option<Self> {
        if let Some(column) = Column::ALL.into_iter().find(|c| c.key() == key) {
            return Some(column.into());
        }
        key.strip_prefix("column")?.parse().ok().map(ColumnId::Own)
    }
}

/// What a row is in the animation, as an animator marks a paper exposure
/// sheet (AT43).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tag {
    Key,
    Breakdown,
    Inbetween,
}

impl Tag {
    pub const ALL: [Tag; 3] = [Tag::Key, Tag::Breakdown, Tag::Inbetween];

    /// The tag after `tag` as a click cycles through them, none after the
    /// last (AT43).
    pub fn next(tag: Option<Tag>) -> Option<Tag> {
        match tag {
            None => Some(Tag::Key),
            Some(Tag::Key) => Some(Tag::Breakdown),
            Some(Tag::Breakdown) => Some(Tag::Inbetween),
            Some(Tag::Inbetween) => None,
        }
    }
}

/// What is written in a cell, and how many rows after it its duration line
/// runs (AT41).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Note {
    pub text: String,
    pub lasts: u32,
}

/// A row written in, by its frame number.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "RowFile", into = "RowFile")]
struct Row {
    /// One based frame number.
    frame: u32,
    tag: Option<Tag>,
    notes: BTreeMap<ColumnId, Note>,
}

impl Row {
    fn is_empty(&self) -> bool {
        self.tag.is_none() && self.notes.is_empty()
    }
}

/// A row as `shot.conf` holds it: each cell by its column's key, so the
/// built-in columns read `action = "…"`, and the duration lines in a
/// `lasts` table by the same keys.
#[derive(Debug, Default, Serialize, Deserialize)]
struct RowFile {
    #[serde(default)]
    frame: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tag: Option<Tag>,
    #[serde(flatten)]
    cells: BTreeMap<String, toml::Value>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    lasts: BTreeMap<String, u32>,
}

impl From<RowFile> for Row {
    fn from(file: RowFile) -> Self {
        let notes = file
            .cells
            .into_iter()
            .filter_map(|(key, value)| {
                let column = ColumnId::from_key(&key)?;
                let toml::Value::String(text) = value else {
                    return None;
                };
                let lasts = file.lasts.get(&key).copied().unwrap_or(0);
                Some((column, Note { text, lasts }))
            })
            .collect();
        Row {
            frame: file.frame,
            tag: file.tag,
            notes,
        }
    }
}

impl From<Row> for RowFile {
    fn from(row: Row) -> Self {
        let mut file = RowFile {
            frame: row.frame,
            tag: row.tag,
            ..RowFile::default()
        };
        for (column, note) in row.notes {
            let key = column.key();
            if note.lasts > 0 {
                file.lasts.insert(key.clone(), note.lasts);
            }
            file.cells.insert(key, toml::Value::String(note.text));
        }
        file
    }
}

/// The titles of the built-in columns, each empty where the default title
/// is used (AT27). A shot's X-sheet keeps its own, and the application
/// settings keep the defaults (F29).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Titles {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    action: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    audio: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    camera: String,
}

impl Titles {
    /// Whether every column uses its default title.
    pub fn is_empty(&self) -> bool {
        Column::ALL.iter().all(|&c| self.get(c).is_empty())
    }

    /// A column's title, or an empty string for its default.
    pub fn get(&self, column: Column) -> &str {
        match column {
            Column::Action => &self.action,
            Column::Audio => &self.audio,
            Column::Camera => &self.camera,
        }
    }

    /// Gives a column `title`, without its spaces at either end. An empty
    /// title returns the column to its default.
    pub fn set(&mut self, column: Column, title: &str) {
        let slot = match column {
            Column::Action => &mut self.action,
            Column::Audio => &mut self.audio,
            Column::Camera => &mut self.camera,
        };
        title.trim().clone_into(slot);
    }

    /// Without spaces at either end of a title, as a file edited by hand may
    /// leave them.
    pub fn trimmed(mut self) -> Self {
        for column in Column::ALL {
            let title = self.get(column).to_owned();
            self.set(column, &title);
        }
        self
    }
}

/// A column the shot added to its X-sheet (AT42).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct OwnColumn {
    id: u32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    title: String,
}

/// Cells taken out of the X-sheet to be put back elsewhere, row by row and
/// from left to right (AT40).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Block {
    pub rows: Vec<BlockRow>,
    /// Whether the block is of whole rows, whose tags go with them (AT43).
    pub whole: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BlockRow {
    pub tag: Option<Tag>,
    pub notes: Vec<Note>,
}

impl Block {
    /// The block as text: its rows on lines and its cells separated by
    /// tabs, as a spreadsheet copies them (AT40).
    pub fn to_text(&self) -> String {
        let mut text = String::new();
        for row in &self.rows {
            let cells: Vec<&str> = row.notes.iter().map(|n| n.text.as_str()).collect();
            text.push_str(&cells.join("\t"));
            text.push('\n');
        }
        text
    }

    /// Reads text laid out as `to_text` writes it, or as a spreadsheet
    /// copies cells. `None` for no text at all.
    pub fn from_text(text: &str) -> Option<Block> {
        let text = text.strip_suffix('\n').unwrap_or(text);
        let text = text.strip_suffix('\r').unwrap_or(text);
        if text.is_empty() {
            return None;
        }
        let rows = text
            .split('\n')
            .map(|line| BlockRow {
                tag: None,
                notes: line
                    .strip_suffix('\r')
                    .unwrap_or(line)
                    .split('\t')
                    .map(|cell| Note {
                        text: cell.trim().to_owned(),
                        lasts: 0,
                    })
                    .collect(),
            })
            .collect();
        Some(Block { rows, whole: false })
    }

    /// How many columns its widest row spans.
    pub fn width(&self) -> usize {
        self.rows.iter().map(|r| r.notes.len()).max().unwrap_or(0)
    }
}

/// The plan of a shot, frame by frame (AT23). What is written stays on its
/// frame number whatever happens to a take's frames.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct XSheet {
    /// The planned length of the shot, in frames.
    #[serde(default, skip_serializing_if = "is_zero")]
    length: u32,
    /// The built-in columns the shot removed (AT42).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    removed: Vec<Column>,
    /// The titles the shot gives the built-in columns (AT27). A TOML table.
    #[serde(default, skip_serializing_if = "Titles::is_empty")]
    titles: Titles,
    /// The widths the columns were given by dragging their edges, by their
    /// keys, in points (AT42). A TOML table.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    widths: BTreeMap<String, u32>,
    /// The columns of the shot's own, in the order they were added (AT42).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    columns: Vec<OwnColumn>,
    /// The rows written in or tagged, by frame number, with no row left
    /// empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    rows: Vec<Row>,
}

fn is_zero(value: &u32) -> bool {
    *value == 0
}

/// The frame number of the row at timeline position `index`.
fn frame_of(index: usize) -> Option<u32> {
    u32::try_from(index).ok()?.checked_add(1)
}

impl XSheet {
    /// Whether nothing is planned, so `shot.conf` leaves it out.
    pub fn is_empty(&self) -> bool {
        self.length == 0
            && self.titles.is_empty()
            && self.removed.is_empty()
            && self.columns.is_empty()
            && self.widths.is_empty()
            && self.rows.is_empty()
    }

    /// The columns from left to right: the built-in ones the shot has not
    /// removed, then its own (AT42).
    pub fn columns(&self) -> Vec<ColumnId> {
        Column::ALL
            .into_iter()
            .filter(|c| !self.removed.contains(c))
            .map(ColumnId::from)
            .chain(self.columns.iter().map(|c| ColumnId::Own(c.id)))
            .collect()
    }

    /// The column after `column`, or before it with `back`, if there is one.
    pub fn beside(&self, column: ColumnId, back: bool) -> Option<ColumnId> {
        let columns = self.columns();
        let at = columns.iter().position(|&c| c == column)?;
        if back {
            at.checked_sub(1).map(|at| columns[at])
        } else {
            columns.get(at + 1).copied()
        }
    }

    /// The built-in columns the shot removed, which can be added back
    /// (AT42).
    pub fn removed(&self) -> &[Column] {
        &self.removed
    }

    /// Adds a column of the shot's own after the others (AT42).
    pub fn add_column(&mut self) -> ColumnId {
        let id = self.columns.iter().map(|c| c.id).max().unwrap_or(0) + 1;
        self.columns.push(OwnColumn {
            id,
            title: String::new(),
        });
        ColumnId::Own(id)
    }

    /// Puts back a built-in column the shot removed (AT42).
    pub fn restore_column(&mut self, column: Column) {
        self.removed.retain(|&c| c != column);
    }

    /// Removes a column and what is written in it, unless it is the last
    /// one (AT42).
    pub fn remove_column(&mut self, column: ColumnId) {
        let columns = self.columns();
        if columns.len() <= 1 || !columns.contains(&column) {
            return;
        }
        match column {
            ColumnId::Builtin(builtin) => {
                self.removed.push(builtin);
                self.removed.sort();
                self.titles.set(builtin, "");
            }
            ColumnId::Own(id) => self.columns.retain(|c| c.id != id),
        }
        self.widths.remove(&column.key());
        for row in &mut self.rows {
            row.notes.remove(&column);
        }
        self.rows.retain(|row| !row.is_empty());
    }

    /// The width a column was given by dragging its edge, in points, or
    /// `None` for its default (AT42).
    pub fn width(&self, column: ColumnId) -> Option<u32> {
        self.widths.get(&column.key()).copied()
    }

    /// Gives columns the widths they were dragged to, in points (AT42).
    pub fn set_widths(&mut self, widths: impl IntoIterator<Item = (ColumnId, u32)>) {
        let columns = self.columns();
        for (column, width) in widths {
            if columns.contains(&column) {
                let width = width.clamp(*COLUMN_WIDTHS.start(), *COLUMN_WIDTHS.end());
                self.widths.insert(column.key(), width);
            }
        }
    }

    /// Returns every column to its default width (AT42).
    pub fn reset_widths(&mut self) {
        self.widths.clear();
    }

    /// The titles the shot gives the built-in columns, each empty where the
    /// default is used (AT27).
    #[cfg(any(test, feature = "test-support"))]
    pub fn titles(&self) -> &Titles {
        &self.titles
    }

    /// The title the shot gives a column, empty for its default (AT27).
    pub fn title(&self, column: ColumnId) -> &str {
        match column {
            ColumnId::Builtin(builtin) => self.titles.get(builtin),
            ColumnId::Own(id) => self
                .columns
                .iter()
                .find(|c| c.id == id)
                .map_or("", |c| &c.title),
        }
    }

    /// Gives a column `title`, or its default when empty (AT27).
    pub fn set_title(&mut self, column: impl Into<ColumnId>, title: &str) {
        match column.into() {
            ColumnId::Builtin(builtin) => self.titles.set(builtin, title),
            ColumnId::Own(id) => {
                if let Some(own) = self.columns.iter_mut().find(|c| c.id == id) {
                    title.trim().clone_into(&mut own.title);
                }
            }
        }
    }

    /// The planned length, in frames.
    pub fn length(&self) -> u32 {
        self.length
    }

    pub fn set_length(&mut self, length: u32) {
        self.length = length;
    }

    /// What is written in a cell of the row at timeline position `index`,
    /// the frame numbered `index + 1`.
    pub fn cell(&self, index: usize, column: impl Into<ColumnId>) -> &str {
        let column = column.into();
        self.row(index)
            .and_then(|row| row.notes.get(&column))
            .map_or("", |note| &note.text)
    }

    /// How many rows after a cell its duration line runs (AT41).
    pub fn lasts(&self, index: usize, column: impl Into<ColumnId>) -> u32 {
        let column = column.into();
        self.row(index)
            .and_then(|row| row.notes.get(&column))
            .map_or(0, |note| note.lasts)
    }

    /// Writes `text` in a cell, without its spaces at either end (AT25). A
    /// cell emptied loses its duration line, and a line from above stops
    /// before a cell written under it (AT41).
    pub fn set_cell(&mut self, index: usize, column: impl Into<ColumnId>, text: &str) {
        let column = column.into();
        let text = text.trim();
        self.edit_row(index, |row| {
            if text.is_empty() {
                row.notes.remove(&column);
            } else {
                text.clone_into(&mut row.notes.entry(column).or_default().text);
            }
        });
        self.clip_lines();
    }

    /// Makes a written cell's duration line run `lasts` rows after it, as
    /// far as the next cell written in its column (AT41).
    pub fn set_lasts(&mut self, index: usize, column: impl Into<ColumnId>, lasts: u32) {
        let column = column.into();
        let Some(frame) = frame_of(index) else {
            return;
        };
        let Ok(at) = self.rows.binary_search_by_key(&frame, |row| row.frame) else {
            return;
        };
        if let Some(note) = self.rows[at].notes.get_mut(&column) {
            note.lasts = lasts.min(MAX_LASTS);
        }
        self.clip_lines();
    }

    /// Whether a written cell's duration line can be drawn or changed: it
    /// has one to shorten, or the cell under it is empty for one to run
    /// into (AT41).
    pub fn can_last(&self, index: usize, column: impl Into<ColumnId>) -> bool {
        let column = column.into();
        !self.cell(index, column).is_empty()
            && (self.lasts(index, column) > 0 || self.cell(index + 1, column).is_empty())
    }

    /// Whether a duration line from a cell above runs over the row at
    /// `index` in `column`, and if so whether the line ends on it (AT41).
    pub fn line(&self, index: usize, column: ColumnId) -> Option<bool> {
        let frame = frame_of(index)?;
        let before = self.rows.partition_point(|row| row.frame < frame);
        let (from, lasts) = self.rows[..before]
            .iter()
            .rev()
            .find_map(|row| row.notes.get(&column).map(|n| (row.frame, n.lasts)))?;
        let end = from.saturating_add(lasts);
        (frame <= end).then_some(frame == end)
    }

    /// The tag of the row at `index` (AT43).
    pub fn tag(&self, index: usize) -> Option<Tag> {
        self.row(index).and_then(|row| row.tag)
    }

    pub fn set_tag(&mut self, index: usize, tag: Option<Tag>) {
        self.edit_row(index, |row| row.tag = tag);
    }

    /// How many rows reach the last row written in or tagged, or the end of
    /// the last duration line (AT23, AT41).
    pub fn written(&self) -> usize {
        self.rows
            .iter()
            .map(|row| {
                let lasts = row.notes.values().map(|n| n.lasts).max().unwrap_or(0);
                row.frame.saturating_add(lasts) as usize
            })
            .max()
            .unwrap_or(0)
    }

    /// The cells of `rows` in the columns at `columns`, by their place from
    /// the left (AT40). With `whole`, the rows' tags too.
    pub fn block(&self, rows: Range<usize>, columns: Range<usize>, whole: bool) -> Block {
        let layout = self.columns();
        let columns = &layout[columns.start.min(layout.len())..columns.end.min(layout.len())];
        Block {
            rows: rows
                .map(|index| {
                    let row = self.row(index);
                    BlockRow {
                        tag: if whole { row.and_then(|r| r.tag) } else { None },
                        notes: columns
                            .iter()
                            .map(|c| {
                                row.and_then(|r| r.notes.get(c))
                                    .cloned()
                                    .unwrap_or_default()
                            })
                            .collect(),
                    }
                })
                .collect(),
            whole,
        }
    }

    /// Empties the cells of `rows` in the columns at `columns`, and with
    /// `whole` takes away the rows' tags (AT40).
    pub fn clear(&mut self, rows: Range<usize>, columns: Range<usize>, whole: bool) {
        let layout = self.columns();
        let columns = &layout[columns.start.min(layout.len())..columns.end.min(layout.len())];
        for index in rows {
            self.edit_row(index, |row| {
                for column in columns {
                    row.notes.remove(column);
                }
                if whole {
                    row.tag = None;
                }
            });
        }
    }

    /// Writes `block` with its top left cell on the row at `index` in the
    /// column at `column` from the left, over the cells it covers. What runs
    /// past the last column is left out. A block of whole rows put at the
    /// first column brings its tags (AT40, AT43).
    pub fn put(&mut self, index: usize, column: usize, block: &Block) {
        let layout = self.columns();
        for (offset, block_row) in block.rows.iter().enumerate() {
            let Some(index) = index.checked_add(offset) else {
                break;
            };
            self.edit_row(index, |row| {
                for (note, target) in block_row.notes.iter().zip(layout.iter().skip(column)) {
                    if note.text.trim().is_empty() {
                        row.notes.remove(target);
                    } else {
                        row.notes.insert(
                            *target,
                            Note {
                                text: note.text.trim().to_owned(),
                                lasts: note.lasts.min(MAX_LASTS),
                            },
                        );
                    }
                }
                if block.whole && column == 0 {
                    row.tag = block_row.tag;
                }
            });
        }
        self.clip_lines();
    }

    /// Moves, or with `copy` copies, the cells of `rows` in the columns at
    /// `columns` so their top left lands on the row at `to_row` in the
    /// column at `to_column`, over what is there (AT40).
    pub fn move_block(
        &mut self,
        rows: Range<usize>,
        columns: Range<usize>,
        whole: bool,
        to_row: usize,
        to_column: usize,
        copy: bool,
    ) {
        let block = self.block(rows.clone(), columns.clone(), whole);
        if !copy {
            self.clear(rows, columns, whole);
        }
        self.put(to_row, to_column, &block);
    }

    /// Inserts `count` empty rows before the row at `index`, pushing the
    /// rows from it down, and off the end past the last frame number.
    /// Inserted inside the planned length, they make it longer, and a
    /// duration line running across them grows with them (AT40).
    pub fn insert_rows(&mut self, index: usize, count: usize) {
        let (Some(frame), Ok(count)) = (frame_of(index), u32::try_from(count)) else {
            return;
        };
        self.rows
            .retain(|row| row.frame < frame || row.frame.checked_add(count).is_some());
        for row in &mut self.rows {
            if row.frame >= frame {
                row.frame += count;
            } else {
                for note in row.notes.values_mut() {
                    if row.frame.saturating_add(note.lasts) >= frame {
                        note.lasts = note.lasts.saturating_add(count).min(MAX_LASTS);
                    }
                }
            }
        }
        if (self.length as usize) > index {
            self.length = self.length.saturating_add(count);
        }
    }

    /// Deletes the rows at `rows`, pulling the rows after them up. Deleted
    /// from the planned length, they make it shorter, and a duration line
    /// running across them shrinks with them (AT40).
    pub fn delete_rows(&mut self, rows: Range<usize>) {
        if rows.is_empty() {
            return;
        }
        let (Some(first), Some(last)) = (frame_of(rows.start), frame_of(rows.end - 1)) else {
            return;
        };
        let count = last - first + 1;
        self.rows
            .retain(|row| row.frame < first || row.frame > last);
        for row in &mut self.rows {
            if row.frame > last {
                row.frame -= count;
            } else {
                for note in row.notes.values_mut() {
                    let end = row.frame.saturating_add(note.lasts);
                    if end >= first {
                        note.lasts -= end.min(last) - first + 1;
                    }
                }
            }
        }
        let length = self.length as usize;
        if length > rows.start {
            let gone = length.min(rows.end) - rows.start;
            self.length -= gone as u32;
        }
    }

    /// Puts the rows in frame order and drops empty ones and cells of no
    /// column, as a file edited by hand may leave them.
    pub(super) fn tidy(&mut self) {
        self.titles = std::mem::take(&mut self.titles).trimmed();
        self.removed.sort();
        self.removed.dedup();
        let mut seen = Vec::new();
        self.columns.retain(|c| {
            let new = c.id > 0 && !seen.contains(&c.id);
            seen.push(c.id);
            new
        });
        for own in &mut self.columns {
            own.title = own.title.trim().to_owned();
        }
        // One column always stays (AT42).
        if self.columns().is_empty() {
            self.removed.retain(|&c| c != Column::Action);
        }
        let columns = self.columns();
        let keys: Vec<String> = columns.iter().map(|c| c.key()).collect();
        self.widths.retain(|key, _| keys.contains(key));
        for width in self.widths.values_mut() {
            *width = (*width).clamp(*COLUMN_WIDTHS.start(), *COLUMN_WIDTHS.end());
        }
        for row in &mut self.rows {
            row.notes
                .retain(|c, note| columns.contains(c) && !note.text.trim().is_empty());
            for note in row.notes.values_mut() {
                note.text = note.text.trim().to_owned();
                note.lasts = note.lasts.min(MAX_LASTS);
            }
        }
        self.rows.retain(|row| row.frame > 0 && !row.is_empty());
        self.rows.sort_by_key(|row| row.frame);
        self.rows.dedup_by_key(|row| row.frame);
        self.clip_lines();
    }

    fn row(&self, index: usize) -> Option<&Row> {
        let frame = frame_of(index)?;
        let at = self
            .rows
            .binary_search_by_key(&frame, |row| row.frame)
            .ok()?;
        Some(&self.rows[at])
    }

    /// Changes the row at `index`, adding it first if it is not written in,
    /// and drops it if the change leaves it empty.
    fn edit_row(&mut self, index: usize, change: impl FnOnce(&mut Row)) {
        let Some(frame) = frame_of(index) else {
            return;
        };
        let at = match self.rows.binary_search_by_key(&frame, |row| row.frame) {
            Ok(at) => at,
            Err(at) => {
                self.rows.insert(
                    at,
                    Row {
                        frame,
                        ..Row::default()
                    },
                );
                at
            }
        };
        change(&mut self.rows[at]);
        if self.rows[at].is_empty() {
            self.rows.remove(at);
        }
    }

    /// Stops each duration line before the next cell written in its column
    /// (AT41).
    fn clip_lines(&mut self) {
        let mut next: BTreeMap<ColumnId, u32> = BTreeMap::new();
        for row in self.rows.iter_mut().rev() {
            for (column, note) in &mut row.notes {
                if let Some(&below) = next.get(column) {
                    note.lasts = note.lasts.min(below - row.frame - 1);
                }
                next.insert(*column, row.frame);
            }
        }
    }
}

impl Project {
    /// Writes `text` in a cell of a shot's X-sheet, on the row at timeline
    /// position `index` (AT23, AT25).
    #[cfg(any(test, feature = "test-support"))]
    pub fn set_xsheet_cell(
        &mut self,
        id: ShotId,
        index: usize,
        column: impl Into<ColumnId>,
        text: &str,
    ) -> Result<()> {
        let mut xsheet = self
            .shot(id)
            .map(|s| s.conf.xsheet.clone())
            .unwrap_or_default();
        xsheet.set_cell(index, column, text);
        self.set_xsheet(id, xsheet)
    }

    /// Gives a column of a shot's X-sheet `title`, or its default when
    /// empty (AT27).
    #[cfg(any(test, feature = "test-support"))]
    pub fn set_xsheet_title(
        &mut self,
        id: ShotId,
        column: impl Into<ColumnId>,
        title: &str,
    ) -> Result<()> {
        let mut xsheet = self
            .shot(id)
            .map(|s| s.conf.xsheet.clone())
            .unwrap_or_default();
        xsheet.set_title(column, title);
        self.set_xsheet(id, xsheet)
    }

    /// Sets the planned length of a shot's X-sheet, in frames (AT23).
    #[cfg(any(test, feature = "test-support"))]
    pub fn set_xsheet_length(&mut self, id: ShotId, length: u32) -> Result<()> {
        let mut xsheet = self
            .shot(id)
            .map(|s| s.conf.xsheet.clone())
            .unwrap_or_default();
        xsheet.set_length(length);
        self.set_xsheet(id, xsheet)
    }

    /// Gives a shot `xsheet` in place of the one it has, as a change to it
    /// is made or undone (AT40-AT44).
    pub fn set_xsheet(&mut self, id: ShotId, xsheet: XSheet) -> Result<()> {
        if self.shot(id).is_some_and(|shot| shot.conf.xsheet == xsheet) {
            return Ok(());
        }
        self.update_shot(id, |shot| shot.xsheet = xsheet)
    }
}

/// Reads the X-sheet up to the first NUL byte of `data`, as `shot.conf`
/// holds it, then makes the edits the bytes after it say, checking after
/// each that the sheet is still in order and reads back as it saves (B12).
#[cfg(feature = "fuzzing")]
pub fn fuzz(data: &[u8]) {
    let (file, edits) = match data.iter().position(|&b| b == 0) {
        Some(at) => (&data[..at], &data[at + 1..]),
        None => (data, &[][..]),
    };
    let mut sheet: XSheet = std::str::from_utf8(file)
        .ok()
        .and_then(|text| toml::from_str(text).ok())
        .unwrap_or_default();
    sheet.tidy();
    sheet.check();
    let mut bytes = crate::fuzz::Bytes(edits);
    while !bytes.is_empty() {
        let columns = sheet.columns();
        let column = columns[usize::from(bytes.u8()) % columns.len()];
        match bytes.u8() % 12 {
            0 => sheet.set_cell(bytes.index(), column, &bytes.text()),
            1 => sheet.set_lasts(bytes.index(), column, bytes.u32()),
            2 => {
                if let Some(block) = Block::from_text(&bytes.text()) {
                    sheet.put(bytes.index(), usize::from(bytes.u8()), &block);
                }
            }
            3 => {
                let (rows, columns, whole) = fuzz_area(&mut bytes);
                let (to_row, to_column) = (bytes.index(), usize::from(bytes.u8()));
                sheet.move_block(rows, columns, whole, to_row, to_column, bytes.bool());
            }
            4 => {
                let (rows, columns, whole) = fuzz_area(&mut bytes);
                let block = sheet.block(rows, columns, whole);
                sheet.put(bytes.index(), usize::from(bytes.u8()), &block);
            }
            5 => sheet.insert_rows(bytes.index(), usize::from(bytes.u16())),
            6 => sheet.delete_rows(fuzz_area(&mut bytes).0),
            7 => {
                let (rows, columns, whole) = fuzz_area(&mut bytes);
                sheet.clear(rows, columns, whole);
            }
            8 => {
                let tag = Tag::ALL.get(usize::from(bytes.u8() % 4)).copied();
                sheet.set_tag(bytes.index(), tag);
            }
            9 => {
                if bytes.bool() {
                    sheet.add_column();
                } else {
                    sheet.remove_column(column);
                }
            }
            10 => {
                let restored = Column::ALL[usize::from(bytes.u8()) % Column::ALL.len()];
                sheet.restore_column(restored);
                sheet.set_title(column, &bytes.text());
            }
            _ => sheet.set_length(bytes.u32()),
        }
        sheet.check();
    }
}

/// Rows, columns, and whether they are whole rows, as a selection covers
/// them: at most 256 rows.
#[cfg(feature = "fuzzing")]
fn fuzz_area(bytes: &mut crate::fuzz::Bytes<'_>) -> (Range<usize>, Range<usize>, bool) {
    let row = bytes.index();
    let rows = row..row.saturating_add(usize::from(bytes.u8()));
    let column = usize::from(bytes.u8() % 8);
    let columns = column..column + usize::from(bytes.u8() % 8);
    (rows, columns, bytes.bool())
}

#[cfg(feature = "fuzzing")]
impl XSheet {
    /// Panics unless the sheet is as its edits keep it: at least one column,
    /// its rows in frame order with none empty, its duration lines stopping
    /// before the next cell in their column, and saved as it reads back.
    fn check(&self) {
        assert!(!self.columns().is_empty(), "no columns: {self:?}");
        for pair in self.rows.windows(2) {
            assert!(pair[0].frame < pair[1].frame, "rows out of order: {self:?}");
        }
        for row in &self.rows {
            assert!(row.frame > 0 && !row.is_empty(), "bad row: {self:?}");
            for note in row.notes.values() {
                assert!(note.lasts <= MAX_LASTS, "line too long: {self:?}");
                assert_eq!(note.text, note.text.trim(), "untrimmed: {self:?}");
            }
        }
        let text = toml::to_string(self).expect("writing an X-sheet");
        let read: XSheet =
            toml::from_str(&text).unwrap_or_else(|e| panic!("reading back {text:?}: {e}"));
        assert_eq!(&read, self, "read back differently from {text:?}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ACTION: ColumnId = ColumnId::Builtin(Column::Action);
    const AUDIO: ColumnId = ColumnId::Builtin(Column::Audio);
    const CAMERA: ColumnId = ColumnId::Builtin(Column::Camera);

    #[test]
    fn cells_are_kept_by_frame_and_trimmed() {
        let mut sheet = XSheet::default();
        assert!(sheet.is_empty());
        sheet.set_cell(11, Column::Action, "  lift the arm ");
        sheet.set_cell(2, Column::Audio, "AH");
        assert_eq!(sheet.cell(11, Column::Action), "lift the arm");
        assert_eq!(sheet.cell(2, Column::Audio), "AH");
        assert_eq!(sheet.cell(2, Column::Action), "");
        assert_eq!(sheet.cell(5, Column::Camera), "");
        assert_eq!(sheet.written(), 12);
        assert!(!sheet.is_empty());
    }

    #[test]
    fn emptied_rows_are_dropped() {
        let mut sheet = XSheet::default();
        sheet.set_cell(3, Column::Camera, "pan left");
        sheet.set_cell(3, Column::Action, "turn");
        sheet.set_cell(3, Column::Camera, " ");
        assert_eq!(sheet.written(), 4);
        sheet.set_cell(3, Column::Action, "");
        assert!(sheet.is_empty());
        assert_eq!(sheet.written(), 0);
        // Clearing a cell never written in adds nothing.
        sheet.set_cell(8, Column::Action, "");
        assert!(sheet.is_empty());
        // A tag keeps a row on its own.
        sheet.set_tag(4, Some(Tag::Key));
        assert_eq!(sheet.written(), 5);
        sheet.set_tag(4, None);
        assert!(sheet.is_empty());
    }

    #[test]
    fn columns_step_left_and_right() {
        let mut sheet = XSheet::default();
        assert_eq!(sheet.beside(ACTION, false), Some(AUDIO));
        assert_eq!(sheet.beside(CAMERA, false), None);
        assert_eq!(sheet.beside(AUDIO, true), Some(ACTION));
        assert_eq!(sheet.beside(ACTION, true), None);
        let own = sheet.add_column();
        assert_eq!(sheet.beside(CAMERA, false), Some(own));
        sheet.remove_column(AUDIO);
        assert_eq!(sheet.beside(ACTION, false), Some(CAMERA));
    }

    #[test]
    fn saved_as_rows_by_frame_number() {
        let mut sheet = XSheet::default();
        sheet.set_length(48);
        sheet.set_cell(0, Column::Action, "start walk");
        sheet.set_cell(23, Column::Audio, "OO");
        let text = toml::to_string(&sheet).unwrap();
        assert_eq!(
            text,
            "length = 48\n\n[[rows]]\nframe = 1\naction = \"start walk\"\n\n\
             [[rows]]\nframe = 24\naudio = \"OO\"\n"
        );
        let read: XSheet = toml::from_str(&text).unwrap();
        assert_eq!(read, sheet);
    }

    #[test]
    fn columns_tags_and_lines_round_trip() {
        let mut sheet = XSheet::default();
        let eyes = sheet.add_column();
        sheet.set_title(eyes, " Eyes ");
        sheet.remove_column(CAMERA);
        sheet.set_cell(0, eyes, "blink");
        sheet.set_cell(0, Column::Action, "walk");
        sheet.set_lasts(0, Column::Action, 11);
        sheet.set_tag(0, Some(Tag::Key));
        sheet.set_tag(5, Some(Tag::Inbetween));
        let text = toml::to_string(&sheet).unwrap();
        assert_eq!(
            text,
            "removed = [\"camera\"]\n\n[[columns]]\nid = 1\ntitle = \"Eyes\"\n\n\
             [[rows]]\nframe = 1\ntag = \"key\"\naction = \"walk\"\ncolumn1 = \"blink\"\n\n\
             [rows.lasts]\naction = 11\n\n\
             [[rows]]\nframe = 6\ntag = \"inbetween\"\n"
        );
        let mut read: XSheet = toml::from_str(&text).unwrap();
        read.tidy();
        assert_eq!(read, sheet);
        assert_eq!(read.columns(), [ACTION, AUDIO, eyes]);
        assert_eq!(read.title(eyes), "Eyes");
    }

    #[test]
    fn titles_are_trimmed_and_empty_ones_left_out() {
        let mut sheet = XSheet::default();
        sheet.set_title(Column::Audio, "  Sound ");
        assert_eq!(sheet.titles().get(Column::Audio), "Sound");
        assert_eq!(sheet.titles().get(Column::Action), "");
        assert!(!sheet.is_empty());
        let text = toml::to_string(&sheet).unwrap();
        assert_eq!(text, "[titles]\naudio = \"Sound\"\n");
        assert_eq!(toml::from_str::<XSheet>(&text).unwrap(), sheet);
        sheet.set_title(Column::Audio, " ");
        assert!(sheet.is_empty());
    }

    #[test]
    fn hand_edited_rows_are_tidied() {
        let mut sheet: XSheet = toml::from_str(
            "[[rows]]\nframe = 9\naction = \"b\"\n\
             [[rows]]\nframe = 2\naction = \"a\"\ncolumn7 = \"no such column\"\n\
             [[rows]]\nframe = 5\n\
             [[rows]]\nframe = 0\ncamera = \"x\"\n\
             [titles]\naction = \" Move \"\n",
        )
        .unwrap();
        sheet.tidy();
        assert_eq!(sheet.cell(1, Column::Action), "a");
        assert_eq!(sheet.cell(8, Column::Action), "b");
        assert_eq!(sheet.cell(1, ColumnId::Own(7)), "");
        assert_eq!(sheet.written(), 9);
        assert_eq!(sheet.rows.len(), 2);
        assert_eq!(sheet.titles().get(Column::Action), "Move");
    }

    #[test]
    fn widths_are_kept_by_column_and_go_with_it() {
        let mut sheet = XSheet::default();
        let own = sheet.add_column();
        sheet.set_widths([(ACTION, 180), (own, 5), (ColumnId::Own(9), 50)]);
        assert_eq!(sheet.width(ACTION), Some(180));
        // Never narrower than a column can be, and only for columns it has.
        assert_eq!(sheet.width(own), Some(*COLUMN_WIDTHS.start()));
        assert_eq!(sheet.width(ColumnId::Own(9)), None);
        assert_eq!(sheet.width(AUDIO), None);
        let text = toml::to_string(&sheet).unwrap();
        assert!(
            text.contains("[widths]\naction = 180\ncolumn1 = 24\n"),
            "{text}"
        );
        let mut read: XSheet = toml::from_str(&text).unwrap();
        read.tidy();
        assert_eq!(read, sheet);
        sheet.remove_column(own);
        assert_eq!(sheet.width(own), None);
        sheet.reset_widths();
        assert!(sheet.width(ACTION).is_none());
        assert!(sheet.is_empty());
    }

    #[test]
    fn one_column_always_stays() {
        let mut sheet = XSheet::default();
        sheet.set_cell(0, Column::Audio, "AH");
        sheet.remove_column(AUDIO);
        // What was written in it goes with it.
        assert!(sheet.rows.is_empty());
        sheet.remove_column(CAMERA);
        sheet.remove_column(ACTION);
        assert_eq!(sheet.columns(), [ACTION]);
        sheet.restore_column(Column::Camera);
        assert_eq!(sheet.columns(), [ACTION, CAMERA]);
        assert_eq!(sheet.removed(), [Column::Audio]);

        let mut sheet: XSheet =
            toml::from_str("removed = [\"action\", \"audio\", \"camera\"]\n").unwrap();
        sheet.tidy();
        assert_eq!(sheet.columns(), [ACTION]);
    }

    #[test]
    fn lines_run_down_and_stop_before_the_next_cell() {
        let mut sheet = XSheet::default();
        sheet.set_cell(2, Column::Action, "raise arm");
        sheet.set_lasts(2, Column::Action, 4);
        assert_eq!(sheet.line(2, ACTION), None);
        assert_eq!(sheet.line(3, ACTION), Some(false));
        assert_eq!(sheet.line(6, ACTION), Some(true));
        assert_eq!(sheet.line(7, ACTION), None);
        assert_eq!(sheet.line(4, AUDIO), None);
        assert_eq!(sheet.written(), 7);
        // Writing under the line cuts it short.
        sheet.set_cell(5, Column::Action, "hold");
        assert_eq!(sheet.lasts(2, Column::Action), 2);
        assert_eq!(sheet.line(5, ACTION), None);
        // Nor can it be dragged past it.
        sheet.set_lasts(2, Column::Action, 10);
        assert_eq!(sheet.lasts(2, Column::Action), 2);
        // A cell emptied loses its line.
        sheet.set_cell(2, Column::Action, "");
        sheet.set_cell(2, Column::Action, "again");
        assert_eq!(sheet.lasts(2, Column::Action), 0);
    }

    #[test]
    fn a_line_can_be_drawn_only_where_there_is_room() {
        let mut sheet = XSheet::default();
        sheet.set_cell(2, Column::Action, "raise arm");
        assert!(sheet.can_last(2, Column::Action));
        // Nothing written, nothing to last.
        assert!(!sheet.can_last(2, Column::Audio));
        // A cell written right under it leaves no room.
        sheet.set_cell(3, Column::Action, "hold");
        assert!(!sheet.can_last(2, Column::Action));
        // Further down, there is.
        sheet.set_cell(3, Column::Action, "");
        sheet.set_cell(5, Column::Action, "hold");
        assert!(sheet.can_last(2, Column::Action));
        // A line already drawn can always be shortened.
        sheet.set_lasts(2, Column::Action, 2);
        sheet.set_cell(5, Column::Action, "");
        sheet.set_cell(3, Column::Camera, "pan");
        assert!(sheet.can_last(2, Column::Action));
    }

    #[test]
    fn blocks_copy_clear_and_put() {
        let mut sheet = XSheet::default();
        sheet.set_cell(0, Column::Action, "a1");
        sheet.set_cell(0, Column::Audio, "b1");
        sheet.set_cell(1, Column::Audio, "b2");
        sheet.set_lasts(1, Column::Audio, 2);
        sheet.set_tag(1, Some(Tag::Breakdown));
        let block = sheet.block(0..2, 0..2, false);
        assert_eq!(block.to_text(), "a1\tb1\n\tb2\n");
        assert_eq!(block.rows[1].tag, None);
        assert_eq!(block.rows[1].notes[1].lasts, 2);

        // Put one column over, what runs past the last column is left out.
        sheet.put(10, 1, &block);
        assert_eq!(sheet.cell(10, Column::Audio), "a1");
        assert_eq!(sheet.cell(10, Column::Camera), "b1");
        assert_eq!(sheet.cell(11, Column::Camera), "b2");
        assert_eq!(sheet.lasts(11, Column::Camera), 2);
        // Its empty cells write over what is there.
        sheet.set_cell(11, Column::Audio, "gone");
        sheet.put(11, 0, &sheet.block(1..2, 0..2, false));
        assert_eq!(sheet.cell(11, Column::Action), "");
        assert_eq!(sheet.cell(11, Column::Audio), "b2");

        // Whole rows bring their tags.
        let rows = sheet.block(1..2, 0..3, true);
        sheet.put(20, 0, &rows);
        assert_eq!(sheet.tag(20), Some(Tag::Breakdown));
        sheet.clear(20..21, 0..3, true);
        assert_eq!(sheet.tag(20), None);
        assert_eq!(sheet.cell(20, Column::Audio), "");
    }

    #[test]
    fn text_from_a_spreadsheet_reads_as_a_block() {
        let block = Block::from_text("walk\t OO \r\nstop\r\n").unwrap();
        assert_eq!(block.rows.len(), 2);
        assert_eq!(block.width(), 2);
        assert_eq!(block.rows[0].notes[1].text, "OO");
        assert_eq!(block.rows[1].notes[0].text, "stop");
        assert!(!block.whole);
        assert_eq!(Block::from_text(""), None);
        // A lone line break is no text either.
        assert_eq!(Block::from_text("\n"), None);
        assert_eq!(Block::from_text("\t").map(|b| b.width()), Some(2));
    }

    #[test]
    fn blocks_move_or_copy() {
        let mut sheet = XSheet::default();
        sheet.set_cell(0, Column::Action, "walk");
        sheet.set_tag(0, Some(Tag::Key));
        sheet.move_block(0..1, 0..3, true, 4, 0, false);
        assert_eq!(sheet.cell(0, Column::Action), "");
        assert_eq!(sheet.tag(0), None);
        assert_eq!(sheet.cell(4, Column::Action), "walk");
        assert_eq!(sheet.tag(4), Some(Tag::Key));
        sheet.move_block(4..5, 0..1, false, 6, 2, true);
        assert_eq!(sheet.cell(4, Column::Action), "walk");
        assert_eq!(sheet.cell(6, Column::Camera), "walk");
        assert_eq!(sheet.tag(6), None);
    }

    #[test]
    fn inserted_rows_push_down_and_deleted_rows_pull_up() {
        let mut sheet = XSheet::default();
        sheet.set_length(10);
        sheet.set_cell(1, Column::Action, "walk");
        sheet.set_lasts(1, Column::Action, 4);
        sheet.set_cell(5, Column::Audio, "OO");
        sheet.set_tag(5, Some(Tag::Key));

        // Two rows inside the line make it and the plan longer.
        sheet.insert_rows(3, 2);
        assert_eq!(sheet.cell(7, Column::Audio), "OO");
        assert_eq!(sheet.tag(7), Some(Tag::Key));
        assert_eq!(sheet.lasts(1, Column::Action), 6);
        assert_eq!(sheet.length(), 12);
        // Rows past the plan leave it as it is.
        sheet.insert_rows(12, 3);
        assert_eq!(sheet.length(), 12);

        // Deleting them gives it all back.
        sheet.delete_rows(3..5);
        assert_eq!(sheet.cell(5, Column::Audio), "OO");
        assert_eq!(sheet.lasts(1, Column::Action), 4);
        assert_eq!(sheet.length(), 10);

        // Deleting the end of a line and what follows it.
        sheet.delete_rows(4..12);
        assert_eq!(sheet.lasts(1, Column::Action), 2);
        assert_eq!(sheet.cell(5, Column::Audio), "");
        assert_eq!(sheet.length(), 4);
        // Deleting a written row takes it away.
        sheet.delete_rows(1..2);
        assert!(sheet.rows.is_empty());
        assert_eq!(sheet.length(), 3);
    }

    #[test]
    fn rows_pushed_past_the_last_frame_fall_off() {
        // Found by fuzzing (B12): the rows were all left on the last frame.
        let last = u32::MAX as usize - 1;
        let mut sheet = XSheet::default();
        sheet.set_tag(last - 2, Some(Tag::Key));
        sheet.set_tag(last - 1, Some(Tag::Breakdown));
        sheet.set_tag(last, Some(Tag::Inbetween));
        sheet.insert_rows(last - 2, 1);
        assert_eq!(sheet.tag(last - 1), Some(Tag::Key));
        assert_eq!(sheet.tag(last), Some(Tag::Breakdown));
        assert_eq!(sheet.rows.len(), 2);
        sheet.insert_rows(0, usize::from(u16::MAX));
        assert!(sheet.rows.is_empty());
    }

    #[test]
    fn tags_cycle_through_none() {
        let mut tag = None;
        let mut seen = Vec::new();
        for _ in 0..4 {
            tag = Tag::next(tag);
            seen.push(tag);
        }
        assert_eq!(
            seen,
            [
                Some(Tag::Key),
                Some(Tag::Breakdown),
                Some(Tag::Inbetween),
                None
            ]
        );
    }
}
