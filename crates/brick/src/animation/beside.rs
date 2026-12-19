//! The panel beside the details of the Audio, Lighting, and MOCO tabs, and
//! beside the Cinematography tab's viewer: the X-sheet, with the row of the
//! tab's playhead marked and its frame numbers moving the playhead (AT48),
//! or the notes of the active take's scene, shot, and take in its place
//! (DT16). The X-sheet is the Animation tab's, edited as there, its changes
//! undone with the Animation tab's frame edits (AT44).

use eframe::egui;

use crate::keymap::{self, Command};
use crate::notes_panel::NotesPanel;
use brick_project::Project;

use super::xsheet::{XSHEET_WIDTHS, xsheet_frame};
use super::{AnimationTab, Shown, slid, switch_opacity, take_clips, take_key};

/// What the panel beside a tab's details shows (AT48, DT16).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SidePanel {
    #[default]
    None,
    XSheet,
    Notes,
}

impl SidePanel {
    /// Shows `side`, in the place of what is shown, or hides it when it is
    /// the one shown.
    pub fn toggle(&mut self, side: SidePanel) {
        *self = if *self == side { SidePanel::None } else { side };
    }

    /// Where its button is in the tab bar, from the left (U3).
    fn place(self) -> i8 {
        match self {
            SidePanel::None => 0,
            SidePanel::XSheet => 1,
            SidePanel::Notes => 2,
        }
    }
}

/// What the Animation tab keeps about the panel another tab shows beside
/// its details.
#[derive(Debug)]
pub(super) struct Host {
    /// Whether another tab is drawing the X-sheet, so a frame number
    /// clicked moves its playhead rather than the Animation tab's view.
    pub drawing: bool,
    /// The row whose frame number was clicked, for the playhead to go to.
    pub picked: Option<usize>,
    /// The panel's width as last drawn, so it is saved only once it stops
    /// changing, not while it slides in or out (AT26).
    pub drawn: f32,
    /// What the panel showed last, kept in it while it slides away.
    side_drawn: SidePanel,
    /// When one panel last took another's place, and the one it took it
    /// from, for it to slide and fade in (U12).
    switched: f64,
    from: SidePanel,
}

impl Default for Host {
    fn default() -> Self {
        Self {
            drawing: false,
            picked: None,
            drawn: 0.0,
            side_drawn: SidePanel::XSheet,
            switched: f64::NEG_INFINITY,
            from: SidePanel::XSheet,
        }
    }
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
        side: &mut SidePanel,
        errors: &mut Vec<String>,
    ) -> Option<usize> {
        let tab = &mut *self.tab;
        let notes = &mut *self.notes;
        let shown = *side;
        // One panel taking another's place, while the panel is open, slides
        // in from the side of its button and fades in, as a tab does (U12).
        let now = ui.input(|i| i.time);
        let host = &mut tab.beside;
        if shown != SidePanel::None && shown != host.side_drawn && host.drawn > 0.0 {
            host.switched = now;
            host.from = host.side_drawn;
        }
        if shown != SidePanel::None {
            host.side_drawn = shown;
        }
        let fade = switch_opacity(host.switched, now);
        let direction = f32::from((host.side_drawn.place() - host.from.place()).signum());
        let slide = direction * super::SIDEBAR_SLIDE * (1.0 - fade);
        if fade < 1.0 {
            ui.ctx().request_repaint();
        }
        let drawing = host.side_drawn;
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
        let open = shown != SidePanel::None;
        let mut still_open = open;
        tab.beside.drawing = true;
        let drawn =
            egui::Panel::show_switched(ui, &mut still_open, hidden, full, |ui, expanded| {
                if !expanded {
                    return;
                }
                ui.multiply_opacity(fade);
                slid(ui, slide, |ui| match drawing {
                    SidePanel::Notes => notes.contents(ui, project, errors),
                    _ => tab.xsheet_beside(ui, project, playhead, errors),
                });
            })
            .response
            .rect
            .width();
        tab.beside.drawing = false;
        // Dragged shut.
        if open && !still_open {
            *side = SidePanel::None;
        }
        if shown != SidePanel::XSheet {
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
