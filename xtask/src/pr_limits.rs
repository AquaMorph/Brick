//! Applies the pull request rules of CONTRIBUTING.md that a machine can
//! (B37): the open pull request limit, the conflict window, and the 72 hour
//! close window that follows a triage notice. They apply to everyone but the
//! logins in `.github/TRIAGE_EXEMPTIONS.td`, those with write access, and
//! bots. GitHub is reached through `gh api`, which takes its token from
//! `GH_TOKEN`. Adapted from T3 Code's script (MIT, Copyright (c) 2026 T3
//! Tools Inc.).

use std::collections::{HashMap, HashSet};
use std::process::Command;
use std::thread::sleep;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::Value;

use crate::edsdk::workspace_root;

const HOUR: i64 = 60 * 60;
const OPEN_LIMIT: usize = 3;
const CONFLICT_IDLE: i64 = 7 * 24 * HOUR;
const NOTICE: i64 = 72 * HOUR;
// A first run meets the whole backlog. These keep one run from flooding
// watchers or GitHub's limit on how fast a token may comment.
const MAX_REQUESTS_PER_RUN: usize = 100;
const MAX_CLOSES_PER_RUN: usize = 50;
// A last look that ends in "not today" closes nothing, so the looks need a
// cap of their own.
const MAX_RECHECKS_PER_RUN: usize = 150;
const WRITE_PAUSE: Duration = Duration::from_secs(1);
// About how long GitHub takes to work out whether every open pull request
// merges.
const MERGEABLE_WAIT: Duration = Duration::from_secs(150);
const READ_ATTEMPTS: u32 = 4;
const READ_RETRY: Duration = Duration::from_secs(5);
// GitHub stamps a label event and the pull request's updatedAt a second or
// two apart.
const SAME_MOMENT: i64 = 15;

const REBASE_LABEL: &str = "needs-rebase";
const CLOSING_LABEL: &str = "triage:closing";
const KEEP_OPEN_LABEL: &str = "triage:keep-open";
const WRITE_PERMISSIONS: [&str; 3] = ["admin", "maintain", "write"];
const EXEMPTIONS_PATH: &str = ".github/TRIAGE_EXEMPTIONS.td";

const SWEEP_QUERY: &str = "
  query ($owner: String!, $repo: String!, $cursor: String) {
    repository(owner: $owner, name: $repo) {
      pullRequests(states: OPEN, first: 50, after: $cursor) {
        pageInfo { hasNextPage endCursor }
        nodes {
          number
          mergeable
          baseRefName
          updatedAt
          author { __typename login }
          labels(first: 100) { nodes { name } }
          timelineItems(itemTypes: [LABELED_EVENT], last: 20) {
            nodes { ... on LabeledEvent { createdAt label { name } } }
          }
        }
      }
    }
  }";

const RECHECK_QUERY: &str = "
  query ($owner: String!, $repo: String!, $number: Int!) {
    repository(owner: $owner, name: $repo) {
      pullRequest(number: $number) {
        state
        mergeable
        updatedAt
        labels(first: 100) { nodes { name } }
      }
    }
  }";

const AUTHOR_OPEN_PRS_QUERY: &str = "
  query ($q: String!) {
    search(query: $q, type: ISSUE, first: 50) {
      nodes { ... on PullRequest { number } }
    }
  }";

pub fn run(args: &[&str]) -> Result<(), String> {
    let (task, dry_run) = match args {
        [task] => (*task, false),
        [task, "--dry-run"] => (*task, true),
        _ => return Err("usage: cargo xtask pr-limits sweep|open [--dry-run]".into()),
    };
    let repository = std::env::var("GITHUB_REPOSITORY")
        .map_err(|_| "GITHUB_REPOSITORY names no repository, such as AquaMorph/Brick")?;
    let repo = Repo::parse(&repository)?;
    match task {
        "sweep" => sweep(&repo, dry_run),
        "open" => enforce_open_limit(&repo, dry_run),
        _ => Err(format!("unknown pr-limits task {task:?}")),
    }
}

struct Repo {
    owner: String,
    name: String,
}

impl Repo {
    fn parse(repository: &str) -> Result<Self, String> {
        let (owner, name) = repository
            .split_once('/')
            .ok_or_else(|| format!("{repository:?} is not owner/name"))?;
        Ok(Self {
            owner: owner.into(),
            name: name.into(),
        })
    }

    fn path(&self) -> String {
        format!("repos/{}/{}", self.owner, self.name)
    }

    fn guide_link(&self, anchor: &str) -> String {
        format!(
            "https://github.com/{}/{}/blob/main/CONTRIBUTING.md#{anchor}",
            self.owner, self.name
        )
    }
}

/// An open pull request, as the sweep reads it.
#[derive(Clone, Debug, Default)]
struct PullRequest {
    number: u64,
    mergeable: String,
    base: String,
    updated_at: i64,
    /// None for a deleted account.
    author: Option<String>,
    bot: bool,
    labels: Vec<String>,
    /// Each label added, by name, and when.
    labeled: Vec<(String, i64)>,
}

impl PullRequest {
    fn from_json(node: &Value) -> Result<Self, String> {
        let author = &node["author"];
        Ok(Self {
            number: node["number"]
                .as_u64()
                .ok_or("a pull request has no number")?,
            mergeable: string(&node["mergeable"]),
            base: string(&node["baseRefName"]),
            updated_at: time(&node["updatedAt"])?,
            author: author["login"].as_str().map(str::to_owned),
            bot: author["__typename"].as_str() == Some("Bot"),
            labels: label_names(&node["labels"]),
            labeled: node["timelineItems"]["nodes"]
                .as_array()
                .map(|events| {
                    events
                        .iter()
                        .filter_map(|event| {
                            let name = event["label"]["name"].as_str()?;
                            let at = parse_time(event["createdAt"].as_str()?)?;
                            Some((name.to_owned(), at))
                        })
                        .collect()
                })
                .unwrap_or_default(),
        })
    }

    fn has(&self, label: &str) -> bool {
        self.labels.iter().any(|name| name == label)
    }

    /// When `label` was last added, if the events read show it.
    fn labeled_at(&self, label: &str) -> Option<i64> {
        self.labeled
            .iter()
            .rev()
            .find(|(name, _)| name == label)
            .map(|(_, at)| *at)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Action {
    Skip,
    UnknownNotice,
    ClearNotice,
    CloseNotice,
    ClearRebase,
    CloseConflict,
    RequestRebase,
}

impl Action {
    fn name(self) -> &'static str {
        match self {
            Self::Skip => "skip",
            Self::UnknownNotice => "unknown-notice",
            Self::ClearNotice => "clear-notice",
            Self::CloseNotice => "close-notice",
            Self::ClearRebase => "clear-rebase",
            Self::CloseConflict => "close-conflict",
            Self::RequestRebase => "request-rebase",
        }
    }

    fn closes(self) -> bool {
        matches!(self, Self::CloseNotice | Self::CloseConflict)
    }
}

/// The whole policy for the two windows. Activity is anything that moves the
/// pull request's updatedAt: a push, a comment, a review, a label. Nobody can
/// set that time, so nothing here trusts the author.
fn decide(pr: &PullRequest, exemptions: &HashSet<String>, now: i64) -> Action {
    if pr.has(KEEP_OPEN_LABEL) {
        return Action::Skip;
    }

    if pr.has(CLOSING_LABEL) {
        let Some(since) = pr.labeled_at(CLOSING_LABEL) else {
            return Action::UnknownNotice;
        };
        // Any activity after the notice sends the pull request back to triage.
        if pr.updated_at - since > SAME_MOMENT {
            return Action::ClearNotice;
        }
        return if now - since >= NOTICE {
            Action::CloseNotice
        } else {
            Action::Skip
        };
    }

    // A deleted account has no author, and is held to the rules like anyone
    // outside the project.
    let exempt = pr.bot
        || pr
            .author
            .as_ref()
            .is_some_and(|login| exemptions.contains(&login.to_lowercase()));
    let conflicting = pr.mergeable == "CONFLICTING";
    if pr.has(REBASE_LABEL) {
        if exempt || pr.mergeable == "MERGEABLE" {
            return Action::ClearRebase;
        }
        // Activity restarts the seven days and keeps the label, so a pull
        // request is asked to rebase once.
        let idle = now - pr.updated_at >= CONFLICT_IDLE;
        return if idle && conflicting {
            Action::CloseConflict
        } else {
            Action::Skip
        };
    }
    if !exempt && conflicting {
        Action::RequestRebase
    } else {
        Action::Skip
    }
}

/// The exempt logins, lower case. Fails closed: a missing, empty, or
/// malformed list must never read as "nobody is exempt".
fn parse_exemptions(text: &str) -> Result<HashSet<String>, String> {
    let mut logins = HashSet::new();
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let login = line
            .strip_prefix("github:")
            .filter(|login| valid_login(login))
            .ok_or_else(|| format!("{EXEMPTIONS_PATH}: malformed entry {line:?}"))?;
        if !logins.insert(login.to_lowercase()) {
            return Err(format!("{EXEMPTIONS_PATH}: duplicate entry {line:?}"));
        }
    }
    if logins.is_empty() {
        return Err(format!("{EXEMPTIONS_PATH}: no entries"));
    }
    Ok(logins)
}

fn read_exemptions() -> Result<HashSet<String>, String> {
    let path = workspace_root().join(EXEMPTIONS_PATH);
    let text = std::fs::read_to_string(&path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    parse_exemptions(&text)
}

/// A GitHub login: letters, digits, and single hyphens between them, at most
/// 39 characters.
fn valid_login(login: &str) -> bool {
    let bytes = login.as_bytes();
    (1..=39).contains(&bytes.len())
        && bytes
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || *b == b'-')
        && bytes.first() != Some(&b'-')
        && bytes.last() != Some(&b'-')
        && !login.contains("--")
}

/// Seconds since the Unix epoch of a GitHub time, such as
/// `2026-12-13T23:49:26Z`.
fn parse_time(text: &str) -> Option<i64> {
    let (date, clock) = text.strip_suffix('Z')?.split_once('T')?;
    let mut date = date.splitn(3, '-').map(str::parse::<i64>);
    let (year, month, day) = (date.next()?.ok()?, date.next()?.ok()?, date.next()?.ok()?);
    let mut clock = clock.splitn(3, ':');
    let hour: i64 = clock.next()?.parse().ok()?;
    let minute: i64 = clock.next()?.parse().ok()?;
    // Fractions of a second, when given, are dropped.
    let second: i64 = clock.next()?.split('.').next()?.parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    // Howard Hinnant's days_from_civil.
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let yoe = year.rem_euclid(400);
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + hour * 3_600 + minute * 60 + second)
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs().try_into().unwrap_or(i64::MAX))
}

fn string(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

fn time(value: &Value) -> Result<i64, String> {
    value
        .as_str()
        .and_then(parse_time)
        .ok_or_else(|| format!("{value} is not a time"))
}

fn label_names(labels: &Value) -> Vec<String> {
    labels["nodes"]
        .as_array()
        .map(|nodes| {
            nodes
                .iter()
                .filter_map(|label| label["name"].as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

/// Runs `gh` and returns what it printed, or what it said went wrong.
fn gh(args: &[&str]) -> Result<String, String> {
    let output = Command::new("gh")
        .args(args)
        .output()
        .map_err(|error| format!("cannot run gh: {error}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    }
}

/// A GraphQL read. GitHub answers a heavy list request with a 502 now and
/// then, and one of those must not end the run. Only reads go through here:
/// repeating a read is safe, repeating a comment is not.
fn graphql(query: &str, fields: &[String]) -> Result<Value, String> {
    let query = format!("query={query}");
    let mut args = vec!["api", "graphql", "-f", &query];
    for field in fields {
        // -F reads numbers as numbers; every string here goes by -f.
        args.push(if field.starts_with("number=") {
            "-F"
        } else {
            "-f"
        });
        args.push(field);
    }
    for attempt in 1..=READ_ATTEMPTS {
        match gh(&args) {
            Ok(out) => {
                let value: Value = serde_json::from_str(&out)
                    .map_err(|error| format!("GitHub's answer is not JSON: {error}"))?;
                return Ok(value["data"].clone());
            }
            Err(error) if attempt < READ_ATTEMPTS && error.contains("HTTP 5") => {
                sleep(READ_RETRY * attempt);
            }
            Err(error) => return Err(error),
        }
    }
    unreachable!("the last attempt returns")
}

fn comment(repo: &Repo, number: u64, body: &str) -> Result<(), String> {
    let path = format!("{}/issues/{number}/comments", repo.path());
    gh(&["api", &path, "-f", &format!("body={body}"), "--silent"]).map(drop)
}

fn add_label(repo: &Repo, number: u64, label: &str) -> Result<(), String> {
    let path = format!("{}/issues/{number}/labels", repo.path());
    gh(&["api", &path, "-f", &format!("labels[]={label}"), "--silent"]).map(drop)
}

fn remove_label(repo: &Repo, number: u64, label: &str) -> Result<(), String> {
    let path = format!("{}/issues/{number}/labels/{label}", repo.path());
    match gh(&["api", "-X", "DELETE", &path, "--silent"]) {
        Err(error) if !error.contains("HTTP 404") => Err(error),
        _ => Ok(()),
    }
}

fn close_with_comment(repo: &Repo, number: u64, body: &str) -> Result<(), String> {
    comment(repo, number, body)?;
    let path = format!("{}/pulls/{number}", repo.path());
    gh(&[
        "api",
        "-X",
        "PATCH",
        &path,
        "-f",
        "state=closed",
        "--silent",
    ])
    .map(drop)
}

fn list_open(repo: &Repo) -> Result<Vec<PullRequest>, String> {
    let mut prs = Vec::new();
    let mut cursor: Option<String> = None;
    loop {
        let mut fields = vec![
            format!("owner={}", repo.owner),
            format!("repo={}", repo.name),
        ];
        if let Some(cursor) = &cursor {
            fields.push(format!("cursor={cursor}"));
        }
        let data = graphql(SWEEP_QUERY, &fields)?;
        let page = &data["repository"]["pullRequests"];
        for node in page["nodes"].as_array().into_iter().flatten() {
            prs.push(PullRequest::from_json(node)?);
        }
        if page["pageInfo"]["hasNextPage"].as_bool() != Some(true) {
            return Ok(prs);
        }
        cursor = page["pageInfo"]["endCursor"].as_str().map(str::to_owned);
    }
}

fn sweep(repo: &Repo, dry_run: bool) -> Result<(), String> {
    let exemptions = read_exemptions()?;
    // GitHub computes mergeability lazily and forgets it whenever the base
    // moves. Asking starts the computation, so ask once more. A pull request
    // that is still unknown waits for tomorrow's run.
    let mut prs = list_open(repo)?;
    if prs.iter().any(|pr| pr.mergeable == "UNKNOWN") {
        sleep(MERGEABLE_WAIT);
        prs = list_open(repo)?;
    }

    let now = now();
    // Start further down the list each day. The step is no larger than a
    // run's cap, so a cap that is reached cannot leave the same pull requests
    // waiting behind the same others every day.
    if !prs.is_empty() {
        let day = usize::try_from(now / (24 * HOUR)).unwrap_or_default();
        let start = day.wrapping_mul(MAX_RECHECKS_PER_RUN) % prs.len();
        prs.rotate_left(start);
    }
    let mut count: HashMap<Action, usize> = HashMap::new();
    let mut rechecks = 0;
    for pr in &prs {
        let number = pr.number;
        let mut action = decide(pr, &exemptions, now);
        match action {
            Action::Skip => continue,
            Action::UnknownNotice => {
                println!(
                    "::warning::#{number}: cannot tell when {CLOSING_LABEL} was applied, leaving it open."
                );
                continue;
            }
            Action::RequestRebase
                if count.get(&action).copied().unwrap_or(0) >= MAX_REQUESTS_PER_RUN =>
            {
                continue;
            }
            _ => {}
        }
        if action.closes() {
            let closed = count.get(&Action::CloseConflict).copied().unwrap_or(0)
                + count.get(&Action::CloseNotice).copied().unwrap_or(0);
            if closed >= MAX_CLOSES_PER_RUN || rechecks >= MAX_RECHECKS_PER_RUN {
                continue;
            }
            rechecks += 1;
            // The list is minutes old by now. Closing is the one step worth a
            // second look.
            let fields = [
                format!("owner={}", repo.owner),
                format!("repo={}", repo.name),
                format!("number={number}"),
            ];
            let fresh = graphql(RECHECK_QUERY, &fields)?;
            let fresh = &fresh["repository"]["pullRequest"];
            if fresh["state"].as_str() != Some("OPEN") {
                continue;
            }
            // A merge to the base can resolve a conflict without touching the
            // pull request, so this is read again too. An answer that is not
            // ready yet reads as "not conflicting" and waits for tomorrow.
            let fresh = PullRequest {
                mergeable: string(&fresh["mergeable"]),
                updated_at: time(&fresh["updatedAt"])?,
                labels: label_names(&fresh["labels"]),
                ..pr.clone()
            };
            action = decide(&fresh, &exemptions, now);
            if !action.closes() {
                continue;
            }
        }

        *count.entry(action).or_default() += 1;
        println!(
            "#{number} {}{}",
            action.name(),
            if dry_run { " (dry run)" } else { "" }
        );
        if dry_run {
            continue;
        }

        let base = &pr.base;
        match action {
            Action::RequestRebase => {
                // The request goes first: a label without it would start a
                // clock nobody was told about.
                comment(
                    repo,
                    number,
                    &format!(
                        "This pull request conflicts with `{base}`. Rebase it or merge `{base}` into it. If it still conflicts after 7 days with no activity, it will be closed automatically.\n\nSee the [conflict window]({}).",
                        repo.guide_link("conflict-window")
                    ),
                )?;
                add_label(repo, number, REBASE_LABEL)?;
            }
            Action::ClearRebase => remove_label(repo, number, REBASE_LABEL)?,
            Action::ClearNotice => remove_label(repo, number, CLOSING_LABEL)?,
            Action::CloseConflict => {
                close_with_comment(
                    repo,
                    number,
                    &format!(
                        "Closing: this pull request still conflicts with `{base}` and has had no activity for 7 days since the rebase request.\n\nTo continue, rebase the branch and open a new pull request that links this one. See the [conflict window]({}).",
                        repo.guide_link("conflict-window")
                    ),
                )?;
                // Without this a maintainer's reopen would be closed again by
                // the next run.
                remove_label(repo, number, REBASE_LABEL)?;
            }
            Action::CloseNotice => {
                close_with_comment(
                    repo,
                    number,
                    &format!(
                        "Closing: 72 hours have passed since the triage notice above with no activity on this pull request.\n\nTo ask for reconsideration, address the notice and comment here, or open a focused replacement pull request that links this one. See [closure and reconsideration]({}).",
                        repo.guide_link("closure-and-reconsideration")
                    ),
                )?;
                remove_label(repo, number, CLOSING_LABEL)?;
            }
            Action::Skip | Action::UnknownNotice => {}
        }
        sleep(WRITE_PAUSE);
    }

    let mut summary: Vec<String> = count
        .iter()
        .map(|(action, n)| format!("{n} {}", action.name()))
        .collect();
    summary.sort();
    println!(
        "{}{} pull requests read: {}.",
        if dry_run { "Dry run. " } else { "" },
        prs.len(),
        if summary.is_empty() {
            "nothing to do".to_owned()
        } else {
            summary.join(", ")
        }
    );
    Ok(())
}

/// Closes a pull request just opened, or reopened by its author, when its
/// author already has the limit of others open. Every read throws on
/// failure, and a failure closes nothing.
fn enforce_open_limit(repo: &Repo, dry_run: bool) -> Result<(), String> {
    let path =
        std::env::var("GITHUB_EVENT_PATH").map_err(|_| "GITHUB_EVENT_PATH names no event file")?;
    let event: Value = serde_json::from_str(
        &std::fs::read_to_string(&path).map_err(|error| format!("cannot read {path}: {error}"))?,
    )
    .map_err(|error| format!("{path} is not JSON: {error}"))?;
    let pr = &event["pull_request"];
    let number = pr["number"]
        .as_u64()
        .ok_or("the event names no pull request")?;
    let author = pr["user"]["login"]
        .as_str()
        .ok_or("the pull request has no author")?;

    if pr["user"]["type"].as_str() == Some("Bot") {
        return Ok(());
    }
    if read_exemptions()?.contains(&author.to_lowercase()) {
        return Ok(());
    }
    let permission = gh(&[
        "api",
        &format!("{}/collaborators/{author}/permission", repo.path()),
        "--jq",
        ".permission",
    ])?;
    if WRITE_PERMISSIONS.contains(&permission.trim()) {
        return Ok(());
    }
    if pr["labels"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|label| label["name"].as_str() == Some(KEEP_OPEN_LABEL))
    {
        return Ok(());
    }
    // Someone else reopening a pull request is a maintainer overriding the
    // limit.
    let reopened = event["action"].as_str() == Some("reopened");
    let sender = event["sender"]["login"].as_str().unwrap_or_default();
    if reopened && !sender.eq_ignore_ascii_case(author) {
        return Ok(());
    }

    let q = format!(
        "q=repo:{}/{} is:pr is:open author:{author} sort:created-asc",
        repo.owner, repo.name
    );
    let data = graphql(AUTHOR_OPEN_PRS_QUERY, &[q])?;
    // A new pull request counts only the older ones, so two opened together
    // cannot close each other.
    let others = data["search"]["nodes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|node| node["number"].as_u64())
        .filter(|&other| {
            if reopened {
                other != number
            } else {
                other < number
            }
        })
        .count();
    if others < OPEN_LIMIT {
        println!("PR #{number}: {author} has {others} other open pull requests.");
        return Ok(());
    }
    if dry_run {
        println!(
            "::notice::Dry run. PR #{number} would close: {author} has {others} other open pull requests."
        );
        return Ok(());
    }

    close_with_comment(
        repo,
        number,
        &format!(
            "Closing: {author} already has {OPEN_LIMIT} or more open pull requests here, which is the limit for contributors outside the project.\n\nOnce one of them is merged or closed, open this again. See the [open pull request limit]({}).",
            repo.guide_link("open-pr-limit")
        ),
    )?;
    println!("PR #{number}: closed, {author} has {others} other open pull requests.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_000 * 24 * HOUR;

    fn exemptions() -> HashSet<String> {
        HashSet::from(["owner".to_owned()])
    }

    fn pr(author: &str, mergeable: &str, labels: &[&str]) -> PullRequest {
        PullRequest {
            number: 1,
            mergeable: mergeable.into(),
            base: "main".into(),
            updated_at: NOW,
            author: Some(author.into()),
            labels: labels.iter().map(|label| (*label).to_owned()).collect(),
            ..PullRequest::default()
        }
    }

    #[test]
    fn the_exemptions_file_reads() {
        assert!(read_exemptions().is_ok_and(|logins| !logins.is_empty()));
    }

    #[test]
    fn exemptions_fail_closed() {
        assert!(parse_exemptions("# only a comment\n").is_err());
        assert!(parse_exemptions("github:-bad\n").is_err());
        assert!(parse_exemptions("someone\n").is_err());
        assert!(parse_exemptions("github:a\ngithub:A\n").is_err());
        assert_eq!(
            parse_exemptions("# team\ngithub:Some-One\n\n").unwrap(),
            HashSet::from(["some-one".to_owned()])
        );
    }

    #[test]
    fn times_are_read() {
        assert_eq!(parse_time("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_time("2026-12-13T23:49:26Z"), Some(1_797_205_766));
        assert_eq!(parse_time("2000-03-01T00:00:00.5Z"), Some(951_868_800));
        assert_eq!(parse_time("2026-13-01T00:00:00Z"), None);
        assert_eq!(parse_time("yesterday"), None);
    }

    #[test]
    fn a_conflict_outside_the_project_is_asked_to_rebase() {
        let e = exemptions();
        assert_eq!(
            decide(&pr("someone", "CONFLICTING", &[]), &e, NOW),
            Action::RequestRebase
        );
        assert_eq!(
            decide(&pr("Owner", "CONFLICTING", &[]), &e, NOW),
            Action::Skip
        );
        let bot = PullRequest {
            bot: true,
            ..pr("dependabot", "CONFLICTING", &[])
        };
        assert_eq!(decide(&bot, &e, NOW), Action::Skip);
        let deleted = PullRequest {
            author: None,
            ..pr("", "CONFLICTING", &[])
        };
        assert_eq!(decide(&deleted, &e, NOW), Action::RequestRebase);
        assert_eq!(
            decide(&pr("someone", "MERGEABLE", &[]), &e, NOW),
            Action::Skip
        );
    }

    #[test]
    fn a_rebase_request_closes_after_a_quiet_week() {
        let e = exemptions();
        let quiet = PullRequest {
            updated_at: NOW - CONFLICT_IDLE,
            ..pr("someone", "CONFLICTING", &[REBASE_LABEL])
        };
        assert_eq!(decide(&quiet, &e, NOW), Action::CloseConflict);
        let busy = PullRequest {
            updated_at: NOW - HOUR,
            ..quiet.clone()
        };
        assert_eq!(decide(&busy, &e, NOW), Action::Skip);
        let unknown = PullRequest {
            mergeable: "UNKNOWN".into(),
            ..quiet.clone()
        };
        assert_eq!(decide(&unknown, &e, NOW), Action::Skip);
        let fixed = PullRequest {
            mergeable: "MERGEABLE".into(),
            ..quiet
        };
        assert_eq!(decide(&fixed, &e, NOW), Action::ClearRebase);
    }

    #[test]
    fn a_triage_notice_closes_after_three_quiet_days() {
        let e = exemptions();
        let since = NOW - NOTICE;
        let notice = PullRequest {
            updated_at: since + 2,
            labeled: vec![(CLOSING_LABEL.into(), since)],
            ..pr("owner", "MERGEABLE", &[CLOSING_LABEL])
        };
        assert_eq!(decide(&notice, &e, NOW), Action::CloseNotice);
        assert_eq!(decide(&notice, &e, NOW - HOUR), Action::Skip);
        let answered = PullRequest {
            updated_at: since + HOUR,
            ..notice.clone()
        };
        assert_eq!(decide(&answered, &e, NOW), Action::ClearNotice);
        let unknown = PullRequest {
            labeled: Vec::new(),
            ..notice.clone()
        };
        assert_eq!(decide(&unknown, &e, NOW), Action::UnknownNotice);
        let kept = PullRequest {
            labels: vec![CLOSING_LABEL.into(), KEEP_OPEN_LABEL.into()],
            ..notice
        };
        assert_eq!(decide(&kept, &e, NOW), Action::Skip);
    }
}
