//! Fountain, the plain text screenplay format (https://fountain.io).

use super::{Element, ElementKind, ScriptScene, is_heading};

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
/// numbers (`#12A#`) and synopses (`= ...`) written with them, and the
/// elements of each scene.
pub fn parse(text: &str) -> Vec<ScriptScene> {
    let text = strip_comments(text);
    let mut lines = text.lines().map(str::trim).peekable();
    while lines.peek().is_some_and(|line| line.is_empty()) {
        lines.next();
    }
    if lines.peek().is_some_and(|line| is_title_key(line)) {
        while lines.next().is_some_and(|line| !line.is_empty()) {}
    }

    // Paragraphs are separated by blank lines.
    let lines: Vec<&str> = lines.collect();
    let mut scenes: Vec<ScriptScene> = Vec::new();
    for block in lines.split(|line| line.is_empty()) {
        let Some(&first) = block.first() else {
            continue;
        };
        // A synopsis may follow a heading directly.
        let before_blank = block.get(1).is_none_or(|next| synopsis(next).is_some());
        let mut rest = block;
        if let Some(scene) = heading(first, before_blank) {
            scenes.push(scene);
            rest = &block[1..];
        }
        let Some(scene) = scenes.last_mut() else {
            continue;
        };
        let mut text = Vec::new();
        for &line in rest {
            if let Some(synopsis) = synopsis(line) {
                if !scene.synopsis.is_empty() {
                    scene.synopsis.push('\n');
                }
                scene.synopsis.push_str(synopsis);
            } else if !line.starts_with('#') && !line.starts_with("===") {
                text.push(line);
            }
        }
        scene.body.extend(elements(&text));
    }
    scenes
}

/// The text of a synopsis line (`= ...`).
fn synopsis(line: &str) -> Option<&str> {
    line.strip_prefix('=')
        .filter(|rest| !rest.starts_with("=="))
        .map(str::trim)
}

/// The elements of a paragraph: a speech, a transition, or action.
fn elements(lines: &[&str]) -> Vec<Element> {
    let Some(&first) = lines.first() else {
        return Vec::new();
    };
    let element = |kind, text: &str| Element {
        kind,
        text: text.replace('*', ""),
    };
    if lines.len() == 1 {
        if let Some(centered) = first
            .strip_prefix('>')
            .and_then(|rest| rest.strip_suffix('<'))
        {
            return vec![element(ElementKind::Action, centered.trim())];
        }
        if let Some(forced) = first.strip_prefix('>') {
            return vec![element(ElementKind::Transition, forced.trim())];
        }
        if first.ends_with("TO:") && !first.chars().any(char::is_lowercase) {
            return vec![element(ElementKind::Transition, first)];
        }
    }
    if lines.len() > 1
        && let Some(name) = character(first)
    {
        let mut speech = vec![element(ElementKind::Character, name)];
        for &line in &lines[1..] {
            let line = line.trim_start_matches('~');
            let kind = if line.starts_with('(') && line.ends_with(')') {
                ElementKind::Parenthetical
            } else {
                ElementKind::Dialogue
            };
            match speech.last_mut() {
                Some(last) if last.kind == ElementKind::Dialogue && kind == last.kind => {
                    last.text.push('\n');
                    last.text.push_str(&line.replace('*', ""));
                }
                _ => speech.push(element(kind, line)),
            }
        }
        return speech;
    }
    let text: Vec<&str> = lines
        .iter()
        .map(|line| line.strip_prefix('!').unwrap_or(line))
        .collect();
    vec![element(ElementKind::Action, &text.join("\n"))]
}

/// The name in a character line: upper case, or forced with `@`, with an
/// optional extension such as `(V.O.)` and a `^` for dual dialogue.
fn character(line: &str) -> Option<&str> {
    let line = line.trim_end_matches('^').trim_end();
    if let Some(forced) = line.strip_prefix('@') {
        return Some(forced.trim());
    }
    let name = line.split('(').next().unwrap_or_default();
    (name.chars().any(char::is_alphabetic) && !name.chars().any(char::is_lowercase)).then_some(line)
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
    (!heading.is_empty()).then(|| ScriptScene::new(number, heading))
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
