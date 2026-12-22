//! Builds the MOCO firmware for every board it runs on and runs its tests on
//! the simulated board (MF17), with PlatformIO, as the firmware workflow
//! does.

use std::path::{Path, PathBuf};
use std::process::Command;

/// The firmware's PlatformIO project, from the workspace root.
const PROJECT: &str = "firmware/brick-moco";

pub fn run() -> Result<(), String> {
    let dir = crate::edsdk::workspace_root().join(PROJECT);
    for (name, args) in [
        ("build", vec!["run"]),
        ("tests", vec!["test", "-e", "test"]),
    ] {
        eprintln!("firmware {name}");
        let status = Command::new("pio")
            .args(&args)
            .current_dir(&dir)
            .status()
            .map_err(|error| {
                format!(
                    "cannot run PlatformIO's pio ({error}): install it as \
                     {PROJECT}/README.md says, and put it on the PATH"
                )
            })?;
        if !status.success() {
            return Err(format!("the firmware {name} failed"));
        }
    }
    Ok(())
}

/// Where PlatformIO builds the simulator, in the firmware's folder, and
/// where the host's tests look for it.
const SIMULATOR: &str = ".pio/build/native/program";

/// Builds the firmware's simulator with the computer's own C++ compiler,
/// with the flags of `platformio.ini`'s `native` environment, so the host's
/// tests (MF18) run against it without PlatformIO.
pub fn simulator() -> Result<(), String> {
    let dir = crate::edsdk::workspace_root().join(PROJECT);
    let mut sources = Vec::new();
    for folder in ["src", "sim"] {
        sources_in(&dir.join(folder), &mut sources)
            .map_err(|e| format!("cannot read the firmware's {folder}: {e}"))?;
    }
    sources.sort();
    let program = dir.join(SIMULATOR);
    if let Some(folder) = program.parent() {
        std::fs::create_dir_all(folder)
            .map_err(|e| format!("cannot create {}: {e}", folder.display()))?;
    }
    let compiler = std::env::var("CXX").unwrap_or_else(|_| "c++".to_owned());
    let status = Command::new(&compiler)
        .args(SIMULATOR_FLAGS)
        .args(&sources)
        .arg("-o")
        .arg(&program)
        .status()
        .map_err(|e| format!("cannot run the C++ compiler {compiler}: {e}"))?;
    if !status.success() {
        return Err("the firmware simulator failed to build".into());
    }
    Ok(())
}

const SIMULATOR_FLAGS: [&str; 7] = [
    "-D",
    "BRICK_MOCO_NATIVE",
    "-std=c++17",
    "-ffp-contract=off",
    "-Wall",
    "-Wextra",
    "-Werror",
];

/// The C++ sources in `folder` and the folders in it.
fn sources_in(folder: &Path, sources: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() {
            sources_in(&path, sources)?;
        } else if path.extension().is_some_and(|e| e == "cpp") {
            sources.push(path);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The simulator rounds as the boards do only with the flags
    /// PlatformIO builds it with (MF17).
    #[test]
    fn the_simulator_is_built_as_platformio_builds_it() {
        let path = crate::edsdk::workspace_root()
            .join(PROJECT)
            .join("platformio.ini");
        let ini = std::fs::read_to_string(path).expect("platformio.ini can be read");
        let native = ini
            .split("[env:native]")
            .nth(1)
            .and_then(|rest| rest.split("\n[").next())
            .expect("platformio.ini has a native environment");
        let flags: Vec<&str> = native
            .lines()
            .filter_map(|line| {
                line.strip_prefix("build_flags = ")
                    .or_else(|| line.strip_prefix("build_src_flags = "))
            })
            .flat_map(str::split_whitespace)
            .collect();
        assert_eq!(flags, SIMULATOR_FLAGS);
    }
}
