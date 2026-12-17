//! The transport bar under the viewer: the position readout, the playback
//! options, the transport controls, and the overlay, guides, and capture
//! buttons (AT14, AT15).

use eframe::egui::{self, Align, FontId, Layout, Pos2, Rect, Vec2};

use crate::camera::Cameras;
use crate::controls::{BUTTON_HEIGHT, Icon, PICK_WIDTH, ToolButton};
use crate::guides::Guides;
use crate::keymap::{self, Command};
use crate::theme;

use super::{AnimationTab, PANEL_MARGIN, Shown};

/// Height of the transport bar's content (AT14).
pub(crate) const TRANSPORT_HEIGHT: f32 = 36.0;

/// Width of the play button, wider than the other transport buttons.
const PLAY_WIDTH: f32 = 40.0;

/// Width of the capture button, which keeps its size while capturing.
const CAPTURE_WIDTH: f32 = 132.0;

/// Space between the groups of controls in the transport bar.
pub(crate) const BAR_GROUP_GAP: f32 = 20.0;

/// Size of the position readout's text at the left of a transport bar.
pub(crate) const READOUT_SIZE: f32 = 26.0;

/// Size of a frame count the user can drag or type (AT7, AT8).
pub(super) const COUNT_SIZE: Vec2 = Vec2::new(76.0, 22.0);

/// The most recent frames playback can be limited to (AT7).
const MAX_LIMIT_FRAMES: usize = 9999;

/// Space above and below the transport bar's controls.
pub(crate) const BAR_MARGIN: i8 = 8;

pub(crate) fn transport_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(theme::background())
        .inner_margin(egui::Margin::symmetric(PANEL_MARGIN, BAR_MARGIN))
}

/// A number of frames to drag or type, shown as "12 frames" (AT7, AT8).
pub(super) fn frame_count_value(
    value: &mut usize,
    range: std::ops::RangeInclusive<usize>,
) -> egui::DragValue<'_> {
    egui::DragValue::new(value)
        .range(range)
        .speed(0.1)
        .custom_formatter(|n, _| t!("count-frames", count = n as usize))
        .custom_parser(parse_count)
}

/// The number in a frame count typed by the user, with or without the words
/// around it, so "12 frames" reads back as 12.
fn parse_count(text: &str) -> Option<f64> {
    let digits: String = text.chars().filter(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// The timecode of the frame at timeline position `index`, as hours,
/// minutes, seconds, and frames at `fps` (AT15).
pub(crate) fn timecode(index: usize, fps: u32) -> String {
    let fps = fps.max(1) as usize;
    let seconds = index / fps;
    let two = |n: usize| format!("{n:02}");
    t!(
        "anim-timecode",
        hours = two(seconds / 3600),
        minutes = two(seconds / 60 % 60),
        seconds = two(seconds % 60),
        frames = two(index % fps)
    )
}

/// A position readout: the timecode of timeline position `index`, at the
/// left of `bar` and `size` points high, as the transport bar shows what the
/// viewer shows (AT15) and the Audio tab its playhead (AU12). Returns where
/// it ends.
///
/// It is set in the interface's font rather than a monospace one, with every
/// digit centered in a cell as wide as the widest digit so the readout does
/// not shift as the numbers change.
pub(crate) fn readout(
    painter: &egui::Painter,
    bar: Rect,
    fps: u32,
    index: usize,
    size: f32,
) -> f32 {
    let font = FontId::proportional(size);
    let glyph = |c: char| painter.layout_no_wrap(c.to_string(), font.clone(), theme::text());
    let digit_width = ('0'..='9').map(|c| glyph(c).size().x).fold(0.0, f32::max);
    let mut x = bar.left();
    for c in timecode(index, fps).chars() {
        let galley = glyph(c);
        let width = if c.is_ascii_digit() {
            digit_width
        } else {
            galley.size().x
        };
        let top = bar.center().y - galley.size().y / 2.0;
        let left = x + (width - galley.size().x) / 2.0;
        painter.galley(Pos2::new(left, top), galley, theme::text());
        x += width;
    }
    x
}

impl AnimationTab {
    /// The bar under the viewer: the position readout and the playback
    /// options beside it, the transport controls with the play button in
    /// the center of the window, and the live view overlay and capture button
    /// (AT14). Buttons queue the same commands as their shortcuts.
    /// `muted` says whether playback is heard, when the shot has audio
    /// (AU8). `drawings` is whether the shot's drawings show, when it has
    /// them to show, which its toggle in the bar changes (AT29).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn transport(
        &mut self,
        ui: &mut egui::Ui,
        fps: u32,
        len: usize,
        shown: Shown,
        cameras: &Cameras,
        expanded: bool,
        guides: &mut Guides,
        drawings: &mut Option<bool>,
        muted: Option<bool>,
    ) {
        let bar = ui.max_rect();
        let mut command = None;
        let index = match shown {
            Shown::Frame(index) | Shown::Live(index) | Shown::Black(index) => index,
        };
        let readout_end = readout(ui.painter(), bar, fps, index, READOUT_SIZE);

        let options =
            Rect::from_min_max(Pos2::new(readout_end + BAR_GROUP_GAP, bar.top()), bar.max);
        let options_end = ui
            .scope_builder(
                egui::UiBuilder::new()
                    .max_rect(options)
                    .layout(Layout::left_to_right(Align::Center)),
                |ui| self.playback_options(ui, muted, &mut command),
            )
            .response
            .rect
            .right();

        let right_start = ui
            .scope_builder(
                egui::UiBuilder::new()
                    .max_rect(bar)
                    .layout(Layout::right_to_left(Align::Center)),
                |ui| self.capture_controls(ui, cameras, expanded, guides, drawings, &mut command),
            )
            .response
            .rect
            .left();

        // The play button sits in the center of the window, kept clear of
        // the groups beside it where the window is narrow. Where it is in
        // its group and how wide the group is are measured as they are
        // drawn and used to place them from the next frame on.
        let layout_id = egui::Id::unique("animation_transport_layout");
        let measured = ui.data(|d| d.get_temp::<(f32, f32)>(layout_id));
        let (play_offset, width) = measured.unwrap_or((0.0, 0.0));
        let center = ui.ctx().content_rect().center().x;
        let left = (center - play_offset)
            .min(right_start - BAR_GROUP_GAP - width)
            .max(options_end + BAR_GROUP_GAP);
        let controls = Rect::from_min_max(Pos2::new(left, bar.top()), bar.max);
        let (group, play_center) = {
            let inner = ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(controls)
                    .layout(Layout::left_to_right(Align::Center)),
                |ui| self.transport_controls(ui, len, shown, &mut command),
            );
            (inner.response.rect, inner.inner)
        };
        let used = (play_center - group.left(), group.width());
        match measured {
            // The first time the bar is shown, it is drawn again at once in
            // its place. egui gives the second pass no input, so nothing
            // happens twice.
            None => ui.ctx().request_discard("center the play button"),
            Some((offset, width))
                if (offset - used.0).abs() > 0.5 || (width - used.1).abs() > 0.5 =>
            {
                ui.ctx().request_repaint();
            }
            Some(_) => {}
        }
        ui.data_mut(|d| d.insert_temp(layout_id, used));

        if let Some(command) = command {
            self.commands.push(command);
            ui.ctx().request_repaint();
        }
    }

    /// The drawings' toggle, the guides and the live view overlay, onion
    /// skinning or the difference view, each with its menu, the capture
    /// button, and the button collapsing or expanding the timeline, at the
    /// right of the transport bar (AT2, AT8, AT14, AT17, AT18, AT20, AT29).
    fn capture_controls(
        &mut self,
        ui: &mut egui::Ui,
        cameras: &Cameras,
        expanded: bool,
        guides: &mut Guides,
        drawings: &mut Option<bool>,
        command: &mut Option<Command>,
    ) {
        ui.spacing_mut().item_spacing.x = 4.0;
        // The right to left layout puts the timeline's button last.
        let (icon, name, hint) = if expanded {
            (
                Icon::Collapse,
                t!("anim-hide-timeline"),
                t!("anim-hide-timeline-hint"),
            )
        } else {
            (
                Icon::Expand,
                t!("anim-show-timeline"),
                t!("anim-show-timeline-hint"),
            )
        };
        let hint = keymap::hint(ui.ctx(), Command::Timeline, hint);
        if ui
            .add(ToolButton::icon(icon, name).min_width(BUTTON_HEIGHT))
            .on_hover_text(hint)
            .clicked()
        {
            *command = Some(Command::Timeline);
        }
        let label = if let Some(countdown) = &self.countdown {
            t!("capture-countdown", seconds = countdown.left())
        } else if let Some(series) = &self.series {
            t!(
                "anim-capture-series",
                taken = series.taken,
                total = series.total
            )
        } else if let Some(rig) = self.rig.filter(|rig| rig.holding) {
            t!(
                "anim-capture-waiting-rig",
                seconds = format!("{:.1}", rig.left.as_secs_f32())
            )
        } else if cameras.is_capturing() {
            t!("anim-capturing")
        } else if let Some(frame) = self.replacing_frame() {
            t!("anim-capture-replace", frame = frame)
        } else {
            t!("anim-capture")
        };
        let capture = ToolButton::icon_text(Icon::Capture, label)
            .primary()
            .min_width(CAPTURE_WIDTH);
        if ui
            .add_enabled(cameras.is_connected(), capture)
            .on_hover_text(keymap::hint(
                ui.ctx(),
                Command::Capture,
                t!("anim-capture-hint"),
            ))
            .on_disabled_hover_text(t!("anim-capture-disabled"))
            .clicked()
        {
            *command = Some(Command::Capture);
        }

        ui.add_space(BAR_GROUP_GAP);
        // The overlay's toggle, with the arrow beside it opening a menu that
        // picks the overlay and holds onion skinning's settings, so they
        // take no room in the bar. The right to left layout puts the arrow
        // first.
        ui.spacing_mut().item_spacing.x = 0.0;
        let pick = ToolButton::icon(Icon::Collapse, t!("anim-overlay-pick"))
            .min_width(PICK_WIDTH)
            .toggle(self.overlay_on);
        let pick = ui.add(pick).on_hover_text(t!("anim-overlay-pick"));
        let toggle = ToolButton::icon_text(self.overlay.icon(), self.overlay.label())
            .toggle(self.overlay_on);
        let hint = keymap::hint(ui.ctx(), Command::Overlay, self.overlay.hint());
        let toggle = ui.add(toggle).on_hover_text(hint);
        if toggle.clicked() {
            *command = Some(Command::Overlay);
        }
        // The menu lines up with the toggle and its arrow as one button,
        // its right edge on theirs, and stays open while its settings are
        // changed.
        let button = toggle.rect.union(pick.rect);
        egui::Popup::menu(&pick)
            .anchor(button)
            .align(egui::RectAlign::BOTTOM_END)
            .align_alternatives(&[egui::RectAlign::TOP_END])
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| self.overlay_menu(ui));

        ui.add_space(4.0);
        // The guides' toggle and menu, laid out the same way as the
        // overlay's.
        let hint = keymap::hint(ui.ctx(), Command::Guides, t!("anim-guides-hint"));
        self.guides.ui(ui, guides, hint);

        // The toggle showing or hiding all the shot's drawings, the same
        // switch as the drawing panel's (AT29).
        if let Some(shown) = drawings {
            ui.add_space(4.0);
            let (icon, hint) = if *shown {
                (Icon::Eye, t!("drawing-hide-all-hint"))
            } else {
                (Icon::EyeClosed, t!("drawing-show-all-hint"))
            };
            let toggle = ToolButton::icon_text(icon, t!("drawing-list")).toggle(*shown);
            if ui.add(toggle).on_hover_text(hint).clicked() {
                *shown = !*shown;
            }
        }
    }

    /// The menu of the toggle for playing only the last frames: how many it
    /// plays, which turns the toggle on, and whether playback ends on black
    /// instead of live view, which is a setting of its own (AT7).
    fn last_menu(&mut self, ui: &mut egui::Ui) {
        let grid = egui::Grid::new("animation_last_settings")
            .num_columns(2)
            .spacing(Vec2::new(8.0, 6.0))
            .show(ui, |ui| {
                ui.label(t!("anim-last-frames"));
                let count = ui
                    .add_sized(
                        COUNT_SIZE,
                        frame_count_value(&mut self.limit_frames, 1..=MAX_LIMIT_FRAMES),
                    )
                    .on_hover_text(t!("anim-last-frames-hint"));
                if count.changed() {
                    self.limit = true;
                }
                ui.end_row();
            });
        ui.separator();
        // As wide as the count above it, so the menu keeps its width.
        let black = ToolButton::text(t!("anim-last-black"))
            .min_width(grid.response.rect.width())
            .toggle(self.end_black);
        if ui
            .add(black)
            .on_hover_text(t!("anim-last-black-hint"))
            .clicked()
        {
            self.end_black = !self.end_black;
        }
    }

    /// Steps through the take, plays it, and returns to live view (AT3,
    /// AT14). Returns where the play button's center is.
    fn transport_controls(
        &mut self,
        ui: &mut egui::Ui,
        len: usize,
        shown: Shown,
        command: &mut Option<Command>,
    ) -> f32 {
        let mut play_center = ui.cursor().left();
        ui.spacing_mut().item_spacing.x = 2.0;
        let playing = self.playback.is_some();
        let steps = [
            (
                Icon::First,
                t!("shortcut-first-frame"),
                t!("anim-first-hint"),
                Command::First,
            ),
            (
                Icon::Previous,
                t!("shortcut-previous-frame"),
                t!("anim-previous-hint"),
                Command::Previous,
            ),
            (
                if playing { Icon::Stop } else { Icon::Play },
                t!("shortcut-play-stop"),
                t!("anim-play-hint"),
                Command::PlayStop,
            ),
            (
                Icon::Next,
                t!("shortcut-next-frame"),
                t!("anim-next-hint"),
                Command::Next,
            ),
            (
                Icon::Last,
                t!("shortcut-last-frame"),
                t!("anim-last-frame-hint"),
                Command::Last,
            ),
        ];
        for (icon, name, hint, step) in steps {
            let play = step == Command::PlayStop;
            let button = ToolButton::icon(icon, name).min_width(if play {
                PLAY_WIDTH
            } else {
                BUTTON_HEIGHT
            });
            // Playing with no frames still plays the live view frame (AT4).
            let hint = keymap::hint(ui.ctx(), step, hint);
            let response = ui.add_enabled(play || len > 0, button).on_hover_text(hint);
            if play {
                play_center = response.rect.center().x;
            }
            if response.clicked() {
                *command = Some(step);
            }
        }
        ui.add_space(4.0);
        let live = matches!(shown, Shown::Live(_)) && !playing;
        if ui
            .add(ToolButton::text(t!("anim-live")).toggle(live))
            .on_hover_text(keymap::hint(ui.ctx(), Command::Live, t!("anim-live-hint")))
            .clicked()
        {
            *command = Some(Command::Live);
        }
        play_center
    }

    /// How playback plays: looping, only the last frames, in high
    /// resolution, and whether the shot's audio is heard when it has any
    /// (AT5, AT7, AT14, AU8).
    fn playback_options(
        &mut self,
        ui: &mut egui::Ui,
        muted: Option<bool>,
        command: &mut Option<Command>,
    ) {
        ui.spacing_mut().item_spacing.x = 2.0;
        let looping = ToolButton::icon(Icon::Loop, t!("anim-loop")).toggle(self.looping);
        if ui
            .add(looping)
            .on_hover_text(keymap::hint(ui.ctx(), Command::Loop, t!("anim-loop-hint")))
            .clicked()
        {
            *command = Some(Command::Loop);
        }
        // The toggle for playing only the last frames, with the arrow
        // beside it opening a menu that sets how many, so the count takes no
        // room in the bar.
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let toggle = ui
                .add(ToolButton::icon_text(Icon::LastFrames, t!("anim-last")).toggle(self.limit))
                .on_hover_text(t!("anim-last-hint", count = self.limit_frames));
            if toggle.clicked() {
                self.limit = !self.limit;
            }
            let pick = ToolButton::icon(Icon::Collapse, t!("anim-last-pick"))
                .min_width(PICK_WIDTH)
                .toggle(self.limit);
            let pick = ui.add(pick).on_hover_text(t!("anim-last-pick"));
            // The menu lines up with the toggle and its arrow as one button,
            // its left edge on theirs, and stays open while the count is
            // changed.
            let button = toggle.rect.union(pick.rect);
            egui::Popup::menu(&pick)
                .anchor(button)
                .align(egui::RectAlign::BOTTOM_START)
                .align_alternatives(&[egui::RectAlign::TOP_START])
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| self.last_menu(ui));
        });
        ui.add_space(4.0);
        let high_res = ToolButton::icon(Icon::HighRes, t!("anim-high-res")).toggle(self.high_res);
        if ui
            .add(high_res)
            .on_hover_text(keymap::hint(
                ui.ctx(),
                Command::HighRes,
                t!("anim-high-res-hint"),
            ))
            .clicked()
        {
            *command = Some(Command::HighRes);
        }
        if let Some(muted) = muted {
            ui.add_space(4.0);
            let (icon, name, hint) = if muted {
                (Icon::Muted, t!("anim-unmute"), t!("anim-unmute-hint"))
            } else {
                (Icon::Speaker, t!("anim-mute"), t!("anim-mute-hint"))
            };
            // On while the audio is heard.
            let button = ToolButton::icon(icon, name).toggle(!muted);
            if ui
                .add(button)
                .on_hover_text(keymap::hint(ui.ctx(), Command::Mute, hint))
                .clicked()
            {
                *command = Some(Command::Mute);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::Modifiers;

    use super::*;

    #[test]
    fn ending_on_black_is_its_own_setting() {
        let ctx = egui::Context::default();
        let mut tab = AnimationTab::default();
        let mut time = 0.0;
        let mut frame = |events: Vec<egui::Event>, tab: &mut AnimationTab| {
            time += 0.05;
            let input = egui::RawInput {
                time: Some(time),
                events,
                ..Default::default()
            };
            let mut menu = Rect::NOTHING;
            let mut output = ctx.run_ui(input, |ui| {
                menu = ui
                    .scope(|ui| {
                        // A popup is as wide as what it holds.
                        ui.set_max_width(0.0);
                        tab.last_menu(ui);
                    })
                    .response
                    .rect;
            });
            output.textures_delta.clear();
            menu
        };
        let menu = frame(Vec::new(), &mut tab);
        assert!(!tab.end_black);
        // The toggle is the menu's last row.
        let at = Pos2::new(menu.center().x, menu.bottom() - 8.0);
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(vec![egui::Event::PointerMoved(at)], &mut tab);
        frame(vec![button(true)], &mut tab);
        frame(vec![button(false)], &mut tab);
        assert!(tab.end_black);
        // It leaves playing only the last frames as it was.
        assert!(!tab.limit);
    }

    #[test]
    fn changing_the_last_frames_count_turns_the_limit_on() {
        let ctx = egui::Context::default();
        let mut tab = AnimationTab::default();
        let before = tab.limit_frames;
        let mut time = 0.0;
        // Runs one UI frame of the menu and returns where its count is.
        let mut frame = |events: Vec<egui::Event>, tab: &mut AnimationTab| {
            time += 0.05;
            let input = egui::RawInput {
                time: Some(time),
                events,
                ..Default::default()
            };
            let mut menu = Rect::NOTHING;
            let mut output = ctx.run_ui(input, |ui| {
                menu = ui
                    .scope(|ui| {
                        // A popup is as wide as what it holds.
                        ui.set_max_width(0.0);
                        tab.last_menu(ui);
                    })
                    .response
                    .rect;
            });
            output.textures_delta.clear();
            menu
        };
        let menu = frame(Vec::new(), &mut tab);
        assert!(!tab.limit);
        // The count is the right hand column of the menu's first row.
        let at = Pos2::new(
            menu.right() - COUNT_SIZE.x / 2.0,
            menu.top() + COUNT_SIZE.y / 2.0,
        );
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(vec![egui::Event::PointerMoved(at)], &mut tab);
        frame(vec![button(at, true)], &mut tab);
        let to = at + Vec2::new(60.0, 0.0);
        frame(vec![egui::Event::PointerMoved(to)], &mut tab);
        frame(vec![button(to, false)], &mut tab);
        assert!(tab.limit_frames > before, "{}", tab.limit_frames);
        assert!(tab.limit);
    }

    #[test]
    fn timecode_counts_frames_at_the_frame_rate() {
        assert_eq!(timecode(0, 12), "00:00:00:00");
        assert_eq!(timecode(11, 12), "00:00:00:11");
        assert_eq!(timecode(12, 12), "00:00:01:00");
        assert_eq!(timecode(25, 24), "00:00:01:01");
        assert_eq!(timecode(60 * 15 + 7, 15), "00:01:00:07");
        assert_eq!(timecode(3600 * 30 + 29, 30), "01:00:00:29");
        assert_eq!(timecode(8 * 59, 8), "00:00:59:00");
    }

    #[test]
    fn frame_counts_read_back_what_they_show() {
        for count in [1, 5, 12, 120] {
            let shown = t!("count-frames", count = count);
            assert_eq!(parse_count(&shown), Some(f64::from(count)), "{shown}");
        }
        assert_eq!(parse_count(" 7 "), Some(7.0));
        assert_eq!(parse_count("frames"), None);
    }
}
