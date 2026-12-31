//! Capturing several frames one after another (AT45): from the Capture menu
//! (F40), or by holding the capture key and typing how many, or for how
//! many seconds (AT46).

use eframe::egui::text_selection::CCursorRange;
use eframe::egui::{self, Align, FontId, Key, Layout, Margin, RichText};

use super::*;
use crate::controls::segmented;
use crate::project_dialog::{MARGIN, NOTE_SIZE, accessible_name, caption, field_card};
use crate::project_settings::{primary, secondary};
use crate::{number_field, theme, title_card};

/// The most frames a series captures (AT46).
pub const MAX_SERIES: u32 = 999;

/// The seconds the capture key is held before it asks how many frames to
/// capture instead of capturing one (AT46).
pub(super) const LONG_PRESS: f64 = 0.5;

/// Frames being captured one after another (AT45).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Series {
    /// How many frames the series captures.
    pub(super) total: u32,
    /// How many of them have been asked of the camera.
    pub(super) taken: u32,
}

/// The dialog asking how many frames to capture (AT46).
#[derive(Debug, Default)]
pub(super) struct FramesDialog {
    text: String,
    /// Whether the capture key that opened the dialog has been let go, so
    /// the key held, or repeating, never answers it.
    armed: bool,
    /// Whether the field has been given the keyboard.
    focused: bool,
    /// Brings the program to the front for the count to be typed (CL4).
    raise: Raise,
}

/// How long the program tries to come to the front, as a minimized window
/// takes a while to be back, and how often.
const RAISE_FOR: f64 = 2.0;
const RAISE_EVERY: f32 = 0.05;

/// Brings the program to the front once.
#[derive(Debug, Default)]
enum Raise {
    #[default]
    Asked,
    /// Since when it has been tried, in egui's input time.
    Trying(f64),
    Done,
}

impl Raise {
    /// Asks the system for the keyboard until the program has it. A system
    /// that refuses is not asked for long.
    fn update(&mut self, ctx: &egui::Context) {
        let (now, focused) = ctx.input(|i| (i.time, i.focused));
        let since = match *self {
            Raise::Asked => now,
            Raise::Trying(since) => since,
            Raise::Done => return,
        };
        if focused || now - since > RAISE_FOR {
            *self = Raise::Done;
            return;
        }
        *self = Raise::Trying(since);
        // The windows of a hidden program cannot be given the keyboard.
        #[cfg(target_os = "macos")]
        if let Some(main) = objc2::MainThreadMarker::new() {
            objc2_app_kit::NSApplication::sharedApplication(main).unhide(None);
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        ctx.request_repaint_after_secs(RAISE_EVERY);
    }
}

impl FramesDialog {
    /// The frames typed, if a series can capture that many, at `fps`
    /// frames a second for a count typed in seconds.
    fn count(&self, fps: u32) -> Option<u32> {
        parse_count(&self.text, fps)
    }

    /// Whether the count is typed in seconds.
    fn in_seconds(&self) -> bool {
        self.text.ends_with('s')
    }
}

/// The frames typed into the dialog, from 1 to [`MAX_SERIES`]: a whole
/// number of frames, or seconds ending in `s`, such as `2s` or `1.5s`,
/// rounded to whole frames at `fps` frames a second (AT46).
pub(super) fn parse_count(text: &str, fps: u32) -> Option<u32> {
    let text = text.trim();
    let count = match text.strip_suffix(['s', 'S']) {
        Some(seconds) => {
            let seconds = seconds.trim().parse::<f64>().ok()?;
            let frames = (seconds * f64::from(fps)).round();
            if !frames.is_finite() || frames < 1.0 || frames > f64::from(MAX_SERIES) {
                return None;
            }
            frames as u32
        }
        None => text.parse::<u32>().ok()?,
    };
    (1..=MAX_SERIES).contains(&count).then_some(count)
}

/// Keeps what a count can be typed with: digits, then for seconds a decimal
/// point and an `s` at the end (AT46).
fn clean_count(text: &mut String) {
    let mut cleaned = String::with_capacity(text.len());
    let mut point = false;
    for c in text.chars() {
        match c {
            '0'..='9' => cleaned.push(c),
            '.' | ',' if !point => {
                point = true;
                cleaned.push('.');
            }
            's' | 'S' => {
                cleaned.push('s');
                break;
            }
            _ => {}
        }
    }
    *text = cleaned;
}

/// A press of the capture key that has not done anything yet.
pub(super) struct CapturePress {
    /// When it was pressed.
    at: f64,
    /// Whether the program had the keyboard then. Without it, a linked pad's
    /// key was pressed in the background (CL4).
    focused: bool,
}

impl CapturePress {
    pub(super) fn new(ctx: &egui::Context) -> Self {
        ctx.input(|i| Self {
            at: i.time,
            focused: i.focused,
        })
    }
}

/// Whether a key of the capture command, or of the one asking how many
/// frames to capture, is held down.
pub(super) fn capture_held(ctx: &egui::Context) -> bool {
    let keymap = keymap::current(ctx);
    if crate::controllers::capture_held(ctx, &keymap.controllers) {
        return true;
    }
    ctx.input(|input| {
        [Command::Capture, Command::CaptureCustom]
            .into_iter()
            .any(|command| keymap.held(command, input))
    })
}

impl AnimationTab {
    /// Captures `count` frames one after another, as Capture > 1 to 10
    /// Frames does (AT45, F40).
    pub fn capture_frames(&mut self, count: u32) {
        self.start_series = Some(count.clamp(1, MAX_SERIES));
    }

    /// The count the dialog asking how many frames to capture opens on
    /// (AT46).
    pub(super) const DEFAULT_SERIES: u32 = 12;

    /// Asks how many frames to capture one after another, as Capture >
    /// Custom does (AT46, F40). It opens on the count last captured.
    pub fn ask_frames(&mut self) {
        self.frames_dialog = Some(FramesDialog {
            text: self.last_series.to_string(),
            ..FramesDialog::default()
        });
    }

    /// Whether the app is free to take another frame of a series: no
    /// capture is waiting for the lights or the camera (AT45).
    pub fn set_capture_ready(&mut self, ready: bool) {
        self.capture_ready = ready;
    }

    /// Whether frames are being captured one after another, or the delay
    /// before a capture is about to run out, so nothing may light the set
    /// (CL3).
    pub fn about_to_capture(&self) -> bool {
        match &self.countdown {
            Some(countdown) => countdown.nearly_done(),
            None => self.series.is_some(),
        }
    }

    /// Whether the delay before a capture is running (F26).
    pub fn counting_down(&self) -> bool {
        self.countdown.is_some()
    }

    /// Whether frames are being captured one after another, or the delay
    /// before a capture is running (F26, AT45).
    pub fn capturing(&self) -> bool {
        self.series.is_some() || self.countdown.is_some()
    }

    /// Goes on with what is being captured: the frame whose delay has run
    /// out, and the next of a series (F26, AT45). It draws nothing, so
    /// captures also go on while the window is not drawn.
    pub fn capture_next(
        &mut self,
        ctx: &egui::Context,
        project: &Project,
        take: TakeId,
        cameras: &Cameras,
        errors: &mut Vec<String>,
        actions: &mut Vec<Action>,
    ) {
        self.clamp(project, take);
        self.editor.check_replace(project, take);
        if self.countdown.is_some_and(|c| c.done(ctx)) {
            self.countdown = None;
            self.take_capture(project, take, cameras, errors, actions);
        }
        self.continue_series(project, take, cameras, errors, actions);
    }

    /// Stops a series of captures, for example when one of them fails
    /// (AT45).
    pub fn stop_series(&mut self) {
        self.series = None;
        // A frame whose replacement failed can be replaced again (AT47).
        self.editor.retry_replace();
    }

    /// Settles a press of the capture key: let go before [`LONG_PRESS`], it
    /// captures, and held that long, it asks how many frames to capture
    /// (AT2, AT46).
    pub(super) fn read_capture_press(&mut self, ctx: &egui::Context) {
        let Some(pressed) = &self.capture_press else {
            return;
        };
        let focused = ctx.input(|i| i.focused);
        if pressed.focused && !focused {
            self.capture_press = None;
            return;
        }
        let held = capture_held(ctx);
        let held_for = ctx.input(|input| input.time) - pressed.at;
        if !held {
            self.capture_press = None;
            self.commands.push(Command::Capture);
        } else if held_for >= LONG_PRESS {
            self.capture_press = None;
            self.ask_frames();
        } else {
            ctx.request_repaint_after_secs((LONG_PRESS - held_for) as f32);
        }
    }

    /// Starts capturing `count` frames one after another at the capture
    /// point. A delay picked in Settings counts down before the first
    /// (AT45, F26).
    pub(super) fn begin_series(
        &mut self,
        count: u32,
        project: &Project,
        take: TakeId,
        cameras: &Cameras,
        errors: &mut Vec<String>,
        actions: &mut Vec<Action>,
    ) {
        self.countdown = None;
        self.series = Some(Series {
            total: count,
            taken: 0,
        });
        self.capture(project, take, cameras, errors, actions);
    }

    /// Takes the next frame of a series once the last one has been taken
    /// (AT45).
    pub(super) fn continue_series(
        &mut self,
        project: &Project,
        take: TakeId,
        cameras: &Cameras,
        errors: &mut Vec<String>,
        actions: &mut Vec<Action>,
    ) {
        if self.series.is_some() && self.countdown.is_none() && self.capture_ready {
            self.take_capture(project, take, cameras, errors, actions);
        }
    }

    /// Counts a frame of the series as asked of the camera, ending the
    /// series with its last frame (AT45).
    pub(super) fn series_taken(&mut self) {
        if let Some(series) = &mut self.series {
            series.taken += 1;
            if series.taken >= series.total {
                self.series = None;
            }
        }
    }

    /// Shows the dialog asking how many frames to capture, if it is open,
    /// and returns the number once it is given (AT46). It opens on the
    /// brick red card the New Project dialog has (P3), the count typed large
    /// on it and Buddy hopping at the project frame rate `fps`.
    pub(super) fn frames_dialog(&mut self, ctx: &egui::Context, fps: u32) -> Option<u32> {
        let dialog = self.frames_dialog.as_mut()?;
        dialog.raise.update(ctx);
        if !dialog.armed {
            if capture_held(ctx) {
                // The key that opened the dialog is still held, and its
                // repeats must not answer it.
                ctx.input_mut(|input| {
                    input
                        .events
                        .retain(|event| !matches!(event, egui::Event::Key { .. }));
                });
            } else {
                dialog.armed = true;
            }
        }
        // Backspace with nothing left to remove backs out, but not one held
        // to clear the count.
        let backspace = dialog.armed
            && ctx.input(|input| {
                input.events.iter().any(|event| {
                    matches!(
                        event,
                        egui::Event::Key {
                            key: Key::Backspace,
                            pressed: true,
                            repeat: false,
                            ..
                        }
                    )
                })
            });
        if backspace && dialog.text.is_empty() {
            self.frames_dialog = None;
            return None;
        }
        let modal = egui::Modal::new(egui::Id::unique("anim_capture_frames"))
            .frame(title_card::frame(ctx))
            .show(ctx, |ui| {
                ui.set_width(DIALOG_WIDTH);
                ui.spacing_mut().item_spacing.y = 0.0;
                count_card(ui, dialog, fps);
                egui::Frame::new()
                    .inner_margin(Margin::same(MARGIN))
                    .show(ui, |ui| dialog_body(ui, dialog, fps))
                    .inner
            });
        // The unit alone is no count either.
        if backspace && !dialog.text.contains(|c: char| c.is_ascii_digit()) {
            dialog.text.clear();
        }
        let answer = match modal.inner {
            None if modal.should_close() => Some(false),
            answer => answer,
        };
        match answer {
            Some(true) => {
                let count = self.frames_dialog.take().and_then(|d| d.count(fps));
                if let Some(count) = count {
                    self.last_series = count;
                }
                count
            }
            Some(false) => {
                self.frames_dialog = None;
                None
            }
            None => None,
        }
    }
}

/// How wide the dialog asking how many frames to capture is (AT46).
const DIALOG_WIDTH: f32 = 440.0;

/// The size of the count typed on the card (AT46).
const COUNT_SIZE: f32 = 44.0;

/// The most characters a count is typed with, such as `41.62s`.
const COUNT_CHARS: usize = 6;

/// The size of the word after the count.
const UNIT_SIZE: f32 = 18.0;

/// The counts offered under the card, so a common one is a click away
/// (AT46).
const PRESETS: [u32; 8] = [2, 3, 4, 5, 6, 8, 12, 24];

/// The brick red card across the top of the dialog: its title over the
/// count, typed large, with frames after it, and Buddy hopping at the
/// project frame rate (AT46).
fn count_card(ui: &mut egui::Ui, dialog: &mut FramesDialog, fps: u32) {
    let title = t!("anim-frames-title");
    let buddy = egui::Id::unique("anim_capture_frames_buddy");
    field_card(ui, &title, COUNT_SIZE, fps, buddy, |ui| {
        count_field(ui, dialog, fps)
    });
}

/// The count on the card, with frames, or what it comes to in frames, after
/// it (AT46).
fn count_field(ui: &mut egui::Ui, dialog: &mut FramesDialog, fps: u32) -> egui::Response {
    let ink = theme::on_brick();
    let font = FontId::proportional(COUNT_SIZE);
    let id = egui::Id::unique("anim_capture_frames_count");
    number_field::toggle_unit(ui.ctx(), id, &mut dialog.text, "s");
    // Opens on the last count, selected, so typing replaces it and Enter
    // takes it as it is. The field must have the keyboard as it is added
    // for egui to keep the selection.
    if !dialog.focused {
        ui.memory_mut(|m| m.request_focus(id));
        dialog.focused = true;
        let mut state = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
        state
            .cursor
            .set_char_range(Some(CCursorRange::select_all_str(&dialog.text)));
        state.store(ui.ctx(), id);
    }
    // As wide as the count, so the word after it follows it.
    let shown = if dialog.text.is_empty() {
        "0"
    } else {
        dialog.text.as_str()
    };
    let width = ui.fonts_mut(|fonts| {
        fonts
            .layout_no_wrap(shown.to_owned(), font.clone(), ink)
            .size()
            .x
    });
    let field = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            let field = ui.add(
                egui::TextEdit::singleline(&mut dialog.text)
                    .id(id)
                    .frame(egui::Frame::NONE)
                    .margin(Margin::ZERO)
                    .font(font)
                    .hint_text(RichText::new("0").size(COUNT_SIZE))
                    .char_limit(COUNT_CHARS)
                    .desired_width(width + 2.0),
            );
            // Seconds say the frames they come to.
            let count = dialog.count(fps).unwrap_or(0);
            let unit = if dialog.in_seconds() {
                t!("anim-frames-seconds-unit", count = count)
            } else {
                t!("anim-frames-unit", count = count)
            };
            ui.add(
                egui::Label::new(
                    RichText::new(unit)
                        .size(UNIT_SIZE)
                        .color(ink.gamma_multiply(0.8)),
                )
                .selectable(false),
            );
            field
        })
        .inner;
    number_field::mark(&field);
    clean_count(&mut dialog.text);
    accessible_name(ui, &field, &t!("anim-frames-hint"));
    // Typed in again whenever nothing else has the keyboard.
    if ui.memory(|m| m.focused().is_none()) {
        field.request_focus();
    }
    field
}

/// Seconds to two places, without the zeros a whole or a half second
/// leaves: 1, 0.5, 2.08.
fn format_seconds(seconds: f64) -> String {
    let text = format!("{seconds:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// Under the card: common counts to pick, how long the frames run, and the
/// buttons. Returns whether the count was taken (`true`) or the dialog
/// canceled (`false`), once one is picked (AT46).
fn dialog_body(ui: &mut egui::Ui, dialog: &mut FramesDialog, fps: u32) -> Option<bool> {
    caption(ui, &t!("anim-frames-presets"));
    let options: Vec<(u32, String)> = PRESETS.iter().map(|n| (*n, n.to_string())).collect();
    let mut picked = if dialog.in_seconds() {
        0
    } else {
        dialog.count(fps).unwrap_or(0)
    };
    if segmented(ui, ui.available_width(), &mut picked, &options) {
        dialog.text = picked.to_string();
    }
    ui.add_space(14.0);
    let note = match dialog.count(fps) {
        Some(count) => {
            let seconds = f64::from(count) / f64::from(fps.max(1));
            RichText::new(t!(
                "anim-frames-note",
                count = count,
                seconds = format_seconds(seconds),
                fps = fps
            ))
            .color(theme::text_dim())
        }
        None => {
            RichText::new(t!("anim-frames-range", max = MAX_SERIES)).color(theme::brick_hover())
        }
    };
    ui.label(note.size(NOTE_SIZE));
    // Said once seconds are typed, by the note above.
    if !dialog.in_seconds() {
        ui.add_space(4.0);
        ui.label(
            RichText::new(t!("anim-frames-seconds-tip", fps = fps, count = fps * 2))
                .size(NOTE_SIZE)
                .color(theme::text_dim()),
        );
    }

    ui.add_space(24.0);
    let mut answer = None;
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let label = match dialog.count(fps) {
            Some(count) => t!("anim-frames-capture", count = count),
            None => t!("anim-capture"),
        };
        let enter = dialog.armed && ui.input(|input| input.key_pressed(Key::Enter));
        let capture = ui.add_enabled(dialog.count(fps).is_some(), primary(&label));
        if dialog.count(fps).is_some() && (capture.clicked() || enter) {
            answer = Some(true);
        }
        if ui.add(secondary(&t!("cancel"))).clicked() {
            answer = Some(false);
        }
    });
    answer
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_from_one_to_the_most() {
        assert_eq!(parse_count("1", 24), Some(1));
        assert_eq!(parse_count("24", 24), Some(24));
        assert_eq!(parse_count("999", 24), Some(MAX_SERIES));
        assert_eq!(parse_count("0", 24), None);
        assert_eq!(parse_count("1000", 24), None);
        assert_eq!(parse_count("", 24), None);
        assert_eq!(parse_count("x", 24), None);
    }

    #[test]
    fn seconds_come_to_whole_frames_at_the_frame_rate() {
        assert_eq!(parse_count("2s", 24), Some(48));
        assert_eq!(parse_count("2s", 12), Some(24));
        assert_eq!(parse_count("1.5s", 12), Some(18));
        assert_eq!(parse_count(".5s", 24), Some(12));
        assert_eq!(parse_count("0.1s", 24), Some(2), "2.4 rounds to 2");
        assert_eq!(parse_count("0.01s", 24), None, "less than a frame");
        assert_eq!(parse_count("0s", 24), None);
        assert_eq!(parse_count("50s", 24), None, "over the most frames");
        assert_eq!(parse_count("s", 24), None);
    }

    #[test]
    fn only_a_count_can_be_typed() {
        let clean = |text: &str| {
            let mut text = text.to_owned();
            clean_count(&mut text);
            text
        };
        assert_eq!(clean("12"), "12");
        assert_eq!(clean("2S"), "2s");
        assert_eq!(clean("1,5s"), "1.5s");
        assert_eq!(clean("1.5.2"), "1.52");
        assert_eq!(clean("2sx3"), "2s");
        assert_eq!(clean("a1b2"), "12");
    }

    #[test]
    fn seconds_leave_out_needless_zeros() {
        assert_eq!(format_seconds(1.0), "1");
        assert_eq!(format_seconds(0.5), "0.5");
        assert_eq!(format_seconds(25.0 / 12.0), "2.08");
        assert_eq!(format_seconds(10.0), "10");
    }

    #[test]
    fn a_series_ends_with_its_last_frame() {
        let mut tab = AnimationTab {
            series: Some(Series { total: 2, taken: 0 }),
            ..AnimationTab::default()
        };
        tab.series_taken();
        assert_eq!(tab.series, Some(Series { total: 2, taken: 1 }));
        tab.series_taken();
        assert_eq!(tab.series, None);
    }
}
