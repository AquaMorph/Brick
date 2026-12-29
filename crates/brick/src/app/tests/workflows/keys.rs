use super::*;

#[test]
fn enter_captures_once_it_is_let_go() {
    let mut t = TestApp::new();
    t.key(Key::Enter, Modifiers::NONE, true);
    assert!(!t.app.cameras.is_capturing());
    t.key(Key::Enter, Modifiers::NONE, false);
    t.app.finish_capture();
    assert_eq!(t.frames(), [1]);
    t.ok();
}

/// Holds Enter for longer than a long press, its repeats arriving
/// meanwhile, and lets it go. The press is timed by egui's clock, which
/// each pass moves on.
fn hold_enter(t: &mut TestApp) {
    t.key(Key::Enter, Modifiers::NONE, true);
    let start = Instant::now();
    while !t.app.animation.dialog_open() {
        assert!(start.elapsed() < Duration::from_secs(10), "no dialog");
        t.step(vec![Event::Key {
            key: Key::Enter,
            physical_key: Some(Key::Enter),
            pressed: true,
            repeat: true,
            modifiers: Modifiers::NONE,
        }]);
    }
    // Repeats after the dialog opens never answer it.
    for _ in 0..3 {
        t.step(vec![Event::Key {
            key: Key::Enter,
            physical_key: Some(Key::Enter),
            pressed: true,
            repeat: true,
            modifiers: Modifiers::NONE,
        }]);
    }
    t.key(Key::Enter, Modifiers::NONE, false);
    t.step(vec![]);
}

/// Waits for the take to hold `count` frames.
fn until_frames(t: &mut TestApp, count: usize) {
    let take = t.take;
    t.until("the frames", move |a| {
        a.project
            .as_ref()
            .unwrap()
            .take(take)
            .unwrap()
            .frames()
            .len()
            == count
            && !a.cameras.is_capturing()
    });
    t.app.finish_capture();
}

#[test]
fn holding_enter_asks_how_many_frames_to_capture() {
    let mut t = TestApp::new();
    hold_enter(&mut t);
    assert!(t.app.animation.dialog_open());
    assert!(
        t.frames().is_empty(),
        "a long press captures nothing itself"
    );
    t.step(vec![Event::Text("3".into())]);
    t.press(Key::Enter);
    assert!(!t.app.animation.dialog_open());
    until_frames(&mut t, 3);
    // No more follow.
    for _ in 0..10 {
        t.step(vec![]);
    }
    t.app.finish_capture();
    assert_eq!(t.frames().len(), 3);
    t.ok();
}

#[test]
fn escape_closes_the_frames_dialog_without_capturing() {
    let mut t = TestApp::new();
    hold_enter(&mut t);
    t.step(vec![Event::Text("4".into())]);
    t.press(Key::Escape);
    t.step(vec![]);
    assert!(!t.app.animation.dialog_open());
    t.app.finish_capture();
    assert!(t.frames().is_empty());
    // The keyboard is the tab's again.
    t.press(Key::Enter);
    t.app.finish_capture();
    assert_eq!(t.frames(), [1]);
}

/// F44: how bright a linked pad's lights are is remembered as it is set on
/// the pad, and follows Settings only once it is saved there.
#[test]
fn a_pads_brightness_is_shared_with_settings() {
    let mut t = TestApp::new();
    assert_eq!(t.app.settings.pad_brightness(), None);
    t.file(FileAction::Settings);
    t.step(vec![]);
    t.app.pad.say(brick_pad_link::Event::Brightness(40));
    t.step(vec![]);
    t.step(vec![]);
    assert_eq!(t.app.settings.pad_brightness(), Some(40));
    let dialog = t.app.app_settings.as_ref().unwrap();
    assert_eq!(dialog.pad_brightness(), Some(40));

    t.click(&t!("app-settings-controllers"));
    // The middle of the slider.
    t.click(&t!("app-settings-pad-brightness"));
    let edited = |t: &TestApp| t.app.app_settings.as_ref().unwrap().pad_brightness();
    assert_eq!(edited(&t), Some(50));
    assert_eq!(t.app.settings.pad_brightness(), Some(40));
    t.click(&t!("project-settings-save"));
    assert_eq!(t.app.settings.pad_brightness(), Some(50));
    t.ok();
}

/// U3, F45: a linked pad's battery is in Settings, and in the status bar
/// only while it is low and running down.
#[test]
fn a_pads_battery_is_shown() {
    let mut t = TestApp::new();
    let linked = |t: &mut TestApp, percent, plugged_in| {
        let battery = brick_pad_link::Battery {
            percent,
            plugged_in,
        };
        t.app.pad.say(brick_pad_link::Event::Linked(Some(battery)));
        t.step(vec![]);
        t.step(vec![]);
    };
    linked(&mut t, 80, false);
    assert!(!t.says(&t!("status-pad-battery")));
    linked(&mut t, 15, false);
    assert!(t.says(&t!("status-pad-battery")));
    assert!(t.says("15%"));
    linked(&mut t, 15, true);
    assert!(!t.says(&t!("status-pad-battery")));

    t.file(FileAction::Settings);
    t.step(vec![]);
    t.click(&t!("app-settings-controllers"));
    t.step(vec![]);
    assert!(t.says("15%, plugged in"));
    t.app.pad.say(brick_pad_link::Event::Linked(None));
    t.step(vec![]);
    t.step(vec![]);
    assert!(t.says(&t!("app-settings-pad-battery-unknown")));
    t.app.pad.say(brick_pad_link::Event::Lost);
    t.step(vec![]);
    t.step(vec![]);
    assert!(t.says(&t!("app-settings-pad-battery-no-pad")));
    t.ok();
}

/// CL3, AT45: a linked pad stays dark from the first frame of a series to
/// its last, between them too.
#[test]
fn a_pad_is_dark_for_a_whole_series() {
    let mut t = TestApp::new();
    assert!(!t.app.lights_out());
    t.file(FileAction::Capture(3));
    t.until("the first frame", BrickApp::lights_out);
    while t.frames().len() < 2 {
        assert!(t.app.lights_out());
        t.step(vec![]);
    }
    until_frames(&mut t, 3);
    t.until("the lights", |a| !a.lights_out());
    assert!(!t.app.lights_out());
    t.ok();
}

#[test]
fn capturing_during_a_series_stops_it() {
    let (mut t, port) = device::connected();
    let first = port.hold();
    t.file(FileAction::Capture(10));
    t.until("the first capture", |a| a.cameras.is_capturing());
    t.press(Key::Enter);
    first.send(Ok(gray_jpeg(80, 60))).unwrap();
    t.app.finish_capture();
    for _ in 0..10 {
        t.step(vec![]);
        assert!(!t.app.cameras.is_capturing());
    }
    t.app.finish_capture();
    // The frame being taken is kept, and none follows it.
    assert_eq!(t.frames(), [1]);
    t.ok();
}

#[test]
fn the_capture_menu_is_only_for_the_animation_tab() {
    let mut t = TestApp::new();
    t.tab(Tab::Direct);
    t.file(FileAction::Capture(2));
    t.file(FileAction::CaptureCustom);
    t.tab(Tab::Animation);
    assert!(!t.app.animation.dialog_open());
    t.app.finish_capture();
    assert!(t.frames().is_empty());
}

#[test]
fn settings_blocks_capture_and_tab_shortcuts() {
    let mut t = TestApp::new();
    t.file(FileAction::Settings);
    t.step(vec![]);
    t.shortcut(Key::Num1, Modifiers::COMMAND | Modifiers::SHIFT);
    t.press(Key::Enter);
    t.app.finish_capture();
    t.ok();
    assert!(t.frames().is_empty());
    assert_eq!(t.app.tab, Tab::Animation);
}

#[test]
fn escape_dismisses_save_as_and_returns_keyboard_control() {
    let mut t = TestApp::new();
    let root = t.project().root().to_owned();
    t.shortcut(Key::S, Modifiers::COMMAND | Modifiers::SHIFT);
    t.step(vec![]);
    assert!(t.app.dialog.is_some());
    t.press(Key::Escape);
    assert!(t.app.dialog.is_none());
    assert_eq!(t.project().root(), root);
    t.capture();
}

#[test]
fn a_custom_capture_shortcut_replaces_enter() {
    let mut t = TestApp::new();
    let mut map = t.app.settings.keymap();
    map.remove(Command::Capture, Shortcut::key(Key::Enter));
    map.add(Command::Capture, Shortcut::key(Key::F9)).unwrap();
    t.app
        .settings
        .set_preferences(t.app.settings.preferences(), &map)
        .unwrap();
    keymap::install(&t.app.ctx, t.app.settings.keymap());
    t.press(Key::Enter);
    t.app.finish_capture();
    assert!(t.frames().is_empty());
    t.press(Key::F9);
    t.app.finish_capture();
    t.ok();
    assert_eq!(t.frames(), [1]);
}

#[test]
fn enter_in_shot_notes_adds_a_line_without_capturing() {
    let mut t = TestApp::new();
    t.tab(Tab::Direct);
    t.row("1.1   Wide");
    t.type_in(egui::accesskit::Role::MultilineTextInput, "First".into());
    t.press(Key::Enter);
    t.step(vec![Event::Text("Second".into())]);
    t.reopen();
    assert_eq!(
        t.project().shot(t.take.shot_id()).unwrap().notes(),
        "First\nSecond"
    );
    assert!(t.frames().is_empty());
}

#[test]
fn alt_and_a_digit_captures_that_many_frames() {
    let mut t = TestApp::new();
    t.shortcut(Key::Num3, Modifiers::ALT);
    until_frames(&mut t, 3);
    t.ok();
}

#[test]
fn alt_and_zero_captures_ten_frames() {
    let mut t = TestApp::new();
    t.shortcut(Key::Num0, Modifiers::ALT);
    until_frames(&mut t, 10);
    t.ok();
}

#[test]
fn alt_enter_asks_how_many_frames_to_capture() {
    let mut t = TestApp::new();
    t.shortcut(Key::Enter, Modifiers::ALT);
    t.step(vec![]);
    assert!(t.app.animation.dialog_open());
    // It opens on the last count, which Enter takes as it is.
    t.press(Key::Enter);
    until_frames(&mut t, 12);
    t.ok();
}

#[test]
fn a_digit_alone_captures_nothing() {
    let mut t = TestApp::new();
    t.press(Key::Num3);
    t.app.finish_capture();
    assert!(t.frames().is_empty());
}

#[test]
fn seconds_typed_capture_that_long() {
    let mut t = TestApp::new();
    let fps = t.project().frame_rate().fps() as usize;
    t.shortcut(Key::Enter, Modifiers::ALT);
    t.step(vec![]);
    t.step(vec![Event::Text("1s".into())]);
    t.press(Key::Enter);
    until_frames(&mut t, fps);
    t.ok();
}

/// K1: keys typed in a text field are its text, never a shortcut, and are
/// shortcuts again once it is left.
#[test]
fn typing_in_notes_runs_no_animation_shortcut() {
    let mut t = TestApp::new();
    t.capture();
    t.capture();
    t.press(Key::N);
    type_in_notes(&mut t, 2, "ab");
    let before = format!("{:?}", t.app.settings.animation());
    for key in [
        Key::Backspace,
        Key::Backspace,
        Key::Enter,
        Key::Delete,
        Key::R,
        Key::O,
        Key::L,
        Key::M,
        Key::T,
    ] {
        t.press(key);
    }
    assert!(t.app.ctx.text_edit_focused());
    assert!(!t.app.cameras.is_capturing());
    assert_eq!(t.frames(), [1, 2]);
    assert!(t.visible("Capture"));
    assert_eq!(format!("{:?}", t.app.settings.animation()), before);
    // Closing the panel leaves the field.
    t.click(&t!("notes-hide"));
    t.step(vec![]);
    t.press(Key::Backspace);
    t.press(Key::Backspace);
    assert_eq!(t.frames(), [1]);
    t.ok();
}

/// AT39: Backspace removes the frame before the capture point only when it
/// is pressed twice, and undo brings its image back.
#[test]
fn backspace_twice_removes_the_last_frame_captured() {
    let mut t = TestApp::new();
    t.press(Key::Backspace);
    t.press(Key::Backspace);
    t.ok();
    for _ in 0..3 {
        t.capture();
    }
    // Whichever frame is in the viewer, it is the last captured that goes.
    t.press(Key::ArrowLeft);
    t.press(Key::ArrowLeft);
    t.press(Key::Backspace);
    assert_eq!(t.frames(), [1, 2, 3]);
    t.press(Key::Backspace);
    assert_eq!(t.frames(), [1, 2]);
    t.press(Key::Backspace);
    assert_eq!(t.frames(), [1, 2], "one press more removed another");
    t.shortcut(Key::Z, Modifiers::COMMAND);
    assert_eq!(t.frames(), [1, 2, 3]);
    assert_eq!(t.original(3), gray_jpeg(96, 64));
    t.ok();
}

/// K2: Delete removes the frame in the viewer, and nothing in live view.
#[test]
fn delete_removes_only_the_frame_in_the_viewer() {
    let mut t = TestApp::new();
    for _ in 0..3 {
        t.capture();
    }
    t.press(Key::Delete);
    assert_eq!(t.frames(), [1, 2, 3], "removed in live view");
    t.press(Key::ArrowLeft);
    t.press(Key::ArrowLeft);
    t.press(Key::Delete);
    assert_eq!(t.frames(), [1, 3]);
    t.shortcut(Key::Z, Modifiers::COMMAND);
    assert_eq!(t.frames(), [1, 2, 3]);
    t.ok();
}

/// AT30, AT40: a drawing or cells of the X-sheet picked last are what
/// Delete is for, not the frame in the viewer.
#[test]
fn delete_takes_a_selected_drawing_before_the_frame() {
    let mut t = TestApp::new();
    t.capture();
    t.capture();
    let shot = t.take.shot_id();
    let line = project::Drawing {
        id: 1,
        kind: project::Kind::Line,
        color: project::Rgb([10, 132, 255]),
        width: 3.0,
        hidden: false,
        points: vec![[0.2, 0.2], [0.8, 0.8]],
        ticks: None,
        follow: Vec::new(),
    };
    let drawings = project::Drawings {
        hidden: false,
        items: vec![line],
    };
    t.edit().set_drawings(shot, drawings).unwrap();
    t.press(Key::D);
    t.press(Key::ArrowLeft);
    t.app.animation.select_drawing(1);
    t.press(Key::Delete);
    let drawings = |t: &TestApp| t.project().shot(shot).unwrap().drawings().items.len();
    assert_eq!((drawings(&t), t.frames().len()), (0, 2));
    t.press(Key::Delete);
    assert_eq!((drawings(&t), t.frames().len()), (0, 1));
    for left in [(0, 2), (1, 2)] {
        t.shortcut(Key::Z, Modifiers::COMMAND);
        assert_eq!((drawings(&t), t.frames().len()), left);
    }
    t.ok();
}

#[test]
fn a_captured_frame_lands_without_holding_up_the_next() {
    let mut t = TestApp::new();
    t.capture();
    assert!(t.app.animation.is_landing());
    t.until("the frame in its card", |a| !a.animation.is_landing());

    // The next capture is taken while the last one is still landing.
    t.capture();
    assert!(t.app.animation.is_landing());
    t.capture();
    assert_eq!(t.frames().len(), 3);

    // Playing shows something else in the viewer, so it is gone at once.
    assert!(t.app.animation.is_landing());
    t.press(Key::Space);
    assert!(!t.app.animation.is_landing());
    t.press(Key::Space);

    // Nothing to land in while the timeline is collapsed (AT17).
    t.press(Key::T);
    for _ in 0..60 {
        t.step(vec![]);
    }
    t.capture();
    t.step(vec![]);
    assert!(!t.app.animation.is_landing());

    // Nor does it land late when another tab was shown meanwhile.
    t.press(Key::T);
    for _ in 0..60 {
        t.step(vec![]);
    }
    t.capture();
    assert!(t.app.animation.is_landing());
    t.tab(Tab::Direct);
    t.tab(Tab::Animation);
    assert!(!t.app.animation.is_landing());
    t.ok();
}

#[test]
fn a_test_shot_lands_in_the_strip_while_the_viewer_shows_it() {
    let mut t = TestApp::new();
    t.tab(Tab::Cinematography);
    let take_test = |t: &mut TestApp| {
        let shot = t.take.shot_id();
        let tests = move |a: &BrickApp| {
            let project = a.project.as_ref().unwrap();
            project.shot(shot).unwrap().tests().len()
        };
        let before = tests(&t.app);
        t.press(Key::Enter);
        t.until("the test shot", |a| tests(a) > before);
        t.ok();
    };
    take_test(&mut t);
    assert!(t.app.cinematography.is_landing());
    t.until("the test shot in the strip", |a| {
        !a.cinematography.is_landing()
    });

    // Going back to live view shows something else, so it is gone at once.
    take_test(&mut t);
    assert!(t.app.cinematography.is_landing());
    t.press(Key::Escape);
    assert!(!t.app.cinematography.is_landing());

    // Nor does it land late when another tab was shown meanwhile.
    take_test(&mut t);
    assert!(t.app.cinematography.is_landing());
    t.tab(Tab::Direct);
    t.tab(Tab::Cinematography);
    assert!(!t.app.cinematography.is_landing());

    // Nothing moves over a comparison.
    t.click("Compare");
    take_test(&mut t);
    assert!(!t.app.cinematography.is_landing());
}

#[test]
fn numpad_preview_and_custom_capture_follow_settings() {
    use crate::controllers::physical_key;
    use egui_winit::winit::keyboard::KeyCode;
    let mut t = TestApp::new();
    let ctx = t.app.ctx.clone();
    let four = |pressed| physical_key(&ctx, KeyCode::Numpad4, pressed, false, Modifiers::NONE);
    t.file(FileAction::Settings);
    t.step(vec![]);
    t.click(&t!("app-settings-controllers"));
    t.click(&format!(
        "{}, {}",
        t!("controller-enable"),
        t!("controller-numpad")
    ));
    assert!(four(true));
    assert!(four(false));
    t.step(vec![]);
    assert!(t.labels.contains(&t!("controller-assignment", key = "4")));
    t.click(&Command::Capture.label());
    t.click(&t!("project-settings-save"));
    assert!(t.app.app_settings.is_none());
    assert!(t.frames().is_empty());
    t.file(FileAction::Settings);
    t.step(vec![]);
    t.click(&t!("app-settings-controllers"));
    t.click(&format!(
        "{}, {}",
        t!("controller-enable"),
        t!("controller-numpad")
    ));
    t.press(Key::Escape);
    assert!(t.app.app_settings.is_none());
    assert!(four(true));
    t.step(vec![]);
    assert!(!t.app.cameras.is_capturing());
    assert!(four(false));
    t.step(vec![]);
    t.app.finish_capture();
    assert_eq!(t.frames(), [1]);
    t.ok();
}

#[test]
fn pad_search_accepts_digits_and_enter_assigns_without_saving() {
    use crate::controllers::{Pad, physical_key};
    use winit::keyboard::KeyCode;
    let mut t = TestApp::new();
    t.file(FileAction::Settings);
    t.step(vec![]);
    t.click(&t!("app-settings-controllers"));
    t.click(&format!(
        "{}, {}",
        t!("controller-enable"),
        t!("controller-numpad")
    ));
    t.type_in(egui::accesskit::Role::TextInput, "Capture ".into());
    assert!(!physical_key(
        &t.app.ctx,
        KeyCode::Numpad2,
        true,
        false,
        Modifiers::NONE
    ));
    t.step(vec![Event::Text("2".into())]);
    t.press(Key::Enter);
    assert!(t.app.app_settings.is_some());
    t.click(&t!("project-settings-save"));
    let enter = Pad::Numpad
        .buttons()
        .iter()
        .find(|b| b.code == KeyCode::NumpadEnter)
        .unwrap();
    assert_eq!(
        t.app.settings.keymap().controllers.get(enter),
        Some(Command::CaptureFrames(2))
    );
}

#[test]
fn macro_pad_learns_a_key_and_previews_it_before_save() {
    use crate::controllers::{Pad, physical_key};
    use winit::keyboard::KeyCode;
    let mut t = TestApp::new();
    t.file(FileAction::Settings);
    t.step(vec![]);
    t.click(&t!("app-settings-controllers"));
    t.click(&format!(
        "{}, {}",
        t!("controller-enable"),
        t!("controller-numpad")
    ));
    t.click(&format!(
        "{}  ·  {}",
        t!("controller-macro"),
        t!("controller-off")
    ));
    t.step(vec![]);
    assert_eq!(
        t.button(&format!(
            "{}, {}",
            t!("controller-enable"),
            t!("controller-macro")
        ))
        .on,
        Some(false)
    );
    t.click(&t!("controller-learn"));
    let ctx = t.app.ctx.clone();
    let tap = |code| {
        for down in [true, false] {
            assert!(physical_key(&ctx, code, down, false, Modifiers::NONE));
        }
    };
    tap(KeyCode::KeyK);
    t.step(vec![]);
    t.step(vec![]);
    tap(KeyCode::F14);
    t.step(vec![]);
    tap(KeyCode::KeyK);
    t.step(vec![]);
    assert!(t.labels.contains(&t!("controller-assignment", key = "K")));
    t.click(&t!("project-settings-save"));
    assert_eq!(
        t.app
            .settings
            .keymap()
            .controllers
            .code(&Pad::Macro.buttons()[0]),
        KeyCode::KeyK
    );
}

#[test]
fn holding_keypad_enter_waits_for_release_in_the_count_dialog() {
    use crate::controllers::physical_key;
    let mut t = TestApp::new();
    let mut map = t.app.settings.keymap();
    map.controllers.numpad = true;
    keymap::install(&t.app.ctx, map);
    let ctx = t.app.ctx.clone();
    let enter = |pressed, repeat| {
        physical_key(
            &ctx,
            winit::keyboard::KeyCode::NumpadEnter,
            pressed,
            repeat,
            Modifiers::NONE,
        )
    };
    t.step(vec![]);
    assert!(enter(true, false));
    t.until("keypad count dialog", |app| app.animation.dialog_open());
    assert!(enter(true, true));
    t.step(vec![]);
    assert!(t.app.animation.dialog_open());
    assert!(enter(false, false));
    t.step(vec![]);
    t.press(Key::Escape);
    assert!(!t.app.animation.dialog_open());
    assert!(t.frames().is_empty());
}

/// K10: a controller's keys run their commands whatever the user's shortcuts
/// are, and each on the tab shown.
#[test]
fn firmware_keys_ignore_the_users_shortcuts() {
    use crate::firmware_keys::MODIFIERS;
    let mut t = TestApp::new();
    let mut map = t.app.settings.keymap();
    map.remove(Command::Capture, Shortcut::key(Key::Enter));
    map.remove(
        Command::Tab(Tab::Lighting),
        Shortcut::key(Key::Num3).with_command().with_shift(),
    );
    keymap::install(&t.app.ctx, map);
    // Once let go, as Enter does.
    t.key(Key::Enter, MODIFIERS, true);
    assert!(!t.app.cameras.is_capturing());
    t.key(Key::Enter, MODIFIERS, false);
    t.app.finish_capture();
    assert_eq!(t.frames(), [1]);
    // F13 to F19 have other names on Linux, so only their place tells.
    t.step(vec![Event::Key {
        key: Key::F15,
        physical_key: Some(Key::F15),
        pressed: true,
        repeat: false,
        modifiers: MODIFIERS,
    }]);
    assert_eq!(t.app.tab, Tab::Lighting);
    t.shortcut(Key::F18, MODIFIERS);
    assert_eq!(t.app.tab, Tab::Animation);
    t.ok();
}

/// F19, K10: next and previous go around the tab bar, and every one pressed
/// counts, however many come between two frames.
#[test]
fn next_and_previous_tab_step_through_the_tabs() {
    use crate::firmware_keys::MODIFIERS;
    let mut t = TestApp::new();
    t.tab(Tab::Animation);
    let taps = |key, count| {
        let event = move |pressed| Event::Key {
            key,
            physical_key: Some(key),
            pressed,
            repeat: false,
            modifiers: MODIFIERS,
        };
        (0..count)
            .flat_map(|_| [event(true), event(false)])
            .collect::<Vec<_>>()
    };
    t.step(taps(Key::Backslash, 1));
    assert_eq!(t.app.tab, Tab::Export);
    t.step(taps(Key::Backslash, 3));
    assert_eq!(t.app.tab, Tab::Lighting);
    t.step(taps(Key::Backtick, 4));
    assert_eq!(t.app.tab, Tab::Animation);
    t.shortcut(Key::Tab, Modifiers::CTRL);
    assert_eq!(t.app.tab, Tab::Export);
    t.shortcut(Key::Tab, Modifiers::CTRL.plus(Modifiers::SHIFT));
    assert_eq!(t.app.tab, Tab::Animation);
    t.ok();
}

/// K10: holding the capture key asks for a count, which the capture and live
/// view keys answer as Enter and Escape do.
#[test]
fn firmware_keys_answer_the_count_dialog() {
    use crate::firmware_keys::MODIFIERS;
    let mut t = TestApp::new();
    let mut map = t.app.settings.keymap();
    map.remove(Command::Capture, Shortcut::key(Key::Enter));
    keymap::install(&t.app.ctx, map);
    t.key(Key::Enter, MODIFIERS, true);
    t.until("the count dialog", |app| app.animation.dialog_open());
    t.key(Key::Enter, MODIFIERS, true);
    assert!(t.app.animation.dialog_open(), "the key held answered");
    t.key(Key::Enter, MODIFIERS, false);
    t.step(vec![]);
    t.shortcut(Key::Slash, MODIFIERS);
    t.step(vec![]);
    assert!(!t.app.animation.dialog_open());
    assert!(t.frames().is_empty());
    t.shortcut(Key::C, MODIFIERS);
    assert!(t.app.animation.dialog_open());
    t.step(vec![]);
    t.step(vec![Event::Text("2".into())]);
    t.shortcut(Key::Enter, MODIFIERS);
    until_frames(&mut t, 2);
    t.ok();
}

/// K10: a controller's key never edits the text field with focus.
#[test]
fn firmware_keys_leave_text_alone() {
    use crate::firmware_keys::MODIFIERS;
    let mut t = TestApp::new();
    t.tab(Tab::Direct);
    t.row("1.1   Wide");
    t.type_in(egui::accesskit::Role::MultilineTextInput, "First".into());
    // Ctrl+H, Ctrl+U, and Ctrl+W remove text.
    for key in [Key::H, Key::U, Key::Enter] {
        t.shortcut(key, MODIFIERS);
    }
    t.reopen();
    assert_eq!(t.project().shot(t.take.shot_id()).unwrap().notes(), "First");
}

/// Presses or lets go of the linked pad's key that runs `command`.
fn pad_key(t: &mut TestApp, command: Command, pressed: bool) {
    use crate::firmware_keys::{FirmwareKey, of};
    let number = (0..0x100)
        .find(|number| FirmwareKey::of_action(*number) == of(command))
        .unwrap();
    let action = brick_pad_link::Action { number, pressed };
    t.app.pad.say(brick_pad_link::Event::Action(action));
    t.step(vec![]);
}

/// CL4: a linked pad's keys run their commands on the tab shown, whatever
/// the user's shortcuts are, and holding the capture key asks for a count.
#[test]
fn a_linked_pad_runs_commands() {
    let mut t = TestApp::new();
    let mut map = t.app.settings.keymap();
    map.remove(Command::Capture, Shortcut::key(Key::Enter));
    keymap::install(&t.app.ctx, map);
    pad_key(&mut t, Command::Capture, true);
    assert!(!t.app.cameras.is_capturing());
    pad_key(&mut t, Command::Capture, false);
    t.app.finish_capture();
    assert_eq!(t.frames(), [1]);
    pad_key(&mut t, Command::Tab(Tab::Lighting), true);
    assert_eq!(t.app.tab, Tab::Lighting);
    pad_key(&mut t, Command::Tab(Tab::Lighting), false);
    pad_key(&mut t, Command::Tab(Tab::Animation), true);
    pad_key(&mut t, Command::Tab(Tab::Animation), false);
    assert_eq!(t.app.tab, Tab::Animation);

    pad_key(&mut t, Command::Capture, true);
    t.until("the count dialog", |app| app.animation.dialog_open());
    // The repeats of the key held do not answer it, and nor does the pad
    // going.
    thread::sleep(t.app.pad.repeats_in(Instant::now()).unwrap());
    t.step(vec![]);
    t.app.pad.say(brick_pad_link::Event::Lost);
    t.step(vec![]);
    assert!(t.app.animation.dialog_open());
    pad_key(&mut t, Command::Live, true);
    pad_key(&mut t, Command::Live, false);
    t.step(vec![]);
    assert!(!t.app.animation.dialog_open());
    assert_eq!(t.frames(), [1]);
    t.ok();
}

/// CL4: a linked pad's keys work while another program has the keyboard.
#[test]
fn a_linked_pad_works_in_the_background() {
    use crate::firmware_keys::{FirmwareKey, of};
    let mut t = TestApp::new();
    t.app.pad.say(brick_pad_link::Event::Linked(None));
    let key = |t: &mut TestApp, command, pressed| {
        let number = (0..0x100)
            .find(|number| FirmwareKey::of_action(*number) == of(command))
            .unwrap();
        let action = brick_pad_link::Action { number, pressed };
        t.app.pad.say(brick_pad_link::Event::Action(action));
        t.step_with(false, vec![]);
    };
    let tap = |t: &mut TestApp, command| {
        key(t, command, true);
        key(t, command, false);
        t.step_with(false, vec![]);
    };
    tap(&mut t, Command::Tab(Tab::Lighting));
    assert_eq!(t.app.tab, Tab::Lighting);
    tap(&mut t, Command::Tab(Tab::Animation));

    tap(&mut t, Command::Capture);
    t.app.finish_capture();
    assert_eq!(t.frames(), [1]);

    // Held, it brings the program to the front to ask for a count, which the
    // key still held does not answer.
    key(&mut t, Command::Capture, true);
    assert!(!t.app.animation.dialog_open());
    // The time in the tests goes by as they draw.
    for _ in 0..60 {
        t.step_with(false, vec![]);
        if t.app.animation.dialog_open() {
            break;
        }
    }
    assert!(t.app.animation.dialog_open());
    assert!(t.raised);
    key(&mut t, Command::Capture, false);
    assert!(t.app.animation.dialog_open());
    t.step(vec![]);
    t.step_with(false, vec![]);
    assert!(!t.raised, "it comes to the front once");
    tap(&mut t, Command::Live);
    assert!(!t.app.animation.dialog_open());
    tap(&mut t, Command::CaptureCustom);
    assert!(t.app.animation.dialog_open());
    tap(&mut t, Command::Live);
    assert_eq!(t.frames(), [1]);
    t.ok();
}

/// AT2: typing the capture key and leaving for another program captures
/// nothing.
#[test]
fn a_capture_key_held_while_leaving_captures_nothing() {
    let mut t = TestApp::new();
    t.key(Key::Enter, Modifiers::NONE, true);
    t.step_with(false, vec![Event::WindowFocused(false)]);
    t.step_with(false, vec![]);
    t.app.finish_capture();
    assert!(t.frames().is_empty());
    t.ok();
}

/// AT7, K9: a pad's key plays only the last frames, and its knob sets how
/// many, which turns it on and never goes below one.
#[test]
fn a_pad_sets_the_last_frames_to_play() {
    let mut t = TestApp::new();
    let last = |t: &mut TestApp, count: usize| {
        t.step(vec![]);
        let label = t!("anim-last", count = count);
        assert!(t.visible(&label), "{label}");
    };
    let tap = |t: &mut TestApp, command| {
        pad_key(t, command, true);
        pad_key(t, command, false);
    };
    last(&mut t, 12);
    assert!(!t.app.animation.plays_last());
    tap(&mut t, Command::LastFrames);
    assert!(t.app.animation.plays_last());
    tap(&mut t, Command::LastFrames);
    assert!(!t.app.animation.plays_last());
    tap(&mut t, Command::MoreLastFrames);
    assert!(t.app.animation.plays_last());
    last(&mut t, 13);
    for _ in 0..14 {
        tap(&mut t, Command::FewerLastFrames);
    }
    last(&mut t, 1);
    // Typed by a pad that is not linked.
    t.shortcut(Key::Equals, crate::firmware_keys::MODIFIERS);
    last(&mut t, 2);
    t.shortcut(Key::Backspace, crate::firmware_keys::MODIFIERS);
    assert!(!t.app.animation.plays_last());
    t.ok();
}

/// AT29, K9: a pad's key hides all the shot's drawings and shows them again.
#[test]
fn a_pad_hides_and_shows_the_drawings() {
    let mut t = TestApp::new();
    let shot = t.take.shot_id();
    for hidden in [true, false] {
        pad_key(&mut t, Command::Drawings, true);
        pad_key(&mut t, Command::Drawings, false);
        t.step(vec![]);
        assert_eq!(t.project().shot(shot).unwrap().drawings().hidden, hidden);
    }
    t.ok();
}

/// AT8, K9: a pad's knob sets how strong the onion skin is, and its press
/// sets it back.
#[test]
fn a_pad_sets_the_onion_skins_opacity() {
    let mut t = TestApp::new();
    for (command, opacity) in [
        (Command::StrongerOnion, 0.55),
        (Command::StrongerOnion, 0.6),
        (Command::ResetOnion, 0.5),
        (Command::FainterOnion, 0.45),
    ] {
        pad_key(&mut t, command, true);
        pad_key(&mut t, command, false);
        t.step(vec![]);
        let shown = t.app.animation.onion_shown().unwrap();
        assert!((shown - opacity).abs() < 1e-5, "{command:?}: {shown}");
    }
    t.ok();
}

/// K11, CL3: a linked pad is a number pad while the count is typed, and plus
/// gives it in seconds.
#[test]
fn a_pad_types_the_count_and_its_unit() {
    let mut t = TestApp::new();
    let number = |t: &TestApp| crate::number_field::has_keyboard(&t.app.ctx);
    assert!(!number(&t));
    hold_enter(&mut t);
    assert!(number(&t));
    // Plus adds the unit after the number, typed over the one before, and
    // takes it away again.
    let dialog = |t: &mut TestApp, label: &str| {
        t.step(vec![]);
        assert!(t.visible(label), "{label}");
    };
    t.step(vec![Event::Text("2".into())]);
    t.step(vec![Event::Text("+".into())]);
    let fps = t.project().frame_rate().fps();
    dialog(&mut t, &t!("anim-frames-capture", count = 2 * fps));
    t.step(vec![Event::Text("+".into())]);
    dialog(&mut t, &t!("anim-frames-capture", count = 2));
    t.press(Key::Escape);
    t.step(vec![]);
    t.step(vec![]);
    assert!(!t.app.animation.dialog_open());
    assert!(!number(&t));
}

/// AT46: Backspace removes the unit, then the count, and then closes the
/// dialog, but does not when it is held.
#[test]
fn backspace_with_no_count_closes_the_frames_dialog() {
    let mut t = TestApp::new();
    t.capture();
    let held = |t: &mut TestApp| {
        t.step(vec![Event::Key {
            key: Key::Backspace,
            physical_key: Some(Key::Backspace),
            pressed: true,
            repeat: true,
            modifiers: Modifiers::NONE,
        }]);
    };
    t.shortcut(Key::Enter, Modifiers::ALT);
    t.step(vec![Event::Text("2".into())]);
    t.step(vec![Event::Text("+".into())]);
    t.press(Key::Backspace);
    t.step(vec![]);
    assert!(t.visible(&t!("anim-frames-capture", count = 2)));
    t.key(Key::Backspace, Modifiers::NONE, true);
    held(&mut t);
    assert!(t.app.animation.dialog_open());
    t.key(Key::Backspace, Modifiers::NONE, false);
    t.key(Key::Backspace, Modifiers::NONE, true);
    assert!(!t.app.animation.dialog_open());
    held(&mut t);
    t.key(Key::Backspace, Modifiers::NONE, false);

    // The count it opens on is selected, so one press removes all of it,
    // with the unit left behind.
    t.shortcut(Key::Enter, Modifiers::ALT);
    t.step(vec![]);
    t.step(vec![Event::Text("+".into())]);
    t.press(Key::Backspace);
    assert!(t.app.animation.dialog_open());
    t.press(Key::Backspace);
    assert!(!t.app.animation.dialog_open());
    t.step(vec![]);
    assert_eq!(t.frames(), [1]);
    t.ok();
}

/// AT7: turning the limit on or off while playing changes what plays at
/// once, going on from the frame playing when it still plays, even when
/// playback started from a selected frame.
#[test]
fn the_last_frames_limit_changes_while_looping() {
    let mut t = TestApp::new();
    for _ in 0..5 {
        t.capture();
    }
    let tap = |t: &mut TestApp, command| {
        pad_key(t, command, true);
        pad_key(t, command, false);
    };
    let from = |a: &BrickApp| a.animation.cue().map(|cue| cue.from);
    for _ in 0..10 {
        tap(&mut t, Command::FewerLastFrames);
    }
    tap(&mut t, Command::LastFrames);
    tap(&mut t, Command::Loop);
    for selected in [false, true] {
        if selected {
            t.press(Key::Home);
        }
        t.press(Key::Space);
        t.until("the whole take", |a| from(a) == Some(0));
        tap(&mut t, Command::LastFrames);
        t.until("the last two frames", |a| from(a) == Some(3));
        tap(&mut t, Command::MoreLastFrames);
        t.until("the last three frames", |a| from(a) == Some(2));
        // The frame playing is one of those that still play.
        let at = |t: &TestApp| {
            let cue = t.app.animation.cue().unwrap();
            let fps = t.project().frame_rate().fps();
            let index = (cue.started.elapsed().as_secs_f64() * f64::from(fps)) as usize;
            cue.from + index % cue.frames
        };
        while at(&t) != 2 {
            t.step(vec![]);
        }
        pad_key(&mut t, Command::LastFrames, true);
        let after = at(&t);
        assert_eq!(from(&t.app), Some(0));
        pad_key(&mut t, Command::LastFrames, false);
        assert!(after >= 2, "{after}");
        tap(&mut t, Command::FewerLastFrames);
        t.until("the last two frames", |a| from(a) == Some(3));
        tap(&mut t, Command::LastFrames);
        t.press(Key::Space);
        assert!(t.app.animation.cue().is_none());
    }
    t.ok();
}

/// Turns a pad's knob this many clicks, faster than the program draws, with
/// a key held that makes each click run `clockwise` or the other command.
fn pad_turns(t: &mut TestApp, clicks: i32, clockwise: Command, counterclockwise: Command) {
    use crate::firmware_keys::{FirmwareKey, of};
    let command = if clicks > 0 {
        clockwise
    } else {
        counterclockwise
    };
    let number = (0..0x100)
        .find(|n| FirmwareKey::of_action(*n) == of(command))
        .unwrap();
    for _ in 0..clicks.abs() {
        for pressed in [true, false] {
            let action = brick_pad_link::Action { number, pressed };
            t.app.pad.say(brick_pad_link::Event::Action(action));
        }
    }
    t.step(vec![]);
    t.step(vec![]);
}

/// Turns the knob with the drag key held.
fn pad_drags(t: &mut TestApp, clicks: i32) {
    pad_turns(t, clicks, Command::LongerHold, Command::ShorterHold);
}

/// Turns the knob with the key held that selects a lane.
fn pad_picks_lane(t: &mut TestApp, clicks: i32) {
    use Command::{LightingLaneAbove, LightingLaneBelow};
    pad_turns(t, clicks, LightingLaneBelow, LightingLaneAbove);
}

/// AT22, K9: a pad's knob holds the last frame longer in live view, and the
/// selected one in the viewer, as one change to undo.
#[test]
fn a_pad_drags_how_long_a_frame_is_held() {
    let mut t = TestApp::new();
    // Nothing is there to hold yet.
    pad_drags(&mut t, 1);
    for _ in 0..2 {
        t.capture();
    }
    pad_drags(&mut t, 3);
    pad_drags(&mut t, -1);
    assert_eq!(t.frames(), [1, 2, 2, 2]);
    assert!(t.app.animation.frame_shown().is_none());
    // The first frame, down to itself and no less.
    t.press(Key::Home);
    pad_drags(&mut t, 2);
    assert_eq!(t.frames(), [1, 1, 1, 2, 2, 2]);
    assert_eq!(t.app.animation.frame_shown(), Some(2));
    pad_drags(&mut t, -4);
    assert_eq!(t.frames(), [1, 2, 2, 2]);
    t.shortcut(Key::Z, Modifiers::COMMAND);
    assert_eq!(t.frames(), [1, 2]);
    t.ok();
}

/// LT14, K9: a pad's knob drags the selected light keys along the timeline,
/// passing over the light's other keys, as one change to undo.
#[test]
fn a_pad_drags_light_keys() {
    let mut t = TestApp::new();
    let shot = t.take.shot_id();
    let light = t
        .edit()
        .add_light(project::Light {
            id: 0,
            name: "Key".into(),
            rest: None,
            output: project::Output::HomeAssistant(project::Entity {
                entity: "light.key".into(),
                dims: true,
                ..Default::default()
            }),
        })
        .unwrap();
    let mut keys = project::ShotLighting::default();
    for frame in [2, 5] {
        let look = project::Look {
            intensity: 50.0,
            color: None,
        };
        let fade = project::Fade::Linear;
        keys.set_key(light, project::Key { frame, look, fade });
    }
    t.edit().set_lighting(shot, keys).unwrap();
    let frames = |t: &TestApp| -> Vec<u32> {
        let lighting = t.project().shot(shot).unwrap().lighting();
        lighting.keys(light).iter().map(|k| k.frame).collect()
    };
    t.tab(Tab::Lighting);
    // Nothing is selected.
    pad_drags(&mut t, 1);
    assert_eq!(frames(&t), [2, 5]);
    t.shortcut(Key::A, Modifiers::COMMAND);
    pad_drags(&mut t, 2);
    assert_eq!(frames(&t), [4, 7]);
    t.shortcut(Key::Z, Modifiers::COMMAND);
    assert_eq!(frames(&t), [2, 5]);

    // Undoing selected the first, which passes over the other.
    pad_drags(&mut t, 2);
    pad_drags(&mut t, 2);
    assert_eq!(frames(&t), [5, 7]);
    pad_drags(&mut t, -20);
    assert_eq!(frames(&t), [1, 5]);
    t.shortcut(Key::Z, Modifiers::COMMAND);
    assert_eq!(frames(&t), [2, 5]);

    // Moving the playhead onto a key is enough to drag it, and off it none
    // is dragged.
    t.press(Key::Home);
    pad_drags(&mut t, 1);
    assert_eq!(frames(&t), [2, 5]);
    for _ in 0..4 {
        t.press(Key::ArrowRight);
    }
    pad_drags(&mut t, 2);
    assert_eq!(frames(&t), [2, 7]);
    // No server is set up for the light, which is all there is to say.
    assert_eq!(t.app.errors.len(), 1, "{:?}", t.app.errors);
}

/// MC4, K9: a pad's knob drags the selected motion key, and the playhead
/// with it, as one change to undo. The keyboard's keys do too.
#[test]
fn a_pad_drags_motion_keys() {
    let mut t = TestApp::new();
    let shot = t.take.shot_id();
    let axis = t
        .edit()
        .add_axis(project::Axis::new(project::AxisKind::Focus, "Focus".into()))
        .unwrap();
    let mut keys = project::ShotMoco::default();
    for (frame, value) in [(1, 0.0), (4, 100.0)] {
        let fade = project::Fade::Linear;
        keys.set_key(axis, project::MocoKey { frame, value, fade });
    }
    t.edit().set_moco(shot, keys).unwrap();
    let keys = |t: &TestApp| -> Vec<(u32, f32)> {
        let moco = t.project().shot(shot).unwrap().moco();
        moco.keys(axis).iter().map(|k| (k.frame, k.value)).collect()
    };
    // The playhead is on the first key, which is selected.
    t.tab(Tab::Moco);
    pad_drags(&mut t, 2);
    assert_eq!(keys(&t), [(3, 0.0), (4, 100.0)]);
    pad_drags(&mut t, 2);
    assert_eq!(keys(&t), [(4, 100.0), (6, 0.0)]);
    t.shortcut(Key::ArrowLeft, Modifiers::ALT);
    assert_eq!(keys(&t), [(4, 100.0), (5, 0.0)]);
    // A frame on from it, no key is selected.
    t.press(Key::ArrowRight);
    pad_drags(&mut t, 1);
    assert_eq!(keys(&t), [(4, 100.0), (5, 0.0)]);
    t.shortcut(Key::Z, Modifiers::COMMAND);
    assert_eq!(keys(&t), [(1, 0.0), (4, 100.0)]);
    t.ok();
}

/// LT7, LT13, MC4: going through a fade, or onto a key whose white falls
/// between the slider's steps, changes no key.
#[test]
fn stepping_through_a_fade_changes_no_key() {
    let white = |kelvin| Some(project::Color::Kelvin(kelvin));
    let color = |r, g, b| Some(project::Color::Rgb(project::Rgb([r, g, b])));
    for colors in [
        [None, None],
        [white(2715), white(5600)],
        [color(255, 3, 40), color(9, 200, 77)],
        [white(2715), color(9, 200, 77)],
    ] {
        let mut t = TestApp::new();
        let shot = t.take.shot_id();
        let light = t
            .edit()
            .add_light(project::Light {
                id: 0,
                name: "Key".into(),
                rest: None,
                output: project::Output::HomeAssistant(project::Entity {
                    entity: "light.key".into(),
                    dims: true,
                    color: colors
                        .iter()
                        .flatten()
                        .any(|c| matches!(c, project::Color::Rgb(_))),
                    kelvin: Some([2000, 6500]),
                }),
            })
            .unwrap();
        let axis = t
            .edit()
            .add_axis(project::Axis::new(project::AxisKind::Focus, "Focus".into()))
            .unwrap();
        let mut lighting = project::ShotLighting::default();
        let mut moco = project::ShotMoco::default();
        let fade = project::Fade::Smooth;
        for (frame, value, color) in [(2, 13.0, colors[0]), (9, 77.0, colors[1])] {
            let look = project::Look {
                intensity: value,
                color,
            };
            lighting.set_key(light, project::Key { frame, look, fade });
            moco.set_key(axis, project::MocoKey { frame, value, fade });
        }
        t.edit().set_lighting(shot, lighting).unwrap();
        t.edit().set_moco(shot, moco).unwrap();
        let saved = |t: &TestApp| {
            let shot = t.project().shot(shot).unwrap();
            (shot.lighting().clone(), shot.moco().clone())
        };
        let before = saved(&t);
        // The motion keys are the same whatever the light's colors are.
        let tabs: &[Tab] = if colors == [None, None] {
            &[Tab::Lighting, Tab::Moco]
        } else {
            &[Tab::Lighting]
        };
        for &tab in tabs {
            t.tab(tab);
            if tab == Tab::Lighting {
                // Leaves the light selected with none of its keys.
                t.shortcut(Key::A, Modifiers::COMMAND);
                t.press(Key::Escape);
            }
            for key in [Key::ArrowRight, Key::ArrowLeft] {
                for step in 0..11 {
                    t.press(key);
                    assert_eq!(saved(&t), before, "{colors:?} {key:?} {step}");
                }
            }
        }
    }
}

/// LT5, K9: a pad's knob selects the light of the lane above or below, and
/// its key on the playhead's frame, stopping at the ends.
#[test]
fn a_pad_selects_a_light() {
    let mut t = TestApp::new();
    let shot = t.take.shot_id();
    let mut keys = project::ShotLighting::default();
    for id in 1..=3 {
        let light = t
            .edit()
            .add_light(project::Light {
                id: 0,
                name: format!("Light {id}"),
                rest: None,
                output: project::Output::HomeAssistant(project::Entity {
                    entity: format!("light.{id}"),
                    dims: true,
                    ..Default::default()
                }),
            })
            .unwrap();
        assert_eq!(light, id);
        let look = project::Look {
            intensity: 50.0,
            color: None,
        };
        let fade = project::Fade::Linear;
        let frame = 1;
        keys.set_key(light, project::Key { frame, look, fade });
    }
    t.edit().set_lighting(shot, keys).unwrap();
    let frames = |t: &TestApp| {
        let lighting = t.project().shot(shot).unwrap().lighting();
        [1, 2, 3].map(|light| lighting.keys(light)[0].frame)
    };
    t.tab(Tab::Lighting);
    // From none, down is the first, and the drag moves its key alone.
    pad_picks_lane(&mut t, 1);
    pad_drags(&mut t, 4);
    assert_eq!(frames(&t), [5, 1, 1]);
    // The drag took the playhead with it.
    t.press(Key::Home);
    pad_picks_lane(&mut t, 9);
    pad_drags(&mut t, 2);
    assert_eq!(frames(&t), [5, 1, 3]);
    t.press(Key::Home);
    pad_picks_lane(&mut t, -1);
    pad_drags(&mut t, 1);
    assert_eq!(frames(&t), [5, 2, 3]);
    t.press(Key::Home);
    // No key of the first is on the playhead's frame, so none is selected.
    pad_picks_lane(&mut t, -9);
    pad_drags(&mut t, 1);
    assert_eq!(frames(&t), [5, 2, 3]);
}

/// MC3, K9: a pad's knob selects the axis of the lane above or below, and
/// its key on the playhead's frame, stopping at the ends.
#[test]
fn a_pad_selects_an_axis() {
    let mut t = TestApp::new();
    let shot = t.take.shot_id();
    let mut keys = project::ShotMoco::default();
    let axes = [project::AxisKind::Focus, project::AxisKind::Motor].map(|kind| {
        let axis = project::Axis::new(kind, "Axis".into());
        let axis = t.edit().add_axis(axis).unwrap();
        let (frame, value, fade) = (1, 0.0, project::Fade::Linear);
        keys.set_key(axis, project::MocoKey { frame, value, fade });
        axis
    });
    t.edit().set_moco(shot, keys).unwrap();
    let values = |t: &TestApp| {
        let moco = t.project().shot(shot).unwrap().moco();
        axes.map(|axis| moco.keys(axis)[0].value)
    };
    // The first is selected to begin with.
    t.tab(Tab::Moco);
    pad_picks_lane(&mut t, 5);
    t.press(Key::ArrowUp);
    t.step(vec![]);
    let [first, second] = values(&t);
    assert_eq!(first, 0.0);
    assert!(second > 0.0);
    pad_picks_lane(&mut t, -5);
    t.press(Key::ArrowUp);
    t.step(vec![]);
    assert!(values(&t)[0] > 0.0);
    assert_eq!(values(&t)[1], second);
}

/// AU16, K9: a pad's knob selects the sound of the lane above or below,
/// stopping at the ends.
#[test]
fn a_pad_selects_a_sound() {
    let mut t = TestApp::new();
    let shot = t.take.shot_id();
    for name in ["a.wav", "b.wav"] {
        let staged = t.dir.path().join("staged.wav");
        fs::write(&staged, brick_audio::wav(48_000, 1, &[9_000; 48_000])).unwrap();
        t.edit().add_audio_clip(shot, &staged, name, 1).unwrap();
    }
    let frames = |t: &TestApp| -> Vec<i32> {
        let clips = &t.project().shot(shot).unwrap().audio().clips;
        clips.iter().map(|clip| clip.frame).collect()
    };
    t.tab(Tab::Audio);
    // From none, up is the last.
    pad_picks_lane(&mut t, -1);
    pad_drags(&mut t, 3);
    assert_eq!(frames(&t), [1, 4]);
    pad_picks_lane(&mut t, -5);
    pad_drags(&mut t, 1);
    assert_eq!(frames(&t), [2, 4]);
    pad_picks_lane(&mut t, 5);
    pad_drags(&mut t, 1);
    assert_eq!(frames(&t), [2, 5]);
    t.ok();
}

/// LT5: the lanes scroll to the light a key selects, down and back up.
#[test]
fn a_light_selected_with_a_key_is_scrolled_into_view() {
    let mut t = TestApp::new();
    for id in 1..=25 {
        t.edit()
            .add_light(project::Light {
                id: 0,
                name: format!("Light {id}"),
                rest: None,
                output: project::Output::HomeAssistant(project::Entity {
                    entity: format!("light.{id}"),
                    ..Default::default()
                }),
            })
            .unwrap();
    }
    t.tab(Tab::Lighting);
    // Where a light's Mute button is, down the window.
    let at = |t: &TestApp, id| {
        let name = format!("Light {id} · {}", t!("mute"));
        t.button(&name).rect.center().y
    };
    let first = at(&t, 1);
    let bar = t.button(&t!("lighting-follow")).rect.top();
    assert!(at(&t, 25) > bar);
    pad_picks_lane(&mut t, 25);
    assert!(first < at(&t, 25) && at(&t, 25) < bar);
    let top = format!("Light 1 · {}", t!("mute"));
    assert!(t.drawn.iter().all(|widget| widget.name != top));
    // One already in view leaves the lanes where they are.
    let last = at(&t, 25);
    pad_picks_lane(&mut t, -1);
    assert_eq!(at(&t, 25), last);
    pad_picks_lane(&mut t, -25);
    assert_eq!(at(&t, 1), first);
}

/// AT17, AT21, K9: a pad's key collapses the timeline, and its knob sets how
/// wide the frames are while it is shown.
#[test]
fn a_pad_sets_the_width_of_the_frames() {
    use crate::animation::FRAME_WIDTHS;
    let mut t = TestApp::new();
    let turn = |t: &mut TestApp, clicks| {
        pad_turns(t, clicks, Command::WiderFrames, Command::NarrowerFrames);
    };
    let width = |t: &TestApp| t.app.settings.animation().frame_width;
    let (narrowest, widest) = (*FRAME_WIDTHS.start(), *FRAME_WIDTHS.end());
    assert_eq!(width(&t), widest);
    turn(&mut t, -3);
    let narrower = width(&t);
    assert!(narrowest < narrower && narrower < widest);
    turn(&mut t, 1);
    assert!(narrower < width(&t) && width(&t) < widest);
    turn(&mut t, 99);
    assert_eq!(width(&t), widest);
    turn(&mut t, -99);
    assert_eq!(width(&t), narrowest);

    let press = |t: &mut TestApp| {
        pad_key(t, Command::Timeline, true);
        pad_key(t, Command::Timeline, false);
        t.step(vec![]);
        t.app.settings.animation().timeline_collapsed
    };
    assert!(press(&mut t));
    turn(&mut t, 5);
    assert_eq!(width(&t), narrowest);
    assert!(!press(&mut t));
    t.ok();
}
