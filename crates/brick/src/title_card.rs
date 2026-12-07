//! The brick red title card About Brick (F16) and the project picker (P2)
//! open on: Buddy beside the wordmark, as in the horizontal lockup
//! (`docs/branding.md`), above the byline. Buddy hops when the card is shown
//! and whenever it is clicked. The New Project dialog (P3) has a Buddy of
//! its own, drawn by [`buddy`], that hops at the project's frame rate.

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

/// Drawings a second the card's Buddy hops at: on twos at 24 frames a
/// second, as stop motion is often animated.
const HOP_RATE: f64 = 12.0;
/// Seconds a hop takes: up and down a parabola, then a little bounce as
/// Buddy lands.
const HOP_SECONDS: f64 = 2.0 / 3.0;
/// Seconds into a hop that Buddy lands and bounces.
const BOUNCE_START: f64 = 0.5;
/// How high the hop and the bounce go, as a share of Buddy's height.
const HOP_HEIGHT: f32 = 0.25;
const BOUNCE_HEIGHT: f32 = 0.05;
/// Seconds after Buddy is shown that it hops to say hello.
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

    paint_band(ui, card);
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

/// Fills `rect`, across the top of a window drawn with [`frame`], with the
/// card's brick red, rounded at the top as the window is, inside its border.
pub fn paint_band(ui: &egui::Ui, rect: Rect) {
    let window = ui.visuals().window_corner_radius;
    let border = ui.visuals().window_stroke.width.round() as u8;
    let corners = CornerRadius {
        nw: window.nw.saturating_sub(border),
        ne: window.ne.saturating_sub(border),
        sw: 0,
        se: 0,
    };
    ui.painter().rect_filled(rect, corners, theme::brick());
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
    let texture = wordmark_texture(&ctx, lockup, scale * pixels_per_point);
    // Drawn a pixel to a pixel, so it stays sharp.
    let min = (origin + lockup.wordmark().min.to_vec2() * scale).round_to_pixels(pixels_per_point);
    let wordmark = Rect::from_min_size(min, texture.resolution_vec2() / pixels_per_point);
    ui.painter()
        .image(texture.id(), wordmark, UV, theme::on_brick());

    let standing = origin + lockup.buddy().min.to_vec2() * scale;
    let height = lockup.buddy().height() * scale;
    buddy(ui, id, standing, height, HOP_RATE);
}

/// The whole of a texture.
const UV: Rect = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));

/// How large Buddy is when `height` points tall.
pub fn buddy_size(height: f32) -> Vec2 {
    let [_, _, width, tall] = icon::BUDDY_BOUNDS;
    Vec2::new(width, tall) * (height / tall)
}

/// Paints Buddy `height` points tall in light gray on the brick red behind
/// it, with the top left of where it stands at `origin`, keeping its hop
/// under `id`. It hops at `rate` drawings a second, the two drawings before
/// the one shown showing around it as onion skins: a moment after it is
/// shown, having not been shown in the pass before; when it is clicked while
/// it is not hopping; and at once, from the start, when `rate` changes.
pub fn buddy(ui: &mut egui::Ui, id: egui::Id, origin: Pos2, height: f32, rate: f64) {
    let ctx = ui.ctx().clone();
    let pixels_per_point = ctx.pixels_per_point();
    let [.., tall] = icon::BUDDY_BOUNDS;
    let textures = buddy_textures(&ctx, height / tall * pixels_per_point);
    // Drawn a pixel to a pixel, so it stays sharp.
    let standing = Rect::from_min_size(
        origin.round_to_pixels(pixels_per_point),
        textures.buddy.resolution_vec2() / pixels_per_point,
    );
    let response = ui
        .interact(standing, id.with("buddy"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, t!("title-card-buddy")));
    let now = ui.input(|i| i.time);
    let start = hop_start(&ctx, id, now, rate, response.clicked());
    let elapsed = now - start;
    if let Some(wait) = next_drawing(elapsed, rate) {
        ctx.request_repaint_after(Duration::from_secs_f64(wait));
    }
    let drawings = drawings(elapsed, rate);
    let shown = drawings.len() - 1;
    let painter = ui.painter();
    let color = theme::on_brick();
    for (i, (height, opacity)) in drawings.into_iter().enumerate() {
        let lift = Vec2::new(0.0, -height * standing.height()).round_to_pixels(pixels_per_point);
        let at = standing.translate(lift);
        if i == shown {
            // Solid, so the onion skins show only around it.
            painter.image(textures.silhouette.id(), at, UV, theme::brick());
        }
        painter.image(textures.buddy.id(), at, UV, color.gamma_multiply(opacity));
    }
}

/// When Buddy's hop starts, in seconds of `egui::InputState::time`, the
/// drawings a second it hops at, and the pass Buddy was last shown in, kept
/// under its id.
#[derive(Debug, Clone, Copy)]
struct Hop {
    start: f64,
    rate: f64,
    pass: u64,
}

/// When the hop of the Buddy with `id` starts, as it is shown `now` hopping
/// at `rate`: a moment after it is shown, having not been shown in the pass
/// before; when it is `clicked` while it is not hopping; and now when its
/// rate changed, even partway through a hop, to show the new rate.
fn hop_start(ctx: &egui::Context, id: egui::Id, now: f64, rate: f64, clicked: bool) -> f64 {
    let pass = ctx.cumulative_pass_nr();
    let shown = ctx
        .data(|d| d.get_temp::<Hop>(id))
        .filter(|hop| hop.pass + 1 >= pass);
    let mut start = shown.map_or(now + GREETING, |hop| hop.start);
    let new_rate = shown.is_some_and(|hop| hop.rate != rate);
    if new_rate || (clicked && drawing(now - start, rate).is_none()) {
        start = now;
    }
    ctx.data_mut(|d| d.insert_temp(id, Hop { start, rate, pass }));
    start
}

/// When the hop of the Buddy with `id` starts and the drawings a second it
/// hops at, once it has been shown.
#[cfg(test)]
pub(crate) fn hop_of(ctx: &egui::Context, id: egui::Id) -> Option<(f64, f64)> {
    ctx.data(|d| d.get_temp::<Hop>(id))
        .map(|hop| (hop.start, hop.rate))
}

/// How high Buddy is `seconds` into its hop, as a share of its height: up
/// and down a parabola, then a little bounce, and standing before and after.
fn height(seconds: f64) -> f32 {
    let arc = |seconds: f64, length: f64, peak: f32| {
        let along = (seconds / length) as f32;
        4.0 * peak * along * (1.0 - along)
    };
    if !(0.0..HOP_SECONDS).contains(&seconds) {
        0.0
    } else if seconds < BOUNCE_START {
        arc(seconds, BOUNCE_START, HOP_HEIGHT)
    } else {
        arc(
            seconds - BOUNCE_START,
            HOP_SECONDS - BOUNCE_START,
            BOUNCE_HEIGHT,
        )
    }
}

/// The drawings of a hop at `rate` drawings a second: each one is Buddy
/// where the hop has it when the drawing is due, the last standing again.
/// Fewer drawings a second make a choppier hop, as fewer frames do in a film.
fn hop_drawings(rate: f64) -> usize {
    // Less a hair, so a rate the hop's length divides evenly lands on time.
    (HOP_SECONDS * rate - 1e-9).ceil() as usize + 1
}

/// The drawings of Buddy hopping at `rate` to paint `elapsed` seconds after
/// its hop starts, oldest first and ending with the one shown: how high each
/// is, as a share of Buddy's height, and how strongly it shows.
fn drawings(elapsed: f64, rate: f64) -> Vec<(f32, f32)> {
    let Some(shown) = drawing(elapsed, rate) else {
        return vec![(0.0, 1.0)];
    };
    let at = |drawing: usize| height(drawing as f64 / rate);
    let mut drawings: Vec<(f32, f32)> = ONION_SKINS
        .iter()
        .enumerate()
        .rev()
        .filter_map(|(age, &opacity)| Some((at(shown.checked_sub(age + 1)?), opacity)))
        .collect();
    drawings.push((at(shown), 1.0));
    drawings
}

/// The drawing of a hop at `rate` shown `elapsed` seconds after it starts,
/// held until the next is due, or `None` before the hop starts and once it
/// is over.
fn drawing(elapsed: f64, rate: f64) -> Option<usize> {
    if elapsed < 0.0 {
        return None;
    }
    let drawing = (elapsed * rate) as usize;
    (drawing < hop_drawings(rate)).then_some(drawing)
}

/// Seconds from `elapsed` until another drawing of a hop at `rate` is
/// shown, or `None` once the hop is over.
fn next_drawing(elapsed: f64, rate: f64) -> Option<f64> {
    if elapsed < 0.0 {
        return Some(-elapsed);
    }
    let shown = drawing(elapsed, rate)?;
    Some(((shown + 1) as f64 / rate - elapsed).max(0.0))
}

/// Buddy and its silhouette, as white textures to be tinted.
#[derive(Clone)]
struct BuddyTextures {
    buddy: TextureHandle,
    silhouette: TextureHandle,
}

/// Sizes of Buddy's textures kept at once: the cards' and the New Project
/// dialog's, at a scale or two.
const KEPT_SIZES: usize = 4;

/// What was made at `pixels` pixels to a unit of the lockup, kept under
/// `name` with the few sizes made last, so a size is made again only when it
/// is new, as on a display of another scale (U4) or at another UI scale
/// (U10). Every Buddy of a size shares them.
fn kept<T: Clone + Send + Sync + 'static>(
    ctx: &egui::Context,
    name: &str,
    pixels: f32,
    make: impl FnOnce() -> T,
) -> T {
    let id = egui::Id::unique(name);
    let key = pixels.to_bits();
    let mut made = ctx
        .data(|d| d.get_temp::<Vec<(u32, T)>>(id))
        .unwrap_or_default();
    let item = match made.iter().position(|(size, _)| *size == key) {
        Some(at) => made.remove(at).1,
        None => make(),
    };
    made.insert(0, (key, item.clone()));
    made.truncate(KEPT_SIZES);
    ctx.data_mut(|d| d.insert_temp(id, made));
    item
}

/// Buddy's textures at `pixels` pixels to a unit of its drawing.
fn buddy_textures(ctx: &egui::Context, pixels: f32) -> BuddyTextures {
    kept(ctx, "title_card_buddy", pixels, || BuddyTextures {
        buddy: white(ctx, "title_card_buddy", icon::buddy_coverage(pixels, true)),
        silhouette: white(
            ctx,
            "title_card_silhouette",
            icon::buddy_coverage(pixels, false),
        ),
    })
}

/// The wordmark's texture at `pixels` pixels to a unit of the lockup.
fn wordmark_texture(ctx: &egui::Context, lockup: &Lockup, pixels: f32) -> TextureHandle {
    kept(ctx, "title_card_wordmark", pixels, || {
        white(ctx, "title_card_wordmark", lockup.wordmark_coverage(pixels))
    })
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
        assert_eq!(drawing(-0.1, HOP_RATE), None);
        assert_eq!(drawing(0.0, HOP_RATE), Some(0));
        // Each drawing is held for a twelfth of a second.
        assert_eq!(drawing(0.08, HOP_RATE), Some(0));
        assert_eq!(drawing(0.09, HOP_RATE), Some(1));
        assert_eq!(drawing(0.7, HOP_RATE), Some(8));
        assert_eq!(drawing(0.75, HOP_RATE), None);
        // Up and down a parabola a quarter of Buddy's height, then a little
        // bounce as it lands where it left from.
        let heights: Vec<f32> = (0..hop_drawings(HOP_RATE))
            .map(|n| (at(n) * 100.0).round() / 100.0)
            .collect();
        assert_eq!(heights, [0.0, 0.14, 0.22, 0.25, 0.22, 0.14, 0.0, 0.05, 0.0]);
        // The program is painted again as each drawing is due, and then
        // left alone.
        assert_eq!(next_drawing(-0.25, HOP_RATE), Some(0.25));
        let wait = next_drawing(0.05, HOP_RATE).unwrap();
        assert!((wait - (1.0 / HOP_RATE - 0.05)).abs() < 1e-9);
        assert_eq!(next_drawing(1.0, HOP_RATE), None);
    }

    #[test]
    fn hops_in_fewer_drawings_at_a_lower_rate() {
        for (rate, count) in [(8.0, 7), (12.0, 9), (15.0, 11), (24.0, 17), (30.0, 21)] {
            assert_eq!(hop_drawings(rate), count, "{rate}");
            // Each lands where it left from, as long after leaving.
            let landed = (count - 1) as f64 / rate;
            assert_eq!(height(landed), 0.0, "{rate}");
            assert!(
                (HOP_SECONDS..HOP_SECONDS + 1.0 / rate).contains(&landed),
                "{rate}"
            );
            assert_eq!(drawing(count as f64 / rate, rate), None, "{rate}");
        }
        // At 8 a second the drawings jump further apart than at 24.
        let step = |rate: f64| height(1.0 / rate);
        assert!(step(8.0) > 2.0 * step(24.0));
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
        let hop = ctx
            .data(|d| d.get_temp::<Hop>(card_id(card)))
            .expect("the card was shown");
        drawings(time - hop.start, hop.rate)
    }

    /// How high Buddy is in the `n`th drawing of the card's hop.
    fn at(n: usize) -> f32 {
        height(n as f64 / HOP_RATE)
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
        assert_eq!(hopping, [(at(1), 0.3), (at(2), 0.5), (at(3), 1.0)]);
        pass(&ctx, 3.0, Vec::new(), &["about"]);
        assert_eq!(drawn_at(&ctx, "about", 3.0), [(0.0, 1.0)]);

        // Shown again after a pass without it, it says hello again.
        pass(&ctx, 4.0, Vec::new(), &[]);
        pass(&ctx, 5.0, Vec::new(), &["about"]);
        let hopping = drawn_at(&ctx, "about", during(5.0 + GREETING, 3));
        assert_eq!(hopping.last(), Some(&(at(3), 1.0)));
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
        assert_eq!(hopping.last(), Some(&(at(3), 1.0)));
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
        assert_eq!(hopping.last(), Some(&(at(3), 1.0)));
    }
}
