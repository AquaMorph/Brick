//! About Brick (F16): a brick red title card with Buddy beside the wordmark
//! above the byline, a slate below it with the version, license, and
//! repository, and the licenses of the program and of the third party
//! components built into it.

use std::time::Duration;

use eframe::egui::{
    self, Align, Color32, CornerRadius, FontId, Label, Layout, Margin, Pos2, Rect, RichText, Role,
    Sense, Stroke, TextureHandle, UiBuilder, Vec2, WidgetInfo, emath::GuiRounding,
};

use crate::help::{self, REPOSITORY, VERSION};
use crate::lockup::Lockup;
use crate::project_settings::secondary;
use crate::{icon, theme};

/// Brick's own license (R5).
const LICENSE: &str = include_str!("../../../LICENSE");
/// The third party components built into the program, one
/// `name<TAB>version<TAB>license` line each. Written by
/// `cargo xtask licenses` (B1).
const THIRD_PARTY: &str = include_str!("../third_party_licenses.tsv");

/// Width of the dialog.
const WIDTH: f32 = 620.0;
/// Space between the dialog's edges and its content below the title card, as
/// other dialogs leave.
const MARGIN: i8 = 22;

/// How tall Buddy stands on the title card.
const BUDDY_HEIGHT: f32 = 80.0;
/// Space above Buddy on the title card, which it hops up into.
const CARD_TOP: f32 = 34.0;
/// Space between the lockup and the byline.
const BYLINE_GAP: f32 = 16.0;
/// Space below the byline.
const CARD_BOTTOM: f32 = 26.0;
const BYLINE_SIZE: f32 = 17.0;

/// Drawings a second Buddy hops at: on twos at 24 frames a second, as stop
/// motion is often animated.
const HOP_RATE: f64 = 12.0;
/// How high Buddy is in each drawing of a hop, as a share of its height: up
/// and down a parabola, then a little bounce as it lands.
const HOP: [f32; 9] = [0.0, 0.14, 0.22, 0.25, 0.22, 0.14, 0.0, 0.05, 0.0];
/// Seconds after the dialog opens that Buddy hops to say hello.
const GREETING: f64 = 0.4;
/// How strongly the drawings before the one shown show around it while Buddy
/// hops, newest first: two onion skins, as strong as the Animation tab first
/// shows them (AT8).
const ONION_SKINS: [f32; 2] = [0.5, 0.3];

/// Size of the text of the slate's fields.
const FIELD_SIZE: f32 = 15.0;
/// Width of the slate's version and license fields. The repository's takes
/// the rest.
const SHORT_FIELD_WIDTH: f32 = 150.0;
/// Space between a rule of the slate and the field after it.
const FIELD_PADDING: i8 = 16;
/// Height of the license and third party list, so switching between them
/// does not resize the dialog.
const LIST_HEIGHT: f32 = 196.0;
/// Width of the third party list's name and version columns. Longer ones
/// wrap at their dashes and dots.
const NAME_WIDTH: f32 = 200.0;
const VERSION_WIDTH: f32 = 90.0;
/// Space between the columns of the third party list.
const COLUMN_GAP: f32 = 16.0;

/// The dialog's frame: a window's, with no margin, so the title card and the
/// slate reach its edges.
pub fn frame(ctx: &egui::Context) -> egui::Frame {
    egui::Frame::window(&ctx.global_style()).inner_margin(Margin::ZERO)
}

/// Shows the dialog's content. Returns whether Close was clicked, or why the
/// repository could not be opened when its link was clicked.
pub fn show(ui: &mut egui::Ui) -> Result<bool, String> {
    ui.set_width(WIDTH);
    ui.spacing_mut().item_spacing.y = 0.0;
    title_card(ui);
    let link = slate(ui);
    let mut close = false;
    egui::Frame::new()
        .inner_margin(Margin::same(MARGIN))
        .show(ui, |ui| {
            licenses(ui);
            ui.add_space(16.0);
            close = footer(ui);
        });
    link.map(|()| close)
}

/// Forgets Buddy's hop, so it says hello again the next time the dialog
/// opens.
pub fn closed(ctx: &egui::Context) {
    ctx.data_mut(|d| d.remove::<Hop>(hop_id()));
}

/// The brick red title card: Buddy beside the wordmark, as in the horizontal
/// lockup (`docs/branding.md`), above the byline.
fn title_card(ui: &mut egui::Ui) {
    let width = ui.available_width();
    let byline = RichText::new(t!("about-byline"))
        .size(BYLINE_SIZE)
        .color(theme::on_brick());
    let byline_height = ui.fonts_mut(|fonts| fonts.row_height(&FontId::proportional(BYLINE_SIZE)));
    let lockup = Lockup::get();
    // Points to a unit of the lockup.
    let scale = lockup.map_or(0.0, |lockup| BUDDY_HEIGHT / lockup.buddy().height());
    let lockup_size = lockup.map_or(Vec2::ZERO, |lockup| lockup.size() * scale);
    let height = CARD_TOP + lockup_size.y + BYLINE_GAP + byline_height + CARD_BOTTOM;
    let (card, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    // Screen readers are told the name the wordmark shows.
    response.widget_info(|| WidgetInfo::labeled(Role::Image, true, t!("app-name")));

    // Rounded at the top as the dialog is, inside its border.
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
        card.bottom() - CARD_BOTTOM - byline_height..=card.bottom() - CARD_BOTTOM,
    );
    // A child of its own, so the slate still goes below the whole card.
    let layout = Layout::centered_and_justified(egui::Direction::TopDown);
    ui.new_child(UiBuilder::new().max_rect(line).layout(layout))
        .add(Label::new(byline).selectable(false));

    if let Some(lockup) = lockup {
        let origin = Pos2::new(card.center().x - lockup_size.x / 2.0, card.top() + CARD_TOP);
        paint_lockup(ui, lockup, origin, scale);
    }
}

/// Paints Buddy and the wordmark beside it, `origin` being the top left of
/// the lockup and `scale` the points to a unit of it. Buddy hops when the
/// dialog opens and when it is clicked.
fn paint_lockup(ui: &mut egui::Ui, lockup: &Lockup, origin: Pos2, scale: f32) {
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
        .interact(standing, egui::Id::unique("about_buddy"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, t!("about-buddy")));
    let drawings = hop(&ctx, ui.input(|i| i.time), response.clicked());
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

/// When Buddy's hop starts, in seconds of `egui::InputState::time`, kept
/// while the dialog is open.
#[derive(Debug, Clone, Copy)]
struct Hop(f64);

fn hop_id() -> egui::Id {
    egui::Id::unique("about_hop")
}

/// The drawings of Buddy to paint at `now`, oldest first and ending with the
/// one shown: how high each is, as a share of Buddy's height, and how
/// strongly it shows. A hop starts a moment after the dialog opens, and when
/// Buddy is `clicked` while it is not hopping. Asks for a repaint when the
/// next drawing is due.
fn hop(ctx: &egui::Context, now: f64, clicked: bool) -> Vec<(f32, f32)> {
    let id = hop_id();
    let mut start = ctx.data_mut(|d| d.get_temp_mut_or_insert_with(id, || Hop(now + GREETING)).0);
    if clicked && drawing(now - start).is_none() {
        start = now;
        ctx.data_mut(|d| d.insert_temp(id, Hop(start)));
    }
    let elapsed = now - start;
    let Some(shown) = drawing(elapsed) else {
        if elapsed < 0.0 {
            ctx.request_repaint_after(Duration::from_secs_f64(-elapsed));
        }
        return vec![(0.0, 1.0)];
    };
    let next = (shown + 1) as f64 / HOP_RATE - elapsed;
    ctx.request_repaint_after(Duration::from_secs_f64(next.max(0.0)));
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

/// Buddy, its silhouette, and the wordmark, as white textures to be tinted.
#[derive(Clone)]
struct Textures {
    buddy: TextureHandle,
    silhouette: TextureHandle,
    wordmark: TextureHandle,
}

/// The textures at `pixels` pixels to a unit of the lockup, made again only
/// when that changes, as it does on a display of another scale (U4) or at
/// another UI scale (U10).
fn textures(ctx: &egui::Context, lockup: &Lockup, pixels: f32) -> Textures {
    let id = egui::Id::unique("about_lockup");
    let made = ctx.data(|d| d.get_temp::<(u32, Textures)>(id));
    if let Some((size, textures)) = made
        && size == pixels.to_bits()
    {
        return textures;
    }
    let textures = Textures {
        buddy: white(ctx, "about_buddy", icon::buddy_coverage(pixels, true)),
        silhouette: white(ctx, "about_silhouette", icon::buddy_coverage(pixels, false)),
        wordmark: white(ctx, "about_wordmark", lockup.wordmark_coverage(pixels)),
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

/// The slate under the title card: the version, license, and repository,
/// each a small caption over its value, ruled apart as the fields of a
/// clapperboard's slate are. Returns why the repository could not be opened
/// when its link was clicked.
fn slate(ui: &mut egui::Ui) -> Result<(), String> {
    let mut result = Ok(());
    let mut rules = Vec::new();
    let strip = egui::Frame::new()
        .fill(theme::background())
        .inner_margin(Margin::symmetric(0, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let first = SHORT_FIELD_WIDTH + f32::from(MARGIN - FIELD_PADDING);
                field(ui, first, MARGIN, &t!("about-version"), |ui| {
                    ui.label(RichText::new(VERSION).size(FIELD_SIZE));
                });
                rules.push(ui.cursor().left());
                field(
                    ui,
                    SHORT_FIELD_WIDTH,
                    FIELD_PADDING,
                    &t!("about-license"),
                    |ui| {
                        ui.label(RichText::new(env!("CARGO_PKG_LICENSE")).size(FIELD_SIZE));
                    },
                );
                rules.push(ui.cursor().left());
                let rest = ui.available_width();
                field(ui, rest, FIELD_PADDING, &t!("about-source"), |ui| {
                    let shown = RichText::new(REPOSITORY.trim_start_matches("https://"))
                        .size(FIELD_SIZE)
                        // The theme's text color would win over a link's.
                        .color(ui.visuals().hyperlink_color);
                    let link = ui.link(shown);
                    if link.on_hover_text(REPOSITORY).clicked() {
                        result = help::open_external(REPOSITORY).map_err(|e| {
                            t!(
                                "error-open-in-browser",
                                url = REPOSITORY,
                                error = e.to_string()
                            )
                        });
                    }
                });
            });
        });
    let strip = strip.response.rect;
    let rule = Stroke::new(1.0, theme::border());
    for x in rules {
        ui.painter().vline(x, strip.y_range(), rule);
    }
    ui.painter().hline(strip.x_range(), strip.bottom(), rule);
    result
}

/// One field of the slate, `width` wide with `padding` at its left: a small
/// caption over its value.
fn field(
    ui: &mut egui::Ui,
    width: f32,
    padding: i8,
    caption: &str,
    value: impl FnOnce(&mut egui::Ui),
) {
    let layout = Layout::top_down(Align::Min);
    ui.allocate_ui_with_layout(Vec2::new(width, 0.0), layout, |ui| {
        ui.set_width(width);
        egui::Frame::new()
            .inner_margin(Margin {
                left: padding,
                ..Margin::ZERO
            })
            .show(ui, |ui| {
                ui.label(
                    RichText::new(caption.to_uppercase())
                        .size(11.0)
                        .color(theme::text_dim())
                        .strong(),
                );
                ui.add_space(4.0);
                value(ui);
            });
    });
}

/// Close at the right, and beside it the notice the Canon EDSDK asks for
/// wherever its libraries ship (docs/edsdk.md), when it is built in. Returns
/// whether Close was clicked.
fn footer(ui: &mut egui::Ui) -> bool {
    let mut close = false;
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        close = ui.add(secondary(&t!("close"))).clicked();
        if brick_edsdk::AVAILABLE {
            ui.add_space(24.0);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let notice = RichText::new(t!("about-edsdk"))
                    .size(12.0)
                    .color(theme::text_dim());
                ui.add(Label::new(notice).wrap());
            });
        }
    });
    close
}

/// A flat bordered panel, as other dialogs hold their settings in.
fn card(ui: &mut egui::Ui, margin: Margin, content: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(theme::background())
        .stroke(Stroke::new(1.0, theme::border()))
        .inner_margin(margin)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            content(ui);
        });
}

/// Which list the dialog shows below the slate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
enum Section {
    #[default]
    License,
    ThirdParty,
}

/// Brick's license and the licenses of the components built into it, picked
/// with toggles above a list that is as tall either way.
fn licenses(ui: &mut egui::Ui) {
    let id = egui::Id::unique("about_section");
    let mut section: Section = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    ui.horizontal(|ui| {
        let third_party = t!("about-third-party", count = THIRD_PARTY.lines().count());
        for (value, label) in [
            (Section::License, t!("about-license")),
            (Section::ThirdParty, third_party),
        ] {
            if ui.selectable_label(section == value, label).clicked() {
                section = value;
            }
        }
    });
    ui.data_mut(|d| d.insert_temp(id, section));
    ui.add_space(6.0);

    card(ui, Margin::same(12), |ui| {
        // The list's own scroll bar, solid in the theme's colors so it shows
        // that more is below.
        theme::scroll_bars(ui);
        let width = ui.available_width() - theme::SCROLL_BAR_SPACE;
        egui::ScrollArea::vertical()
            .id_salt(("about_list", section))
            .auto_shrink(false)
            .max_height(LIST_HEIGHT)
            .show(ui, |ui| {
                // Long lines wrap rather than widen the dialog.
                ui.set_width(width);
                match section {
                    Section::License => {
                        for (i, paragraph) in paragraphs(LICENSE).into_iter().enumerate() {
                            // The first is the license's name.
                            let text = RichText::new(paragraph);
                            ui.label(if i == 0 { text.size(16.0) } else { text });
                            ui.add_space(8.0);
                        }
                    }
                    Section::ThirdParty => third_party_list(ui),
                }
            });
    });
}

/// Every bundled component's name, version, and license (F16), a row each,
/// every other one shaded. Each column wraps its text, and the license's
/// takes the room the others leave.
fn third_party_list(ui: &mut egui::Ui) {
    let padding = Margin::symmetric(6, 4);
    let license_width =
        ui.available_width() - padding.sum().x - NAME_WIDTH - VERSION_WIDTH - 2.0 * COLUMN_GAP;
    for (i, line) in THIRD_PARTY.lines().enumerate() {
        let shade = if i % 2 == 1 {
            ui.visuals().faint_bg_color
        } else {
            Color32::TRANSPARENT
        };
        egui::Frame::new()
            .fill(shade)
            .inner_margin(padding)
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = COLUMN_GAP;
                    let mut parts = line.split('\t').map(RichText::new);
                    let mut part = || parts.next().unwrap_or_default();
                    cell(ui, NAME_WIDTH, part());
                    cell(ui, VERSION_WIDTH, part().color(theme::text_dim()));
                    cell(ui, license_width, part().color(theme::text_dim()));
                });
            });
    }
}

/// A cell of the third party list, `width` wide, its text wrapped to it.
fn cell(ui: &mut egui::Ui, width: f32, text: RichText) {
    ui.allocate_ui(Vec2::new(width, 0.0), |ui| {
        ui.set_width(width);
        ui.add(Label::new(text).wrap());
    });
}

/// Text hard wrapped into lines, as paragraphs that wrap to the dialog's
/// width instead. Paragraphs are split on blank lines, so CRLF text (as git
/// checks it out on Windows) reflows the same as LF text.
fn paragraphs(text: &str) -> Vec<String> {
    let mut paragraphs = Vec::new();
    let mut words: Vec<&str> = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            if !words.is_empty() {
                paragraphs.push(words.join(" "));
                words.clear();
            }
        } else {
            words.extend(line.split_whitespace());
        }
    }
    if !words.is_empty() {
        paragraphs.push(words.join(" "));
    }
    paragraphs
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_test::{click, named};

    #[test]
    fn about_lists_bundled_components() {
        assert!(THIRD_PARTY.lines().count() > 0);
        for line in THIRD_PARTY.lines() {
            assert_eq!(line.split('\t').count(), 3, "{line}");
        }
        assert!(!THIRD_PARTY.lines().any(|l| l.starts_with("brick\t")));
    }

    #[test]
    fn license_is_reflowed_into_paragraphs() {
        assert_eq!(
            paragraphs("MIT License\n\nPermission is\ngranted.\n\n\nEnd\n"),
            ["MIT License", "Permission is granted.", "End"]
        );
        assert_eq!(
            paragraphs("MIT License\r\n\r\nPermission is\r\ngranted.\r\n"),
            ["MIT License", "Permission is granted."]
        );
        assert!(paragraphs(LICENSE).len() > 2);
    }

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
    }

    /// A context, and a pass of the title card alone in it at a time with
    /// the events given.
    fn passes() -> (
        egui::Context,
        impl FnMut(f64, Vec<egui::Event>) -> egui::FullOutput,
    ) {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let pass_ctx = ctx.clone();
        let pass = move |time: f64, events: Vec<egui::Event>| {
            let input = egui::RawInput {
                time: Some(time),
                events,
                ..Default::default()
            };
            let mut output = pass_ctx.run_ui(input, title_card);
            // No renderer takes the textures.
            output.textures_delta.clear();
            output
        };
        (ctx, pass)
    }

    /// The drawings of Buddy painted at `time`, oldest first.
    fn drawn_at(ctx: &egui::Context, time: f64) -> Vec<(f32, f32)> {
        hop(ctx, time, false)
    }

    /// Partway through the `n`th drawing of a hop that starts at `start`.
    fn during(start: f64, n: usize) -> f64 {
        start + (n as f64 + 0.5) / HOP_RATE
    }

    #[test]
    fn says_hello_when_the_dialog_opens() {
        let (ctx, mut pass) = passes();
        pass(1.0, Vec::new());
        assert_eq!(drawn_at(&ctx, 1.0), [(0.0, 1.0)]);
        let hopping = drawn_at(&ctx, during(1.0 + GREETING, 3));
        // The two drawings before it show as onion skins, the older fainter.
        assert_eq!(hopping, [(HOP[1], 0.3), (HOP[2], 0.5), (HOP[3], 1.0)]);
        assert_eq!(drawn_at(&ctx, 3.0), [(0.0, 1.0)]);

        // Closed and opened again, it says hello again.
        closed(&ctx);
        pass(5.0, Vec::new());
        let hopping = drawn_at(&ctx, during(5.0 + GREETING, 3));
        assert_eq!(hopping.last(), Some(&(HOP[3], 1.0)));
    }

    #[test]
    fn hops_when_clicked() {
        let (ctx, mut pass) = passes();
        let shown = pass(1.0, Vec::new());
        let buddy = named(&ctx, &shown, &t!("about-buddy"));
        // After the greeting, it stands still until it is clicked.
        assert_eq!(drawn_at(&ctx, 3.0), [(0.0, 1.0)]);
        let mut time = 3.0;
        for events in click(buddy.rect.center()) {
            time += 0.01;
            pass(time, events);
        }
        let hopping = drawn_at(&ctx, during(time, 3));
        assert_eq!(hopping.last(), Some(&(HOP[3], 1.0)));
        // A click while it is in the air leaves the hop as it is.
        for events in click(buddy.rect.center()) {
            pass(during(time, 2), events);
        }
        assert_eq!(drawn_at(&ctx, during(time, 3)), hopping);
    }
}
