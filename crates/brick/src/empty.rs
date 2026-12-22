//! What a tab shows in the middle while it has nothing in it yet: Buddy, a
//! line saying so, and the button that takes the next step (U13).

use eframe::egui::{self, Align, Layout, RichText, Vec2};

use crate::direct::dim;
use crate::title_card;

/// How tall Buddy stands.
const BUDDY_HEIGHT: f32 = 72.0;
/// Space above Buddy, which it hops up into, as tall as its acts reach.
const HOP: f32 = 30.0;
/// Space between Buddy and the message.
const BUDDY_GAP: f32 = 18.0;
/// Space between the message and its detail, and before the buttons.
const DETAIL_GAP: f32 = 4.0;
const BUTTON_GAP: f32 = 14.0;
/// Text sizes of the message and its detail.
const MESSAGE_SIZE: f32 = 17.0;
const DETAIL_SIZE: f32 = 13.5;

/// Shows the empty state `id_salt` in the middle of the room left: the
/// `message`, a dimmer `detail` under it when it has any, and what `next`
/// adds under them, a row of buttons. Buddy stands above them, except where
/// there is no room for it.
pub(crate) fn show(
    ui: &mut egui::Ui,
    id_salt: &str,
    message: impl Into<String>,
    detail: impl Into<String>,
    next: impl FnOnce(&mut egui::Ui),
) {
    let detail = detail.into();
    let row = |ui: &egui::Ui, size: f32| {
        ui.fonts_mut(|fonts| fonts.row_height(&egui::FontId::proportional(size)))
    };
    let mut height = row(ui, MESSAGE_SIZE) + BUTTON_GAP + ui.spacing().interact_size.y;
    if !detail.is_empty() {
        height += DETAIL_GAP + row(ui, DETAIL_SIZE);
    }
    let with_buddy = HOP + BUDDY_HEIGHT + BUDDY_GAP + height;
    let room = ui.available_height();
    let buddy_fits = with_buddy <= room;
    if buddy_fits {
        height = with_buddy;
    }
    ui.with_layout(Layout::top_down(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.add_space(((room - height) / 2.0).max(0.0));
        if buddy_fits {
            ui.add_space(HOP);
            let size = title_card::buddy_size(BUDDY_HEIGHT);
            let (stand, _) = ui.allocate_exact_size(size, egui::Sense::hover());
            title_card::buddy_in_two_colors(ui, buddy_id(id_salt), stand.min, BUDDY_HEIGHT);
            ui.add_space(BUDDY_GAP);
        }
        ui.label(RichText::new(message).size(MESSAGE_SIZE));
        if !detail.is_empty() {
            ui.add_space(DETAIL_GAP);
            ui.label(dim(detail).size(DETAIL_SIZE));
        }
        ui.add_space(BUTTON_GAP);
        next(ui);
    });
}

/// The id the empty state `id_salt` keeps Buddy's hop under.
fn buddy_id(id_salt: &str) -> egui::Id {
    egui::Id::unique(("empty_state", id_salt))
}

/// Lays `add_contents` out as a row in the middle, going by how wide it was
/// last drawn, for an empty state with more than one button.
pub(crate) fn buttons(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
    let id = ui.scope_id().with("empty_state_buttons");
    let width = ui.data(|d| d.get_temp::<f32>(id));
    let size = Vec2::new(
        width.unwrap_or_else(|| ui.available_width()),
        ui.spacing().interact_size.y,
    );
    let drawn = ui
        .allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
            // Placed once how wide it is is known.
            if width.is_none() {
                ui.set_invisible();
            }
            add_contents(ui);
            ui.min_rect().width()
        })
        .inner;
    if width != Some(drawn) {
        ui.data_mut(|d| d.insert_temp(id, drawn));
        ui.ctx()
            .request_discard("the buttons are placed in the middle");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_test::{drawn, named};

    /// The empty state drawn in a window `height` points tall.
    fn shown(height: f32) -> (egui::Context, egui::FullOutput) {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut output = None;
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(800.0, height),
                )),
                ..Default::default()
            };
            let mut pass = ctx.run_ui(input, |ui| {
                show(ui, "test", "Nothing here", "Yet", |ui| {
                    buttons(ui, |ui| {
                        let _ = ui.button("One");
                        let _ = ui.button("Two");
                    });
                });
            });
            // No renderer takes the textures.
            pass.textures_delta.clear();
            output = Some(pass);
        }
        (ctx, output.unwrap())
    }

    #[test]
    fn buddy_and_the_next_step_are_in_the_middle() {
        let (ctx, output) = shown(600.0);
        let buddy = named(&ctx, &output, &t!("title-card-buddy")).rect;
        let one = named(&ctx, &output, "One").rect;
        let two = named(&ctx, &output, "Two").rect;
        assert!((buddy.center().x - 400.0).abs() < 1.0, "{buddy:?}");
        let middle = f32::midpoint(one.left(), two.right());
        assert!((middle - 400.0).abs() < 1.0, "{one:?} {two:?}");
        assert!((one.center().y - two.center().y).abs() < 0.5);
        // As much room above as below.
        let above = buddy.top() - HOP;
        let below = 600.0 - one.bottom();
        assert!((above - below).abs() < 4.0, "{above} {below}");
    }

    #[test]
    fn buddy_gives_way_where_there_is_no_room() {
        let (ctx, output) = shown(110.0);
        let all = drawn(&ctx, &output);
        assert!(all.iter().all(|d| d.name != t!("title-card-buddy")));
        let one = named(&ctx, &output, "One").rect;
        assert!(one.top() > 0.0 && one.bottom() < 110.0, "{one:?}");
    }
}
