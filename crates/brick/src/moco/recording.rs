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

/// What Record is set to record.
#[derive(Debug, Clone, Default)]
pub(super) struct Recording {
    pub(super) mode: Mode,
    /// The first and last frames of the custom range, once there is one.
    range: Option<(u32, u32)>,
}

impl Recording {
    /// The same for another shot, whose frames are its own.
    pub(super) fn fresh(&self) -> Self {
        Self {
            mode: self.mode,
            range: None,
        }
    }
}

/// The frames a mode records, by timeline position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Frames {
    From(Range<usize>),
    /// How many are out of date.
    Stale(usize),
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
        let between = |first: u32, last: u32| Frames::From(first as usize - 1..last as usize);
        match mode {
            Mode::Move => self
                .shown_move(moco, axis.id)
                .map(|[from, to]| between(from.frame, to.frame))
                .ok_or_else(|| t!("moco-record-no-move", name = axis.name.as_str())),
            Mode::Stale => match end - self.preview.count(end) {
                0 => Err(t!("moco-record-current")),
                stale => Ok(Frames::Stale(stale)),
            },
            Mode::Whole => Ok(Frames::From(0..end)),
            Mode::Range => {
                let (first, last) = self.custom_range(axis, moco, end);
                Ok(between(first, last))
            }
        }
    }

    /// Record, left of the toolbar's zoom, whose layout runs from right to
    /// left, with the arrow that picks what it records, or Stop Preview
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
                Ok(Frames::From(range)) => {
                    t!("moco-record-hint", start = range.start + 1, end = range.end)
                }
                Ok(Frames::Stale(count)) => t!("moco-record-stale-hint", count = *count),
                Err(refused) => refused.clone(),
            };
            let record = ui
                .add_enabled(
                    frames.is_ok(),
                    ToolButton::icon_text(Icon::Film, label).primary(),
                )
                .on_hover_text(&hint)
                .on_disabled_hover_text(&hint);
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
                    Frames::From(range) => self.preview.record(range, moco, axes),
                    Frames::Stale(_) => self.preview.update(end, moco, axes),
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
                Ok(Frames::From(range)) if range.is_empty() => String::new(),
                Ok(Frames::From(range)) => format!("{}–{}", range.start + 1, range.end),
                Ok(Frames::Stale(count)) => t!("moco-record-stale-count", count = *count),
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
