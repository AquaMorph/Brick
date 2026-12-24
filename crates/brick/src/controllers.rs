//! Physical controllers that report keyboard events. Intercept only while
//! animating or previewing the layout, before egui loses keypad location.
use crate::keymap::{self, Command, Group};
use eframe::egui;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use winit::{
    event::KeyEvent,
    keyboard::{KeyCode, PhysicalKey},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pad {
    #[default]
    Numpad,
    Macro,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Preset {
    #[default]
    Capture,
    Review,
    Blank,
}

pub struct Button {
    pub code: KeyCode,
    pub name: &'static str,
    pub default: Command,
}

macro_rules! buttons {
    ($($code:ident $name:literal $action:ident $(($count:literal))?),*) => {
        &[$(Button { code: KeyCode::$code, name: $name, default: Command::$action $(($count))? }),*]
    }
}

impl Pad {
    pub fn buttons(self) -> &'static [Button] {
        match self {
            Self::Numpad => buttons![
                NumpadDivide "/" Undo, NumpadMultiply "*" Redo, NumpadSubtract "-" Mute,
                Numpad7 "7" First, Numpad8 "8" Live, Numpad9 "9" Last, NumpadAdd "+" CaptureFrames(2),
                Numpad4 "4" Previous, Numpad5 "5" PlayStop, Numpad6 "6" Next,
                Numpad1 "1" Guides, Numpad2 "2" Loop, Numpad3 "3" Overlay, NumpadEnter "Enter" Capture,
                Numpad0 "0" PlayStop, NumpadDecimal "." CaptureCustom
            ],
            Self::Macro => buttons![
                F13 "F13" Capture, F14 "F14" Previous, F15 "F15" Next, F16 "F16" CaptureFrames(2),
                F17 "F17" Undo, F18 "F18" Redo, F19 "F19" Overlay, F20 "F20" Guides,
                F21 "F21" Live, F22 "F22" PlayStop, F23 "F23" First, F24 "F24" Last
            ],
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Controllers {
    pub numpad: bool,
    pub macro_pad: bool,
    bindings: BTreeMap<String, String>,
    learned: BTreeMap<String, KeyCode>,
    numpad_layout: Preset,
    macro_layout: Preset,
}

impl Controllers {
    pub fn is_default(&self) -> bool {
        self == &Self::default()
    }

    pub fn preset(&self, pad: Pad) -> Preset {
        match pad {
            Pad::Numpad => self.numpad_layout,
            Pad::Macro => self.macro_layout,
        }
    }

    pub fn apply(&mut self, pad: Pad, preset: Preset) {
        match pad {
            Pad::Numpad => self.numpad_layout = preset,
            Pad::Macro => self.macro_layout = preset,
        }
        for b in pad.buttons() {
            self.bindings.remove(b.name);
        }
    }

    pub fn base(&self, b: &Button) -> Option<Command> {
        use KeyCode::*;
        let pad = if b.name.starts_with('F') {
            Pad::Macro
        } else {
            Pad::Numpad
        };
        Some(match self.preset(pad) {
            Preset::Blank => return None,
            Preset::Capture => b.default,
            Preset::Review => match b.code {
                NumpadAdd | F16 => Command::Loop,
                NumpadEnter | F13 => Command::PlayStop,
                NumpadDecimal | F20 => Command::HighRes,
                NumpadDivide | F17 => Command::Mute,
                NumpadMultiply | F18 => Command::Reference,
                NumpadSubtract => Command::Timeline,
                Numpad2 => Command::XSheet,
                _ => b.default,
            },
        })
    }

    pub fn code(&self, b: &Button) -> KeyCode {
        self.learned.get(b.name).copied().unwrap_or(b.code)
    }

    pub fn learn(&mut self, b: &Button, code: KeyCode) -> Result<(), &'static str> {
        // Reserve the factory codes so resetting one button never affects another.
        if let Some(other) = [Pad::Numpad, Pad::Macro]
            .into_iter()
            .flat_map(Pad::buttons)
            .find(|other| other.name != b.name && (other.code == code || self.code(other) == code))
        {
            return Err(other.name);
        }
        if code == b.code {
            self.learned.remove(b.name);
        } else {
            self.learned.insert(b.name.into(), code);
        }
        Ok(())
    }

    pub fn reset(&mut self, b: &Button) {
        self.learned.remove(b.name);
        self.bindings.remove(b.name);
    }

    pub fn changed(&self, b: &Button) -> bool {
        self.learned.contains_key(b.name) || self.bindings.contains_key(b.name)
    }

    pub fn get(&self, button: &Button) -> Option<Command> {
        match self.bindings.get(button.name) {
            None => self.base(button),
            Some(id) => Command::ALL
                .into_iter()
                .find(|c| c.group() == Group::Animation && c.id() == id),
        }
    }

    pub fn set(&mut self, button: &Button, command: Option<Command>) {
        if command == self.base(button) {
            self.bindings.remove(button.name);
        } else {
            self.bindings
                .insert(button.name.into(), command.map_or("", Command::id).into());
        }
    }
}

#[derive(Clone, Default)]
struct Input {
    draft: Option<Controllers>,
    learning: bool,
    learned: Option<KeyCode>,
    active: bool,
    presses: Vec<(Pad, usize, bool)>,
    held: Vec<KeyCode>,
    blocked: Vec<KeyCode>,
}

fn id() -> egui::Id {
    egui::Id::unique("controller_input")
}

pub fn listen(ctx: &egui::Context, active: bool, preview: Option<(&Controllers, bool)>) {
    let focused = ctx.input(|i| i.focused);
    ctx.data_mut(|d| {
        let state = d.get_temp_mut_or_default::<Input>(id());
        if state.active != (active && focused) {
            state.blocked.append(&mut state.held);
        }
        state.active = active && focused;
        state.draft = preview
            .filter(|_| focused)
            .map(|(config, _)| config.clone());
        state.learning = focused && preview.is_some_and(|(_, learning)| learning);
        state.learned = None;
        state.presses.clear();
        if !focused {
            state.held.clear();
            state.blocked.clear();
        }
    });
}

pub fn filter(ctx: &egui::Context, event: &KeyEvent, mods: egui::Modifiers) -> bool {
    let PhysicalKey::Code(code) = event.physical_key else {
        return false;
    };
    physical_key(ctx, code, event.state.is_pressed(), event.repeat, mods)
}

pub fn physical_key(
    ctx: &egui::Context,
    code: KeyCode,
    pressed: bool,
    repeat: bool,
    mods: egui::Modifiers,
) -> bool {
    let map = keymap::current(ctx);
    ctx.data_mut(|d| {
        let state = d.get_temp_mut_or_default::<Input>(id());
        state.handle(&map.controllers, code, pressed, repeat, mods)
    })
}

impl Input {
    fn handle(
        &mut self,
        config: &Controllers,
        code: KeyCode,
        pressed: bool,
        repeat: bool,
        mods: egui::Modifiers,
    ) -> bool {
        if self.blocked.contains(&code) {
            if !pressed {
                self.blocked.retain(|k| *k != code);
            }
            return true;
        }
        let held = self.held.contains(&code);
        if !pressed {
            self.held.retain(|k| *k != code);
            return held;
        }
        if !mods.is_none() || (repeat && !held) {
            return held;
        }
        if self.learning {
            if !repeat
                && self.learned.is_none()
                && !matches!(
                    code,
                    KeyCode::ShiftLeft
                        | KeyCode::ShiftRight
                        | KeyCode::AltLeft
                        | KeyCode::AltRight
                        | KeyCode::SuperLeft
                        | KeyCode::SuperRight
                        | KeyCode::ControlLeft
                        | KeyCode::ControlRight
                        | KeyCode::NumLock
                        | KeyCode::CapsLock
                        | KeyCode::ScrollLock
                )
            {
                self.learned = Some(code);
                self.blocked.push(code);
            }
            return true;
        }
        let config = self.draft.as_ref().unwrap_or(config);
        for (pad, enabled) in [(Pad::Numpad, config.numpad), (Pad::Macro, config.macro_pad)] {
            if (self.draft.is_some() || (self.active && enabled))
                && let Some(index) = pad.buttons().iter().position(|b| config.code(b) == code)
            {
                if !held {
                    self.held.push(code);
                }
                self.presses.push((pad, index, repeat));
                return true;
            }
        }
        held
    }
}

pub fn learned(ctx: &egui::Context) -> Option<KeyCode> {
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Input>(id()).learned.take())
}

pub fn held(ctx: &egui::Context, code: KeyCode) -> bool {
    ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<Input>(id())
            .held
            .contains(&code)
    })
}

pub fn conflict(map: &keymap::Keymap, b: &Button) -> Option<Command> {
    let code = map.controllers.code(b);
    let key = match code {
        KeyCode::NumpadDecimal => egui::Key::Period,
        _ => egui_winit::key_from_key_code(code)?,
    };
    map.find(keymap::Shortcut::key(key), |c| {
        c.group() == Group::Animation || c.group().everywhere()
    })
    .filter(|c| Some(*c) != map.controllers.get(b))
}

pub fn preview(ctx: &egui::Context) -> Option<(Pad, usize)> {
    ctx.data_mut(|d| {
        let state = d.get_temp_mut_or_default::<Input>(id());
        state.draft.as_ref()?;
        state
            .presses
            .drain(..)
            .rfind(|p| !p.2)
            .map(|(p, i, _)| (p, i))
    })
}

pub fn commands(ctx: &egui::Context, config: &Controllers) -> Vec<(Command, bool)> {
    ctx.data_mut(|d| {
        let state = d.get_temp_mut_or_default::<Input>(id());
        if !state.active {
            return vec![];
        }
        state
            .presses
            .drain(..)
            .filter_map(|(pad, i, repeat)| Some((config.get(&pad.buttons()[i])?, repeat)))
            .collect()
    })
}

pub fn capture_held(ctx: &egui::Context, config: &Controllers) -> bool {
    ctx.data(|d| {
        d.get_temp::<Input>(id()).is_some_and(|state| {
            [Pad::Numpad, Pad::Macro]
                .into_iter()
                .flat_map(Pad::buttons)
                .any(|b| {
                    (state.held.contains(&config.code(b))
                        || state.blocked.contains(&config.code(b)))
                        && matches!(
                            config.get(b),
                            Some(Command::Capture | Command::CaptureCustom)
                        )
                })
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn physical_keys_only_override_their_own_enabled_pad() {
        let mut input = Input::default();
        let mut config = Controllers::default();
        let plain = egui::Modifiers::NONE;
        input.active = true;
        assert!(!input.handle(&config, KeyCode::Numpad4, true, false, plain));
        config.numpad = true;
        for code in [KeyCode::Digit4, KeyCode::Enter, KeyCode::F13] {
            assert!(!input.handle(&config, code, true, false, plain));
        }
        assert!(!input.handle(
            &config,
            KeyCode::Numpad4,
            true,
            false,
            egui::Modifiers::SHIFT
        ));
        assert!(input.handle(&config, KeyCode::Numpad4, true, false, plain));
        assert!(input.handle(&config, KeyCode::Numpad4, true, true, plain));
        assert!(input.handle(&config, KeyCode::Numpad4, false, false, plain));
        assert!(input.held.is_empty());
        assert_eq!(input.presses.len(), 2);
        config.macro_pad = true;
        assert!(input.handle(&config, KeyCode::F13, true, false, plain));
        input.active = false;
        assert!(!input.handle(&config, KeyCode::Numpad4, true, false, plain));
    }

    #[test]
    fn profiles_have_unique_keys_and_independent_defaults() {
        let mut map = keymap::Keymap::default();
        let mut names = std::collections::HashSet::new();
        for button in [Pad::Numpad, Pad::Macro].into_iter().flat_map(Pad::buttons) {
            assert!(names.insert(button.name));
            assert_eq!(button.default.group(), Group::Animation);
            assert_eq!(map.controllers.get(button), Some(button.default));
            map.controllers.set(button, None);
            map.reset_shortcuts();
            assert_eq!(map.controllers.get(button), None);
            map.controllers.set(button, Some(button.default));
            assert!(map.controllers.is_default());
        }
    }

    #[test]
    fn layouts_keep_hardware_and_reset_independently() {
        let mut c = Controllers::default();
        let button = |code| {
            Pad::Numpad
                .buttons()
                .iter()
                .find(|b| b.code == code)
                .unwrap()
        };
        let plus = button(KeyCode::NumpadAdd);
        assert_eq!(c.get(plus), Some(Command::CaptureFrames(2)));
        assert_eq!(c.get(button(KeyCode::Numpad0)), Some(Command::PlayStop));
        c.learn(plus, KeyCode::KeyQ).unwrap();
        assert!(c.learn(button(KeyCode::Numpad0), KeyCode::KeyQ).is_err());
        c.apply(Pad::Numpad, Preset::Review);
        assert_eq!(c.get(plus), Some(Command::Loop));
        c.apply(Pad::Numpad, Preset::Blank);
        assert_eq!(c.code(plus), KeyCode::KeyQ);
        assert_eq!(c.get(plus), None);
        c.set(plus, Some(Command::Live));
        c.reset(plus);
        assert_eq!(c.code(plus), KeyCode::NumpadAdd);
        assert_eq!(c.get(plus), None);
        assert_eq!(c.get(&Pad::Macro.buttons()[0]), Some(Command::Capture));
    }

    #[test]
    fn conflict_includes_unassigned_buttons() {
        let mut map = keymap::Keymap::default();
        let enter = Pad::Numpad
            .buttons()
            .iter()
            .find(|b| b.code == KeyCode::NumpadEnter)
            .unwrap();
        assert_eq!(conflict(&map, enter), None);
        let b = &Pad::Macro.buttons()[0];
        map.add(Command::Loop, keymap::Shortcut::key(egui::Key::F13))
            .unwrap();
        map.controllers.set(b, None);
        assert_eq!(conflict(&map, b), Some(Command::Loop));
    }

    #[test]
    fn losing_focus_drops_held_keys_and_pending_commands() {
        let ctx = egui::Context::default();
        let mut map = keymap::Keymap::default();
        map.controllers.numpad = true;
        keymap::install(&ctx, map.clone());
        ctx.input_mut(|i| i.focused = true);
        listen(&ctx, true, None);
        assert!(physical_key(
            &ctx,
            KeyCode::NumpadEnter,
            true,
            false,
            egui::Modifiers::NONE
        ));
        assert!(capture_held(&ctx, &map.controllers));
        ctx.input_mut(|i| i.focused = false);
        listen(&ctx, true, None);
        assert!(!capture_held(&ctx, &map.controllers));
        assert!(commands(&ctx, &map.controllers).is_empty());
    }
}
