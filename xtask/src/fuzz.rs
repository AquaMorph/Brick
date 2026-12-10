//! Fuzzes what reads files from outside the program or from an earlier run
//! of it, and the X-sheet's edits (B12): no file may make reading one panic,
//! hang, or run out of memory. The script importers (DT10) have a target for
//! each format in `crates/brick-script/fuzz`, and the program's own readers
//! theirs in `crates/brick/fuzz`.
//!
//! Needs a nightly toolchain and cargo-fuzz:
//! `rustup toolchain install nightly` and `cargo install cargo-fuzz`.

use std::fs::File;
use std::path::Path;
use std::process::{Child, Command};

/// A crate of fuzz targets.
struct Suite {
    /// Its folder, from the workspace root.
    dir: &'static str,
    /// Its targets, each named after what it reads. No two suites share a
    /// name.
    targets: &'static [&'static str],
    /// Whether debug assertions, overflow checks among them, are on.
    debug_assertions: bool,
    /// Whether it is built without the EDSDK, which the sanitizer's builds
    /// of the program would load but never reach.
    without_edsdk: bool,
}

const SUITES: &[Suite] = &[
    Suite {
        dir: "crates/brick-script/fuzz",
        targets: &[
            "fountain", "txt", "fdx", "osf", "fadein", "highland", "celtx", "html", "docx", "odt",
            "rtf", "pdf",
        ],
        debug_assertions: false,
        without_edsdk: false,
    },
    Suite {
        dir: "crates/brick/fuzz",
        targets: &["project", "raw", "xsheet", "reference-cache"],
        debug_assertions: true,
        without_edsdk: true,
    },
];

/// Every target of every suite.
fn all_targets() -> Vec<&'static str> {
    SUITES
        .iter()
        .flat_map(|s| s.targets.iter().copied())
        .collect()
}

/// The suite holding `target`.
fn suite_of(target: &str) -> &'static Suite {
    SUITES
        .iter()
        .find(|s| s.targets.contains(&target))
        .expect("targets are checked when parsed")
}

/// Seconds each target runs for by default.
const DEFAULT_SECONDS: u32 = 60;

/// A file slower than this to read is reported as a hang.
const TIMEOUT_SECONDS: u32 = 10;

/// Memory a target may use before it is reported as running out.
const MEMORY_LIMIT_MB: u32 = 2048;

pub fn run(args: &[&str]) -> Result<(), String> {
    let (seconds, targets) = parse_args(args)?;
    let root = crate::edsdk::workspace_root();
    let host = host_target()?;
    let suites: Vec<&Suite> = SUITES
        .iter()
        .filter(|s| s.targets.iter().any(|t| targets.contains(t)))
        .collect();

    for suite in &suites {
        eprintln!("building the fuzz targets in {} for {host}", suite.dir);
        let status = cargo(&root, suite, "build", &host)
            .status()
            .map_err(|e| format!("cannot run cargo: {e}"))?;
        if !status.success() {
            return Err(format!(
                "building the fuzz targets in {} failed (they need `rustup toolchain install \
                 nightly` and `cargo install cargo-fuzz`)",
                suite.dir
            ));
        }
    }

    // The targets run side by side, each logging to its own file.
    for suite in &suites {
        let logs = root.join(suite.dir).join("logs");
        std::fs::create_dir_all(&logs)
            .map_err(|e| format!("cannot create {}: {e}", logs.display()))?;
    }
    eprintln!(
        "fuzzing {} for {seconds} seconds each, logging to each suite's logs folder",
        targets.join(", "),
    );
    let mut running: Vec<(&str, Child)> = Vec::new();
    for &target in &targets {
        running.push((target, spawn(&root, &host, target, seconds)?));
    }

    let mut failed = Vec::new();
    for (target, mut child) in running {
        let status = child
            .wait()
            .map_err(|e| format!("cannot wait for the {target} fuzzer: {e}"))?;
        let dir = root.join(suite_of(target).dir);
        if status.success() {
            eprintln!("{target}: ok");
        } else {
            eprintln!(
                "{target}: FAILED, see {} and the input in {}",
                dir.join("logs").join(format!("{target}.log")).display(),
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
             `cargo +nightly fuzz run --fuzz-dir <suite> <target> <input>`, with the flags \
             the log starts with)",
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
        } else if all_targets().contains(&arg) {
            targets.push(arg);
        } else {
            return Err(format!(
                "unknown fuzz target {arg}, expected one of: {}",
                all_targets().join(", ")
            ));
        }
    }
    if targets.is_empty() {
        targets = all_targets();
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

/// `cargo +nightly fuzz <subcommand> -O --target <host>` for the targets of
/// `suite`, with its debug assertions and without the EDSDK where it says.
fn cargo(root: &Path, suite: &Suite, subcommand: &str, host: &str) -> Command {
    let dir = root.join(suite.dir);
    // Not $CARGO: that is the toolchain running xtask, and fuzzing needs
    // nightly, picked through rustup's `cargo`.
    let mut command = Command::new("cargo");
    command
        .args(["+nightly", "fuzz", subcommand, "-O", "--target", host])
        .current_dir(dir.parent().expect("the fuzz directory is in a crate"));
    if suite.debug_assertions {
        command.arg("--debug-assertions");
    }
    if suite.without_edsdk {
        // A folder holding no SDK, so it is compiled out (R11).
        command.env("BRICK_EDSDK_DIR", dir.join("no-edsdk"));
    }
    command
}

/// Starts fuzzing `target` for `seconds`. New inputs that reach more code are
/// kept in its suite's `corpus/<target>`, which starts from the checked in
/// `seeds/<target>`. A target reading text has words to try, which random
/// changes rarely find, in `dicts/<target>.dict`.
fn spawn(root: &Path, host: &str, target: &str, seconds: u32) -> Result<Child, String> {
    let suite = suite_of(target);
    let dir = root.join(suite.dir);
    let logs = dir.join("logs");
    let corpus = dir.join("corpus").join(target);
    std::fs::create_dir_all(&corpus)
        .map_err(|e| format!("cannot create {}: {e}", corpus.display()))?;
    let log_path = logs.join(format!("{target}.log"));
    let log = File::create(&log_path)
        .map_err(|e| format!("cannot create {}: {e}", log_path.display()))?;
    let log_err = log
        .try_clone()
        .map_err(|e| format!("cannot open {}: {e}", log_path.display()))?;
    let mut command = cargo(root, suite, "run", host);
    command
        .arg(target)
        .arg(&corpus)
        .arg(dir.join("seeds").join(target))
        .arg("--");
    let dict = dir.join("dicts").join(format!("{target}.dict"));
    if dict.is_file() {
        command.arg(format!("-dict={}", dict.display()));
    }
    command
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
        for suite in SUITES {
            let manifest = crate::edsdk::workspace_root()
                .join(suite.dir)
                .join("Cargo.toml");
            let manifest = std::fs::read_to_string(manifest).unwrap();
            let mut names = manifest
                .lines()
                .filter_map(|l| l.strip_prefix("name = \""))
                .filter_map(|l| l.strip_suffix('"'));
            // The package's name comes first.
            names.next();
            let mut bins: Vec<&str> = names.collect();
            let mut targets = suite.targets.to_vec();
            bins.sort_unstable();
            targets.sort_unstable();
            assert_eq!(bins, targets, "{}", suite.dir);
            assert!(
                targets.iter().all(|t| root_seeds(suite, t).is_dir()),
                "every target of {} has seeds",
                suite.dir
            );
        }
        let mut all = all_targets();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), all_targets().len(), "target names are unique");
    }

    fn root_seeds(suite: &Suite, target: &str) -> std::path::PathBuf {
        crate::edsdk::workspace_root()
            .join(suite.dir)
            .join("seeds")
            .join(target)
    }

    #[test]
    fn arguments() {
        assert_eq!(parse_args(&[]).unwrap(), (DEFAULT_SECONDS, all_targets()));
        assert_eq!(
            parse_args(&["xsheet", "fdx"]).unwrap(),
            (DEFAULT_SECONDS, vec!["xsheet", "fdx"])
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
