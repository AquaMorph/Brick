//! Buttons and menu items that do something are named in title case (U14).
//! `cargo xtask labels` and a test find the text of every button the program
//! draws and fail on any that is not (B44).

use std::collections::BTreeMap;
use std::path::Path;

const TEXT: &str = "crates/brick-i18n/locales/en-US.ftl";

/// What draws a button or menu item from its label.
const BUTTONS: &[&str] = &[
    ".button",
    ".menu_button",
    "Button::new",
    "ToolButton::text",
    "ToolButton::icon_text",
    "destructive_button",
    "remove_button",
    "primary",
    "secondary",
    "item",
];

/// Labels drawn as buttons that are not actions, and so are in sentence
/// case (U14), with why.
const NOT_ACTIONS: &[(&str, &str)] = &[
    (
        "anim-capture-waiting-rig",
        "what the Capture button waits for",
    ),
    ("export-no-takes", "why there is no take to pick"),
];

/// Words left in lower case inside a title, and units.
const SMALL: &[&str] = &[
    "a", "an", "and", "as", "at", "by", "for", "from", "in", "of", "on", "or", "the", "to", "with",
    "fps",
];

/// The messages of a translation file by key, with the lines a message goes
/// on over.
fn messages(ftl: &str) -> BTreeMap<&str, String> {
    let mut messages = BTreeMap::new();
    let mut last = None;
    for line in ftl.lines() {
        if line.starts_with([' ', '}']) {
            if let Some(text) = last.and_then(|key| messages.get_mut(key)) {
                let text: &mut String = text;
                text.push('\n');
                text.push_str(line);
            }
        } else if let Some((key, text)) = line.split_once(" =")
            && !line.starts_with('#')
        {
            messages.insert(key, text.trim().to_owned());
            last = Some(key);
        } else {
            last = None;
        }
    }
    messages
}

/// The words of a message that should start with a capital and do not. Names
/// and numbers put in it, and which plural a line is for, are not its words.
fn lower_case(message: &str) -> Vec<&str> {
    message
        .lines()
        .flat_map(|line| {
            let line = line.trim_start().trim_start_matches('*');
            // A plural's line, `[one] Delete Row`.
            let line = line
                .strip_prefix('[')
                .and_then(|l| l.split_once(']'))
                .map_or(line, |(_, text)| text);
            let mut depth = 0;
            line.split_whitespace()
                .filter(move |word| {
                    let outside = depth == 0;
                    depth += word.matches('{').count();
                    depth -= word.matches('}').count().min(depth);
                    outside && !word.contains(['{', '}'])
                })
                .enumerate()
        })
        .filter(|(index, word)| {
            let letters = word.trim_matches(|c: char| !c.is_alphanumeric());
            letters.starts_with(char::is_lowercase) && (*index == 0 || !SMALL.contains(&letters))
        })
        .map(|(_, word)| word)
        .collect()
}

/// Where the bracket opened just before `start` closes, passing over text
/// in quotes.
fn closing(code: &str, start: usize) -> Option<usize> {
    let mut depth = 1;
    let mut quoted = false;
    let mut escaped = false;
    for (at, c) in code[start..].char_indices() {
        if quoted {
            match c {
                _ if escaped => escaped = false,
                '\\' => escaped = true,
                '"' => quoted = false,
                _ => {}
            }
            continue;
        }
        match c {
            '"' => quoted = true,
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return Some(start + at);
        }
    }
    None
}

fn in_name(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The keys looked up in `code`.
fn keys(code: &str) -> impl Iterator<Item = &str> {
    code.split("t!(")
        .skip(1)
        .filter_map(|rest| rest.trim_start().strip_prefix('"')?.split('"').next())
}

/// What the variable `name` was last set to before `end`, in the same
/// function, when it was set by a plain `let`.
fn set_to<'a>(code: &'a str, name: &str, end: usize) -> Option<&'a str> {
    let before = &code[..end];
    let function = before.rfind("fn ").unwrap_or(0);
    let set = format!("let {name} = ");
    let start = function + before[function..].rfind(&set)? + set.len();
    // Up to the semicolon outside every bracket.
    let mut at = start;
    loop {
        let next = at + before[at..].find(['(', '[', '{', ';'])?;
        if before[next..].starts_with(';') {
            return Some(&before[start..next]);
        }
        at = closing(before, next + 1)? + 1;
    }
}

/// Whether the methods called on what ends at `at` make it a toggle, which
/// is not an action.
fn toggle(code: &str, mut at: usize) -> bool {
    while let Some(call) = code[at..].trim_start().strip_prefix('.') {
        let name = call.split(|c| !in_name(c)).next().unwrap_or_default();
        if matches!(name, "toggle" | "selected") {
            return true;
        }
        let start = code.len() - call.len() + name.len();
        if !code[start..].starts_with('(') {
            return false;
        }
        let Some(end) = closing(code, start + 1) else {
            return false;
        };
        at = end + 1;
    }
    false
}

/// The keys of the labels of the buttons `code` draws, each with its line.
/// A label kept in a variable is followed to where it was set.
fn button_labels(code: &str) -> Vec<(usize, &str)> {
    let code = code.split("#[cfg(test)]\nmod ").next().unwrap_or(code);
    let mut labels = Vec::new();
    for button in BUTTONS {
        for (at, _) in code.match_indices(&format!("{button}(")) {
            let start = at + button.len() + 1;
            // Part of a longer name, or where the function is written.
            let longer = !button.starts_with('.') && code[..at].ends_with(in_name);
            if longer || code[..at].ends_with("fn ") {
                continue;
            }
            let Some(end) = closing(code, start) else {
                continue;
            };
            if toggle(code, end + 1) {
                continue;
            }
            let line = code[..at].matches('\n').count() + 1;
            let arguments = &code[start..end];
            labels.extend(keys(arguments).map(|key| (line, key)));
            if !arguments.contains('"') {
                let names = arguments.split(|c| !in_name(c)).filter(|n| !n.is_empty());
                for set in names.filter_map(|name| set_to(code, name, at)) {
                    labels.extend(keys(set).map(|key| (line, key)));
                }
            }
        }
    }
    labels
}

/// Every button in the program whose label is not in title case.
fn problems(root: &Path) -> Result<Vec<String>, String> {
    let text = std::fs::read_to_string(root.join(TEXT)).map_err(|e| format!("{TEXT}: {e}"))?;
    let messages = messages(&text);
    let listing = crate::spelling::git(root, &["ls-files", "-z", "crates/brick/src/*.rs"])?;
    let listing =
        String::from_utf8(listing).map_err(|_| "a tracked path is not UTF-8".to_owned())?;
    let mut problems = Vec::new();
    let mut excused = Vec::new();
    for path in listing.split('\0').filter(|p| !p.is_empty()) {
        if path.contains("/tests/") || path.ends_with("/tests.rs") {
            continue;
        }
        // A tracked file deleted but not yet staged has nothing to read.
        let code = std::fs::read_to_string(root.join(path)).unwrap_or_default();
        for (line, key) in button_labels(&code) {
            let Some(message) = messages.get(key) else {
                continue;
            };
            let words = lower_case(message);
            if words.is_empty() {
                continue;
            }
            if NOT_ACTIONS.iter().any(|(label, _)| *label == key) {
                excused.push(key.to_owned());
                continue;
            }
            problems.push(format!("{path}:{line}: {key}: {}", words.join(", ")));
        }
    }
    for (key, _) in NOT_ACTIONS {
        if !excused.iter().any(|e| e == key) {
            problems.push(format!(
                "{key} is excused in xtask/src/labels.rs for nothing"
            ));
        }
    }
    problems.sort();
    problems.dedup();
    Ok(problems)
}

/// Checks that every button that does something is named in title case (B44).
pub fn run() -> Result<(), String> {
    let problems = problems(&crate::edsdk::workspace_root())?;
    if problems.is_empty() {
        return Ok(());
    }
    Err(format!(
        "buttons not named in title case (U14); capitalize these words in {TEXT}, or list a \
         label that is not an action in xtask/src/labels.rs:\n    {}",
        problems.join("\n    ")
    ))
}

#[test]
fn actions_are_in_title_case() {
    if let Err(report) = run() {
        panic!("{report}");
    }
}

#[test]
fn words_in_lower_case_are_found() {
    for (message, expected) in [
        ("Add Scene", &[][..]),
        ("Capture at End", &[]),
        ("Import Script…", &[]),
        ("+ Add Channel", &[]),
        ("Play at { $fps } fps", &[]),
        ("Add Key on Frame { $frame }", &[]),
        ("Add scene", &["scene"]),
        ("import Script…", &["import"]),
        ("at End", &["at"]),
        (
            "{ $count ->\n    [one] Delete row\n   *[other] Delete { $count } Rows\n}",
            &["row"],
        ),
    ] {
        assert_eq!(lower_case(message), expected, "{message}");
    }
}

#[test]
fn messages_keep_the_lines_they_go_on_over() {
    let ftl = "# Rows\na = One\nb = { $n ->\n    [one] Row\n}\n\nc = Two\n";
    let messages = messages(ftl);
    assert_eq!(messages["a"], "One");
    assert_eq!(messages["b"], "{ $n ->\n    [one] Row\n}");
    assert_eq!(messages["c"], "Two");
}

#[test]
fn labels_of_buttons_are_found() {
    let found = |code| -> Vec<&str> { button_labels(code).into_iter().map(|(_, k)| k).collect() };
    assert_eq!(found(r#"ui.button(t!("add")).clicked()"#), ["add"]);
    assert_eq!(
        found(r#"Button::new(RichText::new(t!("add", name = ")")).strong())"#),
        ["add"]
    );
    // Followed to where the variable was set, in the same function.
    assert_eq!(
        found(r#"let label = if on { t!("clear") } else { t!("mark") }; ui.button(label);"#),
        ["clear", "mark"]
    );
    assert!(found(r#"let label = t!("a"); } fn next() { ui.button(label);"#).is_empty());
    // Not a toggle, what explains a button, or a test.
    assert!(found(r#"ToolButton::text(t!("onion")).min_width(4.0).toggle(on)"#).is_empty());
    assert!(found(r#"ui.button("x").on_hover_text(t!("hint"))"#).is_empty());
    assert!(found("#[cfg(test)]\nmod tests { ui.button(t!(\"a\")) }").is_empty());
}
