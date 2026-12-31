//! Drive real window passes, without a display, audio output or user settings.
use super::*;
use crate::camera::{self, Camera};
use crate::ui_test;
use brick_project::TakeId;
use egui::{Event, Key, Modifiers};

mod audio;
mod device;
mod export;
mod files;
mod keys;
mod lights;
mod moco;
mod tabs;

struct TestApp {
    app: BrickApp,
    frame: eframe::Frame,
    drawn: Vec<ui_test::Drawn>,
    inputs: Vec<(egui::accesskit::Role, egui::Pos2)>,
    /// Text shown that nothing can be done with, as a person reads it.
    labels: Vec<String>,
    /// Whether the last step asked for the keyboard.
    raised: bool,
    /// Whether the window is asked to close in the next step.
    close: bool,
    /// Whether the window has closed.
    closed: bool,
    take: TakeId,
    // Dropped after the project and its workers.
    dir: tempfile::TempDir,
}

impl TestApp {
    fn new() -> Self {
        Self::with_camera(STILL, Box::new(STILL_PORT))
    }

    fn with_camera(id: &str, backend: Box<dyn camera::Backend>) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let mut project = Project::create(
            &dir.path().join("Film"),
            "Film",
            project::FrameRate::default(),
        )
        .unwrap();
        let scene = project.add_scene("Opening").unwrap();
        let shot = project.add_shot(scene, "Wide").unwrap();
        let take = project.add_take(shot).unwrap();
        project.set_active(Some(take)).unwrap();
        project.set_chosen_take(shot, Some(take.take)).unwrap();
        let ctx = egui::Context::default();
        crate::install(&ctx);
        ctx.enable_accesskit();
        let mut settings = Settings::unsaved();
        settings
            .change(|p| {
                p.sounds.enabled = false;
                p.keep_awake = false;
                p.scrub_audio = false;
            })
            .unwrap();
        let cameras = Cameras::with_backends(&ctx, Some(id.into()), vec![backend]);
        let mut app = BrickApp::with(&ctx, settings, cameras);
        app.set_project(project);
        let mut this = Self {
            app,
            frame: eframe::Frame::_new_kittest(),
            drawn: vec![],
            inputs: vec![],
            labels: vec![],
            raised: false,
            close: false,
            closed: false,
            take,
            dir,
        };
        this.tab(Tab::Animation);
        this.until("live view", |a| a.cameras.live_frame().is_some());
        this
    }

    fn project(&self) -> &Project {
        self.app.project.as_ref().unwrap()
    }

    fn edit(&mut self) -> &mut Project {
        self.app.project.as_mut().unwrap()
    }

    fn frames(&self) -> &[u32] {
        self.project().take(self.take).unwrap().frames()
    }

    fn original(&self, n: u32) -> Vec<u8> {
        fs::read(self.project().full_path(self.take, n).unwrap()).unwrap()
    }

    fn step(&mut self, events: Vec<Event>) {
        self.step_with(true, events);
    }

    /// A step, in which the program has the keyboard if `focused`.
    fn step_with(&mut self, focused: bool, events: Vec<Event>) {
        let ctx = self.app.ctx.clone();
        let close = std::mem::take(&mut self.close);
        let viewport = egui::ViewportInfo {
            native_pixels_per_point: Some(1.0),
            focused: Some(focused),
            events: close
                .then_some(egui::ViewportEvent::Close)
                .into_iter()
                .collect(),
            ..Default::default()
        };
        let mut input = egui::RawInput {
            viewports: std::iter::once((egui::ViewportId::ROOT, viewport)).collect(),
            focused,
            ..crate::ui_test::input(egui::vec2(1600.0, 1300.0), events)
        };
        eframe::App::raw_input_hook(&mut self.app, &ctx, &mut input);
        let mut output = ctx.run_ui(input, |ui| {
            eframe::App::logic(&mut self.app, ui.ctx(), &mut self.frame);
            eframe::App::ui(&mut self.app, ui, &mut self.frame);
        });
        self.drawn = ui_test::drawn(&ctx, &output);
        output.textures_delta.clear();
        let commands = &output.viewport_output[&egui::ViewportId::ROOT].commands;
        self.raised = commands.contains(&egui::ViewportCommand::Focus);
        // As eframe does: the window closes unless the program cancels it.
        self.closed |= close && !commands.contains(&egui::ViewportCommand::CancelClose);
        self.close = commands.contains(&egui::ViewportCommand::Close);
        self.inputs.clear();
        self.labels.clear();
        use egui::accesskit::Role;
        for (_, node) in &output.platform_output.accesskit_update.unwrap().nodes {
            if node.role() == Role::Label
                && let Some(text) = node.value().or(node.label())
            {
                self.labels.push(text.to_owned());
            }
            if matches!(
                node.role(),
                Role::TextInput | Role::MultilineTextInput | Role::SpinButton
            ) && let Some(rect) = node.bounds()
            {
                self.inputs.push((
                    node.role(),
                    egui::pos2(
                        (rect.x0 + rect.x1) as f32 * 0.5,
                        (rect.y0 + rect.y1) as f32 * 0.5,
                    ) / ctx.pixels_per_point(),
                ));
            }
        }
    }

    /// A step while the window is not drawn, which `reported` says whether
    /// the system tells the program. Returns whether it asks to be drawn.
    fn step_unseen(&mut self, reported: bool) -> bool {
        let ctx = self.app.ctx.clone();
        let viewport = egui::ViewportInfo {
            occluded: reported.then_some(true),
            ..Default::default()
        };
        let input = egui::RawInput {
            viewports: std::iter::once((egui::ViewportId::ROOT, viewport)).collect(),
            focused: false,
            ..Default::default()
        };
        let output = ctx.run_logic(&input, |ctx| {
            eframe::App::logic(&mut self.app, ctx, &mut self.frame);
        });
        output
            .viewport_commands
            .values()
            .flatten()
            .any(|c| *c == egui::ViewportCommand::RequestPaintWhileHidden)
    }

    /// Runs without the window drawn or the system saying so, as on Wayland,
    /// until `done`.
    fn until_unseen(&mut self, what: &str, done: impl Fn(&BrickApp) -> bool) {
        let start = Instant::now();
        while !done(&self.app) {
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "waiting for {what}, errors: {:?}",
                self.app.errors
            );
            self.step_unseen(false);
            thread::sleep(Duration::from_millis(2));
        }
    }

    fn until(&mut self, what: &str, done: impl Fn(&BrickApp) -> bool) {
        let start = Instant::now();
        while !done(&self.app) {
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "waiting for {what}, errors: {:?}",
                self.app.errors
            );
            self.step(vec![]);
            thread::sleep(Duration::from_millis(2));
        }
    }

    fn ok(&self) {
        assert!(self.app.errors.is_empty(), "{:?}", self.app.errors);
    }

    fn file(&mut self, action: FileAction) {
        self.app.file_action(&self.app.ctx.clone(), action);
    }

    fn tab(&mut self, tab: Tab) {
        self.file(FileAction::Tab(tab));
        assert_eq!(self.app.tab, tab);
        self.step(vec![]);
        self.step(vec![]);
    }

    fn key(&mut self, key: Key, modifiers: Modifiers, pressed: bool) {
        self.step(vec![Event::Key {
            key,
            physical_key: Some(key),
            pressed,
            repeat: false,
            modifiers,
        }]);
    }

    fn press(&mut self, key: Key) {
        self.shortcut(key, Modifiers::NONE);
    }

    fn shortcut(&mut self, key: Key, modifiers: Modifiers) {
        for pressed in [true, false] {
            self.key(key, modifiers, pressed);
        }
    }

    fn button(&self, name: &str) -> &ui_test::Drawn {
        // The Export tab and its start button share their label.
        self.drawn
            .iter()
            .filter(|w| w.name == name)
            .max_by(|a, b| a.rect.top().total_cmp(&b.rect.top()))
            .unwrap_or_else(|| {
                panic!(
                    "missing {name:?} among {:?}",
                    self.drawn.iter().map(|w| &w.name).collect::<Vec<_>>()
                )
            })
    }

    fn row(&mut self, label: &str) {
        let row = self
            .drawn
            .iter()
            .find(|w| w.name.trim_start().starts_with(label))
            .unwrap_or_else(|| panic!("missing {label:?}"));
        self.click_at(row.rect.center());
    }

    fn visible(&self, name: &str) -> bool {
        self.drawn.iter().any(|w| w.name == name)
    }

    /// Whether `text` is among what the window says.
    fn says(&self, text: &str) -> bool {
        self.labels.iter().any(|label| label.contains(text))
    }

    fn click(&mut self, name: &str) {
        self.step(vec![]);
        let widget = self.button(name);
        self.click_at(widget.rect.center());
    }

    fn type_in(&mut self, role: egui::accesskit::Role, text: String) {
        let fields: Vec<_> = self.inputs.iter().filter(|(r, _)| *r == role).collect();
        assert_eq!(fields.len(), 1, "expected one {role:?}: {:?}", self.inputs);
        self.click_at(fields[0].1);
        assert!(self.app.ctx.text_edit_focused());
        self.shortcut(Key::A, Modifiers::COMMAND);
        self.step(vec![Event::Text(text)]);
    }

    fn click_at(&mut self, point: egui::Pos2) {
        for events in ui_test::click(point) {
            self.step(events);
        }
        self.step(vec![Event::PointerGone]);
    }

    /// Drags the header of a lane with `hint` from place `from` among them
    /// to place `to`, or cancels it with Escape before letting go.
    fn drag_header(&mut self, hint: &str, (from, to): (usize, usize), cancel: bool) {
        self.step(vec![]);
        let mut rows: Vec<_> = (self.drawn.iter())
            .filter(|w| w.name.ends_with(hint))
            .map(|w| w.rect)
            .collect();
        rows.sort_by(|a, b| a.top().total_cmp(&b.top()));
        // By its name, clear of the buttons under it.
        let at = |row: egui::Rect| row.left_top() + egui::vec2(20.0, 8.0);
        self.drag((at(rows[from]), at(rows[to])), cancel);
    }

    /// Where the MOCO tab drew the key on `frame` of the `lane`th lane.
    fn moco_key(&mut self, frame: u32, lane: usize) -> egui::Pos2 {
        self.step(vec![]);
        self.app.moco.key_at(frame, lane)
    }

    /// Drags from one point to another, or cancels it with Escape before
    /// letting go.
    fn drag(&mut self, (from, to): (egui::Pos2, egui::Pos2), cancel: bool) {
        self.step(vec![Event::PointerMoved(from)]);
        self.step(vec![ui_test::button(from, true)]);
        for part in [0.5, 1.0] {
            self.step(vec![Event::PointerMoved(from.lerp(to, part))]);
        }
        self.step(vec![]);
        if cancel {
            self.press(Key::Escape);
        }
        self.step(vec![ui_test::button(to, false)]);
        self.step(vec![Event::PointerGone]);
    }

    fn capture(&mut self) {
        let take = self.project().active().unwrap();
        let count = self.project().take(take).unwrap().frames().len();
        self.press(Key::Enter);
        self.until("frame saved", |a| {
            a.project
                .as_ref()
                .unwrap()
                .take(take)
                .unwrap()
                .frames()
                .len()
                > count
        });
        self.ok();
        assert_eq!(self.project().take(take).unwrap().frames().len(), count + 1);
    }

    fn reopen(&mut self) {
        let path = self.project().root().to_owned();
        self.file(FileAction::Close);
        assert!(self.app.project.is_none());
        self.file(FileAction::OpenRecent(path));
        self.ok();
        assert!(self.app.project.is_some());
    }
}

/// Types `text` in the `index`th notes field of the notes panel, from the
/// top: the scene's, the shot's, then the take's (DT16).
fn type_in_notes(t: &mut TestApp, index: usize, text: &str) {
    // The panel slides in by the clock.
    for _ in 0..30 {
        t.step(vec![]);
    }
    let mut fields: Vec<_> = t
        .inputs
        .iter()
        .filter(|(role, _)| *role == egui::accesskit::Role::MultilineTextInput)
        .map(|(_, at)| *at)
        .collect();
    assert_eq!(
        fields.len(),
        3,
        "expected three notes fields: {:?}",
        t.inputs
    );
    fields.sort_by(|a, b| a.y.total_cmp(&b.y));
    t.click_at(fields[index]);
    assert!(t.app.ctx.text_edit_focused());
    t.shortcut(Key::A, Modifiers::COMMAND);
    t.step(vec![Event::Text(text.into())]);
}

/// The numbers of the active take's frames, as they are now.
fn taken(app: &BrickApp) -> Vec<u32> {
    let project = app.project.as_ref().unwrap();
    let take = project.active().unwrap();
    project.take(take).unwrap().frames().to_vec()
}

#[test]
fn switching_takes_keeps_captures_separate() {
    let mut t = TestApp::new();
    t.capture();
    let shot = t.take.shot_id();
    let second = t.edit().add_take(shot).unwrap();
    t.edit().set_active(Some(second)).unwrap();
    t.step(vec![]);
    t.capture();
    t.capture();
    t.reopen();
    assert_eq!(t.frames(), [1]);
    assert_eq!(t.project().take(second).unwrap().frames(), [1, 2]);
}

#[test]
fn undo_and_redo_survive_a_round_trip_to_disk() {
    let mut t = TestApp::new();
    t.capture();
    t.capture();
    let original = t.original(2);
    t.shortcut(Key::Z, Modifiers::COMMAND);
    assert_eq!(t.frames(), [1]);
    t.shortcut(Key::Z, Modifiers::COMMAND | Modifiers::SHIFT);
    t.reopen();
    assert_eq!(t.frames(), [1, 2]);
    assert_eq!(t.original(2), original);
}

#[test]
fn a_new_project_does_not_inherit_undo_history() {
    let mut t = TestApp::new();
    t.capture();
    let other = t.dir.path().join("Other");
    let mut project = Project::create(&other, "Other", project::FrameRate::default()).unwrap();
    let scene = project.add_scene("Opening").unwrap();
    let shot = project.add_shot(scene, "Wide").unwrap();
    let take = project.add_take(shot).unwrap();
    project.set_active(Some(take)).unwrap();
    project
        .add_frame_now(take, 0, &Still.capture().unwrap(), None)
        .unwrap();
    drop(project);
    t.file(FileAction::OpenRecent(other.clone()));
    assert_eq!(t.project().root(), other);
    t.tab(Tab::Animation);
    t.shortcut(Key::Z, Modifiers::COMMAND);
    t.ok();
    assert_eq!(t.project().take(take).unwrap().frames(), [1]);
}

/// U15: the viewer fills the monitor picked on every tab, with live view
/// running on those that show none themselves, until it is turned off.
#[test]
fn the_viewer_fills_a_monitor_on_every_tab() {
    let mut t = TestApp::new();
    let title = t!("viewer-window-title");
    t.capture();
    t.app.full_screen_viewer = FullScreenViewer::with_monitors(&["Desk", "Set"]);
    t.step(vec![]);
    assert!(!t.visible(&title));

    t.file(FileAction::FullScreenViewer(Some("Set".into())));
    for tab in Tab::ALL {
        t.tab(tab);
        assert!(t.visible(&title), "{tab:?}");
        assert!(t.app.cameras.live_frame().is_some(), "{tab:?}");
    }
    // It stays through playback and a captured frame on the Animation tab.
    t.tab(Tab::Animation);
    t.press(Key::Space);
    t.until("playback", |a| a.animation.cue().is_some());
    assert!(t.visible(&title));
    t.press(Key::Space);
    t.press(Key::ArrowLeft);
    assert!(t.visible(&title));
    // A monitor that is unplugged closes it, and turning it off does too.
    t.file(FileAction::FullScreenViewer(Some("Gone".into())));
    t.step(vec![]);
    assert!(!t.visible(&title));
    t.file(FileAction::FullScreenViewer(Some("Set".into())));
    t.step(vec![]);
    assert!(t.visible(&title));
    t.file(FileAction::FullScreenViewer(None));
    t.step(vec![]);
    assert!(!t.visible(&title));
    t.ok();
}
