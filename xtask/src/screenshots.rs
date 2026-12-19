//! Draws the website's screenshots (B22) into `website/assets/screenshots`
//! and its icons into `website/assets/icons` with the program's
//! `screenshots` example, which draws the icons with the program's own
//! code, stages a film with the simulated camera (C9), and shows the program
//! on each tab and dialog. The film's frames and tune are copied into
//! `website/assets/film`, beside the screenshots.

use std::path::PathBuf;
use std::process::Command;

pub fn run() -> Result<(), String> {
    let root = crate::edsdk::workspace_root();
    let out = root.join("website/assets/screenshots");
    let icons = root.join("website/assets/icons");
    let work = work_dir();
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    eprintln!(
        "drawing the screenshots into {}, staging the film in {}",
        out.display(),
        work.display()
    );
    let status = Command::new(cargo)
        .current_dir(&root)
        .args([
            "run",
            "--package",
            "brick",
            "--example",
            "screenshots",
            "--features",
            "screenshots",
            "--",
        ])
        .arg(&out)
        .arg(&icons)
        .arg(&work)
        .status()
        .map_err(|e| format!("cannot run cargo: {e}"))?;
    if !status.success() {
        return Err("drawing the screenshots failed".into());
    }
    Ok(())
}

/// Where the film is staged. The project picker shows its folder, so on
/// Linux and macOS it is a short path that reads well in a screenshot
/// rather than a temporary folder's.
fn work_dir() -> PathBuf {
    if cfg!(unix) {
        PathBuf::from("/tmp/Films")
    } else {
        std::env::temp_dir().join("Films")
    }
}
