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
/// meanwhile, and lets it go.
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
        thread::sleep(Duration::from_millis(5));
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

#[test]
fn the_capture_menu_captures_frames_one_after_another() {
    let mut t = TestApp::new();
    t.file(FileAction::Capture(4));
    until_frames(&mut t, 4);
    t.ok();
}

#[test]
fn capturing_during_a_series_stops_it() {
    let mut t = TestApp::new();
    t.file(FileAction::Capture(10));
    t.step(vec![]);
    t.press(Key::Enter);
    t.app.finish_capture();
    for _ in 0..10 {
        t.step(vec![]);
    }
    t.app.finish_capture();
    assert!(t.frames().len() < 10, "{:?}", t.frames());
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
