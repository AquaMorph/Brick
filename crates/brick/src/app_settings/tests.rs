use crate::frame_cache::DEFAULT_PLAY_SIDE;
use crate::keymap::{Command, Shortcut};

use super::*;

/// Runs the dialog's recording on one frame of input and returns how
/// many events it left for the rest of the program.
fn record(dialog: &mut AppSettingsDialog, events: Vec<egui::Event>) -> usize {
    let ctx = egui::Context::default();
    let input = egui::RawInput {
        events,
        ..Default::default()
    };
    let mut left = 0;
    let mut output = ctx.run_ui(input, |ui| {
        dialog.record(ui.ctx());
        left = ui.input(|i| i.events.len());
    });
    output.textures_delta.clear();
    left
}

fn key(key: Key, pressed: bool, modifiers: egui::Modifiers) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers,
    }
}

fn press(k: Key) -> egui::Event {
    key(k, true, egui::Modifiers::NONE)
}

fn release(k: Key) -> egui::Event {
    key(k, false, egui::Modifiers::NONE)
}

#[test]
fn a_pressed_shortcut_is_recorded_when_let_go() {
    let mut dialog = AppSettingsDialog::new(
        None,
        FrameRate::default(),
        true,
        true,
        true,
        true,
        CaptureSettings {
            delay: 0,
            frame_averaging: 1,
            anti_flicker: Default::default(),
            activity_led: brick_camera::OFF,
            black_while_capturing: true,
            camera_screen: false,
            turn_off_stabilizer: true,
            stabilizer_warning: true,
            low_disk_minutes: 5,
        },
        Estimate::default(),
        Titles::default(),
        LightingSettings::default(),
        SoundSettings::default(),
        MAX_PLAYBACK_VOLUME,
        DEFAULT_PLAY_SIDE,
        Keymap::default(),
    );
    // Nothing is taken until a shortcut is asked for.
    assert_eq!(record(&mut dialog, vec![press(Key::K)]), 1);

    dialog.start_recording(Command::PlayStop);
    assert!(dialog.recording());
    let typed = egui::Event::Text("k".to_owned());
    assert_eq!(record(&mut dialog, vec![press(Key::K), typed]), 0);
    // Still held, so another key could be held with it.
    assert!(dialog.recording());
    assert_eq!(record(&mut dialog, vec![release(Key::K)]), 0);
    assert!(!dialog.recording());
    assert_eq!(
        dialog.keymap.get(Command::PlayStop),
        [Shortcut::key(Key::Space), Shortcut::key(Key::K)]
    );
    assert!(dialog.keymap_error.is_none());

    // Escape is recorded rather than closing the dialog.
    dialog.start_recording(Command::Loop);
    let escape = vec![press(Key::Escape), release(Key::Escape)];
    assert_eq!(record(&mut dialog, escape), 0);
    assert!(dialog.keymap_error.is_some(), "Escape returns to live view");
    assert_eq!(dialog.keymap.get(Command::Loop), [Shortcut::key(Key::L)]);
}

#[test]
fn keys_held_together_are_recorded_as_one_shortcut() {
    let mut dialog = AppSettingsDialog::new(
        None,
        FrameRate::default(),
        true,
        true,
        true,
        true,
        CaptureSettings {
            delay: 0,
            frame_averaging: 1,
            anti_flicker: Default::default(),
            activity_led: brick_camera::OFF,
            black_while_capturing: true,
            camera_screen: false,
            turn_off_stabilizer: true,
            stabilizer_warning: true,
            low_disk_minutes: 5,
        },
        Estimate::default(),
        Titles::default(),
        LightingSettings::default(),
        SoundSettings::default(),
        MAX_PLAYBACK_VOLUME,
        DEFAULT_PLAY_SIDE,
        Keymap::default(),
    );
    dialog.start_recording(Command::Loop);
    // A held, then S with Shift, then both let go in any order.
    record(&mut dialog, vec![press(Key::A)]);
    record(&mut dialog, vec![key(Key::S, true, egui::Modifiers::SHIFT)]);
    record(&mut dialog, vec![release(Key::A)]);
    assert!(dialog.recording(), "S is still held");
    record(&mut dialog, vec![release(Key::S)]);
    assert!(!dialog.recording());
    let together = Shortcut::key(Key::S).with_key(Key::A).unwrap().with_shift();
    assert_eq!(
        dialog.keymap.get(Command::Loop),
        [Shortcut::key(Key::L), together]
    );

    // Modifier keys are held with keys, never one of them.
    dialog.start_recording(Command::Overlay);
    let ctrl = egui::Modifiers::CTRL;
    record(&mut dialog, vec![key(Key::ControlLeft, true, ctrl)]);
    record(&mut dialog, vec![key(Key::OpenBracket, true, ctrl)]);
    record(&mut dialog, vec![key(Key::OpenBracket, false, ctrl)]);
    assert!(!dialog.recording(), "Control is not waited for");
    let mut bracket = Shortcut::key(Key::OpenBracket);
    if cfg!(target_os = "macos") {
        bracket.ctrl = true;
    } else {
        bracket.command = true;
    }
    assert_eq!(
        dialog.keymap.get(Command::Overlay),
        [Shortcut::key(Key::O), bracket]
    );

    // A fourth key is left out.
    dialog.start_recording(Command::HighRes);
    let keys = [Key::B, Key::C, Key::D, Key::E];
    record(&mut dialog, keys.iter().map(|k| press(*k)).collect());
    record(&mut dialog, keys.iter().map(|k| release(*k)).collect());
    let three = Shortcut::key(Key::B)
        .with_key(Key::C)
        .and_then(|s| s.with_key(Key::D))
        .unwrap();
    assert_eq!(
        dialog.keymap.get(Command::HighRes),
        [Shortcut::key(Key::H), three]
    );
}

#[test]
fn each_sound_effect_has_a_switch_of_its_own() {
    let mut dialog = AppSettingsDialog::new(
        None,
        FrameRate::default(),
        true,
        true,
        true,
        true,
        CaptureSettings {
            delay: 0,
            frame_averaging: 1,
            anti_flicker: Default::default(),
            activity_led: brick_camera::OFF,
            black_while_capturing: true,
            camera_screen: false,
            turn_off_stabilizer: true,
            stabilizer_warning: true,
            low_disk_minutes: 5,
        },
        Estimate::default(),
        Titles::default(),
        LightingSettings::default(),
        SoundSettings::default(),
        MAX_PLAYBACK_VOLUME,
        DEFAULT_PLAY_SIDE,
        Keymap::default(),
    );
    dialog.page = Page::Sounds;
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let input = || egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1400.0, 1000.0))),
        ..Default::default()
    };
    // The first pass lays the modal out.
    let mut first = ctx.run_ui(input(), |ui| {
        dialog.show(ui.ctx());
    });
    first.textures_delta.clear();
    let mut output = ctx.run_ui(input(), |ui| {
        dialog.show(ui.ctx());
    });
    output.textures_delta.clear();
    let drawn = crate::ui_test::drawn(&ctx, &output);
    let switches: Vec<_> = drawn.iter().filter(|d| d.on.is_some()).collect();
    let names: Vec<&str> = switches.iter().map(|d| d.name.as_str()).collect();
    for effect in Effect::ALL {
        assert!(names.contains(&effect.title().as_str()), "{names:?}");
    }
    let mut unique = names.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), names.len(), "{names:?}");
}

#[test]
fn location_must_be_an_existing_full_path() {
    assert_eq!(parse_location("  "), Ok(None));
    assert!(parse_location("relative/films").is_err());

    let dir = tempfile::tempdir().unwrap();
    let text = dir.path().display().to_string();
    assert_eq!(parse_location(&text), Ok(Some(dir.path().to_owned())));
    let missing = dir.path().join("missing").display().to_string();
    assert!(parse_location(&missing).is_err());
}

/// The folder in use stands while its drive is away, but a new one must be
/// there (F43).
#[test]
fn a_backup_folder_in_use_need_not_be_there() {
    let dir = tempfile::tempdir().unwrap();
    let away = dir.path().join("away");
    let text = away.display().to_string();
    assert!(parse_backup(&text, None).is_err());
    assert_eq!(parse_backup(&text, Some(&away)), Ok(Some(away.clone())));
    assert_eq!(parse_backup(" ", Some(&away)), Ok(None));
    let there = dir.path().display().to_string();
    assert_eq!(
        parse_backup(&there, Some(&away)),
        Ok(Some(dir.path().to_owned()))
    );
}
