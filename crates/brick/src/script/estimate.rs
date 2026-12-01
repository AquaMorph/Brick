//! Estimating how long a scene runs on screen from its script (DT13).
//!
//! The industry rule of thumb is that a page of a screenplay in the standard
//! format (12 point Courier, one inch margins, 1.5 inches on the left) runs
//! about a minute on screen. Scenes are measured in eighths of a page, as
//! script breakdowns and shooting schedules count them: a scene's length is
//! rounded up to the next eighth, and no scene is shorter than one eighth.
//!
//! A scene's length on the page is worked out by laying its text out in the
//! standard format and counting the lines it takes.

use std::ops::RangeInclusive;

use serde::{Deserialize, Serialize};

use super::{ElementKind, ScriptScene};

/// Characters on a line of action or a scene heading: six inches of 10
/// characters per inch.
const ACTION_WIDTH: usize = 60;
/// Characters on a line of dialogue: three and a half inches.
const DIALOGUE_WIDTH: usize = 35;
/// Characters on a line of a parenthetical: two and a half inches.
const PARENTHETICAL_WIDTH: usize = 25;
/// Characters on a line of a character's name or a transition.
const CUE_WIDTH: usize = 38;

/// The assumptions behind estimates, set in Settings (F23).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Estimate {
    /// Seconds of screen time a page of script runs.
    pub seconds_per_page: u32,
    /// Lines of text on a page in the standard format.
    pub lines_per_page: u32,
}

impl Default for Estimate {
    /// A minute a page, and the 55 lines a page of the standard format.
    fn default() -> Self {
        Self {
            seconds_per_page: 60,
            lines_per_page: 55,
        }
    }
}

impl Estimate {
    pub const SECONDS_PER_PAGE: RangeInclusive<u32> = 5..=600;
    pub const LINES_PER_PAGE: RangeInclusive<u32> = 30..=80;

    /// The assumptions kept within the values offered.
    pub fn clamped(self) -> Self {
        Self {
            seconds_per_page: self.seconds_per_page.clamp(
                *Self::SECONDS_PER_PAGE.start(),
                *Self::SECONDS_PER_PAGE.end(),
            ),
            lines_per_page: self
                .lines_per_page
                .clamp(*Self::LINES_PER_PAGE.start(), *Self::LINES_PER_PAGE.end()),
        }
    }

    /// A scene's length in eighths of a page, from the lines it takes
    /// ([`lines`]): rounded up, and at least one eighth.
    pub fn eighths(self, lines: u32) -> u32 {
        let per_page = self.clamped().lines_per_page;
        (lines * 8).div_ceil(per_page).max(1)
    }

    /// The screen time of `eighths` of a page, in seconds.
    pub fn seconds(self, eighths: u32) -> f64 {
        f64::from(eighths) / 8.0 * f64::from(self.clamped().seconds_per_page)
    }
}

/// How many lines a scene takes on a page in the standard format: its
/// heading and each element wrapped to its width, with a blank line before
/// the heading and before each element except the lines of a speech.
pub fn lines(scene: &ScriptScene) -> u32 {
    let mut lines = 1 + wrapped_lines(&scene.heading, ACTION_WIDTH);
    for element in &scene.body {
        let (width, blank_before) = match element.kind {
            ElementKind::Action => (ACTION_WIDTH, true),
            ElementKind::Character => (CUE_WIDTH, true),
            ElementKind::Transition => (CUE_WIDTH, true),
            ElementKind::Parenthetical => (PARENTHETICAL_WIDTH, false),
            ElementKind::Dialogue => (DIALOGUE_WIDTH, false),
        };
        lines += u32::from(blank_before) + wrapped_lines(&element.text, width);
    }
    lines
}

/// How many lines `text` takes wrapped at words to `width` characters. Line
/// breaks in the text are kept, and a word longer than a line is broken.
fn wrapped_lines(text: &str, width: usize) -> u32 {
    let mut count: usize = 0;
    for line in text.lines() {
        let mut used = 0;
        count += 1;
        for word in line.split_whitespace() {
            let len = word.chars().count();
            let needed = if used == 0 { len } else { used + 1 + len };
            if needed <= width {
                used = needed;
            } else if used == 0 {
                // A word longer than a line on its own.
                count += (len - 1) / width;
                used = (len - 1) % width + 1;
            } else {
                count += 1 + (len - 1) / width;
                used = (len - 1) % width + 1;
            }
        }
    }
    u32::try_from(count.max(1)).unwrap_or(u32::MAX)
}

/// A length in eighths of a page written as scripts write it: `3/8`, `1`,
/// or `1 3/8`.
pub fn format_pages(eighths: u32) -> String {
    match (eighths / 8, eighths % 8) {
        (0, part) => format!("{part}/8"),
        (whole, 0) => whole.to_string(),
        (whole, part) => format!("{whole} {part}/8"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::script::Element;

    fn scene(body: &[(ElementKind, &str)]) -> ScriptScene {
        let mut scene = ScriptScene::new(None, "INT. KITCHEN - NIGHT".into());
        scene.body = body
            .iter()
            .map(|(kind, text)| Element {
                kind: *kind,
                text: (*text).into(),
            })
            .collect();
        scene
    }

    #[test]
    fn text_wraps_at_words() {
        assert_eq!(wrapped_lines("", 10), 1);
        assert_eq!(wrapped_lines("one two", 10), 1);
        assert_eq!(wrapped_lines("one two three", 10), 2);
        assert_eq!(wrapped_lines("one\ntwo", 10), 2);
        assert_eq!(wrapped_lines("abcdefghijklmnopqrstuvwxy", 10), 3);
        assert_eq!(wrapped_lines("a abcdefghijklmnopqrstuvwxy", 10), 4);
    }

    #[test]
    fn scenes_are_laid_out_in_the_standard_format() {
        // Blank, heading.
        assert_eq!(lines(&scene(&[])), 2);
        let speech = scene(&[
            (ElementKind::Action, "Ana opens the fridge."),
            (ElementKind::Character, "ANA"),
            (ElementKind::Parenthetical, "(whispering)"),
            (
                ElementKind::Dialogue,
                "There is a brick in the fridge and it is glowing.",
            ),
            (ElementKind::Transition, "CUT TO:"),
        ]);
        // Blank, heading; blank, action; blank, name, parenthetical, two
        // lines of dialogue; blank, transition.
        assert_eq!(lines(&speech), 2 + 2 + 5 + 2);
    }

    #[test]
    fn scenes_are_measured_in_eighths_of_a_page() {
        let estimate = Estimate::default();
        assert_eq!(estimate.eighths(0), 1);
        assert_eq!(estimate.eighths(1), 1);
        assert_eq!(estimate.eighths(7), 2);
        assert_eq!(estimate.eighths(55), 8);
        assert_eq!(estimate.eighths(56), 9);
        assert_eq!(estimate.seconds(8), 60.0);
        assert_eq!(estimate.seconds(3), 22.5);

        let slower = Estimate {
            seconds_per_page: 90,
            lines_per_page: 50,
        };
        assert_eq!(slower.eighths(50), 8);
        assert_eq!(slower.seconds(4), 45.0);
        // Out of range values are kept within the range offered.
        let wild = Estimate {
            seconds_per_page: 0,
            lines_per_page: 1,
        };
        assert_eq!(wild.clamped().lines_per_page, 30);
        assert_eq!(wild.seconds(8), 5.0);
    }

    #[test]
    fn pages_are_written_in_eighths() {
        assert_eq!(format_pages(3), "3/8");
        assert_eq!(format_pages(8), "1");
        assert_eq!(format_pages(19), "2 3/8");
    }
}
