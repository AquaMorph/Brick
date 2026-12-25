//! Finds connected cameras, keeps one of them open (C5), and notices when
//! cameras come and go (C6).

use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui;

use super::{
    Backend, CameraInfo, CameraSettings, Capture, Control, FocusDrive, Frame, Orientation, Setting,
};
use brick_camera::worker::{Command, Event, Waker, Worker};

/// How often the connected cameras are listed.
const DETECT_INTERVAL: Duration = Duration::from_millis(if cfg!(test) { 20 } else { 2000 });
/// How long to wait before opening a camera again after it failed to open.
const RETRY_INTERVAL: Duration = Duration::from_secs(3);
/// Bound a requested switch without putting a deadline on long exposures
/// when the photographer stays on the same camera.
const SWITCH_TIMEOUT: Duration = Duration::from_secs(30);

/// The state of the camera connection, shown in the status bar (U3, C6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Connection {
    None,
    Connecting(CameraInfo),
    Connected(CameraInfo),
    /// The camera failed to open or was disconnected, with the reason.
    Lost(CameraInfo, String),
}

/// Something the rest of the program needs to act on.
pub enum CameraEvent {
    /// A camera was opened. Its settings need to be set for the active shot
    /// (CT7).
    Connected,
    /// The camera accepted a new value for a setting.
    SettingChanged(u64, Setting, String),
    SettingRejected(u64, String),
    /// A picture was taken, with the camera's settings at the time.
    Captured {
        capture: Capture,
        settings: Box<CameraSettings>,
        /// The low resolution preview as a JPEG, when one was asked for (P14).
        preview: Option<Vec<u8>>,
    },
    /// A picture was taken with the lens stabilizer on, the first since the
    /// camera was opened or since one was taken with it off (C16).
    StabilizerOn,
    /// The pending picture could not be taken or the camera was lost (C7).
    CaptureFailed(String),
    /// A camera operation other than capture failed (U5).
    Error(String),
}

type Backends = Arc<Mutex<Vec<Box<dyn Backend>>>>;

pub struct Cameras {
    backends: Backends,
    detected: Receiver<Vec<(usize, CameraInfo)>>,
    /// Connected cameras with the index of their backend.
    available: Vec<(usize, CameraInfo)>,
    wake: Waker,
    worker: Option<Worker>,
    connection: Connection,
    controls: Vec<Control>,
    settings: CameraSettings,
    /// Whether the open camera's lens focus can be driven (C13).
    drives_focus: bool,
    /// Whether the open camera's live view can preview the depth of field
    /// (CT17).
    previews_depth_of_field: bool,
    /// Whether live view previews the depth of field (CT17).
    depth_of_field: bool,
    /// The camera to connect to when it is available (C5).
    preferred: Option<String>,
    retry_at: Option<Instant>,
    next_request: u64,
    /// Settings changes sent to the camera that it has not answered yet.
    pending_sets: Vec<u64>,
    switching_since: Option<Instant>,
    capturing: bool,
    live_view: bool,
    /// How a webcam's power-line filter is set (C21).
    anti_flicker: brick_camera::AntiFlicker,
    /// Whether live view shows on the camera's own screen too (C15).
    camera_screen: bool,
    /// How a webcam's activity light is set (C20).
    activity_led: &'static str,
    /// Whether the lens stabilizer is turned off (C16).
    turn_off_stabilizer: bool,
    /// How the camera is mounted, which live view and captures are turned
    /// by (C19).
    orientation: Orientation,
    /// Whether a picture taken with the stabilizer on has been reported
    /// since the camera was opened or one was taken with it off (C16).
    stabilizer_reported: bool,
    live_sequence: u64,
    live_frame: Option<Arc<Frame>>,
    live_texture: Option<egui::TextureHandle>,
    /// Whether live view is shown black while a capture runs (C18).
    black_while_capturing: bool,
    /// The black shown in live view's place while a capture runs, the size
    /// of live view (C18).
    black_texture: Option<egui::TextureHandle>,
}

impl Cameras {
    /// Starts looking for cameras. `preferred` is the last used camera, which
    /// is opened as soon as it is found (C5).
    pub fn new(ctx: &egui::Context, preferred: Option<String>) -> Self {
        Self::with_backends(ctx, preferred, super::backends())
    }

    /// [`Cameras::new`] with only the cameras `backends` find.
    pub fn with_backends(
        ctx: &egui::Context,
        preferred: Option<String>,
        backends: Vec<Box<dyn Backend>>,
    ) -> Self {
        let repaint = ctx.clone();
        let wake: Waker = Arc::new(move || repaint.request_repaint());
        let backends: Backends = Arc::new(Mutex::new(backends));
        let (sender, detected) = mpsc::channel();
        let detect_backends = Arc::clone(&backends);
        let detect_wake = Arc::clone(&wake);
        thread::spawn(move || {
            let mut last = None;
            loop {
                let found = detect(&detect_backends);
                if last.as_ref() != Some(&found) {
                    if sender.send(found.clone()).is_err() {
                        return;
                    }
                    detect_wake();
                    last = Some(found);
                }
                thread::sleep(DETECT_INTERVAL);
            }
        });
        Self {
            backends,
            detected,
            available: Vec::new(),
            wake,
            worker: None,
            connection: Connection::None,
            controls: Vec::new(),
            settings: CameraSettings::default(),
            drives_focus: false,
            previews_depth_of_field: false,
            depth_of_field: false,
            preferred,
            retry_at: None,
            next_request: 0,
            pending_sets: Vec::new(),
            switching_since: None,
            capturing: false,
            live_view: false,
            anti_flicker: Default::default(),
            camera_screen: false,
            activity_led: brick_camera::OFF,
            turn_off_stabilizer: true,
            orientation: Orientation::default(),
            stabilizer_reported: false,
            live_sequence: 0,
            live_frame: None,
            live_texture: None,
            black_while_capturing: true,
            black_texture: None,
        }
    }

    /// Handles everything that happened since the last call. Called once per
    /// UI frame.
    pub fn poll(&mut self) -> Vec<CameraEvent> {
        let mut events = Vec::new();
        if let Some(found) = self.detected.try_iter().last() {
            self.available = found;
        }
        while let Some(event) = self.worker.as_ref().and_then(Worker::try_event) {
            self.handle(event, &mut events);
        }
        if self
            .switching_since
            .is_some_and(|start| start.elapsed() >= SWITCH_TIMEOUT)
            && (self.capturing || !self.pending_sets.is_empty())
        {
            self.timed_out(&mut events);
        }
        self.switch_if_ready();
        self.reconnect();
        events
    }

    /// Cameras that can be picked.
    pub fn available(&self) -> impl Iterator<Item = &CameraInfo> {
        self.available.iter().map(|(_, info)| info)
    }

    pub fn connection(&self) -> &Connection {
        &self.connection
    }

    pub fn is_connected(&self) -> bool {
        matches!(self.connection, Connection::Connected(_))
    }

    /// The settings the open camera supports.
    pub fn controls(&self) -> &[Control] {
        &self.controls
    }

    /// The open camera's current settings.
    pub fn settings(&self) -> &CameraSettings {
        &self.settings
    }

    /// Whether the open camera's lens focus can be driven from live view
    /// (C13).
    pub fn drives_focus(&self) -> bool {
        self.drives_focus && self.is_connected()
    }

    /// Whether the open camera's live view can preview the depth of field
    /// (CT17).
    pub fn previews_depth_of_field(&self) -> bool {
        self.previews_depth_of_field && self.is_connected()
    }

    /// Shows live view at the aperture a picture is taken at, or with the
    /// lens wide open (CT17). A failure arrives as a [`CameraEvent`].
    pub fn set_depth_of_field_preview(&mut self, on: bool) {
        if self.depth_of_field != on {
            self.depth_of_field = on;
            if self.previews_depth_of_field
                && let Some(worker) = self.connected_worker()
            {
                worker.send(Command::DepthOfField(on));
            }
        }
    }

    /// Moves the lens's focus. A failure arrives as a [`CameraEvent`].
    pub fn drive_focus(&mut self, drive: FocusDrive) {
        if self.drives_focus
            && let Some(worker) = self.connected_worker()
        {
            worker.send(Command::Focus(drive));
        }
    }

    /// Opens the camera with `id` in place of the open one and remembers it as
    /// the camera to reconnect to (C5).
    pub fn connect(&mut self, id: &str) {
        self.preferred = Some(id.to_owned());
        self.switch_if_ready();
        self.reconnect();
    }

    pub fn selected(&self) -> Option<&CameraInfo> {
        self.available()
            .find(|info| Some(&info.id) == self.preferred.as_ref())
            .or_else(|| self.current())
    }

    // The current worker owns the only copy of a capture until it replies.
    fn switch_if_ready(&mut self) {
        if self.current().map(|info| &info.id) == self.preferred.as_ref() {
            self.switching_since = None;
            return;
        }
        if self.capturing || !self.pending_sets.is_empty() {
            self.switching_since.get_or_insert_with(Instant::now);
            return;
        }
        self.close(Connection::None);
        self.retry_at = None;
    }

    /// Asks the camera to change a setting. The result arrives as a
    /// [`CameraEvent`]. [`Cameras::settings`] shows the new value right away,
    /// so several changes in a row each start from the one before (CT10).
    pub fn set(&mut self, setting: Setting, value: &str) -> Option<u64> {
        let request = self.next_request;
        self.connected_worker()?
            .send(Command::Set(request, setting, value.to_owned()));
        self.next_request += 1;
        self.pending_sets.push(request);
        self.settings.set(setting, Some(value.to_owned()));
        Some(request)
    }

    /// Turns live view on while a tab shows it, and off otherwise.
    pub fn set_live_view(&mut self, on: bool) {
        if self.live_view != on {
            self.live_view = on;
            if let Some(worker) = &self.worker {
                worker.send(Command::LiveView(on));
            }
        }
    }

    /// Sets a webcam's activity light, now and each time one connects (C20).
    pub fn set_activity_led(&mut self, mode: &'static str) {
        if self.activity_led != mode {
            self.activity_led = mode;
            self.apply_activity_led();
        }
    }

    fn apply_activity_led(&mut self) {
        if self
            .settings
            .activity_led
            .as_deref()
            .is_some_and(|mode| mode != self.activity_led)
        {
            self.set(Setting::ActivityLed, self.activity_led);
        }
    }

    /// Sets a webcam's power-line filter, now and each time one connects
    /// (C21).
    pub fn set_anti_flicker(&mut self, mode: brick_camera::AntiFlicker) {
        if self.anti_flicker != mode {
            self.anti_flicker = mode;
            if let Some(worker) = self.connected_worker() {
                worker.send(Command::AntiFlicker(mode));
            }
        }
    }

    /// Shows live view on the camera's own screen too while it runs, or not
    /// (C15, F28).
    pub fn set_camera_screen(&mut self, on: bool) {
        if self.camera_screen != on {
            self.camera_screen = on;
            if let Some(worker) = self.connected_worker() {
                worker.send(Command::CameraScreen(on));
            }
        }
    }

    /// Turns the lens stabilizer off, or leaves it as the lens's switch has
    /// it (C16).
    pub fn set_turn_off_stabilizer(&mut self, off: bool) {
        if self.turn_off_stabilizer != off {
            self.turn_off_stabilizer = off;
            if let Some(worker) = self.connected_worker() {
                worker.send(Command::TurnOffStabilizer(off));
            }
        }
    }

    /// How live view and captures are turned (C19).
    pub fn orientation(&self) -> Orientation {
        self.orientation
    }

    /// Turns live view and captures the way the camera is mounted (C19).
    /// Each capture records the orientation it was turned by.
    pub fn set_orientation(&mut self, orientation: Orientation) {
        if self.orientation != orientation {
            self.orientation = orientation;
            if let Some(worker) = self.connected_worker() {
                worker.send(Command::Orientation(orientation));
            }
        }
    }

    /// Shows live view black while a capture runs, or as it is (C18, F37).
    pub fn set_black_while_capturing(&mut self, on: bool) {
        self.black_while_capturing = on;
    }

    /// Whether live view is shown black for the running capture (C18).
    pub fn is_blacked_out(&self) -> bool {
        self.black_while_capturing && self.capturing
    }

    /// Starts a capture unless one is already running. Returns whether it
    /// started. With `preview`, a low resolution preview of the capture is
    /// made from live view (P14).
    pub fn capture(&mut self, preview: bool) -> bool {
        if self.capturing {
            return false;
        }
        let Some(worker) = self.connected_worker() else {
            return false;
        };
        worker.send(Command::Capture { preview });
        self.capturing = true;
        true
    }

    pub fn is_capturing(&self) -> bool {
        self.capturing
    }

    /// Waits up to `timeout` for a running capture to finish, so it can be
    /// written before the project closes (F9). Other events that arrive in
    /// the meantime are returned too.
    pub fn finish_capture(&mut self, timeout: Duration) -> Vec<CameraEvent> {
        let deadline = Instant::now() + timeout;
        let mut events = Vec::new();
        while self.capturing {
            let left = deadline.saturating_duration_since(Instant::now());
            let Some(event) = self.worker.as_ref().and_then(|w| w.event_timeout(left)) else {
                self.timed_out(&mut events);
                break;
            };
            self.handle(event, &mut events);
        }
        events
    }

    /// The newest live view frame as a texture, or black the same size
    /// while a capture runs and live view is blacked out (C18). Live view
    /// keeps arriving meanwhile, so the newest frame shows once it is done.
    pub fn live_texture(&mut self, ctx: &egui::Context) -> Option<&egui::TextureHandle> {
        let worker = self.connected_worker()?;
        if let Some((sequence, frame)) = worker.live_frame(self.live_sequence) {
            self.live_sequence = sequence;
            self.live_frame = Some(Arc::clone(&frame));
            let size = [frame.width as usize, frame.height as usize];
            let image = egui::ColorImage::from_rgba_unmultiplied(size, &frame.rgba);
            match &mut self.live_texture {
                Some(texture) => texture.set(image, egui::TextureOptions::LINEAR),
                None => {
                    self.live_texture =
                        Some(ctx.load_texture("live_view", image, egui::TextureOptions::LINEAR));
                }
            }
        }
        if !self.is_blacked_out() {
            return self.live_texture.as_ref();
        }
        let size = self.live_texture.as_ref()?.resolution();
        if self
            .black_texture
            .as_ref()
            .is_none_or(|t| t.resolution() != size)
        {
            let image = egui::ColorImage::filled(size, egui::Color32::BLACK);
            self.black_texture =
                Some(ctx.load_texture("live_view_black", image, egui::TextureOptions::LINEAR));
        }
        self.black_texture.as_ref()
    }

    /// The newest live view frame shown by [`Cameras::live_texture`].
    pub fn live_frame(&self) -> Option<&Arc<Frame>> {
        self.live_frame.as_ref()
    }

    /// Counts the live view frames taken in by [`Cameras::live_texture`],
    /// so a frame shown after a moment can be told from one before it.
    pub fn live_sequence(&self) -> u64 {
        self.live_sequence
    }

    /// Whether the camera has yet to answer the change [`Cameras::set`]
    /// asked for as `request`.
    pub fn is_set_pending(&self, request: u64) -> bool {
        self.pending_sets.contains(&request)
    }

    fn connected_worker(&self) -> Option<&Worker> {
        if self.is_connected() {
            self.worker.as_ref()
        } else {
            None
        }
    }

    fn current(&self) -> Option<&CameraInfo> {
        match &self.connection {
            Connection::None => None,
            Connection::Connecting(info)
            | Connection::Connected(info)
            | Connection::Lost(info, _) => Some(info),
        }
    }

    fn timed_out(&mut self, events: &mut Vec<CameraEvent>) {
        // Retire this worker along with its pending requests. A late reply
        // must never be attributed to the next camera or project.
        self.handle(
            Event::Lost(super::Error::Failed(t!("camera-reply-timeout"))),
            events,
        );
    }

    fn handle(&mut self, event: Event, events: &mut Vec<CameraEvent>) {
        match event {
            Event::Opened {
                controls,
                settings,
                focus,
                depth_of_field,
            } => {
                self.controls = controls;
                self.settings = settings;
                self.drives_focus = focus;
                self.previews_depth_of_field = depth_of_field;
                self.stabilizer_reported = false;
                if let Connection::Connecting(info) = &self.connection {
                    self.connection = Connection::Connected(info.clone());
                }
                self.apply_activity_led();
                if let Some(worker) = &self.worker {
                    // The screen is picked before live view starts, so it
                    // never lights up first.
                    worker.send(Command::CameraScreen(self.camera_screen));
                    worker.send(Command::TurnOffStabilizer(self.turn_off_stabilizer));
                    worker.send(Command::Orientation(self.orientation));
                    if depth_of_field && self.depth_of_field {
                        worker.send(Command::DepthOfField(true));
                    }
                    if self.live_view {
                        worker.send(Command::LiveView(true));
                    }
                    // Once live view runs, as a webcam that only takes the
                    // change while it streams would be started twice.
                    worker.send(Command::AntiFlicker(self.anti_flicker));
                }
                events.push(CameraEvent::Connected);
            }
            Event::Set {
                request,
                setting,
                value,
                result,
                settings,
            } => {
                // Until every change is answered, the camera's settings lack
                // the later ones.
                self.pending_sets.retain(|&id| id != request);
                if self.pending_sets.is_empty() {
                    let led_unknown = self.settings.activity_led.is_none();
                    self.settings = settings;
                    // A webcam waiting for its picture to come back does not
                    // say how its light is, so the light is set once it does.
                    if led_unknown {
                        self.apply_activity_led();
                    }
                }
                match result {
                    Ok(()) => events.push(CameraEvent::SettingChanged(request, setting, value)),
                    Err(e) => events.push(CameraEvent::SettingRejected(
                        request,
                        t!(
                            "camera-set-failed",
                            setting = setting.in_sentence(),
                            value = value.as_str(),
                            error = e.to_string()
                        ),
                    )),
                }
            }
            Event::LiveViewFailed(e) => {
                events.push(CameraEvent::Error(t!(
                    "camera-live-view-failed",
                    error = e.to_string()
                )));
            }
            Event::DepthOfField(result) => {
                if let Err(e) = result {
                    events.push(CameraEvent::Error(t!(
                        "camera-depth-of-field-failed",
                        error = e.to_string()
                    )));
                }
            }
            Event::Focused(result) => {
                if let Err(e) = result {
                    events.push(CameraEvent::Error(t!(
                        "camera-focus-failed",
                        error = e.to_string()
                    )));
                }
            }
            Event::Captured {
                result,
                settings,
                preview,
                stabilizer,
            } => {
                self.capturing = false;
                match stabilizer {
                    Some(true) if !self.stabilizer_reported => {
                        self.stabilizer_reported = true;
                        events.push(CameraEvent::StabilizerOn);
                    }
                    Some(false) => self.stabilizer_reported = false,
                    _ => {}
                }
                match result {
                    Ok(capture) => events.push(CameraEvent::Captured {
                        capture,
                        settings: Box::new(settings),
                        preview,
                    }),
                    Err(e) => events.push(CameraEvent::CaptureFailed(t!(
                        "camera-capture-failed",
                        error = e.to_string()
                    ))),
                }
            }
            Event::Lost(error) => {
                for request in self.pending_sets.drain(..) {
                    events.push(CameraEvent::SettingRejected(request, error.to_string()));
                }
                if self.capturing {
                    events.push(CameraEvent::CaptureFailed(t!(
                        "camera-capture-failed",
                        error = error.to_string()
                    )));
                }
                let info = self.current().cloned();
                self.close(Connection::None);
                if let Some(info) = info {
                    self.connection = Connection::Lost(info, error.to_string());
                }
                self.retry_at = Some(Instant::now() + RETRY_INTERVAL);
            }
        }
    }

    /// Opens the preferred camera if nothing is open and it is connected.
    fn reconnect(&mut self) {
        if self.worker.is_some() || self.retry_at.is_some_and(|at| Instant::now() < at) {
            return;
        }
        let Some(preferred) = &self.preferred else {
            return;
        };
        let Some((backend, info)) = self
            .available
            .iter()
            .find(|(_, info)| &info.id == preferred)
            .cloned()
        else {
            return;
        };
        self.retry_at = None;
        let backends = Arc::clone(&self.backends);
        let id = info.id.clone();
        let open = Box::new(move || lock(&backends)[backend].open(&id));
        self.worker = Some(Worker::spawn(open, Arc::clone(&self.wake)));
        self.connection = Connection::Connecting(info);
    }

    /// Closes the open camera and waits up to `timeout` for it to be let
    /// go, so what the program changed on it is put back before the program
    /// ends (C16, C20).
    pub fn close_and_wait(&mut self, timeout: Duration) {
        if let Some(worker) = self.worker.take() {
            worker.stop(timeout);
        }
        self.preferred = None;
        self.close(Connection::None);
    }

    /// Drops the open camera, stopping its worker.
    fn close(&mut self, connection: Connection) {
        self.worker = None;
        self.connection = connection;
        self.controls.clear();
        self.settings = CameraSettings::default();
        self.drives_focus = false;
        self.pending_sets.clear();
        self.switching_since = None;
        self.capturing = false;
        self.live_sequence = 0;
        self.live_frame = None;
        self.live_texture = None;
        self.black_texture = None;
    }
}

/// The camera backends, which a panic in one while it was asked for its
/// cameras or opened one does not take from the rest.
fn lock(backends: &Backends) -> MutexGuard<'_, Vec<Box<dyn Backend>>> {
    backends.lock().unwrap_or_else(PoisonError::into_inner)
}

fn detect(backends: &Backends) -> Vec<(usize, CameraInfo)> {
    lock(backends)
        .iter_mut()
        .enumerate()
        .flat_map(|(index, backend)| {
            // One that panics finds none, and the rest are still asked.
            let found = brick_background::guarded(|| backend.detect(), |_| Vec::new());
            found.into_iter().map(move |info| (index, info))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::Sender;

    use super::*;
    use crate::camera::{Camera, Error, Original, Result};

    const ID: &str = "fake";
    const WAIT: Duration = Duration::from_secs(5);

    /// A camera the test drives. Each settings change and live view frame
    /// waits at a gate until the test lets it through, and the camera is
    /// unplugged once the test drops its side of the gate.
    struct Fake {
        settings: CameraSettings,
        gate: Receiver<()>,
        /// Told each time the camera starts waiting at the gate.
        waiting: Sender<()>,
        /// Whether the lens stabilizer is on for each picture to be taken,
        /// in order (C16).
        stabilizers: Vec<Option<bool>>,
        stabilizer: Option<bool>,
        /// How its activity light is, or `None` while it does not tell.
        light: Arc<Mutex<Option<String>>>,
        /// Its power-line filter (C21).
        filter: Arc<Mutex<i32>>,
        /// Told each time the stabilizer is turned off or back.
        turned_off: Option<Sender<bool>>,
    }

    impl Fake {
        fn pass(&self) -> Result<()> {
            let _ = self.waiting.send(());
            self.gate
                .recv()
                .map_err(|_| Error::Disconnected("unplugged".into()))
        }
    }

    impl Camera for Fake {
        fn controls(&self) -> Vec<Control> {
            Vec::new()
        }

        fn settings(&self) -> CameraSettings {
            CameraSettings {
                activity_led: self.light.lock().unwrap().clone(),
                ..self.settings.clone()
            }
        }

        fn set(&mut self, setting: Setting, value: &str) -> Result<()> {
            self.pass()?;
            if setting == Setting::ActivityLed {
                *self.light.lock().unwrap() = Some(value.to_owned());
            } else {
                self.settings.set(setting, Some(value.to_owned()));
            }
            Ok(())
        }

        fn set_live_view(&mut self, _: bool) -> Result<()> {
            Ok(())
        }

        fn live_view(&mut self) -> Result<Frame> {
            self.pass()?;
            Ok(Frame {
                width: 1,
                height: 1,
                rgba: vec![0; 4],
            })
        }

        fn turn_off_stabilizer(&mut self, off: bool) -> Result<()> {
            if let Some(turned_off) = &self.turned_off {
                let _ = turned_off.send(off);
            }
            Ok(())
        }

        fn stabilizer(&self) -> Option<bool> {
            self.stabilizer
        }

        fn power_line_frequency(&self) -> Option<i32> {
            Some(*self.filter.lock().unwrap())
        }

        fn set_power_line_frequency(&mut self, value: i32) -> Result<()> {
            *self.filter.lock().unwrap() = value;
            Ok(())
        }

        fn capture(&mut self) -> Result<Capture> {
            if !self.stabilizers.is_empty() {
                self.stabilizer = self.stabilizers.remove(0);
            }
            Ok(Capture {
                orientation: Default::default(),
                full: Original {
                    extension: "jpg".into(),
                    data: vec![1],
                },
                high_res: vec![1],
            })
        }
    }

    /// Always finds the fake camera, and opens the next one plugged in.
    struct Port(Receiver<Fake>);

    impl Backend for Port {
        fn detect(&mut self) -> Vec<CameraInfo> {
            vec![CameraInfo {
                id: ID.into(),
                name: "Fake".into(),
            }]
        }

        fn open(&mut self, _: &str) -> Result<Box<dyn Camera>> {
            match self.0.try_recv() {
                Ok(camera) => Ok(Box::new(camera)),
                Err(_) => Err(Error::Failed("nothing is plugged in".into())),
            }
        }
    }

    /// The test's side of a fake camera: its gate, and word that it waits.
    struct Plug {
        gate: Sender<()>,
        waiting: Receiver<()>,
        light: Arc<Mutex<Option<String>>>,
        filter: Arc<Mutex<i32>>,
    }

    impl Plug {
        /// Lets the camera's next change or frame through.
        fn let_through(&self) {
            self.waiting.recv_timeout(WAIT).unwrap();
            self.gate.send(()).unwrap();
        }
    }

    fn plug_in(port: &Sender<Fake>) -> Plug {
        plug_in_lit(port, None)
    }

    fn plug_in_lit(port: &Sender<Fake>, light: Option<&str>) -> Plug {
        let light = Arc::new(Mutex::new(light.map(str::to_owned)));
        let filter = Arc::new(Mutex::new(3));
        let (gate, gate_rx) = mpsc::channel();
        let (waiting_tx, waiting) = mpsc::channel();
        port.send(Fake {
            settings: CameraSettings::default(),
            gate: gate_rx,
            waiting: waiting_tx,
            stabilizers: Vec::new(),
            stabilizer: None,
            light: Arc::clone(&light),
            filter: Arc::clone(&filter),
            turned_off: None,
        })
        .unwrap();
        Plug {
            gate,
            waiting,
            light,
            filter,
        }
    }

    /// Cameras that prefer the fake camera, and the port to plug it into.
    fn cameras() -> (Cameras, Sender<Fake>) {
        let (port, plugged) = mpsc::channel();
        let backends: Vec<Box<dyn Backend>> = vec![Box::new(Port(plugged))];
        let cameras = Cameras::with_backends(&egui::Context::default(), Some(ID.into()), backends);
        (cameras, port)
    }

    /// Polls until `done` holds, returning the events seen on the way.
    fn poll_until(
        cameras: &mut Cameras,
        done: impl Fn(&Cameras, &[CameraEvent]) -> bool,
    ) -> Vec<CameraEvent> {
        let deadline = Instant::now() + WAIT;
        let mut events = Vec::new();
        loop {
            events.extend(cameras.poll());
            if done(cameras, &events) {
                return events;
            }
            assert!(Instant::now() < deadline, "timed out");
            thread::sleep(Duration::from_millis(1));
        }
    }

    fn iso(cameras: &Cameras) -> Option<&str> {
        cameras.settings().get(Setting::Iso)
    }

    #[test]
    fn the_preferred_camera_is_opened_once_found() {
        let (mut cameras, port) = cameras();
        let _plug = plug_in(&port);
        let events = poll_until(&mut cameras, |c, _| c.is_connected());
        assert!(matches!(events.as_slice(), [CameraEvent::Connected]));
        assert_eq!(
            cameras.connection(),
            &Connection::Connected(CameraInfo {
                id: ID.into(),
                name: "Fake".into(),
            })
        );
    }

    #[test]
    fn changes_show_until_the_camera_has_answered_them_all() {
        let (mut cameras, port) = cameras();
        let plug = plug_in(&port);
        poll_until(&mut cameras, |c, _| c.is_connected());

        cameras.set(Setting::Iso, "200");
        cameras.set(Setting::Iso, "400");
        assert_eq!(iso(&cameras), Some("400"));
        // The camera's answer to the first change lacks the second, which
        // must still show (CT10).
        plug.let_through();
        let answered = |_: &Cameras, events: &[CameraEvent]| {
            events
                .iter()
                .any(|e| matches!(e, CameraEvent::SettingChanged(..)))
        };
        poll_until(&mut cameras, answered);
        assert_eq!(iso(&cameras), Some("400"));
        plug.let_through();
        poll_until(&mut cameras, answered);
        assert_eq!(iso(&cameras), Some("400"));
    }

    fn led(cameras: &Cameras) -> Option<&str> {
        cameras.settings().get(Setting::ActivityLed)
    }

    /// Answers the camera's next change.
    fn answer(cameras: &mut Cameras, plug: &Plug) -> Vec<CameraEvent> {
        plug.let_through();
        poll_until(cameras, |_, events| {
            events
                .iter()
                .any(|e| matches!(e, CameraEvent::SettingChanged(..)))
        })
    }

    /// C20: the light is set on each connection, and only where it differs.
    #[test]
    fn the_activity_led_is_set_each_time_a_webcam_connects() {
        let (mut cameras, port) = cameras();
        cameras.set_activity_led("Blink");
        for _ in 0..2 {
            let plug = plug_in_lit(&port, Some("Auto"));
            cameras.retry_at = None;
            poll_until(&mut cameras, |c, _| c.is_connected());
            let events = answer(&mut cameras, &plug);
            assert!(matches!(
                events.last(),
                Some(CameraEvent::SettingChanged(_, Setting::ActivityLed, mode)) if mode == "Blink"
            ));
            assert_eq!(led(&cameras), Some("Blink"));
            assert!(cameras.pending_sets.is_empty());

            cameras.set_live_view(true);
            plug.waiting.recv_timeout(WAIT).unwrap();
            drop(plug);
            poll_until(&mut cameras, |c, _| {
                matches!(c.connection(), Connection::Lost(..))
            });
            cameras.set_live_view(false);
        }
    }

    /// C20: a change made while the light cannot be read is not lost.
    #[test]
    fn the_activity_led_is_set_once_the_webcam_tells_it_again() {
        let (mut cameras, port) = cameras();
        let plug = plug_in_lit(&port, None);
        poll_until(&mut cameras, |c, _| c.is_connected());
        cameras.set_activity_led("On");
        assert!(cameras.pending_sets.is_empty());

        // The fake camera tells its light again after its next change.
        plug.light.lock().unwrap().replace("Auto".into());
        cameras.set(Setting::Iso, "200");
        answer(&mut cameras, &plug);
        assert_eq!(led(&cameras), Some("On"));
        answer(&mut cameras, &plug);
        assert_eq!(led(&cameras), Some("On"));
        assert_eq!(plug.light.lock().unwrap().as_deref(), Some("On"));
        assert!(cameras.pending_sets.is_empty());
    }

    /// C21: the filter is set on each connection and when the choice changes,
    /// and put back when the webcam is closed.
    #[test]
    fn the_power_line_filter_is_set_while_a_webcam_is_open() {
        use brick_camera::AntiFlicker;
        let wait_for = |plug: &Plug, filter| {
            let deadline = Instant::now() + WAIT;
            while *plug.filter.lock().unwrap() != filter {
                assert!(Instant::now() < deadline, "timed out");
                thread::sleep(Duration::from_millis(1));
            }
        };
        let (mut cameras, port) = cameras();
        cameras.set_anti_flicker(AntiFlicker::Hz50);
        for live_view in [true, false] {
            let plug = plug_in(&port);
            cameras.retry_at = None;
            poll_until(&mut cameras, |c, _| c.is_connected());
            wait_for(&plug, 1);
            if live_view {
                // Unplugged while it waits for a live view frame.
                cameras.set_live_view(true);
                plug.waiting.recv_timeout(WAIT).unwrap();
                drop(plug);
                poll_until(&mut cameras, |c, _| {
                    matches!(c.connection(), Connection::Lost(..))
                });
                cameras.set_live_view(false);
                continue;
            }
            cameras.set_anti_flicker(AntiFlicker::Camera);
            wait_for(&plug, 3);
            cameras.set_anti_flicker(AntiFlicker::Hz60);
            wait_for(&plug, 2);
            cameras.close_and_wait(WAIT);
            assert_eq!(*plug.filter.lock().unwrap(), 3);
        }
    }

    #[test]
    fn a_stalled_switch_retires_each_request_once() {
        let (mut cameras, port) = cameras();
        let plug = plug_in(&port);
        poll_until(&mut cameras, |c, _| c.is_connected());
        let id = cameras.set(Setting::Iso, "200").unwrap();
        plug.waiting.recv_timeout(WAIT).unwrap();
        assert!(cameras.capture(true));
        cameras.connect("second");
        assert!(cameras.poll().is_empty());
        cameras.switching_since = Some(Instant::now().checked_sub(SWITCH_TIMEOUT).unwrap());
        assert!(matches!(cameras.poll().as_slice(), [
            CameraEvent::SettingRejected(request, _), CameraEvent::CaptureFailed(_)
        ] if *request == id));
        assert!(!cameras.is_capturing());
        drop(plug);
        assert!(cameras.poll().is_empty());
    }

    #[test]
    fn closing_after_a_timeout_detaches_the_late_capture() {
        let (mut cameras, port) = cameras();
        let plug = plug_in(&port);
        poll_until(&mut cameras, |c, _| c.is_connected());
        cameras.set_live_view(true);
        plug.waiting.recv_timeout(WAIT).unwrap();
        assert!(cameras.capture(true));
        assert!(matches!(
            cameras.finish_capture(Duration::ZERO).as_slice(),
            [CameraEvent::CaptureFailed(_)]
        ));
        assert!(!cameras.is_capturing());
        drop(plug);
        assert!(cameras.poll().is_empty());
    }

    #[test]
    fn a_camera_lost_during_a_capture_says_so_and_is_opened_again_later() {
        let (mut cameras, port) = cameras();
        let plug = plug_in(&port);
        poll_until(&mut cameras, |c, _| c.is_connected());
        cameras.set_live_view(true);
        plug.let_through();
        // The camera is unplugged while it waits for a live view frame, with
        // a capture asked for that it never takes.
        plug.waiting.recv_timeout(WAIT).unwrap();
        assert!(cameras.capture(true));
        drop(plug);
        let events = poll_until(&mut cameras, |c, _| {
            matches!(c.connection(), Connection::Lost(..))
        });
        assert!(
            events
                .iter()
                .any(|e| matches!(e, CameraEvent::CaptureFailed(_))),
            "the lost capture was not reported"
        );
        assert!(!cameras.is_capturing());
        assert!(cameras.settings().is_empty());

        // It is not opened again at once (C6)...
        let _plug = plug_in(&port);
        assert!(cameras.poll().is_empty());
        assert!(matches!(cameras.connection(), Connection::Lost(..)));
        // ...but once the wait is over.
        cameras.retry_at = Some(Instant::now());
        let events = poll_until(&mut cameras, |c, _| c.is_connected());
        assert!(matches!(events.as_slice(), [CameraEvent::Connected]));
    }

    #[test]
    fn a_camera_that_fails_to_open_is_tried_again_later() {
        let (mut cameras, port) = cameras();
        poll_until(&mut cameras, |c, _| {
            matches!(c.connection(), Connection::Lost(..))
        });
        assert!(cameras.poll().is_empty());
        assert!(matches!(cameras.connection(), Connection::Lost(..)));

        let _plug = plug_in(&port);
        cameras.retry_at = Some(Instant::now());
        poll_until(&mut cameras, |c, _| c.is_connected());
    }

    /// C18: while a capture runs live view is black, the size live view
    /// is, unless Settings shows it as it is (F37).
    #[test]
    fn live_view_is_black_while_capturing() {
        let ctx = egui::Context::default();
        let (mut cameras, port) = cameras();
        let plug = plug_in(&port);
        poll_until(&mut cameras, |c, _| c.is_connected());
        cameras.set_live_view(true);
        plug.let_through();
        let deadline = Instant::now() + WAIT;
        let live = loop {
            cameras.poll();
            if let Some(texture) = cameras.live_texture(&ctx) {
                break texture.clone();
            }
            assert!(Instant::now() < deadline, "timed out");
            thread::sleep(Duration::from_millis(1));
        };
        assert!(!cameras.is_blacked_out());

        assert!(cameras.capture(false));
        assert!(cameras.is_blacked_out());
        let black = cameras.live_texture(&ctx).unwrap().clone();
        assert_ne!(black.id(), live.id());
        assert_eq!(black.resolution(), live.resolution());

        cameras.set_black_while_capturing(false);
        assert!(!cameras.is_blacked_out());
        assert_eq!(cameras.live_texture(&ctx).unwrap().id(), live.id());
        drop(plug);
    }

    /// C16: the stabilizer is turned off as the setting asks when the camera
    /// opens, and a picture taken with it on is reported once, until one is
    /// taken with it off.
    #[test]
    fn a_stabilizer_left_on_is_reported_once() {
        let (mut cameras, port) = cameras();
        let (gate, gate_rx) = mpsc::channel();
        let (waiting_tx, _waiting) = mpsc::channel();
        let (turned_off_tx, turned_off) = mpsc::channel();
        port.send(Fake {
            settings: CameraSettings::default(),
            gate: gate_rx,
            waiting: waiting_tx,
            stabilizers: vec![Some(true), Some(true), None, Some(false), Some(true)],
            stabilizer: None,
            light: Arc::default(),
            filter: Arc::default(),
            turned_off: Some(turned_off_tx),
        })
        .unwrap();
        cameras.set_turn_off_stabilizer(false);
        poll_until(&mut cameras, |c, _| c.is_connected());
        assert_eq!(turned_off.recv_timeout(WAIT), Ok(false));
        cameras.set_turn_off_stabilizer(true);
        assert_eq!(turned_off.recv_timeout(WAIT), Ok(true));

        let mut reported = Vec::new();
        for _ in 0..5 {
            assert!(cameras.capture(false));
            let events = poll_until(&mut cameras, |c, _| !c.is_capturing());
            reported.push(
                events
                    .iter()
                    .any(|e| matches!(e, CameraEvent::StabilizerOn)),
            );
        }
        assert_eq!(reported, [true, false, false, false, true]);
        drop(gate);
    }

    /// Lists the fake camera while it is in the test's hands.
    struct Shelf {
        there: Arc<Mutex<bool>>,
        port: Port,
    }

    impl Backend for Shelf {
        fn detect(&mut self) -> Vec<CameraInfo> {
            if *self.there.lock().unwrap() {
                self.port.detect()
            } else {
                Vec::new()
            }
        }

        fn open(&mut self, id: &str) -> Result<Box<dyn Camera>> {
            self.port.open(id)
        }
    }

    /// C5, C6: a camera plugged in while the program runs is listed, and
    /// opened if it is the one last used.
    #[test]
    fn a_camera_plugged_in_later_is_found_and_opened() {
        let there = Arc::new(Mutex::new(false));
        for preferred in [Some(ID), None] {
            *there.lock().unwrap() = false;
            let (port, plugged) = mpsc::channel();
            let shelf = Shelf {
                there: Arc::clone(&there),
                port: Port(plugged),
            };
            let ctx = egui::Context::default();
            let preferred_id = preferred.map(str::to_owned);
            let mut cameras = Cameras::with_backends(&ctx, preferred_id, vec![Box::new(shelf)]);
            // It has been looked for, and is not there.
            thread::sleep(3 * DETECT_INTERVAL);
            cameras.poll();
            assert_eq!(cameras.available().count(), 0);
            assert_eq!(*cameras.connection(), Connection::None);
            let _plug = plug_in(&port);
            *there.lock().unwrap() = true;
            poll_until(&mut cameras, |c, _| c.available().count() == 1);
            if preferred.is_some() {
                poll_until(&mut cameras, |c, _| c.is_connected());
            } else {
                // Another camera waits to be picked (C5).
                assert_eq!(*cameras.connection(), Connection::None);
            }
            *there.lock().unwrap() = false;
            poll_until(&mut cameras, |c, _| c.available().count() == 0);
        }
    }

    /// Panics the first time it opens a camera.
    struct PanicsOnce(bool);

    impl Backend for PanicsOnce {
        fn detect(&mut self) -> Vec<CameraInfo> {
            vec![CameraInfo {
                id: ID.into(),
                name: ID.into(),
            }]
        }

        fn open(&mut self, _: &str) -> Result<Box<dyn Camera>> {
            assert!(std::mem::replace(&mut self.0, true), "a backend bug");
            Err(Error::Failed("asked again".into()))
        }
    }

    struct NeverDetects;

    impl Backend for NeverDetects {
        fn detect(&mut self) -> Vec<CameraInfo> {
            panic!("a backend bug")
        }

        fn open(&mut self, _: &str) -> Result<Box<dyn Camera>> {
            unreachable!()
        }
    }

    #[test]
    fn a_backend_that_panics_hides_no_other_cameras() {
        let backends: Backends = Arc::new(Mutex::new(vec![
            Box::new(NeverDetects),
            Box::new(PanicsOnce(false)),
        ]));
        for _ in 0..2 {
            let found = detect(&backends);
            assert_eq!(found.len(), 1);
            assert_eq!(found[0].0, 1);
        }
    }

    #[test]
    fn a_backend_that_panicked_is_asked_again() {
        let backends: Vec<Box<dyn Backend>> = vec![Box::new(PanicsOnce(false))];
        let ctx = egui::Context::default();
        let mut cameras = Cameras::with_backends(&ctx, Some(ID.into()), backends);
        poll_until(
            &mut cameras,
            |c, _| matches!(c.connection(), Connection::Lost(_, e) if e.contains("asked again")),
        );
    }
}
