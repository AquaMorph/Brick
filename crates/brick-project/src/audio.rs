//! A shot's audio: the audio files placed on its timeline and its reference
//! video, saved in `shot.conf` (AU1-AU6, P12). The files are kept in the
//! shot's `audio/` and `reference/` folders (P16).

use serde::{Deserialize, Serialize};

use super::*;

/// The loudest a sound can be set to play, in percent of how it was
/// recorded (AU6).
pub const MAX_VOLUME: u16 = 200;

/// How loud a sound plays until the user changes it, in percent.
pub const DEFAULT_VOLUME: u16 = 100;

/// An audio file placed on a shot's timeline (AU3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Clip {
    /// Its file name in the shot's `audio/` folder.
    pub file: String,
    /// The frame it starts on, one based like the X-sheet's rows (AT23). A
    /// frame before 1 starts it before the shot, so only its later part is
    /// heard.
    pub frame: i32,
    /// How loud it plays, in percent of how it was recorded (AU6).
    #[serde(default = "default_volume")]
    pub volume: u16,
    /// Whether it is part of the shot's audio, or muted (AU5). Written only
    /// when muted.
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub heard: bool,
}

/// The video a shot is animated to (AU4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reference {
    /// Its file name in the shot's `reference/` folder.
    pub file: String,
    /// The frame it starts on, one based, as a clip's (AU3).
    pub frame: i32,
    /// Whether its audio is part of the shot's audio (AU5).
    #[serde(default = "default_true")]
    pub audio: bool,
    /// How loud its audio plays, in percent of how it was recorded (AU6).
    #[serde(default = "default_volume")]
    pub volume: u16,
    /// How many of the audio files have their lanes above its (AU3).
    /// Written only when some do.
    #[serde(default, skip_serializing_if = "is_first")]
    pub lane: usize,
}

fn is_first(lane: &usize) -> bool {
    *lane == 0
}

fn default_volume() -> u16 {
    DEFAULT_VOLUME
}

fn default_true() -> bool {
    true
}

fn is_true(value: &bool) -> bool {
    *value
}

/// What a shot has to hear and to watch (AU1).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShotAudio {
    /// The reference video. A TOML table.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<Reference>,
    /// The audio files, in the order of their lanes. A TOML array of
    /// tables.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clips: Vec<Clip>,
    /// The characters who speak in the shot and their mouths, in the order
    /// of their bands (AU18). A TOML array of tables.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub characters: Vec<Character>,
}

impl ShotAudio {
    /// Whether the shot has none of it, so `shot.conf` leaves it out.
    pub fn is_empty(&self) -> bool {
        self.reference.is_none() && self.clips.is_empty() && self.characters.is_empty()
    }

    pub fn clip(&self, file: &str) -> Option<&Clip> {
        self.clips.iter().find(|c| c.file == file)
    }

    /// The files of the sounds in the order of their lanes, with none for
    /// the reference video (AU3).
    pub fn lanes(&self) -> Vec<Option<&str>> {
        let mut lanes: Vec<_> = self.clips.iter().map(|c| Some(c.file.as_str())).collect();
        if let Some(reference) = &self.reference {
            lanes.insert(reference.lane.min(lanes.len()), None);
        }
        lanes
    }

    /// Moves the lane of the audio file `file`, or of the reference video
    /// with none, to be the one at `to`, or the last (AU3). A sound the shot
    /// lacks moves nothing.
    fn move_lane(&mut self, file: Option<&str>, to: usize) {
        let Some(from) = self.lanes().iter().position(|lane| *lane == file) else {
            return;
        };
        let above = self
            .reference
            .as_ref()
            .map(|r| r.lane.min(self.clips.len()));
        let mut lanes: Vec<Option<Clip>> = self.clips.drain(..).map(Some).collect();
        if let Some(above) = above {
            lanes.insert(above, None);
        }
        move_to(&mut lanes, from, to);
        if let Some(reference) = &mut self.reference {
            reference.lane = lanes.iter().take_while(|lane| lane.is_some()).count();
        }
        self.clips = lanes.into_iter().flatten().collect();
    }

    /// Volumes within those offered, and mouths in order, as a file edited
    /// by hand may not keep them.
    pub fn tidy(&mut self) {
        mouths::tidy(&mut self.characters);
        for clip in &mut self.clips {
            clip.volume = clip.volume.min(MAX_VOLUME);
        }
        if let Some(reference) = &mut self.reference {
            reference.volume = reference.volume.min(MAX_VOLUME);
            reference.lane = reference.lane.min(self.clips.len());
        }
    }
}

/// Moves what is at `from` to be at `to`, or the last.
pub fn move_to<T>(all: &mut Vec<T>, from: usize, to: usize) {
    if from < all.len() {
        let moved = all.remove(from);
        all.insert(to.min(all.len()), moved);
    }
}

/// A file name for `name` in a folder that already holds `taken`: `name`
/// itself, or with a number before its extension, as `line (2).wav`.
pub fn unique_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(name) {
        return name.to_owned();
    }
    let (stem, extension) = match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => (stem, format!(".{extension}")),
        _ => (name, String::new()),
    };
    (2..)
        .map(|n| format!("{stem} ({n}){extension}"))
        .find(|candidate| !taken(candidate))
        .unwrap_or_else(|| name.to_owned())
}

impl Project {
    /// Where an audio file or video is copied while it is imported, before
    /// it joins a shot (AU2, AU4). It is generated data (P9).
    pub fn import_dir(&self) -> PathBuf {
        self.root.join(CACHE_DIR).join(IMPORT_DIR)
    }

    /// Where reference videos are kept as read, so they are not read again
    /// each time they are shown (AU4). It is generated data (P9).
    pub fn reference_cache_dir(&self) -> PathBuf {
        self.root.join(CACHE_DIR).join(REFERENCE_CACHE_DIR)
    }

    /// Where a shot keeps its audio file `file` (P16).
    pub fn audio_path(&self, id: ShotId, file: &str) -> PathBuf {
        self.root
            .join(self.shot_relative(id))
            .join(AUDIO_DIR)
            .join(file)
    }

    /// Where a shot keeps its reference video `file` (P16).
    pub fn reference_path(&self, id: ShotId, file: &str) -> PathBuf {
        self.root
            .join(self.shot_relative(id))
            .join(REFERENCE_DIR)
            .join(file)
    }

    /// Places the audio file `staged`, copied into the import folder, on a
    /// shot's timeline starting on `frame` (AU2, AU3). It is kept in the
    /// shot's `audio/` folder as `name`, numbered when a file there has the
    /// name. Returns its file name.
    pub fn add_audio_clip(
        &mut self,
        id: ShotId,
        staged: &Path,
        name: &str,
        frame: i32,
    ) -> Result<String> {
        let shot = self
            .shot(id)
            .ok_or_else(|| Error::Invalid(t!("project-no-shot")))?;
        let dir = self.root.join(self.shot_relative(id)).join(AUDIO_DIR);
        let file = audio::unique_name(&kept_name(name)?, |n| {
            dir.join(n).exists() || shot.conf.audio.clip(n).is_some()
        });
        let mut audio = shot.conf.audio.clone();
        audio.clips.push(Clip {
            file: file.clone(),
            frame,
            volume: DEFAULT_VOLUME,
            heard: true,
        });
        disk::create_dir(&dir)?;
        let path = dir.join(&file);
        disk::rename(staged, &path)?;
        if let Err(e) = self.set_audio(id, audio) {
            // The copy was never part of the project.
            let _ = std::fs::remove_file(&path);
            return Err(e);
        }
        self.mark_media(id, &file);
        Ok(file)
    }

    fn mark_media(&mut self, id: ShotId, file: &str) {
        self.scenes[id.scene].shots[id.shot]
            .media_versions
            .insert(file.to_owned(), next_sequence_version());
    }

    /// Changes where an audio clip of a shot starts and how loud it plays
    /// (AU3, AU6). The clip is found by its file.
    pub fn set_audio_clip(&mut self, id: ShotId, clip: Clip) -> Result<()> {
        let mut audio = self.shot_audio(id)?;
        let slot = audio
            .clips
            .iter_mut()
            .find(|c| c.file == clip.file)
            .ok_or_else(|| Error::Invalid(t!("project-no-audio")))?;
        *slot = Clip {
            volume: clip.volume.min(MAX_VOLUME),
            ..clip
        };
        self.set_audio(id, audio)
    }

    /// Moves the lane of a shot's audio file `file`, or of its reference
    /// video with none, to be the one at `to` (AU3).
    pub fn move_audio_lane(&mut self, id: ShotId, file: Option<&str>, to: usize) -> Result<()> {
        let mut audio = self.shot_audio(id)?;
        audio.move_lane(file, to);
        self.set_audio(id, audio)
    }

    /// Takes an audio clip off a shot's timeline, and its file to the trash
    /// (AU2, P8). Returns the file trashed, so the removal can be undone
    /// with [`Project::restore_audio`] (AU14).
    pub fn remove_audio_clip(&mut self, id: ShotId, file: &str) -> Result<Vec<TrashedAudio>> {
        let mut audio = self.shot_audio(id)?;
        let index = audio
            .clips
            .iter()
            .position(|c| c.file == file)
            .ok_or_else(|| Error::Invalid(t!("project-no-audio")))?;
        audio.clips.remove(index);
        if let Some(reference) = &mut audio.reference
            && index < reference.lane
        {
            reference.lane -= 1;
        }
        let relative = Path::new(AUDIO_DIR).join(file);
        self.set_audio_trashing(id, audio, &relative)
    }

    /// Makes the video `staged`, copied into the import folder, a shot's
    /// reference video, starting on its first frame with its audio heard
    /// (AU4, AU5). It is kept in the shot's `reference/` folder as `name`.
    /// The video it replaces, whose lane it takes, and anything else in the
    /// folder, goes to the trash (P8).
    pub fn set_reference(&mut self, id: ShotId, staged: &Path, name: &str) -> Result<()> {
        let mut audio = self.shot_audio(id)?;
        let name = kept_name(name)?;
        let shot = self.root.join(self.shot_relative(id));
        let dir = shot.join(REFERENCE_DIR);
        let earlier = disk::entries(&shot, Path::new(REFERENCE_DIR))?;
        disk::create_dir(&dir)?;
        let path = dir.join(&name);
        let trashed = self.trash_audio_files(id, earlier)?;
        if let Err(e) = disk::rename(staged, &path) {
            self.untrash_audio_files(id, &trashed);
            return Err(e);
        }
        audio.reference = Some(Reference {
            file: name.clone(),
            frame: 1,
            audio: true,
            volume: DEFAULT_VOLUME,
            lane: audio.reference.map_or(0, |earlier| earlier.lane),
        });
        if let Err(e) = self.set_audio(id, audio) {
            // Return the new copy to the importer first. The previous
            // reference may have exactly the same file name (P16).
            let returned = disk::rename(&path, staged);
            self.untrash_audio_files(id, &trashed);
            returned?;
            return Err(e);
        }
        self.mark_media(id, &name);
        Ok(())
    }

    /// Changes where a shot's reference video starts, whether its audio is
    /// heard, and how loud (AU4-AU6). Its file and its lane stay the same.
    pub fn set_reference_settings(&mut self, id: ShotId, settings: Reference) -> Result<()> {
        let mut audio = self.shot_audio(id)?;
        let reference = audio
            .reference
            .as_mut()
            .ok_or_else(|| Error::Invalid(t!("project-no-audio")))?;
        *reference = Reference {
            file: reference.file.clone(),
            lane: reference.lane,
            volume: settings.volume.min(MAX_VOLUME),
            ..settings
        };
        self.set_audio(id, audio)
    }

    /// Takes a shot's reference video away, its file to the trash (AU4,
    /// P8). Returns the file trashed, so the removal can be undone with
    /// [`Project::restore_audio`] (AU14).
    pub fn remove_reference(&mut self, id: ShotId) -> Result<Vec<TrashedAudio>> {
        let mut audio = self.shot_audio(id)?;
        let reference = audio
            .reference
            .take()
            .ok_or_else(|| Error::Invalid(t!("project-no-audio")))?;
        let relative = Path::new(REFERENCE_DIR).join(&reference.file);
        self.set_audio_trashing(id, audio, &relative)
    }

    pub(super) fn shot_audio(&self, id: ShotId) -> Result<ShotAudio> {
        self.shot(id)
            .map(|shot| shot.conf.audio.clone())
            .ok_or_else(|| Error::Invalid(t!("project-no-shot")))
    }

    pub(super) fn set_audio(&mut self, id: ShotId, audio: ShotAudio) -> Result<()> {
        if self.shot(id).is_some_and(|shot| shot.conf.audio == audio) {
            return Ok(());
        }
        self.update_shot(id, |shot| shot.audio = audio)
    }

    /// Saves `audio`, which no longer has the file at `relative` in the
    /// shot, and moves the file to the trash (P8), returning it. A file
    /// already gone is no matter.
    pub(super) fn set_audio_trashing(
        &mut self,
        id: ShotId,
        audio: ShotAudio,
        relative: &Path,
    ) -> Result<Vec<TrashedAudio>> {
        let trashed = self.trash_audio_files(id, vec![relative.to_owned()])?;
        if let Err(e) = self.set_audio(id, audio) {
            self.untrash_audio_files(id, &trashed);
            return Err(e);
        }
        Ok(trashed)
    }

    /// Sets a shot's audio to `audio`, as undoing or redoing a change on the
    /// Audio tab does (AU14). The files in `trashed` are brought back from
    /// the trash first, to where the shot is now, each taken out of it once
    /// it is back; on failure the rest stay in it. The files of sounds
    /// `audio` no longer has go to the trash and are returned, to be brought
    /// back in turn.
    pub fn restore_audio(
        &mut self,
        id: ShotId,
        audio: ShotAudio,
        trashed: &mut Vec<TrashedAudio>,
    ) -> Result<Vec<TrashedAudio>> {
        let current = self.shot_audio(id)?;
        let shot = self.root.join(self.shot_relative(id));
        while let Some(file) = trashed.last() {
            disk::restore_from_trash(&file.trashed, &shot.join(&file.relative))?;
            if let Some(name) = file.relative.file_name().and_then(|s| s.to_str()) {
                self.mark_media(id, name);
            }
            trashed.pop();
        }
        let kept = audio_files(&audio);
        let gone = audio_files(&current)
            .into_iter()
            .filter(|file| !kept.contains(file))
            .collect();
        let removed = self.trash_audio_files(id, gone)?;
        if let Err(e) = self.set_audio(id, audio) {
            self.untrash_audio_files(id, &removed);
            return Err(e);
        }
        Ok(removed)
    }

    /// Moves the files at `relative` in a shot that are there to the trash
    /// (P8).
    fn trash_audio_files(
        &self,
        id: ShotId,
        mut relative: Vec<PathBuf>,
    ) -> Result<Vec<TrashedAudio>> {
        let shot = self.shot_relative(id);
        relative.retain(|file| self.root.join(&shot).join(file).exists());
        let in_project: Vec<_> = relative.iter().map(|file| shot.join(file)).collect();
        let moved = disk::move_all_to_trash(&self.root, &in_project)?;
        Ok(relative
            .into_iter()
            .zip(moved)
            .map(|(relative, trashed)| TrashedAudio { relative, trashed })
            .collect())
    }

    /// Puts back files [`Project::trash_audio_files`] moved, after the
    /// change they were moved for failed.
    fn untrash_audio_files(&self, id: ShotId, trashed: &[TrashedAudio]) {
        let shot = self.root.join(self.shot_relative(id));
        for file in trashed {
            let _ = disk::restore_from_trash(&file.trashed, &shot.join(&file.relative));
        }
    }
}

/// The files of a shot's sounds, relative to the shot (P16).
fn audio_files(audio: &ShotAudio) -> Vec<PathBuf> {
    let clips = audio
        .clips
        .iter()
        .map(|clip| Path::new(AUDIO_DIR).join(&clip.file));
    let reference = audio
        .reference
        .iter()
        .map(|reference| Path::new(REFERENCE_DIR).join(&reference.file));
    clips.chain(reference).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_numbered_when_taken() {
        let taken = ["line.wav", "line (2).wav", "notes"];
        let is_taken = |name: &str| taken.contains(&name);
        assert_eq!(unique_name("song.mp3", is_taken), "song.mp3");
        assert_eq!(unique_name("line.wav", is_taken), "line (3).wav");
        assert_eq!(unique_name("notes", is_taken), "notes (2)");
        assert_eq!(unique_name(".hidden", |n| n == ".hidden"), ".hidden (2)");
    }

    #[test]
    fn a_lane_is_moved_among_the_others() {
        let clip = |file: &str| Clip {
            file: file.into(),
            frame: 1,
            volume: DEFAULT_VOLUME,
            heard: true,
        };
        let mut audio = ShotAudio {
            reference: Some(Reference {
                file: "walk.mp4".into(),
                frame: 1,
                audio: true,
                volume: DEFAULT_VOLUME,
                lane: 0,
            }),
            clips: vec![clip("a"), clip("b")],
            characters: Vec::new(),
        };
        let (a, b, video) = (Some("a"), Some("b"), None);
        assert_eq!(audio.lanes(), [video, a, b]);
        audio.move_lane(video, 1);
        assert_eq!(audio.lanes(), [a, video, b]);
        audio.move_lane(b, 0);
        assert_eq!(audio.lanes(), [b, a, video]);
        audio.move_lane(b, 9);
        assert_eq!(audio.lanes(), [a, video, b]);
        audio.move_lane(Some("gone"), 0);
        assert_eq!(audio.lanes(), [a, video, b]);
        // A project edited by hand may put the video past them all.
        audio.reference.as_mut().unwrap().lane = 7;
        assert_eq!(audio.lanes(), [a, b, video]);
        audio.move_lane(a, 1);
        assert_eq!(audio.lanes(), [b, a, video]);
        assert_eq!(audio.reference.unwrap().lane, 2);
    }

    #[test]
    fn audio_is_written_as_tables() {
        #[derive(Serialize, Deserialize)]
        struct Conf {
            name: String,
            #[serde(default, skip_serializing_if = "ShotAudio::is_empty")]
            audio: ShotAudio,
        }
        let conf = Conf {
            name: "Shot".into(),
            audio: ShotAudio {
                reference: Some(Reference {
                    file: "walk.mp4".into(),
                    frame: -12,
                    audio: false,
                    volume: 100,
                    lane: 1,
                }),
                clips: vec![
                    Clip {
                        file: "line.wav".into(),
                        frame: 5,
                        volume: 80,
                        heard: true,
                    },
                    Clip {
                        file: "music.wav".into(),
                        frame: 1,
                        volume: 100,
                        heard: false,
                    },
                ],
                characters: Vec::new(),
            },
        };
        let text = toml::to_string(&conf).unwrap();
        assert!(text.contains("[audio.reference]"), "{text}");
        assert!(text.contains("[[audio.clips]]"), "{text}");
        let read: Conf = toml::from_str(&text).unwrap();
        assert_eq!(read.audio, conf.audio);
        // Only a muted clip says whether it is heard.
        assert_eq!(text.matches("heard").count(), 1, "{text}");
        // Left out when there is nothing.
        let empty = Conf {
            name: "Shot".into(),
            audio: ShotAudio::default(),
        };
        assert!(!toml::to_string(&empty).unwrap().contains("audio"));
        // Volumes default to as recorded.
        let read: Conf =
            toml::from_str("name = \"S\"\n[[audio.clips]]\nfile = \"a.wav\"\nframe = 1\n").unwrap();
        assert_eq!(read.audio.clips[0].volume, DEFAULT_VOLUME);
        assert!(read.audio.clips[0].heard);
    }
}
