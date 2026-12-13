//! Writes a software bill of materials for each platform Brick is released
//! for (B27): every crate the program is built from on that platform, with
//! its version, license, and checksum, in CycloneDX JSON, as
//! `dist/Brick-<version>-<platform>.cdx.json`. Needs cargo-cyclonedx.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::edsdk::workspace_root;

/// The platform each bill is named for, as the installers name it, and the
/// target it describes (R1).
const PLATFORMS: [(&str, &str); 3] = [
    ("linux-x86_64", "x86_64-unknown-linux-gnu"),
    ("windows-x64", "x86_64-pc-windows-msvc"),
    ("macos-arm64", "aarch64-apple-darwin"),
];

pub fn run() -> Result<(), String> {
    let root = workspace_root();
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let version = env!("CARGO_PKG_VERSION");
    let dist = root.join("dist");
    fs::create_dir_all(&dist).map_err(|e| format!("cannot create {}: {e}", dist.display()))?;
    let members = member_dirs(&root, &cargo)?;
    let program = root.join("crates/brick");
    if !members.contains(&program) {
        return Err(format!("{} is not a workspace member", program.display()));
    }
    // cargo-cyclonedx writes a bill beside every member's manifest, under
    // the name it is given: one no file of the workspace could have.
    let scratch = format!("brick-sbom-{}", std::process::id());
    let written = |dir: &PathBuf| dir.join(format!("{scratch}.json"));

    for (platform, target) in PLATFORMS {
        eprintln!("describing brick for {target}");
        let status = Command::new(&cargo)
            .args(["cyclonedx", "--manifest-path", "crates/brick/Cargo.toml"])
            .args(["--format", "json", "--spec-version", "1.5"])
            .args(["--target", target, "--override-filename", &scratch])
            .current_dir(&root)
            .status();
        let bill = written(&program);
        let out = dist.join(format!("Brick-{version}-{platform}.cdx.json"));
        let kept = match status {
            Ok(status) if status.success() && bill.is_file() => {
                fs::rename(&bill, &out).map_err(|e| format!("cannot write {}: {e}", out.display()))
            }
            Ok(_) => Err(format!(
                "cargo cyclonedx failed for {target} (install it with \
                 `cargo install cargo-cyclonedx --locked`)"
            )),
            Err(e) => Err(format!("cannot run cargo: {e}")),
        };
        // Whatever happened, no bill is left beside a manifest: each is
        // removed before the first error is returned.
        let mut removed = Ok(());
        for file in members.iter().map(written).filter(|file| file.is_file()) {
            if let Err(e) = fs::remove_file(&file) {
                removed = removed.and(Err(format!("cannot remove {}: {e}", file.display())));
            }
        }
        kept?;
        removed?;
        eprintln!("wrote {}", out.display());
    }
    Ok(())
}

/// The folder of each package of the workspace, from cargo metadata.
fn member_dirs(root: &Path, cargo: &str) -> Result<Vec<PathBuf>, String> {
    let output = Command::new(cargo)
        .args(["metadata", "--format-version", "1", "--no-deps", "--locked"])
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
        .filter_map(|package| package["manifest_path"].as_str())
        .filter_map(|manifest| Some(Path::new(manifest).parent()?.to_owned()))
        .collect())
}
