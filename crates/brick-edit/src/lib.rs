//! Editing the active take: removing, holding, and moving frames with their
//! holds, capturing one again in its place, where the next capture goes, and
//! undoing and redoing all of it with the changes to the shot's drawings and
//! X-sheet (AT10, AT11, AT13, AT22, AT36, AT44, AT47). Each edit is saved in
//! the project at once, and says what it changed for the Animation tab to
//! show.

#[macro_use]
extern crate brick_i18n;

use brick_project::{Drawings, Project, ShotKey, TakeId, XSheet};

mod history;
mod replace;

use history::History;
use replace::Replace;
pub use replace::Replaces;

/// Identifies a take by its shot's key and its take number, which stay the
/// same while shots are renamed or reordered.
pub type TakeKey = (ShotKey, u32);

/// The key of `take`, or `None` when its shot is not in the project.
pub fn take_key(project: &Project, take: TakeId) -> Option<TakeKey> {
    Some((project.shot(take.shot_id())?.key(), take.take))
}

/// How many frames `take` has, holds included.
pub fn frame_count(project: &Project, take: TakeId) -> usize {
    project.take(take).map_or(0, |t| t.frames().len())
}

/// The take's frame order, holds included.
fn frames_of(project: &Project, take: TakeId) -> Vec<u32> {
    project
        .take(take)
        .map_or_else(Vec::new, |t| t.frames().to_vec())
}

/// What an edit changed.
#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    /// Nothing, as there was nothing to do or it could not be undone.
    None,
    /// Nothing, as the changed frame order could not be saved.
    Unsaved,
    /// The take's frames.
    Frames(Show),
    /// The shot's drawings, to these (AT36).
    Drawings(Drawings),
    /// The shot's X-sheet (AT44).
    XSheet { from: Box<XSheet>, to: Box<XSheet> },
}

/// What the viewer shows after an edit to the frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Show {
    /// What it did before.
    Same,
    /// The frame at this timeline position.
    Frame(usize),
    Live,
}

/// The edits to one take, with the capture point they move.
#[derive(Default)]
pub struct Editor {
    /// The take everything below belongs to.
    take: Option<TakeKey>,
    /// Where the next capture is inserted. `None` is the end (AT13).
    capture_at: Option<usize>,
    /// A frame being captured again in its place (AT47).
    replacing: Option<Replace>,
    history: History,
}

impl Editor {
    /// Starts on `take`, with nothing to undo and the capture point at its
    /// end.
    pub fn new(take: Option<TakeKey>) -> Self {
        Self {
            take,
            ..Self::default()
        }
    }

    /// The take edited.
    pub fn take(&self) -> Option<TakeKey> {
        self.take
    }

    /// The timeline position the next capture is inserted at, or `None` for
    /// the end (AT13).
    pub fn capture_at(&self) -> Option<usize> {
        self.capture_at
    }

    pub fn set_capture_at(&mut self, at: Option<usize>) {
        self.capture_at = at;
    }

    /// Where the next capture goes in a take of `len` frames (AT13).
    pub fn capture_point(&self, len: usize) -> usize {
        self.capture_at.map_or(len, |at| at.min(len))
    }

    /// Keeps the capture point inside a take of `len` frames.
    pub fn clamp(&mut self, len: usize) {
        if self.capture_at.is_some_and(|at| at >= len) {
            self.capture_at = None;
        }
    }
}
