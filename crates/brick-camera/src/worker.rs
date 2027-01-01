//! Runs one open camera on its own thread so live view, capture, and
//! settings changes never block the UI (AT12).

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use super::{
    AntiFlicker, Camera, CameraSettings, Capture, Control, Error, FocusDrive, Frame,
    HIGH_RES_QUALITY, Orientation, Result, Setting,
};

/// How long to wait after a failed live view frame before asking again.
const RETRY_FRAME: Duration = Duration::from_millis(50);

const PREVIEW_QUALITY: u8 = 90;

/// Asks the UI to redraw, for example when a live view frame arrives.
pub type Waker = Arc<dyn Fn() + Send + Sync>;

/// Opens the camera on the worker thread, since opening can be slow.
pub type Opener = Box<dyn FnOnce() -> Result<Box<dyn Camera>> + Send>;

pub enum Command {
    Set(u64, Setting, String),
    LiveView(bool),
    /// Whether live view shows on the camera's own screen too (C15).
    CameraScreen(bool),
    /// How a webcam's power-line filter is set (C21).
    AntiFlicker(AntiFlicker),
    /// Whether the lens stabilizer is turned off (C16).
    TurnOffStabilizer(bool),
    /// Whether live view previews the depth of field (CT17).
    DepthOfField(bool),
    /// Takes a picture. With `preview`, the live view frame at the moment of
    /// capture is kept as a low resolution JPEG (P14).
    Capture {
        preview: bool,
    },
    /// Moves the lens's focus (C13).
    Focus(FocusDrive),
    /// How the camera is mounted, which live view and captures are turned
    /// by from now on (C19).
    Orientation(Orientation),
}

pub enum Event {
    Opened {
        controls: Vec<Control>,
        settings: CameraSettings,
        /// Whether the lens's focus can be driven (C13).
        focus: bool,
        /// How long the lens takes for each step, where its focus is set by
        /// counting them (C22).
        focus_pace: Option<Duration>,
        /// Whether live view can preview the depth of field (CT17).
        depth_of_field: bool,
    },
    /// Live view could not be started.
    LiveViewFailed(Error),
    /// The lens's focus was moved, or could not be.
    Focused(Result<()>, CameraSettings),
    /// The depth of field preview was turned on or off, or could not be
    /// (CT17).
    DepthOfField(Result<()>),
    Set {
        request: u64,
        setting: Setting,
        value: String,
        result: Result<()>,
        settings: CameraSettings,
    },
    Captured {
        result: Result<Capture>,
        /// The camera's settings when the picture was taken.
        settings: CameraSettings,
        /// The low resolution preview, when asked for and it could be made.
        preview: Option<Vec<u8>>,
        /// Whether the lens stabilizer was on for the picture, if the camera
        /// recorded it (C16).
        stabilizer: Option<bool>,
    },
    /// The camera could not be opened or was disconnected. The worker has
    /// stopped.
    Lost(Error),
}

/// The most recent live view frame. Older frames are dropped, so a slow UI
/// always shows the newest one.
#[derive(Default)]
pub struct LiveFrame {
    /// Increases with every new frame.
    pub sequence: u64,
    pub frame: Option<Arc<Frame>>,
}

/// The UI side of a camera worker. Dropping it stops the worker.
pub struct Worker {
    commands: Sender<Command>,
    events: Receiver<Event>,
    live: Arc<Mutex<LiveFrame>>,
}

impl Worker {
    pub fn spawn(open: Opener, wake: Waker) -> Self {
        let (commands, command_rx) = mpsc::channel();
        let (event_tx, events) = mpsc::channel();
        let live = Arc::new(Mutex::new(LiveFrame::default()));
        let shared = Arc::clone(&live);
        thread::spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                run(open, &command_rx, &event_tx, &shared, &wake);
            }));
            if result.is_err() {
                let _ = event_tx.send(Event::Lost(Error::Failed(t!("camera-backend-stopped"))));
                wake();
            }
        });
        Self {
            commands,
            events,
            live,
        }
    }

    pub fn send(&self, command: Command) {
        // A stopped worker has already reported why with `Event::Lost`.
        let _ = self.commands.send(command);
    }

    pub fn try_event(&self) -> Option<Event> {
        self.events.try_recv().ok()
    }

    pub fn event_timeout(&self, timeout: Duration) -> Option<Event> {
        self.events.recv_timeout(timeout).ok()
    }

    /// Stops the worker and waits up to `timeout` for the camera to be let
    /// go, which puts back what the program changed on it. Returns whether
    /// it was in time.
    pub fn stop(self, timeout: Duration) -> bool {
        let Self {
            commands, events, ..
        } = self;
        drop(commands);
        let deadline = Instant::now() + timeout;
        // The thread drops its side of the events after the camera.
        loop {
            match events.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                Ok(_) => {}
                Err(RecvTimeoutError::Timeout) => return false,
                Err(RecvTimeoutError::Disconnected) => return true,
            }
        }
    }

    /// The newest live view frame if it is newer than `seen`.
    pub fn live_frame(&self, seen: u64) -> Option<(u64, Arc<Frame>)> {
        let live = self.live.lock().ok()?;
        if live.sequence == seen {
            return None;
        }
        Some((live.sequence, Arc::clone(live.frame.as_ref()?)))
    }
}

/// A webcam's power-line filter, put back as it was once it is no longer
/// overridden (C21).
#[derive(Default)]
struct PowerLine {
    /// The filter the webcam had, while it is overridden.
    original: Option<i32>,
    /// The mode asked for last, until the webcam has taken it.
    pending: Option<AntiFlicker>,
}

impl PowerLine {
    fn apply(&mut self, camera: &mut dyn Camera, mode: AntiFlicker) -> Result<()> {
        self.pending = Some(mode);
        let target = match (mode, self.original) {
            (AntiFlicker::Camera, None) => {
                self.pending = None;
                return Ok(());
            }
            (AntiFlicker::Camera, Some(original)) => original,
            (AntiFlicker::Hz50, _) => 1,
            (AntiFlicker::Hz60, _) => 2,
        };
        let Some(current @ 0..=3) = camera.power_line_frequency() else {
            return Ok(());
        };
        if current != target {
            // Kept even where the change fails, as the webcam may have made
            // it all the same.
            self.original.get_or_insert(current);
            camera.set_power_line_frequency(target)?;
        }
        if self.original == Some(target) {
            self.original = None;
        }
        self.pending = None;
        Ok(())
    }

    /// Applies a mode the webcam has not taken yet, as one asked for while
    /// it waited for its picture to come back after a change.
    fn retry(&mut self, camera: &mut dyn Camera) -> Result<()> {
        match self.pending {
            Some(mode) => self.apply(camera, mode),
            None => Ok(()),
        }
    }
}

fn run(
    open: Opener,
    commands: &Receiver<Command>,
    events: &Sender<Event>,
    live: &Mutex<LiveFrame>,
    wake: &Waker,
) {
    let send = |event| {
        let _ = events.send(event);
        wake();
    };
    let mut camera = match open() {
        Ok(camera) => camera,
        Err(e) => return send(Event::Lost(e)),
    };
    send(Event::Opened {
        controls: camera.controls(),
        settings: camera.settings(),
        focus: camera.drives_focus(),
        focus_pace: camera.focus_pace(),
        depth_of_field: camera.previews_depth_of_field(),
    });

    let mut power_line = PowerLine::default();
    let mut live_view = false;
    let mut orientation = Orientation::default();
    // The focus the lens is on its way to, answered once it is there (C22).
    let mut focusing: Option<(u64, String)> = None;
    // Live view is no longer wanted, but the lens only moves while it runs.
    let mut stop_live_view = false;
    loop {
        // Commands come first so a capture never waits behind live view.
        let command = if live_view {
            match commands.try_recv() {
                Ok(command) => Some(command),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => break,
            }
        } else {
            match commands.recv() {
                Ok(command) => Some(command),
                Err(_) => break,
            }
        };

        let mut lost = match command {
            Some(Command::Set(request, Setting::Focus, value)) if camera.focus_pace().is_some() => {
                // One it was still on its way to is replaced.
                if let Some((request, value)) = focusing.take() {
                    send(focus_set(camera.as_ref(), request, value, Ok(())));
                }
                match camera.set(Setting::Focus, &value) {
                    Ok(()) => {
                        focusing = Some((request, value));
                        None
                    }
                    result => {
                        let lost = disconnected(&result);
                        send(focus_set(camera.as_ref(), request, value, result));
                        lost
                    }
                }
            }
            Some(Command::LiveView(on)) if live_view && (stop_live_view || focusing.is_some()) => {
                stop_live_view = !on;
                None
            }
            Some(Command::Set(request, setting, value)) => {
                let result = camera.set(setting, &value);
                // Only a settings change waits for a webcam's picture to come
                // back, so this is when it can be asked again.
                let lost = disconnected(&result)
                    .or_else(|| disconnected(&power_line.retry(camera.as_mut())));
                send(Event::Set {
                    request,
                    setting,
                    value,
                    result,
                    settings: camera.settings(),
                });
                lost
            }
            Some(Command::LiveView(on)) => {
                let result = camera.set_live_view(on);
                live_view = on && result.is_ok();
                match result {
                    Err(Error::Disconnected(e)) => Some(Error::Disconnected(e)),
                    // Without live view the camera can still capture.
                    Err(e) if on => {
                        send(Event::LiveViewFailed(e));
                        None
                    }
                    _ => None,
                }
            }
            Some(Command::AntiFlicker(mode)) => {
                disconnected(&power_line.apply(camera.as_mut(), mode))
            }
            Some(Command::CameraScreen(on)) => {
                match camera.set_camera_screen(on) {
                    Err(Error::Disconnected(e)) => Some(Error::Disconnected(e)),
                    // The program's live view does not depend on it.
                    _ => None,
                }
            }
            Some(Command::TurnOffStabilizer(off)) => {
                match camera.turn_off_stabilizer(off) {
                    Err(Error::Disconnected(e)) => Some(Error::Disconnected(e)),
                    // A camera that cannot keeps it as the user set it.
                    _ => None,
                }
            }
            Some(Command::DepthOfField(on)) => {
                let result = camera.set_depth_of_field_preview(on);
                let lost = disconnected(&result);
                send(Event::DepthOfField(result));
                lost
            }
            Some(Command::Capture { preview }) => {
                let mut settings = camera.settings();
                // The activity light is the webcam's, not the picture's (C20).
                settings.activity_led = None;
                // The newest live view frame is what the animator saw when
                // they asked for the capture. Before the first frame has
                // arrived, one is grabbed now so the preview still matches
                // live view.
                let frame = (preview && live_view)
                    .then(|| {
                        let newest = live.lock().ok().and_then(|slot| slot.frame.clone());
                        newest.or_else(|| {
                            let frame = camera.live_view().ok()?;
                            Some(Arc::new(turned(frame, orientation)))
                        })
                    })
                    .flatten();
                // The preview is made while the camera takes the picture, so
                // it is ready by the time the picture is (R15).
                let (result, preview) = thread::scope(|scope| {
                    let preview = frame.map(|frame| scope.spawn(move || make_preview(&frame)));
                    let result = camera.capture().and_then(|c| turn_capture(c, orientation));
                    let preview = preview.and_then(|p| p.join().ok().flatten());
                    (result, preview)
                });
                let lost = disconnected(&result);
                let preview = preview.filter(|_| result.is_ok());
                let stabilizer = camera.stabilizer().filter(|_| result.is_ok());
                send(Event::Captured {
                    result,
                    settings,
                    preview,
                    stabilizer,
                });
                lost
            }
            Some(Command::Focus(drive)) => {
                // The point is on live view as it is shown, turned (C19).
                let drive = match drive {
                    FocusDrive::Auto(x, y) => {
                        let (x, y) = orientation.turn_point((x, y));
                        FocusDrive::Auto(x, y)
                    }
                    other => other,
                };
                let result = camera.drive_focus(drive);
                let lost = disconnected(&result);
                send(Event::Focused(result, camera.settings()));
                lost
            }
            Some(Command::Orientation(new)) => {
                // The newest frame is turned too, so a capture's preview
                // taken before the next frame arrives is turned the new way.
                let change = orientation.to(new);
                orientation = new;
                if let Ok(mut slot) = live.lock()
                    && let Some(frame) = slot.frame.take()
                {
                    let frame = Arc::try_unwrap(frame).unwrap_or_else(|f| Frame {
                        width: f.width,
                        height: f.height,
                        rgba: f.rgba.clone(),
                    });
                    slot.sequence += 1;
                    slot.frame = Some(Arc::new(turned(frame, change)));
                    wake();
                }
                None
            }
            None => match camera.live_view() {
                Ok(frame) => {
                    let frame = turned(frame, orientation);
                    if let Ok(mut slot) = live.lock() {
                        slot.sequence += 1;
                        slot.frame = Some(Arc::new(frame));
                    }
                    wake();
                    None
                }
                Err(Error::Disconnected(e)) => Some(Error::Disconnected(e)),
                // A dropped frame is not worth reporting; try again shortly.
                Err(Error::Failed(_)) => {
                    thread::sleep(RETRY_FRAME);
                    None
                }
            },
        };
        if lost.is_none()
            && let Some((request, value)) = focusing.take()
        {
            match camera.follow_focus() {
                Ok(true) => focusing = Some((request, value)),
                result => {
                    let result = result.map(|_| ());
                    lost = disconnected(&result);
                    send(focus_set(camera.as_ref(), request, value, result));
                }
            }
        }
        if stop_live_view && focusing.is_none() && lost.is_none() {
            stop_live_view = false;
            live_view = false;
            lost = disconnected(&camera.set_live_view(false));
        }
        if let Some(error) = lost {
            return send(Event::Lost(error));
        }
    }
    // While it still streams, as some webcams only take changes then.
    let _ = power_line.apply(camera.as_mut(), AntiFlicker::Camera);
    let _ = camera.set_live_view(false);
}

/// What became of the focus asked for as `request`.
fn focus_set(camera: &dyn Camera, request: u64, value: String, result: Result<()>) -> Event {
    Event::Set {
        request,
        setting: Setting::Focus,
        value,
        result,
        settings: camera.settings(),
    }
}

/// The low resolution preview of a capture as a JPEG: the live view frame
/// grabbed at the moment of capture (P14). It is never made from the captured
/// image, so the preview always shows what the animator was looking at.
fn make_preview(frame: &Frame) -> Option<Vec<u8>> {
    brick_image::encode(frame.width, frame.height, &frame.rgba, 4, PREVIEW_QUALITY)
}

/// A live view frame turned the way the camera is mounted (C19).
fn turned(mut frame: Frame, orientation: Orientation) -> Frame {
    orientation.turn_rgba(frame.width, &mut frame.rgba);
    frame
}

/// A capture with its high resolution preview turned the way the camera is
/// mounted, and the final image kept as the camera made it (C19, P14).
fn turn_capture(mut capture: Capture, orientation: Orientation) -> Result<Capture> {
    capture.high_res = orientation.turn_jpeg(capture.high_res, HIGH_RES_QUALITY)?;
    capture.orientation = orientation;
    Ok(capture)
}

fn disconnected<T>(result: &Result<T>) -> Option<Error> {
    match result {
        Err(Error::Disconnected(e)) => Some(Error::Disconnected(e.clone())),
        _ => None,
    }
}

/// The methods named, for a fake camera on which they do nothing.
#[cfg(test)]
macro_rules! plain {
    ($($name:ident)*) => { $(plain!(@$name);)* };
    (@controls) => {
        fn controls(&self) -> Vec<Control> {
            Vec::new()
        }
    };
    (@settings) => {
        fn settings(&self) -> CameraSettings {
            CameraSettings::default()
        }
    };
    (@set) => {
        fn set(&mut self, _: Setting, _: &str) -> Result<()> {
            Ok(())
        }
    };
    (@set_live_view) => {
        fn set_live_view(&mut self, _: bool) -> Result<()> {
            Ok(())
        }
    };
    (@live_view) => {
        fn live_view(&mut self) -> Result<Frame> {
            Err(Error::Failed("no live view".into()))
        }
    };
    (@capture) => {
        fn capture(&mut self) -> Result<Capture> {
            Err(Error::Failed("no capture".into()))
        }
    };
}

/// A worker for `camera`, already plugged in.
#[cfg(test)]
fn spawn(camera: impl Camera + 'static) -> Worker {
    Worker::spawn(Box::new(move || Ok(Box::new(camera))), Arc::new(|| {}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CountedFocus;

    /// A camera that unplugs itself after a few live view frames.
    struct Unplugged {
        frames: u32,
    }

    impl Camera for Unplugged {
        plain!(controls settings set_live_view capture);

        fn set(&mut self, _: Setting, _: &str) -> Result<()> {
            Err(Error::Failed("read only".into()))
        }

        fn live_view(&mut self) -> Result<Frame> {
            if self.frames == 0 {
                return Err(Error::Disconnected("unplugged".into()));
            }
            self.frames -= 1;
            Ok(Frame {
                width: 1,
                height: 1,
                rgba: vec![0; 4],
            })
        }
    }

    fn next(worker: &Worker) -> Event {
        worker.event_timeout(Duration::from_secs(5)).unwrap()
    }

    #[test]
    fn disconnect_stops_the_worker() {
        let worker = spawn(Unplugged { frames: 3 });
        assert!(matches!(next(&worker), Event::Opened { .. }));

        worker.send(Command::Capture { preview: true });
        assert!(matches!(
            next(&worker),
            Event::Captured {
                result: Err(Error::Failed(_)),
                ..
            }
        ));
        worker.send(Command::Set(0, Setting::Iso, "100".into()));
        assert!(matches!(next(&worker), Event::Set { result: Err(_), .. }));

        worker.send(Command::LiveView(true));
        assert!(matches!(next(&worker), Event::Lost(Error::Disconnected(_))));
        assert_eq!(worker.live_frame(0).map(|(seq, _)| seq), Some(3));
    }

    /// A camera that remembers whether its screen was asked to show live
    /// view, and is unplugged once it is asked to turn it off. It has a
    /// power-line filter while it remembers any value of it.
    struct Screened {
        screen: Arc<Mutex<Vec<bool>>>,
        frequencies: Arc<Mutex<Vec<i32>>>,
    }

    impl Camera for Screened {
        plain!(controls settings set set_live_view live_view capture);

        fn power_line_frequency(&self) -> Option<i32> {
            self.frequencies.lock().unwrap().last().copied()
        }

        fn set_power_line_frequency(&mut self, value: i32) -> Result<()> {
            self.frequencies.lock().unwrap().push(value);
            Ok(())
        }

        fn set_camera_screen(&mut self, on: bool) -> Result<()> {
            self.screen.lock().unwrap().push(on);
            if on {
                Ok(())
            } else {
                Err(Error::Disconnected("unplugged".into()))
            }
        }
    }

    /// A camera whose live view does not start.
    struct NoLiveView;

    impl Camera for NoLiveView {
        plain!(controls settings set live_view capture);

        fn set_live_view(&mut self, _: bool) -> Result<()> {
            Err(Error::Failed("busy".into()))
        }
    }

    #[test]
    fn live_view_that_does_not_start_is_reported() {
        let worker = spawn(NoLiveView);
        assert!(matches!(next(&worker), Event::Opened { .. }));
        // Only when it is turned on: turning it off is of no concern.
        worker.send(Command::LiveView(false));
        worker.send(Command::LiveView(true));
        worker.send(Command::Set(1, Setting::Iso, "100".into()));
        assert!(matches!(next(&worker), Event::LiveViewFailed(_)));
        assert!(matches!(next(&worker), Event::Set { .. }));
    }

    /// C21: the filter is put back as it was, even one not offered.
    #[test]
    fn anti_flicker_restores_the_original_on_reset_and_close() {
        let frequencies = Arc::new(Mutex::new(vec![3]));
        let camera = Screened {
            screen: Default::default(),
            frequencies: frequencies.clone(),
        };
        let worker = spawn(camera);
        assert!(matches!(next(&worker), Event::Opened { .. }));
        use AntiFlicker::{Camera, Hz50, Hz60};
        for mode in [Camera, Hz50, Hz50, Hz60, Camera, Hz60] {
            worker.send(Command::AntiFlicker(mode));
        }
        worker.send(Command::Set(0, Setting::Iso, "100".into()));
        assert!(matches!(next(&worker), Event::Set { .. }));
        assert!(worker.stop(Duration::from_secs(2)));
        assert_eq!(*frequencies.lock().unwrap(), [3, 1, 2, 3, 2, 3]);
    }

    /// C21: a mode asked for while the webcam cannot be asked for its filter
    /// is set once a settings change shows it can.
    #[test]
    fn anti_flicker_is_set_once_the_webcam_answers_again() {
        let frequencies = Arc::new(Mutex::new(Vec::new()));
        let camera = Screened {
            screen: Default::default(),
            frequencies: frequencies.clone(),
        };
        let worker = spawn(camera);
        assert!(matches!(next(&worker), Event::Opened { .. }));
        let set = |request| {
            worker.send(Command::Set(request, Setting::Iso, "100".into()));
            assert!(matches!(next(&worker), Event::Set { .. }));
        };
        worker.send(Command::AntiFlicker(AntiFlicker::Hz50));
        set(0);
        assert!(frequencies.lock().unwrap().is_empty());
        frequencies.lock().unwrap().push(0);
        set(1);
        set(2);
        assert_eq!(*frequencies.lock().unwrap(), [0, 1]);
        assert!(worker.stop(Duration::from_secs(2)));
        assert_eq!(*frequencies.lock().unwrap(), [0, 1, 0]);
    }

    /// C21: a change the webcam made but answered badly is still put back.
    #[test]
    fn anti_flicker_is_put_back_after_a_failed_change() {
        struct Refusing(i32);
        impl Camera for Refusing {
            plain!(controls settings set set_live_view live_view capture);

            fn power_line_frequency(&self) -> Option<i32> {
                Some(self.0)
            }

            fn set_power_line_frequency(&mut self, value: i32) -> Result<()> {
                self.0 = value;
                Err(Error::Failed("no answer".into()))
            }
        }
        let mut camera = Refusing(3);
        let mut power_line = PowerLine::default();
        assert!(power_line.apply(&mut camera, AntiFlicker::Hz60).is_err());
        assert!(power_line.retry(&mut camera).is_ok());
        assert_eq!(camera.0, 2);
        let _ = power_line.apply(&mut camera, AntiFlicker::Camera);
        assert_eq!(camera.0, 3);
    }

    #[test]
    fn the_camera_screen_is_switched() {
        let screen = Arc::new(Mutex::new(Vec::new()));
        let camera = Screened {
            screen: Arc::clone(&screen),
            frequencies: Default::default(),
        };
        let worker = spawn(camera);
        assert!(matches!(next(&worker), Event::Opened { .. }));
        worker.send(Command::CameraScreen(true));
        // A setting is answered after the screen was switched.
        worker.send(Command::Set(0, Setting::Iso, "100".into()));
        assert!(matches!(next(&worker), Event::Set { result: Ok(()), .. }));
        assert_eq!(*screen.lock().unwrap(), [true]);

        // A camera gone while its screen is switched is lost.
        worker.send(Command::CameraScreen(false));
        assert!(matches!(next(&worker), Event::Lost(Error::Disconnected(_))));
        assert_eq!(*screen.lock().unwrap(), [true, false]);
    }

    #[test]
    fn focus_is_answered() {
        let worker = spawn(Unplugged { frames: 0 });
        assert!(matches!(next(&worker), Event::Opened { focus: false, .. }));
        worker.send(Command::Focus(FocusDrive::Auto(0.5, 0.5)));
        assert!(matches!(
            next(&worker),
            Event::Focused(Err(Error::Failed(_)), _)
        ));
    }

    /// A camera whose lens is stepped, and when live view was stopped.
    struct Stepped {
        steps: CountedFocus,
        taken: Arc<Mutex<u32>>,
        stopped_at: Arc<Mutex<Option<u32>>>,
    }

    impl Camera for Stepped {
        plain!(controls capture);

        fn settings(&self) -> CameraSettings {
            CameraSettings {
                focus: self.steps.label(),
                ..CameraSettings::default()
            }
        }

        fn set(&mut self, setting: Setting, value: &str) -> Result<()> {
            let known = setting != Setting::Focus || self.steps.go_to(value);
            known
                .then_some(())
                .ok_or_else(|| Error::Failed("no such focus".into()))
        }

        fn set_live_view(&mut self, on: bool) -> Result<()> {
            if !on {
                let taken = *self.taken.lock().unwrap();
                self.stopped_at.lock().unwrap().get_or_insert(taken);
            }
            Ok(())
        }

        fn live_view(&mut self) -> Result<Frame> {
            Ok(Frame {
                width: 1,
                height: 1,
                rgba: vec![0; 4],
            })
        }

        fn focus_pace(&self) -> Option<Duration> {
            Some(self.steps.pace())
        }

        fn follow_focus(&mut self) -> Result<bool> {
            self.steps.follow(|_| {
                *self.taken.lock().unwrap() += 1;
                Ok(())
            })
        }
    }

    /// C22: a focus set by counting steps is answered once the lens is
    /// there, with live view and other changes going on meanwhile. One set
    /// later replaces it, and live view stops only after it.
    #[test]
    fn a_stepped_focus_is_answered_once_it_is_there() {
        let taken = Arc::new(Mutex::new(0));
        let stopped_at = Arc::new(Mutex::new(None));
        let worker = spawn(Stepped {
            steps: CountedFocus::new(Duration::from_millis(5)),
            taken: Arc::clone(&taken),
            stopped_at: Arc::clone(&stopped_at),
        });
        assert!(matches!(
            next(&worker),
            Event::Opened {
                focus_pace: Some(_),
                ..
            }
        ));
        worker.send(Command::LiveView(true));
        worker.send(Command::Set(0, Setting::Focus, "40%".into()));
        worker.send(Command::Set(1, Setting::Iso, "100".into()));
        worker.send(Command::Set(2, Setting::Focus, "90%".into()));
        worker.send(Command::LiveView(false));
        let answered = || {
            let Event::Set {
                request,
                result: Ok(()),
                settings,
                ..
            } = next(&worker)
            else {
                panic!("not set");
            };
            (request, settings.focus, *taken.lock().unwrap())
        };
        assert_eq!(answered().0, 1, "a change does not wait for the lens");
        assert_eq!(answered().0, 0, "the focus replaced is answered");
        // Thirty steps to the far end and ten nearer.
        assert_eq!(answered(), (2, Some("90%".into()), 40));
        worker.send(Command::Set(3, Setting::Focus, "no".into()));
        assert!(matches!(
            next(&worker),
            Event::Set {
                request: 3,
                result: Err(_),
                ..
            }
        ));
        assert_eq!(*stopped_at.lock().unwrap(), Some(40));
    }

    /// A webcam with an activity light, slow to be let go, which says so.
    struct Lit(Arc<Mutex<bool>>);

    impl Drop for Lit {
        fn drop(&mut self) {
            thread::sleep(Duration::from_millis(100));
            *self.0.lock().unwrap() = true;
        }
    }

    impl Camera for Lit {
        plain!(controls set set_live_view live_view capture);

        fn settings(&self) -> CameraSettings {
            CameraSettings {
                activity_led: Some(crate::OFF.into()),
                ..CameraSettings::default()
            }
        }
    }

    /// C20: a capture does not record the activity light, and stopping the
    /// worker waits for the camera to be let go, so the light is put back.
    #[test]
    fn stopping_waits_for_the_camera_to_be_let_go() {
        for live_view in [false, true] {
            let gone = Arc::new(Mutex::new(false));
            let camera = Lit(Arc::clone(&gone));
            let worker = spawn(camera);
            let Event::Opened { settings, .. } = next(&worker) else {
                panic!("not opened");
            };
            assert_eq!(settings.activity_led.as_deref(), Some(crate::OFF));
            worker.send(Command::LiveView(live_view));
            worker.send(Command::Capture { preview: false });
            let Event::Captured { settings, .. } = next(&worker) else {
                panic!("not captured");
            };
            assert_eq!(settings.activity_led, None);
            assert!(worker.stop(Duration::from_secs(5)));
            assert!(*gone.lock().unwrap());
        }
    }

    /// A camera that hangs does not hold up quitting for good.
    #[test]
    fn stopping_gives_up_on_a_camera_that_hangs() {
        let (_hold, held) = mpsc::channel::<()>();
        let worker = Worker::spawn(
            Box::new(move || {
                let _ = held.recv();
                Err(Error::Failed("busy".into()))
            }),
            Arc::new(|| {}),
        );
        assert!(!worker.stop(Duration::from_millis(20)));
    }

    #[test]
    fn open_failure_is_reported() {
        let worker = Worker::spawn(
            Box::new(|| Err(Error::Failed("busy".into()))),
            Arc::new(|| {}),
        );
        assert!(matches!(next(&worker), Event::Lost(Error::Failed(_))));
    }
}

#[cfg(test)]
mod preview_tests {
    use std::io::Cursor;

    use image::codecs::jpeg::JpegEncoder;

    use super::*;

    fn jpeg(width: u32, height: u32) -> Vec<u8> {
        let rgb = image::RgbImage::new(width, height);
        let mut jpeg = Vec::new();
        JpegEncoder::new(Cursor::new(&mut jpeg))
            .encode_image(&rgb)
            .unwrap();
        jpeg
    }

    fn size(jpeg: &[u8]) -> (u32, u32) {
        let image = image::load_from_memory(jpeg).unwrap();
        (image.width(), image.height())
    }

    /// A camera whose live view is smaller than its captures.
    struct Small;

    impl Camera for Small {
        plain!(controls settings set set_live_view);

        fn live_view(&mut self) -> Result<Frame> {
            Ok(Frame {
                width: 64,
                height: 48,
                rgba: vec![255; 64 * 48 * 4],
            })
        }

        fn capture(&mut self) -> Result<Capture> {
            Capture::from_jpeg(jpeg(200, 100))
        }
    }

    fn captured(worker: &Worker) -> Option<Vec<u8>> {
        worker.send(Command::Capture { preview: true });
        loop {
            if let Event::Captured {
                result, preview, ..
            } = worker.event_timeout(Duration::from_secs(5)).unwrap()
            {
                result.unwrap();
                return preview;
            }
        }
    }

    #[test]
    fn preview_is_the_live_view_frame() {
        let worker = spawn(Small);
        worker.send(Command::LiveView(true));
        assert_eq!(size(&captured(&worker).unwrap()), (64, 48));
    }

    #[test]
    fn no_preview_is_made_from_the_capture() {
        let worker = spawn(Small);
        assert_eq!(captured(&worker), None);
    }
}

#[cfg(test)]
mod orientation_tests {
    use std::io::Cursor;
    use std::time::Duration;

    use image::codecs::jpeg::JpegEncoder;

    use super::*;

    /// A picture white on its left half and black on its right.
    fn half_white() -> Vec<u8> {
        let rgb = image::RgbImage::from_fn(64, 32, |x, _| {
            image::Rgb(if x < 32 { [255; 3] } else { [0; 3] })
        });
        let mut jpeg = Vec::new();
        JpegEncoder::new(Cursor::new(&mut jpeg))
            .encode_image(&rgb)
            .unwrap();
        jpeg
    }

    /// The brightness of a JPEG's top left pixel.
    fn top_left(jpeg: &[u8]) -> u8 {
        image::load_from_memory(jpeg).unwrap().to_luma8()[(0, 0)][0]
    }

    /// A camera whose live view is red on the left and blue on the right,
    /// that records where it was asked to autofocus.
    struct Mounted {
        focused: Arc<Mutex<Vec<(f32, f32)>>>,
    }

    impl Camera for Mounted {
        plain!(controls settings set set_live_view);

        fn live_view(&mut self) -> Result<Frame> {
            std::thread::sleep(Duration::from_millis(5));
            // Red on its left half and blue on its right.
            let rgba = (0..16 * 16)
                .flat_map(|i| {
                    if i % 16 < 8 {
                        [255, 0, 0, 255]
                    } else {
                        [0, 0, 255, 255]
                    }
                })
                .collect();
            Ok(Frame {
                width: 16,
                height: 16,
                rgba,
            })
        }

        fn capture(&mut self) -> Result<Capture> {
            Capture::from_jpeg(half_white())
        }

        fn drives_focus(&self) -> bool {
            true
        }

        fn drive_focus(&mut self, drive: FocusDrive) -> Result<()> {
            if let FocusDrive::Auto(x, y) = drive {
                self.focused.lock().unwrap().push((x, y));
            }
            Ok(())
        }
    }

    fn next(worker: &Worker) -> Event {
        worker.event_timeout(Duration::from_secs(5)).unwrap()
    }

    /// C19: live view, the previews of a capture, and the point autofocus
    /// aims at are turned the way the camera is mounted, and the final image
    /// is kept as the camera made it.
    #[test]
    fn a_camera_mounted_upside_down_is_turned() {
        let focused = Arc::new(Mutex::new(Vec::new()));
        let camera = Mounted {
            focused: Arc::clone(&focused),
        };
        let worker = spawn(camera);
        assert!(matches!(next(&worker), Event::Opened { .. }));
        let upside_down = Orientation {
            upside_down: true,
            mirrored: false,
        };
        worker.send(Command::Orientation(upside_down));
        worker.send(Command::LiveView(true));
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        let frame = loop {
            if let Some((_, frame)) = worker.live_frame(0) {
                break frame;
            }
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        };
        assert_eq!(frame.rgba[..4], [0, 0, 255, 255]);
        assert_eq!(frame.rgba[frame.rgba.len() - 4..], [255, 0, 0, 255]);

        worker.send(Command::Capture { preview: true });
        let Event::Captured {
            result: Ok(capture),
            preview: Some(preview),
            ..
        } = next(&worker)
        else {
            panic!("no capture");
        };
        assert_eq!(capture.orientation, upside_down);
        assert_eq!(capture.full.data, half_white());
        assert!(top_left(&capture.high_res) < 64);
        let preview = image::load_from_memory(&preview).unwrap().to_rgb8();
        assert!(preview[(0, 0)][2] > 192, "{:?}", preview[(0, 0)]);

        worker.send(Command::Focus(FocusDrive::Auto(0.25, 0.75)));
        assert!(matches!(next(&worker), Event::Focused(Ok(()), _)));
        assert_eq!(*focused.lock().unwrap(), [(0.75, 0.25)]);

        // Mounted the right way up again, nothing is turned.
        worker.send(Command::Orientation(Orientation::default()));
        worker.send(Command::Capture { preview: false });
        let Event::Captured {
            result: Ok(capture),
            ..
        } = next(&worker)
        else {
            panic!("no capture");
        };
        assert!(capture.orientation.is_upright());
        assert!(top_left(&capture.high_res) > 192);
    }
}
