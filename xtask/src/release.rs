//! Readies a release (B17): works out the next version (B8) from today's
//! date and the version tags of this month, writes it to the workspace and
//! the lock file, commits it, and tags the commit for the release workflow
//! (B9). Nothing is pushed.

use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::edsdk::workspace_root;

/// The subject of the commit that sets the version, which the commit rules
/// accept (B11) and the release notes leave out (B10).
fn subject(version: &str) -> String {
    format!("chore(release): version {version}")
}

pub fn run() -> Result<(), String> {
    let root = workspace_root();
    let changed = git(&root, &["status", "--porcelain", "--untracked-files=no"])?;
    if !changed.trim().is_empty() {
        return Err(format!(
            "commit or stash these changes before a release:\n{}",
            changed.trim_end()
        ));
    }
    let (year, month) = year_month(now());
    let tags = git(&root, &["tag", "--list", &format!("v{year}.{month}.*")])?;
    let version = next_version(year, month, tags.lines());
    let tag = format!("v{version}");

    let manifest = root.join("Cargo.toml");
    let lock = root.join("Cargo.lock");
    let old = workspace_version(&read(&manifest)?)
        .ok_or("Cargo.toml has no version under [workspace.package]")?;
    if old != version {
        write(
            &manifest,
            &set_workspace_version(&read(&manifest)?, &version)?,
        )?;
        let members = members(&root)?;
        write(
            &lock,
            &set_lock_versions(&read(&lock)?, &members, &old, &version),
        )?;
        git(&root, &["add", "Cargo.toml", "Cargo.lock"])?;
        git(&root, &["commit", "--quiet", "-m", &subject(&version)])?;
        eprintln!("set the version from {old} to {version}");
    }
    git(
        &root,
        &["tag", "-a", &tag, "-m", &format!("Brick {version}")],
    )?;
    eprintln!("tagged {tag}; publish it with: git push --atomic origin HEAD {tag}");
    // The release workflow reads the version from here.
    println!("{version}");
    Ok(())
}

/// The version after this month's releases: `YEAR.MONTH.RELEASE`, where
/// `RELEASE` follows the highest of `tags` for the month, or is `0` (B8).
fn next_version<'a>(year: i64, month: i64, tags: impl IntoIterator<Item = &'a str>) -> String {
    let prefix = format!("v{year}.{month}.");
    let release = tags
        .into_iter()
        .filter_map(|tag| tag.trim().strip_prefix(&prefix)?.parse::<u32>().ok())
        .max()
        .map_or(0, |last| last + 1);
    format!("{year}.{month}.{release}")
}

/// Seconds since the Unix epoch.
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// The year and month in UTC of a time in seconds since the Unix epoch.
fn year_month(seconds: u64) -> (i64, i64) {
    // Howard Hinnant's civil_from_days.
    let z = (seconds / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(month <= 2), month)
}

/// The line of the version under `[workspace.package]`, by index.
fn version_line(manifest: &str) -> Option<usize> {
    let mut in_package = false;
    for (index, line) in manifest.lines().enumerate() {
        let line = line.trim();
        if line.starts_with('[') {
            in_package = line == "[workspace.package]";
        } else if in_package && line.starts_with("version") {
            return Some(index);
        }
    }
    None
}

fn workspace_version(manifest: &str) -> Option<String> {
    let line = manifest.lines().nth(version_line(manifest)?)?;
    let (_, value) = line.split_once('=')?;
    Some(value.trim().trim_matches('"').to_owned())
}

fn set_workspace_version(manifest: &str, version: &str) -> Result<String, String> {
    let index =
        version_line(manifest).ok_or("Cargo.toml has no version under [workspace.package]")?;
    Ok(replace_line(
        manifest,
        index,
        &format!("version = \"{version}\""),
    ))
}

/// Sets the version of the workspace's own packages in the lock file: those
/// named in `members` at the `old` version, which have no `source`.
fn set_lock_versions(lock: &str, members: &[String], old: &str, version: &str) -> String {
    let old_line = format!("version = \"{old}\"");
    let mut out = String::with_capacity(lock.len());
    let mut name: Option<&str> = None;
    for line in lock.split_inclusive('\n') {
        let trimmed = line.trim_end();
        if trimmed == "[[package]]" {
            name = None;
        } else if let Some(value) = trimmed.strip_prefix("name = ") {
            name = Some(value.trim_matches('"'));
        } else if trimmed == old_line && name.is_some_and(|n| members.iter().any(|m| m == n)) {
            out.push_str(&line.replacen(old, version, 1));
            continue;
        }
        out.push_str(line);
    }
    out
}

/// The names of the workspace's packages.
fn members(root: &Path) -> Result<Vec<String>, String> {
    let output = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
        .args([
            "metadata",
            "--format-version",
            "1",
            "--no-deps",
            "--offline",
        ])
        .current_dir(root)
        .output()
        .map_err(|e| format!("cannot run cargo metadata: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "cargo metadata failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let metadata: serde_json::Value = serde_json::from_slice(&output.stdout)
        .map_err(|e| format!("cargo metadata printed invalid JSON: {e}"))?;
    Ok(metadata["packages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|package| package["name"].as_str().map(str::to_owned))
        .collect())
}

fn replace_line(text: &str, index: usize, with: &str) -> String {
    text.split_inclusive('\n')
        .enumerate()
        .map(|(i, line)| {
            if i == index {
                let ending = &line[line.trim_end_matches(['\r', '\n']).len()..];
                format!("{with}{ending}")
            } else {
                line.to_owned()
            }
        })
        .collect()
}

fn read(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))
}

fn write(path: &Path, contents: &str) -> Result<(), String> {
    fs::write(path, contents).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

fn git(root: &Path, args: &[&str]) -> Result<String, String> {
    let output = Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .map_err(|e| format!("cannot run git: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    String::from_utf8(output.stdout).map_err(|e| format!("git printed invalid UTF-8: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_month_starts_at_release_zero() {
        assert_eq!(next_version(2026, 12, []), "2026.12.0");
        assert_eq!(
            next_version(2026, 12, ["v2026.11.0", "v2026.11.1"]),
            "2026.12.0"
        );
    }

    #[test]
    fn a_release_follows_the_highest_of_its_month() {
        let tags = [
            "v2026.12.0",
            "v2026.12.10",
            "v2026.12.2",
            "v2026.1.5",
            "v2026.12.x",
        ];
        assert_eq!(next_version(2026, 12, tags), "2026.12.11");
        // v2026.1.* is January, not a prefix of the month's tags.
        assert_eq!(next_version(2026, 1, tags), "2026.1.6");
    }

    #[test]
    fn months_are_read_in_utc() {
        assert_eq!(year_month(0), (1970, 1));
        assert_eq!(year_month(951_782_400), (2000, 2)); // 2000-02-29
        assert_eq!(year_month(1_798_761_599), (2026, 12)); // 2026-12-31 23:59:59
        assert_eq!(year_month(1_798_761_600), (2027, 1));
    }

    #[test]
    fn the_workspace_version_is_set_alone() {
        let manifest = "[package]\nversion = \"1.0.0\"\n\n[workspace.package]\nversion = \"2026.11.0\"\nedition = \"2024\"\n";
        assert_eq!(workspace_version(manifest).as_deref(), Some("2026.11.0"));
        let set = set_workspace_version(manifest, "2026.12.0").unwrap();
        assert_eq!(set, manifest.replace("2026.11.0", "2026.12.0"));
        assert!(set_workspace_version("[package]\nversion = \"1\"\n", "2").is_err());
    }

    #[test]
    fn the_lock_file_sets_only_the_workspace_packages() {
        let lock = "\
[[package]]
name = \"brick\"
version = \"2026.11.0\"
dependencies = [
 \"other\",
]

[[package]]
name = \"other\"
version = \"2026.11.0\"
source = \"registry+https://github.com/rust-lang/crates.io-index\"
";
        let set = set_lock_versions(lock, &["brick".into()], "2026.11.0", "2026.12.0");
        assert_eq!(set, lock.replacen("2026.11.0", "2026.12.0", 1));
    }

    #[test]
    fn the_subject_passes_the_commit_rules() {
        assert_eq!(
            crate::commit_msg::check(&subject("2026.12.0")),
            Vec::<String>::new()
        );
    }
}
