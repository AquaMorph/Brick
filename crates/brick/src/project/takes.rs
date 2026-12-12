//! A shot's takes and test shots, and the frames of a take: capturing them,
//! saving their images in the background, and editing their order (AT10,
//! AT12, P5, P7, P15).

use super::*;

impl Project {
    /// Where a test shot's high resolution preview is stored (P15).
    pub fn test_shot_path(&self, id: ShotId, number: u32) -> PathBuf {
        self.root
            .join(self.shot_relative(id))
            .join(TESTS_DIR)
            .join(image_name(number, "jpg"))
    }

    /// Writes a captured test shot and the camera settings it was taken with
    /// to the shot's `tests/` folder and returns its number (CT5, P15). The
    /// files are flushed to disk before the test shot is listed (P7).
    pub fn add_test_shot(
        &mut self,
        id: ShotId,
        capture: Capture,
        camera: CameraSettings,
    ) -> Result<()> {
        let shot = self
            .shot(id)
            .ok_or_else(|| Error::Invalid(t!("project-no-shot")))?;
        let key = shot.key;
        let number = shot.next_test;
        let conf = toml::to_string(&TestConf {
            camera: camera.clone(),
        })
        .map_err(|e| Error::Config {
            path: PathBuf::from(image_name(number, TEST_CONF_EXTENSION)),
            message: e.to_string(),
        })?;
        // The number is reserved in memory, and on disk by the files written
        // with it, so it is never handed out twice (P5).
        self.scenes[id.scene].shots[id.shot].next_test = number + 1;
        let dir = self.root.join(self.shot_relative(id)).join(TESTS_DIR);
        let full = dir.join(TEST_FULL_RES_DIR);
        let steps = vec![
            Step::Dir(full.clone()),
            Step::Image(
                full.join(image_name(number, &capture.full.extension)),
                capture.full.data,
            ),
            Step::File(
                dir.join(image_name(number, TEST_CONF_EXTENSION)),
                conf.into_bytes(),
            ),
            // The JPEG goes last: a test shot is listed once its JPEG exists.
            Step::Image(dir.join(image_name(number, "jpg")), capture.high_res),
        ];
        self.writer.send(steps, self.wake.clone());
        self.pending.push_back(Pending::Test {
            shot: key,
            number,
            camera,
        });
        Ok(())
    }

    /// Makes the camera settings a test shot was taken with the shot's
    /// settings (CT11). Settings the test shot did not record are kept.
    pub fn use_test_settings(&mut self, id: ShotId, number: u32) -> Result<()> {
        let shot = self
            .shot(id)
            .ok_or_else(|| Error::Invalid(t!("project-no-shot")))?;
        let test = shot
            .test(number)
            .ok_or_else(|| Error::Invalid(t!("project-no-test-shot")))?;
        let mut camera = shot.camera.clone();
        for setting in Setting::ALL {
            if let Some(value) = test.camera.get(setting) {
                camera.set(setting, Some(value.to_owned()));
            }
        }
        self.set_shot_camera(id, &camera)
    }

    /// Starts a new take in a shot, numbered after the last take ever made in
    /// that shot (DT2).
    pub fn add_take(&mut self, id: ShotId) -> Result<TakeId> {
        let shot = self
            .shot(id)
            .ok_or_else(|| Error::Invalid(t!("project-no-shot")))?;
        let number = shot.next_take;
        // Reserve the number before the directory exists so a crash can never
        // hand it out twice.
        self.update_shot(id, |shot| shot.next_take = number + 1)?;
        let take = Take {
            order_version: next_sequence_version(),
            number,
            notes: String::new(),
            frames: Vec::new(),
            next_frame: 1,
            images: BTreeMap::new(),
        };
        let take_id = id.take(number);
        let path = self.take_path(take_id);
        disk::create_dir(&path)?;
        disk::write_config(&path.join(TAKE_CONF), &take.conf())?;
        self.scenes[id.scene].shots[id.shot].takes.push(take);
        self.sequence_version = next_sequence_version();
        Ok(take_id)
    }

    pub fn set_take_notes(&mut self, id: TakeId, notes: &str) -> Result<()> {
        self.update_take(id, |take| take.notes = notes.to_owned())
    }

    /// Writes a captured frame into a take and inserts it at position `at`
    /// of the frame order, or at the end if `at` is past it (AT13). `preview`
    /// is the live view frame grabbed at the moment of capture as a JPEG
    /// (P14). Every file is flushed to disk before the frame is added to
    /// `take.conf` (P7). Returns the frame's image number.
    pub fn add_frame(
        &mut self,
        id: TakeId,
        at: usize,
        capture: Capture,
        preview: Option<Vec<u8>>,
    ) -> Result<()> {
        let key = self
            .shot(id.shot_id())
            .ok_or_else(|| Error::Invalid(t!("project-no-shot")))?
            .key;
        let take = self
            .take_mut(id)
            .ok_or_else(|| Error::Invalid(t!("project-no-take")))?;
        let number = take.next_frame;
        // The number is reserved in memory, and on disk by the files written
        // with it, so it is never handed out twice (P5).
        take.next_frame = number + 1;
        let path = self.take_path(id);
        let stored = StoredImage {
            low_res: preview.is_some(),
            full: Some(capture.full.extension.clone()),
        };
        let full = path.join(FULL_RES_DIR);
        let mut steps = vec![
            Step::Dir(full.clone()),
            Step::Image(
                full.join(image_name(number, &capture.full.extension)),
                capture.full.data,
            ),
        ];
        if let Some(preview) = preview {
            let dir = path.join(LOW_RES_DIR);
            steps.push(Step::Dir(dir.clone()));
            steps.push(Step::Image(dir.join(image_name(number, "jpg")), preview));
        }
        // The high resolution preview goes last: an image counts as captured
        // once it exists.
        let dir = path.join(HIGH_RES_DIR);
        steps.push(Step::Dir(dir.clone()));
        steps.push(Step::Image(
            dir.join(image_name(number, "jpg")),
            capture.high_res,
        ));
        self.writer.send(steps, self.wake.clone());
        self.pending.push_back(Pending::Frame {
            shot: key,
            take: id.take,
            number,
            at,
            stored,
        });
        Ok(())
    }

    /// Calls `wake` each time a capture is written, so the UI can report it
    /// without waiting for its next frame.
    pub fn set_waker(&mut self, wake: Waker) {
        self.wake = Some(wake);
    }

    pub fn is_saving(&self) -> bool {
        !self.pending.is_empty() || !self.saved.is_empty()
    }

    /// Adds the captures that are written to the project, without waiting,
    /// and reports them with any that [`Project::finish_saving`] added.
    pub fn poll_saved(&mut self) -> Vec<Saved> {
        while !self.pending.is_empty() {
            let Some(result) = self.writer.try_result() else {
                break;
            };
            self.saved(result);
        }
        std::mem::take(&mut self.saved)
    }

    /// Waits for every capture being written and adds it to the project.
    /// [`Project::poll_saved`] reports them.
    pub fn finish_saving(&mut self) {
        while !self.pending.is_empty() {
            let Some(result) = self.writer.result() else {
                // The writer is gone, so none of the captures can finish.
                for pending in std::mem::take(&mut self.pending) {
                    let e = Error::Invalid(t!("project-writer-stopped"));
                    self.saved.push(match pending {
                        Pending::Frame { .. } => Saved::FrameFailed(e),
                        Pending::Test { .. } => Saved::TestFailed(e),
                    });
                }
                return;
            };
            self.saved(result);
        }
    }

    /// Adds the oldest pending capture to the project now that the writer
    /// has `result` for it.
    pub(super) fn saved(&mut self, result: Result<()>) {
        let Some(pending) = self.pending.pop_front() else {
            return;
        };
        let saved = match pending {
            Pending::Frame {
                shot,
                take,
                number,
                at,
                stored,
            } => match result.and_then(|()| self.insert_frame(shot, take, number, at, stored)) {
                Ok((at, previous, version)) => {
                    // Captures after this one in the same take were placed
                    // where the capture point was then, which has moved on
                    // past this frame (AT13).
                    for later in &mut self.pending {
                        if let Pending::Frame {
                            shot: s,
                            take: t,
                            at: a,
                            ..
                        } = later
                            && *s == shot
                            && *t == take
                            && *a >= at
                        {
                            *a += 1;
                        }
                    }
                    Saved::Frame {
                        shot,
                        take,
                        at,
                        number,
                        previous,
                        version,
                    }
                }
                Err(e) => Saved::FrameFailed(e),
            },
            Pending::Test {
                shot,
                number,
                camera,
            } => match result.and_then(|()| self.insert_test(shot, number, camera)) {
                Ok(()) => Saved::Test { shot, number },
                Err(e) => Saved::TestFailed(e),
            },
        };
        self.saved.push(saved);
    }

    /// Adds a written frame to its take at `at`, returning where it went and
    /// the order versions on either side of the insertion.
    pub(super) fn insert_frame(
        &mut self,
        shot: ShotKey,
        take: u32,
        number: u32,
        at: usize,
        stored: StoredImage,
    ) -> Result<(usize, u64, u64)> {
        let id = self
            .find_shot(shot)
            .map(|s| s.take(take))
            .filter(|id| self.take(*id).is_some())
            .ok_or_else(|| Error::Invalid(t!("project-no-take")))?;
        let current = self.take(id).unwrap();
        let previous = current.order_version;
        let at = at.min(current.frames.len());
        self.update_take(id, |take| {
            take.images.insert(number, stored);
            take.frames.insert(at, number);
        })?;
        Ok((at, previous, self.take(id).unwrap().order_version))
    }

    /// Adds a written test shot to its shot. Its number needs no saving:
    /// its files hold it (P5).
    pub(super) fn insert_test(
        &mut self,
        shot: ShotKey,
        number: u32,
        camera: CameraSettings,
    ) -> Result<()> {
        let id = self
            .find_shot(shot)
            .ok_or_else(|| Error::Invalid(t!("project-no-shot")))?;
        self.scenes[id.scene].shots[id.shot]
            .tests
            .push(TestShot { number, camera });
        Ok(())
    }

    /// Replaces a take's frame order, for removing, reordering, and holding
    /// frames (AT10). A number repeated in `frames` is a held frame and does
    /// not copy the image. Images no longer in the order are moved to the
    /// trash (P8) and returned, so the edit can be undone with
    /// [`Project::restore_images`] (AT11).
    pub fn set_frames(&mut self, id: TakeId, frames: Vec<u32>) -> Result<Vec<TrashedImage>> {
        let take = self
            .take(id)
            .ok_or_else(|| Error::Invalid(t!("project-no-take")))?;
        if take.frames == frames {
            return Ok(Vec::new());
        }
        // Frames whose image went missing outside Brick may stay, but no
        // other image can be added this way.
        if let Some(n) = frames
            .iter()
            .find(|n| !take.images.contains_key(n) && !take.frames.contains(n))
        {
            return Err(Error::Invalid(t!(
                "project-image-not-in-take",
                image = image_name(*n, "jpg")
            )));
        }
        let kept: BTreeSet<u32> = frames.iter().copied().collect();
        let shown: BTreeSet<u32> = take.frames.iter().copied().collect();
        let removed: Vec<(u32, StoredImage)> = take
            .images
            .iter()
            .filter(|(n, _)| shown.contains(n) && !kept.contains(n))
            .map(|(n, stored)| (*n, stored.clone()))
            .collect();

        // The images go to the trash first, so a crash before the new order
        // is written leaves frames that show as missing, never images that
        // are lost (R3, R13).
        let take_relative = self
            .shot_relative(id.shot_id())
            .join(disk::take_dir_name(id.take));
        let relative: Vec<PathBuf> = removed
            .iter()
            .flat_map(|(n, stored)| stored.files(*n))
            .map(|file| take_relative.join(file))
            .collect();
        let mut moved = disk::move_all_to_trash(&self.root, &relative)?.into_iter();
        let trashed: Vec<TrashedImage> = removed
            .into_iter()
            .map(|(number, stored)| {
                let files = stored
                    .files(number)
                    .into_iter()
                    .zip(moved.by_ref())
                    .collect();
                TrashedImage {
                    number,
                    stored,
                    files,
                }
            })
            .collect();
        let gone: Vec<u32> = trashed.iter().map(|t| t.number).collect();
        let result = self.update_take(id, |take| {
            take.frames = frames;
            take.images.retain(|n, _| !gone.contains(n));
        });
        if let Err(e) = result {
            let mut trashed = trashed;
            let _ = self.restore_images(id, &mut trashed);
            return Err(e);
        }
        Ok(trashed)
    }

    /// Moves images a frame edit put in the trash back into their take
    /// (AT11). Restored images are taken out of `trashed`; on failure the
    /// rest stay in it. The frames are added back with
    /// [`Project::set_frames`].
    pub fn restore_images(&mut self, id: TakeId, trashed: &mut Vec<TrashedImage>) -> Result<()> {
        if self.take(id).is_none() {
            return Err(Error::Invalid(t!("project-no-take")));
        }
        let path = self.take_path(id);
        if !trashed.is_empty() {
            self.sequence_version = next_sequence_version();
        }
        while let Some(image) = trashed.last_mut() {
            while let Some((relative, from)) = image.files.last() {
                disk::restore_from_trash(from, &path.join(relative))?;
                image.files.pop();
            }
            let number = image.number;
            let stored = image.stored.clone();
            trashed.pop();
            if let Some(take) = self.take_mut(id) {
                take.images.insert(number, stored);
            }
        }
        Ok(())
    }

    /// Makes a take the one capture and playback work on (W7, DT4).
    pub fn set_active(&mut self, id: Option<TakeId>) -> Result<()> {
        if let Some(id) = id
            && self.take(id).is_none()
        {
            return Err(Error::Invalid(t!("project-no-take")));
        }
        let previous = self.active;
        self.active = id;
        if let Err(e) = self.save_project_conf() {
            self.active = previous;
            return Err(e);
        }
        Ok(())
    }

    /// Moves a take and its frames to the trash (P8).
    pub fn remove_take(&mut self, id: TakeId) -> Result<()> {
        // Captures are written to the directories as they are now.
        self.finish_saving();
        self.take(id)
            .ok_or_else(|| Error::Invalid(t!("project-no-take")))?;
        if self.shot(id.shot_id()).and_then(Shot::chosen_take) == Some(id.take) {
            self.update_shot(id.shot_id(), |shot| shot.chosen_take = None)?;
        }
        let relative = self
            .shot_relative(id.shot_id())
            .join(disk::take_dir_name(id.take));
        disk::move_to_trash(&self.root, &relative)?;
        self.scenes[id.scene].shots[id.shot]
            .takes
            .retain(|t| t.number != id.take);
        self.sequence_version = next_sequence_version();
        if self.active == Some(id) {
            self.active = None;
            self.save_project_conf()?;
        }
        self.undo_incomplete(id.scene)
    }
}
