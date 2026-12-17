//! A flying patrol car passes under Buddy's neon sign in the rain.
use super::{Buddy, CREAM, Canvas, Drawing, hash, scale, smoothstep};

const NIGHT: u32 = 0x120f27;
const PINK: u32 = 0xff426e;
const AQUA: u32 = 0x52f7ef;
const AMBER: u32 = 0xffae48;

pub(super) fn backdrop(p: &mut Drawing) {
    p.rect(0x284369, 0., 520., 960., 120., 0.);
    p.gradient(0., 522., [0x211444, 0x635393, 0x57c9c9]);
    p.glow(0xff5974, 482., 159., 272., 0.44);
    p.dot(0xff9c72, 482., 157., 119.);
    p.dot(0xffd79c, 482., 150., 113.);
    p.dot(0xffe8b2, 476., 143., 105.);
    for (x, y, w, h) in [
        (291., 118., 100., 9.),
        (268., 132., 98., 4.),
        (552., 83., 141., 7.),
        (582., 96., 120., 4.),
        (491., 202., 144., 10.),
        (475., 218., 88., 4.),
    ] {
        p.fade(0.6, |p| p.rect(0xc56a89, x, y, w, h, h / 2.));
    }
    // Four banks of buildings get cooler and less distinct in the mist.
    for (layer, (width, y, color, windows)) in [
        (28., 282., 0x735696, 0xe197a4),
        (44., 326., 0x534987, 0xdc83ab),
        (59., 388., 0x32386b, 0x79babc),
        (75., 453., 0x21234e, 0xe7a6a2),
    ]
    .into_iter()
    .enumerate()
    {
        for col in (-1)..=((960. / width) as i32) {
            let x = width * (f64::from(col) + layer as f64 * 0.22);
            let top = y - f64::from(hash(col + 101, layer as i32)) * 77. - (x - 457.).abs() * 0.23;
            let w = width - 5.;
            p.rect(color, x, top, w, 525. - top, 1.);
            p.rect(color, x + w * 0.2, top - 9., w * 0.54, 10., 0.);
            if col % 3 != 1 {
                p.line(color, 2., (x + w * 0.44, top), (x + w * 0.44, top - 38.));
                p.dot(PINK, x + w * 0.44, top - 39., 1.9);
            }
            for i in 0..(w / 9.) as i32 {
                for j in 0..((510. - top) / 12.) as i32 {
                    if hash(col * 31 + i, j + 32) < 0.29 {
                        p.rect(
                            windows,
                            x + 4. + f64::from(i) * 9.,
                            top + 8. + f64::from(j) * 12.,
                            4.,
                            5.,
                            0.7,
                        );
                    }
                }
            }
        }
    }
    p.glow(0x37dbe4, 480., 499., 300., 0.76);
    p.glow(0x82ffff, 480., 526., 140., 0.8);
}

pub(super) fn scenery(p: &mut Drawing) {
    // Slack cables across the street.
    p.stroke(
        0x231939,
        3.,
        "M75 42 Q399 459 848 98 M80 57 Q449 471 844 70",
    );
    p.stroke(
        0x231939,
        1.6,
        "M253 201 Q473 423 720 176 M513 290 Q565 310 655 229",
    );
    for (x, y) in [(380., 252.), (393., 253.), (590., 242.)] {
        p.rect(0x231939, x, y, 6., 13., 1.);
    }
    street(p);
    reflections(p);
}

fn street(p: &mut Drawing) {
    // Setbacks, ducts, rails and shop windows in the foreground.
    for (x, y, w) in [
        (0., 0., 162.),
        (120., 62., 81.),
        (190., 163., 63.),
        (229., 321., 68.),
        (298., 390., 44.),
        (720., 110., 80.),
        (651., 289., 91.),
        (605., 396., 63.),
        (792., 0., 168.),
    ] {
        p.rect(0x14142f, x, y, w, 523. - y, 2.);
        p.rect(0x23204a, x + 7., y, w * 0.45, 520. - y, 1.);
        p.rect(0x2e2754, x + 4., y, w - 4., 10., 0.);
        for i in 0..((515. - y) / 38.) as i32 {
            let top = y + f64::from(i) * 38. + 18.;
            p.rect(NIGHT, x, top, w, 24., 0.);
            for j in 0..(w / 14.) as i32 {
                let color = match (hash((x as i32) + j, i) * 9.) as u32 {
                    0 => AMBER,
                    1 => 0xe75a61,
                    2 => 0x3bb2bb,
                    _ => 0x322650,
                };
                p.rect(color, x + 4. + f64::from(j) * 14., top + 4., 9., 15., 1.);
            }
        }
        p.line(0x544171, 3., (x + w - 3., y + 4.), (x + w - 3., 519.));
    }
    p.path(
        NIGHT,
        "M0 240 L148 280 V525 H0Z M960 315 L797 354 V523 H960Z",
    );
    p.stroke(
        0x37234a,
        15.,
        "M21 0V189 Q21 206 40 206 H116 V516 M935 0 V447 \
         Q935 468 909 468 H858 V520",
    );
    p.stroke(
        0x5c3760,
        4.,
        "M28 0V189 Q28 200 40 200 H123 V513 M942 0 V447",
    );
    for (x, y) in [(12., 340.), (805., 392.)] {
        p.rect(0x72234d, x, y, 135., 112., 0.);
        for i in 0..6 {
            let a = x + 4. + f64::from(i) * 22.;
            p.rect(0xf56b56, a, y + 6., 17., 96., 2.);
            p.rect(0xffbf65, a, y + 6., 17., 48., 1.);
        }
        p.rect(NIGHT, x - 9., y + 76., 156., 4., 1.);
        p.rect(NIGHT, x - 9., y + 39., 156., 4., 1.);
        p.rect(NIGHT, x - 12., y + 109., 160., 67., 0.);
        p.glow(0xff5233, x + 65., y + 35., 104., 0.34);
        p.rect(0x40204d, x - 10., y - 36., 158., 37., 8.);
        p.rect(0xff5c54, x - 10., y - 8., 158., 7., 3.);
    }
    // A tiny late-night kiosk and a pair of paper lanterns.
    for i in 0..8 {
        p.rect(
            if i % 2 == 0 { 0xf35b54 } else { 0xffb065 },
            f64::from(i) * 20.,
            308.,
            20.,
            43.,
            9.,
        );
    }
    p.rect(NIGHT, 54., 393., 47., 119., 2.);
    p.rect(0xb74151, 60., 400., 35., 64., 2.);
    p.rect(AMBER, 66., 407., 23., 49., 1.);
    p.dot(AMBER, 91., 479., 3.);
    for (x, h) in [(825., 14.), (918., 26.)] {
        p.line(NIGHT, 4., (x, 381.), (x, 391. + h));
        p.rect(NIGHT, x - 9., 385. + h, 18., 57., 3.);
        p.oval(0xe8334a, x, 413. + h, 17., 24.);
        p.oval(0xff8153, x + 2., 413. + h, 11., 23.);
        for y in [401., 411., 421.] {
            p.rect(0xd22b4b, x - 13., y + h, 26., 2., 1.);
        }
        p.glow(PINK, x, 413. + h, 46., 0.67);
    }
    p.rect(NIGHT, 0., 513., 960., 13., 0.);
    for x in [39., 110., 191., 311., 645., 765., 875., 930.] {
        p.rect(0x0d0a23, x - 2., 463., 12., 57., 4.);
        p.rect(AMBER, x, 469., 8., 6., 0.);
    }
}

fn neon(p: &mut Drawing, c: u32, path: &str) {
    p.fade(0.16, |p| p.stroke(c, 20., path));
    p.stroke(c, 8., path);
    p.stroke(0xffefda, 2.6, path);
}

pub(super) fn stage(p: &mut Drawing) {
    // A vertical neon sign reading "neon".
    p.glow(PINK, 178., 190., 190., 0.45);
    p.rect(NIGHT, 119., 37., 101., 297., 12.);
    p.rect(0x461537, 128., 45., 84., 282., 8.);
    p.stroke(
        PINK,
        3.,
        "M138 43 H200 Q211 43 211 56 V315 Q211 327 200 327 H138 \
         Q127 327 127 315 V56 Q127 43 138 43Z",
    );
    neon(
        p,
        PINK,
        "M165 65 l10 7 M145 84 H193 Q175 108 142 118 M170 106 V134 \
         M181 108 l15 12 M143 170 H193 M191 151 V202 Q191 216 173 208 \
         M181 170 L144 205 M146 249 L162 261 M146 298 Q183 292 196 255",
    );
    p.glow(PINK, 177., 201., 138., 0.23);
    // Arrows pointing down to street level.
    p.rect(NIGHT, 239., 264., 57., 137., 8.);
    for i in 0..3 {
        p.at(267., 291. + f64::from(i) * 38., 0.8, |p| {
            neon(p, AQUA, "M-19 -9 L0 9 L19 -9");
        });
    }
    // Across the street, a projector throws a column of pink light
    // up the side of the building. Buddy supplies the performance.
    p.path(0x211538, "M712 0 H922 V315 H705Z");
    for x in [717., 751., 785., 819., 853., 887., 921.] {
        p.line(0x341e47, 2., (x, 0.), (x, 300.));
    }
    p.glow(0xe926b9, 804., 153., 217., 0.61);
    p.fade(0.19, |p| {
        p.path(0xff609f, "M768 306 L682 61 L920 61 L841 306Z");
    });
    p.fade(0.12, |p| {
        p.path(
            0xff92da,
            "M784 305 L753 53 L777 53 L797 305Z M813 305 L866 53 L893 53 \
             L827 305Z",
        );
    });
    p.rect(NIGHT, 735., 301., 142., 36., 6.);
    p.oval(0x60215e, 806., 302., 71., 10.);
    p.oval(0xff65cc, 806., 302., 56., 7.);
    p.oval(CREAM, 806., 301., 39., 3.);
    p.glow(0xff5dad, 806., 295., 66., 0.79);
    // A little noodle shop sign next door.
    p.at(61., 215., 0.60, |p| {
        p.glow(AQUA, 0., 0., 150., 0.48);
        p.dot(NIGHT, 0., 0., 101.);
        p.dot(0x143050, 0., 0., 92.);
        neon(
            p,
            AQUA,
            "M-59 4 H59 Q52 47 0 47 Q-52 47 -59 4Z M-18 55 H18 M16 2 \
             L57 -38 M27 2 L64 -24",
        );
        neon(
            p,
            0xff8070,
            "M-29 -13 C-14 -30 -44 -33 -28 -50 M-6 -17 \
             C10 -32 -20 -42 -4 -62 M15 -21 C32 -35 5 -43 20 -54",
        );
        p.stroke(
            AQUA,
            4.,
            "M-63 -57 A85 85 0 1 0 63 -57 M-49 -70 A85 85 0 0 1 49 -70",
        );
    });
    p.rect(NIGHT, 674., 311., 43., 109., 8.);
    p.rect(AQUA, 683., 319., 25., 92., 7.);
    for i in 0..3 {
        p.dot(CREAM, 695., 342. + f64::from(i) * 23., 6.);
    }
    for (x, y) in [(73., 125.), (319., 336.), (703., 229.), (912., 172.)] {
        p.glow(AMBER, x, y, 40., 0.63);
        p.spark(CREAM, x, y, 11.);
    }
}

fn hologram(p: &mut Drawing, time: f32) {
    let phase = f64::from(time) * 2.;
    let wink = (time + 0.13).rem_euclid(3.05) < 0.32;
    p.at(800., 117. + phase.sin() * 5., 0.86, |p| {
        p.rotate(-0.085 + 0.035 * phase.cos(), |p| {
            Buddy::Hologram { wink }.draw(p);
        });
    });
    p.fade(0.16, |p| {
        for i in 0..38 {
            let y = 23. + (f64::from(i) * 5. + phase * 10.).rem_euclid(190.);
            p.rect(0xffb6e8, 696., y, 211., 1.2, 0.);
        }
    });
    for (x, y, s, angle) in [(898., 54., 0.72, 0.24), (697., 107., 0.48, -0.3)] {
        let pulse = if wink {
            1.24
        } else {
            1. + 0.08 * (phase * 4.).sin()
        };
        p.at(x, y - 4. * phase.cos(), s * pulse, |p| {
            p.rotate(angle, |p| {
                p.glow(0xff49a8, 0., 0., 47., 0.75);
                neon(
                    p,
                    0xff4f94,
                    "M0 18 C-44 -8 -13 -30 0 -11 C13 -30 44 -8 0 18Z",
                );
            });
        });
    }
    // One continuous tube for the lowercase letters in the sign.
    p.at(804., 249., 0.99, |p| {
        p.rotate(-0.113, |p| {
            neon(
                p,
                0xf53d93,
                "M-87 8 L-73 -34 M-94 -19 C-94 -40 -46 -48 -49 -29 \
                 Q-50 -18 -72 -14 C-36 -21 -48 15 -89 13 Q-105 13 -98 4",
            );
            neon(
                p,
                0xf53d93,
                "M-42 -12 C-55 27 -34 11 -24 -10 Q-35 30 -9 -2 \
                 C-1 -23 14 -8 6 -10 C-14 -17 -23 38 5 3 C26 -33 18 -53 10 -20 \
                 C3 13 4 22 24 -3 C32 -23 47 -8 39 -10 C19 -17 10 38 38 3 \
                 C59 -33 51 -53 43 -20 C36 13 37 22 59 -9 C47 26 68 12 80 -9 \
                 C60 59 32 38 66 22 Q84 14 97 0",
            );
        });
    });
}

fn reflections(p: &mut Drawing) {
    p.gradient(521., 640., [0x284369, 0x191a3b, 0x100f29]);
    // Broken vertical reflections, widening toward the camera.
    for (x, c) in [
        (59., 0xff705a),
        (168., PINK),
        (270., AQUA),
        (487., 0x56dcfb),
        (696., AQUA),
        (799., 0xff48bb),
        (881., AMBER),
    ] {
        p.glow(c, x, 534., 98., 0.34);
        for i in 0..40 {
            let y = 522. + f64::from(hash(x as i32, i)) * 119.;
            let dx = (f64::from(hash(i + 56, x as i32)) - 0.5) * (55. + (y - 522.) * 0.67);
            let len = 5. + f64::from(hash(i + 10, 21)) * 54.;
            p.rect(c, x + dx - len / 2., y, len, 1. + f64::from(i % 3), 1.);
        }
    }
    p.fade(0.49, |p| p.rect(0x181434, 0., 530., 960., 110., 0.));
}

/// In profile like the shop signs. Most of the metal stays in shadow,
/// picking up a warm rim on the roof and the cool light of the road below.
fn flyer(p: &mut Drawing) {
    // Rear deck, aerial and the two lit roof domes.
    p.line(NIGHT, 3., (-90., -13.), (-99., -62.));
    p.dot(PINK, -99., -62., 3.);
    p.path(NIGHT, "M-123 2 L-130 -23 Q-131 -28 -125 -28 H-103 L-76 2Z");
    p.path(0x974568, "M-129 -23 L-130 -28 H-103 L-98 -23Z");
    p.rect(NIGHT, -49., -57., 50., 17., 5.);
    p.rect(PINK, -45., -54., 16., 9., 3.);
    p.rect(AQUA, -19., -54., 16., 9., 3.);
    // The light of the noodle bar in the glass.
    p.path(
        NIGHT,
        "M-111 -6 L-60 -43 Q-53 -49 -40 -49 H-3 Q13 -49 30 -40 L91 -6Z",
    );
    p.path(
        0x665187,
        "M-104 -7 L-56 -41 Q-50 -46 -38 -46 H1 Q12 -46 28 -37 L82 -7Z",
    );
    p.path(
        NIGHT,
        "M-91 -7 L-54 -37 Q-49 -41 -38 -41 H-1 Q16 -41 27 -34 L79 -6Z",
    );
    p.path(
        0xe56a58,
        "M-73 -10 L-47 -35 H-34 L-41 -10Z M-25 -35 H-3 Q13 -35 26 -29 \
         L63 -10 H-32Z",
    );
    p.path(0xffb463, "M-25 -35 H-3 Q13 -35 26 -29 L54 -15 H-30Z");
    p.path(
        CREAM,
        "M-2 -35 H8 L-12 -15 H-22Z M12 -34 L17 -33 L0 -15 H-6Z",
    );
    p.path(0x452449, "M4 -34 L13 -33 L27 -9 H20Z");
    // A continuous running light wraps around the underside.
    p.path(
        NIGHT,
        "M-141 -8 Q-139 -17 -120 -17 H-80 L-46 -11 H86 Q124 -11 144 7 \
         Q152 18 140 26 L114 36 H-93 L-138 19Z",
    );
    p.path(
        0x32335e,
        "M-134 -7 Q-134 -13 -119 -13 H-83 L-49 -6 H95 Q110 -6 129 3 H-134Z",
    );
    p.path(0x55406d, "M-129 -12 H-83 L-48 -5 H6 L-29 0 H-109Z");
    p.stroke(0xff7490, 3., "M-130 -12 H-86 L-49 -5");
    p.stroke(0x7ddce9, 3., "M75 -7 H98 Q119 -7 140 6");
    p.path(0x332c57, "M-103 17 H127 L108 30 H-82Z");
    p.path(0x357695, "M-93 25 H113 L102 31 H-80Z");
    p.rect(AQUA, -45., 28., 103., 4., 2.);
    for x in [-84., 85.] {
        p.rect(NIGHT, x - 27., 22., 54., 20., 7.);
        p.rect(0x20628b, x - 21., 30., 42., 8., 4.);
        p.rect(AQUA, x - 16., 34., 32., 5., 2.);
    }
    // Tail light and the low hood over the headlamp.
    p.rect(PINK, -142., -4., 42., 14., 5.);
    p.rect(0xffdfd6, -141., 0., 29., 5., 2.);
    p.rect(0x654269, -100., 0., 39., 5., 2.);
    p.rect(0x3f3765, -46., 2., 102., 16., 5.);
    p.rect(NIGHT, -34., 6., 77., 5., 2.);
    p.rect(AMBER, 56., 3., 27., 6., 3.);
    p.rect(AQUA, 94., 6., 53., 13., 5.);
    p.rect(CREAM, 111., 7., 36., 10., 4.);
}

fn position(time: f32) -> (f32, f32) {
    // Leave room for the tail lights to clear the right edge before the
    // next headlight beam reaches in from the left.
    let x = (time * 0.18 + 0.95).rem_euclid(1.65) - 0.45;
    let v = 0.615 + 0.034 * (time * 1.4).sin();
    (x, v)
}

pub(super) fn animate(p: &mut Drawing, time: f32) {
    let (x, v) = position(time);
    hologram(p, time);
    p.at(f64::from(x) * 960., f64::from(v) * 640., 0.87, flyer);
}

pub(super) fn lights(canvas: &mut Canvas, time: f32) {
    let (x, v) = position(time);
    car_lights(canvas, time, x, v);
    draw_rain(canvas, time);
}

fn car_lights(canvas: &mut Canvas, time: f32, x: f32, v: f32) {
    let width = 0.395;
    let span = width * canvas.height as f32 / canvas.width as f32;
    let headlight = (x + 0.46 * span, v + 0.041 * width);
    let tail = (x - 0.45 * span, v + 0.008 * width);
    // The beam widens and falls away in the mist.
    canvas.sprite(headlight, width, (0.95, 0.2), |x, y| {
        if x < 0.0 {
            return None;
        }
        let cone = (y - 0.036 * x).abs() / (0.016 + 0.17 * x);
        let strength = smoothstep(1.0, 0.1, cone) * (1.0 - x / 0.95).powi(2);
        (strength > 0.0).then(|| scale([0.34, 0.55, 0.7], strength))
    });
    canvas.lamp(headlight, 0.075, [1.0, 1.6, 2.0]);
    canvas.lamp(tail, 0.08, [1.4, 0.008, 0.005]);

    // The alternating roof lights and the wash under the fans.
    let flash = 0.5 + 0.5 * (time * 7.).sin();
    canvas.lamp(
        (x - 0.13 * span, v - 0.17 * width),
        0.066,
        [flash, 0., 0.04],
    );
    canvas.lamp(
        (x - 0.04 * span, v - 0.17 * width),
        0.065,
        [0., 0.2, 1. - flash],
    );
    for dx in [-0.29, 0.29] {
        canvas.lamp((x + span * dx, v + width * 0.13), 0.062, [0.0, 0.43, 0.57]);
    }
    // Broken reflections of the lights on the wet road.
    let street_x = x / span;
    canvas.sprite((x, 0.92), width, (0.65, 0.20), |x, y| {
        let row = (y * 214.0).floor() as i32;
        let ripple = hash(row, 17);
        let wave = hash(((street_x + x) * 27.0 + ripple).floor() as i32, row);
        let dx = x + 0.11 * (ripple - 0.5) + 0.024 * (wave - 0.5);
        let color = if dx < -0.36 {
            scale(
                [0.95, 0.01, 0.002],
                smoothstep(0.09, 0.0, (dx + 0.45).abs()),
            )
        } else if dx > 0.36 {
            scale([0.56, 0.8, 0.95], smoothstep(0.09, 0.0, (dx - 0.45).abs()))
        } else {
            scale([0.0, 0.21, 0.34], smoothstep(0.36, 0.0, dx.abs()))
        };
        let wet = smoothstep(0.20, 0.0, y.abs()) * ripple * wave.powi(2);
        Some(scale(color, wet))
    });
}

/// Nearby streaks fall past the car. Keep the same drops at every
/// resolution so a capture and its smaller preview agree.
fn draw_rain(canvas: &mut Canvas, time: f32) {
    let (w, h) = (canvas.width as f32, canvas.height as f32);
    for drop in 0..620 {
        let near = hash(drop, 21);
        let length = 0.012 + 0.032 * near;
        let speed = 0.7 + 0.85 * near;
        let top = (hash(drop, 22) + time * speed).fract() * (1.0 + length) - length;
        let left = hash(drop, 23) * (w + 0.08 * h);
        for step in 0..(length * h) as i32 {
            let y = top * h + step as f32;
            let x = left - 0.08 * y;
            let t = step as f32 / (length * h);
            let light = scale([0.055, 0.089, 0.105], near * 4.0 * t * (1.0 - t));
            // Spread each streak over neighboring pixels to avoid steps
            // in the slant and keep it visible on the full size sensor.
            let radius = (h / 850.0).max(1.0);
            for column in (x - radius).ceil() as i32..=(x + radius).floor() as i32 {
                let weight = 1.0 - (x - column as f32).abs() / radius;
                canvas.add_light(column, y as i32, scale(light, weight));
            }
        }
    }
}
