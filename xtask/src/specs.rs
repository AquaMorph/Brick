//! Keeps the spec numbers sound (B14). `cargo xtask specs` and a test check
//! that every spec is defined once, in the file of its prefix listed in
//! `docs/specs/README.md`, and that every spec number cited in the
//! documentation, in code comments, or in CI resolves to a spec. A spec is
//! set apart from the line before it by a blank line, so pull requests that
//! change neighboring specs merge without a conflict.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// The index of the spec files, with a table row for each prefix.
const INDEX: &str = "docs/specs/README.md";

/// The prefixes and the file each one's specs live in, read from the index's
/// `| R | Program | [program.md](program.md) |` rows.
fn prefixes(index: &str) -> BTreeMap<String, String> {
    index
        .lines()
        .filter_map(|line| {
            let cells: Vec<&str> = line.split('|').map(str::trim).collect();
            let prefix = *cells.get(1)?;
            let file = cells.get(3)?.split_once("](")?.1.strip_suffix(')')?;
            let valid = !prefix.is_empty() && prefix.chars().all(|c| c.is_ascii_uppercase());
            valid.then(|| (prefix.to_owned(), format!("docs/specs/{file}")))
        })
        .collect()
}

/// Each spec number in `text` whose prefix is one of `prefixes`: a run of
/// capitals and then digits, standing as a word of its own.
fn cited<'a>(text: &'a str, prefixes: &BTreeMap<String, String>) -> Vec<(&'a str, &'a str)> {
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let word_start = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
        if !word_start || !bytes[i].is_ascii_uppercase() {
            i += 1;
            continue;
        }
        let letters = i + bytes[i..]
            .iter()
            .take_while(|b| b.is_ascii_uppercase())
            .count();
        let digits = letters
            + bytes[letters..]
                .iter()
                .take_while(|b| b.is_ascii_digit())
                .count();
        let word_end = bytes.get(digits).is_none_or(|b| !b.is_ascii_alphanumeric());
        if digits > letters && word_end && prefixes.contains_key(&text[i..letters]) {
            found.push((&text[i..letters], &text[letters..digits]));
        }
        i = digits.max(i + 1);
    }
    found
}

/// The part of a line that is prose rather than code, where a spec number is
/// a citation: the whole of a Markdown line, and the comment of a line in
/// any other file, without the code in backticks either has. Code is left
/// out because names such as a float type or a camera model look like spec
/// numbers.
fn prose(path: &str, line: &str) -> String {
    let text = if path.ends_with(".md") {
        line
    } else {
        let marker = if path.ends_with(".rs") { "//" } else { "#" };
        line.find(marker).map_or("", |at| &line[at..])
    };
    text.split('`').step_by(2).collect::<Vec<_>>().join(" ")
}

/// Whether the file at `path` can cite specs.
fn checked(path: &str) -> bool {
    [".md", ".rs", ".yml", ".toml", ".ftl", ".sh"]
        .iter()
        .any(|extension| path.ends_with(extension))
        && !path.starts_with("crates/brick/fonts/")
        && !crate::spelling::vendored(path)
}

/// The problems with the specs in `files`, given as path and contents.
fn check(files: &[(String, String)]) -> Vec<String> {
    let Some((_, index)) = files.iter().find(|(path, _)| path == INDEX) else {
        return vec![format!("{INDEX} is missing")];
    };
    let prefixes = prefixes(index);
    let mut problems = Vec::new();
    let mut defined: BTreeMap<String, String> = BTreeMap::new();
    for (path, text) in files {
        if !path.starts_with("docs/specs/") || path == INDEX {
            continue;
        }
        let mut previous = "";
        for (number, line) in text.lines().enumerate() {
            let before = std::mem::replace(&mut previous, line);
            let Some(rest) = line.strip_prefix("- **") else {
                continue;
            };
            let Some((spec, _)) = rest.split_once("**") else {
                continue;
            };
            let at = format!("{path}:{}", number + 1);
            if number > 0 && !before.trim().is_empty() {
                problems.push(format!("{at}: {spec} needs a blank line before it"));
            }
            let prefix: String = spec.chars().take_while(char::is_ascii_uppercase).collect();
            match prefixes.get(&prefix) {
                None => problems.push(format!(
                    "{at}: {spec} has a prefix that {INDEX} does not list"
                )),
                Some(file) if file != path => problems.push(format!(
                    "{at}: {spec} belongs in {file}, the file for its prefix"
                )),
                Some(_) => {}
            }
            if let Some(first) = defined.insert(spec.to_owned(), at.clone()) {
                problems.push(format!("{at}: {spec} is already defined at {first}"));
            }
        }
    }
    let mut missing = BTreeSet::new();
    for (path, text) in files.iter().filter(|(path, _)| checked(path)) {
        for (number, line) in text.lines().enumerate() {
            let prose = prose(path, line);
            for (prefix, digits) in cited(&prose, &prefixes) {
                let spec = format!("{prefix}{digits}");
                if !defined.contains_key(&spec) {
                    missing.insert(format!(
                        "{path}:{}: {spec} is cited but no spec has that number",
                        number + 1
                    ));
                }
            }
        }
    }
    problems.extend(missing);
    problems
}

/// Reads every file git tracks that can define or cite a spec.
fn tracked(root: &Path) -> Result<Vec<(String, String)>, String> {
    let listing = crate::spelling::git(root, &["ls-files", "-z"])?;
    let listing =
        String::from_utf8(listing).map_err(|_| "a tracked path is not UTF-8".to_owned())?;
    Ok(listing
        .split('\0')
        .filter(|path| checked(path))
        .filter_map(|path| {
            // A tracked file deleted but not yet staged has nothing to read.
            let text = std::fs::read_to_string(root.join(path)).ok()?;
            Some((path.to_owned(), text))
        })
        .collect())
}

/// Checks the spec numbers of the repository (B14).
pub fn run() -> Result<(), String> {
    let problems = check(&tracked(&crate::edsdk::workspace_root())?);
    if problems.is_empty() {
        return Ok(());
    }
    Err(format!(
        "spec numbers are out of order (B14):\n    {}",
        problems.join("\n    ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const README: &str = "\
| Prefix | Area | File |
| --- | --- | --- |
| R | Program | [program.md](program.md) |
| EX | Export | [export.md](export.md) |
";

    fn files(extra: &[(&str, &str)]) -> Vec<(String, String)> {
        let mut files = vec![
            (INDEX.to_owned(), README.to_owned()),
            (
                "docs/specs/program.md".to_owned(),
                "# Program\n\n- **R1** — Runs.\n\n- **R2** — Captures (EX1).\n".to_owned(),
            ),
            (
                "docs/specs/export.md".to_owned(),
                "- **EX1** — Writes frames.\n".to_owned(),
            ),
        ];
        files.extend(
            extra
                .iter()
                .map(|(p, t)| ((*p).to_owned(), (*t).to_owned())),
        );
        files
    }

    #[test]
    fn repo_specs_are_sound() {
        if let Err(report) = run() {
            panic!("{report}");
        }
    }

    #[test]
    fn sound_specs_pass() {
        let code = "let f = F32; let c = \"C920\"; // Writes frames (EX1, R2), not `U16`.\n";
        assert_eq!(
            check(&files(&[("crates/brick/src/a.rs", code)])),
            Vec::<String>::new()
        );
    }

    #[test]
    fn unknown_citations_fail() {
        let problems = check(&files(&[
            ("crates/brick/src/a.rs", "let a = 1; // see EX9\n"),
            ("docs/development.md", "Fuzzing (R44).\n"),
        ]));
        assert_eq!(problems.len(), 2, "{problems:?}");
    }

    #[test]
    fn duplicate_and_misplaced_specs_fail() {
        let problems = check(&files(&[(
            "docs/specs/export.md",
            "- **EX1** — Again.\n\n- **R3** — In the wrong file.\n\n- **Q1** — Unlisted.\n",
        )]));
        assert_eq!(problems.len(), 3, "{problems:?}");
    }

    #[test]
    fn specs_without_a_blank_line_between_them_fail() {
        let problems = check(&files(&[(
            "docs/specs/export.md",
            "- **EX2** — Writes frames.\n- **EX3** — Right under it.\n",
        )]));
        assert_eq!(
            problems,
            ["docs/specs/export.md:2: EX3 needs a blank line before it"]
        );
    }

    #[test]
    fn citations_are_whole_words() {
        let prefixes = prefixes(README);
        assert_eq!(
            cited("(R1, EX10) R1a xR2 EXR3 B4", &prefixes),
            [("R", "1"), ("EX", "10")]
        );
    }
}
