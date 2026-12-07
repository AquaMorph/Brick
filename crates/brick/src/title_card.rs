//! The brick red title card About Brick (F16) and the project picker (P2)
//! open on: Buddy beside the wordmark, as in the horizontal lockup
//! (`docs/branding.md`), above the byline. Buddy hops when the card is shown
//! and whenever it is clicked.

use std::time::Duration;

use eframe::egui::{
    self, Color32, CornerRadius, FontId, Label, Layout, Margin, Pos2, Rect, RichText, Role, Sense,
    TextureHandle, UiBuilder, Vec2, WidgetInfo, emath::GuiRounding,
};

use crate::lockup::Lockup;
use crate::{icon, theme};

/// How tall Buddy stands on the card.
const BUDDY_HEIGHT: f32 = 80.0;
/// Space above Buddy, which it hops up into.
const TOP: f32 = 34.0;
/// Space between the lockup and the byline.
const BYLINE_GAP: f32 = 16.0;
/// Space below the byline.
const BOTTOM: f32 = 26.0;
const BYLINE_SIZE: f32 = 17.0;

/// Drawings a second Buddy hops at: on twos at 24 frames a second, as stop
/// motion is often animated.
const HOP_RATE: f64 = 12.0;
/// How high Buddy is in each drawing of a hop, as a share of its height: up
/// and down a parabola, then a little bounce as it lands.
const HOP: [f32; 9] = [0.0, 0.14, 0.22, 0.25, 0.22, 0.14, 0.0, 0.05, 0.0];
/// Seconds after the card is shown that Buddy hops to say hello.
const GREETING: f64 = 0.4;
/// How strongly the drawings before the one shown show around it while Buddy
/// hops, newest first: two onion skins, as strong as the Animation tab first
/// shows them (AT8).
const ONION_SKINS: [f32; 2] = [0.5, 0.3];

/// The frame of a window that opens on the card: a window's, with no margin,
/// so the card reaches its edges.
pub fn frame(ctx: &egui::Context) -> egui::Frame {
    egui::Frame::window(&ctx.global_style()).inner_margin(Margin::ZERO)
}

/// Shows the card across the top of a window drawn with [`frame`].
/// `id_salt` tells cards shown at the same time apart, so each Buddy hops on
/// its own.
pub fn show(ui: &mut egui::Ui, id_salt: &str) {
    let width = ui.available_width();
    let byline = RichText::new(t!("title-card-byline"))
        .size(BYLINE_SIZE)
        .color(theme::on_brick());
    let byline_height = ui.fonts_mut(|fonts| fonts.row_height(&FontId::proportional(BYLINE_SIZE)));
    let lockup = Lockup::get();
    // Points to a unit of the lockup.
    let scale = lockup.map_or(0.0, |lockup| BUDDY_HEIGHT / lockup.buddy().height());
    let lockup_size = lockup.map_or(Vec2::ZERO, |lockup| lockup.size() * scale);
    let height = TOP + lockup_size.y + BYLINE_GAP + byline_height + BOTTOM;
    let (card, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    // Screen readers are told the name the wordmark shows.
    response.widget_info(|| WidgetInfo::labeled(Role::Image, true, t!("app-name")));

    // Rounded at the top as the window is, inside its border.
    let window = ui.visuals().window_corner_radius;
    let border = ui.visuals().window_stroke.width.round() as u8;
    let corners = CornerRadius {
        nw: window.nw.saturating_sub(border),
        ne: window.ne.saturating_sub(border),
        sw: 0,
        se: 0,
    };
    ui.painter().rect_filled(card, corners, theme::brick());
    let line = Rect::from_x_y_ranges(
        card.x_range(),
        card.bottom() - BOTTOM - byline_height..=card.bottom() - BOTTOM,
    );
    // A child of its own, so what follows still goes below the whole card.
    let layout = Layout::centered_and_justified(egui::Direction::TopDown);
    ui.new_child(UiBuilder::new().max_rect(line).layout(layout))
        .add(Label::new(byline).selectable(false));

    if let Some(lockup) = lockup {
        let origin = Pos2::new(card.center().x - lockup_size.x / 2.0, card.top() + TOP);
        paint_lockup(ui, card_id(id_salt), lockup, origin, scale);
    }
}

/// The id a card shown with `id_salt` keeps Buddy's hop under.
fn card_id(id_salt: &str) -> egui::Id {
    egui::Id::unique(("title_card", id_salt))
}

/// Paints Buddy and the wordmark beside it, `origin` being the top left of
/// the lockup and `scale` the points to a unit of it. Buddy hops when the
/// card is shown and when it is clicked.
fn paint_lockup(ui: &mut egui::Ui, id: egui::Id, lockup: &Lockup, origin: Pos2, scale: f32) {
    let ctx = ui.ctx().clone();
    let pixels_per_point = ctx.pixels_per_point();
    let textures = textures(&ctx, lockup, scale * pixels_per_point);
    // Each texture is drawn a pixel to a pixel, so it stays sharp.
    let place = |at: Rect, texture: &TextureHandle| {
        let min = (origin + at.min.to_vec2() * scale).round_to_pixels(pixels_per_point);
        Rect::from_min_size(min, texture.resolution_vec2() / pixels_per_point)
    };
    let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    let color = theme::on_brick();
    let painter = ui.painter().clone();
    let wordmark = place(lockup.wordmark(), &textures.wordmark);
    painter.image(textures.wordmark.id(), wordmark, uv, color);

    let standing = place(lockup.buddy(), &textures.buddy);
    let response = ui
        .interact(standing, id.with("buddy"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, t!("title-card-buddy")));
    let now = ui.input(|i| i.time);
    let elapsed = now - hop_start(&ctx, id, now, response.clicked());
    if let Some(wait) = next_drawing(elapsed) {
        ctx.request_repaint_after(Duration::from_secs_f64(wait));
    }
    let drawings = drawings(elapsed);
    let shown = drawings.len() - 1;
    for (i, (height, opacity)) in drawings.into_iter().enumerate() {
        let lift = Vec2::new(0.0, -height * standing.height()).round_to_pixels(pixels_per_point);
        let at = standing.translate(lift);
        if i == shown {
            // Solid, so the onion skins show only around it.
            painter.image(textures.silhouette.id(), at, uv, theme::brick());
        }
        painter.image(textures.buddy.id(), at, uv, color.gamma_multiply(opacity));
    }
}

/// When Buddy's hop starts, in seconds of `egui::InputState::time`, and the
/// pass the card was last shown in, kept under the card's id.
#[derive(Debug, Clone, Copy)]
struct Hop {
    start: f64,
    pass: u64,
}

/// When the hop of the Buddy on the card with `id` starts, as the card is
/// shown `now`: a moment after the card is shown, having not been shown in
/// the pass before, and when Buddy is `clicked` while it is not hopping.
fn hop_start(ctx: &egui::Context, id: egui::Id, now: f64, clicked: bool) -> f64 {
    let pass = ctx.cumulative_pass_nr();
    let shown = ctx
        .data(|d| d.get_temp::<Hop>(id))
        .filter(|hop| hop.pass + 1 >= pass);
    let mut start = shown.map_or(now + GREETING, |hop| hop.start);
    if clicked && drawing(now - start).is_none() {
        start = now;
    }
    ctx.data_mut(|d| d.insert_temp(id, Hop { start, pass }));
    start
}

/// The drawings of Buddy to paint `elapsed` seconds after its hop starts,
/// oldest first and ending with the one shown: how high each is, as a share
/// of Buddy's height, and how strongly it shows.
fn drawings(elapsed: f64) -> Vec<(f32, f32)> {
    let Some(shown) = drawing(elapsed) else {
        return vec![(0.0, 1.0)];
    };
    let mut drawings: Vec<(f32, f32)> = ONION_SKINS
        .iter()
        .enumerate()
        .rev()
        .filter_map(|(age, &opacity)| Some((HOP[shown.checked_sub(age + 1)?], opacity)))
        .collect();
    drawings.push((HOP[shown], 1.0));
    drawings
}

/// The drawing of a hop shown `elapsed` seconds after it starts, held until
/// the next is due, or `None` before the hop starts and once it is over.
fn drawing(elapsed: f64) -> Option<usize> {
    if elapsed < 0.0 {
        return None;
    }
    let drawing = (elapsed * HOP_RATE) as usize;
    (drawing < HOP.len()).then_some(drawing)
}

/// Seconds from `elapsed` until another drawing is shown, or `None` once the
/// hop is over.
fn next_drawing(elapsed: f64) -> Option<f64> {
    if elapsed < 0.0 {
        return Some(-elapsed);
    }
    let shown = drawing(elapsed)?;
    Some(((shown + 1) as f64 / HOP_RATE - elapsed).max(0.0))
}

/// Buddy, its silhouette, and the wordmark, as white textures to be tinted.
#[derive(Clone)]
struct Textures {
    buddy: TextureHandle,
    silhouette: TextureHandle,
    wordmark: TextureHandle,
}

/// The textures at `pixels` pixels to a unit of the lockup, made again only
/// when that changes, as it does on a display of another scale (U4) or at
/// another UI scale (U10). Every card shares them.
fn textures(ctx: &egui::Context, lockup: &Lockup, pixels: f32) -> Textures {
    let id = egui::Id::unique("title_card_lockup");
    let made = ctx.data(|d| d.get_temp::<(u32, Textures)>(id));
    if let Some((size, textures)) = made
        && size == pixels.to_bits()
    {
        return textures;
    }
    let textures = Textures {
        buddy: white(ctx, "title_card_buddy", icon::buddy_coverage(pixels, true)),
        silhouette: white(
            ctx,
            "title_card_silhouette",
            icon::buddy_coverage(pixels, false),
        ),
        wordmark: white(ctx, "title_card_wordmark", lockup.wordmark_coverage(pixels)),
    };
    ctx.data_mut(|d| d.insert_temp(id, (pixels.to_bits(), textures.clone())));
    textures
}

/// A white texture covering each pixel as much as `coverage` says, to be
/// tinted any color.
fn white(
    ctx: &egui::Context,
    name: &str,
    (width, height, coverage): (usize, usize, Vec<u8>),
) -> TextureHandle {
    let pixels = coverage
        .into_iter()
        .map(Color32::from_white_alpha)
        .collect();
    let image = egui::ColorImage::new([width, height], pixels);
    ctx.load_texture(name, image, egui::TextureOptions::LINEAR)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_test::{click, named};

    #[test]
    fn hops_on_twos_and_then_stands_still() {
        assert_eq!(drawing(-0.1), None);
        assert_eq!(drawing(0.0), Some(0));
        // Each drawing is held for a twelfth of a second.
        assert_eq!(drawing(0.08), Some(0));
        assert_eq!(drawing(0.09), Some(1));
        assert_eq!(drawing(0.7), Some(8));
        assert_eq!(drawing(HOP.len() as f64 / HOP_RATE), None);
        // It leaves from where Buddy stands and lands there again.
        assert_eq!(HOP[0], 0.0);
        assert_eq!(HOP[HOP.len() - 1], 0.0);
        // The program is painted again as each drawing is due, and then
        // left alone.
        assert_eq!(next_drawing(-0.25), Some(0.25));
        assert!((next_drawing(0.05).unwrap() - (1.0 / HOP_RATE - 0.05)).abs() < 1e-9);
        assert_eq!(next_drawing(1.0), None);
    }

    /// A context that tells screen readers what it draws, as the tests find
    /// Buddy by its name.
    fn context() -> egui::Context {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        ctx
    }

    /// A pass at `time` with the events given, showing the cards named in
    /// `cards`.
    fn pass(
        ctx: &egui::Context,
        time: f64,
        events: Vec<egui::Event>,
        cards: &[&str],
    ) -> egui::FullOutput {
        let input = egui::RawInput {
            time: Some(time),
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            for card in cards {
                show(ui, card);
            }
        });
        // No renderer takes the textures.
        output.textures_delta.clear();
        output
    }

    /// The drawings of the Buddy on `card` painted at `time`, oldest first.
    fn drawn_at(ctx: &egui::Context, card: &str, time: f64) -> Vec<(f32, f32)> {
        let hop = ctx.data(|d| d.get_temp::<Hop>(card_id(card)));
        drawings(time - hop.expect("the card was shown").start)
    }

    /// Partway through the `n`th drawing of a hop that starts at `start`.
    fn during(start: f64, n: usize) -> f64 {
        start + (n as f64 + 0.5) / HOP_RATE
    }

    #[test]
    fn says_hello_when_the_card_is_shown() {
        let ctx = context();
        pass(&ctx, 1.0, Vec::new(), &["about"]);
        assert_eq!(drawn_at(&ctx, "about", 1.0), [(0.0, 1.0)]);
        let hopping = drawn_at(&ctx, "about", during(1.0 + GREETING, 3));
        // The two drawings before it show as onion skins, the older fainter.
        assert_eq!(hopping, [(HOP[1], 0.3), (HOP[2], 0.5), (HOP[3], 1.0)]);
        pass(&ctx, 3.0, Vec::new(), &["about"]);
        assert_eq!(drawn_at(&ctx, "about", 3.0), [(0.0, 1.0)]);

        // Shown again after a pass without it, it says hello again.
        pass(&ctx, 4.0, Vec::new(), &[]);
        pass(&ctx, 5.0, Vec::new(), &["about"]);
        let hopping = drawn_at(&ctx, "about", during(5.0 + GREETING, 3));
        assert_eq!(hopping.last(), Some(&(HOP[3], 1.0)));
    }

    #[test]
    fn hops_when_clicked() {
        let ctx = context();
        let shown = pass(&ctx, 1.0, Vec::new(), &["about"]);
        let buddy = named(&ctx, &shown, &t!("title-card-buddy"));
        // After the greeting, it stands still until it is clicked.
        pass(&ctx, 3.0, Vec::new(), &["about"]);
        assert_eq!(drawn_at(&ctx, "about", 3.0), [(0.0, 1.0)]);
        let mut time = 3.0;
        for events in click(buddy.rect.center()) {
            time += 0.01;
            pass(&ctx, time, events, &["about"]);
        }
        let hopping = drawn_at(&ctx, "about", during(time, 3));
        assert_eq!(hopping.last(), Some(&(HOP[3], 1.0)));
        // A click while it is in the air leaves the hop as it is.
        for events in click(buddy.rect.center()) {
            pass(&ctx, during(time, 2), events, &["about"]);
        }
        assert_eq!(drawn_at(&ctx, "about", during(time, 3)), hopping);
    }

    #[test]
    fn each_card_has_a_buddy_of_its_own() {
        let ctx = context();
        // The project picker, and About Brick over it.
        let cards = ["picker", "about"];
        pass(&ctx, 1.0, Vec::new(), &cards);
        let shown = pass(&ctx, 3.0, Vec::new(), &cards);
        let buddies: Vec<_> = crate::ui_test::drawn(&ctx, &shown)
            .into_iter()
            .filter(|drawn| drawn.name == t!("title-card-buddy"))
            .collect();
        assert_eq!(buddies.len(), 2);
        // Clicking the Buddy on the second card, which is lower, makes only
        // it hop.
        let lower = buddies
            .iter()
            .max_by(|a, b| a.rect.top().total_cmp(&b.rect.top()))
            .unwrap();
        let mut time = 3.0;
        for events in click(lower.rect.center()) {
            time += 0.01;
            pass(&ctx, time, events, &cards);
        }
        assert_eq!(drawn_at(&ctx, "picker", during(time, 3)), [(0.0, 1.0)]);
        let hopping = drawn_at(&ctx, "about", during(time, 3));
        assert_eq!(hopping.last(), Some(&(HOP[3], 1.0)));
    }
}
