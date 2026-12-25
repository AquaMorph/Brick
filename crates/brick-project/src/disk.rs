//! Low level file system helpers for the project directory: atomic config
//! writes (P6), directory naming (P13), and the project trash (P8).

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde::de::DeserializeOwned;

use super::Error;

/// Suffix of the copy kept beside each config file (P21).
const BACKUP_SUFFIX: &str = ".bak";

/// Suffix of a config file that could not be read, kept when another takes
/// its place (P21).
const DAMAGED_SUFFIX: &str = ".damaged";

/// Name of the project trash directory (P8).
pub const TRASH_DIR: &str = ".trash";

/// Suffix of a directory caught halfway through a rename by [`sync_dir_names`].
pub(crate) const MOVING_SUFFIX: &str = ".moving";

/// Separates a discarded directory's name from its timestamp.
const DISCARD_MARK: &str = ".discard-";

/// How much a directory holds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Usage {
    pub files: u64,
    pub bytes: u64,
}

/// The files under `dir` and their total size. A missing directory holds
/// nothing.
pub fn usage(dir: &Path) -> Result<Usage, Error> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Usage::default()),
        Err(e) => return Err(Error::io(dir, e)),
    };
    let mut total = Usage::default();
    for entry in entries {
        let entry = entry.map_err(|e| Error::io(dir, e))?;
        let path = entry.path();
        let meta = entry.metadata().map_err(|e| Error::io(&path, e))?;
        if meta.is_dir() {
            let inner = usage(&path)?;
            total.files += inner.files;
            total.bytes += inner.bytes;
        } else {
            total.files += 1;
            total.bytes += meta.len();
        }
    }
    Ok(total)
}

/// Permanently deletes the directory `name` at the project root (P8, P9).
/// It is renamed out of the way first, so it is gone from the project at
/// once and a crash part way through never leaves half of it behind under
/// its real name (R13). The files are then deleted on a background thread
/// so a large trash never blocks the UI. Whatever a crash leaves is deleted
/// by [`finish_discards`] the next time the project is opened.
pub fn discard(root: &Path, name: &str) -> Result<(), Error> {
    let path = root.join(name);
    if !path.exists() {
        return Ok(());
    }
    let target = stamped(|stamp| root.join(format!("{name}{DISCARD_MARK}{stamp}")));
    rename(&path, &target)?;
    std::thread::spawn(move || {
        let _ = fs::remove_dir_all(&target);
    });
    Ok(())
}

/// Only the two kinds of directory renamed by [`discard`] belong to cleanup.
/// A project may hold other files or folders with the marker in their names.
pub fn is_discard(entry: &fs::DirEntry) -> bool {
    let name = entry.file_name();
    let Some((dir, stamp)) = name.to_str().and_then(|s| s.split_once(DISCARD_MARK)) else {
        return false;
    };
    matches!(dir, TRASH_DIR | super::CACHE_DIR)
        && !stamp.is_empty()
        && stamp.bytes().all(|b| b.is_ascii_digit())
        && entry.file_type().is_ok_and(|kind| kind.is_dir())
}

/// Deletes the directories an earlier [`discard`] did not finish deleting.
pub fn finish_discards(root: &Path) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    let leftovers: Vec<PathBuf> = entries
        .flatten()
        .filter(is_discard)
        .map(|entry| entry.path())
        .collect();
    if leftovers.is_empty() {
        return;
    }
    std::thread::spawn(move || {
        for path in leftovers {
            let _ = fs::remove_dir_all(&path);
        }
    });
}

/// Reads and parses a TOML config file.
pub fn read_config<T: DeserializeOwned>(path: &Path) -> Result<T, Error> {
    let text = fs::read_to_string(path).map_err(|e| Error::io(path, e))?;
    toml::from_str(&text).map_err(|e| Error::Config {
        path: path.to_owned(),
        message: e.to_string(),
    })
}

/// Writes a TOML config file atomically: the data goes to a temporary file
/// that is flushed and then renamed over the target, so the target is always
/// either the old or the new contents (P6).
pub fn write_config<T: Serialize>(path: &Path, value: &T) -> Result<(), Error> {
    let text = toml::to_string(value).map_err(|e| Error::Config {
        path: path.to_owned(),
        message: e.to_string(),
    })?;
    write_atomic(path, text.as_bytes()).map_err(|e| Error::io(path, e))
}

/// `path` with `suffix` after its file name.
fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(suffix);
    path.with_file_name(name)
}

/// Writes a project's config file as [`write_config`] does, and then the
/// copy of it that is read should it be damaged (P21).
pub fn save_config<T: Serialize>(path: &Path, value: &T) -> Result<(), Error> {
    write_config(path, value)?;
    if let Ok(text) = fs::read(path) {
        write_backup(path, &text);
    }
    Ok(())
}

/// Keeps `text` as the copy of the config file at `path`. The file itself is
/// already safely on disk, so the copy is not waited for with a flush, and
/// failing to write it fails nothing.
fn write_backup(path: &Path, text: &[u8]) {
    let backup = beside(path, BACKUP_SUFFIX);
    let tmp = beside(&backup, ".tmp");
    if fs::write(&tmp, text)
        .and_then(|()| fs::rename(&tmp, &backup))
        .is_err()
    {
        let _ = fs::remove_file(&tmp);
    }
}

/// Removes a config file that has nothing left to say, and its copy, so the
/// copy never brings back what the user removed.
pub fn remove_config(path: &Path) -> Result<(), Error> {
    for path in [&beside(path, BACKUP_SUFFIX), path] {
        match fs::remove_file(path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(Error::io(path, e)),
            _ => {}
        }
    }
    Ok(())
}

/// Saves `value` at `path`, or removes the file there when it is `empty`.
pub fn save_or_remove<T: Serialize>(path: &Path, value: &T, empty: bool) -> Result<(), Error> {
    if empty {
        remove_config(path)
    } else {
        save_config(path, value)
    }
}

/// Whether there is a config file at `path`, or a copy to restore it from.
pub fn has_config(path: &Path) -> bool {
    path.is_file() || beside(path, BACKUP_SUFFIX).is_file()
}

/// Reads a config file Brick saved, with its text. Brick never saves one
/// with nothing in it, but a disk or a sync service can leave it that way.
fn read_saved<T: DeserializeOwned>(path: &Path) -> Result<(T, String), Error> {
    let text = fs::read_to_string(path).map_err(|e| Error::io(path, e))?;
    if text.trim().is_empty() {
        return Err(Error::Config {
            path: path.to_owned(),
            message: t!("project-config-empty"),
        });
    }
    let value = toml::from_str(&text).map_err(|e| Error::Config {
        path: path.to_owned(),
        message: e.to_string(),
    })?;
    Ok((value, text))
}

/// Whether `error` says the file itself is gone or holds the wrong thing,
/// rather than that it cannot be reached just now.
fn is_damage(error: &Error) -> bool {
    match error {
        Error::Config { .. } => true,
        Error::Io { source, .. } => matches!(
            source.kind(),
            io::ErrorKind::NotFound | io::ErrorKind::InvalidData
        ),
        Error::Invalid(_) => false,
    }
}

/// Reads a config file, or the copy of it when it is damaged, changing
/// nothing.
pub fn peek_config<T: DeserializeOwned>(path: &Path) -> Result<T, Error> {
    match read_saved(path) {
        Ok((value, _)) => Ok(value),
        Err(e) if is_damage(&e) => read_saved(&beside(path, BACKUP_SUFFIX))
            .map(|(value, _)| value)
            .map_err(|_| e),
        Err(e) => Err(e),
    }
}

/// What [`recover_config`] made of a config file.
pub enum Recovered<T> {
    /// It was read as it is.
    Good(T),
    /// It was damaged or missing and was put back from its copy. The note
    /// says so to the user.
    Restored(T, String),
    /// Neither it nor its copy can be read. Nothing was changed.
    Lost(Error),
}

/// Reads a config file, putting it back from its copy when it is damaged
/// (P21). A file that has no copy yet, as in a project made before copies
/// were kept, is given one.
pub fn recover_config<T: DeserializeOwned>(path: &Path) -> Result<Recovered<T>, Error> {
    let backup = beside(path, BACKUP_SUFFIX);
    let error = match read_saved(path) {
        Ok((value, text)) => {
            if !backup.exists() {
                write_backup(path, text.as_bytes());
            }
            return Ok(Recovered::Good(value));
        }
        Err(e) if is_damage(&e) => e,
        Err(e) => return Err(e),
    };
    let Ok((value, text)) = read_saved(&backup) else {
        return Ok(Recovered::Lost(error));
    };
    let kept = keep_damaged(path)?;
    write_file(path, text.as_bytes())?;
    let path = path.display().to_string();
    let note = match kept {
        Some(kept) => t!(
            "project-config-restored",
            path = path,
            kept = file_name(&kept)
        ),
        None => t!("project-config-missing", path = path),
    };
    Ok(Recovered::Restored(value, note))
}

/// Copies a damaged config file aside under a free name before another takes
/// its place, so nothing typed into it by hand is lost, and returns the
/// copy. The file stays until it is replaced, since a folder without one is
/// no longer part of the project (R13). A missing file has nothing to keep.
pub fn keep_damaged(path: &Path) -> Result<Option<PathBuf>, Error> {
    if !path.exists() {
        return Ok(None);
    }
    let mut kept = beside(path, DAMAGED_SUFFIX);
    let mut attempt = 1;
    while kept.exists() {
        attempt += 1;
        kept = beside(path, &format!("{DAMAGED_SUFFIX}{attempt}"));
    }
    fs::copy(path, &kept).map_err(|e| Error::io(path, e))?;
    Ok(Some(kept))
}

/// [`keep_damaged`] for a config file whose copy is no better, returning the
/// name of what was kept: the file's own, or its copy's when it is missing.
pub fn keep_lost(path: &Path) -> Result<String, Error> {
    let kept = match keep_damaged(path)? {
        Some(kept) => Some(kept),
        None => keep_damaged(&beside(path, BACKUP_SUFFIX))?,
    };
    Ok(kept.map_or_else(String::new, |kept| file_name(&kept)))
}

/// The file name of `path`, to show the user.
fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn write_atomic(path: &Path, contents: &[u8]) -> io::Result<()> {
    let tmp = beside(path, ".tmp");
    {
        let mut file = File::create(&tmp)?;
        file.write_all(contents)?;
        flush(&file, &tmp)?;
    }
    fs::rename(&tmp, path)?;
    sync_parent(path)
}

/// Writes a file atomically and flushes it to disk, replacing any file with
/// its name.
pub fn write_file(path: &Path, contents: &[u8]) -> Result<(), Error> {
    write_atomic(path, contents).map_err(|e| Error::io(path, e))
}

/// Copies the file `from` to `to`, which its owner can write even when
/// `from` is read-only, as footage off a locked card or a shared drive often
/// is. [`fs::copy`] makes the copy read-only too, and one that cannot be
/// opened for writing cannot be flushed. `from` is only read. Returns how
/// many bytes were copied; flushing them is left to the caller.
pub fn copy_file(from: &Path, to: &Path) -> io::Result<u64> {
    let bytes = fs::copy(from, to)?;
    make_writable(to)?;
    Ok(bytes)
}

/// Lets the owner of the file at `path`, and nobody else, write it.
#[cfg(unix)]
fn make_writable(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let mut permissions = fs::metadata(path)?.permissions();
    let mode = permissions.mode();
    if mode & 0o200 == 0 {
        permissions.set_mode(mode | 0o200);
        fs::set_permissions(path, permissions)?;
    }
    Ok(())
}

#[cfg(not(unix))]
#[allow(clippy::permissions_set_readonly_false)] // Only Unix has modes to widen.
fn make_writable(path: &Path) -> io::Result<()> {
    let mut permissions = fs::metadata(path)?.permissions();
    if permissions.readonly() {
        permissions.set_readonly(false);
        fs::set_permissions(path, permissions)?;
    }
    Ok(())
}

/// Removes the unfinished file at `path`, if there is one, even when it is
/// read-only. Of a link only the link goes, and a directory is an error.
pub fn remove_partial(path: &Path) -> io::Result<()> {
    // Windows does not remove a read-only file. Unix does, and there its
    // mode is left alone, as another name may share it.
    #[cfg(not(unix))]
    if fs::symlink_metadata(path).is_ok_and(|meta| meta.is_file()) {
        make_writable(path)?;
    }
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Writes a captured image and flushes it to disk before returning (P7). The
/// image is written under a temporary name first, so a crash never leaves a
/// partial image under its real name. An existing image is never replaced
/// (P5).
pub fn write_image(path: &Path, contents: &[u8]) -> Result<(), Error> {
    if path.exists() {
        return Err(Error::io(
            path,
            io::Error::new(io::ErrorKind::AlreadyExists, t!("project-already-exists")),
        ));
    }
    write_atomic(path, contents).map_err(|e| Error::io(path, e))
}

/// The numbers of the captured images in `dir` with `extension`, in order
/// (P5). A missing directory has no images.
pub fn image_numbers(dir: &Path, extension: &str) -> Result<Vec<u32>, Error> {
    Ok(image_files(dir)?
        .into_iter()
        .filter(|(_, ext)| ext == extension)
        .map(|(number, _)| number)
        .collect())
}

/// The captured images in `dir` as their number and extension, ordered by
/// number (P5). Files not named like a captured image are skipped. A missing
/// directory has no images.
pub fn image_files(dir: &Path) -> Result<Vec<(u32, String)>, Error> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(Error::io(dir, e)),
    };
    let mut images = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| Error::io(dir, e))?;
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        let Some((stem, ext)) = name.split_once('.') else {
            continue;
        };
        if stem.len() == 6
            && stem.bytes().all(|b| b.is_ascii_digit())
            && !ext.is_empty()
            && !ext.contains('.')
            && let Ok(number) = stem.parse::<u32>()
        {
            images.push((number, ext.to_owned()));
        }
    }
    images.sort_unstable();
    Ok(images)
}

/// Creates a directory and flushes the new entry to disk. A directory that
/// already exists is left as it is.
pub fn create_dir(path: &Path) -> Result<(), Error> {
    if path.is_dir() {
        return Ok(());
    }
    fs::create_dir_all(path).map_err(|e| Error::io(path, e))?;
    sync_parent(path).map_err(|e| Error::io(path, e))
}

fn check_free(path: &Path) -> Result<(), Error> {
    match fs::symlink_metadata(path) {
        Ok(_) => Err(Error::io(
            path,
            io::Error::new(io::ErrorKind::AlreadyExists, t!("project-already-exists")),
        )),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(Error::io(path, e)),
    }
}

/// Renames a directory and flushes the change to disk.
pub fn rename(from: &Path, to: &Path) -> Result<(), Error> {
    check_free(to)?;
    fs::rename(from, to).map_err(|e| Error::io(from, e))?;
    sync_parent(to).map_err(|e| Error::io(to, e))
}

/// What tells one file or directory on this computer from another.
#[cfg(unix)]
type Identity = (u64, u64);
#[cfg(not(unix))]
type Identity = PathBuf;

/// Which file or directory `path` names, if there is one. macOS finds a name
/// whether its accents are stored joined to their letters or apart, and most
/// Macs and Windows whatever its case, so two spellings can be one entry.
#[cfg(unix)]
fn identity(path: &Path) -> Option<Identity> {
    use std::os::unix::fs::MetadataExt;
    let meta = fs::symlink_metadata(path).ok()?;
    Some((meta.dev(), meta.ino()))
}

#[cfg(not(unix))]
fn identity(path: &Path) -> Option<Identity> {
    path.canonicalize().ok()
}

/// Whether `a` and `b` name the same file or directory, which exists.
pub fn same_entry(a: &Path, b: &Path) -> bool {
    a == b || identity(a).is_some_and(|a| Some(a) == identity(b))
}

/// A path in `dir` starting with `prefix` that nothing is at, nor at the
/// temporary name [`write_file`] writes it under.
pub fn unused_name(dir: &Path, prefix: &str) -> PathBuf {
    let mut attempt = 0;
    loop {
        let path = dir.join(format!("{prefix}{attempt}"));
        let free = |path: &Path| path.symlink_metadata().is_err();
        if free(&path) && free(&beside(&path, ".tmp")) {
            return path;
        }
        attempt += 1;
    }
}

// Record the actual path even if flushing the directory entry fails.
fn move_level(parent: &Path, current: &mut String, wanted: String) -> Result<(), Error> {
    let from = parent.join(&*current);
    let to = parent.join(&wanted);
    if !same_entry(&from, &to) {
        check_free(&to)?;
    }
    fs::rename(&from, &to).map_err(|e| Error::io(&from, e))?;
    *current = wanted;
    sync_parent(&to).map_err(|e| Error::io(&to, e))
}

/// A single rename needs no swap space. Move first so a collision or a
/// filesystem name limit cannot commit an unusable name to the config.
/// After a crash the old config still identifies the directory (R13).
pub fn rename_level(
    parent: &Path,
    current: &mut String,
    wanted: String,
    config: &str,
    value: &impl Serialize,
) -> Result<(), Error> {
    let old = current.clone();
    let result = (|| {
        if old != wanted {
            move_level(parent, current, wanted)?;
        }
        save_config(&parent.join(&*current).join(config), value)
    })();
    if result.is_err() && *current != old {
        move_level(parent, current, old)?;
    }
    result
}

/// Flushes `file`, at `path`, to disk (P7, R13). Every flush goes through
/// here. Tests keep a record of them instead, in the order they came: what
/// a flush does shows only once the power fails, and each one takes the disk
/// several milliseconds. A release build always flushes.
#[cfg(not(any(test, all(feature = "test-support", debug_assertions))))]
pub fn flush(file: &File, _path: &Path) -> io::Result<()> {
    file.sync_all()
}

#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
#[allow(clippy::unnecessary_wraps)]
pub fn flush(_file: &File, path: &Path) -> io::Result<()> {
    flushed::FLUSHED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push(path.to_owned());
    Ok(())
}

/// What tests flushed.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub mod flushed {
    use std::path::PathBuf;
    use std::sync::Mutex;

    pub static FLUSHED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
}

/// Flushes the directory entry of `path` so a rename or create survives power
/// loss (R13). Only possible on Unix; Windows flushes metadata on its own.
pub fn sync_parent(path: &Path) -> io::Result<()> {
    path.parent().map_or(Ok(()), sync_dir)
}

/// Flushes the entries of a directory, as [`sync_parent`] does.
pub fn sync_dir(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    flush(&File::open(path)?, path)?;
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

/// The directory name of a scene or shot: `NNNN_NAME` (P13).
pub fn level_dir_name(position: usize, name: &str) -> String {
    let name: String = name
        .trim()
        .chars()
        .flat_map(char::to_uppercase)
        .map(|c| if c.is_alphanumeric() { c } else { '_' })
        .collect();
    format!("{position:04}_{name}")
}

/// The directory name of a take: `NNNN_TAKE` (P13).
pub fn take_dir_name(number: u32) -> String {
    format!("{number:04}_TAKE")
}

/// The position or take number a level directory name starts with.
pub fn dir_number(name: &str) -> Option<u32> {
    let digits = name.split('_').next()?;
    if digits.len() == 4 && digits.bytes().all(|b| b.is_ascii_digit()) {
        digits.parse().ok()
    } else {
        None
    }
}

/// Subdirectories of `parent` that contain `config`, or its copy, ordered by the number
/// their name starts with. One named as a level is that lost both is still
/// part of the project while `holds` finds footage in it (P21). Hidden
/// directories (`.trash`, `.cache`) are skipped.
pub fn level_dirs(
    parent: &Path,
    config: &str,
    holds: impl Fn(&Path) -> Result<bool, Error>,
) -> Result<Vec<String>, Error> {
    let entries = fs::read_dir(parent).map_err(|e| Error::io(parent, e))?;
    let mut dirs = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| Error::io(parent, e))?;
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        let path = entry.path();
        if name.starts_with('.') {
            continue;
        }
        if has_config(&path.join(config))
            || (dir_number(&name).is_some() && path.is_dir() && holds(&path)?)
        {
            dirs.push(name);
        }
    }
    dirs.sort_by(|a, b| {
        let key = |n: &str| dir_number(n).unwrap_or(u32::MAX);
        key(a).cmp(&key(b)).then_with(|| a.cmp(b))
    });
    Ok(dirs)
}

/// A short, numbered name recoverable after an interrupted reorder. A
/// previous move can still occupy the first choice, even for another slot.
pub fn staging_name(parent: &Path, position: usize) -> String {
    let mut temp = format!("{position:04}_{MOVING_SUFFIX}");
    let mut attempt = 0;
    while parent.join(&temp).symlink_metadata().is_ok() {
        attempt += 1;
        temp = format!("{position:04}_{attempt}{MOVING_SUFFIX}");
    }
    temp
}

/// Renames the directories in `parent` so each `current` name becomes its
/// `wanted` name. Renames go through a temporary name first so two
/// directories can swap names. After a crash part way through, every
/// directory still holds its config file and keeps a number prefix, so the
/// project opens and the names are fixed on the next sync (R13).
///
/// `current` is updated as each rename lands, so it matches the disk even when
/// an error stops the sync early.
pub fn sync_dir_names(
    parent: &Path,
    current: &mut [&mut String],
    wanted: &[String],
) -> Result<(), Error> {
    debug_assert_eq!(current.len(), wanted.len());
    // Check for unrelated destinations before moving anything out of place.
    let owned: HashSet<_> = current.iter().map(|s| s.as_str()).collect();
    let mut identities = None;
    for want in wanted {
        let to = parent.join(want);
        if owned.contains(want.as_str()) {
            continue;
        }
        if let Err(taken) = check_free(&to) {
            // Its own directory, spelled another way, is not in the way.
            let ours = identities.get_or_insert_with(|| {
                (owned.iter())
                    .filter_map(|name| identity(&parent.join(name)))
                    .collect::<HashSet<_>>()
            });
            if !identity(&to).is_some_and(|there| ours.contains(&there)) {
                return Err(taken);
            }
        }
    }
    let mut moving = Vec::new();
    for (index, (name, want)) in current.iter_mut().zip(wanted).enumerate() {
        if **name != *want {
            // A directory left in transit is already clear of all final
            // names. Recovery can go straight to its second rename.
            if !name.ends_with(MOVING_SUFFIX) {
                let temp = staging_name(parent, index + 1);
                move_level(parent, name, temp)?;
            }
            moving.push(index);
        }
    }
    for index in moving {
        move_level(parent, current[index], wanted[index].clone())?;
    }
    Ok(())
}

/// Moves a scene, shot, or take directory into the project trash (P8). The
/// directory keeps its path relative to the project root under a time stamped
/// folder, so it can be identified later.
pub fn move_to_trash(root: &Path, relative: &Path) -> Result<PathBuf, Error> {
    let mut moved = move_all_to_trash(root, &[relative.to_owned()])?;
    Ok(moved.remove(0))
}

/// The path `named` gives the time now, in milliseconds, or the first time
/// after it whose path is free.
pub fn stamped(named: impl Fn(&str) -> PathBuf) -> PathBuf {
    let mut stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    loop {
        let path = named(&stamp.to_string());
        if !path.exists() {
            return path;
        }
        stamp += 1;
    }
}

/// What `dir`, a folder in `root`, holds, each from `root` on. Nothing when
/// it is not there.
pub fn entries(root: &Path, dir: &Path) -> Result<Vec<PathBuf>, Error> {
    let path = root.join(dir);
    match fs::read_dir(&path) {
        Ok(entries) => Ok(entries.flatten().map(|e| dir.join(e.file_name())).collect()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(Error::io(&path, e)),
    }
}

/// Moves several files or directories into one time stamped folder in the
/// project trash (P8) and returns where each one went. If one cannot be
/// moved, the ones already moved are put back.
pub fn move_all_to_trash(root: &Path, relative: &[PathBuf]) -> Result<Vec<PathBuf>, Error> {
    let trash = root.join(TRASH_DIR);
    let batch = stamped(|stamp| trash.join(stamp));
    let mut moved: Vec<PathBuf> = Vec::new();
    for path in relative {
        let target = batch.join(path);
        let result = match target.parent() {
            Some(parent) => create_dir(parent),
            None => Ok(()),
        }
        .and_then(|()| rename(&root.join(path), &target));
        if let Err(e) = result {
            for (path, target) in relative.iter().zip(&moved) {
                let _ = rename(target, &root.join(path));
            }
            return Err(e);
        }
        moved.push(target);
    }
    Ok(moved)
}

/// Moves a file out of the trash back to `to`, creating its directory if it
/// is gone. An existing file is never replaced.
pub fn restore_from_trash(from: &Path, to: &Path) -> Result<(), Error> {
    if let Some(parent) = to.parent() {
        create_dir(parent)?;
    }
    rename(from, to)
}

/// Removes `path` and every folder in it, if they hold no files. A folder
/// holding a file is left, with the folders on the way to it, so nothing
/// but empty folders is ever removed.
pub fn remove_empty_dirs(path: &Path) {
    let Ok(entries) = fs::read_dir(path) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            remove_empty_dirs(&entry.path());
        }
    }
    // Fails, and so leaves it, unless it is now empty.
    let _ = fs::remove_dir(path);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_empty_folders_are_removed() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("batch");
        fs::create_dir_all(root.join("a/b/c")).unwrap();
        fs::create_dir_all(root.join("d/e")).unwrap();
        fs::write(root.join("d/e/keep.jpg"), [0]).unwrap();
        remove_empty_dirs(&root);
        assert!(!root.join("a").exists());
        assert!(root.join("d/e/keep.jpg").is_file());
        fs::remove_file(root.join("d/e/keep.jpg")).unwrap();
        remove_empty_dirs(&root);
        assert!(!root.exists());
    }

    #[test]
    fn level_names_are_upper_case_with_underscores() {
        assert_eq!(level_dir_name(1, "Scene One"), "0001_SCENE_ONE");
        assert_eq!(level_dir_name(12, " car/chase! 2 "), "0012_CAR_CHASE__2");
        assert_eq!(level_dir_name(3, "café"), "0003_CAFÉ");
        assert_eq!(take_dir_name(7), "0007_TAKE");
    }

    #[test]
    fn dir_numbers_need_four_digits() {
        assert_eq!(dir_number("0012_CAR"), Some(12));
        assert_eq!(dir_number("0003_TAKE.moving"), Some(3));
        assert_eq!(dir_number("12_CAR"), None);
        assert_eq!(dir_number("CAR"), None);
    }

    #[test]
    fn sync_swaps_names() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("0001_A")).unwrap();
        fs::create_dir(dir.path().join("0002_B")).unwrap();
        fs::write(dir.path().join("0001_A/marker"), "a").unwrap();

        let mut a = "0001_A".to_owned();
        let mut b = "0002_B".to_owned();
        let wanted = ["0002_A".to_owned(), "0001_B".to_owned()];
        sync_dir_names(dir.path(), &mut [&mut a, &mut b], &wanted).unwrap();

        assert_eq!([a, b], wanted);
        assert!(dir.path().join("0002_A/marker").is_file());
        assert!(dir.path().join("0001_B").is_dir());
    }

    #[test]
    fn image_files_keep_their_extension() {
        let dir = tempfile::tempdir().unwrap();
        for name in [
            "000002.cr3",
            "000001.jpg",
            "000001.conf",
            "12.jpg",
            "notes.txt",
        ] {
            fs::write(dir.path().join(name), "x").unwrap();
        }
        assert_eq!(
            image_files(dir.path()).unwrap(),
            [
                (1, "conf".to_owned()),
                (1, "jpg".to_owned()),
                (2, "cr3".to_owned())
            ]
        );
        assert_eq!(image_numbers(dir.path(), "jpg").unwrap(), [1]);
        assert!(image_files(&dir.path().join("missing")).unwrap().is_empty());
    }

    #[test]
    fn trash_batches_can_be_restored() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("a/b")).unwrap();
        fs::write(root.join("a/b/1.jpg"), "1").unwrap();
        fs::write(root.join("a/2.jpg"), "2").unwrap();
        let files = [PathBuf::from("a/b/1.jpg"), PathBuf::from("a/2.jpg")];
        let moved = move_all_to_trash(root, &files).unwrap();
        assert!(!root.join("a/b/1.jpg").exists());
        assert_eq!(moved[0].parent().unwrap().parent(), moved[1].parent());
        assert_eq!(fs::read_to_string(&moved[1]).unwrap(), "2");

        // A file missing part way through puts the others back.
        fs::write(root.join("a/3.jpg"), "3").unwrap();
        let missing = [PathBuf::from("a/3.jpg"), PathBuf::from("a/4.jpg")];
        assert!(move_all_to_trash(root, &missing).is_err());
        assert!(root.join("a/3.jpg").is_file());

        fs::remove_dir(root.join("a/b")).unwrap();
        restore_from_trash(&moved[0], &root.join("a/b/1.jpg")).unwrap();
        assert_eq!(fs::read_to_string(root.join("a/b/1.jpg")).unwrap(), "1");
        assert!(restore_from_trash(&moved[1], &root.join("a/3.jpg")).is_err());
    }
}
