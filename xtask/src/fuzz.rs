//! Fuzzes the script importers (DT10). Scripts come from outside the
//! program, so no file may make reading one panic, hang, or run out of
//! memory. Each format has its own target in `crates/brick-script/fuzz`.
//!
//! Needs a nightly toolchain and cargo-fuzz:
//! `rustup toolchain install nightly` and `cargo install cargo-fuzz`.

use std::fs::File;
use std::path::Path;
use std::process::{Child, Command};

/// Every fuzz target, named after the format it reads.
const TARGETS: &[&str] = &[
    "fountain", "txt", "fdx", "osf", "fadein", "highland", "celtx", "html", "docx", "odt", "rtf",
    "pdf",
];

/// Seconds each target runs for by default.
const DEFAULT_SECONDS: u32 = 60;

/// A file slower than this to read is reported as a hang.
const TIMEOUT_SECONDS: u32 = 10;

/// Memory a target may use before it is reported as running out.
const MEMORY_LIMIT_MB: u32 = 2048;

pub fn run(args: &[&str]) -> Result<(), String> {
    let (seconds, targets) = parse_args(args)?;
    let root = crate::edsdk::workspace_root();
    let dir = root.join("crates/brick-script/fuzz");

    eprintln!("building the fuzz targets");
    let status = cargo(&dir)
        .args(["build", "-O"])
        .status()
        .map_err(|e| format!("cannot run cargo: {e}"))?;
    if !status.success() {
        return Err(
            "building the fuzz targets failed (they need `rustup toolchain install nightly` \
             and `cargo install cargo-fuzz`)"
                .into(),
        );
    }

    // The targets run side by side, each logging to its own file.
    let logs = dir.join("logs");
    std::fs::create_dir_all(&logs).map_err(|e| format!("cannot create {}: {e}", logs.display()))?;
    eprintln!(
        "fuzzing {} for {seconds} seconds each, logging to {}",
        targets.join(", "),
        logs.display()
    );
    let mut running: Vec<(&str, Child)> = Vec::new();
    for &target in &targets {
        running.push((target, spawn(&dir, &logs, target, seconds)?));
    }

    let mut failed = Vec::new();
    for (target, mut child) in running {
        let status = child
            .wait()
            .map_err(|e| format!("cannot wait for the {target} fuzzer: {e}"))?;
        if status.success() {
            eprintln!("{target}: ok");
        } else {
            eprintln!(
                "{target}: FAILED, see {} and the input in {}",
                logs.join(format!("{target}.log")).display(),
                dir.join("artifacts").join(target).display()
            );
            failed.push(target);
        }
    }
    if failed.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "fuzzing found failures in {} (reproduce one with \
             `cargo +nightly fuzz run --fuzz-dir crates/brick-script/fuzz <target> <input>`)",
            failed.join(", ")
        ))
    }
}

/// The seconds to run each target for and the targets to run, from
/// `[--seconds N] [TARGET...]`.
fn parse_args<'a>(args: &[&'a str]) -> Result<(u32, Vec<&'a str>), String> {
    let mut seconds = DEFAULT_SECONDS;
    let mut targets = Vec::new();
    let mut args = args.iter();
    while let Some(&arg) = args.next() {
        if arg == "--seconds" {
            seconds = args
                .next()
                .and_then(|s| s.parse().ok())
                .filter(|&s| s > 0)
                .ok_or("--seconds needs a whole number of seconds above 0")?;
        } else if TARGETS.contains(&arg) {
            targets.push(arg);
        } else {
            return Err(format!(
                "unknown fuzz target {arg}, expected one of: {}",
                TARGETS.join(", ")
            ));
        }
    }
    if targets.is_empty() {
        targets = TARGETS.to_vec();
    }
    Ok((seconds, targets))
}

/// `cargo +nightly fuzz` for the fuzz targets in `dir`.
fn cargo(dir: &Path) -> Command {
    // Not $CARGO: that is the toolchain running xtask, and fuzzing needs
    // nightly, picked through rustup's `cargo`.
    let mut command = Command::new("cargo");
    command
        .args(["+nightly", "fuzz"])
        .current_dir(dir.parent().expect("the fuzz directory is in a crate"));
    command
}

/// Starts fuzzing `target` for `seconds`. New inputs that reach more code are
/// kept in `corpus/<target>`, which starts from the checked in
/// `seeds/<target>`.
fn spawn(dir: &Path, logs: &Path, target: &str, seconds: u32) -> Result<Child, String> {
    let corpus = dir.join("corpus").join(target);
    std::fs::create_dir_all(&corpus)
        .map_err(|e| format!("cannot create {}: {e}", corpus.display()))?;
    let log_path = logs.join(format!("{target}.log"));
    let log = File::create(&log_path)
        .map_err(|e| format!("cannot create {}: {e}", log_path.display()))?;
    let log_err = log
        .try_clone()
        .map_err(|e| format!("cannot open {}: {e}", log_path.display()))?;
    cargo(dir)
        .args(["run", "-O", target])
        .arg(&corpus)
        .arg(dir.join("seeds").join(target))
        .arg("--")
        .arg(format!("-max_total_time={seconds}"))
        .arg(format!("-timeout={TIMEOUT_SECONDS}"))
        .arg(format!("-rss_limit_mb={MEMORY_LIMIT_MB}"))
        .stdout(log)
        .stderr(log_err)
        .spawn()
        .map_err(|e| format!("cannot run the {target} fuzzer: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_fuzz_target_is_listed() {
        let manifest = crate::edsdk::workspace_root().join("crates/brick-script/fuzz/Cargo.toml");
        let manifest = std::fs::read_to_string(manifest).unwrap();
        let mut bins: Vec<&str> = manifest
            .lines()
            .filter_map(|l| l.strip_prefix("name = \""))
            .filter_map(|l| l.strip_suffix('"'))
            .filter(|&name| name != "brick-script-fuzz")
            .collect();
        let mut targets = TARGETS.to_vec();
        bins.sort_unstable();
        targets.sort_unstable();
        assert_eq!(bins, targets);
    }

    #[test]
    fn arguments() {
        assert_eq!(
            parse_args(&[]).unwrap(),
            (DEFAULT_SECONDS, TARGETS.to_vec())
        );
        assert_eq!(
            parse_args(&["--seconds", "5", "pdf", "rtf"]).unwrap(),
            (5, vec!["pdf", "rtf"])
        );
        assert!(parse_args(&["--seconds", "0"]).is_err());
        assert!(parse_args(&["pages"]).is_err());
    }
}
