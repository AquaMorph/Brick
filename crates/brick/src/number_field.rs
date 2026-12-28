//! Which number field has the keyboard (K11): a linked pad is a number pad
//! while one does (CL3), and the plus key types its unit.

use eframe::egui::text::{CCursor, CCursorRange, CharIndex};
use eframe::egui::text_edit::TextEditState;
use eframe::egui::{self, Event, Id, Response, Role, output::OutputEvent};

#[derive(Clone, Copy, Default)]
struct Entry {
    /// The number field that last had the keyboard.
    field: Option<Id>,
    /// Whether plus was pressed in it and has yet to add or remove its unit.
    plus: bool,
}

fn entry<R>(ctx: &egui::Context, with: impl FnOnce(&mut Entry) -> R) -> R {
    let id = Id::unique("number_field");
    ctx.data_mut(|data| with(data.get_temp_mut_or_default(id)))
}

/// Makes a text field one for a number. A [`egui::DragValue`] is one without
/// this.
pub fn mark(field: &Response) {
    if field.has_focus() {
        entry(&field.ctx, |entry| entry.field = Some(field.id));
    }
}

/// Whether a number field has the keyboard, once the window is drawn.
pub fn has_keyboard(ctx: &egui::Context) -> bool {
    // egui says what kind of field gets the keyboard only as it does, by a
    // click or by Tab.
    let value = ctx.output(|output| {
        output.events.iter().any(|event| {
            matches!(event, OutputEvent::Clicked(info) | OutputEvent::FocusGained(info)
                if info.role == Role::SpinButton)
        })
    });
    let focused = ctx.memory(egui::Memory::focused);
    entry(ctx, |entry| {
        if value {
            entry.field = focused;
        }
        focused.is_some() && entry.field == focused
    })
}

/// Takes the plus key from a number field with the keyboard, which would make
/// what is typed no number, for [`toggle_unit`]. Called before the window is
/// drawn.
pub fn take_plus(ctx: &egui::Context) {
    let focused = ctx.memory(egui::Memory::focused);
    let typing = focused.is_some() && entry(ctx, |entry| entry.field) == focused;
    let mut plus = false;
    if typing {
        ctx.input_mut(|input| {
            input.events.retain(|event| {
                let is_plus = matches!(event, Event::Text(text) if text == "+");
                plus ^= is_plus;
                !is_plus
            });
        });
    }
    entry(ctx, |entry| entry.plus = plus);
}

/// Adds `unit` to the end of the `text` of `field`, or removes it, if plus was
/// pressed in it. Called before the field is drawn.
pub fn toggle_unit(ctx: &egui::Context, field: Id, text: &mut String, unit: &str) {
    let pressed = entry(ctx, |entry| {
        entry.field == Some(field) && std::mem::take(&mut entry.plus)
    });
    if !pressed {
        return;
    }
    let number = text.trim_end();
    *text = match number.strip_suffix(unit) {
        Some(number) => number.trim_end().to_owned(),
        None => {
            after_unit(ctx, field, number, unit);
            format!("{number}{unit}")
        }
    };
}

/// Moves the cursor from the end of `number` to after the unit added there,
/// so Backspace removes the unit first.
fn after_unit(ctx: &egui::Context, field: Id, number: &str, unit: &str) {
    let Some(mut state) = TextEditState::load(ctx, field) else {
        return;
    };
    let end = number.chars().count();
    let at_end = |range: CCursorRange| range.is_empty() && range.primary.index == CharIndex(end);
    if end > 0 && state.cursor.char_range().is_some_and(at_end) {
        let last = CCursor::new(end + unit.chars().count());
        state.cursor.set_char_range(Some(CCursorRange::one(last)));
        state.store(ctx, field);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_test;

    /// K11: a value that is dragged is a number field while it is typed in,
    /// and plus leaves what is typed a number. A name is not one.
    #[test]
    fn a_dragged_value_is_a_number_field_and_a_name_is_not() {
        let ctx = ui_test::context();
        let (mut value, mut name) = (3, String::new());
        let mut pass = |events: Vec<Event>| {
            let (mut fields, mut number) = (Vec::new(), false);
            let input = ui_test::input(egui::vec2(400.0, 200.0), events);
            let _ = ui_test::run(&ctx, input, |ui| {
                take_plus(ui.ctx());
                fields = vec![
                    ui.add(egui::DragValue::new(&mut value)).rect.center(),
                    ui.text_edit_singleline(&mut name).rect.center(),
                ];
                number = has_keyboard(ui.ctx());
            });
            (fields, number, value, name.clone())
        };
        let (fields, number, ..) = pass(vec![]);
        assert!(!number);
        for events in ui_test::click(fields[0]) {
            pass(events);
        }
        assert!(pass(vec![]).1);
        pass(vec![Event::Text("7".into()), Event::Text("+".into())]);
        let (_, number, value, _) = pass(vec![Event::Text("5".into())]);
        assert!(number);
        assert_eq!(value, 75);
        for events in ui_test::click(fields[1]) {
            pass(events);
        }
        let (_, number, _, name) = pass(vec![Event::Text("+".into())]);
        assert!(!number);
        assert_eq!(name, "+");
        // Back to the value by Tab.
        pass(vec![Event::Key {
            key: egui::Key::Tab,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::SHIFT,
        }]);
        assert!(pass(vec![]).1);
    }
}
