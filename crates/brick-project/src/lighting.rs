//! The lights on the set and how each looks on each frame of a shot
//! (LT1-LT7). The lights are the project's, saved in `project.conf`; a
//! shot's keys are its own, shared by its takes, and saved in
//! `lighting.conf` beside `shot.conf` (P12).

use std::fmt;
use std::ops::RangeInclusive;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::drawings::{Ease, Rgb};

use super::{Error, LIGHTING_CONF, Project, ShotId, clean_name, disk};

/// The brightest a light can be set to, in percent (LT6).
pub const MAX_INTENSITY: f32 = 100.0;

/// The addresses of a DMX universe (LT3).
pub const ADDRESSES: RangeInclusive<u16> = 1..=512;

/// The universes a DMX fixture can be in, numbered from 1 as sACN numbers
/// them (LT3).
pub const UNIVERSES: RangeInclusive<u16> = 1..=63_999;

/// The color temperatures, in kelvin, a light can be asked for (LT6).
pub const KELVINS: RangeInclusive<u32> = 1_000..=12_000;

/// The color temperatures a fixture's color temperature channel spans until
/// the user changes them, warmest first (LT3).
pub const DEFAULT_KELVIN_RANGE: [u32; 2] = [2_700, 6_500];

/// The color temperatures a light that mixes its whites from red, green,
/// and blue is offered (LT6).
pub const RGB_KELVIN_RANGE: [u32; 2] = [1_800, 10_000];

/// The most channels a DMX fixture can have (LT3).
pub const MAX_CHANNELS: usize = 32;

/// A light's color (LT6).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Color {
    /// A white of this color temperature, in kelvin.
    Kelvin(u32),
    /// A color mixed from red, green, and blue.
    Rgb(Rgb),
}

impl Color {
    /// The color as red, green, and blue from 0 to 1, brightest channel at
    /// 1 for a color temperature.
    pub fn rgb(self) -> [f32; 3] {
        match self {
            Color::Kelvin(kelvin) => kelvin_rgb(kelvin),
            Color::Rgb(Rgb([r, g, b])) => [r, g, b].map(|c| f32::from(c) / 255.0),
        }
    }
}

/// A color from 0 to 1 as its hue, in degrees from 0 to 360, its
/// saturation, and its value, the brightest of its channels.
pub fn rgb_to_hsv([r, g, b]: [f32; 3]) -> [f32; 3] {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let chroma = max - min;
    let hue = if chroma <= 0.0 {
        0.0
    } else if max == r {
        60.0 * ((g - b) / chroma).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / chroma + 2.0)
    } else {
        60.0 * ((r - g) / chroma + 4.0)
    };
    let saturation = if max <= 0.0 { 0.0 } else { chroma / max };
    [hue, saturation, max]
}

/// A hue in degrees, a saturation, and a value as a color from 0 to 1.
pub fn hsv_to_rgb([hue, saturation, value]: [f32; 3]) -> [f32; 3] {
    let hue = hue.rem_euclid(360.0) / 60.0;
    let chroma = value * saturation.clamp(0.0, 1.0);
    let x = chroma * (1.0 - (hue % 2.0 - 1.0).abs());
    let [r, g, b] = match hue as u32 {
        0 => [chroma, x, 0.0],
        1 => [x, chroma, 0.0],
        2 => [0.0, chroma, x],
        3 => [0.0, x, chroma],
        4 => [x, 0.0, chroma],
        _ => [chroma, 0.0, x],
    };
    let m = value - chroma;
    [r + m, g + m, b + m]
}

/// How a light looks: how bright it is, and its color (LT6).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(from = "LookConf", into = "LookConf")]
pub struct Look {
    /// From 0, off, to [`MAX_INTENSITY`] percent.
    pub intensity: f32,
    /// Its color, or `None` for a light with no color of its own to set.
    pub color: Option<Color>,
}

/// How a look is written: its intensity, and a color temperature or a
/// `#rrggbb` color.
#[derive(Clone, Serialize, Deserialize)]
struct LookConf {
    intensity: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    kelvin: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    color: Option<Rgb>,
}

impl From<LookConf> for Look {
    fn from(conf: LookConf) -> Self {
        let color = match (conf.color, conf.kelvin) {
            (Some(rgb), _) => Some(Color::Rgb(rgb)),
            (None, Some(kelvin)) => Some(Color::Kelvin(kelvin)),
            (None, None) => None,
        };
        Look {
            intensity: conf.intensity,
            color,
        }
        .clamped()
    }
}

impl From<Look> for LookConf {
    fn from(look: Look) -> Self {
        let (kelvin, color) = match look.color {
            Some(Color::Kelvin(kelvin)) => (Some(kelvin), None),
            Some(Color::Rgb(rgb)) => (None, Some(rgb)),
            None => (None, None),
        };
        LookConf {
            intensity: look.intensity,
            kelvin,
            color,
        }
    }
}

impl Look {
    /// Within the intensities and color temperatures offered, as a file
    /// edited by hand may not keep them.
    pub fn clamped(self) -> Look {
        let intensity = if self.intensity.is_finite() {
            self.intensity.clamp(0.0, MAX_INTENSITY)
        } else {
            0.0
        };
        let color = match self.color {
            Some(Color::Kelvin(kelvin)) => Some(Color::Kelvin(
                kelvin.clamp(*KELVINS.start(), *KELVINS.end()),
            )),
            color => color,
        };
        Look { intensity, color }
    }

    /// As near as a light with `abilities` can show it: its color
    /// temperature within the light's, a color only where it takes one, and
    /// on or off where it does not dim (LT6).
    pub fn fitted(self, abilities: Abilities) -> Look {
        let color = match self.color {
            Some(Color::Kelvin(kelvin)) => match abilities.kelvin {
                Some([warm, cool]) => Some(Color::Kelvin(kelvin.clamp(warm, cool))),
                None => default_look(abilities).color,
            },
            Some(Color::Rgb(rgb)) if abilities.color => Some(Color::Rgb(rgb)),
            _ => default_look(abilities).color,
        };
        Look {
            intensity: if abilities.dims {
                self.intensity
            } else if self.intensity > 0.0 {
                MAX_INTENSITY
            } else {
                0.0
            },
            color,
        }
    }

    /// The intensity from 0 to 1.
    pub fn level(&self) -> f32 {
        (self.intensity / MAX_INTENSITY).clamp(0.0, 1.0)
    }

    /// The look `t` of the way from `self` to `to`, `t` from 0 to 1. Colors
    /// mix as light does, in linear light, and color temperatures by
    /// kelvin.
    pub fn mix(&self, to: &Look, t: f32) -> Look {
        let t = t.clamp(0.0, 1.0);
        let intensity = self.intensity + (to.intensity - self.intensity) * t;
        let color = match (self.color, to.color) {
            (Some(Color::Kelvin(a)), Some(Color::Kelvin(b))) => {
                let kelvin = a as f32 + (b as f32 - a as f32) * t;
                Some(Color::Kelvin(kelvin.round() as u32))
            }
            (Some(a), Some(b)) if a == b => Some(a),
            (Some(a), Some(b)) => {
                let (a, b) = (a.rgb(), b.rgb());
                let mixed: [f32; 3] = std::array::from_fn(|i| {
                    let (a, b) = (to_linear(a[i]), to_linear(b[i]));
                    to_srgb(a + (b - a) * t)
                });
                Some(Color::Rgb(Rgb(mixed.map(|c| (c * 255.0).round() as u8))))
            }
            // A light keyed both with and without a color keeps the color
            // it has.
            (a, b) => a.or(b),
        };
        Look { intensity, color }
    }

    /// How the look shows: the color it gives off at its intensity, for
    /// drawing it on the timeline. A light with no color of its own shows
    /// a warm white.
    pub fn shown(&self) -> [f32; 3] {
        let rgb = self.color.unwrap_or(Color::Kelvin(3_200)).rgb();
        let level = self.level();
        rgb.map(|c| to_srgb(to_linear(c) * level))
    }
}

/// How a light goes from a key to the next (LT6): held, or along a timing
/// curve, one of those offered by name or one of the user's own.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fade {
    /// Easing out of the key and into the next.
    #[default]
    Smooth,
    /// At an even pace.
    Linear,
    /// Staying as the key until the next one's frame.
    Hold,
    /// Leaving the key slowly and speeding up into the next.
    SlowOut,
    /// Leaving the key quickly and settling slowly into the next.
    SlowIn,
    /// Along a curve of the user's own, written as `curve = [x1, y1, x2,
    /// y2]`.
    Curve(Ease),
}

impl Fade {
    /// The fades offered by name, in the order they are offered.
    pub const NAMED: [Fade; 5] = [
        Fade::Hold,
        Fade::Linear,
        Fade::Smooth,
        Fade::SlowOut,
        Fade::SlowIn,
    ];

    /// The timing curve the fade follows, or `None` for a hold. Smooth's
    /// handles make the curve a smoothstep, as it always was.
    pub fn ease(self) -> Option<Ease> {
        Some(match self {
            Fade::Hold => return None,
            Fade::Linear => Ease::EVEN,
            Fade::Smooth => Ease::new(1.0 / 3.0, 0.0, 2.0 / 3.0, 1.0),
            Fade::SlowOut => Ease::new(0.42, 0.0, 1.0, 1.0),
            Fade::SlowIn => Ease::new(0.0, 0.0, 0.58, 1.0),
            Fade::Curve(ease) => ease,
        })
    }

    /// The fade following `ease`: the one offered by name when it is the
    /// same to the eye, or else a curve of the user's own.
    pub fn from_ease(ease: Ease) -> Fade {
        let ease = ease.clamped();
        Fade::NAMED
            .into_iter()
            .find(|fade| fade.ease().is_some_and(|named| same_ease(&named, &ease)))
            .unwrap_or(Fade::Curve(ease))
    }

    /// How far, from 0 to 1, the look has gone from a key to the next at
    /// the moment `t` from 0 to 1 between them.
    pub fn progress(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self.ease() {
            None => 0.0,
            Some(ease) => ease.distance(t),
        }
    }

    /// The fade the other way round, leaving the key as this one arrives
    /// at the next.
    pub fn reversed(self) -> Fade {
        match self.ease() {
            None => Fade::Hold,
            Some(ease) => {
                let [[x1, y1], [x2, y2]] = ease.handles;
                Fade::from_ease(Ease::new(1.0 - x2, 1.0 - y2, 1.0 - x1, 1.0 - y1))
            }
        }
    }

    fn is_default(&self) -> bool {
        *self == Fade::default()
    }
}

/// Whether two timing curves are the same to the eye.
pub fn same_ease(a: &Ease, b: &Ease) -> bool {
    a.handles
        .iter()
        .flatten()
        .zip(b.handles.iter().flatten())
        .all(|(x, y)| (x - y).abs() < 1e-3)
}

/// How a light looks from a frame of a shot on (LT6).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Key {
    /// The frame, one based like the X-sheet's rows (AT23).
    pub frame: u32,
    #[serde(flatten)]
    pub look: Look,
    /// How the light goes from this key to the next.
    #[serde(default, skip_serializing_if = "Fade::is_default")]
    pub fade: Fade,
}

/// The keys of one light in a shot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Track {
    /// The light's id (LT2).
    pub light: u32,
    /// Its keys, in frame order, one a frame at most. A TOML array of
    /// tables.
    #[serde(default)]
    pub keys: Vec<Key>,
}

/// How a shot's lights look on its frames (LT6), saved in `lighting.conf`
/// (P12).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ShotLighting {
    /// A track for each light the shot has keys for. A TOML array of tables.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tracks: Vec<Track>,
}

impl ShotLighting {
    /// Whether the shot has no keys, so `lighting.conf` is left out.
    pub fn is_empty(&self) -> bool {
        self.tracks.iter().all(|track| track.keys.is_empty())
    }

    /// A light's keys, in frame order.
    pub fn keys(&self, light: u32) -> &[Key] {
        self.tracks
            .iter()
            .find(|track| track.light == light)
            .map_or(&[], |track| &track.keys)
    }

    /// A light's key on `frame`, if it has one.
    pub fn key(&self, light: u32, frame: u32) -> Option<&Key> {
        self.keys(light).iter().find(|key| key.frame == frame)
    }

    /// Puts `key` on its light's track, in place of a key it has on that
    /// frame.
    pub fn set_key(&mut self, light: u32, key: Key) {
        let index = self
            .tracks
            .iter()
            .position(|t| t.light == light)
            .unwrap_or_else(|| {
                self.tracks.push(Track {
                    light,
                    keys: Vec::new(),
                });
                self.tracks.len() - 1
            });
        let track = &mut self.tracks[index];
        track.keys.retain(|k| k.frame != key.frame);
        let at = track.keys.partition_point(|k| k.frame < key.frame);
        track.keys.insert(at, key);
    }

    /// Takes away a light's key on `frame`. Returns it, if it had one.
    pub fn remove_key(&mut self, light: u32, frame: u32) -> Option<Key> {
        let track = self.tracks.iter_mut().find(|t| t.light == light)?;
        let index = track.keys.iter().position(|k| k.frame == frame)?;
        let key = track.keys.remove(index);
        self.tracks.retain(|t| !t.keys.is_empty());
        Some(key)
    }

    /// How a light looks on `frame`, one based, or `None` when the shot has
    /// no keys for it (LT6).
    pub fn look(&self, light: u32, frame: u32) -> Option<Look> {
        look_at(self.keys(light), frame)
    }

    /// The last frame any light has a key on, or 0 without keys.
    pub fn last_frame(&self) -> u32 {
        self.tracks
            .iter()
            .filter_map(|track| track.keys.last())
            .map(|key| key.frame)
            .max()
            .unwrap_or(0)
    }

    /// Without the keys of lights the project no longer has (LT2).
    pub fn retain_lights(&mut self, kept: impl Fn(u32) -> bool) {
        self.tracks.retain(|track| kept(track.light));
    }

    /// Keys in frame order, one a frame and a track a light at most, from
    /// frame 1 on, with their looks within those offered, as a file edited
    /// by hand may not keep them.
    pub fn tidy(&mut self) {
        let mut tidied: Vec<Track> = Vec::new();
        for track in std::mem::take(&mut self.tracks) {
            let index = match tidied.iter().position(|t| t.light == track.light) {
                Some(index) => index,
                None => {
                    tidied.push(Track {
                        light: track.light,
                        keys: Vec::new(),
                    });
                    tidied.len() - 1
                }
            };
            for key in track.keys {
                if key.frame == 0 || tidied[index].keys.iter().any(|k| k.frame == key.frame) {
                    continue;
                }
                tidied[index].keys.push(Key {
                    look: key.look.clamped(),
                    ..key
                });
            }
            tidied[index].keys.sort_by_key(|key| key.frame);
        }
        tidied.retain(|track| !track.keys.is_empty());
        self.tracks = tidied;
    }
}

/// How a light with `keys`, in frame order, looks on `frame`: as its first
/// key before it, as its last after it, and between two keys on the way from
/// one to the other as the first one's fade goes (LT6).
pub fn look_at(keys: &[Key], frame: u32) -> Option<Look> {
    let after = keys.partition_point(|key| key.frame <= frame);
    match (after.checked_sub(1).map(|i| &keys[i]), keys.get(after)) {
        (None, None) => None,
        (None, Some(next)) => Some(next.look),
        (Some(key), None) => Some(key.look),
        (Some(key), Some(next)) => {
            let span = (next.frame - key.frame) as f32;
            let t = (frame - key.frame) as f32 / span;
            Some(key.look.mix(&next.look, key.fade.progress(t)))
        }
    }
}

/// One channel of a DMX fixture, from its start address on (LT3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    /// The light's intensity.
    Intensity,
    /// The intensity's fine byte, after [`Channel::Intensity`], for 16 bit
    /// dimming.
    IntensityFine,
    Red,
    Green,
    Blue,
    White,
    /// The color temperature, across the fixture's range (LT3).
    Temperature,
    /// A value the fixture needs that never changes, such as a mode or a
    /// strobe channel.
    Fixed(u8),
}

impl Channel {
    /// Every kind of channel, a fixed one at 0, as offered.
    pub const ALL: [Channel; 8] = [
        Channel::Intensity,
        Channel::IntensityFine,
        Channel::Red,
        Channel::Green,
        Channel::Blue,
        Channel::White,
        Channel::Temperature,
        Channel::Fixed(0),
    ];

    /// Whether the two are the same kind of channel, fixed ones whatever
    /// their value.
    pub fn same_kind(self, other: Channel) -> bool {
        std::mem::discriminant(&self) == std::mem::discriminant(&other)
    }
}

/// How a channel is written in `project.conf`: its name, and a fixed one's
/// value after it, as `fixed 255`. Not translated (L6).
impl fmt::Display for Channel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Channel::Intensity => f.write_str("intensity"),
            Channel::IntensityFine => f.write_str("intensity_fine"),
            Channel::Red => f.write_str("red"),
            Channel::Green => f.write_str("green"),
            Channel::Blue => f.write_str("blue"),
            Channel::White => f.write_str("white"),
            Channel::Temperature => f.write_str("temperature"),
            Channel::Fixed(value) => write!(f, "fixed {value}"),
        }
    }
}

impl Channel {
    fn parse(text: &str) -> Option<Channel> {
        Some(match text.trim() {
            "intensity" => Channel::Intensity,
            "intensity_fine" => Channel::IntensityFine,
            "red" => Channel::Red,
            "green" => Channel::Green,
            "blue" => Channel::Blue,
            "white" => Channel::White,
            "temperature" => Channel::Temperature,
            other => Channel::Fixed(other.strip_prefix("fixed")?.trim().parse().ok()?),
        })
    }
}

impl Serialize for Channel {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for Channel {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Channel::parse(&text)
            .ok_or_else(|| serde::de::Error::custom(format!("not a DMX channel: {text}")))
    }
}

/// A common layout of a fixture's channels (LT3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    Dimmer,
    Dimmer16,
    Rgb,
    Rgbw,
    DimmerRgb,
    DimmerRgbw,
    DimmerTemperature,
}

impl Preset {
    pub const ALL: [Preset; 7] = [
        Preset::Dimmer,
        Preset::Dimmer16,
        Preset::Rgb,
        Preset::Rgbw,
        Preset::DimmerRgb,
        Preset::DimmerRgbw,
        Preset::DimmerTemperature,
    ];

    pub fn channels(self) -> Vec<Channel> {
        use Channel::*;
        match self {
            Preset::Dimmer => vec![Intensity],
            Preset::Dimmer16 => vec![Intensity, IntensityFine],
            Preset::Rgb => vec![Red, Green, Blue],
            Preset::Rgbw => vec![Red, Green, Blue, White],
            Preset::DimmerRgb => vec![Intensity, Red, Green, Blue],
            Preset::DimmerRgbw => vec![Intensity, Red, Green, Blue, White],
            Preset::DimmerTemperature => vec![Intensity, Temperature],
        }
    }
}

/// A DMX fixture (LT3).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fixture {
    /// The DMX device it is reached through, by id (LT18), or `None`
    /// until it is given one. The device may be gone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<u32>,
    /// Numbered from 1, within [`UNIVERSES`].
    pub universe: u16,
    /// Its first channel's address, within [`ADDRESSES`].
    pub address: u16,
    /// Its channels, from its address on.
    pub channels: Vec<Channel>,
    /// The color temperatures its temperature channel spans, from its
    /// lowest value to its highest.
    #[serde(default = "default_kelvin_range")]
    pub kelvin: [u32; 2],
}

fn default_kelvin_range() -> [u32; 2] {
    DEFAULT_KELVIN_RANGE
}

impl Default for Fixture {
    fn default() -> Self {
        Self {
            device: None,
            universe: 1,
            address: 1,
            channels: Preset::DimmerRgb.channels(),
            kelvin: DEFAULT_KELVIN_RANGE,
        }
    }
}

impl Fixture {
    fn has(&self, channel: Channel) -> bool {
        self.channels.iter().any(|c| c.same_kind(channel))
    }

    /// The last address it takes, which may be past the universe's end.
    pub fn last_address(&self) -> u32 {
        u32::from(self.address) + self.channels.len().max(1) as u32 - 1
    }
}

/// A light of the Home Assistant server set up in Settings (LT4).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Entity {
    /// Its entity ID, such as `light.key_light`.
    pub entity: String,
    /// Whether it dims, rather than only turning on and off.
    #[serde(default)]
    pub dims: bool,
    /// Whether it takes a color.
    #[serde(default)]
    pub color: bool,
    /// The color temperatures it takes, warmest first, if it takes one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kelvin: Option<[u32; 2]>,
}

/// How a light is reached (LT2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Output {
    Dmx(Fixture),
    HomeAssistant(Entity),
}

/// What a light can show, so its keys offer only that (LT6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Abilities {
    /// Whether it dims, rather than only turning on and off.
    pub dims: bool,
    /// Whether it takes a color.
    pub color: bool,
    /// The color temperatures it takes, warmest first, if any.
    pub kelvin: Option<[u32; 2]>,
}

/// A light on the set (LT2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Light {
    /// Never reused within the project, so a shot's keys stay with their
    /// light.
    pub id: u32,
    pub name: String,
    /// How it looks in a shot that has no keys for it, or `None` to leave
    /// it as it is (LT6).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rest: Option<Look>,
    #[serde(flatten)]
    pub output: Output,
}

impl Light {
    /// What it can show (LT6). A fixture that mixes red, green, and blue
    /// makes whites of a color temperature too.
    pub fn abilities(&self) -> Abilities {
        match &self.output {
            Output::Dmx(fixture) => {
                let color = fixture.has(Channel::Red)
                    && fixture.has(Channel::Green)
                    && fixture.has(Channel::Blue);
                let kelvin = if fixture.has(Channel::Temperature) {
                    Some(ordered(fixture.kelvin))
                } else {
                    color.then_some(RGB_KELVIN_RANGE)
                };
                Abilities {
                    dims: true,
                    color,
                    kelvin,
                }
            }
            Output::HomeAssistant(entity) => Abilities {
                dims: entity.dims,
                color: entity.color,
                kelvin: entity
                    .kelvin
                    .map(ordered)
                    .or(entity.color.then_some(RGB_KELVIN_RANGE)),
            },
        }
    }

    /// The look a new key starts with where the light has no keys yet: its
    /// own look where it has one, or else full and neutral.
    pub fn first_look(&self) -> Look {
        self.rest.unwrap_or_else(|| default_look(self.abilities()))
    }
}

/// Full intensity, white in the middle of the light's color temperatures, or
/// white light from its red, green, and blue, or no color at all (LT6).
pub fn default_look(abilities: Abilities) -> Look {
    let color = match abilities.kelvin {
        Some([warm, cool]) => {
            let middle = u32::midpoint(warm, cool);
            Some(Color::Kelvin((middle / 100 * 100).clamp(warm, cool)))
        }
        None if abilities.color => Some(Color::Rgb(Rgb([255, 255, 255]))),
        None => None,
    };
    Look {
        intensity: MAX_INTENSITY,
        color,
    }
}

/// `range` with its warmest end first.
fn ordered([a, b]: [u32; 2]) -> [u32; 2] {
    [a.min(b), a.max(b)]
}

/// A white of `kelvin` as red, green, and blue from 0 to 1, brightest at 1,
/// after Tanner Helland's fit to the colors of a black body.
pub fn kelvin_rgb(kelvin: u32) -> [f32; 3] {
    let t = kelvin.clamp(*KELVINS.start(), 40_000) as f32 / 100.0;
    let red = if t <= 66.0 {
        255.0
    } else {
        329.698_73 * (t - 60.0).powf(-0.133_204_76)
    };
    let green = if t <= 66.0 {
        99.470_8 * t.ln() - 161.119_57
    } else {
        288.122_16 * (t - 60.0).powf(-0.075_514_85)
    };
    let blue = if t >= 66.0 {
        255.0
    } else if t <= 19.0 {
        0.0
    } else {
        138.517_73 * (t - 10.0).ln() - 305.044_8
    };
    [red, green, blue].map(|c| (c / 255.0).clamp(0.0, 1.0))
}

/// An sRGB channel from 0 to 1 as linear light.
pub fn to_linear(c: f32) -> f32 {
    if c <= 0.040_45 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Linear light from 0 to 1 as an sRGB channel.
pub fn to_srgb(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

impl Project {
    /// The lights on the set, in the order they were added (LT2).
    pub fn lights(&self) -> &[Light] {
        &self.lights
    }

    pub fn light(&self, id: u32) -> Option<&Light> {
        self.lights.iter().find(|light| light.id == id)
    }

    /// Adds a light to the project, giving it the next id (LT2). Returns
    /// its id.
    pub fn add_light(&mut self, mut light: Light) -> super::Result<u32> {
        light.name = clean_name(&light.name)?;
        let id = self.next_light;
        // A project edited by hand may have given out the last id.
        let next = id
            .checked_add(1)
            .filter(|_| self.lights.iter().all(|l| l.id != id))
            .ok_or_else(|| Error::Invalid(t!("project-no-light-ids")))?;
        light.id = id;
        self.lights.push(light);
        self.next_light = next;
        if let Err(e) = self.save_project_conf() {
            self.lights.pop();
            self.next_light = id;
            return Err(e);
        }
        Ok(id)
    }

    /// Changes a light's name, how it is reached, or how it looks without
    /// keys (LT2).
    pub fn set_light(&mut self, mut light: Light) -> super::Result<()> {
        light.name = clean_name(&light.name)?;
        let Some(index) = self.lights.iter().position(|l| l.id == light.id) else {
            return Err(Error::Invalid(t!("project-no-light")));
        };
        if self.lights[index] == light {
            return Ok(());
        }
        let previous = std::mem::replace(&mut self.lights[index], light);
        if let Err(e) = self.save_project_conf() {
            self.lights[index] = previous;
            return Err(e);
        }
        Ok(())
    }

    /// Takes a light off the set, with its keys in every shot (LT2).
    pub fn remove_light(&mut self, id: u32) -> super::Result<()> {
        let Some(index) = self.lights.iter().position(|l| l.id == id) else {
            return Ok(());
        };
        // The keys go first, so a light is never left with keys it lost
        // only in part.
        let shots: Vec<ShotId> = self
            .scenes
            .iter()
            .enumerate()
            .flat_map(|(scene, s)| {
                s.shots
                    .iter()
                    .enumerate()
                    .filter(|(_, shot)| !shot.lighting.keys(id).is_empty())
                    .map(move |(shot, _)| ShotId { scene, shot })
            })
            .collect();
        for shot in shots {
            let Some(mut lighting) = self.shot(shot).map(|s| s.lighting.clone()) else {
                continue;
            };
            lighting.retain_lights(|light| light != id);
            self.set_lighting(shot, lighting)?;
        }
        let light = self.lights.remove(index);
        if let Err(e) = self.save_project_conf() {
            self.lights.insert(index, light);
            return Err(e);
        }
        Ok(())
    }

    /// Saves a shot's lighting keys in its `lighting.conf`, which is removed
    /// when there are none (LT6, P12).
    pub fn set_lighting(&mut self, id: ShotId, mut lighting: ShotLighting) -> super::Result<()> {
        let Some(shot) = self.shot(id) else {
            return Err(Error::Invalid(t!("project-no-shot")));
        };
        lighting.tidy();
        if shot.lighting == lighting {
            return Ok(());
        }
        let path = self.root.join(self.shot_relative(id)).join(LIGHTING_CONF);
        if lighting.is_empty() {
            disk::remove_config(&path)?;
        } else {
            disk::save_config(&path, &lighting)?;
        }
        self.scenes[id.scene].shots[id.shot].lighting = lighting;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(frame: u32, intensity: f32, fade: Fade) -> Key {
        Key {
            frame,
            look: Look {
                intensity,
                color: None,
            },
            fade,
        }
    }

    #[test]
    fn looks_hold_before_the_first_key_and_after_the_last() {
        let keys = [key(5, 20.0, Fade::Linear), key(9, 60.0, Fade::Linear)];
        assert_eq!(look_at(&[], 1), None);
        assert_eq!(look_at(&keys, 1).unwrap().intensity, 20.0);
        assert_eq!(look_at(&keys, 5).unwrap().intensity, 20.0);
        assert_eq!(look_at(&keys, 7).unwrap().intensity, 40.0);
        assert_eq!(look_at(&keys, 9).unwrap().intensity, 60.0);
        assert_eq!(look_at(&keys, 200).unwrap().intensity, 60.0);
    }

    #[test]
    fn fades_ease_hold_or_run_evenly() {
        let at = |fade, frame| {
            let keys = [key(1, 0.0, fade), key(11, 100.0, fade)];
            look_at(&keys, frame).unwrap().intensity
        };
        assert_eq!(at(Fade::Hold, 10), 0.0);
        assert_eq!(at(Fade::Hold, 11), 100.0);
        assert!((at(Fade::Linear, 3) - 20.0).abs() < 1e-4);
        // Smooth starts slower than linear and meets it half way.
        assert!(at(Fade::Smooth, 3) < 20.0);
        assert!((at(Fade::Smooth, 6) - 50.0).abs() < 1e-3);
        assert!(at(Fade::Smooth, 10) > 90.0);
    }

    #[test]
    fn named_fades_bend_as_named_and_curves_are_kept() {
        let at = |fade: Fade, t: f32| fade.progress(t);
        // Smooth is the smoothstep it always was.
        for t in [0.1, 0.3, 0.5, 0.8] {
            let smoothstep = t * t * (3.0 - 2.0 * t);
            assert!((at(Fade::Smooth, t) - smoothstep).abs() < 1e-3, "{t}");
        }
        assert!(at(Fade::SlowOut, 0.25) < 0.25);
        assert!(at(Fade::SlowIn, 0.25) > 0.25);
        assert_eq!(Fade::SlowOut.reversed(), Fade::SlowIn);
        assert_eq!(Fade::Smooth.reversed(), Fade::Smooth);
        assert_eq!(Fade::Hold.reversed(), Fade::Hold);
        // A curve the same as a named fade is that fade.
        assert_eq!(Fade::from_ease(Ease::EVEN), Fade::Linear);
        let own = Ease::new(0.8, 0.0, 0.2, 1.0);
        assert_eq!(Fade::from_ease(own), Fade::Curve(own));
    }

    #[test]
    fn a_curve_fade_is_written_and_read_back() {
        let mut lighting = ShotLighting::default();
        let curve = Fade::Curve(Ease::new(0.7, 0.1, 0.25, 0.9));
        lighting.set_key(1, key(1, 10.0, curve));
        lighting.set_key(1, key(5, 60.0, Fade::SlowIn));
        let text = toml::to_string(&lighting).unwrap();
        assert!(text.contains("curve = [0.7, 0.1, 0.25, 0.9]"), "{text}");
        assert!(text.contains("fade = \"slow_in\""), "{text}");
        let read: ShotLighting = toml::from_str(&text).unwrap();
        assert_eq!(read, lighting);
    }

    #[test]
    fn colors_go_to_hue_and_saturation_and_back() {
        for rgb in [
            [1.0, 0.0, 0.0],
            [0.2, 0.9, 0.4],
            [0.5, 0.5, 1.0],
            [1.0, 1.0, 1.0],
        ] {
            let back = hsv_to_rgb(rgb_to_hsv(rgb));
            for i in 0..3 {
                assert!((back[i] - rgb[i]).abs() < 1e-4, "{rgb:?} {back:?}");
            }
        }
        assert_eq!(rgb_to_hsv([0.0, 0.0, 1.0])[0], 240.0);
    }

    #[test]
    fn colors_mix_in_linear_light_and_temperatures_by_kelvin() {
        let warm = Look {
            intensity: 100.0,
            color: Some(Color::Kelvin(2_000)),
        };
        let cool = Look {
            intensity: 100.0,
            color: Some(Color::Kelvin(6_000)),
        };
        assert_eq!(warm.mix(&cool, 0.25).color, Some(Color::Kelvin(3_000)));
        let red = Look {
            intensity: 100.0,
            color: Some(Color::Rgb(Rgb([255, 0, 0]))),
        };
        let blue = Look {
            intensity: 100.0,
            color: Some(Color::Rgb(Rgb([0, 0, 255]))),
        };
        // Half way in linear light is brighter than half way in sRGB.
        let Some(Color::Rgb(Rgb([r, g, b]))) = red.mix(&blue, 0.5).color else {
            panic!("a color");
        };
        assert_eq!(g, 0);
        assert!(r > 180 && b > 180, "{r} {b}");
    }

    #[test]
    fn keys_are_set_and_removed_one_a_frame() {
        let mut lighting = ShotLighting::default();
        lighting.set_key(2, key(10, 50.0, Fade::Smooth));
        lighting.set_key(2, key(4, 10.0, Fade::Smooth));
        lighting.set_key(2, key(10, 80.0, Fade::Smooth));
        let frames: Vec<u32> = lighting.keys(2).iter().map(|k| k.frame).collect();
        assert_eq!(frames, [4, 10]);
        assert_eq!(lighting.key(2, 10).unwrap().look.intensity, 80.0);
        assert_eq!(lighting.last_frame(), 10);
        assert_eq!(lighting.remove_key(2, 7), None);
        lighting.remove_key(2, 10);
        lighting.remove_key(2, 4);
        assert!(lighting.is_empty());
        assert!(lighting.tracks.is_empty());
    }

    #[test]
    fn lighting_is_written_and_read_back() {
        let mut lighting = ShotLighting::default();
        lighting.set_key(
            1,
            Key {
                frame: 1,
                look: Look {
                    intensity: 100.0,
                    color: Some(Color::Kelvin(3_200)),
                },
                fade: Fade::Smooth,
            },
        );
        lighting.set_key(
            1,
            Key {
                frame: 24,
                look: Look {
                    intensity: 25.5,
                    color: Some(Color::Rgb(Rgb([255, 136, 0]))),
                },
                fade: Fade::Hold,
            },
        );
        let text = toml::to_string(&lighting).unwrap();
        assert!(text.contains("kelvin = 3200"), "{text}");
        assert!(text.contains("color = \"#ff8800\""), "{text}");
        assert!(text.contains("fade = \"hold\""), "{text}");
        let read: ShotLighting = toml::from_str(&text).unwrap();
        assert_eq!(read, lighting);
    }

    #[test]
    fn hand_edited_lighting_is_tidied() {
        let text = r#"
            [[tracks]]
            light = 3
            [[tracks.keys]]
            frame = 9
            intensity = 400
            [[tracks.keys]]
            frame = 2
            intensity = -5
            kelvin = 50
            [[tracks.keys]]
            frame = 0
            intensity = 10
            [[tracks]]
            light = 3
            [[tracks.keys]]
            frame = 9
            intensity = 1
            [[tracks.keys]]
            frame = 5
            intensity = 1
        "#;
        let mut lighting: ShotLighting = toml::from_str(text).unwrap();
        lighting.tidy();
        assert_eq!(lighting.tracks.len(), 1);
        let keys = lighting.keys(3);
        let frames: Vec<u32> = keys.iter().map(|k| k.frame).collect();
        assert_eq!(frames, [2, 5, 9]);
        assert_eq!(keys[0].look.intensity, 0.0);
        assert_eq!(keys[0].look.color, Some(Color::Kelvin(*KELVINS.start())));
        assert_eq!(keys[2].look.intensity, MAX_INTENSITY);
    }

    #[test]
    fn lights_are_written_and_read_back() {
        #[derive(Debug, PartialEq, Serialize, Deserialize)]
        struct Conf {
            lights: Vec<Light>,
        }
        let conf = Conf {
            lights: vec![
                Light {
                    id: 1,
                    name: "Key".into(),
                    rest: Some(Look {
                        intensity: 80.0,
                        color: Some(Color::Kelvin(3_200)),
                    }),
                    output: Output::Dmx(Fixture {
                        device: Some(3),
                        universe: 2,
                        address: 17,
                        channels: vec![
                            Channel::Intensity,
                            Channel::Temperature,
                            Channel::Fixed(255),
                        ],
                        kelvin: [2_700, 5_600],
                    }),
                },
                Light {
                    id: 4,
                    name: "Practical".into(),
                    rest: None,
                    output: Output::HomeAssistant(Entity {
                        entity: "light.lamp".into(),
                        dims: true,
                        color: false,
                        kelvin: Some([2_000, 6_500]),
                    }),
                },
            ],
        };
        let text = toml::to_string(&conf).unwrap();
        assert!(
            text.contains("channels = [\"intensity\", \"temperature\", \"fixed 255\"]"),
            "{text}"
        );
        assert!(text.contains("[lights.dmx]"), "{text}");
        assert!(text.contains("[lights.home_assistant]"), "{text}");
        assert_eq!(toml::from_str::<Conf>(&text).unwrap(), conf);
    }

    #[test]
    fn abilities_follow_the_channels_and_the_entity() {
        let dmx = |channels: Vec<Channel>| Light {
            id: 1,
            name: String::new(),
            rest: None,
            output: Output::Dmx(Fixture {
                channels,
                kelvin: [6_500, 2_700],
                ..Fixture::default()
            }),
        };
        let dimmer = dmx(Preset::Dimmer.channels()).abilities();
        assert!(dimmer.dims && !dimmer.color && dimmer.kelvin.is_none());
        let rgb = dmx(Preset::DimmerRgb.channels()).abilities();
        assert!(rgb.color);
        assert_eq!(rgb.kelvin, Some(RGB_KELVIN_RANGE));
        let bicolor = dmx(Preset::DimmerTemperature.channels()).abilities();
        assert!(!bicolor.color);
        assert_eq!(bicolor.kelvin, Some([2_700, 6_500]));
        assert_eq!(
            default_look(bicolor).color,
            Some(Color::Kelvin(4_600)),
            "the middle of its range"
        );
        assert_eq!(default_look(dimmer).color, None);
    }

    #[test]
    fn channels_are_named_in_the_config() {
        for channel in Channel::ALL.into_iter().chain([Channel::Fixed(200)]) {
            assert_eq!(Channel::parse(&channel.to_string()), Some(channel));
        }
        assert_eq!(Channel::parse("fixed 256"), None);
        assert_eq!(Channel::parse("strobe"), None);
    }

    #[test]
    fn whites_warm_toward_red_and_cool_toward_blue() {
        let [r, _, b] = kelvin_rgb(2_000);
        assert!(r > b);
        let [r, _, b] = kelvin_rgb(10_000);
        assert!(b > r);
        let [r, g, b] = kelvin_rgb(6_600);
        assert!(r > 0.95 && g > 0.95 && b > 0.95);
    }
}
