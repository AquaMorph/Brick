//! The worker runs on its usual thread. Tests supply camera replies and can
//! hold one back while the window keeps processing input.
use super::*;
use camera::{CameraInfo, Error, Frame};
use std::sync::Mutex;

type Reply = camera::Result<Vec<u8>>;

#[derive(Default, Clone)]
struct Port {
    next: Arc<Mutex<Option<mpsc::Receiver<Reply>>>>,
}

impl Port {
    fn hold(&self) -> mpsc::Sender<Reply> {
        let (send, reply) = mpsc::channel();
        *self.next.lock().unwrap() = Some(reply);
        send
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
            ]),
        }))
    }
}

struct Device {
    port: Port,
    current: CameraSettings,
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

fn connected() -> (TestApp, Port) {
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

/// CT1: a double click on a slider sets its default, even where the
/// clicks before it picked another value.
#[test]
fn double_clicking_a_slider_goes_back_to_its_default() {
    let (mut t, _) = connected();
    t.tab(Tab::Cinematography);
    t.step(vec![]);
    let hint = t!("cine-slider-default", value = "10");
    // Off center, where a single click would pick another value.
    let rect = t.button(&hint).rect;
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
    for end in [scan, (scan + jpeg.len()) / 2] {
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
