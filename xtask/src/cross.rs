//! Lints the workspace for the platforms other than the one it runs on, the
//! same way CI does (B3). Platform backends are compiled in or out with
//! `#[cfg(target_os = ...)]`, so code that only builds cleanly on the host can
//! still fail CI elsewhere. Linting does not link, so only the Rust standard
//! library for each target is needed (`rustup target add <target>`).
//!
//! Each platform is linted in both the debug and release profiles, because
//! development only code such as the simulated camera (C9) is compiled out of
//! release builds, which the packaging jobs build (B5-B7). The host is only
//! linted in release, since the regular clippy run covers its debug build.

use std::process::Command;

/// The operating system name (`std::env::consts::OS`) and target linted for
/// each supported platform (R1).
pub const TARGETS: [(&str, &str); 3] = [
    ("linux", "x86_64-unknown-linux-gnu"),
    ("windows", "x86_64-pc-windows-msvc"),
    ("macos", "aarch64-apple-darwin"),
];

pub fn run() -> Result<(), String> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let mut failed = Vec::new();

    for (os, target) in TARGETS {
        for release in [false, true] {
            if !release && os == std::env::consts::OS {
                continue;
            }
            let profile = if release { "release" } else { "debug" };
            eprintln!("linting for {target} ({profile})");
            let mut command = Command::new(&cargo);
            command
                .args(["clippy", "--workspace", "--all-targets", "--locked"])
                .args(["--target", target]);
            if release {
                command.arg("--release");
            }
            let status = command
                .env("RUSTFLAGS", "-D warnings")
                .current_dir(crate::edsdk::workspace_root())
                .status()
                .map_err(|error| format!("cannot run cargo: {error}"))?;
            if !status.success() {
                failed.push(format!("{target} ({profile})"));
            }
        }
    }

    if failed.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "lints failed for {} (if a target is missing, install it with `rustup target add <target>`)",
            failed.join(", ")
        ))
    }
}
