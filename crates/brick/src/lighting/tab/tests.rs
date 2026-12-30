use super::*;
use crate::animation::{AnimationTab, Beside};
use crate::notes_panel::NotesPanel;

fn at(playhead: usize) -> LaneTimeline {
    let mut timeline = LaneTimeline::new(HEADER_WIDTH);
    timeline.playhead = playhead;
    timeline
}
use brick_project::{Color, Fixture, Preset};

fn key(frame: u32, intensity: f32) -> Key {
    Key {
        frame,
        look: Look {
            intensity,
            color: None,
        },
        fade: Fade::Linear,
    }
}

fn light(id: u32) -> Light {
    Light {
        id,
        name: "Key".into(),
        rest: None,
        output: Output::Dmx(Fixture {
            channels: Preset::Dimmer.channels(),
            ..Fixture::default()
        }),
    }
}

fn project_with_lights(count: usize) -> (tempfile::TempDir, Project) {
    let dir = tempfile::tempdir().unwrap();
    let mut project = Project::create(
        &dir.path().join("Film"),
        "Film",
        brick_project::FrameRate::default(),
    )
    .unwrap();
    for _ in 0..count {
        project.add_light(light(0)).unwrap();
    }
    (dir, project)
}

#[test]
fn a_key_edited_in_its_details_never_lands_on_another() {
    let mut lighting = ShotLighting::default();
    lighting.set_key(1, key(1, 10.0));
    lighting.set_key(1, key(5, 50.0));
    let mut tab = LightingTab::default();
    tab.select_only(1, 1);

    // Typed onto the key on frame 5: the new intensity is kept, on the
    // frame it was on.
    tab.edit_key(&lighting, 1, key(1, 10.0), key(5, 20.0));
    let held: Vec<(u32, Key)> = tab.held.iter().map(|h| (h.from, h.key)).collect();
    assert_eq!(held, [(1, key(1, 20.0))]);
    assert_eq!(tab.key, Some(1));

    // Typed onto a free frame, it moves there, still selected.
    tab.edit_key(&lighting, 1, key(1, 20.0), key(3, 20.0));
    let held: Vec<(u32, Key)> = tab.held.iter().map(|h| (h.from, h.key)).collect();
    assert_eq!(held, [(1, key(3, 20.0))]);
    assert_eq!(tab.key, Some(3));
    assert!(tab.picked.contains(&(1, 3)) && !tab.picked.contains(&(1, 1)));
}

#[test]
fn key_changes_are_undone_and_redone_in_turn() {
    let (_dir, mut project) = project_with_lights(1);
    let scene = project.add_scene("Scene").unwrap();
    let shot = project.add_shot(scene, "Shot").unwrap();
    let take = project.add_take(shot).unwrap();
    project.set_active(Some(take)).unwrap();
    let light = project.lights()[0].id;
    let ctx = egui::Context::default();
    // No camera: the test must not depend on the hardware it runs on.
    let mut cameras = Cameras::with_backends(&ctx, None, Vec::new());
    let mut remembered = Remembered::default();
    let mut tab = LightingTab::default();
    // Draws the tab once with `commands` given, as the shortcuts and the
    // transport bar's buttons give them.
    let mut frame = |tab: &mut LightingTab, project: &mut Project, commands: &[Command]| {
        tab.commands.extend_from_slice(commands);
        let mut errors = Vec::new();
        crate::ui_test::run(&ctx, egui::RawInput::default(), |ui| {
            tab.ui(
                ui,
                project,
                &mut cameras,
                &HomeAssistantSettings::default(),
                &mut Beside::new(
                    &mut AnimationTab::default(),
                    &mut 400,
                    &mut NotesPanel::default(),
                ),
                &mut errors,
                &mut remembered,
            );
        });
        assert!(errors.is_empty(), "{errors:?}");
    };
    frame(&mut tab, &mut project, &[]);

    // A key put on frame 3, then made brighter: two changes.
    let mut errors = Vec::new();
    for intensity in [40.0, 80.0] {
        let saved = project.shot(shot).unwrap().lighting().clone();
        let change = Change::Key {
            light,
            key: key(3, intensity),
        };
        tab.apply(&mut project, shot, &saved, vec![change], &mut errors);
    }
    assert!(errors.is_empty(), "{errors:?}");
    let on_three = |project: &Project| {
        let lighting = project.shot(shot).unwrap().lighting();
        lighting.key(light, 3).map(|key| key.look.intensity)
    };
    assert_eq!(on_three(&project), Some(80.0));

    frame(&mut tab, &mut project, &[Command::LightingUndo]);
    assert_eq!(on_three(&project), Some(40.0));
    frame(&mut tab, &mut project, &[Command::LightingUndo]);
    assert_eq!(on_three(&project), None);
    // Nothing left to undo.
    frame(&mut tab, &mut project, &[Command::LightingUndo]);
    assert_eq!(on_three(&project), None);
    frame(&mut tab, &mut project, &[Command::LightingRedo]);
    assert_eq!(on_three(&project), Some(40.0));
    frame(&mut tab, &mut project, &[Command::LightingRedo]);
    assert_eq!(on_three(&project), Some(80.0));
    // The key that changed is selected, at the playhead.
    assert_eq!((tab.selected, tab.key), (Some(light), Some(3)));
    assert_eq!(tab.timeline.playhead, 2);
    // And undone again after the redo.
    frame(&mut tab, &mut project, &[Command::LightingUndo]);
    assert_eq!(on_three(&project), Some(40.0));

    // The light removed while it has no keys, its undone ones never come
    // back without it (LT10).
    frame(&mut tab, &mut project, &[Command::LightingUndo]);
    assert_eq!(on_three(&project), None);
    project.remove_light(light).unwrap();
    frame(&mut tab, &mut project, &[Command::LightingRedo]);
    assert_eq!(on_three(&project), None);
    assert!(tab.history.undo.is_empty() && tab.history.redo.is_empty());
}

#[test]
fn keys_move_together_but_never_onto_others() {
    let mut lighting = ShotLighting::default();
    for frame in [2, 3, 6] {
        lighting.set_key(1, key(frame, 50.0));
    }
    lighting.set_key(2, key(4, 50.0));
    let keys = vec![(1, key(2, 50.0)), (1, key(3, 50.0)), (2, key(4, 50.0))];
    let dims = |_| true;
    // Each key moves past where another of the moving keys was.
    let moved = shifted(&lighting, &keys, 1, 10.0, dims).unwrap();
    let frames: Vec<KeyId> = moved.iter().map(|(l, k)| (*l, k.frame)).collect();
    assert_eq!(frames, [(1, 3), (1, 4), (2, 5)]);
    assert!(moved.iter().all(|(_, k)| k.look.intensity == 60.0));
    // Frame 3 lands on the key on frame 6.
    assert!(shifted(&lighting, &keys, 3, 0.0, dims).is_none());
    // And never before the first frame.
    assert!(shifted(&lighting, &keys, -2, 0.0, dims).is_none());
    // A light that does not dim is on or off.
    let off = shifted(&lighting, &keys, 0, -30.0, |_| false).unwrap();
    assert!(off.iter().all(|(_, k)| k.look.intensity == 0.0));
}

#[test]
fn keys_are_copied_as_text_and_pasted_at_the_playhead() {
    let keys = vec![
        (
            1,
            Key {
                fade: Fade::SlowIn,
                ..key(10, 30.0)
            },
        ),
        (1, key(14, 80.0)),
        (2, key(12, 50.0)),
    ];
    let text = keys_to_text(&keys);
    assert!(text.starts_with(CLIPBOARD_HEADER), "{text}");
    let clip = keys_from_text(&text).unwrap();
    let frames: Vec<u32> = clip.keys(1).iter().map(|k| k.frame).collect();
    assert_eq!(frames, [1, 5]);
    assert_eq!(clip.keys(1)[0].fade, Fade::SlowIn);
    assert_eq!(clip.keys(2)[0].frame, 3);
    // Other text is never taken for keys.
    assert!(keys_from_text("[[tracks]]\nlight = 1").is_none());
    assert!(keys_from_text("hello").is_none());

    let (_dir, project) = project_with_lights(2);
    let mut tab = LightingTab {
        timeline: at(19),
        ..LightingTab::default()
    };
    let mut changes = Vec::new();
    tab.paste(&text, &project, &mut changes);
    let Change::Keys { put, remove } = &changes[0] else {
        panic!("keys");
    };
    assert!(remove.is_empty());
    let pasted: Vec<KeyId> = put.iter().map(|(l, k)| (*l, k.frame)).collect();
    assert_eq!(pasted, [(1, 20), (1, 24), (2, 22)]);
    assert_eq!(tab.picked.len(), 3);

    // One light's keys go onto the selected light, as it can show them.
    let one = keys_to_text(&[(
        1,
        Key {
            look: Look {
                intensity: 40.0,
                color: Some(Color::Kelvin(3_200)),
            },
            ..key(7, 0.0)
        },
    )]);
    tab.selected = Some(2);
    tab.timeline.playhead = 0;
    let mut changes = Vec::new();
    tab.paste(&one, &project, &mut changes);
    let Change::Keys { put, .. } = &changes[0] else {
        panic!("keys");
    };
    assert_eq!(put[0].0, 2);
    assert_eq!(put[0].1.frame, 1);
    assert_eq!(put[0].1.look.color, None, "a dimmer takes no color");
}

#[test]
fn new_keys_look_as_the_light_does_there() {
    let mut lighting = ShotLighting::default();
    lighting.set_key(1, key(1, 0.0));
    lighting.set_key(1, key(11, 100.0));
    let tab = LightingTab {
        timeline: at(5),
        ..LightingTab::default()
    };
    let Change::Key { key, .. } = tab.new_key(&light(1), &lighting) else {
        panic!("a key");
    };
    assert_eq!(key.frame, 6);
    assert!((key.look.intensity - 50.0).abs() < 1e-3);
    // Without keys, the light's own look.
    let Change::Key { key, .. } = tab.new_key(&light(2), &ShotLighting::default()) else {
        panic!("a key");
    };
    assert_eq!(key.look.intensity, MAX_INTENSITY);
}

#[test]
fn playback_runs_to_the_end_of_the_shot_and_starts_over() {
    let span = Span {
        keys: 30,
        take: 12,
        planned: 0,
    };
    let mut tab = LightingTab {
        timeline: at(4),
        ..LightingTab::default()
    };
    tab.run(Command::PlayLighting, span, &ShotLighting::default());
    assert_eq!(tab.timeline.playing.map(|(from, _)| from), Some(4));
    assert_eq!(tab.timeline.play_frames, 26);
    tab.run(Command::PlayLighting, span, &ShotLighting::default());
    assert!(tab.timeline.playing.is_none());
    tab.run(Command::LightingLast, span, &ShotLighting::default());
    assert_eq!(tab.timeline.playhead, 29);
    tab.run(Command::PlayLighting, span, &ShotLighting::default());
    assert_eq!(tab.timeline.playing.map(|(from, _)| from), Some(0));
}

#[test]
fn shortcuts_edit_the_selected_keys() {
    let mut lighting = ShotLighting::default();
    lighting.set_key(1, key(4, 60.0));
    lighting.set_key(1, key(9, 20.0));
    lighting.set_key(2, key(4, 10.0));
    let (_dir, project) = project_with_lights(2);
    let mut tab = LightingTab::default();
    tab.select_only(1, 4);
    let mut changes = Vec::new();
    tab.edit_selected(Command::LightingLater, &project, &lighting, &mut changes);
    let Change::Keys { remove, put } = &changes[0] else {
        panic!("keys");
    };
    assert_eq!(remove, &[(1, 4)]);
    assert_eq!(put[0].1.frame, 5);
    assert_eq!(tab.key, Some(5));

    // Every key, then all of them removed together.
    tab.edit_selected(
        Command::LightingSelectAll,
        &project,
        &lighting,
        &mut changes,
    );
    assert_eq!(tab.picked.len(), 3);
    tab.edit_selected(Command::LightingRemove, &project, &lighting, &mut changes);
    let Change::Keys { remove, put } = &changes[1] else {
        panic!("keys");
    };
    assert_eq!(remove.len(), 3);
    assert!(put.is_empty());

    // Escape during a box puts back what was selected before it.
    tab.picked = BTreeSet::from([(1, 4)]);
    tab.marquee = Some(lanes::Marquee {
        origin: Pos2::ZERO,
        before: BTreeSet::new(),
        prior: (BTreeSet::from([(1, 10)]), Some(1), Some(10)),
    });
    tab.edit_selected(Command::LightingDeselect, &project, &lighting, &mut changes);
    assert!(tab.marquee.is_none());
    assert_eq!(tab.picked, BTreeSet::from([(1, 10)]));
    assert_eq!((tab.selected, tab.key), (Some(1), Some(10)));

    tab.edit_selected(Command::LightingDeselect, &project, &lighting, &mut changes);
    assert!(tab.picked.is_empty());
    assert_eq!((tab.selected.is_some(), tab.key), (true, None));
    tab.edit_selected(Command::LightingDeselect, &project, &lighting, &mut changes);
    assert_eq!(tab.selected, None);
}

#[test]
fn the_playhead_goes_from_key_to_key() {
    let mut lighting = ShotLighting::default();
    lighting.set_key(1, key(4, 60.0));
    lighting.set_key(1, key(9, 20.0));
    lighting.set_key(2, key(6, 10.0));
    let mut tab = LightingTab::default();
    tab.go_to_key(&lighting, true);
    assert_eq!(tab.timeline.playhead, 3);
    tab.go_to_key(&lighting, true);
    assert_eq!(tab.timeline.playhead, 5, "any light's without one selected");
    tab.selected = Some(1);
    tab.go_to_key(&lighting, true);
    assert_eq!(tab.timeline.playhead, 8);
    assert_eq!(tab.picked, BTreeSet::from([(1, 9)]));
    tab.go_to_key(&lighting, true);
    assert_eq!(tab.timeline.playhead, 8, "no key after the last");
    tab.go_to_key(&lighting, false);
    assert_eq!(tab.timeline.playhead, 3);
}

/// LT13: the playhead selects the key it is on, of the selected light only.
#[test]
fn the_playhead_selects_the_key_it_is_on() {
    let mut lighting = ShotLighting::default();
    lighting.set_key(1, key(2, 60.0));
    lighting.set_key(1, key(4, 20.0));
    lighting.set_key(2, key(3, 10.0));
    let span = Span {
        keys: 4,
        take: 0,
        planned: 0,
    };
    let mut tab = LightingTab::default();
    tab.run(Command::LightingNext, span, &lighting);
    assert!(tab.picked.is_empty(), "no light is selected");
    tab.run(Command::LightingFirst, span, &lighting);
    tab.selected = Some(1);
    tab.run(Command::LightingNext, span, &lighting);
    assert_eq!((tab.key, tab.picked.len()), (Some(2), 1));
    // Another light's key is on this frame.
    tab.run(Command::LightingNext, span, &lighting);
    assert_eq!((tab.selected, tab.key), (Some(1), None));
    assert!(tab.picked.is_empty());

    // Several selected keys stay selected, and a locked light's never are.
    tab.select_keys(BTreeSet::from([(1, 2), (2, 3)]));
    tab.run(Command::LightingLast, span, &lighting);
    assert_eq!(tab.picked, BTreeSet::from([(1, 2), (2, 3)]));
    tab.deselect_keys();
    tab.toggle_lock(1);
    tab.run(Command::LightingLast, span, &lighting);
    assert!(tab.picked.is_empty());
}

#[test]
fn toggling_keeps_a_key_shown() {
    let mut tab = LightingTab::default();
    tab.select_only(1, 4);
    tab.toggle_key(2, 8);
    assert_eq!((tab.selected, tab.key), (Some(2), Some(8)));
    tab.toggle_key(2, 8);
    assert_eq!((tab.selected, tab.key), (Some(1), Some(4)));
    assert_eq!(tab.picked.len(), 1);
}

#[test]
fn a_frame_falls_in_the_fade_from_the_key_on_or_before_it() {
    let mut lighting = ShotLighting::default();
    for frame in [5, 10, 20] {
        lighting.set_key(1, key(frame, 50.0));
    }
    let ends = |frame| gap_at(&lighting, 1, frame).map(|gap| (gap.from.frame, gap.to.frame));
    assert_eq!(ends(4), None);
    assert_eq!(ends(5), Some((5, 10)));
    assert_eq!(ends(9), Some((5, 10)));
    assert_eq!(ends(10), Some((10, 20)));
    assert_eq!(ends(20), None);
    // A key's fades: into it from the key before, out of it to the next.
    let (into, out) = key_gaps(&lighting, 1, 10);
    assert_eq!(into.map(|gap| gap.from.frame), Some(5));
    assert_eq!(out.map(|gap| gap.to.frame), Some(20));
    let (into, out) = key_gaps(&lighting, 1, 5);
    assert!(into.is_none() && out.is_some());
}

#[test]
fn a_key_shows_the_fade_picked_or_the_one_it_has() {
    assert_eq!(shown_side(Side::In, true, true), Side::In);
    // The last key shows the fade into it, and the first the one out.
    assert_eq!(shown_side(Side::Out, true, false), Side::In);
    assert_eq!(shown_side(Side::In, false, true), Side::Out);
    assert_eq!(shown_side(Side::Out, false, false), Side::Out);
}

#[test]
fn the_fade_menus_set_the_fade_shown() {
    let mut lighting = ShotLighting::default();
    for frame in [5, 10, 20] {
        lighting.set_key(1, key(frame, 50.0));
    }
    let mut tab = LightingTab {
        selected: Some(1),
        timeline: at(13),
        ..LightingTab::default()
    };
    let froms = |tab: &LightingTab| -> Vec<u32> {
        tab.fade_targets(&lighting)
            .iter()
            .map(|(_, key)| key.frame)
            .collect()
    };
    // With no key selected, the fade the playhead is in.
    assert_eq!(froms(&tab), [10]);
    // With a key selected, the fade out of it, or into it once picked,
    // which is held by the key before.
    tab.select_only(1, 10);
    assert_eq!(froms(&tab), [10]);
    tab.side = Side::In;
    assert_eq!(froms(&tab), [5]);
    // The last key, with no fade out of it, shows the one into it.
    tab.select_only(1, 20);
    tab.side = Side::Out;
    assert_eq!(froms(&tab), [10]);
    // Every selected key's own fade, with several selected.
    tab.select_keys(BTreeSet::from([(1, 5), (1, 20)]));
    assert_eq!(froms(&tab), [5, 20]);
}

#[test]
fn the_follow_button_turns_following_on_and_off() {
    use crate::ui_test::{click, named};
    let (_dir, mut project) = project_with_lights(1);
    let scene = project.add_scene("Scene").unwrap();
    let shot = project.add_shot(scene, "Shot").unwrap();
    let take = project.add_take(shot).unwrap();
    project.set_active(Some(take)).unwrap();
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    // No camera: the test must not depend on the hardware it runs on.
    let mut cameras = Cameras::with_backends(&ctx, None, Vec::new());
    let mut remembered = Remembered::default();
    let mut tab = LightingTab::default();
    let mut time = 0.0;
    let mut pass = |tab: &mut LightingTab, remembered: &mut Remembered, events| {
        time += 0.05;
        let input = egui::RawInput {
            time: Some(time),
            ..crate::ui_test::input(Vec2::new(1280.0, 720.0), events)
        };
        let mut errors = Vec::new();
        let output = crate::ui_test::run(&ctx, input, |ui| {
            tab.ui(
                ui,
                &mut project,
                &mut cameras,
                &HomeAssistantSettings::default(),
                &mut Beside::new(
                    &mut AnimationTab::default(),
                    &mut 400,
                    &mut NotesPanel::default(),
                ),
                &mut errors,
                remembered,
            );
        });
        assert!(errors.is_empty(), "{errors:?}");
        output
    };
    let follow = t!("lighting-follow");
    let shown = pass(&mut tab, &mut remembered, Vec::new());
    assert!(remembered.follow);
    assert_eq!(named(&ctx, &shown, &follow).on, Some(true));

    for events in click(named(&ctx, &shown, &follow).rect.center()) {
        pass(&mut tab, &mut remembered, events);
    }
    // The lights stay as they are, and the choice is kept (LT8).
    assert!(!remembered.follow);
    assert!(tab.followed().is_none());
    let shown = pass(&mut tab, &mut remembered, Vec::new());
    assert_eq!(named(&ctx, &shown, &follow).on, Some(false));

    for events in click(named(&ctx, &shown, &follow).rect.center()) {
        pass(&mut tab, &mut remembered, events);
    }
    assert!(remembered.follow);
    assert!(tab.followed().is_some());
}

#[test]
fn lane_buttons_toggle_independently_at_minimum_height() {
    use crate::ui_test::{click, named};
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut tab = LightingTab {
        lane_height: f32::from(*LANE_HEIGHTS.start()),
        ..Default::default()
    };
    let (_dir, project) = project_with_lights(1);
    let mut keys = ShotLighting::default();
    keys.set_key(1, key(1, 80.0));
    let pass = |tab: &mut LightingTab, events| {
        crate::ui_test::run(
            &ctx,
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                let ruler = Rect::from_min_size(ui.clip_rect().min, Vec2::new(600.0, RULER_HEIGHT));
                let lights: Vec<_> = project.lights().iter().collect();
                tab.headers(
                    ui,
                    &project,
                    &lights,
                    &keys,
                    ruler.bottom() + LANE_GAP,
                    ruler,
                );
            },
        )
    };
    for (index, name) in [t!("mute"), t!("solo"), t!("lighting-lock")]
        .into_iter()
        .enumerate()
    {
        let output = pass(&mut tab, vec![]);
        let label = format!("Key · {name}");
        let button = named(&ctx, &output, &label);
        assert_eq!(button.on, Some(false));
        let row = Rect::from_min_size(
            Pos2::new(0.0, RULER_HEIGHT + LANE_GAP),
            Vec2::new(HEADER_WIDTH, tab.lane_height),
        );
        assert_eq!(
            button.rect.center(),
            lane_timeline::header_button(row, index).center()
        );
        for events in click(button.rect.center()) {
            pass(&mut tab, events);
        }
        assert_eq!(named(&ctx, &pass(&mut tab, vec![]), &label).on, Some(true));
    }
    assert!(tab.solo.contains(&1));
    assert!(tab.muted.contains(&1));
    assert!(tab.locked.contains(&1));
    assert_eq!(tab.selected, None);
}

#[test]
fn solo_and_mute_only_change_preview_output() {
    let (_dir, mut project) = project_with_lights(3);
    let a = project.lights()[0].id;
    let mut b = project.lights()[1].clone();
    b.rest = Some(key(1, 45.0).look);
    project.set_light(b.clone()).unwrap();
    let mut keys = ShotLighting::default();
    keys.set_key(a, key(1, 70.0));
    keys.set_key(a, key(3, 90.0));
    let mut tab = LightingTab {
        timeline: at(1),
        shown: Some(keys.clone()),
        ..Default::default()
    };
    let intensities = |tab: &LightingTab| {
        tab.preview_looks(&project)
            .unwrap()
            .into_iter()
            .map(|(_, look)| look.map(|l| l.intensity))
            .collect::<Vec<_>>()
    };
    tab.solo.insert(a);
    assert_eq!(intensities(&tab), [Some(80.0), Some(0.0), None]);
    tab.solo.insert(b.id);
    assert_eq!(intensities(&tab), [Some(80.0), Some(45.0), None]);
    tab.muted.insert(a);
    assert_eq!(intensities(&tab), [Some(0.0), Some(45.0), None]);
    assert_eq!(
        super::super::looks(&project, &keys, 2)[0]
            .1
            .unwrap()
            .intensity,
        80.0
    );
    tab.follow = false;
    assert!(tab.preview_looks(&project).is_none());
    assert_eq!(tab.shown, Some(keys));
}

#[test]
fn lock_excludes_keys_from_edits_and_preserves_history() {
    let (_dir, mut project) = project_with_lights(2);
    let scene = project.add_scene("Scene").unwrap();
    let shot = project.add_shot(scene, "Shot").unwrap();
    let a = project.lights()[0].id;
    let b = project.lights()[1].id;
    let mut tab = LightingTab::default();
    let mut errors = vec![];
    let original = vec![(a, key(1, 70.0)), (b, key(1, 25.0))];
    tab.apply(
        &mut project,
        shot,
        &ShotLighting::default(),
        vec![Change::Keys {
            remove: vec![],
            put: original.clone(),
        }],
        &mut errors,
    );
    let saved = project.shot(shot).unwrap().lighting().clone();
    tab.select_only(a, 1);
    tab.toggle_lock(a);
    assert!(tab.picked.is_empty());
    assert!(!tab.can_step(false));
    tab.step(&mut project, shot, false, &mut errors);
    assert_eq!(project.shot(shot).unwrap().lighting(), &saved);
    let mut changes = vec![];
    tab.timeline = at(2);
    tab.edit_selected(Command::LightingAddKey, &project, &saved, &mut changes);
    assert!(changes.is_empty());
    tab.edit_selected(Command::LightingSelectAll, &project, &saved, &mut changes);
    assert_eq!(tab.picked, BTreeSet::from([(b, 1)]));
    tab.paste(&keys_to_text(&original), &project, &mut changes);
    assert_eq!(tab.picked, BTreeSet::from([(b, 3)]));
    tab.apply(&mut project, shot, &saved, changes, &mut errors);
    let after = project.shot(shot).unwrap().lighting();
    assert_eq!(after.keys(a), saved.keys(a));
    assert_eq!(after.keys(b).len(), 2);
    tab.step(&mut project, shot, false, &mut errors);
    assert_eq!(project.shot(shot).unwrap().lighting(), &saved);
    tab.toggle_lock(a);
    tab.step(&mut project, shot, false, &mut errors);
    assert!(project.shot(shot).unwrap().lighting().tracks.is_empty());
    tab.toggle_lock(b);
    assert!(!tab.can_step(true));
    assert!(errors.is_empty());
}

#[test]
fn bending_an_incoming_fade_in_the_lane_does_not_move_or_select_keys() {
    use crate::ui_test::click;
    let mut saved = ShotLighting::default();
    let light = light(1);
    let from = Key {
        fade: Fade::Smooth,
        ..key(2, 90.0)
    };
    let to = key(22, 10.0);
    saved.set_key(1, from);
    saved.set_key(1, to);
    let ctx = egui::Context::default();
    let mut tab = LightingTab::default();
    tab.select_only(1, to.frame);
    let zoom = tab.timeline.zoom;
    let lane = Rect::from_min_size(Pos2::new(10.0, 10.0), Vec2::new(460.0, 118.0));
    let pass = |tab: &mut LightingTab, events| {
        crate::ui_test::run(
            &ctx,
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                let shown = tab.holding(&saved);
                let mut changes = Vec::new();
                let out = tab.light_lane(ui, lane, &light, &shown, lane.left(), &mut changes);
                assert!(out.grabbed.is_none() && changes.is_empty());
            },
        );
    };
    pass(&mut tab, Vec::new());
    // The middle of a descending curve, pulled down. The endpoint values
    // and the selected destination stay put.
    let start = Pos2::new(lane.left() + 11.5 * zoom, lane.center().y);
    let [hover, press, _] = click(start);
    pass(&mut tab, hover);
    tab.timeline.play_stop(24);
    assert!(tab.timeline.playing.is_some());
    pass(&mut tab, press);
    assert!(tab.timeline.playing.is_none());
    let end = start + Vec2::new(0.0, 16.0);
    pass(&mut tab, vec![egui::Event::PointerMoved(end)]);
    assert!(tab.curves.dragging());
    assert!(tab.marquee.is_none());
    let edited = tab.holding(&saved);
    let changed = edited.key(1, 2).unwrap();
    assert!((changed.fade.progress(0.5) - 0.7).abs() < 0.001);
    assert_eq!(changed.look, from.look);
    assert_eq!(edited.key(1, 22), Some(&to));
    assert_eq!(tab.picked, BTreeSet::from([(1, 22)]));
    pass(&mut tab, vec![egui::Event::PointerMoved(start)]);
    assert_eq!(tab.holding(&saved), saved);
    pass(&mut tab, click(start)[2].clone());
    tab.curves.end_drag();

    // The same gesture is read-only under a lock.
    tab.toggle_lock(1);
    tab.timeline.playhead = 11;
    let [hover, press, _] = click(start);
    pass(&mut tab, hover);
    pass(&mut tab, press);
    pass(&mut tab, vec![egui::Event::PointerMoved(end)]);
    assert!(!tab.curves.dragging());
    assert_eq!(tab.holding(&saved), saved);
}

#[test]
fn the_timeline_editor_applies_a_preset_to_mixed_keys_in_one_edit() {
    use crate::ui_test::{click, named};
    let (_dir, mut project) = project_with_lights(2);
    let scene = project.add_scene("Scene").unwrap();
    let shot = project.add_shot(scene, "Shot").unwrap();
    let take = project.add_take(shot).unwrap();
    project.set_active(Some(take)).unwrap();
    let a = project.lights()[0].id;
    let b = project.lights()[1].id;
    let mut saved = ShotLighting::default();
    saved.set_key(a, key(2, 20.0));
    saved.set_key(a, key(10, 70.0));
    saved.set_key(
        b,
        Key {
            fade: Fade::SlowIn,
            ..key(4, 90.0)
        },
    );
    saved.set_key(b, key(20, 50.0));
    project.set_lighting(shot, saved.clone()).unwrap();

    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut cameras = Cameras::with_backends(&ctx, None, Vec::new());
    let mut remembered = Remembered {
        details_width: *DETAILS_WIDTHS.end(),
        ..Default::default()
    };
    let mut tab = LightingTab::default();
    let mut pass = |tab: &mut LightingTab, project: &mut Project, events| {
        let mut errors = Vec::new();
        let input = crate::ui_test::input(crate::MIN_WINDOW_SIZE, events);
        let output = crate::ui_test::run(&ctx, input, |ui| {
            tab.ui(
                ui,
                project,
                &mut cameras,
                &HomeAssistantSettings::default(),
                &mut Beside::new(
                    &mut AnimationTab::default(),
                    &mut 400,
                    &mut NotesPanel::default(),
                ),
                &mut errors,
                &mut remembered,
            );
        });
        assert!(errors.is_empty(), "{errors:?}");
        output
    };
    pass(&mut tab, &mut project, Vec::new());
    tab.select_keys(BTreeSet::from([(a, 2), (b, 4)]));
    let output = pass(&mut tab, &mut project, Vec::new());
    let graph = named(&ctx, &output, &t!("curve-graph")).rect;
    assert!(graph.right() < crate::MIN_WINDOW_SIZE.x - f32::from(*DETAILS_WIDTHS.end()));
    let linear = named(&ctx, &output, &t!("lighting-fade-linear"));
    assert_eq!(linear.on, Some(false));
    // A deliberate choice of the active key's own preset must also set the other key.
    for events in click(linear.rect.center()) {
        pass(&mut tab, &mut project, events);
    }
    let mut expected = saved.clone();
    expected.set_key(b, key(4, 90.0));
    assert_eq!(project.shot(shot).unwrap().lighting(), &expected);
    assert_eq!(tab.history.undo.len(), 1);
    tab.commands.push(Command::LightingUndo);
    pass(&mut tab, &mut project, Vec::new());
    assert_eq!(project.shot(shot).unwrap().lighting(), &saved);

    tab.select_only(a, 2);
    tab.timeline.go_to(1);
    tab.toggle_lock(a);
    let output = pass(&mut tab, &mut project, Vec::new());
    assert!(named(&ctx, &output, &t!("curve-graph")).disabled);
    assert!(named(&ctx, &output, &t!("lighting-fade-smooth")).disabled);
    assert!(!named(&ctx, &output, &t!("curve-collapse")).disabled);
}

/// LT18: the DMX devices open over the dialog of a new fixture, which waits
/// for a device and then starts on the first.
#[test]
fn a_fixture_added_with_no_device_is_put_on_the_first_one_made() {
    let (_dir, mut project) = project_with_lights(0);
    let ctx = egui::Context::default();
    let mut tab = LightingTab {
        dialog: Some(LightDialog::add(HomeAssistantSettings::default())),
        devices: Some(DevicesDialog::new(&[])),
        ..LightingTab::default()
    };
    let enter = || egui::RawInput {
        events: vec![crate::ui_test::key(
            egui::Key::Enter,
            egui::Modifiers::NONE,
            true,
        )],
        ..Default::default()
    };
    let draw = |tab: &mut LightingTab, project: &Project, input| {
        let mut changes = Vec::new();
        ctx.run_ui(input, |ui| {
            tab.show_dialogs(ui.ctx(), project, &mut changes);
        })
        .textures_delta
        .clear();
        changes
    };
    // Enter is the dialog's on top only.
    let changes = draw(&mut tab, &project, enter());
    assert!(matches!(&changes[..], [Change::SetDevices(devices)] if devices.is_empty()));
    assert!(tab.devices.is_none() && tab.dialog.is_some());

    project
        .set_dmx_devices(vec![DmxDevice {
            name: "Grid".into(),
            ..DmxDevice::default()
        }])
        .unwrap();
    draw(&mut tab, &project, egui::RawInput::default());
    // Without a name the light is not saved yet, but it has its device.
    assert!(draw(&mut tab, &project, enter()).is_empty());
    let light = tab.dialog.as_ref().unwrap().light();
    assert!(matches!(&light.output, Output::Dmx(f) if f.device == Some(1)));
    assert!(output_summary(&light, project.dmx_devices()).contains("Grid"));
    assert_eq!(output_short(&light, &[]), t!("lighting-no-device"));
}
