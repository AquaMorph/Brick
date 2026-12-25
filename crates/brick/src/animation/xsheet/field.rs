//! The text field a cell (AT25) or a column's title (AT27) is edited in.

use eframe::egui::{self, Align2, FontId, Key, Modifiers, Rect, Stroke, Vec2};

use super::{CELL_FONT, CELL_PADDING};
use crate::theme;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Field {
    text: String,
    /// What was there before, put back by Escape.
    original: String,
    /// The field still has to take the keyboard focus.
    pub(super) focus: bool,
}

/// How a field was left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Left {
    Enter,
    Escape,
    Tab,
    BackTab,
    /// By a click somewhere else.
    Elsewhere,
}

/// What was done in a field in one frame.
pub(super) struct Done {
    /// The text to save, if it changed: as typed, or after Escape as it was.
    pub(super) typed: Option<String>,
    pub(super) left: Option<Left>,
}

impl Field {
    pub(super) fn new(text: &str) -> Self {
        Self {
            text: text.to_owned(),
            original: text.to_owned(),
            focus: true,
        }
    }

    /// Draws the field in `rect`, with `hint` in it while it is empty.
    pub(super) fn show(&mut self, ui: &mut egui::Ui, id: egui::Id, rect: Rect, hint: &str) -> Done {
        let just_focused = std::mem::take(&mut self.focus);
        // The keys that leave the field, taken before it sees them, once it
        // has been shown. egui lets go of the focus as Escape is pressed, so
        // Escape is read whatever has the focus. Shift+Tab goes first, as
        // Tab alone matches it too.
        let keys = [
            (Modifiers::SHIFT, Key::Tab, Left::BackTab),
            (Modifiers::NONE, Key::Tab, Left::Tab),
            (Modifiers::NONE, Key::Enter, Left::Enter),
            (Modifiers::NONE, Key::Escape, Left::Escape),
        ];
        let mut left = None;
        if !just_focused {
            ui.input_mut(|input| {
                for (modifiers, key, by) in keys {
                    // Shift+Tab wins over a Tab in the same frame.
                    let back = by == Left::Tab && left == Some(Left::BackTab);
                    if input.consume_key(modifiers, key) && !back {
                        left = Some(by);
                    }
                }
            });
        }
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, theme::surface());
        painter.rect_stroke(
            rect.shrink(0.5),
            0.0,
            Stroke::new(1.0, theme::brick()),
            egui::StrokeKind::Inside,
        );
        let field = egui::TextEdit::singleline(&mut self.text)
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
        } else if left.is_none() && !response.has_focus() {
            left = Some(Left::Elsewhere);
        }
        let typed = if left == Some(Left::Escape) {
            Some(self.original.clone())
        } else {
            response.changed().then(|| self.text.clone())
        };
        Done { typed, left }
    }
}
