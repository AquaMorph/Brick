//! Recording a preview from the toolbar: one button, and the menu beside it
//! that picks which frames it records (MC6).

use std::ops::Range;

use eframe::egui::{self, Align, Layout, Rect, Stroke, Vec2};

use super::plan::recording_time;
use super::*;
use crate::controls::PICK_WIDTH;
use crate::file_menu::{check_mark, menu_style};

/// The size of the menu's rows, and of the custom range's fields in its own.
const MENU_WIDTH: f32 = 264.0;
const ROW_HEIGHT: f32 = 30.0;
/// The width of the draft's menu.
const DRAFT_WIDTH: f32 = 160.0;
const FIELD: Vec2 = Vec2::new(46.0, 22.0);

/// Which frames Record records.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Mode {
    /// Those from one key of the selected axis to the next, around the
    /// playhead.
    #[default]
    Move,
    /// Those out of date or never recorded (MC19).
    Stale,
    /// Every frame of the shot, whether or not it is up to date.
    Whole,
    /// Those from one frame to another.
    Range,
}

impl Mode {
    const ALL: [Self; 4] = [Self::Move, Self::Stale, Self::Whole, Self::Range];

    fn label(self) -> String {
        match self {
            Self::Move => t!("moco-record-mode-move"),
            Self::Stale => t!("moco-record-mode-stale"),
            Self::Whole => t!("moco-record-mode-whole"),
            Self::Range => t!("moco-record-mode-range"),
        }
    }

    fn hint(self) -> String {
        match self {
            Self::Move => t!("moco-record-mode-move-hint"),
            Self::Stale => t!("moco-record-mode-stale-hint"),
            Self::Whole => t!("moco-record-mode-whole-hint"),
            Self::Range => t!("moco-record-mode-range-hint"),
        }
    }
}

/// How many of the frames picked are taken: all, or a draft of them, which
/// is sooner done (MC29).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Pace {
    Every,
    #[default]
    Second,
    Third,
    Fourth,
}

impl Pace {
    /// Those a draft is offered at.
    const DRAFTS: [Self; 3] = [Self::Second, Self::Third, Self::Fourth];

    /// What the toggle says while it is picked.
    fn label(self) -> String {
        t!("moco-draft", nth = self.step())
    }

    /// What the toggle's menu calls it.
    fn name(self) -> String {
        t!("moco-draft-every", nth = self.step())
    }

    pub(super) fn step(self) -> usize {
        match self {
            Self::Every => 1,
            Self::Second => 2,
            Self::Third => 3,
            Self::Fourth => 4,
        }
    }

    /// The timeline positions of `range` it takes: one in so many from the
    /// first, and always the last, so a draft ends where the move does.
    pub(super) fn of(self, range: Range<usize>) -> Vec<usize> {
        let last = range.end.saturating_sub(1);
        range
            .clone()
            .filter(|&index| (index - range.start).is_multiple_of(self.step()) || index == last)
            .collect()
    }
}

/// What Record is set to record.
#[derive(Debug, Clone, Default)]
pub(super) struct Recording {
    pub(super) mode: Mode,
    /// Whether it records a draft, and of how many of the frames, which is
    /// kept while it does not.
    draft: bool,
    every: Pace,
    /// The first and last frames of the custom range, once there is one.
    range: Option<(u32, u32)>,
}

impl Recording {
    pub(super) fn pace(&self) -> Pace {
        if self.draft { self.every } else { Pace::Every }
    }

    /// The same for another shot, whose frames are its own.
    pub(super) fn fresh(&self) -> Self {
        Self {
            mode: self.mode,
            draft: self.draft,
            every: self.every,
            range: None,
        }
    }
}

/// The frames a mode records, by timeline position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Frames {
    /// From one to another, all or a draft of them.
    From(Range<usize>, Pace),
    /// How many are taken of those out of date, all or a draft of them.
    Stale(usize, Pace),
}

impl MocoTab {
    /// The custom range, within a shot of `end` frames: the one chosen, or
    /// the current move until one is.
    fn custom_range(&self, axis: &Axis, moco: &ShotMoco, end: usize) -> (u32, u32) {
        let end = u32::try_from(end).unwrap_or(u32::MAX).max(1);
        let (first, last) = self
            .recording
            .range
            .or_else(|| {
                self.shown_move(moco, axis.id)
                    .map(|[from, to]| (from.frame, to.frame))
            })
            .unwrap_or((1, end));
        let last = last.clamp(1, end);
        (first.clamp(1, last), last)
    }

    /// The frames `mode` records of a shot of `end` frames, or why there are
    /// none.
    fn frames_of(
        &self,
        mode: Mode,
        axis: &Axis,
        moco: &ShotMoco,
        end: usize,
    ) -> Result<Frames, String> {
        let pace = self.recording.pace();
        let between = |first: u32, last: u32| Frames::From(first as usize - 1..last as usize, pace);
        match mode {
            Mode::Move => self
                .shown_move(moco, axis.id)
                .map(|[from, to]| between(from.frame, to.frame))
                .ok_or_else(|| t!("moco-record-no-move", name = axis.name.as_str())),
            Mode::Stale => match self.preview.due(end, pace.step()).len() {
                0 if self.preview.count(end) < end => Err(t!("moco-draft-current")),
                0 => Err(t!("moco-record-current")),
                stale => Ok(Frames::Stale(stale, pace)),
            },
            Mode::Whole => Ok(Frames::From(0..end, pace)),
            Mode::Range => {
                let (first, last) = self.custom_range(axis, moco, end);
                Ok(between(first, last))
            }
        }
    }

    /// Record, left of the toolbar's zoom, whose layout runs from right to
    /// left, with the arrow that picks what it records and the draft's
    /// toggle, or Stop Preview
    /// while it does (MC6).
    pub(super) fn record_controls(
        &mut self,
        ui: &mut egui::Ui,
        axis: &Axis,
        axes: &[Axis],
        moco: &ShotMoco,
        movers: Movers<'_>,
        end: usize,
    ) {
        if self.previewing() {
            let stop = ToolButton::icon_text(Icon::Stop, t!("moco-preview-stop")).primary();
            if ui
                .add(stop)
                .on_hover_text(t!("moco-preview-stop-hint"))
                .clicked()
            {
                self.preview.stop();
            }
            return;
        }
        ui.scope(|ui| {
            // The right to left layout puts the arrow first.
            ui.spacing_mut().item_spacing.x = 0.0;
            let pick = ToolButton::icon(Icon::Collapse, t!("moco-record-pick"))
                .min_width(PICK_WIDTH)
                .primary();
            let pick = ui.add(pick).on_hover_text(t!("moco-record-pick"));

            let mode = self.recording.mode;
            let frames = match record_refused(axes, moco, movers) {
                Some(refused) => Err(refused),
                None => self.frames_of(mode, axis, moco, end).and_then(|frames| {
                    match self.past_limits(&frames, end) {
                        Some(refused) => Err(refused),
                        None => Ok(frames),
                    }
                }),
            };
            let time = (frames.as_ref().ok()).map(|frames| self.time_of(frames, end, movers));
            let label = match mode {
                Mode::Move => t!("moco-record-move"),
                Mode::Stale => t!("moco-record-stale"),
                Mode::Whole => t!("moco-record-whole"),
                Mode::Range => {
                    let (first, last) = self.custom_range(axis, moco, end);
                    t!("moco-record-range", first = first, last = last)
                }
            };
            let hint = match &frames {
                Ok(Frames::From(range, Pace::Every)) => {
                    t!("moco-record-hint", start = range.start + 1, end = range.end)
                }
                Ok(Frames::From(range, pace)) => t!(
                    "moco-draft-hint",
                    count = pace.of(range.clone()).len(),
                    start = range.start + 1,
                    end = range.end
                ),
                Ok(Frames::Stale(count, Pace::Every)) => {
                    t!("moco-record-stale-hint", count = *count)
                }
                Ok(Frames::Stale(count, _)) => t!("moco-draft-stale-hint", count = *count),
                Err(refused) => refused.clone(),
            };
            let record = ui
                .add_enabled(
                    frames.is_ok(),
                    ToolButton::icon_text(Icon::Film, label).primary(),
                )
                .on_hover_text(&hint)
                .on_disabled_hover_text(&hint);
            ui.add_space(8.0);
            self.draft_controls(ui);
            if let Some(time) = time {
                recording_time(ui, &time);
            }
            // The two are one button, parted by a line.
            ui.painter().vline(
                pick.rect.left(),
                pick.rect.y_range().shrink(6.0),
                Stroke::new(1.0, theme::on_brick().gamma_multiply(0.4)),
            );
            if record.clicked()
                && let Ok(frames) = frames
            {
                self.timeline.playing = None;
                self.retry_rig = true;
                match frames {
                    Frames::From(range, pace) => {
                        self.preview.record(pace.of(range), moco, axes);
                    }
                    Frames::Stale(_, pace) => {
                        self.preview.update(end, pace.step(), moco, axes);
                    }
                }
            }
            // The menu lines up with the button and its arrow as one, and
            // stays open while the custom range is typed.
            egui::Popup::menu(&pick)
                .style(menu_style)
                .anchor(record.rect.union(pick.rect))
                .align(egui::RectAlign::BOTTOM_END)
                .align_alternatives(&[egui::RectAlign::TOP_END])
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| self.record_menu(ui, axis, moco, movers, end));
        });
    }

    /// The menu picking what Record records, each with its frames, laid out
    /// as the menu bar's are with the one picked checked, and the custom
    /// range's typed in its own row. Picking one only sets what Record does,
    /// so the rig never moves from the menu.
    fn record_menu(
        &mut self,
        ui: &mut egui::Ui,
        axis: &Axis,
        moco: &ShotMoco,
        movers: Movers<'_>,
        end: usize,
    ) {
        ui.set_width(MENU_WIDTH);
        for mode in Mode::ALL {
            let picked = self.recording.mode == mode;
            let frames = self.frames_of(mode, axis, moco, end);
            let detail = match &frames {
                // In fields over the row.
                _ if mode == Mode::Range => String::new(),
                Ok(Frames::From(range, _)) if range.is_empty() => String::new(),
                Ok(Frames::From(range, _)) => format!("{}–{}", range.start + 1, range.end),
                Ok(Frames::Stale(count, _)) => t!("moco-record-stale-count", count = *count),
                Err(_) => t!("moco-record-none"),
            };
            let label = mode.label();
            let item = egui::Button::new((check_mark(picked), label.as_str()))
                .shortcut_text(detail)
                .min_size(Vec2::new(MENU_WIDTH, ROW_HEIGHT));
            let item = ui.add(item);
            item.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::RadioButton, true, picked, &label)
            });
            let row = item.rect;
            let hint = match frames {
                Err(none) => format!("{}\n{none}", mode.hint()),
                Ok(frames) => {
                    let more = self
                        .past_limits(&frames, end)
                        .unwrap_or_else(|| self.time_of(&frames, end, movers));
                    format!("{}\n{more}", mode.hint())
                }
            };
            if item.on_hover_text(hint).clicked() {
                self.recording.mode = mode;
                if mode == Mode::Range {
                    // It starts as what it shows, and stays as the playhead
                    // moves on.
                    self.recording.range = Some(self.custom_range(axis, moco, end));
                } else {
                    ui.close();
                }
            }
            if mode == Mode::Range {
                self.range_fields(ui, row, axis, moco, end);
            }
        }
    }

    /// Whether Record takes a draft (MC29): a toggle that says how many of
    /// the frames that is, with an arrow opening the menu that picks it, in
    /// a layout from right to left.
    fn draft_controls(&mut self, ui: &mut egui::Ui) {
        let on = self.recording.draft;
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let pick = ToolButton::icon(Icon::Collapse, t!("moco-draft-pick"))
                .min_width(PICK_WIDTH)
                .toggle(on);
            let pick = ui.add(pick).on_hover_text(t!("moco-draft-pick"));
            let toggle = ToolButton::icon_text(Icon::Bolt, self.recording.every.label())
                .room_for(Pace::DRAFTS.map(Pace::label))
                .toggle(on);
            let toggle = ui.add(toggle).on_hover_text(t!("moco-draft-toggle-hint"));
            if toggle.clicked() {
                self.recording.draft = !self.recording.draft;
            }
            egui::Popup::menu(&pick)
                .style(menu_style)
                .anchor(toggle.rect.union(pick.rect))
                .align(egui::RectAlign::BOTTOM_END)
                .align_alternatives(&[egui::RectAlign::TOP_END])
                .show(|ui| {
                    ui.set_width(DRAFT_WIDTH);
                    for every in Pace::DRAFTS {
                        let picked = self.recording.every == every;
                        let label = every.name();
                        let item = egui::Button::new((check_mark(picked), label.as_str()))
                            .min_size(Vec2::new(DRAFT_WIDTH, ROW_HEIGHT));
                        let item = ui.add(item);
                        item.widget_info(|| {
                            egui::WidgetInfo::selected(
                                egui::Role::RadioButton,
                                true,
                                picked,
                                &label,
                            )
                        });
                        if item.clicked() {
                            // Picking one is asking for a draft.
                            self.recording.every = every;
                            self.recording.draft = true;
                        }
                    }
                });
        });
    }

    /// The first and last frames of the custom range, at the right of its
    /// `row`. Changing one picks it.
    fn range_fields(
        &mut self,
        ui: &mut egui::Ui,
        row: Rect,
        axis: &Axis,
        moco: &ShotMoco,
        end: usize,
    ) {
        let (mut first, mut last) = self.custom_range(axis, moco, end);
        let most = u32::try_from(end).unwrap_or(u32::MAX).max(1);
        let builder = egui::UiBuilder::new()
            .id_salt("moco_record_range")
            .max_rect(row.shrink2(Vec2::new(ui.spacing().button_padding.x, 0.0)))
            .layout(Layout::right_to_left(Align::Center));
        ui.scope_builder(builder, |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.spacing_mut().button_padding = Vec2::new(4.0, 2.0);
            // Set into the menu, whose own controls have no edges.
            let visuals = ui.visuals_mut();
            visuals.text_edit_bg_color = Some(theme::background());
            let edge = Stroke::new(1.0, theme::border());
            visuals.widgets.inactive.weak_bg_fill = theme::background();
            visuals.widgets.inactive.bg_stroke = edge;
            visuals.widgets.hovered.bg_stroke = edge;
            let field = |ui: &mut egui::Ui, frame: &mut u32, least: u32, hint: String| {
                let field = egui::DragValue::new(frame).range(least..=most).speed(0.2);
                ui.add_sized(FIELD, field).on_hover_text(hint).changed()
            };
            // Right to left, the last comes first.
            let mut changed = field(ui, &mut last, first, t!("moco-record-range-last"));
            ui.label(dim("–"));
            changed |= field(ui, &mut first, 1, t!("moco-record-range-first"));
            if changed {
                // A first frame past the last takes the last along.
                self.recording.range = Some((first, last.max(first)));
                self.recording.mode = Mode::Range;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// MC29: a draft starts and ends where the move does.
    #[test]
    fn a_draft_takes_both_ends() {
        assert_eq!(Pace::Every.of(2..6), [2, 3, 4, 5]);
        assert_eq!(Pace::Second.of(2..7), [2, 4, 6]);
        assert_eq!(Pace::Second.of(2..6), [2, 4, 5]);
        assert_eq!(Pace::Third.of(0..9), [0, 3, 6, 8]);
        assert_eq!(Pace::Fourth.of(0..10), [0, 4, 8, 9]);
        assert_eq!(Pace::Fourth.of(3..4), [3]);
        assert!(Pace::Fourth.of(0..0).is_empty());
    }
}
