//! The units offered for a motor's positions, what each converts to, and
//! the distances that suit moving a motor by hand in each (MC10, MC11).

use brick_moco::protocol::AxisConfig;

/// What a unit measures. Only units measuring the same thing convert.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Measures {
    Length,
    Angle,
}

/// A unit offered for a motor.
pub(super) struct Preset {
    /// Its name on the controller, up to 7 plain characters (MF11).
    pub name: &'static str,
    measures: Measures,
    /// Its size, in millimeters or degrees.
    size: f64,
    /// The distances a jog offers.
    jogs: [f64; 4],
    /// The distance picked until another is.
    usual: f64,
    /// The decimals its positions show, as many as the shortest distance.
    decimals: usize,
}

pub(super) const PRESETS: [Preset; 5] = [
    Preset {
        name: "mm",
        measures: Measures::Length,
        size: 1.0,
        jogs: [0.1, 1.0, 10.0, 50.0],
        usual: 1.0,
        decimals: 1,
    },
    Preset {
        name: "cm",
        measures: Measures::Length,
        size: 10.0,
        jogs: [0.01, 0.1, 1.0, 5.0],
        usual: 0.1,
        decimals: 2,
    },
    Preset {
        name: "in",
        measures: Measures::Length,
        size: 25.4,
        jogs: [0.01, 0.1, 1.0, 5.0],
        usual: 0.1,
        decimals: 2,
    },
    Preset {
        name: "deg",
        measures: Measures::Angle,
        size: 1.0,
        jogs: [0.1, 1.0, 10.0, 50.0],
        usual: 1.0,
        decimals: 1,
    },
    Preset {
        name: "rev",
        measures: Measures::Angle,
        size: 360.0,
        jogs: [0.01, 0.1, 0.5, 1.0],
        usual: 0.01,
        decimals: 2,
    },
];

/// The most a motor of an unknown unit is moved by a click, in seconds at
/// its top speed.
const LONGEST: f64 = 10.0;

fn preset(name: &str) -> Option<&'static Preset> {
    PRESETS.iter().find(|preset| preset.name == name)
}

impl Preset {
    /// The unit's name in full.
    pub(super) fn title(&self) -> String {
        match self.name {
            "mm" => t!("moco-unit-mm"),
            "cm" => t!("moco-unit-cm"),
            "in" => t!("moco-unit-in"),
            "deg" => t!("moco-unit-deg"),
            _ => t!("moco-unit-rev"),
        }
    }
}

/// `scale` steps per `from` as steps per `to`, as the controller writes it,
/// or none when one does not convert to the other or the controller could
/// not hold it (MF11).
pub(super) fn convert(scale: &str, from: &str, to: &str) -> Option<String> {
    let (from, to) = (preset(from)?, preset(to)?);
    let scale: f64 = scale.trim().parse().ok()?;
    if from.measures != to.measures {
        return None;
    }
    let ratio = to.size / from.size;
    let exact = scale * ratio;
    // The controller rounds to four places, which a larger unit multiplies:
    // 17.7778 steps a degree is 6400 a turn, not 6400.008.
    let whole = exact.round();
    let exact = if (exact - whole).abs() <= 0.000_05 * ratio + 1e-9 {
        whole
    } else {
        exact
    };
    (0.0001..=1_000_000.0).contains(&exact).then(|| {
        let text = format!("{exact:.4}");
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    })
}

/// The power of ten of the longest distance offered in an unknown unit. How
/// large the unit is is not known, but how far the motor goes in it is.
fn longest_power(config: &AxisConfig) -> i32 {
    let travel = config.max.saturating_sub(config.min) as f64;
    let longest = travel.min(config.top_speed() as f64 * LONGEST) / config.scale;
    // Within what an i32 holds when it does not go anywhere.
    longest.log10().floor().clamp(-12.0, 12.0) as i32
}

/// How many decimals show the shortest distance that suits `unit`, but in an
/// unknown one no more than its steps need (MC10).
pub(super) fn decimals(config: &AxisConfig, unit: &str) -> usize {
    preset(unit).map_or_else(
        || {
            let step = config.scale.log10().ceil() as i32;
            (3 - longest_power(config)).min(step).clamp(0, 4) as usize
        },
        |preset| preset.decimals,
    )
}

/// The distances to offer for moving a motor in its unit, shortest first,
/// and which is picked until another is. Those that come to no more than
/// the single step offered beside them, or that are longer than the motor's
/// travel, are left out, so there may be none (MC10).
pub(super) fn jogs(config: &AxisConfig, unit: &str) -> (Vec<f64>, f64) {
    let travel = config.max.saturating_sub(config.min) as f64;
    let (all, usual) = match preset(unit) {
        Some(preset) => (preset.jogs.to_vec(), preset.usual),
        None => {
            let top = longest_power(config);
            // From text, as a power of ten is not always exact.
            let ten = |power: i32| format!("1e{power}").parse().unwrap_or(1.0);
            ((top - 3..=top).map(ten).collect(), ten(top - 2))
        }
    };
    let fits = |jog: &f64| {
        let steps = (jog * config.scale).round();
        steps > 1.0 && steps <= travel
    };
    (all.into_iter().filter(fits).collect(), usual)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(words: &str) -> AxisConfig {
        let words: Vec<String> = words.split(' ').map(str::to_owned).collect();
        AxisConfig::parse(&words).unwrap()
    }

    #[test]
    fn every_unit_offered_is_one_a_controller_takes() {
        for preset in &PRESETS {
            assert!(preset.name.len() <= 7);
            assert!(brick_moco::protocol::valid_name(preset.name));
            assert!(preset.jogs.contains(&preset.usual));
            assert!(preset.jogs.is_sorted());
        }
    }

    #[test]
    fn a_scale_converts_between_units_of_the_same_kind() {
        assert_eq!(convert("80", "mm", "in").as_deref(), Some("2032"));
        assert_eq!(convert("2032", "in", "mm").as_deref(), Some("80"));
        assert_eq!(convert("80", "mm", "cm").as_deref(), Some("800"));
        assert_eq!(convert("17.7778", "deg", "rev").as_deref(), Some("6400"));
        assert_eq!(convert("6400", "rev", "deg").as_deref(), Some("17.7778"));
        assert_eq!(convert("40.5", "cm", "mm").as_deref(), Some("4.05"));
        for (scale, from, to) in [
            ("80", "mm", "deg"),
            ("80", "mm", "ft"),
            ("80", "-", "mm"),
            ("", "mm", "in"),
            ("900000", "mm", "in"),
        ] {
            assert_eq!(convert(scale, from, to), None, "{scale} {from} {to}");
        }
    }

    #[test]
    fn jogs_suit_the_unit_its_scale_and_the_travel() {
        let of = |words: &str, unit| jogs(&config(words), unit).0;
        assert_eq!(of("axis=1 ready=1 scale=80", "mm"), [0.1, 1.0, 10.0, 50.0]);
        // 30 mm of travel, and 0.1 mm is the single step already offered.
        assert_eq!(
            of("axis=1 ready=1 scale=10 min=0 max=300", "mm"),
            [1.0, 10.0]
        );
        assert_eq!(
            of("axis=1 ready=1 scale=6400", "rev"),
            [0.01, 0.1, 0.5, 1.0]
        );
        // A unit Brick does not know: up to 2 m of travel, in meters.
        assert_eq!(
            of(
                "axis=1 ready=1 scale=80000 speed=20000 min=0 max=160000",
                "m"
            ),
            [0.001, 0.01, 0.1, 1.0]
        );
        // Its scale not set yet, so all it has is a step.
        assert!(of("axis=1 ready=1 scale=1 min=0 max=1", "mm").is_empty());
    }
}
