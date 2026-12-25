//! Markdown styling for notes (DT3). Notes stay the text the user typed;
//! this only decides how that text looks while it is edited. Headings, bold,
//! italics, strikethrough, inline code and code blocks, lists, block quotes,
//! and links are styled, and the Markdown marks stay in place, dimmed, so the
//! text and the cursor never move apart.

use std::ops::Range;
use std::sync::Arc;

use eframe::egui::{self, Color32, FontData, FontDefinitions, FontFamily, FontId, Stroke};
use egui::text::{LayoutJob, TextFormat};
use pulldown_cmark::{Event, Options, Parser, Tag};

use crate::theme;

/// The bold weight of the proportional font, which egui does not ship.
const BOLD_FONT: &[u8] = include_bytes!("../fonts/Ubuntu-Bold.ttf");
/// The name of the font family holding [`BOLD_FONT`].
pub(crate) const BOLD_FAMILY: &str = "bold";

/// Adds the bold font family to egui's fonts. Falls back to the proportional
/// fonts for glyphs the bold font lacks, such as emoji.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        BOLD_FAMILY.to_owned(),
        Arc::new(FontData::from_static(BOLD_FONT)),
    );
    let mut bold = vec![BOLD_FAMILY.to_owned()];
    bold.extend(
        fonts
            .families
            .get(&FontFamily::Proportional)
            .cloned()
            .unwrap_or_default(),
    );
    fonts
        .families
        .insert(FontFamily::Name(BOLD_FAMILY.into()), bold);
    ctx.set_fonts(fonts);
}

/// How one byte of the notes is styled.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Style {
    /// The heading level, or 0 outside a heading.
    heading: u8,
    strong: bool,
    emphasis: bool,
    strikethrough: bool,
    code: bool,
    quote: bool,
    link: bool,
    /// Markdown syntax rather than the text it styles, drawn dimmed.
    mark: bool,
}

/// Lays out a notes field's `text` as it is typed, for its text edit.
pub fn layout(ui: &egui::Ui, text: &dyn egui::TextBuffer, wrap_width: f32) -> Arc<egui::Galley> {
    let body = egui::TextStyle::Body.resolve(ui.style());
    let mut job = layout_job(text.as_str(), &body);
    job.wrap.max_width = wrap_width;
    ui.fonts_mut(|f| f.layout_job(job))
}

/// Lays out `text` with its Markdown styled, at the size of `body`. The
/// laid out text is `text` unchanged, byte for byte.
pub fn layout_job(text: &str, body: &FontId) -> LayoutJob {
    let mut job = LayoutJob::default();
    let styles = styles(text);
    let mut start = 0;
    for (index, _) in text.char_indices().skip(1) {
        if styles[index] != styles[start] {
            job.append(&text[start..index], 0.0, format(styles[start], body));
            start = index;
        }
    }
    if start < text.len() {
        job.append(&text[start..], 0.0, format(styles[start], body));
    }
    job
}

/// The style of every byte of `text`.
fn styles(text: &str) -> Vec<Style> {
    let mut styles = vec![Style::default(); text.len()];
    // Bytes that are text rather than Markdown syntax.
    let mut content = vec![false; text.len()];
    let apply = |styles: &mut [Style], range: Range<usize>, set: fn(&mut Style)| {
        styles[range].iter_mut().for_each(set);
    };
    let options = Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    for (event, range) in Parser::new_ext(text, options).into_offset_iter() {
        match event {
            Event::Start(tag) => match tag {
                Tag::Heading { level, .. } => {
                    let level = level as u8;
                    styles[range].iter_mut().for_each(|s| s.heading = level);
                }
                Tag::Strong => apply(&mut styles, range, |s| s.strong = true),
                Tag::Emphasis => apply(&mut styles, range, |s| s.emphasis = true),
                Tag::Strikethrough => apply(&mut styles, range, |s| s.strikethrough = true),
                Tag::BlockQuote(_) => apply(&mut styles, range, |s| s.quote = true),
                Tag::Link { .. } | Tag::Image { .. } => {
                    apply(&mut styles, range, |s| s.link = true);
                }
                Tag::CodeBlock(_) => apply(&mut styles, range, |s| s.code = true),
                _ => {}
            },
            Event::Code(_) => {
                // The range takes in the backticks around the code.
                let source = &text[range.clone()];
                let open = source.len() - source.trim_start_matches('`').len();
                let close = source.len() - source.trim_end_matches('`').len();
                let inner = (range.start + open)..(range.end - close).max(range.start + open);
                content[inner].fill(true);
                apply(&mut styles, range, |s| s.code = true);
            }
            Event::Text(_)
            | Event::Html(_)
            | Event::InlineHtml(_)
            | Event::InlineMath(_)
            | Event::DisplayMath(_)
            | Event::FootnoteReference(_)
            | Event::SoftBreak
            | Event::HardBreak => content[range].fill(true),
            _ => {}
        }
    }
    for (style, content) in styles.iter_mut().zip(content) {
        style.mark = !content;
    }
    styles
}

/// The text format for `style` at the size of `body`.
fn format(style: Style, body: &FontId) -> TextFormat {
    let scale = match style.heading {
        1 => 1.5,
        2 => 1.3,
        3 => 1.15,
        _ => 1.0,
    };
    let family = if style.code {
        FontFamily::Monospace
    } else if style.strong || style.heading > 0 {
        FontFamily::Name(BOLD_FAMILY.into())
    } else {
        body.family.clone()
    };
    let color = if style.mark || style.quote {
        theme::text_dim()
    } else if style.link {
        theme::brick_hover()
    } else {
        theme::text()
    };
    let line = |on: bool| {
        if on {
            Stroke::new(1.0, color)
        } else {
            Stroke::NONE
        }
    };
    TextFormat {
        font_id: FontId::new(body.size * scale, family),
        color,
        background: if style.code {
            theme::background()
        } else {
            Color32::TRANSPARENT
        },
        italics: style.emphasis || style.quote,
        underline: line(style.link && !style.mark),
        strikethrough: line(style.strikethrough && !style.mark),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The style of the first byte of `part` in `text`.
    fn style_of(text: &str, part: &str) -> Style {
        styles(text)[text.find(part).unwrap()]
    }

    #[test]
    fn laid_out_text_is_the_notes_unchanged() {
        let body = FontId::proportional(14.0);
        for text in [
            "",
            "plain",
            "# Title\n\nSome **bold** and *italic* text\n- one\n- two\n",
            "> quoted `code` and ~~gone~~ [link](https://example.com) café 🎬",
            "```\nfn main() {}\n```\n\n1. first\n2. second\n- [x] done",
            "**unclosed * marks ` and # nothing",
        ] {
            assert_eq!(layout_job(text, &body).text, text);
        }
    }

    #[test]
    fn markdown_is_styled_with_its_marks_dimmed() {
        let text = "# Lighting\n\nKey **light** from the *left*, ~~hard~~\n\n- `ISO 100`\n";
        let heading = style_of(text, "Lighting");
        assert_eq!((heading.heading, heading.mark), (1, false));
        let hash = style_of(text, "# ");
        assert!(hash.mark && hash.heading == 1);

        let bold = style_of(text, "light");
        assert!(bold.strong && !bold.mark);
        assert!(style_of(text, "**").mark);
        assert!(style_of(text, "left").emphasis);
        assert!(style_of(text, "hard").strikethrough);

        assert!(style_of(text, "- ").mark);
        let code = style_of(text, "ISO");
        assert!(code.code && !code.mark);
        assert!(style_of(text, "`").mark);

        let plain = style_of(text, "Key");
        assert_eq!(plain, Style::default());
    }

    #[test]
    fn quotes_links_and_code_blocks_are_styled() {
        let text = "> said\n\n[site](https://example.com)\n\n```\nlet x = 1;\n```\n";
        assert!(style_of(text, "said").quote);
        let link = style_of(text, "site");
        assert!(link.link && !link.mark);
        assert!(style_of(text, "https").mark);
        let block = style_of(text, "let x");
        assert!(block.code && !block.mark);
        assert!(style_of(text, "```").mark);
    }

    #[test]
    fn bold_and_headings_use_the_bold_font() {
        let body = FontId::proportional(14.0);
        let bold = FontFamily::Name(BOLD_FAMILY.into());
        let job = layout_job("# Title\nplain **bold** `code`", &body);
        let family = |part: &str| {
            let at = job.text.find(part).unwrap();
            let section = job
                .sections
                .iter()
                .find(|s| s.byte_range.contains(&egui::text::ByteIndex(at)))
                .unwrap();
            section.format.font_id.clone()
        };
        assert_eq!(family("Title").family, bold);
        assert!(family("Title").size > body.size);
        assert_eq!(family("plain"), body);
        assert_eq!(family("bold").family, bold);
        assert_eq!(family("code").family, FontFamily::Monospace);
    }

    #[test]
    fn bold_font_is_installed() {
        let ctx = egui::Context::default();
        install_fonts(&ctx);
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let job = layout_job("**bold**", &FontId::proportional(14.0));
            let galley = ui.fonts_mut(|f| f.layout_job(job));
            assert!(galley.size().x > 0.0);
        });
        output.textures_delta.clear();
    }
}
