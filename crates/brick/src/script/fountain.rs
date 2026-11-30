//! Fountain, the plain text screenplay format (https://fountain.io).

use super::{ScriptScene, is_heading};

/// Title page keys. A script starting with one of them has a title page,
/// which runs to the first blank line.
const TITLE_KEYS: &[&str] = &[
    "title",
    "credit",
    "author",
    "authors",
    "source",
    "draft date",
    "date",
    "contact",
    "copyright",
    "notes",
    "revision",
];

/// The scenes of a Fountain script: its scene headings, with the scene
/// numbers (`#12A#`) and synopses (`= ...`) written with them.
pub fn parse(text: &str) -> Vec<ScriptScene> {
    let text = strip_comments(text);
    let mut lines = text.lines().map(str::trim).peekable();
    while lines.peek().is_some_and(|line| line.is_empty()) {
        lines.next();
    }
    if lines.peek().is_some_and(|line| is_title_key(line)) {
        while lines.next().is_some_and(|line| !line.is_empty()) {}
    }

    let lines: Vec<&str> = lines.collect();
    let mut scenes: Vec<ScriptScene> = Vec::new();
    let mut after_blank = true;
    for (i, &line) in lines.iter().enumerate() {
        if line.is_empty() {
            after_blank = true;
            continue;
        }
        // A synopsis may follow a heading directly.
        let before_blank = lines.get(i + 1).is_none_or(|next| {
            next.is_empty() || next.starts_with('=') && !next.starts_with("===")
        });
        if after_blank && let Some(scene) = heading(line, before_blank) {
            scenes.push(scene);
        } else if let Some(synopsis) = line.strip_prefix('=')
            && !synopsis.starts_with("==")
            && let Some(scene) = scenes.last_mut()
        {
            if !scene.synopsis.is_empty() {
                scene.synopsis.push('\n');
            }
            scene.synopsis.push_str(synopsis.trim());
        }
        after_blank = false;
    }
    scenes
}

/// A scene heading line: one starting like a heading with a blank line or
/// synopsis after it, or one forced with a leading `.`. A scene number may follow it
/// between `#` marks.
fn heading(line: &str, before_blank: bool) -> Option<ScriptScene> {
    let forced = line
        .strip_prefix('.')
        .filter(|rest| !rest.starts_with('.') && !rest.trim().is_empty());
    let line = match forced {
        Some(rest) => rest,
        None if before_blank && is_heading(line, false) => line,
        None => return None,
    };
    let (heading, number) = match line.strip_suffix('#').and_then(|l| l.rsplit_once('#')) {
        Some((heading, number)) if !number.trim().is_empty() => {
            (heading, Some(number.trim().to_owned()))
        }
        _ => (line, None),
    };
    let heading = heading.split_whitespace().collect::<Vec<_>>().join(" ");
    (!heading.is_empty()).then_some(ScriptScene {
        number,
        heading,
        synopsis: String::new(),
    })
}

fn is_title_key(line: &str) -> bool {
    line.split_once(':')
        .is_some_and(|(key, _)| TITLE_KEYS.contains(&key.trim().to_lowercase().as_str()))
}

/// Removes boneyard (`/* ... */`) and notes (`[[ ... ]]`), which may span
/// lines. Their line breaks are kept, so blank lines around headings stay.
fn strip_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    loop {
        let next = [("/*", "*/"), ("[[", "]]")]
            .into_iter()
            .filter_map(|(open, close)| Some((rest.find(open)?, open, close)))
            .min_by_key(|(at, _, _)| *at);
        let Some((at, open, close)) = next else {
            out.push_str(rest);
            return out;
        };
        out.push_str(&rest[..at]);
        let inside = &rest[at + open.len()..];
        let end = inside.find(close).map_or(inside.len(), |e| e + close.len());
        out.extend(inside[..end].chars().filter(|&c| c == '\n'));
        rest = &inside[end..];
    }
}
