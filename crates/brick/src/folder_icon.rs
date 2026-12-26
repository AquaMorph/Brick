//! Gives every project Brick's folder icon (P17), when it is created or
//! opened, on a thread of its own so opening never waits for it. It is only
//! decoration: when it cannot be set, the reason is logged and nothing is
//! shown.

use std::path::{Path, PathBuf};

use crate::logging;

/// Sets the icon of the project folder `root` in the background, unless it
/// already has one, so a picture the user gave the folder is kept.
pub fn apply(root: &Path) {
    // Tests open projects in temporary folders by the hundred, and must
    // not touch the file manager.
    if cfg!(test) {
        return;
    }
    let root: PathBuf = root.to_owned();
    let spawned = std::thread::Builder::new()
        .name("folder icon".into())
        .spawn(move || {
            if let Err(e) = brick_folder_icon::set(&root) {
                logging::info(&format!(
                    "Could not set the folder icon of {}: {e}",
                    root.display()
                ));
            }
        });
    if let Err(e) = spawned {
        logging::info(&format!("Could not set the folder icon: {e}"));
    }
}
