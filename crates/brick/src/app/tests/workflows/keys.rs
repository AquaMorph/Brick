use super::*;

#[test]
fn holding_enter_does_not_capture_more_frames_after_the_first_is_saved() {
    let mut t = TestApp::new();
    t.key(Key::Enter, Modifiers::NONE, true);
    t.app.finish_capture();
    assert_eq!(t.frames(), [1]);
    // Further presses before release are repeats, even after the camera
    // becomes available again.
    for _ in 0..3 {
        t.key(Key::Enter, Modifiers::NONE, true);
    }
    t.key(Key::Enter, Modifiers::NONE, false);
    t.app.finish_capture();
    assert_eq!(t.frames(), [1]);
    t.capture();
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
    map.add(Command::Capture, Shortcut::key(Key::F12)).unwrap();
    t.app.settings.set_keymap(&map).unwrap();
    keymap::install(&t.app.ctx, t.app.settings.keymap());
    t.press(Key::Enter);
    t.app.finish_capture();
    assert!(t.frames().is_empty());
    t.press(Key::F12);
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
