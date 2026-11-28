//! Lints the workspace for the platforms other than the one it runs on, the
//! same way CI does (B3). Platform backends are compiled in or out with
//! `#[cfg(target_os = ...)]`, so code that only builds cleanly on the host can
//! still fail CI elsewhere. Linting does not link, so only the Rust standard
//! library for each target is needed (`rustup target add <target>`).

use std::process::Command;

/// The operating system name (`std::env::consts::OS`) and target linted for
/// each supported platform (R1).
const TARGETS: [(&str, &str); 3] = [
    ("linux", "x86_64-unknown-linux-gnu"),
    ("windows", "x86_64-pc-windows-msvc"),
    ("macos", "aarch64-apple-darwin"),
];

pub fn run() -> Result<(), String> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let mut failed = Vec::new();

    for (os, target) in TARGETS {
        if os == std::env::consts::OS {
            continue;
        }
        eprintln!("linting for {target}");
        let status = Command::new(&cargo)
            .args(["clippy", "--workspace", "--all-targets", "--locked"])
            .args(["--target", target])
            .env("RUSTFLAGS", "-D warnings")
            .current_dir(crate::edsdk::workspace_root())
            .status()
            .map_err(|error| format!("cannot run cargo: {error}"))?;
        if !status.success() {
            failed.push(target);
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
