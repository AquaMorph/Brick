//! A brick-built spaceport. Blue beams, yellow cockpit glass, and a
//! ringed planet like the little one in the footer of Brick's website.

mod grid;
mod monorail;
mod ship;
use super::{Buddy, CREAM, Canvas, Drawing, hash, scale, smoothstep};

const SPACE: u32 = 0x10142b;
const BLUE: u32 = 0x1656bd;
const DARK_BLUE: u32 = 0x15347c;
const EDGE: u32 = 0x528eee;
const SILVER: u32 = 0xbcc7d4;
const WHITE: u32 = 0xf6f6ef;
const STEEL: u32 = 0x707b95;
const SHADOW: u32 = 0x3e4867;
const YELLOW: u32 = 0xffdb2e;
const AMBER: u32 = 0xf8a521;
const RED: u32 = 0xf43432;

pub(super) fn set(p: &mut Drawing) {
    p.gradient(0., 312., [0x07091a, 0x191934, 0x9b4753]);
    p.glow(0xff9b3f, 481., 320., 235., 0.59);
    for i in 0..85 {
        let x = f64::from(hash(i, 2)) * 960.;
        let y = f64::from(hash(i, 3)) * 265.;
        p.dot(
            if i % 3 == 0 { WHITE } else { 0x8786b8 },
            x,
            y,
            0.6 + f64::from(hash(i, 4)),
        );
    }
    for (x, y, r) in [
        (55., 46., 10.),
        (170., 38., 7.),
        (208., 82., 9.),
        (294., 206., 6.),
        (577., 35., 7.),
        (561., 216., 6.),
        (698., 74., 6.),
        (735., 31., 7.),
        (878., 183., 9.),
        (938., 39., 5.),
    ] {
        p.spark(CREAM, x, y, r);
    }
    p.at(837., 83., 0.87, saturn);
    p.at(722., 173., 0.53, asteroid);
    // A warm, backlit horizon above cool gray crater plates.
    p.path(
        0xffdb80,
        "M0 273 Q103 162 224 253 Q267 278 315 254 Q419 210 477 252 \
         Q553 217 653 247 Q764 175 901 222 L960 181 V315 H0Z",
    );
    p.path(
        0xe8a36a,
        "M0 266 Q85 233 191 264 Q241 302 359 252 Q399 238 480 254 \
         Q548 210 659 256 Q747 191 856 207 Q916 209 960 184 V315 H0Z",
    );
    p.path(
        0xa56155,
        "M188 301 Q270 230 487 286 Q576 214 788 268 Q836 230 960 226 \
         V330 H0Z",
    );
    p.path(
        0x724659,
        "M0 268 Q210 250 452 302 Q718 223 960 267 V324 H0Z",
    );
    grid::ground(p);
    // The buildings span even numbers of studs on the third row,
    // so their centers lie halfway between columns.
    let (x, y) = grid::ground_point(-16.5, 3.);
    p.at(x, y, 1., command);
    let (x, y) = grid::ground_point(18.5, 3.);
    p.at(x, y, 1., landing_pad);
    p.at(390., y, 0.61, rover);
    monorail::beam(p);
}

fn saturn(p: &mut Drawing) {
    p.rotate(-0.32, |p| {
        p.glow(0xfc935d, 0., 0., 115., 0.21);
        p.oval(0xe7ac70, 0., 0., 119., 19.);
        p.oval(SPACE, 0., 0., 98., 11.);
        p.dot(0xee794a, 0., 0., 64.);
        p.path(0xffb768, "M-64 0 A64 64 0 0 1 64 0 Q11 11 -64 0Z");
        p.path(
            0xffdd90,
            "M-53 -36 Q-5 -29 53 -36 L58 -27 Q7 -18 -58 -27Z M-42 -48 \
             Q-3 -42 42 -48 L47 -43 Q4 -36 -47 -43Z",
        );
        p.path(0xf9a256, "M-59 25 Q0 33 59 25 L52 37 Q2 45 -52 37Z");
        p.path(0xc45149, "M-43 47 Q1 58 44 46 A64 64 0 0 1 -43 47Z");
        p.path(
            0xffdfa0,
            "M-119 0 C-119 26 119 26 119 0 H98 C98 14 -98 14 -98 0Z",
        );
        p.stroke(
            0xffd580,
            2.,
            "M-66 -20 C-185 -7 -113 26 0 25 C113 24 183 -6 66 -20",
        );
    });
}

fn asteroid(p: &mut Drawing) {
    // Somebody already claimed this tiny moon.
    p.line(WHITE, 3., (-8., -21.), (-16., -78.));
    p.path(
        RED,
        "M-14 -77 Q-5 -83 4 -77 Q12 -71 24 -76 L26 -54 Q19 -48 5 -54 \
         Q-3 -59 -11 -54Z",
    );
    p.spark(CREAM, 4., -66., 6.);
    p.path(
        STEEL,
        "M-44 -12 L-22 -32 L14 -36 L45 -12 L35 22 L5 42 L-34 29 L-49 6Z",
    );
    p.path(
        SHADOW,
        "M-49 6 L-13 14 L23 -3 L45 -12 L35 22 L5 42 L-34 29Z",
    );
    p.path(SILVER, "M-44 -12 L-22 -32 L14 -36 L29 -24 L0 -26Z");
    for (x, y, r) in [
        (-18., -5., 11.),
        (12., -18., 6.),
        (19., 15., 8.),
        (-9., 27., 4.),
    ] {
        p.oval(STEEL, x, y + 3., r, r * 0.75);
        p.oval(0x333657, x, y, r, r * 0.75);
    }
}

// The station's roof beacon in its little black socket.
fn beacon(p: &mut Drawing, x: f64, y: f64) {
    p.rect(SPACE, x - 10., y + 1., 20., 10., 2.);
    p.rect(RED, x - 7., y - 9., 14., 14., 4.);
    p.rect(0xffb8a5, x - 4., y - 7., 4., 8., 2.);
}

fn dish(p: &mut Drawing) {
    p.dot(SPACE, 0., 0., 16.);
    p.dot(SILVER, 0., 0., 11.);
    p.dot(STEEL, 0., 0., 6.);
    p.path(SHADOW, "M-21 -21 H21 L10 0 H-10Z");
    p.path(STEEL, "M-77 -53 Q-50 -8 0 -8 Q50 -8 77 -53Z");
    p.path(SILVER, "M-77 -53 Q-54 -13 -12 -10 Q17 -12 46 -53Z");
    p.oval(WHITE, 0., -53., 77., 17.);
    p.oval(SHADOW, 0., -53., 69., 12.);
    p.oval(STEEL, 0., -51., 61., 9.);
    p.path(WHITE, "M-16 -50 L-8 -87 H8 L16 -50Z");
    p.rect(SILVER, -13., -87., 26., 7., 2.);
    p.rect(0x04bb77, -7., -101., 14., 14., 2.);
    p.rect(0x85ffae, -5., -99., 4., 10., 1.);
}

fn command(p: &mut Drawing) {
    p.oval(STEEL, 8., 6., 148., 11.);
    for x in [-110., -70., 70., 110.] {
        p.rect(SHADOW, x - 8., -40., 16., 36., 1.);
        p.rect(SILVER, x - 7., -40., 7., 36., 1.);
        p.rect(SPACE, x - 10., -7., 20., 7., 1.);
    }
    // Both beams line up with the pillars and the roof fittings.
    grid::beam(p, -120., -48., 12);
    p.rect(DARK_BLUE, -120., -112., 240., 64., 1.);
    p.rect(AMBER, -100., -110., 200., 38., 1.);
    p.rect(YELLOW, -100., -109., 200., 31., 1.);
    p.path(
        CREAM,
        "M-56 -109 H-39 L-67 -78 H-84Z M-32 -109 H-26 L-54 -78 H-60Z \
         M46 -109 H77 L49 -78 H18Z",
    );
    for x in [-120., -20., 80.] {
        p.rect(BLUE, x, -112., 20., 40., 0.);
        p.rect(EDGE, x, -112., 4., 40., 0.);
        p.rect(DARK_BLUE, x + 16., -112., 4., 40., 0.);
    }
    p.rect(BLUE, -120., -72., 240., 24., 0.);
    p.rect(EDGE, -120., -72., 240., 3., 0.);
    p.rect(SHADOW, -20., -72., 60., 24., 1.);
    p.rect(SILVER, -19., -72., 58., 21., 1.);
    p.rect(SPACE, -14., -69., 26., 15., 1.);
    p.stroke(0x46f0b0, 2., "M-11 -62 H-6 L-2 -67 L3 -57 L9 -64");
    p.rect(RED, 18., -68., 15., 5., 1.);
    p.rect(BLUE, 18., -60., 15., 5., 1.);
    grid::beam(p, -120., -136., 12);
    // The sockets cover studs 0 and 11, the dish masts 3, 4 and 8,
    // and the antenna 10. Only the unoccupied studs are exposed.
    for i in [1, 2, 5, 6, 7, 9] {
        grid::stud(p, grid::center(-120., i), -136., BLUE, EDGE);
    }
    beacon(p, -110., -147.);
    beacon(p, 110., -147.);
    p.rect(DARK_BLUE, -60., -176., 40., 40., 1.);
    p.rect(BLUE, -60., -176., 32., 40., 1.);
    p.at(-40., -176., 0.85, |p| p.rotate(-0.64, dish));
    p.rect(BLUE, 40., -152., 20., 16., 2.);
    p.at(50., -152., 0.39, |p| p.rotate(0.65, dish));
    p.line(SILVER, 4., (90., -136.), (90., -201.));
    p.rect(WHITE, 64., -198., 52., 4., 1.);
    for x in [69., 83., 97., 111.] {
        p.line(SILVER, 4., (x, -204.), (x, -188.));
    }
    for i in 0..3 {
        let y = -24. + 8. * f64::from(i);
        p.rect(DARK_BLUE, -40., y, 60., 8., 0.);
        p.rect(EDGE, -40., y, 60., 3., 0.);
    }
}

fn landing_pad(p: &mut Drawing) {
    p.oval(STEEL, 4., 4., 108., 10.);
    p.rect(DARK_BLUE, -80., -16., 160., 16., 1.);
    p.rect(EDGE, -80., -16., 160., 4., 1.);
    for i in [0, 3, 4, 6] {
        grid::stud(p, grid::center(-80., i), -16., BLUE, EDGE);
    }
    // Two columns, with one stud of clearance between them.
    for x in [30., 70.] {
        p.rect(DARK_BLUE, x - 10., -120., 20., 104., 1.);
        p.rect(BLUE, x - 5., -120., 10., 104., 1.);
    }
    p.stroke(BLUE, 5., "M35 -114 L65 -82 L35 -50 L65 -18");
    p.rect(SHADOW, -20., -120., 100., 16., 1.);
    p.rect(SILVER, -20., -120., 100., 6., 1.);
    p.rect(AMBER, 20., -88., 60., 20., 1.);
    p.rect(YELLOW, 20., -88., 60., 6., 1.);
    beacon(p, 50., -131.);
    p.line(SILVER, 3., (70., -120.), (70., -154.));
    // The launch cradle fits across studs one and two.
    p.path(SPACE, "M-60 -16 L-50 -48 H-30 L-20 -16Z");
    p.rect(SILVER, -60., -104., 40., 64., 1.);
    p.rect(WHITE, -54., -104., 20., 64., 1.);
    p.rect(BLUE, -60., -80., 40., 24., 1.);
    p.rect(DARK_BLUE, -60., -59., 40., 9., 1.);
    p.path(BLUE, "M-60 -104 L-46 -135 H-34 L-20 -104Z");
    p.path(EDGE, "M-55 -104 L-45 -135 H-40 V-104Z");
    p.path(
        SILVER,
        "M-60 -72 L-80 -42 V-27 H-60Z M-20 -72 L0 -42 V-27 H-20Z",
    );
    p.rect(RED, -46., -143., 12., 8., 1.);
    p.line(WHITE, 3., (-40., -143.), (-40., -165.));
    p.rect(RED, -80., -36., 20., 10., 1.);
    p.rect(RED, -20., -36., 20., 10., 1.);
}

// Six chunky tires, in pairs. One little arm for collecting moon rocks.
fn rover(p: &mut Drawing) {
    p.oval(SHADOW, 0., 0., 108., 8.);
    p.line(SPACE, 5., (-51., -109.), (-51., -31.));
    p.dot(RED, -51., -109., 6.);
    p.stroke(SPACE, 12., "M-55 -45 L-94 -67 L-124 -40");
    p.stroke(SILVER, 6., "M-55 -45 L-94 -67 L-124 -40");
    p.stroke(
        SPACE,
        7.,
        "M-148 -31 L-146 -48 L-125 -43 L-126 -24 L-141 -20",
    );
    p.dot(AMBER, -94., -67., 9.);
    p.rect(DARK_BLUE, -68., -43., 139., 23., 3.);
    p.path(SPACE, "M-32 -45 V-89 H25 L64 -45Z");
    p.path(AMBER, "M-26 -45 V-83 H22 L54 -45Z");
    p.path(YELLOW, "M-26 -45 V-83 H11 L33 -45Z");
    p.path(CREAM, "M-3 -83 H7 L-17 -45 H-26Z");
    p.rect(BLUE, -30., -96., 60., 8., 1.);
    for i in 0..3 {
        grid::stud(p, grid::center(-30., i), -96., BLUE, EDGE);
    }
    p.rect(SILVER, -69., -49., 144., 12., 2.);
    p.rect(WHITE, 65., -49., 16., 13., 4.);
    for x in [-48., 0., 48.] {
        p.dot(SPACE, x, -20., 22.);
        p.dot(SHADOW, x, -20., 15.);
        p.dot(SILVER, x, -20., 11.);
        p.dot(SPACE, x, -20., 6.);
    }
}

pub(super) fn animate(canvas: &mut Canvas, time: f32) {
    let train = monorail::Train::at(time);
    let flight = ship::Flight::at(time);
    canvas.draw(540., |p| {
        train.draw(p);
        flight.draw(p, time);
    });
    train.lights(canvas, time);
    flight.lights(canvas, time);
    let pulse = (time * 1.2 + 0.24).fract();
    for (x, y, phase) in [(30., 166., 0.), (250., 166., 0.), (890., 182., 0.5)] {
        let strength = smoothstep(0.24, 0.06, (pulse - phase - 0.24).abs());
        if strength > 0.0 {
            canvas.lamp(
                (x / 960., y / 540.),
                0.057,
                scale([1.8, 0.16, 0.01], strength),
            );
        }
    }
}
