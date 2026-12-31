use super::*;
use crate::animation::{AnimationTab, Beside};
use crate::notes_panel::NotesPanel;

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

/// A project with one shot and an active take, and no axes.
fn bare_project() -> (tempfile::TempDir, Project, ShotId) {
    let dir = tempfile::tempdir().unwrap();
    let mut project = Project::create(
        &dir.path().join("Film"),
        "Film",
        brick_project::FrameRate::default(),
    )
    .unwrap();
    let scene = project.add_scene("Scene").unwrap();
    let shot = project.add_shot(scene, "Shot").unwrap();
    let take = project.add_take(shot).unwrap();
    project.set_active(Some(take)).unwrap();
    (dir, project, shot)
}

fn shot_project() -> (tempfile::TempDir, Project, ShotId, u32) {
    let (dir, mut project, shot) = bare_project();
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
        tab.new_key(
            &axis,
            &moco,
            Movers {
                cameras: &cameras,
                rig: &Rig::default()
            }
        ),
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
        tab.new_key(&axis, &moco, Movers { cameras: &cameras, rig: &Rig::default() }),
        Change::Put { key, .. } if key.value == 40.0
    ));
}

#[test]
fn keys_go_on_the_selected_axis() {
    let tab = MocoTab::default();
    assert!(
        tab.target_axis(&[]).is_none(),
        "nothing until an axis is added"
    );
    let one = [focus_axis(1)];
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
        vec![Change::AddAxis(Axis::new(AxisKind::Focus, "Focus".into()))],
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

/// MC7: an axis removed while it has no keys takes those undone with it.
#[test]
fn removing_an_axis_forgets_the_changes_before_it() {
    let (_dir, mut project, shot, axis) = shot_project();
    let mut tab = MocoTab::default();
    let mut errors = Vec::new();
    tab.catch_up(&project, shot);
    let put = Change::Put {
        axis,
        from: None,
        key: key(3, 30.0),
    };
    tab.apply(&mut project, shot, vec![put], &mut errors);
    tab.catch_up(&project, shot);
    tab.step(&mut project, shot, false, &mut errors);
    tab.catch_up(&project, shot);
    assert!(tab.can_step(true));
    project.remove_axis(axis).unwrap();
    tab.catch_up(&project, shot);
    assert!(!tab.can_step(true) && !tab.can_step(false));
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn key_commands_step_between_keys_and_select_them() {
    let cameras = no_camera();
    let axes = [focus_axis(1)];
    let mut moco = ShotMoco::default();
    moco.set_key(1, key(3, 0.0));
    moco.set_key(1, key(9, 100.0));
    let mut tab = MocoTab {
        axis: Some(1),
        ..MocoTab::default()
    };
    let mut changes = Vec::new();
    let span = Span {
        keys: 9,
        take: 0,
        planned: 24,
    };
    let mut run = |tab: &mut MocoTab, command| {
        let rig = Rig::default();
        tab.run(
            command,
            span,
            &axes,
            &moco,
            Movers {
                cameras: &cameras,
                rig: &rig,
            },
            &mut changes,
        );
    };
    run(&mut tab, Command::MocoNextKey);
    assert_eq!((tab.key, tab.timeline.playhead), (Some(3), 2));
    run(&mut tab, Command::MocoNextKey);
    assert_eq!((tab.key, tab.timeline.playhead), (Some(9), 8));
    run(&mut tab, Command::MocoPreviousKey);
    assert_eq!(tab.key, Some(3));
    run(&mut tab, Command::MocoRemove);
    run(&mut tab, Command::MocoNext);
    assert_eq!((tab.key, tab.playhead_frame()), (None, 4));
    run(&mut tab, Command::MocoRemove);
    run(&mut tab, Command::MocoPrevious);
    assert_eq!(tab.key, Some(3));
    run(&mut tab, Command::MocoDeselect);
    assert_eq!(tab.key, None);
    run(&mut tab, Command::MocoLast);
    assert_eq!(tab.timeline.playhead, 23);
    assert_eq!(changes, [Change::Remove { axis: 1, frame: 3 }]);
}

#[test]
fn a_curve_drag_previews_cancels_and_commits_once_on_release() {
    use crate::ui_test::{click, named};
    use egui::Event;
    let (_dir, mut project, shot, axis) = shot_project();
    let mut saved = ShotMoco::default();
    saved.set_key(axis, key(2, 0.0));
    saved.set_key(axis, key(14, 100.0));
    saved.set_key(axis, key(20, 50.0));
    project.set_moco(shot, saved.clone()).unwrap();
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut cameras = no_camera();
    let mut rig = Rig::default();
    let mut remembered = Remembered::default();
    let mut tab = MocoTab::default();
    let mut pass = |tab: &mut MocoTab, project: &mut Project, events| {
        let mut input = crate::ui_test::input(crate::MIN_WINDOW_SIZE, events);
        input
            .viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .native_pixels_per_point = Some(2.0);
        let mut errors = Vec::new();
        let output = crate::ui_test::run(&ctx, input, |ui| {
            tab.ui(
                ui,
                project,
                &mut cameras,
                &mut rig,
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
    tab.select(axis, 14);
    // Edit the incoming interval, even after folding and restoring the dock.
    let mut activate = |tab: &mut MocoTab, name: String| {
        let output = pass(tab, &mut project, Vec::new());
        for events in click(named(&ctx, &output, &name).rect.center()) {
            pass(tab, &mut project, events);
        }
        pass(tab, &mut project, Vec::new())
    };
    let open = activate(&mut tab, t!("lighting-fade-in"));
    assert_eq!(tab.side, Side::In);
    let bounds = named(&ctx, &open, &t!("curve-graph")).rect;
    let preset = named(&ctx, &open, &t!("lighting-fade-smooth")).rect;
    assert!(preset.right() < bounds.left());
    let folded = activate(&mut tab, t!("curve-collapse"));
    assert!(
        !crate::ui_test::drawn(&ctx, &folded)
            .iter()
            .any(|w| w.name == t!("curve-graph") || w.name == t!("lighting-fade-smooth"))
    );
    let show = named(&ctx, &folded, &t!("curve-expand"));
    assert!(show.rect.top() > bounds.center().y);
    let restored = activate(&mut tab, t!("curve-expand"));
    assert_eq!(named(&ctx, &restored, &t!("curve-graph")).rect, bounds);
    assert_eq!(
        named(&ctx, &restored, &t!("lighting-fade-in")).on,
        Some(true)
    );
    assert_eq!(tab.key, Some(14));
    assert!(tab.history.undo.is_empty());
    let output = pass(&mut tab, &mut project, Vec::new());
    let graph = named(&ctx, &output, &t!("curve-graph")).rect;
    let middle = graph.center() + Vec2::new(15.0, 0.0);
    let end = middle - Vec2::new(0.0, 25.0);
    for cancel in [true, false] {
        let [hover, press, _] = click(middle);
        pass(&mut tab, &mut project, hover);
        pass(&mut tab, &mut project, press);
        for pos in [middle.lerp(end, 0.5), end] {
            pass(&mut tab, &mut project, vec![Event::PointerMoved(pos)]);
            assert!(tab.curves.dragging());
            assert!(tab.holding(&saved).value(axis, 8).unwrap() > 50.0);
            assert_eq!(project.shot(shot).unwrap().moco(), &saved);
        }
        if cancel {
            tab.commands.push(Command::MocoDeselect);
            pass(&mut tab, &mut project, Vec::new());
            assert!(tab.held.is_none());
        }
        pass(&mut tab, &mut project, click(end)[2].clone());
        assert_eq!(tab.key, Some(14));
        assert!(!tab.curves.dragging());
        assert_eq!(tab.history.undo.len(), usize::from(!cancel));
    }
    let moved = project.shot(shot).unwrap().moco().clone();
    assert!(matches!(moved.key(axis, 2).unwrap().fade, Fade::Curve(_)));
    assert_eq!(moved.key(axis, 14), saved.key(axis, 14));
    assert_eq!(moved.keys(axis).len(), 3);
    tab.commands.push(Command::MocoUndo);
    pass(&mut tab, &mut project, Vec::new());
    assert_eq!(project.shot(shot).unwrap().moco(), &saved);
    tab.commands.push(Command::MocoRedo);
    pass(&mut tab, &mut project, Vec::new());
    assert_eq!(project.shot(shot).unwrap().moco(), &moved);

    // A pending field edit loses focus on press, before a curve drag starts.
    tab.commands.push(Command::MocoUndo);
    pass(&mut tab, &mut project, Vec::new());
    tab.select(axis, 14);
    tab.side = Side::In;
    let [hover, press, _] = click(middle);
    pass(&mut tab, &mut project, hover);
    tab.hold(&saved, axis, 14, key(14, 90.0));
    pass(&mut tab, &mut project, press);
    pass(&mut tab, &mut project, vec![Event::PointerMoved(end)]);
    assert!(tab.curves.dragging());
    tab.commands.push(Command::MocoDeselect);
    pass(&mut tab, &mut project, click(end)[2].clone());
    saved.set_key(axis, key(14, 90.0));
    assert_eq!(project.shot(shot).unwrap().moco(), &saved);
    assert_eq!(tab.history.undo.len(), 1);
}

/// Settings that bring the simulated motor 2 up to speed at once, so a test
/// does not wait for its moves.
const QUICK: &str = "config 2 speed=6000 accel=100000";

/// The MOCO tab drawn pass by pass with a rig on a controller, clicked as
/// the user does.
struct Driver {
    ctx: egui::Context,
    cameras: Cameras,
    rig: Rig,
    tab: MocoTab,
    project: Project,
    remembered: Remembered,
    /// What the last pass drew.
    last: egui::FullOutput,
}

impl Driver {
    fn new(project: Project, rig: Rig) -> Self {
        Self {
            ctx: crate::ui_test::context(),
            cameras: no_camera(),
            rig,
            tab: MocoTab::default(),
            project,
            remembered: Remembered::default(),
            last: egui::FullOutput::default(),
        }
    }

    fn pass(&mut self, events: Vec<egui::Event>) -> egui::FullOutput {
        let input = crate::ui_test::input(crate::MIN_WINDOW_SIZE, events);
        let mut errors = Vec::new();
        let output = crate::ui_test::run(&self.ctx, input, |ui| {
            self.tab.ui(
                ui,
                &mut self.project,
                &mut self.cameras,
                &mut self.rig,
                &mut Beside::new(
                    &mut AnimationTab::default(),
                    &mut 400,
                    &mut NotesPanel::default(),
                ),
                &mut errors,
                &mut self.remembered,
            );
        });
        assert!(errors.is_empty(), "{errors:?}");
        self.last = output.clone();
        output
    }

    /// Draws passes until `done`, at most 15 seconds.
    fn until(&mut self, what: &str, done: impl Fn(&Driver) -> bool) -> egui::FullOutput {
        let started = std::time::Instant::now();
        loop {
            let output = self.pass(Vec::new());
            if done(self) {
                return output;
            }
            assert!(
                started.elapsed() < std::time::Duration::from_secs(15),
                "waited for {what}: {:?}",
                self.rig
                    .controllers()
                    .all()
                    .map(brick_moco::Controller::snapshot)
                    .collect::<Vec<_>>()
            );
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    fn press(&mut self, name: &str) {
        let output = self.pass(Vec::new());
        // The toolbar's, where the empty tab offers it too (U13).
        let at = crate::ui_test::drawn(&self.ctx, &output)
            .into_iter()
            .filter(|d| d.name == name)
            .min_by(|a, b| a.rect.top().total_cmp(&b.rect.top()))
            .unwrap_or_else(|| panic!("no widget named {name:?}"))
            .rect
            .center();
        for events in crate::ui_test::click(at) {
            self.pass(events);
        }
        self.pass(Vec::new());
    }

    /// Right clicks what is named `name`, opening its menu.
    fn right_click(&mut self, name: &str) {
        self.pass(Vec::new());
        let at = crate::ui_test::named(&self.ctx, &self.last, name)
            .rect
            .center();
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        self.pass(vec![egui::Event::PointerMoved(at)]);
        self.pass(vec![button(true)]);
        self.pass(vec![button(false)]);
        self.pass(Vec::new());
    }

    /// Picks `distance` as the small step in the menu of the button named
    /// `button`, and closes it.
    fn pick_small(&mut self, button: &str, distance: &str) {
        self.right_click(button);
        self.press(distance);
        let escape =
            |pressed| crate::ui_test::key(egui::Key::Escape, egui::Modifiers::NONE, pressed);
        self.pass(vec![escape(true), escape(false)]);
        self.pass(Vec::new());
    }

    /// The first control drawn whose name starts with `start`.
    fn starting(&self, start: &str) -> String {
        crate::ui_test::drawn(&self.ctx, &self.last)
            .into_iter()
            .find(|w| w.name.starts_with(start))
            .unwrap_or_else(|| panic!("nothing starts with {start:?}"))
            .name
    }

    /// The one controller.
    fn controller(&self) -> &brick_moco::Controller {
        self.rig.controllers().all().next().expect("a controller")
    }

    fn at_rest(&self) -> bool {
        self.controller().snapshot().motion == brick_moco::protocol::Motion::Idle
    }

    /// Clicks where the motor is, `shown`, types `text`, and presses `key`.
    fn type_position(&mut self, shown: &str, text: &str, key: egui::Key) {
        // It may have arrived after the last pass was drawn.
        self.until(shown, |d| {
            crate::ui_test::drawn(&d.ctx, &d.last)
                .iter()
                .any(|w| w.name == shown && !w.disabled)
        });
        self.press(shown);
        self.pass(vec![egui::Event::Text(text.to_owned())]);
        let press = |pressed| crate::ui_test::key(key, egui::Modifiers::NONE, pressed);
        self.pass(vec![press(true), press(false)]);
        self.pass(Vec::new());
    }

    /// Where the controller has motor `number`.
    fn at(&self, number: u8) -> Option<i64> {
        self.controller().snapshot().positions.get(&number).copied()
    }

    /// Names the controller `name` in the Controllers dialog, as the user
    /// does, and closes it (MC9, MC11).
    fn name_controller(&mut self, name: &str) {
        self.press(&t!("moco-controllers-count", count = 1));
        self.ctx
            .memory_mut(|m| m.request_focus(controller::name_field()));
        self.pass(Vec::new());
        let key = |pressed| crate::ui_test::key(egui::Key::A, egui::Modifiers::COMMAND, pressed);
        self.pass(vec![key(true), key(false)]);
        self.pass(vec![egui::Event::Text(name.to_owned())]);
        self.press(&t!("moco-controller-rename"));
        // Done is offered again once the controller took the name.
        let done = t!("moco-controllers-close");
        self.until("the name", |d| {
            d.controller().name().as_deref() == Some(name)
                && crate::ui_test::drawn(&d.ctx, &d.last)
                    .iter()
                    .any(|w| w.name == done && !w.disabled)
        });
        self.press(&t!("moco-controllers-close"));
        assert!(self.tab.controllers.is_none());
    }
}

/// The tab driving a Brick MOCO controller as the user does: a motor added
/// from Add Axis, keyed, sent there with Move Rig Here, jogged,
/// run while a button is held, sent where typed, and called 0 (MC9, MC10). On the firmware's simulator, or on a
/// real controller with [`a_real_controller_follows_the_tab`].
fn drive_a_controller(controller: brick_moco::Controller, simulated: bool) {
    use crate::ui_test::{click, drawn, named};
    let (_dir, project, shot) = bare_project();
    let mut d = Driver::new(project, Rig::with_controller(controller));
    let ctx = d.ctx.clone();
    d.until("the controller", |d| d.controller().connected());
    if simulated {
        let id = d
            .rig
            .controllers_mut()
            .all_mut()
            .next()
            .unwrap()
            .setup(vec![QUICK.into()]);
        d.until("quick moves", |d| {
            d.controller().setup_state(id) == Some(brick_moco::SetupState::Done)
        });
    }
    let before = d.controller().name();
    // Named, so its motors can be told from another's.
    d.name_controller("brick-test");
    let snapshot = d.controller().snapshot();
    // The last switch on a motor page and the footer fit even at the
    // smallest window size. Reverting a draft sends nothing (MC11).
    d.press(&t!("moco-controllers-count", count = 1));
    // The dialog and footer stay put, even on the pass that picks a page.
    let dialog = || {
        ctx.memory(|m| m.area_rect(m.top_modal_layer()?.id))
            .unwrap()
    };
    let bounds = dialog();
    let done = t!("moco-controllers-close");
    let footer = named(&ctx, &d.last, &done).rect;
    assert!(
        egui::Rect::from_min_size(egui::Pos2::ZERO, crate::MIN_WINDOW_SIZE).contains_rect(bounds)
    );
    for page in [
        t!("moco-motor-item", number = 2),
        t!("moco-settings-controller"),
        t!("moco-motor-item", number = 5),
        t!("moco-motor-item", number = 2),
    ] {
        let at = named(&ctx, &d.last, &page).rect.center();
        for events in click(at) {
            d.pass(events);
            assert_eq!(dialog(), bounds);
            assert_eq!(named(&ctx, &d.last, &done).rect, footer);
        }
        assert_eq!(named(&ctx, &d.last, &page).on, Some(true));
    }
    // Follow the last slide through to rest before editing the motor.
    // The headless context advances by 1/60 s per pass.
    for _ in 0..12 {
        d.pass(Vec::new());
        assert_eq!(dialog(), bounds);
        assert_eq!(named(&ctx, &d.last, &done).rect, footer);
    }
    let output = d.pass(Vec::new());
    assert!(!named(&ctx, &output, &t!("moco-calibrate")).disabled);
    d.press(&t!("moco-calibrate"));
    assert!(named(&ctx, &d.last, &t!("moco-calibrate-use")).disabled);
    assert_eq!(dialog(), bounds);
    if simulated {
        let start = d.at(2).unwrap();
        assert!(!named(&ctx, &d.last, "+100").disabled);
        d.press(&t!("moco-count-manual"));
        d.press(&t!("moco-calibrate-back"));
        d.press(&t!("moco-calibrate"));
        assert_eq!(dialog(), bounds);
        for (button, offset) in [("+100", 100), ("-1", 99), ("+1", 100), ("-100", 0)] {
            d.press(button);
            d.until(button, |d| {
                d.at(2) == Some(start + offset)
                    && d.controller().snapshot().motion == brick_moco::protocol::Motion::Idle
            });
        }
        // Reset marks a new start where the motor is, without moving it.
        let shows = |d: &Driver, text: &str| {
            d.last.shapes.iter().any(|clipped| {
                matches!(&clipped.shape, egui::Shape::Text(shape) if shape.galley.text() == text)
            })
        };
        d.press("+100");
        d.until("+100 again", |d| {
            d.at(2) == Some(start + 100)
                && d.controller().snapshot().motion == brick_moco::protocol::Motion::Idle
        });
        d.pass(Vec::new());
        assert!(shows(&d, "100"));
        d.press(&t!("moco-count-reset"));
        assert_eq!(d.at(2), Some(start + 100));
        assert!(shows(&d, "0") && !shows(&d, "100"));
        for target in [200, 300] {
            d.press("+100");
            d.until("+100 from the new start", |d| {
                d.at(2) == Some(start + target)
                    && d.controller().snapshot().motion == brick_moco::protocol::Motion::Idle
            });
        }
        d.pass(Vec::new());
        assert!(shows(&d, "200"));
        // With a unit, 200 steps over 5 deg is 40 steps/deg, which the
        // controller has at once, without moving the motor (MC12).
        let id = d
            .rig
            .controllers_mut()
            .all_mut()
            .next()
            .unwrap()
            .setup(vec!["config 2 unit=deg".into()]);
        d.until("a unit", |d| {
            d.controller().setup_state(id) == Some(brick_moco::SetupState::Done)
        });
        d.pass(Vec::new());
        ctx.memory_mut(|m| m.request_focus(controller::travel_field()));
        d.pass(Vec::new());
        d.pass(vec![egui::Event::Text("5".into())]);
        d.pass(Vec::new());
        assert!(shows(
            &d,
            &t!("moco-calibrate-result", value = "40", unit = "deg")
        ));
        assert!(!named(&ctx, &d.last, &t!("moco-calibrate-use")).disabled);
        d.press(&t!("moco-calibrate-use"));
        d.until("the scale measured", |d| {
            d.controller().snapshot().axes[&2].scale == 40.0 && shows(d, &t!("moco-settings-saved"))
        });
        assert_eq!(
            d.controller().snapshot().axes[&2].unit.as_deref(),
            Some("deg")
        );
        assert_eq!(d.at(2), Some(start + 300));
        assert_eq!(dialog(), bounds);
        d.pass(Vec::new());
        assert!(named(&ctx, &d.last, &t!("moco-settings-apply")).disabled);
    } else {
        d.press(&t!("moco-calibrate-back"));
    }
    let output = d.pass(Vec::new());
    let switch = drawn(&ctx, &output)
        .into_iter()
        .find(|w| w.name == t!("moco-setting-enhigh") && w.on.is_some())
        .unwrap();
    for events in click(switch.rect.center()) {
        d.pass(events);
    }
    let output = d.pass(Vec::new());
    assert!(!named(&ctx, &output, &t!("moco-settings-apply")).disabled);
    assert_eq!(dialog(), bounds);
    d.press(&t!("moco-settings-revert"));
    let output = d.pass(Vec::new());
    assert!(named(&ctx, &output, &t!("moco-settings-apply")).disabled);
    assert_eq!(dialog(), bounds);
    d.press(&t!("moco-controllers-close"));
    assert!(d.tab.controllers.is_none());
    // With one controller its motors appear directly under Motor.
    d.press(&t!("moco-add-axis"));
    d.press(&t!("moco-axis-motor"));
    let motor = match snapshot.axes[&2].name.as_deref() {
        Some(name) => t!("moco-motor-item-named", number = 2, name = name),
        None => t!("moco-motor-item", number = 2),
    };
    d.press(&motor);
    let axis = d.project.axes()[0].clone();
    assert_eq!(axis.motor.as_ref().map(|m| m.axis), Some(2));
    assert_eq!(axis.motor.as_ref().unwrap().controller, "brick-test");
    assert_eq!(d.tab.axis, Some(axis.id));
    // Where it is now is 0, and keyed elsewhere on frame 1.
    d.controller()
        .set_positions(std::collections::BTreeMap::from([(2, 0)]));
    d.until("position 0", |d| d.at(2) == Some(0));
    let mut errors = Vec::new();
    d.tab.apply(
        &mut d.project,
        shot,
        vec![Change::Put {
            axis: axis.id,
            from: None,
            key: key(1, 600.0),
        }],
        &mut errors,
    );
    assert!(errors.is_empty(), "{errors:?}");
    d.until("the rig elsewhere", |d| d.tab.astray.shown());
    d.press(&t!("moco-move-rig"));
    d.until("the rig in position", |d| d.rig.settled());
    assert_eq!(d.at(2), Some(600));
    // Its unit when a real controller's motor has one, too.
    let step = t!("moco-steps", steps = 1, at = "1");
    let on = |what: &str| format!("{} · {what}", axis.name);
    let (back, forward) = (on(&format!("−{step}")), on(&format!("+{step}")));
    let pick = if snapshot.axes[&2].unit.is_some() || simulated {
        t!("moco-jog-step")
    } else {
        "1".to_owned()
    };
    d.pass(Vec::new());
    let first = d.starting(&on("+"));
    d.pick_small(&first, &pick);
    d.press(&forward);
    d.until("one step forward", |d| {
        d.at(2) == Some(601)
            && d.controller().snapshot().motion == brick_moco::protocol::Motion::Idle
    });
    let (home_button, zero_button) = (on(&t!("moco-go-home")), on(&t!("moco-go-zero")));
    d.press(&on(&t!("moco-lane-key")));
    assert_eq!(
        d.project
            .shot(shot)
            .unwrap()
            .moco()
            .key(axis.id, 1)
            .unwrap()
            .value,
        601.0
    );
    d.press(&back);
    d.until("one step back", |d| {
        d.at(2) == Some(600)
            && d.controller().snapshot().motion == brick_moco::protocol::Motion::Idle
    });
    if simulated {
        let id = d
            .rig
            .controllers_mut()
            .all_mut()
            .next()
            .unwrap()
            .setup(vec!["config 2 scale=40 unit=deg".into()]);
        d.until("40 steps per degree", |d| {
            d.controller().setup_state(id) == Some(brick_moco::SetupState::Done)
                && d.controller().snapshot().axes[&2].scale == 40.0
        });
        // A small and a large step are offered at once (MC10).
        d.pick_small(&forward, "1");
        for (button, target) in [("+1 deg", 640), ("+10 deg", 1040), ("−0.1 deg", 1036)] {
            if button == "−0.1 deg" {
                d.pick_small(&on("+1 deg"), "0.1");
            }
            d.press(&on(button));
            d.until(button, |d| d.at(2) == Some(target) && d.at_rest());
        }
        // Typed, it goes there once Enter is pressed, and not before.
        d.type_position(&on("25.9 deg"), "15", egui::Key::Escape);
        assert!(d.tab.jog.fresh() == d.tab.jog, "nothing is typed");
        assert_eq!(d.at(2), Some(1036));
        d.type_position(&on("25.9 deg"), "15", egui::Key::Enter);
        d.until("the position typed", |d| {
            d.at(2) == Some(600) && d.at_rest()
        });
        // Held, it runs until let go of, and does not then step as well.
        let button = named(&ctx, &d.last, &on("+10 deg")).rect.center();
        let started = std::time::Instant::now();
        d.pass(vec![egui::Event::PointerMoved(button)]);
        d.pass(vec![crate::ui_test::button(button, true)]);
        d.until("the motor to run", |d| d.at(2) > Some(650));
        assert_eq!(
            d.controller().snapshot().motion,
            brick_moco::protocol::Motion::Jogging
        );
        d.until("a while", |_| {
            started.elapsed() > std::time::Duration::from_millis(1800)
        });
        assert!(!d.at_rest(), "it runs for as long as it is held");
        d.pass(vec![crate::ui_test::button(button, false)]);
        d.until("the motor to stop", Driver::at_rest);
        let stopped = d.at(2).unwrap();
        for _ in 0..15 {
            d.pass(Vec::new());
            assert!(d.at_rest(), "letting go moves it no further");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(d.at(2), Some(stopped));
        d.pass(Vec::new());
        d.pick_small(&on("+0.1 deg"), &t!("moco-jog-step"));
    }
    if simulated {
        let home = d.at(2).unwrap();
        // With nowhere to go yet, a click offers to set it, as a right click
        // does.
        d.right_click(&home_button);
        d.press(&t!("moco-set-home"));
        d.press(&back);
        d.until("one step short of home", |d| {
            d.at(2) == Some(home - 1)
                && d.controller().snapshot().motion == brick_moco::protocol::Motion::Idle
        });
        let undo = t!("moco-undo-zero");
        let offered = |d: &Driver| drawn(&d.ctx, &d.last).iter().any(|w| w.name == undo);
        assert!(!offered(&d));
        d.right_click(&zero_button);
        d.press(&t!("moco-motor-zero"));
        d.until("new rig origin", |d| d.at(2) == Some(0) && offered(d));
        // Undone after moving on, it measures from the zero before, with
        // home where it was (MC15).
        d.press(&forward);
        d.until("a step on", |d| d.at(2) == Some(1) && d.at_rest());
        d.right_click(&zero_button);
        d.press(&t!("moco-motor-zero"));
        d.until("the motor's zero", |d| d.at(2) == Some(0));
        d.press(&undo);
        d.until("the rig's zero again", |d| d.at(2) == Some(1));
        d.press(&undo);
        d.until("the first zero again", |d| {
            d.at(2) == Some(home) && !offered(d)
        });
        assert_eq!(d.controller().snapshot().home.get(&2), Some(&home));
        d.press(&back);
        d.until("short of home again", |d| {
            d.at(2) == Some(home - 1) && d.at_rest()
        });
        d.right_click(&zero_button);
        d.press(&t!("moco-motor-zero"));
        d.until("the origin set again", |d| d.at(2) == Some(0) && offered(d));
        // Zero already, setting it again leaves the last to undo.
        d.right_click(&zero_button);
        d.press(&t!("moco-motor-zero"));
        assert_eq!(d.tab.zeros.count(), 1);
        d.press(&t!("dismiss"));
        assert!(!offered(&d));
        for (button, target) in [(home_button.clone(), 1), (zero_button.clone(), 0)] {
            d.press(&button);
            d.until(&button, |d| {
                d.at(2) == Some(target)
                    && d.controller().snapshot().motion == brick_moco::protocol::Motion::Idle
            });
        }
    }
    // Called 0 where it stopped.
    d.right_click(&zero_button);
    d.press(&t!("moco-motor-zero"));
    d.until("position 0 again", |d| d.at(2) == Some(0));
    let output = d.pass(vec![egui::Event::PointerGone]);
    assert!(
        drawn(&ctx, &output)
            .iter()
            .all(|w| w.name != t!("moco-stop-rig")),
        "Stop Rig shows only while it moves"
    );
    // Renamed, the project's motor follows it.
    d.name_controller("brick-test-2");
    let renamed = d.project.axis(axis.id).unwrap().motor.clone().unwrap();
    assert_eq!(renamed.controller, "brick-test-2");
    assert!(
        d.rig
            .reachable(d.project.axis(axis.id).unwrap(), &d.cameras)
    );
    assert!(d.rig.errors().is_empty());
    // A real controller gets its name back.
    let name = before.unwrap_or_else(|| "-".into());
    let id = d
        .rig
        .controllers_mut()
        .all_mut()
        .next()
        .unwrap()
        .setup(vec![format!("config name={name}"), "save".into()]);
    d.until("the name back", |d| {
        d.controller().setup_state(id) == Some(brick_moco::SetupState::Done)
    });
}

/// A motor whose controller is not there says so once, with the way to the
/// Controllers dialog in place of buttons that would do nothing, its keys can
/// still be set, and its settings show only when asked for (MC2, MC10).
#[test]
fn a_motor_without_its_controller_says_what_to_do() {
    let (_dir, mut project, _, _) = shot_project();
    let motor = Motor {
        controller: "slider".into(),
        axis: 1,
        min: -3200.0,
        max: 3200.0,
    };
    let axis = project
        .add_axis(Axis {
            motor: Some(motor),
            ..Axis::new(AxisKind::Motor, "Dolly".into())
        })
        .unwrap();
    let mut d = Driver::new(project, Rig::default());
    d.tab.axis = Some(axis);
    d.pass(Vec::new());
    // Labels have no names, so any text drawn is looked for.
    fn holds(shape: &egui::Shape, text: &str) -> bool {
        match shape {
            egui::Shape::Text(drawn) => drawn.galley.text() == text,
            egui::Shape::Vec(shapes) => shapes.iter().any(|s| holds(s, text)),
            _ => false,
        }
    }
    let shows = |d: &Driver, text: &str| d.last.shapes.iter().any(|s| holds(&s.shape, text));
    let missing = t!("moco-error-controller-missing", name = "slider");
    assert!(shows(&d, &missing));
    for name in [
        format!("Dolly · {}", t!("moco-go-home")),
        format!("Dolly · {}", t!("moco-go-zero")),
        format!("Dolly · {}", t!("moco-lane-key")),
        t!("moco-stop-rig"),
    ] {
        assert!(
            crate::ui_test::drawn(&d.ctx, &d.last)
                .iter()
                .all(|w| w.name != name),
            "{name} does nothing without a controller"
        );
    }
    assert!(shows(&d, &t!("moco-motor-position")));

    // An offline motor can still be keyed precisely without a controller.
    let shot = d.project.active().unwrap().shot_id();
    d.press("+");
    let key = d.project.shot(shot).unwrap().moco().key(axis, 1).unwrap();
    assert_eq!(key.value, 1.0);
    assert_eq!(d.rig.frame(), None);

    let settle = t!("moco-axis-settle");
    assert!(!shows(&d, &settle));
    d.press(&t!("moco-axis-settings"));
    // They are under the fold of the smallest window. Record stays at the
    // bottom however far the details are scrolled (MC6).
    let place = |d: &Driver, name: String| crate::ui_test::named(&d.ctx, &d.last, &name).rect;
    let record = place(&d, t!("moco-record-move"));
    let at = place(&d, t!("moco-axis-settings")).center();
    let scroll = |d: &mut Driver, by: f32| {
        d.pass(vec![egui::Event::PointerMoved(at)]);
        d.pass(vec![egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, by),
            modifiers: egui::Modifiers::NONE,
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
        }]);
        for _ in 0..30 {
            d.pass(Vec::new());
        }
    };
    scroll(&mut d, -120.0);
    assert!(shows(&d, &settle));
    assert_eq!(place(&d, t!("moco-record-move")), record);
    scroll(&mut d, 120.0);
    d.press(&t!("moco-axis-settings"));
    assert!(!shows(&d, &settle));

    d.press(&t!("moco-open-controllers"));
    assert!(d.tab.controllers.is_some());
}

#[test]
fn the_tab_drives_the_simulated_controller() {
    if let Some(controller) = brick_moco::simulator::controller() {
        drive_a_controller(controller, true);
    }
}

/// A motor's ends are found in the Controllers dialog by moving it to each,
/// in either order, past its old limits once they are lifted, and become its
/// limits and its lane. Canceled, or left for another page, its limits stay
/// (MC17).
#[test]
fn a_motors_ends_are_calibrated_by_moving_it_to_them() {
    let Some(controller) = brick_moco::simulator::controller() else {
        return;
    };
    let (_dir, mut project, _, _) = shot_project();
    let axis = Axis {
        motor: Some(Motor::new("sim", 2)),
        ..Axis::new(AxisKind::Motor, "Slide".into())
    };
    let axis = project.add_axis(axis).unwrap();
    let mut d = Driver::new(project, Rig::with_controller(controller));
    d.until("the controller", |d| d.controller().connected());
    d.rig
        .controllers_mut()
        .all_mut()
        .next()
        .unwrap()
        .setup(vec![
            "config name=sim".into(),
            QUICK.into(),
            "config 2 min=-50 max=50".into(),
        ]);
    let limits = |d: &Driver| {
        let config = &d.controller().snapshot().axes[&2];
        (config.min, config.max)
    };
    d.until("the limits", |d| {
        d.rig.controller("sim").is_ok() && limits(d) == (-50, 50)
    });
    let page = |d: &mut Driver, number: u8| {
        d.press(&t!("moco-motor-item", number = number));
        for _ in 0..12 {
            d.pass(Vec::new());
        }
    };
    let enabled = |d: &Driver, name: &str| {
        crate::ui_test::drawn(&d.ctx, &d.last)
            .iter()
            .any(|w| w.name == name && !w.disabled)
    };
    d.press(&t!("moco-controllers-count", count = 1));
    page(&mut d, 2);
    let (start, save) = (t!("moco-ends"), t!("moco-ends-save"));
    let lift = |d: &mut Driver| {
        d.until("calibration offered", |d| enabled(d, &start));
        d.press(&start);
        // What is lifted could be saved for good otherwise.
        assert!(!enabled(d, &t!("moco-settings-save")));
        d.press(&t!("moco-ends-lift"));
        d.until("no limits", |d| {
            !d.controller().snapshot().axes[&2].limited() && enabled(d, &t!("moco-ends-set-begin"))
        });
    };

    // Given up, the limits lifted are put back.
    lift(&mut d);
    d.press(&t!("cancel"));
    d.until("the limits again", |d| limits(d) == (-50, 50));
    lift(&mut d);
    page(&mut d, 3);
    d.until("the limits once more", |d| limits(d) == (-50, 50));
    page(&mut d, 2);

    // The highest first: which is lower does not matter.
    lift(&mut d);
    let step = t!("moco-steps", steps = 100, at = "100");
    d.press(&format!("+{step}"));
    d.until("past the old limit", |d| {
        d.at(2) == Some(100) && enabled(d, &t!("moco-ends-set-begin"))
    });
    d.press(&t!("moco-ends-set-begin"));
    assert!(!enabled(&d, &save));
    d.press(&t!("moco-ends-set-end"));
    assert!(!enabled(&d, &save), "the same place twice");
    d.press(&format!("−{step}"));
    d.until("back", |d| {
        d.at(2) == Some(0) && enabled(d, &t!("moco-ends-set-end"))
    });
    d.press(&t!("moco-ends-set-end"));
    assert!(enabled(&d, &save));
    d.press(&save);
    d.until("the ends saved", |d| {
        limits(d) == (0, 100) && enabled(d, &start)
    });
    let motor = d.project.axis(axis).unwrap().motor.clone().unwrap();
    assert_eq!((motor.min, motor.max), (0.0, 100.0));
    assert!(!enabled(&d, &t!("moco-settings-apply")), "nothing to send");
    assert!(d.rig.errors().is_empty());
}

/// MC20, MC22: a motor is said to be somewhere else in the Controllers dialog, in
/// its unit, without moving it, and that is undone as a zero is.
#[test]
fn a_motors_position_is_typed_in_the_controllers_dialog() {
    let Some(controller) = brick_moco::simulator::controller() else {
        return;
    };
    let (_dir, mut project, _, _) = shot_project();
    let axis = Axis {
        motor: Some(Motor::new("sim", 2)),
        ..Axis::new(AxisKind::Motor, "Slide".into())
    };
    project.add_axis(axis).unwrap();
    let mut d = Driver::new(project, Rig::with_controller(controller));
    d.until("the controller", |d| d.controller().connected());
    d.rig
        .controllers_mut()
        .all_mut()
        .next()
        .unwrap()
        .setup(vec![
            "config name=sim".into(),
            "config 2 unit=mm scale=80".into(),
        ]);
    d.until("the unit", |d| {
        d.rig.controller("sim").is_ok() && d.controller().snapshot().axes[&2].scale == 80.0
    });
    let enabled = |d: &Driver, name: &str| {
        crate::ui_test::drawn(&d.ctx, &d.last)
            .iter()
            .any(|w| w.name == name && !w.disabled)
    };
    d.press(&t!("moco-controllers-count", count = 1));
    d.press(&t!("moco-motor-item", number = 2));
    for _ in 0..12 {
        d.pass(Vec::new());
    }
    let (field, set) = (t!("moco-motor-position"), t!("moco-position-set-button"));
    assert!(!enabled(&d, &set), "nothing entered");
    // MC22: its Home is shown in its unit, wherever the motor goes.
    let shows = |d: &Driver, text: &str| crate::ui_test::painted(&d.last, text);
    let set_home = t!("moco-home-here");
    d.press(&set_home);
    d.until("the Home", |d| {
        d.controller().snapshot().home.get(&2) == Some(&0) && !enabled(d, &set_home)
    });
    let controller = d.rig.controllers_mut().all_mut().next().unwrap();
    controller.move_to(std::collections::BTreeMap::from([(2, 80)]));
    d.until("away from Home", |d| {
        d.at(2) == Some(80) && d.at_rest() && shows(d, "0.0")
    });
    d.until("Home offered here", |d| enabled(d, &set_home));
    // Typed instead, within the motor's limits, without moving it.
    let controller = d.rig.controllers_mut().all_mut().next().unwrap();
    controller.setup(vec!["config 2 min=-8000 max=8000".into()]);
    d.until("the limits", |d| {
        d.controller().snapshot().axes[&2].max == 8000
    });
    let (home, set_typed) = (t!("moco-home-row"), t!("moco-set-home"));
    let type_home = |d: &mut Driver, text: &str| {
        d.press(&home);
        d.pass(vec![egui::Event::Text(text.into())]);
        d.pass(Vec::new());
    };
    type_home(&mut d, "500");
    assert!(!enabled(&d, &set_typed), "past the limits");
    d.press(&t!("moco-motor-item", number = 3));
    d.press(&t!("moco-motor-item", number = 2));
    for _ in 0..12 {
        d.pass(Vec::new());
    }
    assert!(enabled(&d, &set_home), "dropped with the page");
    for (text, to) in [("-20", -1600), ("0", 0)] {
        type_home(&mut d, text);
        assert_ne!(d.controller().snapshot().home.get(&2), Some(&to));
        d.press(&set_typed);
        d.until("the Home typed", |d| {
            d.controller().snapshot().home.get(&2) == Some(&to) && enabled(d, &set_home)
        });
        assert_eq!(d.at(2), Some(80), "nothing moves");
    }
    d.press(&field);
    d.pass(vec![egui::Event::Text("12.5".into())]);
    d.pass(Vec::new());
    assert_eq!(d.at(2), Some(80), "not until it is set");
    d.press(&set);
    d.until("the position", |d| d.at(2) == Some(1000) && d.at_rest());
    d.until("nothing left to set", |d| !enabled(d, &set));
    assert_eq!(d.controller().snapshot().home.get(&2), Some(&920));
    d.until("the Home from the new zero", |d| shows(d, "11.5"));
    // Entered but not set, it goes with the page.
    d.press(&field);
    d.pass(vec![egui::Event::Text("3".into())]);
    d.pass(Vec::new());
    assert!(enabled(&d, &set));
    for number in [3, 2] {
        d.press(&t!("moco-motor-item", number = number));
        for _ in 0..12 {
            d.pass(Vec::new());
        }
    }
    assert!(!enabled(&d, &set));
    d.press(&t!("moco-controllers-close"));
    let undo = t!("moco-undo-position");
    d.until("undo offered", |d| enabled(d, &undo));
    // Undone after moving on, only the correction is taken back.
    let controller = d.rig.controllers_mut().all_mut().next().unwrap();
    controller.move_to(std::collections::BTreeMap::from([(2, 1040)]));
    d.until("moved on", |d| d.at(2) == Some(1040) && d.at_rest());
    d.press(&undo);
    d.until("the zero before", |d| d.at(2) == Some(120));
    assert_eq!(d.tab.zeros.count(), 0);
    assert!(d.rig.errors().is_empty());
}

/// MC18: the rig goes along with a key as it is changed, whole, but an axis
/// moved by hand stays until it is keyed, a key dragged to another frame
/// waits until it is let go, and Stop Rig stops it for the rest of the drag.
#[test]
fn the_rig_follows_a_key_as_it_is_dragged() {
    let Some(controller) = brick_moco::simulator::controller() else {
        return;
    };
    let (_dir, mut project, shot) = bare_project();
    let mut moco = ShotMoco::default();
    let motors = [1, 2].map(|number| {
        let axis = Axis {
            motor: Some(Motor::new("sim", number)),
            settle: 0.0,
            ..Axis::new(AxisKind::Motor, format!("Motor {number}"))
        };
        let axis = project.add_axis(axis).unwrap();
        moco.set_key(axis, key(1, 0.0));
        moco.set_key(axis, key(11, 100.0));
        axis
    });
    project.set_moco(shot, moco).unwrap();
    let mut d = Driver::new(project, Rig::with_controller(controller));
    d.until("the controller", |d| d.controller().connected());
    let setup = d.rig.controllers_mut().all_mut().next().unwrap();
    setup.setup(vec!["config name=sim".into(), QUICK.into()]);
    d.until("the name", |d| d.rig.controller("sim").is_ok());
    d.until("rest", |d| !d.rig.under_way());
    let at = |one, two| move |d: &Driver| d.at(1) == Some(one) && d.at(2) == Some(two);

    // The pointer is down as on the slider, and the key held is its.
    let pointer = egui::pos2(500.0, 500.0);
    let button = |pressed| egui::Event::PointerButton {
        pos: pointer,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let drag = |d: &mut Driver, axis, from, key| {
        let saved = d.project.shot(shot).unwrap().moco().clone();
        d.tab.hold(&saved, axis, from, key);
        d.pass(Vec::new());
    };
    d.tab.timeline.playhead = 10;
    d.pass(vec![egui::Event::PointerMoved(pointer)]);
    d.pass(Vec::new());
    assert_eq!(d.rig.frame(), None);
    d.pass(vec![button(true)]);
    drag(&mut d, motors[0], 11, key(11, 150.0));
    // The whole rig goes to the frame, before the key is let go.
    d.until("the rig to follow", at(150, 100));
    assert!(d.tab.held.is_some());
    // Many changes on the way end at the last of them.
    for value in 0..40 {
        drag(&mut d, motors[0], 11, key(11, 150.0 + value as f32));
    }
    d.until("the last change", at(189, 100));
    // Another frame waits until the key is let go.
    drag(&mut d, motors[0], 11, key(21, 300.0));
    for _ in 0..15 {
        d.pass(Vec::new());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(at(189, 100)(&d));
    d.pass(vec![button(false)]);
    d.until("the key let go", at(300, 100));
    d.until("rest", |d| !d.rig.under_way());

    // Moved by hand, an axis keeps its place while another is changed.
    d.pass(Vec::new());
    d.press(&format!("Motor 2 · {}", t!("moco-go-zero")));
    d.until("motor 2 at zero", at(300, 0));
    d.until("rest", |d| !d.rig.under_way());
    d.tab.axis = Some(motors[0]);
    d.tab.timeline.playhead = 20;
    d.pass(vec![button(true)]);
    drag(&mut d, motors[0], 21, key(21, 250.0));
    d.pass(vec![button(false)]);
    d.until("motor 1 alone", at(250, 0));
    d.until("rest", |d| !d.rig.under_way());
    assert_eq!(d.rig.left_out(), [motors[1]]);
    // Keyed there, nothing moves, and it goes along again.
    d.pass(Vec::new());
    d.press(&format!("Motor 2 · {}", t!("moco-lane-key")));
    d.pass(vec![button(true)]);
    drag(&mut d, motors[1], 21, key(21, 40.0));
    d.pass(vec![button(false)]);
    d.until("motor 2 too", at(250, 40));
    d.until("rest", |d| !d.rig.under_way());

    // Stopped, it stays for the rest of the drag, and the next goes on.
    d.tab.axis = Some(motors[0]);
    d.pass(vec![button(true)]);
    drag(&mut d, motors[0], 21, key(21, 3000.0));
    d.until("the rig to move", |d| d.rig.under_way());
    d.rig.stop();
    d.tab.follow.halt();
    d.until("rest", |d| !d.rig.under_way());
    drag(&mut d, motors[0], 21, key(21, 3100.0));
    let stopped = d.at(1);
    for _ in 0..15 {
        d.pass(Vec::new());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(d.at(1), stopped);
    d.pass(vec![button(false)]);
    d.pass(vec![button(true)]);
    drag(&mut d, motors[0], 21, key(21, 260.0));
    d.pass(vec![button(false)]);
    d.until("the next change", at(260, 40));
    assert!(d.rig.errors().is_empty());
}

/// MC23: the tab says when the rig is not where the playhead is, and stops
/// saying so once it is sent there.
#[test]
fn a_rig_elsewhere_than_the_playhead_is_said() {
    let Some(controller) = brick_moco::simulator::controller() else {
        return;
    };
    let (_dir, mut project, shot) = bare_project();
    let mut moco = ShotMoco::default();
    for number in [1, 2] {
        let axis = Axis {
            motor: Some(Motor::new("sim", number)),
            settle: 0.0,
            ..Axis::new(AxisKind::Motor, format!("Motor {number}"))
        };
        let axis = project.add_axis(axis).unwrap();
        moco.set_key(axis, key(1, 0.0));
        // The second stays where it is.
        moco.set_key(axis, key(11, if number == 1 { 100.0 } else { 0.0 }));
    }
    project.set_moco(shot, moco).unwrap();
    let mut d = Driver::new(project, Rig::with_controller(controller));
    d.until("the controller", |d| d.controller().connected());
    let setup = d.rig.controllers_mut().all_mut().next().unwrap();
    setup.setup(vec!["config name=sim".into(), QUICK.into()]);
    d.until("the name", |d| d.rig.controller("sim").is_ok());
    d.until("the first frame", |d| d.tab.astray.there());
    assert_eq!(d.tab.astray.names(), None);

    // Moving the playhead leaves the rig behind.
    d.tab.timeline.playhead = 10;
    d.until("the rig elsewhere", |d| d.tab.astray.shown());
    assert_eq!(d.tab.astray.names().as_deref(), Some("Motor 1"));
    assert_eq!(d.at(1), Some(0));

    d.press(&t!("moco-move-rig"));
    d.until("the rig there", |d| d.tab.astray.there());
    assert_eq!(d.at(1), Some(100));
    assert!(!d.tab.astray.shown());

    // Not said while it plays, when the rig is not to follow.
    d.tab.timeline.playhead = 0;
    d.until("the rig elsewhere", |d| d.tab.astray.shown());
    assert_eq!(d.tab.astray.at(), Some(11));
    d.tab.timeline.play_from(0, 11);
    d.pass(Vec::new());
    assert!(!d.tab.astray.shown());
}

/// MC18: a position typed is gone to once it is typed, not at each digit.
#[test]
fn the_rig_waits_for_a_number_to_be_typed() {
    let Some(controller) = brick_moco::simulator::controller() else {
        return;
    };
    let (_dir, mut project, shot) = bare_project();
    let axis = Axis {
        motor: Some(Motor::new("sim", 2)),
        settle: 0.0,
        ..Axis::new(AxisKind::Motor, "Pan".into())
    };
    let axis = project.add_axis(axis).unwrap();
    let mut moco = ShotMoco::default();
    moco.set_key(axis, key(1, 0.0));
    project.set_moco(shot, moco).unwrap();
    let mut d = Driver::new(project, Rig::with_controller(controller));
    d.until("the controller", |d| d.controller().connected());
    let setup = d.rig.controllers_mut().all_mut().next().unwrap();
    setup.setup(vec!["config name=sim".into(), QUICK.into()]);
    d.until("the name", |d| d.rig.controller("sim").is_ok());
    d.until("rest", |d| !d.rig.under_way());
    // The number between − and + in the details.
    let minus = crate::ui_test::named(&d.ctx, &d.last, "−").rect;
    let field = egui::pos2(minus.right() + 30.0, minus.center().y);
    for events in crate::ui_test::click(field) {
        d.pass(events);
    }
    d.pass(Vec::new());
    assert!(d.ctx.text_edit_focused());
    let press = |key, modifiers, pressed| crate::ui_test::key(key, modifiers, pressed);
    let all = egui::Modifiers::COMMAND;
    d.pass(vec![
        press(egui::Key::A, all, true),
        press(egui::Key::A, all, false),
    ]);
    for digit in ["4", "0", "0"] {
        d.pass(vec![egui::Event::Text(digit.into())]);
        for _ in 0..12 {
            d.pass(Vec::new());
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(d.at(2), Some(0));
        assert!(!d.rig.under_way());
    }
    let none = egui::Modifiers::NONE;
    d.pass(vec![
        press(egui::Key::Enter, none, true),
        press(egui::Key::Enter, none, false),
    ]);
    d.until("where it was typed", |d| d.at(2) == Some(400));
}

/// MC3: live view is made large and small again, by its button or the
/// picture, leaving room for the timeline in the smallest window.
#[test]
fn live_view_is_enlarged_and_shrunk() {
    let (_dir, project, ..) = shot_project();
    let mut d = Driver::new(project, Rig::default());
    d.remembered.details_width = 350;
    d.pass(Vec::new());
    d.press("Enlarge");
    let large = f32::from(d.remembered.details_width);
    assert!((LARGE_LEAST..=crate::MIN_WINDOW_SIZE.x * LARGE_SHARE).contains(&large));
    d.press("Shrink");
    assert_eq!(d.remembered.details_width, 350);
}

/// Every motor is keyed where it is in one change, whichever axis is
/// selected, and none is when one cannot be (MC14).
#[test]
fn every_motor_is_keyed_where_it_is_at_once() {
    let Some(controller) = brick_moco::simulator::controller() else {
        return;
    };
    let (_dir, mut project, shot, focus) = shot_project();
    let motors: Vec<u32> = [1, 2]
        .into_iter()
        .map(|number| {
            let axis = Axis {
                motor: Some(Motor::new("sim", number)),
                ..Axis::new(AxisKind::Motor, format!("Motor {number}"))
            };
            project.add_axis(axis).unwrap()
        })
        .collect();
    let mut d = Driver::new(project, Rig::with_controller(controller));
    d.until("the controller", |d| d.controller().connected());
    d.rig
        .controllers_mut()
        .all_mut()
        .next()
        .unwrap()
        .setup(vec!["config name=sim".into(), QUICK.into()]);
    d.until("the name", |d| d.rig.controller("sim").is_ok());
    let put = |d: &mut Driver, one: i64, two: i64| {
        // Undoing a key sends the rig after it, and none is keyed on the way.
        d.until("rest", |d| !d.rig.under_way());
        let positions = std::collections::BTreeMap::from([(1, one), (2, two)]);
        d.controller().set_positions(positions);
        d.until("the positions", |d| {
            d.at(1) == Some(one) && d.at(2) == Some(two)
        });
        d.pass(Vec::new());
    };
    put(&mut d, 120, -340);
    d.tab.timeline.playhead = 4;
    assert_eq!(d.tab.axis, Some(focus));
    d.tab.commands.push(Command::MocoKeyAll);
    d.pass(Vec::new());
    let value = |d: &Driver, axis| {
        let moco = d.project.shot(shot).unwrap().moco();
        moco.key(axis, 5).map(|key| key.value)
    };
    assert_eq!(value(&d, motors[0]), Some(120.0));
    assert_eq!(value(&d, motors[1]), Some(-340.0));
    assert_eq!(value(&d, focus), None);
    assert_eq!(d.tab.axis, Some(focus), "the axis stays selected");
    assert_eq!(d.tab.history.undo.len(), 1, "one change");

    // Outside its lane, the lane grows to hold the key.
    d.tab.axis = Some(motors[0]);
    put(&mut d, 200, 5000);
    let all = |what: String| format!("{} · {what}", t!("moco-all-motors"));
    let key_all = all(t!("moco-lane-key"));
    d.press(&key_all);
    assert_eq!(value(&d, motors[1]), Some(5000.0));
    let lane = |d: &Driver, axis| d.project.axis(axis).unwrap().range();
    assert_eq!(lane(&d, motors[0]), -3200.0..=3200.0);
    assert_eq!(lane(&d, motors[1]), -3200.0..=7050.0);
    d.tab.commands.push(Command::MocoUndo);
    d.pass(Vec::new());
    assert_eq!(value(&d, motors[1]), Some(-340.0));
    d.tab.commands.push(Command::MocoUndo);
    d.pass(Vec::new());
    assert_eq!(value(&d, motors[0]), None);
    assert_eq!(value(&d, motors[1]), None);

    // The button over the lanes does the same.
    put(&mut d, 200, 300);
    d.tab.timeline.playhead = 4;
    d.press(&key_all);
    assert_eq!(value(&d, motors[0]), Some(200.0));
    assert_eq!(value(&d, motors[1]), Some(300.0));

    // A lane's controls move its motor alone, whichever axis is selected.
    d.tab.axis = Some(motors[0]);
    d.press(&format!("Motor 2 · {}", t!("moco-go-zero")));
    d.until("motor 2 at zero", |d| d.at(2) == Some(0) && d.at_rest());
    assert_eq!(d.at(1), Some(200));
    assert_eq!(d.tab.axis, Some(motors[0]), "the axis stays selected");

    // Those over them move them all.
    d.pass(Vec::new());
    d.press(&all(t!("moco-go-zero")));
    d.until("every motor at zero", |d| {
        d.at(1) == Some(0) && d.at(2) == Some(0) && d.at_rest()
    });

    // Steps picked in a lane are saved on its controller, which then says
    // how far the lane moves it, whatever was picked before (MC10, MF11).
    let kept = |d: &Driver| {
        let config = &d.controller().snapshot().axes[&1];
        ["small", "large"].map(|key| {
            let field = config.fields.iter().find(|(k, _)| k == key);
            field.map(|(_, value)| value.clone()).unwrap_or_default()
        })
    };
    assert_eq!(kept(&d), ["-", "-"]);
    d.pick_small(&d.starting("Motor 1 · +"), "10");
    let small = d.starting("Motor 1 · −10 ");
    d.right_click(&small);
    d.press(&t!("moco-jog-keep"));
    d.until("the steps kept", |d| {
        kept(d) == ["10".to_owned(), "1000".to_owned()] && d.tab.keeping.is_empty()
    });
    d.rig
        .controllers_mut()
        .all_mut()
        .next()
        .unwrap()
        .setup(vec!["config 1 small=5 large=50".into()]);
    d.until("the controller's steps", |d| {
        kept(d) == ["5".to_owned(), "50".to_owned()]
    });
    d.pass(Vec::new());
    d.starting("Motor 1 · +5 ");
    d.starting("Motor 1 · +50 ");

    // Dragging the bottom edge of one lane resizes them all, and once they
    // are too short for the steps those are hidden, but not the rest.
    let drawn = |d: &mut Driver, start: &str| {
        d.pass(Vec::new());
        crate::ui_test::drawn(&d.ctx, &d.last)
            .into_iter()
            .find(|w| w.name.starts_with(start))
            .map(|w| w.rect)
    };
    let home = |motor: u8| format!("Motor {motor} · {}", t!("moco-go-home"));
    let edge = |d: &mut Driver| {
        // Home is in the middle of a short lane, and else of its first row.
        let button = drawn(d, &home(1)).unwrap();
        let height = d.tab.lane_height;
        let center = if height < 60.0 {
            button.center().y
        } else {
            button.bottom() + 2.0
        };
        egui::pos2(button.left() - 40.0, center + height / 2.0)
    };
    let apart = |d: &mut Driver| {
        let top = drawn(d, &home(1)).unwrap().top();
        drawn(d, &home(2)).unwrap().top() - top
    };
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let usual = Remembered::default().lane_height;
    let before = apart(&mut d);
    assert!(drawn(&mut d, "Motor 2 · +").is_some());
    let from = edge(&mut d);
    d.pass(vec![egui::Event::PointerMoved(from)]);
    d.pass(vec![button(from, true)]);
    for by in [-10.0, -20.0, -30.0] {
        d.pass(vec![egui::Event::PointerMoved(from + egui::vec2(0.0, by))]);
    }
    assert_eq!(d.remembered.lane_height, usual, "not until let go of");
    d.pass(vec![button(from - egui::vec2(0.0, 30.0), false)]);
    d.pass(Vec::new());
    assert_eq!(d.remembered.lane_height, usual - 30);
    assert!((apart(&mut d) - (before - 30.0)).abs() < 1.0);
    for motor in [1, 2] {
        assert_eq!(drawn(&mut d, &format!("Motor {motor} · +")), None);
        assert!(drawn(&mut d, &home(motor)).is_some());
        assert!(drawn(&mut d, &format!("Motor {motor} · 0")).is_some());
    }
    // A double click puts them back.
    let from = edge(&mut d);
    for events in crate::ui_test::click(from) {
        d.pass(events);
    }
    for events in crate::ui_test::click(from) {
        d.pass(events);
    }
    d.pass(Vec::new());
    assert_eq!(d.remembered.lane_height, usual);
    assert!(drawn(&mut d, "Motor 2 · +").is_some());
}

/// The virtual rig is added and removed in the Controllers dialog, and is
/// a controller as one plugged in is (MC13).
#[cfg(all(debug_assertions, unix, not(feature = "screenshots")))]
#[test]
fn the_virtual_rig_is_added_in_the_controllers_dialog() {
    use brick_moco::simulator::{VIRTUAL, built};
    if !built() {
        return;
    }
    let (_dir, project, _) = bare_project();
    let mut d = Driver::new(project, Rig::default());
    d.press(&t!("moco-add-motor"));
    d.press(&t!("moco-open-controllers"));
    d.press(&t!("moco-virtual-rig-add"));
    // Tests never look through the computer's own ports.
    d.rig.controllers_mut().scan(true, |_| true);
    d.until("the virtual rig", |d| d.rig.controller(VIRTUAL).is_ok());
    // It may have connected after the last pass was drawn.
    d.pass(Vec::new());
    // Its page shows, with its motors by number.
    crate::ui_test::named(&d.ctx, &d.last, &t!("moco-motor-item", number = 8));
    d.press(&t!("moco-virtual-rig-remove"));
    assert!(d.rig.controllers().all().next().is_none());
    crate::ui_test::named(&d.ctx, &d.last, &t!("moco-virtual-rig-add"));
}

/// A real controller, on the port `BRICK_MOCO_PORT` names. It moves motor
/// 2, so run it with nothing wired to it, or a motor free to turn.
#[test]
#[ignore = "needs a controller on BRICK_MOCO_PORT"]
fn a_real_controller_follows_the_tab() {
    let port = std::env::var("BRICK_MOCO_PORT").expect("BRICK_MOCO_PORT");
    drive_a_controller(brick_moco::Controller::open(&port), false);
}

#[test]
fn motor_units_round_trip_whole_steps() {
    let axis = Axis::new(AxisKind::Motor, "Pan".into());
    let mut unit = MotorUnit {
        name: "deg".into(),
        scale: 17.7778,
        decimals: 1,
    };
    assert_eq!(format_value(&axis, -800.0, Some(&unit)), "-45.0 deg");
    assert_eq!(unit.parse("1.5"), Some(27.0));
    assert_eq!(unit.parse("NaN"), None);
    // As many decimals wherever it is, and no sign on what shows as zero.
    unit.scale = 22755.57;
    unit.decimals = 2;
    assert_eq!(unit.number(113_778.0), "5.00");
    assert_eq!(unit.number(113_779.0), "5.00");
    assert_eq!(unit.number(-1.0), "0.00");
    assert_eq!(unit.number(-228.0), "-0.01");
    // Exactly, no more decimals than tell a step from the next.
    assert_eq!(unit.exact(113_778.0), "5.00");
    assert_eq!(unit.exact(113_779.0), "5.00005");
    for scale in [17.7778, 1000.0, 3200.0] {
        unit.scale = scale;
        for steps in [-800.0, -1.0, 0.0, 1.0, 12345.0] {
            assert_eq!(unit.parse(&unit.exact(steps)), Some(steps));
        }
    }
}

/// MC10: clicking a position's field and leaving it keeps the step it was at,
/// though fewer decimals show, while typing another changes it.
#[test]
fn leaving_a_position_field_keeps_its_step() {
    let unit = MotorUnit {
        name: "cm".into(),
        scale: 22755.57,
        decimals: 2,
    };
    let ctx = crate::ui_test::context();
    let mut value = 113_800.0_f32;
    let mut pass = |events: Vec<egui::Event>| {
        let input = crate::ui_test::input(egui::vec2(400.0, 200.0), events);
        let mut at = egui::Pos2::ZERO;
        let _ = crate::ui_test::run(&ctx, input, |ui| {
            let shown = f64::from(value);
            let field = egui::DragValue::new(&mut value).max_decimals(0);
            at = ui
                .add(MotorUnit::field(Some(&unit), shown, field))
                .rect
                .center();
        });
        (at, value)
    };
    let (field, _) = pass(vec![]);
    let away = egui::pos2(300.0, 150.0);
    for (typed, expected) in [(None, 113_800.0), (Some("5.01"), 114_005.0)] {
        for events in crate::ui_test::click(field) {
            pass(events);
        }
        pass(vec![]);
        assert!(ctx.memory(egui::Memory::focused).is_some());
        if let Some(text) = typed {
            pass(vec![egui::Event::Text(text.into())]);
        }
        for events in crate::ui_test::click(away) {
            pass(events);
        }
        pass(vec![]);
        ctx.memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
        });
        pass(vec![]);
        assert_eq!(pass(vec![]).1, expected);
    }
}

/// MC10, MC18: a motor added before its unit was known gets a lane that
/// suits it, and moving it from its lane, by a click, typing, or a button
/// held, takes its key at the playhead along while the rig follows.
#[test]
fn moving_a_motor_from_its_lane_changes_its_key() {
    let Some(controller) = brick_moco::simulator::controller() else {
        return;
    };
    let (_dir, mut project, shot) = bare_project();
    let axis = Axis {
        motor: Some(Motor::new("sim", 1)),
        settle: 0.0,
        ..Axis::new(AxisKind::Motor, "Slider".into())
    };
    let axis = project.add_axis(axis).unwrap();
    let mut moco = ShotMoco::default();
    moco.set_key(axis, key(1, 3200.0));
    moco.set_key(axis, key(25, 0.0));
    project.set_moco(shot, moco).unwrap();
    let mut d = Driver::new(project, Rig::with_controller(controller));
    d.until("the controller", |d| d.controller().connected());
    let setup = d.rig.controllers_mut().all_mut().next().unwrap();
    // No whole step is exactly 5 cm.
    let scale = "config 1 scale=2275.57 unit=cm small=0.2 large=5 speed=6000 accel=100000";
    let id = setup.setup(vec!["config name=sim".into(), scale.into()]);
    d.until("the settings", |d| {
        let state = d.controller().setup_state(id).unwrap();
        assert!(
            !matches!(state, brick_moco::SetupState::Failed(_)),
            "{state:?}"
        );
        state == brick_moco::SetupState::Done
    });
    d.until("the lane", |d| {
        d.project.axis(axis).unwrap().range() != (-3200.0..=3200.0)
    });
    let end = d.project.axis(axis).unwrap().range();
    assert_eq!(end, -22_756.0..=22_756.0, "10 cm either way");

    let value = |d: &Driver, frame| {
        let moco = d.project.shot(shot).unwrap().moco();
        moco.key(axis, frame).map(|key| key.value)
    };
    let still = |d: &Driver, at: i64| d.at(1) == Some(at) && !d.rig.under_way();
    d.tab.timeline.playhead = 24;
    d.press("Slider · +5 cm");
    assert_eq!(value(&d, 25), Some(11_378.0));
    assert_eq!(value(&d, 1), Some(3200.0));
    d.until("5 cm", |d| still(d, 11_378));
    d.type_position("Slider · 5.00 cm", "12", egui::Key::Enter);
    d.until("12 cm", |d| still(d, 27_307));
    assert_eq!(value(&d, 25), Some(27_307.0), "past the lane");
    assert!(*d.project.axis(axis).unwrap().range().end() > 27_307.0);

    // Held, the key goes along and is saved once the motor is at rest.
    d.pass(Vec::new());
    let back = crate::ui_test::named(&d.ctx, &d.last, "Slider · −0.2 cm");
    let undo = d.tab.history.undo.len();
    let button = |pressed| egui::Event::PointerButton {
        pos: back.rect.center(),
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    d.pass(vec![egui::Event::PointerMoved(back.rect.center())]);
    d.pass(vec![button(true)]);
    d.until("the key to go along", |d| {
        d.tab.hand.is_some_and(|hand| hand.key.value < 27_300.0)
    });
    assert_eq!(value(&d, 25), Some(27_307.0), "not saved yet");
    d.pass(vec![button(false)]);
    d.until("the key saved", |d| d.tab.hand.is_none());
    d.until("rest", |d| !d.rig.under_way());
    assert_eq!(value(&d, 25), d.at(1).map(|at| at as f32));
    assert_eq!(d.tab.history.undo.len(), undo + 1, "one change");

    // Where there is no key, or the rig does not follow, only the motor
    // moves.
    let before = d.project.shot(shot).unwrap().moco().clone();
    d.tab.timeline.playhead = 9;
    let from = d.at(1).unwrap();
    d.press("Slider · −5 cm");
    d.until("5 cm back", |d| still(d, from - 11_378));
    d.tab.timeline.playhead = 24;
    d.remembered.follow = false;
    d.pass(Vec::new());
    d.press("Slider · −0.2 cm");
    d.until("0.2 cm back", |d| still(d, from - 11_378 - 455));
    assert_eq!(*d.project.shot(shot).unwrap().moco(), before);
    assert!(d.rig.errors().is_empty());
}
