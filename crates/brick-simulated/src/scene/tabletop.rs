//! A little clockwork theater. Buddy hops on the beat and the ball
//! echoes the hop a moment later.
use super::{BRICK, Buddy, CREAM, Drawing, INK};
use std::f64::consts::{PI, TAU};

const GOLD: u32 = 0xffc253;
const RED: u32 = 0xdc4936;
const PINE: u32 = 0x164658;

pub(super) fn backdrop(p: &mut Drawing) {
    p.rect(0xb95455, 0., 405., 960., 235., 0.);
    p.gradient(0., 410., [0x333457, 0xd77277, 0xffc065]);
    p.fade(0.12, |p| {
        for i in 0..16 {
            let a = f64::from(i) * PI / 16.;
            let ray = |a: f64| (480. + 800. * a.cos(), 410. - 800. * a.sin());
            p.polygon(0xffdd86, &[(480., 410.), ray(a), ray(a + 0.091)]);
        }
    });
    p.glow(0xffdb67, 480., 411., 195., 0.8);
    p.dot(0xffed98, 480., 410., 80.);
    p.path(
        0xee8863,
        "M0 399 Q137 228 289 359 T489 392 Q594 350 632 356 \
         Q731 280 960 338 V415 H0Z",
    );
    p.path(
        0xb95455,
        "M0 397 Q110 350 252 366 T458 410 Q510 390 581 391 \
         Q699 332 960 355 V415 H0Z",
    );
    for (x, y, s) in [
        (49., 402., 0.66),
        (318., 404., 0.46),
        (356., 411., 0.7),
        (598., 407., 0.36),
        (631., 410., 0.58),
        (903., 411., 0.89),
    ] {
        p.at(x, y, s, |p| tower(p, 0xb25050, 0x953851, 0xfc9963));
    }
    // Clouds painted on the flats and the smaller cutouts on the fly lines.
    for (x, y, s) in [
        (-25., 132., 1.07),
        (296., 76., 0.65),
        (646., 286., 0.7),
        (978., 120., 0.73),
        (385., 320., 0.43),
        (563., 343., 0.31),
    ] {
        p.at(x, y, s, cloud);
    }
}

pub(super) fn scenery(p: &mut Drawing) {
    for (x, y, size) in [
        (142., 56., 12.),
        (299., 142., 9.),
        (381., 47., 12.),
        (616., 133., 12.),
        (900., 162., 13.),
    ] {
        p.line(0xe2a285, 1.6, (x, 0.), (x, y));
        p.spark(GOLD, x, y, size * 1.4);
    }
    for (x, y, r) in [
        (45., 176., 5.),
        (219., 48., 6.),
        (342., 208., 9.),
        (378., 250., 4.),
        (590., 64., 5.),
        (570., 258., 7.),
        (695., 116., 6.),
        (858., 55., 9.),
        (34., 239., 8.),
    ] {
        p.spark(CREAM, x, y, r);
    }
    board(p);
}

pub(super) fn stage(p: &mut Drawing) {
    // The foreground flats cast long shadows out from the footlights.
    p.fade(0.38, |p| {
        p.path(
            0x471f46,
            "M76 452 H281 L181 515 H0 V486Z M550 471 H670 L926 454 \
             L960 500 V523 H715Z",
        );
    });
    p.at(480., 169., 1., target);
    p.at(852., 454., 1.45, |p| {
        tower_tiers(p, 0x277677, PINE, 0xffbc60);
    });
    stairs(p);
    pedestal(p);
}

fn cloud(p: &mut Drawing) {
    p.path(
        0xf5a47e,
        "M-90 0 Q-90 -26 -58 -25 Q-44 -61 -6 -46 Q27 -90 63 -37 \
         Q103 -40 103 0Z",
    );
    p.path(
        CREAM,
        "M-90 -6 Q-90 -30 -55 -31 Q-44 -66 -8 -50 C15 -90 54 -72 64 -40 \
         Q103 -44 103 -6Z",
    );
    p.rect(CREAM, 57., 5., 71., 5., 2.5);
    p.rect(CREAM, 135., 5., 13., 5., 2.5);
}

fn tower(p: &mut Drawing, front: u32, shade: u32, trim: u32) {
    p.line(trim, 4., (0., -141.), (0., -205.));
    p.dot(trim, 0., -206., 4.);
    p.rect(front, -19., -160., 38., 36., 1.);
    p.rect(shade, 9., -160., 10., 36., 0.);
    p.path(trim, "M-19 -156 L0 -140 L19 -156 V-148 L0 -132 L-19 -148Z");
    p.rect(trim, -21., -160., 42., 4., 2.);
    tower_tiers(p, front, shade, trim);
}

fn tower_tiers(p: &mut Drawing, front: u32, shade: u32, trim: u32) {
    for (y, w) in [(-124., 34.), (-85., 51.)] {
        p.rect(front, -w, y, w * 2., -y, 1.);
        p.rect(shade, w * 0.46, y, w * 0.54, -y, 0.);
        for i in 0..4 {
            let x = -w + f64::from(i + 1) * w * 0.29;
            p.line(shade, 2.7, (x, y + 5.), (x, 0.));
        }
        p.rect(trim, -w - 2., y, 2. * w + 4., 4., 2.);
    }
}

fn board(p: &mut Drawing) {
    p.gradient(407., 640., [0xffbb70, 0xffda9a, 0xf8bd83]);
    // Project equally spaced ranks of tiles onto the tilted stage.
    for row in 0..12 {
        let edge = |n| 367. + 560. / (2. + f64::from(n));
        let bottom = edge(row);
        let top = edge(row + 1);
        let x = |i: f64, y: f64| 480. + (i - 0.5) * (y - 377.) * 0.74;
        let color = [
            0x33223a, 0x39243f, 0x452742, 0x592f4b, 0x73364c, 0x8a3c4e, 0xa3494c, 0xb75b4d,
            0xc96c51, 0xd77a56, 0xe58c58, 0xf6a05f,
        ][row as usize];
        for i in (-24..25).filter(|i| (i + row) % 2 == 0) {
            let a = f64::from(i);
            p.polygon(
                color,
                &[
                    (x(a, top), top),
                    (x(a + 1., top), top),
                    (x(a + 1., bottom), bottom),
                    (x(a, bottom), bottom),
                ],
            );
        }
    }
    p.glow(0xffcf65, 480., 407., 130., 0.47);
}

/// A hanging sun with a Siemens star as its face, for judging focus.
fn target(p: &mut Drawing) {
    p.line(GOLD, 2., (0., -170.), (0., -82.));
    p.dot(GOLD, 0., -81., 10.);
    p.dot(INK, 0., -81., 5.);
    for i in 0..16 {
        p.rotate(f64::from(i) * TAU / 16., |p| {
            p.path(0xf99641, "M-10 -67 L0 -100 L10 -67Z");
            p.path(GOLD, "M-10 -67 L0 -100 V-67Z");
            p.dot(0xffdc7c, 16., -81., 3.2);
        });
    }
    p.dot(INK, 0., 0., 75.);
    p.dot(GOLD, 0., 0., 71.);
    p.dot(INK, 0., 0., 62.);
    p.dot(CREAM, 0., 0., 57.);
    for i in 0..24 {
        let edge = |j: f64| {
            let a = j * TAU / 48.;
            (58. * a.cos(), 58. * a.sin())
        };
        p.polygon(
            INK,
            &[
                (0., 0.),
                edge(f64::from(i) * 2.),
                edge(f64::from(i) * 2. + 1.),
            ],
        );
    }
    p.dot(INK, 0., 0., 5.);
    p.dot(GOLD, 0., 0., 2.);
}

/// An Art Deco portal with a second, midnight sky beyond the sunset.
fn doorway(p: &mut Drawing) {
    // All three arches spring from the same line and end on the landing.
    p.path(INK, "M689 211 V125 A61 61 0 0 1 811 125 V211Z");
    p.path(0x258587, "M693 211 V125 A57 57 0 0 1 807 125 V211Z");
    p.path(PINE, "M698 211 V125 A52 52 0 0 1 802 125 V211Z");
    p.stroke(GOLD, 3., "M699 211 V125 A51 51 0 0 1 801 125 V211");
    p.path(0x171630, "M703 211 V125 A47 47 0 0 1 797 125 V211Z");
    p.glow(0x6364ba, 751., 173., 72., 0.56);
    p.glow(0xffbd59, 746., 129., 42., 0.25);
    p.path(
        0xffda73,
        "M749 109 A22 22 0 1 0 768 140 A21 21 0 0 1 749 109Z",
    );
    for (x, y, r) in [
        (719., 130., 3.),
        (744., 96., 2.5),
        (772., 111., 5.),
        (782., 137., 2.5),
        (730., 159., 5.),
        (759., 170., 3.),
        (771., 156., 1.8),
    ] {
        p.spark(CREAM, x, y, r);
    }
    // Distant blue hills, with a sliver of reflected moonlight.
    p.path(
        0x535590,
        "M703 163 Q721 161 751 188 Q770 164 797 163 V211 H703Z",
    );
    p.path(
        0x252352,
        "M703 176 Q731 173 753 191 Q782 179 797 183 V211 H703Z",
    );
    p.path(0x317892, "M703 189 H797 V211 H703Z");
    p.stroke(0xffd384, 2., "M742 191 H753 M736 195 H758 M743 199 H751");
    p.path(
        INK,
        "M703 191 Q726 194 736 203 L765 207 L797 186 V211 H703Z",
    );
    // Keystone and brass foot.
    p.path(0x9e5030, "M740 62 H760 L756 83 H744Z");
    p.path(GOLD, "M740 62 H760 L755 79 H745Z");
    p.line(CREAM, 3., (742., 63.), (758., 63.));
    p.rect(INK, 689., 197., 15., 14., 1.);
    p.rect(GOLD, 689., 197., 15., 4., 1.);
    p.rect(GOLD, 689., 207., 15., 4., 1.);
}

fn door(p: &mut Drawing) {
    // The hinge is at the right jamb. The free edge swings toward us,
    // carrying the arch and the inset panel along with it.
    p.path(
        INK,
        "M797 211 V125 C797 99 813 84 832 91 C852 98 868 126 868 152 V239Z",
    );
    p.path(
        BRICK,
        "M799 210 V125 C799 100 814 86 832 93 C850 100 865 126 865 151 \
         V235Z",
    );
    p.path(
        RED,
        "M799 210 V125 C799 101 813 88 830 94 C847 101 860 125 860 150 \
         V233Z",
    );
    p.stroke(
        0xff8b51,
        3.,
        "M802 204 V125 C802 102 814 91 830 97 Q855 109 858 147",
    );
    p.path(
        BRICK,
        "M807 201 V129 C807 109 817 100 830 105 \
         C843 110 853 128 853 147 V219Z",
    );
    p.path(
        0xf65a38,
        "M810 199 V131 C810 115 819 106 830 110 \
         C841 114 850 131 850 146 V214Z",
    );
    p.stroke(0xff9050, 2., "M810 199 L850 214 V147");
    // A brass star echoes the ones hanging over the stage.
    p.path(BRICK, "M829 124 L840 143 L829 155 L818 135Z");
    p.path(
        GOLD,
        "M829 127 Q831 138 839 142 Q831 141 829 152 Q827 140 819 135 \
         Q827 136 829 127Z",
    );
    for y in [137., 191.] {
        p.rect(INK, 794., y, 9., 15., 2.);
        p.rect(GOLD, 795., y + 1., 6., 12., 2.);
        p.rect(CREAM, 796., y + 1., 2., 11., 1.);
    }
    p.oval(BRICK, 846., 182., 9., 12.);
    p.oval(INK, 844., 178., 8., 10.);
    p.dot(0xca6228, 840., 177., 8.);
    p.dot(GOLD, 839., 175., 7.);
    p.dot(CREAM, 837., 172., 2.5);
}

fn stairs(p: &mut Drawing) {
    doorway(p);
    // A tread's front edge is the top of a riser. Each riser ends
    // exactly where the next tread begins.
    const RUN: f64 = 14.;
    const DEPTH: f64 = 10.;
    const RISE: f64 = 16.;
    const WIDTH: f64 = 120.;
    // Connect the risers with a cut-paper stringer.
    p.path(PINE, "M810 211 V243 L684 461 L670 471 V439Z");
    for i in 0..10 {
        let x = 690. - f64::from(i) * RUN;
        let y = 211. + f64::from(i) * (DEPTH + RISE);
        let front = x - RUN;
        let edge = y + DEPTH;
        let right = front + WIDTH;
        p.polygon(
            PINE,
            &[
                (right, edge),
                (right + RUN, y),
                (right + RUN, y + RISE),
                (right, edge + RISE),
            ],
        );
        p.polygon(
            CREAM,
            &[(x, y), (x + WIDTH, y), (right, edge), (front, edge)],
        );
        p.rect(0xdb7146, front, edge, WIDTH, RISE, 0.);
        p.rect(0xffbe58, front, edge, WIDTH, 5., 0.);
        p.rect(0xff9960, front, edge + 6., WIDTH, 7., 0.);
    }
    p.path(0xffce73, "M703 211 H796 L782 221 H689Z");
    door(p);
    p.at(920., 343., 0.63, cloud);
}

fn pedestal(p: &mut Drawing) {
    p.rect(BRICK, 74., 269., 214., 193., 4.);
    p.rect(RED, 74., 269., 178., 193., 4.);
    for i in 0..12 {
        p.rect(BRICK, 82. + f64::from(i) * 14., 296., 6., 151., 3.);
    }
    p.rect(0x67263c, 62., 263., 239., 27., 6.);
    p.rect(GOLD, 62., 263., 239., 13., 6.);
    p.rect(0x67263c, 62., 447., 239., 24., 5.);
    p.rect(GOLD, 62., 447., 239., 6., 3.);
    // The soft clock runs down the fluted front of the plinth.
    p.at(202., 339., 1., |p| {
        let rim = "M-77 -14 C-77 -100 81 -94 81 -9 C81 22 60 32 60 66 \
                   C60 117 22 113 16 65 C10 27 -77 72 -77 -14Z";
        p.stroke(0x652238, 16., rim);
        p.stroke(GOLD, 10., rim);
        p.path(CREAM, rim);
        for i in 0..12 {
            let a = f64::from(i) * TAU / 12.;
            let point = |r: f64| {
                (
                    r * a.sin(),
                    -11. - r * 0.85 * a.cos() + if i == 5 { r * 0.68 } else { 0. },
                )
            };
            p.line(
                INK,
                if i % 3 == 0 { 5. } else { 3. },
                point(53.),
                point(62.),
            );
        }
        p.stroke(INK, 7., "M-28 -33 L0 -12 L34 -39");
        p.dot(RED, 0., -12., 7.);
    });
}

pub(super) fn animate(p: &mut Drawing, time: f32) {
    // Shoot on twos at 24 fps. One crossing takes 47 poses, so Buddy
    // never drifts out of time with the ball, even on long takes.
    const PASS: i32 = 47;
    let frame = (time * 12.).floor() as i32;
    let passes = f64::from(frame.rem_euclid(2 * PASS)) / f64::from(PASS);
    let travel = (passes * PI).sin();
    let x = 480. + 307. * travel;

    // One tick per second.
    p.at(202., 327., 1., |p| {
        p.rotate(f64::from(frame / 12) * TAU / 60., |p| {
            p.line(RED, 2.6, (0., 10.), (0., -40.));
        });
    });
    // Buddy does a little double take as the ball passes.
    let beat = (frame + 2).rem_euclid(PASS);
    let jump = |at: i32, duration: i32| {
        let phase = f64::from(beat - at) / f64::from(duration);
        (4. * phase * (1. - phase)).max(0.)
    };
    let lift = 38. * jump(0, 7) + 10. * jump(7, 3);
    p.at(182., 200. - lift, 0.68, |p| {
        p.rotate(-0.004 * lift, |p| {
            if lift > 8. { Buddy::Jump } else { Buddy::Happy }.draw(p);
        });
    });
    if lift > 16. {
        p.stroke(CREAM, 5., "M96 184 l-15 -6 M102 170 l-9 -13 M95 198 l-14 3");
    }
    // A little hop on each pass, as on Brick's title card.
    let phase = (passes + 0.16).fract();
    let hop = (1. - ((phase - 0.28) / 0.13).powi(2)).max(0.);
    let y = 528. - 55. * hop;
    p.fade(0.55 - 0.32 * hop as f32, |p| {
        p.oval(
            0x120d26,
            x + travel * 22.,
            582.,
            74. - 25. * hop,
            13. - 6. * hop,
        );
    });
    p.at(x, y, 1., |p| {
        p.dot(INK, 0., 0., 54.);
        p.dot(RED, 0., 0., 50.);
        p.rotate((x - 480.) / 54., |p| {
            // The stripes meet at the off-center brass hub.
            for i in 0..8 {
                let edge = |j: f64| {
                    let a = j * TAU / 8.;
                    (50. * a.cos(), 50. * a.sin())
                };
                let (ax, ay) = edge(f64::from(i));
                let (bx, by) = edge(f64::from(i) + 0.44);
                p.polygon(GOLD, &[(14., 0.), (ax, ay), (bx, by)]);
            }
            p.dot(BRICK, 14., 0., 12.);
            p.dot(GOLD, 14., 0., 8.);
        });
        p.fade(0.36, |p| {
            p.path(BRICK, "M-47 16 Q19 53 48 -12 A50 50 0 0 1 -47 16Z");
        });
        p.stroke(CREAM, 6., "M-32 -23 Q-26 -32 -17 -35 M-6 -38 h1");
    });
}
