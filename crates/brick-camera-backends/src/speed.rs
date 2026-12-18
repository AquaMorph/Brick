//! A capture must be ready in under 100 ms once the camera has given its
//! image (R15): its final image, and its high and low resolution previews
//! (P14), ready to be written. Each test hands the camera worker a picture
//! as large as the cameras the program supports give, as each kind of
//! camera gives it, and times what the program does with it from then
//! until the worker reports the capture.

use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use brick_image::{Options, Sampling};

use super::{Camera, CameraSettings, Capture, Control, Frame, Orientation, Result, Setting};
use brick_camera::worker::{Command, Event, Worker};

/// How long a capture may take once the camera has given its image (R15).
const READY: Duration = Duration::from_millis(100);

/// How long a capture may take on a CI runner. Its few cores are slower
/// than a computer's and shared with other jobs, so a capture there takes a
/// little longer than [`READY`] at the fastest; this still catches one that
/// has grown many times slower.
const READY_ON_CI: Duration = Duration::from_millis(150);

/// How long a capture may take where the tests run: [`READY_ON_CI`] on a
/// CI runner, which sets `CI`, and [`READY`] anywhere else.
fn ready() -> Duration {
    if std::env::var_os("CI").is_some() {
        READY_ON_CI
    } else {
        READY
    }
}

/// Canon's largest pictures, the 50 megapixels of the EOS 5DS R.
const DSLR_SIZE: (u32, u32) = (8688, 5792);
/// A Canon camera's live view.
const DSLR_LIVE_SIZE: (u32, u32) = (960, 640);
/// The JPEG a Canon camera saves beside a RAW file, Small 2 (C4).
const DSLR_BESIDE_SIZE: (u32, u32) = (2400, 1600);
/// The largest webcams, 4K, whose live view is as large.
const WEBCAM_SIZE: (u32, u32) = (3840, 2160);
/// The most frames a webcam capture averages (C11).
const AVERAGED: u16 = 16;
/// The time between a webcam's frames, at 30 frames a second.
const FRAME_TIME: Duration = Duration::from_millis(33);
/// How long a DSLR takes to take a picture and send it, at the least.
const TRANSFER_TIME: Duration = Duration::from_millis(250);

/// What a camera's backend does to take a picture: it waits for the
/// camera, calls `given` once the camera has given its image, and makes the
/// capture of it.
type Take = Box<dyn FnMut(&dyn Fn()) -> Result<Capture> + Send>;

/// A camera that gives pictures it already has, as a real camera of its
/// kind would give them.
struct Given {
    live: Arc<Frame>,
    take: Take,
    given: Arc<Mutex<Option<Instant>>>,
}

impl Camera for Given {
    fn controls(&self) -> Vec<Control> {
        Vec::new()
    }

    fn settings(&self) -> CameraSettings {
        CameraSettings::default()
    }

    fn set(&mut self, _: Setting, _: &str) -> Result<()> {
        Ok(())
    }

    fn set_live_view(&mut self, _: bool) -> Result<()> {
        Ok(())
    }

    fn live_view(&mut self) -> Result<Frame> {
        thread::sleep(FRAME_TIME);
        Ok(Frame {
            width: self.live.width,
            height: self.live.height,
            rgba: self.live.rgba.clone(),
        })
    }

    fn capture(&mut self) -> Result<Capture> {
        let given = Arc::clone(&self.given);
        (self.take)(&move || {
            if let Ok(mut given) = given.lock() {
                *given = Some(Instant::now());
            }
        })
    }
}

/// How long the program takes to have a capture ready once the camera has
/// given its image, when the camera's live view is `live`, `take` is how
/// its backend takes a picture, and it is mounted as `orientation` (C19).
fn ready_in(live: &Arc<Frame>, take: Take, orientation: Orientation) -> Duration {
    let given = Arc::new(Mutex::new(None));
    let camera = Given {
        live: Arc::clone(live),
        take,
        given: Arc::clone(&given),
    };
    let worker = Worker::spawn(
        Box::new(move || Ok(Box::new(camera) as Box<dyn Camera>)),
        Arc::new(|| {}),
    );
    let next = || worker.event_timeout(Duration::from_secs(30)).unwrap();
    assert!(matches!(next(), Event::Opened { .. }));
    worker.send(Command::Orientation(orientation));
    worker.send(Command::LiveView(true));
    while worker.live_frame(0).is_none() {
        thread::sleep(Duration::from_millis(1));
    }
    worker.send(Command::Capture { preview: true });
    loop {
        if let Event::Captured {
            result, preview, ..
        } = next()
        {
            let ready = Instant::now();
            let capture = result.unwrap();
            assert!(!capture.full.data.is_empty() && !capture.high_res.is_empty());
            assert!(preview.is_some());
            let given = given.lock().unwrap().unwrap();
            return ready - given;
        }
    }
}

/// Held while a capture is timed, so the tests here, which each keep every
/// core busy, take turns rather than hold each other up.
static TIMING: Mutex<()> = Mutex::new(());

/// How long a capture keeps being tried before it is taken to be too slow.
/// The program shares its work out between every core, so while the other
/// tests run beside these they hold it up many times over; within this
/// time they are done.
const PATIENCE: Duration = Duration::from_secs(60);

/// Asserts a capture is ready in time, trying again, a little apart, until
/// it is or [`PATIENCE`] runs out.
fn assert_ready(what: &str, live: &Arc<Frame>, take: impl FnMut() -> Take) {
    assert_turned_ready(what, live, take, Orientation::default());
}

/// [`assert_ready`] with the camera mounted as `orientation` (C19).
fn assert_turned_ready(
    what: &str,
    live: &Arc<Frame>,
    mut take: impl FnMut() -> Take,
    orientation: Orientation,
) {
    let _turn = TIMING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let limit = ready();
    let start = Instant::now();
    let mut fastest = Duration::MAX;
    while fastest >= limit && start.elapsed() < PATIENCE {
        fastest = fastest.min(ready_in(live, take(), orientation));
        if fastest >= limit {
            thread::sleep(Duration::from_millis(250));
        }
    }
    assert!(
        fastest < limit,
        "{what}: {fastest:?} at the fastest, over {limit:?}"
    );
}

/// A picture of a set with fine detail and sensor noise everywhere, as
/// RGBA pixels: the noise sets how hard it is to compress.
fn picture((width, height): (u32, u32), noise: u32) -> Vec<u8> {
    let mut rgba = brick_simulated::render(
        brick_simulated::Scene::Tabletop,
        width,
        height,
        [1.0; 3],
        Some(0.3),
    );
    let mut state = width ^ height;
    brick_simulated::add_noise(&mut rgba, noise, &mut state);
    rgba
}

fn frame((width, height): (u32, u32), rgba: Vec<u8>) -> Arc<Frame> {
    Arc::new(Frame {
        width,
        height,
        rgba,
    })
}

/// The picture as a camera's JPEG: half the chroma across (4:2:2) and no
/// restart markers, as Canon cameras and webcams make them.
fn camera_jpeg((width, height): (u32, u32), rgba: &[u8], quality: u8) -> Vec<u8> {
    let options = Options {
        quality,
        sampling: Sampling::Half,
        restarts: false,
    };
    brick_image::encode_with(width, height, rgba, 4, options).unwrap()
}

/// A DSLR's capture of `files`, named as the camera names them, as the
/// Canon backend makes it once the camera has sent them.
fn dslr(files: Arc<Vec<(&'static str, Vec<u8>)>>) -> impl FnMut() -> Take {
    move || -> Take {
        let files = Arc::clone(&files);
        Box::new(move |given: &dyn Fn()| {
            thread::sleep(TRANSFER_TIME);
            let sent = files
                .iter()
                .map(|(name, data)| brick_edsdk::File {
                    name: (*name).to_owned(),
                    data: data.clone(),
                })
                .collect();
            given();
            super::canon::split_capture(sent)
        })
    }
}

#[test]
fn dslr_captures_are_ready_in_time() {
    let live = frame(DSLR_LIVE_SIZE, picture(DSLR_LIVE_SIZE, 2));
    // As much detail as a photo of a set, so Canon's finest JPEG of it
    // takes about 0.3 bytes a pixel, 15 MB, and the less fine one a RAW
    // file holds a little more than an EOS R's does, 0.16 bytes a pixel.
    let full = picture(DSLR_SIZE, 6);
    let jpeg = camera_jpeg(DSLR_SIZE, &full, 95);
    let raw = brick_camera::raw::cr3(&camera_jpeg(DSLR_SIZE, &full, 90), b"sensor data");
    drop(full);
    let beside = camera_jpeg(DSLR_BESIDE_SIZE, &picture(DSLR_BESIDE_SIZE, 3), 95);

    let files = Arc::new(vec![
        ("IMG_0001.CR3", raw.clone()),
        ("IMG_0001.JPG", beside),
    ]);
    assert_ready("RAW with a JPEG beside it", &live, dslr(files));
    let files = Arc::new(vec![("IMG_0001.CR3", raw)]);
    assert_ready("RAW alone", &live, dslr(files));
    let files = Arc::new(vec![("IMG_0001.JPG", jpeg)]);
    assert_ready("the largest JPEG", &live, dslr(files));
}

/// C19: turning the previews of a camera mounted upside down and mirrored
/// keeps a capture ready in time, from the largest preview a DSLR's JPEG
/// beside its RAW file is kept as.
#[test]
fn turned_captures_are_ready_in_time() {
    let live = frame(DSLR_LIVE_SIZE, picture(DSLR_LIVE_SIZE, 2));
    let full = picture(DSLR_SIZE, 6);
    let raw = brick_camera::raw::cr3(&camera_jpeg(DSLR_SIZE, &full, 90), b"sensor data");
    drop(full);
    let beside = camera_jpeg(DSLR_BESIDE_SIZE, &picture(DSLR_BESIDE_SIZE, 3), 95);
    let files = Arc::new(vec![("IMG_0001.CR3", raw), ("IMG_0001.JPG", beside)]);
    let turned = Orientation {
        upside_down: true,
        mirrored: true,
    };
    assert_turned_ready("RAW with a JPEG beside it", &live, dslr(files), turned);
}

#[test]
fn averaged_webcam_frames_are_ready_in_time() {
    // As macOS and Windows give a webcam's frames: as pixels.
    let live = frame(WEBCAM_SIZE, picture(WEBCAM_SIZE, 4));
    let pixels = Arc::new(picture(WEBCAM_SIZE, 4));
    assert_ready("frames averaged", &live, || -> Take {
        let pixels = Arc::clone(&pixels);
        Box::new(move |given: &dyn Fn()| {
            super::webcam::average(AVERAGED, |index| {
                thread::sleep(FRAME_TIME);
                let rgba = pixels.as_ref().clone();
                if index + 1 == AVERAGED {
                    given();
                }
                Ok(Frame {
                    width: WEBCAM_SIZE.0,
                    height: WEBCAM_SIZE.1,
                    rgba,
                })
            })
        })
    });
}

#[cfg(target_os = "linux")]
#[test]
fn motion_jpeg_webcam_captures_are_ready_in_time() {
    use brick_v4l2::{FourCc, PixFormat};

    let live = frame(WEBCAM_SIZE, picture(WEBCAM_SIZE, 4));
    let sent = Arc::new(camera_jpeg(WEBCAM_SIZE, &live.rgba, 90));
    let format = PixFormat {
        width: WEBCAM_SIZE.0,
        height: WEBCAM_SIZE.1,
        fourcc: FourCc::MJPG,
        bytes_per_line: 0,
    };
    assert_ready("one frame", &live, || -> Take {
        let sent = Arc::clone(&sent);
        Box::new(move |given: &dyn Fn()| {
            thread::sleep(FRAME_TIME);
            let data = sent.as_ref().clone();
            given();
            super::v4l2::single(format, data)
        })
    });
    assert_ready("frames averaged", &live, || -> Take {
        let sent = Arc::clone(&sent);
        Box::new(move |given: &dyn Fn()| {
            let mut read = 0;
            super::v4l2::average(format, AVERAGED, || {
                thread::sleep(FRAME_TIME);
                read += 1;
                let data = sent.as_ref().clone();
                if read == AVERAGED {
                    given();
                }
                Ok(data)
            })
        })
    });
}
