//! The text of a PDF. A PDF only says where each letter goes on the page, so
//! the words and lines are found again from the gaps between them.

use hayro_interpret::font::{Glyph, GlyphRun, PositionedGlyph};
use hayro_interpret::hayro_cmap::BfString;
use hayro_interpret::hayro_syntax::Pdf;
use hayro_interpret::kurbo::{BezPath, Point, Rect};
use hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps,
    InterpreterCache, InterpreterSettings, RenderContent, SoftMask, TransformExt, interpret_page,
};

use crate::{Error, Result};

/// The text of a PDF, laid out in lines as on the page, with a blank line
/// where there is a gap between lines and between pages.
pub fn text(bytes: &[u8]) -> Result<String> {
    // Scripts are sometimes locked against editing, with no password to open
    // them, which this opens too.
    let pdf = Pdf::new(bytes.to_vec()).map_err(|e| Error::Malformed(e.to_string()))?;
    let settings = InterpreterSettings {
        // Notes and form fields are not part of the script.
        render_content: RenderContent::PAGE,
        ..InterpreterSettings::default()
    };
    let cache = InterpreterCache::new();
    let mut lines = Lines::default();
    for page in pdf.pages().iter() {
        let (width, height) = page.render_dimensions();
        let mut context = Context::new(
            // Pages may be stored on their side.
            page.initial_transform(true).to_kurbo(),
            Rect::new(0.0, 0.0, width.into(), height.into()),
            &cache,
            pdf.xref(),
            settings.clone(),
        );
        lines.new_page();
        interpret_page(page, &mut context, &mut lines);
    }
    Ok(lines.text)
}

/// Collects the letters drawn on the pages into lines of text.
#[derive(Default)]
struct Lines {
    text: String,
    /// Where the last letter on the page ends, along its baseline.
    end: Option<Point>,
    /// Where the last run of letters starts, and its text.
    last_run: Option<(Point, String)>,
}

impl Lines {
    fn new_page(&mut self) {
        if !self.text.is_empty() {
            self.text.push_str("\n\n");
        }
        self.end = None;
        self.last_run = None;
    }
}

impl Device<'_> for Lines {
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, '_>, props: DrawProps<'_>, _: &DrawMode) {
        let place = |glyph: &PositionedGlyph<'_>| {
            let transform = props.transform * glyph.transform();
            (transform, transform * Point::ZERO)
        };
        let Some(start) = run.glyphs().first().map(|g| place(g).1) else {
            return;
        };

        let mut text = String::new();
        let mut end = self.end;
        for (i, glyph) in run.glyphs().iter().enumerate() {
            let (transform, at) = place(glyph);
            // A letter is drawn 1000 units to its font's size.
            let size = (transform * Point::new(0.0, 1000.0)).distance(at);
            if let Some(end) = end {
                let down = (at.y - end.y).abs();
                if down > size * 1.5 {
                    text.push('\n');
                }
                // Letters set apart for looks are closer than words are.
                let word_gap = if i == 0 { 0.1 } else { 0.2 };
                if at.x < end.x && down > size * 0.5 {
                    text.push('\n');
                } else if at.x > end.x + size * word_gap {
                    text.push(' ');
                }
            }
            match glyph.as_unicode() {
                Some(BfString::Char(c)) => text.push(c),
                Some(BfString::String(s)) => text.push_str(&s),
                None => {}
            }
            let width = match &**glyph {
                Glyph::Outline(glyph) => glyph.advance_width(),
                Glyph::Type3(glyph) => glyph.advance_width(),
            }
            .unwrap_or_default();
            end = Some(transform * Point::new(width.into(), 0.0));
        }

        // Bold is sometimes drawn as letters filled and then outlined, or
        // drawn again in the same place.
        let letters = text.trim_start();
        if self
            .last_run
            .as_ref()
            .is_some_and(|(at, last)| *at == start && last == letters)
        {
            return;
        }
        self.last_run = Some((start, letters.to_owned()));
        self.text.push_str(&text);
        self.end = end;
    }

    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'_>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(
        &mut self,
        _: f32,
        _: Option<SoftMask<'_>>,
        _: BlendMode,
        _: bool,
        _: bool,
    ) {
    }
    fn draw_image(&mut self, _: Image<'_, '_>, _: ImageDrawProps<'_>) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}
