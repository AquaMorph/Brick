//! The lines a Brick MOCO controller and its host send each other (MF3 to
//! MF14): reading what the controller sends, and writing requests.

use std::collections::BTreeMap;
use std::fmt::Write as _;

/// The newest protocol this host knows (MF14). A controller with a newer
/// one is not driven.
pub const PROTOCOL: u32 = 1;

/// The lowest and highest position, in steps, a controller takes (MF5).
pub const POSITIONS: std::ops::RangeInclusive<i64> = -1_000_000_000..=1_000_000_000;

/// A line the controller sent (MF3).
#[derive(Debug, Clone, PartialEq)]
pub enum Line {
    /// The one reply to a request: `ok` or `err`, with the request's id.
    Reply {
        id: Option<u32>,
        answer: Result<Vec<String>, Refusal>,
    },
    /// Something the controller says by itself, such as `! idle`.
    Event {
        name: String,
        id: Option<u32>,
        words: Vec<String>,
    },
}

/// Why a request was refused (MF6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    /// What the host acts on, such as `busy` or `range`.
    pub code: String,
    /// What a person is shown.
    pub message: String,
}

/// Reads a line the controller sent, or `None` for one that is neither a
/// reply nor an event, such as noise as a board starts.
pub fn parse(line: &str) -> Option<Line> {
    let mut words = line.split_ascii_whitespace();
    let first = words.next()?;
    let mut rest: Vec<&str> = words.collect();
    let id = rest
        .first()
        .and_then(|word| word.strip_prefix('#'))
        .and_then(|id| id.parse().ok());
    if id.is_some() {
        rest.remove(0);
    }
    let owned = |words: &[&str]| words.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>();
    match first {
        "ok" => Some(Line::Reply {
            id,
            answer: Ok(owned(&rest)),
        }),
        "err" => {
            let code = rest.first().map_or_else(String::new, |c| (*c).to_owned());
            let message = rest.get(1..).unwrap_or_default().join(" ");
            Some(Line::Reply {
                id,
                answer: Err(Refusal { code, message }),
            })
        }
        "!" => {
            // An event's id comes after its name: `! idle #7 why=done`.
            let name = (*rest.first()?).to_owned();
            let mut words = rest.get(1..).unwrap_or_default().to_vec();
            let id = words
                .first()
                .and_then(|word| word.strip_prefix('#'))
                .and_then(|id| id.parse().ok());
            if id.is_some() {
                words.remove(0);
            }
            Some(Line::Event {
                name,
                id,
                words: owned(&words),
            })
        }
        _ => None,
    }
}

/// The value of the field `key` in `words`, found by its key (MF14).
pub fn field<'a>(words: &'a [String], key: &str) -> Option<&'a str> {
    words.iter().find_map(|word| {
        let (k, value) = word.split_once('=')?;
        (k == key).then_some(value)
    })
}

/// A text field, with `-` for none (MF3).
fn text(words: &[String], key: &str) -> Option<String> {
    field(words, key)
        .filter(|value| *value != "-")
        .map(str::to_owned)
}

/// The fields keyed by an axis's number, such as positions: `1=3200`.
pub fn by_axis(words: &[String]) -> BTreeMap<u8, i64> {
    words
        .iter()
        .filter_map(|word| {
            let (axis, value) = word.split_once('=')?;
            Some((axis.parse().ok()?, value.parse().ok()?))
        })
        .collect()
}

/// Who a controller is, from `info` (MF4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Info {
    /// The protocol's version (MF14).
    pub proto: u32,
    /// The firmware's version, such as `2026.11.0`.
    pub firmware: String,
    /// The board, such as `teensy40` (MF2).
    pub board: String,
    /// How many axes it has, numbered from 1.
    pub axes: u8,
}

impl Info {
    /// Reads `info`'s reply, or `None` when it is not from Brick MOCO.
    pub fn parse(words: &[String]) -> Option<Info> {
        if words.first().map(String::as_str) != Some("brick-moco") {
            return None;
        }
        Some(Info {
            proto: field(words, "proto")?.parse().ok()?,
            firmware: field(words, "fw").unwrap_or_default().to_owned(),
            board: field(words, "board").unwrap_or_default().to_owned(),
            axes: field(words, "axes")?.parse().ok()?,
        })
    }
}

/// An axis's settings, from `config 1` (MF11).
#[derive(Debug, Clone, PartialEq)]
pub struct AxisConfig {
    pub axis: u8,
    /// Whether its driver started, so it can move.
    pub ready: bool,
    /// Its soft limits, in steps.
    pub min: i64,
    pub max: i64,
    /// How many steps make a unit, and the unit's name, for showing
    /// positions.
    pub scale: f64,
    pub unit: Option<String>,
    pub name: Option<String>,
    /// Every setting as the controller gave it, in its order, `ready` and
    /// `axis` left out, for editing and keeping them (MC11).
    pub fields: Vec<(String, String)>,
}

impl AxisConfig {
    pub fn parse(words: &[String]) -> Option<AxisConfig> {
        let number = |key: &str| field(words, key).and_then(|v| v.parse::<i64>().ok());
        Some(AxisConfig {
            axis: field(words, "axis")?.parse().ok()?,
            ready: field(words, "ready") == Some("1"),
            min: number("min").unwrap_or(*POSITIONS.start()),
            max: number("max").unwrap_or(*POSITIONS.end()),
            scale: field(words, "scale")
                .and_then(|s| s.parse().ok())
                .filter(|s: &f64| s.is_finite() && *s > 0.0)
                .unwrap_or(1.0),
            unit: text(words, "unit"),
            name: text(words, "name"),
            fields: fields(words)
                .into_iter()
                .filter(|(key, _)| key != "axis" && key != "ready")
                .collect(),
        })
    }

    /// Whether its soft limits were set, rather than left as wide as they
    /// go.
    pub fn limited(&self) -> bool {
        self.min > *POSITIONS.start() || self.max < *POSITIONS.end()
    }

    /// The fastest it runs, in steps a second (MF11).
    #[must_use]
    pub fn top_speed(&self) -> i64 {
        self.setting("speed").unwrap_or(1000).max(1)
    }

    /// How quickly it speeds up and slows down, in steps a second squared
    /// (MF11).
    #[must_use]
    pub fn acceleration(&self) -> i64 {
        self.setting("accel").unwrap_or(1000).max(1)
    }

    /// The setting `key`, if it gave one and it is a whole number.
    pub(crate) fn setting(&self, key: &str) -> Option<i64> {
        let field = self.fields.iter().find(|(name, _)| name == key);
        field.and_then(|(_, value)| value.parse().ok())
    }
}

/// Every `key=value` field of `words`, in order.
pub fn fields(words: &[String]) -> Vec<(String, String)> {
    words
        .iter()
        .filter_map(|word| {
            let (key, value) = word.split_once('=')?;
            Some((key.to_owned(), value.to_owned()))
        })
        .collect()
}

/// The controller's own settings, from `config` (MF11).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ControllerConfig {
    /// Its name, which tells it apart from the others (MC9).
    pub name: Option<String>,
    /// Every setting as it gave them, `name` and `jog`.
    pub fields: Vec<(String, String)>,
}

impl ControllerConfig {
    pub fn parse(words: &[String]) -> ControllerConfig {
        ControllerConfig {
            name: text(words, "name"),
            fields: fields(words),
        }
    }
}

/// Whether `name` is one a controller takes: up to 15 letters, digits,
/// `.`, `_`, or `-`, and not `-` alone, which is none (MF11).
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name != "-"
        && name.len() <= 15
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// The `config` requests that set `values` of the controller, or of
/// `axis`, each short enough to be taken (MF3): `driver` alone first, as
/// the driver's own settings follow it (MF11).
pub fn config_requests(axis: Option<u8>, values: &[(String, String)]) -> Vec<String> {
    let head = match axis {
        Some(axis) => format!("config {axis}"),
        None => "config".to_owned(),
    };
    let mut requests = Vec::new();
    if let Some((_, driver)) = values.iter().find(|(key, _)| key == "driver") {
        requests.push(format!("{head} driver={driver}"));
    }
    let mut line = head.clone();
    let mut words = 0;
    for (key, value) in values.iter().filter(|(key, _)| key != "driver") {
        let word = format!(" {key}={value}");
        // Room for the id, `#` and ten digits, within 120 characters, and
        // the axis among the 16 words.
        if words > 0 && (line.len() + word.len() > 100 || words >= 12) {
            requests.push(std::mem::replace(&mut line, head.clone()));
            words = 0;
        }
        line.push_str(&word);
        words += 1;
    }
    if words > 0 {
        requests.push(line);
    }
    requests
}

/// What the controller is doing (MF5).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Motion {
    #[default]
    Idle,
    Moving,
    Jogging,
    Stopping,
}

impl Motion {
    pub fn parse(state: &str) -> Option<Motion> {
        Some(match state {
            "idle" => Motion::Idle,
            "moving" => Motion::Moving,
            "jogging" => Motion::Jogging,
            "stopping" => Motion::Stopping,
            _ => return None,
        })
    }
}

/// A request with its id and words: `#7 move 1=3200 2=-1600`.
pub fn request(id: u32, command: &str, values: &BTreeMap<u8, i64>) -> String {
    let mut line = format!("#{id} {command}");
    for (axis, value) in values {
        let _ = write!(line, " {axis}={value}");
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str) -> Vec<String> {
        text.split(' ').map(str::to_owned).collect()
    }

    #[test]
    fn replies_carry_their_ids_and_fields() {
        assert_eq!(
            parse("ok #2 ms=1300\r"),
            Some(Line::Reply {
                id: Some(2),
                answer: Ok(words("ms=1300")),
            })
        );
        assert_eq!(
            parse("ok state=idle 1=0 2=5"),
            Some(Line::Reply {
                id: None,
                answer: Ok(words("state=idle 1=0 2=5")),
            })
        );
        assert_eq!(
            parse("err #7 range axis 1 target is past its min or max"),
            Some(Line::Reply {
                id: Some(7),
                answer: Err(Refusal {
                    code: "range".into(),
                    message: "axis 1 target is past its min or max".into(),
                }),
            })
        );
        assert_eq!(
            parse("err long"),
            Some(Line::Reply {
                id: None,
                answer: Err(Refusal {
                    code: "long".into(),
                    message: String::new(),
                }),
            })
        );
    }

    #[test]
    fn events_carry_the_id_of_what_started_them() {
        assert_eq!(
            parse("! idle #3 why=done 1=3200 2=-1600"),
            Some(Line::Event {
                name: "idle".into(),
                id: Some(3),
                words: words("why=done 1=3200 2=-1600"),
            })
        );
        let Some(Line::Event { name, id, words }) = parse("! limit 1=1000000") else {
            panic!("an event");
        };
        assert_eq!((name.as_str(), id), ("limit", None));
        assert_eq!(by_axis(&words), BTreeMap::from([(1, 1_000_000)]));
        assert_eq!(parse(""), None);
        assert_eq!(parse("\u{0}garbage"), None);
    }

    #[test]
    fn info_says_whether_it_is_brick_moco() {
        let info = Info::parse(&words(
            "brick-moco proto=1 fw=2026.11.0 board=teensy40 axes=8 rate=49800 line=120 name=-",
        ))
        .unwrap();
        assert_eq!(info.proto, 1);
        assert_eq!(info.firmware, "2026.11.0");
        assert_eq!(info.board, "teensy40");
        assert_eq!(info.axes, 8);
        assert_eq!(Info::parse(&words("something proto=1 axes=8")), None);
    }

    #[test]
    fn an_axis_config_is_read_by_its_keys() {
        let config = AxisConfig::parse(&words(
            "axis=1 driver=stepdir ready=1 step=2 dir=3 en=- steplow=0 reverse=0 enhigh=0 \
             speed=4000 accel=8000 min=-1000000000 max=1000000000 scale=17.7778 unit=deg name=pan",
        ))
        .unwrap();
        assert_eq!(config.axis, 1);
        assert!(config.ready);
        assert!(!config.limited());
        assert!((config.scale - 17.7778).abs() < 1e-9);
        assert_eq!(config.unit.as_deref(), Some("deg"));
        assert_eq!(config.name.as_deref(), Some("pan"));
    }

    #[test]
    fn settings_go_in_requests_short_enough_with_the_driver_first() {
        let values: Vec<(String, String)> = [
            ("speed", "6000"),
            ("accel", "12000"),
            ("min", "-1000000000"),
            ("max", "1000000000"),
            ("scale", "17.7778"),
            ("unit", "deg"),
            ("name", "pan"),
            ("driver", "stepdir"),
            ("step", "22"),
            ("dir", "23"),
            ("en", "-"),
            ("steplow", "0"),
            ("reverse", "1"),
            ("enhigh", "0"),
        ]
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
        let requests = config_requests(Some(2), &values);
        assert_eq!(requests[0], "config 2 driver=stepdir");
        assert!(requests.len() >= 3, "{requests:?}");
        for request in &requests {
            assert!(request.len() <= 100, "{request}");
            assert!(request.starts_with("config 2 "), "{request}");
        }
        let all = requests.join(" ");
        for (key, value) in &values {
            assert!(all.contains(&format!("{key}={value}")), "{key}");
        }
        assert_eq!(
            config_requests(None, &[("name".into(), "slider".into())]),
            ["config name=slider"]
        );
        assert!(config_requests(Some(1), &[]).is_empty());
        assert!(valid_name("slider-2.b_"));
        assert!(!valid_name("-"));
        assert!(!valid_name("two words"));
        assert!(!valid_name("abcdefghijklmnop"));
    }

    #[test]
    fn requests_name_axes_in_order() {
        let values = BTreeMap::from([(2, -1600), (1, 3200)]);
        assert_eq!(request(4, "move", &values), "#4 move 1=3200 2=-1600");
        assert_eq!(request(5, "status", &BTreeMap::new()), "#5 status");
    }
}
