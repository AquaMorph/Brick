//! About Brick (F16): the title card Buddy hops on, a slate below it with
//! the version, license, and repository, and the licenses of the program and
//! of the third party components built into it.

use eframe::egui::{self, Align, Color32, Label, Layout, Margin, RichText, Stroke, Vec2};

use crate::help::{self, BUILT, COMMIT, REPOSITORY, VERSION};
use crate::project_settings::secondary;
use crate::{theme, title_card};

/// Brick's own license (R5).
const LICENSE: &str = include_str!("../../../LICENSE");
/// The third party components built into the program, one
/// `name<TAB>version<TAB>license` line each. Written by
/// `cargo xtask licenses` (B1).
const THIRD_PARTY: &str = include_str!("../third_party_licenses.tsv");

/// Width of the dialog.
const WIDTH: f32 = 620.0;
/// Space between the dialog's edges and its content below the title card, as
/// other dialogs leave.
const MARGIN: i8 = 22;

/// Size of the text of the slate's fields.
const FIELD_SIZE: f32 = 15.0;
/// Width of the slate's version and license fields. The repository's takes
/// the rest.
const SHORT_FIELD_WIDTH: f32 = 150.0;
/// Space between a rule of the slate and the field after it.
const FIELD_PADDING: i8 = 16;
/// Height of the license and third party list, so switching between them
/// does not resize the dialog.
const LIST_HEIGHT: f32 = 196.0;
/// Width of the third party list's name and version columns. Longer ones
/// wrap at their dashes and dots.
const NAME_WIDTH: f32 = 200.0;
const VERSION_WIDTH: f32 = 90.0;
/// Space between the columns of the third party list.
const COLUMN_GAP: f32 = 16.0;

/// Shows the dialog's content. Returns whether Close was clicked, or why the
/// repository could not be opened when its link was clicked.
pub fn show(ui: &mut egui::Ui) -> Result<bool, String> {
    ui.set_width(WIDTH);
    ui.spacing_mut().item_spacing.y = 0.0;
    title_card::show(ui, "about");
    let link = slate(ui);
    let mut close = false;
    egui::Frame::new()
        .inner_margin(Margin::same(MARGIN))
        .show(ui, |ui| {
            licenses(ui);
            ui.add_space(16.0);
            close = footer(ui);
        });
    link.map(|()| close)
}

/// The slate under the title card: the version, license, and repository,
/// each a small caption over its value, ruled apart as the fields of a
/// clapperboard's slate are. Returns why the repository could not be opened
/// when its link was clicked.
fn slate(ui: &mut egui::Ui) -> Result<(), String> {
    let mut result = Ok(());
    let mut rules = Vec::new();
    let strip = egui::Frame::new()
        .fill(theme::background())
        .inner_margin(Margin::symmetric(0, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let first = SHORT_FIELD_WIDTH + f32::from(MARGIN - FIELD_PADDING);
                field(ui, first, MARGIN, &t!("about-version"), |ui| {
                    ui.label(RichText::new(VERSION).size(FIELD_SIZE));
                    // A development build's commit and build time (B16).
                    for line in [COMMIT, BUILT].into_iter().filter(|s| !s.is_empty()) {
                        ui.label(RichText::new(line).size(11.0).color(theme::text_dim()));
                    }
                });
                rules.push(ui.cursor().left());
                field(
                    ui,
                    SHORT_FIELD_WIDTH,
                    FIELD_PADDING,
                    &t!("about-license"),
                    |ui| {
                        ui.label(RichText::new(env!("CARGO_PKG_LICENSE")).size(FIELD_SIZE));
                    },
                );
                rules.push(ui.cursor().left());
                let rest = ui.available_width();
                field(ui, rest, FIELD_PADDING, &t!("about-source"), |ui| {
                    let shown = RichText::new(REPOSITORY.trim_start_matches("https://"))
                        .size(FIELD_SIZE)
                        // The theme's text color would win over a link's.
                        .color(ui.visuals().hyperlink_color);
                    let link = ui.link(shown);
                    if link.on_hover_text(REPOSITORY).clicked() {
                        result = help::open_external(REPOSITORY).map_err(|e| {
                            t!(
                                "error-open-in-browser",
                                url = REPOSITORY,
                                error = e.to_string()
                            )
                        });
                    }
                });
            });
        });
    let strip = strip.response.rect;
    let rule = Stroke::new(1.0, theme::border());
    for x in rules {
        ui.painter().vline(x, strip.y_range(), rule);
    }
    ui.painter().hline(strip.x_range(), strip.bottom(), rule);
    result
}

/// One field of the slate, `width` wide with `padding` at its left: a small
/// caption over its value.
fn field(
    ui: &mut egui::Ui,
    width: f32,
    padding: i8,
    caption: &str,
    value: impl FnOnce(&mut egui::Ui),
) {
    let layout = Layout::top_down(Align::Min);
    ui.allocate_ui_with_layout(Vec2::new(width, 0.0), layout, |ui| {
        ui.set_width(width);
        egui::Frame::new()
            .inner_margin(Margin {
                left: padding,
                ..Margin::ZERO
            })
            .show(ui, |ui| {
                ui.label(
                    RichText::new(caption.to_uppercase())
                        .size(11.0)
                        .color(theme::text_dim())
                        .strong(),
                );
                ui.add_space(4.0);
                value(ui);
            });
    });
}

/// Close at the right, and beside it the notice the Canon EDSDK asks for
/// wherever its libraries ship (docs/edsdk.md), when it is built in. Returns
/// whether Close was clicked.
fn footer(ui: &mut egui::Ui) -> bool {
    let mut close = false;
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        close = ui.add(secondary(&t!("close"))).clicked();
        if brick_edsdk::AVAILABLE {
            ui.add_space(24.0);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let notice = RichText::new(t!("about-edsdk"))
                    .size(12.0)
                    .color(theme::text_dim());
                ui.add(Label::new(notice).wrap());
            });
        }
    });
    close
}

/// A flat bordered panel, as other dialogs hold their settings in.
fn card(ui: &mut egui::Ui, margin: Margin, content: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(theme::background())
        .stroke(Stroke::new(1.0, theme::border()))
        .inner_margin(margin)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            content(ui);
        });
}

/// Which list the dialog shows below the slate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
enum Section {
    #[default]
    License,
    ThirdParty,
}

/// Brick's license and the licenses of the components built into it, picked
/// with toggles above a list that is as tall either way.
fn licenses(ui: &mut egui::Ui) {
    let id = egui::Id::unique("about_section");
    let mut section: Section = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    ui.horizontal(|ui| {
        let third_party = t!("about-third-party", count = THIRD_PARTY.lines().count());
        for (value, label) in [
            (Section::License, t!("about-license")),
            (Section::ThirdParty, third_party),
        ] {
            if ui.selectable_label(section == value, label).clicked() {
                section = value;
            }
        }
    });
    ui.data_mut(|d| d.insert_temp(id, section));
    ui.add_space(6.0);

    card(ui, Margin::same(12), |ui| {
        // The list's own scroll bar, solid in the theme's colors so it shows
        // that more is below.
        theme::scroll_bars(ui);
        let width = ui.available_width() - theme::SCROLL_BAR_SPACE;
        egui::ScrollArea::vertical()
            .id_salt(("about_list", section))
            .auto_shrink(false)
            .max_height(LIST_HEIGHT)
            .show(ui, |ui| {
                // Long lines wrap rather than widen the dialog.
                ui.set_width(width);
                match section {
                    Section::License => {
                        for (i, paragraph) in paragraphs(LICENSE).into_iter().enumerate() {
                            // The first is the license's name.
                            let text = RichText::new(paragraph);
                            ui.label(if i == 0 { text.size(16.0) } else { text });
                            ui.add_space(8.0);
                        }
                    }
                    Section::ThirdParty => third_party_list(ui),
                }
            });
    });
}

/// Every bundled component's name, version, and license (F16), a row each,
/// every other one shaded. Each column wraps its text, and the license's
/// takes the room the others leave.
fn third_party_list(ui: &mut egui::Ui) {
    let padding = Margin::symmetric(6, 4);
    let license_width =
        ui.available_width() - padding.sum().x - NAME_WIDTH - VERSION_WIDTH - 2.0 * COLUMN_GAP;
    for (i, line) in THIRD_PARTY.lines().enumerate() {
        let shade = if i % 2 == 1 {
            ui.visuals().faint_bg_color
        } else {
            Color32::TRANSPARENT
        };
        egui::Frame::new()
            .fill(shade)
            .inner_margin(padding)
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = COLUMN_GAP;
                    let mut parts = line.split('\t').map(RichText::new);
                    let mut part = || parts.next().unwrap_or_default();
                    cell(ui, NAME_WIDTH, part());
                    cell(ui, VERSION_WIDTH, part().color(theme::text_dim()));
                    cell(ui, license_width, part().color(theme::text_dim()));
                });
            });
    }
}

/// A cell of the third party list, `width` wide, its text wrapped to it.
fn cell(ui: &mut egui::Ui, width: f32, text: RichText) {
    ui.allocate_ui(Vec2::new(width, 0.0), |ui| {
        ui.set_width(width);
        ui.add(Label::new(text).wrap());
    });
}

/// Text hard wrapped into lines, as paragraphs that wrap to the dialog's
/// width instead. Paragraphs are split on blank lines, so CRLF text (as git
/// checks it out on Windows) reflows the same as LF text.
fn paragraphs(text: &str) -> Vec<String> {
    let mut paragraphs = Vec::new();
    let mut words: Vec<&str> = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            if !words.is_empty() {
                paragraphs.push(words.join(" "));
                words.clear();
            }
        } else {
            words.extend(line.split_whitespace());
        }
    }
    if !words.is_empty() {
        paragraphs.push(words.join(" "));
    }
    paragraphs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn about_lists_bundled_components() {
        assert!(THIRD_PARTY.lines().count() > 0);
        for line in THIRD_PARTY.lines() {
            assert_eq!(line.split('\t').count(), 3, "{line}");
        }
        assert!(!THIRD_PARTY.lines().any(|l| l.starts_with("brick\t")));
    }

    #[test]
    fn license_is_reflowed_into_paragraphs() {
        assert_eq!(
            paragraphs("MIT License\n\nPermission is\ngranted.\n\n\nEnd\n"),
            ["MIT License", "Permission is granted.", "End"]
        );
        assert_eq!(
            paragraphs("MIT License\r\n\r\nPermission is\r\ngranted.\r\n"),
            ["MIT License", "Permission is granted."]
        );
        assert!(paragraphs(LICENSE).len() > 2);
    }
}
