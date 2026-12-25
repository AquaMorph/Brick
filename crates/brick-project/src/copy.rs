//! Copying a whole project for Save Project As (F6, F7).

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::backup::MARKER;
use crate::folder_icon;

use super::{CACHE_DIR, Error, LOCK_FILE, PROJECT_CONF, ProjectConf, Result, clean_name, disk};

/// Copies the project in `source` to the new directory `dest` and names the
/// copy `name`. `.cache/` is left out because it is rebuilt on demand (P9),
/// and the folder's icon because the copy gets its own when it is opened
/// (P17). A copy of a backup is no longer the backup (P22).
///
/// The copy is built in a temporary directory next to `dest` and renamed into
/// place once every file is flushed, so `dest` never holds a partial project
/// (F7). The source project is only read. Once `cancel` is set, the copy stops
/// after the file it is on and is removed.
pub fn copy_project(source: &Path, dest: &Path, name: &str, cancel: &AtomicBool) -> Result<()> {
    let name = clean_name(name)?;
    if dest.exists() {
        return Err(Error::Invalid(t!(
            "dialog-error-exists",
            path = dest.display().to_string()
        )));
    }
    let parent = dest.parent().ok_or_else(|| {
        Error::Invalid(t!("project-no-parent", path = dest.display().to_string()))
    })?;
    // The temporary copy is a sibling of dest. If its parent is inside
    // the source, walking the source would copy the copy into itself.
    let root = source.canonicalize().map_err(|e| Error::io(source, e))?;
    let check_parent = |path: &Path| {
        if path
            .canonicalize()
            .map_err(|e| Error::io(path, e))?
            .starts_with(&root)
        {
            return Err(Error::Invalid(t!(
                "project-copy-inside",
                path = dest.display().to_string()
            )));
        }
        Ok(())
    };
    if !parent.exists() {
        // Avoid creating even an empty folder in the source. Check again
        // once the full path, including any links or "..", can be resolved.
        if let Some(existing) = parent.ancestors().find(|p| p.exists()) {
            check_parent(existing)?;
        }
        disk::create_dir(parent)?;
    }
    check_parent(parent)?;
    let temp = temp_dir(dest);

    let result = copy_dir(source, &temp, true, cancel).and_then(|()| {
        let conf_path = temp.join(PROJECT_CONF);
        let mut conf: ProjectConf = disk::read_config(&conf_path)?;
        conf.name = name;
        disk::save_config(&conf_path, &conf)?;
        check_canceled(cancel, &temp)?;
        disk::rename(&temp, dest)
    });
    if result.is_err() {
        // Only the unfinished copy is removed. The source is never touched.
        let _ = fs::remove_dir_all(&temp);
    }
    result
}

/// A hidden directory name next to `dest` that is not in use.
fn temp_dir(dest: &Path) -> PathBuf {
    let file_name = dest.file_name().unwrap_or_default().to_string_lossy();
    let mut attempt = 0u32;
    loop {
        let candidate = dest.with_file_name(format!(".{file_name}.partial{attempt}"));
        if !candidate.exists() {
            return candidate;
        }
        attempt += 1;
    }
}

/// An error once `cancel` is set.
fn check_canceled(cancel: &AtomicBool, path: &Path) -> Result<()> {
    if cancel.load(Ordering::Relaxed) {
        return Err(Error::io(path, io::ErrorKind::Interrupted.into()));
    }
    Ok(())
}

fn copy_dir(from: &Path, to: &Path, is_root: bool, cancel: &AtomicBool) -> Result<()> {
    fs::create_dir(to).map_err(|e| Error::io(to, e))?;
    let entries = fs::read_dir(from).map_err(|e| Error::io(from, e))?;
    for entry in entries {
        check_canceled(cancel, to)?;
        let entry = entry.map_err(|e| Error::io(from, e))?;
        let name = entry.file_name();
        let icon = || folder_icon::FILES.iter().any(|file| name == *file);
        if is_root
            && (name == CACHE_DIR
                || name == LOCK_FILE
                || name == MARKER
                || disk::is_discard(&entry)
                || icon())
        {
            continue;
        }
        let source = entry.path();
        let target = to.join(&name);
        let kind = entry.file_type().map_err(|e| Error::io(&source, e))?;
        if kind.is_dir() {
            copy_dir(&source, &target, false, cancel)?;
        } else {
            copy_file(&source, &target).map_err(|e| Error::io(&source, e))?;
        }
    }
    sync_dir(to).map_err(|e| Error::io(to, e))
}

fn copy_file(from: &Path, to: &Path) -> io::Result<()> {
    disk::copy_file(from, to)?;
    disk::flush(&File::options().write(true).open(to)?, to)
}

/// Flushes a directory's entries to disk. Only possible on Unix; Windows
/// flushes metadata on its own.
fn sync_dir(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    disk::flush(&File::open(path)?, path)?;
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}
