//! The mouths marked on the shot's frames: a band of them under the mix for
//! each character, and the chart they are picked from in the details (AU18).

use brick_project::{Character, LAST_MOUTH_FRAME, Mouth, MouthMark, next_character_id};

use super::*;
use crate::mouths::{letters, name, on_frame, paint};

/// Height of a character's band of mouths.
pub(super) const MOUTHS_HEIGHT: f32 = 30.0;

/// Mouths in a row of the chart, as its keys run across a keyboard.
const CHART_COLUMNS: usize = 5;

/// Height of a mouth on the chart, its letters under it.
const CHART_CELL: f32 = 48.0;

/// Space between mouths on the chart.
const CHART_GAP: f32 = 4.0;

/// A mouth being dragged to another frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct MouthDrag {
    /// The character whose it is, by id.
    pub(super) character: u32,
    pub(super) from: u32,
    /// Where the pointer was when the drag started.
    pub(super) origin: f32,
    pub(super) to: u32,
}

/// `marks` with `mouth` marked on `frame`, or with its mark taken away when
/// it is that mouth's already.
pub(super) fn toggled(marks: &[MouthMark], frame: u32, mouth: Mouth) -> Vec<MouthMark> {
    let mark = MouthMark { frame, mouth };
    let mut after: Vec<_> = marks.iter().copied().filter(|m| m.frame != frame).collect();
    if !marks.contains(&mark) {
        let place = after.partition_point(|m| m.frame < frame);
        after.insert(place, mark);
    }
    after
}

/// `marks` with the one on frame `from` moved to `to`, taking the place of
/// one there.
pub(super) fn moved(marks: &[MouthMark], from: u32, to: u32) -> Vec<MouthMark> {
    let Some(mark) = marks.iter().find(|m| m.frame == from) else {
        return marks.to_vec();
    };
    let mut after: Vec<_> = (marks.iter().copied())
        .filter(|m| m.frame != from && m.frame != to)
        .collect();
    let place = after.partition_point(|m| m.frame < to);
    after.insert(place, MouthMark { frame: to, ..*mark });
    after
}

/// The first frame two lists of marks, each in frame order, differ on.
pub(super) fn first_difference(a: &[MouthMark], b: &[MouthMark]) -> Option<u32> {
    let same = a.iter().zip(b).take_while(|(a, b)| a == b).count();
    let next = [a.get(same), b.get(same)];
    next.into_iter().flatten().map(|mark| mark.frame).min()
}

/// The character a change from `from` to `to` changed, by id, and the frame
/// their mouths changed on, to show where it happened (AU14).
pub(super) fn changed_character(
    from: &[Character],
    to: &[Character],
) -> Option<(u32, Option<u32>)> {
    fn find(all: &[Character], id: u32) -> Option<&Character> {
        all.iter().find(|c| c.id == id)
    }
    let changed = (to.iter().chain(from)).find(|c| find(from, c.id) != find(to, c.id))?;
    let marks = |all| find(all, changed.id).map_or(&[][..], |c| &c.mouths);
    Some((changed.id, first_difference(marks(from), marks(to))))
}

/// A new character, numbered as the first of those not taken.
fn new_character(characters: &[Character]) -> Character {
    let name = (1..)
        .map(|number: usize| t!("audio-character", number = number))
        .find(|name| characters.iter().all(|c| c.name != *name))
        .unwrap_or_default();
    Character {
        id: next_character_id(characters),
        name,
        mouths: Vec::new(),
    }
}

/// What the tab changes about a shot's characters (AU18).
pub(super) enum CharacterChange {
    /// Mark a mouth on a frame, or take its mark away if it is that mouth's
    /// already. With no character given it is the first one's, who is added
    /// for it if there is none. Frames past the last that can be marked are
    /// left alone.
    Mark {
        character: Option<u32>,
        frame: u32,
        mouth: Mouth,
    },
    Move(MouthDrag),
    Add,
    Rename {
        character: u32,
        name: String,
    },
    Remove(u32),
    /// Move their band to be the one at `to`, or the last.
    Reorder {
        character: u32,
        to: usize,
    },
}

impl CharacterChange {
    /// Makes the change to `characters`. Returns the character added, by
    /// id.
    pub(super) fn apply(self, characters: &mut Vec<Character>) -> Option<u32> {
        let mut added = None;
        let mut add = |characters: &mut Vec<Character>| {
            let new = new_character(characters);
            let id = new.id;
            characters.push(new);
            added = Some(id);
            id
        };
        match self {
            Self::Mark { frame, .. } if frame > LAST_MOUTH_FRAME => {}
            Self::Mark {
                character,
                frame,
                mouth,
            } => {
                let id = (character.or_else(|| characters.first().map(|c| c.id)))
                    .unwrap_or_else(|| add(characters));
                if let Some(c) = characters.iter_mut().find(|c| c.id == id) {
                    c.mouths = toggled(&c.mouths, frame, mouth);
                }
            }
            Self::Move(drag) => {
                if let Some(c) = characters.iter_mut().find(|c| c.id == drag.character) {
                    c.mouths = moved(&c.mouths, drag.from, drag.to);
                }
            }
            Self::Add => {
                add(characters);
            }
            Self::Rename { character, name } => {
                // Emptied, they keep the name they had.
                let name = name.trim();
                if !name.is_empty()
                    && let Some(c) = characters.iter_mut().find(|c| c.id == character)
                {
                    name.clone_into(&mut c.name);
                }
            }
            Self::Remove(id) => characters.retain(|c| c.id != id),
            Self::Reorder { character, to } => {
                if let Some(from) = characters.iter().position(|c| c.id == character) {
                    brick_project::move_to(characters, from, to);
                }
            }
        }
        added
    }
}

impl AudioTab {
    /// The frame of the playhead, numbered as marks are.
    pub(super) fn playhead_frame(&self) -> u32 {
        u32::try_from(self.timeline.playhead + 1).unwrap_or(u32::MAX)
    }

    /// The character whose mouths are marked, by id: the one picked, or else
    /// the first.
    pub(super) fn speaker(&self, audio: &ShotAudio) -> Option<u32> {
        self.speaker
            .filter(|&id| audio.character(id).is_some())
            .or_else(|| audio.characters.first().map(|c| c.id))
    }

    /// Picks the character above or below the one picked.
    pub(super) fn step_speaker(&mut self, audio: &ShotAudio, down: bool) {
        let place =
            (self.speaker(audio)).and_then(|id| audio.characters.iter().position(|c| c.id == id));
        let Some(place) = place else {
            return;
        };
        let to = if down {
            (place + 1).min(audio.characters.len() - 1)
        } else {
            place.saturating_sub(1)
        };
        self.speaker = Some(audio.characters[to].id);
    }

    /// A character's band of mouths, or with none yet the one the first is
    /// marked on: each mouth from the frame it is marked on until the next.
    /// Dragging one moves its mark, clicking it moves the playhead, and so
    /// does pressing or dragging where there is none.
    pub(super) fn mouth_band(
        &mut self,
        ui: &mut egui::Ui,
        band: Rect,
        character: Option<&Character>,
        frames: usize,
        left: f32,
        changes: &mut Vec<Change>,
    ) {
        let whose = character.map_or(0, |c| c.id);
        let marks = character.map_or(&[][..], |c| &c.mouths);
        let response = ui.interact(
            band,
            egui::Id::unique(("audio_mouths", whose)),
            Sense::click_and_drag(),
        );
        if response.is_pointer_button_down_on() {
            self.speaker = character.map(|c| c.id);
        }
        self.scrub_with(ui, &response, left);
        let zoom = self.timeline.zoom;
        let clip = ui.clip_rect();
        let painter = ui.painter_at(band);
        painter.rect_filled(band, 0.0, theme::background());
        let mut dragging = self.mouth_drag.filter(|drag| drag.character == whose);
        if let Some(drag) = &mut dragging {
            if let Some(pointer) = ui.ctx().pointer_latest_pos() {
                let by = ((pointer.x - drag.origin) / zoom).round() as i64;
                let to = (i64::from(drag.from) + by).clamp(1, i64::from(LAST_MOUTH_FRAME));
                drag.to = u32::try_from(to).unwrap_or(drag.from);
            }
            self.mouth_drag = Some(*drag);
        }
        let dragged_marks = dragging.map(|drag| moved(marks, drag.from, drag.to));
        let shown = dragged_marks.as_deref().unwrap_or(marks);
        if shown.is_empty() {
            painter.text(
                Pos2::new(clip.left() + HEADER_WIDTH + 12.0, band.center().y),
                Align2::LEFT_CENTER,
                t!("audio-mouths-empty"),
                FontId::proportional(12.0),
                theme::text_dim(),
            );
        }
        let x = |frame: u32| left + (frame as f32 - 1.0) * zoom;
        // The last is held to the end of the shot.
        let end = u32::try_from(frames + 1).unwrap_or(u32::MAX);
        for (place, mark) in shown.iter().enumerate() {
            let until = shown
                .get(place + 1)
                .map_or(end.max(mark.frame + 1), |next| next.frame);
            let bar = Rect::from_x_y_ranges(x(mark.frame)..=x(until), band.y_range())
                .shrink2(Vec2::new(0.0, 3.0));
            if bar.right() < clip.left() || bar.left() > clip.right() {
                continue;
            }
            let dragged = dragging.is_some_and(|drag| drag.to == mark.frame);
            let id = egui::Id::unique(("audio_mouth", whose, mark.frame));
            let response = ui.interact(bar.intersect(band), id, Sense::click_and_drag());
            response.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Button, true, on_frame(*mark))
            });
            let lit = dragged || (self.mouth_drag.is_none() && response.hovered());
            if mark.mouth != Mouth::Rest || lit {
                let fill = if lit {
                    theme::border()
                } else {
                    theme::surface()
                };
                painter.rect_filled(bar, 0.0, fill);
            }
            painter.vline(
                bar.left() + 1.0,
                bar.y_range(),
                Stroke::new(2.0, theme::brick_hover()),
            );
            // Its drawing as large as there is room for, then its letters.
            let size = (bar.width() - 5.0).min(20.0);
            if size >= 7.0 {
                let picture = Rect::from_center_size(
                    Pos2::new(bar.left() + 4.0 + size / 2.0, bar.center().y),
                    Vec2::splat(size),
                );
                paint(&painter, picture, mark.mouth, theme::text());
                let label = painter.layout_no_wrap(
                    letters(mark.mouth),
                    FontId::proportional(11.0),
                    theme::text_dim(),
                );
                let at = Pos2::new(picture.right() + 4.0, bar.center().y - label.size().y / 2.0);
                if at.x + label.size().x + 2.0 <= bar.right() {
                    painter.galley(at, label, theme::text_dim());
                }
            }
            if response.drag_started()
                && let Some(origin) = ui.input(|i| i.pointer.press_origin())
            {
                self.speaker = character.map(|c| c.id);
                self.mouth_drag = Some(MouthDrag {
                    character: whose,
                    from: mark.frame,
                    origin: origin.x,
                    to: mark.frame,
                });
            } else if response.clicked() {
                // Pressed with the keyboard, the frame it is marked on.
                let frame = response
                    .interact_pointer_pos()
                    .map_or(mark.frame as usize - 1, |p| {
                        self.timeline.index_at(p.x, left)
                    });
                self.speaker = character.map(|c| c.id);
                self.timeline.playing = None;
                self.resume = false;
                self.hear(frame);
            }
            if dragged {
                response.show_tooltip_text(t!("frame-number", frame = mark.frame as usize));
            } else if self.mouth_drag.is_none() {
                response
                    .on_hover_cursor(egui::CursorIcon::Grab)
                    .on_hover_text(format!(
                        "{}\n{}",
                        name(mark.mouth),
                        t!("audio-mouth-drag-hint")
                    ));
            }
        }
        if dragging.is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            if !ui.input(|i| i.pointer.primary_down())
                && let Some(drag) = self.mouth_drag.take()
                && drag.from != drag.to
            {
                changes.push(Change::Character(CharacterChange::Move(drag)));
            }
        }
        painter.hline(
            band.x_range(),
            band.bottom() - 0.5,
            Stroke::new(1.0, theme::border()),
        );
    }

    /// The header of a character's band, which picks them when clicked, and
    /// moves the band among the others when dragged.
    pub(super) fn mouth_header(
        &mut self,
        ui: &mut egui::Ui,
        row: Rect,
        shown_from: f32,
        character: Option<&Character>,
        picked: bool,
    ) {
        let name = character.map_or_else(|| t!("audio-mouths"), |c| c.name.clone());
        let id = egui::Id::unique(("audio_mouth_header", character.map_or(0, |c| c.id)));
        let in_view = lane_timeline::header_in_view(row, shown_from);
        let response = ui.interact(in_view, id, Sense::click_and_drag());
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Button, true, picked, name.clone())
        });
        let drag = character.and_then(|c| LaneDrag::start(ui, &response, c.id, row));
        if response.clicked() || drag.is_some() {
            self.speaker = character.map(|c| c.id);
        }
        self.band_drag = drag.or(self.band_drag.take());
        let painter = ui.painter_at(row);
        let fill = if response.hovered() && character.is_some() {
            theme::border()
        } else {
            theme::surface()
        };
        painter.rect_filled(row, 0.0, fill);
        painter.hline(
            row.x_range(),
            row.bottom() - 0.5,
            Stroke::new(1.0, theme::border()),
        );
        if picked {
            painter.rect_filled(
                Rect::from_min_size(row.min, Vec2::new(3.0, row.height())),
                0.0,
                theme::brick_hover(),
            );
        }
        let color = if picked {
            theme::text()
        } else {
            theme::text_dim()
        };
        let icon = Rect::from_center_size(
            Pos2::new(row.left() + 20.0, row.center().y),
            Vec2::splat(18.0),
        );
        paint(&painter, icon, Mouth::Ai, color);
        let left = icon.right() + 7.0;
        let mut job =
            egui::text::LayoutJob::simple_singleline(name, FontId::proportional(12.5), color);
        job.wrap = egui::text::TextWrapping::truncate_at_width(row.right() - 8.0 - left);
        let galley = painter.layout_job(job);
        let top = row.center().y - galley.size().y / 2.0;
        painter.galley(Pos2::new(left, top), galley, color);
        if character.is_some() {
            response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(t!("audio-character-hint"));
        }
    }

    /// The name of the character picked, which can be changed, and a button
    /// that removes them. The name is held until typing it ends, so it is
    /// saved as one change (AU14).
    fn character_name(
        &mut self,
        ui: &mut egui::Ui,
        character: &Character,
        changes: &mut Vec<Change>,
    ) {
        // Given their places, so the row is never wider than the details,
        // which would widen them.
        let (row, _) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), BUTTON_HEIGHT),
            Sense::hover(),
        );
        let mut end = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(row)
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        let trash = end
            .add(ToolButton::icon(Icon::Trash, t!("audio-remove-character")))
            .on_hover_text(t!("audio-remove-character-hint"));
        let field = Rect::from_min_max(row.min, Pos2::new(trash.rect.left() - 4.0, row.bottom()));
        let mut name = character.name.clone();
        let edit = egui::TextEdit::singleline(&mut name)
            .id(egui::Id::unique(("audio_character_name", character.id)))
            .align(Align2::LEFT_CENTER);
        let response = ui
            .put(field, edit)
            .on_hover_text(t!("audio-character-name-hint"));
        if std::mem::take(&mut self.name_new) {
            response.request_focus();
        }
        if response.changed() {
            self.hold(Selection::Character(character.id, name), changes);
        }
        if trash.clicked() {
            self.held
                .take_if(|held| matches!(held, Selection::Character(..)));
            changes.push(Change::Character(CharacterChange::Remove(character.id)));
        }
        ui.add_space(6.0);
    }

    /// The chart of mouths, the one the character picked holds on the
    /// playhead's frame lit. Clicking one marks it there, or takes its mark
    /// away where it is marked already.
    pub(super) fn mouth_chart(
        &mut self,
        ui: &mut egui::Ui,
        audio: &ShotAudio,
        changes: &mut Vec<Change>,
    ) {
        let frame = self.playhead_frame();
        let speaker = self.speaker(audio).and_then(|id| audio.character(id));
        let held = speaker.and_then(|c| c.mouth_at(frame));
        let (row, _) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), BUTTON_HEIGHT),
            Sense::hover(),
        );
        // Laid out in the row's own place, so it never widens the details.
        let place = |layout| egui::UiBuilder::new().max_rect(row).layout(layout);
        let center = egui::Align::Center;
        let mut left = ui.new_child(place(egui::Layout::left_to_right(center)));
        left.label(RichText::new(t!("audio-mouth-title")).strong());
        left.label(dim(t!("frame-number", frame = frame as usize)));
        let mut right = ui.new_child(place(egui::Layout::right_to_left(center)));
        if right
            .add(ToolButton::text(t!("audio-add-character")))
            .on_hover_text(t!("audio-add-character-hint"))
            .clicked()
        {
            changes.push(Change::Character(CharacterChange::Add));
        }
        ui.add_space(4.0);
        if let Some(character) = speaker {
            self.character_name(ui, character, changes);
        }
        let rows = Mouth::ALL.len().div_ceil(CHART_COLUMNS) as f32;
        let height = rows * (CHART_CELL + CHART_GAP) - CHART_GAP;
        let (area, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
        let columns = CHART_COLUMNS as f32;
        let width = (area.width() - CHART_GAP * (columns - 1.0)) / columns;
        for (place, mouth) in Mouth::ALL.into_iter().enumerate() {
            let (row, column) = (place / CHART_COLUMNS, place % CHART_COLUMNS);
            let cell = Rect::from_min_size(
                area.min
                    + Vec2::new(
                        column as f32 * (width + CHART_GAP),
                        row as f32 * (CHART_CELL + CHART_GAP),
                    ),
                Vec2::new(width, CHART_CELL),
            );
            let lit = held.is_some_and(|mark| mark.mouth == mouth);
            let marked = lit && held.is_some_and(|mark| mark.frame == frame);
            let id = egui::Id::unique(("audio_mouth_chart", mouth));
            let response = ui.interact(cell, id, Sense::click());
            response.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::Button, true, lit, name(mouth))
            });
            let painter = ui.painter();
            let (fill, text) = if lit {
                (theme::brick(), theme::on_brick())
            } else if response.hovered() {
                (theme::border(), theme::text())
            } else {
                (theme::surface(), theme::text())
            };
            painter.rect_filled(cell, 3.0, fill);
            // Outlined on the frame it is marked on, where a click takes it
            // away.
            if marked || response.has_focus() {
                painter.rect_stroke(
                    cell,
                    3.0,
                    Stroke::new(2.0, theme::text()),
                    egui::StrokeKind::Inside,
                );
            }
            let picture = Rect::from_center_size(
                Pos2::new(cell.center().x, cell.top() + 18.0),
                Vec2::splat(28.0),
            );
            paint(painter, picture, mouth, text);
            painter.text(
                Pos2::new(cell.center().x, cell.bottom() - 9.0),
                Align2::CENTER_CENTER,
                letters(mouth),
                FontId::proportional(11.0),
                text,
            );
            let action = if marked {
                t!("audio-mouth-unmark-hint")
            } else {
                t!("audio-mouth-mark-hint")
            };
            let hint = keymap::hint(ui.ctx(), Command::AudioMouth(mouth), name(mouth));
            if response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(format!("{hint}\n{action}"))
                .clicked()
            {
                changes.push(Change::Character(CharacterChange::Mark {
                    character: speaker.map(|c| c.id),
                    frame,
                    mouth,
                }));
            }
        }
        ui.add_space(10.0);
        ui.separator();
        ui.add_space(6.0);
    }
}
