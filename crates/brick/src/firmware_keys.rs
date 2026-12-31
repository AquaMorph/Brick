//! The keys controller firmware sends (K10): one for each command, held with
//! Ctrl, Alt, and Shift, which the user cannot change, so firmware such as
//! QMK or ZMK runs a command whatever its shortcuts are set to.
//!
//! Commands that do the same on different tabs share a key, so a controller
//! plays or steps without knowing which tab is shown.
//!
//! A pad linked to the program says which key it is by its number rather than
//! typing it (CL4).
//!
//! A key never changes once released: controllers people have flashed send
//! it. New commands get a key of their own. `firmware/keys/` names the keys
//! for firmware, which the tests compare with this list.

use eframe::egui::{Event, InputState, Key, Modifiers};

use crate::app::Tab;
use crate::keymap::{Command, Shortcut};
use brick_project::Mouth;

/// A key firmware sends, and what it runs.
#[derive(Debug, PartialEq, Eq)]
pub struct FirmwareKey {
    /// Its name in `firmware/keys/`, after `BRICK_`.
    name: &'static str,
    /// The key by its place on a US keyboard, as firmware names keys.
    key: Key,
    /// The commands it runs, at most one of which works at a time.
    pub commands: &'static [Command],
}

const fn key(name: &'static str, key: Key, commands: &'static [Command]) -> FirmwareKey {
    FirmwareKey {
        name,
        key,
        commands,
    }
}

/// The key that captures, and the one that returns to live view, which
/// answer a dialog as Enter and Escape do.
const CAPTURE: Key = Key::Enter;
const LIVE: Key = Key::Slash;

/// Left out are keys desktops use with Ctrl, Alt, and Shift: R, which records
/// the screen on GNOME, the arrows, Delete, Page Up and Page Down, and F1 to
/// F12. So are F21 to F24, which macOS does not have.
static KEYS: [FirmwareKey; 61] = [
    // On every tab.
    key("EMERGENCY_STOP", Key::E, &[Command::EmergencyStop]),
    key("TAB_DIRECT", Key::F13, &[Command::Tab(Tab::Direct)]),
    key("TAB_AUDIO", Key::F14, &[Command::Tab(Tab::Audio)]),
    key("TAB_LIGHTING", Key::F15, &[Command::Tab(Tab::Lighting)]),
    key(
        "TAB_CINEMATOGRAPHY",
        Key::F16,
        &[Command::Tab(Tab::Cinematography)],
    ),
    key("TAB_MOCO", Key::F17, &[Command::Tab(Tab::Moco)]),
    key("TAB_ANIMATION", Key::F18, &[Command::Tab(Tab::Animation)]),
    key("TAB_EXPORT", Key::F19, &[Command::Tab(Tab::Export)]),
    key("NEXT_TAB", Key::Backslash, &[Command::NextTab]),
    key("PREVIOUS_TAB", Key::Backtick, &[Command::PreviousTab]),
    key("NEW_PROJECT", Key::F, &[Command::NewProject]),
    key("OPEN_PROJECT", Key::I, &[Command::OpenProject]),
    key("SAVE_PROJECT_AS", Key::S, &[Command::SaveProjectAs]),
    key("CLOSE_PROJECT", Key::W, &[Command::CloseProject]),
    key("SETTINGS", Key::F20, &[Command::Settings]),
    key("QUIT", Key::Q, &[Command::Quit]),
    // On whichever tab is shown.
    key(
        "PLAY",
        Key::Space,
        &[
            Command::PlayAudio,
            Command::PlayLighting,
            Command::PlayMoco,
            Command::PlayStop,
            Command::ExportPlay,
        ],
    ),
    key(
        "FIRST_FRAME",
        Key::Home,
        &[
            Command::AudioFirst,
            Command::LightingFirst,
            Command::MocoFirst,
            Command::First,
            Command::ExportFirst,
        ],
    ),
    key(
        "PREVIOUS_FRAME",
        Key::Comma,
        &[
            Command::AudioPrevious,
            Command::LightingPrevious,
            Command::MocoPrevious,
            Command::Previous,
            Command::ExportPrevious,
        ],
    ),
    key(
        "NEXT_FRAME",
        Key::Period,
        &[
            Command::AudioNext,
            Command::LightingNext,
            Command::MocoNext,
            Command::Next,
            Command::ExportNext,
        ],
    ),
    key(
        "LAST_FRAME",
        Key::End,
        &[
            Command::AudioLast,
            Command::LightingLast,
            Command::MocoLast,
            Command::Last,
            Command::ExportLast,
        ],
    ),
    key(
        "LIVE_OR_DESELECT",
        LIVE,
        &[
            Command::AudioDeselect,
            Command::LightingDeselect,
            Command::MocoDeselect,
            Command::Live,
        ],
    ),
    key(
        "REMOVE",
        Key::Z,
        &[
            Command::AudioRemove,
            Command::LightingRemove,
            Command::MocoRemove,
            Command::Remove,
        ],
    ),
    key(
        "UNDO",
        Key::U,
        &[
            Command::AudioUndo,
            Command::LightingUndo,
            Command::MocoUndo,
            Command::Undo,
        ],
    ),
    key(
        "REDO",
        Key::Y,
        &[
            Command::AudioRedo,
            Command::LightingRedo,
            Command::MocoRedo,
            Command::Redo,
        ],
    ),
    key(
        "XSHEET",
        Key::X,
        &[
            Command::AudioXSheet,
            Command::LightingXSheet,
            Command::MocoXSheet,
            Command::XSheet,
        ],
    ),
    key(
        "NOTES",
        Key::N,
        &[
            Command::AudioNotes,
            Command::LightingNotes,
            Command::CinematographyNotes,
            Command::MocoNotes,
            Command::Notes,
        ],
    ),
    key(
        "CAPTURE",
        CAPTURE,
        &[Command::CaptureTestShot, Command::Capture],
    ),
    // On the Lighting, MOCO, Audio, and Animation tabs.
    key(
        "ADD_KEY",
        Key::K,
        &[Command::LightingAddKey, Command::MocoAddKey],
    ),
    key(
        "KEY_ALL_MOTORS",
        Key::J,
        &[Command::MocoKeyAll, Command::ResetOnion],
    ),
    key(
        "SELECT_ALL_KEYS",
        Key::A,
        &[
            Command::LightingSelectAll,
            Command::MocoSelectAll,
            Command::Drawings,
        ],
    ),
    key(
        "PREVIOUS_KEY",
        Key::OpenBracket,
        &[
            Command::LightingPreviousKey,
            Command::MocoPreviousKey,
            Command::FainterOnion,
        ],
    ),
    key(
        "NEXT_KEY",
        Key::CloseBracket,
        &[
            Command::LightingNextKey,
            Command::MocoNextKey,
            Command::StrongerOnion,
        ],
    ),
    key(
        "MOVE_EARLIER",
        Key::Semicolon,
        &[
            Command::AudioEarlier,
            Command::LightingEarlier,
            Command::MocoEarlier,
            Command::ShorterHold,
        ],
    ),
    key(
        "MOVE_LATER",
        Key::Quote,
        &[
            Command::AudioLater,
            Command::LightingLater,
            Command::MocoLater,
            Command::LongerHold,
        ],
    ),
    key(
        "UP",
        Key::Equals,
        &[
            Command::AudioPreviousCharacter,
            Command::MocoIncrease,
            Command::MoreLastFrames,
        ],
    ),
    key(
        "DOWN",
        Key::Minus,
        &[
            Command::AudioNextCharacter,
            Command::MocoDecrease,
            Command::FewerLastFrames,
        ],
    ),
    key(
        "OVERLAY",
        Key::O,
        &[
            Command::AudioLaneAbove,
            Command::LightingLaneAbove,
            Command::MocoLaneAbove,
            Command::Overlay,
        ],
    ),
    key(
        "GUIDES",
        Key::G,
        &[
            Command::AudioLaneBelow,
            Command::LightingLaneBelow,
            Command::MocoLaneBelow,
            Command::Guides,
        ],
    ),
    // The digits: a mouth on the Audio tab, or how many frames to capture on
    // the Animation tab.
    key("DIGIT_1", Key::Num1, &[Command::AudioMouth(Mouth::Ai)]),
    key(
        "DIGIT_2",
        Key::Num2,
        &[Command::AudioMouth(Mouth::E), Command::CaptureFrames(2)],
    ),
    key(
        "DIGIT_3",
        Key::Num3,
        &[Command::AudioMouth(Mouth::O), Command::CaptureFrames(3)],
    ),
    key(
        "DIGIT_4",
        Key::Num4,
        &[Command::AudioMouth(Mouth::U), Command::CaptureFrames(4)],
    ),
    key(
        "DIGIT_5",
        Key::Num5,
        &[
            Command::AudioMouth(Mouth::Consonant),
            Command::CaptureFrames(5),
        ],
    ),
    key(
        "DIGIT_6",
        Key::Num6,
        &[Command::AudioMouth(Mouth::Fv), Command::CaptureFrames(6)],
    ),
    key(
        "DIGIT_7",
        Key::Num7,
        &[Command::AudioMouth(Mouth::L), Command::CaptureFrames(7)],
    ),
    key(
        "DIGIT_8",
        Key::Num8,
        &[Command::AudioMouth(Mouth::Mbp), Command::CaptureFrames(8)],
    ),
    key(
        "DIGIT_9",
        Key::Num9,
        &[Command::AudioMouth(Mouth::Wq), Command::CaptureFrames(9)],
    ),
    key(
        "DIGIT_0",
        Key::Num0,
        &[Command::AudioMouth(Mouth::Rest), Command::CaptureFrames(10)],
    ),
    // On the Animation tab.
    key("CAPTURE_COUNT", Key::C, &[Command::CaptureCustom]),
    key("REMOVE_PREVIOUS", Key::B, &[Command::RemovePrevious]),
    key("REPLACE", Key::P, &[Command::MocoMoveRig, Command::Replace]),
    key("LOOP", Key::L, &[Command::Loop]),
    key("LAST_FRAMES", Key::Backspace, &[Command::LastFrames]),
    key("HIGH_RES", Key::H, &[Command::HighRes]),
    key("TIMELINE", Key::T, &[Command::Timeline]),
    // The number pad's plus, as the one beside Backspace is Key::Equals.
    key("WIDER_FRAMES", Key::Plus, &[Command::WiderFrames]),
    key("NARROWER_FRAMES", Key::Insert, &[Command::NarrowerFrames]),
    key("REFERENCE", Key::V, &[Command::Reference]),
    key("DRAWING", Key::D, &[Command::Drawing]),
    key("MUTE", Key::M, &[Command::Mute]),
];

impl FirmwareKey {
    /// The key of the action a linked pad runs by `number`, which is the
    /// key's place on a USB keyboard (CL4).
    pub fn of_action(number: u16) -> Option<&'static FirmwareKey> {
        KEYS.iter().find(|key| key.number() == Some(number))
    }

    /// The key's usage in the USB HID keyboard page.
    fn number(&self) -> Option<u16> {
        Some(match self.key {
            Key::Num0 => 0x27,
            Key::Enter => 0x28,
            Key::Backspace => 0x2a,
            Key::Space => 0x2c,
            Key::Minus => 0x2d,
            Key::Equals => 0x2e,
            Key::OpenBracket => 0x2f,
            Key::CloseBracket => 0x30,
            Key::Backslash => 0x31,
            Key::Semicolon => 0x33,
            Key::Quote => 0x34,
            Key::Backtick => 0x35,
            Key::Comma => 0x36,
            Key::Period => 0x37,
            Key::Slash => 0x38,
            Key::Insert => 0x49,
            Key::Home => 0x4a,
            Key::End => 0x4d,
            Key::Plus => 0x57,
            key => {
                // In order, each from the first of its run.
                let runs = [
                    (Key::A, Key::Z, 0x04),
                    (Key::Num1, Key::Num9, 0x1e),
                    (Key::F13, Key::F20, 0x68),
                ];
                let (first, _, usage) = runs
                    .into_iter()
                    .find(|(first, last, _)| (*first..=*last).contains(&key))?;
                usage + (key as u16 - first as u16)
            }
        })
    }

    /// The press, or the letting go, of the key, as if it was typed.
    pub fn event(&self, pressed: bool) -> Event {
        Event::Key {
            key: self.key,
            physical_key: Some(self.key),
            pressed,
            repeat: false,
            modifiers: MODIFIERS,
        }
    }

    /// The key as a shortcut.
    pub fn shortcut(&self) -> Shortcut {
        let mut shortcut = Shortcut::key(self.key).with_alt().with_shift();
        shortcut.command = !cfg!(target_os = "macos");
        shortcut.ctrl = cfg!(target_os = "macos");
        shortcut
    }
}

/// The firmware key a key press is. Keys are read by their place on the
/// keyboard, so the computer's keyboard layout never matters: firmware sends
/// places, not letters.
pub fn pressed(
    key: Key,
    physical_key: Option<Key>,
    modifiers: Modifiers,
) -> Option<&'static FirmwareKey> {
    // Ctrl rather than Cmd on macOS too, so the same firmware works on
    // every platform.
    let held = modifiers.ctrl && modifiers.alt && modifiers.shift && !modifiers.mac_cmd;
    let place = physical_key.unwrap_or(key);
    KEYS.iter().find(|firmware| held && firmware.key == place)
}

/// Whether `event` presses a firmware key.
pub fn is_press(event: &Event) -> bool {
    matches!(
        event,
        Event::Key { key, physical_key, pressed: true, modifiers, .. }
            if pressed(*key, *physical_key, *modifiers).is_some()
    )
}

/// The firmware key that runs `command`.
pub fn of(command: Command) -> Option<&'static FirmwareKey> {
    KEYS.iter()
        .find(|firmware| firmware.commands.contains(&command))
}

/// Whether `shortcut` holds a firmware key, so it cannot be given to a
/// command (K4).
pub fn reserves(shortcut: Shortcut) -> bool {
    KEYS.iter().any(|firmware| {
        let own = firmware.shortcut();
        (own.command, own.ctrl, own.alt, own.shift)
            == (
                shortcut.command,
                shortcut.ctrl,
                shortcut.alt,
                shortcut.shift,
            )
            && shortcut.keys().any(|key| key == firmware.key)
    })
}

/// Takes the firmware keys no command took out of `input`, so they never edit
/// a text field, which has shortcuts such as Ctrl+H of its own. In a dialog,
/// the ones that capture and return to live view answer it as Enter and
/// Escape do.
pub fn take_unused(input: &mut InputState, dialog: bool) {
    input.events.retain_mut(|event| {
        let Event::Key {
            key,
            physical_key,
            pressed: true,
            modifiers,
            ..
        } = event
        else {
            return true;
        };
        let Some(firmware) = pressed(*key, *physical_key, *modifiers) else {
            return true;
        };
        let answer = match firmware.key {
            CAPTURE => Key::Enter,
            LIVE => Key::Escape,
            _ => return false,
        };
        *key = answer;
        *physical_key = Some(answer);
        *modifiers = Modifiers::NONE;
        dialog
    });
}

/// What is held with every key.
pub const MODIFIERS: Modifiers = Modifiers {
    alt: true,
    ctrl: true,
    shift: true,
    mac_cmd: false,
    command: !cfg!(target_os = "macos"),
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keymap::Keymap;

    #[test]
    fn every_command_has_one_key() {
        for command in Command::ALL {
            let count = KEYS
                .iter()
                .filter(|k| k.commands.contains(&command))
                .count();
            assert_eq!(count, 1, "{command:?}");
        }
        for (i, one) in KEYS.iter().enumerate() {
            for other in &KEYS[i + 1..] {
                assert_ne!(one.key, other.key);
                assert_ne!(one.name, other.name);
            }
            // Never two that work at the same time.
            for (j, command) in one.commands.iter().enumerate() {
                for other in &one.commands[j + 1..] {
                    assert_ne!(command.group(), other.group(), "{}", one.name);
                    assert!(!command.group().everywhere() && !other.group().everywhere());
                }
            }
        }
    }

    #[test]
    fn keys_are_read_by_their_place_with_every_modifier() {
        let undo = of(Command::Undo);
        // A keyboard layout with another letter there, or F13 as Linux
        // names it.
        assert_eq!(pressed(Key::G, Some(Key::U), MODIFIERS), undo);
        assert_eq!(pressed(Key::U, None, MODIFIERS), undo);
        for modifiers in [
            Modifiers::NONE,
            Modifiers {
                shift: false,
                ..MODIFIERS
            },
            Modifiers {
                mac_cmd: true,
                ..MODIFIERS
            },
        ] {
            assert_eq!(pressed(Key::U, None, modifiers), None);
        }
        assert_eq!(pressed(Key::R, None, MODIFIERS), None);
    }

    /// CL4: every key has a number, the one its place has on a USB keyboard.
    #[test]
    fn every_key_is_an_action() {
        for key in &KEYS {
            let number = key.number().unwrap();
            assert_eq!(FirmwareKey::of_action(number), Some(key));
        }
        for (number, command) in [
            (0x08, Command::EmergencyStop),
            (0x1d, Command::Remove),
            (0x1f, Command::CaptureFrames(2)),
            (0x26, Command::CaptureFrames(9)),
            (0x27, Command::CaptureFrames(10)),
            (0x28, Command::Capture),
            (0x68, Command::Tab(Tab::Direct)),
            (0x6f, Command::Settings),
        ] {
            assert_eq!(FirmwareKey::of_action(number), of(command), "{number:#x}");
        }
        // R, F12, and what no version knows yet.
        for number in [0, 0x15, 0x45, 0x100, u16::MAX] {
            assert_eq!(FirmwareKey::of_action(number), None);
        }
    }

    #[test]
    fn no_default_is_reserved() {
        let keymap = Keymap::default();
        for command in Command::ALL {
            assert!(!keymap.get(command).iter().any(|s| reserves(*s)));
        }
    }

    /// What ZMK and QMK call a key.
    fn names(key: Key) -> (String, String) {
        let (zmk, qmk) = match key {
            Key::Enter => ("RET", "ENT"),
            Key::Backspace => ("BSPC", "BSPC"),
            Key::Space => ("SPACE", "SPC"),
            Key::Home => ("HOME", "HOME"),
            Key::End => ("END", "END"),
            Key::Comma => ("COMMA", "COMM"),
            Key::Period => ("DOT", "DOT"),
            Key::Slash => ("SLASH", "SLSH"),
            Key::OpenBracket => ("LBKT", "LBRC"),
            Key::CloseBracket => ("RBKT", "RBRC"),
            Key::Backslash => ("BSLH", "BSLS"),
            Key::Backtick => ("GRAVE", "GRV"),
            Key::Semicolon => ("SEMI", "SCLN"),
            Key::Quote => ("SQT", "QUOT"),
            Key::Equals => ("EQUAL", "EQL"),
            Key::Minus => ("MINUS", "MINS"),
            Key::Plus => ("KP_PLUS", "PPLS"),
            Key::Insert => ("INS", "INS"),
            // Letters, digits, and F13 to F20.
            _ => {
                let name = key.name();
                let digit = name.as_bytes()[0].is_ascii_digit();
                let zmk = if digit {
                    format!("N{name}")
                } else {
                    name.to_owned()
                };
                return (zmk, format!("KC_{name}"));
            }
        };
        (zmk.to_owned(), format!("KC_{qmk}"))
    }

    /// The names and keys a header defines, in order.
    fn defined(header: &str) -> Vec<(&str, &str)> {
        header
            .lines()
            .filter_map(|line| line.strip_prefix("#define BRICK_"))
            .filter_map(|line| line.split_once(' '))
            .map(|(name, key)| (name, key.trim()))
            .collect()
    }

    #[test]
    fn the_firmware_headers_name_every_key() {
        let zmk = defined(include_str!("../../../firmware/keys/brick_zmk.h"));
        let qmk = defined(include_str!("../../../firmware/keys/brick_qmk.h"));
        assert_eq!((zmk.len(), qmk.len()), (KEYS.len(), KEYS.len()));
        for ((key, zmk), qmk) in KEYS.iter().zip(zmk).zip(qmk) {
            let (zmk_key, qmk_key) = names(key.key);
            assert_eq!(zmk, (key.name, &*format!("LC(LA(LS({zmk_key})))")));
            assert_eq!(qmk, (key.name, &*format!("MEH({qmk_key})")));
        }
    }
}
