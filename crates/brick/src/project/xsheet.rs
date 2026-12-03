//! A shot's X-sheet: its plan, frame by frame, saved in `shot.conf` (AT23,
//! P12).

use serde::{Deserialize, Serialize};

/// A column of the X-sheet to write in (AT23).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Column {
    /// What moves on the frame.
    Action,
    /// The sounds of the dialogue spoken on the frame.
    Dialogue,
    /// Camera moves and other instructions.
    Camera,
}

impl Column {
    /// The columns from left to right.
    pub const ALL: [Column; 3] = [Column::Action, Column::Dialogue, Column::Camera];

    /// The column after this one, or before it with `back`, if there is one.
    pub fn beside(self, back: bool) -> Option<Column> {
        let at = Self::ALL.iter().position(|&c| c == self)?;
        if back {
            at.checked_sub(1).map(|at| Self::ALL[at])
        } else {
            Self::ALL.get(at + 1).copied()
        }
    }
}

/// A row written in, by its frame number.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Row {
    /// One based frame number.
    frame: u32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    action: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    dialogue: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    camera: String,
}

impl Row {
    fn cell(&self, column: Column) -> &String {
        match column {
            Column::Action => &self.action,
            Column::Dialogue => &self.dialogue,
            Column::Camera => &self.camera,
        }
    }

    fn cell_mut(&mut self, column: Column) -> &mut String {
        match column {
            Column::Action => &mut self.action,
            Column::Dialogue => &mut self.dialogue,
            Column::Camera => &mut self.camera,
        }
    }

    fn is_empty(&self) -> bool {
        Column::ALL.iter().all(|&c| self.cell(c).is_empty())
    }
}

/// The plan of a shot, frame by frame (AT23). What is written stays on its
/// frame number whatever happens to a take's frames.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct XSheet {
    /// The planned length of the shot, in frames.
    #[serde(default, skip_serializing_if = "is_zero")]
    length: u32,
    /// The rows written in, by frame number, with no row left empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    rows: Vec<Row>,
}

fn is_zero(value: &u32) -> bool {
    *value == 0
}

impl XSheet {
    /// Whether nothing is planned, so `shot.conf` leaves it out.
    pub fn is_empty(&self) -> bool {
        self.length == 0 && self.rows.is_empty()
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
    pub fn cell(&self, index: usize, column: Column) -> &str {
        self.row(index).map_or("", |row| row.cell(column))
    }

    /// Writes `text` in a cell, without its spaces at either end (AT25).
    pub fn set_cell(&mut self, index: usize, column: Column, text: &str) {
        let Ok(frame) = u32::try_from(index + 1) else {
            return;
        };
        let text = text.trim();
        let at = self.rows.binary_search_by_key(&frame, |row| row.frame);
        let at = match at {
            Ok(at) => at,
            Err(_) if text.is_empty() => return,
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
        text.clone_into(self.rows[at].cell_mut(column));
        if self.rows[at].is_empty() {
            self.rows.remove(at);
        }
    }

    /// How many rows reach the last row written in.
    pub fn written(&self) -> usize {
        self.rows.last().map_or(0, |row| row.frame as usize)
    }

    /// Puts the rows in frame order and drops empty ones, as a file edited by
    /// hand may leave them.
    pub(super) fn tidy(&mut self) {
        self.rows.retain(|row| row.frame > 0 && !row.is_empty());
        self.rows.sort_by_key(|row| row.frame);
        self.rows.dedup_by_key(|row| row.frame);
    }

    fn row(&self, index: usize) -> Option<&Row> {
        let frame = u32::try_from(index + 1).ok()?;
        let at = self
            .rows
            .binary_search_by_key(&frame, |row| row.frame)
            .ok()?;
        Some(&self.rows[at])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cells_are_kept_by_frame_and_trimmed() {
        let mut sheet = XSheet::default();
        assert!(sheet.is_empty());
        sheet.set_cell(11, Column::Action, "  lift the arm ");
        sheet.set_cell(2, Column::Dialogue, "AH");
        assert_eq!(sheet.cell(11, Column::Action), "lift the arm");
        assert_eq!(sheet.cell(2, Column::Dialogue), "AH");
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
    }

    #[test]
    fn columns_step_left_and_right() {
        assert_eq!(Column::Action.beside(false), Some(Column::Dialogue));
        assert_eq!(Column::Camera.beside(false), None);
        assert_eq!(Column::Dialogue.beside(true), Some(Column::Action));
        assert_eq!(Column::Action.beside(true), None);
    }

    #[test]
    fn saved_as_rows_by_frame_number() {
        let mut sheet = XSheet::default();
        sheet.set_length(48);
        sheet.set_cell(0, Column::Action, "start walk");
        sheet.set_cell(23, Column::Dialogue, "OO");
        let text = toml::to_string(&sheet).unwrap();
        assert_eq!(
            text,
            "length = 48\n\n[[rows]]\nframe = 1\naction = \"start walk\"\n\n\
             [[rows]]\nframe = 24\ndialogue = \"OO\"\n"
        );
        let read: XSheet = toml::from_str(&text).unwrap();
        assert_eq!(read, sheet);
    }

    #[test]
    fn hand_edited_rows_are_tidied() {
        let mut sheet: XSheet = toml::from_str(
            "[[rows]]\nframe = 9\naction = \"b\"\n\
             [[rows]]\nframe = 2\naction = \"a\"\n\
             [[rows]]\nframe = 5\n\
             [[rows]]\nframe = 0\ncamera = \"x\"\n",
        )
        .unwrap();
        sheet.tidy();
        assert_eq!(sheet.cell(1, Column::Action), "a");
        assert_eq!(sheet.cell(8, Column::Action), "b");
        assert_eq!(sheet.written(), 9);
        assert_eq!(sheet.rows.len(), 2);
    }
}
