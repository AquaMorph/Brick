//! The brick red title card About Brick (F16) and the project picker (P2)
//! open on: Buddy beside the wordmark, as in the horizontal lockup
//! (`docs/branding.md`), above the byline. Buddy hops when the card is shown
//! and whenever it is clicked. The New Project dialog (P3) has a Buddy of
//! its own, drawn by [`buddy`], that hops at the project's frame rate. Now
//! and then, and when clicked a few times in a row, Buddy does something
//! other than hop (F16): a little surprise for whoever is looking, some of
//! them animated pose to pose (`buddy`).

use std::time::Duration;

use eframe::egui::{
    self, Color32, CornerRadius, FontId, Label, Layout, Margin, Pos2, Rect, RichText, Role, Sense,
    TextureHandle, UiBuilder, Vec2, WidgetInfo, emath::GuiRounding,
};

use crate::lockup::Lockup;
use crate::{buddy, icon, theme};
use buddy::{Routine, acts};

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
/// Seconds Buddy stands still before it does a surprise on its own: some
/// time between these, picked at random each time, so it is seldom enough
/// not to distract.
const IDLE_SECONDS: [f64; 2] = [60.0, 180.0];
/// Clicks in a row it takes for Buddy to do a surprise instead of a hop.
const POKES: u32 = 4;
/// Clicks in a row it takes to make Buddy dizzy.
const DIZZY_POKES: u32 = 12;
/// Seconds after Buddy lands that a click still counts as in a row.
const POKE_GAP: f64 = 1.0;
/// How far Buddy steps to each side as it shuffles, and how far it sways as
/// it shivers, as a share of its height: little enough to keep clear of the
/// wordmark beside it and the edge of the card.
const SHUFFLE_STEP: f32 = 0.06;
const SHIVER_SWAY: f32 = 0.035;
/// How many times a second Buddy sways as it shivers: not a divisor of the
/// usual frame rates, so each drawing catches it somewhere new.
const SHIVER_RATE: f64 = 5.5;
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
    paint_buddy(ui, id, origin, height, rate, Colors::One);
}

/// Paints Buddy as [`buddy`] does, hopping as the card's does, in the colors
/// of the two color logo (`docs/branding.md`) on the theme's background: a
/// brick red box, with its handle, feet, and face in the text's color.
pub fn buddy_in_two_colors(ui: &mut egui::Ui, id: egui::Id, origin: Pos2, height: f32) {
    paint_buddy(ui, id, origin, height, HOP_RATE, Colors::Two);
}

/// The colors Buddy is painted in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Colors {
    /// Light gray on brick red.
    One,
    /// Brick red and the text's color on the background.
    Two,
}

impl Colors {
    /// The colors as the poses are drawn in them.
    fn posed(self) -> buddy::Colors {
        let rgb = |color: Color32| [color.r(), color.g(), color.b()];
        match self {
            Colors::One => buddy::Colors {
                details: rgb(theme::on_brick()),
                front: rgb(theme::on_brick()),
                behind: Some(rgb(theme::brick())),
            },
            Colors::Two => buddy::Colors {
                details: rgb(theme::text()),
                front: rgb(theme::brick()),
                behind: Some(rgb(theme::background())),
            },
        }
    }
}

fn paint_buddy(
    ui: &mut egui::Ui,
    id: egui::Id,
    origin: Pos2,
    height: f32,
    rate: f64,
    colors: Colors,
) {
    let ctx = ui.ctx().clone();
    let pixels_per_point = ctx.pixels_per_point();
    let [.., tall] = icon::BUDDY_BOUNDS;
    let pixels = height / tall * pixels_per_point;
    let textures = buddy_textures(&ctx, pixels);
    // What is behind Buddy, and its parts, each painted over the last.
    let (behind, parts) = match colors {
        Colors::One => (theme::brick(), vec![(textures.buddy, theme::on_brick())]),
        Colors::Two => {
            let [details, front] = part_textures(&ctx, pixels);
            let parts = vec![(details, theme::text()), (front, theme::brick())];
            (theme::background(), parts)
        }
    };
    // Drawn a pixel to a pixel, so it stays sharp.
    let standing = Rect::from_min_size(
        origin.round_to_pixels(pixels_per_point),
        textures.silhouette.resolution_vec2() / pixels_per_point,
    );
    let response = ui
        .interact(standing, id.with("buddy"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, t!("title-card-buddy")));
    let now = ui.input(|i| i.time);
    let hop = hop_start(&ctx, id, now, rate, response.clicked());
    let elapsed = now - hop.start;
    // Painted again as each drawing is due, or when Buddy does a surprise.
    let wait = next_drawing(hop.act, elapsed, rate).unwrap_or(hop.idle - now);
    ctx.request_repaint_after(Duration::from_secs_f64(wait.max(0.0)));
    let painter = ui.painter();
    if let (Some(routine), Some(posed)) = (hop.act.routine(), posed(hop.act, elapsed, rate)) {
        for (n, opacity) in posed {
            let mut colors = colors.posed();
            if opacity < 1.0 {
                colors.behind = None;
            }
            let (texture, inset) = posed_texture(&ctx, routine, n, rate, pixels, colors);
            let at = Rect::from_min_size(
                standing.min - inset / pixels_per_point,
                texture.resolution_vec2() / pixels_per_point,
            );
            painter.image(texture.id(), at, UV, Color32::WHITE.gamma_multiply(opacity));
        }
        return;
    }
    let drawings = drawings(hop.act, elapsed, rate);
    let shown = drawings.len() - 1;
    for (i, (pose, opacity)) in drawings.into_iter().enumerate() {
        let shift = Vec2::new(pose.x, -pose.y) * standing.height();
        let at = standing.translate(shift.round_to_pixels(pixels_per_point));
        if i == shown {
            // Solid, so the onion skins show only around it.
            painter.image(textures.silhouette.id(), at, UV, behind);
        }
        for (part, color) in &parts {
            painter.image(part.id(), at, UV, color.gamma_multiply(opacity));
        }
    }
}

/// What Buddy does when it moves: the hop it greets and answers clicks
/// with, or one of the surprises it does now and then.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Act {
    Hop,
    /// Two little hops and then a full one: hop, hop, hop.
    HopHop,
    /// A hop to the left, a hop across to the right, and a hop back.
    Shuffle,
    /// Swaying from side to side on the spot, less and less.
    Shiver,
    // Animated pose to pose, as [`acts`] describes each.
    Blink,
    Wink,
    Nod,
    ShakeNo,
    LookAround,
    Giggle,
    Smitten,
    DoubleTake,
    NodOff,
    Dizzy,
    Topple,
    TapAFoot,
    BalloonRide,
    CatchLunch,
    Peekaboo,
    SwitchOn,
    ClapTheSlate,
    FilmLeader,
}

/// The acts Buddy does when it is left standing: the quieter ones, which do
/// not draw the eye from the work.
const IDLE: [Act; 8] = [
    Act::HopHop,
    Act::Shuffle,
    Act::Shiver,
    Act::Blink,
    Act::LookAround,
    Act::Nod,
    Act::TapAFoot,
    Act::NodOff,
];

/// The acts Buddy does when it is clicked a few times in a row.
const POKED: [Act; 15] = [
    Act::HopHop,
    Act::Shuffle,
    Act::Shiver,
    Act::Wink,
    Act::ShakeNo,
    Act::Giggle,
    Act::Smitten,
    Act::DoubleTake,
    Act::Topple,
    Act::BalloonRide,
    Act::CatchLunch,
    Act::Peekaboo,
    Act::SwitchOn,
    Act::ClapTheSlate,
    Act::FilmLeader,
];

impl Act {
    /// The key poses of an act animated pose to pose, or `None` for one that
    /// moves Buddy whole.
    fn routine(self) -> Option<&'static Routine> {
        match self {
            Act::Hop | Act::HopHop | Act::Shuffle | Act::Shiver => None,
            Act::Blink => Some(&acts::BLINK),
            Act::Wink => Some(&acts::WINK),
            Act::Nod => Some(&acts::NOD),
            Act::ShakeNo => Some(&acts::SHAKE_NO),
            Act::LookAround => Some(&acts::LOOK_AROUND),
            Act::Giggle => Some(&acts::GIGGLE),
            Act::Smitten => Some(&acts::SMITTEN),
            Act::DoubleTake => Some(&acts::DOUBLE_TAKE),
            Act::NodOff => Some(&acts::NOD_OFF),
            Act::Dizzy => Some(&acts::DIZZY),
            Act::Topple => Some(&acts::TOPPLE),
            Act::TapAFoot => Some(&acts::TAP_A_FOOT),
            Act::BalloonRide => Some(&acts::BALLOON_RIDE),
            Act::CatchLunch => Some(&acts::CATCH_LUNCH),
            Act::Peekaboo => Some(&acts::PEEKABOO),
            Act::SwitchOn => Some(&acts::SWITCH_ON),
            Act::ClapTheSlate => Some(&acts::CLAP_THE_SLATE),
            Act::FilmLeader => Some(&acts::FILM_LEADER),
        }
    }

    /// Seconds the act takes.
    fn seconds(self) -> f64 {
        if let Some(routine) = self.routine() {
            return routine.seconds();
        }
        match self {
            Act::Hop => HOP_SECONDS,
            Act::HopHop => 0.6 + HOP_SECONDS,
            Act::Shuffle => 1.1,
            // Shiver, as the rest are routines.
            _ => 0.75,
        }
    }

    /// Where Buddy is `seconds` into the act, as a share of its height:
    /// across to the right and up from where it stands, which it is at
    /// before and after. Never higher than a hop, so every act keeps to the
    /// space above Buddy. A routine stays where it is and moves its parts.
    fn pose(self, seconds: f64) -> Vec2 {
        if self.routine().is_some() || !(0.0..self.seconds()).contains(&seconds) {
            return Vec2::ZERO;
        }
        let up = |y: f32| Vec2::new(0.0, y);
        match self {
            Act::Hop => up(height(seconds)),
            Act::HopHop if seconds < 0.6 => up(arc(seconds % 0.3, 0.3, 0.14)),
            Act::HopHop => up(height(seconds - 0.6)),
            Act::Shuffle => {
                // Three hops a third of a second long, each from one spot to
                // the next, with a moment's rest between them.
                const SPOTS: [f32; 4] = [0.0, -SHUFFLE_STEP, SHUFFLE_STEP, 0.0];
                let step = (seconds / 0.4) as usize;
                let into = seconds - step as f64 * 0.4;
                if into >= 0.3 {
                    return Vec2::new(SPOTS[step + 1], 0.0);
                }
                let along = (into / 0.3) as f32;
                let x = SPOTS[step] + (SPOTS[step + 1] - SPOTS[step]) * along;
                Vec2::new(x, arc(into, 0.3, 0.08))
            }
            _ => {
                let fading = 1.0 - (seconds / self.seconds()) as f32;
                let sway = (seconds * SHIVER_RATE * std::f64::consts::TAU).sin() as f32;
                Vec2::new(SHIVER_SWAY * fading * sway, 0.0)
            }
        }
    }
}

/// How high Buddy is `along` seconds into an arc `length` seconds long that
/// peaks at `peak`: up and down a parabola.
fn arc(along: f64, length: f64, peak: f32) -> f32 {
    let along = (along / length) as f32;
    4.0 * peak * along * (1.0 - along)
}

/// When Buddy's act starts, in seconds of `egui::InputState::time`, what the
/// act is, the drawings a second it is done at, and the pass Buddy was last
/// shown in, kept under its id. With them, when Buddy does a surprise if
/// it is left standing, how many times it was clicked in a row, and where
/// its random picks are up to and
/// the surprise it did last.
#[derive(Debug, Clone, Copy)]
struct Hop {
    start: f64,
    act: Act,
    rate: f64,
    pass: u64,
    idle: f64,
    pokes: u32,
    seed: u64,
    surprise: Option<Act>,
}

impl Hop {
    /// Starts `act` at `start`, and picks when Buddy does a surprise once it
    /// is over and it is left standing.
    fn begin(&mut self, act: Act, start: f64) {
        self.act = act;
        self.start = start;
        let [shortest, longest] = IDLE_SECONDS;
        let share = (self.random() % 1000) as f64 / 1000.0;
        self.idle = self.end() + shortest + share * (longest - shortest);
    }

    /// When the last drawing of the act is over.
    fn end(&self) -> f64 {
        self.start + act_drawings(self.act, self.rate) as f64 / self.rate
    }

    /// One of `acts` picked at random, other than the last one picked.
    fn surprise(&mut self, acts: &[Act]) -> Act {
        let fresh: Vec<Act> = acts
            .iter()
            .copied()
            .filter(|act| Some(*act) != self.surprise)
            .collect();
        let act = fresh[(self.random() % fresh.len() as u64) as usize];
        self.surprise = Some(act);
        act
    }

    /// The next of a run of random numbers, by xorshift: good enough to pick
    /// what Buddy does.
    fn random(&mut self) -> u64 {
        let mut x = self.seed;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.seed = x;
        x
    }
}

/// What the Buddy with `id` does and when, as it is shown `now` at `rate`.
/// It hops a moment after it is shown, having not been shown in the pass
/// before; when it is `clicked` while it is standing; and now when its rate
/// changed, even partway through an act, to show the new rate. Every
/// [`POKES`]th click in a row, and when it has stood still a while, it does a
/// surprise instead, and every [`DIZZY_POKES`]th click makes it dizzy.
fn hop_start(ctx: &egui::Context, id: egui::Id, now: f64, rate: f64, clicked: bool) -> Hop {
    let pass = ctx.cumulative_pass_nr();
    let shown = ctx
        .data(|d| d.get_temp::<Hop>(id))
        .filter(|hop| hop.pass + 1 >= pass);
    let mut hop = shown.unwrap_or_else(|| {
        let mut hop = Hop {
            start: 0.0,
            act: Act::Hop,
            rate,
            pass,
            idle: 0.0,
            pokes: 0,
            // Never zero, which xorshift would keep at zero.
            seed: (id.value() ^ now.to_bits()) | 1,
            surprise: None,
        };
        hop.begin(Act::Hop, now + GREETING);
        hop
    });
    let standing = drawing(hop.act, now - hop.start, rate).is_none();
    if shown.is_some_and(|hop| hop.rate != rate) {
        hop.rate = rate;
        hop.pokes = 0;
        hop.begin(Act::Hop, now);
    } else if clicked && standing {
        let in_a_row = now - hop.end() < POKE_GAP;
        hop.pokes = if in_a_row { hop.pokes + 1 } else { 1 };
        let act = if hop.pokes.is_multiple_of(DIZZY_POKES) {
            Act::Dizzy
        } else if hop.pokes.is_multiple_of(POKES) {
            hop.surprise(&POKED)
        } else {
            Act::Hop
        };
        hop.begin(act, now);
    } else if standing && now >= hop.idle {
        hop.pokes = 0;
        let act = hop.surprise(&IDLE);
        hop.begin(act, now);
    }
    hop.pass = pass;
    ctx.data_mut(|d| d.insert_temp(id, hop));
    hop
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

/// The drawings of `act` at `rate` drawings a second: each one is Buddy
/// where the act has it when the drawing is due, the last standing again.
/// Fewer drawings a second make a choppier act, as fewer frames do in a film.
fn act_drawings(act: Act, rate: f64) -> usize {
    // Less a hair, so a rate the act's length divides evenly lands on time.
    (act.seconds() * rate - 1e-9).ceil() as usize + 1
}

/// The drawings of Buddy doing `act` at `rate` to paint `elapsed` seconds
/// after it starts, oldest first and ending with the one shown: where each
/// is, as a share of Buddy's height (`Act::pose`), and how strongly it shows.
fn drawings(act: Act, elapsed: f64, rate: f64) -> Vec<(Vec2, f32)> {
    let Some(posed) = posed(act, elapsed, rate) else {
        return vec![(Vec2::ZERO, 1.0)];
    };
    posed
        .into_iter()
        .map(|(n, opacity)| (act.pose(n as f64 / rate), opacity))
        .collect()
}

/// Which drawings of `act` at `rate` to paint `elapsed` seconds after it
/// starts, oldest first and ending with the one shown, and how strongly each
/// shows, or `None` while Buddy stands.
fn posed(act: Act, elapsed: f64, rate: f64) -> Option<Vec<(usize, f32)>> {
    let shown = drawing(act, elapsed, rate)?;
    let skins = ONION_SKINS.iter().enumerate().rev();
    let mut posed: Vec<(usize, f32)> = skins
        .filter_map(|(age, &opacity)| Some((shown.checked_sub(age + 1)?, opacity)))
        .collect();
    posed.push((shown, 1.0));
    Some(posed)
}

/// The drawing of `act` at `rate` shown `elapsed` seconds after it starts,
/// held until the next is due, or `None` before the act starts and once it
/// is over.
fn drawing(act: Act, elapsed: f64, rate: f64) -> Option<usize> {
    if elapsed < 0.0 {
        return None;
    }
    let drawing = (elapsed * rate) as usize;
    (drawing < act_drawings(act, rate)).then_some(drawing)
}

/// Seconds from `elapsed` until another drawing of `act` at `rate` is
/// shown, or `None` once the act is over.
fn next_drawing(act: Act, elapsed: f64, rate: f64) -> Option<f64> {
    if elapsed < 0.0 {
        return Some(-elapsed);
    }
    let shown = drawing(act, elapsed, rate)?;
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

/// The textures of Buddy's two parts, its handle, feet, and face, and its
/// box, at `pixels` pixels to a unit of its drawing.
fn part_textures(ctx: &egui::Context, pixels: f32) -> [TextureHandle; 2] {
    kept(ctx, "title_card_buddy_parts", pixels, || {
        let (width, height, parts) = icon::buddy_parts_coverage(pixels);
        parts.map(|part| white(ctx, "title_card_buddy_part", (width, height, part)))
    })
}

/// What a posed drawing is made from: where its routine is, the drawing,
/// the bits of the rate and of the pixels to a unit, and its colors.
type PosedKey = (usize, usize, u64, u32, buddy::Colors);

/// Posed drawings kept at once: the one shown and its onion skins, for a
/// couple of Buddies.
const KEPT_DRAWINGS: usize = 8;

/// The texture of the `n`th drawing of `routine` at `rate`, at `pixels`
/// pixels to a unit of Buddy's drawing, and how far left of and above where
/// Buddy stands it starts, in pixels. Each is drawn once, as it is first
/// shown.
fn posed_texture(
    ctx: &egui::Context,
    routine: &'static Routine,
    n: usize,
    rate: f64,
    pixels: f32,
    colors: buddy::Colors,
) -> (TextureHandle, Vec2) {
    let id = egui::Id::unique("title_card_posed");
    let place = std::ptr::from_ref(routine) as usize;
    let key: PosedKey = (place, n, rate.to_bits(), pixels.to_bits(), colors);
    let mut kept = ctx
        .data(|d| d.get_temp::<Vec<(PosedKey, TextureHandle, Vec2)>>(id))
        .unwrap_or_default();
    if let Some((_, texture, inset)) = kept.iter().find(|(made, ..)| *made == key) {
        return (texture.clone(), *inset);
    }
    let drawing = buddy::draw(routine, n as f64 / rate, pixels, colors);
    let colors = drawing
        .pixels
        .into_iter()
        .map(|[r, g, b, a]| Color32::from_rgba_premultiplied(r, g, b, a))
        .collect();
    let image = egui::ColorImage::new(drawing.size, colors);
    let texture = ctx.load_texture("title_card_posed", image, egui::TextureOptions::LINEAR);
    let inset = Vec2::from(drawing.inset.map(|side| side as f32));
    kept.insert(0, (key, texture.clone(), inset));
    kept.truncate(KEPT_DRAWINGS);
    ctx.data_mut(|d| d.insert_temp(id, kept));
    (texture, inset)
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
        assert_eq!(drawing(Act::Hop, -0.1, HOP_RATE), None);
        assert_eq!(drawing(Act::Hop, 0.0, HOP_RATE), Some(0));
        // Each drawing is held for a twelfth of a second.
        assert_eq!(drawing(Act::Hop, 0.08, HOP_RATE), Some(0));
        assert_eq!(drawing(Act::Hop, 0.09, HOP_RATE), Some(1));
        assert_eq!(drawing(Act::Hop, 0.7, HOP_RATE), Some(8));
        assert_eq!(drawing(Act::Hop, 0.75, HOP_RATE), None);
        // Up and down a parabola a quarter of Buddy's height, then a little
        // bounce as it lands where it left from.
        let heights: Vec<f32> = (0..act_drawings(Act::Hop, HOP_RATE))
            .map(|n| (at(n) * 100.0).round() / 100.0)
            .collect();
        assert_eq!(heights, [0.0, 0.14, 0.22, 0.25, 0.22, 0.14, 0.0, 0.05, 0.0]);
        // The program is painted again as each drawing is due, and then
        // left alone.
        assert_eq!(next_drawing(Act::Hop, -0.25, HOP_RATE), Some(0.25));
        let wait = next_drawing(Act::Hop, 0.05, HOP_RATE).unwrap();
        assert!((wait - (1.0 / HOP_RATE - 0.05)).abs() < 1e-9);
        assert_eq!(next_drawing(Act::Hop, 1.0, HOP_RATE), None);
    }

    #[test]
    fn hops_in_fewer_drawings_at_a_lower_rate() {
        for (rate, count) in [(8.0, 7), (12.0, 9), (15.0, 11), (24.0, 17), (30.0, 21)] {
            assert_eq!(act_drawings(Act::Hop, rate), count, "{rate}");
            // Each lands where it left from, as long after leaving.
            let landed = (count - 1) as f64 / rate;
            assert_eq!(height(landed), 0.0, "{rate}");
            assert!(
                (HOP_SECONDS..HOP_SECONDS + 1.0 / rate).contains(&landed),
                "{rate}"
            );
            assert_eq!(drawing(Act::Hop, count as f64 / rate, rate), None, "{rate}");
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
    fn drawn_at(ctx: &egui::Context, card: &str, time: f64) -> Vec<(Vec2, f32)> {
        let hop = shown(ctx, card);
        drawings(hop.act, time - hop.start, hop.rate)
    }

    /// What the Buddy on `card` does and when.
    fn shown(ctx: &egui::Context, card: &str) -> Hop {
        ctx.data(|d| d.get_temp::<Hop>(card_id(card)))
            .expect("the card was shown")
    }

    /// How high Buddy is in the `n`th drawing of the card's hop.
    fn at(n: usize) -> f32 {
        height(n as f64 / HOP_RATE)
    }

    /// Buddy `n` drawings into the card's hop, shown as strongly as
    /// `opacity`.
    fn up(n: usize, opacity: f32) -> (Vec2, f32) {
        (Vec2::new(0.0, at(n)), opacity)
    }

    /// Buddy standing.
    const STANDING: [(Vec2, f32); 1] = [(Vec2::ZERO, 1.0)];

    /// Partway through the `n`th drawing of a hop that starts at `start`.
    fn during(start: f64, n: usize) -> f64 {
        start + (n as f64 + 0.5) / HOP_RATE
    }

    #[test]
    fn says_hello_when_the_card_is_shown() {
        let ctx = context();
        pass(&ctx, 1.0, Vec::new(), &["about"]);
        assert_eq!(drawn_at(&ctx, "about", 1.0), STANDING);
        let hopping = drawn_at(&ctx, "about", during(1.0 + GREETING, 3));
        // The two drawings before it show as onion skins, the older fainter.
        assert_eq!(hopping, [up(1, 0.3), up(2, 0.5), up(3, 1.0)]);
        pass(&ctx, 3.0, Vec::new(), &["about"]);
        assert_eq!(drawn_at(&ctx, "about", 3.0), STANDING);

        // Shown again after a pass without it, it says hello again.
        pass(&ctx, 4.0, Vec::new(), &[]);
        pass(&ctx, 5.0, Vec::new(), &["about"]);
        let hopping = drawn_at(&ctx, "about", during(5.0 + GREETING, 3));
        assert_eq!(hopping.last(), Some(&up(3, 1.0)));
    }

    #[test]
    fn hops_when_clicked() {
        let ctx = context();
        let shown = pass(&ctx, 1.0, Vec::new(), &["about"]);
        let buddy = named(&ctx, &shown, &t!("title-card-buddy"));
        // After the greeting, it stands still until it is clicked.
        pass(&ctx, 3.0, Vec::new(), &["about"]);
        assert_eq!(drawn_at(&ctx, "about", 3.0), STANDING);
        let mut time = 3.0;
        for events in click(buddy.rect.center()) {
            time += 0.01;
            pass(&ctx, time, events, &["about"]);
        }
        let hopping = drawn_at(&ctx, "about", during(time, 3));
        assert_eq!(hopping.last(), Some(&up(3, 1.0)));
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
        assert_eq!(drawn_at(&ctx, "picker", during(time, 3)), STANDING);
        let hopping = drawn_at(&ctx, "about", during(time, 3));
        assert_eq!(hopping.last(), Some(&up(3, 1.0)));
    }

    #[test]
    fn every_act_keeps_to_the_space_a_hop_takes() {
        for act in [Act::Hop, Act::HopHop, Act::Shuffle, Act::Shiver] {
            for rate in [8.0, 12.0, 15.0, 24.0, 30.0, 60.0] {
                let count = act_drawings(act, rate);
                let poses: Vec<Vec2> = (0..count).map(|n| act.pose(n as f64 / rate)).collect();
                // It starts and ends standing where it stood.
                assert_eq!(poses[0], Vec2::ZERO, "{act:?} at {rate}");
                assert_eq!(poses[count - 1], Vec2::ZERO, "{act:?} at {rate}");
                // It moves, and never higher than a hop or further to the
                // side than a shuffle step.
                assert!(poses.iter().any(|pose| *pose != Vec2::ZERO), "{act:?}");
                for pose in poses {
                    assert!((0.0..=HOP_HEIGHT).contains(&pose.y), "{act:?} {pose:?}");
                    assert!(pose.x.abs() <= SHUFFLE_STEP, "{act:?} {pose:?}");
                }
            }
        }
        // The shuffle steps left, then right, then home.
        let shuffle = |seconds: f64| Act::Shuffle.pose(seconds).x;
        assert_eq!(shuffle(0.35), -SHUFFLE_STEP);
        assert_eq!(shuffle(0.75), SHUFFLE_STEP);
        // The shiver sways both ways at 12 drawings a second.
        let sways: Vec<f32> = (0..9)
            .map(|n| Act::Shiver.pose(f64::from(n) / 12.0).x)
            .collect();
        assert!(sways.iter().any(|x| *x > 0.01) && sways.iter().any(|x| *x < -0.01));
    }

    #[test]
    fn a_routine_is_painted_around_where_buddy_stands() {
        let ctx = context();
        pass(&ctx, 1.0, Vec::new(), &["about"]);
        let id = card_id("about");
        let mut hop = shown(&ctx, "about");
        hop.begin(Act::Topple, 5.0);
        hop.pass = ctx.cumulative_pass_nr();
        ctx.data_mut(|d| d.insert_temp(id, hop));
        let posed = |output: &egui::FullOutput| {
            output
                .shapes
                .iter()
                .filter(|shape| {
                    matches!(
                        shape.shape,
                        egui::Shape::Mesh(_)
                            | egui::Shape::Rect(egui::epaint::RectShape { brush: Some(_), .. })
                    )
                })
                .count()
        };
        // The wordmark, two onion skins, and the drawing shown.
        let falling = pass(&ctx, during(5.0, 8), Vec::new(), &["about"]);
        assert_eq!(posed(&falling), 4);
        // Once it is over Buddy is the logo again: the wordmark, what is
        // behind Buddy, and Buddy.
        let over = pass(&ctx, hop.end() + 0.01, Vec::new(), &["about"]);
        assert_eq!(posed(&over), 3);
    }

    #[test]
    fn the_website_has_the_same_acts() {
        let names =
            |acts: &[Act]| -> Vec<String> { acts.iter().map(|act| format!("{act:?}")).collect() };
        let mut acts: Vec<Act> = [&IDLE[..], &POKED[..], &[Act::Dizzy]].concat();
        acts.sort_by_key(|act| format!("{act:?}"));
        acts.dedup();
        let routines = acts
            .iter()
            .filter_map(|act| Some((format!("{act:?}"), act.routine()?)));
        buddy::website::check(&names(&IDLE), &names(&POKED), routines);
    }

    #[test]
    fn does_a_surprise_when_left_standing_a_while() {
        let ctx = context();
        pass(&ctx, 1.0, Vec::new(), &["about"]);
        let greeting = shown(&ctx, "about");
        assert_eq!(greeting.act, Act::Hop);
        let [shortest, longest] = IDLE_SECONDS;
        let waited = greeting.idle - greeting.end();
        assert!((shortest..longest).contains(&waited), "{waited}");

        // Until then it stands still, however often it is painted.
        pass(&ctx, greeting.idle - 1.0, Vec::new(), &["about"]);
        assert_eq!(shown(&ctx, "about").act, Act::Hop);
        let output = pass(&ctx, greeting.idle - 0.5, Vec::new(), &["about"]);
        // The program is painted again when the surprise is due.
        let wait = output.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        assert!((wait.as_secs_f64() - 0.5).abs() < 1e-3, "{wait:?}");

        pass(&ctx, greeting.idle, Vec::new(), &["about"]);
        let surprise = shown(&ctx, "about");
        assert!(IDLE.contains(&surprise.act), "{:?}", surprise.act);
        assert_eq!(surprise.start, greeting.idle);
        // And waits a while again before the next.
        assert!(surprise.idle - surprise.end() >= shortest);
    }

    #[test]
    fn does_a_surprise_when_clicked_a_few_times_in_a_row() {
        let ctx = context();
        let shown_at = pass(&ctx, 1.0, Vec::new(), &["about"]);
        let buddy = named(&ctx, &shown_at, &t!("title-card-buddy"));
        let mut time = 3.0;
        let poke = |time: &mut f64| {
            for events in click(buddy.rect.center()) {
                *time += 0.01;
                pass(&ctx, *time, events, &["about"]);
            }
            let hop = shown(&ctx, "about");
            // Clicked again just after it lands.
            *time = hop.end() + POKE_GAP / 2.0;
            hop.act
        };
        let mut last = None;
        for click in 1..=DIZZY_POKES * 2 {
            let act = poke(&mut time);
            if click.is_multiple_of(DIZZY_POKES) {
                assert_eq!(act, Act::Dizzy, "click {click}");
            } else if click.is_multiple_of(POKES) {
                assert!(POKED.contains(&act), "click {click}: {act:?}");
                // Never the same one twice running.
                assert_ne!(Some(act), last, "click {click}");
                last = Some(act);
            } else {
                assert_eq!(act, Act::Hop, "click {click}");
            }
        }

        // Clicks with a pause between them are only ever hops.
        for _ in 0..POKES * 2 {
            time += POKE_GAP * 2.0;
            assert_eq!(poke(&mut time), Act::Hop);
        }
    }
}
