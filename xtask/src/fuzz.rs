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
    let host = host_target()?;

    eprintln!("building the fuzz targets for {host}");
    let status = cargo(&dir, "build", &host)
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
        running.push((target, spawn(&dir, &logs, &host, target, seconds)?));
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

/// The nightly toolchain's host target triple, from `rustc -vV`.
///
/// cargo-fuzz builds for the target it was itself compiled for unless told
/// otherwise, and a prebuilt cargo-fuzz (as CI installs) is a static musl
/// binary. Address sanitizer cannot work with musl's static C library, so
/// the targets are always built for the host.
fn host_target() -> Result<String, String> {
    let output = Command::new("rustc")
        .args(["+nightly", "-vV"])
        .output()
        .map_err(|e| format!("cannot run rustc: {e}"))?;
    if !output.status.success() {
        return Err(
            "cannot run nightly rustc (it needs `rustup toolchain install nightly`)".into(),
        );
    }
    parse_host(&String::from_utf8_lossy(&output.stdout))
        .map(str::to_owned)
        .ok_or_else(|| "nightly rustc does not name its host target".into())
}

/// The `host:` line of `rustc -vV` output.
fn parse_host(version: &str) -> Option<&str> {
    version
        .lines()
        .find_map(|l| l.strip_prefix("host:"))
        .map(str::trim)
        .filter(|h| !h.is_empty())
}

/// `cargo +nightly fuzz <subcommand> -O --target <host>` for the fuzz targets
/// in `dir`.
fn cargo(dir: &Path, subcommand: &str, host: &str) -> Command {
    // Not $CARGO: that is the toolchain running xtask, and fuzzing needs
    // nightly, picked through rustup's `cargo`.
    let mut command = Command::new("cargo");
    command
        .args(["+nightly", "fuzz", subcommand, "-O", "--target", host])
        .current_dir(dir.parent().expect("the fuzz directory is in a crate"));
    command
}

/// Starts fuzzing `target` for `seconds`. New inputs that reach more code are
/// kept in `corpus/<target>`, which starts from the checked in
/// `seeds/<target>`.
fn spawn(dir: &Path, logs: &Path, host: &str, target: &str, seconds: u32) -> Result<Child, String> {
    let corpus = dir.join("corpus").join(target);
    std::fs::create_dir_all(&corpus)
        .map_err(|e| format!("cannot create {}: {e}", corpus.display()))?;
    let log_path = logs.join(format!("{target}.log"));
    let log = File::create(&log_path)
        .map_err(|e| format!("cannot create {}: {e}", log_path.display()))?;
    let log_err = log
        .try_clone()
        .map_err(|e| format!("cannot open {}: {e}", log_path.display()))?;
    cargo(dir, "run", host)
        .arg(target)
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

    #[test]
    fn host_from_rustc_version() {
        let version = "rustc 1.95.0-nightly (abc 2026-11-30)\nbinary: rustc\n\
                       host: x86_64-unknown-linux-gnu\nrelease: 1.95.0-nightly\n";
        assert_eq!(parse_host(version), Some("x86_64-unknown-linux-gnu"));
        assert_eq!(parse_host("binary: rustc\n"), None);
    }
}
