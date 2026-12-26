use super::*;

impl TestApp {
    /// Exports one sequence to the folder returned.
    fn destination(&mut self) -> PathBuf {
        self.tab(Tab::Export);
        self.click(&t!("export-layout-sequence"));
        self.shots_destination()
    }

    /// Exports by shot, as the tab does until told otherwise.
    fn shots_destination(&mut self) -> PathBuf {
        self.tab(Tab::Export);
        let path = self.dir.path().join("Frames");
        self.type_in(egui::accesskit::Role::TextInput, path.display().to_string());
        path
    }

    /// Draws until the export can be started, its size known (EX13).
    fn can_export(&mut self) {
        let start = Instant::now();
        self.step(vec![]);
        while self.button(&t!("export-start")).disabled {
            assert!(start.elapsed() < Duration::from_secs(10), "never ready");
            thread::sleep(Duration::from_millis(5));
            self.step(vec![]);
        }
    }

    fn export(&mut self) {
        self.can_export();
        self.click(&t!("export-start"));
        self.until("export", |a| !a.export.is_running());
        self.ok();
    }
}

#[test]
#[cfg(debug_assertions)]
fn a_film_can_be_captured_reopened_and_exported() {
    let mut t = TestApp::with_camera("simulated-moon-base", camera::simulated_backend());
    for _ in 0..10 {
        t.capture();
    }
    let originals: Vec<_> = t.frames().iter().map(|&n| t.original(n)).collect();
    assert_eq!(originals.len(), 10);
    assert!(
        originals[0] != originals[1],
        "the simulator should give distinct frames"
    );
    t.reopen();
    assert_eq!(t.frames().len(), 10);
    let dest = t.destination();
    t.export();
    for (i, original) in originals.iter().enumerate() {
        let name = format!("frame_{:05}.jpg", i + 1);
        let exported = fs::read(dest.join(&name)).unwrap();
        assert!(exported == *original, "wrong contents of {name}");
    }
    assert!(dest.join("sequence.txt").is_file());
    assert_eq!(fs::read_dir(dest).unwrap().count(), 11);
}

#[test]
fn a_reordered_take_exports_its_holds_in_playback_order() {
    let mut t = TestApp::new();
    let take = t.take;
    for width in [64, 80, 96] {
        t.edit()
            .add_frame_now(
                take,
                usize::MAX,
                &Capture::from_jpeg(gray_jpeg(width, 48)).unwrap(),
                None,
            )
            .unwrap();
    }
    t.edit().set_frames(take, vec![3, 1, 1, 2]).unwrap();
    t.reopen();
    let dest = t.destination();
    t.export();
    for (i, width) in [96, 64, 64, 80].into_iter().enumerate() {
        assert_eq!(
            image::image_dimensions(dest.join(format!("frame_{:05}.jpg", i + 1))).unwrap(),
            (width, 48)
        );
    }
}

#[test]
fn an_empty_film_cannot_be_exported() {
    let mut t = TestApp::new();
    let dest = t.destination();
    assert!(t.button(&t!("export-start")).disabled);
    t.click(&t!("export-start"));
    assert!(!t.app.export.is_running() && !dest.exists());
    t.ok();
}

#[test]
fn selecting_one_scene_excludes_other_scenes() {
    let mut t = TestApp::new();
    t.capture();
    let scene = t.edit().add_scene("Ending").unwrap();
    let shot = t.edit().add_shot(scene, "Close").unwrap();
    let other = t.edit().add_take(shot).unwrap();
    t.edit()
        .add_frame_now(
            other,
            0,
            &Capture::from_jpeg(gray_jpeg(120, 80)).unwrap(),
            None,
        )
        .unwrap();
    t.edit().set_chosen_take(shot, Some(other.take)).unwrap();
    let dest = t.destination();
    t.row("2   Ending");
    t.export();
    assert_eq!(
        image::image_dimensions(dest.join("frame_00001.jpg")).unwrap(),
        (120, 80)
    );
    assert!(!dest.join("frame_00002.jpg").exists());
}

#[test]
fn png_export_does_not_modify_the_original() {
    let mut t = TestApp::new();
    t.capture();
    let before = t.original(1);
    let dest = t.destination();
    t.click(&t!("export-format-png"));
    t.export();
    assert_eq!(
        image::image_dimensions(dest.join("frame_00001.png")).unwrap(),
        (96, 64)
    );
    assert_eq!(t.original(1), before);
    assert_eq!(t.frames(), [1]);
}

#[test]
fn export_can_be_retried_after_replacing_a_missing_original() {
    let mut t = TestApp::new();
    t.capture();
    let path = t.project().full_path(t.take, 1).unwrap();
    let bytes = t.original(1);
    remove_image(&t);
    let dest = t.destination();
    t.click(&t!("export-start"));
    t.until("failed export", |a| !a.export.is_running());
    assert!(!t.app.errors.is_empty());
    assert!(!dest.join("frame_00001.jpg").exists());
    assert_eq!(t.frames(), [1]);
    fs::write(path, &bytes).unwrap();
    t.app.errors.clear();
    t.export();
    assert_eq!(fs::read(dest.join("frame_00001.jpg")).unwrap(), bytes);
}

#[test]
fn completed_exports_release_the_project_on_another_tab() {
    let mut t = TestApp::new();
    t.capture();
    let dest = t.destination();
    start_and_leave(&mut t);
    t.until("off-tab completion", |a| !a.busy());
    assert_eq!(t.app.tab, Tab::Direct);
    assert!(dest.join("sequence.txt").exists());
    t.file(FileAction::Close);
    assert!(t.app.project.is_none());
    t.ok();
}

/// Removes the first frame's original and the preview that would be exported
/// instead, so exporting it fails.
fn remove_image(t: &TestApp) {
    let preview = t.project().frame_path(t.take, 1, project::Preview::High);
    fs::remove_file(t.project().full_path(t.take, 1).unwrap()).unwrap();
    fs::remove_file(preview).unwrap();
}

fn start_and_leave(t: &mut TestApp) {
    // Leave as soon as the button is released, before the next poll.
    let point = t.button(&t!("export-start")).rect.center();
    for events in ui_test::click(point) {
        t.step(events);
    }
    assert!(t.app.export.is_running());
    t.file(FileAction::Tab(Tab::Direct));
    assert_eq!(t.app.tab, Tab::Direct);
}

#[test]
fn a_failed_export_reports_the_error_on_another_tab() {
    let mut t = TestApp::new();
    t.capture();
    remove_image(&t);
    let dest = t.destination();
    start_and_leave(&mut t);
    t.until("failed export", |a| !a.busy());
    assert!(!t.app.errors.is_empty());
    assert!(!dest.join("frame_00001.jpg").exists());
}

#[test]
fn a_canceled_export_cleans_up_on_another_tab() {
    let mut t = TestApp::new();
    t.capture();
    let take = t.take;
    t.edit().set_frames(take, vec![1; 2000]).unwrap();
    let dest = t.destination();
    start_and_leave(&mut t);
    // Nothing it is reading can be changed meanwhile.
    t.step(vec![]);
    assert!(t.button(&t!("direct-add-scene")).disabled);
    t.app.export.cancel();
    t.until("canceled export", |a| !a.busy());
    t.step(vec![]);
    assert!(!t.button(&t!("direct-add-scene")).disabled);
    assert!(!dest.exists() || fs::read_dir(dest).unwrap().next().is_none());
    t.ok();
}

/// EX4: a frame whose original is gone is exported from its preview only
/// after the tab says so.
#[test]
fn frames_without_an_original_are_warned_about() {
    let mut t = TestApp::new();
    for _ in 0..3 {
        t.capture();
    }
    let warned = |t: &TestApp| t.says(&t!("export-warning-previews", count = 1));
    t.tab(Tab::Export);
    assert!(!warned(&t));
    let take = t.take;
    // Held, it is still one frame.
    t.edit().set_frames(take, vec![1, 2, 2, 3]).unwrap();
    fs::remove_file(t.project().full_path(take, 2).unwrap()).unwrap();
    // Also one that went missing while the project was open.
    t.tab(Tab::Direct);
    let dest = t.destination();
    assert!(warned(&t));
    t.export();
    assert_eq!(fs::read_dir(dest).unwrap().count(), 5);
}

/// EX4: an original that goes missing while the Export tab shows is told of
/// before the export starts, not once it is written.
#[test]
fn an_original_gone_meanwhile_is_warned_about_first() {
    let mut t = TestApp::new();
    t.capture();
    let dest = t.destination();
    fs::remove_file(t.project().full_path(t.take, 1).unwrap()).unwrap();
    t.click("Export");
    assert!(!t.app.busy());
    assert_eq!(t.app.errors, [t!("export-warning-previews", count = 1)]);
    t.app.errors.clear();
    t.export();
    assert_eq!(fs::read_dir(dest).unwrap().count(), 2);
}

/// EX15: until told otherwise, shots are exported to folders of their own
/// with a timeline.
#[test]
fn a_film_is_exported_by_shot_with_a_timeline() {
    let mut t = TestApp::new();
    t.capture();
    let dest = t.shots_destination();
    t.export();
    let name = format!("{}.otio", t.project().name());
    let timeline = fs::read_to_string(dest.join(name)).unwrap();
    assert!(timeline.contains("0001_0001_"));
    let folder = dest.join(t.project().shot_relative(t.take.shot_id()));
    assert_eq!(
        fs::read(folder.join("0001_0001_00001.jpg")).unwrap(),
        t.original(1)
    );
}
