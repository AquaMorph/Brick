//! The dialog that asks for a project name and location, used by New
//! Project (P3, F3) and Save Project As (F6). It opens on a brick red card,
//! as About Brick and the project picker do (F16, P2): the name is typed on
//! it, along a line Buddy stands on, and Buddy hops at the project's frame
//! rate, so picking a rate shows how smoothly the film will move.

use std::path::{MAIN_SEPARATOR, Path, PathBuf};

use eframe::egui::{
    self, Align, Color32, FontId, Key, Layout, Margin, Pos2, Rect, RichText, Sense, Stroke,
    StrokeKind, UiBuilder, Vec2,
    text::{LayoutJob, TextFormat},
};

use crate::controls::{Icon, ToolButton, segmented};
use crate::file_dialog;
use crate::picker::display_path;
use crate::project_settings::{fps_label, primary, secondary};
use crate::{theme, title_card};
use brick_project::{FrameRate, MAX_NAME_LEN, project_dir_name};

pub(crate) const WIDTH: f32 = 520.0;
/// Space between the dialog's edges and what it holds, as other dialogs
/// leave.
pub(crate) const MARGIN: i8 = 22;
/// Size of the captions over the name and the fields.
pub(crate) const CAPTION_SIZE: f32 = 11.0;
/// Size of the name typed on the card.
const NAME_SIZE: f32 = 26.0;
/// Space above the caption on the card.
const CARD_TOP: f32 = 22.0;
/// Space between the caption and the name.
const CAPTION_GAP: f32 = 8.0;
/// Space between the name and the line it is typed on.
const LINE_GAP: f32 = 6.0;
/// Space below the line.
const CARD_BOTTOM: f32 = 22.0;
/// How tall Buddy stands on the line.
const BUDDY_HEIGHT: f32 = 58.0;
/// Space between the end of the name and Buddy.
const BUDDY_GAP: f32 = 20.0;
const FIELD_HEIGHT: f32 = 36.0;
/// Space between the edge of the location field and its folder icon and
/// Browse button.
const FIELD_PADDING: f32 = 10.0;
const FIELD_ICON_SIZE: f32 = 16.0;
/// Width of the Browse button, as Settings gives it (F22).
const BROWSE_WIDTH: f32 = 90.0;
/// Size of the text under the fields.
pub(crate) const NOTE_SIZE: f32 = 12.0;
/// Space between the location and the frame rate.
pub(crate) const SECTION_GAP: f32 = 20.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogKind {
    New,
    SaveAs,
}

#[derive(Debug, PartialEq, Eq)]
pub enum DialogResult {
    /// Create or copy the project into `dest`, a folder that does not exist
    /// yet.
    Submit {
        dest: PathBuf,
        name: String,
        frame_rate: FrameRate,
    },
    Cancel,
}

pub struct ProjectDialog {
    kind: DialogKind,
    name: String,
    location: String,
    frame_rate: FrameRate,
    /// Whether the dialog has been shown, and so given the name the focus.
    shown: bool,
    error: Option<String>,
    /// The system's dialog for choosing the location, while it is open.
    browsing: Option<file_dialog::Pending<PathBuf>>,
}

/// Why the project cannot be written where the dialog says.
#[derive(Debug, Clone, PartialEq, Eq)]
enum DestError {
    NoName,
    NoLocation,
    RelativeLocation,
    /// The folder the project would be written to, which already exists
    /// (F7).
    Exists(PathBuf),
}

impl DestError {
    fn message(&self) -> String {
        match self {
            DestError::NoName => t!("dialog-error-no-name"),
            DestError::NoLocation => t!("dialog-error-no-location"),
            DestError::RelativeLocation => t!("dialog-error-relative-location"),
            DestError::Exists(dest) => t!("dialog-error-exists", path = display_path(dest)),
        }
    }
}

impl ProjectDialog {
    /// `frame_rate` is where the frame rate starts, the one picked in
    /// Settings for a new project (P3, F24), or the project's own for a copy.
    pub fn new(
        kind: DialogKind,
        name: &str,
        location: Option<&Path>,
        frame_rate: FrameRate,
    ) -> Self {
        Self {
            kind,
            name: name.to_owned(),
            location: location.map_or_else(String::new, |p| p.display().to_string()),
            frame_rate,
            shown: false,
            error: None,
            browsing: None,
        }
    }

    pub fn kind(&self) -> DialogKind {
        self.kind
    }

    /// Shows an error inside the dialog, for example when creating the
    /// project failed.
    pub fn set_error(&mut self, error: String) {
        self.error = Some(error);
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Option<DialogResult> {
        if let Some(folder) = file_dialog::take(&mut self.browsing) {
            self.location = folder.display().to_string();
            self.error = None;
        }
        let mut result = None;
        let modal = egui::Modal::new(egui::Id::unique("project_dialog"))
            .frame(title_card::frame(ctx))
            .show(ctx, |ui| {
                ui.set_width(WIDTH);
                ui.spacing_mut().item_spacing.y = 0.0;
                self.card(ui);
                egui::Frame::new()
                    .inner_margin(Margin::same(MARGIN))
                    .show(ui, |ui| result = self.body(ui));
            });
        if result.is_none() && modal.should_close() {
            result = Some(DialogResult::Cancel);
        }
        result
    }

    /// The brick red card across the top, with the dialog's title over the
    /// name and Buddy hopping at the frame rate.
    fn card(&mut self, ui: &mut egui::Ui) {
        let title = match self.kind {
            DialogKind::New => t!("dialog-new-title"),
            DialogKind::SaveAs => t!("dialog-save-as-title"),
        };
        let id = egui::Id::unique("project_dialog_buddy");
        // Typed in at once, even with the focus on the button that opened
        // the dialog, and again whenever nothing else has it.
        let first = !std::mem::replace(&mut self.shown, true);
        let focus = |ui: &egui::Ui| first || ui.memory(|m| m.focused().is_none());
        if name_card(ui, &title, &mut self.name, self.frame_rate, id, focus).changed() {
            self.error = None;
        }
    }

    /// What is below the card: the location, where the project will be
    /// written, the frame rate for a new project, and the buttons. Returns
    /// what the user picked.
    fn body(&mut self, ui: &mut egui::Ui) -> Option<DialogResult> {
        if self.kind == DialogKind::SaveAs {
            ui.label(
                RichText::new(t!("dialog-save-as-explanation"))
                    .size(NOTE_SIZE)
                    .color(theme::text_dim()),
            );
            ui.add_space(SECTION_GAP);
        }
        caption(ui, &t!("project-location"));
        self.location_field(ui);
        ui.add_space(8.0);
        let dest = self.dest();
        destination(ui, &dest, self.location.trim());

        if self.kind == DialogKind::New {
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
        }

        if let Some(error) = &self.error {
            ui.add_space(14.0);
            ui.label(RichText::new(error).color(theme::brick_hover()));
        }

        ui.add_space(24.0);
        let mut result = None;
        let confirm = match self.kind {
            DialogKind::New => t!("dialog-new-confirm"),
            DialogKind::SaveAs => t!("dialog-save-as-confirm"),
        };
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            // Offered once the name and location say where the project goes.
            let ready = dest.is_ok();
            let enter = ui.input(|i| i.key_pressed(Key::Enter));
            let submit = ui.add_enabled(ready, primary(&confirm));
            if let Ok(dest) = dest
                && (submit.clicked() || enter)
            {
                result = Some(DialogResult::Submit {
                    dest,
                    name: self.name.trim().to_owned(),
                    frame_rate: self.frame_rate,
                });
            }
            if ui.add(secondary(&t!("cancel"))).clicked() {
                result = Some(DialogResult::Cancel);
            }
        });
        result
    }

    /// The folder the project is written in, typed or picked with Browse,
    /// in one bordered field with a folder at its left.
    fn location_field(&mut self, ui: &mut egui::Ui) {
        let size = Vec2::new(ui.available_width(), FIELD_HEIGHT);
        let (field, _) = ui.allocate_exact_size(size, Sense::hover());
        ui.painter().rect_filled(field, 0.0, theme::background());
        let icon = Rect::from_center_size(
            Pos2::new(
                field.left() + FIELD_PADDING + FIELD_ICON_SIZE / 2.0,
                field.center().y,
            ),
            Vec2::splat(FIELD_ICON_SIZE),
        );
        Icon::Folder.paint(ui.painter(), icon, theme::text_dim());

        let inside = Rect::from_min_max(
            Pos2::new(icon.right() + FIELD_PADDING, field.top()),
            Pos2::new(field.right() - 4.0, field.bottom()),
        );
        let mut row = ui.new_child(
            UiBuilder::new()
                .max_rect(inside)
                .layout(Layout::left_to_right(Align::Center)),
        );
        row.spacing_mut().item_spacing.x = FIELD_PADDING;
        let edit = row.add(
            egui::TextEdit::singleline(&mut self.location)
                .frame(egui::Frame::NONE)
                .margin(Margin::ZERO)
                .align(egui::Align2::LEFT_CENTER)
                .desired_width(row.available_width() - BROWSE_WIDTH - FIELD_PADDING),
        );
        accessible_name(&row, &edit, &t!("project-location"));
        if edit.changed() {
            self.error = None;
        }
        let browse = row.add(ToolButton::text(t!("dialog-browse")).min_width(BROWSE_WIDTH));
        if browse.clicked() && self.browsing.is_none() {
            let mut picker = rfd::AsyncFileDialog::new().set_title(t!("dialog-choose-location"));
            if Path::new(self.location.trim()).is_dir() {
                picker = picker.set_directory(self.location.trim());
            }
            self.browsing = Some(file_dialog::pick_folder(row.ctx(), picker));
        }
        row.painter().vline(
            browse.rect.left() - FIELD_PADDING / 2.0,
            browse.rect.y_range().shrink(4.0),
            Stroke::new(1.0, theme::border()),
        );
        // Outlined in the accent while it is typed in, as a field is.
        let outline = if edit.has_focus() {
            theme::brick_hover()
        } else {
            theme::border()
        };
        ui.painter()
            .rect_stroke(field, 0.0, Stroke::new(1.0, outline), StrokeKind::Inside);
    }

    /// The folder the project will be written to: the name inside the
    /// location. It must not exist yet (F7).
    fn dest(&self) -> Result<PathBuf, DestError> {
        let name = self.name.trim();
        let location = Path::new(self.location.trim());
        if location.as_os_str().is_empty() {
            return Err(DestError::NoLocation);
        }
        if !location.is_absolute() {
            return Err(DestError::RelativeLocation);
        }
        if name.is_empty() {
            return Err(DestError::NoName);
        }
        let dest = location.join(project_dir_name(name));
        if dest.exists() {
            return Err(DestError::Exists(dest));
        }
        Ok(dest)
    }
}

/// The brick red card across the top of a dialog drawn with
/// [`title_card::frame`]: `caption` over a field with text of `text_size`,
/// which `add_field` adds, on a line that runs on under Buddy's feet, and
/// Buddy hopping at `fps`, its hop kept under `id`. Returns the field's
/// response.
pub(crate) fn field_card(
    ui: &mut egui::Ui,
    caption: &str,
    text_size: f32,
    fps: u32,
    id: egui::Id,
    add_field: impl FnOnce(&mut egui::Ui) -> egui::Response,
) -> egui::Response {
    let row = |ui: &mut egui::Ui, size: f32| {
        ui.fonts_mut(|fonts| fonts.row_height(&FontId::proportional(size)))
    };
    let caption_height = row(ui, CAPTION_SIZE);
    let text_height = row(ui, text_size);
    let height = CARD_TOP + caption_height + CAPTION_GAP + text_height + LINE_GAP + CARD_BOTTOM;
    let (card, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    title_card::paint_band(ui, card);

    let margin = f32::from(MARGIN);
    let line_y = card.bottom() - CARD_BOTTOM;
    let buddy = title_card::buddy_size(BUDDY_HEIGHT);
    let buddy_left = card.right() - margin - buddy.x;
    let ink = theme::on_brick();

    // The line, across the card from the field to under Buddy.
    let line = Rect::from_min_max(
        Pos2::new(card.left() + margin, line_y),
        Pos2::new(card.right() - margin, line_y + 1.0),
    );
    ui.painter()
        .rect_filled(line, 0.0, ink.gamma_multiply(0.45));

    let text = Rect::from_min_max(
        Pos2::new(card.left() + margin, card.top() + CARD_TOP),
        Pos2::new(buddy_left - BUDDY_GAP, line_y - LINE_GAP),
    );
    let mut ui_text = ui.new_child(
        UiBuilder::new()
            .max_rect(text)
            .layout(Layout::top_down(Align::Min)),
    );
    let ui = &mut ui_text;
    ui.spacing_mut().item_spacing.y = 0.0;
    // Light gray on the brick red, as all text on it is (docs/branding.md).
    let visuals = ui.visuals_mut();
    visuals.override_text_color = Some(ink);
    visuals.weak_text_color = Some(ink.gamma_multiply(0.55));
    visuals.text_cursor.stroke.color = ink;
    visuals.selection.bg_fill = Color32::from_black_alpha(90);
    ui.add(
        egui::Label::new(
            RichText::new(caption.to_uppercase())
                .size(CAPTION_SIZE)
                .strong()
                .color(ink.gamma_multiply(0.8)),
        )
        .selectable(false),
    );
    ui.add_space(CAPTION_GAP);
    let field = add_field(ui);
    // The line brightens under the field while it is typed in.
    if field.has_focus() {
        let under = Rect::from_min_max(
            Pos2::new(line.left(), line_y - 0.5),
            Pos2::new(text.right(), line_y + 1.5),
        );
        ui.painter().rect_filled(under, 0.0, ink);
    }

    let feet = Pos2::new(buddy_left, line_y - buddy.y);
    title_card::buddy(ui, id, feet, BUDDY_HEIGHT, f64::from(fps));
    field
}

/// A [`field_card`] for a project's name. The name takes the focus when
/// `focus`, asked once the name is in place, says so. Project Settings opens
/// on it too (F20).
pub(crate) fn name_card(
    ui: &mut egui::Ui,
    caption: &str,
    name: &mut String,
    frame_rate: FrameRate,
    id: egui::Id,
    focus: impl FnOnce(&egui::Ui) -> bool,
) -> egui::Response {
    field_card(ui, caption, NAME_SIZE, frame_rate.fps(), id, |ui| {
        let field = ui.add(
            egui::TextEdit::singleline(name)
                .frame(egui::Frame::NONE)
                .margin(Margin::ZERO)
                .font(FontId::proportional(NAME_SIZE))
                .hint_text(RichText::new(t!("dialog-name-hint")).size(NAME_SIZE))
                .char_limit(MAX_NAME_LEN)
                .desired_width(f32::INFINITY),
        );
        accessible_name(ui, &field, &t!("name"));
        if focus(ui) {
            field.request_focus();
        }
        field
    })
}

/// Tells screen readers the name of a field whose caption is drawn apart
/// from it.
pub(crate) fn accessible_name(ui: &egui::Ui, field: &egui::Response, name: &str) {
    ui.ctx()
        .accesskit_node_builder(field.id, |node| node.set_label(name));
}

/// A small caption over a field, as the sections of other dialogs have.
pub(crate) fn caption(ui: &mut egui::Ui, text: &str) {
    ui.label(
        RichText::new(text.to_uppercase())
            .size(CAPTION_SIZE)
            .color(theme::text_dim())
            .strong(),
    );
    ui.add_space(6.0);
}

/// Where the project will be written, the new folder's name standing out
/// from the location it is made in, or why it cannot be. Before a name is
/// typed, the name's place is held by an ellipsis.
fn destination(ui: &mut egui::Ui, dest: &Result<PathBuf, DestError>, location: &str) {
    let folder = match dest {
        Ok(dest) => display_path(dest),
        Err(DestError::NoName) => {
            let location = display_path(Path::new(location));
            let location = location.trim_end_matches(MAIN_SEPARATOR);
            format!("{location}{MAIN_SEPARATOR}…")
        }
        Err(error) => {
            ui.label(
                RichText::new(error.message())
                    .size(NOTE_SIZE)
                    .color(theme::brick_hover()),
            );
            return;
        }
    };
    let text = t!("dialog-project-folder", path = folder.as_str());
    // The folder's own name, found where the translation placed the path.
    let name = text.rfind(&folder).map(|at| {
        let start = folder.rfind(MAIN_SEPARATOR).map_or(0, |sep| sep + 1);
        at + start..at + folder.len()
    });
    let font = FontId::proportional(NOTE_SIZE);
    let mut job = LayoutJob::default();
    let mut add = |range: std::ops::Range<usize>, color: Color32| {
        job.append(&text[range], 0.0, TextFormat::simple(font.clone(), color));
    };
    match name {
        Some(name) if dest.is_ok() => {
            add(0..name.start, theme::text_dim());
            add(name.clone(), theme::text());
            add(name.end..text.len(), theme::text_dim());
        }
        _ => add(0..text.len(), theme::text_dim()),
    }
    ui.label(job);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_test::{click, named};

    /// A context that tells screen readers what it draws, as the tests find
    /// widgets by their names.
    fn context() -> egui::Context {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        ctx
    }

    /// Shows `dialog` in a window of the smallest size (U4) at `time`, with
    /// the events given. Returns what the user picked, and the output to find
    /// widgets in.
    fn pass(
        ctx: &egui::Context,
        dialog: &mut ProjectDialog,
        time: f64,
        events: Vec<egui::Event>,
    ) -> (Option<DialogResult>, egui::FullOutput) {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 720.0))),
            time: Some(time),
            events,
            ..Default::default()
        };
        let mut picked = None;
        let mut output = ctx.run_ui(input, |ui| picked = dialog.show(ui.ctx()));
        // No renderer takes the textures.
        output.textures_delta.clear();
        (picked, output)
    }

    fn painted(output: &egui::FullOutput, text: &str) -> bool {
        output.shapes.iter().any(|clipped| {
            matches!(&clipped.shape, egui::Shape::Text(shape) if shape.galley.text() == text)
        })
    }

    fn typed(text: &str) -> Vec<egui::Event> {
        vec![egui::Event::Text(text.to_owned())]
    }

    fn enter() -> Vec<egui::Event> {
        vec![egui::Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }]
    }

    fn new_dialog(location: &Path) -> ProjectDialog {
        let rate = FrameRate::try_from(24).unwrap();
        ProjectDialog::new(DialogKind::New, "", Some(location), rate)
    }

    #[test]
    fn creates_the_project_named_in_the_location() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = context();
        let mut dialog = new_dialog(dir.path());
        // The name is typed in at once, as it has the focus.
        pass(&ctx, &mut dialog, 0.0, Vec::new());
        let (_, shown) = pass(&ctx, &mut dialog, 0.1, typed("Moon Rabbit"));
        // Screen readers are told what each field is for.
        named(&ctx, &shown, &t!("name"));
        named(&ctx, &shown, &t!("project-location"));
        let (picked, _) = pass(&ctx, &mut dialog, 0.2, enter());
        assert_eq!(
            picked,
            Some(DialogResult::Submit {
                dest: dir.path().join("Moon_Rabbit"),
                name: "Moon Rabbit".to_owned(),
                frame_rate: FrameRate::try_from(24).unwrap(),
            })
        );
    }

    #[test]
    fn shows_the_folder_it_will_make() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = context();
        let mut dialog = new_dialog(dir.path());
        pass(&ctx, &mut dialog, 0.0, Vec::new());
        let (_, shown) = pass(&ctx, &mut dialog, 0.1, typed("Moon Rabbit"));
        let folder = display_path(&dir.path().join("Moon_Rabbit"));
        assert!(painted(&shown, &t!("dialog-project-folder", path = folder)));
    }

    #[test]
    fn is_not_submitted_without_a_name_or_over_a_folder() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("Moon_Rabbit")).unwrap();
        let ctx = context();
        let mut dialog = new_dialog(dir.path());
        pass(&ctx, &mut dialog, 0.0, Vec::new());
        assert_eq!(pass(&ctx, &mut dialog, 0.1, enter()).0, None);

        // A folder already there is pointed out as the name is typed.
        let (_, shown) = pass(&ctx, &mut dialog, 0.2, typed("Moon Rabbit"));
        let exists = DestError::Exists(dir.path().join("Moon_Rabbit")).message();
        assert!(painted(&shown, &exists));
        assert_eq!(pass(&ctx, &mut dialog, 0.3, enter()).0, None);
    }

    #[test]
    fn buddy_hops_at_the_frame_rate_picked() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = context();
        let mut dialog = new_dialog(dir.path());
        // The dialog is sized in its first pass and shown in the next.
        pass(&ctx, &mut dialog, 0.0, Vec::new());
        let (_, shown) = pass(&ctx, &mut dialog, 0.1, Vec::new());
        let id = egui::Id::unique("project_dialog_buddy");
        let (_, rate) = title_card::hop_of(&ctx, id).expect("Buddy is shown");
        assert_eq!(rate, 24.0);

        let twelve = named(&ctx, &shown, &t!("fps", fps = 12));
        let mut time = 2.0;
        for events in click(twelve.rect.center()) {
            time += 0.1;
            pass(&ctx, &mut dialog, time, events);
        }
        // Buddy hops from the start in the pass after the rate is picked.
        pass(&ctx, &mut dialog, time + 0.1, Vec::new());
        let (start, rate) = title_card::hop_of(&ctx, id).unwrap();
        assert_eq!((start, rate), (time + 0.1, 12.0));

        pass(&ctx, &mut dialog, time + 0.2, typed("Moon Rabbit"));
        let (picked, _) = pass(&ctx, &mut dialog, time + 0.3, enter());
        let Some(DialogResult::Submit { frame_rate, .. }) = picked else {
            panic!("not submitted: {picked:?}");
        };
        assert_eq!(frame_rate.fps(), 12);
    }

    #[test]
    fn a_copy_keeps_the_frame_rate() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = context();
        let rate = FrameRate::try_from(15).unwrap();
        let mut dialog =
            ProjectDialog::new(DialogKind::SaveAs, "Film copy", Some(dir.path()), rate);
        pass(&ctx, &mut dialog, 0.0, Vec::new());
        let (_, shown) = pass(&ctx, &mut dialog, 0.1, Vec::new());
        // There is no frame rate to pick.
        let names: Vec<String> = crate::ui_test::drawn(&ctx, &shown)
            .into_iter()
            .map(|drawn| drawn.name)
            .collect();
        assert!(!names.contains(&fps_label(rate)), "{names:?}");
        let (picked, _) = pass(&ctx, &mut dialog, 0.2, enter());
        assert_eq!(
            picked,
            Some(DialogResult::Submit {
                dest: dir.path().join("Film_copy"),
                name: "Film copy".to_owned(),
                frame_rate: rate,
            })
        );
    }
}
