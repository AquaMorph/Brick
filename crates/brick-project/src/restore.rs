//! Putting a removed scene, shot, or take back from the project trash (P8,
//! P19). Removing one moves its folder into a time stamped folder of the
//! trash under the path it had in the project, so what it was, where it
//! went, and when are all read back from the trash itself.

use std::fs;
use std::path::{Path, PathBuf};

use super::*;

/// A scene, shot, or take in the project trash that can be put back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Removed {
    /// The time stamped folder in the trash it was moved to.
    batch: PathBuf,
    /// Its folder inside `batch`, at the path it had in the project.
    relative: PathBuf,
    pub kind: RemovedKind,
    /// When it was removed, in milliseconds since the Unix epoch.
    pub removed_at: u64,
    /// Why it cannot be put back, such as its scene being gone too.
    pub blocked: Option<String>,
    /// What it holds, to show before it is put back.
    pub preview: RemovedPreview,
}

/// What a removed scene, shot, or take holds: how many frames its takes
/// have, and a picture of the last of them, as the project picker shows a
/// project (P2).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RemovedPreview {
    pub frames: usize,
    /// The low resolution preview of the last frame of the last take with
    /// frames (P14), or its high resolution one where it has none.
    pub cover: Option<PathBuf>,
}

/// What was removed, named as the project names it now where it can be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemovedKind {
    Scene {
        name: String,
    },
    Shot {
        scene: String,
        name: String,
    },
    Take {
        scene: String,
        shot: String,
        number: u32,
    },
}

/// What a folder in the trash is, before its parents are looked for.
enum Found {
    Scene(String),
    Shot(String, String),
    Take(String, String, u32),
}

impl Project {
    /// The scenes, shots, and takes in the project trash, most recently
    /// removed first. Frames removed on the Animation tab are put back by
    /// undoing (AT11) and are not listed.
    pub fn removed(&self) -> Vec<Removed> {
        let trash = self.root.join(disk::TRASH_DIR);
        let Ok(entries) = fs::read_dir(&trash) else {
            return Vec::new();
        };
        let mut removed: Vec<Removed> = entries
            .flatten()
            .filter_map(|entry| {
                let stamp: u64 = entry.file_name().to_str()?.parse().ok()?;
                let (relative, found) = find_level(&entry.path())?;
                Some(self.describe(entry.path(), relative, found, stamp))
            })
            .collect();
        removed.sort_by_key(|r| std::cmp::Reverse(r.removed_at));
        removed
    }

    /// Puts a removed scene, shot, or take back where it was, as near its
    /// old place as the project now allows. Its scene or shot is found by
    /// name, so it cannot be put back once that is gone or renamed.
    pub fn restore(&mut self, removed: &Removed) -> Result<()> {
        if let Some(reason) = &removed.blocked {
            return Err(Error::Invalid(reason.clone()));
        }
        // Captures are written to the directories as they are now.
        self.finish_saving();
        let from = removed.batch.join(&removed.relative);
        let dirs: Vec<String> = removed
            .relative
            .components()
            .filter_map(|c| c.as_os_str().to_str().map(str::to_owned))
            .collect();
        match dirs.as_slice() {
            [scene_dir] => self.restore_scene(&from, scene_dir)?,
            [scene_dir, shot_dir] => self.restore_shot(&from, scene_dir, shot_dir)?,
            [scene_dir, shot_dir, take_dir] => {
                self.restore_take(&from, scene_dir, shot_dir, take_dir)?;
            }
            _ => return Err(Error::Invalid(t!("project-restore-gone"))),
        }
        // What is left of the time stamped folder is only empty folders.
        disk::remove_empty_dirs(&removed.batch);
        Ok(())
    }

    fn restore_scene(&mut self, from: &Path, dir: &str) -> Result<()> {
        let index = position(dir, self.scenes.len());
        let target = disk::staging_name(&self.root, index + 1);
        disk::restore_from_trash(from, &self.root.join(&target))?;
        let mut repairs = Vec::new();
        let scene = match load_scene(&self.root.join(&target), target.clone(), &mut repairs) {
            Ok(scene) => scene,
            Err(e) => {
                let _ = disk::restore_from_trash(&self.root.join(&target), from);
                return Err(e);
            }
        };
        self.recovery_errors.append(&mut repairs);
        self.scenes.insert(index, scene);
        if let Some(active) = &mut self.active
            && active.scene >= index
        {
            active.scene += 1;
        }
        self.sync_scene_dirs()?;
        self.save_project_conf()
    }

    fn restore_shot(&mut self, from: &Path, scene_dir: &str, dir: &str) -> Result<()> {
        let scene = self
            .scene_by_dir(scene_dir)
            .ok_or_else(|| Error::Invalid(t!("project-restore-no-scene")))?;
        let index = position(dir, self.scenes[scene].shots.len());
        let parent = self.scene_path(scene);
        let target = disk::staging_name(&parent, index + 1);
        disk::restore_from_trash(from, &parent.join(&target))?;
        let mut repairs = Vec::new();
        let shot = match load_shot(&parent.join(&target), target.clone(), &mut repairs) {
            Ok(shot) => shot,
            Err(e) => {
                let _ = disk::restore_from_trash(&parent.join(&target), from);
                return Err(e);
            }
        };
        self.recovery_errors.append(&mut repairs);
        self.scenes[scene].shots.insert(index, shot);
        if let Some(active) = &mut self.active
            && active.scene == scene
            && active.shot >= index
        {
            active.shot += 1;
        }
        self.sync_shot_dirs(scene)?;
        self.save_project_conf()?;
        // A shot without a chosen take leaves a done scene unfinished.
        self.undo_incomplete(scene)
    }

    fn restore_take(
        &mut self,
        from: &Path,
        scene_dir: &str,
        shot_dir: &str,
        dir: &str,
    ) -> Result<()> {
        let id = self
            .shot_by_dirs(scene_dir, shot_dir)
            .ok_or_else(|| Error::Invalid(t!("project-restore-no-shot")))?;
        let number =
            disk::dir_number(dir).ok_or_else(|| Error::Invalid(t!("project-restore-gone")))?;
        if self.take(id.take(number)).is_some() {
            return Err(Error::Invalid(t!(
                "project-restore-take-exists",
                number = number
            )));
        }
        // A shot made anew since may not have reached this number yet. Reserve
        // it before the take is back, so a new take is never made over it, and
        // one that cannot be reserved is still in the trash.
        let reserved = number + 1;
        if self.scenes[id.scene].shots[id.shot].conf.next_take < reserved {
            self.update_shot(id, |shot| shot.next_take = reserved)?;
        }
        let target = self.take_path(id.take(number));
        disk::restore_from_trash(from, &target)?;
        let mut repairs = Vec::new();
        let take = match load_take(&target, number, &mut repairs) {
            Ok(take) => take,
            Err(e) => {
                let _ = disk::restore_from_trash(&target, from);
                return Err(e);
            }
        };
        self.recovery_errors.append(&mut repairs);
        let takes = &mut self.scenes[id.scene].shots[id.shot].takes;
        let at = takes.partition_point(|t| t.number < number);
        takes.insert(at, take);
        self.sequence_version = next_sequence_version();
        Ok(())
    }

    /// What the folder `relative` in the trash folder `batch` is, named as
    /// the project names its scene and shot now.
    fn describe(&self, batch: PathBuf, relative: PathBuf, found: Found, stamp: u64) -> Removed {
        let (kind, blocked) = match found {
            Found::Scene(name) => (RemovedKind::Scene { name }, None),
            Found::Shot(scene_dir, name) => match self.scene_by_dir(&scene_dir) {
                Some(scene) => (
                    RemovedKind::Shot {
                        scene: self.scenes[scene].conf.name.clone(),
                        name,
                    },
                    None,
                ),
                None => (
                    RemovedKind::Shot {
                        scene: dir_title(&scene_dir),
                        name,
                    },
                    Some(t!("project-restore-no-scene")),
                ),
            },
            Found::Take(scene_dir, shot_dir, number) => {
                match self.shot_by_dirs(&scene_dir, &shot_dir) {
                    Some(id) => {
                        let shot = &self.scenes[id.scene].shots[id.shot];
                        let blocked = self
                            .take(id.take(number))
                            .map(|_| t!("project-restore-take-exists", number = number));
                        (
                            RemovedKind::Take {
                                scene: self.scenes[id.scene].conf.name.clone(),
                                shot: shot.conf.name.clone(),
                                number,
                            },
                            blocked,
                        )
                    }
                    None => (
                        RemovedKind::Take {
                            scene: dir_title(&scene_dir),
                            shot: dir_title(&shot_dir),
                            number,
                        },
                        Some(t!("project-restore-no-shot")),
                    ),
                }
            }
        };
        let preview = preview(&batch.join(&relative));
        Removed {
            batch,
            relative,
            kind,
            removed_at: stamp,
            blocked,
            preview,
        }
    }

    /// The scene whose folder has the name `dir` had, whatever its number
    /// is now. Of several, the one still at the same number.
    fn scene_by_dir(&self, dir: &str) -> Option<usize> {
        let dirs: Vec<&str> = self.scenes.iter().map(|s| s.dir.as_str()).collect();
        by_dir(&dirs, dir)
    }

    fn shot_by_dirs(&self, scene_dir: &str, shot_dir: &str) -> Option<ShotId> {
        let scene = self.scene_by_dir(scene_dir)?;
        let dirs: Vec<&str> = self.scenes[scene]
            .shots
            .iter()
            .map(|s| s.dir.as_str())
            .collect();
        let shot = by_dir(&dirs, shot_dir)?;
        Some(ShotId { scene, shot })
    }
}

/// The scene, shot, or take a time stamped trash folder holds, and its path
/// in it. A folder with no config file of its own, such as the frames a
/// frame edit removed, is none of them.
fn find_level(batch: &Path) -> Option<(PathBuf, Found)> {
    for scene in subdirs(batch) {
        let scene_path = batch.join(&scene);
        // One whose file and copy are both damaged is named after its folder,
        // as it is once put back (P21).
        let config = scene_path.join(SCENE_CONF);
        if disk::has_config(&config) {
            let name = disk::peek_config::<SceneConf>(&config)
                .map_or_else(|_| name_from_dir(&scene), |conf| conf.name);
            return Some((PathBuf::from(&scene), Found::Scene(name)));
        }
        for shot in subdirs(&scene_path) {
            let shot_path = scene_path.join(&shot);
            let config = shot_path.join(SHOT_CONF);
            if disk::has_config(&config) {
                let name = disk::peek_config::<ShotConf>(&config)
                    .map_or_else(|_| name_from_dir(&shot), |conf| conf.name);
                let relative = Path::new(&scene).join(&shot);
                return Some((relative, Found::Shot(scene, name)));
            }
            for take in subdirs(&shot_path) {
                let Some(number) = disk::dir_number(&take) else {
                    continue;
                };
                if disk::has_config(&shot_path.join(&take).join(TAKE_CONF)) {
                    let relative = Path::new(&scene).join(&shot).join(&take);
                    return Some((relative, Found::Take(scene, shot, number)));
                }
            }
        }
    }
    None
}

/// What the scene, shot, or take folder at `path` holds, read from the
/// config files of its takes.
fn preview(path: &Path) -> RemovedPreview {
    let takes = if disk::has_config(&path.join(TAKE_CONF)) {
        vec![path.to_owned()]
    } else if disk::has_config(&path.join(SHOT_CONF)) {
        take_dirs(path)
    } else {
        subdirs(path)
            .into_iter()
            .map(|shot| path.join(shot))
            .filter(|shot| disk::has_config(&shot.join(SHOT_CONF)))
            .flat_map(|shot| take_dirs(&shot))
            .collect()
    };
    let mut preview = RemovedPreview::default();
    for take in takes {
        let Ok(conf) = disk::peek_config::<TakeConf>(&take.join(TAKE_CONF)) else {
            continue;
        };
        preview.frames += conf.frames.len();
        if let Some(&last) = conf.frames.last() {
            let name = image_name(last, "jpg");
            preview.cover = [LOW_RES_DIR, HIGH_RES_DIR]
                .into_iter()
                .map(|dir| take.join(dir).join(&name))
                .find(|file| file.is_file())
                .or(preview.cover);
        }
    }
    preview
}

/// The take folders of the shot folder at `path`, in number order.
fn take_dirs(path: &Path) -> Vec<PathBuf> {
    subdirs(path)
        .into_iter()
        .filter(|take| disk::dir_number(take).is_some())
        .map(|take| path.join(take))
        .filter(|take| disk::has_config(&take.join(TAKE_CONF)))
        .collect()
}

/// The names of the folders in `path`.
fn subdirs(path: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(path) else {
        return Vec::new();
    };
    let mut dirs: Vec<String> = entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    dirs.sort();
    dirs
}

/// A level folder's name without its number, such as `EXT_PARK` of
/// `0002_EXT_PARK`.
fn dir_name_part(dir: &str) -> &str {
    let dir = dir.strip_suffix(disk::MOVING_SUFFIX).unwrap_or(dir);
    dir.split_once('_').map_or(dir, |(_, name)| name)
}

/// Which of `dirs` has the name `dir` had, preferring the one still at its
/// number.
fn by_dir(dirs: &[&str], dir: &str) -> Option<usize> {
    let name = dir_name_part(dir);
    let matching: Vec<usize> = (0..dirs.len())
        .filter(|&i| dir_name_part(dirs[i]) == name)
        .collect();
    let number = disk::dir_number(dir);
    matching
        .iter()
        .copied()
        .find(|&i| disk::dir_number(dirs[i]) == number)
        .or_else(|| matching.first().copied())
}

/// Where a level numbered as `dir` goes back among `len` others: at its old
/// number, or last if there are fewer now.
fn position(dir: &str, len: usize) -> usize {
    disk::dir_number(dir)
        .map_or(len, |n| (n as usize).saturating_sub(1))
        .min(len)
}

/// A folder name shown when what it belonged to is gone: its name part with
/// spaces, such as `EXT PARK`.
pub(super) fn dir_title(dir: &str) -> String {
    dir_name_part(dir).replace('_', " ")
}
