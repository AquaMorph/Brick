//! A simulated camera for development builds, so the program can be built
//! and tested without hardware (C9).
//!
//! It acts like a Canon DSLR on its Manual mode with an f/1.4 lens: it offers
//! the JPEG sizes, shutter speeds (Bulb and 30" to 1/8000), apertures (f/1.4
//! to f/22), and ISO speeds (Auto and 50 to 102400) a Canon camera offers, in
//! thirds of a stop and named as the Canon backend names them, so the DSLR
//! settings can be tested without one. It draws a small tabletop scene with a
//! moving figure and a focus target, and the settings change its exposure the
//! way they would on a real camera.

use std::io::Cursor;
use std::thread;
use std::time::{Duration, Instant};

use image::codecs::jpeg::JpegEncoder;

use super::Setting;
use super::canon;
use super::exposure::thirds;
use super::{Backend, Camera, CameraInfo, CameraSettings, Capture, Control, Error, Frame, Result};

const ID: &str = "simulated";
const LIVE_SIZE: (u32, u32) = (960, 640);
/// JPEG sizes by their Canon size code with their pixel size, largest first,
/// as Canon lists them (C10).
const SIZES: [(u32, (u32, u32)); 4] = [
    (0, (2400, 1600)),
    (1, (1800, 1200)),
    (14, (1200, 800)),
    (15, (720, 480)),
];
const LIVE_INTERVAL: Duration = Duration::from_millis(33);
/// How long a capture takes besides the exposure, like the shutter and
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

pub struct SimulatedBackend;

impl Backend for SimulatedBackend {
    fn detect(&mut self) -> Vec<CameraInfo> {
        vec![CameraInfo {
            id: ID.into(),
            name: t!("camera-simulated-name"),
        }]
    }

    fn open(&mut self, id: &str) -> Result<Box<dyn Camera>> {
        if id != ID {
            return Err(Error::Failed(t!("camera-simulated-missing", id = id)));
        }
        Ok(Box::new(SimulatedCamera::new()))
    }
}

/// The Canon labels of the codes `keep` picks from a Canon table, in the
/// camera's order. Canon codes step 8 to a stop with thirds at 3 and 5, so the
/// half stop codes at 4 are left out, as a camera set to third stops does.
fn offered(table: &[(u32, &'static str)], keep: impl Fn(u32) -> bool) -> Vec<&'static str> {
    let mut labels: Vec<&'static str> = Vec::new();
    for (code, label) in table {
        if keep(*code) && !labels.contains(label) {
            labels.push(label);
        }
    }
    labels
}

fn is_third(code: u32) -> bool {
    matches!(code % 8, 0 | 3 | 5)
}

/// The values the camera offers for one setting and the one it is set to.
struct Values {
    labels: Vec<&'static str>,
    current: usize,
}

impl Values {
    fn new(labels: Vec<&'static str>, default: &str) -> Self {
        let current = labels.iter().position(|l| *l == default).unwrap_or(0);
        Self { labels, current }
    }

    fn get(&self) -> &'static str {
        self.labels[self.current]
    }

    fn set(&mut self, value: &str) -> Option<()> {
        self.current = self.labels.iter().position(|l| *l == value)?;
        Some(())
    }

    fn choices(&self) -> Vec<String> {
        self.labels.iter().map(|l| (*l).to_owned()).collect()
    }
}

struct SimulatedCamera {
    resolution: Values,
    shutter: Values,
    aperture: Values,
    iso: Values,
    started: Instant,
    last_frame: Instant,
    /// The still part of the live view scene at the current exposure.
    background: Option<(f32, Vec<u8>)>,
}

impl SimulatedCamera {
    fn new() -> Self {
        let sizes = SIZES
            .iter()
            .filter_map(|(code, _)| canon::size_label(*code))
            .collect();
        let shutters = offered(&canon::SHUTTER_SPEEDS, |code| {
            code == BULB || ((0x10..=0xA0).contains(&code) && is_third(code))
        });
        let apertures = offered(&canon::APERTURES, |code| {
            (0x10..=0x50).contains(&code) && is_third(code)
        });
        let isos = offered(&canon::ISOS, |code| {
            code == AUTO_ISO || ((0x40..=0x98).contains(&code) && is_third(code))
        });
        Self {
            resolution: Values::new(sizes, "Large"),
            shutter: Values::new(shutters, "1/60"),
            aperture: Values::new(apertures, "f/5.6"),
            iso: Values::new(isos, "400"),
            started: Instant::now(),
            last_frame: Instant::now(),
            background: None,
        }
    }

    fn size(&self) -> (u32, u32) {
        SIZES[self.resolution.current].1
    }

    /// The shutter speed in thirds of a stop. Bulb is open as long as the
    /// shutter button is held.
    fn shutter_thirds(&self) -> i32 {
        thirds(Setting::ShutterSpeed, self.shutter.get())
            .unwrap_or_else(|| (BULB_TIME.as_secs_f32().log2() * 3.0).round() as i32)
    }

    /// How long the shutter is open.
    fn exposure_time(&self) -> Duration {
        Duration::from_secs_f32(2f32.powf(self.shutter_thirds() as f32 / 3.0))
    }

    /// The ISO speed in thirds of a stop. Auto ISO picks the speed that
    /// brings the exposure to the metered one, as far as its range goes.
    fn iso_thirds(&self, aperture: i32) -> i32 {
        thirds(Setting::Iso, self.iso.get()).unwrap_or_else(|| {
            let (low, high) = AUTO_ISO_RANGE;
            (METERED - self.shutter_thirds() - aperture).clamp(low, high)
        })
    }

    /// Exposure relative to the metered exposure, as a factor of light.
    fn gain(&self) -> f32 {
        let aperture = thirds(Setting::Aperture, self.aperture.get()).unwrap_or_default();
        let total = self.shutter_thirds() + aperture + self.iso_thirds(aperture);
        2f32.powf((total - METERED) as f32 / 3.0)
    }

    fn time(&self) -> f32 {
        self.started.elapsed().as_secs_f32()
    }

    fn values(&mut self, setting: Setting) -> Option<&mut Values> {
        match setting {
            Setting::Resolution => Some(&mut self.resolution),
            Setting::ShutterSpeed => Some(&mut self.shutter),
            Setting::Aperture => Some(&mut self.aperture),
            Setting::Iso => Some(&mut self.iso),
            Setting::Gain | Setting::WhiteBalance | Setting::Focus => None,
        }
    }
}

impl Camera for SimulatedCamera {
    fn controls(&self) -> Vec<Control> {
        [
            (Setting::Resolution, &self.resolution),
            (Setting::ShutterSpeed, &self.shutter),
            (Setting::Aperture, &self.aperture),
            (Setting::Iso, &self.iso),
        ]
        .into_iter()
        .map(|(setting, values)| Control {
            setting,
            choices: values.choices(),
        })
        .collect()
    }

    fn settings(&self) -> CameraSettings {
        CameraSettings {
            resolution: Some(self.resolution.get().into()),
            shutter_speed: Some(self.shutter.get().into()),
            aperture: Some(self.aperture.get().into()),
            iso: Some(self.iso.get().into()),
            ..CameraSettings::default()
        }
    }

    fn set(&mut self, setting: Setting, value: &str) -> Result<()> {
        self.values(setting)
            .and_then(|values| values.set(value))
            .ok_or_else(|| {
                Error::Failed(t!(
                    "camera-simulated-unsupported",
                    setting = setting.in_sentence(),
                    value = value
                ))
            })
    }

    fn set_live_view(&mut self, _on: bool) -> Result<()> {
        Ok(())
    }

    fn live_view(&mut self) -> Result<Frame> {
        let wait = LIVE_INTERVAL.saturating_sub(self.last_frame.elapsed());
        thread::sleep(wait);
        self.last_frame = Instant::now();

        let (width, height) = LIVE_SIZE;
        let gain = self.gain();
        if self.background.as_ref().is_none_or(|(g, _)| *g != gain) {
            self.background = Some((gain, render(width, height, gain, None)));
        }
        let mut rgba = self
            .background
            .as_ref()
            .map(|(_, b)| b.clone())
            .unwrap_or_default();
        draw_figure(&mut rgba, width, height, gain, self.time());
        Ok(Frame {
            width,
            height,
            rgba,
        })
    }

    fn capture(&mut self) -> Result<Capture> {
        thread::sleep(self.exposure_time() + TRANSFER_TIME);
        let (width, height) = self.size();
        let rgba = render(width, height, self.gain(), Some(self.time()));
        let rgb = image::RgbaImage::from_raw(width, height, rgba)
            .map(|image| image::DynamicImage::ImageRgba8(image).into_rgb8())
            .ok_or_else(|| Error::Failed(t!("camera-simulated-wrong-size")))?;
        let mut jpeg = Vec::new();
        JpegEncoder::new_with_quality(Cursor::new(&mut jpeg), 90)
            .encode_image(&rgb)
            .map_err(|e| Error::Failed(t!("camera-encode-failed", error = e.to_string())))?;
        Ok(Capture { jpeg, raw: None })
    }
}

/// Renders the scene, with the moving figure at time `figure` if given.
fn render(width: u32, height: u32, gain: f32, figure: Option<f32>) -> Vec<u8> {
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        let v = (y as f32 + 0.5) / height as f32;
        for x in 0..width {
            let u = (x as f32 + 0.5) / width as f32;
            rgba.extend_from_slice(&expose(scene(u, v, width as f32 / height as f32), gain));
        }
    }
    if let Some(time) = figure {
        draw_figure(&mut rgba, width, height, gain, time);
    }
    rgba
}

/// The still scene's linear color at `u`, `v` (0 to 1 across and down).
fn scene(u: f32, v: f32, aspect: f32) -> [f32; 3] {
    // Focus target: a star of alternating wedges, fine at the center.
    let (dx, dy) = ((u - 0.5) * aspect, v - 0.38);
    let r = (dx * dx + dy * dy).sqrt();
    if r < 0.13 {
        let wedge = ((dy.atan2(dx) / std::f32::consts::TAU + 0.5) * 48.0) as u32;
        return if wedge.is_multiple_of(2) {
            [0.03; 3]
        } else {
            [0.8; 3]
        };
    }
    if r < 0.135 {
        return [0.03; 3];
    }

    // Blocks standing on the table.
    let blocks = [
        (0.12, 0.30, 0.48, [0.42, 0.08, 0.05]),
        (0.70, 0.86, 0.54, [0.08, 0.16, 0.42]),
        (0.32, 0.40, 0.60, [0.62, 0.48, 0.06]),
    ];
    for (left, right, top, color) in blocks {
        if (left..right).contains(&u) && (top..0.70).contains(&v) {
            let row = ((v - top) / 0.04) as u32;
            let offset = if row.is_multiple_of(2) { 0.0 } else { 0.03 };
            let mortar = (v - top) % 0.04 < 0.004 || (u - left + offset) % 0.06 < 0.004;
            return if mortar { [0.25, 0.24, 0.22] } else { color };
        }
    }

    if v >= 0.70 {
        // A checkered table top.
        let check = ((u * 16.0) as u32 + ((v - 0.70) * 24.0) as u32).is_multiple_of(2);
        return if check {
            [0.36, 0.22, 0.12]
        } else {
            [0.30, 0.18, 0.10]
        };
    }
    // The back wall, lit from above.
    let light = 0.30 - v * 0.15;
    [light, light * 0.97, light * 0.92]
}

/// Draws the moving figure, a green ball that slides along the table.
fn draw_figure(rgba: &mut [u8], width: u32, height: u32, gain: f32, time: f32) {
    let (w, h) = (width as f32, height as f32);
    let cx = (0.5 + 0.32 * (time * 0.8).sin()) * w;
    let cy = 0.64 * h;
    let radius = 0.06 * h;
    let color = expose([0.10, 0.45, 0.12], gain);
    let shade = expose([0.04, 0.18, 0.05], gain);
    let x0 = (cx - radius).max(0.0) as u32;
    let x1 = ((cx + radius) as u32).min(width.saturating_sub(1));
    let y0 = (cy - radius).max(0.0) as u32;
    let y1 = ((cy + radius) as u32).min(height.saturating_sub(1));
    for y in y0..=y1 {
        for x in x0..=x1 {
            let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
            if dx * dx + dy * dy <= radius * radius {
                let i = ((y * width + x) * 4) as usize;
                let lit = dx + dy < 0.0;
                rgba[i..i + 4].copy_from_slice(if lit { &color } else { &shade });
            }
        }
    }
}

/// Applies the exposure gain and the display gamma to a linear color.
fn expose(color: [f32; 3], gain: f32) -> [u8; 4] {
    let channel = |c: f32| ((c * gain).clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0).round() as u8;
    [channel(color[0]), channel(color[1]), channel(color[2]), 255]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_change_exposure() {
        let mut camera = SimulatedCamera::new();
        let base = camera.gain();
        assert!((base - 1.0).abs() < 1e-5);
        camera.set(Setting::Iso, "800").unwrap();
        assert!((camera.gain() - 2.0 * base).abs() < 1e-5);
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
        let camera = SimulatedCamera::new();
        assert_eq!(
            choices(&camera, Setting::Resolution),
            ["Large", "Medium", "Small 1", "Small 2"]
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
        let mut camera = SimulatedCamera::new();
        camera.set(Setting::Iso, "Auto").unwrap();
        assert_eq!(camera.settings().iso.as_deref(), Some("Auto"));
        assert!((camera.gain() - 1.0).abs() < 1e-5);
        camera.set(Setting::ShutterSpeed, "1/250").unwrap();
        assert!((camera.gain() - 1.0).abs() < 1e-5);
        // Past ISO 25600 Auto ISO runs out and the image darkens.
        camera.set(Setting::ShutterSpeed, "1/8000").unwrap();
        camera.set(Setting::Aperture, "f/22").unwrap();
        assert!(camera.gain() < 0.5);
    }

    #[test]
    fn bulb_is_open_while_the_shutter_is_held() {
        let mut camera = SimulatedCamera::new();
        camera.set(Setting::ShutterSpeed, "Bulb").unwrap();
        let time = camera.exposure_time().as_secs_f32();
        assert!((time - BULB_TIME.as_secs_f32()).abs() < 0.05, "{time}");
        camera.set(Setting::ShutterSpeed, "1\"").unwrap();
        assert!((camera.exposure_time().as_secs_f32() - 1.0).abs() < 1e-3);
    }

    #[test]
    fn trading_keeps_the_brightness() {
        use super::super::exposure::{Triangle, partner, thirds};
        let camera = SimulatedCamera::new();
        let triangle = Triangle::new(&camera.controls());
        assert!(triangle.is_complete());
        let settings = camera.settings();
        let base = camera.gain();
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
                    let mut traded = SimulatedCamera::new();
                    for (s, v) in &change {
                        traded.set(*s, v).unwrap();
                    }
                    // Nominal values such as 1/60 are a little off true stops.
                    let error = (traded.gain() / base).log2().abs();
                    assert!(error < 0.2, "{change:?} is {error} stops off");
                }
            }
        }
    }

    #[test]
    fn capture_is_a_jpeg() {
        let mut camera = SimulatedCamera::new();
        let capture = camera.capture().unwrap();
        let image = image::load_from_memory(&capture.jpeg).unwrap();
        assert_eq!((image.width(), image.height()), SIZES[0].1);
        assert_eq!(camera.settings().resolution.as_deref(), Some("Large"));
        camera.set(Setting::Resolution, "Small 1").unwrap();
        let capture = camera.capture().unwrap();
        let image = image::load_from_memory(&capture.jpeg).unwrap();
        assert_eq!((image.width(), image.height()), (1200, 800));
    }
}
