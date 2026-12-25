//! Adding, changing, ordering, moving, and removing a project's scenes and
//! shots (DT1-DT14, P4, P8).

use super::*;

impl Project {
    /// Appends a scene and returns its position.
    pub fn add_scene(&mut self, name: &str) -> Result<usize> {
        self.add_scene_with(name, "", None)
    }

    /// Appends a scene imported from a film script, with its notes and the
    /// script scene it came from, and returns its position (DT10).
    pub fn add_script_scene(
        &mut self,
        name: &str,
        notes: &str,
        script: ScriptLink,
    ) -> Result<usize> {
        self.add_scene_with(name, notes, Some(script))
    }

    pub(super) fn add_scene_with(
        &mut self,
        name: &str,
        notes: &str,
        script: Option<ScriptLink>,
    ) -> Result<usize> {
        let name = clean_name(name)?;
        let index = self.scenes.len();
        let scene = Scene {
            dir: disk::level_dir_name(index + 1, &name),
            name,
            notes: notes.to_owned(),
            done: false,
            script,
            shots: Vec::new(),
        };
        let path = self.root.join(&scene.dir);
        disk::create_dir(&path)?;
        disk::save_config(&path.join(SCENE_CONF), &scene.conf())?;
        self.scenes.push(scene);
        self.sequence_version = next_sequence_version();
        Ok(index)
    }

    pub fn rename_scene(&mut self, scene: usize, name: &str) -> Result<()> {
        let name = clean_name(name)?;
        self.finish_saving();
        self.sequence_version = next_sequence_version();
        let root = self.root.clone();
        let entry = self.scene_mut(scene)?;
        let mut conf = entry.conf();
        conf.name = name.clone();
        disk::rename_level(
            &root,
            &mut entry.dir,
            disk::level_dir_name(scene + 1, &name),
            SCENE_CONF,
            &conf,
        )?;
        entry.name = name;
        Ok(())
    }

    pub fn set_scene_notes(&mut self, scene: usize, notes: &str) -> Result<()> {
        let path = self.scene_path(scene);
        let entry = self.scene_mut(scene)?;
        let mut conf = entry.conf();
        notes.clone_into(&mut conf.notes);
        disk::save_config(&path.join(SCENE_CONF), &conf)?;
        entry.notes = conf.notes;
        Ok(())
    }

    /// Records the script scene a scene was imported from (DT10).
    pub fn set_scene_script(&mut self, scene: usize, script: Option<ScriptLink>) -> Result<()> {
        let path = self.scene_path(scene);
        let entry = self.scene_mut(scene)?;
        if entry.script == script {
            return Ok(());
        }
        let mut conf = entry.conf();
        conf.script = script;
        disk::save_config(&path.join(SCENE_CONF), &conf)?;
        entry.script = conf.script;
        Ok(())
    }

    /// Marks a scene as done or not done (DT14). Only a scene whose shots
    /// all have a chosen take can be done.
    pub fn set_scene_done(&mut self, scene: usize, done: bool) -> Result<()> {
        let path = self.scene_path(scene);
        let entry = self.scene_mut(scene)?;
        if entry.done == done {
            return Ok(());
        }
        if done && !entry.complete() {
            return Err(Error::Invalid(t!("project-scene-not-complete")));
        }
        let mut conf = entry.conf();
        conf.done = done;
        disk::save_config(&path.join(SCENE_CONF), &conf)?;
        entry.done = done;
        Ok(())
    }

    /// Marks a done scene as not done once a shot of it has no chosen take
    /// (DT14).
    pub(super) fn undo_incomplete(&mut self, scene: usize) -> Result<()> {
        match self.scenes.get(scene) {
            Some(s) if s.done && !s.complete() => self.set_scene_done(scene, false),
            _ => Ok(()),
        }
    }

    /// Puts the scenes in a new order: `order[i]` is the current position of
    /// the scene that ends up at position `i`.
    pub fn reorder_scenes(&mut self, order: &[usize]) -> Result<()> {
        let mut seen = vec![false; self.scenes.len()];
        let valid = order.len() == self.scenes.len()
            && order
                .iter()
                .all(|&i| i < seen.len() && !std::mem::replace(&mut seen[i], true));
        if !valid {
            return Err(Error::Invalid(t!("project-no-scene")));
        }
        if order.iter().enumerate().all(|(to, &from)| to == from) {
            return Ok(());
        }
        let previous = self.active;
        let mut old: Vec<Option<Scene>> = self.scenes.drain(..).map(Some).collect();
        self.scenes = order.iter().filter_map(|&i| old[i].take()).collect();
        if let Some(active) = &mut self.active {
            active.scene = order
                .iter()
                .position(|&i| i == active.scene)
                .unwrap_or(active.scene);
        }
        if let Err(error) = self
            .sync_scene_dirs()
            .and_then(|()| self.save_project_conf())
        {
            // Keep each scene's actual path, even if a rename failed
            // halfway through staging. Reverse the permutation in memory
            // before restoring its numbered directories.
            for (&from, scene) in order.iter().zip(self.scenes.drain(..)) {
                old[from] = Some(scene);
            }
            self.scenes = old.into_iter().flatten().collect();
            self.active = previous;
            let restored = self.sync_scene_dirs();
            return Err(rolled_back(error, restored));
        }
        Ok(())
    }

    /// Moves the scene at `from` so it ends up at position `to`.
    pub fn move_scene(&mut self, from: usize, to: usize) -> Result<()> {
        if from >= self.scenes.len() || to >= self.scenes.len() {
            return Err(Error::Invalid(t!("project-no-scene")));
        }
        let mut order: Vec<_> = (0..self.scenes.len()).collect();
        order.remove(from);
        order.insert(to, from);
        self.reorder_scenes(&order)
    }

    /// Moves a scene with all its shots and takes to the trash (P8).
    pub fn remove_scene(&mut self, scene: usize) -> Result<()> {
        // Captures are written to the directories as they are now.
        self.finish_saving();
        let dir = PathBuf::from(&self.scene_mut(scene)?.dir);
        disk::move_to_trash(&self.root, &dir)?;
        self.scenes.remove(scene);
        self.active = self.active.and_then(|mut active| {
            active.scene = removed_index(active.scene, scene)?;
            Some(active)
        });
        // The scene is gone even if the others cannot be renumbered.
        let renumbered = self.sync_scene_dirs();
        self.save_project_conf()?;
        renumbered
    }

    /// Appends a shot to a scene and returns its id.
    pub fn add_shot(&mut self, scene: usize, name: &str) -> Result<ShotId> {
        let name = clean_name(name)?;
        let scene_path = self.scene_path(scene);
        let entry = self.scene_mut(scene)?;
        let index = entry.shots.len();
        let shot = Shot {
            media_versions: Default::default(),
            key: ShotKey::new(),
            dir: disk::level_dir_name(index + 1, &name),
            name,
            notes: String::new(),
            chosen_take: None,
            next_take: 1,
            next_test: 1,
            camera: CameraSettings::default(),
            orientation: None,
            xsheet: XSheet::default(),
            audio: ShotAudio::default(),
            drawings: Drawings::default(),
            lighting: ShotLighting::default(),
            moco: ShotMoco::default(),
            tests: Vec::new(),
            takes: Vec::new(),
        };
        let path = scene_path.join(&shot.dir);
        disk::create_dir(&path)?;
        disk::save_config(&path.join(SHOT_CONF), &shot.conf())?;
        entry.shots.push(shot);
        self.sequence_version = next_sequence_version();
        self.undo_incomplete(scene)?;
        Ok(ShotId { scene, shot: index })
    }

    pub fn rename_shot(&mut self, id: ShotId, name: &str) -> Result<()> {
        let name = clean_name(name)?;
        self.finish_saving();
        self.sequence_version = next_sequence_version();
        let parent = self.scene_path(id.scene);
        let entry = self
            .scene_mut(id.scene)?
            .shots
            .get_mut(id.shot)
            .ok_or_else(|| Error::Invalid(t!("project-no-shot")))?;
        let mut conf = entry.conf();
        conf.name = name.clone();
        disk::rename_level(
            &parent,
            &mut entry.dir,
            disk::level_dir_name(id.shot + 1, &name),
            SHOT_CONF,
            &conf,
        )?;
        entry.name = name;
        Ok(())
    }

    pub fn set_shot_notes(&mut self, id: ShotId, notes: &str) -> Result<()> {
        self.update_shot(id, |shot| notes.clone_into(&mut shot.notes))
    }

    /// Marks a take as the shot's chosen take, or clears it with `None` (DT6).
    pub fn set_chosen_take(&mut self, id: ShotId, take: Option<u32>) -> Result<()> {
        if let Some(number) = take
            && self.take(id.take(number)).is_none()
        {
            return Err(Error::Invalid(t!("project-no-take")));
        }
        self.update_shot(id, |shot| shot.chosen_take = take)?;
        self.undo_incomplete(id.scene)
    }

    /// Finds the shot with `key`, wherever it has moved to.
    pub fn find_shot(&self, key: ShotKey) -> Option<ShotId> {
        self.scenes.iter().enumerate().find_map(|(scene, s)| {
            let shot = s.shots.iter().position(|shot| shot.key == key)?;
            Some(ShotId { scene, shot })
        })
    }

    /// Saves the camera settings for a shot (CT7).
    pub fn set_shot_camera(&mut self, id: ShotId, settings: &CameraSettings) -> Result<()> {
        if self.shot(id).is_some_and(|shot| shot.camera == *settings) {
            return Ok(());
        }
        self.update_shot(id, |shot| shot.camera = settings.clone())
    }

    /// Saves how the camera is mounted for a shot (C19).
    pub fn set_shot_orientation(&mut self, id: ShotId, orientation: Orientation) -> Result<()> {
        if self
            .shot(id)
            .is_some_and(|shot| shot.orientation == Some(orientation))
        {
            return Ok(());
        }
        self.update_shot(id, |shot| shot.orientation = Some(orientation))
    }

    /// Moves a shot within its scene so it ends up at position `to`.
    pub fn move_shot(&mut self, id: ShotId, to: usize) -> Result<()> {
        let previous = self.active;
        let scene = self.scene_mut(id.scene)?;
        if id.shot >= scene.shots.len() || to >= scene.shots.len() {
            return Err(Error::Invalid(t!("project-no-shot")));
        }
        let shot = scene.shots.remove(id.shot);
        scene.shots.insert(to, shot);
        if let Some(active) = &mut self.active
            && active.scene == id.scene
        {
            active.shot = moved_index(active.shot, id.shot, to);
        }
        if let Err(error) = self
            .sync_shot_dirs(id.scene)
            .and_then(|()| self.save_project_conf())
        {
            let shots = &mut self.scenes[id.scene].shots;
            let shot = shots.remove(to);
            shots.insert(id.shot, shot);
            self.active = previous;
            let restored = self.sync_shot_dirs(id.scene);
            return Err(rolled_back(error, restored));
        }
        Ok(())
    }

    /// Moves a shot with its takes and test shots into another scene, where
    /// it ends up at `position`, or at the end if `position` is past it
    /// (DT9). Within its own scene it moves like [`Project::move_shot`].
    /// Returns where the shot ends up.
    pub fn move_shot_to(&mut self, id: ShotId, scene: usize, position: usize) -> Result<ShotId> {
        // Captures are written to the directories as they are now.
        self.finish_saving();
        let name = self
            .shot(id)
            .ok_or_else(|| Error::Invalid(t!("project-no-shot")))?
            .name
            .clone();
        let target_len = self
            .scene(scene)
            .ok_or_else(|| Error::Invalid(t!("project-no-scene")))?
            .shots
            .len();
        if scene == id.scene {
            let to = position.min(target_len - 1);
            self.move_shot(id, to)?;
            return Ok(ShotId { scene, shot: to });
        }
        let position = position.min(target_len);
        let previous = self.active;

        // The directory lands at the end of the target scene under the name
        // that position gives it, so after a crash at any point the shot is
        // in one scene with a numbered directory and the project opens (R13).
        let from = self.root.join(self.shot_relative(id));
        let dir = disk::level_dir_name(target_len + 1, &name);
        disk::rename(&from, &self.scene_path(scene).join(&dir))?;
        let mut shot = self.scenes[id.scene].shots.remove(id.shot);
        shot.dir = dir;
        self.scenes[scene].shots.insert(position, shot);
        self.active = self.active.map(|mut active| {
            if active.shot_id() == id {
                active.scene = scene;
                active.shot = position;
            } else if active.scene == id.scene && active.shot > id.shot {
                active.shot -= 1;
            } else if active.scene == scene && active.shot >= position {
                active.shot += 1;
            }
            active
        });
        if let Err(error) = self
            .sync_shot_dirs(scene)
            .and_then(|()| self.sync_shot_dirs(id.scene))
            .and_then(|()| self.save_project_conf())
        {
            let restored = self.return_shot(id, scene, position, previous);
            return Err(rolled_back(error, restored));
        }
        self.undo_incomplete(scene)?;
        self.undo_incomplete(id.scene)?;
        Ok(ShotId {
            scene,
            shot: position,
        })
    }

    /// Undoes the cross-scene part of [`Project::move_shot_to`]. Until the
    /// directory is back, the model keeps the shot where it is on disk.
    fn return_shot(
        &mut self,
        id: ShotId,
        scene: usize,
        position: usize,
        previous: Option<TakeId>,
    ) -> Result<()> {
        // A same-named neighbor may have taken the old slot. Return
        // through a recoverable staging name before renumbering.
        let source = self.scene_path(id.scene);
        let dir = disk::staging_name(&source, id.shot + 1);
        let current = self
            .scene_path(scene)
            .join(&self.scenes[scene].shots[position].dir);
        disk::rename(&current, &source.join(&dir))?;
        let mut shot = self.scenes[scene].shots.remove(position);
        shot.dir = dir;
        self.scenes[id.scene].shots.insert(id.shot, shot);
        self.active = previous;
        let source = self.sync_shot_dirs(id.scene);
        let target = self.sync_shot_dirs(scene);
        source.and(target)
    }

    /// Moves a shot with all its takes to the trash (P8).
    pub fn remove_shot(&mut self, id: ShotId) -> Result<()> {
        // Captures are written to the directories as they are now.
        self.finish_saving();
        self.shot(id)
            .ok_or_else(|| Error::Invalid(t!("project-no-shot")))?;
        disk::move_to_trash(&self.root, &self.shot_relative(id))?;
        self.scenes[id.scene].shots.remove(id.shot);
        self.active = self.active.and_then(|mut active| {
            if active.scene == id.scene {
                active.shot = removed_index(active.shot, id.shot)?;
            }
            Some(active)
        });
        // The shot is gone even if the others cannot be renumbered.
        let renumbered = self.sync_shot_dirs(id.scene);
        self.save_project_conf()?;
        renumbered?;
        self.undo_incomplete(id.scene)
    }
}

/// The error that stopped a change, naming any failure to undo it as well.
/// The first error explains why the change failed and must not be lost.
fn rolled_back(error: Error, restored: Result<()>) -> Error {
    match restored {
        Ok(()) => error,
        Err(cleanup) => Error::Invalid(t!(
            "project-rollback-failed",
            error = error.to_string(),
            cleanup = cleanup.to_string()
        )),
    }
}

#[cfg(test)]
#[test]
fn a_failed_rollback_keeps_the_original_error() {
    let original = || Error::Invalid("first".into());
    assert_eq!(rolled_back(original(), Ok(())).to_string(), "first");
    let both = rolled_back(original(), Err(Error::Invalid("second".into()))).to_string();
    assert!(both.contains("first") && both.contains("second"), "{both}");
}
