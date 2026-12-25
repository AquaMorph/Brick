use eframe::egui::{Key, Modifiers};

use crate::camera::CameraSettings;

use super::controls::{has_presets, image_group, is_slider, is_switch};
use super::exposure::ruler_label;
use super::slider::{
    NEUTRAL_KELVIN, TINT_GREEN, TINT_MAGENTA, slider_fill, tint_cast, white_balance_tint,
};
use super::test_shots::changed_settings;
use super::*;

#[test]
fn controls_panel_is_dragged_wider_and_saved_when_let_go() {
    let ctx = egui::Context::default();
    let mut time = 0.0;
    // Runs one UI frame and returns the panel's contents, which fill it
    // as the tab's scroll area does.
    let mut frame = |events: Vec<egui::Event>, width: &mut u16| {
        time += 0.05;
        let input = egui::RawInput {
            time: Some(time),
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 720.0))),
            events,
            ..Default::default()
        };
        let mut shown = Rect::NOTHING;
        let mut output = ctx.run_ui(input, |ui| {
            details_panel(ui, "controls", width, CONTROLS_WIDTHS, |ui| {
                shown = ui.max_rect();
                ui.allocate_space(ui.available_size());
            });
        });
        // No renderer takes the font texture.
        output.textures_delta.clear();
        shown
    };
    let mut width = *CONTROLS_WIDTHS.start();
    let panel = frame(Vec::new(), &mut width);
    let edge = Pos2::new(1280.0 - f32::from(width), panel.center().y);
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    frame(vec![egui::Event::PointerMoved(edge)], &mut width);
    frame(vec![button(edge, true)], &mut width);
    let to = edge - Vec2::new(120.0, 0.0);
    frame(vec![egui::Event::PointerMoved(to)], &mut width);
    // Not saved while the edge is held.
    assert_eq!(width, *CONTROLS_WIDTHS.start());
    frame(vec![button(to, false)], &mut width);
    frame(Vec::new(), &mut width);
    assert_eq!(width, *CONTROLS_WIDTHS.start() + 120);

    // Never past the widest, however far it is dragged.
    let edge = Pos2::new(1280.0 - f32::from(width), panel.center().y);
    let to = Pos2::new(10.0, edge.y);
    frame(vec![egui::Event::PointerMoved(edge)], &mut width);
    frame(vec![button(edge, true)], &mut width);
    frame(vec![egui::Event::PointerMoved(to)], &mut width);
    frame(vec![button(to, false)], &mut width);
    frame(Vec::new(), &mut width);
    assert_eq!(width, *CONTROLS_WIDTHS.end());

    // A saved width starts a new panel at it.
    let ctx = egui::Context::default();
    let mut width = 400;
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        details_panel(ui, "controls", &mut width, CONTROLS_WIDTHS, |ui| {
            ui.allocate_space(ui.available_size());
        });
    });
    output.textures_delta.clear();
    assert_eq!(width, 400);
}

#[test]
fn enter_captures_a_test_shot() {
    let ctx = egui::Context::default();
    let key = |key, modifiers, repeat| egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat,
        modifiers,
    };
    let enter = |repeat| key(Key::Enter, Modifiers::NONE, repeat);
    let mut tab = CinematographyTab::default();
    let read = |events: Vec<egui::Event>, tab: &mut CinematographyTab| {
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        let mut left = 0;
        let mut output = ctx.run_ui(input, |ui| {
            tab.read_keys(ui.ctx());
            left = ui.input(|i| i.events.len());
        });
        output.textures_delta.clear();
        left
    };
    // Lets a key go, or egui reads the next press of it as a repeat.
    let release = |key| {
        let input = egui::RawInput {
            events: vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed: false,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |_| {});
        output.textures_delta.clear();
    };
    // The key is taken before any widget sees it.
    assert_eq!(read(vec![enter(false)], &mut tab), 0);
    assert!(tab.capture_key);
    // Holding it down does not take a test shot each repeat.
    assert_eq!(read(vec![enter(true)], &mut tab), 0);
    assert!(!tab.capture_key);
    assert_eq!(read(Vec::new(), &mut tab), 0);
    assert!(!tab.capture_key);
    release(Key::Enter);
    // Other keys are left for the widgets.
    for (other, modifiers) in [
        (Key::Enter, Modifiers::ALT),
        (Key::Enter, Modifiers::COMMAND),
        (Key::Space, Modifiers::NONE),
    ] {
        assert_eq!(read(vec![key(other, modifiers, false)], &mut tab), 1);
        assert!(!tab.capture_key);
        release(other);
    }

    // The key follows the keymap (K3).
    let mut keymap = keymap::Keymap::default();
    keymap.remove(Command::CaptureTestShot, keymap::Shortcut::key(Key::Enter));
    keymap
        .add(Command::CaptureTestShot, keymap::Shortcut::key(Key::Space))
        .unwrap();
    keymap::install(&ctx, keymap);
    assert_eq!(read(vec![enter(false)], &mut tab), 1);
    assert!(!tab.capture_key);
    release(Key::Enter);
    let space = key(Key::Space, Modifiers::NONE, false);
    assert_eq!(read(vec![space], &mut tab), 0);
    assert!(tab.capture_key);
}

#[test]
fn neighboring_rulers_slide_together() {
    // Traded, one gets brighter by what the other loses. Neighboring
    // rulers run opposite ways, so both move the same way on screen.
    let moved = |setting, brighter: f32| -direction(setting) * brighter;
    let px = 26.0;
    assert_eq!(
        moved(Setting::ShutterSpeed, px),
        moved(Setting::Aperture, -px)
    );
    assert_eq!(moved(Setting::Aperture, px), moved(Setting::Iso, -px));
}

/// A DSLR's white balance is a list of presets, with a slider for the
/// color temperature, and a webcam's only a slider (CT1).
#[test]
fn dslr_white_balance_lists_presets() {
    let control = |choices: &[&str]| Control {
        setting: Setting::WhiteBalance,
        choices: choices.iter().map(|c| (*c).to_owned()).collect(),
        default: None,
    };
    assert!(has_presets(&control(&["Auto", "Daylight", "5600 K"])));
    assert!(!has_presets(&control(&["2800 K", "5600 K"])));
}

/// C13: autofocus aims at the middle of the magnified area, or of the
/// picture.
#[test]
fn autofocus_aims_at_the_magnified_area() {
    let mut tab = CinematographyTab {
        zoom: 1.0,
        ..Default::default()
    };
    let guides = Guides::default();
    assert_eq!(tab.focus_point(1.5, &guides), (0.5, 0.5));
    tab.zoom = 5.0;
    tab.focus = Pos2::new(0.3, 0.7);
    assert_eq!(tab.focus_point(1.5, &guides), (0.3, 0.7));
    // A test shot shown full size is magnified, not live view.
    tab.view = View::Test(1);
    assert_eq!(tab.focus_point(1.5, &guides), (0.5, 0.5));
}

/// Color temperature rails show what the white balance does to the
/// picture, as the simulated camera does it: blue below neutral, white
/// at it, and amber above (CT1).
#[test]
fn white_balance_tints_as_the_picture_turns() {
    let low = white_balance_tint(2800.0);
    assert!(low.b() == 255 && low.r() < 200, "{low:?}");
    let neutral = white_balance_tint(NEUTRAL_KELVIN);
    assert!(neutral.r() > 240 && neutral.g() > 240 && neutral.b() > 230);
    let high = white_balance_tint(10000.0);
    assert!(high.r() == 255 && high.b() < high.r(), "{high:?}");
}

#[test]
fn slider_fill_tracks_deviation_in_either_direction() {
    assert_eq!(slider_fill(Some(5), 5), 5..5);
    assert_eq!(slider_fill(Some(5), 2), 2..5);
    assert_eq!(slider_fill(Some(5), 9), 5..9);
    assert_eq!(slider_fill(None, 3), 0..3);
}

#[test]
fn webcam_groups_leave_dslr_settings_together() {
    assert_eq!(image_group(Setting::Resolution, false), ImageGroup::Image);
    assert_eq!(image_group(Setting::WhiteBalance, false), ImageGroup::Image);
    assert_eq!(image_group(Setting::Resolution, true), ImageGroup::Capture);
    assert_eq!(
        image_group(Setting::FrameAveraging, true),
        ImageGroup::Capture
    );
    assert_eq!(image_group(Setting::Gain, true), ImageGroup::Image);
    assert_eq!(image_group(Setting::Focus, true), ImageGroup::Lens);
    assert_eq!(image_group(Setting::Zoom, true), ImageGroup::Lens);
    assert_eq!(image_group(Setting::FieldOfView, true), ImageGroup::Lens);
    assert_eq!(image_group(Setting::ShowMode, true), ImageGroup::Lens);
    assert_eq!(image_group(Setting::Hdr, true), ImageGroup::Image);
    assert_eq!(image_group(Setting::Tint, true), ImageGroup::Image);
    assert_eq!(image_group(Setting::Vibrance, true), ImageGroup::Image);
}

#[test]
fn ordered_image_settings_are_sliders() {
    assert!(is_slider(Setting::Gain));
    assert!(is_slider(Setting::WhiteBalance));
    assert!(is_slider(Setting::Focus));
    assert!(is_slider(Setting::Zoom));
    assert!(is_slider(Setting::Sharpness));
    assert!(is_slider(Setting::Tint));
    assert!(is_slider(Setting::Vibrance));
    assert!(!is_slider(Setting::Resolution));
    assert!(!is_slider(Setting::FieldOfView));
    assert!(!is_slider(Setting::Hdr));
}

#[test]
fn off_and_on_settings_are_switches() {
    let control = |choices: &[&str]| Control {
        setting: Setting::Hdr,
        choices: choices.iter().map(|c| (*c).to_owned()).collect(),
        default: None,
    };
    assert!(is_switch(&control(&[OFF, ON])));
    assert!(!is_switch(&control(&[ON, OFF])));
    assert!(!is_switch(&control(&["90°", "78°", "65°"])));
}

#[test]
fn tint_runs_from_green_to_magenta() {
    assert_eq!(tint_cast(0.0), TINT_GREEN);
    assert_eq!(tint_cast(0.5), Color32::WHITE);
    assert_eq!(tint_cast(1.0), TINT_MAGENTA);
    let greenish = tint_cast(0.25);
    assert!(greenish.g() > greenish.r() && greenish.r() > TINT_GREEN.r());
    let magentaish = tint_cast(0.75);
    assert!(magentaish.r() > magentaish.g() && magentaish.g() > TINT_MAGENTA.g());
}

#[test]
fn ruler_labels_are_short() {
    assert_eq!(ruler_label("1/125"), "125");
    assert_eq!(ruler_label("f/5.6"), "5.6");
    assert_eq!(ruler_label("1\"3"), "1\"3");
    assert_eq!(ruler_label("400"), "400");
}

#[test]
fn changed_settings_ignore_unrecorded_ones() {
    let mut recorded = CameraSettings::default();
    recorded.set(Setting::Iso, Some("200".into()));
    recorded.set(Setting::Aperture, Some("f/8".into()));
    let mut shot = CameraSettings::default();
    shot.set(Setting::Iso, Some("200".into()));
    shot.set(Setting::ShutterSpeed, Some("1/60".into()));
    assert_eq!(changed_settings(&recorded, &shot), [Setting::Aperture]);
    shot.set(Setting::Aperture, Some("f/8".into()));
    assert!(changed_settings(&recorded, &shot).is_empty());
}

#[test]
fn fit_keeps_aspect_ratio() {
    let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(300.0, 100.0));
    let frame = fit(rect, 1.5);
    assert_eq!(frame.size(), Vec2::new(150.0, 100.0));
    assert_eq!(frame.center(), rect.center());
    let frame = fit(rect, 4.0);
    assert_eq!(frame.size(), Vec2::new(300.0, 75.0));
}
