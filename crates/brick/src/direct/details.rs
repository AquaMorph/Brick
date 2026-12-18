//! The details of the selected scene, shot, or take: its name and notes,
//! its length, and the buttons that reorder, move, or remove it (DT2, DT3,
//! DT7, DT9, DT13, DT14).

use eframe::egui::{self, Align, FontId, Layout, Rect, RichText, Stroke, Vec2};

use crate::markdown;
use crate::script_view::{self, Length, Lookup};
use crate::theme;
use brick_project::{self as project, Project, ShotId};

use super::{Action, DirectTab, Selection, dim, format_duration, section_title};

/// Fewest lines of notes the notes field shows when the details panel has
/// no room to spare (DT3).
pub(super) const NOTES_MIN_ROWS: usize = 4;

/// Space above the remove button at the bottom of the details panel.
const REMOVE_GAP: f32 = 16.0;

/// Height of the remove button at the bottom of the details panel.
const REMOVE_HEIGHT: f32 = 28.0;

/// Picks the scene a shot is in, moving it to the end of the scene picked
/// (DT9).
fn scene_picker(ui: &mut egui::Ui, project: &Project, id: ShotId, actions: &mut Vec<Action>) {
    let label = |index: usize, scene: &project::Scene| format!("{}   {}", index + 1, scene.name());
    let Some(current) = project.scene(id.scene) else {
        return;
    };
    ui.label(dim(t!("direct-shot-scene")));
    ui.add_space(2.0);
    egui::ComboBox::from_id_salt("direct_shot_scene")
        .width(ui.available_width())
        .truncate()
        .selected_text(label(id.scene, current))
        .show_ui(ui, |ui| {
            for (index, scene) in project.scenes().iter().enumerate() {
                let picked = ui
                    .selectable_label(index == id.scene, label(index, scene))
                    .clicked();
                if picked && index != id.scene {
                    actions.push(Action::MoveShotTo {
                        shot: id,
                        scene: index,
                        position: usize::MAX,
                    });
                }
            }
        })
        .response
        .on_hover_text(t!("direct-shot-scene-hint"));
}

fn reorder_buttons(ui: &mut egui::Ui, index: usize, len: usize, mut move_to: impl FnMut(usize)) {
    ui.horizontal(|ui| {
        let half = Vec2::new(
            (ui.available_width() - ui.spacing().item_spacing.x) / 2.0,
            28.0,
        );
        if ui
            .add_enabled(
                index > 0,
                egui::Button::new(t!("direct-move-up")).min_size(half),
            )
            .clicked()
        {
            move_to(index - 1);
        }
        if ui
            .add_enabled(
                index + 1 < len,
                egui::Button::new(t!("direct-move-down")).min_size(half),
            )
            .clicked()
        {
            move_to(index + 1);
        }
    });
}

pub(super) fn remove_button(
    ui: &mut egui::Ui,
    label: &str,
    target: Selection,
    actions: &mut Vec<Action>,
) {
    ui.add_space(REMOVE_GAP);
    let size = Vec2::new(ui.available_width(), REMOVE_HEIGHT);
    if theme::destructive_button(ui, label, size, true).clicked() {
        actions.push(Action::AskRemove(target));
    }
}

/// Says the take shown is the active one, and what that means, where the
/// button making a take active is for other takes (DT4). A note marked in
/// brick red, rather than a button that cannot be pressed, so it is not
/// mistaken for one.
fn active_status(ui: &mut egui::Ui) {
    let frame = egui::Frame::new()
        .fill(theme::surface())
        .inner_margin(egui::Margin {
            left: 14,
            right: 10,
            top: 8,
            bottom: 8,
        });
    let shown = frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.label(RichText::new(t!("direct-active-take")).strong());
        ui.add(egui::Label::new(dim(t!("direct-active-take-note")).size(12.0)).wrap());
    });
    let rect = shown.response.rect;
    let mark = egui::Rect::from_min_size(rect.min, Vec2::new(3.0, rect.height()));
    ui.painter().rect_filled(mark, 0.0, theme::brick());
}

fn stat(ui: &mut egui::Ui, label: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(dim(label));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(value));
    });
}

impl DirectTab {
    pub(super) fn details(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        actions: &mut Vec<Action>,
    ) {
        match self.selection {
            Selection::None => {
                ui.label(section_title(&t!("direct-project")));
                ui.label(RichText::new(project.name()).size(18.0).strong());
                ui.add_space(12.0);
                stat(
                    ui,
                    &t!("direct-frame-rate"),
                    &t!("fps", fps = project.frame_rate().fps()),
                );
                stat(
                    ui,
                    &t!("direct-scenes"),
                    &project.scenes().len().to_string(),
                );
                ui.add_space(8.0);
                ui.label(dim(t!("direct-location")));
                ui.label(project.root().display().to_string());
                ui.add_space(16.0);
                ui.label(dim(t!("direct-select-something")));
            }
            Selection::Scene(index) => {
                let Some(scene) = project.scene(index) else {
                    return;
                };
                ui.label(section_title(&t!(
                    "direct-scene-number",
                    number = index + 1
                )));
                self.name_field(ui, actions);
                stat(ui, &t!("direct-shots"), &scene.shots().len().to_string());
                if let Some(link) = scene.script() {
                    let number = link.number.as_deref().unwrap_or("–");
                    stat(ui, &t!("direct-script-scene"), number);
                    if link.heading != scene.name() {
                        ui.add(egui::Label::new(dim(&link.heading)).wrap());
                    }
                }
                self.scene_length(ui, project, index, actions);
                ui.add_space(8.0);
                reorder_buttons(ui, index, project.scenes().len(), |to| {
                    actions.push(Action::MoveScene { from: index, to });
                });
                self.notes_field(ui, &t!("direct-notes-hint-scene"), actions);
                remove_button(
                    ui,
                    &t!("direct-remove-scene"),
                    Selection::Scene(index),
                    actions,
                );
            }
            Selection::Shot(id) => {
                let Some(shot) = project.shot(id) else {
                    return;
                };
                let shot_count = project.scene(id.scene).map_or(0, |s| s.shots().len());
                ui.label(section_title(&t!(
                    "direct-shot-number",
                    scene = id.scene + 1,
                    shot = id.shot + 1
                )));
                self.name_field(ui, actions);
                stat(ui, &t!("direct-takes"), &shot.takes().len().to_string());
                let chosen = shot
                    .chosen_take()
                    .map_or_else(|| t!("direct-none"), |n| t!("take-name", number = n));
                stat(ui, &t!("direct-chosen-take"), &chosen);
                ui.add_space(8.0);
                scene_picker(ui, project, id, actions);
                ui.add_space(8.0);
                reorder_buttons(ui, id.shot, shot_count, |to| {
                    actions.push(Action::MoveShot { shot: id, to });
                });
                self.notes_field(ui, &t!("direct-notes-hint-shot"), actions);
                remove_button(ui, &t!("direct-remove-shot"), Selection::Shot(id), actions);
            }
            Selection::Take(id) => {
                let (Some(scene), Some(shot), Some(take)) = (
                    project.scene(id.scene),
                    project.shot(id.shot_id()),
                    project.take(id),
                ) else {
                    return;
                };
                ui.label(section_title(&t!("take-name", number = id.take)));
                ui.label(
                    RichText::new(format!("{}  /  {}", scene.name(), shot.name()))
                        .size(16.0)
                        .strong(),
                );
                ui.add_space(12.0);
                let frames = take.frames().len();
                stat(ui, &t!("direct-frames"), &frames.to_string());
                stat(
                    ui,
                    &t!("direct-duration"),
                    &format_duration(frames, project.frame_rate().fps()),
                );
                ui.add_space(12.0);

                let is_active = project.active() == Some(id);
                let is_chosen = shot.chosen_take() == Some(id.take);
                let full = Vec2::new(ui.available_width(), 32.0);
                if is_active {
                    active_status(ui);
                } else {
                    let activate = egui::Button::new(
                        RichText::new(t!("direct-make-active"))
                            .strong()
                            .color(theme::on_brick()),
                    )
                    .fill(theme::brick())
                    .min_size(full);
                    if ui
                        .add(activate)
                        .on_hover_text(t!("direct-make-active-hint"))
                        .clicked()
                    {
                        actions.push(Action::SetActive(id));
                    }
                }
                let chosen_label = if is_chosen {
                    t!("direct-clear-chosen")
                } else {
                    t!("direct-mark-chosen")
                };
                if ui
                    .add(egui::Button::new(chosen_label).min_size(full))
                    .on_hover_text(t!("direct-chosen-hint"))
                    .clicked()
                {
                    actions.push(Action::SetChosen(
                        id.shot_id(),
                        (!is_chosen).then_some(id.take),
                    ));
                }
                self.notes_field(ui, &t!("direct-notes-hint-take"), actions);
                remove_button(ui, &t!("direct-remove-take"), Selection::Take(id), actions);
            }
        }
    }

    /// A scene's estimated and recorded length, and whether it is done
    /// (DT13, DT14).
    fn scene_length(
        &self,
        ui: &mut egui::Ui,
        project: &Project,
        index: usize,
        actions: &mut Vec<Action>,
    ) {
        let Some(scene) = project.scene(index) else {
            return;
        };
        if let Lookup::Found { lines, .. } = self.script.lookup(project, index) {
            let eighths = self.estimate.eighths(lines);
            stat(
                ui,
                &t!("direct-estimate"),
                &script_view::estimate_text(eighths, self.estimate.seconds(eighths)),
            );
        }
        let shots = scene.shots().len();
        let chosen = scene
            .shots()
            .iter()
            .filter(|s| s.chosen_take().is_some())
            .count();
        stat(
            ui,
            &t!("direct-chosen-takes"),
            &t!("direct-chosen-of", chosen = chosen, shots = shots),
        );
        if chosen > 0 {
            let fps = f64::from(project.frame_rate().fps());
            let seconds = scene.chosen_frames() as f64 / fps;
            stat(
                ui,
                &t!("direct-recorded"),
                &script_view::format_length(seconds),
            );
        }
        if let Length::Recorded(_) = self.script.length(project, index, self.estimate) {
            ui.label(dim(t!("direct-done-note")).size(12.0));
        }

        ui.add_space(8.0);
        let full = Vec2::new(ui.available_width(), 32.0);
        if scene.done() {
            if ui
                .add(egui::Button::new(t!("direct-mark-not-done")).min_size(full))
                .on_hover_text(t!("direct-mark-not-done-hint"))
                .clicked()
            {
                actions.push(Action::SetDone(index, false));
            }
        } else {
            let button = egui::Button::new(
                RichText::new(t!("direct-mark-done"))
                    .strong()
                    .color(theme::on_brick()),
            )
            .fill(theme::brick())
            .min_size(full);
            if ui
                .add_enabled(scene.complete(), button)
                .on_hover_text(t!("direct-mark-done-hint"))
                .on_disabled_hover_text(t!("direct-mark-done-disabled"))
                .clicked()
            {
                actions.push(Action::SetDone(index, true));
            }
        }
    }

    fn name_field(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        ui.add_space(4.0);
        let response = ui.add(
            egui::TextEdit::singleline(&mut self.name)
                .char_limit(project::MAX_NAME_LEN)
                .font(FontId::proportional(18.0))
                .desired_width(f32::INFINITY),
        );
        if response.lost_focus() {
            actions.push(Action::CommitEdits);
        }
        ui.add_space(12.0);
    }

    /// The notes field (DT3). It fills the details panel down to the remove
    /// button below it, and at least [`NOTES_MIN_ROWS`] lines, and scrolls
    /// when the notes run longer, so long notes never push the rest of the
    /// details out of the panel. Their Markdown is styled as it is typed.
    /// While there are none, a faded tutorial in their place says to click
    /// and type, with `hint` saying what they are for, and shows how each
    /// kind of Markdown is styled.
    pub(super) fn notes_field(&mut self, ui: &mut egui::Ui, hint: &str, actions: &mut Vec<Action>) {
        ui.add_space(16.0);
        ui.label(section_title(&t!("direct-notes")));
        let id = ui.make_persistent_id("direct_notes");
        let focused = ui.memory(|m| m.has_focus(id));
        let visuals = ui.visuals();
        // The same width focused or not, so focusing never shifts the layout.
        let stroke = Stroke::new(
            1.0,
            if focused {
                visuals.selection.stroke.color
            } else {
                theme::border()
            },
        );
        let frame = egui::Frame::new()
            .fill(visuals.text_edit_bg_color())
            .stroke(stroke)
            .inner_margin(egui::Margin::symmetric(6, 4));
        let min_height = NOTES_MIN_ROWS as f32 * ui.text_style_height(&egui::TextStyle::Body);
        // The room left above the remove button and the spacing before it.
        let below = ui.spacing().item_spacing.y + REMOVE_GAP + REMOVE_HEIGHT;
        let height = (ui.available_height() - frame.total_margin().sum().y - below)
            .floor()
            .max(min_height);
        let mut layouter = |ui: &egui::Ui, text: &dyn egui::TextBuffer, wrap_width: f32| {
            let body = egui::TextStyle::Body.resolve(ui.style());
            let mut job = markdown::layout_job(text.as_str(), &body);
            job.wrap.max_width = wrap_width;
            ui.fonts_mut(|f| f.layout_job(job))
        };
        let response = frame
            .show(ui, |ui| {
                theme::scroll_bars(ui);
                egui::ScrollArea::vertical()
                    .id_salt("direct_notes_scroll")
                    .min_scrolled_height(height)
                    .max_height(height)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        // The scroll area's, as the text edit leaves the
                        // narrower one of its own text behind.
                        let clip = ui.clip_rect();
                        let output = egui::TextEdit::multiline(&mut self.notes)
                            .id(id)
                            .frame(egui::Frame::NONE)
                            .layouter(&mut layouter)
                            .desired_width(f32::INFINITY)
                            .min_size(Vec2::new(0.0, height))
                            .show(ui);
                        if self.notes.is_empty() && !hint.is_empty() {
                            let tutorial = format!("{hint}\n\n{}", t!("direct-notes-tutorial"));
                            notes_hint(ui, &tutorial, &output, clip);
                        }
                        output.response
                    })
                    .inner
            })
            .inner;
        if response.lost_focus() {
            actions.push(Action::CommitEdits);
        }
    }
}

/// How strongly an empty notes field's hint is drawn, so it reads as an
/// example rather than notes already written.
const HINT_OPACITY: f32 = 0.45;

/// Draws `hint` where an empty notes field's text would be, styled as
/// notes are (DT3) but faded.
fn notes_hint(ui: &egui::Ui, hint: &str, output: &egui::text_edit::TextEditOutput, clip: Rect) {
    let body = egui::TextStyle::Body.resolve(ui.style());
    let mut job = markdown::layout_job(hint, &body);
    // An empty field's text has no width, so the hint wraps to the field.
    let field = output.response.rect;
    job.wrap.max_width = field.right() - output.galley_pos.x;
    for section in &mut job.sections {
        let format = &mut section.format;
        format.color = format.color.gamma_multiply(HINT_OPACITY);
        format.background = format.background.gamma_multiply(HINT_OPACITY);
        format.underline.color = format.underline.color.gamma_multiply(HINT_OPACITY);
        format.strikethrough.color = format.strikethrough.color.gamma_multiply(HINT_OPACITY);
    }
    let galley = ui.fonts_mut(|f| f.layout_job(job));
    let mut painter = ui.painter().clone();
    painter.set_clip_rect(clip.intersect(field));
    painter.galley(output.galley_pos, galley, ui.visuals().text_color());
}
