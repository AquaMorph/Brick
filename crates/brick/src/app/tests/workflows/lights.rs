//! The lights follow the capture they are set for, on a Home Assistant
//! server that keeps what it was asked (LT8, LT11).
use super::*;
use std::io::{BufRead, BufReader, Read, Write};
use std::sync::Mutex;

/// The brightness of each request a light was sent, in turn.
type Sent = Arc<Mutex<Vec<u64>>>;

/// A server that takes every request.
fn server() -> (String, Sent) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let sent = Sent::default();
    let record = Arc::clone(&sent);
    thread::spawn(move || {
        while let Ok((mut stream, _)) = listener.accept() {
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut length = 0;
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap() == 0 {
                    break;
                }
                if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap();
                }
                if line == "\r\n" {
                    break;
                }
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            let body = String::from_utf8(body).unwrap();
            let (_, brightness) = body.split_once("\"brightness\":").unwrap();
            let digits = brightness
                .trim_start()
                .split(|c: char| !c.is_ascii_digit())
                .next();
            record
                .lock()
                .unwrap()
                .push(digits.unwrap().parse().unwrap());
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n[]"
            );
        }
    });
    (url, sent)
}

/// A light at 20% on frame 1, 40% on frame 2, and so on to 100% on frame 5.
fn fade(t: &mut TestApp) -> Sent {
    let (url, sent) = server();
    t.app
        .settings
        .change(|p| {
            p.lighting.home_assistant = lighting::home_assistant::HomeAssistantSettings {
                url,
                token: "token".into(),
            }
        })
        .unwrap();
    let shot = t.take.shot_id();
    let light = t
        .edit()
        .add_light(project::Light {
            id: 0,
            name: "Key".into(),
            rest: None,
            output: project::Output::HomeAssistant(project::Entity {
                entity: "light.key".into(),
                dims: true,
                ..Default::default()
            }),
        })
        .unwrap();
    let mut keys = project::ShotLighting::default();
    for (frame, intensity) in [(1, 20.0), (5, 100.0)] {
        keys.set_key(
            light,
            project::Key {
                frame,
                look: project::Look {
                    intensity,
                    color: None,
                },
                fade: project::Fade::Linear,
            },
        );
    }
    t.edit().set_lighting(shot, keys).unwrap();
    sent
}

fn sent(sent: &Sent) -> Vec<u64> {
    sent.lock().unwrap().clone()
}

/// Draws until the light was last sent `brightness`.
fn lit(t: &mut TestApp, sent: &Sent, brightness: u64) {
    t.until("the light", |_| {
        sent.lock().unwrap().last() == Some(&brightness)
    });
    t.ok();
}

/// LT11: every frame is captured in its own look, not the one before it.
#[test]
fn each_frame_is_captured_in_its_own_look() {
    let (mut t, port) = device::connected();
    let log = fade(&mut t);
    for (frame, brightness) in [51, 102, 153].into_iter().enumerate() {
        let camera = port.hold();
        t.press(Key::Enter);
        t.until("the camera", |a| a.pending.capture.is_some());
        // The camera has started, so the light must be set already.
        assert_eq!(sent(&log).last(), Some(&brightness), "frame {}", frame + 1);
        camera.send(Ok(gray_jpeg(48, 32))).unwrap();
        t.until("frame saved", |a| {
            let project = a.project.as_ref().unwrap();
            let take = project.active().unwrap();
            project.take(take).unwrap().frames().len() == frame + 1
        });
    }
    t.ok();
}

/// LT8, LT11: a frame being exposed keeps its look even when the Lighting
/// tab, which has its own playhead, is shown meanwhile.
#[test]
fn showing_another_look_waits_for_the_camera() {
    let (mut t, port) = device::connected();
    let log = fade(&mut t);
    lit(&mut t, &log, 51);
    t.tab(Tab::Lighting);
    t.press(Key::End);
    lit(&mut t, &log, 255);
    t.tab(Tab::Animation);
    lit(&mut t, &log, 51);

    let camera = port.hold();
    t.press(Key::Enter);
    t.until("the camera", |a| a.pending.capture.is_some());
    let before = sent(&log);
    t.tab(Tab::Lighting);
    for _ in 0..20 {
        t.step(vec![]);
        thread::sleep(Duration::from_millis(5));
    }
    assert!(t.app.cameras.is_capturing());
    assert_eq!(sent(&log), before, "the light changed during the exposure");
    camera.send(Ok(gray_jpeg(48, 32))).unwrap();
    // Then the lights follow the playhead again.
    lit(&mut t, &log, 255);
    t.app.finish_capture();
    t.ok();
    assert_eq!(t.frames(), [1]);
}

/// LT11: a server that never answers holds a capture up for 5 seconds at
/// most, so shooting goes on without the light.
#[test]
fn a_capture_waits_at_most_five_seconds_for_the_lights() {
    let mut t = TestApp::new();
    let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    fade(&mut t);
    let url = format!("http://{}", silent.local_addr().unwrap());
    t.app
        .settings
        .change(|p| p.lighting.home_assistant.url = url)
        .unwrap();
    t.press(Key::Enter);
    let mut waited = |seconds| {
        let since = Instant::now().checked_sub(Duration::from_secs(seconds));
        t.app.held_capture.as_mut().unwrap().since = since.unwrap();
        t.step(vec![]);
        t.app.held_capture.is_some()
    };
    assert!(waited(4));
    assert!(!waited(5));
    t.until("the frame", |a| taken(a).len() == 1);
}

/// LT5: lights' lanes are dragged into another order by their headers,
/// which the project keeps.
#[test]
fn lanes_are_dragged_into_another_order() {
    let mut t = TestApp::new();
    for name in ["Key", "Fill", "Rim"] {
        t.edit()
            .add_light(project::Light {
                id: 0,
                name: name.into(),
                rest: None,
                output: project::Output::HomeAssistant(project::Entity {
                    entity: "light.one".into(),
                    ..Default::default()
                }),
            })
            .unwrap();
    }
    t.tab(Tab::Lighting);
    let names = |t: &TestApp| -> Vec<String> {
        let lights = t.project().lights().iter();
        lights.map(|light| light.name.clone()).collect()
    };
    let hint = t!("lighting-header-hint");
    t.drag_header(&hint, (0, 2), true);
    assert_eq!(names(&t), ["Key", "Fill", "Rim"]);
    t.drag_header(&hint, (0, 2), false);
    assert_eq!(names(&t), ["Fill", "Rim", "Key"]);
    t.drag_header(&hint, (1, 0), false);
    assert_eq!(names(&t), ["Rim", "Fill", "Key"]);
    t.ok();
    t.reopen();
    assert_eq!(names(&t), ["Rim", "Fill", "Key"]);
}

/// LT5: a lane dragged to either end of the view scrolls the others, so it
/// can be put past those in sight.
#[test]
fn a_dragged_lane_scrolls_the_others() {
    let mut t = TestApp::new();
    for number in 1..=20 {
        t.edit()
            .add_light(project::Light {
                id: 0,
                name: format!("Light {number}"),
                rest: None,
                output: project::Output::HomeAssistant(project::Entity {
                    entity: "light.one".into(),
                    ..Default::default()
                }),
            })
            .unwrap();
    }
    t.tab(Tab::Lighting);
    let place = |t: &TestApp| {
        let mut lights = t.project().lights().iter();
        lights.position(|light| light.name == "Light 1").unwrap()
    };
    let hint = t!("lighting-header-hint");
    let header = |t: &TestApp| {
        let rows = t.drawn.iter().filter(|w| w.name.ends_with(&hint));
        rows.map(|w| w.rect.left_top())
            .min_by(|a, b| a.y.total_cmp(&b.y))
            .unwrap()
            + egui::vec2(20.0, 8.0)
    };
    t.step(vec![]);
    let from = header(&t);
    let end = egui::pos2(from.x, 1290.0);
    t.step(vec![Event::PointerMoved(from)]);
    t.step(vec![ui_test::button(from, true)]);
    for _ in 0..400 {
        t.step(vec![Event::PointerMoved(end)]);
    }
    t.step(vec![ui_test::button(end, false)]);
    assert_eq!(place(&t), 19);
    // Back up, from where it is last in view.
    t.step(vec![]);
    let rows = t.drawn.iter().filter(|w| w.name.ends_with(&hint));
    let last = rows.map(|w| w.rect.top()).max_by(f32::total_cmp).unwrap();
    let last = egui::pos2(from.x, last + 8.0);
    let top = egui::pos2(from.x, 5.0);
    t.step(vec![Event::PointerMoved(last)]);
    t.step(vec![ui_test::button(last, true)]);
    for _ in 0..400 {
        t.step(vec![Event::PointerMoved(top)]);
    }
    t.step(vec![ui_test::button(top, false)]);
    assert_eq!(place(&t), 0);
    t.ok();
}
