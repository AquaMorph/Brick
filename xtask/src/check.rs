//! Runs the checks CI runs (B3, B15), so a change can be checked before it
//! is committed: formatting, clippy and the tests with warnings as errors,
//! the license check (R6), the lints for the other platforms, and the
//! minimum supported Rust version when that toolchain is installed.

use std::process::Command;

/// One check: what it is called and the cargo arguments that run it.
struct Step {
    name: &'static str,
    toolchain: Option<String>,
    args: Vec<&'static str>,
}

/// The `rust-version` of the workspace, read from its `Cargo.toml`.
fn msrv(root: &std::path::Path) -> Option<String> {
    let manifest = std::fs::read_to_string(root.join("Cargo.toml")).ok()?;
    manifest.lines().find_map(|line| {
        let value = line.strip_prefix("rust-version")?.trim_start();
        Some(value.strip_prefix('=')?.trim().trim_matches('"').to_owned())
    })
}

/// Whether rustup has `toolchain` installed.
fn installed(toolchain: &str) -> bool {
    Command::new("rustup")
        .args(["run", toolchain, "rustc", "--version"])
        .output()
        .is_ok_and(|output| output.status.success())
}

pub fn run() -> Result<(), String> {
    let root = crate::edsdk::workspace_root();
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let mut steps = vec![
        Step {
            name: "format",
            toolchain: None,
            args: vec!["fmt", "--all", "--check"],
        },
        Step {
            name: "clippy",
            toolchain: None,
            // With the screenshots' feature, so they keep building (B22).
            args: vec![
                "clippy",
                "--workspace",
                "--all-targets",
                "--features",
                "brick/screenshots",
                "--locked",
            ],
        },
        Step {
            name: "tests",
            toolchain: None,
            args: vec!["test", "--workspace", "--locked"],
        },
        Step {
            name: "licenses (R6)",
            toolchain: None,
            args: vec!["xtask", "licenses", "--check"],
        },
        Step {
            name: "other platforms",
            toolchain: None,
            args: vec!["xtask", "cross"],
        },
    ];
    match msrv(&root) {
        Some(version) if installed(&version) => steps.push(Step {
            name: "minimum supported Rust version",
            toolchain: Some(version),
            args: vec!["check", "--workspace", "--all-targets", "--locked"],
        }),
        Some(version) => eprintln!(
            "skipping the minimum supported Rust version: install it with \
             `rustup toolchain install {version}`"
        ),
        None => return Err("Cargo.toml has no rust-version".into()),
    }

    let mut failed = Vec::new();
    for step in steps {
        eprintln!("checking {}", step.name);
        let mut command = match &step.toolchain {
            Some(toolchain) => {
                let mut command = Command::new("rustup");
                command.args(["run", toolchain, "cargo"]);
                command
            }
            None => Command::new(&cargo),
        };
        let status = command
            .args(&step.args)
            .env("RUSTFLAGS", "-D warnings")
            .current_dir(&root)
            .status()
            .map_err(|error| format!("cannot run cargo: {error}"))?;
        if !status.success() {
            failed.push(step.name);
        }
    }
    if failed.is_empty() {
        Ok(())
    } else {
        Err(format!("checks failed: {}", failed.join(", ")))
    }
}
