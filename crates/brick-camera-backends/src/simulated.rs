//! A simulated camera for development builds, so the program can be built
//! and tested without hardware (C9).
//!
//! It draws one of a few scenes, each listed as its own camera, with
//! something moving in it, and acts like either a Canon DSLR or a webcam
//! depending on the scene (C9). As a DSLR it acts like a Canon camera on its
//! Manual mode with an f/1.4 lens: it offers RAW and the JPEG sizes, shutter speeds
//! (Bulb and 30" to 1/8000), apertures (f/1.4 to f/22), ISO speeds (Auto and
//! 50 to 102400), white balance presets and color temperatures, picture
//! styles, and drive modes a Canon camera offers, in thirds of a stop and
//! named as the Canon backend names them, and its lens focus is driven from
//! live view (C13), so the DSLR settings can be tested without one. It is
//! found on auto white balance, the Auto picture style, and continuous
//! shooting, and switches them off when it is opened as a Canon camera does
//! (C12). Its lens's stabilizer switch is on, and the program can turn the
//! stabilizer off as on a Canon camera that allows it (C16). While it is on,
//! the picture moves a little each time the shutter fires, and each picture
//! records it. Its live view shows the lens wide open, with less depth of
//! field than a picture at a smaller aperture, unless the depth of field is
//! previewed (CT17). As a webcam it offers the resolutions, exposure time, gain, HDR,
//! white balance, tint, focus, zoom, field of view, Show Mode, brightness,
//! contrast, saturation, vibrance, sharpness, and frames averaged (C11) of
//! a webcam, as the webcam backends list them, and its picture has sensor noise that grows with
//! gain, which averaging frames lowers. Either way the settings change its
//! image the way they would on a real camera.

use std::thread;
use std::time::{Duration, Instant};

use brick_simulated::{
    Canvas, Defocus, Plane, Scene, add_noise, apply_style, average_noisy, box_blur, brighten, hdr,
    sharpen, shift, tint, vibrance, zoom,
};

use super::Setting;
use super::canon;
use super::webcam::{self, Range};
use super::{
    Backend, Camera, CameraInfo, CameraSettings, Capture, Control, CountedFocus, Error, FocusDrive,
    FocusStep, Frame, OFF, ON, Result,
};
use brick_camera::exposure::thirds;

/// How long the camera takes over something: `ms` milliseconds, or next to
/// nothing in this crate's tests, which are about its pictures.
const fn camera_time(ms: u64) -> Duration {
    Duration::from_millis(if cfg!(test) { 1 } else { ms })
}

const DSLR_LIVE_SIZE: (u32, u32) = (960, 640);
/// JPEG sizes by their Canon size code with their pixel size, largest first,
/// as Canon lists them (C10). The RAW image is the size of the largest.
const DSLR_SIZES: [(u32, (u32, u32)); 4] = [
    (0, (3600, 2400)),
    (1, (2700, 1800)),
    (14, (2400, 1600)),
    (15, (1920, 1280)),
];
/// The final image the DSLR saves by default, a RAW file (C4).
const DSLR_RAW: &str = "RAW";
/// The size of the JPEG the DSLR saves beside a RAW file, Small 2, as a
/// Canon camera is set to (C4).
const DSLR_PREVIEW_SIZE: (u32, u32) = (1920, 1280);
/// What the DSLR's RAW files hold besides their JPEG, in place of the
/// sensor data of a real camera.
const DSLR_SENSOR: &[u8] = b"simulated sensor data";
const LIVE_INTERVAL: Duration = camera_time(33);
/// How long a DSLR capture takes besides the exposure, like the shutter and
/// transfer of a real camera.
const TRANSFER_TIME: Duration = camera_time(400);
/// How long the simulated shutter button is held down in Bulb.
const BULB_TIME: Duration = Duration::from_millis(500);
/// Canon's codes for Bulb and Auto ISO.
const BULB: u32 = 0x0C;
const AUTO_ISO: u32 = 0x00;
/// The exposure Auto ISO aims for and the exposure of the default settings:
/// 1/60 at f/5.6 and ISO 400, in thirds of a stop (CT9).
const METERED: i32 = -18 - 15 + 6;
/// The ISO speeds Auto ISO picks from, in thirds above ISO 100: 100 to
/// 25600, as on a Canon camera.
const AUTO_ISO_RANGE: (i32, i32) = (0, 24);

const WEBCAM_LIVE_SIZE: (u32, u32) = (960, 540);
/// The frame sizes the webcam offers, largest first (C10).
const WEBCAM_SIZES: [(u32, u32); 3] = [(1920, 1080), (1280, 720), (640, 360)];
/// The webcam's controls as a webcam describes them, in the order the
/// webcam backends list them. Exposure time is in units of 100 µs, 1/2000
/// to 1/8 s, white balance in kelvin, and zoom in percent. HDR and Show
/// Mode are off or on, and field of view one of Logitech's three. The
/// picture adjustments, tint and vibrance among them, are neutral in the
/// middle of their range. Each opens at the value beside it: fixed
/// exposure, white balance, and focus (C8), which give a sharp picture at
/// the metered exposure, taking in all it can, as it is drawn.
const WEBCAM_CONTROLS: [(Setting, Range, &str); 14] = [
    (
        Setting::ShutterSpeed,
        Range {
            minimum: 5,
            maximum: 1250,
            step: 1,
        },
        "1/60",
    ),
    (
        Setting::Gain,
        Range {
            minimum: 0,
            maximum: 255,
            step: 1,
        },
        "0%",
    ),
    (Setting::Hdr, SWITCH_RANGE, OFF),
    (
        Setting::WhiteBalance,
        Range {
            minimum: 2800,
            maximum: 6500,
            step: 10,
        },
        "5000 K",
    ),
    (Setting::Tint, PICTURE_RANGE, "50%"),
    (
        Setting::Focus,
        Range {
            minimum: 0,
            maximum: 250,
            step: 5,
        },
        "50%",
    ),
    (
        Setting::Zoom,
        Range {
            minimum: 100,
            maximum: 400,
            step: 1,
        },
        "1.0×",
    ),
    (
        Setting::FieldOfView,
        Range {
            minimum: 0,
            maximum: 2,
            step: 1,
        },
        "90°",
    ),
    (Setting::ShowMode, SWITCH_RANGE, OFF),
    (Setting::Brightness, PICTURE_RANGE, "50%"),
    (Setting::Contrast, PICTURE_RANGE, "50%"),
    (Setting::Saturation, PICTURE_RANGE, "50%"),
    (Setting::Vibrance, PICTURE_RANGE, "50%"),
    (Setting::Sharpness, PICTURE_RANGE, "0%"),
];
/// The range of a control that is off or on.
const SWITCH_RANGE: Range = Range {
    minimum: 0,
    maximum: 1,
    step: 1,
};
/// The range of the webcam's picture adjustments.
const PICTURE_RANGE: Range = Range {
    minimum: 0,
    maximum: 200,
    step: 1,
};
/// The picture adjustment that leaves the picture as it is.
const PICTURE_NEUTRAL: f32 = 100.0;
/// How far the brightness moves each color channel at either end of its
/// range.
const MOST_BRIGHTNESS: f32 = 64.0;
/// The unsharp mask amount at the top of the sharpness range. At the
/// bottom, the default, the picture is not sharpened (CT1).
const MOST_SHARPNESS: f32 = 1.5;
/// The exposure time of the metered exposure, in seconds.
const WEBCAM_METERED: f32 = 1.0 / 60.0;
/// How much gain doubles the light.
const GAIN_PER_STOP: f32 = 85.0;
/// The color temperature of the light in the scene, which a white balance
/// set to it shows neutral.
const SCENE_KELVIN: f32 = 5000.0;
const SHARP_FOCUS: i32 = 125;
/// The blur radius, as a share of the picture height, at the far ends of the
/// focus range.
const MOST_BLUR: f32 = 0.012;
/// How long a webcam takes to hand over a frame.
const WEBCAM_CAPTURE_TIME: Duration = camera_time(100);
/// The DSLR's white balance presets with the color temperature each shows
/// neutral. Auto finds the light in the scene.
const DSLR_WHITE_BALANCES: [(&str, i32); 8] = [
    ("Auto", SCENE_KELVIN as i32),
    ("Auto: White priority", SCENE_KELVIN as i32),
    ("Daylight", 5200),
    ("Shade", 7000),
    ("Cloudy", 6000),
    ("Tungsten", 3200),
    ("Fluorescent", 4000),
    ("Flash", 6000),
];
/// The DSLR's picture styles with the contrast and saturation each gives,
/// against Standard's.
const DSLR_PICTURE_STYLES: [(&str, f32, f32); 8] = [
    ("Auto", 1.05, 1.15),
    ("Standard", 1.0, 1.0),
    ("Portrait", 0.95, 0.95),
    ("Landscape", 1.1, 1.3),
    ("Fine Detail", 1.0, 1.0),
    ("Neutral", 0.85, 0.8),
    ("Faithful", 0.85, 0.85),
    ("Monochrome", 1.0, 0.0),
];
const DSLR_DRIVE_MODES: [&str; 5] = [
    "Single shooting",
    "Silent shutter: single shooting",
    "Continuous shooting",
    "Self-timer: 10 sec",
    "Self-timer: 2 sec",
];
/// The lens scale increases with distance. The subject starts in focus.
const LENS_FAR: i32 = 1000;
const LENS_SHARP: i32 = 500;

fn focus_position(plane: Plane) -> i32 {
    // The stage, the scenery just behind it and the painted backdrop.
    match plane {
        Plane::Subject => LENS_SHARP,
        Plane::Scenery => LENS_SHARP + 36,
        Plane::Backdrop => LENS_SHARP + 100,
    }
}

/// The aperture at which a lens out of focus blurs the picture as much as
/// `MOST_BLUR` says. Wider apertures blur it more, and smaller less.
const BLUR_APERTURE: &str = "f/5.6";
/// How far the lens moves for each of the three step sizes (C13).
const LENS_STEPS: [i32; 3] = [2, 10, 60];
/// How long each step is given to finish as they are counted (C22).
const FOCUS_PACE: Duration = camera_time(canon::FOCUS_PACE.as_millis() as u64);
/// The most a lens stabilizer left on moves the picture each way when the
/// shutter fires, as a share of the picture's height (C16). More than a real
/// stabilizer on a tripod, so it shows.
const STABILIZER_DRIFT: f32 = 0.003;
/// The webcam's sensor noise at no gain, and how much more it has at full
/// gain, as the most a channel is moved either way.
const WEBCAM_NOISE: f32 = 3.0;
const WEBCAM_GAIN_NOISE: f32 = 24.0;

#[derive(Default)]
pub struct SimulatedBackend {
    /// Whether its cameras show the same pictures every time they are run:
    /// the scene moves on only with each capture, by [`STAGED_STEP`],
    /// rather than with the clock, and each picture's noise follows from
    /// how many were captured before it (B32).
    pub staged: bool,
}

/// How far a staged camera's scene moves on with each capture, in seconds.
const STAGED_STEP: f32 = 0.6;
/// Where the webcam's noise starts from.
const NOISE_SEED: u32 = 0x2545_f491;

impl Backend for SimulatedBackend {
    fn detect(&mut self) -> Vec<CameraInfo> {
        Scene::ALL
            .into_iter()
            .map(|scene| CameraInfo {
                id: scene.id().into(),
                name: name(scene),
            })
            .collect()
    }

    fn open(&mut self, id: &str) -> Result<Box<dyn Camera>> {
        let scene = Scene::from_id(id)
            .ok_or_else(|| Error::Failed(t!("camera-simulated-missing", id = id)))?;
        let mut camera = SimulatedCamera::new(scene);
        camera.staged = self.staged.then_some(0);
        Ok(Box::new(camera))
    }
}

fn name(scene: Scene) -> String {
    match scene {
        Scene::Tabletop => t!("camera-simulated-name"),
        Scene::NeonCity => t!("camera-simulated-neon-city-name"),
        Scene::MoonBase => t!("camera-simulated-moon-base-name"),
    }
}

/// What kind of camera the simulated camera acts like.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Body {
    Dslr,
    Webcam,
}

impl Body {
    /// The kind of camera that shows a scene, so both kinds can be tried.
    fn of(scene: Scene) -> Body {
        match scene {
            Scene::Tabletop | Scene::NeonCity => Body::Dslr,
            Scene::MoonBase => Body::Webcam,
        }
    }
}

/// The Canon labels of the codes `keep` picks from a Canon table, in the
/// camera's order. Canon codes step 8 to a stop with thirds at 3 and 5, so the
/// half stop codes at 4 are left out, as a camera set to third stops does.
fn offered(table: &[(u32, &'static str)], keep: impl Fn(u32) -> bool) -> Vec<(String, i32)> {
    let mut labels: Vec<(String, i32)> = Vec::new();
    for (code, label) in table {
        if keep(*code) && !labels.iter().any(|(l, _)| l == label) {
            labels.push(((*label).to_owned(), *code as i32));
        }
    }
    labels
}

fn is_third(code: u32) -> bool {
    matches!(code % 8, 0 | 3 | 5)
}

/// The values the camera offers for one setting, each with the number the
/// camera knows it by, and the one it is set to.
struct Values {
    choices: Vec<(String, i32)>,
    current: usize,
}

impl Values {
    fn new(choices: Vec<(String, i32)>, default: &str) -> Self {
        let current = choices.iter().position(|(l, _)| l == default).unwrap_or(0);
        Self { choices, current }
    }

    fn get(&self) -> &str {
        &self.choices[self.current].0
    }

    fn number(&self) -> i32 {
        self.choices[self.current].1
    }

    fn set(&mut self, value: &str) -> Option<()> {
        self.current = self.choices.iter().position(|(l, _)| l == value)?;
        Some(())
    }

    /// Sets a webcam setting from the number a shot saved before webcam
    /// settings were named in percentages, as the webcam backends do (CT1).
    fn set_saved_number(&mut self, setting: Setting, value: &str) -> Option<()> {
        let number = webcam::value(setting, &self.choices, value)?;
        self.current = self.choices.iter().position(|(_, n)| *n == number)?;
        Some(())
    }

    fn labels(&self) -> Vec<String> {
        self.choices.iter().map(|(l, _)| l.clone()).collect()
    }
}

struct SimulatedCamera {
    scene: Scene,
    body: Body,
    /// The pixel size of each resolution choice.
    sizes: Vec<(u32, u32)>,
    /// The settings the camera offers, in the order it lists them, starting
    /// with the resolution.
    settings: Vec<(Setting, Values)>,
    started: Instant,
    /// How many pictures a staged camera has captured, which its scene and
    /// noise follow instead of the clock.
    staged: Option<u16>,
    last_frame: Instant,
    /// The still part of the scene as last drawn for live view, a capture,
    /// and the JPEG saved beside a RAW file, so each picture only draws
    /// the foreground until the exposure, focus or size changes.
    live_still: Option<Still>,
    capture_still: Option<Still>,
    preview_still: Option<Still>,
    /// The state of the random numbers that make the webcam's noise.
    noise: u32,
    live_view: bool,
    /// Where the DSLR lens is focused, from 0 to `LENS_FAR` (C13).
    lens: i32,
    /// Where the DSLR lens is, in steps counted (C22).
    steps: CountedFocus,
    /// Whether the DSLR lens's stabilizer is on (C16).
    stabilizer: bool,
    /// How far the stabilizer has moved the picture, across and down, as a
    /// share of its height.
    drift: (f32, f32),
    /// The state of the random numbers that move the stabilizer.
    drift_random: u32,
    /// Whether live view previews the depth of field (CT17).
    depth_of_field: bool,
}

impl SimulatedCamera {
    fn new(scene: Scene) -> Self {
        let body = Body::of(scene);
        let (sizes, settings) = match body {
            Body::Dslr => dslr_settings(),
            Body::Webcam => webcam_settings(),
        };
        let mut camera = Self {
            scene,
            body,
            sizes,
            settings,
            started: Instant::now(),
            staged: None,
            last_frame: Instant::now(),
            live_still: None,
            capture_still: None,
            preview_still: None,
            noise: NOISE_SEED,
            live_view: false,
            lens: LENS_SHARP,
            steps: CountedFocus::new(FOCUS_PACE),
            // The lens's stabilizer switch is on.
            stabilizer: body == Body::Dslr,
            drift: (0.0, 0.0),
            drift_random: 0x9e37_79b9,
            depth_of_field: false,
        };
        if body == Body::Dslr {
            // C12, as on a Canon camera.
            for (setting, value) in canon::steady(&camera.settings(), &camera.controls()) {
                let _ = camera.set(setting, &value);
            }
        }
        camera
    }

    /// Why the lens cannot be driven now, if it cannot (C13).
    fn check_lens(&self) -> Result<()> {
        if self.body != Body::Dslr {
            return Err(Error::Failed(t!("camera-focus-unsupported")));
        }
        // As on a Canon camera, the lens is only driven in live view.
        if !self.live_view {
            return Err(Error::Failed(t!("camera-live-view-off")));
        }
        Ok(())
    }

    fn move_lens(&mut self, drive: FocusDrive) -> Result<()> {
        self.check_lens()?;
        let step = |step| match step {
            FocusStep::Small => LENS_STEPS[0],
            FocusStep::Medium => LENS_STEPS[1],
            FocusStep::Large => LENS_STEPS[2],
        };
        self.lens = match drive {
            FocusDrive::Near(s) => self.lens - step(s),
            FocusDrive::Far(s) => self.lens + step(s),
            FocusDrive::Auto(x, y) => focus_position(self.scene.focus_at(x, y, self.time())),
        }
        .clamp(0, LENS_FAR);
        Ok(())
    }

    fn values(&self, setting: Setting) -> Option<&Values> {
        self.settings
            .iter()
            .find(|(s, _)| *s == setting)
            .map(|(_, v)| v)
    }

    fn values_mut(&mut self, setting: Setting) -> Option<&mut Values> {
        self.settings
            .iter_mut()
            .find(|(s, _)| *s == setting)
            .map(|(_, v)| v)
    }

    fn value(&self, setting: Setting) -> &str {
        self.values(setting).map(Values::get).unwrap_or_default()
    }

    fn size(&self) -> (u32, u32) {
        let current = self.values(Setting::Resolution).map_or(0, |v| v.current);
        self.sizes[current]
    }

    fn live_size(&self) -> (u32, u32) {
        match self.body {
            Body::Dslr => DSLR_LIVE_SIZE,
            Body::Webcam => WEBCAM_LIVE_SIZE,
        }
    }

    /// The shutter speed in thirds of a stop. Bulb is open as long as the
    /// shutter button is held.
    fn shutter_thirds(&self) -> i32 {
        thirds(Setting::ShutterSpeed, self.value(Setting::ShutterSpeed))
            .unwrap_or_else(|| (BULB_TIME.as_secs_f32().log2() * 3.0).round() as i32)
    }

    /// How long the shutter is open.
    fn exposure_time(&self) -> Duration {
        Duration::from_secs_f32(2f32.powf(self.shutter_thirds() as f32 / 3.0))
    }

    /// The ISO speed in thirds of a stop. Auto ISO picks the speed that
    /// brings the exposure to the metered one, as far as its range goes.
    fn iso_thirds(&self, aperture: i32) -> i32 {
        thirds(Setting::Iso, self.value(Setting::Iso)).unwrap_or_else(|| {
            let (low, high) = AUTO_ISO_RANGE;
            (METERED - self.shutter_thirds() - aperture).clamp(low, high)
        })
    }

    /// Exposure relative to the metered exposure, as a factor of light.
    fn exposure(&self) -> f32 {
        match self.body {
            Body::Dslr => {
                let aperture =
                    thirds(Setting::Aperture, self.value(Setting::Aperture)).unwrap_or_default();
                let total = self.shutter_thirds() + aperture + self.iso_thirds(aperture);
                2f32.powf((total - METERED) as f32 / 3.0)
            }
            Body::Webcam => {
                let seconds = self.number(Setting::ShutterSpeed) as f32 / 10_000.0;
                let gain = self.number(Setting::Gain) as f32 / GAIN_PER_STOP;
                seconds / WEBCAM_METERED * 2f32.powf(gain)
            }
        }
    }

    fn number(&self, setting: Setting) -> i32 {
        self.values(setting).map(Values::number).unwrap_or_default()
    }

    /// The exposure of each color channel. A white balance set warmer than
    /// the light in the scene turns the picture warmer, and cooler bluer.
    fn gain(&self) -> [f32; 3] {
        let exposure = self.exposure();
        let Some(white) = self.values(Setting::WhiteBalance) else {
            return [exposure; 3];
        };
        let shift = (white.number() as f32 / SCENE_KELVIN).ln();
        [
            exposure * (0.8 * shift).exp(),
            exposure,
            exposure * (-0.8 * shift).exp(),
        ]
    }

    /// Live view holds the DSLR lens wide open until the animator asks
    /// for a depth of field preview. Captures always use the chosen stop.
    fn defocus(&self, height: u32, live: bool) -> Defocus {
        let Some(values) = self.values(Setting::Aperture) else {
            return Defocus::default();
        };
        let aperture = if live && !self.depth_of_field {
            values.choices[0].0.as_str()
        } else {
            values.get()
        };
        let scale = MOST_BLUR * height as f32 * f_number(BLUR_APERTURE) / f_number(aperture);
        let radius = |plane| {
            let distance = (self.lens - focus_position(plane)).abs() as f32 / LENS_SHARP as f32;
            distance * scale
        };
        Defocus {
            backdrop: radius(Plane::Backdrop),
            scenery: radius(Plane::Scenery),
            subject: radius(Plane::Subject),
        }
    }

    fn webcam_blur(&self, height: u32) -> f32 {
        let off = (self.number(Setting::Focus) - SHARP_FOCUS).abs() as f32 / SHARP_FOCUS as f32;
        off * MOST_BLUR * height as f32
    }

    /// The contrast and saturation of the DSLR's picture style, or the
    /// webcam's.
    fn style(&self) -> (f32, f32) {
        if self.body == Body::Webcam {
            return (
                self.adjustment(Setting::Contrast) + 1.0,
                self.adjustment(Setting::Saturation) + 1.0,
            );
        }
        let style = self.value(Setting::PictureStyle);
        DSLR_PICTURE_STYLES
            .iter()
            .find(|(name, _, _)| *name == style)
            .map_or((1.0, 1.0), |(_, contrast, saturation)| {
                (*contrast, *saturation)
            })
    }

    /// The unsharp mask amount of the webcam's sharpness, from none at the
    /// bottom of its range.
    fn sharpening(&self) -> f32 {
        self.number(Setting::Sharpness) as f32 / PICTURE_RANGE.maximum as f32 * MOST_SHARPNESS
    }

    /// How much the webcam's field of view magnifies its picture against
    /// the widest it takes in: a narrower one takes in less of the scene
    /// and spreads it across the same picture. The simulated webcam is
    /// never tilted, so Show Mode changes nothing.
    fn field_of_view_zoom(&self) -> f32 {
        let half_tan = |label: &str| {
            let degrees: f32 = label.strip_suffix('°')?.parse().ok()?;
            Some((degrees.to_radians() / 2.0).tan())
        };
        let widest = half_tan(webcam::FIELDS_OF_VIEW[0].0);
        match (widest, half_tan(self.value(Setting::FieldOfView))) {
            (Some(widest), Some(angle)) => widest / angle,
            _ => 1.0,
        }
    }

    /// A webcam picture adjustment from -1 to 1, where 0 leaves the picture
    /// as it is.
    fn adjustment(&self, setting: Setting) -> f32 {
        self.values(setting).map_or(0.0, |values| {
            (values.number() as f32 - PICTURE_NEUTRAL) / PICTURE_NEUTRAL
        })
    }

    /// Moves the picture somewhere new, as a stabilizer left on does when
    /// the shutter fires.
    fn fire_stabilizer(&mut self) {
        if !self.stabilizer {
            return;
        }
        let mut next = || {
            let random = &mut self.drift_random;
            *random ^= *random << 13;
            *random ^= *random >> 17;
            *random ^= *random << 5;
            (*random as f32 / u32::MAX as f32 * 2.0 - 1.0) * STABILIZER_DRIFT
        };
        self.drift = (next(), next());
    }

    /// How far the stabilizer moves a picture `height` pixels high, in
    /// pixels across and down.
    fn drift_pixels(&self, height: u32) -> (i32, i32) {
        let pixels = |share: f32| (share * height as f32).round() as i32;
        (pixels(self.drift.0), pixels(self.drift.1))
    }

    fn time(&self) -> f32 {
        match self.staged {
            Some(captured) => f32::from(captured) * STAGED_STEP,
            None => self.started.elapsed().as_secs_f32(),
        }
    }

    /// Starts a staged camera's noise from where its next picture's always
    /// does, however many live view frames came before.
    fn stage_noise(&mut self) {
        if let Some(captured) = self.staged {
            self.noise = NOISE_SEED.wrapping_add(u32::from(captured));
        }
    }

    /// The scene `size` pixels big at `time`, as the lens and picture style
    /// show it in `live` view or a picture, but without noise, drawn over the
    /// still scene in `still`.
    fn draw(
        &self,
        still: &mut Option<Still>,
        (width, height): (u32, u32),
        time: f32,
        live: bool,
    ) -> Vec<u8> {
        let gain = self.gain();
        let blur = self.defocus(height, live);
        let mut rgba = Still::of(still, self.scene, gain, (width, height), blur).to_vec();
        let mut canvas = Canvas {
            rgba: &mut rgba,
            width,
            height,
            gain,
        };
        self.scene
            .draw_subject(&mut canvas, Some(time), blur.subject);
        apply_style(&mut rgba, self.style());
        if self.body == Body::Webcam {
            if self.value(Setting::Hdr) == ON {
                hdr(&mut rgba);
            }
            tint(&mut rgba, self.adjustment(Setting::Tint));
            vibrance(&mut rgba, self.adjustment(Setting::Vibrance));
            brighten(
                &mut rgba,
                self.adjustment(Setting::Brightness) * MOST_BRIGHTNESS,
            );
            box_blur(&mut rgba, width, height, self.webcam_blur(height));
            let factor = self.number(Setting::Zoom) as f32 / 100.0 * self.field_of_view_zoom();
            zoom(&mut rgba, width, height, factor);
            sharpen(&mut rgba, width, height, self.sharpening());
        }
        shift(&mut rgba, width, height, self.drift_pixels(height));
        rgba
    }

    /// Adds the webcam's sensor noise to a picture, different each time, so
    /// no two frames are the same. A DSLR's noise is too low to matter.
    fn add_noise(&mut self, rgba: &mut [u8]) {
        if self.body == Body::Webcam {
            add_noise(rgba, self.noise_most(), &mut self.noise);
        }
    }

    /// The most the webcam's noise moves a color channel either way.
    fn noise_most(&self) -> u32 {
        let gain = self.number(Setting::Gain) as f32 / 255.0;
        (WEBCAM_NOISE + gain * WEBCAM_GAIN_NOISE).round() as u32
    }

    /// How many frames a webcam capture averages (C11).
    fn averaging(&self) -> u16 {
        self.values(Setting::FrameAveraging)
            .map_or(1, |values| values.number().max(1) as u16)
    }
}

/// The pixel size of each resolution a camera offers, and the settings it
/// offers in the order it lists them.
type Offered = (Vec<(u32, u32)>, Vec<(Setting, Values)>);

/// The backdrop and scenery, cached after applying exposure and lens blur.
struct Still {
    blur: Defocus,
    gain: [f32; 3],
    size: (u32, u32),
    rgba: Vec<u8>,
}

impl Still {
    // At equal gain, e.g. with Auto ISO, the aperture can still change.
    fn of(
        cache: &mut Option<Still>,
        scene: Scene,
        gain: [f32; 3],
        size: (u32, u32),
        blur: Defocus,
    ) -> &[u8] {
        if cache
            .as_ref()
            .is_none_or(|still| still.gain != gain || still.size != size || still.blur != blur)
        {
            let (width, height) = size;
            let mut rgba = vec![0; width as usize * height as usize * 4];
            scene.draw_set(
                &mut Canvas {
                    rgba: &mut rgba,
                    width,
                    height,
                    gain,
                },
                blur,
            );
            *cache = Some(Still {
                gain,
                size,
                rgba,
                blur,
            });
        }
        cache
            .as_ref()
            .map(|still| still.rgba.as_slice())
            .unwrap_or_default()
    }
}

/// The f-number of an aperture named as Canon names it, such as `f/5.6`, or
/// 1 if it is not one.
fn f_number(aperture: &str) -> f32 {
    // A third of a stop brighter is a sixth of a power of two smaller.
    thirds(Setting::Aperture, aperture).map_or(1.0, |t| 2f32.powf(-t as f32 / 6.0))
}

fn dslr_settings() -> Offered {
    let (mut sizes, mut labels) = (vec![DSLR_SIZES[0].1], vec![(DSLR_RAW.to_owned(), -1)]);
    for (code, size) in DSLR_SIZES {
        if let Some(label) = canon::size_label(code) {
            sizes.push(size);
            labels.push((format!("JPEG {label}"), code as i32));
        }
    }
    let shutters = offered(&canon::SHUTTER_SPEEDS, |code| {
        code == BULB || ((0x10..=0xA0).contains(&code) && is_third(code))
    });
    let apertures = offered(&canon::APERTURES, |code| {
        (0x10..=0x50).contains(&code) && is_third(code)
    });
    let isos = offered(&canon::ISOS, |code| {
        code == AUTO_ISO || ((0x40..=0x98).contains(&code) && is_third(code))
    });
    let mut whites: Vec<(String, i32)> = DSLR_WHITE_BALANCES
        .iter()
        .map(|(label, kelvin)| ((*label).to_owned(), *kelvin))
        .collect();
    whites.extend(
        canon::KELVINS
            .step_by(canon::KELVIN_STEP)
            .map(|k| (super::kelvin_label(k), k as i32)),
    );
    let numbered = |labels: &[&str]| {
        labels
            .iter()
            .zip(0..)
            .map(|(label, n)| ((*label).to_owned(), n))
            .collect::<Vec<_>>()
    };
    let styles: Vec<&str> = DSLR_PICTURE_STYLES.iter().map(|(s, _, _)| *s).collect();
    // White balance, style, and drive as the camera is found, before it is
    // opened (C12).
    let settings = vec![
        (Setting::Resolution, Values::new(labels, DSLR_RAW)),
        (Setting::ShutterSpeed, Values::new(shutters, "1/60")),
        (Setting::Aperture, Values::new(apertures, "f/5.6")),
        (Setting::Iso, Values::new(isos, "400")),
        (
            Setting::PictureStyle,
            Values::new(numbered(&styles), "Auto"),
        ),
        (
            Setting::DriveMode,
            Values::new(numbered(&DSLR_DRIVE_MODES), "Continuous shooting"),
        ),
        (Setting::WhiteBalance, Values::new(whites, "Auto")),
    ];
    (sizes, settings)
}

/// The resolutions and settings of a webcam, listed the way the webcam
/// backends list them (CT1).
fn webcam_settings() -> Offered {
    let sizes = WEBCAM_SIZES.to_vec();
    let labels = sizes
        .iter()
        .map(|(w, h)| (super::resolution_label(*w, *h), 0))
        .collect();
    let first = super::resolution_label(sizes[0].0, sizes[0].1);
    let mut settings = vec![(Setting::Resolution, Values::new(labels, &first))];
    for (setting, range, default) in WEBCAM_CONTROLS {
        settings.push((
            setting,
            Values::new(webcam::choices(setting, range), default),
        ));
    }
    let averaging = webcam::averaging_control()
        .choices
        .into_iter()
        .filter_map(|label| {
            let frames = webcam::averaging(&label).ok()?;
            Some((label, i32::from(frames)))
        })
        .collect();
    settings.push((
        Setting::FrameAveraging,
        Values::new(averaging, &super::frame_averaging_label(1)),
    ));
    (sizes, settings)
}

/// A captured RGBA picture as a camera's JPEG.
fn encode(rgba: &[u8], (width, height): (u32, u32)) -> Result<Vec<u8>> {
    brick_image::encode(width, height, rgba, 4, 90)
        .ok_or_else(|| Error::Failed(t!("camera-simulated-wrong-size")))
}

impl Camera for SimulatedCamera {
    fn controls(&self) -> Vec<Control> {
        self.settings
            .iter()
            .map(|(setting, values)| {
                let mut choices = values.labels();
                if *setting == Setting::DriveMode {
                    // Every capture is one picture (C12).
                    choices.retain(|c| canon::one_picture(c));
                }
                // As a webcam, it goes back to where it opens, by the same
                // rules as a real webcam; a DSLR does not say.
                let default = WEBCAM_CONTROLS
                    .iter()
                    .filter(|_| self.body == Body::Webcam)
                    .find(|(s, ..)| s == setting)
                    .and_then(|(_, _, label)| {
                        let opens = webcam::value(*setting, &values.choices, label);
                        webcam::default_choice(*setting, &values.choices, opens)
                    });
                Control {
                    setting: *setting,
                    choices,
                    default,
                }
            })
            .collect()
    }

    fn settings(&self) -> CameraSettings {
        let mut settings = CameraSettings::default();
        for (setting, values) in &self.settings {
            settings.set(*setting, Some(values.get().to_owned()));
        }
        if self.body == Body::Dslr {
            settings.set(Setting::Focus, self.steps.label());
        }
        settings
    }

    fn set(&mut self, setting: Setting, value: &str) -> Result<()> {
        if setting == Setting::Focus && self.body == Body::Dslr {
            self.check_lens()?;
            return self.steps.go_to(value).then_some(()).ok_or_else(|| {
                Error::Failed(t!(
                    "camera-simulated-unsupported",
                    setting = setting.in_sentence(),
                    value = value
                ))
            });
        }
        let offered = setting != Setting::DriveMode || canon::one_picture(value);
        let webcam = self.body == Body::Webcam;
        self.values_mut(setting)
            .filter(|_| offered)
            .and_then(|values| {
                values.set(value).or_else(|| {
                    webcam
                        .then(|| values.set_saved_number(setting, value))
                        .flatten()
                })
            })
            .ok_or_else(|| {
                Error::Failed(t!(
                    "camera-simulated-unsupported",
                    setting = setting.in_sentence(),
                    value = value
                ))
            })
    }

    fn set_live_view(&mut self, on: bool) -> Result<()> {
        self.live_view = on;
        Ok(())
    }

    fn turn_off_stabilizer(&mut self, off: bool) -> Result<()> {
        if self.body == Body::Dslr {
            // Off, or back to the lens's switch, which is on.
            self.stabilizer = !off;
            if off {
                self.drift = (0.0, 0.0);
            }
        }
        Ok(())
    }

    fn stabilizer(&self) -> Option<bool> {
        (self.body == Body::Dslr).then_some(self.stabilizer)
    }

    fn previews_depth_of_field(&self) -> bool {
        self.body == Body::Dslr
    }

    fn set_depth_of_field_preview(&mut self, on: bool) -> Result<()> {
        if self.body != Body::Dslr {
            return Err(Error::Failed(t!("camera-depth-of-field-unsupported")));
        }
        self.depth_of_field = on;
        Ok(())
    }

    fn live_view(&mut self) -> Result<Frame> {
        let wait = LIVE_INTERVAL.saturating_sub(self.last_frame.elapsed());
        thread::sleep(wait);
        self.last_frame = Instant::now();

        self.stage_noise();
        let (width, height) = self.live_size();
        let mut still = self.live_still.take();
        let mut rgba = self.draw(&mut still, (width, height), self.time(), true);
        self.live_still = still;
        self.add_noise(&mut rgba);
        Ok(Frame {
            width,
            height,
            rgba,
        })
    }

    fn capture(&mut self) -> Result<Capture> {
        let averaging = self.averaging();
        let wait = match self.body {
            Body::Dslr => self.exposure_time() + TRANSFER_TIME,
            // Each frame averaged after the first takes a frame's time more.
            Body::Webcam => WEBCAM_CAPTURE_TIME + LIVE_INTERVAL * u32::from(averaging - 1),
        };
        thread::sleep(wait);
        self.fire_stabilizer();
        self.stage_noise();
        let (width, height) = self.size();
        let time = self.time();
        // The scene moves on for the next picture.
        self.staged = self.staged.map(|captured| captured.saturating_add(1));
        let mut still = self.capture_still.take();
        let clean = self.draw(&mut still, (width, height), time, false);
        self.capture_still = still;
        // The scene is drawn once; only the noise changes from frame to
        // frame, which is what averaging lowers.
        let averaged = match self.body {
            Body::Webcam => average_noisy(&clean, averaging, self.noise_most(), &mut self.noise),
            Body::Dslr => clean,
        };
        let jpeg = encode(&averaged, (width, height))?;
        if self.body == Body::Dslr && self.value(Setting::Resolution) == DSLR_RAW {
            // A RAW file holds a full size JPEG, as a Canon RAW file does,
            // and is saved with a smaller JPEG beside it (C4). Drawing the
            // scene again at that size is much faster than scaling it down.
            let mut still = self.preview_still.take();
            let beside = self.draw(&mut still, DSLR_PREVIEW_SIZE, time, false);
            self.preview_still = still;
            let raw = brick_camera::raw::cr3(&jpeg, DSLR_SENSOR);
            return Capture::from_raw("cr3", raw, Some(encode(&beside, DSLR_PREVIEW_SIZE)?));
        }
        Capture::from_jpeg(jpeg)
    }

    fn drives_focus(&self) -> bool {
        self.body == Body::Dslr
    }

    fn drive_focus(&mut self, drive: FocusDrive) -> Result<()> {
        self.steps.lose();
        self.move_lens(drive)
    }

    fn focus_pace(&self) -> Option<Duration> {
        (self.body == Body::Dslr).then_some(self.steps.pace())
    }

    fn follow_focus(&mut self) -> Result<bool> {
        let mut steps = self.steps;
        let moving = steps.follow(|drive| self.move_lens(drive));
        self.steps = steps;
        moving
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The website's screenshots are compared pixel by pixel (B32), so a
    /// staged camera's pictures follow only from how many it captured.
    #[test]
    fn staged_cameras_show_the_same_pictures_every_time() {
        for scene in Scene::ALL {
            let pictures = |live_views: usize| {
                let mut backend = SimulatedBackend { staged: true };
                let mut camera = backend.open(scene.id()).unwrap();
                for _ in 0..live_views {
                    camera.live_view().unwrap();
                }
                let first = camera.live_view().unwrap().rgba;
                let captured = camera.capture().unwrap().high_res;
                (first, captured, camera.live_view().unwrap().rgba)
            };
            let once = pictures(0);
            assert!(once == pictures(3), "{scene:?} differs from run to run");
            assert!(once.0 != once.2, "{scene:?} stays still between captures");
        }
    }

    #[test]
    fn settings_change_exposure() {
        let mut camera = SimulatedCamera::new(Scene::Tabletop);
        let base = camera.exposure();
        assert!((base - 1.0).abs() < 1e-5);
        camera.set(Setting::Iso, "800").unwrap();
        assert!((camera.exposure() - 2.0 * base).abs() < 1e-5);
        assert_eq!(camera.settings().iso.as_deref(), Some("800"));
        assert!(camera.set(Setting::Iso, "12").is_err());
        assert!(camera.set(Setting::Gain, "1").is_err());
    }

    fn choices(camera: &SimulatedCamera, setting: Setting) -> Vec<String> {
        let controls = camera.controls();
        let control = controls.iter().find(|c| c.setting == setting).unwrap();
        control.choices.clone()
    }

    /// The camera offers what a Canon camera does, named the same way.
    #[test]
    fn offers_canon_settings() {
        let camera = SimulatedCamera::new(Scene::Tabletop);
        assert_eq!(
            choices(&camera, Setting::Resolution),
            [
                "RAW",
                "JPEG Large",
                "JPEG Medium",
                "JPEG Small 1",
                "JPEG Small 2"
            ]
        );
        let shutters = choices(&camera, Setting::ShutterSpeed);
        assert_eq!(shutters.len(), 1 + 3 * 18 + 1);
        assert_eq!(shutters[..3], ["Bulb", "30\"", "25\""]);
        assert_eq!(shutters.last().unwrap(), "1/8000");
        assert!(shutters.contains(&"0\"3".to_owned()));
        let apertures = choices(&camera, Setting::Aperture);
        assert_eq!(apertures.len(), 3 * 8 + 1);
        assert_eq!(
            (apertures[0].as_str(), apertures[24].as_str()),
            ("f/1.4", "f/22")
        );
        let isos = choices(&camera, Setting::Iso);
        // Auto, the expanded ISO 50, and 100 to 102400.
        assert_eq!(isos.len(), 1 + 1 + 3 * 10 + 1);
        assert_eq!(isos[..3], ["Auto", "50", "100"]);
        assert_eq!(isos.last().unwrap(), "102400");
        // Every value is one the Canon backend reads back.
        for (setting, table) in [
            (Setting::ShutterSpeed, &canon::SHUTTER_SPEEDS[..]),
            (Setting::Aperture, &canon::APERTURES[..]),
            (Setting::Iso, &canon::ISOS[..]),
        ] {
            for choice in choices(&camera, setting) {
                assert!(table.iter().any(|(_, l)| *l == choice), "{choice}");
            }
        }
    }

    #[test]
    fn auto_iso_keeps_the_exposure() {
        let mut camera = SimulatedCamera::new(Scene::Tabletop);
        camera.set(Setting::Iso, "Auto").unwrap();
        assert_eq!(camera.settings().iso.as_deref(), Some("Auto"));
        assert!((camera.exposure() - 1.0).abs() < 1e-5);
        camera.set(Setting::ShutterSpeed, "1/250").unwrap();
        assert!((camera.exposure() - 1.0).abs() < 1e-5);
        // Past ISO 25600 Auto ISO runs out and the image darkens.
        camera.set(Setting::ShutterSpeed, "1/8000").unwrap();
        camera.set(Setting::Aperture, "f/22").unwrap();
        assert!(camera.exposure() < 0.5);
    }

    #[test]
    fn bulb_is_open_while_the_shutter_is_held() {
        let mut camera = SimulatedCamera::new(Scene::Tabletop);
        camera.set(Setting::ShutterSpeed, "Bulb").unwrap();
        let time = camera.exposure_time().as_secs_f32();
        assert!((time - BULB_TIME.as_secs_f32()).abs() < 0.05, "{time}");
        camera.set(Setting::ShutterSpeed, "1\"").unwrap();
        assert!((camera.exposure_time().as_secs_f32() - 1.0).abs() < 1e-3);
    }

    #[test]
    fn trading_keeps_the_brightness() {
        use brick_camera::exposure::{Triangle, partner, thirds};
        let camera = SimulatedCamera::new(Scene::Tabletop);
        let triangle = Triangle::new(&camera.controls());
        assert!(triangle.is_complete());
        let settings = camera.settings();
        let base = camera.exposure();
        for locked in [Setting::ShutterSpeed, Setting::Aperture, Setting::Iso] {
            for setting in [Setting::ShutterSpeed, Setting::Aperture, Setting::Iso] {
                let Some(other) = partner(locked, setting) else {
                    continue;
                };
                let current = thirds(setting, settings.get(setting).unwrap()).unwrap();
                for target in [current - 3, current + 3] {
                    let change = triangle
                        .nearest(&settings, setting, target, Some(other))
                        .unwrap();
                    let mut traded = SimulatedCamera::new(Scene::Tabletop);
                    for (s, v) in &change {
                        traded.set(*s, v).unwrap();
                    }
                    // Nominal values such as 1/60 are a little off true stops.
                    let error = (traded.exposure() / base).log2().abs();
                    assert!(error < 0.2, "{change:?} is {error} stops off");
                }
            }
        }
    }

    fn size(jpeg: &[u8]) -> (u32, u32) {
        let image = image::load_from_memory(jpeg).unwrap();
        (image.width(), image.height())
    }

    /// C4: the DSLR saves a RAW file holding a full size JPEG by default,
    /// with a JPEG of about 2K beside it, and a JPEG alone when set to one.
    #[test]
    fn capture_is_raw_or_jpeg() {
        let mut camera = SimulatedCamera::new(Scene::Tabletop);
        assert_eq!(camera.settings().resolution.as_deref(), Some("RAW"));
        let capture = camera.capture().unwrap();
        assert_eq!(capture.full.extension, "cr3");
        let inside = brick_camera::raw::embedded_jpeg(&capture.full.data).unwrap();
        assert_eq!(size(inside), DSLR_SIZES[0].1);
        assert_eq!(size(&capture.high_res), DSLR_PREVIEW_SIZE);

        camera.set(Setting::Resolution, "JPEG Small 1").unwrap();
        let capture = camera.capture().unwrap();
        assert_eq!(capture.full.extension, "jpg");
        assert_eq!(size(&capture.full.data), (2400, 1600));
        assert_eq!(capture.high_res, capture.full.data);
    }

    /// C12: the DSLR is found set to change its picture by itself, and is
    /// switched off it when opened, as a Canon camera is.
    #[test]
    fn opened_dslr_holds_its_picture_steady() {
        let camera = SimulatedCamera::new(Scene::Tabletop);
        let current = camera.settings();
        assert_eq!(current.white_balance.as_deref(), Some("5600 K"));
        assert_eq!(current.picture_style.as_deref(), Some("Standard"));
        assert_eq!(current.drive_mode.as_deref(), Some("Single shooting"));
        assert_eq!(
            choices(&camera, Setting::DriveMode),
            ["Single shooting", "Silent shutter: single shooting"]
        );
    }

    #[test]
    fn dslr_offers_canon_image_settings() {
        let mut camera = SimulatedCamera::new(Scene::Tabletop);
        let whites = choices(&camera, Setting::WhiteBalance);
        assert_eq!(whites[..3], ["Auto", "Auto: White priority", "Daylight"]);
        assert!(whites.contains(&"2800 K".to_owned()));
        assert_eq!(whites.last().unwrap(), "10000 K");
        // Every value is one the Canon backend names the same way.
        for (setting, table) in [
            (Setting::PictureStyle, &canon::PICTURE_STYLES[..]),
            (Setting::DriveMode, &canon::DRIVE_MODES[..]),
        ] {
            for choice in choices(&camera, setting) {
                assert!(table.iter().any(|(_, l)| *l == choice), "{choice}");
            }
        }
        for (white, _) in DSLR_WHITE_BALANCES {
            assert!(canon::WHITE_BALANCES.iter().any(|(_, l)| *l == white));
        }
        assert!(
            camera
                .set(Setting::DriveMode, "Continuous shooting")
                .is_err()
        );
        camera
            .set(Setting::DriveMode, "Silent shutter: single shooting")
            .unwrap();

        camera.set(Setting::WhiteBalance, "Tungsten").unwrap();
        let [red, _, blue] = camera.gain();
        assert!(red < blue);
        camera.set(Setting::WhiteBalance, "9000 K").unwrap();
        let [red, _, blue] = camera.gain();
        assert!(red > blue);
    }

    #[test]
    fn picture_style_changes_the_picture() {
        let mut camera = SimulatedCamera::new(Scene::Tabletop);
        camera.set(Setting::PictureStyle, "Monochrome").unwrap();
        let frame = camera.live_view().unwrap();
        assert!(
            frame
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| p[0].abs_diff(p[1]) <= 1 && p[1].abs_diff(p[2]) <= 1)
        );
        let mut pixel = [200, 100, 50, 255];
        apply_style(&mut pixel, (1.0, 1.3));
        assert!(pixel[0] > 200 && pixel[2] < 50);
    }

    /// C13: the lens is driven from live view, and autofocus finds focus.
    #[test]
    fn dslr_lens_focus_is_driven() {
        let mut camera = SimulatedCamera::new(Scene::Tabletop);
        assert!(camera.drives_focus());
        assert!(!SimulatedCamera::new(Scene::MoonBase).drives_focus());
        assert_eq!(camera.defocus(640, false).subject, 0.);
        let near = FocusDrive::Near(FocusStep::Large);
        assert!(camera.drive_focus(near).is_err());
        camera.set_live_view(true).unwrap();
        camera.drive_focus(near).unwrap();
        camera.drive_focus(near).unwrap();
        let blurred = camera.defocus(640, false).subject;
        assert!(blurred > 0.);
        camera
            .drive_focus(FocusDrive::Far(FocusStep::Small))
            .unwrap();
        assert!(camera.defocus(640, false).subject <= blurred);
        camera.drive_focus(FocusDrive::Auto(0.5, 0.5)).unwrap();
        assert_eq!(camera.defocus(640, false).subject, 0.);
        // The lens stops at the ends of its travel.
        for _ in 0..20 {
            camera
                .drive_focus(FocusDrive::Far(FocusStep::Large))
                .unwrap();
        }
        assert_eq!(camera.lens, LENS_FAR);
    }

    /// C22: the DSLR's focus is set to a position by counting steps, which
    /// gets to the same place whichever way it comes from.
    #[test]
    fn dslr_focus_is_set_by_counting_steps() {
        let mut camera = SimulatedCamera::new(Scene::Tabletop);
        assert_eq!(camera.settings().focus, None);
        assert!(camera.set(Setting::Focus, "60%").is_err(), "no live view");
        camera.set_live_view(true).unwrap();
        for (focus, lens) in [("60%", 600), ("50%", 500), ("60%", 600), ("0%", 0)] {
            camera.set(Setting::Focus, focus).unwrap();
            while camera.follow_focus().unwrap() {}
            assert_eq!(camera.settings().focus.as_deref(), Some(focus));
            assert_eq!(camera.lens, lens);
        }
        camera.drive_focus(FocusDrive::Auto(0.5, 0.5)).unwrap();
        assert_eq!(camera.settings().focus, None, "it was moved by hand");
        assert!(SimulatedCamera::new(Scene::MoonBase).focus_pace().is_none());
    }

    /// C16: the stabilizer is turned off when asked, so the picture holds
    /// still between captures, and left on otherwise, so the picture moves a
    /// little at each capture. Each picture records whether it was on.
    #[test]
    fn stabilizer_is_off_when_asked() {
        for scene in [Scene::Tabletop, Scene::NeonCity] {
            let mut camera = SimulatedCamera::new(scene);
            camera.set(Setting::Resolution, "JPEG Small 2").unwrap();
            camera.turn_off_stabilizer(true).unwrap();
            for _ in 0..3 {
                camera.capture().unwrap();
                assert_eq!(camera.drift_pixels(1280), (0, 0));
                assert_eq!(camera.stabilizer(), Some(false));
            }
            // Left as the lens's switch has it, it moves the picture.
            camera.turn_off_stabilizer(false).unwrap();
            let most = (STABILIZER_DRIFT * 1280.0).round() as i32;
            let mut seen = Vec::new();
            for _ in 0..3 {
                camera.capture().unwrap();
                let (dx, dy) = camera.drift_pixels(1280);
                assert!(dx.abs() <= most && dy.abs() <= most, "{dx}, {dy}");
                seen.push((dx, dy));
            }
            assert!(seen.iter().any(|d| *d != (0, 0)), "{seen:?}");
            assert!(seen.windows(2).any(|w| w[0] != w[1]), "{seen:?}");
            assert_eq!(camera.stabilizer(), Some(true));
        }
        // The webcam has no stabilizer.
        let mut webcam = SimulatedCamera::new(Scene::MoonBase);
        webcam.set(Setting::Resolution, "640x360").unwrap();
        webcam.capture().unwrap();
        assert_eq!(webcam.drift_pixels(360), (0, 0));
        assert_eq!(webcam.stabilizer(), None);
    }

    // Squared horizontal contrast in a patch of the live image. A soft
    // edge distributes the same contrast over several pixels.
    fn detail(rgba: &[u8], (x, y): (usize, usize)) -> u64 {
        let width = DSLR_LIVE_SIZE.0 as usize;
        let mut contrast = 0;
        for row in y - 20..y + 20 {
            let start = (row * width + x - 20) * 4;
            let strip = &rgba[start..start + 40 * 4];
            for (a, b) in strip.iter().zip(&strip[4..]) {
                contrast += u64::from(a.abs_diff(*b)).pow(2);
            }
        }
        contrast
    }

    #[test]
    fn aperture_changes_depth_at_constant_exposure() {
        // The sharp target and a distant tower, then the car and the skyline.
        for (scene, subject, distant, focus) in [
            (Scene::Tabletop, (480, 169), (358, 345), (0.39, 0.52)),
            (Scene::NeonCity, (480, 389), (418, 208), (0.5, 0.16)),
        ] {
            let mut camera = SimulatedCamera::new(scene);
            camera.set_live_view(true).unwrap();
            camera.set(Setting::Iso, "Auto").unwrap();
            camera.set(Setting::ShutterSpeed, "1/250").unwrap();
            camera.set(Setting::Aperture, "f/1.4").unwrap();
            let gain = camera.gain();
            let mut still = None;
            let wide = camera.draw(&mut still, DSLR_LIVE_SIZE, 0., true);
            camera.set(Setting::Aperture, "f/22").unwrap();
            assert_eq!(gain, camera.gain());
            assert!(wide == camera.draw(&mut still, DSLR_LIVE_SIZE, 0., true));
            let narrow = camera.draw(&mut still, DSLR_LIVE_SIZE, 0., false);
            assert_eq!(
                detail(&wide, subject),
                detail(&narrow, subject),
                "{scene:?}"
            );
            assert!(
                detail(&narrow, distant) > detail(&wide, distant),
                "{scene:?}"
            );
            camera.set_depth_of_field_preview(true).unwrap();
            assert!(narrow == camera.draw(&mut still, DSLR_LIVE_SIZE, 0., true));

            // At the same wide aperture, focus on the backdrop instead.
            camera.set(Setting::Aperture, "f/1.4").unwrap();
            camera
                .drive_focus(FocusDrive::Auto(focus.0, focus.1))
                .unwrap();
            assert_eq!(camera.lens, focus_position(Plane::Backdrop), "{scene:?}");
            let far = camera.draw(&mut still, DSLR_LIVE_SIZE, 0., true);
            assert!(detail(&far, subject) < detail(&wide, subject), "{scene:?}");
            assert!(detail(&far, distant) > detail(&wide, distant), "{scene:?}");
        }
    }

    /// CT17: live view shows the lens wide open, blurring more than the
    /// picture at a smaller aperture, unless the depth of field is
    /// previewed.
    #[test]
    fn live_view_previews_the_depth_of_field() {
        let mut camera = SimulatedCamera::new(Scene::Tabletop);
        assert!(camera.previews_depth_of_field());
        assert!((f_number("f/5.6") - 5.66).abs() < 0.01);
        assert!((f_number("f/1.4") - 1.41).abs() < 0.01);
        camera.set_live_view(true).unwrap();
        camera
            .drive_focus(FocusDrive::Near(FocusStep::Large))
            .unwrap();
        camera.set(Setting::Aperture, "f/11").unwrap();
        let picture = camera.defocus(640, false).subject;
        let wide_open = camera.defocus(640, true).subject;
        assert!(
            picture > 0. && wide_open > 4. * picture,
            "{wide_open} {picture}"
        );
        camera.set_depth_of_field_preview(true).unwrap();
        assert_eq!(camera.defocus(640, true).subject, picture);
        // At the widest aperture the preview changes nothing.
        camera.set(Setting::Aperture, "f/1.4").unwrap();
        camera.set_depth_of_field_preview(false).unwrap();
        assert_eq!(
            camera.defocus(640, true).subject,
            camera.defocus(640, false).subject
        );

        let mut webcam = SimulatedCamera::new(Scene::MoonBase);
        assert!(!webcam.previews_depth_of_field());
        assert!(webcam.set_depth_of_field_preview(true).is_err());
    }

    /// The webcam offers what the webcam backends list, named the same way.
    #[test]
    fn offers_webcam_settings() {
        let camera = SimulatedCamera::new(Scene::MoonBase);
        let settings: Vec<Setting> = camera.controls().iter().map(|c| c.setting).collect();
        assert_eq!(
            settings,
            [
                Setting::Resolution,
                Setting::ShutterSpeed,
                Setting::Gain,
                Setting::Hdr,
                Setting::WhiteBalance,
                Setting::Tint,
                Setting::Focus,
                Setting::Zoom,
                Setting::FieldOfView,
                Setting::ShowMode,
                Setting::Brightness,
                Setting::Contrast,
                Setting::Saturation,
                Setting::Vibrance,
                Setting::Sharpness,
                Setting::FrameAveraging
            ]
        );
        assert_eq!(
            choices(&camera, Setting::FrameAveraging),
            ["1", "2", "4", "8", "16"]
        );
        assert_eq!(
            choices(&camera, Setting::Resolution),
            ["1920x1080", "1280x720", "640x360"]
        );
        let shutters = choices(&camera, Setting::ShutterSpeed);
        assert_eq!(
            (
                shutters.first().unwrap().as_str(),
                shutters.last().unwrap().as_str()
            ),
            ("1/2000", "1/8")
        );
        let current = camera.settings();
        assert_eq!(current.shutter_speed.as_deref(), Some("1/60"));
        assert_eq!(current.gain.as_deref(), Some("0%"));
        assert_eq!(current.white_balance.as_deref(), Some("5000 K"));
        assert_eq!(current.focus.as_deref(), Some("50%"));
        assert_eq!(current.zoom.as_deref(), Some("1.0×"));
        assert_eq!(current.sharpness.as_deref(), Some("0%"));
        assert_eq!(current.frame_averaging.as_deref(), Some("1"));
        assert_eq!(current.aperture, None);
        assert_eq!(current.iso, None);
        // Every default is offered, is what a double click goes back to,
        // and gives the metered exposure in focus.
        let controls = camera.controls();
        for (setting, _, value) in WEBCAM_CONTROLS {
            let control = controls.iter().find(|c| c.setting == setting).unwrap();
            assert!(control.choices.contains(&value.to_owned()), "{value}");
            let default = (setting != Setting::Focus).then_some(value);
            assert_eq!(control.default.as_deref(), default);
        }
        assert!((camera.exposure() - 1.0).abs() < 0.01);
        assert_eq!(camera.gain()[0], camera.gain()[2]);
        assert_eq!(camera.webcam_blur(1080), 0.);
        assert_eq!(camera.style(), (1.0, 1.0));
        assert_eq!(camera.adjustment(Setting::Brightness), 0.0);
        assert_eq!(camera.adjustment(Setting::Tint), 0.0);
        assert_eq!(camera.adjustment(Setting::Vibrance), 0.0);
        assert_eq!(camera.field_of_view_zoom(), 1.0);
        assert_eq!(camera.sharpening(), 0.0);
        assert_eq!(choices(&camera, Setting::Hdr), [OFF, ON]);
        assert_eq!(
            choices(&camera, Setting::FieldOfView),
            ["90°", "78°", "65°"]
        );
    }

    /// The mean of a frame's red, green, and blue, and how far its
    /// channels spread on average.
    fn color(camera: &mut SimulatedCamera) -> ([f64; 3], f64) {
        let frame = camera.live_view().unwrap();
        let pixels = frame.rgba.as_chunks::<4>().0;
        let mut sum = [0.0; 3];
        let mut spread = 0.0;
        for p in pixels {
            for (total, channel) in sum.iter_mut().zip(p) {
                *total += f64::from(*channel);
            }
            spread += f64::from(p[0].max(p[1]).max(p[2]) - p[0].min(p[1]).min(p[2]));
        }
        let count = pixels.len() as f64;
        (sum.map(|total| total / count), spread / count)
    }

    #[test]
    fn logitech_settings_change_the_picture() {
        let mut camera = SimulatedCamera::new(Scene::MoonBase);
        let ([red, green, blue], spread) = color(&mut camera);
        let green_cast = |[r, g, b]: [f64; 3]| g - f64::midpoint(r, b);
        let neutral = green_cast([red, green, blue]);

        camera.set(Setting::Tint, "0%").unwrap();
        assert!(green_cast(color(&mut camera).0) > neutral + 10.0);
        camera.set(Setting::Tint, "100%").unwrap();
        assert!(green_cast(color(&mut camera).0) < neutral - 10.0);
        camera.set(Setting::Tint, "50%").unwrap();

        camera.set(Setting::Vibrance, "0%").unwrap();
        assert!(color(&mut camera).1 < spread / 2.0);
        camera.set(Setting::Vibrance, "100%").unwrap();
        assert!(color(&mut camera).1 > spread);
        camera.set(Setting::Vibrance, "50%").unwrap();

        let (mean, _) = mean_and_detail(&mut camera);
        camera.set(Setting::Hdr, ON).unwrap();
        assert!(mean_and_detail(&mut camera).0 > mean + 10.0);
        camera.set(Setting::Hdr, OFF).unwrap();

        // A narrower field of view magnifies the picture, as zoom does,
        // and the two add up.
        camera.set(Setting::Focus, "0%").unwrap();
        let wide = mean_and_detail(&mut camera).1;
        camera.set(Setting::FieldOfView, "65°").unwrap();
        let magnified = camera.field_of_view_zoom();
        assert!((magnified - 1.57).abs() < 0.01, "{magnified}");
        let narrow = mean_and_detail(&mut camera).1;
        assert!(narrow < wide, "{narrow} against {wide}");
        camera.set(Setting::Zoom, "2.0×").unwrap();
        assert!(mean_and_detail(&mut camera).1 < narrow);

        camera.set(Setting::ShowMode, ON).unwrap();
        assert_eq!(camera.settings().get(Setting::ShowMode), Some(ON));
        assert!(camera.set(Setting::FieldOfView, "100°").is_err());
    }

    /// The mean of a frame's pixels and how much neighboring pixels differ.
    fn mean_and_detail(camera: &mut SimulatedCamera) -> (f64, f64) {
        let frame = camera.live_view().unwrap();
        let luma: Vec<f64> = frame
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| (f64::from(p[0]) + f64::from(p[1]) + f64::from(p[2])) / 3.0)
            .collect();
        let mean = luma.iter().sum::<f64>() / luma.len() as f64;
        let detail = luma.windows(2).map(|w| (w[0] - w[1]).abs()).sum::<f64>() / luma.len() as f64;
        (mean, detail)
    }

    #[test]
    fn picture_adjustments_change_the_picture() {
        let mut camera = SimulatedCamera::new(Scene::MoonBase);
        let (mean, detail) = mean_and_detail(&mut camera);

        camera.set(Setting::Brightness, "100%").unwrap();
        assert!(mean_and_detail(&mut camera).0 > mean + 20.0);
        camera.set(Setting::Brightness, "50%").unwrap();

        camera.set(Setting::Contrast, "0%").unwrap();
        assert!(mean_and_detail(&mut camera).1 < detail / 2.0);
        camera.set(Setting::Contrast, "50%").unwrap();

        camera.set(Setting::Saturation, "0%").unwrap();
        let frame = camera.live_view().unwrap();
        let spread = frame
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| u32::from(p[0].abs_diff(p[2])))
            .max();
        // Only the noise is left between the channels of a gray picture.
        assert!(spread.unwrap() < 40, "{spread:?}");
        camera.set(Setting::Saturation, "50%").unwrap();

        // The default sharpens nothing; more sharpens.
        let soft = mean_and_detail(&mut camera).1;
        camera.set(Setting::Sharpness, "100%").unwrap();
        let sharp = mean_and_detail(&mut camera).1;
        assert!(soft < sharp, "{soft} against {sharp}");
        camera.set(Setting::Sharpness, "0%").unwrap();

        // Magnified, the same picture has fewer edges across it.
        camera.set(Setting::Focus, "0%").unwrap();
        let wide = mean_and_detail(&mut camera).1;
        let zooms = choices(&camera, Setting::Zoom);
        assert_eq!(zooms.first().map(String::as_str), Some("1.0×"));
        assert_eq!(zooms.last().map(String::as_str), Some("4.0×"));
        camera.set(Setting::Zoom, "4.0×").unwrap();
        assert!(mean_and_detail(&mut camera).1 < wide);
    }

    #[test]
    fn webcam_settings_change_the_picture() {
        let mut camera = SimulatedCamera::new(Scene::MoonBase);
        camera.set(Setting::ShutterSpeed, "1/30").unwrap();
        assert!((camera.exposure() - 2.0).abs() < 0.01);
        let gains = choices(&camera, Setting::Gain);
        camera.set(Setting::Gain, gains.last().unwrap()).unwrap();
        assert!(camera.exposure() > 10.0);
        assert!(camera.set(Setting::Aperture, "f/5.6").is_err());

        camera.set(Setting::WhiteBalance, "6500 K").unwrap();
        let [red, _, blue] = camera.gain();
        assert!(red > blue);
        camera.set(Setting::WhiteBalance, "2800 K").unwrap();
        let [red, _, blue] = camera.gain();
        assert!(red < blue);

        camera.set(Setting::Focus, "0%").unwrap();
        assert!(camera.webcam_blur(540) > 3.);
    }

    /// How much neighboring pixels differ, which noise raises.
    fn roughness(jpeg: &[u8]) -> f64 {
        let image = image::load_from_memory(jpeg).unwrap().into_luma8();
        let pixels = image.as_raw();
        let total: u64 = pixels
            .windows(2)
            .map(|w| u64::from(w[0].abs_diff(w[1])))
            .sum();
        total as f64 / pixels.len() as f64
    }

    #[test]
    fn averaging_frames_lowers_the_noise() {
        let mut camera = SimulatedCamera::new(Scene::MoonBase);
        camera.set(Setting::Resolution, "640x360").unwrap();
        // Defocus the set so sharp edges on the bricks don't dominate
        // the differences between neighboring pixels.
        camera.set(Setting::Focus, "0%").unwrap();
        // Two stops of gain make up for two stops less exposure time, so the
        // noise is high and the picture is not blown out.
        camera.set(Setting::ShutterSpeed, "1/250").unwrap();
        let gain = camera
            .values(Setting::Gain)
            .unwrap()
            .choices
            .iter()
            .find(|(_, value)| *value as f32 >= 2.0 * GAIN_PER_STOP)
            .map(|(label, _)| label.clone())
            .unwrap();
        camera.set(Setting::Gain, &gain).unwrap();
        assert!((camera.exposure() - 1.0).abs() < 0.2);

        let single = roughness(&camera.capture().unwrap().high_res);
        camera.set(Setting::FrameAveraging, "16").unwrap();
        assert_eq!(camera.settings().frame_averaging.as_deref(), Some("16"));
        let averaged = camera.capture().unwrap();
        let image = image::load_from_memory(&averaged.high_res).unwrap();
        assert_eq!((image.width(), image.height()), (640, 360));
        let averaged = roughness(&averaged.high_res);
        assert!(averaged * 2.0 < single, "{averaged} against {single}");
        assert!(camera.set(Setting::FrameAveraging, "3").is_err());
    }

    /// A Moon Base shot saved gain and focus as the webcam's own numbers
    /// before they were named in percentages.
    #[test]
    fn webcam_restores_settings_saved_as_numbers() {
        let mut camera = SimulatedCamera::new(Scene::MoonBase);
        camera.set(Setting::Gain, "0").unwrap();
        camera.set(Setting::Focus, "125").unwrap();
        assert_eq!(camera.settings().gain.as_deref(), Some("0%"));
        assert_eq!(camera.settings().focus.as_deref(), Some("50%"));
        camera.set(Setting::Focus, "100").unwrap();
        assert_eq!(camera.settings().focus.as_deref(), Some("40%"));
        assert!(camera.set(Setting::Focus, "sharp").is_err());
    }

    #[test]
    fn webcam_capture_is_a_jpeg_of_the_resolution() {
        let mut camera = SimulatedCamera::new(Scene::MoonBase);
        camera.set(Setting::Resolution, "640x360").unwrap();
        camera.set(Setting::Focus, "20%").unwrap();
        let capture = camera.capture().unwrap();
        let image = image::load_from_memory(&capture.high_res).unwrap();
        assert_eq!((image.width(), image.height()), (640, 360));
        let frame = camera.live_view().unwrap();
        assert_eq!((frame.width, frame.height), WEBCAM_LIVE_SIZE);
    }
}
