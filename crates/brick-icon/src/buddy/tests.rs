use super::acts::*;
use super::*;
use crate as icon;

const ALL: [(&str, &Routine); 18] = [
    ("blink", &BLINK),
    ("wink", &WINK),
    ("nod", &NOD),
    ("shake no", &SHAKE_NO),
    ("look around", &LOOK_AROUND),
    ("giggle", &GIGGLE),
    ("smitten", &SMITTEN),
    ("double take", &DOUBLE_TAKE),
    ("nod off", &NOD_OFF),
    ("dizzy", &DIZZY),
    ("topple", &TOPPLE),
    ("tap a foot", &TAP_A_FOOT),
    ("balloon ride", &BALLOON_RIDE),
    ("catch lunch", &CATCH_LUNCH),
    ("peekaboo", &PEEKABOO),
    ("switch on", &SWITCH_ON),
    ("clap the slate", &CLAP_THE_SLATE),
    ("film leader", &FILM_LEADER),
];
const ONE: Colors = Colors {
    details: [255; 3],
    front: [255; 3],
    behind: None,
};
const TWO: Colors = Colors {
    details: [255; 3],
    front: [100, 0, 0],
    behind: Some([0; 3]),
};

#[test]
fn every_act_starts_and_ends_as_the_logo() {
    for (name, act) in ALL {
        let (first, last) = (act.keys[0], act.keys[act.keys.len() - 1]);
        assert_eq!((first.0, first.2), (0.0, REST), "{name}");
        assert_eq!(last.2, REST, "{name}");
        assert!(act.keys.is_sorted_by(|a, b| a.0 < b.0), "{name}");
        // Whatever the rate, the last drawing is the logo, with nothing
        // left swinging and no prop left behind.
        let mut ends = [8.0, 12.0, 15.0, 24.0, 30.0]
            .map(|rate| (act.seconds() * rate - 1e-9).ceil() / rate)
            .to_vec();
        // Many rates end at the same moment, which is drawn once.
        ends.sort_by(f64::total_cmp);
        ends.dedup();
        for at in &ends {
            assert_eq!(act.pose((at * KEY_RATE) as f32), REST, "{name} at {at} s");
        }
        for colors in [ONE, TWO] {
            let first = draw(act, 0.0, 0.5, colors).pixels;
            for at in &ends {
                let last = draw(act, *at, 0.5, colors).pixels;
                assert!(first == last, "{name} at {at} s");
            }
        }
    }
}

/// How `pixels`, as wide as `drawing` less its room, differ at most from it.
fn difference(drawing: &Drawing, width: usize, channel: usize, pixels: &[u8]) -> u8 {
    let [left, top] = drawing.inset;
    pixels
        .iter()
        .enumerate()
        .map(|(n, value)| {
            let at = (top + n / width) * drawing.size[0] + left + n % width;
            drawing.pixels[at][channel].abs_diff(*value)
        })
        .max()
        .unwrap()
}

#[test]
fn at_rest_it_is_the_logo() {
    for scale in [0.4, 0.87, 2.0] {
        let (width, _, logo) = icon::buddy_coverage(scale, true);
        let drawing = draw(&BLINK, 0.0, scale, ONE);
        let off = difference(&drawing, width, 3, &logo);
        assert!(off <= 3, "off by {off} at {scale}");

        let (width, _, [details, front]) = icon::buddy_parts_coverage(scale);
        let drawing = draw(&BLINK, 0.0, scale, TWO);
        // Red has the details over black and the box, blue only the details
        // the box does not cover.
        let blue: Vec<u8> = details
            .iter()
            .zip(&front)
            .map(|(d, f)| icon::byte(f32::from(*d) / 255.0 * (1.0 - f32::from(*f) / 255.0)))
            .collect();
        let off = difference(&drawing, width, 2, &blue);
        assert!(off <= 3, "off by {off} at {scale} in two colors");
    }
}

#[test]
fn every_act_keeps_to_its_room() {
    for (name, act) in ALL {
        let mut moved = false;
        for n in 0..=(act.seconds() * 24.0) as usize {
            let drawing = draw(act, n as f64 / 24.0, 0.3, ONE);
            let [width, height] = drawing.size;
            for (at, pixel) in drawing.pixels.iter().enumerate() {
                let (x, y) = (at % width, at / width);
                let edge = x == 0 || y == 0 || x + 1 == width || y + 1 == height;
                assert!(!edge || pixel[3] == 0, "{name} at {n}/24 s: {x}, {y}");
            }
            moved |= act.pose(n as f32 / 2.0) != REST;
        }
        assert!(moved, "{name}");
    }
}
