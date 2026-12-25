use super::*;

#[test]
fn close_waits_for_the_camera_and_writer() {
    let mut t = TestApp::new();
    // The capture key captures once it is let go (AT46).
    t.press(Key::Enter);
    assert!(t.app.cameras.is_capturing());
    t.reopen();
    assert_eq!(t.frames(), [1]);
    assert_eq!(t.original(1), gray_jpeg(96, 64));
}

#[test]
fn save_as_includes_a_capture_waiting_for_the_writer() {
    let mut t = TestApp::new();
    let dest = t.dir.path().join("Copy");
    let source = t.project().root().to_owned();
    let shot = t.app.active_shot_key().unwrap();
    t.app
        .save_frame(shot, t.take.take, 0, Still.capture().unwrap(), None, None);
    t.app.start_copy(dest.clone(), "Copy".into());
    t.until("opening copied project", |a| a.copy.is_none());
    t.ok();
    assert_eq!(t.project().root(), dest);
    assert_eq!(t.frames(), [1]);
    let image = t.original(1);
    t.app.open_project(&source);
    t.ok();
    assert_eq!(t.project().root(), source);
    assert_eq!(t.original(1), image);
}

#[test]
fn a_failed_copy_keeps_both_the_open_project_and_the_destination() {
    let mut t = TestApp::new();
    t.capture();
    let source = t.project().root().to_owned();
    let dest = t.dir.path().join("Copy");
    fs::create_dir(&dest).unwrap();
    fs::write(dest.join("mine"), b"keep").unwrap();
    t.app.start_copy(dest.clone(), "Copy".into());
    t.until("copy failure", |a| a.copy.is_none());
    assert_eq!(t.app.errors.len(), 1);
    assert_eq!(t.project().root(), source);
    assert_eq!(t.frames(), [1]);
    assert_eq!(fs::read(dest.join("mine")).unwrap(), b"keep");
}

#[test]
fn close_during_copy_is_ignored_until_the_copy_finishes() {
    let mut t = TestApp::new();
    let dest = t.dir.path().join("Copy");
    let source = t.project().root().to_owned();
    t.app.start_copy(dest.clone(), "Copy".into());
    t.file(FileAction::Close);
    assert_eq!(t.project().root(), source);
    t.until("copy", |a| a.copy.is_none());
    t.ok();
    assert_eq!(t.project().root(), dest);
    t.file(FileAction::Close);
    assert!(t.app.project.is_none());
}

#[test]
fn opening_a_corrupt_project_keeps_the_current_project_editable() {
    let mut t = TestApp::new();
    let source = t.project().root().to_owned();
    let bad = t.dir.path().join("Bad");
    drop(Project::create(&bad, "Bad", project::FrameRate::default()).unwrap());
    fs::write(bad.join("project.conf"), b"[").unwrap();
    fs::write(bad.join("project.conf.bak"), b"[").unwrap();
    assert!(Project::exists(&bad));
    t.file(FileAction::OpenRecent(bad));
    assert_eq!(t.app.errors.len(), 1);
    assert_eq!(t.project().root(), source);
    t.app.errors.clear();
    t.capture();
}

/// Frames captured with a backup folder picked are in a project that opens
/// on its own, with no lock or trash of the first (P22).
#[test]
fn captures_are_backed_up_as_they_are_made() {
    let mut t = TestApp::new();
    let folder = t.dir.path().join("Drive");
    fs::create_dir(&folder).unwrap();
    t.app
        .settings
        .change(|p| p.backup_folder = Some(folder.clone()))
        .unwrap();
    t.capture();
    t.capture();
    let name = t.project().root().file_name().unwrap().to_owned();
    let copy = folder.join(name);
    let last = t.project().frame_path(t.take, 2, project::Preview::High);
    let last = copy.join(last.strip_prefix(t.project().root()).unwrap());
    let conf = last.ancestors().nth(4).unwrap().join("take.conf");
    let listed = |_: &BrickApp| {
        last.is_file() && fs::read_to_string(&conf).is_ok_and(|c| c.contains("frames = [1, 2]"))
    };
    t.until("backup", listed);
    t.ok();
    let take = t.take;
    t.file(FileAction::Close);
    let backup = Project::open(&copy).unwrap();
    assert_eq!(backup.take(take).unwrap().frames(), [1, 2]);
}

#[test]
fn opening_a_repaired_project_says_what_was_done() {
    let mut t = TestApp::new();
    let damaged = t.dir.path().join("Damaged");
    drop(Project::create(&damaged, "Damaged", project::FrameRate::default()).unwrap());
    fs::write(damaged.join("project.conf"), b"").unwrap();
    t.file(FileAction::OpenRecent(damaged.clone()));
    assert_eq!(t.project().root(), damaged);
    assert_eq!(t.app.errors.len(), 1);
    assert!(t.app.errors[0].contains("project.conf.damaged"));
}

#[test]
fn a_write_collision_preserves_the_previous_frame_and_the_conflicting_file() {
    let mut t = TestApp::new();
    t.capture();
    let first = t.original(1);
    let path = t.project().frame_path(t.take, 2, project::Preview::High);
    fs::write(&path, b"mine").unwrap();
    t.press(Key::Enter);
    t.app.finish_capture();
    assert_eq!(t.app.errors.len(), 1);
    assert_eq!(t.frames(), [1]);
    assert_eq!(t.original(1), first);
    assert_eq!(fs::read(path).unwrap(), b"mine");
}

#[test]
fn a_capture_in_flight_follows_its_shot_when_the_active_shot_changes() {
    let mut t = TestApp::new();
    let shot = t.edit().add_shot(0, "Close").unwrap();
    let other = t.edit().add_take(shot).unwrap();
    // The capture key captures once it is let go (AT46).
    t.press(Key::Enter);
    assert!(t.app.cameras.is_capturing());
    t.edit().set_active(Some(other)).unwrap();
    t.app.finish_capture();
    t.reopen();
    assert_eq!(t.project().active(), Some(other));
    assert_eq!(t.frames(), [1]);
    assert!(t.project().take(other).unwrap().frames().is_empty());
}

#[test]
fn explicitly_closed_projects_stay_closed_at_launch() {
    let mut t = TestApp::new();
    t.capture();
    t.file(FileAction::Close);
    t.app.open_last_project();
    assert!(t.app.project.is_none());
    t.ok();
    // Closing the window instead leaves the most recent project eligible.
    t.file(FileAction::OpenRecent(t.dir.path().join("Film")));
    t.app.close_project();
    t.app.open_last_project();
    t.step(vec![]);
    assert!(t.app.project.is_none());
    t.until("recent project", |a| a.startup.is_none());
    t.ok();
    assert_eq!(t.frames(), [1]);
}

#[test]
fn a_closed_project_is_shown_in_the_picker_by_its_last_frame() {
    let mut t = TestApp::new();
    t.capture();
    t.capture();
    let root = t.project().root().to_owned();
    let last = *t.frames().last().unwrap();
    let cover = t.project().frame_path(t.take, last, project::Preview::Low);
    t.file(FileAction::Close);
    t.ok();
    let recent = &t.app.settings.recent()[0];
    assert_eq!(recent.path, root);
    assert!(recent.opened.is_some());
    let summary = recent.summary.as_ref().unwrap();
    assert_eq!(summary.cover.as_deref(), Some(cover.as_path()));
    assert!(cover.is_file());
    assert_eq!(summary.frames, 2);
}

#[test]
fn a_missing_image_does_not_hide_the_rest_of_the_take() {
    let mut t = TestApp::new();
    t.capture();
    t.capture();
    let missing = t.project().frame_path(t.take, 1, project::Preview::High);
    t.file(FileAction::Close);
    fs::remove_file(missing).unwrap();
    t.file(FileAction::OpenRecent(t.dir.path().join("Film")));
    t.ok();
    assert_eq!(t.frames(), [1, 2]);
    assert_eq!(t.original(2), gray_jpeg(96, 64));
}

#[test]
fn a_writer_failure_aborts_save_as() {
    let mut t = TestApp::new();
    let dest = t.dir.path().join("Copy");
    t.capture();
    let path = t.project().frame_path(t.take, 2, project::Preview::High);
    fs::write(&path, b"mine").unwrap();
    let shot = t.app.active_shot_key().unwrap();
    t.app
        .save_frame(shot, t.take.take, 1, Still.capture().unwrap(), None, None);
    t.app.start_copy(dest.clone(), "Copy".into());
    t.until("copy aborted", |a| a.copy.is_none());
    assert!(!dest.exists());
    assert!(!t.app.errors.is_empty());
    assert_eq!(t.frames(), [1]);
}

#[test]
fn startup_only_creates_missing_projects_for_explicit_arguments() {
    let mut t = TestApp::new();
    t.app.close_project();
    let missing = t.dir.path().join("Missing");
    t.app.startup = Some(Startup::Queued(LaunchProject::Recent(missing.clone())));
    t.until("missing project", |a| a.startup.is_none());
    assert!(t.app.project.is_none() && !t.app.errors.is_empty() && !missing.exists());
    t.app.errors.clear();
    t.app.startup = Some(Startup::Queued(LaunchProject::Argument(missing.clone())));
    t.until("create project", |a| a.startup.is_none());
    t.ok();
    assert_eq!(t.project().root(), missing);
}

#[test]
fn save_as_includes_pending_audio_or_reports_the_failed_import() {
    for success in [true, false] {
        let mut t = TestApp::new();
        let source = t.project().root().to_owned();
        let dest = t.dir.path().join("Copy");
        let sound = t.dir.path().join("Line.wav");
        let data = brick_audio::wav(48_000, 1, &[42; 400]);
        if success {
            fs::write(&sound, &data).unwrap();
        }
        let key = t.app.active_shot_key().unwrap();
        t.app
            .media
            .import_audio(t.app.project.as_ref().unwrap(), key, vec![sound], 1);
        t.app.start_copy(dest.clone(), "Copy".into());
        t.until("copy and import", |app| app.copy.is_none());
        if success {
            t.ok();
            assert_eq!(t.project().root(), dest);
            let shot = t.take.shot_id();
            let file = &t.project().shot(shot).unwrap().audio().clips[0].file;
            assert_eq!(fs::read(t.project().audio_path(shot, file)).unwrap(), data);
        } else {
            assert!(!t.app.errors.is_empty());
            assert_eq!(t.project().root(), source);
            assert!(!dest.exists());
        }
    }
}

#[test]
fn a_camera_warning_does_not_cancel_save_as() {
    let mut t = TestApp::new();
    let dest = t.dir.path().join("Copy");
    t.app.start_copy(dest.clone(), "Copy".into());
    let failed = t.app.camera_events(vec![CameraEvent::StabilizerOn]);
    t.app.poll_copy(&t.app.ctx.clone(), failed);
    t.until("copy with warning", |app| app.copy.is_none());
    assert_eq!(t.project().root(), dest);
}

/// F20: a dialog about one project never stays to change the next.
#[test]
fn dialogs_about_a_project_close_with_it() {
    let mut t = TestApp::new();
    let first = t.project().root().to_owned();
    let other = t.dir.path().join("Other");
    drop(Project::create(&other, "Other", project::FrameRate::default()).unwrap());
    for (action, next) in [
        (FileAction::ProjectSettings, &other),
        (FileAction::SaveAs, &first),
    ] {
        t.file(action);
        assert!(t.app.dialog.is_some() || t.app.project_settings.is_some());
        t.file(FileAction::OpenRecent(next.clone()));
        assert_eq!(t.project().root(), next);
        assert!(t.app.dialog.is_none() && t.app.project_settings.is_none());
        t.ok();
    }
}

/// F9: a capture still waiting for the rig cannot be taken once the project
/// closes, and the user is told rather than left to miss a frame.
#[test]
fn closing_says_a_waiting_capture_was_not_taken() {
    let mut t = TestApp::new();
    let shot = t.app.active_shot_key().unwrap();
    t.app.held_capture = Some(capture::HeldCapture {
        shot,
        take: t.take.take,
        at: 0,
        replace: None,
        since: Instant::now(),
    });
    t.file(FileAction::Close);
    assert!(t.app.project.is_none());
    assert_eq!(t.app.errors, [t!("error-capture-unfinished")]);
}

/// F9: quitting writes what closing the project does: a frame the camera is
/// taking, and notes being written.
#[test]
fn quitting_saves_a_running_capture_and_open_notes() {
    let (mut t, port) = device::connected();
    let root = t.project().root().to_owned();
    let camera = port.hold();
    t.press(Key::Enter);
    assert!(t.app.cameras.is_capturing());
    t.tab(Tab::Direct);
    t.row("1.1   Wide");
    t.type_in(
        egui::accesskit::Role::MultilineTextInput,
        "Hold for four frames".into(),
    );
    camera.send(Ok(gray_jpeg(48, 32))).unwrap();
    assert!(!port.is_closed());
    eframe::App::on_exit(&mut t.app);
    // The camera was let go in time to put back what was changed (C20).
    assert!(port.is_closed());
    t.ok();
    t.app.project = None;
    let project = Project::open(&root).unwrap();
    assert_eq!(project.take(t.take).unwrap().frames(), [1]);
    assert_eq!(
        project.shot(t.take.shot_id()).unwrap().notes(),
        "Hold for four frames"
    );
}

/// F20, R3: emptying the trash asks first, then leaves nothing on disk and
/// nothing for undo to look for.
#[test]
fn emptying_the_trash_asks_first_and_forgets_undo() {
    let mut t = TestApp::new();
    t.capture();
    t.capture();
    t.press(Key::ArrowLeft);
    t.press(Key::Delete);
    assert_eq!(t.frames(), [1]);
    let trash = t.project().root().join(".trash");
    let images = || fs::read_dir(&trash).map_or(0, Iterator::count);
    assert_eq!(images(), 1);
    t.file(FileAction::ProjectSettings);
    let empty = t!("project-settings-empty-trash");
    t.until("the trash's size", |_| true);
    let open = |t: &mut TestApp| {
        for _ in 0..200 {
            t.step(vec![]);
            if t.drawn.iter().any(|d| d.name == empty && !d.disabled) {
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }
        t.click(&empty);
        t.step(vec![]);
        assert!(t.visible(&t!("project-settings-delete")));
        assert_eq!(images(), 1, "deleted without asking");
    };
    open(&mut t);
    t.press(Key::Enter);
    assert_eq!(images(), 1, "Enter deleted it");
    // The dialog's own Cancel is lower than the question's.
    let cancel = t!("cancel");
    let at = (t.drawn.iter())
        .filter(|d| d.name == cancel)
        .map(|d| d.rect.center())
        .min_by(|a, b| a.y.total_cmp(&b.y))
        .unwrap();
    t.click_at(at);
    t.step(vec![]);
    assert!(!t.visible(&t!("project-settings-delete")));
    open(&mut t);
    t.click(&t!("project-settings-delete"));
    t.app.project_settings = None;
    t.until("the trash gone", |_| images() == 0);
    t.tab(Tab::Animation);
    t.shortcut(Key::Z, Modifiers::COMMAND);
    assert_eq!(t.frames(), [1]);
    t.ok();
}

/// F3, F9: a new project takes the open one's place once that has its
/// capture, and one that cannot be made leaves the open one open.
#[test]
fn a_new_project_takes_the_open_ones_place() {
    let (mut t, port) = device::connected();
    let old = t.project().root().to_owned();
    let folder = t.dir.path().to_owned();
    t.app
        .settings
        .change(|p| p.project_location = Some(folder))
        .unwrap();
    let make = |t: &mut TestApp, name: &str| {
        t.file(FileAction::New);
        // The name has the focus.
        t.step(vec![]);
        t.step(vec![Event::Text(name.into())]);
        t.press(Key::Enter);
    };
    make(&mut t, "Film");
    assert!(t.app.dialog.is_some());
    assert_eq!(t.project().root(), old);
    t.app.dialog = None;
    t.step(vec![]);
    let camera = port.hold();
    t.press(Key::Enter);
    assert!(t.app.cameras.is_capturing());
    camera.send(Ok(gray_jpeg(80, 60))).unwrap();
    make(&mut t, "Next");
    t.ok();
    assert_eq!(t.project().root(), t.dir.path().join("Next"));
    let before = Project::open(&old).unwrap();
    assert_eq!(before.take(t.take).unwrap().frames(), [1]);
}

/// F7: quitting while Save Project As copies leaves no part of the copy.
#[test]
fn quitting_stops_a_copy_and_removes_it() {
    let mut t = TestApp::new();
    let raw = t.project().root().join("large.raw");
    for n in 0..200 {
        fs::write(raw.with_extension(format!("raw{n}")), [0; 4096]).unwrap();
    }
    let ctx = t.app.ctx.clone();
    t.app.start_copy(t.dir.path().join("Copy"), "Copy".into());
    while matches!(
        t.app.copy.as_ref().unwrap().state,
        CopyState::Preparing { .. }
    ) {
        t.app.poll_copy(&ctx, false);
    }
    eframe::App::on_exit(&mut t.app);
    assert!(t.app.copy.is_none());
    assert!(!t.dir.path().join(".Copy.partial0").exists());
}
