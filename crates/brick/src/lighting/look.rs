//! The controls of a light's look and of a key's fade to the next, shared
//! by the Lighting tab's details and the light dialog (LT6, LT7): its
//! intensity on a slider and by stops, its color by hue and saturation, hex,
//! red, green, and blue, or gels, its white by color temperature, named
//! whites, and gels that warm or cool it, and the timing curve of its fade.

use eframe::egui::{
    self, Align, Color32, FontId, Layout, Pos2, Rect, RichText, Sense, Shape, Stroke, TextStyle,
    Vec2,
};

use crate::controls::{Icon, ToolButton};
use crate::direct::dim;
use crate::project::{
    Abilities, Color, Ease, Fade, KELVINS, Key, Look, MAX_INTENSITY, Rgb, hsv_to_rgb, rgb_to_hsv,
};
use crate::theme;

/// Colors offered for a light, as gels are: white, then the colors around
/// the wheel and a few tints (LT7).
pub const SWATCHES: [Rgb; 12] = [
    Rgb([255, 255, 255]),
    Rgb([255, 40, 30]),
    Rgb([255, 140, 20]),
    Rgb([255, 200, 120]),
    Rgb([255, 220, 60]),
    Rgb([60, 220, 80]),
    Rgb([40, 230, 200]),
    Rgb([40, 200, 255]),
    Rgb([40, 70, 255]),
    Rgb([150, 90, 255]),
    Rgb([210, 50, 255]),
    Rgb([255, 80, 160]),
];

/// Whites offered by name, as a gaffer calls them, in kelvin (LT7).
const WHITES: [(u32, fn() -> String); 8] = [
    (1_900, || t!("lighting-white-candle")),
    (2_700, || t!("lighting-white-household")),
    (3_200, || t!("lighting-white-tungsten")),
    (4_100, || t!("lighting-white-fluorescent")),
    (5_600, || t!("lighting-white-daylight")),
    (6_500, || t!("lighting-white-overcast")),
    (7_500, || t!("lighting-white-shade")),
    (10_000, || t!("lighting-white-sky")),
];

/// Gels that warm or cool a white, by how many mireds each shifts it, with
/// their usual names (LT7).
const GELS: [(i32, &str); 6] = [
    (42, "¼ CTO"),
    (81, "½ CTO"),
    (159, "CTO"),
    (-30, "¼ CTB"),
    (-68, "½ CTB"),
    (-131, "CTB"),
];

/// Stops an intensity can be opened or closed by with a click, in thirds
/// of a stop, each whole stop doubling or halving it: to either side of the
/// light as it is now, closing from two stops to a third, then opening.
const STOPS: [i32; 8] = [-6, -3, -2, -1, 1, 2, 3, 6];

/// Width of the number fields at the right of the details' rows.
pub const VALUE_WIDTH: f32 = 76.0;
/// Height of the number fields at the right of the details' rows.
pub const VALUE_HEIGHT: f32 = 24.0;
/// Space between the fields of a card in the details.
pub const FIELD_GAP: f32 = 12.0;
/// Height of the colored rail of a light's sliders.
const RAIL_HEIGHT: f32 = 10.0;
/// How many bands a colored rail is drawn in.
const RAIL_BANDS: usize = 48;
/// Height of the strip showing a fade to the next key.
const FADE_HEIGHT: f32 = 26.0;
/// Height of the fade's curve graph.
const GRAPH_HEIGHT: f32 = 150.0;
/// Space between the graph's edge and its curve, so handles at its corners
/// can be grabbed whole.
const GRAPH_PADDING: f32 = 12.0;
/// Radius of a handle of the curve, and how near the pointer must be to
/// grab it.
const HANDLE_RADIUS: f32 = 5.0;
const GRAB_RADIUS: f32 = 12.0;
/// Height of a button picking a named fade.
const FADE_BUTTON_HEIGHT: f32 = 34.0;

/// A color from 0 to 1 as egui draws it.
pub fn color32([r, g, b]: [f32; 3]) -> Color32 {
    let byte = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgb(byte(r), byte(g), byte(b))
}

/// The hue a light of no color of its own is drawn in.
pub fn hue_of(look: &Look) -> [f32; 3] {
    look.color.map_or([1.0, 0.86, 0.7], Color::rgb)
}

/// An intensity as shown, a whole percent where it is one.
pub fn format_intensity(intensity: f32) -> String {
    if (intensity - intensity.round()).abs() < 0.05 {
        format!("{:.0}%", intensity)
    } else {
        format!("{intensity:.1}%")
    }
}

/// A color as `#RRGGBB`.
pub fn hex(Rgb([r, g, b]): Rgb) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

/// A look in words, such as `80% · 3200 K`.
pub fn look_summary(look: &Look) -> String {
    let intensity = format_intensity(look.intensity);
    match look.color {
        Some(Color::Kelvin(kelvin)) => t!(
            "lighting-look-kelvin",
            intensity = intensity,
            kelvin = kelvin
        ),
        Some(Color::Rgb(rgb)) => t!(
            "lighting-look-color",
            intensity = intensity,
            color = hex(rgb)
        ),
        None => intensity,
    }
}

/// A fade's name, and what it does.
pub fn fade_label(fade: Fade) -> (String, String) {
    match fade {
        Fade::Smooth => (t!("lighting-fade-smooth"), t!("lighting-fade-smooth-hint")),
        Fade::Linear => (t!("lighting-fade-linear"), t!("lighting-fade-linear-hint")),
        Fade::Hold => (t!("lighting-fade-hold"), t!("lighting-fade-hold-hint")),
        Fade::SlowOut => (
            t!("lighting-fade-slow-out"),
            t!("lighting-fade-slow-out-hint"),
        ),
        Fade::SlowIn => (
            t!("lighting-fade-slow-in"),
            t!("lighting-fade-slow-in-hint"),
        ),
        Fade::Curve(_) => (t!("lighting-fade-curve"), t!("lighting-fade-curve-hint")),
    }
}

/// A circle of how a light looks, its color at its intensity, ringed so a
/// light that is off still shows; dashed when it is left as it is.
pub fn paint_swatch(painter: &egui::Painter, center: Pos2, radius: f32, look: Option<&Look>) {
    match look {
        Some(look) => {
            painter.circle_filled(center, radius, color32(look.shown()));
            painter.circle_stroke(center, radius, Stroke::new(1.0, theme::text_dim()));
        }
        None => {
            let points: Vec<Pos2> = (0..=24)
                .map(|i| center + Vec2::angled(i as f32 / 24.0 * std::f32::consts::TAU) * radius)
                .collect();
            painter.extend(Shape::dashed_line(
                &points,
                Stroke::new(1.0, theme::text_dim()),
                2.0,
                2.0,
            ));
        }
    }
}

/// A swatch laid out in `ui`.
pub fn swatch(ui: &mut egui::Ui, look: Option<&Look>, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    paint_swatch(ui.painter(), rect.center(), size / 2.0 - 1.0, look);
}

/// A swatch of how a light looks, glowing as brightly as it shines.
pub fn glow_swatch(ui: &mut egui::Ui, look: Option<&Look>, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let center = rect.center();
    let radius = size * 0.3;
    if let Some(look) = look {
        // Rings fading out around the swatch, as bright as the light is.
        let color = color32(look.color.unwrap_or(Color::Kelvin(3_200)).rgb());
        let level = look.level();
        let rings = 8;
        for ring in (1..=rings).rev() {
            let share = ring as f32 / rings as f32;
            let reach = radius + (size / 2.0 - radius) * share;
            let alpha = 0.22 * level * (1.0 - share).powf(1.5);
            ui.painter()
                .circle_filled(center, reach, color.gamma_multiply(alpha));
        }
    }
    paint_swatch(ui.painter(), center, radius, look);
}

/// A field's label at the left of a row and its value at the right.
pub fn field_line(ui: &mut egui::Ui, label: &str, value: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.set_min_height(VALUE_HEIGHT);
        ui.label(dim(label));
        ui.with_layout(Layout::right_to_left(Align::Center), value);
    });
}

/// Width of a field's label on a row with a rail, so the rails line up.
const LABEL_WIDTH: f32 = 84.0;

/// A field on one row: its label, a rail as wide as there is room for
/// showing what it does, and its value at the right to type or drag.
fn slider_line<T>(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut T,
    field: impl FnOnce(&mut egui::Ui, &mut T),
    rail: impl FnOnce(&mut egui::Ui, &mut T) -> egui::Response,
) -> egui::Response {
    ui.horizontal(|ui| {
        ui.set_min_height(VALUE_HEIGHT);
        ui.allocate_ui_with_layout(
            Vec2::new(LABEL_WIDTH, VALUE_HEIGHT),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.set_min_width(LABEL_WIDTH);
                ui.add(egui::Label::new(dim(label)).truncate());
            },
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            field(ui, value);
            ui.add_space(4.0);
            rail(ui, value)
        })
        .inner
    })
    .inner
}

/// A preset in a strip of them: a tile painted the color it gives, named,
/// with the value it sets beneath, long or short as there is room.
struct Tile<T> {
    fill: Color32,
    title: String,
    values: [String; 2],
    on: bool,
    enabled: bool,
    hint: String,
    value: T,
}

/// Height of a tile in a strip of presets.
const TILE_HEIGHT: f32 = 36.0;
/// Space between tiles, and the wider one between groups of them.
const TILE_GAP: f32 = 3.0;
const GROUP_GAP: f32 = 10.0;
/// Height of the bar beneath the tile that is on.
const TILE_MARK: f32 = 3.0;

/// Tiles as wide as `ui` together, in equal widths, split by a wider gap
/// before the tile at `split`. `id_salt` tells the strip apart from others in the same `ui`. Returns
/// the value of the one clicked.
fn tile_strip<T: Copy>(
    ui: &mut egui::Ui,
    id_salt: &str,
    tiles: &[Tile<T>],
    split: Option<usize>,
) -> Option<T> {
    let count = tiles.len() as f32;
    let gaps = (count - 1.0).max(0.0) * TILE_GAP
        + if split.is_some_and(|s| s > 0 && s < tiles.len()) {
            GROUP_GAP - TILE_GAP
        } else {
            0.0
        };
    let width = ui.available_width();
    let tile_width = ((width - gaps) / count).floor();
    let (strip, _) = ui.allocate_exact_size(
        Vec2::new(width, TILE_HEIGHT + TILE_MARK + 2.0),
        Sense::hover(),
    );
    let mut clicked = None;
    let mut x = strip.left();
    for (i, tile) in tiles.iter().enumerate() {
        if i > 0 {
            x += if Some(i) == split {
                GROUP_GAP
            } else {
                TILE_GAP
            };
        }
        let rect = Rect::from_min_size(
            Pos2::new(x, strip.top()),
            Vec2::new(tile_width, TILE_HEIGHT),
        );
        x += tile_width;
        let sense = if tile.enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let response = ui
            .interact(rect, ui.scope_id().with((id_salt, i)), sense)
            .on_hover_text(&tile.hint);
        let hovered = tile.enabled && response.hovered();
        let painter = ui.painter();
        let fill = if tile.enabled {
            tile.fill
        } else {
            tile.fill.gamma_multiply(0.25)
        };
        painter.rect_filled(rect, 0.0, fill);
        let ring = if hovered {
            Stroke::new(2.0, theme::text())
        } else {
            Stroke::new(1.0, theme::border())
        };
        painter.rect_stroke(rect, 0.0, ring, egui::StrokeKind::Inside);
        if tile.on {
            painter.rect_filled(
                Rect::from_min_size(
                    Pos2::new(rect.left(), rect.bottom() + 2.0),
                    Vec2::new(rect.width(), TILE_MARK),
                ),
                0.0,
                theme::brick(),
            );
        }
        // Dark text on a light tile, light on a dark one.
        let ink = if tile.enabled {
            ink_on(tile.fill)
        } else {
            theme::text_dim()
        };
        let room = rect.width() - 6.0;
        let fit = |texts: &[&str], font: FontId| {
            texts
                .iter()
                .map(|text| painter.layout_no_wrap((*text).to_owned(), font.clone(), ink))
                .find(|galley| galley.size().x <= room)
        };
        let title = (!tile.title.is_empty())
            .then(|| fit(&[&tile.title], FontId::proportional(11.5)))
            .flatten();
        let value = fit(
            &[&tile.values[0], &tile.values[1]],
            FontId::proportional(13.5),
        );
        let heights =
            title.as_ref().map_or(0.0, |g| g.size().y) + value.as_ref().map_or(0.0, |g| g.size().y);
        let mut y = rect.center().y - heights / 2.0;
        for galley in [title, value].into_iter().flatten() {
            let size = galley.size();
            painter.galley(Pos2::new(rect.center().x - size.x / 2.0, y), galley, ink);
            y += size.y;
        }
        if tile.enabled && response.clicked() {
            clicked = Some(tile.value);
        }
        if tile.enabled {
            response.on_hover_cursor(egui::CursorIcon::PointingHand);
        }
    }
    clicked
}

/// How light a color looks, from 0 to 1, by its relative luminance.
fn luminance(color: Color32) -> f32 {
    let linear = egui::Rgba::from(color);
    0.2126 * linear.r() + 0.7152 * linear.g() + 0.0722 * linear.b()
}

/// Dark or light text for a tile of `fill`, whichever stands out from it
/// more, as contrast between two lightnesses is measured for reading.
fn ink_on(fill: Color32) -> Color32 {
    let dark = Color32::from_gray(12);
    let light = Color32::from_gray(250);
    let contrast = |a: f32, b: f32| (a.max(b) + 0.05) / (a.min(b) + 0.05);
    let tile = luminance(fill);
    if contrast(tile, luminance(dark)) >= contrast(tile, luminance(light)) {
        dark
    } else {
        light
    }
}

/// The fields of a look: its intensity and its color as the light can show
/// them (LT6, LT7).
pub fn look_fields(ui: &mut egui::Ui, look: &mut Look, abilities: Abilities) {
    intensity_field(ui, look, abilities.dims);
    if abilities.color || abilities.kelvin.is_some() {
        ui.add_space(FIELD_GAP);
        color_field(ui, &mut look.color, abilities);
    }
    *look = look.clamped();
}

/// A look's intensity: typed, on a slider with a rail from dark to the
/// look's color at full, back to 100% on a double click, or opened and
/// closed by stops; On and Off for a light that
/// does not dim (LT7).
fn intensity_field(ui: &mut egui::Ui, look: &mut Look, dims: bool) {
    if !dims {
        field_line(ui, &t!("lighting-intensity"), |ui| {
            let mut on = look.intensity > 0.0;
            let options = [
                (true, t!("app-settings-on")),
                (false, t!("app-settings-off")),
            ];
            if crate::controls::segmented(ui, 2.0 * VALUE_WIDTH, &mut on, &options) {
                look.intensity = if on { MAX_INTENSITY } else { 0.0 };
            }
        });
        return;
    }
    let full = Look {
        intensity: MAX_INTENSITY,
        color: look.color,
    };
    let response = slider_line(
        ui,
        &t!("lighting-intensity"),
        &mut look.intensity,
        |ui, intensity| {
            ui.add_sized(
                [VALUE_WIDTH, VALUE_HEIGHT],
                egui::DragValue::new(intensity)
                    .range(0.0..=MAX_INTENSITY)
                    .max_decimals(1)
                    .speed(0.5)
                    .suffix("%"),
            )
            .on_hover_text(t!("lighting-intensity-field-hint"));
        },
        |ui, intensity| {
            let slider = egui::Slider::new(intensity, 0.0..=MAX_INTENSITY);
            rail_slider(ui, slider, |share| {
                let shown = Look {
                    intensity: share * MAX_INTENSITY,
                    ..full
                };
                color32(shown.shown())
            })
            .interact(Sense::click())
            .on_hover_text(t!("lighting-intensity-hint"))
        },
    );
    if response.double_clicked() {
        look.intensity = MAX_INTENSITY;
    }
    // Stops as a ladder of tiles to either side of the light as it is
    // now, each painted the light at the intensity it gives, as the whites
    // and gels are.
    let paint = |intensity: f32| color32(Look { intensity, ..full }.shown());
    ui.add_space(FIELD_GAP);
    ui.horizontal(|ui| {
        ui.label(dim(t!("lighting-stops")).size(11.0));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(dim(below_full(look.intensity)).size(11.0))
                .on_hover_text(t!("lighting-stops-below-full-hint"));
        });
    });
    ui.add_space(2.0);
    let closing = STOPS.iter().filter(|thirds| **thirds < 0).count();
    let mut tiles: Vec<Tile<f32>> = STOPS
        .into_iter()
        .map(|thirds| {
            let label = thirds_label(thirds, true);
            let to = stopped(look.intensity, thirds as f32 / 3.0);
            let enabled = (to - look.intensity).abs() >= 0.05;
            let hint = if !enabled {
                if look.intensity <= 0.0 {
                    t!("lighting-stop-off-hint")
                } else {
                    t!("lighting-stop-limit-hint", stops = label.clone())
                }
            } else if thirds > 0 {
                t!(
                    "lighting-stop-up-hint",
                    stops = label.clone(),
                    intensity = format_intensity(to)
                )
            } else {
                t!(
                    "lighting-stop-down-hint",
                    stops = label.clone(),
                    intensity = format_intensity(to)
                )
            };
            Tile {
                fill: paint(to),
                title: label,
                values: [format_intensity(to), format!("{to:.0}")],
                on: false,
                enabled,
                hint,
                value: to,
            }
        })
        .collect();
    tiles.insert(
        closing,
        Tile {
            fill: paint(look.intensity),
            title: t!("lighting-stops-now"),
            values: [
                format_intensity(look.intensity),
                format!("{:.0}", look.intensity),
            ],
            on: true,
            enabled: true,
            hint: t!("lighting-stops-now-hint"),
            value: look.intensity,
        },
    );
    if let Some(to) = tile_strip(ui, "stops", &tiles, None) {
        look.intensity = to;
    }
}

/// A count of thirds of a stop as a gaffer writes it, such as `1⅓`, with
/// its sign when `signed`.
fn thirds_label(thirds: i32, signed: bool) -> String {
    let sign = match (signed, thirds.signum()) {
        (true, 1) => "+",
        (true, -1) => "−",
        _ => "",
    };
    let (whole, third) = (thirds.abs() / 3, thirds.abs() % 3);
    let fraction = ["", "⅓", "⅔"][third as usize];
    if whole == 0 && third > 0 {
        format!("{sign}{fraction}")
    } else {
        format!("{sign}{whole}{fraction}")
    }
}

/// How far `intensity` is below full, to the nearest third of a stop.
fn below_full(intensity: f32) -> String {
    if intensity <= 0.0 {
        return t!("lighting-stops-off");
    }
    let thirds = ((MAX_INTENSITY / intensity).log2() * 3.0).round() as i32;
    if thirds == 0 {
        t!("lighting-stops-full")
    } else {
        t!(
            "lighting-stops-below-full",
            stops = thirds_label(thirds, false)
        )
    }
}

/// `intensity` opened, or closed when negative, by `stops`, each doubling
/// it, to a tenth of a percent and within those offered. Nothing opens an
/// intensity of 0.
pub fn stopped(intensity: f32, stops: f32) -> f32 {
    let to = intensity * 2f32.powf(stops);
    ((to * 10.0).round() / 10.0).clamp(0.0, MAX_INTENSITY)
}

/// A white of `kelvin` shifted by `mireds`, as a gel shifts it, to the
/// nearest 10 K and within `range`.
pub fn gelled(kelvin: u32, mireds: i32, [warm, cool]: [u32; 2]) -> u32 {
    let mired = 1e6 / kelvin.max(1) as f32 + mireds as f32;
    let to = if mired <= 0.0 {
        cool as f32
    } else {
        1e6 / mired
    };
    ((to / 10.0).round() as u32 * 10).clamp(warm, cool)
}

/// A look's color, as the light can show it: a white of a color
/// temperature, or a color, with toggles between the two for a light that
/// has both (LT7).
fn color_field(ui: &mut egui::Ui, color: &mut Option<Color>, abilities: Abilities) {
    if abilities.color && abilities.kelvin.is_some() {
        let mut white = matches!(color, Some(Color::Kelvin(_)));
        let options = [(true, t!("lighting-white")), (false, t!("lighting-color"))];
        if crate::controls::segmented(ui, ui.available_width(), &mut white, &options) {
            *color = if white {
                // The white nearest the color, where there is one.
                Some(Color::Kelvin(match color {
                    Some(Color::Rgb(rgb)) => nearest_white(*rgb, abilities),
                    _ => default_kelvin(abilities),
                }))
            } else {
                Some(Color::Rgb(Rgb(color.map_or([255; 3], |c| {
                    c.rgb().map(|v| (v * 255.0).round() as u8)
                }))))
            };
        }
        ui.add_space(FIELD_GAP);
    }
    let white = if !abilities.color {
        true
    } else if abilities.kelvin.is_none() {
        false
    } else {
        matches!(color, Some(Color::Kelvin(_)))
    };
    if white {
        white_field(ui, color, abilities);
    } else {
        rgb_field(ui, color);
    }
}

/// The middle of the light's whites, to the nearest 100 K.
fn default_kelvin(abilities: Abilities) -> u32 {
    match crate::project::default_look(abilities).color {
        Some(Color::Kelvin(kelvin)) => kelvin,
        _ => 5_600,
    }
}

/// The light's white that looks most like `rgb`, by the balance of its red
/// and blue.
fn nearest_white(rgb: Rgb, abilities: Abilities) -> u32 {
    let [warm, cool] = abilities
        .kelvin
        .unwrap_or([*KELVINS.start(), *KELVINS.end()]);
    let [r, _, b] = Color::Rgb(rgb).rgb();
    let balance = |kelvin: u32| {
        let [kr, _, kb] = Color::Kelvin(kelvin).rgb();
        (kb - kr) - (b - r)
    };
    (warm..=cool)
        .step_by(50)
        .min_by(|a, b| balance(*a).abs().total_cmp(&balance(*b).abs()))
        .unwrap_or(warm)
}

/// A white: its color temperature typed or on a slider across the light's
/// whites, a white picked by name, or warmed or cooled by a gel (LT7).
fn white_field(ui: &mut egui::Ui, color: &mut Option<Color>, abilities: Abilities) {
    let range @ [warm, cool] = abilities
        .kelvin
        .unwrap_or([*KELVINS.start(), *KELVINS.end()]);
    let mut kelvin = match color {
        Some(Color::Kelvin(kelvin)) => (*kelvin).clamp(warm, cool),
        _ => default_kelvin(abilities),
    };
    let before = kelvin;
    slider_line(
        ui,
        &t!("lighting-temperature"),
        &mut kelvin,
        |ui, kelvin| {
            let mireds = (1e6 / (*kelvin).max(1) as f32).round();
            ui.add_sized(
                [VALUE_WIDTH, VALUE_HEIGHT],
                egui::DragValue::new(kelvin)
                    .range(warm..=cool)
                    .speed(10.0)
                    .suffix(" K"),
            )
            .on_hover_text(format!(
                "{}\n{}",
                t!("lighting-temperature-field-hint"),
                t!("lighting-mireds", mireds = mireds)
            ));
        },
        |ui, kelvin| {
            let slider = egui::Slider::new(kelvin, warm..=cool).step_by(50.0);
            rail_slider(ui, slider, |share| {
                let kelvin = egui::lerp(warm as f32..=cool as f32, share);
                color32(Color::Kelvin(kelvin.round() as u32).rgb())
            })
            .on_hover_text(t!("lighting-temperature-hint"))
        },
    );
    // The whites and gels fold away to a line, for both the tab and the
    // dialog, and stay folded until they are opened again.
    let folded_id = egui::Id::unique("lighting-whites-and-gels-folded");
    let mut folded = ui.data(|d| d.get_temp::<bool>(folded_id).unwrap_or(false));
    ui.add_space(FIELD_GAP);
    let mut toggled = false;
    ui.horizontal(|ui| {
        ui.label(dim(t!("lighting-whites-and-gels")).size(11.0));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let (icon, name, hint) = if folded {
                (
                    Icon::Expand,
                    t!("lighting-whites-and-gels-show"),
                    t!("lighting-whites-and-gels-show-hint"),
                )
            } else {
                (
                    Icon::Collapse,
                    t!("lighting-whites-and-gels-hide"),
                    t!("lighting-whites-and-gels-hide-hint"),
                )
            };
            toggled = ui
                .add(ToolButton::icon(icon, name))
                .on_hover_text(hint)
                .clicked();
        });
    });
    if toggled {
        folded = !folded;
        ui.data_mut(|d| d.insert_temp(folded_id, folded));
    }
    if !folded {
        white_and_gel_tiles(ui, &mut kelvin, range);
    }
    if kelvin != before || !matches!(color, Some(Color::Kelvin(_))) {
        *color = Some(Color::Kelvin(kelvin));
    }
}

/// The named whites and the gels of `range`, as tiles, setting `kelvin` to
/// the one picked.
fn white_and_gel_tiles(ui: &mut egui::Ui, kelvin: &mut u32, range: [u32; 2]) {
    let [warm, cool] = range;
    let whites: Vec<Tile<u32>> = WHITES
        .into_iter()
        .filter(|(k, _)| (warm..=cool).contains(k))
        .map(|(white, name)| Tile {
            fill: color32(Color::Kelvin(white).rgb()),
            title: name(),
            values: [format!("{white} K"), format!("{}K", white_label(white))],
            on: *kelvin == white,
            enabled: true,
            hint: t!("lighting-white-hint", name = name(), kelvin = white),
            value: white,
        })
        .collect();
    if !whites.is_empty() {
        ui.add_space(2.0);
        ui.label(dim(t!("lighting-whites")).size(11.0));
        ui.add_space(2.0);
        if let Some(white) = tile_strip(ui, "whites", &whites, None) {
            *kelvin = white;
        }
    }
    // Warmest to coolest, as the rail runs, each painted the white it
    // gives.
    let mut gels = GELS;
    gels.sort_by_key(|(mireds, _)| -mireds);
    let warming = gels.iter().filter(|(mireds, _)| *mireds > 0).count();
    let gels: Vec<Tile<u32>> = gels
        .into_iter()
        .map(|(mireds, name)| {
            let to = gelled(*kelvin, mireds, range);
            let enabled = to != *kelvin;
            let hint = if enabled {
                t!(
                    "lighting-gel-hint",
                    gel = name,
                    mireds = format!("{mireds:+}"),
                    kelvin = to
                )
            } else {
                t!("lighting-gel-limit-hint", gel = name)
            };
            Tile {
                fill: color32(Color::Kelvin(to).rgb()),
                title: name.to_owned(),
                values: [format!("{to} K"), format!("{}K", white_label(to))],
                on: false,
                enabled,
                hint,
                value: to,
            }
        })
        .collect();
    ui.add_space(FIELD_GAP);
    ui.horizontal(|ui| {
        ui.label(dim(t!("lighting-gel")).size(11.0));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(dim(t!("lighting-gel-direction")).size(11.0));
        });
    });
    ui.add_space(2.0);
    if let Some(to) = tile_strip(ui, "gels", &gels, Some(warming)) {
        *kelvin = to;
    }
}

/// A color temperature short enough for a button: `3.2` for 3200 K.
fn white_label(kelvin: u32) -> String {
    if kelvin.is_multiple_of(1_000) {
        format!("{}", kelvin / 1_000)
    } else {
        format!("{:.1}", kelvin as f32 / 1_000.0)
    }
}

/// A color: by hue and saturation on rails painted with them, typed as hex
/// or as red, green, and blue, or picked from the swatches (LT7). Its hue
/// is kept while it is white, so turning its saturation back up returns
/// to it.
fn rgb_field(ui: &mut egui::Ui, color: &mut Option<Color>) {
    let current = match color {
        Some(Color::Rgb(rgb)) => *rgb,
        _ => SWATCHES[0],
    };
    let mut rgb = current;
    let id = ui.scope_id().with("lighting_hue");
    let [mut hue, mut saturation, value] = rgb_to_hsv(rgb.0.map(|c| f32::from(c) / 255.0));
    // The hue last set for this color, as a white or a color rounded to
    // bytes no longer says it exactly.
    if let Some((for_rgb, kept)) = ui.data(|d| d.get_temp::<(Rgb, f32)>(id))
        && for_rgb == rgb
    {
        hue = kept;
    }
    let value = if value <= 0.0 { 1.0 } else { value };

    field_line(ui, &t!("lighting-color"), |ui| {
        let mut text = ui
            .data(|d| d.get_temp::<(Rgb, String)>(id.with("hex")))
            .filter(|(for_rgb, _)| *for_rgb == rgb)
            .map_or_else(|| hex(rgb), |(_, text)| text);
        let response = ui
            .add_sized(
                [VALUE_WIDTH, VALUE_HEIGHT],
                egui::TextEdit::singleline(&mut text)
                    .char_limit(7)
                    .align(egui::Align2::CENTER_CENTER)
                    .font(TextStyle::Monospace),
            )
            .on_hover_text(t!("lighting-hex-hint"));
        let typed = text.trim().trim_start_matches('#').to_owned();
        if response.changed()
            && let Some(parsed) = Rgb::parse(&format!("#{typed}"))
        {
            rgb = parsed;
        }
        ui.data_mut(|d| d.insert_temp(id.with("hex"), (rgb, text)));
        let (rect, _) = ui.allocate_exact_size(Vec2::new(22.0, VALUE_HEIGHT), Sense::hover());
        ui.painter().rect_filled(
            rect.shrink(2.0),
            0.0,
            color32(rgb.0.map(|c| f32::from(c) / 255.0)),
        );
        ui.painter().rect_stroke(
            rect.shrink(2.0),
            0.0,
            Stroke::new(1.0, theme::border()),
            egui::StrokeKind::Outside,
        );
    });
    ui.add_space(2.0);

    // Hue and saturation, each on a rail showing what it does.
    let before = (hue, saturation);
    slider_line(
        ui,
        &t!("lighting-hue"),
        &mut hue,
        |ui, hue| {
            ui.add_sized(
                [VALUE_WIDTH, VALUE_HEIGHT],
                egui::DragValue::new(hue)
                    .range(0.0..=360.0)
                    .max_decimals(0)
                    .speed(1.0)
                    .suffix("°"),
            );
        },
        |ui, hue| {
            let slider = egui::Slider::new(hue, 0.0..=360.0);
            rail_slider(ui, slider, |share| {
                color32(hsv_to_rgb([share * 360.0, 1.0, 1.0]))
            })
            .on_hover_text(t!("lighting-hue-hint"))
        },
    );
    ui.add_space(2.0);
    let mut percent = saturation * 100.0;
    let shown_hue = hue;
    slider_line(
        ui,
        &t!("lighting-saturation"),
        &mut percent,
        |ui, percent| {
            ui.add_sized(
                [VALUE_WIDTH, VALUE_HEIGHT],
                egui::DragValue::new(percent)
                    .range(0.0..=100.0)
                    .max_decimals(0)
                    .speed(0.5)
                    .suffix("%"),
            );
        },
        |ui, percent| {
            let slider = egui::Slider::new(percent, 0.0..=100.0);
            rail_slider(ui, slider, |share| {
                color32(hsv_to_rgb([shown_hue, share, 1.0]))
            })
            .on_hover_text(t!("lighting-saturation-hint"))
        },
    );
    saturation = percent / 100.0;
    if (hue, saturation) != before {
        let mixed = hsv_to_rgb([hue, saturation, value]);
        rgb = Rgb(mixed.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8));
    }

    // Red, green, and blue, for a color matched by its numbers.
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let width = ((ui.available_width() - 3.0 * 4.0 - 3.0 * 12.0) / 3.0).max(36.0);
        for (index, name) in ["R", "G", "B"].into_iter().enumerate() {
            ui.label(dim(name).size(11.0));
            ui.add_sized(
                [width, VALUE_HEIGHT],
                egui::DragValue::new(&mut rgb.0[index])
                    .range(0..=255)
                    .speed(1.0),
            )
            .on_hover_text(t!("lighting-rgb-hint"));
        }
    });

    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
        let side = ((ui.available_width() - 5.0 * 4.0) / 6.0).clamp(18.0, 30.0);
        for swatch in SWATCHES {
            let (rect, response) = ui.allocate_exact_size(Vec2::splat(side), Sense::click());
            let chosen = rgb == swatch;
            ui.painter().rect_filled(
                rect.shrink(3.0),
                0.0,
                color32(swatch.0.map(|c| f32::from(c) / 255.0)),
            );
            let stroke = if chosen {
                Stroke::new(2.0, theme::text())
            } else if response.hovered() {
                Stroke::new(1.0, theme::text_dim())
            } else {
                Stroke::new(1.0, theme::border())
            };
            ui.painter()
                .rect_stroke(rect, 0.0, stroke, egui::StrokeKind::Inside);
            if response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(hex(swatch))
                .clicked()
            {
                rgb = swatch;
            }
        }
    });

    // The hue kept for the color as it now is.
    let kept = if rgb == current || (hue, saturation) != before {
        hue
    } else {
        rgb_to_hsv(rgb.0.map(|c| f32::from(c) / 255.0))[0]
    };
    ui.data_mut(|d| d.insert_temp(id, (rgb, kept)));
    if rgb != current || !matches!(color, Some(Color::Rgb(_))) {
        *color = Some(Color::Rgb(rgb));
    }
}

/// A slider as wide as `ui` whose rail is painted `color_at` each share of
/// the way along it, so it shows what the light does as it is dragged. It
/// is flat and square like every other rail (U1), ringed so a dark end still
/// shows on the panel, and faded while the slider is disabled.
pub fn rail_slider(
    ui: &mut egui::Ui,
    slider: egui::Slider<'_>,
    color_at: impl Fn(f32) -> Color32,
) -> egui::Response {
    let slot = ui.painter().add(Shape::Noop);
    let response = ui
        .scope(|ui| {
            ui.spacing_mut().slider_width = ui.available_width();
            ui.spacing_mut().slider_rail_height = 0.0;
            ui.add(slider.show_value(false))
        })
        .inner;
    // Inset as egui insets the handle's path, so each color lines up with
    // the value the handle shows there.
    let inset = response.rect.height() / 2.5 * 0.75;
    let rect = Rect::from_center_size(
        response.rect.center(),
        Vec2::new(response.rect.width() - 2.0 * inset, RAIL_HEIGHT),
    );
    let enabled = ui.is_enabled();
    let mut mesh = egui::Mesh::default();
    for band in 0..=RAIL_BANDS {
        let share = band as f32 / RAIL_BANDS as f32;
        let x = egui::lerp(rect.left()..=rect.right(), share);
        let mut color = color_at(share);
        if !enabled {
            color = color.gamma_multiply(0.4);
        }
        let top = mesh.vertices.len() as u32;
        mesh.colored_vertex(Pos2::new(x, rect.top()), color);
        mesh.colored_vertex(Pos2::new(x, rect.bottom()), color);
        if band > 0 {
            mesh.add_triangle(top - 2, top - 1, top);
            mesh.add_triangle(top - 1, top, top + 1);
        }
    }
    ui.painter().set(
        slot,
        Shape::Vec(vec![
            Shape::mesh(mesh),
            Shape::rect_stroke(
                rect.expand(1.0),
                0.0,
                Stroke::new(1.0, theme::border()),
                egui::StrokeKind::Inside,
            ),
        ]),
    );
    response
}

/// Draws a fade's timing curve in `rect`, from the bottom left to the top
/// right, a hold as a step, for its graph and its button.
fn paint_curve(painter: &egui::Painter, rect: Rect, fade: Fade, stroke: Stroke) {
    let to_screen = |x: f32, y: f32| {
        Pos2::new(
            rect.left() + x * rect.width(),
            rect.bottom() - y * rect.height(),
        )
    };
    let points: Vec<Pos2> = match fade.ease() {
        None => vec![
            to_screen(0.0, 0.0),
            to_screen(1.0, 0.0),
            to_screen(1.0, 1.0),
        ],
        Some(ease) => (0..=40)
            .map(|i| {
                let t = i as f32 / 40.0;
                to_screen(t, ease.distance(t))
            })
            .collect(),
    };
    painter.add(Shape::line(points, stroke));
}

/// The fade editor's memory between frames: the handle being dragged.
#[derive(Debug, Clone, Copy, Default)]
struct GraphDrag(Option<usize>);

/// How a key fades to the next (LT7): the fades offered by name as buttons
/// drawing their curves, the curve's graph with its two handles to bend it
/// into one of the user's own and a dot on each frame between the keys,
/// its handles typed, a button reversing it, and a strip of how the light
/// looks along the way. Returns whether `fade` changed.
pub fn fade_editor(ui: &mut egui::Ui, fade: &mut Fade, key: &Key, next: Option<&Key>) -> bool {
    let before = *fade;
    fade_buttons(ui, fade);
    ui.add_space(8.0);
    fade_graph(ui, fade, key, next);
    if let Some(ease) = fade.ease() {
        ui.add_space(6.0);
        let mut values = {
            let [[x1, y1], [x2, y2]] = ease.handles;
            [x1, y1, x2, y2]
        };
        let typed = values;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let reverse = t!("lighting-fade-reverse");
            let reverse_width = ui
                .painter()
                .layout_no_wrap(
                    reverse.clone(),
                    TextStyle::Button.resolve(ui.style()),
                    Color32::PLACEHOLDER,
                )
                .size()
                .x
                + 16.0;
            let width = ((ui.available_width() - reverse_width - 4.0 * 4.0) / 4.0).max(36.0);
            for (index, value) in values.iter_mut().enumerate() {
                let name = ["x1", "y1", "x2", "y2"][index];
                ui.add_sized(
                    [width, VALUE_HEIGHT],
                    egui::DragValue::new(value)
                        .range(0.0..=1.0)
                        .max_decimals(2)
                        .min_decimals(2)
                        .speed(0.005),
                )
                .on_hover_text(t!("lighting-fade-handle-hint", handle = name));
            }
            if ui
                .add(crate::controls::ToolButton::text(reverse))
                .on_hover_text(t!("lighting-fade-reverse-hint"))
                .clicked()
            {
                *fade = fade.reversed();
            }
        });
        if values != typed {
            let [x1, y1, x2, y2] = values;
            *fade = Fade::from_ease(Ease::new(x1, y1, x2, y2));
        }
    }
    ui.add_space(8.0);
    fade_strip(ui, key, *fade, next);
    *fade != before
}

/// A button for each fade offered by name, drawing its curve, the one the
/// key has filled; a curve of the user's own fills none.
fn fade_buttons(ui: &mut egui::Ui, fade: &mut Fade) {
    let count = Fade::NAMED.len() as f32;
    let gap = 3.0;
    let width = ((ui.available_width() - gap * (count - 1.0)) / count).max(28.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for named in Fade::NAMED {
            let (rect, response) =
                ui.allocate_exact_size(Vec2::new(width, FADE_BUTTON_HEIGHT), Sense::click());
            let on = *fade == named;
            let (fill, color) = if on {
                (theme::brick(), theme::on_brick())
            } else if response.hovered() {
                (ui.visuals().widgets.hovered.weak_bg_fill, theme::text())
            } else {
                (theme::background(), theme::text_dim())
            };
            let painter = ui.painter();
            painter.rect_filled(rect, 0.0, fill);
            painter.rect_stroke(
                rect,
                0.0,
                Stroke::new(1.0, theme::border()),
                egui::StrokeKind::Inside,
            );
            let room = Rect::from_center_size(rect.center(), Vec2::new(22.0, 18.0));
            paint_curve(painter, room, named, Stroke::new(1.6, color));
            let (name, hint) = fade_label(named);
            if response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(format!("{name}\n{hint}"))
                .clicked()
            {
                *fade = named;
            }
        }
    });
}

/// The graph of a fade's timing curve, from the key at the bottom left to
/// the next at the top right, with a line up from each frame between them,
/// a dot where each frame falls on the curve, and, but for a hold, its two
/// handles, which drag to bend it. A double click returns it to Smooth.
fn fade_graph(ui: &mut egui::Ui, fade: &mut Fade, key: &Key, next: Option<&Key>) {
    let size = Vec2::new(ui.available_width(), GRAPH_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let id = response.id;
    let plot = rect.shrink(GRAPH_PADDING);
    let to_screen = |[x, y]: [f32; 2]| {
        Pos2::new(
            plot.left() + x * plot.width(),
            plot.bottom() - y * plot.height(),
        )
    };
    let to_curve = |pos: Pos2| {
        [
            ((pos.x - plot.left()) / plot.width()).clamp(0.0, 1.0),
            ((plot.bottom() - pos.y) / plot.height()).clamp(0.0, 1.0),
        ]
    };
    let mut drag = ui.data(|d| d.get_temp::<GraphDrag>(id)).unwrap_or_default();
    let ease = fade.ease();
    let handle_at = |pos: Pos2| {
        let ease = ease?;
        (0..2)
            .map(|i| (i, to_screen(ease.handles[i]).distance(pos)))
            .filter(|(_, d)| *d <= GRAB_RADIUS)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    };
    let pointer = response.interact_pointer_pos().or(response.hover_pos());
    let near = pointer.and_then(handle_at);
    if response.drag_started() {
        drag.0 = ui.input(|i| i.pointer.press_origin()).and_then(handle_at);
    }
    if response.dragged()
        && let (Some(handle), Some(pos), Some(mut ease)) = (drag.0, pointer, ease)
    {
        ease.handles[handle] = to_curve(pos);
        *fade = Fade::from_ease(ease);
    }
    if response.drag_stopped() {
        drag.0 = None;
    }
    ui.data_mut(|d| d.insert_temp(id, drag));
    if response.double_clicked() {
        *fade = Fade::Smooth;
    }
    if near.is_some() || drag.0.is_some() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
    }

    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, theme::background());
    painter.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0, theme::border()),
        egui::StrokeKind::Inside,
    );
    // A line up from each frame between the keys, where they fit.
    let span = next.map_or(0, |next| next.frame.saturating_sub(key.frame));
    let faint = Stroke::new(1.0, theme::border().gamma_multiply(0.5));
    if (2..=96).contains(&span) {
        for i in 1..span {
            let x = plot.left() + plot.width() * i as f32 / span as f32;
            painter.vline(x, plot.y_range(), faint);
        }
    }
    painter.hline(
        plot.x_range(),
        plot.bottom(),
        Stroke::new(1.0, theme::border()),
    );
    painter.hline(
        plot.x_range(),
        plot.top(),
        Stroke::new(1.0, theme::border()),
    );
    // The two looks at the ends.
    let end_look = next.map_or(key.look, |next| next.look);
    painter.text(
        Pos2::new(plot.left() + 2.0, plot.bottom() - 4.0),
        egui::Align2::LEFT_BOTTOM,
        look_summary(&key.look),
        FontId::proportional(10.5),
        theme::text_dim(),
    );
    painter.text(
        Pos2::new(plot.right() - 2.0, plot.top() + 4.0),
        egui::Align2::RIGHT_TOP,
        look_summary(&end_look),
        FontId::proportional(10.5),
        theme::text_dim(),
    );

    let accent = theme::brick_hover();
    if let Some(ease) = fade.ease() {
        for (corner, handle) in [[0.0, 0.0], [1.0, 1.0]].into_iter().zip(ease.handles) {
            painter.add(Shape::dashed_line(
                &[to_screen(corner), to_screen(handle)],
                Stroke::new(1.0, theme::text_dim()),
                4.0,
                3.0,
            ));
        }
    }
    paint_curve(&painter, plot, *fade, Stroke::new(2.0, theme::text()));
    // Where each frame between the keys falls on the curve.
    if (1..=96).contains(&span) {
        for i in 0..=span {
            let t = i as f32 / span as f32;
            let at = to_screen([t, fade.progress(t).max(if i == span { 1.0 } else { 0.0 })]);
            painter.circle(at, 2.5, accent, Stroke::new(1.0, theme::background()));
        }
    }
    if let Some(ease) = fade.ease() {
        for (i, handle) in ease.handles.into_iter().enumerate() {
            let hot = drag.0 == Some(i) || (drag.0.is_none() && near == Some(i));
            let at = to_screen(handle);
            if hot {
                painter.circle_filled(at, HANDLE_RADIUS + 6.0, accent.gamma_multiply(0.2));
            }
            painter.circle(
                at,
                if hot {
                    HANDLE_RADIUS + 1.5
                } else {
                    HANDLE_RADIUS
                },
                theme::background(),
                Stroke::new(2.0, accent),
            );
        }
    }
    for corner in [[0.0, 0.0], [1.0, 1.0]] {
        painter.rect_filled(
            Rect::from_center_size(to_screen(corner), Vec2::splat(6.0)),
            0.0,
            theme::text(),
        );
    }
    response.on_hover_text(t!("lighting-fade-graph-hint"));
}

/// A strip showing how the light goes from `key` to `next` with `fade`:
/// the light's color at each moment between them, with its intensity traced
/// over it, and the two keys' frames at its ends. Without a next key the
/// light stays as the key, so the strip is the key's look all the way.
fn fade_strip(ui: &mut egui::Ui, key: &Key, fade: Fade, next: Option<&Key>) {
    let (rect, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), FADE_HEIGHT), Sense::hover());
    let look_at = |t: f32| match next {
        Some(next) => key.look.mix(&next.look, fade.progress(t)),
        None => key.look,
    };
    let painter = ui.painter_at(rect.expand(1.0));
    let mut mesh = egui::Mesh::default();
    let mut trace = Vec::with_capacity(RAIL_BANDS + 1);
    let room = rect.shrink2(Vec2::new(0.0, 4.0));
    for band in 0..=RAIL_BANDS {
        let t = band as f32 / RAIL_BANDS as f32;
        let x = egui::lerp(rect.left()..=rect.right(), t);
        let look = look_at(t);
        let color = color32(look.shown());
        let top = mesh.vertices.len() as u32;
        mesh.colored_vertex(Pos2::new(x, rect.top()), color);
        mesh.colored_vertex(Pos2::new(x, rect.bottom()), color);
        if band > 0 {
            mesh.add_triangle(top - 2, top - 1, top);
            mesh.add_triangle(top - 1, top, top + 1);
        }
        trace.push(Pos2::new(
            x,
            egui::lerp(room.bottom()..=room.top(), look.level()),
        ));
    }
    painter.add(Shape::mesh(mesh));
    // A dark line under a light one, so the trace shows on any color.
    painter.add(Shape::line(
        trace.clone(),
        Stroke::new(3.0, Color32::from_black_alpha(140)),
    ));
    painter.add(Shape::line(
        trace,
        Stroke::new(1.5, Color32::from_white_alpha(230)),
    ));
    painter.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0, theme::border()),
        egui::StrokeKind::Outside,
    );
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        ui.label(dim(t!("audio-frame", frame = key.frame)).size(11.0));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let end = next.map_or_else(
                || t!("lighting-fade-end"),
                |next| t!("audio-frame", frame = next.frame),
            );
            ui.label(dim(end).size(11.0));
            if let Some(next) = next {
                let frames = next.frame - key.frame;
                ui.label(RichText::new(t!("lighting-fade-frames", frames = frames)).size(11.0));
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ink_stands_out_from_its_tile() {
        assert_eq!(ink_on(Color32::from_gray(255)), Color32::from_gray(12));
        assert_eq!(ink_on(Color32::from_gray(0)), Color32::from_gray(250));
        // A middling tan, as a stop down from tungsten is, takes dark text.
        assert_eq!(
            ink_on(Color32::from_rgb(190, 150, 120)),
            Color32::from_gray(12)
        );
    }

    #[test]
    fn thirds_read_as_a_gaffer_writes_them() {
        assert_eq!(thirds_label(-6, true), "−2");
        assert_eq!(thirds_label(-1, true), "−⅓");
        assert_eq!(thirds_label(2, true), "+⅔");
        assert_eq!(thirds_label(4, false), "1⅓");
    }

    #[test]
    fn stops_double_and_halve() {
        assert_eq!(stopped(40.0, 1.0), 80.0);
        assert_eq!(stopped(40.0, -1.0), 20.0);
        assert_eq!(stopped(80.0, 1.0), MAX_INTENSITY);
        assert_eq!(stopped(0.0, 1.0), 0.0);
        assert!((stopped(50.0, 1.0 / 3.0) - 63.0).abs() < 0.05);
    }

    #[test]
    fn gels_warm_and_cool_by_mireds() {
        // Full CTO takes daylight to a little under 3000 K.
        let warmed = gelled(5_600, 159, [1_000, 12_000]);
        assert!((2_900..=3_000).contains(&warmed), "{warmed}");
        // Full CTB takes tungsten to about daylight.
        let cooled = gelled(3_200, -131, [1_000, 12_000]);
        assert!((5_400..=5_800).contains(&cooled), "{cooled}");
        // Never past the light's range.
        assert_eq!(gelled(3_000, 159, [2_700, 6_500]), 2_700);
    }

    #[test]
    fn a_white_is_found_for_a_color() {
        let abilities = Abilities {
            dims: true,
            color: true,
            kelvin: Some([1_800, 10_000]),
        };
        let warm = nearest_white(Rgb([255, 160, 80]), abilities);
        let cool = nearest_white(Rgb([200, 220, 255]), abilities);
        assert!(warm < 3_500 && cool > 6_500, "{warm} {cool}");
    }
}
