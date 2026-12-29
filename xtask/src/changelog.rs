//! Writes the release notes for a version (B10) from the conventional commit
//! messages (B11) since the previous version tag, as Markdown on
//! standard output. Features, fixes, and performance changes are listed under
//! their own headings, with changes to the build, CI, and packaging apart from
//! the program's. Other kinds of commits, such as docs and refactors, are left
//! out, and so is every change to the website. A commit marked breaking
//! (`feat!:`) is listed under breaking changes first.

use std::path::Path;

use crate::edsdk::workspace_root;
use crate::repo::git;

/// Scopes of commits that change how Brick is built rather than the program.
const BUILD_SCOPES: [&str; 3] = ["build", "ci", "xtask"];

/// Scope of commits to the website, which is published apart from releases.
const WEBSITE_SCOPE: &str = "website";

/// Separates a commit's hash from its subject in `git log` output, which
/// lists one commit a line.
const FIELD: char = '\x1f';

pub fn run() -> Result<(), String> {
    let root = &workspace_root();
    let head = git(root, &["rev-parse", "HEAD"])?;
    let since = previous_tag(root, head.trim())?;
    let range = match &since {
        Some(tag) => format!("{tag}..HEAD"),
        None => "HEAD".into(),
    };
    let log = git(
        root,
        &[
            "log",
            "--no-merges",
            &format!("--format=%h{FIELD}%s"),
            &range,
        ],
    )?;
    print!("{}", notes(&parse_log(&log), since.as_deref()));
    Ok(())
}

/// The newest version tag before HEAD. When HEAD is itself a version tag, as
/// it is when a release is built, the tag before it.
fn previous_tag(root: &Path, head: &str) -> Result<Option<String>, String> {
    for from in ["HEAD", "HEAD^"] {
        let Ok(tag) = git(
            root,
            &["describe", "--tags", "--abbrev=0", "--match", "v*", from],
        ) else {
            return Ok(None);
        };
        let tag = tag.trim().to_owned();
        let target = git(root, &["rev-list", "-n", "1", &tag])?;
        if target.trim() != head {
            return Ok(Some(tag));
        }
    }
    Ok(None)
}

#[derive(Debug, PartialEq)]
struct Commit {
    hash: String,
    kind: String,
    scope: Option<String>,
    breaking: bool,
    description: String,
}

fn parse_log(log: &str) -> Vec<Commit> {
    log.lines()
        .filter_map(|line| {
            let (hash, subject) = line.split_once(FIELD)?;
            parse_commit(hash, subject)
        })
        .collect()
}

/// Reads a `type(scope)!: description` subject. Subjects that do not follow
/// the format are skipped.
fn parse_commit(hash: &str, subject: &str) -> Option<Commit> {
    let (head, description) = subject.split_once(": ")?;
    let (head, breaking) = match head.strip_suffix('!') {
        Some(head) => (head, true),
        None => (head, false),
    };
    let (kind, scope) = match head.split_once('(') {
        Some((kind, scope)) => (kind, Some(scope.strip_suffix(')')?)),
        None => (head, None),
    };
    if kind.is_empty() || !kind.chars().all(|c| c.is_ascii_lowercase()) {
        return None;
    }
    Some(Commit {
        hash: hash.to_owned(),
        kind: kind.to_owned(),
        scope: scope.map(str::to_owned),
        breaking,
        description: description.trim().to_owned(),
    })
}

/// The headings of the release notes, in order.
const SECTIONS: [&str; 5] = [
    "Breaking changes",
    "Features",
    "Fixes",
    "Performance",
    "Build and packaging",
];

/// The heading a commit is listed under, if any.
fn section(commit: &Commit) -> Option<&'static str> {
    if commit.scope.as_deref() == Some(WEBSITE_SCOPE) {
        return None;
    }
    if commit.breaking {
        return Some("Breaking changes");
    }
    if !matches!(commit.kind.as_str(), "feat" | "fix" | "perf") {
        return None;
    }
    if commit
        .scope
        .as_deref()
        .is_some_and(|s| BUILD_SCOPES.contains(&s))
    {
        return Some("Build and packaging");
    }
    Some(match commit.kind.as_str() {
        "feat" => "Features",
        "fix" => "Fixes",
        _ => "Performance",
    })
}

fn notes(commits: &[Commit], since: Option<&str>) -> String {
    let mut out = String::new();
    for title in SECTIONS {
        let entries: Vec<&Commit> = commits
            .iter()
            .filter(|c| section(c) == Some(title))
            .collect();
        if entries.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&format!("## {title}\n\n"));
        for commit in entries {
            match &commit.scope {
                Some(scope) => out.push_str(&format!(
                    "- **{scope}:** {} ({})\n",
                    commit.description, commit.hash
                )),
                None => out.push_str(&format!("- {} ({})\n", commit.description, commit.hash)),
            }
        }
    }
    if out.is_empty() {
        out = match since {
            Some(tag) => format!("No changes to the program since {tag}.\n"),
            None => "No changes to the program.\n".into(),
        };
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn commit(subject: &str) -> Commit {
        parse_commit("abc1234", subject).expect(subject)
    }

    #[test]
    fn parses_conventional_subjects() {
        assert_eq!(
            commit("fix(capture): reduce image capture time"),
            Commit {
                hash: "abc1234".into(),
                kind: "fix".into(),
                scope: Some("capture".into()),
                breaking: false,
                description: "reduce image capture time".into(),
            }
        );
        let plain = commit("feat: onion skinning");
        assert_eq!(plain.scope, None);
        assert!(commit("feat(ui)!: drop the light theme").breaking);
        assert!(commit("feat!: new project layout").breaking);
    }

    #[test]
    fn skips_other_subjects() {
        for subject in [
            "Merge branch 'main'",
            "wip",
            "Feat(ui): x",
            "feat(ui: x",
            ": x",
        ] {
            assert_eq!(parse_commit("abc1234", subject), None, "{subject}");
        }
    }

    #[test]
    fn parses_git_log_output() {
        let log = format!("aaa{FIELD}feat(ui): a\nbbb{FIELD}fix: b\n");
        let commits = parse_log(&log);
        assert_eq!(commits.len(), 2);
        assert_eq!(commits[0].hash, "aaa");
        assert_eq!(commits[1].description, "b");
    }

    #[test]
    fn groups_commits_into_sections() {
        let commits = [
            commit("feat(ui): customizable sidebar"),
            commit("fix(capture): reduce image capture time"),
            commit("feat(ci): publish releases"),
            commit("docs(spec): explain releases"),
            commit("refactor(camera): simplify"),
            commit("feat(project)!: new layout"),
            commit("perf: faster playback"),
        ];
        assert_eq!(
            notes(&commits, Some("v2026.11.0")),
            "## Breaking changes\n\n- **project:** new layout (abc1234)\n\n\
             ## Features\n\n- **ui:** customizable sidebar (abc1234)\n\n\
             ## Fixes\n\n- **capture:** reduce image capture time (abc1234)\n\n\
             ## Performance\n\n- faster playback (abc1234)\n\n\
             ## Build and packaging\n\n- **ci:** publish releases (abc1234)\n"
        );
    }

    #[test]
    fn leaves_out_the_website() {
        for subject in [
            "feat(website): x",
            "fix(website): x",
            "perf(website): x",
            "feat(website)!: x",
        ] {
            assert_eq!(section(&commit(subject)), None, "{subject}");
        }
    }

    #[test]
    fn says_when_nothing_changed() {
        let commits = [commit("docs: typo")];
        assert_eq!(
            notes(&commits, Some("v2026.11.0")),
            "No changes to the program since v2026.11.0.\n"
        );
        assert_eq!(notes(&[], None), "No changes to the program.\n");
    }
}
