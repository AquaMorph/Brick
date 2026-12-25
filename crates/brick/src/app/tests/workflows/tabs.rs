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
    t.app.settings.change(|p| p.capture_delay = 60).unwrap();
    t.tab(Tab::Cinematography);
    t.press(Key::Enter);
    assert!(!t.visible(&t!("cine-capture-test-shot")));
    assert!(t.button(&t!("cine-flicker-menu")).disabled);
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
fn without_an_active_take_cinematography_has_no_controls() {
    let mut t = TestApp::new();
    t.edit().set_active(None).unwrap();
    t.tab(Tab::Cinematography);
    for name in [
        t!("cine-compare"),
        t!("cine-flicker-menu"),
        t!("cine-depth-of-field"),
        t!("cine-capture-test-shot"),
    ] {
        assert!(!t.visible(&name), "{name}");
    }
    t.press(Key::Enter);
    assert!(!t.app.cameras.is_capturing());
    t.ok();
}

#[cfg(debug_assertions)]
#[test]
fn without_an_active_take_the_take_tabs_lead_to_direct() {
    let mut t = TestApp::with_camera("simulated-moon-base", camera::simulated_backend());
    t.tab(Tab::Animation);
    assert!(!t.visible(&t!("no-take-open-direct")));
    t.edit().set_active(None).unwrap();
    for tab in [
        Tab::Audio,
        Tab::Lighting,
        Tab::Cinematography,
        Tab::Moco,
        Tab::Animation,
    ] {
        t.tab(tab);
        t.click(&t!("no-take-open-direct"));
        assert_eq!(t.app.tab, Tab::Direct, "{tab:?}");
    }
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
    assert_eq!(t.button(&t!("live-view")).on, Some(true));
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

#[test]
fn flicker_test_can_be_canceled_restarted_and_played_without_saving() {
    let mut t = TestApp::new();
    t.tab(Tab::Cinematography);
    let menu = t!("cine-flicker-menu");
    let capture = t!("cine-capture-test-shot");
    let idle = t.button(&capture).rect;
    assert_eq!(idle.right(), t.button(&menu).rect.left());
    assert!(!t.visible(&t!("cine-flicker")));
    t.click(&menu);
    assert!(t.visible(&t!("cine-flicker")));
    t.press(Key::Escape);
    t.step(vec![]);
    assert!(!t.visible(&t!("cine-flicker")));
    assert_eq!(idle, t.button(&capture).rect);
    t.click(&menu);
    t.click(&t!("cine-flicker"));
    assert!(t.visible(&t!("cancel")));
    assert!(!t.visible(&capture));
    assert!(!t.visible(&t!("cine-flicker")));
    t.click(&t!("cancel"));
    t.until("camera ready", |a| !a.cameras.is_capturing());
    t.click(&menu);
    t.click(&t!("cine-flicker"));
    t.press(Key::Enter);
    let start = Instant::now();
    while !t.visible(&t!("cine-flicker-clear")) {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "{:?}",
            t.app.errors
        );
        t.step(vec![]);
        thread::sleep(Duration::from_millis(5));
    }
    let play = t!("cine-flicker-play", fps = t.project().frame_rate().fps());
    let variation = t!("cine-flicker-heat");
    assert_eq!(t.button(&variation).on, Some(true));
    t.click(&play);
    assert_eq!(t.button(&variation).on, Some(false));
    t.click(&t!("cine-flicker-stop"));
    assert_eq!(t.button(&variation).on, Some(true));
    t.click(&play);
    t.click(&variation);
    assert_eq!(t.button(&play).on, Some(false));
    t.click(&t!("cine-flicker-clear"));
    assert!(!t.visible(&t!("cine-flicker-heat")));
    assert!(!t.visible(&t!("cine-flicker")));
    assert_eq!(idle, t.button(&capture).rect);
    assert!(
        t.project()
            .shot(t.take.shot_id())
            .unwrap()
            .tests()
            .is_empty()
    );
    assert!(t.frames().is_empty());
    t.ok();
}

#[test]
fn compare_two_tests_with_monitoring_enabled() {
    let mut t = TestApp::new();
    t.tab(Tab::Cinematography);
    t.click(&t!("cine-monitor"));
    t.click(&t!("cine-peaking"));
    t.click(&t!("cine-zebras"));
    t.press(Key::Escape);
    for _ in 0..2 {
        t.press(Key::Enter);
        t.app.finish_capture();
    }
    t.click(&t!("cine-compare"));
    t.click(&t!("cine-source-pick", letter = "B"));
    assert!(!t.visible(&t!("cine-source-test", number = 2)));
    t.press(Key::Escape);
    assert_eq!(t.button(&t!("cine-compare")).on, Some(true));
    t.click(&t!("cine-source-pick", letter = "B"));
    t.click(&t!("cine-source-test", number = 1));
    t.click(&t!("cine-wipe"));
    t.click(&t!("difference"));
    t.click(&t!("cine-flip"));
    let source = |letter: &str, n: u32| {
        t!(
            "cine-source",
            letter = letter,
            source = t!("cine-source-test", number = n)
        )
    };
    t.click(&source("B", 1));
    assert_eq!(t.button(&source("B", 1)).on, Some(true));
    t.click(&source("A", 2));
    assert_eq!(t.button(&source("A", 2)).on, Some(true));
    t.click(&t!("cine-source-pick", letter = "A"));
    t.click(&t!("cine-source-test", number = 1));
    assert!(t.visible(&source("A", 1)));
    assert!(t.visible(&source("B", 2)));
    t.ok();
}

#[test]
fn monitor_switches_enable_full_width_sliders_and_inline_colors() {
    let mut t = TestApp::new();
    t.tab(Tab::Cinematography);
    t.click(&t!("cine-monitor-hint"));
    t.step(vec![]);
    let sensitivity = t!("cine-sensitivity");
    let threshold = t!("cine-threshold");
    assert!(t.button(&sensitivity).disabled);
    assert!(t.button(&threshold).disabled);
    t.click(&t!("cine-peaking"));
    assert!(!t.button(&sensitivity).disabled);
    let rail = t.button(&sensitivity).rect;
    assert!(rail.width() >= 200.0);
    assert_eq!(rail.x_range(), t.button(&threshold).rect.x_range());
    t.click(&t!("cine-custom-color"));
    assert!(t.visible(&t!("lighting-channel-green")));
    let red = t!("cine-peak-color", hex = "#FF453A");
    t.click(&red);
    assert_eq!(t.button(&red).on, Some(true));
    assert!(!t.visible(&t!("lighting-channel-green")));
    t.click(&t!("cine-zebras"));
    assert!(!t.button(&threshold).disabled);
    t.press(Key::Escape);
    assert!(!t.visible(&sensitivity));
    assert_eq!(t.button(&t!("cine-monitor")).on, Some(true));
    t.ok();
}

#[test]
fn monitor_hides_and_restores_only_the_selected_aids() {
    let mut t = TestApp::new();
    t.tab(Tab::Cinematography);
    let monitor = t!("cine-monitor");
    let arrow = t!("cine-monitor-hint");
    let peaking = t!("cine-peaking");
    let zebras = t!("cine-zebras");
    t.click(&arrow);
    t.click(&peaking);
    t.press(Key::Escape);
    t.click(&monitor);
    assert_eq!(t.button(&monitor).on, Some(false));
    assert!(!t.visible(&peaking));
    t.click(&arrow);
    assert_eq!(t.button(&peaking).on, Some(true));
    assert_eq!(t.button(&zebras).on, Some(false));
    assert_eq!(t.button(&monitor).on, Some(false));
    t.press(Key::Escape);
    t.click(&monitor);
    assert_eq!(t.button(&monitor).on, Some(true));
    assert!(!t.visible(&peaking));
    t.click(&arrow);
    assert_eq!(t.button(&peaking).on, Some(true));
    assert_eq!(t.button(&zebras).on, Some(false));
    t.ok();
}

#[test]
fn monitor_follows_the_user_across_takes_scenes_and_reopening() {
    let mut t = TestApp::new();
    t.tab(Tab::Cinematography);
    let monitor = t!("cine-monitor");
    let arrow = t!("cine-monitor-hint");
    let red = t!("cine-peak-color", hex = "#FF453A");
    t.click(&arrow);
    t.click(&t!("cine-peaking"));
    t.click(&red);
    t.press(Key::Escape);
    let saved = t.app.settings.cinematography().monitor;
    assert_eq!(saved.aids().unwrap().peaking.unwrap().1, [255, 69, 58]);

    let first = t.take.shot_id();
    let next = t.edit().add_take(first).unwrap();
    let scene = t.edit().add_scene("Ending").unwrap();
    let shot = t.edit().add_shot(scene, "Close").unwrap();
    let other = t.edit().add_take(shot).unwrap();
    for take in [next, other] {
        t.edit().set_active(Some(take)).unwrap();
        t.step(vec![]);
        assert_eq!(t.button(&monitor).on, Some(true));
        assert_eq!(t.app.settings.cinematography().monitor, saved);
    }
    t.click(&monitor);
    t.reopen();
    t.tab(Tab::Cinematography);
    assert_eq!(t.button(&monitor).on, Some(false));
    t.click(&arrow);
    assert_eq!(t.button(&red).on, Some(true));
    assert_eq!(t.button(&t!("cine-peaking")).on, Some(true));
    assert_eq!(t.button(&t!("cine-zebras")).on, Some(false));
    t.press(Key::Escape);
    t.click(&monitor);
    assert_eq!(t.app.settings.cinematography().monitor, saved);
    t.ok();
}

/// C19: the Orientation switches turn the camera for the active shot, its
/// captures record it, and a shot first used afterward keeps the camera
/// mounted as it was.
#[test]
fn a_camera_mounted_upside_down_turns_the_shot() {
    let mut t = TestApp::new();
    let shot = t.take.shot_id();
    assert_eq!(
        t.project().shot(shot).unwrap().orientation(),
        Some(camera::Orientation::default())
    );
    t.tab(Tab::Cinematography);
    t.click(&t!("cine-upside-down"));
    t.ok();
    let upside_down = camera::Orientation {
        upside_down: true,
        mirrored: false,
    };
    assert_eq!(
        t.project().shot(shot).unwrap().orientation(),
        Some(upside_down)
    );
    assert_eq!(t.app.cameras.orientation(), upside_down);
    assert_eq!(t.button(&t!("cine-upside-down")).on, Some(true));
    assert_eq!(t.button(&t!("cine-mirrored")).on, Some(false));

    // The section collapses to its heading and opens again (CT1).
    t.click(&t!("cine-orientation"));
    for _ in 0..30 {
        t.step(vec![]);
    }
    assert!(!t.visible(&t!("cine-upside-down")));
    t.click(&t!("cine-orientation"));
    for _ in 0..30 {
        t.step(vec![]);
    }
    assert!(t.visible(&t!("cine-upside-down")));

    t.tab(Tab::Animation);
    t.capture();
    assert_eq!(
        t.project().take(t.take).unwrap().orientation(1),
        upside_down
    );
    assert_eq!(t.original(1), gray_jpeg(96, 64));

    let scene = shot.scene;
    let second = t.edit().add_shot(scene, "Close").unwrap();
    let take = t.edit().add_take(second).unwrap();
    t.edit().set_active(Some(take)).unwrap();
    t.step(vec![]);
    assert_eq!(
        t.project().shot(second).unwrap().orientation(),
        Some(upside_down)
    );
    t.reopen();
    assert_eq!(
        t.project().take(t.take).unwrap().orientation(1),
        upside_down
    );
}

#[test]
fn notes_written_beside_a_tab_are_kept_by_the_direct_tab() {
    let mut t = TestApp::new();
    // The Direct tab has the take's notes loaded before they change.
    t.tab(Tab::Direct);
    for tab in [
        Tab::Audio,
        Tab::Lighting,
        Tab::Cinematography,
        Tab::Moco,
        Tab::Animation,
    ] {
        t.tab(tab);
        assert!(
            !t.inputs
                .iter()
                .any(|(role, _)| *role == Role::MultilineTextInput)
        );
        t.click(&t!("notes-show"));
        t.step(vec![]);
        assert!(t.visible(&t!("notes-hide")));
    }
    t.tab(Tab::Animation);
    type_in_notes(&mut t, 0, "Golden hour");
    type_in_notes(&mut t, 1, "Track in slowly");
    type_in_notes(&mut t, 2, "The cape snagged");
    // Written as the take's field lost its focus to the tab switch.
    t.tab(Tab::Direct);
    t.ok();
    assert_eq!(
        t.project().take(t.take).unwrap().notes(),
        "The cape snagged"
    );
    // Closing writes what the Direct tab holds, which must be the new notes.
    t.reopen();
    let take = t.take;
    assert_eq!(
        t.project().scene(take.scene).unwrap().notes(),
        "Golden hour"
    );
    assert_eq!(
        t.project().shot(take.shot_id()).unwrap().notes(),
        "Track in slowly"
    );
    assert_eq!(t.project().take(take).unwrap().notes(), "The cape snagged");
}

#[test]
fn notes_written_on_the_direct_tab_show_beside_another_tab() {
    let mut t = TestApp::new();
    t.tab(Tab::Direct);
    t.row("1.1   Wide");
    t.type_in(Role::MultilineTextInput, "Hold for four frames".into());
    t.tab(Tab::Lighting);
    t.ok();
    let shot = t.take.shot_id();
    assert_eq!(
        t.project().shot(shot).unwrap().notes(),
        "Hold for four frames"
    );
    t.click(&t!("notes-show"));
    type_in_notes(&mut t, 1, "Hold for six frames");
    t.click(&t!("notes-hide"));
    t.step(vec![]);
    t.ok();
    assert_eq!(
        t.project().shot(shot).unwrap().notes(),
        "Hold for six frames"
    );
    // The Direct tab shows the shot's notes as changed.
    t.tab(Tab::Direct);
    t.reopen();
    assert_eq!(
        t.project().shot(shot).unwrap().notes(),
        "Hold for six frames"
    );
}

#[test]
fn notes_take_the_place_of_the_other_panels() {
    let mut t = TestApp::new();
    // On the Animation tab, beside the viewer.
    t.press(Key::X);
    assert_eq!(t.app.settings.animation().sidebar(), Sidebar::XSheet);
    t.click(&t!("notes-show"));
    assert_eq!(t.app.settings.animation().sidebar(), Sidebar::Notes);
    assert!(!t.app.settings.animation().xsheet_shown);
    t.press(Key::D);
    assert_eq!(t.app.settings.animation().sidebar(), Sidebar::Drawing);
    t.press(Key::N);
    assert_eq!(t.app.settings.animation().sidebar(), Sidebar::Notes);
    t.press(Key::N);
    assert_eq!(t.app.settings.animation().sidebar(), Sidebar::None);

    // Beside the Audio tab's details, in the X-sheet's place.
    t.tab(Tab::Audio);
    t.click(&t!("xsheet-show"));
    assert_eq!(t.app.settings.audio().side, SidePanel::XSheet);
    t.click(&t!("notes-show"));
    assert_eq!(t.app.settings.audio().side, SidePanel::Notes);
    t.press(Key::X);
    assert_eq!(t.app.settings.audio().side, SidePanel::XSheet);
    t.press(Key::N);
    assert_eq!(t.app.settings.audio().side, SidePanel::Notes);

    // The Cinematography tab has only the notes there.
    t.tab(Tab::Cinematography);
    assert!(!t.visible(&t!("xsheet-show")));
    t.press(Key::N);
    assert!(t.app.settings.cinematography().notes_shown);
    t.step(vec![]);
    assert!(t.visible(&t!("notes-hide")));
    t.ok();
}

#[test]
fn the_lines_between_the_notes_are_dragged_and_remembered() {
    let mut t = TestApp::new();
    t.press(Key::N);
    // The panel slides in by the clock.
    for _ in 0..30 {
        t.step(vec![]);
    }
    let fields = |t: &TestApp| {
        let mut fields: Vec<_> = t
            .inputs
            .iter()
            .filter(|(role, _)| *role == Role::MultilineTextInput)
            .map(|(_, at)| at.y)
            .collect();
        fields.sort_by(f32::total_cmp);
        fields
    };
    let before = fields(&t);
    assert_eq!(
        t.app.settings.notes_split(),
        crate::notes_panel::DEFAULT_SPLIT
    );
    // The line between the shot's and the take's notes, under the shot's
    // field, dragged up by 100 points. The fields are as tall as each
    // other, so the room between their middles is a field, a line, and a
    // title.
    use crate::notes_panel::{DIVIDER_HEIGHT, TITLE_HEIGHT};
    let field = before[2] - before[1] - DIVIDER_HEIGHT - TITLE_HEIGHT;
    let x = t.inputs[0].1.x;
    let from = egui::pos2(x, before[1] + field / 2.0 + DIVIDER_HEIGHT / 2.0);
    let to = from - egui::vec2(0.0, 100.0);
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    t.step(vec![Event::PointerMoved(from)]);
    t.step(vec![button(from, true)]);
    for step in 1..=5 {
        t.step(vec![Event::PointerMoved(from.lerp(to, step as f32 / 5.0))]);
    }
    t.step(vec![button(to, false)]);
    t.step(vec![Event::PointerGone]);
    t.ok();
    let split = t.app.settings.notes_split();
    assert!(split[1] < crate::notes_panel::DEFAULT_SPLIT[1], "{split:?}");
    assert!((split[0] - crate::notes_panel::DEFAULT_SPLIT[0]).abs() < 1e-6);
    // The shot's field is shorter and the take's taller, so its middle
    // moved up.
    let after = fields(&t);
    assert!(after[2] < before[2] - 40.0, "{before:?} {after:?}");
}

/// DT4: captures go to the take made active, and adding one does not make
/// it so.
#[test]
fn making_a_take_active_sends_captures_to_it() {
    let mut t = TestApp::new();
    t.capture();
    t.tab(Tab::Direct);
    t.row("1.1   Wide");
    t.click(&t!("direct-new-take"));
    t.step(vec![]);
    assert_eq!(t.project().active(), Some(t.take));
    t.click(&t!("direct-make-active"));
    t.step(vec![]);
    let second = t.take.shot_id().take(2);
    assert_eq!(t.project().active(), Some(second));
    assert!(!t.visible(&t!("direct-make-active")));
    assert!(t.says(&t!("direct-active-take-note")), "{:?}", t.labels);
    t.tab(Tab::Animation);
    t.capture();
    t.ok();
    assert_eq!(t.frames(), [1]);
    assert_eq!(t.project().take(second).unwrap().frames(), [1]);
}

/// DT7: removing a scene or a take asks first, and takes only the one
/// asked about to the trash.
#[test]
fn removing_a_scene_or_take_asks_first_and_removes_only_it() {
    let mut t = TestApp::new();
    t.capture();
    let second = t.take.shot_id().take(2);
    t.edit().add_scene("Ending").unwrap();
    t.tab(Tab::Direct);
    t.row("1.1   Wide");
    // It selects the take it adds.
    t.click(&t!("direct-new-take"));
    t.step(vec![]);
    assert!(t.project().take(second).is_some());
    t.click(&t!("direct-remove-take"));
    t.step(vec![]);
    assert!(t.project().take(second).is_some());
    assert!(t.says(&t!("remove-trash-note")), "{:?}", t.labels);
    t.click(&t!("remove-confirm"));
    assert!(t.project().take(second).is_none());
    assert_eq!(t.project().removed().len(), 1);

    t.row("2   Ending");
    t.click(&t!("direct-remove-scene"));
    t.step(vec![]);
    t.press(Key::Escape);
    t.step(vec![]);
    assert!(!t.visible(&t!("remove-confirm")));
    assert_eq!(t.project().scenes().len(), 2);
    t.click(&t!("direct-remove-scene"));
    t.click(&t!("remove-confirm"));
    t.reopen();
    let scenes: Vec<&str> = t
        .project()
        .scenes()
        .iter()
        .map(project::Scene::name)
        .collect();
    assert_eq!(scenes, ["Opening"]);
    assert_eq!(t.frames(), [1]);
    assert_eq!(t.original(1), gray_jpeg(96, 64));
}

/// U5: whatever goes wrong is said on every tab, and with no project open,
/// until the user dismisses it.
#[test]
fn errors_are_shown_everywhere_until_dismissed() {
    let mut t = TestApp::new();
    t.app.errors = vec!["The first problem".into(), "The second problem".into()];
    for tab in Tab::ALL {
        t.tab(tab);
        for error in ["The first problem", "The second problem"] {
            assert!(t.says(error), "{tab:?}: {:?}", t.labels);
        }
    }
    t.click(&t!("dismiss"));
    assert_eq!(t.app.errors, ["The first problem"]);
    t.file(FileAction::Close);
    t.step(vec![]);
    assert!(t.app.project.is_none());
    assert!(t.says("The first problem"), "{:?}", t.labels);
}

#[test]
fn empty_tabs_show_buddy_and_lead_to_the_next_step() {
    let mut t = TestApp::new();
    let buddy = t!("title-card-buddy");
    // Nothing in the shot to hear, on the set, or on the rig.
    for (tab, next) in [
        (Tab::Audio, t!("audio-add")),
        (Tab::Lighting, t!("lighting-add-light")),
        (Tab::Moco, t!("moco-add-axis")),
    ] {
        t.tab(tab);
        assert!(t.visible(&buddy), "{tab:?}");
        assert!(t.visible(&next), "{tab:?}");
    }
    // The rig's button opens the same menu as the toolbar's.
    t.click(&t!("moco-add-axis"));
    t.step(vec![]);
    t.click(&t!("moco-axis-focus"));
    t.step(vec![]);
    assert_eq!(t.project().axes().len(), 1);
    assert!(!t.visible(&buddy));

    // From a new shot to a take of it, each step under Buddy.
    t.tab(Tab::Direct);
    let scene = t.edit().add_scene("Ending").unwrap();
    t.step(vec![]);
    t.row("2   Ending");
    assert!(t.visible(&buddy));
    t.click(&t!("direct-add-shot"));
    t.step(vec![]);
    assert_eq!(t.project().scenes()[scene].shots().len(), 1);
    assert!(t.visible(&buddy));
    t.click(&t!("direct-new-take"));
    t.step(vec![]);
    assert_eq!(t.project().scenes()[scene].shots()[0].takes().len(), 1);
    assert!(!t.visible(&buddy));
    t.ok();
}
