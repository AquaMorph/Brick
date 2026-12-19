//! The X-sheet on the Audio, Lighting, and MOCO tabs: beside their details,
//! with the row of their playhead marked, and its frame numbers moving the
//! playhead (AT48). It is the Animation tab's X-sheet, edited as there, its
//! changes undone with the Animation tab's frame edits (AT44).

use eframe::egui;

use crate::keymap::{self, Command};
use brick_project::Project;

use super::xsheet::{XSHEET_WIDTHS, xsheet_frame};
use super::{AnimationTab, Shown, take_clips, take_key};

/// What the Animation tab keeps about the X-sheet another tab shows.
#[derive(Debug, Default)]
pub(super) struct Host {
    /// Whether another tab is drawing the X-sheet, so a frame number
    /// clicked moves its playhead rather than the Animation tab's view.
    pub drawing: bool,
    /// The row whose frame number was clicked, for the playhead to go to.
    pub picked: Option<usize>,
    /// The X-sheet's width as last drawn, so it is saved only once it stops
    /// changing, not while it slides in or out (AT26).
    pub drawn: f32,
}

/// The X-sheet as another tab shows it, at the X-sheet's width, which it
/// shares with the Animation tab (AT26, AT48).
pub struct Beside<'a> {
    tab: &'a mut AnimationTab,
    width: &'a mut u16,
}

impl<'a> Beside<'a> {
    pub fn new(tab: &'a mut AnimationTab, width: &'a mut u16) -> Self {
        Self { tab, width }
    }

    /// Draws the X-sheet at the right of what is left of `ui`, under `id`,
    /// sliding in and out as `shown` changes, with the row at `playhead`
    /// marked and kept in sight. Dragged shut, it is hidden. Returns the row
    /// whose frame number was clicked, for the playhead to go to.
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        id: &str,
        project: &mut Project,
        playhead: usize,
        shown: &mut bool,
        errors: &mut Vec<String>,
    ) -> Option<usize> {
        let tab = &mut *self.tab;
        let hidden = egui::Panel::right(egui::IdSalt::new((id, "hidden")))
            .resizable(false)
            .show_separator_line(false)
            .exact_size(0.0)
            .frame(egui::Frame::NONE);
        // It can be dragged wider by its left edge, as on the Animation tab
        // (AT26).
        let widths = f32::from(*XSHEET_WIDTHS.start())..=f32::from(*XSHEET_WIDTHS.end());
        let full = egui::Panel::right(egui::IdSalt::new(id))
            .resizable(true)
            .default_size(f32::from(*self.width))
            .size_range(widths.clone())
            .frame(xsheet_frame());
        let open = *shown;
        let mut still_open = open;
        tab.beside.drawing = true;
        let drawn =
            egui::Panel::show_switched(ui, &mut still_open, hidden, full, |ui, expanded| {
                if expanded {
                    tab.xsheet_beside(ui, project, playhead, errors);
                }
            })
            .response
            .rect
            .width();
        tab.beside.drawing = false;
        // Dragged shut.
        if open && !still_open {
            *shown = false;
        }
        if !open {
            tab.reset_xsheet();
            tab.stop_xsheet();
        }
        // The width is saved once the pointer is let go and the panel has
        // stopped sliding.
        let settled = drawn == tab.beside.drawn && !ui.input(|i| i.pointer.any_down());
        if open && settled && widths.contains(&drawn) {
            // In range, so the cast cannot overflow.
            *self.width = drawn.round() as u16;
        }
        tab.beside.drawn = drawn;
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
        if key != self.take {
            self.reset(key);
        }
        if std::mem::take(&mut self.xsheet_clear) {
            self.clear_xsheet_selection(ui.ctx(), project, take, errors);
        }
        self.xsheet(ui, project, take, Shown::Frame(playhead), errors);
    }
}
