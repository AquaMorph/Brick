//! Keeping a second copy of a project in a folder of the user's, such as one
//! on another drive (P22).
//!
//! Nothing in a backup is ever deleted (R3). A file the project no longer
//! has, or has another file in place of, is moved to the backup's own trash,
//! so a project damaged or emptied by accident never takes its backup with
//! it.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::OsString;
use std::fs::{self, File, Metadata};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::folder_icon;

use super::{CACHE_DIR, Error, LOCK_FILE, PROJECT_CONF, Result, disk};

/// In a backup, the path of the project it is of, so two projects whose
/// folders share a name never share a backup.
pub(super) const MARKER: &str = ".brick-backup";
/// The file being copied into a backup, until it is whole, and the folder in
/// its trash where copies wait for their place.
const PARTIAL: &str = ".partial";
/// How far apart the times of a file and its copy may be: what FAT32, the
/// coarsest of the formats external drives come in, rounds them to.
const TIME_SLACK: Duration = Duration::from_secs(2);
/// The largest file read whole before it is written to the backup, larger
/// than any camera's RAW file. Tests go past it with a small one.
const READ_WHOLE: u64 = if cfg!(test) {
    64 * 1024
} else {
    256 * 1024 * 1024
};
/// How often a pass starts over when the project's folders are renamed
/// under it.
const ATTEMPTS: usize = 3;

/// The files under a folder by their path in it.
type Files = BTreeMap<PathBuf, Metadata>;

/// Files whose copies were found the same by reading them, as the backup's
/// disk did not keep their times, with the times both had. Kept from one
/// pass to the next, so they are not all read again on each.
#[derive(Default)]
pub struct Verified(HashMap<PathBuf, (SystemTime, SystemTime)>);

/// Brings the backup of the project at `root` in `folder` up to date and
/// returns where it is, or `None` when `go_on`, asked before each file is
/// copied, stopped it. The project is only read. `folder` must exist: one on
/// a drive that is not plugged in is an error, never made anew.
pub fn back_up(
    root: &Path,
    folder: &Path,
    verified: &mut Verified,
    go_on: &mut dyn FnMut() -> bool,
) -> Result<Option<PathBuf>> {
    let root = root.canonicalize().map_err(|e| Error::io(root, e))?;
    // Shown as the user picked it, not with its links resolved.
    let picked = folder;
    let folder = picked.canonicalize().map_err(|e| Error::io(picked, e))?;
    if folder.starts_with(&root) || root.parent() == Some(&folder) {
        return Err(Error::Invalid(t!(
            "backup-same-folder",
            path = picked.display().to_string()
        )));
    }
    let mut attempt = 1;
    loop {
        match update(&root, &folder, verified, go_on) {
            Ok(dest) => return Ok(dest.and_then(|d| Some(picked.join(d.file_name()?)))),
            // A scene renamed or a frame removed meanwhile.
            Err(Error::Io { path, source })
                if source.kind() == io::ErrorKind::NotFound
                    && path.starts_with(&root)
                    && root.is_dir()
                    && attempt < ATTEMPTS =>
            {
                attempt += 1;
            }
            Err(e) => return Err(e),
        }
    }
}

/// The folder in `folder` holding the backup of the project at `root`, made
/// if there is none: named as the project's, or numbered after it when that
/// name is something else's.
fn backup_dir(root: &Path, folder: &Path) -> Result<PathBuf> {
    let name = root.file_name().unwrap_or_default();
    let source = root.to_string_lossy();
    let mut number = 1;
    loop {
        let mut name = name.to_owned();
        if number > 1 {
            name.push(format!(" ({number})"));
        }
        let dest = folder.join(name);
        let marker = dest.join(MARKER);
        match fs::read_to_string(&marker) {
            Ok(of) if of == source => return Ok(dest),
            Ok(_) => {}
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(Error::io(&marker, e)),
            Err(_) => {
                let free = match fs::read_dir(&dest) {
                    Ok(mut entries) => entries.next().is_none(),
                    Err(e) => e.kind() == io::ErrorKind::NotFound,
                };
                if free {
                    disk::create_dir(&dest)?;
                    disk::write_file(&marker, source.as_bytes())?;
                    return Ok(dest);
                }
            }
        }
        number += 1;
    }
}

/// Makes the backup in `folder` hold what `root` does and returns where it
/// is, or `None` when stopped by `go_on`.
///
/// Everything the backup lacks is copied into it before anything already
/// there is touched. Only then does it all change places, which only renames
/// files and is not stopped, so a pass that is stopped or runs out of room
/// leaves the backup as whole as it was.
fn update(
    root: &Path,
    folder: &Path,
    verified: &mut Verified,
    go_on: &mut dyn FnMut() -> bool,
) -> Result<Option<PathBuf>> {
    // Everything is listed before anything is changed, so a drive pulled out
    // part way through never looks like files that were removed.
    let source = list(root)?;
    if !source.contains_key(Path::new(PROJECT_CONF)) {
        let path = root.join(PROJECT_CONF);
        return Err(Error::io(&path, io::ErrorKind::NotFound.into()));
    }
    let dest = &backup_dir(root, folder)?;
    let mut kept = list(dest)?;
    // Frames of two takes can share a number and a size, and even a time
    // when they were copied together. Where a scene has moved, only the
    // contents then say which of them a file is. The project's are counted
    // too, as a pass cut off part way may have left one of them in the trash.
    let count = |files: &Files| {
        let mut alike: HashMap<_, usize> = HashMap::new();
        for (path, meta) in files {
            *alike.entry(name_and_size(path, meta)).or_default() += 1;
        }
        alike
    };
    let alike = [count(&source), count(&kept)];
    let mut wanted = Vec::new();
    for (path, meta) in &source {
        let same = match kept.get(path) {
            Some(copy) if meta.len() != copy.len() => false,
            Some(copy)
                if is_config(path) || alike.iter().any(|a| a[&name_and_size(path, copy)] > 1) =>
            {
                same_contents(&root.join(path), &dest.join(path))?
            }
            Some(copy) => verified.same_file(path, root, meta, dest, copy)?,
            None => false,
        };
        if same {
            kept.remove(path);
        } else {
            wanted.push(path);
        }
    }
    // What is left in `kept` is not in the project, or not as it is now. A
    // config file still in it is replaced in place, as it often changes.
    kept.retain(|path, _| !(is_config(path) && source.contains_key(path)));

    let trash = dest.join(disk::TRASH_DIR);
    let batch = new_batch(&trash);
    // Where a copy waits that cannot have its place until the end.
    let waiting = batch.join(PARTIAL);
    let mut spare = if wanted.iter().all(|path| is_config(path)) {
        Spare::new()
    } else {
        spare_images(dest, &kept, &trash, &batch)?
    };
    // Config files go last, so the frames they list are there before them.
    wanted.sort_by_key(|path| is_config(path));
    // What changes places at the end, first of all what is in the way.
    let mut moves: Vec<_> = kept
        .keys()
        .map(|path| (dest.join(path), batch.join(path)))
        .collect();
    for path in wanted {
        let (from, to) = (root.join(path), dest.join(path));
        // A scene renamed or moved takes its frames with it, which are
        // moved rather than copied again.
        let alike = spare.entry(name_and_size(path, &source[path])).or_default();
        let mut found = None;
        for (i, (now, _)) in alike.iter().enumerate() {
            if !go_on() {
                return Ok(None);
            }
            // One that cannot be read is no use, and is copied again.
            if same_contents(&from, now).unwrap_or(false) {
                found = Some(i);
                break;
            }
        }
        if let Some(i) = found {
            moves.push((alike.remove(i).1, to));
            continue;
        }
        if !go_on() {
            return Ok(None);
        }
        // Asked of the disk, as it may not tell upper from lower case.
        if is_config(path) || to.exists() {
            let wait = waiting.join(path);
            copy(&from, &source[path], dest, &wait)?;
            moves.push((wait, to));
        } else {
            copy(&from, &source[path], dest, &to)?;
        }
    }
    if moves.is_empty() {
        return Ok(Some(dest.clone()));
    }

    check_there(dest)?;
    // Folders take room, so all are made before anything is moved.
    let dirs: BTreeSet<_> = moves.iter().filter_map(|(_, to)| to.parent()).collect();
    for dir in &dirs {
        disk::create_dir(dir)?;
    }
    for (from, to) in &moves {
        fs::rename(from, to).map_err(|e| Error::io(to, e))?;
    }
    for dir in dirs {
        disk::sync_parent(&dir.join(PROJECT_CONF)).map_err(|e| Error::io(dir, e))?;
    }
    remove_emptied(dest);
    Ok(Some(dest.clone()))
}

/// Fails when the drive `dest` is on was pulled out, so no folders are made
/// where it was.
fn check_there(dest: &Path) -> Result<()> {
    let marker = dest.join(MARKER);
    if marker.is_file() {
        Ok(())
    } else {
        Err(Error::io(&marker, io::ErrorKind::NotFound.into()))
    }
}

/// The files of a project or a backup, but for its trash, what can be made
/// again, and what belongs to the folder itself.
fn list(root: &Path) -> Result<Files> {
    let mut files = Files::new();
    let mut dirs = vec![PathBuf::new()];
    while let Some(dir) = dirs.pop() {
        let at = root.join(&dir);
        let top = dir.as_os_str().is_empty();
        for entry in fs::read_dir(&at).map_err(|e| Error::io(&at, e))? {
            let entry = entry.map_err(|e| Error::io(&at, e))?;
            let name = entry.file_name();
            let own = [disk::TRASH_DIR, CACHE_DIR, LOCK_FILE, MARKER, PARTIAL];
            let skipped = top
                && (own.iter().any(|own| name == *own)
                    || folder_icon::FILES.iter().any(|icon| name == *icon)
                    || disk::is_discard(&entry));
            let text = name.to_string_lossy();
            // What macOS puts beside files on drives such as exFAT ones, and
            // in folders seen in Finder.
            let system = text.starts_with("._") || text == ".DS_Store";
            // A config file being written, not yet in place.
            if skipped || system || text.ends_with(".tmp") {
                continue;
            }
            let path = entry.path();
            let meta = fs::metadata(&path).map_err(|e| Error::io(&path, e))?;
            if meta.is_dir() {
                dirs.push(dir.join(name));
            } else {
                files.insert(dir.join(name), meta);
            }
        }
    }
    Ok(files)
}

/// Whether a file is one of the project's config files or their copies,
/// which are small and change in place, unlike everything else in it.
fn is_config(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext == "conf" || ext == "bak")
}

fn same_time(a: &Metadata, b: &Metadata) -> bool {
    let (Ok(a), Ok(b)) = (a.modified(), b.modified()) else {
        return false;
    };
    a.duration_since(b).or_else(|_| b.duration_since(a)).ok() <= Some(TIME_SLACK)
}

fn name_and_size(path: &Path, meta: &Metadata) -> (OsString, u64) {
    (path.file_name().unwrap_or_default().to_owned(), meta.len())
}

fn same_contents(a: &Path, b: &Path) -> Result<bool> {
    let read = |path: &Path| fs::read(path).map_err(|e| Error::io(path, e));
    Ok(read(a)? == read(b)?)
}

impl Verified {
    /// Whether the image at `path` in `dest`, described by `copy`, is a copy
    /// of the one in `root`, which is the same size. The same time is enough,
    /// as an image is never changed. Some disks do not keep the times they
    /// are given, so otherwise the contents are compared.
    fn same_file(
        &mut self,
        path: &Path,
        root: &Path,
        meta: &Metadata,
        dest: &Path,
        copy: &Metadata,
    ) -> Result<bool> {
        if same_time(meta, copy) {
            return Ok(true);
        }
        let times = meta.modified().ok().zip(copy.modified().ok());
        if times.is_some() && self.0.get(path) == times.as_ref() {
            return Ok(true);
        }
        let same = same_contents(&root.join(path), &dest.join(path))?;
        if let Some(times) = times.filter(|_| same) {
            self.0.insert(path.to_owned(), times);
        }
        Ok(same)
    }
}

/// Copies a file into the backup `dest`, under another name until all of it
/// is on the disk, so a drive unplugged part way through never leaves part
/// of a frame under its name.
fn copy(from: &Path, meta: &Metadata, dest: &Path, to: &Path) -> Result<()> {
    check_there(dest)?;
    if let Some(dir) = to.parent() {
        disk::create_dir(dir)?;
    }
    let partial = dest.join(PARTIAL);
    // One left by a pass cut off part way may be read-only, and could not
    // be written over.
    disk::remove_partial(&partial).map_err(|e| Error::io(to, e))?;
    // Windows does not rename a folder while a file in it is open, so a
    // frame is not kept open while it is written to what may be a slow
    // drive, or its scene could not be renamed meanwhile. Only a long
    // reference video or sound is too large for that.
    let bytes = if meta.len() <= READ_WHOLE {
        let data = fs::read(from).map_err(|e| Error::io(from, e))?;
        fs::write(&partial, &data).map(|()| data.len() as u64)
    } else {
        disk::copy_file(from, &partial)
    }
    .map_err(|e| {
        let _ = disk::remove_partial(&partial);
        // Copying can fail on either side; say the one that did.
        let path = if from.exists() { to } else { from };
        Error::io(path, e)
    })?;
    let finish = || {
        let copied = File::options().write(true).open(&partial)?;
        if copied.metadata()?.len() != bytes {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        if let Ok(modified) = meta.modified() {
            // Without it the contents are compared next time.
            let _ = copied.set_modified(modified);
        }
        disk::flush(&copied, &partial)?;
        drop(copied);
        fs::rename(&partial, to)?;
        disk::sync_parent(to)
    };
    finish().map_err(|e| {
        let _ = disk::remove_partial(&partial);
        Error::io(to, e)
    })
}

/// Images in a backup that are not in their place, by file name and size:
/// where each is now, and where it is once what the project no longer has is
/// in the trash.
type Spare = HashMap<(OsString, u64), Vec<(PathBuf, PathBuf)>>;

/// The images among `kept`, which are about to go to `batch`, and those
/// already in the trash, where a pass cut off part way may have left them.
fn spare_images(dest: &Path, kept: &Files, trash: &Path, batch: &Path) -> Result<Spare> {
    let mut spare = Spare::new();
    let mut add = |path: &Path, meta: &Metadata, now: PathBuf, then: PathBuf| {
        if !is_config(path) {
            let alike = spare.entry(name_and_size(path, meta)).or_default();
            alike.push((now, then));
        }
    };
    for (path, meta) in kept {
        add(path, meta, dest.join(path), batch.join(path));
    }
    if trash.is_dir() {
        for (path, meta) in &list(trash)? {
            add(path, meta, trash.join(path), trash.join(path));
        }
    }
    Ok(spare)
}

/// A free time stamped folder in `trash`, named as
/// [`disk::move_all_to_trash`] names it.
fn new_batch(trash: &Path) -> PathBuf {
    let mut stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    while trash.join(stamp.to_string()).exists() {
        stamp += 1;
    }
    trash.join(stamp.to_string())
}

/// Removes the folders a pass left empty.
fn remove_emptied(dest: &Path) {
    for entry in fs::read_dir(dest).into_iter().flatten().flatten() {
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            disk::remove_empty_dirs(&entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FrameRate, Project};
    use brick_camera::{CameraSettings, Capture, Original};

    fn capture(byte: u8) -> Capture {
        Capture {
            orientation: Default::default(),
            full: Original {
                extension: "cr3".into(),
                data: vec![byte; 1000 + usize::from(byte)],
            },
            high_res: vec![byte; 100 + usize::from(byte)],
        }
    }

    struct Setup {
        dir: tempfile::TempDir,
        project: Project,
        folder: PathBuf,
    }

    /// A project of two scenes named the same, with two frames in each.
    fn setup() -> Setup {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("Drive");
        fs::create_dir(&folder).unwrap();
        let root = dir.path().join("Film");
        let mut project = Project::create(&root, "Film", FrameRate::default()).unwrap();
        for first in [1, 3] {
            let scene = project.add_scene("Scene").unwrap();
            let shot = project.add_shot(scene, "Shot").unwrap();
            let take = project.add_take(shot).unwrap();
            for byte in [first, first + 1] {
                project
                    .add_frame_now(take, 9, &capture(byte), Some(&[byte]))
                    .unwrap();
            }
        }
        Setup {
            dir,
            project,
            folder,
        }
    }

    impl Setup {
        /// Backs up, and returns where to and how many files were copied or
        /// moved.
        fn run(&self) -> (PathBuf, usize) {
            let mut files = 0;
            let mut go_on = || {
                files += 1;
                true
            };
            let dest = back_up(
                self.project.root(),
                &self.folder,
                &mut Verified::default(),
                &mut go_on,
            )
            .unwrap()
            .unwrap();
            assert!(!dest.join(PARTIAL).exists());
            (dest, files)
        }

        /// Makes every file as close in time as Save Project As does.
        fn copied_together(&self) {
            for path in list(self.project.root()).unwrap().into_keys() {
                File::options()
                    .write(true)
                    .open(self.project.root().join(path))
                    .unwrap()
                    .set_modified(UNIX_EPOCH)
                    .unwrap();
            }
        }

        fn assert_same(&self, dest: &Path) {
            assert_eq!(contents(self.project.root()), contents(dest));
        }
    }

    fn contents(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
        list(root)
            .unwrap()
            .into_keys()
            .map(|path| {
                let bytes = fs::read(root.join(&path)).unwrap();
                (path, bytes)
            })
            .collect()
    }

    /// Every file in a backup's trash.
    fn trashed(dest: &Path) -> Vec<Vec<u8>> {
        let trash = dest.join(disk::TRASH_DIR);
        if !trash.exists() {
            return Vec::new();
        }
        contents(&trash).into_values().collect()
    }

    #[test]
    fn a_backup_opens_as_the_same_project() {
        let s = setup();
        let (dest, _) = s.run();
        assert_eq!(dest, s.folder.join("Film"));
        s.assert_same(&dest);
        let backup = Project::open(&dest).unwrap();
        assert_eq!(backup.name(), "Film");
        assert_eq!(backup.scenes()[1].shots()[0].takes()[0].frames(), [1, 2]);
    }

    #[test]
    fn only_what_changed_is_copied_again() {
        let mut s = setup();
        s.run();
        assert_eq!(s.run().1, 0);
        let take = crate::ShotId { scene: 0, shot: 0 }.take(1);
        s.project
            .add_frame_now(take, 9, &capture(9), Some(&[9]))
            .unwrap();
        // Three images, take.conf, and its copy.
        let (dest, files) = s.run();
        assert_eq!(files, 5);
        s.assert_same(&dest);
        assert!(trashed(&dest).is_empty());
    }

    /// Two scenes with the same names swap places, so every frame's path is
    /// one another frame had.
    #[test]
    fn reordered_scenes_move_their_frames_without_mixing_them() {
        let mut s = setup();
        s.copied_together();
        let mut verified = Verified::default();
        // Back and forth, so nothing found before is taken for granted.
        for _ in 0..3 {
            let dest = back_up(s.project.root(), &s.folder, &mut verified, &mut || true)
                .unwrap()
                .unwrap();
            s.assert_same(&dest);
            assert!(trashed(&dest).is_empty());
            s.project.move_scene(0, 1).unwrap();
        }
        s.project.rename_scene(0, "Opening").unwrap();
        let (dest, _) = s.run();
        s.assert_same(&dest);
        assert!(!dest.join("0001_SCENE").exists());
        assert!(
            trashed(&dest).iter().all(|file| file.len() < 1000),
            "a frame was copied again rather than moved"
        );
    }

    /// A backup turned off just after a scene is renamed is not looked after
    /// again, so the last pass must leave it whole.
    #[test]
    fn a_stopped_pass_leaves_a_whole_backup() {
        let mut s = setup();
        let (dest, _) = s.run();
        let before = contents(&dest);
        s.project.rename_scene(1, "Opening").unwrap();
        // A frame put where another was, which is copied before it is.
        let frames = "0001_SCENE/0001_SHOT/0001_TAKE/frames/full_res";
        let replaced = s.project.root().join(frames).join("000001.cr3");
        fs::write(replaced, [7; 9]).unwrap();
        let mut stops = 0;
        loop {
            let mut left = stops;
            let mut go_on = || {
                left -= 1;
                left >= 0
            };
            let verified = &mut Verified::default();
            let done = back_up(s.project.root(), &s.folder, verified, &mut go_on).unwrap();
            let now = contents(&dest);
            if done.is_some() {
                break;
            }
            assert_eq!(now, before, "stopped after {stops} files");
            stops += 1;
        }
        assert!(stops > 1);
        s.assert_same(&dest);
        // Only the replaced frame and the renamed scene's old config files.
        let images = trashed(&dest)
            .into_iter()
            .filter(|file| *file == vec![1; 1001] || file.len() == 9);
        assert_eq!(images.count(), 1);
    }

    #[test]
    fn a_full_disk_leaves_a_whole_backup() {
        let mut s = setup();
        let (dest, _) = s.run();
        let before = contents(&dest);
        s.project.rename_scene(1, "Opening").unwrap();
        // In the way of every file written.
        fs::create_dir(dest.join(PARTIAL)).unwrap();
        let full = back_up(
            s.project.root(),
            &s.folder,
            &mut Verified::default(),
            &mut || true,
        );
        assert!(full.is_err());
        assert_eq!(contents(&dest), before);
        fs::remove_dir(dest.join(PARTIAL)).unwrap();
        s.assert_same(&s.run().0);
    }

    /// A long video or sound off a locked card or a shared drive.
    #[test]
    fn a_large_read_only_file_is_backed_up() {
        let s = setup();
        let name = "large.mov";
        let large = s.project.root().join(name);
        let data = vec![7; usize::try_from(READ_WHOLE).unwrap() + 1];
        fs::write(&large, &data).unwrap();
        crate::tests::set_read_only(&large);
        let (dest, _) = s.run();
        s.assert_same(&dest);
        assert!(fs::metadata(&large).unwrap().permissions().readonly());
        let copy = fs::metadata(dest.join(name)).unwrap();
        assert!(!copy.permissions().readonly());
        assert!(same_time(&fs::metadata(&large).unwrap(), &copy));
        assert_eq!(s.run().1, 0);
    }

    /// Whatever the size of the file copied next, one pass is enough.
    #[test]
    fn a_read_only_partial_file_is_replaced() {
        for size in [9, READ_WHOLE + 1] {
            let s = setup();
            let (dest, _) = s.run();
            let data = vec![7; usize::try_from(size).unwrap()];
            fs::write(s.project.root().join("walk.mov"), data).unwrap();
            fs::write(dest.join(PARTIAL), "cut off").unwrap();
            crate::tests::set_read_only(&dest.join(PARTIAL));
            s.run();
            s.assert_same(&dest);
        }
    }

    /// What a link in the place of the partial file points at is not the
    /// backup's to write or change.
    #[cfg(unix)]
    #[test]
    fn a_link_for_a_partial_file_is_not_followed() {
        let s = setup();
        let (dest, _) = s.run();
        let other = s.dir.path().join("other");
        fs::write(&other, "mine").unwrap();
        crate::tests::set_read_only(&other);
        std::os::unix::fs::symlink(&other, dest.join(PARTIAL)).unwrap();
        fs::write(s.project.root().join("walk.mov"), "walk").unwrap();
        s.run();
        s.assert_same(&dest);
        assert_eq!(fs::read(&other).unwrap(), b"mine");
        assert!(fs::metadata(&other).unwrap().permissions().readonly());
    }

    /// macOS writes these on its own, so they come and go in a backup.
    #[test]
    fn files_the_system_makes_are_left_alone() {
        let s = setup();
        let (dest, _) = s.run();
        for name in ["._project.conf", ".DS_Store", "0001_SCENE/._scene.conf"] {
            fs::write(dest.join(name), "system").unwrap();
        }
        assert_eq!(s.run().1, 0);
        assert!(dest.join("._project.conf").is_file());
        assert!(!dest.join(disk::TRASH_DIR).exists());
    }

    /// A crash while two scenes swap places leaves frames of one in the
    /// trash, and those of the other where frames just like them belong.
    #[test]
    fn a_crash_part_way_through_a_swap_is_put_right() {
        let mut s = setup();
        s.copied_together();
        let (dest, _) = s.run();
        s.project.move_scene(0, 1).unwrap();
        let batch = dest.join(disk::TRASH_DIR).join("1");
        fs::create_dir_all(&batch).unwrap();
        fs::rename(dest.join("0001_SCENE"), batch.join("0001_SCENE")).unwrap();
        s.run();
        s.assert_same(&dest);
        assert!(
            trashed(&dest).iter().all(|file| file.len() < 1000),
            "a frame was copied again rather than moved"
        );
    }

    /// Nothing that happens to the project deletes a frame from its backup
    /// (R3).
    #[test]
    fn frames_lost_from_the_project_stay_in_the_backup() {
        let s = setup();
        s.run();
        let frames = Path::new("0001_SCENE/0001_SHOT/0001_TAKE/frames/full_res");
        let root = s.project.root();
        fs::remove_file(root.join(frames).join("000001.cr3")).unwrap();
        // Damaged in place, at another size.
        fs::write(root.join(frames).join("000002.cr3"), [0; 5]).unwrap();
        let (dest, _) = s.run();
        s.assert_same(&dest);
        let trashed = trashed(&dest);
        assert!(trashed.contains(&vec![1; 1001]));
        assert!(trashed.contains(&vec![2; 1002]));
    }

    #[test]
    fn a_project_that_is_gone_leaves_its_backup_as_it_is() {
        let s = setup();
        let (dest, _) = s.run();
        let before = contents(&dest);
        fs::remove_file(s.project.root().join(PROJECT_CONF)).unwrap();
        assert!(
            back_up(
                s.project.root(),
                &s.folder,
                &mut Verified::default(),
                &mut || true
            )
            .is_err()
        );
        // Nor is one made.
        let empty = s.dir.path().join("Empty");
        fs::create_dir(&empty).unwrap();
        assert!(
            back_up(
                s.project.root(),
                &empty,
                &mut Verified::default(),
                &mut || true
            )
            .is_err()
        );
        assert!(contents(&empty).is_empty() && !empty.join("Film").exists());
        // Closed first, as Windows does not rename a folder in use.
        let root = s.project.root().to_owned();
        drop(s.project);
        fs::rename(&root, s.dir.path().join("Away")).unwrap();
        assert!(back_up(&root, &s.folder, &mut Verified::default(), &mut || true).is_err());
        assert_eq!(contents(&dest), before);
    }

    #[test]
    fn a_folder_that_is_not_there_is_never_made() {
        let s = setup();
        let gone = s.dir.path().join("Unplugged");
        assert!(
            back_up(
                s.project.root(),
                &gone,
                &mut Verified::default(),
                &mut || true
            )
            .is_err()
        );
        assert!(!gone.exists());
    }

    #[test]
    fn the_project_and_its_backup_are_never_the_same_folder() {
        let s = setup();
        for folder in [s.dir.path().to_owned(), s.project.root().join("0001_SCENE")] {
            let error = back_up(
                s.project.root(),
                &folder,
                &mut Verified::default(),
                &mut || true,
            )
            .unwrap_err();
            assert!(matches!(error, Error::Invalid(_)));
        }
    }

    /// Something else in the way, or another project of the same name, is
    /// left alone.
    #[test]
    fn a_folder_of_something_else_is_not_used() {
        let s = setup();
        fs::create_dir(s.folder.join("Film")).unwrap();
        fs::write(s.folder.join("Film/mine.txt"), "mine").unwrap();
        let (dest, _) = s.run();
        assert!(dest.ends_with("Film (2)"));
        let other = s.dir.path().join("Other/Film");
        Project::create(&other, "Other", FrameRate::default()).unwrap();
        let third = back_up(&other, &s.folder, &mut Verified::default(), &mut || true)
            .unwrap()
            .unwrap();
        assert!(third.ends_with("Film (3)"));
        s.assert_same(&s.run().0);
        assert_eq!(
            fs::read_to_string(s.folder.join("Film/mine.txt")).unwrap(),
            "mine"
        );
    }

    #[test]
    fn a_backup_stopped_part_way_goes_on_from_there() {
        let s = setup();
        let mut left = 4;
        let mut go_on = || {
            left -= 1;
            left > 0
        };
        assert!(
            back_up(
                s.project.root(),
                &s.folder,
                &mut Verified::default(),
                &mut go_on
            )
            .unwrap()
            .is_none()
        );
        let all = contents(s.project.root()).len();
        let (dest, files) = s.run();
        assert_eq!(files, all - 3);
        s.assert_same(&dest);
    }

    /// A disk that does not keep the times it is given must not have every
    /// frame copied, and the last copy trashed, on every pass.
    #[test]
    fn a_disk_that_loses_times_is_not_copied_to_again() {
        let s = setup();
        let (dest, _) = s.run();
        let image = dest.join("0001_SCENE/0001_SHOT/0001_TAKE/frames/full_res/000001.cr3");
        File::options()
            .write(true)
            .open(image)
            .unwrap()
            .set_modified(UNIX_EPOCH)
            .unwrap();
        assert_eq!(s.run().1, 0);
        assert!(trashed(&dest).is_empty());
        let mut verified = Verified::default();
        for _ in 0..2 {
            back_up(s.project.root(), &s.folder, &mut verified, &mut || true).unwrap();
            assert_eq!(verified.0.len(), 1);
        }
    }

    /// P22: checked against a list made without the code backups use, so a
    /// file it wrongly leaves out is missed.
    #[test]
    fn a_backup_holds_every_file_but_what_can_be_made_again() {
        let mut s = setup();
        let shot = crate::ShotId { scene: 0, shot: 0 };
        let staged = s.dir.path().join("staged");
        for (name, video) in [("line.wav", false), ("walk.mp4", true)] {
            fs::write(&staged, name).unwrap();
            if video {
                s.project.set_reference(shot, &staged, name).unwrap();
            } else {
                s.project.add_audio_clip(shot, &staged, name, 1).unwrap();
            }
        }
        let drawings = crate::Drawings {
            hidden: true,
            items: Vec::new(),
        };
        s.project.set_drawings(shot, drawings).unwrap();
        s.project
            .add_test_shot(shot, capture(9), CameraSettings::default())
            .unwrap();
        s.project.finish_saving();
        let root = s.project.root().to_owned();
        fs::write(root.join("0001_SCENE/scene.conf.damaged"), "kept").unwrap();
        // What a person put in the project is theirs to keep.
        fs::write(root.join("0001_SCENE/notes.txt"), "mine").unwrap();
        let left_out = [
            ".trash/1/x",
            ".cache/x",
            ".trash.discard-1/x",
            "._a",
            ".DS_Store",
            "0001_SCENE/.DS_Store",
            "0001_SCENE/shot.conf.tmp",
        ];
        for path in left_out {
            let path = root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "again").unwrap();
        }
        let (dest, _) = s.run();

        let mut found = Vec::new();
        let mut dirs = vec![dest.clone()];
        while let Some(dir) = dirs.pop() {
            for entry in fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    dirs.push(path);
                } else {
                    let relative = path.strip_prefix(&dest).unwrap().to_owned();
                    if relative != Path::new(MARKER) {
                        assert_eq!(
                            fs::read(&path).unwrap(),
                            fs::read(root.join(&relative)).unwrap(),
                            "{}",
                            relative.display()
                        );
                    }
                    found.push(relative.to_string_lossy().replace('\\', "/"));
                }
            }
        }
        found.sort();
        let take = |files: &mut Vec<String>, shot: &str| {
            for frame in ["000001", "000002"] {
                files.extend([
                    format!("{shot}/0001_TAKE/frames/full_res/{frame}.cr3"),
                    format!("{shot}/0001_TAKE/frames/preview/high_res/{frame}.jpg"),
                    format!("{shot}/0001_TAKE/frames/preview/low_res/{frame}.jpg"),
                ]);
            }
        };
        let mut expected = Vec::new();
        take(&mut expected, "0001_SCENE/0001_SHOT");
        take(&mut expected, "0002_SCENE/0001_SHOT");
        for conf in [
            "project.conf",
            "0001_SCENE/scene.conf",
            "0001_SCENE/0001_SHOT/shot.conf",
            "0001_SCENE/0001_SHOT/drawings.conf",
            "0001_SCENE/0001_SHOT/0001_TAKE/take.conf",
            "0002_SCENE/scene.conf",
            "0002_SCENE/0001_SHOT/shot.conf",
            "0002_SCENE/0001_SHOT/0001_TAKE/take.conf",
        ] {
            expected.extend([conf.to_owned(), format!("{conf}.bak")]);
        }
        expected.extend(
            [
                MARKER,
                "0001_SCENE/notes.txt",
                "0001_SCENE/scene.conf.damaged",
                "0001_SCENE/0001_SHOT/audio/line.wav",
                "0001_SCENE/0001_SHOT/reference/walk.mp4",
                "0001_SCENE/0001_SHOT/tests/000001.conf",
                "0001_SCENE/0001_SHOT/tests/000001.jpg",
                "0001_SCENE/0001_SHOT/tests/full_res/000001.cr3",
            ]
            .map(str::to_owned),
        );
        expected.sort();
        assert_eq!(found, expected);
    }
}
