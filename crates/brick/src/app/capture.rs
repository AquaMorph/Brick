//! Cameras, captures, and the lights waiting for a capture (C5-C7, CT5, CT7).

use super::*;

/// Where a capture is saved once the camera delivers it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CaptureTarget {
    /// A test shot of a shot (CT5).
    Test(ShotKey),
    Flicker,
    /// A frame inserted into a take at a timeline position (AT13), in place
    /// of the frame `replace` and its holds just after it, when there is
    /// one (AT47).
    Frame {
        shot: ShotKey,
        take: u32,
        at: usize,
        replace: Option<Replaces>,
    },
}

/// What the camera was asked for and has not answered yet, so each answer
/// reaches the shot it was asked for, wherever that shot has moved to.
#[derive(Default)]
pub(super) struct Pending {
    /// Where the running capture goes.
    pub(super) capture: Option<CaptureTarget>,
    /// Setting changes the user asked for that the camera has not confirmed
    /// yet, with the shot to save them to (CT7).
    pub(super) settings: Vec<(ShotKey, u64)>,
}

/// What to do with something the camera did.
pub(super) enum Answer {
    /// Save a setting the camera confirmed to the shot it was asked for
    /// (CT7).
    Setting(ShotKey, Setting, String),
    /// Save a capture where it was asked for (CT5, AT13).
    Capture {
        target: CaptureTarget,
        capture: Capture,
        settings: Box<CameraSettings>,
        preview: Option<Vec<u8>>,
    },
    /// Warn that a picture was taken with the lens stabilizer on (C16).
    StabilizerOn,
    /// Show an error (U5).
    Error(String),
}

impl Pending {
    /// Only the capture's own result consumes its target. A single poll
    /// can deliver an unrelated error followed by a successful capture.
    pub(super) fn answer(&mut self, event: CameraEvent) -> Option<Answer> {
        match event {
            // Changes asked of a camera before it opened are never answered.
            CameraEvent::Connected => {
                self.settings.clear();
                None
            }
            CameraEvent::SettingRejected(request, message) => {
                self.settings.retain(|(_, id)| *id != request);
                Some(Answer::Error(message))
            }
            CameraEvent::SettingChanged(request, setting, value) => {
                let index = self.settings.iter().position(|(_, id)| *id == request)?;
                let (key, _) = self.settings.swap_remove(index);
                Some(Answer::Setting(key, setting, value))
            }
            CameraEvent::Captured {
                capture,
                settings,
                preview,
            } => Some(match self.capture.take() {
                Some(target) => Answer::Capture {
                    target,
                    capture,
                    settings,
                    preview,
                },
                None => Answer::Error(t!("error-unexpected-capture")),
            }),
            CameraEvent::StabilizerOn => Some(Answer::StabilizerOn),
            CameraEvent::CaptureFailed(message) => {
                self.capture = None;
                Some(Answer::Error(message))
            }
            CameraEvent::Error(message) => Some(Answer::Error(message)),
        }
    }
}

/// How long closing a project waits for a running capture to be written (F9).
pub(super) const CAPTURE_TIMEOUT: Duration = Duration::from_secs(30);

/// The longest a capture waits for the lights to be set for its frame
/// (LT11).
pub(super) const LIGHTS_TIMEOUT: Duration = Duration::from_secs(5);

/// The longest a capture waits for the MOCO rig to get into position for
/// its frame, longer than any axis is given to settle (MC5, MC8), besides
/// what a DSLR's lens needs for its steps (C22).
pub(super) const RIG_TIMEOUT: Duration = Duration::from_secs(45);

/// The longest quitting waits for the MOCO rig to be told to stop (MC9).
pub(super) const RIG_CLOSE: Duration = Duration::from_millis(500);

/// The longest quitting waits for the camera to be let go, longer than it
/// is given to send a live view frame (C20).
pub(super) const CAMERA_CLOSE: Duration = Duration::from_secs(3);

/// A frame to capture once the lights are set for it (LT11).
#[derive(Debug, Clone, Copy)]
pub(super) struct HeldCapture {
    pub(super) shot: ShotKey,
    pub(super) take: u32,
    pub(super) at: usize,
    /// The frame it replaces, if it does (AT47).
    pub(super) replace: Option<Replaces>,
    pub(super) since: Instant,
}

impl BrickApp {
    pub(super) fn cinematography_action(&mut self, action: cinematography::Action) {
        let active_key = self.active_shot_key();
        match action {
            cinematography::Action::Connect(id) => {
                self.cameras.connect(&id);
                if let Err(e) = self.settings.set_last_camera(&id) {
                    self.errors
                        .push(t!("error-save-last-camera", error = e.to_string()));
                }
            }
            cinematography::Action::Set(setting, value) => {
                if let Some(key) = active_key
                    && let Some(request) = self.cameras.set(setting, &value)
                {
                    self.pending.settings.push((key, request));
                }
            }
            cinematography::Action::TestShot => {
                if let Some(key) = active_key
                    && self.cameras.capture(false)
                {
                    self.pending.capture = Some(CaptureTarget::Test(key));
                    self.sound_effects.play(Effect::CaptureStart);
                }
            }
            cinematography::Action::Flicker => {
                if active_key.is_some() && self.cameras.capture(false) {
                    self.pending.capture = Some(CaptureTarget::Flicker);
                } else {
                    self.cinematography.stop_flicker();
                }
            }
            cinematography::Action::Focus(drive) => {
                self.cameras.drive_focus(drive);
            }
            cinematography::Action::Orientation(orientation) => {
                let shot = self
                    .project
                    .as_ref()
                    .and_then(brick_project::Project::active)
                    .map(brick_project::TakeId::shot_id);
                if let Some(project) = &mut self.project
                    && let Some(shot) = shot
                {
                    match project.set_shot_orientation(shot, orientation) {
                        Ok(()) => self.cameras.set_orientation(orientation),
                        Err(e) => self
                            .errors
                            .push(t!("error-save-orientation", error = e.to_string())),
                    }
                }
            }
            cinematography::Action::UseTestSettings(number) => {
                self.use_test_settings(number);
            }
            cinematography::Action::Guides(guides) => {
                if let Some(project) = &mut self.project
                    && let Err(e) = project.set_guides(guides)
                {
                    self.errors
                        .push(t!("error-save-guides", error = e.to_string()));
                }
            }
        }
    }

    pub(super) fn animation_action(&mut self, action: animation::Action) {
        match action {
            animation::Action::Capture { at, replace } => {
                let Some(project) = &self.project else {
                    return;
                };
                let Some(take) = project.active() else {
                    return;
                };
                let Some(shot) = project.shot(take.shot_id()).map(brick_project::Shot::key) else {
                    return;
                };
                // Taken once the lights are set for its frame (LT11).
                if self.held_capture.is_none() {
                    // A move that failed is tried again for it (MC9).
                    self.rig.retry();
                    self.held_capture = Some(HeldCapture {
                        shot,
                        take: take.take,
                        at,
                        replace,
                        since: Instant::now(),
                    });
                }
            }
        }
    }

    /// Sets the lights to how the active shot keys them: on the Lighting
    /// tab, at its playhead while they follow it, and on the Animation tab,
    /// on the frame the next capture takes. On other tabs they are left as
    /// they are (LT8, LT11). A frame being captured keeps its own look until
    /// the camera is done with it, whatever is shown meanwhile.
    pub(super) fn drive_lights(&mut self) {
        let Some(project) = &self.project else {
            return;
        };
        let capturing = capturing_frame(project, self.held_capture, self.pending.capture);
        let looks = match self.tab {
            _ if let Some((shot, frame)) = capturing => {
                Some(lighting::looks(project, shot.lighting(), frame))
            }
            Tab::Lighting => self.lighting.preview_looks(project),
            Tab::Animation => project.active().and_then(|take| {
                let shot = project.shot(take.shot_id())?;
                let index = self.animation.capture_index(project)?;
                let frame = u32::try_from(index + 1).ok()?;
                Some(lighting::looks(project, shot.lighting(), frame))
            }),
            _ => None,
        };
        if let Some(looks) = looks {
            self.lights.show(project.lights(), &looks);
        }
    }

    /// Sends the MOCO rig to where the active shot keys it on the frame the
    /// Animation tab's next capture takes, so live view shows that frame as
    /// it will be captured. On the MOCO tab the rig moves only when asked or
    /// as the keys change, and on other tabs it is left where it is (MC5,
    /// MC8, MC18). A frame being
    /// captured keeps the rig until the camera is done with it.
    pub(super) fn drive_moco(&mut self) {
        // It goes Home, and stays there, as the program closes (MC21).
        if self.leaving.as_ref().is_some_and(Leaving::keeps_rig) {
            return;
        }
        let Some(project) = &self.project else {
            return;
        };
        if project.axes().is_empty() {
            // Nothing left to wait for, wherever it was sent before.
            self.rig.forget();
            return;
        }
        let capturing = capturing_frame(project, self.held_capture, self.pending.capture);
        // One stopped while the camera takes a frame stays where it is.
        if capturing.is_some() && self.rig.stopped() {
            return;
        }
        let target = capturing.or_else(|| {
            if self.tab != Tab::Animation {
                return None;
            }
            let shot = project.shot(project.active()?.shot_id())?;
            let index = self.animation.capture_index(project)?;
            Some((shot, u32::try_from(index + 1).ok()?))
        });
        if let Some((shot, frame)) = target {
            self.rig
                .move_to(&mut self.cameras, project.axes(), shot.moco(), frame);
        }
    }

    /// Takes the capture held for the lights and the MOCO rig once they are
    /// set for its frame. The lights are waited for a few seconds at most
    /// (LT11); a rig that never gets into position leaves the frame
    /// uncaptured, with an error saying so (MC8).
    pub(super) fn release_capture(&mut self) {
        let Some(held) = &mut self.held_capture else {
            return;
        };
        // A frame still being written moves this one along once it is in
        // its take (AT13), and with it the lights and the rig, which must
        // not change while the camera takes it.
        let set_up = |p: &Project| !p.lights().is_empty() || !p.axes().is_empty();
        if !self.frame_replaces.is_empty() && self.project.as_ref().is_some_and(set_up) {
            held.since = Instant::now();
            self.ctx.request_repaint_after(Duration::from_millis(5));
            return;
        }
        let held = *held;
        // The lights and the rig are sent to the frame, in case they were
        // not yet.
        self.drive_lights();
        self.drive_moco();
        // A rig that cannot get there leaves the frame uncaptured at once,
        // saying why (MC9).
        if let Some(why) = self.rig.blocked() {
            self.held_capture = None;
            self.errors
                .push(t!("error-moco-rig-blocked", frame = held.at + 1, why = why));
            self.animation.stop_series();
            return;
        }
        let rig_settled = self.rig.settled();
        if !rig_settled && held.since.elapsed() >= RIG_TIMEOUT + self.rig.focus_travel() {
            self.held_capture = None;
            self.errors
                .push(t!("error-moco-rig-not-in-position", frame = held.at + 1));
            self.animation.stop_series();
            return;
        }
        if !rig_settled || (!self.lights.settled() && held.since.elapsed() < LIGHTS_TIMEOUT) {
            self.ctx.request_repaint_after(Duration::from_millis(5));
            return;
        }
        // The camera takes one at a time, such as a test shot asked for
        // meanwhile. This one is next.
        if self.pending.capture.is_some() || self.cameras.is_capturing() {
            self.ctx.request_repaint_after(Duration::from_millis(5));
            return;
        }
        self.held_capture = None;
        if self.cameras.capture(true) {
            self.pending.capture = Some(CaptureTarget::Frame {
                shot: held.shot,
                take: held.take,
                at: held.at,
                replace: held.replace,
            });
            self.sound_effects.play(Effect::CaptureStart);
        } else if !self.cameras.is_connected() {
            self.errors.push(t!("camera-not-connected"));
            self.animation.stop_series();
            // A copy waiting for the lights must not omit this capture.
            self.copy = None;
        }
    }

    /// Drops the capture waiting for the rig when the user stops the rig,
    /// which would send it on its way again (MC9).
    pub(super) fn drop_stopped_capture(&mut self) {
        if self.rig.stopped() && self.held_capture.take().is_some() {
            self.animation.stop_series();
        }
    }

    /// Whether nothing may light the set, so a linked pad is dark (CL3): from
    /// when a capture is asked for, or is about to follow its delay or the
    /// frame before it, until the last picture is taken.
    pub(super) fn lights_out(&self) -> bool {
        self.cameras.is_capturing()
            || self.held_capture.is_some()
            || self.animation.about_to_capture()
            || self.cinematography.about_to_capture()
    }

    /// Whether a frame of a shot other than the active one is being
    /// captured, whose camera settings and orientation are kept until it is
    /// taken (CT7, C19).
    pub(super) fn capturing_elsewhere(&self) -> bool {
        self.project
            .as_ref()
            .and_then(|project| capturing_frame(project, self.held_capture, self.pending.capture))
            .is_some_and(|(shot, _)| Some(shot.key()) != self.active_shot_key())
    }

    /// Reports failures of pending project changes separately from camera
    /// warnings, which must not cancel a copy.
    pub(super) fn camera_events(&mut self, events: Vec<CameraEvent>) -> bool {
        let errors = self.errors.len();
        // A write may have finished during a rename or other project edit.
        // Advance the pending target before handing it to the writer.
        self.poll_saved();
        let mut failed = self.errors.len() != errors;
        for event in events {
            let pending_change = match &event {
                CameraEvent::SettingRejected(request, ..) => {
                    self.pending.settings.iter().any(|(_, id)| id == request)
                }
                CameraEvent::SettingChanged(..)
                | CameraEvent::Captured { .. }
                | CameraEvent::CaptureFailed(..) => true,
                _ => false,
            };
            let errors = self.errors.len();
            // A capture or preview waiting for the rig says why itself, and so
            // does the MOCO tab as the rig follows its keys (MC9, MC18).
            if let CameraEvent::SettingRejected(request, why) = &event
                && self.rig.refuse(*request, why)
                && (self.held_capture.is_some()
                    || self.moco.previewing()
                    || self.tab == Tab::Moco && self.moco.leads_rig())
            {
                continue;
            }
            if matches!(event, CameraEvent::Connected) {
                self.applied_shot = None;
                // A camera opened again is wherever it is (MC5).
                self.rig.forget();
            }
            if matches!(event, CameraEvent::CaptureFailed(_))
                && self.pending.capture == Some(CaptureTarget::Flicker)
            {
                self.cinematography.stop_flicker();
            }
            // A series stops at a frame that failed (AT45).
            if matches!(event, CameraEvent::CaptureFailed(_))
                && matches!(self.pending.capture, Some(CaptureTarget::Frame { .. }))
            {
                self.animation.stop_series();
            }
            match self.pending.answer(event) {
                Some(Answer::Capture {
                    target: CaptureTarget::Flicker,
                    capture,
                    ..
                }) => {
                    self.cinematography
                        .flicker_frame(&self.ctx, capture.high_res);
                }
                None => {}
                Some(Answer::Setting(key, setting, value)) => {
                    self.save_shot_setting(key, setting, value);
                }
                Some(Answer::Capture {
                    target: CaptureTarget::Test(key),
                    capture,
                    settings,
                    ..
                }) => {
                    self.sound_effects.play(Effect::CaptureDone);
                    self.save_test_shot(key, capture, *settings);
                }
                Some(Answer::Capture {
                    target:
                        CaptureTarget::Frame {
                            shot,
                            take,
                            at,
                            replace,
                        },
                    capture,
                    preview,
                    ..
                }) => {
                    self.sound_effects.play(Effect::CaptureDone);
                    self.save_frame(shot, take, at, capture, preview, replace);
                }
                Some(Answer::StabilizerOn) => {
                    let warning = t!("warning-stabilizer-on");
                    if self.settings.stabilizer_warning() && !self.errors.contains(&warning) {
                        self.errors.push(warning);
                    }
                }
                Some(Answer::Error(message)) => self.errors.push(message),
            }
            failed |= pending_change && self.errors.len() != errors;
        }
        failed
    }

    /// Starts writing a test shot to its shot's `tests/` folder (CT5). It
    /// shows once it is written ([`BrickApp::poll_saved`]).
    pub(super) fn save_test_shot(
        &mut self,
        key: ShotKey,
        capture: Capture,
        settings: CameraSettings,
    ) {
        let target = self
            .project
            .as_mut()
            .and_then(|p| Some((p.find_shot(key)?, p)));
        let Some((shot, project)) = target else {
            self.errors.push(t!("error-test-shot-orphaned"));
            return;
        };
        if let Err(e) = project.add_test_shot(shot, capture, settings) {
            self.errors
                .push(t!("error-save-test-shot", error = e.to_string()));
        }
    }

    /// Starts writing a captured frame into its take at the capture point
    /// (AT13). It joins the take once it is written (P7,
    /// [`BrickApp::poll_saved`]).
    pub(super) fn save_frame(
        &mut self,
        shot: ShotKey,
        take: u32,
        at: usize,
        capture: Capture,
        preview: Option<Vec<u8>>,
        replace: Option<Replaces>,
    ) {
        let target = self.project.as_mut().and_then(|p| {
            let id = p.find_shot(shot)?.take(take);
            p.take(id)?;
            Some((id, p))
        });
        let Some((id, project)) = target else {
            self.errors.push(t!("error-frame-orphaned"));
            return;
        };
        match project.add_frame(id, at, capture, preview) {
            // Frames are written in turn, so each is matched with what it
            // replaces once written (AT47).
            Ok(()) => self.frame_replaces.push_back(replace),
            Err(e) => {
                self.errors
                    .push(t!("error-save-frame", error = e.to_string()));
                self.animation.stop_series();
            }
        }
    }

    /// Shows the captures that finished writing in the background (AT12).
    /// A frame that could not be saved leaves the take unchanged (C7).
    pub(super) fn poll_saved(&mut self) {
        let Some(project) = &mut self.project else {
            return;
        };
        for saved in project.poll_saved() {
            self.backup.changed();
            match saved {
                project::Saved::Frame {
                    shot,
                    take,
                    at,
                    number,
                    previous,
                    version,
                } => {
                    // The writer advances later frames already in its queue.
                    // A frame still waiting for lights or the camera was
                    // requested against the same earlier timeline (AT13).
                    let advance = |s, t, pos: &mut usize| {
                        if s == shot && t == take && *pos >= at {
                            *pos += 1;
                        }
                    };
                    if let Some(held) = &mut self.held_capture {
                        advance(held.shot, held.take, &mut held.at);
                    }
                    if let Some(CaptureTarget::Frame { shot, take, at, .. }) =
                        &mut self.pending.capture
                    {
                        advance(*shot, *take, at);
                    }
                    let replace = self.frame_replaces.pop_front().flatten();
                    if let Some(id) = project.find_shot(shot).map(|s| s.take(take)) {
                        match replace {
                            Some(old) => self.animation.replaced(
                                project,
                                id,
                                at,
                                number,
                                old,
                                previous,
                                version,
                                &mut self.errors,
                            ),
                            None => self
                                .animation
                                .captured(project, id, at, number, previous, version),
                        }
                    }
                }
                project::Saved::FrameFailed(e) => {
                    self.frame_replaces.pop_front();
                    self.errors
                        .push(t!("error-save-frame", error = e.to_string()));
                    // A frame being replaced can be captured again (AT47).
                    self.animation.stop_series();
                }
                project::Saved::Test { shot, number } => {
                    if self.applied_shot == Some(shot) {
                        self.cinematography.show_test(number);
                    }
                }
                project::Saved::TestFailed(e) => self
                    .errors
                    .push(t!("error-save-test-shot", error = e.to_string())),
            }
        }
    }

    /// Makes a test shot's settings the active shot's settings and sets the
    /// camera to them (CT11).
    pub(super) fn use_test_settings(&mut self, number: u32) {
        let Some(project) = &mut self.project else {
            return;
        };
        let Some(id) = project.active().map(brick_project::TakeId::shot_id) else {
            return;
        };
        let Some(key) = project.shot(id).map(brick_project::Shot::key) else {
            return;
        };
        if let Err(e) = project.use_test_settings(id, number) {
            self.errors
                .push(t!("error-use-test-settings", error = e.to_string()));
            return;
        }
        // Changes still on their way to the camera must not overwrite the
        // new settings when they arrive.
        self.pending.settings.retain(|(k, _)| *k != key);
        self.applied_shot = None;
    }

    pub(super) fn active_shot_key(&self) -> Option<ShotKey> {
        let project = self.project.as_ref()?;
        Some(project.shot(project.active()?.shot_id())?.key())
    }

    pub(super) fn save_shot_setting(&mut self, key: ShotKey, setting: Setting, value: String) {
        let Some(project) = &mut self.project else {
            return;
        };
        let Some(shot) = project.find_shot(key) else {
            return;
        };
        let Some(mut camera) = project.shot(shot).map(|s| s.camera().clone()) else {
            return;
        };
        camera.set(setting, Some(value));
        if let Err(e) = project.set_shot_camera(shot, &camera) {
            self.errors
                .push(t!("error-save-camera-settings", error = e.to_string()));
        }
    }

    /// Turns live view and captures the way the camera is mounted for the
    /// active shot (C19). A shot not yet used with a camera leaves it as it
    /// is.
    pub(super) fn follow_shot_orientation(&mut self) {
        let orientation = self
            .project
            .as_ref()
            .and_then(|project| project.shot(project.active()?.shot_id())?.orientation());
        if let Some(orientation) = orientation {
            self.cameras.set_orientation(orientation);
        }
    }

    /// Sets the camera to the active shot's saved settings whenever the
    /// active shot or the camera changes, so every take of a shot uses the
    /// same exposure (CT7). Settings the shot has not saved yet are taken
    /// from Settings where it has a default for them (F27), and otherwise
    /// from the camera, and saved.
    pub(super) fn apply_shot_camera(&mut self) {
        if !self.cameras.is_connected() {
            return;
        }
        let Some(project) = &mut self.project else {
            return;
        };
        let Some(id) = project.active().map(brick_project::TakeId::shot_id) else {
            return;
        };
        let Some(shot) = project.shot(id) else {
            return;
        };
        if self.applied_shot == Some(shot.key()) {
            return;
        }
        self.applied_shot = Some(shot.key());
        // A shot first used with a camera keeps it mounted as it was (C19).
        if shot.orientation().is_none()
            && let Err(e) = project.set_shot_orientation(id, self.cameras.orientation())
        {
            self.errors
                .push(t!("error-save-orientation", error = e.to_string()));
        }
        let Some(shot) = project.shot(id) else {
            return;
        };
        let saved = shot.camera().clone();
        let current = self.cameras.settings().clone();
        let defaults = self.settings.camera_defaults();
        let (changes, complete) = shot_camera(&saved, &current, &defaults, self.cameras.controls());
        for (setting, value) in changes {
            self.cameras.set(setting, &value);
        }
        if complete != saved
            && let Err(e) = project.set_shot_camera(id, &complete)
        {
            self.errors
                .push(t!("error-save-camera-settings", error = e.to_string()));
        }
    }
}

/// The frame being captured, one based, and its shot: one waiting for the
/// lights and the rig, or one the camera is taking (LT11, MC8).
fn capturing_frame(
    project: &Project,
    held: Option<HeldCapture>,
    pending: Option<CaptureTarget>,
) -> Option<(&brick_project::Shot, u32)> {
    let (key, at) = match (held, pending) {
        (Some(held), _) => (held.shot, held.at),
        (None, Some(CaptureTarget::Frame { shot, at, .. })) => (shot, at),
        _ => return None,
    };
    let shot = project.shot(project.find_shot(key)?)?;
    Some((shot, u32::try_from(at + 1).ok()?))
}

/// The settings a camera is set to for a shot, and the shot's settings with
/// every setting the camera offers filled in (CT7). A setting the shot saved
/// is used; one it did not is taken from `defaults` where the camera offers
/// that value (F27), and otherwise left as the camera has it.
pub(super) fn shot_camera(
    saved: &CameraSettings,
    current: &CameraSettings,
    defaults: &CameraSettings,
    controls: &[Control],
) -> (Vec<(Setting, String)>, CameraSettings) {
    let mut changes = Vec::new();
    let mut complete = saved.clone();
    for control in controls {
        let setting = control.setting;
        // The light is the webcam's, not the shot's (C20).
        if setting == Setting::ActivityLed {
            continue;
        }
        let default = defaults
            .get(setting)
            .filter(|value| control.choices.iter().any(|c| c == value));
        match saved.get(setting).or(default) {
            Some(value) => {
                if current.get(setting) != Some(value) {
                    changes.push((setting, value.to_owned()));
                }
                complete.set(setting, Some(value.to_owned()));
            }
            None => complete.set(setting, current.get(setting).map(str::to_owned)),
        }
    }
    (changes, complete)
}
