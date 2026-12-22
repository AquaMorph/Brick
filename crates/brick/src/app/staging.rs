//! The folder the screenshots stage a film in (B22). Apart from them, so its
//! tests run with the others.

use std::fs;
use std::path::Path;

/// Marks the folder as one the screenshots staged a film in.
const MARKER: &str = ".brick-screenshots";

/// Makes `work` an empty folder to stage a film in. Only one a film was
/// staged in before, or one with nothing in it, is emptied.
pub fn empty(work: &Path) -> Result<(), String> {
    let marker = work.join(MARKER);
    if work.exists() {
        let empty = fs::read_dir(work).is_ok_and(|mut entries| entries.next().is_none());
        if !empty && !marker.exists() {
            return Err(format!(
                "{} holds files the screenshots did not stage, so it is left as it is",
                work.display()
            ));
        }
        fs::remove_dir_all(work).map_err(|e| format!("cannot empty {}: {e}", work.display()))?;
    }
    fs::create_dir_all(work).map_err(|e| format!("cannot create {}: {e}", work.display()))?;
    fs::write(
        &marker,
        "Staged by `cargo xtask screenshots` (B22). Deleted when it runs.\n",
    )
    .map_err(|e| format!("cannot write {}: {e}", marker.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_with_other_files_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let work = dir.path().join("Films");
        let holds = |work: &Path| -> Vec<_> {
            let entries = fs::read_dir(work).unwrap();
            entries.map(|e| e.unwrap().file_name()).collect()
        };
        // One not there yet, one with nothing in it, and one staged before.
        empty(&work).unwrap();
        assert_eq!(holds(&work), [MARKER]);
        fs::remove_file(work.join(MARKER)).unwrap();
        empty(&work).unwrap();
        fs::write(work.join("staged"), "again").unwrap();
        empty(&work).unwrap();
        assert_eq!(holds(&work), [MARKER]);

        fs::remove_file(work.join(MARKER)).unwrap();
        fs::write(work.join("My film"), "mine").unwrap();
        assert!(empty(&work).is_err());
        assert_eq!(holds(&work), ["My film"]);
        assert_eq!(fs::read(work.join("My film")).unwrap(), b"mine");
    }
}
