//! Checks commit messages against the commit rules (B11). Git runs
//! `cargo xtask commit-msg` from the `commit-msg` hook in `.githooks/`, which
//! `cargo xtask hooks` turns on for a clone.

use std::fs;
use std::process::Command;

use crate::edsdk::workspace_root;

/// The commit types a subject may start with.
const TYPES: [&str; 11] = [
    "feat", "fix", "perf", "refactor", "docs", "style", "test", "build", "ci", "chore", "revert",
];

/// The longest a subject may be, in characters.
const MAX_SUBJECT: usize = 72;

/// The most commas a subject's description may have, so it reads as a short
/// changelog line rather than a list of changes.
const MAX_COMMAS: usize = 1;

/// Words a description may not start with: every commit adds or changes
/// something, so they say nothing (B11).
const FILLER: [&str; 12] = [
    "add", "adds", "added", "adding", "change", "changes", "changed", "changing", "update",
    "updates", "updated", "updating",
];

/// Top level folders of the repository, which start the path of a file in it.
const FOLDERS: [&str; 7] = [
    "crates/",
    "docs/",
    "xtask/",
    "firmware/",
    "website/",
    ".github/",
    ".githooks/",
];

/// Extensions of the files the repository is made of. A subject names what a
/// change does, never the files it touches, which git already records.
const EXTENSIONS: [&str; 11] = [
    "rs", "toml", "md", "ftl", "yml", "yaml", "lock", "sh", "wxs", "plist", "json",
];

/// Names that mark a trailer or attribution line as written for an AI
/// assistant, compared in lower case.
const AI_NAMES: [&str; 12] = [
    "anthropic",
    "claude",
    "openai",
    "chatgpt",
    "codex",
    "gpt-",
    "copilot",
    "gemini",
    "cursor",
    "windsurf",
    "aider",
    "codeium",
];

/// The line below which `git commit --verbose` puts the diff. Git leaves it
/// and everything after it out of the commit.
const SCISSORS: &str = "# ------------------------ >8 ------------------------";

/// Points git at the hooks in `.githooks/` for this clone.
pub fn install() -> Result<(), String> {
    let status = Command::new("git")
        .args(["config", "core.hooksPath", ".githooks"])
        .current_dir(workspace_root())
        .status()
        .map_err(|error| format!("cannot run git: {error}"))?;
    if !status.success() {
        return Err(format!("git config failed with {status}"));
    }
    println!(
        "commit messages (B11), spelling (B13), and where images are committed (B40) are now checked"
    );
    Ok(())
}

/// Checks the commit message in the file git hands the `commit-msg` hook.
pub fn run(path: &str) -> Result<(), String> {
    let message =
        fs::read_to_string(path).map_err(|error| format!("cannot read {path}: {error}"))?;
    let problems = check(&message);
    if problems.is_empty() {
        return Ok(());
    }
    let mut report = String::from("commit message breaks the commit rules (B11):");
    for problem in problems {
        report.push_str("\n  - ");
        report.push_str(&problem);
    }
    Err(report)
}

/// The ways a commit message breaks the commit rules (B11). Empty when
/// it follows them.
pub(crate) fn check(message: &str) -> Vec<String> {
    let lines: Vec<&str> = message
        .lines()
        .take_while(|line| *line != SCISSORS)
        .filter(|line| !line.starts_with('#'))
        .map(str::trim_end)
        .collect();
    let Some(start) = lines.iter().position(|line| !line.is_empty()) else {
        // Git aborts an empty commit itself.
        return Vec::new();
    };
    let subject = lines[start];
    // Merges and the commits `git rebase --autosquash` folds away keep the
    // subjects git writes for them.
    if ["Merge ", "fixup! ", "squash! ", "amend! "]
        .iter()
        .any(|prefix| subject.starts_with(prefix))
    {
        return ai_attribution(&lines);
    }

    let mut problems = check_subject(subject);
    let length = subject.chars().count();
    if length > MAX_SUBJECT {
        problems.push(format!(
            "the subject is {length} characters, keep it to {MAX_SUBJECT}"
        ));
    }
    if lines.get(start + 1).is_some_and(|line| !line.is_empty()) {
        problems.push("leave a blank line between the subject and the body".into());
    }
    let body = has_body(&lines[start + 1..]);
    if is_breaking(subject) && !body {
        problems.push(
            "a breaking change (`!`) needs a body saying what breaks and what the user has to do"
                .into(),
        );
    }
    // The spec holds the behavior and the diff the details, so only a
    // breaking change says more than its subject. Dependabot writes its own.
    let dependabot = lines
        .iter()
        .any(|line| line.to_lowercase() == "signed-off-by: dependabot[bot] <support@github.com>");
    if !is_breaking(subject) && body && !dependabot {
        problems.push("write the subject alone; only a breaking change (`!`) has a body".into());
    }
    problems.extend(ai_attribution(&lines));
    problems
}

/// Checks a `type(scope)!: description` subject.
fn check_subject(subject: &str) -> Vec<String> {
    let format = format!(
        "the subject must be `type(scope): description`, where type is one of {}",
        TYPES.join(", ")
    );
    let Some((head, description)) = subject.split_once(':') else {
        return vec![format];
    };
    let head = head.strip_suffix('!').unwrap_or(head);
    let (kind, scope) = match head.split_once('(') {
        Some((kind, rest)) => match rest.strip_suffix(')') {
            Some(scope) => (kind, Some(scope)),
            None => return vec![format],
        },
        None => (head, None),
    };

    let mut problems = Vec::new();
    if !TYPES.contains(&kind) {
        problems.push(format);
    }
    if let Some(scope) = scope {
        let valid = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || "-_".contains(c);
        if scope.is_empty() || !scope.chars().all(valid) {
            problems.push(format!(
                "the scope `{scope}` must be lower case letters, digits, `-`, or `_`"
            ));
        }
    }
    let Some(description) = description.strip_prefix(' ') else {
        problems.push("put one space after the colon".into());
        return problems;
    };
    if description.trim().is_empty() {
        problems.push("the subject needs a description".into());
        return problems;
    }
    if description.starts_with(' ') {
        problems.push("put one space after the colon".into());
    }
    // Code in backticks keeps its own case and commas.
    let prose = || description.split('`').step_by(2);
    if prose().any(|text| text.chars().any(char::is_uppercase)) {
        problems.push("the subject must be all lower case".into());
    }
    let commas: usize = prose().map(|text| text.matches(',').count()).sum();
    if commas > MAX_COMMAS {
        problems.push(format!(
            "the subject has {commas} commas, keep it to {MAX_COMMAS} so it reads as one short change"
        ));
    }
    if description.ends_with('.') {
        problems.push("the subject must not end with a period".into());
    }
    let first = description.split_whitespace().next().unwrap_or_default();
    if FILLER.contains(&first.to_lowercase().as_str()) {
        problems.push(format!(
            "start the description with what the change does, not `{first}`"
        ));
    }
    for word in description.split_whitespace() {
        if names_file(word) {
            problems.push(format!(
                "the subject names the file `{}`; say what the change does instead",
                word.trim_matches(|c: char| "`'\"(),;:".contains(c))
            ));
        }
    }
    problems
}

/// Whether a `type(scope)!: description` subject marks a breaking change.
fn is_breaking(subject: &str) -> bool {
    subject
        .split_once(':')
        .is_some_and(|(head, _)| head.ends_with('!'))
}

/// Whether the lines after the subject say anything, trailers aside.
fn has_body(rest: &[&str]) -> bool {
    rest.iter().any(|line| {
        let lower = line.to_lowercase();
        !line.trim().is_empty()
            && !lower.starts_with("co-authored-by:")
            && !lower.starts_with("signed-off-by:")
    })
}

/// Whether `word` is the path or name of a file in the repository.
fn names_file(word: &str) -> bool {
    let word = word.trim_matches(|c: char| "`'\"(),;:".contains(c));
    if FOLDERS.iter().any(|folder| word.starts_with(folder)) {
        return true;
    }
    word.rsplit_once('.').is_some_and(|(stem, extension)| {
        !stem.is_empty() && EXTENSIONS.contains(&extension.to_lowercase().as_str())
    })
}

/// Checks the message of every commit in `range`, such as `main..HEAD`,
/// merges aside, so a commit made without the hook is still caught (B11).
pub fn run_range(range: &str) -> Result<(), String> {
    let root = workspace_root();
    let listing = crate::repo::git_bytes(&root, &["rev-list", "--no-merges", range])?;
    let mut report = String::new();
    for sha in String::from_utf8_lossy(&listing).split_whitespace() {
        let message = crate::repo::git_bytes(&root, &["log", "-1", "--format=%B", sha])?;
        let message = String::from_utf8_lossy(&message);
        let problems = check(&message);
        if problems.is_empty() {
            continue;
        }
        let subject = message.lines().next().unwrap_or_default();
        report.push_str(&format!("\n{} {subject}", &sha[..sha.len().min(12)]));
        for problem in problems {
            report.push_str("\n  - ");
            report.push_str(&problem);
        }
    }
    if report.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "commit messages break the commit rules (B11):{report}"
        ))
    }
}

/// Lines crediting an AI assistant as an author of the commit.
fn ai_attribution(lines: &[&str]) -> Vec<String> {
    lines
        .iter()
        .filter(|line| {
            let line = line.to_lowercase();
            let credit = line.starts_with("co-authored-by:")
                || line.contains("generated with")
                || line.contains("generated by");
            credit && AI_NAMES.iter().any(|name| line.contains(name))
        })
        .map(|line| {
            format!(
                "commits are never credited to an AI assistant, remove `{}`",
                line.trim()
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn passes(message: &str) {
        assert_eq!(check(message), Vec::<String>::new(), "{message:?}");
    }

    fn fails(message: &str) {
        assert!(!check(message).is_empty(), "{message:?} should fail");
    }

    #[test]
    fn conventional_subjects_pass() {
        passes("feat(animation): play button centered in the window\n");
        passes("fix: crash when the camera disconnects");
        passes("perf(export)!: faster jpeg encoding\n\nExports are written as baseline JPEGs.");
        passes("chore(deps): bump `serde` to 1.0.200");
        passes("feat(camera): read `ISO` values from the camera");
        passes("docs(v4l2_backend): notes on `VIDIOC_DQBUF`");
        passes("feat(camera): canon white balance and picture style, set from the shot");
        passes("fix(ui): menus read `Ctrl+Shift+S, Ctrl+W` as set");
    }

    #[test]
    fn listy_subjects_fail() {
        fails("feat(camera): white balance, picture style, and drive mode");
        fails("fix(animation): stepping, playback, decoding");
    }

    #[test]
    fn bodies_and_comments_are_allowed() {
        passes(
            "feat(ui)!: themes\n\nThe dark theme setting is no longer read.\n\n\
             # Please enter the commit message\n# Lines starting with '#' are ignored\n",
        );
        passes("feat(ui): themes\n\n# Please enter the commit message\n");
        passes(&format!(
            "fix(ui): scale\n\n{SCISSORS}\ndiff --git a/Foo b/Foo\nCo-Authored-By: Claude\n"
        ));
        passes("\n\nfeat(ui): leading blank lines are dropped by git\n");
    }

    #[test]
    fn human_co_authors_pass() {
        passes("feat(ui): themes\n\nCo-authored-by: Jane Doe <jane@example.com>\n");
    }

    #[test]
    fn git_written_subjects_pass() {
        passes("Merge branch 'main' into rust");
        passes("fixup! feat(ui): themes");
        passes("squash! feat(ui): themes");
    }

    #[test]
    fn malformed_subjects_fail() {
        fails("Feat(ui): themes");
        fails("feature(ui): themes");
        fails("feat(UI): themes");
        fails("feat(): themes");
        fails("feat(ui: themes");
        fails("feat(ui):themes");
        fails("feat(ui):  themes");
        fails("feat(ui): ");
        fails("feat(ui): Themes");
        fails("feat(edsdk): support installing Canon SDK");
        fails("feat(ui): themes.");
        fails("themes for the ui");
        fails("feat(ui): themes\nbody straight after the subject");
    }

    #[test]
    fn ai_co_authors_fail() {
        fails("feat(ui): themes\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\n");
        fails("feat(ui): themes\n\nco-authored-by: Codex <codex@openai.com>\n");
        fails("feat(ui): themes\n\nCo-authored-by: Copilot <copilot@github.com>\n");
        fails(
            "feat(ui): themes\n\n🤖 Generated with [Claude Code](https://claude.com/claude-code)\n",
        );
        fails("fixup! feat(ui): themes\n\nCo-Authored-By: Claude <noreply@anthropic.com>\n");
    }

    #[test]
    fn breaking_changes_need_a_body() {
        fails("feat(project)!: aspect ratio guide per shot");
        fails("feat(project)!: aspect ratio guide per shot\n\nSigned-off-by: Jane Doe <j@d.org>");
        passes("feat(project)!: aspect ratio guide per shot\n\nProjects lose their guide.");
        passes("feat(project): aspect ratio guide per shot");
    }

    #[test]
    fn only_breaking_changes_have_a_body() {
        fails("feat(ui): themes\n\nMatch System follows the OS.");
        passes("feat(ui): themes\n\nSigned-off-by: Jane Doe <j@d.org>");
        passes(
            "chore(deps): bump actions/checkout from 5 to 7\n\nBumps actions/checkout.\n\n\
             Signed-off-by: dependabot[bot] <support@github.com>",
        );
    }

    #[test]
    fn filler_openings_fail() {
        fails("feat(ui): add a theme picker");
        fails("fix(export): Updated frame names");
        fails("refactor(camera): changes to the backend");
        passes("feat(ui): theme picker in the view menu");
        passes("feat(ui): additive blending for onion skins");
    }

    #[test]
    fn file_names_fail() {
        fails("docs(specs): spec for export in export.md");
        fails("fix(camera): crash in `crates/brick/src/camera/v4l2.rs`");
        fails("fix(moco): crash in firmware/brick-moco/src/main.cpp");
        fails("fix(website): shortcuts in website/content");
        fails("chore: bump `Cargo.lock`");
        fails("refactor(xtask): split main.rs");
        passes("chore(deps): bump actions/checkout from 5 to 7");
        passes("feat(export): first frame number recorded in `sequence.txt`");
        passes("feat(camera): read `ISO` values from the camera");
        passes("fix(ui): frame rate of 23.976 rounds to 24");
    }

    #[test]
    fn long_subjects_fail() {
        let subject = |length| format!("feat(ui): {}", "a".repeat(length - "feat(ui): ".len()));
        passes(&subject(MAX_SUBJECT));
        fails(&subject(MAX_SUBJECT + 1));
    }

    #[test]
    fn every_problem_is_reported() {
        let problems = check(
            "Feat(ui): Themes, a, b.\nbody\n\nCo-Authored-By: Claude <noreply@anthropic.com>",
        );
        assert_eq!(problems.len(), 7, "{problems:?}");
    }
}
