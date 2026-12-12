use super::*;
use egui::accesskit::Role;

#[test]
fn adding_a_scene_and_shot_through_direct_persists() {
    let mut t = TestApp::new();
    t.tab(Tab::Direct);
    t.click(&t!("direct-add-scene"));
    t.click(&t!("direct-add-shot"));
    t.click(&t!("direct-new-take"));
    t.reopen();
    assert_eq!(t.project().scenes().len(), 2);
    assert_eq!(t.project().scenes()[1].shots()[0].takes().len(), 1);
}

#[test]
fn switching_selection_commits_a_shot_rename() {
    let mut t = TestApp::new();
    t.edit().add_shot(0, "Close").unwrap();
    t.tab(Tab::Direct);
    t.row("1.1   Wide");
    t.type_in(Role::TextInput, "Establishing".into());
    t.row("1.2   Close");
    t.reopen();
    let shots = t.project().scenes()[0].shots();
    assert_eq!(shots[0].name(), "Establishing");
    assert_eq!(shots[1].name(), "Close");
}

#[test]
fn closing_with_focus_in_notes_commits_the_edit() {
    let mut t = TestApp::new();
    t.tab(Tab::Direct);
    t.row("1.1   Wide");
    t.type_in(Role::MultilineTextInput, "Hold for four frames".into());
    t.reopen();
    assert_eq!(
        t.project().shot(t.take.shot_id()).unwrap().notes(),
        "Hold for four frames"
    );
}

#[test]
fn canceling_shot_removal_keeps_the_footage() {
    let mut t = TestApp::new();
    t.capture();
    t.tab(Tab::Direct);
    t.row("1.1   Wide");
    t.click(&t!("direct-remove-shot"));
    t.click(&t!("cancel"));
    assert!(!t.visible(&t!("remove-confirm")));
    t.reopen();
    assert_eq!(t.original(1), gray_jpeg(96, 64));
}

#[test]
fn removing_the_active_shot_leaves_the_scene_editable() {
    let mut t = TestApp::new();
    t.tab(Tab::Direct);
    t.row("1.1   Wide");
    t.click(&t!("direct-remove-shot"));
    t.click(&t!("remove-confirm"));
    assert!(t.project().active().is_none());
    assert!(t.project().scenes()[0].shots().is_empty());
    t.click(&t!("direct-add-shot"));
    t.reopen();
    assert_eq!(t.project().scenes()[0].shots().len(), 1);
}

#[test]
fn a_test_shot_is_saved_outside_the_animation() {
    let mut t = TestApp::new();
    t.capture();
    t.tab(Tab::Cinematography);
    t.click(&t!("cine-capture-test-shot"));
    t.app.finish_capture();
    t.reopen();
    let shot = t.take.shot_id();
    assert_eq!(t.project().shot(shot).unwrap().tests().len(), 1);
    assert!(t.project().test_shot_path(shot, 1).is_file());
    assert_eq!(t.frames(), [1]);
}

#[test]
fn leaving_cinematography_cancels_the_test_shot_countdown() {
    let mut t = TestApp::new();
    t.app.settings.set_capture_delay(60).unwrap();
    t.tab(Tab::Cinematography);
    t.press(Key::Enter);
    assert!(!t.visible(&t!("cine-capture-test-shot")));
    t.tab(Tab::Animation);
    t.tab(Tab::Cinematography);
    assert!(t.visible(&t!("cine-capture-test-shot")));
    assert!(!t.app.cameras.is_capturing());
    assert!(
        t.project()
            .shot(t.take.shot_id())
            .unwrap()
            .tests()
            .is_empty()
    );
}

#[test]
fn unavailable_cinematography_controls_are_disabled() {
    let mut t = TestApp::new();
    t.edit().set_active(None).unwrap();
    t.tab(Tab::Cinematography);
    for name in [
        t!("cine-compare"),
        t!("cine-depth-of-field"),
        t!("cine-capture-test-shot"),
    ] {
        assert!(t.button(&name).disabled, "{name}");
    }
    t.press(Key::Enter);
    assert!(!t.app.cameras.is_capturing());
    t.ok();
}

#[test]
fn escape_returns_from_test_comparison_to_live_view() {
    let mut t = TestApp::new();
    t.tab(Tab::Cinematography);
    t.press(Key::Enter);
    t.app.finish_capture();
    t.click(&t!("cine-compare"));
    assert_eq!(t.button(&t!("cine-compare")).on, Some(true));
    t.press(Key::Escape);
    assert_eq!(t.button(&t!("cine-live-view")).on, Some(true));
    assert!(t.button(&t!("cine-compare")).disabled);
    t.ok();
}

#[test]
fn moving_a_scene_keeps_its_active_take_and_images() {
    let mut t = TestApp::new();
    t.capture();
    t.edit().add_scene("Ending").unwrap();
    t.tab(Tab::Direct);
    t.row("1   Opening");
    t.click(&t!("direct-move-down"));
    t.reopen();
    assert_eq!(t.project().scenes()[1].name(), "Opening");
    let active = t.project().active().unwrap();
    assert_eq!(active.scene, 1);
    assert_eq!(
        fs::read(t.project().full_path(active, 1).unwrap()).unwrap(),
        gray_jpeg(96, 64)
    );
}

#[test]
fn moving_a_shot_to_another_scene_keeps_the_chosen_take() {
    let mut t = TestApp::new();
    t.capture();
    t.edit().add_scene("Ending").unwrap();
    t.tab(Tab::Direct);
    t.row("1.1   Wide");
    t.click(&t!("direct-shot-scene-hint"));
    t.click("2   Ending");
    t.reopen();
    assert!(t.project().scenes()[0].shots().is_empty());
    let active = t.project().active().unwrap();
    assert_eq!(active.scene, 1);
    assert_eq!(
        t.project().shot(active.shot_id()).unwrap().chosen_take(),
        Some(active.take)
    );
    assert_eq!(
        fs::read(t.project().full_path(active, 1).unwrap()).unwrap(),
        gray_jpeg(96, 64)
    );
}
