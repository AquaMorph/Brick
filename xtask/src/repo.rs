//! What several checks ask of the repository: git, the files it tracks, and
//! the workspace's cargo metadata.

use std::fs;
use std::path::Path;
use std::process::Command;

/// Runs git in `root` and returns what it prints.
pub fn git_bytes(root: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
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
    Ok(output.stdout)
}

/// Runs git in `root` and returns the text it prints.
pub fn git(root: &Path, args: &[&str]) -> Result<String, String> {
    String::from_utf8(git_bytes(root, args)?).map_err(|e| format!("git printed invalid UTF-8: {e}"))
}

/// Every file git tracks.
pub fn tracked(root: &Path) -> Result<Vec<String>, String> {
    Ok(paths(&git(root, &["ls-files", "-z"])?))
}

/// Every file staged for the next commit whose change is one of `changes`
/// (`git diff --diff-filter`), which is what the `pre-commit` hook commits.
pub fn staged(root: &Path, changes: &str) -> Result<Vec<String>, String> {
    let filter = format!("--diff-filter={changes}");
    Ok(paths(&git(
        root,
        &["diff", "--cached", "--name-only", "-z", &filter],
    )?))
}

/// The paths of a listing git ends each of with a NUL.
fn paths(listing: &str) -> Vec<String> {
    listing.split_terminator('\0').map(str::to_owned).collect()
}

/// What `cargo metadata` says of the workspace with `args`.
pub fn cargo_metadata(root: &Path, args: &[&str]) -> Result<serde_json::Value, String> {
    let output = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
        .args(["metadata", "--format-version", "1"])
        .args(args)
        .current_dir(root)
        .output()
        .map_err(|e| format!("cannot run cargo metadata: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "cargo metadata failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    serde_json::from_slice(&output.stdout)
        .map_err(|e| format!("cargo metadata printed invalid JSON: {e}"))
}

/// Removes `dir` and everything in it, if it is there.
pub fn remove_dir(dir: &Path) -> Result<(), String> {
    match fs::remove_dir_all(dir) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("cannot remove {}: {e}", dir.display()))
        }
        _ => Ok(()),
    }
}
