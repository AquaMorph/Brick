use super::*;

fn key(frame: u32, value: f32) -> MocoKey {
    MocoKey {
        frame,
        value,
        fade: Fade::Linear,
    }
}

fn no_camera() -> Cameras {
    let ctx = egui::Context::default();
    Cameras::with_backends(&ctx, None, Vec::new())
}

fn focus_axis(id: u32) -> Axis {
    Axis {
        id,
        ..Axis::new(AxisKind::Focus, "Focus".into())
    }
}

fn shot_project() -> (tempfile::TempDir, Project, ShotId, u32) {
    let dir = tempfile::tempdir().unwrap();
    let mut project = Project::create(
        &dir.path().join("Film"),
        "Film",
        crate::project::FrameRate::default(),
    )
    .unwrap();
    let scene = project.add_scene("Scene").unwrap();
    let shot = project.add_shot(scene, "Shot").unwrap();
    let take = project.add_take(shot).unwrap();
    project.set_active(Some(take)).unwrap();
    let axis = project
        .add_axis(Axis::new(AxisKind::Focus, "Focus".into()))
        .unwrap();
    (dir, project, shot, axis)
}

#[test]
fn a_new_key_moves_nothing_until_it_is_changed() {
    let cameras = no_camera();
    let axis = focus_axis(1);
    let mut moco = ShotMoco::default();
    let mut tab = MocoTab::default();
    tab.timeline.playhead = 4;
    // Without keys or a camera, the middle of the range.
    assert_eq!(
        tab.new_key(&axis, &moco, &cameras),
        Change::Put {
            axis: 1,
            from: None,
            key: MocoKey {
                frame: 5,
                value: 50.0,
                fade: Fade::Smooth
            }
        }
    );
    // With keys, where the axis is there.
    moco.set_key(1, key(1, 0.0));
    moco.set_key(1, key(11, 100.0));
    assert!(matches!(
        tab.new_key(&axis, &moco, &cameras),
        Change::Put { key, .. } if key.value == 40.0
    ));
}

#[test]
fn keys_go_on_the_selected_axis_or_the_only_one() {
    let tab = MocoTab::default();
    assert!(
        tab.target_axis(&[]).is_none(),
        "nothing until an axis is added"
    );
    let one = [focus_axis(1)];
    assert_eq!(tab.target_axis(&one).map(|a| a.id), Some(1));
    let tab = MocoTab {
        axis: Some(1),
        ..MocoTab::default()
    };
    assert_eq!(tab.target_axis(&one).map(|a| a.id), Some(1));
}

#[test]
fn a_key_changed_in_its_details_never_lands_on_another() {
    let mut moco = ShotMoco::default();
    moco.set_key(1, key(1, 10.0));
    moco.set_key(1, key(5, 50.0));
    let mut tab = MocoTab {
        axis: Some(1),
        key: Some(1),
        ..MocoTab::default()
    };
    // Typed onto the key on frame 5: the new value is kept, on its frame.
    tab.hold(&moco, 1, 1, key(5, 20.0));
    assert_eq!(
        tab.held,
        Some(Held {
            axis: 1,
            from: 1,
            key: key(1, 20.0)
        })
    );
    // Typed onto a free frame, it moves there, still selected.
    tab.hold(&moco, 1, 1, key(3, 20.0));
    assert_eq!(tab.held.unwrap().key, key(3, 20.0));
    assert_eq!(tab.key, Some(3));
    let shown = tab.holding(&moco);
    let frames: Vec<u32> = shown.keys(1).iter().map(|k| k.frame).collect();
    assert_eq!(frames, [3, 5]);
}

#[test]
fn changes_are_undone_and_redone_selecting_the_key() {
    let (_dir, mut project, shot, axis) = shot_project();
    let mut tab = MocoTab::default();
    let mut errors = Vec::new();
    let put = |from, key| Change::Put { axis, from, key };
    tab.apply(
        &mut project,
        shot,
        vec![put(None, key(4, 20.0))],
        &mut errors,
    );
    tab.apply(
        &mut project,
        shot,
        vec![put(Some(4), key(8, 60.0))],
        &mut errors,
    );
    let keys = |project: &Project| project.shot(shot).unwrap().moco().keys(axis).to_vec();
    assert_eq!(keys(&project), [key(8, 60.0)]);
    assert_eq!((tab.axis, tab.key), (Some(axis), Some(8)));

    tab.step(&mut project, shot, false, &mut errors);
    assert_eq!(keys(&project), [key(4, 20.0)]);
    assert_eq!((tab.key, tab.timeline.playhead), (Some(4), 3));
    tab.step(&mut project, shot, false, &mut errors);
    assert!(keys(&project).is_empty());
    assert_eq!(tab.key, None);
    tab.step(&mut project, shot, true, &mut errors);
    tab.step(&mut project, shot, true, &mut errors);
    assert_eq!(keys(&project), [key(8, 60.0)]);
    assert!(!tab.can_step(true));

    // Removing it is one change too.
    tab.apply(
        &mut project,
        shot,
        vec![Change::Remove { axis, frame: 8 }],
        &mut errors,
    );
    assert!(keys(&project).is_empty());
    tab.step(&mut project, shot, false, &mut errors);
    assert_eq!(keys(&project), [key(8, 60.0)]);
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn a_key_is_never_moved_onto_another() {
    let (_dir, mut project, shot, axis) = shot_project();
    let mut tab = MocoTab::default();
    let mut errors = Vec::new();
    let put = |from, key| Change::Put { axis, from, key };
    tab.apply(
        &mut project,
        shot,
        vec![put(None, key(2, 10.0)), put(None, key(6, 90.0))],
        &mut errors,
    );
    tab.apply(
        &mut project,
        shot,
        vec![put(Some(2), key(6, 30.0))],
        &mut errors,
    );
    let keys = project.shot(shot).unwrap().moco().keys(axis);
    assert_eq!(keys, [key(2, 10.0), key(6, 90.0)]);
}

#[test]
fn axes_are_added_once_and_removed_with_their_keys() {
    let (_dir, mut project, shot, axis) = shot_project();
    let mut tab = MocoTab::default();
    let mut errors = Vec::new();
    // A camera has one focus.
    tab.apply(
        &mut project,
        shot,
        vec![Change::AddAxis(AxisKind::Focus)],
        &mut errors,
    );
    assert_eq!(project.axes().len(), 1);
    assert_eq!(errors.len(), 1);
    errors.clear();
    tab.apply(
        &mut project,
        shot,
        vec![Change::Put {
            axis,
            from: None,
            key: key(3, 30.0),
        }],
        &mut errors,
    );
    tab.apply(
        &mut project,
        shot,
        vec![Change::RemoveAxis(axis)],
        &mut errors,
    );
    assert!(project.axes().is_empty());
    assert!(project.shot(shot).unwrap().moco().is_empty());
    assert_eq!((tab.axis, tab.key), (None, None));
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn key_commands_step_between_keys_and_select_them() {
    let cameras = no_camera();
    let axes = [focus_axis(1)];
    let mut moco = ShotMoco::default();
    moco.set_key(1, key(3, 0.0));
    moco.set_key(1, key(9, 100.0));
    let mut tab = MocoTab::default();
    let mut changes = Vec::new();
    let span = Span {
        keys: 9,
        take: 0,
        planned: 24,
    };
    let mut run = |tab: &mut MocoTab, command| {
        tab.run(command, span, &axes, &moco, &cameras, &mut changes);
    };
    run(&mut tab, Command::MocoNextKey);
    assert_eq!((tab.key, tab.timeline.playhead), (Some(3), 2));
    run(&mut tab, Command::MocoNextKey);
    assert_eq!((tab.key, tab.timeline.playhead), (Some(9), 8));
    run(&mut tab, Command::MocoPreviousKey);
    assert_eq!(tab.key, Some(3));
    run(&mut tab, Command::MocoRemove);
    run(&mut tab, Command::MocoDeselect);
    assert_eq!(tab.key, None);
    run(&mut tab, Command::MocoLast);
    assert_eq!(tab.timeline.playhead, 23);
    assert_eq!(changes, [Change::Remove { axis: 1, frame: 3 }]);
}
