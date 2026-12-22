//! Runs the checks CI runs (B3, B15), so a change can be checked before it
//! is committed: formatting, clippy and the tests with warnings as errors
//! (with cargo-nextest when it is installed, B29),
//! the license check (R6), the lints for the other platforms, and the
//! minimum supported Rust version when that toolchain is installed, the
//! dependency check (B25) when cargo-deny is installed, the workflow
//! checks (B24) when actionlint and zizmor are installed, and the MOCO
//! firmware's build and tests (MF17) when PlatformIO is installed.

use std::process::Command;

/// One check: what it is called and the cargo arguments that run it, or
/// the program that does when it is not cargo.
struct Step {
    name: &'static str,
    toolchain: Option<String>,
    program: Option<&'static str>,
    args: Vec<&'static str>,
}

/// Whether `program` can be run.
fn found(program: &str) -> bool {
    Command::new(program)
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success())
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
            program: None,
            args: vec!["fmt", "--all", "--check"],
        },
        Step {
            name: "clippy",
            toolchain: None,
            program: None,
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
            name: "licenses (R6)",
            toolchain: None,
            program: None,
            args: vec!["xtask", "licenses", "--check"],
        },
        Step {
            name: "other platforms",
            toolchain: None,
            program: None,
            args: vec!["xtask", "cross"],
        },
    ];
    // The tests that drive the MOCO firmware's simulator pass with nothing
    // checked where it is not built (MF17), and it does not build on Windows.
    let simulator = cfg!(unix) && found("c++");
    if simulator {
        steps.push(Step {
            name: "MOCO simulator (MF17)",
            toolchain: None,
            program: None,
            args: vec!["xtask", "simulator"],
        });
    } else {
        eprintln!("skipping the MOCO simulator: its tests need a C++ compiler, c++ (MF17)");
    }
    // The tests run with cargo-nextest as in CI (B29) when it is installed,
    // and the documentation's examples, which it does not run, with cargo.
    if found("cargo-nextest") {
        steps.push(Step {
            name: "tests",
            toolchain: None,
            program: None,
            args: vec!["nextest", "run", "--workspace", "--locked"],
        });
        steps.push(Step {
            name: "documentation examples",
            toolchain: None,
            program: None,
            args: vec!["test", "--workspace", "--locked", "--doc"],
        });
    } else {
        eprintln!(
            "running the tests with cargo test: install cargo-nextest to run them as CI does (B29)"
        );
        steps.push(Step {
            name: "tests",
            toolchain: None,
            program: None,
            args: vec!["test", "--workspace", "--locked"],
        });
    }
    match msrv(&root) {
        Some(version) if installed(&version) => steps.push(Step {
            name: "minimum supported Rust version",
            toolchain: Some(version),
            program: None,
            args: vec!["check", "--workspace", "--all-targets", "--locked"],
        }),
        Some(version) => eprintln!(
            "skipping the minimum supported Rust version: install it with \
             `rustup toolchain install {version}`"
        ),
        None => return Err("Cargo.toml has no rust-version".into()),
    }
    if found("cargo-deny") {
        steps.push(Step {
            name: "dependencies (B25)",
            toolchain: None,
            program: None,
            args: vec!["deny", "--locked", "check", "advisories", "sources"],
        });
    } else {
        eprintln!("skipping the dependency check: install cargo-deny to run it (B25)");
    }
    if found("pio") {
        steps.push(Step {
            name: "MOCO firmware (MF17)",
            toolchain: None,
            program: None,
            args: vec!["xtask", "firmware"],
        });
    } else {
        eprintln!("skipping the MOCO firmware: install PlatformIO to build it (MF17)");
    }
    for (name, program, args) in [
        ("workflows (actionlint)", "actionlint", vec![]),
        ("workflows (zizmor)", "zizmor", vec!["--offline", ".github"]),
    ] {
        if found(program) {
            steps.push(Step {
                name,
                toolchain: None,
                program: Some(program),
                args,
            });
        } else {
            eprintln!("skipping {name}: install {program} to run it (B24)");
        }
    }

    let mut failed = Vec::new();
    for step in steps {
        eprintln!("checking {}", step.name);
        let mut command = match (&step.toolchain, step.program) {
            (_, Some(program)) => Command::new(program),
            (Some(toolchain), None) => {
                let mut command = Command::new("rustup");
                command.args(["run", toolchain, "cargo"]);
                command
            }
            (None, None) => Command::new(&cargo),
        };
        if simulator {
            command.env("BRICK_MOCO_SIMULATOR", "required");
        }
        let status = command
            .args(&step.args)
            .env("RUSTFLAGS", "-D warnings")
            .current_dir(&root)
            .status()
            .map_err(|error| format!("cannot run {}: {error}", step.name))?;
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
