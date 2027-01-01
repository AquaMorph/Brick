//! The camera follows the MOCO tab's keys: on the MOCO tab at its playhead,
//! and on the Animation tab on each frame captured (MC5, MC8).
use super::*;
use brick_camera::CountedFocus;
use camera::{CameraInfo, Frame};
use egui::accesskit::Role;
use std::sync::Mutex;

const FOCUSING: &str = "focusing";

/// A webcam whose focus is set as a share of its range (CT1), recording
/// where its focus was at each capture.
#[derive(Default, Clone)]
struct Lens {
    captured: Arc<Mutex<Vec<String>>>,
    /// How long it takes to answer a change of focus.
    slow: Duration,
    /// Whether it refuses every change of focus.
    refuses: bool,
    /// Whether it is a DSLR's, set by counting its steps (C22).
    counted: bool,
}

impl camera::Backend for Lens {
    fn detect(&mut self) -> Vec<CameraInfo> {
        vec![CameraInfo {
            id: FOCUSING.into(),
            name: "Focusing".into(),
        }]
    }

    fn open(&mut self, _: &str) -> camera::Result<Box<dyn Camera>> {
        Ok(Box::new(Focusing {
            lens: self.clone(),
            focus: "50%".into(),
            steps: CountedFocus::new(Duration::from_micros(100)),
        }))
    }
}

struct Focusing {
    lens: Lens,
    focus: String,
    steps: CountedFocus,
}

impl Camera for Focusing {
    fn controls(&self) -> Vec<Control> {
        if self.lens.counted {
            return Vec::new();
        }
        let choices: Vec<String> = (0..=20).map(|i| format!("{}%", i * 5)).collect();
        vec![Control {
            setting: Setting::Focus,
            choices,
            default: None,
        }]
    }

    fn settings(&self) -> CameraSettings {
        if self.lens.counted {
            return CameraSettings {
                focus: self.steps.label(),
                ..CameraSettings::default()
            };
        }
        settings(&[(Setting::Focus, &self.focus)])
    }

    fn set(&mut self, setting: Setting, value: &str) -> camera::Result<()> {
        if setting == Setting::Focus {
            thread::sleep(self.lens.slow);
            if self.lens.refuses {
                return Err(camera::Error::Failed("stuck".into()));
            }
            self.focus = value.to_owned();
            if self.lens.counted {
                assert!(self.steps.go_to(value));
            }
        }
        Ok(())
    }

    fn drives_focus(&self) -> bool {
        self.lens.counted
    }

    fn drive_focus(&mut self, _: camera::FocusDrive) -> camera::Result<()> {
        self.steps.lose();
        Ok(())
    }

    fn focus_pace(&self) -> Option<Duration> {
        self.lens.counted.then_some(self.steps.pace())
    }

    fn follow_focus(&mut self) -> camera::Result<bool> {
        self.steps.follow(|_| Ok(()))
    }

    fn set_live_view(&mut self, _: bool) -> camera::Result<()> {
        Ok(())
    }

    fn live_view(&mut self) -> camera::Result<Frame> {
        Still.live_view()
    }

    fn capture(&mut self) -> camera::Result<Capture> {
        self.lens.captured.lock().unwrap().push(self.focus.clone());
        Still.capture()
    }
}

/// The focus axis, given `settle` seconds to get into position, and a
/// focus pull from nearest on frame 1 to farthest on frame 3.
fn pull(t: &mut TestApp, settle: f32) -> u32 {
    let shot = t.take.shot_id();
    let axis = t
        .edit()
        .add_axis(project::Axis {
            settle,
            ..project::Axis::new(project::AxisKind::Focus, "Focus".into())
        })
        .unwrap();
    let mut moco = project::ShotMoco::default();
    for (frame, value) in [(1, 0.0), (3, 100.0)] {
        moco.set_key(
            axis,
            project::MocoKey {
                frame,
                value,
                fade: project::Fade::Linear,
            },
        );
    }
    t.edit().set_moco(shot, moco).unwrap();
    axis
}

/// Gives the focus axis `seconds` to settle, so a test says when a capture
/// waiting for it goes on.
fn settle(t: &mut TestApp, axis: u32, seconds: f32) {
    let mut axis = t.project().axis(axis).unwrap().clone();
    axis.settle = seconds;
    t.edit().set_axis(axis).unwrap();
}

fn focus(t: &TestApp) -> Option<&str> {
    t.app.cameras.settings().get(Setting::Focus)
}

fn connected() -> (TestApp, Lens) {
    opened(Lens::default())
}

fn opened(lens: Lens) -> (TestApp, Lens) {
    let mut t = TestApp::with_camera(FOCUSING, Box::new(lens.clone()));
    t.until("camera open", |a| a.cameras.is_connected());
    (t, lens)
}

/// MC9: a focus the camera refuses is asked for once, and leaves a frame
/// uncaptured at once.
#[test]
fn a_refused_focus_is_not_sent_again_until_asked() {
    let (mut t, lens) = opened(Lens {
        refuses: true,
        ..Lens::default()
    });
    pull(&mut t, 0.5);
    t.until("the focus refused", |a| a.rig.blocked().is_some());
    for _ in 0..20 {
        t.step(vec![]);
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(t.app.errors.len(), 1, "{:?}", t.app.errors);

    t.press(Key::Enter);
    t.until("the capture given up", |a| a.held_capture.is_none());
    assert_eq!(t.app.errors.len(), 2, "{:?}", t.app.errors);
    assert!(lens.captured.lock().unwrap().is_empty());
}

/// MC9: a preview whose focus the camera refuses stops, saying so once.
#[test]
fn a_preview_the_camera_refuses_stops_with_one_error() {
    let (mut t, _) = opened(Lens {
        refuses: true,
        ..Lens::default()
    });
    pull(&mut t, 0.0);
    t.until("the focus refused", |a| a.rig.blocked().is_some());
    t.app.errors.clear();
    t.tab(Tab::Moco);
    t.click("Record Current Move");
    // The camera may refuse the focus before the click is over.
    t.until("the refusal", |a| !a.errors.is_empty());
    assert!(!t.app.moco.previewing(), "the preview stopped");
    t.step(vec![]);
    assert_eq!(t.app.errors.len(), 1, "{:?}", t.app.errors);
}

/// MC8: each frame is captured at its keyed focus, once the rig has had
/// its time to settle there.
#[test]
fn frames_are_captured_once_the_rig_is_in_position() {
    let (mut t, lens) = connected();
    let axis = pull(&mut t, 0.0);
    t.step(vec![]);
    // Live view goes to the next frame's focus before it is captured.
    assert_eq!(focus(&t), Some("0%"));
    t.capture();
    // The next frame waits for the rig to settle at its focus.
    let started = Instant::now();
    settle(&mut t, axis, 0.3);
    t.capture();
    assert!(started.elapsed() >= Duration::from_millis(300));
    settle(&mut t, axis, 0.0);
    t.capture();
    t.capture();
    t.ok();
    assert_eq!(
        *lens.captured.lock().unwrap(),
        ["0%", "50%", "100%", "100%"]
    );
}

/// C22, MC8: a DSLR's lens follows the keys by counting its steps, and a
/// frame waits until it is there. Its position is never the shot's focus.
#[test]
fn a_stepped_lens_follows_the_keys() {
    let (mut t, lens) = opened(Lens {
        counted: true,
        ..Lens::default()
    });
    assert_eq!(focus(&t), None, "nobody knows where it is");
    pull(&mut t, 0.0);
    for _ in 0..3 {
        t.capture();
    }
    assert_eq!(*lens.captured.lock().unwrap(), ["0%", "50%", "100%"]);
    let shot = t.project().shot(t.take.shot_id()).unwrap();
    assert_eq!(shot.camera().get(Setting::Focus), None);
    t.ok();
}

/// C22, MC23: a lens moved by hand is not where the keys put it, whatever
/// was known before, and Move Rig Here sends it back.
#[test]
fn a_stepped_lens_moved_by_hand_is_sent_back() {
    let (mut t, _) = opened(Lens {
        counted: true,
        ..Lens::default()
    });
    pull(&mut t, 0.0);
    t.tab(Tab::Moco);
    move_rig_here(&mut t);
    t.until("rig in position", |a| a.rig.settled());
    assert_eq!(focus(&t), Some("0%"));
    let step = camera::FocusDrive::Near(camera::FocusStep::Medium);
    t.app.cameras.drive_focus(step);
    t.until("the count lost", |a| {
        a.cameras.settings().get(Setting::Focus).is_none()
    });
    move_rig_here(&mut t);
    t.until("rig in position", |a| a.rig.settled());
    assert_eq!(focus(&t), Some("0%"));
    t.ok();
}

/// MC1, MC2: the timeline is empty until an axis is added, and the camera
/// is left as it is without one.
#[test]
fn nothing_is_on_the_timeline_until_an_axis_is_added() {
    let (mut t, lens) = connected();
    t.tab(Tab::Moco);
    assert!(t.visible("Add Axis"));
    assert!(t.project().axes().is_empty());
    t.click("Add Axis");
    t.click("Focus");
    assert_eq!(t.project().axes().len(), 1);
    assert_eq!(t.project().axes()[0].kind, project::AxisKind::Focus);
    // Capturing with no keys leaves the focus where it is.
    t.tab(Tab::Animation);
    t.capture();
    t.ok();
    assert_eq!(*lens.captured.lock().unwrap(), ["50%"]);
}

/// Clicks Move Rig Here once the tab offers it, a moment after the rig is
/// elsewhere (MC23).
fn move_rig_here(t: &mut TestApp) {
    let started = Instant::now();
    while !t.drawn.iter().any(|w| w.name == "Move Rig Here") {
        assert!(started.elapsed() < Duration::from_secs(10), "not offered");
        t.step(vec![]);
        std::thread::sleep(Duration::from_millis(2));
    }
    t.click("Move Rig Here");
}

/// MC5: moving the playhead never moves the rig; Move Rig Here does, and
/// the tab says once it is in position. The focus it sets is never saved
/// as the shot's (CT7).
#[test]
fn the_rig_moves_only_when_asked() {
    let (mut t, _) = connected();
    pull(&mut t, 0.2);
    t.tab(Tab::Moco);
    t.press(Key::End);
    t.step(vec![]);
    assert_eq!(focus(&t), Some("50%"), "the playhead alone moves nothing");
    move_rig_here(&mut t);
    assert_eq!(focus(&t), Some("100%"));
    assert!(!t.app.rig.settled(), "it takes time to settle");
    t.until("rig in position", |a| a.rig.settled());
    assert_eq!(t.app.rig.frame(), Some(3));
    let shot = t.project().shot(t.take.shot_id()).unwrap();
    assert_ne!(shot.camera().get(Setting::Focus), Some("100%"));
    t.ok();
}

/// MC10: focus is moved by hand from its lane, to the camera's next choice
/// when its choices are farther apart than the step, and keyed there.
#[test]
fn focus_is_moved_and_keyed_from_its_lane() {
    let (mut t, _) = connected();
    let axis = pull(&mut t, 0.0);
    t.tab(Tab::Moco);
    t.click("Focus · +10% focus");
    assert_eq!(focus(&t), Some("60%"));
    t.click("Focus · −1% focus");
    assert_eq!(focus(&t), Some("55%"));
    t.click("Focus · Set Key");
    let shot = t.project().shot(t.take.shot_id()).unwrap();
    assert_eq!(shot.moco().key(axis, 1).map(|key| key.value), Some(55.0));
    t.ok();
}

/// MC6: a preview sends the rig to each frame in turn, waits for it to
/// settle there, keeps a frame of live view, and then plays them.
#[test]
fn a_preview_waits_for_the_rig_at_every_frame() {
    let (mut t, _) = connected();
    pull(&mut t, 0.1);
    t.tab(Tab::Moco);
    let started = Instant::now();
    t.click("Record Current Move");
    t.until("preview taken", |a| {
        a.moco.preview_progress() == Some((3, 3))
    });
    // Three frames, each waiting for the rig to settle: at least the two
    // moves after the first.
    assert!(started.elapsed() >= Duration::from_millis(200));
    assert_eq!(focus(&t), Some("100%"));
    assert!(t.visible("Stop") || t.visible("Play"));
    t.click("Loop Preview");
    assert!(t.visible("Stop Loop"));
    t.click("Stop Loop");
    assert!(t.visible("Loop Preview"));
    assert_eq!(focus(&t), Some("100%"));
    t.ok();
}

/// MC6: a preview goes on while the window is not drawn, and a system that
/// says the window is hidden is asked to draw it, only until it is taken.
#[test]
fn a_preview_goes_on_out_of_view() {
    let (mut t, _) = connected();
    pull(&mut t, 0.1);
    t.tab(Tab::Moco);
    assert!(!t.step_unseen(true), "nothing to do");
    t.click("Record Current Move");
    assert!(t.app.moco.previewing());
    assert!(t.step_unseen(true));
    t.until_unseen("preview taken", |a| !a.moco.previewing());
    assert_eq!(t.app.moco.preview_progress(), Some((3, 3)));
    assert_eq!(t.app.moco.previewed(3), 3);
    assert!(!t.step_unseen(true), "nothing left to do");
    t.ok();
}

/// MC8, AT45: a series of captures goes on while the window is not drawn,
/// each frame once the rig is in position for it.
#[test]
fn a_series_goes_on_out_of_view() {
    let (mut t, lens) = connected();
    pull(&mut t, 0.1);
    t.step(vec![]);
    t.file(FileAction::Capture(3));
    t.step(vec![]);
    assert!(t.step_unseen(true));
    let take = t.take;
    t.until_unseen("the series", |a| {
        let take = a.project.as_ref().unwrap().take(take).unwrap();
        // Woken by the writer rather than by work left to do.
        take.frames().len() == 3 || !a.works_unseen()
    });
    t.until("the last frame written", |a| taken(a).len() == 3);
    assert_eq!(*lens.captured.lock().unwrap(), ["0%", "50%", "100%"]);
    t.ok();
}

/// F26: a capture counting down is taken while the window is not drawn.
#[test]
fn a_delayed_capture_is_taken_out_of_view() {
    let (mut t, lens) = connected();
    t.app.settings.change(|p| p.capture_delay = 1).unwrap();
    t.step(vec![]);
    t.press(Key::Enter);
    assert!(t.app.animation.counting_down());
    t.until_unseen("the capture", |a| !a.works_unseen());
    assert_eq!(lens.captured.lock().unwrap().len(), 1);
    t.until("the frame written", |a| taken(a).len() == 1);
    t.ok();
}

/// MC8: while a capture waits for the rig, the capture button says how
/// long it has left.
#[test]
fn a_capture_waiting_for_the_rig_says_so() {
    let (mut t, _) = connected();
    let axis = pull(&mut t, 0.0);
    t.capture();
    // The rig heads for frame 2's focus; the next capture waits for it.
    settle(&mut t, axis, 30.0);
    t.press(Key::Enter);
    t.step(vec![]);
    let waiting = |t: &TestApp| {
        t.drawn
            .iter()
            .any(|w| w.name.starts_with("Waiting for rig"))
    };
    assert!(
        waiting(&t),
        "{:?}",
        t.drawn.iter().map(|w| &w.name).collect::<Vec<_>>()
    );
    settle(&mut t, axis, 0.0);
    t.until("frame saved", |a| {
        a.project
            .as_ref()
            .unwrap()
            .take(a.project.as_ref().unwrap().active().unwrap())
            .unwrap()
            .frames()
            .len()
            == 2
    });
    t.step(vec![]);
    assert!(!waiting(&t));
    t.ok();
}

/// AT47: a frame is captured again in its place, with the rig back where
/// the keys put it on that frame, as one change that undo puts back.
#[test]
fn a_frame_is_replaced_with_the_rig_back_in_position() {
    let (mut t, lens) = connected();
    pull(&mut t, 0.0);
    for _ in 0..3 {
        t.capture();
    }
    assert_eq!(t.frames(), [1, 2, 3]);
    // The rig waits at frame 4's focus, after the pull.
    t.step(vec![]);
    assert_eq!(focus(&t), Some("100%"));

    // Frame 2 is picked and replaced: the rig goes back to its focus.
    t.press(Key::ArrowLeft);
    t.press(Key::ArrowLeft);
    t.press(Key::R);
    t.step(vec![]);
    assert_eq!(focus(&t), Some("50%"));
    assert!(t.visible("Replace 2"));
    t.press(Key::Enter);
    t.until("frame replaced", |a| {
        let p = a.project.as_ref().unwrap();
        p.take(p.active().unwrap()).unwrap().frames() == [1, 4, 3]
    });
    t.ok();
    assert_eq!(*lens.captured.lock().unwrap(), ["0%", "50%", "100%", "50%"]);
    // The capture point goes back to the end, and the rig with it.
    t.step(vec![]);
    t.step(vec![]);
    assert_eq!(focus(&t), Some("100%"));

    t.shortcut(Key::Z, Modifiers::COMMAND);
    assert_eq!(t.frames(), [1, 2, 3]);
    t.ok();
}

/// AT47: Escape in live view stops replacing a frame, and the next capture
/// goes at the end again.
#[test]
fn escape_stops_replacing_a_frame() {
    let (mut t, _) = connected();
    t.capture();
    t.capture();
    t.press(Key::ArrowLeft);
    t.press(Key::R);
    t.step(vec![]);
    assert!(t.visible("Replace 2"));
    t.press(Key::Escape);
    t.step(vec![]);
    assert!(t.visible("Capture"));
    t.capture();
    assert_eq!(t.frames().len(), 3);
    t.ok();
}

/// MC8: taking back a frame while the next waits for the rig leaves the rig
/// going to the frame that waits, not to and fro between the two.
#[test]
fn undoing_a_frame_does_not_pull_the_rig_from_the_next() {
    let (mut t, lens) = connected();
    let axis = pull(&mut t, 0.0);
    t.capture();
    t.capture();
    settle(&mut t, axis, 30.0);
    t.press(Key::Enter);
    assert!(t.app.held_capture.is_some());
    t.shortcut(Key::Z, Modifiers::COMMAND);
    assert_eq!(t.frames(), [1]);
    for _ in 0..5 {
        t.step(vec![]);
        assert_eq!(focus(&t), Some("100%"));
    }
    settle(&mut t, axis, 0.0);
    t.until("frame saved", |a| {
        let project = a.project.as_ref().unwrap();
        let take = project.active().unwrap();
        project.take(take).unwrap().frames().len() == 2
    });
    t.ok();
    assert_eq!(*lens.captured.lock().unwrap(), ["0%", "50%", "100%"]);
}

/// MC5: the time to settle starts once the camera has taken its focus, not
/// when it was asked to.
#[test]
fn the_rig_settles_from_when_the_camera_answers() {
    let slow = Duration::from_millis(300);
    let (mut t, _) = opened(Lens {
        slow,
        ..Lens::default()
    });
    pull(&mut t, 0.3);
    t.tab(Tab::Moco);
    t.press(Key::End);
    let started = Instant::now();
    move_rig_here(&mut t);
    t.until("rig in position", |a| a.rig.settled());
    let took = started.elapsed();
    assert!(took >= slow + Duration::from_millis(300), "{took:?}");
    t.ok();
}

/// AT47, M2: a frame picked to replace while another capture waits for the
/// rig can still be replaced once that one is taken.
#[test]
fn a_frame_replaced_while_another_waits_is_taken_after_it() {
    let (mut t, _) = connected();
    let axis = pull(&mut t, 0.0);
    t.capture();
    settle(&mut t, axis, 30.0);
    t.press(Key::Enter);
    assert!(t.app.held_capture.is_some());
    t.press(Key::ArrowLeft);
    t.press(Key::R);
    t.press(Key::Enter);
    assert!(t.app.held_capture.is_some());
    settle(&mut t, axis, 0.0);
    let frames = |a: &BrickApp| {
        let project = a.project.as_ref().unwrap();
        let take = project.take(project.active().unwrap()).unwrap();
        take.frames().to_vec()
    };
    t.until("the second frame", |a| frames(a).len() == 2);
    t.step(vec![]);
    assert!(t.visible("Replace 1"));
    t.press(Key::Enter);
    t.until("the first replaced", |a| frames(a) == [3, 2]);
    t.ok();
}

/// MC8: a frame the rig cannot be brought to is not captured, and a series
/// ends there rather than going on without the rig.
#[test]
fn a_capture_the_rig_cannot_reach_is_refused_and_stops_the_series() {
    let (mut t, lens) = connected();
    let shot = t.take.shot_id();
    let axis = t
        .edit()
        .add_axis(project::Axis {
            motor: Some(project::Motor::new("gone", 1)),
            ..project::Axis::new(project::AxisKind::Motor, "Slider".into())
        })
        .unwrap();
    let mut moco = project::ShotMoco::default();
    moco.set_key(
        axis,
        project::MocoKey {
            frame: 1,
            value: 10.0,
            fade: project::Fade::Linear,
        },
    );
    t.edit().set_moco(shot, moco).unwrap();
    t.step(vec![]);
    t.app.errors.clear();
    t.file(FileAction::Capture(3));
    t.until("the refusal", |a| !a.errors.is_empty());
    for _ in 0..10 {
        t.step(vec![]);
    }
    assert_eq!(t.app.errors.len(), 1, "{:?}", t.app.errors);
    let why = t!("error-moco-rig-blocked", frame = 1, why = "");
    assert!(t.app.errors[0].starts_with(&why), "{:?}", t.app.errors);
    assert!(t.app.held_capture.is_none());
    assert!(t.frames().is_empty());
    assert!(lens.captured.lock().unwrap().is_empty());
}

/// MC8: a rig that never gets into position is given up on after 45
/// seconds, without the frame.
#[test]
fn a_rig_not_in_position_after_45_seconds_leaves_the_frame_uncaptured() {
    let (mut t, lens) = connected();
    pull(&mut t, 30.0);
    t.press(Key::Enter);
    let mut waited = |seconds| {
        let since = Instant::now().checked_sub(Duration::from_secs(seconds));
        t.app.held_capture.as_mut().unwrap().since = since.unwrap();
        t.step(vec![]);
        t.app.held_capture.is_some()
    };
    assert!(waited(44));
    assert!(!waited(45));
    assert_eq!(
        t.app.errors,
        [t!("error-moco-rig-not-in-position", frame = 1)]
    );
    assert!(t.frames().is_empty());
    assert!(lens.captured.lock().unwrap().is_empty());
}

/// MC9: stopping the rig while a capture waits for it gives up the capture,
/// rather than send the rig on its way again.
#[test]
fn stopping_the_rig_gives_up_the_capture_waiting_for_it() {
    let (mut t, lens) = connected();
    pull(&mut t, 30.0);
    t.file(FileAction::Capture(3));
    t.step(vec![]);
    assert!(t.app.held_capture.is_some());
    t.tab(Tab::Moco);
    t.app.rig.stop();
    for _ in 0..5 {
        t.step(vec![]);
    }
    assert!(t.app.held_capture.is_none());
    assert!(t.app.pending.capture.is_none());
    assert_eq!(t.app.rig.frame(), None);
    assert!(lens.captured.lock().unwrap().is_empty());
    t.ok();
    // Asked again, it goes. It is there already, so only the key asks.
    t.press(Key::R);
    assert_eq!(t.app.rig.frame(), Some(1));
}

/// AT13, MC8: while a frame is being written, the next waits, so the rig is
/// sent to its frame before the camera takes it.
#[test]
fn a_capture_waits_for_the_frame_before_it_to_be_written() {
    let (mut t, lens) = connected();
    pull(&mut t, 0.0);
    t.capture();
    t.app.frame_replaces.push_back(None);
    t.press(Key::Enter);
    for _ in 0..5 {
        t.step(vec![]);
    }
    assert!(t.app.held_capture.is_some());
    assert_eq!(lens.captured.lock().unwrap().len(), 1);
    t.app.frame_replaces.clear();
    t.until("the second frame", |a| taken(a).len() == 2);
    assert_eq!(*lens.captured.lock().unwrap(), ["0%", "50%"]);
    t.ok();
}

/// CT5, MC8: a test shot taken while a frame waits for the rig does not
/// lose the frame.
#[test]
fn a_test_shot_does_not_lose_the_frame_waiting() {
    let (mut t, lens) = connected();
    let axis = pull(&mut t, 30.0);
    t.press(Key::Enter);
    assert!(t.app.held_capture.is_some());
    t.until(
        "the rig to settle",
        |a| matches!(a.rig.status(), crate::moco::RigStatus::Moving { left, total } if left < total),
    );
    // The rig is in position while the camera takes the test shot.
    settle(&mut t, axis, 0.0);
    t.app
        .cinematography_action(cinematography::Action::TestShot);
    t.app.release_capture();
    assert!(t.app.held_capture.is_some());
    t.until("the frame", |a| taken(a).len() == 1);
    assert_eq!(lens.captured.lock().unwrap().len(), 2);
    t.ok();
}

/// C19, CT7: a frame waiting for the rig is taken with its own shot's camera,
/// though another shot is made active meanwhile.
#[test]
fn a_frame_waiting_keeps_its_shots_camera() {
    let (mut t, _) = connected();
    let axis = pull(&mut t, 30.0);
    t.step(vec![]);
    let first = t.take;
    let upright = t.app.cameras.orientation();
    let turned = camera::Orientation {
        upside_down: true,
        ..upright
    };
    let project = t.edit();
    let second = project.add_shot(first.scene, "Second").unwrap();
    let other = project.add_take(second).unwrap();
    project.set_shot_orientation(second, turned).unwrap();
    t.press(Key::Enter);
    assert!(t.app.held_capture.is_some());
    t.edit().set_active(Some(other)).unwrap();
    t.step(vec![]);
    assert_eq!(t.app.cameras.orientation(), upright);
    settle(&mut t, axis, 0.0);
    t.until("the frame", |a| {
        let project = a.project.as_ref().unwrap();
        project.take(first).unwrap().frames().len() == 1
    });
    t.step(vec![]);
    assert_eq!(t.app.cameras.orientation(), turned);
    t.ok();
}

/// The Controllers dialog takes the keyboard: Escape closes it, and Delete
/// does not remove the key behind it.
#[test]
fn the_controllers_dialog_takes_the_keyboard() {
    let (mut t, _) = connected();
    let axis = pull(&mut t, 0.0);
    let shot = t.take.shot_id();
    t.app.tab = Tab::Moco;
    t.step(vec![]);
    t.app.moco.open_controllers(Some(axis), Some(1));
    t.step(vec![]);
    assert!(t.app.moco.dialog_open());
    t.press(Key::Delete);
    t.step(vec![]);
    assert!(
        t.project()
            .shot(shot)
            .unwrap()
            .moco()
            .key(axis, 1)
            .is_some()
    );
    t.press(Key::Escape);
    t.step(vec![]);
    assert!(!t.app.moco.dialog_open());
    t.ok();
}

#[test]
fn build_a_move_without_driving_the_lens() {
    let (mut t, _) = connected();
    t.tab(Tab::Moco);
    t.click("Add Focus");
    t.click("Set First Key");
    let end = 1 + t.project().frame_rate().fps();
    t.click(&t!("moco-second-key", frame = end));
    let axis = t.project().axes()[0].id;
    let keys = t
        .project()
        .shot(t.take.shot_id())
        .unwrap()
        .moco()
        .keys(axis);
    assert_eq!(keys.len(), 2);
    assert_eq!((keys[0].frame, keys[1].frame), (1, end));
    assert_eq!(keys[0].value, keys[1].value);
    assert!(t.visible("Record Current Move"));
    t.press(Key::ArrowRight);
    t.press(Key::K);
    t.step(vec![]);
    let moco = t.project().shot(t.take.shot_id()).unwrap().moco();
    assert!(moco.key(axis, end + 1).is_some());
    assert_eq!(t.app.rig.frame(), None);
    t.ok();
}

#[test]
fn record_only_the_selected_move() {
    let (mut t, _) = connected();
    let axis = pull(&mut t, 0.0);
    let shot = t.take.shot_id();
    let mut moco = t.project().shot(shot).unwrap().moco().clone();
    moco.set_key(
        axis,
        project::MocoKey {
            frame: 5,
            value: 25.0,
            fade: project::Fade::Linear,
        },
    );
    t.edit().set_moco(shot, moco).unwrap();
    t.tab(Tab::Moco);
    t.press(Key::End);
    t.click("Record Current Move");
    t.until("preview of frames 3 through 5", |a| {
        a.moco.preview_progress() == Some((3, 3))
    });
    assert_eq!(focus(&t), Some("25%"));
    t.ok();
}

/// Picks what Record records, from the menu beside it (MC6).
fn pick_recording(t: &mut TestApp, mode: &str) {
    t.click(&t!("moco-record-pick"));
    t.click(mode);
    t.step(vec![]);
}

/// MC6: the whole move is recorded from its first frame wherever the
/// playhead is, again even while it is up to date, and picking it from the
/// menu moves nothing.
#[test]
fn the_whole_move_is_recorded_again_from_the_start() {
    let (mut t, _) = connected();
    pull(&mut t, 0.0);
    t.tab(Tab::Moco);
    t.press(Key::End);
    pick_recording(&mut t, "Whole move");
    assert!(!t.visible("Whole move"), "the menu closed");
    assert!(!t.app.moco.previewing(), "nothing starts from the menu");
    assert_eq!(focus(&t), Some("50%"));
    for _ in 0..2 {
        t.click("Record Whole Move");
        assert!(t.app.moco.previewing());
        t.until("every frame taken", |a| {
            !a.moco.previewing() && a.moco.preview_progress() == Some((3, 3))
        });
        t.step(vec![]);
    }
    assert_eq!(t.app.moco.previewed(3), 3);
    t.ok();
}

/// MC6: a custom range starts as the current move, stays open in the menu
/// to be typed, and only its frames are recorded.
#[test]
fn a_custom_range_is_recorded() {
    let (mut t, _) = connected();
    pull(&mut t, 0.0);
    t.tab(Tab::Moco);
    pick_recording(&mut t, "Custom range");
    assert!(t.visible("Custom range"), "the menu stays open");
    assert!(t.visible("Record Frames 1–3"));
    // The first of the two fields at the right of its row.
    let item = t.button("Custom range").rect;
    let first = item.right_center() - egui::vec2(94.0, 0.0);
    t.click_at(first);
    t.shortcut(Key::A, Modifiers::COMMAND);
    t.step(vec![Event::Text("2".into())]);
    t.press(Key::Enter);
    t.step(vec![]);
    t.click("Record Frames 2–3");
    t.until("two frames taken", |a| {
        a.moco.preview_progress() == Some((2, 2))
    });
    assert_eq!(t.app.moco.previewed(3), 2);
    assert_eq!(focus(&t), Some("100%"));
    t.ok();
}

/// MC29: a draft takes some of the frames and plays as the whole move, and
/// recording those out of date fills in the rest.
#[test]
fn a_draft_is_recorded_and_filled_in() {
    let (mut t, _) = connected();
    pull(&mut t, 0.0);
    t.tab(Tab::Moco);
    pick_recording(&mut t, "Whole move");
    assert!(!t.app.moco.drafting());
    assert!(t.says("3 frames"));
    t.click("4th");
    t.step(vec![]);
    assert!(t.app.moco.drafting());
    assert!(t.says("2 frames"), "the line over Record is of the draft");
    t.click("Record Whole Move");
    t.step(vec![]);
    assert!(t.says("0 of 2"));
    assert!(t.says("About 1 s left") || t.says("About 2 s left"));
    t.until("both ends taken", |a| {
        a.moco.preview_progress() == Some((2, 2))
    });
    t.step(vec![]);
    assert_eq!(t.app.moco.previewed(3), 2);
    assert!(t.says("Draft of frames 1–3"));
    assert!(t.visible(&t!("moco-loop-preview")));

    pick_recording(&mut t, "Out-of-date frames");
    assert!(t.button(&t!("moco-record-stale")).disabled, "it is drafted");
    t.click(&t!("moco-draft-off"));
    t.step(vec![]);
    t.click(&t!("moco-record-stale"));
    t.until("the one between taken", |a| {
        a.moco.preview_progress() == Some((1, 1))
    });
    t.step(vec![]);
    assert_eq!(t.app.moco.previewed(3), 3);
    assert!(t.says("Frames 1–3 recorded"));
    t.ok();
}

/// Turns the rig following changes to the keys on or off (MC18).
fn follow(t: &mut TestApp, on: bool) {
    let mut remembered = t.app.settings.moco();
    remembered.follow = on;
    t.app.settings.set_moco(remembered).unwrap();
}

/// MC4, MC18: with Rig follows off, changing keys leaves the rig alone.
#[test]
fn fine_adjustments_edit_the_timeline_without_driving_focus() {
    let (mut t, _) = connected();
    let axis = pull(&mut t, 0.0);
    follow(&mut t, false);
    let shot = t.take.shot_id();
    let key = |t: &TestApp, frame| {
        t.project()
            .shot(shot)
            .unwrap()
            .moco()
            .key(axis, frame)
            .copied()
    };
    t.tab(Tab::Moco);
    assert!(t.button("−").disabled);
    t.click("+");
    let first = key(&t, 1).unwrap();
    assert_eq!(first.value, 1.0);
    assert_eq!(first.fade, project::Fade::Linear);
    t.click("−");
    assert_eq!(key(&t, 1).unwrap().value, 0.0);
    t.press(Key::ArrowRight);
    t.press(Key::ArrowUp);
    assert_eq!(key(&t, 2).unwrap().value, 51.0);
    t.press(Key::ArrowDown);
    assert_eq!(key(&t, 2).unwrap().value, 50.0);
    t.shortcut(Key::Z, Modifiers::COMMAND);
    assert_eq!(key(&t, 2).unwrap().value, 51.0);
    t.shortcut(Key::Z, Modifiers::COMMAND);
    assert!(key(&t, 2).is_none());
    t.press(Key::End);
    t.press(Key::ArrowUp);
    assert_eq!(key(&t, 3).unwrap().value, 100.0);
    assert!(t.button("+").disabled);
    assert_eq!(t.app.rig.frame(), None);
    assert_eq!(focus(&t), Some("50%"));
    t.ok();
}

/// MC18: changing keys moves the rig to the playhead's frame, so live view
/// shows it, as undoing does. Scrubbing, playing, and adding a key there do
/// not, and nothing does while it is off.
#[test]
fn the_rig_follows_changes_to_the_keys() {
    let (mut t, _) = connected();
    let axis = pull(&mut t, 0.0);
    let still = |t: &mut TestApp, at: &str| {
        for _ in 0..15 {
            t.step(vec![]);
            thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(focus(t), Some(at));
    };
    let goes = |t: &mut TestApp, at: &'static str| {
        t.until(at, move |a| {
            a.cameras.settings().get(Setting::Focus) == Some(at)
        });
    };
    t.tab(Tab::Moco);
    t.press(Key::ArrowRight);
    t.press(Key::K);
    t.press(Key::End);
    t.press(Key::Home);
    t.press(Key::Space);
    still(&mut t, "50%");
    assert_eq!(
        t.app.rig.frame(),
        None,
        "scrubbing and playing move nothing"
    );
    t.press(Key::Home);

    // An arrow held drives the lens before it is let go.
    let up = |pressed, repeat| Event::Key {
        key: Key::ArrowUp,
        physical_key: Some(Key::ArrowUp),
        pressed,
        repeat,
        modifiers: Modifiers::NONE,
    };
    t.step(vec![up(true, false)]);
    for _ in 0..19 {
        t.step(vec![up(true, true)]);
    }
    goes(&mut t, "20%");
    let shot = t.take.shot_id();
    let value = |t: &TestApp| {
        let moco = t.project().shot(shot).unwrap().moco();
        moco.key(axis, 1).unwrap().value
    };
    assert_eq!(value(&t), 0.0, "nothing is saved while it is held");
    t.step(vec![up(false, false)]);
    assert_eq!(t.app.rig.frame(), Some(1));
    t.shortcut(Key::Z, Modifiers::COMMAND);
    goes(&mut t, "0%");
    t.shortcut(Key::Z, Modifiers::COMMAND | Modifiers::SHIFT);
    goes(&mut t, "20%");

    // Off, it stays, and turning it on again moves nothing by itself.
    t.click("Rig follows");
    assert!(!t.app.settings.moco().follow);
    t.shortcut(Key::Z, Modifiers::COMMAND);
    still(&mut t, "20%");
    t.click("Rig follows");
    still(&mut t, "20%");
    assert!(t.app.settings.moco().follow);

    // The shortcut sends it to the playhead whether it follows or not.
    t.press(Key::End);
    t.press(Key::R);
    goes(&mut t, "100%");
    t.ok();
}

/// MC18: moving focus from its lane changes its key at the playhead while
/// the rig follows, and adds none on a frame without one.
#[test]
fn moving_focus_from_its_lane_changes_its_key() {
    let (mut t, _) = connected();
    let axis = pull(&mut t, 0.0);
    let shot = t.take.shot_id();
    let moco = |t: &TestApp| t.project().shot(shot).unwrap().moco().clone();
    let step = format!("Focus · {}", t!("moco-focus-step", by = "+10"));
    t.tab(Tab::Moco);
    t.press(Key::Home);
    t.press(Key::R);
    t.until("the key's focus", |a| {
        a.cameras.settings().get(Setting::Focus) == Some("0%")
    });
    t.step(vec![]);
    t.click(&step);
    t.until("the step", |a| {
        a.cameras.settings().get(Setting::Focus) == Some("10%")
    });
    assert_eq!(moco(&t).key(axis, 1).unwrap().value, 10.0);
    t.press(Key::ArrowRight);
    let before = moco(&t);
    assert!(before.key(axis, 2).is_none());
    t.click(&step);
    t.until("the second step", |a| {
        a.cameras.settings().get(Setting::Focus) == Some("20%")
    });
    assert_eq!(moco(&t), before);
    t.ok();
}

/// MC18: a focus the camera refuses as the rig follows the keys is said
/// where the tab says where the rig is, not in an error for every change.
#[test]
fn a_refused_focus_is_no_error_while_following() {
    let (mut t, _) = opened(Lens {
        refuses: true,
        ..Lens::default()
    });
    pull(&mut t, 0.0);
    t.until("the focus refused", |a| a.rig.blocked().is_some());
    t.app.errors.clear();
    t.tab(Tab::Moco);
    for _ in 0..8 {
        t.press(Key::ArrowUp);
        t.step(vec![]);
        thread::sleep(Duration::from_millis(20));
    }
    t.until("the focus refused", |a| a.rig.blocked().is_some());
    assert!(t.app.errors.is_empty(), "{:?}", t.app.errors);
}

/// MC18, MC8: a frame being captured keeps the rig, and a key changed
/// meanwhile is followed only once it is taken.
#[test]
fn a_capture_keeps_the_rig_from_following() {
    let (mut t, lens) = connected();
    let axis = pull(&mut t, 0.0);
    t.until("the first frame's focus", |a| {
        a.cameras.settings().get(Setting::Focus) == Some("0%")
    });
    // The next frame waits for the rig, at 50%.
    t.capture();
    settle(&mut t, axis, 30.0);
    t.press(Key::Enter);
    t.step(vec![]);
    assert!(t.app.held_capture.is_some());
    t.app.tab = Tab::Moco;
    t.step(vec![]);
    let up = |pressed, repeat| Event::Key {
        key: Key::ArrowUp,
        physical_key: Some(Key::ArrowUp),
        pressed,
        repeat,
        modifiers: Modifiers::NONE,
    };
    t.step(vec![up(true, false)]);
    for _ in 0..19 {
        t.step(vec![up(true, true)]);
    }
    t.step(vec![up(false, false)]);
    // The capture goes by the keys as they are now, not by the playhead's
    // frame.
    assert!(t.app.held_capture.is_some());
    assert_eq!(focus(&t), Some("60%"));
    settle(&mut t, axis, 0.0);
    t.until("the frame taken", |a| {
        a.held_capture.is_none() && a.pending.capture.is_none()
    });
    let captured = lens.captured.lock().unwrap().clone();
    assert_eq!(captured.last().map(String::as_str), Some("60%"));
    t.until("the rig to follow", |a| {
        a.cameras.settings().get(Setting::Focus) == Some("20%")
    });
    t.ok();
}

/// MC4, MC7: holding an arrow is one change, saved once it is let go, or
/// before the next command.
#[test]
fn holding_an_arrow_is_one_change() {
    let (mut t, _) = connected();
    let axis = pull(&mut t, 0.0);
    let shot = t.take.shot_id();
    let value = |t: &TestApp| {
        let moco = t.project().shot(shot).unwrap().moco();
        moco.key(axis, 1).unwrap().value
    };
    let up = |pressed, repeat| Event::Key {
        key: Key::ArrowUp,
        physical_key: Some(Key::ArrowUp),
        pressed,
        repeat,
        modifiers: Modifiers::NONE,
    };
    t.tab(Tab::Moco);
    t.step(vec![up(true, false)]);
    for _ in 0..19 {
        t.step(vec![up(true, true)]);
    }
    assert_eq!(value(&t), 0.0, "nothing is saved while it is held");
    t.step(vec![up(false, false)]);
    assert_eq!(value(&t), 20.0);
    t.shortcut(Key::Z, Modifiers::COMMAND);
    assert_eq!(value(&t), 0.0);

    // Several repeats in one pass all count, and undoing while it is held
    // takes back the whole of it.
    t.step(vec![up(true, false), up(true, true), up(true, true)]);
    t.key(Key::ArrowRight, Modifiers::NONE, true);
    assert_eq!(value(&t), 3.0);
    t.key(Key::ArrowRight, Modifiers::NONE, false);
    t.step(vec![up(false, false)]);
    t.shortcut(Key::Z, Modifiers::COMMAND);
    assert_eq!(value(&t), 0.0);
    t.ok();
}

/// MC4: keys can be tapped in as the timeline plays.
#[test]
fn a_key_added_while_playing_leaves_it_playing() {
    let (mut t, _) = connected();
    let axis = pull(&mut t, 0.0);
    let shot = t.take.shot_id();
    let mut moco = t.project().shot(shot).unwrap().moco().clone();
    moco.set_key(
        axis,
        project::MocoKey {
            frame: 5000,
            value: 0.0,
            fade: project::Fade::Linear,
        },
    );
    t.edit().set_moco(shot, moco).unwrap();
    t.tab(Tab::Moco);
    for _ in 0..3 {
        t.press(Key::ArrowRight);
    }
    t.press(Key::Space);
    assert!(t.app.moco.playing());
    t.press(Key::K);
    assert!(t.app.moco.playing());
    let moco = t.project().shot(shot).unwrap().moco();
    assert_eq!(moco.keys(axis).len(), 4);
    t.ok();
}

/// MC6: the move nearest the playhead can be recorded from past its end.
#[test]
fn a_move_is_recorded_from_past_its_end() {
    let (mut t, _) = connected();
    pull(&mut t, 0.0);
    t.tab(Tab::Moco);
    t.press(Key::End);
    t.press(Key::ArrowRight);
    t.press(Key::ArrowRight);
    t.click("Record Current Move");
    t.until("the preview", |a| a.moco.preview_progress() == Some((3, 3)));
    t.ok();
}

/// MC19: changing a key leaves only the frames it moves the rig on out of
/// date, undoing it makes them up to date again, and only they are recorded
/// when that is picked.
#[test]
fn only_the_frames_out_of_date_are_taken_again() {
    let (mut t, _) = connected();
    let axis = pull(&mut t, 0.0);
    let shot = t.take.shot_id();
    let update = t!("moco-record-stale");
    t.tab(Tab::Moco);
    pick_recording(&mut t, "Out-of-date frames");
    assert_eq!(t.app.moco.previewed(3), 0);
    t.click(&update);
    t.until("every frame taken", |a| a.moco.previewed(3) == 3);
    t.step(vec![]);
    assert!(t.button(&update).disabled, "there is nothing to take");

    t.press(Key::End);
    t.press(Key::ArrowDown);
    let moco = t.project().shot(shot).unwrap().moco();
    assert_eq!(moco.key(axis, 3).unwrap().value, 99.0);
    t.step(vec![]);
    assert_eq!(t.app.moco.previewed(3), 1, "frame 1 is where it was");
    t.shortcut(Key::Z, Modifiers::COMMAND);
    t.step(vec![]);
    assert_eq!(t.app.moco.previewed(3), 3);

    t.press(Key::ArrowDown);
    t.step(vec![]);
    t.click(&update);
    t.until("the two taken again", |a| {
        a.moco.preview_progress() == Some((2, 2))
    });
    assert_eq!(t.app.moco.previewed(3), 3);
    t.ok();
}

/// MC6: nothing changes the keys a preview is recording.
#[test]
fn keys_are_kept_while_a_preview_records() {
    let (mut t, _) = connected();
    let axis = pull(&mut t, 30.0);
    let shot = t.take.shot_id();
    t.tab(Tab::Moco);
    t.press(Key::ArrowUp);
    let before = t.project().shot(shot).unwrap().moco().clone();
    assert_eq!(before.key(axis, 1).unwrap().value, 1.0);
    t.click("Record Current Move");
    assert!(t.app.moco.previewing());
    for key in [Key::Delete, Key::K, Key::ArrowUp, Key::ArrowDown] {
        t.press(key);
    }
    t.shortcut(Key::Z, Modifiers::COMMAND);
    assert!(t.app.moco.previewing());
    assert_eq!(t.project().shot(shot).unwrap().moco(), &before);
    assert!(t.button(&t!("remove-key")).disabled);
    t.click(&t!("moco-preview-stop"));
    t.press(Key::Delete);
    let moco = t.project().shot(shot).unwrap().moco();
    assert!(moco.key(axis, 1).is_none());
    t.ok();
}

/// MC6, MC9: a keyed motor that cannot be moved would stop the recording,
/// so it is not offered, though the focus could be recorded.
#[test]
fn a_move_with_a_motor_offline_is_not_recorded() {
    let (mut t, _) = connected();
    pull(&mut t, 0.0);
    let shot = t.take.shot_id();
    let motor = project::Axis {
        motor: Some(project::Motor {
            controller: "gone".into(),
            axis: 1,
            min: -100.0,
            max: 100.0,
        }),
        ..project::Axis::new(project::AxisKind::Motor, "Pan".into())
    };
    let motor = t.edit().add_axis(motor).unwrap();
    t.tab(Tab::Moco);
    assert!(!t.button("Record Current Move").disabled);
    let mut moco = t.project().shot(shot).unwrap().moco().clone();
    moco.set_key(
        motor,
        project::MocoKey {
            frame: 1,
            value: 0.0,
            fade: project::Fade::Linear,
        },
    );
    t.edit().set_moco(shot, moco).unwrap();
    t.step(vec![]);
    t.step(vec![]);
    assert!(t.button("Record Current Move").disabled);
}

/// A window with a simulated controller connected, if it is built.
fn with_rig() -> Option<TestApp> {
    let controller = brick_moco::simulator::controller()?;
    let mut t = TestApp::new();
    t.app.rig = Rig::with_controller(controller);
    t.until("the controller", BrickApp::rig_connected);
    t.step(vec![]);
    t.step(vec![]);
    Some(t)
}

/// Sends the rig far away and waits for it to be on its way.
fn send_away(t: &mut TestApp) {
    let controller = t.app.rig.controllers_mut().all_mut().next().unwrap();
    controller.move_to(std::collections::BTreeMap::from([(1, 500_000)]));
    t.until("the rig to move", |a| !resting(a));
}

fn resting(app: &BrickApp) -> bool {
    app.rig
        .controllers()
        .all()
        .all(|c| c.snapshot().motion == brick_moco::protocol::Motion::Idle)
}

/// MC16: the button stops the rig as it is pressed, on every tab and over a
/// dialog, and the rig is held until resumed.
#[test]
fn the_emergency_stop_works_everywhere() {
    let Some(mut t) = with_rig() else {
        return;
    };
    let mut place = None;
    for tab in Tab::ALL {
        t.tab(tab);
        let at = t.button("E-Stop").rect;
        assert_eq!(*place.get_or_insert(at), at, "{tab:?}");
        send_away(&mut t);
        // Settings covers the window with a dialog.
        t.file(FileAction::Settings);
        t.step(vec![]);
        t.step(vec![]);
        assert!(t.app.dialog_open());
        // Pressed, and not let go.
        t.step(vec![Event::PointerMoved(at.center())]);
        t.step(vec![Event::PointerButton {
            pos: at.center(),
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        }]);
        assert!(t.app.rig.emergency(), "{tab:?}");
        t.until("the rig to rest", resting);
        t.step(vec![Event::PointerButton {
            pos: at.center(),
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        }]);
        assert!(t.app.dialog_open(), "the dialog stays");
        t.app.app_settings = None;
        t.step(vec![]);
        t.click("Resume Rig");
        assert!(!t.app.rig.emergency());
        t.step(vec![]);
        assert!(!t.visible("Resume Rig"));
        assert!(resting(&t.app));
    }
}

/// MC16: either shortcut stops the rig, also from a dialog, and does
/// nothing without a rig.
#[test]
fn the_emergency_stops_shortcuts_work_in_dialogs() {
    let mut t = TestApp::new();
    t.press(Key::F12);
    assert!(!t.app.rig.emergency());
    assert!(!t.visible("E-Stop"));
    let Some(mut t) = with_rig() else {
        return;
    };
    for (key, modifiers) in [
        (Key::F12, Modifiers::NONE),
        (Key::Period, Modifiers::COMMAND),
    ] {
        t.file(FileAction::Settings);
        t.step(vec![]);
        send_away(&mut t);
        t.shortcut(key, modifiers);
        assert!(t.app.rig.emergency(), "{key:?}");
        t.until("the rig to rest", resting);
        t.app.app_settings = None;
        t.app.rig.resume();
    }
}

/// CL4: a linked pad's emergency stop stops the rig without the keyboard.
#[test]
fn a_linked_pad_stops_the_rig_without_the_keyboard() {
    let Some(mut t) = with_rig() else {
        return;
    };
    send_away(&mut t);
    t.app
        .pad
        .say(brick_pad_link::Event::Action(brick_pad_link::Action {
            number: 0x08,
            pressed: true,
        }));
    let mut input = egui::RawInput {
        focused: false,
        ..Default::default()
    };
    let ctx = t.app.ctx.clone();
    eframe::App::raw_input_hook(&mut t.app, &ctx, &mut input);
    t.step(vec![]);
    assert!(t.app.rig.emergency());
    t.until("the rig to rest", resting);
}

/// Where the rig's first motor is, once its Home is where it starts.
fn first_motor(app: &BrickApp) -> Option<i64> {
    let snapshot = app.rig.controllers().all().next()?.snapshot();
    snapshot.positions.get(&1).copied()
}

/// A rig whose first motor was called home at 0 and then sent to `at`.
fn away_from_home(at: i64) -> Option<TestApp> {
    let mut t = with_rig()?;
    let controller = t.app.rig.controllers().all().next().unwrap();
    controller.set_home(std::iter::once(1));
    t.until("the home", |a| {
        let snapshot = a.rig.controllers().all().next().unwrap().snapshot();
        snapshot.home.get(&1) == Some(&0)
    });
    if at != 0 {
        let controller = t.app.rig.controllers_mut().all_mut().next().unwrap();
        controller.move_to(std::collections::BTreeMap::from([(1, at)]));
        t.until("the rig away", |a| resting(a) && first_motor(a) == Some(at));
    }
    Some(t)
}

/// Asks the window to close, and gives the dialog, if any, time to show.
fn close(t: &mut TestApp) {
    t.close = true;
    t.step(vec![]);
    t.step(vec![]);
}

/// MC21: a rig at Home, one never given a Home, and no rig at all close
/// without a question.
#[test]
fn closing_with_the_rig_at_home_asks_nothing() {
    let mut t = TestApp::new();
    close(&mut t);
    assert!(t.closed);
    let Some(mut t) = away_from_home(0) else {
        return;
    };
    t.file(FileAction::Quit);
    t.step(vec![]);
    t.step(vec![]);
    assert!(t.closed);
}

/// MC21: closing with a motor away from Home asks first, also with the
/// Animation tab leading the rig, and Return Home and Close closes the
/// program once the motor is there.
#[test]
fn closing_returns_the_rig_to_home_first() {
    let Some(mut t) = away_from_home(400) else {
        return;
    };
    close(&mut t);
    assert!(!t.closed);
    assert!(t.says(&t!("moco-leave-title")));
    // Canceled, nothing moves and the program goes on.
    t.click("Cancel");
    assert!(t.app.leaving.is_none());
    assert_eq!(first_motor(&t.app), Some(400));

    // The Animation tab would send the motor to its key.
    let shot = t.take.shot_id();
    let controller = t.app.rig.controllers_mut().all_mut().next().unwrap();
    controller.setup(vec!["config name=sim".into()]);
    t.until("the name", |a| a.rig.controller("sim").is_ok());
    let axis = project::Axis {
        settle: 0.0,
        motor: Some(project::Motor::new("sim", 1)),
        ..project::Axis::new(project::AxisKind::Motor, "Pan".into())
    };
    let axis = t.edit().add_axis(axis).unwrap();
    let mut moco = project::ShotMoco::default();
    let (frame, value, fade) = (1, 400.0, project::Fade::Linear);
    moco.set_key(axis, project::MocoKey { frame, value, fade });
    t.edit().set_moco(shot, moco).unwrap();
    t.step(vec![]);

    close(&mut t);
    t.click("Return Home and Close");
    let started = Instant::now();
    while !t.closed {
        assert!(started.elapsed() < Duration::from_secs(10), "never closed");
        t.step(vec![]);
        thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(first_motor(&t.app), Some(0));
    t.ok();
}

/// MC21: Close Anyway closes at once and moves nothing.
#[test]
fn closing_anyway_leaves_the_rig_where_it_is() {
    let Some(mut t) = away_from_home(400) else {
        return;
    };
    close(&mut t);
    // Asked to close again, it still asks.
    close(&mut t);
    assert!(!t.closed);
    t.click("Close Anyway");
    t.step(vec![]);
    assert!(t.closed);
    assert_eq!(first_motor(&t.app), Some(400));
}

/// MC21: an emergency stop on the way home keeps the program open, and the
/// rig is not sent again while it is held.
#[test]
fn an_emergency_stop_on_the_way_home_keeps_the_program_open() {
    let Some(mut t) = away_from_home(400) else {
        return;
    };
    send_away(&mut t);
    close(&mut t);
    t.click("Return Home and Close");
    t.until("the way home", |a| !resting(a));
    t.press(Key::F12);
    t.until("the rig to rest", resting);
    t.until("the question", |a| {
        matches!(a.leaving, Some(Leaving::Asking(Some(_))))
    });
    t.step(vec![]);
    assert!(!t.closed);
    assert!(t.button("Return Home and Close").disabled);
    t.click("Cancel");
    assert!(t.app.leaving.is_none());
}

/// MC16: a capture waiting for the rig is given up, and its series ends.
#[test]
fn an_emergency_stop_gives_up_the_capture_waiting() {
    let (mut t, lens) = connected();
    pull(&mut t, 30.0);
    t.file(FileAction::Capture(3));
    t.step(vec![]);
    assert!(t.app.held_capture.is_some());
    t.app.emergency_stop();
    for _ in 0..5 {
        t.step(vec![]);
    }
    assert!(t.app.held_capture.is_none());
    assert!(t.app.pending.capture.is_none());
    assert!(lens.captured.lock().unwrap().is_empty());
}

/// MC16: while the rig moves, the status bar keeps the film's stats and the
/// emergency stop its place.
#[test]
fn the_status_bar_stays_as_it_is_while_the_rig_moves() {
    let Some(mut t) = with_rig() else {
        return;
    };
    t.tab(Tab::Direct);
    let at = t.button("E-Stop").rect;
    let place = t.app.estop_place;
    assert!(t.says("Frame rate"));
    send_away(&mut t);
    t.until("the rig to move", |app| app.rig_move_left().is_some());
    t.step(vec![]);
    assert!(t.says("Frame rate"));
    assert_eq!(t.button("E-Stop").rect, at);
    assert_eq!(t.app.estop_place, place);
    t.press(Key::F12);
    t.until("the rig to rest", resting);
}

/// MC3: axes' lanes are dragged into another order by their headers, which
/// the project keeps.
#[test]
fn lanes_are_dragged_into_another_order() {
    let mut t = TestApp::new();
    let axes = [("Pan", 1), ("Tilt", 2), ("Slide", 3)];
    for (name, motor) in axes {
        let mut axis = project::Axis::new(project::AxisKind::Motor, name.into());
        axis.motor = Some(project::Motor::new("rig", motor));
        t.edit().add_axis(axis).unwrap();
    }
    t.tab(Tab::Moco);
    let names = |t: &TestApp| -> Vec<String> {
        let axes = t.project().axes().iter();
        axes.map(|axis| axis.name.clone()).collect()
    };
    let hint = t!("moco-header-hint");
    t.drag_header(&hint, (0, 2), true);
    assert_eq!(names(&t), ["Pan", "Tilt", "Slide"]);
    t.drag_header(&hint, (0, 2), false);
    assert_eq!(names(&t), ["Tilt", "Slide", "Pan"]);
    t.drag_header(&hint, (1, 0), false);
    assert_eq!(names(&t), ["Slide", "Tilt", "Pan"]);
    t.reopen();
    assert_eq!(names(&t), ["Slide", "Tilt", "Pan"]);
}

/// MC24, MC25: the keys of several axes are moved, stretched, reversed, and
/// removed together, each as one change, wherever the playhead is.
#[test]
fn several_keys_are_changed_as_one() {
    let mut t = TestApp::new();
    let shot = t.take.shot_id();
    let mut moco = project::ShotMoco::default();
    for (motor, name) in [(1, "Pan"), (2, "Tilt")] {
        let mut axis = project::Axis::new(project::AxisKind::Motor, name.into());
        axis.motor = Some(project::Motor::new("rig", motor));
        let axis = t.edit().add_axis(axis).unwrap();
        for (frame, value) in [(1, 0.0), (11, 1000.0)] {
            let fade = project::Fade::Linear;
            moco.set_key(axis, project::MocoKey { frame, value, fade });
        }
    }
    t.edit().set_moco(shot, moco).unwrap();
    let keys = |t: &TestApp| -> Vec<(u32, u32, f32)> {
        let moco = t.project().shot(shot).unwrap().moco();
        let keys = moco.tracks.iter().flat_map(|track| {
            let keys = track.keys.iter();
            keys.map(|key| (track.axis, key.frame, key.value))
        });
        keys.collect()
    };
    let start = keys(&t);
    let (pan, tilt) = (start[0].0, start[2].0);
    t.tab(Tab::Moco);
    t.shortcut(Key::A, Modifiers::COMMAND);
    t.step(vec![]);
    assert!(t.says(&t!("moco-keys-section", count = 4, axes = 2).to_uppercase()));

    // A drag to the right, a little up, only moves them along.
    let from = t.moco_key(11, 1);
    t.drag((from, from + egui::vec2(60.0, -9.0)), true);
    assert_eq!(keys(&t), start, "canceled");
    t.drag((from, from + egui::vec2(60.0, -9.0)), false);
    let moved = keys(&t);
    let by = moved[0].1 - 1;
    assert!(by > 0);
    let along: Vec<_> = start.iter().map(|&(a, f, v)| (a, f + by, v)).collect();
    assert_eq!(moved, along);
    t.shortcut(Key::Z, Modifiers::COMMAND);
    assert_eq!(keys(&t), start);

    // The last frame, typed at the right of the details, stretches the move.
    t.shortcut(Key::A, Modifiers::COMMAND);
    t.step(vec![]);
    let fields = t
        .inputs
        .iter()
        .filter(|(role, _)| *role == Role::SpinButton);
    let last = fields.map(|(_, at)| *at).max_by(|a, b| a.x.total_cmp(&b.x));
    t.click_at(last.unwrap());
    t.shortcut(Key::A, Modifiers::COMMAND);
    t.step(vec![Event::Text("21".into())]);
    assert_eq!(keys(&t), start, "until it is entered");
    t.press(Key::Enter);
    t.step(vec![]);
    let last: Vec<u32> = keys(&t).iter().map(|key| key.1).collect();
    assert_eq!(last, [1, 21, 1, 21]);
    t.shortcut(Key::Z, Modifiers::COMMAND);
    assert_eq!(keys(&t), start);

    // Up and Down, and Alt with an arrow, change them all.
    t.shortcut(Key::A, Modifiers::COMMAND);
    t.press(Key::ArrowUp);
    t.shortcut(Key::ArrowRight, Modifiers::ALT);
    t.step(vec![]);
    let stepped = [
        (pan, 2, 1.0),
        (pan, 12, 1001.0),
        (tilt, 2, 1.0),
        (tilt, 12, 1001.0),
    ];
    assert_eq!(keys(&t), stepped);
    t.click(&t!("moco-reverse"));
    let reversed = [
        (pan, 2, 1001.0),
        (pan, 12, 1.0),
        (tilt, 2, 1001.0),
        (tilt, 12, 1.0),
    ];
    assert_eq!(keys(&t), reversed);

    // Cut, and pasted at the playhead in the place of what was there.
    t.step(vec![Event::Copy]);
    t.step(vec![]);
    let text = t.app.moco.copied().unwrap().to_owned();
    t.step(vec![Event::Cut]);
    assert!(keys(&t).is_empty());
    t.press(Key::Home);
    t.step(vec![Event::Paste(text)]);
    let pasted = [
        (pan, 1, 1001.0),
        (pan, 11, 1.0),
        (tilt, 1, 1001.0),
        (tilt, 11, 1.0),
    ];
    assert_eq!(keys(&t), pasted);
    t.press(Key::Delete);
    assert!(keys(&t).is_empty());
    t.shortcut(Key::Z, Modifiers::COMMAND);
    assert_eq!(keys(&t), pasted);
    t.ok();
}

/// MC24, MC27: a box selects the keys in it, and a lane's menu puts frames in
/// on every axis from the frame clicked.
#[test]
fn a_box_selects_keys_and_a_lanes_menu_makes_room() {
    let mut t = TestApp::new();
    let axis = pull(&mut t, 0.0);
    let shot = t.take.shot_id();
    let frames = |t: &TestApp| -> Vec<u32> {
        let moco = t.project().shot(shot).unwrap().moco();
        moco.keys(axis).iter().map(|key| key.frame).collect()
    };
    t.tab(Tab::Moco);
    let (first, last) = (t.moco_key(1, 0), t.moco_key(3, 0));
    let corner = egui::pos2(last.x + 40.0, first.y + 5.0);
    t.drag((corner, egui::pos2(first.x - 5.0, last.y - 5.0)), false);
    t.step(vec![]);
    assert!(t.says(&t!("moco-keys-section", count = 2, axes = 1).to_uppercase()));
    assert_eq!(frames(&t), [1, 3]);

    let middle = egui::pos2(first.x.midpoint(last.x), first.y);
    t.step(vec![Event::PointerMoved(middle)]);
    for pressed in [true, false] {
        t.step(vec![Event::PointerButton {
            pos: middle,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::NONE,
        }]);
    }
    t.click(&t!("moco-room-insert"));
    assert_eq!(frames(&t), [1, 4]);
    t.ok();
}

/// MC28: a move past a motor's limits says so before it is run, on the
/// frames it is past them, and only those cannot be recorded; the rest says
/// how long it takes.
#[test]
fn a_move_past_a_limit_is_known_before_it_is_recorded() {
    let Some(controller) = brick_moco::simulator::controller() else {
        return;
    };
    let (mut t, _) = connected();
    t.app.rig = Rig::with_controller(controller);
    t.until("the controller", BrickApp::rig_connected);
    let configure = |t: &mut TestApp, lines: &[&str]| {
        let controller = t.app.rig.controllers_mut().all_mut().next().unwrap();
        let id = controller.setup(lines.iter().map(|&l| l.to_owned()).collect());
        t.until("the settings", |a| {
            let controller = a.rig.controllers().all().next().unwrap();
            controller.setup_state(id) == Some(brick_moco::SetupState::Done)
        });
        t.step(vec![]);
    };
    configure(&mut t, &["config name=rig", "config 1 max=200"]);
    let pan = project::Axis {
        motor: Some(project::Motor::new("rig", 1)),
        settle: 0.0,
        ..project::Axis::new(project::AxisKind::Motor, "Pan".into())
    };
    let pan = t.edit().add_axis(pan).unwrap();
    let mut moco = project::ShotMoco::default();
    for (frame, value) in [(1, 0.0), (11, 400.0)] {
        let fade = project::Fade::Linear;
        moco.set_key(pan, project::MocoKey { frame, value, fade });
    }
    let shot = t.take.shot_id();
    t.edit().set_moco(shot, moco).unwrap();
    t.tab(Tab::Moco);
    t.step(vec![]);
    let hover = |t: &mut TestApp, at: egui::Pos2| {
        t.step(vec![Event::PointerMoved(at)]);
        for _ in 0..60 {
            t.step(vec![]);
        }
    };

    // Frame 6 is on the limit.
    let record = t.button("Record Current Move");
    assert!(record.disabled);
    let at = record.rect.center();
    hover(&mut t, at);
    let why = t!("moco-record-past", name = "Pan", count = 5, frames = "7–11");
    assert!(t.says(&why), "{why}");
    assert!(!t.says("About"));

    // The frames before it can be recorded.
    pick_recording(&mut t, "Custom range");
    let item = t.button("Custom range").rect;
    t.click_at(item.right_center() - egui::vec2(30.0, 0.0));
    t.shortcut(Key::A, Modifiers::COMMAND);
    t.step(vec![Event::Text("6".into())]);
    t.press(Key::Enter);
    t.press(Key::Escape);
    t.step(vec![]);
    let at = t.button("Record Frames 1–6").rect.center();
    hover(&mut t, at);
    assert!(t.says("About"));
    t.click("Record Frames 1–6");
    t.until("six frames taken", |a| {
        a.moco.preview_progress() == Some((6, 6))
    });

    // With the limit out of the way, so can the rest.
    pick_recording(&mut t, "Whole move");
    assert!(t.button("Record Whole Move").disabled);
    configure(&mut t, &["config 1 max=400"]);
    assert!(!t.button("Record Whole Move").disabled);
    t.ok();
}
