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
//! (C12). As a webcam it offers the resolutions, exposure time, gain, white
//! balance, focus, and frames averaged (C11) of a webcam, as the webcam
//! backends list them, and its picture has sensor noise that grows with
//! gain, which averaging frames lowers. Either way the settings change its
//! image the way they would on a real camera.

mod scene;

use std::io::Cursor;
use std::thread;
use std::time::{Duration, Instant};

use image::codecs::jpeg::JpegEncoder;

use super::Setting;
use super::canon;
use super::exposure::thirds;
use super::webcam::{self, Range};
use super::{
    Backend, Camera, CameraInfo, CameraSettings, Capture, Control, Error, FocusDrive, FocusStep,
    Frame, Result,
};
use scene::{Canvas, Scene};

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
const LIVE_INTERVAL: Duration = Duration::from_millis(33);
/// How long a DSLR capture takes besides the exposure, like the shutter and
/// transfer of a real camera.
const TRANSFER_TIME: Duration = Duration::from_millis(400);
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
/// The webcam's controls as a webcam describes them. Exposure time is in
/// units of 100 µs, 1/2000 to 1/8 s, and white balance in kelvin.
const WEBCAM_CONTROLS: [(Setting, Range); 4] = [
    (
        Setting::ShutterSpeed,
        Range {
            minimum: 5,
            maximum: 1250,
            step: 1,
        },
    ),
    (
        Setting::Gain,
        Range {
            minimum: 0,
            maximum: 255,
            step: 1,
        },
    ),
    (
        Setting::WhiteBalance,
        Range {
            minimum: 2800,
            maximum: 6500,
            step: 10,
        },
    ),
    (
        Setting::Focus,
        Range {
            minimum: 0,
            maximum: 250,
            step: 5,
        },
    ),
];
/// The webcam's defaults: fixed exposure, white balance, and focus (C8),
/// which give a sharp picture at the metered exposure.
const WEBCAM_DEFAULTS: [(Setting, &str); 4] = [
    (Setting::ShutterSpeed, "1/60"),
    (Setting::Gain, "0"),
    (Setting::WhiteBalance, "5000 K"),
    (Setting::Focus, "125"),
];
/// The exposure time of the metered exposure, in seconds.
const WEBCAM_METERED: f32 = 1.0 / 60.0;
/// How much gain doubles the light.
const GAIN_PER_STOP: f32 = 85.0;
/// The color temperature of the light in the scene, which a white balance
/// set to it shows neutral.
const SCENE_KELVIN: f32 = 5000.0;
/// The focus that brings the scene into focus.
const SHARP_FOCUS: i32 = 125;
/// The blur radius, as a share of the picture height, at the far ends of the
/// focus range.
const MOST_BLUR: f32 = 0.012;
/// How long a webcam takes to hand over a frame.
const WEBCAM_CAPTURE_TIME: Duration = Duration::from_millis(100);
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
/// How the DSLR is set when it is found, before it is opened (C12).
const DSLR_FOUND: [(Setting, &str); 3] = [
    (Setting::WhiteBalance, "Auto"),
    (Setting::PictureStyle, "Auto"),
    (Setting::DriveMode, "Continuous shooting"),
];
/// The DSLR lens's focus runs from 0, nearest, to `LENS_FAR`, and the scene
/// is in focus at `LENS_SHARP`.
const LENS_FAR: i32 = 1000;
const LENS_SHARP: i32 = 500;
/// How far the lens moves for each of the three step sizes (C13).
const LENS_STEPS: [i32; 3] = [4, 20, 100];
/// The webcam's sensor noise at no gain, and how much more it has at full
/// gain, as the most a channel is moved either way.
const WEBCAM_NOISE: f32 = 3.0;
const WEBCAM_GAIN_NOISE: f32 = 24.0;

pub struct SimulatedBackend;

impl Backend for SimulatedBackend {
    fn detect(&mut self) -> Vec<CameraInfo> {
        Scene::ALL
            .into_iter()
            .map(|scene| CameraInfo {
                id: scene.id().into(),
                name: scene.name(),
            })
            .collect()
    }

    fn open(&mut self, id: &str) -> Result<Box<dyn Camera>> {
        let scene = Scene::from_id(id)
            .ok_or_else(|| Error::Failed(t!("camera-simulated-missing", id = id)))?;
        Ok(Box::new(SimulatedCamera::new(scene)))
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
    last_frame: Instant,
    /// The still part of the live view scene at the current exposure.
    background: Option<([f32; 3], Vec<u8>)>,
    /// The state of the random numbers that make the webcam's noise.
    noise: u32,
    live_view: bool,
    /// Where the DSLR lens is focused, from 0 to `LENS_FAR` (C13).
    lens: i32,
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
            last_frame: Instant::now(),
            background: None,
            noise: 0x2545_f491,
            live_view: false,
            lens: LENS_SHARP,
        };
        if body == Body::Dslr {
            // C12, as on a Canon camera.
            for (setting, value) in canon::steady(&camera.settings(), &camera.controls()) {
                let _ = camera.set(setting, &value);
            }
        }
        camera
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

    /// How far out of focus the picture is, as a blur radius in pixels for a
    /// picture `height` pixels high.
    fn blur(&self, height: u32) -> usize {
        let off = match (self.body, self.values(Setting::Focus)) {
            (Body::Dslr, _) => (self.lens - LENS_SHARP).abs() as f32 / LENS_SHARP as f32,
            (Body::Webcam, Some(focus)) => {
                (focus.number() - SHARP_FOCUS).abs() as f32 / SHARP_FOCUS as f32
            }
            (Body::Webcam, None) => return 0,
        };
        (off * MOST_BLUR * height as f32).round() as usize
    }

    /// The contrast and saturation of the DSLR's picture style.
    fn style(&self) -> (f32, f32) {
        let style = self.value(Setting::PictureStyle);
        DSLR_PICTURE_STYLES
            .iter()
            .find(|(name, _, _)| *name == style)
            .map_or((1.0, 1.0), |(_, contrast, saturation)| {
                (*contrast, *saturation)
            })
    }

    fn time(&self) -> f32 {
        self.started.elapsed().as_secs_f32()
    }

    /// Adds the webcam's sensor noise to a picture, different each time, so
    /// no two frames are the same. A DSLR's noise is too low to matter.
    fn add_noise(&mut self, rgba: &mut [u8]) {
        if self.body != Body::Webcam {
            return;
        }
        let gain = self.number(Setting::Gain) as f32 / 255.0;
        let most = (WEBCAM_NOISE + gain * WEBCAM_GAIN_NOISE).round() as u32;
        let span = 2 * most + 1;
        let mut state = self.noise;
        for pixel in rgba.as_chunks_mut::<4>().0 {
            for channel in &mut pixel[..3] {
                // Xorshift: plenty random for noise, and fast.
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                let moved = i32::from(*channel) + (state % span) as i32 - most as i32;
                *channel = moved.clamp(0, 255) as u8;
            }
        }
        self.noise = state;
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

/// The resolutions and settings of a Canon DSLR.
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
    let found = |setting| {
        DSLR_FOUND
            .iter()
            .find(|(s, _)| *s == setting)
            .map_or("", |(_, v)| *v)
    };
    let settings = vec![
        (Setting::Resolution, Values::new(labels, DSLR_RAW)),
        (Setting::ShutterSpeed, Values::new(shutters, "1/60")),
        (Setting::Aperture, Values::new(apertures, "f/5.6")),
        (Setting::Iso, Values::new(isos, "400")),
        (
            Setting::PictureStyle,
            Values::new(numbered(&styles), found(Setting::PictureStyle)),
        ),
        (
            Setting::DriveMode,
            Values::new(numbered(&DSLR_DRIVE_MODES), found(Setting::DriveMode)),
        ),
        (
            Setting::WhiteBalance,
            Values::new(whites, found(Setting::WhiteBalance)),
        ),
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
    for ((setting, range), (_, default)) in WEBCAM_CONTROLS.into_iter().zip(WEBCAM_DEFAULTS) {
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

/// A captured picture as a camera's JPEG.
fn encode(rgb: &image::RgbImage) -> Result<Vec<u8>> {
    let mut jpeg = Vec::new();
    JpegEncoder::new_with_quality(Cursor::new(&mut jpeg), 90)
        .encode_image(rgb)
        .map_err(|e| Error::Failed(t!("camera-encode-failed", error = e.to_string())))?;
    Ok(jpeg)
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
                Control {
                    setting: *setting,
                    choices,
                }
            })
            .collect()
    }

    fn settings(&self) -> CameraSettings {
        let mut settings = CameraSettings::default();
        for (setting, values) in &self.settings {
            settings.set(*setting, Some(values.get().to_owned()));
        }
        settings
    }

    fn set(&mut self, setting: Setting, value: &str) -> Result<()> {
        let offered = setting != Setting::DriveMode || canon::one_picture(value);
        self.values_mut(setting)
            .filter(|_| offered)
            .and_then(|values| values.set(value))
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

    fn live_view(&mut self) -> Result<Frame> {
        let wait = LIVE_INTERVAL.saturating_sub(self.last_frame.elapsed());
        thread::sleep(wait);
        self.last_frame = Instant::now();

        let (width, height) = self.live_size();
        let gain = self.gain();
        if self.background.as_ref().is_none_or(|(g, _)| *g != gain) {
            self.background = Some((gain, render(self.scene, width, height, gain, None)));
        }
        let mut rgba = self
            .background
            .as_ref()
            .map(|(_, b)| b.clone())
            .unwrap_or_default();
        let mut canvas = Canvas {
            rgba: &mut rgba,
            width,
            height,
            gain,
        };
        self.scene.draw_moving(&mut canvas, self.time());
        apply_style(&mut rgba, self.style());
        box_blur(&mut rgba, width, height, self.blur(height));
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
        let (width, height) = self.size();
        let mut clean = render(self.scene, width, height, self.gain(), Some(self.time()));
        apply_style(&mut clean, self.style());
        box_blur(&mut clean, width, height, self.blur(height));
        // The scene is drawn once; only the noise changes from frame to
        // frame, which is what averaging lowers.
        let averaged = webcam::average(averaging, |_| {
            let mut rgba = clean.clone();
            self.add_noise(&mut rgba);
            Ok(Frame {
                width,
                height,
                rgba,
            })
        })?;
        let rgb = image::RgbaImage::from_raw(width, height, averaged.rgba)
            .map(|image| image::DynamicImage::ImageRgba8(image).into_rgb8())
            .ok_or_else(|| Error::Failed(t!("camera-simulated-wrong-size")))?;
        let jpeg = encode(&rgb)?;
        if self.body == Body::Dslr && self.value(Setting::Resolution) == DSLR_RAW {
            // A RAW file holds a full size JPEG, as a Canon RAW file does,
            // and is saved with a smaller JPEG beside it (C4).
            let (width, height) = DSLR_PREVIEW_SIZE;
            let beside =
                image::imageops::resize(&rgb, width, height, image::imageops::FilterType::Triangle);
            let raw = crate::raw::cr3(&jpeg, DSLR_SENSOR);
            return Capture::from_raw("cr3", raw, Some(encode(&beside)?));
        }
        Capture::from_jpeg(jpeg)
    }

    fn drives_focus(&self) -> bool {
        self.body == Body::Dslr
    }

    fn drive_focus(&mut self, drive: FocusDrive) -> Result<()> {
        if self.body != Body::Dslr {
            return Err(Error::Failed(t!("camera-focus-unsupported")));
        }
        // As on a Canon camera, the lens is only driven in live view.
        if !self.live_view {
            return Err(Error::Failed(t!("camera-live-view-off")));
        }
        let step = |step| match step {
            FocusStep::Small => LENS_STEPS[0],
            FocusStep::Medium => LENS_STEPS[1],
            FocusStep::Large => LENS_STEPS[2],
        };
        self.lens = match drive {
            FocusDrive::Near(s) => self.lens - step(s),
            FocusDrive::Far(s) => self.lens + step(s),
            // Every part of the scene is the same distance away.
            FocusDrive::Auto(..) => LENS_SHARP,
        }
        .clamp(0, LENS_FAR);
        Ok(())
    }
}

/// Changes the contrast and saturation of an RGBA image, as a picture style
/// does.
fn apply_style(rgba: &mut [u8], (contrast, saturation): (f32, f32)) {
    if contrast == 1.0 && saturation == 1.0 {
        return;
    }
    for pixel in rgba.as_chunks_mut::<4>().0 {
        let [r, g, b] = [pixel[0], pixel[1], pixel[2]].map(f32::from);
        let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        for channel in &mut pixel[..3] {
            let saturated = luma + (f32::from(*channel) - luma) * saturation;
            let contrasted = 128.0 + (saturated - 128.0) * contrast;
            *channel = contrasted.round().clamp(0.0, 255.0) as u8;
        }
    }
}

/// Blurs an RGBA image by averaging each pixel with those up to `radius`
/// pixels away across and then down, as an out of focus lens softens it.
fn box_blur(rgba: &mut [u8], width: u32, height: u32, radius: usize) {
    if radius == 0 {
        return;
    }
    let (width, height) = (width as usize, height as usize);
    let mut line = Vec::new();
    // Across each row, then down each column.
    for (lines, length, stride, step) in
        [(height, width, width * 4, 4), (width, height, 4, width * 4)]
    {
        for l in 0..lines {
            let start = l * stride;
            line.clear();
            line.extend((0..length).map(|i| {
                let p = start + i * step;
                [rgba[p], rgba[p + 1], rgba[p + 2]]
            }));
            let mut sums = [0u32; 3];
            let at = |i: isize| line[i.clamp(0, length as isize - 1) as usize];
            let r = radius as isize;
            for i in -r..=r {
                for (sum, c) in sums.iter_mut().zip(at(i)) {
                    *sum += u32::from(c);
                }
            }
            let count = (2 * radius + 1) as u32;
            for i in 0..length {
                let p = start + i * step;
                for c in 0..3 {
                    rgba[p + c] = (sums[c] / count) as u8;
                }
                let (out, inn) = (at(i as isize - r), at(i as isize + r + 1));
                for c in 0..3 {
                    sums[c] = sums[c] + u32::from(inn[c]) - u32::from(out[c]);
                }
            }
        }
    }
}

/// Renders the scene, with what moves in it at time `moving` if given.
fn render(scene: Scene, width: u32, height: u32, gain: [f32; 3], moving: Option<f32>) -> Vec<u8> {
    let aspect = width as f32 / height as f32;
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        let v = (y as f32 + 0.5) / height as f32;
        for x in 0..width {
            let u = (x as f32 + 0.5) / width as f32;
            rgba.extend_from_slice(&expose(scene.still(u, v, aspect), gain));
        }
    }
    if let Some(time) = moving {
        let mut canvas = Canvas {
            rgba: &mut rgba,
            width,
            height,
            gain,
        };
        scene.draw_moving(&mut canvas, time);
    }
    rgba
}

/// Applies the exposure gain and the display gamma to a linear color.
fn expose(color: [f32; 3], gain: [f32; 3]) -> [u8; 4] {
    let channel =
        |i: usize| ((color[i] * gain[i]).clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0).round() as u8;
    [channel(0), channel(1), channel(2), 255]
}

#[cfg(test)]
mod tests {
    use super::*;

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
        use super::super::exposure::{Triangle, partner, thirds};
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
        let inside = crate::raw::embedded_jpeg(&capture.full.data).unwrap();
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
        assert_eq!(camera.blur(640), 0);
        let near = FocusDrive::Near(FocusStep::Large);
        assert!(camera.drive_focus(near).is_err());
        camera.set_live_view(true).unwrap();
        camera.drive_focus(near).unwrap();
        camera.drive_focus(near).unwrap();
        let blurred = camera.blur(640);
        assert!(blurred > 0);
        camera
            .drive_focus(FocusDrive::Far(FocusStep::Small))
            .unwrap();
        assert!(camera.blur(640) <= blurred);
        camera.drive_focus(FocusDrive::Auto(0.5, 0.5)).unwrap();
        assert_eq!(camera.blur(640), 0);
        // The lens stops at the ends of its travel.
        for _ in 0..20 {
            camera
                .drive_focus(FocusDrive::Far(FocusStep::Large))
                .unwrap();
        }
        assert_eq!(camera.lens, LENS_FAR);
    }

    #[test]
    fn scenes_pick_their_kind_of_camera() {
        assert_eq!(Body::of(Scene::Tabletop), Body::Dslr);
        assert_eq!(Body::of(Scene::NeonCity), Body::Dslr);
        assert_eq!(Body::of(Scene::MoonBase), Body::Webcam);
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
                Setting::WhiteBalance,
                Setting::Focus,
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
        assert_eq!(current.gain.as_deref(), Some("0"));
        assert_eq!(current.white_balance.as_deref(), Some("5000 K"));
        assert_eq!(current.focus.as_deref(), Some("125"));
        assert_eq!(current.frame_averaging.as_deref(), Some("1"));
        assert_eq!(current.aperture, None);
        assert_eq!(current.iso, None);
        // Every default is offered, and gives the metered exposure in focus.
        for (setting, value) in WEBCAM_DEFAULTS {
            assert!(
                choices(&camera, setting).contains(&value.to_owned()),
                "{value}"
            );
        }
        assert!((camera.exposure() - 1.0).abs() < 0.01);
        assert_eq!(camera.gain()[0], camera.gain()[2]);
        assert_eq!(camera.blur(1080), 0);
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

        camera.set(Setting::Focus, "0").unwrap();
        assert!(camera.blur(540) > 3);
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
        // Two stops of gain make up for two stops less exposure time, so the
        // noise is high and the picture is not blown out.
        camera.set(Setting::ShutterSpeed, "1/250").unwrap();
        let gains = choices(&camera, Setting::Gain);
        let gain = gains
            .iter()
            .find(|g| g.parse::<f32>().unwrap() >= 2.0 * GAIN_PER_STOP)
            .unwrap();
        camera.set(Setting::Gain, gain).unwrap();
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

    #[test]
    fn dslr_does_not_average_frames() {
        let mut camera = SimulatedCamera::new(Scene::Tabletop);
        assert!(camera.set(Setting::FrameAveraging, "4").is_err());
        assert_eq!(camera.settings().frame_averaging, None);
    }

    #[test]
    fn blur_softens_edges() {
        // A white column on black, three pixels high.
        let (width, height) = (9, 3);
        let mut rgba = vec![0u8; width * height * 4];
        for y in 0..height {
            rgba[(y * width + 4) * 4..][..3].copy_from_slice(&[255; 3]);
        }
        box_blur(&mut rgba, width as u32, height as u32, 1);
        let red = |x: usize| rgba[(width + x) * 4];
        assert_eq!((red(2), red(3), red(4), red(5), red(6)), (0, 85, 85, 85, 0));
    }

    #[test]
    fn webcam_capture_is_a_jpeg_of_the_resolution() {
        let mut camera = SimulatedCamera::new(Scene::MoonBase);
        camera.set(Setting::Resolution, "640x360").unwrap();
        camera.set(Setting::Focus, "50").unwrap();
        let capture = camera.capture().unwrap();
        let image = image::load_from_memory(&capture.high_res).unwrap();
        assert_eq!((image.width(), image.height()), (640, 360));
        let frame = camera.live_view().unwrap();
        assert_eq!((frame.width, frame.height), WEBCAM_LIVE_SIZE);
    }
}
