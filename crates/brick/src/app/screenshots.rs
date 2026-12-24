//! The screenshots of the website (B22): a short film is staged with the
//! simulated camera (C9), its frames captured as an animator captures them,
//! and the program is shown on each of its tabs and dialogs, drawn off
//! screen by the graphics card as its window draws it.

#![allow(
    clippy::expect_used,
    reason = "a development tool, where a failed step stops the run"
)]

use std::f32::consts::TAU;
use std::fs;
use std::iter;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui::{self, Event, Key, Modifiers, Pos2};
use eframe::{egui_wgpu, wgpu};

use super::{BrickApp, Tab};
use crate::camera::Cameras;
use crate::file_menu::FileAction;
use crate::help::HelpAction;
use crate::settings::Settings;
use crate::sound_effects::SoundSettings;
use crate::theme::ThemeChoice;
use crate::ui_test;
use brick_project::{self as project, Column, FrameRate, Project, ShotId};

/// The size of the window shown, in points: the size of a laptop's screen,
/// a little larger than the smallest window (U4).
const WINDOW: egui::Vec2 = egui::vec2(1440.0, 900.0);
/// Pixels to the point, as on a high DPI screen (U4).
const SCALE: f32 = 2.0;
/// How long the program is left to settle before each screenshot, for the
/// pictures it reads in the background and the animations of its controls.
const SETTLE: Duration = Duration::from_millis(2500);
/// How long a camera or the frames it captures are waited for.
const TIMEOUT: Duration = Duration::from_secs(60);
/// The time between captures, which moves what moves in the simulated
/// camera's scenes along a little each frame.
const BETWEEN_CAPTURES: Duration = Duration::from_millis(160);

/// The film the screenshots show, as a Fountain script (DT10).
const SCRIPT: &str = "\
Title: The Clockwork Moon
Author: Buddy

EXT. CHECKERBOARD PLAIN - SUNSET

Stepped towers throw long shadows. A clock droops over a ledge, melting in the heat.

BUDDY hops. A red and gold BALL rolls in and hops in reply.

BALL
(to itself)
Right on time.

EXT. NEON CITY - NIGHT

Rain on the neon signs. A pink hologram of Buddy winks above the diner.

A hover car glides by. Its lights ripple in the puddles.

EXT. MOON BASE - NIGHT

A monorail climbs the hill. Buddy flies overhead in a blue spaceship.

INT. CLOCK TOWER - DAWN

Great gears turn. The BALL rests beneath them at last.

BALL
Home.
";

/// Draws every screenshot into `out` as PNG files, staging the film in
/// `work`, which is emptied first.
pub fn run(out: &Path, work: &Path) -> Result<(), String> {
    fs::create_dir_all(out).map_err(|e| format!("cannot create {}: {e}", out.display()))?;
    super::staging::empty(work)?;

    let mut session = Session::new(out)?;
    let film = stage(&mut session, work)?;

    session.picker(work)?;
    session.direct(&film)?;
    session.audio(&film)?;
    session.lighting(&film)?;
    session.cinematography(&film)?;
    session.moco(&film)?;
    session.animation(&film)?;
    session.export(&film)?;
    session.dialogs()?;
    keep_film(&film, out)
}

/// The film the screenshots are taken of, by its folder.
struct Film {
    root: PathBuf,
}

/// The program, the window it is shown in, and the graphics card that
/// draws it.
struct Session {
    out: PathBuf,
    ctx: egui::Context,
    app: BrickApp,
    frame: eframe::Frame,
    renderer: Renderer,
    started: Instant,
    /// What the last pass drew.
    output: Option<egui::FullOutput>,
}

impl Session {
    fn new(out: &Path) -> Result<Self, String> {
        let ctx = egui::Context::default();
        crate::install(&ctx);
        // The names of the controls, to find them to click.
        ctx.enable_accesskit();
        let mut settings = Settings::unsaved();
        quiet(&mut settings)?;
        let cameras = simulated(&ctx, "simulated");
        let app = BrickApp::with(&ctx, settings, cameras);
        Ok(Self {
            out: out.to_owned(),
            ctx,
            app,
            frame: eframe::Frame::_new_kittest(),
            renderer: Renderer::new()?,
            started: Instant::now(),
            output: None,
        })
    }

    /// Runs one pass of the program with `events`, as the window would.
    fn step(&mut self, events: Vec<Event>) {
        let viewport = egui::ViewportInfo {
            native_pixels_per_point: Some(SCALE),
            focused: Some(true),
            ..Default::default()
        };
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, WINDOW)),
            viewports: iter::once((egui::ViewportId::ROOT, viewport)).collect(),
            time: Some(self.started.elapsed().as_secs_f64()),
            predicted_dt: 1.0 / 60.0,
            max_texture_side: Some(self.renderer.max_texture_side()),
            focused: true,
            events,
            ..Default::default()
        };
        let (app, frame) = (&mut self.app, &mut self.frame);
        let mut output = self.ctx.run_ui(input, |ui| eframe::App::ui(app, ui, frame));
        self.renderer.textures(&mut output.textures_delta);
        self.output = Some(output);
    }

    /// Runs the program for `time`, about as often as a screen refreshes.
    fn run_for(&mut self, time: Duration) {
        let until = Instant::now() + time;
        while Instant::now() < until {
            self.step(Vec::new());
            thread::sleep(Duration::from_millis(16));
        }
    }

    /// Runs the program until `done` says so.
    fn run_until(
        &mut self,
        what: &str,
        mut done: impl FnMut(&BrickApp) -> bool,
    ) -> Result<(), String> {
        let started = Instant::now();
        while !done(&self.app) {
            if started.elapsed() > TIMEOUT {
                return Err(format!("timed out waiting for {what}"));
            }
            self.step(Vec::new());
            thread::sleep(Duration::from_millis(8));
        }
        Ok(())
    }

    /// Presses and lets go of `key`, as the user would.
    fn press(&mut self, key: Key) {
        self.press_with(key, Modifiers::NONE);
    }

    /// Presses and lets go of `key` while `modifiers` are held.
    fn press_with(&mut self, key: Key, modifiers: Modifiers) {
        for pressed in [true, false] {
            self.step(vec![Event::Key {
                key,
                physical_key: Some(key),
                pressed,
                repeat: false,
                modifiers,
            }]);
        }
    }

    /// Clicks the first control whose name, as screen readers are told it,
    /// holds `name`.
    fn click(&mut self, name: &str) -> Result<(), String> {
        let output = self.output.as_ref().ok_or("nothing is drawn yet")?;
        let found = ui_test::drawn(&self.ctx, output)
            .into_iter()
            .find(|drawn| drawn.name.contains(name))
            .ok_or_else(|| {
                let names: Vec<String> = ui_test::drawn(&self.ctx, output)
                    .into_iter()
                    .map(|drawn| drawn.name)
                    .collect();
                format!("no control named {name:?} is drawn among {names:?}")
            })?;
        self.click_at(found.rect.center());
        Ok(())
    }

    /// Clicks at `at`, in points, for what screen readers are told no name
    /// of, such as the header of a lane.
    fn click_at(&mut self, at: Pos2) {
        // Hovered a moment first, as a hand on a mouse does.
        self.step(vec![Event::PointerMoved(at)]);
        for _ in 0..3 {
            self.step(Vec::new());
        }
        for events in ui_test::click(at) {
            self.step(events);
        }
        // Moved away, so nothing is left looking hovered.
        self.step(vec![Event::PointerGone]);
    }

    /// Waits until the camera shows live view.
    fn live_view(&mut self) -> Result<(), String> {
        self.run_until("live view", |app| {
            app.cameras.is_connected() && app.cameras.live_frame().is_some()
        })
    }

    /// Captures `count` frames of the active take on the Animation tab
    /// with the Enter key (AT2), each written to disk before the next.
    fn capture(&mut self, count: usize) -> Result<(), String> {
        self.app.show_tab(Tab::Animation);
        self.live_view()?;
        for _ in 0..count {
            let before = frames(&self.app);
            self.press(Key::Enter);
            self.run_until("a capture", |app| {
                frames(app) > before && !app.cameras.is_capturing()
            })?;
            self.run_for(BETWEEN_CAPTURES);
        }
        self.errors()
    }

    /// Fails with the errors the program shows, if any (U5).
    fn errors(&self) -> Result<(), String> {
        match self.app.errors.as_slice() {
            [] => Ok(()),
            errors => Err(errors.join("\n")),
        }
    }

    /// Shows the simulated camera of `id`, as if the user picked it.
    fn use_camera(&mut self, id: &str) {
        self.app.cameras = simulated(&self.ctx, id);
        self.app.applied_shot = None;
    }

    /// Lets the program settle, then draws it to `name`.png.
    fn shoot(&mut self, name: &str) -> Result<(), String> {
        self.run_for(SETTLE);
        // Lights nobody can reach say so (LT12), which is beside the
        // point of a screenshot.
        self.app.errors.clear();
        self.step(Vec::new());
        self.step(Vec::new());
        let output = self.output.as_ref().ok_or("nothing is drawn yet")?;
        let image = self.renderer.render(&self.ctx, output)?;
        let image = opaque(image);
        let path = self.out.join(format!("{name}.png"));
        image
            .save(&path)
            .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        eprintln!("wrote {}", path.display());
        Ok(())
    }

    /// The project picker with the film among the recent projects (P2).
    fn picker(&mut self, work: &Path) -> Result<(), String> {
        for (name, folder) in [
            ("Lunchbox Heist", "Lunchbox Heist"),
            ("Brick by Brick", "Brick by Brick"),
        ] {
            let root = work.join(folder);
            let project =
                Project::create(&root, name, FrameRate::default()).map_err(|e| e.to_string())?;
            drop(project);
            self.app
                .settings
                .add_recent(&root, name)
                .map_err(|e| e.to_string())?;
        }
        self.app.close_project();
        self.shoot("project-picker")?;
        self.app.file_action(&self.ctx.clone(), FileAction::New);
        self.shoot("new-project")?;
        self.app.dialog = None;
        Ok(())
    }

    fn open(&mut self, film: &Film) -> Result<(), String> {
        if self.app.project.is_none() {
            let project = Project::open(&film.root).map_err(|e| e.to_string())?;
            self.app.set_project(project);
        }
        Ok(())
    }

    /// The Direct tab with the first scene selected, showing its part of
    /// the script (DT12, DT15).
    fn direct(&mut self, film: &Film) -> Result<(), String> {
        self.open(film)?;
        self.app.show_tab(Tab::Direct);
        self.run_for(SETTLE);
        self.shoot("direct")?;
        self.click("EXT. CHECKERBOARD PLAIN - SUNSET")?;
        self.shoot("direct-script")
    }

    /// The Audio tab with the shot's music on its timeline (AU3).
    fn audio(&mut self, film: &Film) -> Result<(), String> {
        self.open(film)?;
        self.app.show_tab(Tab::Audio);
        self.run_for(SETTLE);
        // The header of the music's lane, below the mix's and the mouths'.
        self.click_at(egui::pos2(80.0, 305.0));
        // A mouth of the line, lit on the chart (AU18).
        let mark = project::MouthMark {
            frame: 14,
            mouth: project::Mouth::Ai,
        };
        self.click(&crate::mouths::on_frame(mark))?;
        self.shoot("audio")
    }

    /// The Lighting tab with the shot's lights keyed (LT5).
    fn lighting(&mut self, film: &Film) -> Result<(), String> {
        self.open(film)?;
        self.app.show_tab(Tab::Lighting);
        self.live_view()?;
        self.run_for(SETTLE);
        // The key light, and its next key, with its details (LT13).
        let key = self.app.project.as_ref().and_then(|project| {
            let light = project.lights().iter().find(|l| l.name == "Key light")?;
            Some(light.id)
        });
        if let Some(id) = key {
            self.app.lighting.select_light(id);
        }
        self.step(Vec::new());
        self.press_with(Key::ArrowRight, Modifiers::SHIFT);
        self.shoot("lighting")?;
        self.click(&t!("curve-collapse"))?;
        self.shoot("lighting-folded")?;
        self.click(&t!("curve-expand"))
    }

    /// The Cinematography tab with its scopes and a test shot (CT9, CT12).
    fn cinematography(&mut self, film: &Film) -> Result<(), String> {
        self.open(film)?;
        self.app.show_tab(Tab::Cinematography);
        self.live_view()?;
        self.press(Key::Enter);
        self.run_until("a test shot", |app| {
            !app.cameras.is_capturing() && app.pending.capture.is_none()
        })?;
        self.run_for(SETTLE);
        self.press(Key::Enter);
        self.run_until("a test shot", |app| {
            !app.cameras.is_capturing() && app.pending.capture.is_none()
        })?;
        self.shoot("cinematography")
    }

    /// The MOCO tab with the rig's focus axis keyed for a focus pull on
    /// the monorail shot, filmed with the webcam, whose focus is set
    /// digitally (MC2, MC3).
    fn moco(&mut self, film: &Film) -> Result<(), String> {
        self.open(film)?;
        let e = |e: project::Error| e.to_string();
        let project = self.app.project.as_mut().ok_or("no project is open")?;
        let previous = project.active();
        let shot = project
            .scenes()
            .iter()
            .enumerate()
            .find_map(|(scene, s)| {
                let index = s
                    .shots()
                    .iter()
                    .position(|shot| shot.name() == "Monorail")?;
                Some(ShotId { scene, shot: index })
            })
            .ok_or("the monorail shot is missing")?;
        let axis = project
            .add_axis(project::Axis::new(project::AxisKind::Focus, "Focus".into()))
            .map_err(e)?;
        let mut moco = project::ShotMoco::default();
        for (frame, value, fade) in [
            (1, 15.0, project::Fade::Hold),
            (3, 15.0, project::Fade::Smooth),
            (10, 80.0, project::Fade::SlowIn),
            (16, 55.0, project::Fade::Smooth),
        ] {
            moco.set_key(axis, project::MocoKey { frame, value, fade });
        }
        project.set_moco(shot, moco).map_err(e)?;
        project.set_active(Some(shot.take(1))).map_err(e)?;
        self.use_camera("simulated-moon-base");
        self.app.show_tab(Tab::Moco);
        self.live_view()?;
        self.run_for(SETTLE);
        // The key the focus eases into, with its details.
        self.press_with(Key::ArrowRight, Modifiers::SHIFT);
        self.press_with(Key::ArrowRight, Modifiers::SHIFT);
        self.shoot("moco")?;

        self.use_camera("simulated");
        let project = self.app.project.as_mut().ok_or("no project is open")?;
        project.set_active(previous).map_err(e)?;
        Ok(())
    }

    /// The Animation tab, plain, with onion skins and the X-sheet, and with
    /// the drawing panel (AT8, AT23, AT29).
    fn animation(&mut self, film: &Film) -> Result<(), String> {
        self.open(film)?;
        self.app.show_tab(Tab::Animation);
        self.live_view()?;
        self.shoot("animation")?;

        // Onion skins and the X-sheet.
        self.press(Key::O);
        self.press(Key::X);
        self.shoot("animation-onion-skin")?;
        self.press(Key::O);

        // The guides, and the drawing panel in the X-sheet's place.
        self.press(Key::G);
        self.press(Key::D);
        self.shoot("animation-drawing")?;
        self.press(Key::D);
        self.press(Key::G);

        // A frame picked in the timeline, in the Light theme (U8).
        self.press(Key::ArrowLeft);
        self.press(Key::ArrowLeft);
        self.app
            .settings
            .set_theme(ThemeChoice::Light)
            .map_err(|e| e.to_string())?;
        self.shoot("animation-light")?;
        self.app
            .settings
            .set_theme(ThemeChoice::Black)
            .map_err(|e| e.to_string())?;
        self.press(Key::X);
        self.press(Key::Escape);
        Ok(())
    }

    /// The Export tab with the whole film selected (EX7, EX12).
    fn export(&mut self, film: &Film) -> Result<(), String> {
        self.open(film)?;
        self.app.show_tab(Tab::Export);
        self.shoot("export")
    }

    /// Settings, Keyboard Shortcuts, and About Brick (F13, F16, F21).
    fn dialogs(&mut self) -> Result<(), String> {
        self.app.show_tab(Tab::Animation);
        let ctx = self.ctx.clone();
        self.app.file_action(&ctx, FileAction::Settings);
        self.shoot("settings")?;
        self.click(&t!("app-settings-controllers"))?;
        self.shoot("controllers")?;
        self.app.app_settings = None;
        self.app.help_action(HelpAction::Shortcuts);
        self.shoot("keyboard-shortcuts")?;
        self.app.help = None;
        self.app.help_action(HelpAction::About);
        self.shoot("about")?;
        self.app.help = None;
        Ok(())
    }
}

/// Keeps the program from being heard or keeping the computer awake while
/// the screenshots are taken.
fn quiet(settings: &mut Settings) -> Result<(), String> {
    settings
        .set_sounds(SoundSettings {
            enabled: false,
            ..SoundSettings::default()
        })
        .map_err(|e| e.to_string())?;
    settings.set_keep_awake(false).map_err(|e| e.to_string())?;
    settings.set_scrub_audio(false).map_err(|e| e.to_string())
}

/// The simulated camera showing the scene of `id`.
fn simulated(ctx: &egui::Context, id: &str) -> Cameras {
    Cameras::with_backends(
        ctx,
        Some(id.to_owned()),
        vec![brick_camera_backends::staged_backend()],
    )
}

/// How many frames the active take has.
fn frames(app: &BrickApp) -> usize {
    app.project
        .as_ref()
        .and_then(|p| p.active().and_then(|take| p.take(take)))
        .map_or(0, |take| take.frames().len())
}

/// Stages the film: its scenes from the script, shots and takes captured
/// with each of the simulated camera's scenes, and the shot the
/// screenshots show given notes, an X-sheet, music, lights, and drawings.
fn stage(session: &mut Session, work: &Path) -> Result<Film, String> {
    let e = |e: project::Error| e.to_string();
    let root = work.join("The Clockwork Moon");
    // 12 frames a second, as many brickfilms are animated.
    let rate = FrameRate::try_from(12)?;
    let mut project = Project::create(&root, "The Clockwork Moon", rate).map_err(e)?;
    let script =
        crate::script::read_bytes(Path::new("The Clockwork Moon.fountain"), SCRIPT.as_bytes())
            .map_err(|e| e.to_string())?;
    let plan = crate::script::plan(&project, &script);
    crate::script::apply(&mut project, &plan).map_err(e)?;
    project
        .set_script("The Clockwork Moon.fountain", SCRIPT.as_bytes())
        .map_err(e)?;

    let plain = 0;
    let ball = project.add_shot(plain, "Ball rolls in").map_err(e)?;
    project
        .set_shot_notes(
            ball,
            "# Ball rolls in\n\nThe ball enters **frame left** and wobbles to a stop on the clock's shadow.\n\n- Ease in over the first 8 frames\n- Hold 4 frames on the stop",
        )
        .map_err(e)?;
    let city = project.add_shot(1, "Hover car").map_err(e)?;
    let base = project.add_shot(2, "Monorail").map_err(e)?;
    project
        .set_scene_notes(plain, "Golden hour on the tabletop. Keep the shadows long.")
        .map_err(e)?;

    session.app.set_project(project);
    let app = &mut session.app;
    let project = app.project.as_mut().expect("just opened");

    // A first take of the ball, then the one chosen.
    let first = project.add_take(ball).map_err(e)?;
    project.set_active(Some(first)).map_err(e)?;
    session.capture(8)?;
    let project = session.app.project.as_mut().expect("open");
    let take = project.add_take(ball).map_err(e)?;
    project.set_active(Some(take)).map_err(e)?;
    session.capture(18)?;

    session.use_camera("simulated-neon-city");
    let project = session.app.project.as_mut().expect("open");
    let car = project.add_take(city).map_err(e)?;
    project.set_active(Some(car)).map_err(e)?;
    session.capture(12)?;

    session.use_camera("simulated-moon-base");
    let project = session.app.project.as_mut().expect("open");
    let rail = project.add_take(base).map_err(e)?;
    project.set_active(Some(rail)).map_err(e)?;
    session.capture(10)?;

    session.use_camera("simulated");
    let project = session.app.project.as_mut().expect("open");
    project.set_chosen_take(ball, Some(2)).map_err(e)?;
    project.set_chosen_take(city, Some(1)).map_err(e)?;
    project.set_scene_done(0, true).map_err(e)?;
    project.set_scene_done(1, true).map_err(e)?;
    project.set_active(Some(take)).map_err(e)?;
    dress(project, ball)?;

    // Opened again, as the user would find it.
    session.app.close_project();
    Ok(Film { root })
}

/// Gives the shot the screenshots show an X-sheet, music, lights, and
/// drawings.
fn dress(project: &mut Project, shot: ShotId) -> Result<(), String> {
    let e = |e: project::Error| e.to_string();

    let mut xsheet = project
        .shot(shot)
        .map(|s| s.xsheet().clone())
        .unwrap_or_default();
    xsheet.set_length(48);
    for (row, column, text) in [
        (0, Column::Action, "Ball enters frame L"),
        (5, Column::Action, "Wobble"),
        (11, Column::Action, "Settles on shadow"),
        (17, Column::Action, "Hold"),
        (2, Column::Audio, "Music in"),
        (12, Column::Audio, "\"Right on time.\""),
        (0, Column::Camera, "Locked off"),
        (20, Column::Camera, "Slow push in"),
    ] {
        xsheet.set_cell(row, column, text);
    }
    xsheet.set_lasts(12, Column::Audio, 6);
    xsheet.set_lasts(20, Column::Camera, 14);
    for (row, tag) in [
        (0, project::Tag::Key),
        (5, project::Tag::Breakdown),
        (11, project::Tag::Key),
    ] {
        xsheet.set_tag(row, Some(tag));
    }
    project.set_xsheet(shot, xsheet).map_err(e)?;

    // Music: a little tune, plucked.
    let staged = project.import_dir();
    fs::create_dir_all(&staged).map_err(|e| e.to_string())?;
    let wav = staged.join("tune.wav");
    fs::write(&wav, tune()).map_err(|e| e.to_string())?;
    project
        .add_audio_clip(shot, &wav, "Clockwork tune.wav", 1)
        .map_err(e)?;

    // The line spoken in it, "Right on time."
    let mouths = [
        (13, project::Mouth::Consonant),
        (14, project::Mouth::Ai),
        (15, project::Mouth::Consonant),
        (16, project::Mouth::O),
        (17, project::Mouth::Consonant),
        (18, project::Mouth::Ai),
        (19, project::Mouth::Mbp),
        (20, project::Mouth::Rest),
    ]
    .map(|(frame, mouth)| project::MouthMark { frame, mouth });
    let character = |id, name: &str, mouths| project::Character {
        id,
        name: name.into(),
        mouths,
    };
    let answer = [(22, project::Mouth::O), (25, project::Mouth::Rest)]
        .map(|(frame, mouth)| project::MouthMark { frame, mouth });
    let characters = vec![
        character(1, "Ball", mouths.to_vec()),
        character(2, "Clock", answer.to_vec()),
    ];
    project.set_characters(shot, characters).map_err(e)?;

    // A key light warming toward sunset, a neon practical, and a flicker.
    let key = light(project, "Key light", Some([2700, 6500]), false)?;
    let neon = light(project, "Neon sign", None, true)?;
    let fill = light(project, "Fill", Some([2700, 6500]), false)?;
    let mut lighting = project::ShotLighting::default();
    let white = |intensity: f32, kelvin: u32| project::Look {
        intensity,
        color: Some(project::Color::Kelvin(kelvin)),
    };
    let hue = |intensity: f32, rgb: [u8; 3]| project::Look {
        intensity,
        color: Some(project::Color::Rgb(project::Rgb(rgb))),
    };
    for (frame, look, fade) in [
        (1, white(90.0, 5600), project::Fade::Smooth),
        (16, white(70.0, 4100), project::Fade::Smooth),
        (34, white(45.0, 2900), project::Fade::Linear),
        (48, white(30.0, 2700), project::Fade::Hold),
    ] {
        lighting.set_key(key, project::Key { frame, look, fade });
    }
    for (frame, look, fade) in [
        (1, hue(80.0, [255, 40, 140]), project::Fade::Hold),
        (9, hue(20.0, [255, 40, 140]), project::Fade::Hold),
        (11, hue(85.0, [255, 40, 140]), project::Fade::Linear),
        (26, hue(70.0, [60, 120, 255]), project::Fade::Hold),
        (30, hue(10.0, [60, 120, 255]), project::Fade::Hold),
        (32, hue(75.0, [60, 120, 255]), project::Fade::Smooth),
    ] {
        lighting.set_key(neon, project::Key { frame, look, fade });
    }
    for (frame, look, fade) in [
        (1, white(30.0, 5600), project::Fade::SlowIn),
        (40, white(55.0, 3200), project::Fade::Smooth),
    ] {
        lighting.set_key(fill, project::Key { frame, look, fade });
    }
    project.set_lighting(shot, lighting).map_err(e)?;

    // The ball's path, with its spacing (AT32, AT33).
    let drawings: project::Drawings = toml::from_str(DRAWINGS).map_err(|e| e.to_string())?;
    project.set_drawings(shot, drawings).map_err(e)?;

    // Composition guides, framed for the cinema (CT4).
    let mut guides = project.guides();
    guides.aspect = Some(crate::guides::AspectGuide::Flat);
    guides.thirds = true;
    project.set_guides(guides).map_err(e)
}

/// The drawings of the shot the screenshots show: the path the ball rolls
/// along, spaced to ease in, and a mark where it stops.
const DRAWINGS: &str = r##"
[[drawing]]
id = 1
kind = "curve"
color = "#f5c518"
width = 3.0
points = [[0.16, 0.80], [0.34, 0.68], [0.58, 0.72], [0.78, 0.84]]

[drawing.ticks]
spaces = 10
spacing = [0.1, 0.6, 0.35, 1.0]
numbers = true
style = "rings"
size = 1.0

[[drawing]]
id = 2
kind = "line"
color = "#3fd0ff"
width = 2.0
points = [[0.74, 0.92], [0.84, 0.92]]
"##;

/// Adds a Home Assistant light to the project (LT4). No server is set
/// up, so it is never sent anything.
fn light(
    project: &mut Project,
    name: &str,
    kelvin: Option<[u32; 2]>,
    color: bool,
) -> Result<u32, String> {
    let entity = format!("light.{}", name.to_lowercase().replace(' ', "_"));
    project
        .add_light(project::Light {
            id: 0,
            name: name.to_owned(),
            rest: None,
            output: project::Output::HomeAssistant(project::Entity {
                entity,
                dims: true,
                color,
                kelvin,
            }),
        })
        .map_err(|e| e.to_string())
}

/// A little tune in a music box's plucked notes, as a 16 bit mono WAV
/// file, so the waveforms have something to show.
fn tune() -> Vec<u8> {
    const RATE: u32 = 44_100;
    // Note, in semitones from A4, and length in beats.
    const NOTES: [(i32, f32); 16] = [
        (3, 1.0),
        (7, 1.0),
        (10, 1.0),
        (15, 2.0),
        (14, 1.0),
        (10, 1.0),
        (12, 2.0),
        (8, 1.0),
        (12, 1.0),
        (15, 1.0),
        (19, 2.0),
        (17, 1.0),
        (15, 1.0),
        (14, 1.0),
        (15, 3.0),
        (-100, 1.0),
    ];
    let beat = 0.22;
    let mut samples = Vec::new();
    for (note, beats) in NOTES {
        let length = (beats * beat * RATE as f32) as usize;
        let pitch = 440.0 * 2f32.powf(note as f32 / 12.0);
        for i in 0..length {
            let t = i as f32 / RATE as f32;
            let sample = if note < -50 {
                0.0
            } else {
                let decay = (-t * 5.0).exp();
                let tone = (TAU * pitch * t).sin() + 0.4 * (TAU * 2.0 * pitch * t).sin();
                0.45 * decay * tone
            };
            samples.push((sample.clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16);
        }
    }
    let data = samples.len() as u32 * 2;
    let mut wav = Vec::with_capacity(44 + data as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&RATE.to_le_bytes());
    wav.extend_from_slice(&(RATE * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data.to_le_bytes());
    for sample in samples {
        wav.extend_from_slice(&sample.to_le_bytes());
    }
    wav
}

/// How many peaks of the tune the website keeps a second, a whole number
/// of the tune's samples to each.
const PEAKS_A_SECOND: usize = 100;

/// Copies the frames the camera captured and the tune beside the
/// screenshots, into `website/assets/film`, for the home page's drawing of
/// the program (B21), which plays them as the program does. The tune's
/// peaks are written as `tune.json`, so its waveforms are drawn without
/// reading the WAV file.
fn keep_film(film: &Film, out: &Path) -> Result<(), String> {
    let dest = out.with_file_name("film");
    if dest.exists() {
        fs::remove_dir_all(&dest).map_err(|e| format!("cannot empty {}: {e}", dest.display()))?;
    }
    let plain = film
        .root
        .join("0001_EXT__CHECKERBOARD_PLAIN___SUNSET/0001_BALL_ROLLS_IN");
    let city = film
        .root
        .join("0002_EXT__NEON_CITY___NIGHT/0001_HOVER_CAR/0001_TAKE");
    let mut copies = Vec::new();
    for (take, folder, count) in [(plain.join("0002_TAKE"), "plain", 18), (city, "city", 12)] {
        for n in 1..=count {
            copies.push((
                take.join(format!("frames/preview/low_res/{n:06}.jpg")),
                format!("{folder}/{n:02}.jpg"),
            ));
        }
    }
    for n in 1..=2 {
        copies.push((
            plain.join(format!("tests/{n:06}.jpg")),
            format!("tests/{n}.jpg"),
        ));
    }
    copies.push((
        film.root
            .join("0003_EXT__MOON_BASE___NIGHT/0001_MONORAIL/0001_TAKE/frames/full_res/000001.jpg"),
        "moon.jpg".to_owned(),
    ));
    copies.push((
        plain.join("audio/Clockwork tune.wav"),
        "tune.wav".to_owned(),
    ));
    for (from, to) in copies {
        let to = dest.join(to);
        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
        }
        fs::copy(&from, &to).map_err(|e| format!("cannot copy {}: {e}", from.display()))?;
    }

    // The loudest sample of each slice, from 0 to 1.
    let wav = tune();
    let samples: Vec<f32> = wav[44..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| f32::from(i16::from_le_bytes(*b)) / f32::from(i16::MAX))
        .collect();
    let slice = 44_100 / PEAKS_A_SECOND;
    let peaks: Vec<String> = samples
        .chunks(slice)
        .map(|c| {
            let peak = c.iter().fold(0f32, |m, s| m.max(s.abs()));
            format!("{peak:.3}")
        })
        .collect();
    let json = format!(
        "{{\"perSecond\":{PEAKS_A_SECOND},\"peaks\":[{}]}}\n",
        peaks.join(",")
    );
    let path = dest.join("tune.json");
    fs::write(&path, json).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    eprintln!("wrote {}", dest.display());
    Ok(())
}

/// The screenshot without its alpha channel, which the window never has.
fn opaque(image: image::RgbaImage) -> image::RgbImage {
    image::DynamicImage::ImageRgba8(image).into_rgb8()
}

/// Draws what the program drew with the graphics card, off screen, as
/// egui's renderer draws the window.
struct Renderer {
    state: egui_wgpu::RenderState,
    /// Textures to free once the pass that freed them is drawn.
    free: Vec<egui::TextureId>,
}

impl Renderer {
    fn new() -> Result<Self, String> {
        let setup = egui_wgpu::WgpuSetup::CreateNew(
            egui_wgpu::WgpuSetupCreateNew::without_display_handle(),
        );
        let instance = futures_executor::block_on(setup.new_instance());
        let config = egui_wgpu::WgpuConfiguration {
            wgpu_setup: setup,
            ..Default::default()
        };
        let state = futures_executor::block_on(egui_wgpu::RenderState::create(
            &config,
            &instance,
            None,
            egui_wgpu::RendererOptions::default(),
        ))
        .map_err(|e| format!("cannot start the graphics card: {e}"))?;
        Ok(Self {
            state,
            free: Vec::new(),
        })
    }

    fn max_texture_side(&self) -> usize {
        self.state.device.limits().max_texture_dimension_2d as usize
    }

    /// Takes in the textures a pass set, and frees those the pass before
    /// it freed.
    fn textures(&mut self, delta: &mut egui::TexturesDelta) {
        let mut renderer = self.state.renderer.write();
        for id in self.free.drain(..) {
            renderer.free_texture(&id);
        }
        for (id, images) in delta.set.drain() {
            for image in images {
                renderer.update_texture(&self.state.device, &self.state.queue, id, &image);
            }
        }
        self.free.extend(delta.free.drain());
    }

    /// Draws `output` as the window would show it.
    fn render(
        &self,
        ctx: &egui::Context,
        output: &egui::FullOutput,
    ) -> Result<image::RgbaImage, String> {
        let (device, queue) = (&self.state.device, &self.state.queue);
        let mut renderer = self.state.renderer.write();
        let size = (WINDOW * output.pixels_per_point).round();
        let (width, height) = (size.x as u32, size.y as u32);
        let screen = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [width, height],
            pixels_per_point: output.pixels_per_point,
        };
        let jobs = ctx.tessellate(output.shapes.clone(), output.pixels_per_point);
        let mut encoder = device.create_command_encoder(&Default::default());
        let buffers = renderer.update_buffers(device, queue, &mut encoder, &jobs, &screen);
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("screenshot"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.state.target_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        {
            let mut pass = encoder
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("screenshot"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                            store: wgpu::StoreOp::Store,
                        },
                        depth_slice: None,
                    })],
                    ..Default::default()
                })
                .forget_lifetime();
            renderer.render(&mut pass, &jobs, &screen);
        }

        // Each row of the copy is padded to the alignment the graphics
        // card needs.
        let row = width as usize * 4;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT as usize;
        let padded = row.div_ceil(align) * align;
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("screenshot"),
            size: (padded * height as usize) as u64,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded as u32),
                    rows_per_image: None,
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        let submitted = queue.submit(buffers.into_iter().chain(iter::once(encoder.finish())));
        let (sender, receiver) = std::sync::mpsc::channel();
        buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| drop(sender.send(result)));
        device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(submitted),
                timeout: Some(TIMEOUT),
            })
            .map_err(|e| format!("the graphics card did not finish: {e}"))?;
        receiver
            .recv()
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
        let mapped = buffer
            .slice(..)
            .get_mapped_range()
            .map_err(|e| e.to_string())?;
        let mut pixels = Vec::with_capacity(row * height as usize);
        for line in mapped.chunks_exact(padded) {
            pixels.extend_from_slice(&line[..row]);
        }
        let bgra = matches!(
            self.state.target_format,
            wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb
        );
        if bgra {
            for pixel in pixels.as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
            }
        }
        image::RgbaImage::from_raw(width, height, pixels)
            .ok_or_else(|| "the screenshot is the wrong size".into())
    }
}
