//! The Settings dialog (F21) for application settings that are not project
//! data (P11), such as where new projects are saved (F22) and their frame
//! rate (F24), whether the last project is reopened at launch (F33),
//! whether the window opens where it was last closed (F34),
//! whether the computer is kept awake (F25), the playback resolution
//! (F38), the assumptions
//! behind script length estimates (F23), the default X-sheet column titles
//! (F29), the capture page (F26-F28), the sound effects (F35), the lights
//! (F31), and the keyboard shortcuts (K3).

mod controllers;
mod lighting;
mod shortcuts;

use lighting::ServerTest;
use shortcuts::Recording;

use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};

use eframe::egui::{
    self, Align, Align2, CornerRadius, FontId, Key, Layout, Margin, Pos2, Rect, RichText, Role,
    Sense, Vec2, WidgetInfo,
};

use crate::animation::column_title;
use crate::camera::{FRAME_AVERAGING, frame_averaging_label};
use crate::controls::{SEGMENT_HEIGHT, ToolButton, paint_switch, segmented};
use crate::countdown::MAX_DELAY;
use crate::file_dialog;
use crate::frame_cache::{PLAY_SIDES, play_side_label};
use crate::keymap::Keymap;
use crate::lighting::LightingSettings;
use crate::project_settings::{CARD_MARGIN, card, divider, fps_label, primary, secondary, section};
use crate::script::Estimate;
use crate::settings::MAX_LOW_DISK_MINUTES;
use crate::settings::{MAX_PLAYBACK_VOLUME, default_project_location};
use crate::sound_effects::{Effect, MAX_VOLUME, SoundSettings};
use crate::theme;
use brick_audio as audio;
use brick_camera::ACTIVITY_LED_MODES;
use brick_project::{Column, FrameRate, Titles};

/// Width of the list of pages at the left of the dialog.
const SIDEBAR_WIDTH: f32 = 160.0;
/// Width of a page, wide enough for a command's shortcuts beside its name.
const PAGE_WIDTH: f32 = 660.0;
/// Space between the list of pages and the page.
const SIDEBAR_GAP: f32 = 20.0;
/// Height of a command's row in the shortcut list, and of each further line
/// of shortcuts that wrap.
const ROW_HEIGHT: f32 = 36.0;
/// Width of the action at the end of a row returning it to its defaults.
const RESET_WIDTH: f32 = 56.0;
/// Space above and below the text of a setting row on the General and
/// Capture pages.
const SETTING_PADDING: f32 = 12.0;
/// Space between a setting's name and what it does.
const SETTING_LINE_GAP: f32 = 3.0;
/// Least space between a setting's text and its control.
const SETTING_GAP: f32 = 32.0;
/// Size of a setting's switch, larger than the drawing panel's.
const SETTING_SWITCH: Vec2 = Vec2::new(40.0, 22.0);
/// Width of the capture delay's field.
const DELAY_WIDTH: f32 = 72.0;
/// Width of a number typed or dragged, such as the script estimates.
const NUMBER_WIDTH: f32 = 72.0;
/// Width of the frame rate new projects start at.
const FRAME_RATE_WIDTH: f32 = 120.0;
/// Width of an X-sheet column title's field.
const TITLE_WIDTH: f32 = 200.0;
/// Width of the sound effects' volume field.
const VOLUME_WIDTH: f32 = 80.0;
/// Width of each button beside a sound effect's sound.
const SOUND_BUTTON_WIDTH: f32 = 80.0;
/// Width of each number in the frames averaged control.
const AVERAGING_SEGMENT: f32 = 44.0;
/// Width of each playback resolution in its segmented control (F38).
const PLAY_SIDE_SEGMENT: f32 = 60.0;
/// Height of a page, which scrolls when it is taller, so the dialog keeps
/// its size as pages are picked.
const PAGE_HEIGHT: f32 = 520.0;
/// Room the dialog leaves above and below itself, so it fits the window.
const WINDOW_MARGIN: f32 = 200.0;

/// A page of the dialog, picked from the list at its left (F21).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    /// Where new projects are saved, their frame rate, keeping the computer
    /// awake, script estimates, X-sheet column titles, and hearing frames
    /// while scrubbing audio (F22-F25, F29, F30).
    General,
    /// The capture delay, the frames a webcam averages, its activity light,
    /// and whether a DSLR's screen shows live view (F26-F28, C20).
    Capture,
    /// The sound effects (F35).
    Sounds,
    /// The Home Assistant server (F31).
    Lighting,
    /// The keyboard shortcuts (K3).
    Shortcuts,
    Controllers,
}

impl Page {
    const ALL: [Page; 6] = [
        Page::General,
        Page::Capture,
        Page::Sounds,
        Page::Lighting,
        Page::Shortcuts,
        Page::Controllers,
    ];

    fn title(self) -> String {
        match self {
            Page::General => t!("app-settings-general"),
            Page::Capture => t!("app-settings-capture"),
            Page::Sounds => t!("app-settings-sounds"),
            Page::Lighting => t!("tab-lighting"),
            Page::Shortcuts => t!("menu-keyboard-shortcuts"),
            Page::Controllers => t!("app-settings-controllers"),
        }
    }
}

/// The settings on the Capture page (F26-F28, F32, F37).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CaptureSettings {
    /// The seconds a capture counts down before it is taken (F26).
    pub delay: u8,
    /// The frames a webcam averages for each capture by default (F27).
    pub frame_averaging: u16,
    /// One of the supported webcam activity light modes (C20).
    pub activity_led: &'static str,
    /// How a webcam's power-line filter is set (C21).
    pub anti_flicker: brick_camera::AntiFlicker,
    /// Whether live view is shown black while a capture runs (C18, F37).
    pub black_while_capturing: bool,
    /// Whether a DSLR shows live view on its own screen too (F28).
    pub camera_screen: bool,
    /// Whether a DSLR's lens stabilizer is turned off (C16, F32).
    pub turn_off_stabilizer: bool,
    /// Whether a picture taken with the lens stabilizer on is warned about
    /// (C16, F32).
    pub stabilizer_warning: bool,
    /// The minutes of frames left below which the room on the project's
    /// disk is shown (P18, F42).
    pub low_disk_minutes: u8,
}

/// What the user asked the dialog to do.
pub enum AppSettingsAction {
    /// Save the folder for new projects, or `None` for the default (F22),
    /// their frame rate (F24), whether the computer is kept awake (F25), the
    /// estimate assumptions (F23), the default X-sheet column titles (F29),
    /// whether frames are heard while scrubbing audio (F30), whether the
    /// window opens where it was last closed (F34), and the Capture page
    /// (F26-F28, F32, F37).
    Save {
        project_location: Option<PathBuf>,
        /// The folder the open project is backed up in, or `None` for no
        /// backup (F43).
        backup_folder: Option<PathBuf>,
        frame_rate: FrameRate,
        keep_awake: bool,
        scrub_audio: bool,
        reopen_last_project: bool,
        remember_window: bool,
        capture: CaptureSettings,
        estimate: Estimate,
        xsheet_titles: Titles,
        /// The Lighting page (F31), boxed as it is large.
        lighting: Box<LightingSettings>,
        /// The Sounds page (F35), boxed as it is large.
        sounds: Box<SoundSettings>,
        /// How loud the project's audio plays, in percent (F36).
        playback_volume: u8,
        /// The longest side of a frame decoded for playback (F38).
        play_side: u32,
        keymap: Box<Keymap>,
    },
    /// Play a sound effect with the sound in a file, or Brick's own with
    /// `None`, at a gain, to hear it before saving (F35).
    Preview(Effect, Option<PathBuf>, f32),
    Cancel,
}

pub struct AppSettingsDialog {
    /// The folder picked when the dialog opened.
    current: Option<PathBuf>,
    /// The folder as edited in the dialog. Empty means the default.
    location: String,
    /// The system's dialog for choosing the folder, while it is open.
    browsing: Option<file_dialog::Pending<PathBuf>>,
    /// The backup folder picked when the dialog opened.
    current_backup: Option<PathBuf>,
    /// The backup folder as edited in the dialog (F43). Empty means none.
    backup: String,
    /// The system's dialog for choosing the backup folder, while it is open.
    browsing_backup: Option<file_dialog::Pending<PathBuf>>,
    /// How the open project's backup is doing, if there is one.
    backup_status: Option<String>,
    /// The frame rate for new projects when the dialog opened.
    current_frame_rate: FrameRate,
    /// The frame rate for new projects as edited in the dialog (F24).
    frame_rate: FrameRate,
    /// Whether the computer is kept awake when the dialog opened.
    current_keep_awake: bool,
    /// Whether the computer is kept awake as edited in the dialog (F25).
    keep_awake: bool,
    /// Whether frames are heard while scrubbing when the dialog opened.
    current_scrub_audio: bool,
    /// Whether frames are heard while scrubbing as edited in the dialog
    /// (F30).
    scrub_audio: bool,
    /// Whether the last project is reopened at launch when the dialog
    /// opened.
    current_reopen_last_project: bool,
    /// Whether the last project is reopened at launch as edited in the
    /// dialog (F33).
    reopen_last_project: bool,
    /// Whether the window opens where it was last closed when the dialog
    /// opened.
    current_remember_window: bool,
    /// Whether the window opens where it was last closed as edited in the
    /// dialog (F34).
    remember_window: bool,
    /// The Capture page when the dialog opened.
    current_capture: CaptureSettings,
    /// The Capture page as edited in the dialog (F26-F28).
    capture: CaptureSettings,
    /// The estimate assumptions when the dialog opened.
    current_estimate: Estimate,
    /// The estimate assumptions as edited in the dialog.
    estimate: Estimate,
    /// The default X-sheet column titles when the dialog opened.
    current_xsheet_titles: Titles,
    /// The default X-sheet column titles as edited in the dialog (F29).
    xsheet_titles: Titles,
    /// The Lighting page when the dialog opened.
    current_lighting: LightingSettings,
    /// The Lighting page as edited in the dialog (F31).
    lighting: LightingSettings,
    /// The Home Assistant server's answer to Test (F31).
    server_test: Option<ServerTest>,
    /// The sound effects when the dialog opened.
    current_sounds: SoundSettings,
    /// The sound effects as edited in the dialog (F35).
    sounds: SoundSettings,
    /// How loud the project's audio plays when the dialog opened.
    current_playback_volume: u8,
    /// How loud the project's audio plays as edited in the dialog (F36).
    playback_volume: u8,
    /// The playback resolution when the dialog opened.
    current_play_side: u32,
    /// The playback resolution as edited in the dialog (F38).
    play_side: u32,
    /// The system's dialog for choosing a sound effect's sound, while it is
    /// open.
    choosing_sound: Option<(Effect, file_dialog::Pending<PathBuf>)>,
    /// The sound effect asked to be heard this frame.
    preview: Option<(Effect, Option<PathBuf>)>,
    /// The keyboard shortcuts when the dialog opened.
    current_keymap: Keymap,
    controller: controllers::Editor,
    /// The keyboard shortcuts as edited in the dialog (K3).
    keymap: Keymap,
    /// The page shown.
    page: Page,
    /// The command waiting for a shortcut to be pressed.
    recording: Option<Recording>,
    /// What the shortcut list is narrowed to, by command name or keys.
    search: String,
    /// Why the shortcut last pressed was not given to its command (K4).
    keymap_error: Option<String>,
    error: Option<String>,
}

impl AppSettingsDialog {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        project_location: Option<&Path>,
        frame_rate: FrameRate,
        keep_awake: bool,
        scrub_audio: bool,
        reopen_last_project: bool,
        remember_window: bool,
        capture: CaptureSettings,
        estimate: Estimate,
        xsheet_titles: Titles,
        lighting: LightingSettings,
        sounds: SoundSettings,
        playback_volume: u8,
        play_side: u32,
        keymap: Keymap,
    ) -> Self {
        Self {
            current: project_location.map(Path::to_owned),
            location: project_location.map_or_else(String::new, |p| p.display().to_string()),
            browsing: None,
            current_backup: None,
            backup: String::new(),
            browsing_backup: None,
            backup_status: None,
            current_frame_rate: frame_rate,
            frame_rate,
            current_keep_awake: keep_awake,
            keep_awake,
            current_scrub_audio: scrub_audio,
            scrub_audio,
            current_reopen_last_project: reopen_last_project,
            reopen_last_project,
            current_remember_window: remember_window,
            remember_window,
            current_capture: capture,
            capture,
            current_estimate: estimate,
            estimate,
            current_xsheet_titles: xsheet_titles.clone(),
            xsheet_titles,
            current_lighting: lighting.clone(),
            lighting,
            server_test: None,
            current_sounds: sounds.clone(),
            sounds,
            current_playback_volume: playback_volume,
            playback_volume,
            current_play_side: play_side,
            play_side,
            choosing_sound: None,
            preview: None,
            current_keymap: keymap.clone(),
            controller: controllers::Editor::default(),
            keymap,
            page: Page::General,
            recording: None,
            search: String::new(),
            keymap_error: None,
            error: None,
        }
    }

    /// The dialog with the backup folder picked before (F43).
    pub fn with_backup_folder(mut self, folder: Option<&Path>) -> Self {
        self.current_backup = folder.map(Path::to_owned);
        self.backup = folder.map_or_else(String::new, |p| p.display().to_string());
        self
    }

    /// Says how the open project's backup is doing under its folder.
    pub fn set_backup_status(&mut self, status: Option<String>) {
        self.backup_status = status;
    }

    /// Whether the dialog is waiting for a shortcut to be pressed, when every
    /// key must reach it rather than the macOS menu bar (K3, K5).
    #[cfg(any(test, target_os = "macos"))]
    pub fn recording(&self) -> bool {
        self.recording.is_some() || (self.page == Page::Controllers && self.controller.learning)
    }

    /// Shows the Keyboard Shortcuts page searching for `search`, as Help >
    /// Keyboard Shortcuts opens it (F13).
    pub fn show_shortcuts(&mut self, search: String) {
        self.page = Page::Shortcuts;
        self.search = search;
        self.recording = None;
    }

    /// Shows an error inside the dialog, for example when saving failed.
    pub fn set_error(&mut self, error: String) {
        self.error = Some(error);
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Option<AppSettingsAction> {
        if let Some(folder) = file_dialog::take(&mut self.browsing) {
            self.location = folder.display().to_string();
        }
        if let Some(folder) = file_dialog::take(&mut self.browsing_backup) {
            self.backup = folder.display().to_string();
        }
        if let Some((effect, pending)) = &mut self.choosing_sound
            && let Some(answer) = pending.poll()
        {
            if let Some(file) = answer {
                self.sounds.effect_mut(*effect).file = Some(file.clone());
                // Heard as it is picked.
                self.preview = Some((*effect, Some(file)));
            }
            self.choosing_sound = None;
        }
        self.record(ctx);
        if let Some(ServerTest::Running(answer)) = &self.server_test {
            match answer.try_recv() {
                Ok(result) => self.server_test = Some(ServerTest::Done(result)),
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(100));
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.server_test =
                        Some(ServerTest::Done(Err(t!("lighting-dialog-read-failed"))));
                }
            }
        }
        let mut action = None;
        let frame = egui::Frame::window(&ctx.global_style()).inner_margin(Margin::same(22));
        let modal = egui::Modal::new(egui::Id::unique("app_settings"))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width(SIDEBAR_WIDTH + SIDEBAR_GAP + PAGE_WIDTH);
                ui.spacing_mut().item_spacing.y = 0.0;

                ui.label(RichText::new(t!("app-settings-title")).size(17.0).strong());
                ui.add_space(14.0);
                ui.separator();

                let height =
                    (ctx.content_rect().height() - WINDOW_MARGIN).clamp(200.0, PAGE_HEIGHT);
                ui.add_space(12.0);
                ui.horizontal_top(|ui| {
                    self.sidebar(ui);
                    ui.add_space(SIDEBAR_GAP);
                    ui.vertical(|ui| {
                        ui.set_width(PAGE_WIDTH);
                        egui::ScrollArea::vertical()
                            .id_salt(("app_settings_page", self.page as u8))
                            .min_scrolled_height(height)
                            .max_height(height)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.set_width(PAGE_WIDTH - theme::SCROLL_BAR_SPACE);
                                match self.page {
                                    Page::General => self.general(ui),
                                    Page::Capture => self.capture(ui),
                                    Page::Sounds => self.sounds(ui),
                                    Page::Lighting => self.lighting(ui),
                                    Page::Shortcuts => self.shortcuts(ui),
                                    Page::Controllers => self.controllers(ui),
                                }
                            });
                    });
                });

                if let Some(error) = &self.error {
                    ui.add_space(10.0);
                    ui.label(RichText::new(error).color(theme::brick_hover()));
                }

                ui.add_space(20.0);
                if let Some(picked) = self.footer(ui) {
                    action = Some(picked);
                }
            });
        if action.is_none() && modal.should_close() {
            action = Some(AppSettingsAction::Cancel);
        }
        if action.is_none()
            && let Some((effect, file)) = self.preview.take()
        {
            action = Some(AppSettingsAction::Preview(effect, file, self.sounds.gain()));
        }
        action
    }

    /// The list of pages at the left of the dialog (F21): the page shown is
    /// marked with a brick red bar (U2).
    fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.vertical(|ui| {
            ui.set_width(SIDEBAR_WIDTH);
            ui.spacing_mut().item_spacing.y = 2.0;
            for page in Page::ALL {
                let selected = self.page == page;
                let (rect, response) =
                    ui.allocate_exact_size(Vec2::new(SIDEBAR_WIDTH, 32.0), Sense::click());
                let painter = ui.painter();
                if selected || response.hovered() {
                    painter.rect_filled(rect, CornerRadius::same(3), theme::surface());
                }
                if selected {
                    let bar = Rect::from_min_size(rect.min, Vec2::new(3.0, rect.height()));
                    painter.rect_filled(bar, CornerRadius::same(1), theme::brick());
                }
                let color = if selected {
                    theme::text()
                } else {
                    theme::text_dim()
                };
                painter.text(
                    rect.left_center() + Vec2::new(14.0, 0.0),
                    Align2::LEFT_CENTER,
                    page.title(),
                    FontId::proportional(14.0),
                    color,
                );
                response.widget_info(|| {
                    WidgetInfo::selected(Role::Button, true, selected, page.title())
                });
                if response.clicked() && !selected {
                    self.controller.learning = false;
                    self.page = page;
                    // A shortcut being recorded is left behind with its page.
                    self.recording = None;
                }
            }
        });
    }

    /// Where new projects are saved, their frame rate, remembering where the
    /// window was, keeping the computer awake, the playback resolution, the
    /// script estimates, and the X-sheet column titles (F22-F25, F29, F34,
    /// F38), each a row laid out as on the Capture page.
    fn general(&mut self, ui: &mut egui::Ui) {
        section(ui, &t!("app-settings-projects"));
        card(ui, |ui| {
            self.location_row(ui);
            divider(ui);
            self.backup_row(ui);
            divider(ui);
            self.frame_rate_row(ui);
            divider(ui);
            switch_row(
                ui,
                &t!("app-settings-reopen-last-project"),
                &t!("app-settings-reopen-last-project-detail"),
                &mut self.reopen_last_project,
            );
        });

        section(ui, &t!("menu-window"));
        card(ui, |ui| {
            switch_row(
                ui,
                &t!("app-settings-remember-window"),
                &t!("app-settings-remember-window-detail"),
                &mut self.remember_window,
            );
        });

        section(ui, &t!("app-settings-power"));
        card(ui, |ui| {
            switch_row(
                ui,
                &t!("app-settings-keep-awake"),
                &t!("app-settings-keep-awake-detail"),
                &mut self.keep_awake,
            );
        });

        section(ui, &t!("app-settings-playback"));
        card(ui, |ui| {
            let width = PLAY_SIDE_SEGMENT * PLAY_SIDES.len() as f32;
            setting_row(
                ui,
                &t!("app-settings-play-side"),
                &t!("app-settings-play-side-detail"),
                width,
                |ui| {
                    let options: Vec<(u32, String)> = PLAY_SIDES
                        .into_iter()
                        .map(|side| (side, play_side_label(side)))
                        .collect();
                    segmented(ui, width, &mut self.play_side, &options);
                },
            );
        });

        section(ui, &t!("tab-audio"));
        card(ui, |ui| {
            switch_row(
                ui,
                &t!("app-settings-scrub-audio"),
                &t!("app-settings-scrub-audio-detail"),
                &mut self.scrub_audio,
            );
        });

        let default = Estimate::default();
        if section_with_default(
            ui,
            &t!("app-settings-estimates"),
            self.estimate != default,
            &t!("app-settings-estimates-reset-tooltip"),
        ) {
            self.estimate = default;
        }
        card(ui, |ui| self.estimate_rows(ui));

        if section_with_default(
            ui,
            &t!("xsheet-title"),
            !self.xsheet_titles.is_empty(),
            &t!("app-settings-xsheet-reset-tooltip"),
        ) {
            self.xsheet_titles = Titles::default();
        }
        card(ui, |ui| self.xsheet_title_rows(ui));
    }

    /// The capture delay, whether live view is black while capturing, the
    /// frames a webcam averages for each capture by default, whether a
    /// DSLR's screen shows live view, and what is done about its lens
    /// stabilizer (F26-F28, F32, F37). Each setting is a row with
    /// its name and what it does at the left and its control at the right.
    fn capture(&mut self, ui: &mut egui::Ui) {
        section(ui, &t!("app-settings-countdown"));
        card(ui, |ui| {
            setting_row(
                ui,
                &t!("app-settings-capture-delay"),
                &t!("app-settings-capture-delay-detail"),
                DELAY_WIDTH,
                |ui| {
                    ui.add_sized(
                        Vec2::new(DELAY_WIDTH, SEGMENT_HEIGHT),
                        egui::DragValue::new(&mut self.capture.delay)
                            .range(0..=MAX_DELAY)
                            .speed(0.1)
                            .suffix(t!("app-settings-seconds-suffix")),
                    )
                    .on_hover_text(t!("app-settings-capture-delay-tooltip"));
                },
            );
        });

        section(ui, &t!("disk"));
        card(ui, |ui| {
            setting_row(
                ui,
                &t!("app-settings-low-disk"),
                &t!("app-settings-low-disk-detail"),
                DELAY_WIDTH,
                |ui| {
                    ui.add_sized(
                        Vec2::new(DELAY_WIDTH, SEGMENT_HEIGHT),
                        egui::DragValue::new(&mut self.capture.low_disk_minutes)
                            .range(0..=MAX_LOW_DISK_MINUTES)
                            .speed(0.1)
                            .suffix(t!("app-settings-minutes-suffix")),
                    )
                    .on_hover_text(t!("app-settings-low-disk-tooltip"));
                },
            );
        });

        section(ui, &t!("live-view"));
        card(ui, |ui| {
            switch_row(
                ui,
                &t!("app-settings-black-while-capturing"),
                &t!("app-settings-black-while-capturing-detail"),
                &mut self.capture.black_while_capturing,
            );
        });

        section(ui, &t!("app-settings-webcams"));
        card(ui, |ui| {
            let width = AVERAGING_SEGMENT * FRAME_AVERAGING.len() as f32;
            setting_row(
                ui,
                &t!("setting-frame-averaging"),
                &t!("app-settings-frame-averaging-detail"),
                width,
                |ui| {
                    let options: Vec<(u16, String)> = FRAME_AVERAGING
                        .into_iter()
                        .map(|frames| (frames, frame_averaging_label(frames)))
                        .collect();
                    segmented(ui, width, &mut self.capture.frame_averaging, &options);
                },
            );
            divider(ui);
            setting_row(
                ui,
                &t!("setting-activity-led"),
                &t!("app-settings-activity-led-detail"),
                width,
                |ui| {
                    let options = ACTIVITY_LED_MODES.map(|mode| (mode, activity_led_label(mode)));
                    segmented(ui, width, &mut self.capture.activity_led, &options);
                },
            );
            divider(ui);
            setting_row(
                ui,
                &t!("app-settings-anti-flicker"),
                &t!("app-settings-anti-flicker-detail"),
                width,
                |ui| {
                    use brick_camera::AntiFlicker;
                    let options = [
                        (AntiFlicker::Camera, t!("app-settings-anti-flicker-default")),
                        (AntiFlicker::Hz50, t!("app-settings-anti-flicker-50")),
                        (AntiFlicker::Hz60, t!("app-settings-anti-flicker-60")),
                    ];
                    segmented(ui, width, &mut self.capture.anti_flicker, &options);
                },
            );
        });

        section(ui, &t!("app-settings-dslrs"));
        card(ui, |ui| {
            switch_row(
                ui,
                &t!("app-settings-camera-screen"),
                &t!("app-settings-camera-screen-detail"),
                &mut self.capture.camera_screen,
            );
            divider(ui);
            switch_row(
                ui,
                &t!("app-settings-turn-off-stabilizer"),
                &t!("app-settings-turn-off-stabilizer-detail"),
                &mut self.capture.turn_off_stabilizer,
            );
            divider(ui);
            switch_row(
                ui,
                &t!("app-settings-stabilizer-warning"),
                &t!("app-settings-stabilizer-warning-detail"),
                &mut self.capture.stabilizer_warning,
            );
        });
    }

    /// How loud the project's audio plays (F36), then whether sound effects
    /// are heard at all, and for each, whether it is heard and its sound,
    /// which can be heard, picked from a file, or returned to Brick's own
    /// (F35). An effect's settings are kept, grayed out, while sound effects
    /// are off.
    fn sounds(&mut self, ui: &mut egui::Ui) {
        section(ui, &t!("app-settings-playback"));
        card(ui, |ui| {
            setting_row(
                ui,
                &t!("app-settings-playback-volume"),
                &t!("app-settings-playback-volume-detail"),
                VOLUME_WIDTH,
                |ui| {
                    ui.add(
                        egui::DragValue::new(&mut self.playback_volume)
                            .range(0..=MAX_PLAYBACK_VOLUME)
                            .suffix("%"),
                    );
                },
            );
        });

        section(ui, &t!("app-settings-sound-effects"));
        card(ui, |ui| {
            switch_row(
                ui,
                &t!("app-settings-sounds-enabled"),
                &t!("app-settings-sounds-enabled-detail"),
                &mut self.sounds.enabled,
            );
            let enabled = self.sounds.enabled;
            divider(ui);
            ui.add_enabled_ui(enabled, |ui| {
                setting_row(
                    ui,
                    &t!("volume"),
                    &t!("app-settings-sounds-volume-detail"),
                    VOLUME_WIDTH,
                    |ui| {
                        ui.add(
                            egui::DragValue::new(&mut self.sounds.volume)
                                .range(0..=MAX_VOLUME)
                                .suffix("%"),
                        );
                    },
                );
            });
            for effect in Effect::ALL {
                divider(ui);
                ui.add_enabled_ui(enabled, |ui| self.sound_row(ui, effect));
            }
        });
    }

    /// A sound effect in one row: its name, the file picked (nothing for
    /// Brick's own), actions to hear it, pick another file, and return to
    /// Brick's own, and a switch for whether it is heard (F35).
    fn sound_row(&mut self, ui: &mut egui::Ui, effect: Effect) {
        let file = self.sounds.effect(effect).file.clone();
        let detail = match &file {
            // The folder is where Browse opens.
            Some(file) => file.file_name().map_or_else(
                || file.display().to_string(),
                |name| name.to_string_lossy().into_owned(),
            ),
            // Brick's own sound, the default, says nothing.
            None => String::new(),
        };
        let gap = ui.spacing().item_spacing.x;
        let width = 3.0 * SOUND_BUTTON_WIDTH + 3.0 * gap + SETTING_GAP + SETTING_SWITCH.x;
        let choosing = self.choosing_sound.is_some();
        let title = effect.title();
        setting_row(ui, &title, &detail, width, |ui| {
            // Laid out from the right.
            let on = &mut self.sounds.effect_mut(effect).enabled;
            switch(ui, &title, on).on_hover_text(effect.detail());
            ui.add_space(SETTING_GAP - gap);
            let on = *on;
            ui.add_enabled_ui(on, |ui| {
                let size = Vec2::new(SOUND_BUTTON_WIDTH, SEGMENT_HEIGHT);
                let reset = egui::Button::new(t!("app-settings-reset")).min_size(size);
                if ui
                    .add_enabled(file.is_some(), reset)
                    .on_hover_text(t!("app-settings-sound-reset-tooltip"))
                    .clicked()
                {
                    self.sounds.effect_mut(effect).file = None;
                }
                let choose = egui::Button::new(t!("dialog-browse")).min_size(size);
                if ui
                    .add_enabled(!choosing, choose)
                    .on_hover_text(t!("app-settings-sound-choose-tooltip"))
                    .clicked()
                {
                    let mut picker = rfd::AsyncFileDialog::new()
                        .set_title(t!("app-settings-sound-choose", effect = effect.title()))
                        .add_filter(t!("audio-files"), &audio::EXTENSIONS);
                    if let Some(folder) = file.as_deref().and_then(Path::parent)
                        && folder.is_dir()
                    {
                        picker = picker.set_directory(folder);
                    }
                    self.choosing_sound = Some((effect, file_dialog::pick_file(ui.ctx(), picker)));
                }
                let play = egui::Button::new(t!("play")).min_size(size);
                if ui
                    .add(play)
                    .on_hover_text(t!("app-settings-sound-preview-tooltip"))
                    .clicked()
                {
                    self.preview = Some((effect, file.clone()));
                }
            });
        });
    }

    /// The folder for new projects, with Browse and a reset to the default,
    /// under its name and what it does. While it is empty the default is
    /// shown grayed out in its place.
    fn location_row(&mut self, ui: &mut egui::Ui) {
        let default = default_project_location()
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        folder_row(
            ui,
            FolderRow {
                title: &t!("project-location"),
                detail: &t!("app-settings-project-location-detail"),
                hint: &default,
                start: &default,
                clear: &t!("app-settings-reset"),
                clear_hint: &t!("app-settings-reset-tooltip", path = default.as_str()),
            },
            &mut self.location,
            &mut self.browsing,
        );
    }

    /// The folder the open project is backed up in, and how that is going
    /// (F43).
    fn backup_row(&mut self, ui: &mut egui::Ui) {
        folder_row(
            ui,
            FolderRow {
                title: &t!("app-settings-backup"),
                detail: &t!("app-settings-backup-detail"),
                hint: &t!("app-settings-backup-none"),
                start: "",
                clear: &t!("app-settings-backup-off"),
                clear_hint: &t!("app-settings-backup-off-hint"),
            },
            &mut self.backup,
            &mut self.browsing_backup,
        );
        // Only the folder in use has anything to say.
        if parse_backup(&self.backup, self.current_backup.as_deref())
            .is_ok_and(|folder| folder == self.current_backup)
            && let Some(status) = &self.backup_status
        {
            explanation(ui, status);
            ui.add_space(SETTING_PADDING);
        }
    }

    /// The frame rate new projects start at (F24).
    fn frame_rate_row(&mut self, ui: &mut egui::Ui) {
        setting_row(
            ui,
            &t!("frame-rate"),
            &t!("app-settings-frame-rate-detail"),
            FRAME_RATE_WIDTH,
            |ui| {
                egui::ComboBox::from_id_salt("app_settings_fps")
                    .width(FRAME_RATE_WIDTH)
                    .selected_text(fps_label(self.frame_rate))
                    .show_ui(ui, |ui| {
                        for rate in FrameRate::SUPPORTED
                            .into_iter()
                            .filter_map(|fps| FrameRate::try_from(fps).ok())
                        {
                            ui.selectable_value(&mut self.frame_rate, rate, fps_label(rate));
                        }
                    });
            },
        );
    }

    /// The assumptions behind script length estimates (F23). Their reset
    /// to the industry standard is beside the section's title.
    fn estimate_rows(&mut self, ui: &mut egui::Ui) {
        setting_row(
            ui,
            &t!("app-settings-seconds-per-page"),
            &t!("app-settings-seconds-per-page-detail"),
            NUMBER_WIDTH,
            |ui| {
                ui.add_sized(
                    Vec2::new(NUMBER_WIDTH, SEGMENT_HEIGHT),
                    egui::DragValue::new(&mut self.estimate.seconds_per_page)
                        .range(Estimate::SECONDS_PER_PAGE)
                        .speed(0.5)
                        .suffix(t!("app-settings-seconds-suffix")),
                );
            },
        );
        divider(ui);
        setting_row(
            ui,
            &t!("app-settings-lines-per-page"),
            &t!("app-settings-lines-per-page-detail"),
            NUMBER_WIDTH,
            |ui| {
                ui.add_sized(
                    Vec2::new(NUMBER_WIDTH, SEGMENT_HEIGHT),
                    egui::DragValue::new(&mut self.estimate.lines_per_page)
                        .range(Estimate::LINES_PER_PAGE)
                        .speed(0.2),
                );
            },
        );
    }

    /// The default title of each column of the X-sheet, the program's own
    /// shown grayed out while one is empty (F29), the first with what they
    /// do. Their reset to the program's own is beside the section's title.
    fn xsheet_title_rows(&mut self, ui: &mut egui::Ui) {
        for (i, column) in Column::ALL.into_iter().enumerate() {
            let builtin = column_title(column);
            let detail = if i == 0 {
                t!("app-settings-xsheet-explanation")
            } else {
                String::new()
            };
            if i > 0 {
                divider(ui);
            }
            setting_row(
                ui,
                &t!("app-settings-xsheet-column", column = builtin.as_str()),
                &detail,
                TITLE_WIDTH,
                |ui| {
                    let mut title = self.xsheet_titles.get(column).to_owned();
                    let field = egui::TextEdit::singleline(&mut title)
                        .hint_text(&builtin)
                        .align(Align2::LEFT_CENTER);
                    if ui
                        .add_sized(Vec2::new(TITLE_WIDTH, SEGMENT_HEIGHT), field)
                        .changed()
                    {
                        self.xsheet_titles.set(column, &title);
                    }
                },
            );
        }
    }

    /// Cancel and Save. Save is offered once a setting changed.
    fn footer(&mut self, ui: &mut egui::Ui) -> Option<AppSettingsAction> {
        let folders = parse_location(&self.location).and_then(|location| {
            let backup = parse_backup(&self.backup, self.current_backup.as_deref())?;
            Ok((location, backup))
        });
        let changed = self.estimate != self.current_estimate
            || self.xsheet_titles != self.current_xsheet_titles
            || self.frame_rate != self.current_frame_rate
            || self.keep_awake != self.current_keep_awake
            || self.scrub_audio != self.current_scrub_audio
            || self.reopen_last_project != self.current_reopen_last_project
            || self.remember_window != self.current_remember_window
            || self.capture != self.current_capture
            || self.lighting != self.current_lighting
            || self.sounds != self.current_sounds
            || self.playback_volume != self.current_playback_volume
            || self.play_side != self.current_play_side
            || self.keymap != self.current_keymap
            || match &folders {
                Ok((location, backup)) => {
                    *location != self.current || *backup != self.current_backup
                }
                Err(_) => true,
            };
        let mut action = None;
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let enter = ui.input(|i| i.key_pressed(Key::Enter));
            let save = ui.add_enabled(changed, primary(&t!("project-settings-save")));
            if save.clicked() || (enter && changed) {
                match &folders {
                    Ok((location, backup)) => {
                        action = Some(AppSettingsAction::Save {
                            project_location: location.clone(),
                            backup_folder: backup.clone(),
                            frame_rate: self.frame_rate,
                            keep_awake: self.keep_awake,
                            scrub_audio: self.scrub_audio,
                            reopen_last_project: self.reopen_last_project,
                            remember_window: self.remember_window,
                            capture: self.capture,
                            estimate: self.estimate,
                            xsheet_titles: self.xsheet_titles.clone(),
                            lighting: Box::new(self.lighting.clone()),
                            sounds: Box::new(self.sounds.clone()),
                            playback_volume: self.playback_volume,
                            play_side: self.play_side,
                            keymap: Box::new(self.keymap.clone()),
                        });
                    }
                    Err(e) => self.error = Some(e.clone()),
                }
            }
            if ui.add(secondary(&t!("cancel"))).clicked() {
                action = Some(AppSettingsAction::Cancel);
            }
        });
        action
    }
}

/// The name of a setting and what it does, laid out to wrap at a width:
/// the name, and under it the description, dimmer and smaller.
struct SettingText {
    title: Arc<egui::Galley>,
    detail: Arc<egui::Galley>,
}

impl SettingText {
    fn new(ui: &egui::Ui, title: &str, detail: &str, width: f32) -> Self {
        let painter = ui.painter();
        Self {
            title: painter.layout(
                title.to_owned(),
                FontId::proportional(14.0),
                theme::text(),
                width,
            ),
            detail: painter.layout(
                detail.to_owned(),
                FontId::proportional(12.0),
                theme::text_dim(),
                width,
            ),
        }
    }

    fn height(&self) -> f32 {
        if self.detail.is_empty() {
            return self.title.size().y;
        }
        self.title.size().y + SETTING_LINE_GAP + self.detail.size().y
    }

    /// Paints the text at the left of `rect`, centered in its height.
    fn paint(self, ui: &egui::Ui, rect: Rect) {
        let top = rect.center().y - self.height() / 2.0;
        let below = top + self.title.size().y + SETTING_LINE_GAP;
        let painter = ui.painter();
        painter.galley(Pos2::new(rect.left(), top), self.title, theme::text());
        painter.galley(
            Pos2::new(rect.left(), below),
            self.detail,
            theme::text_dim(),
        );
    }
}

/// What a mode of a webcam's activity light is called (C20).
fn activity_led_label(mode: &str) -> String {
    match mode {
        brick_camera::OFF => t!("app-settings-off"),
        brick_camera::ON => t!("app-settings-on"),
        "Blink" => t!("app-settings-activity-led-blink"),
        _ => t!("app-settings-activity-led-auto"),
    }
}

/// The rect of a setting row as wide as `ui` and tall enough for `text`,
/// allocated with `sense`.
fn allocate_setting(ui: &mut egui::Ui, text: &SettingText, sense: Sense) -> (Rect, egui::Response) {
    let height = text.height().max(SEGMENT_HEIGHT) + 2.0 * SETTING_PADDING;
    ui.allocate_exact_size(Vec2::new(ui.available_width(), height), sense)
}

/// A setting with its name and what it does at the left and `control`,
/// `control_width` wide, at the right, centered in the row's height.
fn setting_row(
    ui: &mut egui::Ui,
    title: &str,
    detail: &str,
    control_width: f32,
    control: impl FnOnce(&mut egui::Ui),
) {
    let text_width = ui.available_width() - control_width - SETTING_GAP;
    let text = SettingText::new(ui, title, detail, text_width);
    let (rect, _) = allocate_setting(ui, &text, Sense::hover());
    text.paint(ui, rect);
    let at = Rect::from_min_max(
        Pos2::new(rect.right() - control_width, rect.top()),
        rect.max,
    );
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(at)
            .layout(Layout::right_to_left(Align::Center)),
        control,
    );
}

/// A setting whose control is too wide to sit beside its text: its name
/// and what it does, and under them `control` filling the row.
fn stacked_row(ui: &mut egui::Ui, title: &str, detail: &str, control: impl FnOnce(&mut egui::Ui)) {
    let text = SettingText::new(ui, title, detail, ui.available_width());
    ui.add_space(SETTING_PADDING);
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), text.height()),
        Sense::hover(),
    );
    text.paint(ui, rect);
    ui.add_space(SETTING_PADDING - 2.0);
    ui.allocate_ui_with_layout(
        Vec2::new(ui.available_width(), SEGMENT_HEIGHT),
        Layout::left_to_right(Align::Center),
        control,
    );
    ui.add_space(SETTING_PADDING);
}

/// What a [`folder_row`] says.
struct FolderRow<'a> {
    title: &'a str,
    detail: &'a str,
    /// Shown while no folder is given.
    hint: &'a str,
    /// Where Browse starts while no folder is given.
    start: &'a str,
    /// The button that empties the field, and its tooltip.
    clear: &'a str,
    clear_hint: &'a str,
}

/// A setting that is a folder, typed or picked with the system's dialog.
fn folder_row(
    ui: &mut egui::Ui,
    row: FolderRow,
    folder: &mut String,
    browsing: &mut Option<file_dialog::Pending<PathBuf>>,
) {
    stacked_row(ui, row.title, row.detail, |ui| {
        let browse_width = 90.0;
        let clear_width = 70.0;
        let gaps = 2.0 * ui.spacing().item_spacing.x;
        ui.add_sized(
            Vec2::new(
                ui.available_width() - browse_width - clear_width - gaps,
                SEGMENT_HEIGHT,
            ),
            egui::TextEdit::singleline(folder)
                .hint_text(row.hint)
                .align(Align2::LEFT_CENTER),
        );
        let browse = egui::Button::new(t!("dialog-browse"))
            .min_size(Vec2::new(browse_width, SEGMENT_HEIGHT));
        if ui.add(browse).clicked() && browsing.is_none() {
            let mut picker = rfd::AsyncFileDialog::new().set_title(t!("dialog-choose-location"));
            let start = match folder.trim() {
                "" => row.start,
                folder => folder,
            };
            if Path::new(start).is_dir() {
                picker = picker.set_directory(start);
            }
            *browsing = Some(file_dialog::pick_folder(ui.ctx(), picker));
        }
        let clear = egui::Button::new(row.clear).min_size(Vec2::new(clear_width, SEGMENT_HEIGHT));
        if ui
            .add_enabled(!folder.trim().is_empty(), clear)
            .on_hover_text(row.clear_hint)
            .clicked()
        {
            folder.clear();
        }
    });
}

/// A section heading above a card, with an action at its right that
/// returns the section's settings to their defaults, offered while
/// `changed`. Returns whether it was clicked.
fn section_with_default(ui: &mut egui::Ui, title: &str, changed: bool, tooltip: &str) -> bool {
    ui.add_space(10.0);
    let mut clicked = false;
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(title.to_uppercase())
                .size(11.0)
                .color(theme::text_dim())
                .strong(),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            clicked = ui
                .add_enabled(changed, ToolButton::text(t!("app-settings-reset")))
                .on_hover_text(tooltip)
                .clicked();
        });
    });
    clicked
}

/// A setting that is on or off, with a switch at the right. A click
/// anywhere on the row flips it, and the row lights while hovered. The
/// switch slides only when it is flipped, not when the page changes.
fn switch_row(ui: &mut egui::Ui, title: &str, detail: &str, on: &mut bool) {
    named_switch_row(ui, title, title, detail, on);
}

fn named_switch_row(ui: &mut egui::Ui, title: &str, name: &str, detail: &str, on: &mut bool) {
    let text_width = ui.available_width() - SETTING_SWITCH.x - SETTING_GAP;
    let text = SettingText::new(ui, title, detail, text_width);
    let (rect, _) = allocate_setting(ui, &text, Sense::hover());
    // Named after its setting rather than its place, so a switch that takes
    // another page's switch's place does not slide from that one's state.
    let response = ui.interact(
        rect,
        egui::Id::unique(("setting-switch", name)),
        Sense::click(),
    );
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, enabled, *on, name));
    if response.clicked() {
        *on = !*on;
    }
    let lit = response.hovered();
    if lit {
        let margin = f32::from(CARD_MARGIN);
        ui.painter()
            .rect_filled(rect.expand2(Vec2::new(margin, 0.0)), 0.0, theme::surface());
    }
    text.paint(ui, rect);
    let track = Rect::from_center_size(
        Pos2::new(rect.right() - SETTING_SWITCH.x / 2.0, rect.center().y),
        SETTING_SWITCH,
    );
    paint_switch(ui, track, response.id, *on, lit);
    response.on_hover_cursor(egui::CursorIcon::PointingHand);
}

/// A switch alone, named `title`, for a row with other controls too.
fn switch(ui: &mut egui::Ui, title: &str, on: &mut bool) -> egui::Response {
    let (rect, _) = ui.allocate_exact_size(SETTING_SWITCH, Sense::hover());
    // Named after its setting, as in `switch_row`.
    let response = ui.interact(
        rect,
        egui::Id::unique(("setting-switch", title)),
        Sense::click(),
    );
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, enabled, *on, title));
    if response.clicked() {
        *on = !*on;
    }
    paint_switch(ui, rect, response.id, *on, response.hovered());
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A note under a group of settings.
fn explanation(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).size(12.0).color(theme::text_dim()));
}

/// The folder typed in the dialog: `None` when empty, for the default, and
/// otherwise a full path to an existing folder (F22).
fn parse_location(text: &str) -> Result<Option<PathBuf>, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let path = Path::new(text);
    if !path.is_absolute() {
        return Err(t!("dialog-error-relative-location"));
    }
    if !path.is_dir() {
        return Err(t!("error-not-folder", path = path.display().to_string()));
    }
    Ok(Some(path.to_owned()))
}

/// The backup folder typed in the dialog, as [`parse_location`] reads it. The
/// one already in use, `current`, stands while its drive is not plugged in,
/// so the other settings can still be saved (F43).
fn parse_backup(text: &str, current: Option<&Path>) -> Result<Option<PathBuf>, String> {
    let typed = Path::new(text.trim());
    if current == Some(typed) {
        return Ok(Some(typed.to_owned()));
    }
    parse_location(text)
}

#[cfg(test)]
mod tests;
