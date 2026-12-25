use std::fs;

use super::*;

fn control(setting: Setting, choices: &[&str]) -> Control {
    Control {
        setting,
        choices: choices.iter().map(|c| (*c).to_owned()).collect(),
        default: None,
    }
}

fn settings(values: &[(Setting, &str)]) -> CameraSettings {
    let mut settings = CameraSettings::default();
    for (setting, value) in values {
        settings.set(*setting, Some((*value).to_owned()));
    }
    settings
}

#[test]
fn shots_leave_the_activity_led_alone() {
    let controls = [control(
        Setting::ActivityLed,
        &["Off", "On", "Blink", "Auto"],
    )];
    let current = settings(&[(Setting::ActivityLed, "Auto")]);
    let defaults = settings(&[(Setting::ActivityLed, "Off")]);
    let (changes, complete) =
        shot_camera(&CameraSettings::default(), &current, &defaults, &controls);
    assert!(changes.is_empty());
    assert_eq!(complete.activity_led, None);
}

#[test]
fn a_new_shot_takes_the_default_frames_averaged() {
    let controls = [
        control(Setting::Gain, &["0", "10"]),
        control(Setting::FrameAveraging, &["1", "2", "4", "8", "16"]),
    ];
    let current = settings(&[(Setting::Gain, "10"), (Setting::FrameAveraging, "1")]);
    let defaults = settings(&[(Setting::FrameAveraging, "4")]);

    // Nothing saved: the camera's gain and the default averaging.
    let (changes, complete) =
        shot_camera(&CameraSettings::default(), &current, &defaults, &controls);
    assert_eq!(changes, [(Setting::FrameAveraging, "4".to_owned())]);
    assert_eq!(
        complete,
        settings(&[(Setting::Gain, "10"), (Setting::FrameAveraging, "4")])
    );

    // A shot that saved its own keeps it.
    let saved = settings(&[(Setting::Gain, "0"), (Setting::FrameAveraging, "2")]);
    let (changes, complete) = shot_camera(&saved, &current, &defaults, &controls);
    assert_eq!(
        changes,
        [
            (Setting::Gain, "0".to_owned()),
            (Setting::FrameAveraging, "2".to_owned())
        ]
    );
    assert_eq!(complete, saved);
}

#[test]
fn a_default_the_camera_does_not_offer_is_left_out() {
    let controls = [control(Setting::Iso, &["100", "200"])];
    let current = settings(&[(Setting::Iso, "100")]);
    let defaults = settings(&[(Setting::FrameAveraging, "4")]);
    let (changes, complete) =
        shot_camera(&CameraSettings::default(), &current, &defaults, &controls);
    assert!(changes.is_empty());
    assert_eq!(complete, current);

    let controls = [control(Setting::FrameAveraging, &["1", "2"])];
    let (changes, complete) =
        shot_camera(&CameraSettings::default(), &current, &defaults, &controls);
    assert!(changes.is_empty());
    assert_eq!(complete.get(Setting::FrameAveraging), None);
}

/// The keys of two shots of a new project.
fn two_shots() -> (tempfile::TempDir, ShotKey, ShotKey) {
    let dir = tempfile::tempdir().unwrap();
    let mut project = Project::create(
        &dir.path().join("Film"),
        "Film",
        project::FrameRate::default(),
    )
    .unwrap();
    let scene = project.add_scene("Scene").unwrap();
    let wide = project.add_shot(scene, "Wide").unwrap();
    let close = project.add_shot(scene, "Close").unwrap();
    let key = |id| project.shot(id).unwrap().key();
    let keys = (key(wide), key(close));
    (dir, keys.0, keys.1)
}

fn changed(request: u64, value: &str) -> CameraEvent {
    CameraEvent::SettingChanged(request, Setting::Iso, value.to_owned())
}

fn captured() -> CameraEvent {
    CameraEvent::Captured {
        capture: Capture {
            orientation: Default::default(),
            full: crate::camera::Original {
                extension: "jpg".into(),
                data: vec![1],
            },
            high_res: vec![1],
        },
        settings: Box::default(),
        preview: None,
    }
}

fn saved_to(answer: Option<Answer>) -> Option<(ShotKey, String)> {
    match answer {
        Some(Answer::Setting(key, Setting::Iso, value)) => Some((key, value)),
        _ => None,
    }
}

fn captured_for(answer: Option<Answer>) -> Option<CaptureTarget> {
    match answer {
        Some(Answer::Capture { target, .. }) => Some(target),
        _ => None,
    }
}

#[test]
fn a_confirmed_setting_is_saved_to_the_shot_it_was_asked_for() {
    let (_dir, wide, close) = two_shots();
    let mut pending = Pending::default();
    pending.settings.push((wide, 1));
    pending.settings.push((close, 2));

    assert_eq!(
        saved_to(pending.answer(changed(2, "400"))),
        Some((close, "400".into()))
    );
    // A change the user did not ask for is not saved to any shot.
    assert!(pending.answer(changed(3, "800")).is_none());
    assert_eq!(
        saved_to(pending.answer(changed(1, "200"))),
        Some((wide, "200".into()))
    );
    assert!(pending.settings.is_empty());
}

#[test]
fn a_capture_is_saved_where_it_was_asked_for_once() {
    let (_dir, wide, _) = two_shots();
    let mut pending = Pending::default();
    let target = CaptureTarget::Frame {
        shot: wide,
        take: 1,
        at: 3,
        replace: None,
    };
    pending.capture = Some(target);
    assert_eq!(captured_for(pending.answer(captured())), Some(target));
    // A picture nobody asked for is not saved anywhere.
    assert!(matches!(pending.answer(captured()), Some(Answer::Error(_))));
}

#[test]
fn an_error_while_the_camera_still_captures_leaves_the_capture_its_place() {
    let (_dir, wide, _) = two_shots();
    let mut pending = Pending::default();
    let target = CaptureTarget::Test(wide);
    pending.capture = Some(target);
    // A settings change failed while the camera takes the picture.
    assert!(matches!(
        pending.answer(CameraEvent::Error("busy".into())),
        Some(Answer::Error(_))
    ));
    assert_eq!(captured_for(pending.answer(captured())), Some(target));

    // A failed capture releases its target.
    pending.capture = Some(target);
    pending.answer(CameraEvent::CaptureFailed("unplugged".into()));
    assert_eq!(pending.capture, None);
}

/// A project with a single active take for tests that supply camera events.
fn app_with_take() -> (tempfile::TempDir, BrickApp, project::TakeId) {
    let dir = tempfile::tempdir().unwrap();
    let mut project = Project::create(
        &dir.path().join("Film"),
        "Film",
        project::FrameRate::default(),
    )
    .unwrap();
    let scene = project.add_scene("Scene").unwrap();
    let id = project.add_shot(scene, "Shot").unwrap();
    let take = project.add_take(id).unwrap();
    project.set_active(Some(take)).unwrap();
    let ctx = egui::Context::default();
    let cameras = Cameras::with_backends(&ctx, None, Vec::new());
    let mut app = BrickApp::with(&ctx, Settings::unsaved(), cameras);
    app.set_project(project);
    (dir, app, take)
}

#[test]
fn a_setting_error_and_a_capture_can_arrive_in_the_same_poll() {
    let (_dir, mut app, take) = app_with_take();
    app.pending.capture = Some(CaptureTarget::Frame {
        shot: app.active_shot_key().unwrap(),
        take: take.take,
        at: 0,
        replace: None,
    });
    app.camera_events(vec![
        CameraEvent::Error("setting refused".into()),
        captured(),
    ]);
    app.finish_capture();
    assert_eq!(
        app.project.as_ref().unwrap().take(take).unwrap().frames(),
        [1]
    );
    assert_eq!(app.errors, ["setting refused"]);
}

#[test]
fn captures_keep_their_order_while_the_first_is_saving() {
    for poll_before_answer in [true, false] {
        let (_dir, mut app, take) = app_with_take();
        let target = CaptureTarget::Frame {
            shot: app.active_shot_key().unwrap(),
            take: take.take,
            at: 0,
            replace: None,
        };
        app.pending.capture = Some(target);
        app.camera_events(vec![captured()]);
        // The second capture was requested before the first was visible.
        app.pending.capture = Some(target);
        app.project.as_mut().unwrap().finish_saving();
        if poll_before_answer {
            app.poll_saved();
        }
        app.camera_events(vec![captured()]);
        app.finish_capture();
        assert!(app.errors.is_empty(), "{:?}", app.errors);
        assert_eq!(
            app.project.as_ref().unwrap().take(take).unwrap().frames(),
            [1, 2]
        );
    }
}

#[test]
fn a_capture_waiting_for_lights_follows_only_its_own_take() {
    let (_dir, mut app, take) = app_with_take();
    let shot = app.active_shot_key().unwrap();
    let other = app
        .project
        .as_mut()
        .unwrap()
        .add_take(take.shot_id())
        .unwrap();
    app.pending.capture = Some(CaptureTarget::Frame {
        shot,
        take: other.take,
        at: 0,
        replace: None,
    });
    app.camera_events(vec![captured()]);
    app.animation_action(animation::Action::Capture {
        at: 0,
        replace: None,
    });
    app.project.as_mut().unwrap().finish_saving();
    app.poll_saved();
    assert_eq!(app.held_capture.unwrap().at, 0);

    app.held_capture = None;
    app.pending.capture = Some(CaptureTarget::Frame {
        shot,
        take: take.take,
        at: 0,
        replace: None,
    });
    app.camera_events(vec![captured()]);
    app.animation_action(animation::Action::Capture {
        at: 0,
        replace: None,
    });
    app.project.as_mut().unwrap().finish_saving();
    app.poll_saved();
    assert_eq!(app.held_capture.unwrap().at, 1);
}

const STILL: &str = "still";

/// A camera whose live view and captures are small gray pictures.
struct Still;

impl crate::camera::Camera for Still {
    fn controls(&self) -> Vec<Control> {
        Vec::new()
    }

    fn settings(&self) -> CameraSettings {
        CameraSettings::default()
    }

    fn set(&mut self, _: Setting, _: &str) -> crate::camera::Result<()> {
        Ok(())
    }

    fn set_live_view(&mut self, _: bool) -> crate::camera::Result<()> {
        Ok(())
    }

    fn live_view(&mut self) -> crate::camera::Result<crate::camera::Frame> {
        // About as often as a camera gives them.
        thread::sleep(Duration::from_millis(10));
        Ok(crate::camera::Frame {
            width: 64,
            height: 48,
            rgba: vec![128; 64 * 48 * 4],
        })
    }

    fn capture(&mut self) -> crate::camera::Result<Capture> {
        Capture::from_jpeg(gray_jpeg(96, 64))
    }
}

/// A gray picture as a JPEG.
fn gray_jpeg(width: u32, height: u32) -> Vec<u8> {
    let picture = image::RgbImage::from_pixel(width, height, image::Rgb([128, 128, 128]));
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new(std::io::Cursor::new(&mut jpeg))
        .encode_image(&picture)
        .unwrap();
    jpeg
}

/// Always finds the one camera, [`Still`].
struct StillPort;

impl crate::camera::Backend for StillPort {
    fn detect(&mut self) -> Vec<crate::camera::CameraInfo> {
        vec![crate::camera::CameraInfo {
            id: STILL.into(),
            name: "Still".into(),
        }]
    }

    fn open(&mut self, _: &str) -> crate::camera::Result<Box<dyn crate::camera::Camera>> {
        Ok(Box::new(Still))
    }
}

const RAW: &str = "raw";

/// The RAW file [`Raw`] saves: a CR3 file holding a full size JPEG, as a
/// Canon RAW file does.
fn raw_file() -> Vec<u8> {
    brick_camera::raw::cr3(&gray_jpeg(96, 64), b"sensor data")
}

/// A camera that saves a RAW file with a smaller JPEG beside it, as a Canon
/// camera does (C4).
struct Raw;

impl crate::camera::Camera for Raw {
    fn controls(&self) -> Vec<Control> {
        Vec::new()
    }

    fn settings(&self) -> CameraSettings {
        CameraSettings::default()
    }

    fn set(&mut self, _: Setting, _: &str) -> crate::camera::Result<()> {
        Ok(())
    }

    fn set_live_view(&mut self, _: bool) -> crate::camera::Result<()> {
        Ok(())
    }

    fn live_view(&mut self) -> crate::camera::Result<crate::camera::Frame> {
        Still.live_view()
    }

    fn capture(&mut self) -> crate::camera::Result<Capture> {
        Capture::from_raw("CR3", raw_file(), Some(gray_jpeg(48, 32)))
    }
}

/// Always finds the one camera, [`Raw`].
struct RawPort;

impl crate::camera::Backend for RawPort {
    fn detect(&mut self) -> Vec<crate::camera::CameraInfo> {
        vec![crate::camera::CameraInfo {
            id: RAW.into(),
            name: "Raw".into(),
        }]
    }

    fn open(&mut self, _: &str) -> crate::camera::Result<Box<dyn crate::camera::Camera>> {
        Ok(Box::new(Raw))
    }
}

/// A Home Assistant server that reads one request, and answers it only
/// once told to.
fn held_server() -> (String, mpsc::Sender<()>) {
    use std::io::{BufRead, BufReader, Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let (answer, told) = mpsc::channel();
    thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut length = 0;
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                length = value.trim().parse().unwrap();
            }
            if line == "\r\n" {
                break;
            }
        }
        reader.read_exact(&mut vec![0; length]).unwrap();
        let _ = told.recv();
        let _ = write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n[]"
        );
    });
    (url, answer)
}

/// Calls `done` until it says so, failing after ten seconds.
fn wait_for(mut done: impl FnMut() -> bool) {
    let started = Instant::now();
    while !done() {
        assert!(started.elapsed() < Duration::from_secs(10), "timed out");
        thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn a_capture_waits_for_the_lights_and_keeps_its_live_view_preview() {
    let dir = tempfile::tempdir().unwrap();
    let mut project = Project::create(
        &dir.path().join("Film"),
        "Film",
        project::FrameRate::default(),
    )
    .unwrap();
    let scene = project.add_scene("Scene").unwrap();
    let shot = project.add_shot(scene, "Shot").unwrap();
    let take = project.add_take(shot).unwrap();
    project.set_active(Some(take)).unwrap();
    // A Home Assistant light keyed for the first frame.
    let light = project
        .add_light(project::Light {
            id: 0,
            name: "Key".into(),
            rest: None,
            output: project::Output::HomeAssistant(project::Entity {
                entity: "light.key".into(),
                dims: true,
                ..project::Entity::default()
            }),
        })
        .unwrap();
    let mut lighting = project::ShotLighting::default();
    lighting.set_key(
        light,
        project::Key {
            frame: 1,
            look: project::Look {
                intensity: 80.0,
                color: None,
            },
            fade: project::Fade::Linear,
        },
    );
    project.set_lighting(shot, lighting).unwrap();

    let (url, answer) = held_server();
    let mut settings = Settings::unsaved();
    settings
        .set_lighting(lighting::LightingSettings {
            home_assistant: lighting::home_assistant::HomeAssistantSettings {
                url,
                token: "token".into(),
            },
        })
        .unwrap();
    let ctx = egui::Context::default();
    let cameras = Cameras::with_backends(&ctx, Some(STILL.into()), vec![Box::new(StillPort)]);
    let mut app = BrickApp::with(&ctx, settings, cameras);
    app.set_project(project);
    app.tab = Tab::Animation;
    app.lights.configure(app.settings.lighting());
    wait_for(|| {
        app.cameras.set_live_view(true);
        let events = app.cameras.poll();
        app.camera_events(events);
        app.cameras.is_connected()
    });

    // Captured at the end of the take, on frame 1, whose look the light
    // is sent. The capture waits until the light is set (LT11).
    app.animation_action(animation::Action::Capture {
        at: 0,
        replace: None,
    });
    for _ in 0..50 {
        app.drive_lights();
        app.release_capture();
        assert!(app.pending.capture.is_none() && !app.cameras.is_capturing());
        thread::sleep(Duration::from_millis(2));
    }
    answer.send(()).unwrap();
    wait_for(|| {
        app.drive_lights();
        app.release_capture();
        app.pending.capture.is_some()
    });
    wait_for(|| {
        let events = app.cameras.poll();
        app.camera_events(events);
        !app.cameras.is_capturing()
    });
    app.finish_capture();
    assert!(app.errors.is_empty(), "{:?}", app.errors);

    let project = app.project.as_ref().unwrap();
    assert_eq!(project.take(take).unwrap().frames(), [1]);
    // Kept with the live view frame of the moment as its preview (P14).
    let low = project.frame_path(take, 1, project::Preview::Low);
    assert_ne!(low, project.frame_path(take, 1, project::Preview::High));
    assert!(low.exists());
}

/// A camera's RAW file is kept as it came, in its take's `full_res` folder
/// for a frame and its shot's `tests/full_res` folder for a test shot, and
/// never the JPEG saved beside it in its place (C4, P4, CT5).
#[test]
fn raw_captures_are_kept_in_full_res() {
    let dir = tempfile::tempdir().unwrap();
    let mut project = Project::create(
        &dir.path().join("Film"),
        "Film",
        project::FrameRate::default(),
    )
    .unwrap();
    let scene = project.add_scene("Scene").unwrap();
    let shot = project.add_shot(scene, "Shot").unwrap();
    let take = project.add_take(shot).unwrap();
    project.set_active(Some(take)).unwrap();
    let shot_dir = project.root().join("0001_SCENE/0001_SHOT");

    let ctx = egui::Context::default();
    let cameras = Cameras::with_backends(&ctx, Some(RAW.into()), vec![Box::new(RawPort)]);
    let mut app = BrickApp::with(&ctx, Settings::unsaved(), cameras);
    app.set_project(project);
    app.tab = Tab::Animation;
    wait_for(|| {
        app.cameras.set_live_view(true);
        let events = app.cameras.poll();
        app.camera_events(events);
        app.cameras.is_connected()
    });

    app.animation_action(animation::Action::Capture {
        at: 0,
        replace: None,
    });
    wait_for(|| {
        app.release_capture();
        app.pending.capture.is_some()
    });
    wait_for(|| {
        let events = app.cameras.poll();
        app.camera_events(events);
        !app.cameras.is_capturing()
    });
    app.finish_capture();
    assert!(app.errors.is_empty(), "{:?}", app.errors);
    let full = shot_dir.join("0001_TAKE/frames/full_res/000001.cr3");
    let project = app.project.as_ref().unwrap();
    assert_eq!(project.full_path(take, 1), Some(full.clone()));
    assert!(
        fs::read(&full).unwrap() == raw_file(),
        "the frame's full_res file is not the camera's RAW file"
    );

    app.cinematography_action(cinematography::Action::TestShot);
    assert!(app.pending.capture.is_some());
    wait_for(|| {
        let events = app.cameras.poll();
        app.camera_events(events);
        !app.cameras.is_capturing()
    });
    app.finish_capture();
    assert!(app.errors.is_empty(), "{:?}", app.errors);
    assert!(
        fs::read(shot_dir.join("tests/full_res/000001.cr3")).unwrap() == raw_file(),
        "the test shot's full_res file is not the camera's RAW file"
    );
}

#[test]
fn settings_open_neither_behind_a_dialog_nor_during_a_copy() {
    let ctx = egui::Context::default();
    let cameras = Cameras::with_backends(&ctx, None, Vec::new());
    let mut app = BrickApp::with(&ctx, Settings::unsaved(), cameras);
    app.file_action(&ctx, FileAction::New);
    assert!(app.dialog.is_some());
    app.file_action(&ctx, FileAction::Settings);
    assert!(app.app_settings.is_none());
    app.dialog = None;
    // While the project is copied (F21).
    let (_copied, done) = mpsc::channel();
    app.copy = Some(CopyJob {
        dest: PathBuf::new(),
        state: CopyState::Writing(done),
        cancel: Arc::default(),
    });
    app.file_action(&ctx, FileAction::Settings);
    assert!(app.app_settings.is_none());
    app.copy = None;
    app.file_action(&ctx, FileAction::Settings);
    assert!(app.app_settings.is_some());
}

#[test]
fn changes_asked_of_a_camera_before_it_opened_are_forgotten() {
    let (_dir, wide, _) = two_shots();
    let mut pending = Pending::default();
    pending.settings.push((wide, 1));
    assert!(pending.answer(CameraEvent::Connected).is_none());
    assert!(pending.answer(changed(1, "200")).is_none());
}

/// The program must launch in under 100 ms (R14), most of which goes to
/// opening its window and starting the graphics API. What the program
/// does itself on the way to its first frame must take under half of
/// that even unoptimized: its window's icon, the program made with no
/// project open, and the first frame of the project picker (P2), Buddy
/// and all, made ready for the graphics card. Screens of one and two
/// pixels to the point are tried, each launched up to three times in
/// case the other tests running beside this one hold it up.
#[test]
fn does_its_part_of_launching_in_half_the_time() {
    const LAUNCH: Duration = Duration::from_millis(100);
    for scale in [1.0, 2.0] {
        let mut took = Vec::new();
        while took.len() < 3 && took.last().is_none_or(|took| *took >= LAUNCH / 2) {
            took.push(launch(scale));
        }
        assert!(
            took.last().is_some_and(|took| *took < LAUNCH / 2),
            "{took:?} at {scale} pixels to the point"
        );
    }
}

/// How long the program takes to do its part of launching
/// ([`does_its_part_of_launching_in_half_the_time`]) on a screen of
/// `scale` pixels to the point.
fn launch(scale: f32) -> Duration {
    let start = Instant::now();
    let icon = crate::window_icon();
    let ctx = egui::Context::default();
    crate::install(&ctx);
    let cameras = Cameras::with_backends(&ctx, None, Vec::new());
    let mut app = BrickApp::with(&ctx, Settings::unsaved(), cameras);
    let viewport = egui::ViewportInfo {
        native_pixels_per_point: Some(scale),
        ..Default::default()
    };
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            crate::MIN_WINDOW_SIZE,
        )),
        viewports: std::iter::once((egui::ViewportId::ROOT, viewport)).collect(),
        ..Default::default()
    };
    let mut frame = eframe::Frame::_new_kittest();
    let mut output = ctx.run_ui(input, |ui| eframe::App::ui(&mut app, ui, &mut frame));
    let meshes = ctx.tessellate(output.shapes, output.pixels_per_point);
    let took = start.elapsed();

    assert_eq!(icon.rgba.len(), (icon.width * icon.height * 4) as usize);
    assert!(app.project.is_none() && !meshes.is_empty());
    // The fonts, and Buddy, its silhouette, and the wordmark.
    let textures = output.textures_delta.set.len();
    assert!(textures >= 4, "{textures} textures");
    // No renderer takes them.
    output.textures_delta.clear();
    took
}

mod workflows;

#[test]
fn rejected_setting_cannot_claim_another_shots_reply() {
    let (_dir, wide, close) = two_shots();
    let mut pending = Pending::default();
    pending.settings.extend([(wide, 1), (close, 2)]);
    pending.answer(CameraEvent::SettingRejected(1, "busy".into()));
    assert!(pending.answer(changed(3, "400")).is_none());
    assert_eq!(
        saved_to(pending.answer(changed(2, "400"))),
        Some((close, "400".into()))
    );
    assert!(pending.settings.is_empty());
}

#[test]
fn a_flicker_capture_never_enters_the_project() {
    let (_dir, mut app, take) = app_with_take();
    app.pending.capture = Some(CaptureTarget::Flicker);
    app.camera_events(vec![captured()]);
    app.finish_capture();
    let project = app.project.as_ref().unwrap();
    assert!(project.shot(take.shot_id()).unwrap().tests().is_empty());
    assert!(project.take(take).unwrap().frames().is_empty());
    assert!(app.errors.is_empty());
}
