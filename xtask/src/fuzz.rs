//! Fuzzes what reads files from outside the program or from an earlier run
//! of it, and the X-sheet's edits (B12): no file may make reading one panic,
//! hang, or run out of memory. The script importers (DT10) have a target for
//! each format in `crates/brick-script/fuzz`, and the program's own readers
//! theirs in `crates/brick/fuzz`.
//!
//! Needs a nightly toolchain and cargo-fuzz:
//! `rustup toolchain install nightly` and `cargo install cargo-fuzz`.
//! `BRICK_FUZZ_TOOLCHAIN` names another nightly, such as the dated one CI
//! installs.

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

/// What to fuzz, and how.
#[derive(Debug, PartialEq)]
struct Options<'a> {
    /// Seconds each target runs for.
    seconds: u32,
    /// Whether each target's corpus is cut down afterward to a smaller one
    /// that still reaches all the code it reaches.
    minimize: bool,
    /// How many targets run at once, or all of them.
    jobs: Option<usize>,
    targets: Vec<&'a str>,
}

pub fn run(args: &[&str]) -> Result<(), String> {
    let Options {
        seconds,
        minimize,
        jobs,
        targets,
    } = parse_args(args)?;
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
                 {}` and `cargo install cargo-fuzz`)",
                suite.dir,
                toolchain()
            ));
        }
    }

    // The targets run side by side, each logging to its own file, all at
    // once or a few at a time, so their memory together stays within the
    // machine's.
    for suite in &suites {
        let logs = root.join(suite.dir).join("logs");
        std::fs::create_dir_all(&logs)
            .map_err(|e| format!("cannot create {}: {e}", logs.display()))?;
    }
    eprintln!(
        "fuzzing {} for {seconds} seconds each, {} at a time, logging to each suite's logs folder",
        targets.join(", "),
        jobs.map_or("all".to_owned(), |jobs| jobs.to_string()),
    );
    let mut failed: Vec<&str> = Vec::new();
    for batch in targets.chunks(jobs.unwrap_or(targets.len()).max(1)) {
        let mut running: Vec<(&str, Child)> = Vec::new();
        for &target in batch {
            running.push((target, spawn(&root, &host, target, seconds)?));
        }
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
    }

    // The corpus grows with every run that finds something new; it is cut
    // back to a smaller one that still reaches all the same code, so the
    // next run spends its time on fewer inputs. A target that failed is
    // left as it is, so its corpus can be looked at.
    if minimize {
        for &target in targets.iter().filter(|t| !failed.contains(t)) {
            let suite = suite_of(target);
            let corpus = root.join(suite.dir).join("corpus").join(target);
            eprintln!("minimizing the corpus of {target}");
            let output = cargo(&root, suite, "cmin", &host)
                .arg(target)
                .arg(&corpus)
                .arg("--")
                .arg(format!("-timeout={TIMEOUT_SECONDS}"))
                .arg(format!("-rss_limit_mb={MEMORY_LIMIT_MB}"))
                .stderr(std::process::Stdio::inherit())
                .output()
                .map_err(|e| format!("cannot run cargo: {e}"))?;
            let stdout = String::from_utf8_lossy(&output.stdout);
            print!("{stdout}");
            if !output.status.success() || merge_failed(&stdout) {
                return Err(format!("minimizing the corpus of {target} failed"));
            }
        }
    }

    if failed.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "fuzzing found failures in {} (reproduce one with \
             `cargo +{} fuzz run --fuzz-dir <suite> <target> <input>`, with the flags \
             the log starts with)",
            failed.join(", "),
            toolchain()
        ))
    }
}

/// Whether `cargo fuzz cmin` printed that its merge failed. cargo-fuzz
/// 0.13 then leaves the corpus as it was but still exits successfully.
fn merge_failed(stdout: &str) -> bool {
    stdout.contains("Failed to minimize corpus")
}

/// The options of `[--seconds N] [--jobs N] [--minimize] [TARGET|SUITE...]`,
/// where a suite, named by its folder such as `crates/brick/fuzz`, stands
/// for all its targets.
fn parse_args<'a>(args: &[&'a str]) -> Result<Options<'a>, String> {
    let mut seconds = DEFAULT_SECONDS;
    let mut minimize = false;
    let mut jobs = None;
    let mut targets = Vec::new();
    let mut args = args.iter();
    while let Some(&arg) = args.next() {
        if arg == "--minimize" {
            minimize = true;
        } else if arg == "--jobs" {
            jobs = Some(
                args.next()
                    .and_then(|s| s.parse().ok())
                    .filter(|&n: &usize| n > 0)
                    .ok_or("--jobs needs a whole number of targets above 0")?,
            );
        } else if arg == "--seconds" {
            seconds = args
                .next()
                .and_then(|s| s.parse().ok())
                .filter(|&s| s > 0)
                .ok_or("--seconds needs a whole number of seconds above 0")?;
        } else if all_targets().contains(&arg) {
            targets.push(arg);
        } else if let Some(suite) = SUITES.iter().find(|s| s.dir == arg.trim_end_matches('/')) {
            targets.extend(suite.targets);
        } else {
            return Err(format!(
                "unknown fuzz target or suite {arg}, expected one of: {}, {}",
                all_targets().join(", "),
                SUITES.iter().map(|s| s.dir).collect::<Vec<_>>().join(", ")
            ));
        }
    }
    if targets.is_empty() {
        targets = all_targets();
    }
    // A target named alone and by its suite runs once.
    let mut seen = Vec::new();
    targets.retain(|t| {
        let new = !seen.contains(t);
        seen.push(*t);
        new
    });
    Ok(Options {
        seconds,
        minimize,
        jobs,
        targets,
    })
}

/// The toolchain the targets are built with: the one `BRICK_FUZZ_TOOLCHAIN`
/// names, such as the dated nightly CI installs so its build cache lasts the
/// week (B12), or else `nightly`.
fn toolchain() -> String {
    toolchain_from(std::env::var("BRICK_FUZZ_TOOLCHAIN").ok())
}

/// `toolchain` from the value of `BRICK_FUZZ_TOOLCHAIN`, if it is set.
fn toolchain_from(value: Option<String>) -> String {
    value
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "nightly".into())
}

/// The nightly toolchain's host target triple, from `rustc -vV`.
///
/// cargo-fuzz builds for the target it was itself compiled for unless told
/// otherwise, and a prebuilt cargo-fuzz (as CI installs) is a static musl
/// binary. Address sanitizer cannot work with musl's static C library, so
/// the targets are always built for the host.
fn host_target() -> Result<String, String> {
    let toolchain = toolchain();
    let output = Command::new("rustc")
        .arg(format!("+{toolchain}"))
        .arg("-vV")
        .output()
        .map_err(|e| format!("cannot run rustc: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "cannot run rustc +{toolchain} (it needs `rustup toolchain install {toolchain}`)"
        ));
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

/// `cargo +<toolchain> fuzz <subcommand> -O --target <host>` for the targets of
/// `suite`, with its debug assertions and without the EDSDK where it says.
fn cargo(root: &Path, suite: &Suite, subcommand: &str, host: &str) -> Command {
    let dir = root.join(suite.dir);
    // Not $CARGO: that is the toolchain running xtask, and fuzzing needs
    // nightly, picked through rustup's `cargo`.
    let mut command = Command::new("cargo");
    command
        .arg(format!("+{}", toolchain()))
        .args(["fuzz", subcommand, "-O", "--target", host])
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
        let options = |seconds, minimize, jobs, targets| Options {
            seconds,
            minimize,
            jobs,
            targets,
        };
        assert_eq!(
            parse_args(&[]).unwrap(),
            options(DEFAULT_SECONDS, false, None, all_targets())
        );
        assert_eq!(
            parse_args(&["xsheet", "fdx"]).unwrap(),
            options(DEFAULT_SECONDS, false, None, vec!["xsheet", "fdx"])
        );
        assert_eq!(
            parse_args(&["--seconds", "5", "pdf", "rtf"]).unwrap(),
            options(5, false, None, vec!["pdf", "rtf"])
        );
        assert_eq!(
            parse_args(&["--minimize", "--jobs", "4", "--seconds", "600"]).unwrap(),
            options(600, true, Some(4), all_targets())
        );
        assert_eq!(
            parse_args(&["--seconds", "30", "crates/brick/fuzz/"]).unwrap(),
            options(
                30,
                false,
                None,
                vec!["project", "raw", "xsheet", "reference-cache"]
            )
        );
        assert_eq!(
            parse_args(&["raw", "crates/brick/fuzz", "crates/brick-script/fuzz"]).unwrap(),
            options(DEFAULT_SECONDS, false, None, {
                let mut t = vec!["raw", "project", "xsheet", "reference-cache"];
                t.extend(SUITES[0].targets);
                t
            })
        );
        assert!(parse_args(&["crates/brick"]).is_err());
        assert!(parse_args(&["--jobs", "0"]).is_err());
        assert!(parse_args(&["--jobs"]).is_err());
        assert!(parse_args(&["--seconds", "0"]).is_err());
        assert!(parse_args(&["pages"]).is_err());
    }

    #[test]
    fn a_failed_merge_is_noticed() {
        assert!(merge_failed(
            "INFO: Seed: 1\nFailed to minimize corpus: exit status: 1\n"
        ));
        assert!(!merge_failed(
            "MERGE-OUTER: 859 new files with 5251 new features added\n"
        ));
    }

    #[test]
    fn toolchain_is_nightly_unless_named() {
        assert_eq!(toolchain_from(None), "nightly");
        assert_eq!(toolchain_from(Some(String::new())), "nightly");
        assert_eq!(toolchain_from(Some("  ".into())), "nightly");
        assert_eq!(
            toolchain_from(Some("nightly-2026-12-14".into())),
            "nightly-2026-12-14"
        );
    }

    #[test]
    fn host_from_rustc_version() {
        let version = "rustc 1.95.0-nightly (abc 2026-11-30)\nbinary: rustc\n\
                       host: x86_64-unknown-linux-gnu\nrelease: 1.95.0-nightly\n";
        assert_eq!(parse_host(version), Some("x86_64-unknown-linux-gnu"));
        assert_eq!(parse_host("binary: rustc\n"), None);
    }
}
