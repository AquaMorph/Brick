//! Builds the MOCO firmware for every board it runs on and runs its tests on
//! the simulated board (MF17), with PlatformIO, as the firmware workflow
//! does.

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
