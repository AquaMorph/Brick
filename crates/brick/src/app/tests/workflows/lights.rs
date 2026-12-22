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
        .set_lighting(lighting::LightingSettings {
            home_assistant: lighting::home_assistant::HomeAssistantSettings {
                url,
                token: "token".into(),
            },
            ..Default::default()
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
    let mut settings = t.app.settings.lighting().clone();
    settings.home_assistant.url = format!("http://{}", silent.local_addr().unwrap());
    t.app.settings.set_lighting(settings).unwrap();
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
