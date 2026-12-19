//! The notes of the active take's scene, shot, and take, in the panel at
//! the right of the Audio, Lighting, Cinematography, MOCO, and Animation
//! tabs, in the place of the X-sheet and the other panels there (DT16).
//! They are the notes written on the Direct tab (DT3), edited as there, and
//! written to the project when their field loses focus. The three fields
//! share the panel's height between them, split where the lines between
//! them are dragged to.

use eframe::egui::{self, Stroke, Vec2};

use crate::controls::Icon;
use crate::direct::{dim, section_title};
use crate::markdown;
use crate::theme;
use brick_project::{Project, ShotId, TakeId};

/// Fewest lines each notes field shows, however small the panel, or
/// however far a line between the fields is dragged.
const MIN_ROWS: usize = 3;

/// How far down the fields' share of the panel the lines between the scene's
/// and the shot's notes and between the shot's and the take's are, until
/// they are dragged: the three fields equally tall.
pub const DEFAULT_SPLIT: [f32; 2] = [1.0 / 3.0, 2.0 / 3.0];

/// Room above and below the line before each field's title.
pub(crate) const DIVIDER_HEIGHT: f32 = 14.0;

/// Room for each field's title, under the line before it.
pub(crate) const TITLE_HEIGHT: f32 = 24.0;

/// What a notes field holds the notes of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Owner {
    Scene(usize),
    Shot(ShotId),
    Take(TakeId),
}

impl Owner {
    /// The field's id, the same for every scene, shot, or take, so it keeps
    /// its focus only while the same kind of notes are edited.
    fn field_id(self) -> egui::Id {
        egui::Id::unique((
            "notes_panel",
            match self {
                Owner::Scene(_) => "scene",
                Owner::Shot(_) => "shot",
                Owner::Take(_) => "take",
            },
        ))
    }

    /// The notes the project holds for it, or `None` once it is gone.
    fn notes(self, project: &Project) -> Option<&str> {
        match self {
            Owner::Scene(scene) => project.scene(scene).map(brick_project::Scene::notes),
            Owner::Shot(shot) => project.shot(shot).map(brick_project::Shot::notes),
            Owner::Take(take) => project.take(take).map(brick_project::Take::notes),
        }
    }

    fn write(self, project: &mut Project, notes: &str) -> brick_project::Result<()> {
        match self {
            Owner::Scene(scene) => project.set_scene_notes(scene, notes),
            Owner::Shot(shot) => project.set_shot_notes(shot, notes),
            Owner::Take(take) => project.set_take_notes(take, notes),
        }
    }
}

/// The notes panel's state between frames.
#[derive(Debug)]
pub struct NotesPanel {
    /// The notes being edited and what they belong to, written to the
    /// project when their field loses focus.
    editing: Option<(Owner, String)>,
    /// Where the lines between the fields are, as shares of the fields'
    /// height: the scene's notes end at the first, the shot's at the
    /// second.
    split: [f32; 2],
}

impl Default for NotesPanel {
    fn default() -> Self {
        Self {
            editing: None,
            split: DEFAULT_SPLIT,
        }
    }
}

/// `split` if it is a split of the fields that can be drawn, or else the
/// default, such as for one edited by hand into the settings.
pub fn valid_split(split: [f32; 2]) -> [f32; 2] {
    let [first, second] = split;
    if first.is_finite() && second.is_finite() && 0.0 < first && first < second && second < 1.0 {
        split
    } else {
        DEFAULT_SPLIT
    }
}

impl NotesPanel {
    /// Where the lines between the fields are, as shares of their height
    /// (DT16).
    pub fn split(&self) -> [f32; 2] {
        self.split
    }

    /// A panel whose fields are split as `split` says (DT16).
    pub fn with_split(split: [f32; 2]) -> Self {
        Self {
            split: valid_split(split),
            ..Self::default()
        }
    }

    /// Writes the notes being edited to the project, for example before
    /// another tab, which may show the same notes, is shown.
    pub fn commit(&mut self, project: &mut Project, errors: &mut Vec<String>) {
        let Some((owner, notes)) = self.editing.take() else {
            return;
        };
        if owner.notes(project).is_none_or(|current| current == notes) {
            return;
        }
        if let Err(e) = owner.write(project, &notes) {
            errors.push(t!("error-save-changes", error = e.to_string()));
        }
    }

    /// Lets go of the notes being edited without writing them, for a
    /// project that is closed.
    pub fn forget(&mut self) {
        self.editing = None;
    }

    /// Writes notes whose field lost its focus while it was not drawn, such
    /// as when the panel was hidden or another took its place. Called every
    /// frame, whether the panel is drawn or not.
    pub fn settle(&mut self, ctx: &egui::Context, project: &mut Project, errors: &mut Vec<String>) {
        if let Some((owner, _)) = &self.editing
            && !ctx.memory(|m| m.has_focus(owner.field_id()))
        {
            self.commit(project, errors);
        }
    }

    /// The notes of the active take's scene, shot, and take, each under
    /// its name.
    pub fn contents(&mut self, ui: &mut egui::Ui, project: &mut Project, errors: &mut Vec<String>) {
        ui.label(egui::RichText::new(t!("direct-notes")).size(15.0).strong());
        ui.add_space(12.0);
        let Some(take) = project.active() else {
            ui.vertical_centered(|ui| {
                ui.add_space(ui.available_height() * 0.25);
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(32.0), egui::Sense::hover());
                Icon::Notes.paint(ui.painter(), rect, theme::text_dim());
                ui.add_space(10.0);
                ui.add(egui::Label::new(dim(t!("notes-no-take"))).wrap());
            });
            return;
        };
        let scene_name = project
            .scene(take.scene)
            .map(|s| s.name().to_owned())
            .unwrap_or_default();
        let shot_name = project
            .shot(take.shot_id())
            .map(|s| s.name().to_owned())
            .unwrap_or_default();
        let fields = [
            (
                Owner::Scene(take.scene),
                t!("direct-scene-number", number = take.scene + 1),
                scene_name,
                t!("notes-placeholder-scene"),
            ),
            (
                Owner::Shot(take.shot_id()),
                t!(
                    "direct-shot-number",
                    scene = take.scene + 1,
                    shot = take.shot + 1
                ),
                shot_name,
                t!("notes-placeholder-shot"),
            ),
            (
                Owner::Take(take),
                t!("take-name", number = take.take),
                String::new(),
                t!("notes-placeholder-take"),
            ),
        ];
        // The fields share what is left of the panel below the titles and
        // the lines between them, each at least a few lines tall.
        let min_height = MIN_ROWS as f32 * ui.text_style_height(&egui::TextStyle::Body);
        let fixed = fields.len() as f32 * (DIVIDER_HEIGHT + TITLE_HEIGHT);
        let room = (ui.available_height() - fixed).max(fields.len() as f32 * min_height);
        let heights = field_heights(self.split, room, min_height);
        theme::scroll_bars(ui);
        // Only a panel too short for the fields scrolls.
        egui::ScrollArea::vertical()
            .id_salt("notes_panel_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (index, (owner, title, name, hint)) in fields.into_iter().enumerate() {
                    let focused = ui.memory(|m| m.has_focus(owner.field_id()));
                    // The lines between the fields are dragged to share the
                    // room differently, and double-clicked to share it
                    // equally again.
                    let between = index.checked_sub(1);
                    match (divider(ui, between.is_some(), focused), between) {
                        (Some(Divider::Dragged(dy)), Some(line)) => {
                            self.split = drag_split(self.split, line, dy / room, min_height / room);
                        }
                        (Some(Divider::Reset), _) => self.split = DEFAULT_SPLIT,
                        _ => {}
                    }
                    ui.allocate_ui_with_layout(
                        Vec2::new(ui.available_width(), TITLE_HEIGHT),
                        egui::Layout::left_to_right(egui::Align::Min),
                        |ui| {
                            ui.set_height(TITLE_HEIGHT);
                            ui.spacing_mut().item_spacing.x = 8.0;
                            ui.label(section_title(&title));
                            if !name.is_empty() {
                                ui.add(
                                    egui::Label::new(egui::RichText::new(name).strong()).truncate(),
                                );
                            }
                        },
                    );
                    self.field(ui, project, owner, &hint, heights[index], errors);
                }
            });
    }

    /// One notes field, styled as the Direct tab's (DT3), `height` tall,
    /// scrolling when its notes are longer. Clicking anywhere in it types
    /// in it.
    fn field(
        &mut self,
        ui: &mut egui::Ui,
        project: &mut Project,
        owner: Owner,
        hint: &str,
        height: f32,
        errors: &mut Vec<String>,
    ) {
        let Some(current) = owner.notes(project) else {
            return;
        };
        let mut text = match &self.editing {
            Some((editing, text)) if *editing == owner => text.clone(),
            _ => current.to_owned(),
        };
        let id = owner.field_id();
        let mut layouter = |ui: &egui::Ui, text: &dyn egui::TextBuffer, wrap_width: f32| {
            let body = egui::TextStyle::Body.resolve(ui.style());
            let mut job = markdown::layout_job(text.as_str(), &body);
            job.wrap.max_width = wrap_width;
            ui.fonts_mut(|f| f.layout_job(job))
        };
        let response = egui::ScrollArea::vertical()
            .id_salt(("notes_field_scroll", id))
            .min_scrolled_height(height)
            .max_height(height)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let output = egui::TextEdit::multiline(&mut text)
                    .id(id)
                    .frame(egui::Frame::NONE)
                    .margin(0)
                    .layouter(&mut layouter)
                    .desired_width(f32::INFINITY)
                    .min_size(Vec2::new(0.0, height))
                    .show(ui);
                if text.is_empty() {
                    hint_text(ui, hint, &output);
                }
                output.response
            })
            .inner;
        let editing = self.editing.as_ref().map(|(editing, _)| *editing);
        if response.has_focus() {
            // The field that had the focus before, drawn above, still has
            // its notes to write.
            if editing.is_some_and(|editing| editing != owner) {
                self.commit(project, errors);
            }
            self.editing = Some((owner, text));
        } else if response.lost_focus() && editing == Some(owner) {
            self.editing = Some((owner, text));
            self.commit(project, errors);
        }
    }
}

/// What was done to a line between two fields.
enum Divider {
    /// Dragged this many points down.
    Dragged(f32),
    /// Double-clicked, to share the room equally again.
    Reset,
}

/// The line before a field, brick red while the field has the
/// focus. One between two fields, `draggable`, moves the room between them.
fn divider(ui: &mut egui::Ui, draggable: bool, focused: bool) -> Option<Divider> {
    let sense = if draggable {
        egui::Sense::click_and_drag()
    } else {
        egui::Sense::hover()
    };
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), DIVIDER_HEIGHT), sense);
    let response = response.on_hover_cursor(if draggable {
        egui::CursorIcon::ResizeVertical
    } else {
        egui::CursorIcon::Default
    });
    let active = draggable && (response.hovered() || response.dragged());
    let color = if focused || active {
        theme::brick()
    } else {
        theme::border()
    };
    let width = if active { 2.0 } else { 1.0 };
    ui.painter()
        .hline(rect.x_range(), rect.center().y, Stroke::new(width, color));
    if response.double_clicked() {
        Some(Divider::Reset)
    } else if response.dragged() {
        let dy = response.drag_delta().y;
        (dy != 0.0).then_some(Divider::Dragged(dy))
    } else {
        None
    }
}

/// The heights of the three fields for `split`, sharing `room` between them,
/// each at least `min`.
fn field_heights(split: [f32; 2], room: f32, min: f32) -> [f32; 3] {
    // Each line on a whole point, so the fields fill the room exactly.
    let room = room.floor();
    let [first, second] = split.map(|share| (share * room).round());
    [first, second - first, room - second].map(|height| height.max(min))
}

/// `split` with its line `line` moved down by `by`, a share of the fields'
/// room, keeping each field at least `min` of it.
fn drag_split(split: [f32; 2], line: usize, by: f32, min: f32) -> [f32; 2] {
    let [mut first, mut second] = split;
    if line == 0 {
        first = (first + by).clamp(min, (second - min).max(min));
    } else {
        second = (second + by).clamp((first + min).min(1.0 - min), 1.0 - min);
    }
    valid_split([first, second])
}

/// Draws `hint` faded where an empty notes field's text would be.
fn hint_text(ui: &egui::Ui, hint: &str, output: &egui::text_edit::TextEditOutput) {
    let field = output.response.rect;
    let font = egui::TextStyle::Body.resolve(ui.style());
    let color = theme::text_dim();
    let galley = ui.fonts_mut(|f| {
        f.layout(
            hint.to_owned(),
            font,
            color,
            field.right() - output.galley_pos.x,
        )
    });
    let painter = ui.painter().with_clip_rect(ui.clip_rect().intersect(field));
    painter.galley(output.galley_pos, galley, color);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fields_share_the_room_and_keep_their_least_height() {
        assert_eq!(
            field_heights(DEFAULT_SPLIT, 300.0, 40.0),
            [100.0, 100.0, 100.0]
        );
        // Dragging a line moves room between the two fields beside it.
        let split = drag_split(DEFAULT_SPLIT, 0, 0.2, 0.1);
        assert_eq!(field_heights(split, 300.0, 30.0), [160.0, 40.0, 100.0]);
        // A line dragged too far stops short of the least height.
        let split = drag_split(DEFAULT_SPLIT, 1, 1.0, 0.1);
        assert!((split[1] - 0.9).abs() < 1e-6, "{split:?}");
        let split = drag_split(DEFAULT_SPLIT, 0, -1.0, 0.1);
        assert!((split[0] - 0.1).abs() < 1e-6, "{split:?}");
        // A split edited by hand that cannot be drawn gives the default.
        assert_eq!(valid_split([0.8, 0.2]), DEFAULT_SPLIT);
        assert_eq!(valid_split([f32::NAN, 0.5]), DEFAULT_SPLIT);
    }
}
