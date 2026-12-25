//! Buddy animated pose to pose, for the surprises it does on the title card
//! (F16). The logo (`icon.rs`) is taken apart into a box, a lid, a handle,
//! two feet, a face, and buttons, which a [`Pose`] places, and [`acts`] has
//! the key poses of each act. At [`REST`] the parts are the logo's own
//! shapes, where every act starts and ends.

#[rustfmt::skip]
pub(crate) mod acts;
mod draw;

pub(crate) use draw::{Colors, draw};

/// Drawings a second the key poses are timed at. Shown at another rate, the
/// acts take as long.
pub(crate) const KEY_RATE: f64 = 12.0;

/// How far an act may reach around the logo's bounds, in units of Buddy's
/// drawing: above, to each side, and below. The places Buddy stands leave
/// this much room, and nothing is drawn outside it.
pub(crate) const ROOM: [f32; 3] = [77.0, 32.0, 3.0];

/// What Buddy's eyes look like.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Eyes {
    /// Arcs, as the logo's: `open` high, and flat when closed.
    Arcs,
    Dots,
    Hearts,
    Spirals,
    Crosses,
    /// Squeezed shut.
    Tight,
}

/// What Buddy's screen shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Screen {
    Face,
    Off,
    /// Warming up, from a line to a band.
    Line,
    /// The snow of a screen without a signal.
    Snow,
    Slate,
    /// A film leader's 3, 2, 1.
    Leader,
}

/// Where Buddy's parts are, in units of its drawing and degrees, clockwise.
/// Each number is 0 at [`REST`] unless it says how the logo has it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Pose {
    /// All of Buddy: across, up, turned, and the point it turns about.
    pub x: f32,
    pub y: f32,
    pub turn: f32,
    pub pivot: [f32; 2],
    /// The box over its feet: across, up, turned, stretched (or squashed,
    /// below 0), and how far its top leans.
    pub box_x: f32,
    pub box_y: f32,
    pub box_turn: f32,
    pub stretch: f32,
    pub lean: f32,
    /// How far back the box's sides go, across and up, which is the way it
    /// faces, and how much of that the feet follow, from 0 to 1.
    pub depth: [f32; 2],
    pub step: f32,
    /// The feet, left and right: up and turned.
    pub feet_up: [f32; 2],
    pub feet_turn: [f32; 2],
    /// The handle's top: across and up.
    pub handle: [f32; 2],
    /// How far the lid is open.
    pub lid: f32,
    /// How large the upper button is, 1 in the logo.
    pub button: f32,
    pub screen: Screen,
    /// The face on the screen: across and down.
    pub face: [f32; 2],
    pub eyes: Eyes,
    /// How high arcs are, how much less the right eye's is, how much the
    /// eyes slant to a frown, and how large other eyes are.
    pub open: f32,
    pub wink: f32,
    pub slant: f32,
    pub eye_size: f32,
    /// The mouth: how wide, how far it curves, how far open, and across.
    pub mouth: f32,
    pub smile: f32,
    pub gape: f32,
    pub mouth_x: f32,
}

/// Buddy standing as in the logo.
pub(crate) const REST: Pose = Pose {
    x: 0.0,
    y: 0.0,
    turn: 0.0,
    pivot: [120.0, 228.0],
    box_x: 0.0,
    box_y: 0.0,
    box_turn: 0.0,
    stretch: 0.0,
    lean: 0.0,
    depth: [36.0, 26.0],
    step: 0.0,
    feet_up: [0.0; 2],
    feet_turn: [0.0; 2],
    handle: [0.0; 2],
    lid: 0.0,
    button: 1.0,
    screen: Screen::Face,
    face: [0.0; 2],
    eyes: Eyes::Arcs,
    open: 13.0,
    wink: 0.0,
    slant: 0.0,
    eye_size: 1.0,
    mouth: 26.0,
    smile: 13.0,
    gape: 0.0,
    mouth_x: 0.0,
};

impl Pose {
    /// The pose `t` of the way to `to`, with this one's eyes and screen.
    fn toward(&self, to: &Pose, t: f32) -> Pose {
        let mix = |a: f32, b: f32| a + (b - a) * t;
        let pair = |a: [f32; 2], b: [f32; 2]| [mix(a[0], b[0]), mix(a[1], b[1])];
        Pose {
            x: mix(self.x, to.x),
            y: mix(self.y, to.y),
            turn: mix(self.turn, to.turn),
            pivot: pair(self.pivot, to.pivot),
            box_x: mix(self.box_x, to.box_x),
            box_y: mix(self.box_y, to.box_y),
            box_turn: mix(self.box_turn, to.box_turn),
            stretch: mix(self.stretch, to.stretch),
            lean: mix(self.lean, to.lean),
            depth: pair(self.depth, to.depth),
            step: mix(self.step, to.step),
            feet_up: pair(self.feet_up, to.feet_up),
            feet_turn: pair(self.feet_turn, to.feet_turn),
            handle: pair(self.handle, to.handle),
            lid: mix(self.lid, to.lid),
            button: mix(self.button, to.button),
            screen: self.screen,
            face: pair(self.face, to.face),
            eyes: self.eyes,
            open: mix(self.open, to.open),
            wink: mix(self.wink, to.wink),
            slant: mix(self.slant, to.slant),
            eye_size: mix(self.eye_size, to.eye_size),
            mouth: mix(self.mouth, to.mouth),
            smile: mix(self.smile, to.smile),
            gape: mix(self.gape, to.gape),
            mouth_x: mix(self.mouth_x, to.mouth_x),
        }
    }
}

/// How Buddy gets from the key pose before to a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ease {
    /// Held, then popped to.
    Hold,
    Even,
    /// Speeding up, as a fall does.
    In,
    /// Slowing down, as a leap does.
    Out,
    Smooth,
}

/// A key pose: the drawing it is on, at [`KEY_RATE`], and how Buddy gets
/// there.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Key(pub f32, pub Ease, pub Pose);

/// Things that share the stage with Buddy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Prop {
    Nothing,
    Glint,
    Hearts,
    Snores,
    Balloon,
    Apple,
    Clap,
}

/// An act done pose to pose.
#[derive(Debug)]
pub(crate) struct Routine {
    pub keys: &'static [Key],
    pub prop: Prop,
    /// Whether the handle trails behind the box and swings after it stops.
    pub loose: bool,
}

/// Drawings before the end of an act over which the handle comes to rest.
const SETTLE: f32 = 6.0;

impl Routine {
    /// The drawing at [`KEY_RATE`] the act ends on, back at [`REST`].
    fn end(&self) -> f32 {
        self.keys.last().map_or(0.0, |key| key.0)
    }

    /// Seconds the act takes.
    pub fn seconds(&self) -> f64 {
        f64::from(self.end()) / KEY_RATE
    }

    /// Buddy `at` drawings into the act.
    pub fn pose(&self, at: f32) -> Pose {
        if at <= 0.0 || at >= self.end() {
            return REST;
        }
        let mut pose = self.key_pose(at);
        if self.loose {
            let swing = self.swing(at);
            pose.handle = [pose.handle[0] + swing[0], pose.handle[1] + swing[1]];
        }
        pose
    }

    /// The pose `at` drawings in, between the key poses around it.
    fn key_pose(&self, at: f32) -> Pose {
        let next = self.keys.partition_point(|key| key.0 <= at);
        let Some(Key(from, _, pose)) = next.checked_sub(1).map(|n| self.keys[n]) else {
            return REST;
        };
        let Some(Key(to, ease, goal)) = self.keys.get(next) else {
            return pose;
        };
        let t = (at - from) / (to - from);
        let t = match ease {
            Ease::Hold => return pose,
            Ease::Even => t,
            Ease::In => t * t,
            Ease::Out => 1.0 - (1.0 - t) * (1.0 - t),
            Ease::Smooth => t * t * (3.0 - 2.0 * t),
        };
        pose.toward(goal, t)
    }

    /// How far the handle swings, across and up, `at` drawings in: a spring
    /// pulled by the top of the box, so no key pose has to spell it out.
    fn swing(&self, at: f32) -> [f32; 2] {
        let lid = |n: usize| draw::lid_top(&self.key_pose(n as f32));
        let (mut from, mut speed) = (lid(0), [0.0f32; 2]);
        let (mut swing, mut push, mut last) = ([0.0f32; 2], [0.0f32; 2], [0.0f32; 2]);
        for n in 1..=at.ceil() as usize {
            let to = lid(n);
            last = swing;
            for (axis, [keep, stiff, drag, most]) in
                [[0.55, 0.55, 0.3, 16.0], [0.5, 0.6, 0.22, 9.0]]
                    .into_iter()
                    .enumerate()
            {
                let moved = to[axis] - from[axis];
                push[axis] = push[axis] * keep - swing[axis] * stiff - (moved - speed[axis]) * drag;
                swing[axis] = (swing[axis] + push[axis]).clamp(-most, most);
                speed[axis] = moved;
            }
            from = to;
        }
        let along = 1.0 - (at.ceil() - at);
        let rest = ((self.end() - at) / SETTLE).clamp(0.0, 1.0);
        let part = |axis: usize| (last[axis] + (swing[axis] - last[axis]) * along) * rest;
        // The drawing's y axis points down.
        [part(0), -part(1)]
    }
}

#[cfg(test)]
mod tests;

/// The acts as the website reads them.
#[cfg(test)]
pub(crate) mod website;
