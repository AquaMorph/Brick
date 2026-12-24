//! The X-sheet's column titles: renaming them, adding and removing columns,
//! and resizing them by dragging the edge between titles (AT27, AT42).

use super::*;

/// A column title being edited (AT27).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct TitleEditing {
    pub(super) column: ColumnId,
    /// The shot's own title as typed, empty for the default.
    pub(super) text: String,
    /// The shot's own title before, put back by Escape.
    pub(super) original: String,
    /// The text field still has to take the keyboard focus.
    pub(super) focus: bool,
}

/// The edge between two columns being dragged (AT42).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Resize {
    /// The column left of the edge, by its place.
    pub(super) left: usize,
    /// Where the pointer was when the drag started.
    pub(super) origin: f32,
    /// The columns' widths as drawn when it started.
    pub(super) start: Vec<f32>,
    /// Their widths as dragged so far.
    pub(super) widths: Vec<f32>,
}

impl Resize {
    /// The widths with the edge dragged `dx` across: the column left of it
    /// as much wider as the one right of it is narrower, neither narrower
    /// than a column can be (AT42).
    pub(super) fn dragged(&self, dx: f32) -> Vec<f32> {
        let mut widths = self.start.clone();
        let (Some(&left), Some(&right)) =
            (self.start.get(self.left), self.start.get(self.left + 1))
        else {
            return widths;
        };
        let narrowest = *COLUMN_WIDTHS.start() as f32;
        let pair = left + right;
        let new_left = (left + dx).clamp(
            narrowest.min(pair / 2.0),
            (pair - narrowest).max(pair / 2.0),
        );
        widths[self.left] = new_left;
        widths[self.left + 1] = pair - new_left;
        widths
    }
}

/// The width a column has until its edge is dragged, or `None` for the
/// Action column, which takes the width the others leave (AT42).
pub(super) fn default_width(column: ColumnId) -> Option<f32> {
    match column {
        ColumnId::Builtin(Column::Action) => None,
        ColumnId::Builtin(Column::Audio) => Some(AUDIO_WIDTH),
        ColumnId::Builtin(Column::Camera) => Some(CAMERA_WIDTH),
        ColumnId::Own(_) => Some(OWN_WIDTH),
    }
}

/// How wide each of `columns` is across `total`, given the widths `stored`
/// for those whose edges were dragged. The Action column, until it is given
/// a width, takes what the others leave; where that is too little, or every
/// column has a width, they share the width in proportion (AT42).
pub(super) fn column_widths(total: f32, columns: &[ColumnId], stored: &[Option<f32>]) -> Vec<f32> {
    let total = total.max(0.0);
    let preferred: Vec<Option<f32>> = columns
        .iter()
        .enumerate()
        .map(|(i, &c)| stored.get(i).copied().flatten().or(default_width(c)))
        .collect();
    let fixed: f32 = preferred.iter().flatten().sum();
    let (flexible, scale) = if preferred.iter().any(Option::is_none) {
        let width = (total - fixed).max(ACTION_MIN.min(total));
        let scale = if fixed > 0.0 {
            ((total - width) / fixed).clamp(0.0, 1.0)
        } else {
            1.0
        };
        (width, scale)
    } else if fixed > 0.0 {
        (0.0, total / fixed)
    } else {
        (0.0, 1.0)
    };
    preferred
        .iter()
        .map(|p| p.map_or(flexible, |w| w * scale))
        .collect()
}

/// The title a column shows when the shot gives it none: the default picked
/// in Settings, or the program's own, or Untitled for a column of the
/// shot's own (AT27, AT42, F29).
pub(super) fn default_title(column: ColumnId, defaults: &Titles) -> String {
    match column {
        ColumnId::Builtin(builtin) => match defaults.get(builtin) {
            "" => column_title(builtin),
            title => title.to_owned(),
        },
        ColumnId::Own(_) => t!("xsheet-untitled"),
    }
}

/// The title a column shows: the shot's own, or its default (AT27).
pub(super) fn shown_title(column: ColumnId, sheet: &XSheet, defaults: &Titles) -> String {
    match sheet.title(column) {
        "" => default_title(column, defaults),
        title => title.to_owned(),
    }
}

impl AnimationTab {
    /// The column titles, lined up with the cells under them. Clicking a
    /// column's title edits it as the shot's own: saved as it is typed,
    /// Enter or a click elsewhere stops editing, Tab and Shift+Tab edit the
    /// title beside it, and Escape puts back what it was. An empty title
    /// shows the default (AT27). Its menu renames or removes it (AT42).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn xsheet_titles(
        &mut self,
        ui: &mut egui::Ui,
        project: &mut Project,
        shot: ShotId,
        sheet: &XSheet,
        columns: &[ColumnId],
        speakers: &[Character],
        errors: &mut Vec<String>,
    ) {
        let (strip, _) = ui.allocate_exact_size(
            Vec2::new(ui.available_width() - theme::SCROLL_BAR_SPACE, ROW_HEIGHT),
            Sense::hover(),
        );
        self.xsheet_view.title_strip = Some(strip);
        let RowRects {
            number,
            mouth,
            cells,
            ..
        } = self.xsheet_view.row_rects(strip, columns);
        let font = FontId::proportional(CELL_FONT);
        let painter = ui.painter_at(strip);
        painter.text(
            egui::pos2(number.right() - CELL_PADDING, number.center().y),
            Align2::RIGHT_CENTER,
            t!("xsheet-frame"),
            font.clone(),
            theme::text_dim(),
        );
        // The characters whose mouths the rows show, or only that they are
        // mouths while there is one (AU18).
        for (cell, speaker) in mouth_cells(mouth, speakers.len()).zip(speakers) {
            let title = if speakers.len() == 1 {
                t!("xsheet-mouth")
            } else {
                speaker.name.clone()
            };
            let mut job =
                LayoutJob::simple_singleline(title.clone(), font.clone(), theme::text_dim());
            job.wrap = TextWrapping::truncate_at_width(cell.width() - CELL_PADDING);
            let galley = painter.layout_job(job);
            let top = cell.center().y - galley.size().y / 2.0;
            painter.galley(
                egui::pos2(cell.left() + CELL_PADDING, top),
                galley,
                theme::text_dim(),
            );
            let id = ui.scope_id().with(("xsheet_mouth_title", speaker.id));
            let response = ui.interact(cell, id, Sense::hover());
            response
                .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, title.clone()));
            response.on_hover_text(t!("xsheet-mouth-hint", name = speaker.name.as_str()));
        }
        painter.hline(
            strip.x_range(),
            strip.bottom() - 0.5,
            Stroke::new(1.0, theme::border()),
        );
        let mut clicked = None;
        let mut removed = None;
        let removable = columns.len() > 1;
        for &(column, rect) in &cells {
            if self
                .xsheet_view
                .title
                .as_ref()
                .is_some_and(|e| e.column == column)
            {
                self.edit_title(ui, project, shot, rect, column, errors);
                continue;
            }
            let id = ui.scope_id().with(("xsheet_title", column));
            let hint = match column {
                ColumnId::Builtin(_) => t!("xsheet-title-hint"),
                ColumnId::Own(_) => t!("xsheet-own-title-hint"),
            };
            let response = ui
                .interact(rect, id, Sense::click())
                .on_hover_cursor(egui::CursorIcon::Text)
                .on_hover_text(hint);
            // A button that removes it, while the pointer is over it (AT42).
            let cross = Rect::from_center_size(
                egui::pos2(rect.right() - 11.0, rect.center().y),
                Vec2::splat(16.0),
            );
            let cross_shown = removable
                && self.xsheet_view.resize.is_none()
                && rect.width() > 48.0
                && response.contains_pointer();
            if cross_shown {
                let button = ui
                    .interact(cross, id.with("remove"), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(t!("xsheet-remove-column"));
                let color = if button.hovered() {
                    theme::brick_hover()
                } else {
                    theme::text_dim()
                };
                let mark = Rect::from_center_size(cross.center(), Vec2::splat(7.0));
                let stroke = Stroke::new(1.5, color);
                painter.line_segment([mark.left_top(), mark.right_bottom()], stroke);
                painter.line_segment([mark.right_top(), mark.left_bottom()], stroke);
                if button.clicked() {
                    removed = Some(column);
                }
            }
            let mut job = LayoutJob::simple_singleline(
                shown_title(column, sheet, &self.xsheet_titles),
                font.clone(),
                theme::text_dim(),
            );
            let room = if cross_shown { 18.0 } else { 0.0 };
            job.wrap = TextWrapping::truncate_at_width(rect.width() - 2.0 * CELL_PADDING - room);
            let galley = painter.layout_job(job);
            let top = rect.center().y - galley.size().y / 2.0;
            painter.galley(
                egui::pos2(rect.left() + CELL_PADDING, top),
                galley,
                theme::text_dim(),
            );
            if response.hovered() {
                painter.rect_stroke(
                    rect.shrink(0.5),
                    0.0,
                    Stroke::new(1.0, theme::text_dim()),
                    egui::StrokeKind::Inside,
                );
            }
            if response.clicked() {
                clicked = Some(column);
            }
            response.context_menu(|ui| {
                if ui.button(t!("xsheet-rename-column")).clicked() {
                    clicked = Some(column);
                }
                if ui
                    .add_enabled(removable, egui::Button::new(t!("xsheet-remove-column")))
                    .on_disabled_hover_text(t!("xsheet-remove-last-column-hint"))
                    .clicked()
                {
                    removed = Some(column);
                }
            });
        }
        self.resize_columns(ui, project, shot, &cells, errors);
        if let Some(column) = clicked {
            self.stop_editing_cell(ui.ctx());
            self.commit_xsheet(project, shot);
            self.xsheet_view.title = Some(title_editing(sheet, column));
        }
        if let Some(column) = removed {
            self.stop_editing_cell(ui.ctx());
            self.xsheet_view.removing = Some(column);
        }
        self.confirm_remove_column(ui.ctx(), project, shot, sheet, errors);
    }

    /// Asks the user to confirm removing a column, with everything written
    /// in it, before it is removed (AT42).
    pub(super) fn confirm_remove_column(
        &mut self,
        ctx: &egui::Context,
        project: &mut Project,
        shot: ShotId,
        sheet: &XSheet,
        errors: &mut Vec<String>,
    ) {
        let Some(column) = self.xsheet_view.removing else {
            return;
        };
        if !sheet.columns().contains(&column) || sheet.columns().len() <= 1 {
            self.xsheet_view.removing = None;
            return;
        }
        let name = shown_title(column, sheet, &self.xsheet_titles);
        let written = (0..sheet.written())
            .filter(|&i| !sheet.cell(i, column).is_empty())
            .count();
        let frame = egui::Frame::window(&ctx.global_style()).inner_margin(egui::Margin::same(22));
        let modal = egui::Modal::new(egui::Id::unique("xsheet_remove_column"))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width(420.0);
                ui.label(
                    RichText::new(t!("xsheet-remove-title", name = name.as_str()))
                        .size(17.0)
                        .strong(),
                );
                ui.add_space(10.0);
                ui.label(dim(t!("xsheet-remove-detail", count = written)));
                ui.add_space(18.0);
                let mut answer = None;
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if theme::destructive_button(
                        ui,
                        t!("xsheet-remove-column"),
                        Vec2::new(130.0, 30.0),
                        true,
                    )
                    .clicked()
                    {
                        answer = Some(true);
                    }
                    if ui
                        .add(crate::project_settings::secondary(&t!("cancel")))
                        .clicked()
                    {
                        answer = Some(false);
                    }
                });
                answer
            });
        match modal.inner {
            Some(true) => {
                self.xsheet_view.removing = None;
                self.stop_editing_xsheet();
                self.xsheet_view.selection = None;
                self.change_xsheet(project, shot, errors, |s| s.remove_column(column));
                self.commit_xsheet(project, shot);
            }
            Some(false) => self.xsheet_view.removing = None,
            None if modal.should_close() => self.xsheet_view.removing = None,
            None => {}
        }
    }

    /// The edges between the column titles, dragged to make the column on
    /// one side wider and the other narrower, and double clicked to return
    /// every column to its default width. The widths are saved, as one
    /// change, when the edge is let go (AT42, AT44).
    pub(super) fn resize_columns(
        &mut self,
        ui: &egui::Ui,
        project: &mut Project,
        shot: ShotId,
        cells: &[(ColumnId, Rect)],
        errors: &mut Vec<String>,
    ) {
        let ctx = ui.ctx().clone();
        let mut reset = false;
        for (left, pair) in cells.windows(2).enumerate() {
            let x = pair[0].1.right();
            let edge = Rect::from_x_y_ranges(x - 4.0..=x + 4.0, pair[0].1.y_range());
            let id = ui.scope_id().with(("xsheet_edge", left));
            let response = ui
                .interact(edge, id, Sense::click_and_drag())
                .on_hover_cursor(egui::CursorIcon::ResizeColumn)
                .on_hover_text(t!("xsheet-resize-hint"));
            let active = self
                .xsheet_view
                .resize
                .as_ref()
                .is_some_and(|r| r.left == left);
            if response.hovered() || active {
                ui.painter()
                    .vline(x, edge.y_range(), Stroke::new(2.0, theme::brick_hover()));
            }
            if response.double_clicked() {
                reset = true;
            } else if response.drag_started()
                && let Some(origin) = ctx.input(|i| i.pointer.press_origin())
            {
                let start: Vec<f32> = cells.iter().map(|(_, r)| r.width()).collect();
                self.stop_editing_cell(&ctx);
                self.xsheet_view.resize = Some(Resize {
                    left,
                    origin: origin.x,
                    widths: start.clone(),
                    start,
                });
            }
        }
        if reset {
            self.xsheet_view.resize = None;
            self.change_xsheet(project, shot, errors, XSheet::reset_widths);
            self.commit_xsheet(project, shot);
            return;
        }
        let Some(resize) = &mut self.xsheet_view.resize else {
            return;
        };
        if ctx.input(|i| i.pointer.primary_down()) {
            if let Some(pointer) = ctx.pointer_latest_pos() {
                resize.widths = resize.dragged(pointer.x - resize.origin);
            }
            ctx.set_cursor_icon(egui::CursorIcon::ResizeColumn);
            ctx.request_repaint();
            return;
        }
        let Some(resize) = self.xsheet_view.resize.take() else {
            return;
        };
        if resize.widths == resize.start {
            return;
        }
        let widths: Vec<(ColumnId, u32)> = cells
            .iter()
            .zip(&resize.widths)
            .map(|((column, _), width)| (*column, width.round() as u32))
            .collect();
        self.change_xsheet(project, shot, errors, |s| s.set_widths(widths));
        self.commit_xsheet(project, shot);
    }

    /// The text field of the column title being edited (AT27).
    pub(super) fn edit_title(
        &mut self,
        ui: &mut egui::Ui,
        project: &mut Project,
        shot: ShotId,
        rect: Rect,
        column: ColumnId,
        errors: &mut Vec<String>,
    ) {
        let hint = default_title(column, &self.xsheet_titles);
        let Some(editing) = self.xsheet_view.title.as_mut() else {
            return;
        };
        let id = ui.scope_id().with(("xsheet_title_edit", column));
        let just_focused = editing.focus;
        let (enter, escape, tab, back_tab) = if !just_focused {
            ui.input_mut(|i| {
                let back_tab = i.consume_key(Modifiers::SHIFT, Key::Tab);
                (
                    i.consume_key(Modifiers::NONE, Key::Enter),
                    i.consume_key(Modifiers::NONE, Key::Escape),
                    i.consume_key(Modifiers::NONE, Key::Tab),
                    back_tab,
                )
            })
        } else {
            (false, false, false, false)
        };
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, theme::surface());
        painter.rect_stroke(
            rect.shrink(0.5),
            0.0,
            Stroke::new(1.0, theme::brick()),
            egui::StrokeKind::Inside,
        );
        let field = egui::TextEdit::singleline(&mut editing.text)
            .id(id)
            .hint_text(hint)
            .font(FontId::proportional(CELL_FONT))
            .frame(egui::Frame::NONE)
            .margin(Vec2::new(CELL_PADDING, 0.0))
            .align(Align2::LEFT_CENTER)
            .lock_focus(true)
            .desired_width(rect.width());
        let response = ui.put(rect, field);
        if just_focused {
            response.request_focus();
            editing.focus = false;
        }
        let typed = response.changed().then(|| editing.text.clone());
        let original = editing.original.clone();
        let next = if escape {
            ui.memory_mut(|m| m.surrender_focus(id));
            None
        } else if enter {
            ui.memory_mut(|m| m.surrender_focus(id));
            None
        } else if tab || back_tab {
            Some(column)
        } else if !just_focused && !response.has_focus() {
            None
        } else {
            if let Some(text) = typed {
                self.change_xsheet(project, shot, errors, |s| s.set_title(column, &text));
            }
            return;
        };
        if let Some(text) = typed {
            self.change_xsheet(project, shot, errors, |s| s.set_title(column, &text));
        }
        if escape {
            self.change_xsheet(project, shot, errors, |s| s.set_title(column, &original));
        }
        let Some(sheet) = project.shot(shot).map(|s| s.xsheet().clone()) else {
            self.xsheet_view.title = None;
            return;
        };
        self.xsheet_view.title = next.map(|column| {
            // Each title is a change of its own (AT44).
            let beside = sheet.beside(column, back_tab).unwrap_or(column);
            title_editing(&sheet, beside)
        });
        if next.is_some() {
            self.commit_xsheet(project, shot);
        }
    }
}
/// Starts editing a column's title, from the shot's own.
pub(super) fn title_editing(sheet: &XSheet, column: ColumnId) -> TitleEditing {
    let text = sheet.title(column).to_owned();
    TitleEditing {
        column,
        original: text.clone(),
        text,
        focus: true,
    }
}
