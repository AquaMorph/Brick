//! The messages between the program and a pad (CL2 to CL4): a type and what
//! it carries, in 32 bytes at most, which is what a raw HID report holds too.

/// The version of the messages this program speaks (CL2).
pub const VERSION: u8 = 1;
/// The longest message either side sends (CL2).
#[cfg(any(target_os = "linux", test))]
pub const MAX: usize = 32;

const HELLO: u8 = 0x01;
const STATE: u8 = 0x02;
const BYE: u8 = 0x03;
const PAD_HELLO: u8 = 0x81;
const ACTION: u8 = 0x82;
const PAD_BRIGHTNESS: u8 = 0x83;

const CAPTURING: u8 = 1 << 0;
const EMERGENCY: u8 = 1 << 1;
const NUMBER: u8 = 1 << 2;

const PLUGGED_IN: u8 = 1 << 0;

/// What a pad shows of the program (CL3).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct State {
    /// The tab shown, from 1 for Direct to 7 for Export, or 0 while no
    /// project is open.
    pub tab: u8,
    /// Whether the camera is taking pictures, so the pad is dark.
    pub capturing: bool,
    /// Whether an emergency stop holds the rig (MC16).
    pub emergency: bool,
    /// Whether a number field has the keyboard (K11).
    pub number: bool,
    /// How bright its lights are, in percent, or none to leave them.
    pub brightness: Option<u8>,
}

/// A key of the pad that runs something in the program, as it is pressed or
/// let go (CL4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Action {
    pub number: u16,
    pub pressed: bool,
}

/// How full a pad's battery is (CL7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Battery {
    pub percent: u8,
    /// Whether a cable powers the pad, so the battery does not run down.
    pub plugged_in: bool,
}

/// What a pad says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FromPad {
    /// Its answer to [`hello`], with the version it speaks, and its battery
    /// unless its firmware is from before it said so.
    Hello(u8, Option<Battery>),
    Action(Action),
    /// How bright its lights are now, in percent, as the user set it there.
    Brightness(u8),
}

impl FromPad {
    /// Reads a message. One of a type this version does not know, or too
    /// short for its type, is passed over, and so are bytes a later version
    /// adds at the end (CL2).
    pub fn read(message: &[u8]) -> Option<FromPad> {
        match *message {
            [PAD_HELLO, version, ref rest @ ..] => {
                Some(FromPad::Hello(version, Battery::read(rest)))
            }
            [ACTION, low, high, pressed, ..] => Some(FromPad::Action(Action {
                number: u16::from_le_bytes([low, high]),
                pressed: pressed != 0,
            })),
            [PAD_BRIGHTNESS, percent, ..] => Some(FromPad::Brightness(percent.min(100))),
            _ => None,
        }
    }
}

impl Battery {
    /// Reads what follows the version in a pad's hello. The percentage is one
    /// more than it is, as the zeros after a message in a raw HID report must
    /// say nothing.
    fn read(rest: &[u8]) -> Option<Battery> {
        let [said, power, ..] = *rest else {
            return None;
        };
        Some(Battery {
            percent: said.checked_sub(1)?.min(100),
            plugged_in: power & PLUGGED_IN != 0,
        })
    }
}

/// The program's first message, which asks the pad who it is.
pub fn hello() -> [u8; 2] {
    [HELLO, VERSION]
}

/// The program's last message, as it closes the link.
pub fn bye() -> [u8; 1] {
    [BYE]
}

impl State {
    pub fn message(self) -> [u8; 4] {
        let mut flags = 0;
        if self.capturing {
            flags |= CAPTURING;
        }
        if self.emergency {
            flags |= EMERGENCY;
        }
        if self.number {
            flags |= NUMBER;
        }
        // One more than the percentage, as the zeros after a message in a raw
        // HID report must say nothing.
        let brightness = self.brightness.map_or(0, |percent| percent.min(100) + 1);
        [STATE, self.tab, flags, brightness]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bytes themselves, since pads people have flashed keep sending and
    /// reading them.
    #[test]
    fn the_messages_never_change() {
        assert_eq!(hello(), [0x01, 1]);
        assert_eq!(bye(), [0x03]);
        let mut state = State {
            tab: 6,
            capturing: true,
            emergency: false,
            number: false,
            brightness: None,
        };
        assert_eq!(state.message(), [0x02, 6, 0b01, 0]);
        state.emergency = true;
        state.capturing = false;
        assert_eq!(state.message(), [0x02, 6, 0b10, 0]);
        state.number = true;
        assert_eq!(state.message(), [0x02, 6, 0b110, 0]);
        for (percent, said) in [(0, 1), (100, 101), (255, 101)] {
            state.brightness = Some(percent);
            assert_eq!(state.message(), [0x02, 6, 0b110, said]);
        }
        assert_eq!(State::default().message(), [0x02, 0, 0, 0]);

        let hello = |battery| Some(FromPad::Hello(1, battery));
        let battery = |percent, plugged_in| {
            hello(Some(Battery {
                percent,
                plugged_in,
            }))
        };
        assert_eq!(FromPad::read(&[0x81, 1]), hello(None));
        assert_eq!(FromPad::read(&[0x81, 1, 0, 0, 0]), hello(None));
        assert_eq!(FromPad::read(&[0x81, 1, 1, 0]), battery(0, false));
        assert_eq!(FromPad::read(&[0x81, 1, 101, 1]), battery(100, true));
        assert_eq!(FromPad::read(&[0x81, 1, 255, 0]), battery(100, false));
        let action = |number, pressed| Some(FromPad::Action(Action { number, pressed }));
        assert_eq!(FromPad::read(&[0x82, 0x28, 0, 1]), action(0x28, true));
        assert_eq!(FromPad::read(&[0x82, 0x01, 0x02, 0]), action(0x201, false));
        assert_eq!(FromPad::read(&[0x83, 40, 0]), Some(FromPad::Brightness(40)));
    }

    #[test]
    fn what_is_not_known_is_passed_over() {
        for message in [
            &[][..],
            &[0x81],
            &[0x82, 0x28, 0],
            &[0x84, 1, 2, 3],
            // What the program sent, sent back.
            &hello(),
            &[0xff; MAX],
        ] {
            assert_eq!(FromPad::read(message), None, "{message:?}");
        }
        // More than this version knows of.
        let battery = Battery {
            percent: 8,
            plugged_in: true,
        };
        assert_eq!(
            FromPad::read(&[0x81, 2, 9, 0xff, 9]),
            Some(FromPad::Hello(2, Some(battery)))
        );
    }
}
