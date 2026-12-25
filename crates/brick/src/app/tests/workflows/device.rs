//! The worker runs on its usual thread. Tests supply camera replies and can
//! hold one back while the window keeps processing input.
use super::*;
use camera::{CameraInfo, Error, Frame};
use std::sync::Mutex;

pub(super) type Reply = camera::Result<Vec<u8>>;

#[derive(Default, Clone)]
pub(super) struct Port {
    next: Arc<Mutex<Option<mpsc::Receiver<Reply>>>>,
    /// Whether the camera has been let go.
    closed: Arc<Mutex<bool>>,
}

impl Port {
    pub(super) fn hold(&self) -> mpsc::Sender<Reply> {
        let (send, reply) = mpsc::channel();
        *self.next.lock().unwrap() = Some(reply);
        send
    }

    pub(super) fn is_closed(&self) -> bool {
        *self.closed.lock().unwrap()
    }
}

impl camera::Backend for Port {
    fn detect(&mut self) -> Vec<CameraInfo> {
        ["First", "Second"]
            .into_iter()
            .map(|name| CameraInfo {
                id: name.into(),
                name: name.into(),
            })
            .collect()
    }

    fn open(&mut self, id: &str) -> camera::Result<Box<dyn Camera>> {
        if id == "Second" {
            return Ok(Box::new(Still));
        }
        Ok(Box::new(Device {
            port: self.clone(),
            current: settings(&[
                (Setting::Iso, "100"),
                (Setting::ShutterSpeed, "1/60"),
                (Setting::Gain, "20"),
                (Setting::ActivityLed, "Auto"),
            ]),
        }))
    }
}

struct Device {
    port: Port,
    current: CameraSettings,
}

/// Slow, as a webcam putting its light back is (C20).
impl Drop for Device {
    fn drop(&mut self) {
        std::thread::sleep(Duration::from_millis(100));
        *self.port.closed.lock().unwrap() = true;
    }
}

impl Camera for Device {
    fn controls(&self) -> Vec<Control> {
        vec![
            control(Setting::Iso, &["100", "200", "400"]),
            control(Setting::ShutterSpeed, &["1/60", "1/125"]),
            Control {
                default: Some("10".into()),
                ..control(Setting::Gain, &["0", "10", "20"])
            },
        ]
    }

    fn settings(&self) -> CameraSettings {
        self.current.clone()
    }

    fn set(&mut self, setting: Setting, value: &str) -> camera::Result<()> {
        if setting == Setting::Iso && value == "400" {
            return Err(Error::Failed("busy".into()));
        }
        self.current.set(setting, Some(value.into()));
        Ok(())
    }

    fn set_live_view(&mut self, _: bool) -> camera::Result<()> {
        Ok(())
    }

    fn live_view(&mut self) -> camera::Result<Frame> {
        Still.live_view()
    }

    fn capture(&mut self) -> camera::Result<Capture> {
        let next = self.port.next.lock().unwrap().take();
        match next {
            None => Still.capture(),
            Some(rx) => Capture::from_jpeg(
                rx.recv_timeout(Duration::from_secs(10))
                    .map_err(|_| Error::Failed("camera timed out".into()))??,
            ),
        }
    }
}

pub(super) fn connected() -> (TestApp, Port) {
    let port = Port::default();
    let t = TestApp::with_camera("First", Box::new(port.clone()));
    (t, port)
}

fn set(t: &mut TestApp, setting: Setting, value: &str) {
    t.app
        .cinematography_action(cinematography::Action::Set(setting, value.into()));
    t.until("setting confirmed", |a| a.pending.settings.is_empty());
    t.ok();
}

/// C20: the Capture settings set the light, which the shot does not save.
#[test]
fn capture_settings_change_the_led_without_changing_the_shot() {
    let (mut t, _) = connected();
    let shot = t.take.shot_id();
    let before = t.project().shot(shot).unwrap().camera().clone();
    assert_eq!(
        t.app.cameras.settings().activity_led.as_deref(),
        Some("Off")
    );
    t.app
        .settings
        .change(|p| p.activity_led = Some("Blink".into()))
        .unwrap();
    t.step(vec![]);
    // Wait for a later command so the reading includes the worker's reply.
    set(&mut t, Setting::Gain, "20");
    assert_eq!(
        t.app.cameras.settings().activity_led.as_deref(),
        Some("Blink")
    );
    assert_eq!(t.project().shot(shot).unwrap().camera(), &before);
}

/// CT1: a double click on a slider sets its default, even where the
/// clicks before it picked another value.
#[test]
fn double_clicking_a_slider_goes_back_to_its_default() {
    let (mut t, _) = connected();
    t.tab(Tab::Cinematography);
    t.step(vec![]);
    // Off center, where a single click would pick another value.
    let rect = t.button(&Setting::Gain.label()).rect;
    let slider = egui::pos2(rect.left() + 4.0, rect.center().y);
    let mut events: Vec<Vec<Event>> = Vec::new();
    for _ in 0..2 {
        events.extend(ui_test::click(slider));
    }
    for events in events {
        t.step(events);
    }
    t.step(vec![Event::PointerGone]);
    t.until("default set", |a| a.pending.settings.is_empty());
    t.ok();
    assert_eq!(t.app.cameras.settings().get(Setting::Gain), Some("10"));
}

#[test]
fn disconnect_during_capture_preserves_the_take() {
    let (mut t, port) = connected();
    t.capture();
    port.hold()
        .send(Err(Error::Disconnected("unplugged".into())))
        .unwrap();
    t.press(Key::Enter);
    t.until("disconnect", |a| {
        matches!(a.cameras.connection(), Connection::Lost(..))
    });
    assert!(t.app.errors.iter().any(|e| e.contains("unplugged")));
    assert!(t.app.pending.capture.is_none());
    assert!(!t.app.cameras.is_capturing());
    assert_eq!(t.frames(), [1]);
    assert_eq!(t.original(1), gray_jpeg(96, 64));
}

#[test]
fn reconnect_restores_live_view_and_can_capture() {
    let (mut t, port) = connected();
    port.hold()
        .send(Err(Error::Disconnected("unplugged".into())))
        .unwrap();
    t.press(Key::Enter);
    t.until("disconnect", |a| {
        matches!(a.cameras.connection(), Connection::Lost(..))
    });
    assert!(t.app.cameras.live_frame().is_none());
    t.app.errors.clear();
    t.app
        .cinematography_action(cinematography::Action::Connect("First".into()));
    t.until("new live view", |a| a.cameras.live_frame().is_some());
    t.capture();
    assert_eq!(t.frames().len(), 1);
}

#[test]
fn a_failed_capture_can_be_retried_without_reconnecting() {
    let (mut t, port) = connected();
    port.hold()
        .send(Err(Error::Failed("shutter busy".into())))
        .unwrap();
    t.press(Key::Enter);
    t.until("failure", |a| !a.errors.is_empty());
    assert!(t.app.errors[0].contains("shutter busy"));
    assert!(t.frames().is_empty() && t.app.cameras.is_connected());
    t.app.errors.clear();
    t.capture();
}

#[test]
fn a_corrupt_jpeg_is_reported_without_replacing_a_frame() {
    let (mut t, port) = connected();
    t.capture();
    port.hold().send(Ok(vec![0xff, 0xd8, 0xff])).unwrap();
    t.press(Key::Enter);
    t.until("decode error", |a| !a.errors.is_empty());
    assert!(t.app.pending.capture.is_none());
    t.app.finish_capture();
    assert_eq!(t.frames(), [1]);
    assert_eq!(t.original(1), gray_jpeg(96, 64));
}

#[test]
fn a_slow_capture_allows_tab_changes_and_ignores_repeated_requests() {
    let (mut t, port) = connected();
    let reply = port.hold();
    t.press(Key::Enter);
    assert!(t.app.cameras.is_capturing());
    t.press(Key::Enter);
    t.tab(Tab::Direct);
    assert!(t.app.cameras.is_capturing());
    assert!(t.frames().is_empty());
    reply.send(Ok(gray_jpeg(80, 60))).unwrap();
    t.until("capture on another tab", |a| !a.cameras.is_capturing());
    t.app.finish_capture();
    t.ok();
    assert_eq!(t.frames(), [1]);
    assert_eq!(t.original(1), gray_jpeg(80, 60));
}

#[test]
fn a_rejected_iso_change_reverts_the_display_and_preserves_the_shot() {
    let (mut t, _) = connected();
    t.tab(Tab::Cinematography);
    t.app
        .cinematography_action(cinematography::Action::Set(Setting::Iso, "400".into()));
    assert_eq!(t.app.cameras.settings().get(Setting::Iso), Some("400"));
    t.until("setting refused", |a| !a.errors.is_empty());
    assert!(t.app.pending.settings.is_empty());
    assert!(t.app.errors[0].contains("busy"));
    assert_eq!(t.app.cameras.settings().get(Setting::Iso), Some("100"));
    assert_eq!(
        t.project()
            .shot(t.take.shot_id())
            .unwrap()
            .camera()
            .get(Setting::Iso),
        Some("100")
    );
}

#[test]
fn switching_cameras_replaces_the_previous_controls() {
    let (mut t, _) = connected();
    t.tab(Tab::Cinematography);
    assert!(!t.app.cameras.controls().is_empty());
    t.app
        .cinematography_action(cinematography::Action::Connect("Second".into()));
    t.until("second camera", |a| {
        matches!(a.cameras.connection(),Connection::Connected(info) if info.id=="Second")
            && a.cameras.live_frame().is_some()
    });
    assert!(t.app.cameras.controls().is_empty());
    assert_eq!(t.app.cameras.settings().get(Setting::Iso), None);
    t.ok();
}

#[test]
fn switching_shots_restores_iso_and_shutter_speed() {
    let (mut t, _) = connected();
    t.tab(Tab::Cinematography);
    let first = t.take;
    set(&mut t, Setting::Iso, "200");
    set(&mut t, Setting::ShutterSpeed, "1/125");
    let shot = t.edit().add_shot(0, "Close").unwrap();
    let second = t.edit().add_take(shot).unwrap();
    t.edit().set_active(Some(second)).unwrap();
    t.step(vec![]);
    set(&mut t, Setting::Iso, "100");
    set(&mut t, Setting::ShutterSpeed, "1/60");
    for (take, iso, speed) in [(first, "200", "1/125"), (second, "100", "1/60")] {
        t.edit().set_active(Some(take)).unwrap();
        t.step(vec![]);
        // A test shot records the device's values after queued changes,
        // independently of the optimistic values shown by the window.
        t.press(Key::Enter);
        t.app.finish_capture();
        t.ok();
        let recorded = t.project().shot(take.shot_id()).unwrap().tests()[0].camera();
        assert_eq!(recorded.get(Setting::Iso), Some(iso));
        assert_eq!(recorded.get(Setting::ShutterSpeed), Some(speed));
    }
}

#[test]
fn using_test_settings_restores_the_recorded_exposure() {
    let (mut t, _) = connected();
    t.tab(Tab::Cinematography);
    t.press(Key::Enter);
    t.app.finish_capture();
    set(&mut t, Setting::Iso, "200");
    t.click(&t!("cine-use-settings"));
    t.ok();
    assert_eq!(t.app.cameras.settings().get(Setting::Iso), Some("100"));
    t.reopen();
    assert_eq!(
        t.project()
            .shot(t.take.shot_id())
            .unwrap()
            .camera()
            .get(Setting::Iso),
        Some("100")
    );
}

#[test]
fn a_late_camera_reply_cannot_replace_a_new_cameras_capture() {
    let (mut t, port) = connected();
    let reply = port.hold();
    t.press(Key::Enter);
    // Let the old worker enter capture before replacing it.
    wait_for(|| port.next.lock().unwrap().is_none());
    t.app
        .cinematography_action(cinematography::Action::Connect("Second".into()));
    reply.send(Ok(gray_jpeg(80, 60))).unwrap();
    let take = t.take;
    // The late frame is written in the background; capture's frame count
    // must not start before it lands.
    t.until("replacement camera and late frame", |a| {
        matches!(a.cameras.connection(),Connection::Connected(i) if i.id=="Second")
            && a.cameras.live_frame().is_some()
            && a.project.as_ref().unwrap().take(take).unwrap().frames() == [1]
    });
    t.capture();
    t.ok();
    assert_eq!(t.frames(), [1, 2]);
    assert_eq!(t.original(1), gray_jpeg(80, 60));
    assert_eq!(t.original(2), gray_jpeg(96, 64));
}

#[test]
fn camera_switch_waits_for_the_capture_reply() {
    for success in [true, false] {
        let (mut t, port) = connected();
        let reply = port.hold();
        t.press(Key::Enter);
        assert!(t.app.cameras.is_capturing());
        t.tab(Tab::Cinematography);
        t.app
            .cinematography_action(cinematography::Action::Connect("Second".into()));
        assert!(t.app.cameras.is_capturing());
        assert_eq!(t.app.cameras.selected().unwrap().id, "Second");
        reply
            .send(if success {
                Ok(gray_jpeg(80, 60))
            } else {
                Err(Error::Failed("busy".into()))
            })
            .unwrap();
        t.until(
            "switched",
            |a| matches!(a.cameras.connection(), Connection::Connected(i) if i.id=="Second"),
        );
        t.app.finish_capture();
        assert!(t.app.pending.capture.is_none());
        if success {
            t.ok();
            assert_eq!(t.frames(), [1]);
            assert_eq!(t.original(1), gray_jpeg(80, 60));
        } else {
            assert!(t.frames().is_empty());
            assert!(t.app.errors[0].contains("busy"));
        }
    }
}

#[test]
fn incomplete_jpeg_never_reaches_the_take() {
    let (mut t, port) = connected();
    let jpeg = gray_jpeg(1920, 1080);
    let scan = jpeg.windows(2).position(|w| w == [0xff, 0xda]).unwrap();
    for end in [scan, usize::midpoint(scan, jpeg.len())] {
        let mut partial = jpeg[..end].to_vec();
        partial.extend([0xff, 0xd9]);
        port.hold().send(Ok(partial)).unwrap();
        t.press(Key::Enter);
        t.app.finish_capture();
        assert!(t.frames().is_empty());
        assert!(!t.app.errors.is_empty());
        t.app.errors.clear();
    }
    t.capture();
    assert_eq!(t.frames(), [1]);
}

#[test]
fn save_as_settles_pending_camera_work_before_copying() {
    for success in [true, false] {
        let (mut t, port) = connected();
        let source = t.project().root().to_owned();
        let dest = t.dir.path().join("Copy");
        let reply = port.hold();
        t.press(Key::Enter);
        t.app.start_copy(dest.clone(), "Copy".into());
        t.step(vec![]);
        assert!(matches!(
            t.app.copy.as_ref().unwrap().state,
            CopyState::Preparing { .. }
        ));
        reply
            .send(if success {
                Ok(gray_jpeg(80, 60))
            } else {
                Err(Error::Failed("busy".into()))
            })
            .unwrap();
        t.until("camera and copy", |a| a.copy.is_none());
        if success {
            t.ok();
            assert_eq!(t.project().root(), dest);
            assert_eq!(t.frames(), [1]);
            assert_eq!(t.original(1), gray_jpeg(80, 60));
            assert_eq!(
                Project::open(&source)
                    .unwrap()
                    .take(t.take)
                    .unwrap()
                    .frames(),
                [1]
            );
        } else {
            assert!(!t.app.errors.is_empty());
            assert!(!dest.exists());
            assert_eq!(t.project().root(), source);
        }
    }
}

#[cfg(debug_assertions)]
#[test]
fn webcam_frame_averaging_and_hdr_with_image_collapsed() {
    let mut t = TestApp::with_camera("simulated-moon-base", camera::simulated_backend());
    t.tab(Tab::Cinematography);
    t.click("8");
    t.until("frame averaging", |a| {
        a.cameras.settings().get(Setting::FrameAveraging) == Some("8")
            && a.pending.settings.is_empty()
    });
    let gain = Setting::Gain.label();
    assert!(t.visible(&gain));
    t.click(&t!("cine-image"));
    for _ in 0..20 {
        if !t.visible(&gain) {
            break;
        }
        t.step(vec![]);
    }
    assert!(!t.visible(&gain));
    t.click(&Setting::Hdr.label());
    t.until("HDR", |a| {
        a.cameras.settings().get(Setting::Hdr) == Some(camera::ON) && a.pending.settings.is_empty()
    });
    t.ok();
}

#[cfg(debug_assertions)]
#[test]
fn exposure_rows_pair_values_rulers_and_locks() {
    let mut t = TestApp::with_camera("simulated", camera::simulated_backend());
    t.tab(Tab::Cinematography);
    let aperture = Setting::Aperture.label();
    t.click(&format!("{aperture} f/5.6"));
    t.click("f/7.1");
    t.until("aperture", |a| a.pending.settings.is_empty());
    t.step(vec![]);
    assert_eq!(
        t.app.cameras.settings().get(Setting::Aperture),
        Some("f/7.1")
    );
    let lock = |setting: Setting| t!("cine-lock", setting = setting.in_sentence());
    let row = t.button(&format!("{aperture} f/7.1")).rect;
    let padlock = t.button(&lock(Setting::Aperture)).rect;
    assert_eq!(row.center().y, padlock.center().y);
    t.click(&lock(Setting::Iso));
    let iso = t!("cine-iso-value", value = "400");
    assert!(t.button(&iso).disabled);

    // With ISO locked, dragging the aperture ruler also moves the shutter.
    let start = egui::pos2(f32::midpoint(row.right(), padlock.left()), row.center().y);
    let end = start + egui::vec2(48.0, 0.0);
    let [hover, down, _] = ui_test::click(start);
    let [moved, _, up] = ui_test::click(end);
    for events in [hover, down, moved] {
        t.step(events);
    }
    // Both previews move on the pointer event itself, without writing
    // either setting until release.
    assert!(t.visible(&format!("{aperture} f/10")));
    assert!(t.visible(&format!("{} 1/30", Setting::ShutterSpeed.label())));
    assert_eq!(
        t.app.cameras.settings().get(Setting::Aperture),
        Some("f/7.1")
    );
    t.step(up);
    t.until("linked rulers", |a| a.pending.settings.is_empty());
    let settings = t.app.cameras.settings();
    assert_eq!(settings.get(Setting::Iso), Some("400"));
    assert_eq!(settings.get(Setting::ShutterSpeed), Some("1/30"));
    assert_eq!(settings.get(Setting::Aperture), Some("f/10"));
    t.ok();
}

#[cfg(debug_assertions)]
#[test]
fn linking_and_stepping_the_pair_preserves_exposure() {
    let mut t = TestApp::with_camera("simulated", camera::simulated_backend());
    t.tab(Tab::Cinematography);
    let (first, second) = (Setting::ShutterSpeed, Setting::Aperture);
    let iso = t!("cine-iso-value", value = "400");
    let link = t!(
        "cine-ruler-link",
        first = first.in_sentence(),
        second = second.in_sentence(),
        other = Setting::Iso.in_sentence()
    );
    t.click(&link);
    assert!(t.button(&iso).disabled);
    t.click(&t!(
        "cine-ruler-step-right",
        first = first.in_sentence(),
        second = second.in_sentence()
    ));
    t.until("paired step", |a| a.pending.settings.is_empty());
    assert_eq!(t.app.cameras.settings().get(first), Some("1/50"));
    assert_eq!(t.app.cameras.settings().get(second), Some("f/6.3"));
    t.click(&t!(
        "cine-ruler-unlink",
        first = first.in_sentence(),
        second = second.in_sentence()
    ));
    assert!(!t.button(&iso).disabled);
    t.click(&t!(
        "cine-ruler-step-left",
        first = first.in_sentence(),
        second = second.in_sentence()
    ));
    t.until("paired step back", |a| a.pending.settings.is_empty());
    assert_eq!(t.app.cameras.settings().get(first), Some("1/60"));
    assert_eq!(t.app.cameras.settings().get(second), Some("f/5.6"));
    assert!(!t.button(&iso).disabled);
    t.ok();
}

#[cfg(debug_assertions)]
#[test]
fn temporary_pair_drag_leaves_the_rulers_independent() {
    let mut t = TestApp::with_camera("simulated", camera::simulated_backend());
    t.tab(Tab::Cinematography);
    let (first, second) = (Setting::Aperture, Setting::Iso);
    let link = t!(
        "cine-ruler-link",
        first = first.in_sentence(),
        second = second.in_sentence(),
        other = Setting::ShutterSpeed.in_sentence()
    );
    let start = t.button(&link).rect.center();
    t.click_at(start + egui::vec2(30.0, 0.0));
    assert!(t.visible(&link));
    let [hover, down, _] = ui_test::click(start);
    let [moved, _, _] = ui_test::click(start + egui::vec2(16.0, 0.0));
    let [_, _, up] = ui_test::click(start + egui::vec2(48.0, 0.0));
    for events in [hover, down, moved, up] {
        t.step(events);
    }
    t.until("temporary pair", |a| a.pending.settings.is_empty());
    let settings = t.app.cameras.settings();
    assert_eq!(settings.get(first), Some("f/8"));
    assert_eq!(settings.get(second), Some("800"));
    assert!(t.visible(&link));
    assert!(
        !t.button(&format!("{} 1/60", Setting::ShutterSpeed.label()))
            .disabled
    );
    t.ok();
}

/// AT47: a frame whose replacement fails is kept, and can be replaced
/// again at once.
#[test]
fn a_replacement_that_fails_keeps_the_frame_and_can_be_retried() {
    let (mut t, port) = connected();
    for _ in 0..3 {
        t.capture();
    }
    t.press(Key::ArrowLeft);
    t.press(Key::ArrowLeft);
    t.press(Key::R);
    port.hold()
        .send(Err(Error::Failed("shutter busy".into())))
        .unwrap();
    t.press(Key::Enter);
    t.until("the failure", |a| !a.errors.is_empty());
    assert_eq!(t.frames(), [1, 2, 3]);
    assert_eq!(t.original(2), gray_jpeg(96, 64));
    t.app.errors.clear();
    t.step(vec![]);
    port.hold().send(Ok(gray_jpeg(80, 60))).unwrap();
    t.press(Key::Enter);
    t.until("the replacement", |a| taken(a) == [1, 4, 3]);
    assert_eq!(t.original(4), gray_jpeg(80, 60));
    t.capture();
    assert_eq!(t.frames(), [1, 4, 3, 5]);
    t.ok();
}

/// AT45: a series ends with the capture that fails, or with the tab, and
/// keeps the frames it took.
#[test]
fn a_failure_or_another_tab_stops_a_series() {
    for fails in [true, false] {
        let (mut t, port) = connected();
        let first = port.hold();
        t.file(FileAction::Capture(5));
        t.until("the first capture", |_| port.next.lock().unwrap().is_none());
        // The next is held too, as the first is let go.
        let second = port.hold();
        first.send(Ok(gray_jpeg(80, 60))).unwrap();
        t.until("the second capture", |a| {
            taken(a).len() == 1 && a.cameras.is_capturing()
        });
        if fails {
            second
                .send(Err(Error::Failed("shutter busy".into())))
                .unwrap();
            t.until("the failure", |a| !a.errors.is_empty());
        } else {
            t.tab(Tab::Direct);
            second.send(Ok(gray_jpeg(80, 60))).unwrap();
            t.until("the capture", |a| !a.cameras.is_capturing());
            t.tab(Tab::Animation);
        }
        for _ in 0..20 {
            t.step(vec![]);
            assert!(!t.app.cameras.is_capturing());
        }
        t.app.finish_capture();
        assert_eq!(t.frames().len(), if fails { 1 } else { 2 });
    }
}

/// Picks `item` in the menu of the frame at `frame` in the timeline, one
/// based.
fn frame_menu(t: &mut TestApp, frame: usize, item: &str) {
    // The timeline scrolls to the frame shown by the clock.
    for _ in 0..30 {
        t.step(vec![]);
    }
    let card = t
        .drawn
        .iter()
        .find(|w| w.name.starts_with(&format!("Frame {frame}, ")))
        .unwrap()
        .rect
        .center();
    t.step(vec![Event::PointerMoved(card)]);
    for pressed in [true, false] {
        t.step(vec![Event::PointerButton {
            pos: card,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::NONE,
        }]);
    }
    t.click(item);
}

/// AT22, AT47: replacing the frame before the capture point leaves its holds
/// after it, also when another take is shown before the camera is done.
#[test]
fn replacing_part_of_a_split_hold_keeps_the_rest() {
    for switch in [false, true] {
        let (mut t, port) = connected();
        for _ in 0..4 {
            t.capture();
        }
        let take = t.take;
        t.edit().set_frames(take, vec![1, 2, 2, 2, 3, 4]).unwrap();
        let image = t.original(2);
        frame_menu(&mut t, 3, "Capture After This Frame");
        frame_menu(&mut t, 2, "Replace This Frame");
        let camera = port.hold();
        t.press(Key::Enter);
        t.until("the camera capturing", |a| a.cameras.is_capturing());
        if switch {
            let other = t.edit().add_take(take.shot_id()).unwrap();
            t.edit().set_active(Some(other)).unwrap();
            t.step(vec![]);
        }
        camera.send(Ok(Still.capture().unwrap().high_res)).unwrap();
        t.until("frame saved", |a| {
            let project = a.project.as_ref().unwrap();
            project.take(take).unwrap().frames().contains(&5)
        });
        t.ok();
        assert_eq!(t.frames(), [1, 5, 5, 2, 3, 4], "switched: {switch}");
        assert_eq!(t.original(2), image);
        if !switch {
            t.shortcut(Key::Z, Modifiers::COMMAND);
            assert_eq!(t.frames(), [1, 2, 2, 2, 3, 4]);
            t.shortcut(Key::Z, Modifiers::COMMAND | Modifiers::SHIFT);
            assert_eq!(t.frames(), [1, 5, 5, 2, 3, 4]);
            t.capture();
            assert_eq!(t.frames(), [1, 5, 5, 6, 2, 3, 4]);
            t.ok();
        }
    }
}
