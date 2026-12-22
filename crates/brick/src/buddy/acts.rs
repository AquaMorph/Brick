//! The key poses of Buddy's acts. Each key gives the drawing it is on, how
//! Buddy gets there, and what differs from standing. The first and last
//! keys of every act are [`REST`], so it always ends as the logo.

use super::Ease::{Even, Hold, In, Out, Smooth};
use super::{Eyes, Key, Pose, Prop, REST, Routine, Screen};

/// A blink, a pause, and a quick double blink.
pub(crate) static BLINK: Routine = Routine {
    keys: &[
        Key(0.0, Smooth, REST),
        Key(
            1.0,
            Hold,
            Pose {
                eyes: Eyes::Dots,
                ..REST
            },
        ),
        Key(
            4.0,
            Smooth,
            Pose {
                eyes: Eyes::Dots,
                ..REST
            },
        ),
        Key(5.0, Hold, Pose { open: 0.0, ..REST }),
        Key(
            6.0,
            Hold,
            Pose {
                eyes: Eyes::Dots,
                ..REST
            },
        ),
        Key(
            14.0,
            Hold,
            Pose {
                eyes: Eyes::Dots,
                ..REST
            },
        ),
        Key(15.0, Hold, Pose { open: 0.0, ..REST }),
        Key(
            16.0,
            Hold,
            Pose {
                eyes: Eyes::Dots,
                ..REST
            },
        ),
        Key(17.0, Hold, Pose { open: 0.0, ..REST }),
        Key(18.0, Hold, REST),
        Key(21.0, Smooth, REST),
    ],
    prop: Prop::Nothing,
    loose: true,
};

/// Tips to one side and winks, with a glint off the corner.
pub(crate) static WINK: Routine = Routine {
    keys: &[
        Key(0.0, Smooth, REST),
        Key(
            2.0,
            Smooth,
            Pose {
                box_y: -3.0,
                box_turn: 3.0,
                ..REST
            },
        ),
        Key(
            5.0,
            Out,
            Pose {
                box_turn: -8.0,
                eyes: Eyes::Dots,
                wink: -13.0,
                mouth: 30.0,
                smile: 18.0,
                mouth_x: 3.0,
                ..REST
            },
        ),
        Key(
            8.0,
            Smooth,
            Pose {
                box_turn: -9.0,
                eyes: Eyes::Dots,
                wink: -13.0,
                mouth: 30.0,
                smile: 18.0,
                mouth_x: 3.0,
                ..REST
            },
        ),
        Key(
            11.0,
            Smooth,
            Pose {
                box_turn: -8.0,
                eyes: Eyes::Dots,
                wink: -13.0,
                mouth: 30.0,
                smile: 18.0,
                mouth_x: 3.0,
                ..REST
            },
        ),
        Key(
            14.0,
            Smooth,
            Pose {
                box_turn: 2.0,
                ..REST
            },
        ),
        Key(16.0, Smooth, REST),
    ],
    prop: Prop::Glint,
    loose: true,
};

/// Dips forward twice, showing more of its lid.
pub(crate) static NOD: Routine = Routine {
    keys: &[
        Key(0.0, Smooth, REST),
        Key(
            2.0,
            Smooth,
            Pose {
                stretch: 0.05,
                depth: [36.0, 18.0],
                face: [0.0, -5.0],
                ..REST
            },
        ),
        Key(
            4.0,
            Smooth,
            Pose {
                box_y: -4.0,
                stretch: -0.1,
                depth: [36.0, 40.0],
                face: [0.0, 9.0],
                ..REST
            },
        ),
        Key(
            6.0,
            Smooth,
            Pose {
                stretch: 0.04,
                depth: [36.0, 20.0],
                face: [0.0, -3.0],
                ..REST
            },
        ),
        Key(
            8.0,
            Smooth,
            Pose {
                box_y: -4.0,
                stretch: -0.1,
                depth: [36.0, 40.0],
                face: [0.0, 9.0],
                ..REST
            },
        ),
        Key(
            11.0,
            Smooth,
            Pose {
                stretch: 0.02,
                depth: [36.0, 24.0],
                ..REST
            },
        ),
        Key(13.0, Smooth, REST),
    ],
    prop: Prop::Nothing,
    loose: true,
};

/// Swings from side to side, mouth flat.
pub(crate) static SHAKE_NO: Routine = Routine {
    keys: &[
        Key(0.0, Smooth, REST),
        Key(
            2.0,
            Smooth,
            Pose {
                depth: [50.0, 26.0],
                step: 1.0,
                face: [-6.0, 0.0],
                open: 3.0,
                smile: 0.0,
                ..REST
            },
        ),
        Key(
            5.0,
            Smooth,
            Pose {
                box_y: -3.0,
                depth: [-24.0, 26.0],
                step: 1.0,
                face: [7.0, 0.0],
                open: 0.0,
                smile: -6.0,
                ..REST
            },
        ),
        Key(
            8.0,
            Smooth,
            Pose {
                depth: [48.0, 26.0],
                step: 1.0,
                face: [-6.0, 0.0],
                open: 0.0,
                smile: -6.0,
                ..REST
            },
        ),
        Key(
            11.0,
            Smooth,
            Pose {
                box_y: -3.0,
                depth: [-14.0, 26.0],
                step: 1.0,
                face: [5.0, 0.0],
                open: 0.0,
                smile: -6.0,
                ..REST
            },
        ),
        Key(
            14.0,
            Smooth,
            Pose {
                depth: [42.0, 26.0],
                step: 1.0,
                open: 4.0,
                smile: 0.0,
                ..REST
            },
        ),
        Key(17.0, Smooth, REST),
    ],
    prop: Prop::Nothing,
    loose: true,
};

/// The eyes go first, then the box follows, one way and the other.
pub(crate) static LOOK_AROUND: Routine = Routine {
    keys: &[
        Key(0.0, Smooth, REST),
        Key(
            1.0,
            Hold,
            Pose {
                eyes: Eyes::Dots,
                ..REST
            },
        ),
        Key(
            3.0,
            Smooth,
            Pose {
                face: [-13.0, 0.0],
                eyes: Eyes::Dots,
                ..REST
            },
        ),
        Key(
            6.0,
            Smooth,
            Pose {
                depth: [54.0, 26.0],
                step: 1.0,
                face: [-15.0, 0.0],
                eyes: Eyes::Dots,
                mouth: 16.0,
                smile: 4.0,
                ..REST
            },
        ),
        Key(
            11.0,
            Smooth,
            Pose {
                depth: [54.0, 26.0],
                step: 1.0,
                face: [-15.0, 0.0],
                eyes: Eyes::Dots,
                mouth: 16.0,
                smile: 4.0,
                ..REST
            },
        ),
        Key(
            12.0,
            Hold,
            Pose {
                depth: [44.0, 26.0],
                step: 1.0,
                open: 0.0,
                ..REST
            },
        ),
        Key(
            14.0,
            Smooth,
            Pose {
                depth: [30.0, 26.0],
                step: 1.0,
                face: [14.0, 0.0],
                eyes: Eyes::Dots,
                ..REST
            },
        ),
        Key(
            17.0,
            Smooth,
            Pose {
                depth: [-38.0, 26.0],
                step: 1.0,
                face: [15.0, 0.0],
                eyes: Eyes::Dots,
                mouth: 16.0,
                smile: 4.0,
                ..REST
            },
        ),
        Key(
            22.0,
            Smooth,
            Pose {
                depth: [-38.0, 26.0],
                step: 1.0,
                face: [15.0, -5.0],
                eyes: Eyes::Dots,
                mouth: 16.0,
                smile: 4.0,
                ..REST
            },
        ),
        Key(
            23.0,
            Hold,
            Pose {
                depth: [-10.0, 26.0],
                step: 1.0,
                open: 0.0,
                ..REST
            },
        ),
        Key(26.0, Smooth, REST),
    ],
    prop: Prop::Nothing,
    loose: true,
};

/// Eyes squeezed shut, winding down to a smile.
pub(crate) static GIGGLE: Routine = Routine {
    keys: &[
        Key(0.0, Smooth, REST),
        Key(
            2.0,
            Smooth,
            Pose {
                box_y: -10.0,
                stretch: -0.17,
                eyes: Eyes::Tight,
                ..REST
            },
        ),
        Key(
            4.0,
            Out,
            Pose {
                box_turn: -8.0,
                stretch: 0.1,
                eyes: Eyes::Tight,
                mouth: 36.0,
                gape: 10.0,
                ..REST
            },
        ),
        Key(
            6.0,
            Even,
            Pose {
                box_turn: -6.0,
                stretch: -0.07,
                eyes: Eyes::Tight,
                mouth: 36.0,
                gape: 8.0,
                ..REST
            },
        ),
        Key(
            8.0,
            Even,
            Pose {
                box_turn: -9.0,
                stretch: 0.07,
                eyes: Eyes::Tight,
                mouth: 36.0,
                gape: 10.0,
                ..REST
            },
        ),
        Key(
            10.0,
            Even,
            Pose {
                box_turn: -5.0,
                stretch: -0.07,
                eyes: Eyes::Tight,
                mouth: 36.0,
                gape: 8.0,
                ..REST
            },
        ),
        Key(
            12.0,
            Even,
            Pose {
                box_turn: 4.0,
                stretch: 0.06,
                eyes: Eyes::Tight,
                mouth: 36.0,
                gape: 10.0,
                ..REST
            },
        ),
        Key(
            14.0,
            Even,
            Pose {
                box_turn: 6.0,
                stretch: -0.06,
                eyes: Eyes::Tight,
                mouth: 36.0,
                gape: 8.0,
                ..REST
            },
        ),
        Key(
            16.0,
            Even,
            Pose {
                box_turn: 5.0,
                stretch: 0.05,
                eyes: Eyes::Tight,
                mouth: 34.0,
                gape: 9.0,
                ..REST
            },
        ),
        Key(
            18.0,
            Even,
            Pose {
                box_turn: 2.0,
                stretch: -0.04,
                eyes: Eyes::Tight,
                mouth: 32.0,
                gape: 5.0,
                ..REST
            },
        ),
        Key(
            21.0,
            Smooth,
            Pose {
                stretch: 0.03,
                gape: 3.0,
                ..REST
            },
        ),
        Key(25.0, Smooth, REST),
    ],
    prop: Prop::Nothing,
    loose: true,
};

/// Heart eyes, a sway, and three hearts drifting off.
pub(crate) static SMITTEN: Routine = Routine {
    keys: &[
        Key(0.0, Smooth, REST),
        Key(
            2.0,
            Smooth,
            Pose {
                box_y: -10.0,
                stretch: -0.17,
                ..REST
            },
        ),
        Key(
            4.0,
            Out,
            Pose {
                stretch: 0.13,
                handle: [0.0, 6.0],
                eyes: Eyes::Hearts,
                eye_size: 1.3,
                ..REST
            },
        ),
        Key(
            6.0,
            Smooth,
            Pose {
                eyes: Eyes::Hearts,
                eye_size: 0.95,
                ..REST
            },
        ),
        Key(
            11.0,
            Smooth,
            Pose {
                box_turn: -6.0,
                eyes: Eyes::Hearts,
                eye_size: 1.1,
                ..REST
            },
        ),
        Key(
            17.0,
            Smooth,
            Pose {
                box_turn: 6.0,
                eyes: Eyes::Hearts,
                eye_size: 0.95,
                ..REST
            },
        ),
        Key(
            23.0,
            Smooth,
            Pose {
                box_turn: -4.0,
                eyes: Eyes::Hearts,
                eye_size: 1.05,
                ..REST
            },
        ),
        Key(26.0, Smooth, REST),
        Key(28.0, Smooth, REST),
    ],
    prop: Prop::Hearts,
    loose: true,
};

/// Glances, squashes down, and shoots up with its lid popped.
pub(crate) static DOUBLE_TAKE: Routine = Routine {
    keys: &[
        Key(0.0, Smooth, REST),
        Key(
            2.0,
            Smooth,
            Pose {
                depth: [10.0, 26.0],
                step: 1.0,
                face: [12.0, 0.0],
                eyes: Eyes::Dots,
                ..REST
            },
        ),
        Key(
            4.0,
            Smooth,
            Pose {
                face: [8.0, 0.0],
                eyes: Eyes::Dots,
                ..REST
            },
        ),
        Key(
            7.0,
            Smooth,
            Pose {
                box_y: -11.0,
                stretch: -0.32,
                open: 0.0,
                mouth: 16.0,
                smile: 2.0,
                ..REST
            },
        ),
        Key(
            9.0,
            Out,
            Pose {
                y: 6.0,
                box_y: 7.0,
                stretch: 0.17,
                lid: 34.0,
                eyes: Eyes::Dots,
                eye_size: 1.6,
                mouth: 10.0,
                smile: 9.0,
                gape: 7.0,
                ..REST
            },
        ),
        Key(
            10.0,
            Smooth,
            Pose {
                x: 3.0,
                box_y: 6.0,
                stretch: 0.13,
                lid: 28.0,
                eyes: Eyes::Dots,
                eye_size: 1.5,
                mouth: 10.0,
                smile: 9.0,
                gape: 7.0,
                ..REST
            },
        ),
        Key(
            11.0,
            Smooth,
            Pose {
                x: -3.0,
                box_y: 6.0,
                stretch: 0.13,
                lid: 28.0,
                eyes: Eyes::Dots,
                eye_size: 1.6,
                mouth: 10.0,
                smile: 9.0,
                gape: 7.0,
                ..REST
            },
        ),
        Key(
            12.0,
            Smooth,
            Pose {
                x: 3.0,
                box_y: 6.0,
                stretch: 0.13,
                lid: 28.0,
                eyes: Eyes::Dots,
                eye_size: 1.5,
                mouth: 10.0,
                smile: 9.0,
                gape: 7.0,
                ..REST
            },
        ),
        Key(
            13.0,
            Smooth,
            Pose {
                x: -2.0,
                box_y: 6.0,
                stretch: 0.13,
                lid: 28.0,
                eyes: Eyes::Dots,
                eye_size: 1.6,
                mouth: 10.0,
                smile: 9.0,
                gape: 7.0,
                ..REST
            },
        ),
        Key(
            18.0,
            Smooth,
            Pose {
                box_y: -4.0,
                stretch: -0.07,
                eyes: Eyes::Dots,
                mouth: 16.0,
                smile: 3.0,
                ..REST
            },
        ),
        Key(20.0, Smooth, Pose { open: 0.0, ..REST }),
        Key(22.0, Smooth, REST),
    ],
    prop: Prop::Nothing,
    loose: true,
};

/// Yawns, sinks, dozes, and wakes with a jolt.
pub(crate) static NOD_OFF: Routine = Routine {
    keys: &[
        Key(0.0, Smooth, REST),
        Key(
            4.0,
            Smooth,
            Pose {
                box_turn: -3.0,
                stretch: 0.12,
                open: 2.0,
                mouth: 18.0,
                smile: 8.0,
                gape: 10.0,
                ..REST
            },
        ),
        Key(
            8.0,
            Smooth,
            Pose {
                box_turn: -4.0,
                stretch: 0.14,
                open: 0.0,
                mouth: 20.0,
                smile: 9.0,
                gape: 13.0,
                ..REST
            },
        ),
        Key(
            12.0,
            Smooth,
            Pose {
                open: -4.0,
                mouth: 14.0,
                smile: 3.0,
                ..REST
            },
        ),
        Key(
            18.0,
            Smooth,
            Pose {
                box_y: -9.0,
                box_turn: 5.0,
                stretch: -0.13,
                handle: [0.0, -14.0],
                face: [0.0, 5.0],
                open: -9.0,
                mouth: 12.0,
                smile: 3.0,
                ..REST
            },
        ),
        Key(
            24.0,
            Smooth,
            Pose {
                box_y: -8.0,
                box_turn: 6.0,
                stretch: -0.07,
                handle: [0.0, -12.0],
                face: [0.0, 5.0],
                open: -9.0,
                mouth: 12.0,
                smile: 3.0,
                ..REST
            },
        ),
        Key(
            30.0,
            Smooth,
            Pose {
                box_y: -9.0,
                box_turn: 6.0,
                stretch: -0.14,
                handle: [0.0, -14.0],
                face: [0.0, 6.0],
                open: -9.0,
                mouth: 12.0,
                smile: 3.0,
                ..REST
            },
        ),
        Key(
            36.0,
            Smooth,
            Pose {
                box_y: -8.0,
                box_turn: 6.5,
                stretch: -0.07,
                handle: [0.0, -12.0],
                face: [0.0, 6.0],
                open: -9.0,
                mouth: 12.0,
                smile: 3.0,
                ..REST
            },
        ),
        Key(
            40.0,
            Smooth,
            Pose {
                box_y: -9.0,
                box_turn: 6.5,
                stretch: -0.14,
                handle: [0.0, -14.0],
                face: [0.0, 7.0],
                open: -9.0,
                mouth: 12.0,
                smile: 3.0,
                ..REST
            },
        ),
        Key(
            42.0,
            Hold,
            Pose {
                y: 14.0,
                stretch: 0.2,
                eyes: Eyes::Dots,
                eye_size: 1.4,
                mouth: 12.0,
                smile: 5.0,
                gape: 3.0,
                ..REST
            },
        ),
        Key(
            44.0,
            In,
            Pose {
                box_y: -10.0,
                stretch: -0.24,
                eyes: Eyes::Dots,
                ..REST
            },
        ),
        Key(
            46.0,
            Smooth,
            Pose {
                face: [-8.0, 0.0],
                eyes: Eyes::Dots,
                ..REST
            },
        ),
        Key(
            49.0,
            Smooth,
            Pose {
                face: [8.0, 0.0],
                eyes: Eyes::Dots,
                ..REST
            },
        ),
        Key(52.0, Smooth, REST),
    ],
    prop: Prop::Snores,
    loose: true,
};

/// Spiral eyes and a wobble over its feet.
pub(crate) static DIZZY: Routine = Routine {
    keys: &[
        Key(0.0, Smooth, REST),
        Key(
            2.0,
            Hold,
            Pose {
                eyes: Eyes::Spirals,
                mouth: 22.0,
                smile: -4.0,
                ..REST
            },
        ),
        Key(
            5.0,
            Smooth,
            Pose {
                box_turn: 5.0,
                lean: 14.88,
                eyes: Eyes::Spirals,
                mouth: 22.0,
                smile: -4.0,
                ..REST
            },
        ),
        Key(
            9.0,
            Smooth,
            Pose {
                box_y: -4.0,
                stretch: -0.09,
                lean: 3.72,
                eyes: Eyes::Spirals,
                mouth: 22.0,
                smile: -4.0,
                ..REST
            },
        ),
        Key(
            13.0,
            Smooth,
            Pose {
                box_turn: -5.0,
                lean: -14.88,
                eyes: Eyes::Spirals,
                mouth: 22.0,
                smile: -4.0,
                ..REST
            },
        ),
        Key(
            17.0,
            Smooth,
            Pose {
                stretch: 0.05,
                lean: -2.48,
                eyes: Eyes::Spirals,
                mouth: 22.0,
                smile: -4.0,
                ..REST
            },
        ),
        Key(
            21.0,
            Smooth,
            Pose {
                box_turn: 4.0,
                lean: 12.4,
                eyes: Eyes::Spirals,
                mouth: 22.0,
                smile: -4.0,
                ..REST
            },
        ),
        Key(
            25.0,
            Smooth,
            Pose {
                box_y: -4.0,
                stretch: -0.08,
                lean: 1.86,
                eyes: Eyes::Spirals,
                mouth: 22.0,
                smile: -4.0,
                ..REST
            },
        ),
        Key(
            29.0,
            Smooth,
            Pose {
                box_turn: -3.0,
                lean: -8.68,
                eyes: Eyes::Spirals,
                mouth: 22.0,
                smile: -4.0,
                ..REST
            },
        ),
        Key(
            32.0,
            Smooth,
            Pose {
                lean: 3.1,
                open: 0.0,
                ..REST
            },
        ),
        Key(
            34.0,
            Smooth,
            Pose {
                face: [6.0, 0.0],
                eyes: Eyes::Dots,
                ..REST
            },
        ),
        Key(35.0, Hold, Pose { open: 0.0, ..REST }),
        Key(37.0, Smooth, REST),
    ],
    prop: Prop::Nothing,
    loose: true,
};

/// Its feet slip out from under it; it kicks a bit and springs back up.
pub(crate) static TOPPLE: Routine = Routine {
    keys: &[
        Key(0.0, Smooth, REST),
        Key(
            3.0,
            Smooth,
            Pose {
                lean: 9.0,
                eyes: Eyes::Dots,
                ..REST
            },
        ),
        Key(
            6.0,
            In,
            Pose {
                x: 45.0,
                y: 5.0,
                turn: -21.0,
                pivot: [44.0, 222.0],
                eyes: Eyes::Dots,
                eye_size: 1.2,
                ..REST
            },
        ),
        Key(
            9.0,
            Even,
            Pose {
                x: 180.0,
                y: 3.0,
                turn: -84.0,
                pivot: [44.0, 222.0],
                eyes: Eyes::Dots,
                eye_size: 1.4,
                mouth: 12.0,
                smile: 4.0,
                gape: 5.0,
                ..REST
            },
        ),
        Key(
            10.0,
            Even,
            Pose {
                x: 180.0,
                y: 6.0,
                turn: -80.0,
                pivot: [44.0, 222.0],
                eyes: Eyes::Crosses,
                smile: -4.0,
                ..REST
            },
        ),
        Key(
            11.0,
            Even,
            Pose {
                x: 180.0,
                turn: -90.0,
                pivot: [44.0, 222.0],
                eyes: Eyes::Crosses,
                smile: -4.0,
                ..REST
            },
        ),
        Key(
            15.0,
            Smooth,
            Pose {
                x: 180.0,
                turn: -90.0,
                pivot: [44.0, 222.0],
                open: 0.0,
                smile: -4.0,
                ..REST
            },
        ),
        Key(
            17.0,
            Even,
            Pose {
                x: 180.0,
                turn: -90.0,
                pivot: [44.0, 222.0],
                box_y: 5.0,
                feet_up: [9.0, 0.0],
                open: 2.0,
                smile: -2.0,
                ..REST
            },
        ),
        Key(
            19.0,
            Even,
            Pose {
                x: 180.0,
                turn: -90.0,
                pivot: [44.0, 222.0],
                box_y: 5.0,
                feet_up: [0.0, 9.0],
                open: 2.0,
                smile: -2.0,
                ..REST
            },
        ),
        Key(
            21.0,
            Even,
            Pose {
                x: 180.0,
                turn: -90.0,
                pivot: [44.0, 222.0],
                box_y: 5.0,
                feet_up: [9.0, 0.0],
                open: 2.0,
                smile: -2.0,
                ..REST
            },
        ),
        Key(
            23.0,
            Even,
            Pose {
                x: 180.0,
                turn: -90.0,
                pivot: [44.0, 222.0],
                box_y: 5.0,
                feet_up: [0.0, 9.0],
                open: 2.0,
                smile: -2.0,
                ..REST
            },
        ),
        Key(
            25.0,
            Smooth,
            Pose {
                x: 180.0,
                y: 9.0,
                turn: -90.0,
                pivot: [44.0, 222.0],
                box_y: -8.0,
                stretch: -0.14,
                eyes: Eyes::Tight,
                ..REST
            },
        ),
        Key(
            29.0,
            Out,
            Pose {
                x: 80.0,
                y: 7.0,
                turn: -38.0,
                pivot: [44.0, 222.0],
                box_y: 3.0,
                ..REST
            },
        ),
        Key(
            32.0,
            In,
            Pose {
                pivot: [44.0, 222.0],
                stretch: 0.1,
                ..REST
            },
        ),
        Key(
            33.0,
            Even,
            Pose {
                box_y: -10.0,
                stretch: -0.24,
                ..REST
            },
        ),
        Key(
            35.0,
            Smooth,
            Pose {
                stretch: 0.07,
                ..REST
            },
        ),
        Key(38.0, Smooth, REST),
    ],
    prop: Prop::Nothing,
    loose: false,
};

/// Taps a foot, glances off, and carries on waiting.
pub(crate) static TAP_A_FOOT: Routine = Routine {
    keys: &[
        Key(0.0, Smooth, REST),
        Key(
            2.0,
            Smooth,
            Pose {
                box_x: -4.0,
                box_turn: -3.0,
                open: 1.0,
                mouth: 18.0,
                smile: 0.0,
                ..REST
            },
        ),
        Key(
            4.0,
            Even,
            Pose {
                box_x: -4.0,
                box_turn: -3.0,
                open: 1.0,
                mouth: 18.0,
                smile: 0.0,
                ..REST
            },
        ),
        Key(
            6.0,
            Even,
            Pose {
                box_x: -4.0,
                box_turn: -3.0,
                feet_up: [0.0, 6.0],
                feet_turn: [0.0, -24.0],
                open: 1.0,
                mouth: 18.0,
                smile: 0.0,
                ..REST
            },
        ),
        Key(
            8.0,
            Even,
            Pose {
                box_x: -4.0,
                box_turn: -3.0,
                open: 1.0,
                mouth: 18.0,
                smile: 0.0,
                ..REST
            },
        ),
        Key(
            10.0,
            Even,
            Pose {
                box_x: -4.0,
                box_turn: -3.0,
                feet_up: [0.0, 6.0],
                feet_turn: [0.0, -24.0],
                open: 1.0,
                mouth: 18.0,
                smile: 0.0,
                ..REST
            },
        ),
        Key(
            12.0,
            Even,
            Pose {
                box_x: -4.0,
                box_turn: -3.0,
                open: 1.0,
                mouth: 18.0,
                smile: 0.0,
                ..REST
            },
        ),
        Key(
            14.0,
            Even,
            Pose {
                box_x: -4.0,
                box_turn: -3.0,
                feet_up: [0.0, 6.0],
                feet_turn: [0.0, -24.0],
                open: 1.0,
                mouth: 18.0,
                smile: 0.0,
                ..REST
            },
        ),
        Key(
            16.0,
            Even,
            Pose {
                box_x: -4.0,
                box_turn: -3.0,
                open: 1.0,
                mouth: 18.0,
                smile: 0.0,
                ..REST
            },
        ),
        Key(
            17.0,
            Hold,
            Pose {
                box_x: -4.0,
                box_turn: -3.0,
                face: [13.0, 0.0],
                eyes: Eyes::Dots,
                mouth: 18.0,
                smile: 0.0,
                ..REST
            },
        ),
        Key(
            18.0,
            Even,
            Pose {
                box_x: -4.0,
                box_turn: -3.0,
                feet_up: [0.0, 6.0],
                feet_turn: [0.0, -24.0],
                face: [13.0, 0.0],
                eyes: Eyes::Dots,
                mouth: 18.0,
                smile: 0.0,
                ..REST
            },
        ),
        Key(
            20.0,
            Even,
            Pose {
                box_x: -4.0,
                box_turn: -3.0,
                face: [13.0, 0.0],
                eyes: Eyes::Dots,
                mouth: 18.0,
                smile: 0.0,
                ..REST
            },
        ),
        Key(
            22.0,
            Even,
            Pose {
                box_x: -4.0,
                box_turn: -3.0,
                feet_up: [0.0, 6.0],
                feet_turn: [0.0, -24.0],
                face: [13.0, 0.0],
                eyes: Eyes::Dots,
                mouth: 18.0,
                smile: 0.0,
                ..REST
            },
        ),
        Key(
            24.0,
            Even,
            Pose {
                box_x: -4.0,
                box_turn: -3.0,
                face: [13.0, 0.0],
                eyes: Eyes::Dots,
                mouth: 18.0,
                smile: 0.0,
                ..REST
            },
        ),
        Key(27.0, Smooth, REST),
    ],
    prop: Prop::Nothing,
    loose: true,
};

/// A balloon lifts it by the handle, and pops.
pub(crate) static BALLOON_RIDE: Routine = Routine {
    keys: &[
        Key(0.0, Smooth, REST),
        Key(
            5.0,
            Out,
            Pose {
                face: [0.0, -6.0],
                eyes: Eyes::Dots,
                ..REST
            },
        ),
        Key(
            8.0,
            Smooth,
            Pose {
                box_y: 8.0,
                stretch: 0.07,
                handle: [0.0, 4.0],
                face: [0.0, -4.0],
                eyes: Eyes::Dots,
                ..REST
            },
        ),
        Key(
            15.0,
            Smooth,
            Pose {
                y: 9.0,
                turn: -3.5,
                box_y: 5.0,
                stretch: 0.02,
                feet_turn: [10.0, 10.0],
                handle: [0.0, 4.0],
                mouth: 32.0,
                gape: 7.0,
                ..REST
            },
        ),
        Key(
            21.0,
            Smooth,
            Pose {
                y: 13.0,
                turn: 3.5,
                box_y: 5.0,
                stretch: 0.02,
                feet_turn: [-10.0, -10.0],
                handle: [0.0, 4.0],
                mouth: 32.0,
                gape: 7.0,
                ..REST
            },
        ),
        Key(
            23.0,
            Hold,
            Pose {
                y: 13.0,
                box_y: 5.0,
                handle: [0.0, 4.0],
                eyes: Eyes::Dots,
                eye_size: 1.4,
                mouth: 12.0,
                smile: 4.0,
                gape: 4.0,
                ..REST
            },
        ),
        Key(
            25.0,
            Even,
            Pose {
                y: 13.0,
                box_y: 4.0,
                feet_up: [8.0, 0.0],
                eyes: Eyes::Dots,
                eye_size: 1.5,
                mouth: 12.0,
                smile: 4.0,
                gape: 5.0,
                ..REST
            },
        ),
        Key(
            28.0,
            In,
            Pose {
                stretch: 0.07,
                eyes: Eyes::Dots,
                eye_size: 1.5,
                mouth: 12.0,
                smile: 4.0,
                gape: 5.0,
                ..REST
            },
        ),
        Key(
            29.0,
            Even,
            Pose {
                box_y: -10.0,
                stretch: -0.36,
                eyes: Eyes::Tight,
                ..REST
            },
        ),
        Key(
            32.0,
            Smooth,
            Pose {
                stretch: 0.1,
                ..REST
            },
        ),
        Key(
            34.0,
            Smooth,
            Pose {
                stretch: -0.03,
                ..REST
            },
        ),
        Key(36.0, Smooth, REST),
    ],
    prop: Prop::Balloon,
    loose: false,
};

/// An apple drops in, the lid shuts on it, and Buddy chews.
pub(crate) static CATCH_LUNCH: Routine = Routine {
    keys: &[
        Key(0.0, Smooth, REST),
        Key(
            3.0,
            Even,
            Pose {
                face: [0.0, -7.0],
                eyes: Eyes::Dots,
                ..REST
            },
        ),
        Key(
            6.0,
            Even,
            Pose {
                box_y: -8.0,
                stretch: -0.12,
                lid: 95.0,
                face: [0.0, -8.0],
                eyes: Eyes::Dots,
                gape: 5.0,
                ..REST
            },
        ),
        Key(
            9.0,
            Even,
            Pose {
                box_y: -6.0,
                stretch: -0.05,
                lid: 100.0,
                face: [0.0, -6.0],
                eyes: Eyes::Dots,
                gape: 6.0,
                ..REST
            },
        ),
        Key(
            11.0,
            In,
            Pose {
                box_y: -11.0,
                stretch: -0.24,
                eyes: Eyes::Tight,
                ..REST
            },
        ),
        Key(
            13.0,
            Smooth,
            Pose {
                stretch: 0.08,
                ..REST
            },
        ),
        Key(
            15.0,
            Smooth,
            Pose {
                stretch: -0.09,
                open: 6.0,
                mouth: 14.0,
                smile: 4.0,
                mouth_x: -5.0,
                ..REST
            },
        ),
        Key(
            17.0,
            Smooth,
            Pose {
                stretch: 0.05,
                mouth: 18.0,
                smile: 4.0,
                mouth_x: 5.0,
                ..REST
            },
        ),
        Key(
            19.0,
            Smooth,
            Pose {
                stretch: -0.09,
                open: 6.0,
                mouth: 14.0,
                smile: 4.0,
                mouth_x: -5.0,
                ..REST
            },
        ),
        Key(
            21.0,
            Smooth,
            Pose {
                stretch: 0.05,
                mouth: 18.0,
                smile: 4.0,
                mouth_x: 5.0,
                ..REST
            },
        ),
        Key(
            23.0,
            Smooth,
            Pose {
                stretch: 0.1,
                open: 0.0,
                mouth: 16.0,
                smile: 3.0,
                ..REST
            },
        ),
        Key(
            25.0,
            Smooth,
            Pose {
                box_y: -4.0,
                stretch: -0.08,
                mouth: 32.0,
                smile: 18.0,
                ..REST
            },
        ),
        Key(30.0, Smooth, REST),
    ],
    prop: Prop::Apple,
    loose: true,
};

/// The face ducks out of the screen, peeks over its edge, and pops back.
pub(crate) static PEEKABOO: Routine = Routine {
    keys: &[
        Key(0.0, Smooth, REST),
        Key(
            2.0,
            Smooth,
            Pose {
                face: [0.0, -5.0],
                ..REST
            },
        ),
        Key(
            5.0,
            In,
            Pose {
                stretch: -0.05,
                face: [0.0, 74.0],
                ..REST
            },
        ),
        Key(
            10.0,
            Smooth,
            Pose {
                face: [0.0, 74.0],
                ..REST
            },
        ),
        Key(
            13.0,
            Out,
            Pose {
                face: [0.0, 40.0],
                eyes: Eyes::Dots,
                ..REST
            },
        ),
        Key(
            15.0,
            Smooth,
            Pose {
                face: [-13.0, 40.0],
                eyes: Eyes::Dots,
                ..REST
            },
        ),
        Key(
            18.0,
            Smooth,
            Pose {
                face: [13.0, 40.0],
                eyes: Eyes::Dots,
                ..REST
            },
        ),
        Key(
            20.0,
            In,
            Pose {
                box_y: -5.0,
                stretch: -0.09,
                face: [0.0, 74.0],
                eyes: Eyes::Dots,
                ..REST
            },
        ),
        Key(
            23.0,
            Out,
            Pose {
                stretch: 0.14,
                handle: [0.0, 6.0],
                face: [0.0, -8.0],
                mouth: 32.0,
                gape: 7.0,
                ..REST
            },
        ),
        Key(
            26.0,
            Smooth,
            Pose {
                stretch: -0.03,
                mouth: 32.0,
                gape: 7.0,
                ..REST
            },
        ),
        Key(29.0, Smooth, REST),
    ],
    prop: Prop::Nothing,
    loose: true,
};

/// Presses its button, and the screen warms up until the face is back.
pub(crate) static SWITCH_ON: Routine = Routine {
    keys: &[
        Key(0.0, Smooth, REST),
        Key(
            1.0,
            Hold,
            Pose {
                box_y: -6.0,
                stretch: -0.05,
                handle: [0.0, -22.0],
                screen: Screen::Off,
                ..REST
            },
        ),
        Key(
            5.0,
            Smooth,
            Pose {
                box_y: -6.0,
                stretch: -0.05,
                handle: [0.0, -22.0],
                screen: Screen::Off,
                ..REST
            },
        ),
        Key(
            6.0,
            Hold,
            Pose {
                box_y: -8.0,
                stretch: -0.09,
                handle: [0.0, -22.0],
                button: 0.55,
                screen: Screen::Off,
                ..REST
            },
        ),
        Key(
            7.0,
            Smooth,
            Pose {
                box_y: -8.0,
                stretch: -0.09,
                handle: [0.0, -22.0],
                button: 0.55,
                screen: Screen::Off,
                ..REST
            },
        ),
        Key(
            8.0,
            Hold,
            Pose {
                handle: [0.0, -18.0],
                button: 1.15,
                screen: Screen::Line,
                ..REST
            },
        ),
        Key(
            10.0,
            Even,
            Pose {
                handle: [0.0, -10.0],
                screen: Screen::Line,
                ..REST
            },
        ),
        Key(
            11.0,
            Hold,
            Pose {
                screen: Screen::Snow,
                ..REST
            },
        ),
        Key(
            15.0,
            Even,
            Pose {
                stretch: 0.02,
                screen: Screen::Snow,
                ..REST
            },
        ),
        Key(
            16.0,
            Hold,
            Pose {
                stretch: 0.04,
                open: 0.0,
                mouth: 14.0,
                smile: 0.0,
                ..REST
            },
        ),
        Key(
            18.0,
            Hold,
            Pose {
                stretch: 0.1,
                handle: [0.0, 5.0],
                eyes: Eyes::Dots,
                mouth: 14.0,
                smile: 2.0,
                ..REST
            },
        ),
        Key(
            21.0,
            Smooth,
            Pose {
                stretch: -0.05,
                open: 0.0,
                ..REST
            },
        ),
        Key(
            22.0,
            Smooth,
            Pose {
                stretch: 0.05,
                mouth: 32.0,
                gape: 7.0,
                ..REST
            },
        ),
        Key(26.0, Smooth, REST),
    ],
    prop: Prop::Nothing,
    loose: true,
};

/// The screen is a slate and the lid its clapper.
pub(crate) static CLAP_THE_SLATE: Routine = Routine {
    keys: &[
        Key(0.0, Smooth, REST),
        Key(
            2.0,
            Hold,
            Pose {
                screen: Screen::Slate,
                ..REST
            },
        ),
        Key(
            7.0,
            Out,
            Pose {
                box_turn: -4.0,
                stretch: 0.05,
                lid: 62.0,
                screen: Screen::Slate,
                ..REST
            },
        ),
        Key(
            11.0,
            Smooth,
            Pose {
                box_turn: -5.0,
                stretch: 0.06,
                lid: 66.0,
                screen: Screen::Slate,
                ..REST
            },
        ),
        Key(
            13.0,
            In,
            Pose {
                box_y: -8.0,
                stretch: -0.17,
                screen: Screen::Slate,
                ..REST
            },
        ),
        Key(
            15.0,
            Smooth,
            Pose {
                stretch: 0.05,
                screen: Screen::Slate,
                ..REST
            },
        ),
        Key(
            18.0,
            Smooth,
            Pose {
                screen: Screen::Slate,
                ..REST
            },
        ),
        Key(
            19.0,
            Hold,
            Pose {
                mouth: 32.0,
                gape: 7.0,
                ..REST
            },
        ),
        Key(24.0, Smooth, REST),
    ],
    prop: Prop::Clap,
    loose: true,
};

/// Counts 3, 2, 1 on its screen as a film leader, then hops.
pub(crate) static FILM_LEADER: Routine = Routine {
    keys: &[
        Key(0.0, Smooth, REST),
        Key(
            1.0,
            Hold,
            Pose {
                screen: Screen::Leader,
                ..REST
            },
        ),
        Key(
            3.0,
            Even,
            Pose {
                stretch: 0.03,
                screen: Screen::Leader,
                ..REST
            },
        ),
        Key(
            12.0,
            Even,
            Pose {
                screen: Screen::Leader,
                ..REST
            },
        ),
        Key(
            13.0,
            Hold,
            Pose {
                box_y: -4.0,
                stretch: -0.09,
                screen: Screen::Leader,
                ..REST
            },
        ),
        Key(
            15.0,
            Even,
            Pose {
                stretch: 0.03,
                screen: Screen::Leader,
                ..REST
            },
        ),
        Key(
            24.0,
            Even,
            Pose {
                screen: Screen::Leader,
                ..REST
            },
        ),
        Key(
            25.0,
            Hold,
            Pose {
                box_y: -4.0,
                stretch: -0.09,
                screen: Screen::Leader,
                ..REST
            },
        ),
        Key(
            27.0,
            Even,
            Pose {
                stretch: 0.03,
                screen: Screen::Leader,
                ..REST
            },
        ),
        Key(
            36.0,
            Even,
            Pose {
                screen: Screen::Leader,
                ..REST
            },
        ),
        Key(
            37.0,
            Hold,
            Pose {
                box_y: -10.0,
                stretch: -0.17,
                ..REST
            },
        ),
        Key(
            38.0,
            Even,
            Pose {
                y: 10.0,
                box_y: 5.0,
                stretch: 0.17,
                ..REST
            },
        ),
        Key(
            41.0,
            Out,
            Pose {
                y: 46.0,
                box_y: -4.0,
                mouth: 32.0,
                gape: 7.0,
                ..REST
            },
        ),
        Key(
            44.0,
            In,
            Pose {
                stretch: 0.12,
                ..REST
            },
        ),
        Key(
            45.0,
            Even,
            Pose {
                box_y: -10.0,
                stretch: -0.24,
                ..REST
            },
        ),
        Key(49.0, Smooth, REST),
    ],
    prop: Prop::Nothing,
    loose: true,
};
