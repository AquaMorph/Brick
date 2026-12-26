use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock, mpsc};
use std::thread;
use std::time::Instant;

use eframe::egui::{Pos2, Rect};

use super::*;
use crate::camera::{Capture, Original};
use brick_project::FrameRate;

#[test]
fn a_take_picked_from_the_list_is_chosen() {
    let dir = tempfile::tempdir().unwrap();
    let mut project =
        Project::create(&dir.path().join("Film"), "Film", FrameRate::default()).unwrap();
    let scene = project.add_scene("Scene").unwrap();
    let id = project.add_shot(scene, "Shot").unwrap();
    project.add_take(id).unwrap();
    project.add_take(id).unwrap();
    project.set_chosen_take(id, Some(1)).unwrap();
    let shot = project.shot(id).unwrap();

    let ctx = egui::Context::default();
    let mut time = 0.0;
    let mut picked = Vec::new();
    // Runs one UI frame of the picker, keeping what it reports.
    let mut frame = |events: Vec<egui::Event>| {
        time += 0.05;
        let input = egui::RawInput {
            time: Some(time),
            ..crate::ui_test::input(Vec2::new(400.0, 300.0), events)
        };
        crate::ui_test::run(&ctx, input, |ui| {
            picked.extend(take_picker(ui, id, shot, 200.0));
        });
    };
    frame(Vec::new());
    // What can be clicked, from the top down: the picker, then the rows
    // of its list while it is open.
    let clickable = || {
        let mut rects: Vec<Rect> = ctx.viewport(|v| {
            v.prev_pass
                .widgets
                .layers()
                .flat_map(|(_, w)| w.iter())
                .filter(|w| w.sense.senses_click())
                .map(|w| w.rect)
                .collect()
        });
        rects.sort_by(|a, b| a.top().total_cmp(&b.top()));
        rects
    };
    let mut click = |at: Pos2| {
        let button = |pressed| crate::ui_test::button(at, pressed);
        frame(vec![egui::Event::PointerMoved(at)]);
        frame(vec![button(true)]);
        frame(vec![button(false)]);
        frame(Vec::new());
    };
    // Opens the list and picks its row `row`: no chosen take, then the
    // takes in order.
    let mut pick = |row: usize| {
        click(clickable()[0].center());
        // The list's rows, inside the list that can be clicked too.
        let list = clickable().split_off(1);
        let rows: Vec<Rect> = list
            .iter()
            .copied()
            .filter(|r| !list.iter().any(|o| o != r && r.contains_rect(*o)))
            .collect();
        assert_eq!(rows.len(), 3, "the list shows every take: {list:?}");
        click(rows[row].center());
    };

    pick(2);
    // Picking the take already chosen changes nothing.
    pick(1);
    pick(0);
    assert_eq!(picked, [Some(2), None]);
}

fn new_project() -> (tempfile::TempDir, Project) {
    let dir = tempfile::tempdir().unwrap();
    let project = Project::create(&dir.path().join("Film"), "Film", FrameRate::default()).unwrap();
    (dir, project)
}

/// A project with one shot.
fn new_shot() -> (tempfile::TempDir, Project, ShotId) {
    let (dir, mut project) = new_project();
    let scene = project.add_scene("One").unwrap();
    let shot = project.add_shot(scene, "Wide").unwrap();
    (dir, project, shot)
}

/// A capture of one shade.
fn capture(shade: u8) -> Capture {
    let picture = image::RgbImage::from_pixel(64, 48, image::Rgb([shade, 40, 20]));
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new(&mut jpeg)
        .encode_image(&picture)
        .unwrap();
    Capture {
        orientation: Default::default(),
        full: Original {
            extension: "jpg".to_owned(),
            data: jpeg.clone(),
        },
        high_res: jpeg,
    }
}

/// A take with `count` frames, the second of them held once.
fn take_with_frames(project: &mut Project, shot: ShotId, count: u8) -> TakeId {
    let take = project.add_take(shot).unwrap();
    for shade in 0..count {
        project
            .add_frame_now(take, usize::MAX, &capture(shade * 40), None)
            .unwrap();
    }
    let mut frames = project.take(take).unwrap().frames().to_vec();
    if frames.len() > 1 {
        frames.insert(1, frames[1]);
    }
    project.set_frames(take, frames).unwrap();
    take
}

#[test]
fn redraws_reuse_the_plan_until_the_scope_or_sequence_changes() {
    let (_dir, mut project, shot) = new_shot();
    let first = take_with_frames(&mut project, shot, 2);
    let second = take_with_frames(&mut project, shot, 1);
    project.set_chosen_take(shot, Some(first.take)).unwrap();
    let mut tab = ExportTab::default();
    let film = tab.plan(&project);
    assert!(Arc::ptr_eq(&film, &tab.plan(&project)));
    project.set_take_notes(first, "Good").unwrap();
    project.set_shot_notes(shot, "Opening").unwrap();
    tab.options.format = Format::Png;
    assert!(Arc::ptr_eq(&film, &tab.plan(&project)));

    // A new frame order of the same length must still invalidate the plan.
    project.set_frames(first, vec![2, 2, 1]).unwrap();
    let reordered = tab.plan(&project);
    assert_eq!(reordered.frames[0], film.frames[1]);
    assert_eq!(reordered.frames[2], film.frames[0]);
    assert!(Arc::ptr_eq(&reordered, &tab.plan(&project)));
    project.set_chosen_take(shot, Some(second.take)).unwrap();
    assert_eq!(tab.plan(&project).takes, [second]);
    tab.select(Scope::Take(first));
    assert_eq!(tab.plan(&project).takes, [first]);
    project.add_frame_now(first, 0, &capture(60), None).unwrap();
    assert_eq!(tab.plan(&project).frames.len(), 4);
    // A background job holding the previous plan keeps its snapshot.
    assert_eq!(film.frames.len(), 3);
    assert!(film.frames[0].high_res.ends_with("000001.jpg"));
}

#[test]
fn cached_plan_follows_paths_and_hierarchy_edits() {
    let (_dir, mut project) = new_project();
    let mut tab = ExportTab::default();
    let scene = project.add_scene("One").unwrap();
    assert!(tab.plan(&project).parts.is_empty());
    let shot = project.add_shot(scene, "Wide").unwrap();
    assert_eq!(tab.plan(&project).skipped, [shot]);
    let take = take_with_frames(&mut project, shot, 1);
    project.set_chosen_take(shot, Some(take.take)).unwrap();
    assert_eq!(tab.plan(&project).takes, [take]);
    project.rename_scene(scene, "Two").unwrap();
    assert!(tab.plan(&project).frames[0].high_res.is_file());
    project.rename_shot(shot, "Close").unwrap();
    assert!(tab.plan(&project).frames[0].high_res.is_file());
    let other = project.add_scene("Other").unwrap();
    let moved = project.move_shot_to(shot, other, 0).unwrap();
    assert_eq!(tab.plan(&project).takes, [moved.take(take.take)]);
    project.remove_take(moved.take(take.take)).unwrap();
    assert_eq!(tab.plan(&project).skipped, [moved]);
    project.remove_scene(other).unwrap();
    assert!(tab.plan(&project).parts.is_empty());
}

#[test]
fn canceling_a_running_export_releases_the_tab_and_cleans_up() {
    let (dir, mut project, shot) = new_shot();
    let take = take_with_frames(&mut project, shot, 1);
    // One image with holds is one worker group. Pause after the first
    // write, so even the fastest disk cannot race the cancel request.
    project.set_frames(take, vec![1; 4]).unwrap();
    let plan = Arc::new(Plan::new(&project, Scope::Take(take)));
    let dest = dir.path().join("out");
    let (started, first) = mpsc::channel();
    let (resume, wait) = mpsc::channel();
    let wait = Mutex::new(Some(wait));
    let job = Job::start(
        &project,
        plan,
        dest.clone(),
        Options::default(),
        move || {
            if let Some(wait) = wait.lock().unwrap().take() {
                started.send(()).unwrap();
                wait.recv_timeout(Duration::from_secs(10)).unwrap();
            }
        },
    )
    .unwrap();
    let mut tab = ExportTab {
        job: Some(job),
        ..Default::default()
    };
    first.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(dest.join("frame_00001.jpg").exists());
    tab.cancel();
    resume.send(()).unwrap();
    let ctx = egui::Context::default();
    let mut errors = vec![];
    let start = Instant::now();
    while tab.is_running() {
        tab.poll(&ctx, &mut errors);
        assert!(start.elapsed() < Duration::from_secs(10));
        thread::sleep(Duration::from_millis(2));
    }
    assert!(errors.is_empty(), "{errors:?}");
    assert!(matches!(tab.finished, Some(Finished::Canceled)));
    assert!(!dest.exists());
    assert_eq!(project.take(take).unwrap().frames(), [1; 4]);
}

/// EX9: quitting waits for an export to remove what it wrote, so the files
/// left never look like a whole sequence.
#[test]
fn quitting_waits_for_a_running_export_to_clean_up() {
    let (dir, mut project, shot) = new_shot();
    let take = take_with_frames(&mut project, shot, 1);
    project.set_frames(take, vec![1; 4]).unwrap();
    let plan = Arc::new(Plan::new(&project, Scope::Take(take)));
    let dest = dir.path().join("out");
    let (started, first) = mpsc::channel();
    let started = Mutex::new(Some(started));
    let canceled: Arc<OnceLock<Arc<AtomicBool>>> = Arc::default();
    let told = Arc::clone(&canceled);
    // Held after its first frame until it is told to stop.
    let job = Job::start(
        &project,
        plan,
        dest.clone(),
        Options::default(),
        move || {
            if let Some(started) = started.lock().unwrap().take() {
                started.send(()).unwrap();
                let from = Instant::now();
                while !told.get().is_some_and(|c| c.load(Ordering::Relaxed)) {
                    assert!(from.elapsed() < Duration::from_secs(10), "never stopped");
                    thread::sleep(Duration::from_millis(1));
                }
            }
        },
    )
    .unwrap();
    canceled.set(job.stop_flag()).unwrap();
    first.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(dest.join("frame_00001.jpg").exists());
    let mut tab = ExportTab {
        job: Some(job),
        ..Default::default()
    };
    let mut errors = vec![];
    tab.cancel_and_wait(&mut errors);
    assert!(!dest.exists());
    assert!(!tab.is_running());
    assert!(errors.is_empty(), "{errors:?}");
}
