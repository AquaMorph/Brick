//! The Project Settings dialog (F20): the project name, the frame rate (P3),
//! and what the project trash (P8) and cache (P9) take up on disk, with
//! actions to empty them, and the scenes, shots, and takes in the trash,
//! which can be put back from it (P19). It is kept in the File menu with no shortcut,
//! because changing the frame rate part way through a film changes the
//! timing of everything already animated. It opens on the brick red card
//! the New Project dialog has (P3): the name is typed on it, and Buddy hops
//! at the frame rate picked.

use eframe::egui::{
    self, Align, CornerRadius, Key, Layout, Margin, Rect, RichText, Sense, Stroke, StrokeKind, Vec2,
};

use crate::controls::{Icon, segmented};
use crate::direct::dim;
use crate::images::{Image, Images};
use crate::picker::{cropped_uv, display_path};
use crate::project_dialog::{MARGIN, NOTE_SIZE, SECTION_GAP, WIDTH, caption, name_card};
use crate::{theme, title_card};
use brick_project::{FrameRate, Project, Removed, RemovedKind, RemovedPreview, Usage};

/// Width of the label column of a settings row.
pub(crate) const LABEL_WIDTH: f32 = 110.0;
const ROW_HEIGHT: f32 = 30.0;
/// Space inside a card around its rows.
pub(crate) const CARD_MARGIN: i8 = 12;
/// Size of the tile holding a storage row's icon.
const TILE: f32 = 36.0;
/// Space between a storage row's icon and its text.
const TILE_GAP: f32 = 12.0;
/// Space above and below a storage row.
const STORAGE_PADDING: f32 = 12.0;
/// Size of an action that empties a folder.
const STORAGE_BUTTON: Vec2 = Vec2::new(128.0, 30.0);
/// Size of the folder icon beside the project's location.
const LOCATION_ICON: f32 = 14.0;
/// Height of the list of removed scenes, shots, and takes, which scrolls
/// when there are more, so the dialog keeps its place on the screen.
const REMOVED_HEIGHT: f32 = 168.0;
/// Size of the action that puts back a removed scene, shot, or take.
const RESTORE_BUTTON: Vec2 = Vec2::new(90.0, 26.0);
/// Size of the picture of what a removed scene, shot, or take holds, as
/// wide as a film frame of 16:9.
const REMOVED_COVER: Vec2 = Vec2::new(64.0, 36.0);
/// Width of the picture shown on hovering over one.
const REMOVED_COVER_LARGE: f32 = 320.0;

/// What the user asked the dialog to do.
pub enum SettingsAction {
    /// Rename the project and set its frame rate. Either may be unchanged.
    Save {
        name: String,
        frame_rate: FrameRate,
    },
    /// Permanently delete the trash, which the user has confirmed (R3).
    EmptyTrash,
    /// Put a removed scene, shot, or take back where it was (P19).
    Restore(Removed),
    ClearCache,
    Cancel,
}

pub struct ProjectSettingsDialog {
    /// The project's name and frame rate when the dialog opened.
    current_name: String,
    current_rate: FrameRate,
    /// The name and frame rate as edited in the dialog.
    name: String,
    frame_rate: FrameRate,
    /// The project folder, shown under the title.
    location: String,
    /// What the trash and cache hold, or why it could not be measured.
    trash: Result<Usage, String>,
    cache: Result<Usage, String>,
    /// The scenes, shots, and takes in the trash, most recently removed
    /// first.
    removed: Vec<Removed>,
    /// Their pictures, loaded away from drawing.
    covers: Images,
    /// Whether the user is being asked to confirm emptying the trash.
    confirm_empty: bool,
    error: Option<String>,
}

impl ProjectSettingsDialog {
    pub fn new(project: &Project) -> Self {
        let mut dialog = Self {
            current_name: project.name().to_owned(),
            current_rate: project.frame_rate(),
            name: project.name().to_owned(),
            frame_rate: project.frame_rate(),
            location: display_path(project.root()),
            trash: Ok(Usage::default()),
            cache: Ok(Usage::default()),
            removed: Vec::new(),
            covers: Images::default(),
            confirm_empty: false,
            error: None,
        };
        dialog.measure(project);
        dialog
    }

    /// Measures the trash and cache again, and lists what can be put back,
    /// after one of them changed.
    pub fn measure(&mut self, project: &Project) {
        self.trash = project.trash_usage().map_err(|e| e.to_string());
        self.removed = project.removed();
        let covers = self
            .removed
            .iter()
            .filter_map(|r| r.preview.cover.clone())
            .collect();
        self.covers.retain_thumbnails(&covers);
        self.cache = project.cache_usage().map_err(|e| e.to_string());
        self.confirm_empty = false;
    }

    /// Shows an error inside the dialog, for example when saving failed.
    pub fn set_error(&mut self, error: String) {
        self.error = Some(error);
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Option<SettingsAction> {
        let mut action = None;
        let modal = egui::Modal::new(egui::Id::unique("project_settings"))
            .frame(title_card::frame(ctx))
            .show(ctx, |ui| {
                ui.set_width(WIDTH);
                ui.spacing_mut().item_spacing.y = 0.0;
                let id = egui::Id::unique("project_settings_buddy");
                name_card(
                    ui,
                    &t!("project-settings-title"),
                    &mut self.name,
                    self.frame_rate,
                    id,
                    |_| false,
                );
                egui::Frame::new()
                    .inner_margin(Margin::same(MARGIN))
                    .show(ui, |ui| action = self.body(ui));
            });
        if action.is_none() && modal.should_close() {
            action = Some(SettingsAction::Cancel);
        }
        action
    }

    /// What is below the card: where the project is kept, its frame rate,
    /// its trash and cache, and the buttons. Returns what the user picked.
    fn body(&mut self, ui: &mut egui::Ui) -> Option<SettingsAction> {
        let mut action = None;
        location(ui, &self.location);

        ui.add_space(SECTION_GAP);
        caption(ui, &t!("frame-rate"));
        let rates: Vec<(FrameRate, String)> = FrameRate::SUPPORTED
            .into_iter()
            .filter_map(|fps| FrameRate::try_from(fps).ok())
            .map(|rate| (rate, fps_label(rate)))
            .collect();
        if segmented(ui, ui.available_width(), &mut self.frame_rate, &rates) {
            // Buddy, painted before this, hops at the new rate next pass.
            ui.ctx().request_repaint();
        }
        if self.frame_rate != self.current_rate {
            // What a new rate does to the film, as it is meant to be rare.
            ui.add_space(8.0);
            let (fps, was) = (self.frame_rate.fps(), self.current_rate.fps());
            let note = if fps > was {
                t!("project-settings-frame-rate-faster", fps = fps, was = was)
            } else {
                t!("project-settings-frame-rate-slower", fps = fps, was = was)
            };
            ui.label(RichText::new(note).size(NOTE_SIZE).color(theme::text_dim()));
        }

        ui.add_space(SECTION_GAP);
        caption(ui, &t!("project-settings-storage"));
        card(ui, |ui| {
            if let Some(picked) = self.trash_row(ui) {
                action = Some(picked);
            }
            divider(ui);
            let label = t!("project-settings-clear-cache");
            if storage_row(
                ui,
                Icon::HighRes,
                &t!("project-settings-cache"),
                &self.cache,
                &label,
                false,
            ) {
                action = Some(SettingsAction::ClearCache);
            }
        });

        if !self.removed.is_empty() {
            ui.add_space(SECTION_GAP);
            caption(ui, &t!("project-settings-removed"));
            if let Some(picked) = removed_list(ui, &self.removed, &mut self.covers) {
                action = Some(picked);
            }
        }

        if let Some(error) = &self.error {
            ui.add_space(14.0);
            ui.label(RichText::new(error).color(theme::brick_hover()));
        }

        ui.add_space(24.0);
        if let Some(picked) = self.footer(ui) {
            action = Some(picked);
        }
        action
    }

    /// The trash's size and the action that empties it, which asks for
    /// confirmation in place before anything is deleted (R3).
    fn trash_row(&mut self, ui: &mut egui::Ui) -> Option<SettingsAction> {
        if !self.confirm_empty {
            let label = t!("project-settings-empty-trash");
            let trash = t!("project-settings-trash");
            if storage_row(ui, Icon::Trash, &trash, &self.trash, &label, true) {
                self.confirm_empty = true;
            }
            return None;
        }
        let files = self.trash.as_ref().map_or(0, |usage| usage.files);
        let mut action = None;
        ui.add_space(STORAGE_PADDING);
        egui::Frame::new()
            .fill(theme::error_background())
            .stroke(Stroke::new(1.0, theme::brick()))
            .inner_margin(Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new(t!("project-settings-empty-trash-confirm", files = files))
                        .strong(),
                );
                ui.add_space(2.0);
                ui.label(
                    RichText::new(t!("project-settings-empty-trash-warning"))
                        .color(theme::text_dim()),
                );
                ui.add_space(10.0);
                egui::Sides::new().show(
                    ui,
                    |_| {},
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if ui.add(primary(&t!("project-settings-delete"))).clicked() {
                            action = Some(SettingsAction::EmptyTrash);
                        }
                        if ui.add(secondary(&t!("cancel"))).clicked() {
                            self.confirm_empty = false;
                        }
                    },
                );
            });
        ui.add_space(STORAGE_PADDING);
        action
    }

    /// Cancel and Save. Save is offered once the name or frame rate changed.
    fn footer(&mut self, ui: &mut egui::Ui) -> Option<SettingsAction> {
        let name = self.name.trim();
        let changed = name != self.current_name || self.frame_rate != self.current_rate;
        let valid = !name.is_empty();
        let mut action = None;
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let enter = !self.confirm_empty && ui.input(|i| i.key_pressed(Key::Enter));
            let save = ui.add_enabled(changed && valid, primary(&t!("project-settings-save")));
            if save.clicked() || (enter && changed && valid) {
                action = Some(SettingsAction::Save {
                    name: name.to_owned(),
                    frame_rate: self.frame_rate,
                });
            }
            if ui.add(secondary(&t!("cancel"))).clicked() {
                action = Some(SettingsAction::Cancel);
            }
            if !valid {
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.label(RichText::new(t!("dialog-error-no-name")).color(theme::brick_hover()));
                });
            }
        });
        action
    }
}

/// A section heading above a card.
pub(crate) fn section(ui: &mut egui::Ui, title: &str) {
    ui.add_space(16.0);
    ui.label(crate::direct::section_title(title));
    ui.add_space(6.0);
}

/// A note under a group of settings.
pub(crate) fn explanation(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).size(12.0).color(theme::text_dim()));
}

/// A flat bordered panel holding settings rows.
pub(crate) fn card(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(theme::background())
        .stroke(Stroke::new(1.0, theme::border()))
        .inner_margin(Margin::symmetric(CARD_MARGIN, 0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            content(ui);
        });
}

/// A label on the left and its control filling the rest of the row.
pub(crate) fn row(ui: &mut egui::Ui, label: &str, control: impl FnOnce(&mut egui::Ui)) {
    ui.allocate_ui_with_layout(
        Vec2::new(ui.available_width(), ROW_HEIGHT + 14.0),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.set_min_height(ROW_HEIGHT + 14.0);
            ui.allocate_ui_with_layout(
                Vec2::new(LABEL_WIDTH, ROW_HEIGHT),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.set_width(LABEL_WIDTH);
                    ui.label(RichText::new(label).color(theme::text_dim()));
                },
            );
            control(ui);
        },
    );
}

/// What a folder holds beside its icon, with the action that empties it at
/// the right. Returns whether the action was clicked. The action is
/// disabled while the folder is empty, and shown in the accent color when
/// it deletes for good. The icon dims while there is nothing in the folder.
fn storage_row(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    usage: &Result<Usage, String>,
    button: &str,
    destructive: bool,
) -> bool {
    let empty = matches!(usage, Ok(usage) if usage.files == 0);
    let detail = match usage {
        Ok(_) if empty => t!("project-settings-usage-empty"),
        Ok(usage) => t!(
            "project-settings-usage",
            files = usage.files,
            size = format_size(usage.bytes)
        ),
        Err(e) => t!("project-settings-usage-unknown", error = e.as_str()),
    };
    let mut clicked = false;
    ui.add_space(STORAGE_PADDING);
    egui::Sides::new().height(TILE).show(
        ui,
        |ui| {
            ui.spacing_mut().item_spacing.x = TILE_GAP;
            let (tile, _) = ui.allocate_exact_size(Vec2::splat(TILE), Sense::hover());
            let painter = ui.painter();
            painter.rect_filled(tile, CornerRadius::same(4), theme::surface());
            let color = if empty {
                theme::text_dim()
            } else {
                theme::text()
            };
            icon.paint(painter, tile.shrink(TILE / 4.0), color);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(RichText::new(label).strong());
                ui.add_space(3.0);
                ui.label(
                    RichText::new(detail)
                        .size(NOTE_SIZE)
                        .color(theme::text_dim()),
                );
            });
        },
        |ui| {
            clicked = if destructive {
                theme::destructive_button(ui, button, STORAGE_BUTTON, !empty).clicked()
            } else {
                ui.add_enabled(!empty, egui::Button::new(button).min_size(STORAGE_BUTTON))
                    .clicked()
            };
        },
    );
    ui.add_space(STORAGE_PADDING);
    clicked
}

/// The scenes, shots, and takes in the trash, each with the action that
/// puts it back (P19). One that cannot be put back says why on hover.
fn removed_list(
    ui: &mut egui::Ui,
    removed: &[Removed],
    covers: &mut Images,
) -> Option<SettingsAction> {
    let now = crate::settings::now();
    let mut action = None;
    card(ui, |ui| {
        egui::ScrollArea::vertical()
            .max_height(REMOVED_HEIGHT)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for (i, item) in removed.iter().enumerate() {
                    if i > 0 {
                        divider(ui);
                    }
                    if removed_row(ui, item, covers, now) {
                        action = Some(SettingsAction::Restore(item.clone()));
                    }
                }
            });
    });
    ui.add_space(6.0);
    ui.label(
        RichText::new(t!("project-settings-removed-note"))
            .size(NOTE_SIZE)
            .color(theme::text_dim()),
    );
    action
}

/// A removed scene, shot, or take: a picture of what it holds, its name,
/// where it was, how many frames it has and when it was removed, and
/// Restore. Returns whether Restore was clicked.
fn removed_row(ui: &mut egui::Ui, item: &Removed, covers: &mut Images, now: u64) -> bool {
    let when = crate::picker::opened_text(now, item.removed_at / 1000);
    let (name, detail) = removed_text(&item.kind, &item.preview, &when);
    let mut clicked = false;
    ui.add_space(8.0);
    // The text gets what the picture and Restore leave, cut short to fit,
    // so a long scene name never widens the dialog.
    let text_width =
        (ui.available_width() - REMOVED_COVER.x - RESTORE_BUTTON.x - 2.0 * TILE_GAP).max(0.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = TILE_GAP;
        removed_cover(ui, &item.preview, covers);
        ui.allocate_ui_with_layout(
            Vec2::new(text_width, REMOVED_COVER.y),
            Layout::top_down(Align::Min),
            |ui| {
                ui.set_width(text_width);
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.add(egui::Label::new(RichText::new(name).strong()).truncate());
                ui.add_space(3.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(detail)
                            .size(NOTE_SIZE)
                            .color(theme::text_dim()),
                    )
                    .truncate(),
                );
            },
        );
        let button = egui::Button::new(t!("project-settings-restore")).min_size(RESTORE_BUTTON);
        let response = ui.add_enabled(item.blocked.is_none(), button);
        clicked = match &item.blocked {
            Some(reason) => {
                response.on_disabled_hover_text(reason);
                false
            }
            None => response
                .on_hover_text(t!("project-settings-restore-hint"))
                .clicked(),
        };
    });
    ui.add_space(8.0);
    clicked
}

/// The last frame a removed scene, shot, or take holds, cropped to fill
/// its tile as the project picker shows a cover (P2), and larger on hover.
/// One with no frames shows a film strip in its place.
fn removed_cover(ui: &mut egui::Ui, preview: &RemovedPreview, covers: &mut Images) {
    let (rect, response) = ui.allocate_exact_size(REMOVED_COVER, Sense::hover());
    ui.painter().rect_filled(rect, 0.0, theme::surface());
    let texture = preview
        .cover
        .as_ref()
        .and_then(|path| match covers.thumbnail(ui.ctx(), path) {
            Image::Ready(texture) => Some(texture.clone()),
            Image::Loading | Image::Failed(_) => None,
        });
    match &texture {
        Some(texture) => {
            let uv = cropped_uv(texture.resolution_vec2(), rect.size());
            egui::Image::new((texture.id(), rect.size()))
                .uv(uv)
                .paint_at(ui, rect);
        }
        None => {
            let icon = Rect::from_center_size(rect.center(), Vec2::splat(rect.height() * 0.5));
            Icon::Film.paint(ui.painter(), icon, theme::text_dim().gamma_multiply(0.6));
        }
    }
    ui.painter().rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0, theme::border()),
        StrokeKind::Inside,
    );
    // On hover, the picture at the size it was taken, once it is read, and
    // the small one meanwhile.
    if let (Some(small), Some(path)) = (texture, &preview.cover) {
        response.on_hover_ui(|ui| {
            let texture = match covers.full(ui.ctx(), path) {
                Image::Ready(full) => full.clone(),
                Image::Loading | Image::Failed(_) => small,
            };
            let size = texture.resolution_vec2();
            let height = REMOVED_COVER_LARGE * size.y / size.x.max(1.0);
            ui.add(egui::Image::new((
                texture.id(),
                Vec2::new(REMOVED_COVER_LARGE, height),
            )));
        });
    }
}

/// The name of a removed scene, shot, or take, and where it was, how many
/// frames it holds, and `when` it was removed.
fn removed_text(kind: &RemovedKind, preview: &RemovedPreview, when: &str) -> (String, String) {
    let frames = if preview.frames == 0 {
        t!("no-frames")
    } else {
        t!("count-frames", count = preview.frames)
    };
    let frames = frames.as_str();
    match kind {
        RemovedKind::Scene { name } => (
            name.clone(),
            t!(
                "project-settings-removed-scene",
                frames = frames,
                when = when
            ),
        ),
        RemovedKind::Shot { scene, name } => (
            name.clone(),
            t!(
                "project-settings-removed-shot",
                scene = scene.as_str(),
                frames = frames,
                when = when
            ),
        ),
        RemovedKind::Take {
            scene,
            shot,
            number,
        } => (
            t!("take-name", number = *number),
            t!(
                "project-settings-removed-take",
                scene = scene.as_str(),
                shot = shot.as_str(),
                frames = frames,
                when = when
            ),
        ),
    }
}

/// Where the project is kept, beside a folder, cut short to fit and shown
/// in full on hover.
fn location(ui: &mut egui::Ui, path: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(LOCATION_ICON), Sense::hover());
        Icon::Folder.paint(ui.painter(), rect, theme::text_dim());
        ui.add(
            egui::Label::new(RichText::new(path).size(NOTE_SIZE).color(theme::text_dim()))
                .truncate(),
        )
        .on_hover_text(path);
    });
}

/// A thin line between the rows of a card, edge to edge.
pub(crate) fn divider(ui: &mut egui::Ui) {
    let rect = ui.available_rect_before_wrap();
    let margin = f32::from(CARD_MARGIN);
    ui.painter().hline(
        (rect.left() - margin)..=(rect.right() + margin),
        rect.top(),
        Stroke::new(1.0, theme::border()),
    );
    ui.add_space(1.0);
}

/// The brick red button that confirms a dialog (U2).
pub(crate) fn primary(label: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(label).strong().color(theme::on_brick()))
        .fill(theme::brick())
        .min_size(Vec2::new(110.0, 30.0))
}

/// A dialog asking before something is removed: `true` once its `button` is
/// pressed, and `false` once it is canceled or closed.
pub(crate) fn confirm_removal(
    ctx: &egui::Context,
    id: &'static str,
    title: &str,
    detail: &str,
    button: String,
    button_width: f32,
) -> Option<bool> {
    let frame = egui::Frame::window(&ctx.global_style()).inner_margin(egui::Margin::same(22));
    let modal = egui::Modal::new(egui::Id::unique(id))
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_width(420.0);
            ui.label(RichText::new(title).size(17.0).strong());
            ui.add_space(10.0);
            ui.label(dim(detail));
            ui.add_space(18.0);
            let mut answer = None;
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let size = Vec2::new(button_width, 30.0);
                if theme::destructive_button(ui, button, size, true).clicked() {
                    answer = Some(true);
                }
                if ui.add(secondary(&t!("cancel"))).clicked() {
                    answer = Some(false);
                }
            });
            answer
        });
    modal
        .inner
        .or_else(|| modal.should_close().then_some(false))
}

pub(crate) fn secondary(label: &str) -> egui::Button<'static> {
    egui::Button::new(label.to_owned()).min_size(Vec2::new(90.0, 30.0))
}

pub(crate) fn fps_label(rate: FrameRate) -> String {
    t!("fps", fps = rate.fps())
}

/// A size in bytes in the largest unit that keeps it at one or more, with
/// one decimal place above bytes.
fn format_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    let value = bytes as f64;
    if value < KB {
        t!("size-bytes", size = bytes)
    } else if value < KB * KB {
        t!("size-kb", size = format!("{:.1}", value / KB))
    } else if value < KB * KB * KB {
        t!("size-mb", size = format!("{:.1}", value / (KB * KB)))
    } else {
        t!("size-gb", size = format!("{:.1}", value / (KB * KB * KB)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_test::{click, named};
    use eframe::egui::{Pos2, Rect};

    fn context() -> egui::Context {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        ctx
    }

    fn pass(
        ctx: &egui::Context,
        dialog: &mut ProjectSettingsDialog,
        time: f64,
        events: Vec<egui::Event>,
    ) -> (Option<SettingsAction>, egui::FullOutput) {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 1000.0))),
            time: Some(time),
            events,
            ..Default::default()
        };
        let mut action = None;
        let mut output = ctx.run_ui(input, |ui| action = dialog.show(ui.ctx()));
        output.textures_delta.clear();
        (action, output)
    }

    #[test]
    fn a_removed_scene_is_listed_and_put_back_with_restore() {
        let dir = tempfile::tempdir().unwrap();
        let mut project =
            Project::create(&dir.path().join("Film"), "Film", FrameRate::default()).unwrap();
        let scene = project.add_scene("Opening").unwrap();
        let shot = project.add_shot(scene, "Wide").unwrap();
        project.add_shot(scene, "Close").unwrap();
        project.remove_shot(shot).unwrap();
        project.remove_scene(scene).unwrap();
        let mut dialog = ProjectSettingsDialog::new(&project);
        let ctx = context();
        // The modal and its list take a few passes to settle on a size.
        for time in [0.0, 0.05, 0.1] {
            pass(&ctx, &mut dialog, time, Vec::new());
        }
        let (_, shown) = pass(&ctx, &mut dialog, 0.15, Vec::new());
        // The scene, newest, comes first. Its shot cannot go back without it.
        let mut restores: Vec<_> = crate::ui_test::drawn(&ctx, &shown)
            .into_iter()
            .filter(|d| d.name == t!("project-settings-restore"))
            .collect();
        restores.sort_by(|a, b| a.rect.top().total_cmp(&b.rect.top()));
        assert_eq!(restores.len(), 2);
        assert!(!restores[0].disabled);
        assert!(restores[1].disabled);
        let mut picked = None;
        for (i, events) in click(restores[0].rect.center()).into_iter().enumerate() {
            picked = pass(&ctx, &mut dialog, 1.0 + 0.1 * i as f64, events)
                .0
                .or(picked);
        }
        let Some(SettingsAction::Restore(removed)) = picked else {
            panic!("Restore was not picked");
        };
        project.restore(&removed).unwrap();
        dialog.measure(&project);
        assert_eq!(project.scenes()[0].name(), "Opening");
        // With its scene back, the shot can be put back too.
        let (_, shown) = pass(&ctx, &mut dialog, 2.0, Vec::new());
        assert!(!named(&ctx, &shown, &t!("project-settings-restore")).disabled);
    }

    #[test]
    fn says_what_was_removed_and_where_it_was() {
        let take = RemovedKind::Take {
            scene: "Opening".to_owned(),
            shot: "Wide".to_owned(),
            number: 2,
        };
        let preview = RemovedPreview {
            frames: 12,
            cover: None,
        };
        let (name, detail) = removed_text(&take, &preview, "Yesterday");
        assert_eq!(name, t!("take-name", number = 2u32));
        let frames = t!("count-frames", count = 12usize);
        assert_eq!(
            detail,
            t!(
                "project-settings-removed-take",
                scene = "Opening",
                shot = "Wide",
                frames = frames.as_str(),
                when = "Yesterday"
            )
        );
        // A take with no frames says so.
        let empty = RemovedPreview::default();
        let no_frames = t!("no-frames");
        assert!(
            removed_text(&take, &empty, "Yesterday")
                .1
                .contains(&no_frames)
        );
    }

    #[test]
    fn sizes_use_the_largest_unit() {
        assert_eq!(format_size(0), t!("size-bytes", size = 0));
        assert_eq!(format_size(1023), t!("size-bytes", size = 1023));
        assert_eq!(format_size(1536), t!("size-kb", size = "1.5"));
        assert_eq!(format_size(5 * 1024 * 1024), t!("size-mb", size = "5.0"));
        assert_eq!(
            format_size(3 * 1024 * 1024 * 1024 / 2),
            t!("size-gb", size = "1.5")
        );
    }
}
