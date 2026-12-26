//! The panel beside the details of the Audio, Lighting, and MOCO tabs, and
//! beside the Cinematography tab's viewer: the X-sheet, with the row of the
//! tab's playhead marked and its frame numbers moving the playhead (AT48),
//! or the notes of the active take's scene, shot, and take in its place
//! (DT16). The X-sheet is the Animation tab's, edited as there, its changes
//! undone with the Animation tab's frame edits (AT44).

use eframe::egui;

use crate::keymap::{self, Command, take_clips};
use crate::notes_panel::NotesPanel;
use brick_project::Project;

use super::sidebar::{PanelSlide, Sidebar};
use super::{AnimationTab, Shown};
use brick_edit::take_key;

/// What the Animation tab keeps about the panel another tab shows beside
/// its details.
#[derive(Debug, Default)]
pub(super) struct Host {
    /// Whether another tab is drawing the X-sheet, so a frame number
    /// clicked moves its playhead rather than the Animation tab's view.
    pub drawing: bool,
    /// The row whose frame number was clicked, for the playhead to go to.
    pub picked: Option<usize>,
    slide: PanelSlide,
}

/// The panel beside another tab's details, at the X-sheet's width, which
/// it shares with the Animation tab (AT26, AT48, DT16).
pub struct Beside<'a> {
    tab: &'a mut AnimationTab,
    width: &'a mut u16,
    notes: &'a mut NotesPanel,
}

impl<'a> Beside<'a> {
    pub fn new(tab: &'a mut AnimationTab, width: &'a mut u16, notes: &'a mut NotesPanel) -> Self {
        Self { tab, width, notes }
    }

    /// Draws the panel at the right of what is left of `ui`, under `id`,
    /// showing `side` and sliding in and out as it changes, with the
    /// X-sheet's row at `playhead` marked and kept in sight. Dragged shut,
    /// it is hidden. Returns the row whose frame number was clicked, for
    /// the playhead to go to.
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        id: &str,
        project: &mut Project,
        playhead: usize,
        side: &mut Sidebar,
        errors: &mut Vec<String>,
    ) -> Option<usize> {
        let tab = &mut *self.tab;
        let notes = &mut *self.notes;
        let shown = *side;
        let mut slide = std::mem::take(&mut tab.beside.slide);
        tab.beside.drawing = true;
        let shut = slide.show(ui, id, shown, self.width, |ui, drawing| match drawing {
            Sidebar::Notes => notes.contents(ui, project, errors),
            _ => tab.xsheet_beside(ui, project, playhead, errors),
        });
        tab.beside.drawing = false;
        tab.beside.slide = slide;
        if shut {
            *side = Sidebar::None;
        }
        if shown != Sidebar::XSheet {
            tab.reset_xsheet();
            tab.stop_xsheet();
        }
        tab.beside.picked.take()
    }
}

impl AnimationTab {
    /// Reads, before the tab showing the X-sheet beside its details does,
    /// the keys the X-sheet takes from it while it has a selection: the
    /// clipboard's, the tab's `remove` shortcut, which clears the selected
    /// cells, and its `deselect` shortcut, which lets go of them (AT40,
    /// AT48).
    pub fn read_xsheet_keys(&mut self, ctx: &egui::Context, remove: Command, deselect: Command) {
        if !self.xsheet_selected()
            || ctx.text_edit_focused()
            || self.editing_xsheet()
            || egui::Popup::is_any_open(ctx)
        {
            return;
        }
        let keymap = keymap::current(ctx);
        let (found, clips) = ctx.input_mut(|input| {
            let found =
                keymap.consume(input, |command, _| command == remove || command == deselect);
            (found, take_clips(input))
        });
        self.xsheet_clips.extend(clips);
        for (command, _) in found {
            if command == remove {
                self.xsheet_clear = true;
            } else {
                self.deselect_xsheet();
            }
        }
    }

    /// The X-sheet of the active take's shot, with the row at `playhead`
    /// marked (AT48).
    fn xsheet_beside(
        &mut self,
        ui: &mut egui::Ui,
        project: &mut Project,
        playhead: usize,
        errors: &mut Vec<String>,
    ) {
        let Some(take) = project.active() else {
            return;
        };
        let key = take_key(project, take);
        if key != self.editor.take() {
            self.reset(key);
        }
        if std::mem::take(&mut self.xsheet_clear) {
            self.clear_xsheet_selection(ui.ctx(), project, take, errors);
        }
        self.xsheet(ui, project, take, Shown::Frame(playhead), errors);
    }
}
