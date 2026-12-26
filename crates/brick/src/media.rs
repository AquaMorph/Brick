//! The active shot's audio and reference video, shared by the Audio and
//! Animation tabs (AU1-AU12): its sounds decoded and its video read in the
//! background, the files the user adds imported in the background, the
//! sounds mixed as the shot places them, the mix's waveform, and playing
//! it in time with the frames.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

use eframe::egui;

use crate::reference_view::ReferenceView;
use brick_audio::{self as audio, Mix, Peaks, Player, Segment, Sound, Source};
use brick_project::{Project, ShotAudio, ShotId, ShotKey};
use brick_reference::{self as reference, Progress, Video};

/// How often a reference video's progress is redrawn while it is read.
const PROGRESS_REDRAW: Duration = Duration::from_millis(100);

/// A sound of the active shot: an audio file, or its reference video's
/// audio.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SoundKey {
    Clip(String),
    Reference(String),
}

/// Something read in the background.
#[derive(Debug, Clone)]
pub enum Slot<T> {
    Loading {
        _request: Option<brick_background::Request>,
    },
    Ready(T),
    Failed(String),
}

impl<T> Slot<T> {
    /// Loading for as long as the slot keeps `request` queued.
    pub fn loading(request: brick_background::Request) -> Self {
        Self::Loading {
            _request: Some(request),
        }
    }

    pub fn ready(&self) -> Option<&T> {
        match self {
            Slot::Ready(value) => Some(value),
            _ => None,
        }
    }
}

/// What plays: part of the shot from a frame, as playback shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cue {
    /// The timeline position, from 0, of the first frame played.
    pub from: usize,
    /// How many frames play.
    pub frames: usize,
    pub looping: bool,
    /// When the first frame was shown.
    pub started: audio::Clock,
}

/// The reference video being read, or read.
struct VideoJob {
    revision: u64,
    file: String,
    fps: u32,
    progress: Arc<Progress>,
    slot: Slot<Arc<Video>>,
}

/// A file the user picked, being copied into the project.
struct Import {
    shot: ShotKey,
    kind: ImportKind,
    /// The file's own name, which it is kept under.
    name: String,
    staged: PathBuf,
    /// What reading it found: its sound, for an audio file.
    result: Result<Option<Arc<Sound>>, String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ImportKind {
    /// An audio file, placed starting on a frame.
    Audio {
        frame: i32,
    },
    Video,
}

/// Results from the background.
enum Done {
    Sound {
        revision: u64,
        shot: ShotKey,
        key: SoundKey,
        result: Result<Arc<Sound>, String>,
    },
    Video {
        revision: u64,
        shot: ShotKey,
        file: String,
        fps: u32,
        result: Result<Arc<Video>, String>,
    },
    Waveform {
        generation: u64,
        peaks: Arc<Peaks>,
    },
    Import(Import),
}

/// Plays a mix that can change as it plays.
#[derive(Default)]
pub struct MixPlayer {
    pub player: Player,
    /// What is playing, and the version of the mix it plays.
    cue: Option<Cue>,
    played: u64,
}

impl MixPlayer {
    /// Plays `cue` of `mix`, whose frames are at `fps`, or stops with
    /// `None`. Asking for what is already playing changes nothing, unless
    /// the mix's `version` changed since.
    pub fn follow(&mut self, cue: Option<Cue>, mix: &Mix, version: u64, fps: u32) {
        if cue == self.cue && (cue.is_none() || self.played == version) {
            return;
        }
        self.cue = cue;
        self.played = version;
        let Some(cue) = cue else {
            self.player.stop();
            return;
        };
        let fps = fps.max(1);
        let segment = Segment {
            from: audio::frames_at_rate(cue.from as i64, fps),
            len: audio::frames_at_rate(cue.frames as i64, fps).max(0) as u64,
            looping: cue.looping,
            started: cue.started,
        };
        self.player.play(mix.clone(), segment);
    }
}

/// How the sounds were placed when a waveform was made, to know when it
/// needs making again.
type Arrangement = Vec<(SoundKey, u64, i64, u32)>;

pub struct ShotMedia {
    shot: Option<ShotKey>,
    /// The shot's audio as last seen, and the frame rate.
    audio: ShotAudio,
    fps: u32,
    sounds: HashMap<SoundKey, (u64, Slot<Arc<Sound>>)>,
    video: Option<VideoJob>,
    mix: Mix,
    /// The sounds soloed on the Audio tab, heard alone while any are
    /// (AU15).
    solo: Vec<SoundKey>,
    arrangement: Arrangement,
    /// Counts the arrangements, so what plays follows the latest.
    version: u64,
    waveform: Option<Arc<Peaks>>,
    /// Counts waveforms asked for, so one finishing for a shot no longer
    /// active is dropped.
    generation: u64,
    /// A waveform is being made. Only one is made at a time, so dragging a
    /// volume does not start one for every step.
    making: Option<brick_background::Request>,
    /// The arrangement changed since the waveform being made was asked for.
    remake: bool,
    /// Imports still copying, by shot.
    importing: Vec<ShotKey>,
    player: MixPlayer,
    view: ReferenceView,
    sender: Sender<Done>,
    receiver: Receiver<Done>,
    ctx: Option<egui::Context>,
}

impl Default for ShotMedia {
    fn default() -> Self {
        let (sender, receiver) = mpsc::channel();
        Self {
            shot: None,
            audio: ShotAudio::default(),
            fps: 0,
            sounds: HashMap::new(),
            video: None,
            mix: Mix::default(),
            solo: Vec::new(),
            arrangement: Vec::new(),
            version: 0,
            waveform: None,
            generation: 0,
            making: None,
            remake: false,
            importing: Vec::new(),
            player: MixPlayer::default(),
            view: ReferenceView::default(),
            sender,
            receiver,
            ctx: None,
        }
    }
}

impl Drop for ShotMedia {
    fn drop(&mut self) {
        if let Some(job) = &self.video {
            job.progress.cancel();
        }
    }
}

fn active_shot(project: &Project) -> Option<(ShotId, ShotKey)> {
    let id = project.active()?.shot_id();
    Some((id, project.shot(id)?.key()))
}

impl ShotMedia {
    pub fn is_importing(&self) -> bool {
        !self.importing.is_empty()
    }

    /// How loud the shot's audio plays, 1 being as mixed (F36).
    pub fn set_playback_gain(&mut self, gain: f32) {
        self.player.player.set_gain(gain);
    }

    /// Keeps up with the active shot's audio and reference video, and
    /// takes in what finished in the background. Returns whether an import
    /// failed, so Save As can keep the original project open.
    pub fn update(
        &mut self,
        ctx: &egui::Context,
        project: &mut Project,
        errors: &mut Vec<String>,
    ) -> bool {
        self.ctx = Some(ctx.clone());
        errors.extend(self.player.player.errors());
        let fps = project.frame_rate().fps();
        let active = active_shot(project);
        let key = active.map(|(_, key)| key);
        if key != self.shot {
            self.reset(key);
        }
        let before = errors.len();
        while let Ok(done) = self.receiver.try_recv() {
            self.receive(done, project, errors);
        }
        let import_failed = errors.len() != before;
        let Some((id, key)) = active else {
            return import_failed;
        };
        let Some(audio) = project.shot(id).map(|s| s.audio().clone()) else {
            return import_failed;
        };
        self.fps = fps;
        self.load(project, id, key, &audio);
        self.audio = audio;
        self.remix();
        // The reading thread says only when it is done, so its progress
        // bar is redrawn as it goes.
        if self
            .video
            .as_ref()
            .is_some_and(|job| matches!(job.slot, Slot::Loading { .. }))
        {
            ctx.request_repaint_after(PROGRESS_REDRAW);
        }
        import_failed
    }

    /// Forgets everything about the shot before.
    fn reset(&mut self, shot: Option<ShotKey>) {
        self.stop();
        if let Some(job) = &self.video {
            job.progress.cancel();
        }
        self.shot = shot;
        self.audio = ShotAudio::default();
        self.sounds.clear();
        self.solo.clear();
        self.video = None;
        self.mix = Mix::default();
        self.arrangement.clear();
        self.waveform = None;
        self.generation += 1;
        self.making = None;
        self.remake = false;
        self.view = ReferenceView::default();
    }

    fn receive(&mut self, done: Done, project: &mut Project, errors: &mut Vec<String>) {
        match done {
            Done::Sound {
                shot,
                key,
                revision,
                result,
            } => {
                if Some(shot) == self.shot
                    && self.sounds.get(&key).is_some_and(|(v, _)| *v == revision)
                {
                    let slot = match result {
                        Ok(sound) => Slot::Ready(sound),
                        Err(e) => Slot::Failed(e),
                    };
                    self.sounds.insert(key, (revision, slot));
                }
            }
            Done::Video {
                revision,
                shot,
                file,
                fps,
                result,
            } => {
                if let Some(job) = &mut self.video
                    && Some(shot) == self.shot
                    && job.revision == revision
                    && job.file == file
                    && job.fps == fps
                {
                    job.slot = match result {
                        Ok(video) => Slot::Ready(video),
                        Err(e) => Slot::Failed(e),
                    };
                }
            }
            Done::Waveform { generation, peaks } => {
                if generation == self.generation {
                    self.making = None;
                    if !self.remake && !self.mix.is_empty() {
                        self.waveform = (!peaks.is_empty()).then_some(peaks);
                    }
                }
            }
            Done::Import(import) => self.imported(import, project, errors),
        }
    }

    /// Starts reading the shot's sounds and reference video that are not
    /// read yet, and forgets the ones it no longer has.
    fn load(&mut self, project: &Project, id: ShotId, key: ShotKey, audio: &ShotAudio) {
        let mut wanted: Vec<(SoundKey, PathBuf)> = audio
            .clips
            .iter()
            .map(|c| {
                let path = project.audio_path(id, &c.file);
                (SoundKey::Clip(c.file.clone()), path)
            })
            .collect();
        if let Some(reference) = &audio.reference {
            let path = project.reference_path(id, &reference.file);
            wanted.push((SoundKey::Reference(reference.file.clone()), path));
        }
        self.sounds
            .retain(|k, _| wanted.iter().any(|(wanted, _)| wanted == k));
        let Some(shot) = project.shot(id) else {
            return;
        };
        for (sound, path) in wanted {
            let file = match &sound {
                SoundKey::Clip(file) | SoundKey::Reference(file) => file,
            };
            let revision = shot.media_version(file);
            if self.sounds.get(&sound).is_some_and(|(v, _)| *v == revision) {
                continue;
            }
            let name = sound.clone();
            let sender = self.sender.clone();
            let ctx = self.ctx.clone();
            let request = audio::workers().request(move || {
                let result = brick_background::guarded(
                    || match &sound {
                        SoundKey::Clip(_) => audio::decode(&path),
                        SoundKey::Reference(_) => audio::decode_video(&path),
                    },
                    Err,
                );
                let result = result.map(Arc::new);
                let _ = sender.send(Done::Sound {
                    revision,
                    shot: key,
                    key: sound,
                    result,
                });
                if let Some(ctx) = ctx {
                    ctx.request_repaint();
                }
            });
            self.sounds.insert(name, (revision, Slot::loading(request)));
        }

        let fps = self.fps;
        let wanted = audio.reference.as_ref().map(|r| r.file.clone());
        let revision = wanted.as_ref().map_or(0, |file| shot.media_version(file));
        let current = self
            .video
            .as_ref()
            .map(|job| (&job.file, job.fps, job.revision));
        if wanted.as_ref().map(|file| (file, fps, revision)) == current {
            return;
        }
        if let Some(job) = &self.video {
            job.progress.cancel();
        }
        self.video = None;
        self.view = ReferenceView::default();
        let Some(file) = wanted else {
            return;
        };
        let path = project.reference_path(id, &file);
        let cache_dir = project.reference_cache_dir();
        let progress = Arc::new(Progress::default());
        self.video = Some(VideoJob {
            revision,
            file: file.clone(),
            fps,
            progress: progress.clone(),
            slot: Slot::Loading { _request: None },
        });
        let sender = self.sender.clone();
        let ctx = self.ctx.clone();
        thread::spawn(move || {
            let read = || reference::read_cached(&path, &cache_dir, fps, &progress);
            let result = brick_background::guarded(read, Err).map(Arc::new);
            let _ = sender.send(Done::Video {
                revision,
                shot: key,
                file,
                fps,
                result,
            });
            if let Some(ctx) = ctx {
                ctx.request_repaint();
            }
        });
    }

    /// Places the sounds read as the shot has them, and makes the mix's
    /// waveform again when that changed (AU7).
    fn remix(&mut self) {
        let fps = self.fps;
        let mut placed = Vec::new();
        for clip in self.audio.clips.iter().filter(|c| c.heard) {
            placed.push((SoundKey::Clip(clip.file.clone()), clip.frame, clip.volume));
        }
        if let Some(reference) = &self.audio.reference
            && reference.audio
        {
            placed.push((
                SoundKey::Reference(reference.file.clone()),
                reference.frame,
                reference.volume,
            ));
        }
        if !self.solo.is_empty() {
            placed.retain(|(key, _, _)| self.solo.contains(key));
        }
        let mut arrangement = Vec::new();
        let mut sources = Vec::new();
        for (key, frame, volume) in placed {
            let Some((revision, Slot::Ready(sound))) = self.sounds.get(&key) else {
                continue;
            };
            let offset = audio::frames_at_rate(i64::from(frame) - 1, fps);
            arrangement.push((key, *revision, offset, u32::from(volume)));
            sources.push(Source {
                sound: sound.clone(),
                offset,
                gain: f32::from(volume) / 100.0,
                cut: None,
            });
        }
        if arrangement != self.arrangement {
            self.arrangement = arrangement;
            self.waveform = None;
            self.mix = Mix { sources };
            self.version += 1;
            self.remake = true;
        }
        if self.mix.is_empty() {
            self.waveform = None;
            self.remake = false;
        }
        if !self.remake || self.making.is_some() {
            return;
        }
        self.remake = false;
        let generation = self.generation;
        let mix = self.mix.clone();
        let sender = self.sender.clone();
        let ctx = self.ctx.clone();
        self.making = Some(audio::workers().request(move || {
            // An empty waveform still ends the job, so the next one can start.
            let peaks = brick_background::guarded(|| mix.peaks(), |_| Default::default());
            let peaks = Arc::new(peaks);
            let _ = sender.send(Done::Waveform { generation, peaks });
            if let Some(ctx) = ctx {
                ctx.request_repaint();
            }
        }));
    }

    /// Mixes only the sounds `solo` names, or every sound when it is
    /// empty: the Audio tab's solo, cleared when another tab is shown
    /// (AU15).
    pub fn set_solo(&mut self, solo: Vec<SoundKey>) {
        if solo != self.solo {
            self.solo = solo;
            self.remix();
        }
    }

    /// The shot's sounds, mixed as it places them (AU7).
    pub fn mix(&self) -> &Mix {
        &self.mix
    }

    /// The waveform of the shot's mix, from the start of its first frame,
    /// once it is made (AU7).
    pub fn waveform(&self) -> Option<&Peaks> {
        self.waveform.as_deref()
    }

    /// A sound of the shot, as read so far.
    pub fn sound(&self, key: &SoundKey) -> Option<&Slot<Arc<Sound>>> {
        self.sounds.get(key).map(|(_, s)| s)
    }

    /// The shot's reference video, as read so far, and how far reading it
    /// has got, from 0 to 1.
    pub fn video(&self) -> Option<(&Slot<Arc<Video>>, f32)> {
        let job = self.video.as_ref()?;
        Some((&job.slot, job.progress.fraction()))
    }

    /// The reference video's picture shown on the shot's frame at timeline
    /// position `index`, or `None` where the video does not run (AU10).
    pub fn picture(&mut self, ctx: &egui::Context, index: usize) -> Option<egui::TextureHandle> {
        let reference = self.audio.reference.as_ref()?;
        let video = self.video.as_ref()?.slot.ready()?.clone();
        let at = index as i64 - (i64::from(reference.frame) - 1);
        let at = usize::try_from(at).ok();
        self.view.picture(ctx, &video, at)
    }

    /// Why the reference video shows no picture on the frame at timeline
    /// position `index`: it starts later, it has ended, or its picture is
    /// still being decoded.
    pub fn no_picture(&self, index: usize) -> String {
        let Some(reference) = &self.audio.reference else {
            return t!("reference-none");
        };
        let start = i64::from(reference.frame) - 1;
        let len = self
            .video
            .as_ref()
            .and_then(|job| job.slot.ready())
            .map_or(0, |video| video.len() as i64);
        if (index as i64) < start {
            t!("reference-not-started", frame = reference.frame)
        } else if index as i64 >= start + len {
            t!("reference-ended")
        } else {
            t!("loading")
        }
    }

    /// Plays `cue` of the shot's audio, or stops it with `None` (AU8).
    pub fn follow(&mut self, cue: Option<Cue>) {
        self.player.follow(cue, &self.mix, self.version, self.fps);
    }

    pub fn stop(&mut self) {
        self.follow(None);
    }

    /// Whether files are being copied into `shot`.
    pub fn importing(&self, shot: ShotKey) -> usize {
        self.importing.iter().filter(|&&k| k == shot).count()
    }

    /// Copies audio files into a shot in the background, placing each on
    /// its timeline starting on `frame` once it is read (AU2).
    pub fn import_audio(
        &mut self,
        project: &Project,
        shot: ShotKey,
        paths: Vec<PathBuf>,
        frame: i32,
    ) {
        for path in paths {
            self.import(project, shot, path, ImportKind::Audio { frame });
        }
    }

    /// Copies a video into a shot in the background, to be its reference
    /// video once it is found readable (AU4).
    pub fn import_video(&mut self, project: &Project, shot: ShotKey, path: PathBuf) {
        self.import(project, shot, path, ImportKind::Video);
    }

    fn import(&mut self, project: &Project, shot: ShotKey, source: PathBuf, kind: ImportKind) {
        let name = source
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        // Each import has a folder of its own, so files with the same name
        // never meet.
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis());
        let folder = project
            .import_dir()
            .join(format!("{stamp}-{}", NEXT.fetch_add(1, Ordering::Relaxed)));
        let staged = folder.join(&name);
        self.importing.push(shot);
        let sender = self.sender.clone();
        let ctx = self.ctx.clone();
        audio::workers().submit(move || {
            // A panic must still end the import, or the shot stays busy.
            let result = brick_background::guarded(
                || {
                    stage(&source, &staged).and_then(|()| match kind {
                        ImportKind::Audio { .. } => {
                            audio::decode(&staged).map(|s| Some(Arc::new(s)))
                        }
                        ImportKind::Video => reference::check(&staged).map(|()| None),
                    })
                },
                Err,
            );
            let _ = sender.send(Done::Import(Import {
                shot,
                kind,
                name,
                staged,
                result,
            }));
            if let Some(ctx) = ctx {
                ctx.request_repaint();
            }
        });
    }

    /// Adds a file that finished copying to its shot, or says why it
    /// cannot be.
    fn imported(&mut self, import: Import, project: &mut Project, errors: &mut Vec<String>) {
        if let Some(index) = self.importing.iter().position(|&k| k == import.shot) {
            self.importing.remove(index);
        }
        let added = import.result.and_then(|sound| {
            let id = project
                .find_shot(import.shot)
                .ok_or_else(|| t!("project-no-shot"))?;
            match import.kind {
                ImportKind::Audio { frame } => {
                    let file = project
                        .add_audio_clip(id, &import.staged, &import.name, frame)
                        .map_err(|e| e.to_string())?;
                    // Read already, so it is not read again.
                    if Some(import.shot) == self.shot
                        && let Some(sound) = sound
                        && let Some(shot) = project.shot(id)
                    {
                        let revision = shot.media_version(&file);
                        self.sounds
                            .insert(SoundKey::Clip(file), (revision, Slot::Ready(sound)));
                    }
                }
                ImportKind::Video => project
                    .set_reference(id, &import.staged, &import.name)
                    .map_err(|e| e.to_string())?,
            }
            Ok(())
        });
        if let Err(error) = added {
            let file = import.name.as_str();
            errors.push(match import.kind {
                ImportKind::Audio { .. } => t!("error-add-audio", file = file, error = error),
                ImportKind::Video => t!("error-add-reference", file = file, error = error),
            });
        }
        // The staged copy and its folder are generated data (P9).
        let _ = fs::remove_file(&import.staged);
        if let Some(folder) = import.staged.parent() {
            let _ = fs::remove_dir(folder);
        }
    }
}

/// Copies `source` to `staged`, flushed to disk.
fn stage(source: &Path, staged: &Path) -> Result<(), String> {
    let failed = |e: std::io::Error| t!("audio-unreadable", error = e.to_string());
    if let Some(folder) = staged.parent() {
        fs::create_dir_all(folder).map_err(failed)?;
    }
    brick_project::disk::copy_file(source, staged).map_err(failed)?;
    // Windows flushes only a file opened for writing.
    fs::File::options()
        .write(true)
        .open(staged)
        .and_then(|f| f.sync_all())
        .map_err(failed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use brick_project::{Clip, FrameRate};

    /// A project at 12 fps with an active take, and its shot.
    fn project() -> (tempfile::TempDir, Project, ShotId) {
        let dir = tempfile::tempdir().unwrap();
        let rate = FrameRate::try_from(12).unwrap();
        let mut project = Project::create(&dir.path().join("Film"), "Film", rate).unwrap();
        let scene = project.add_scene("Scene").unwrap();
        let shot = project.add_shot(scene, "Shot").unwrap();
        let take = project.add_take(shot).unwrap();
        project.set_active(Some(take)).unwrap();
        (dir, project, shot)
    }

    /// Half a second of sound at half volume, as a WAV file in `dir`.
    fn line(dir: &Path) -> PathBuf {
        let path = dir.join("line.wav");
        let samples = vec![16_384; audio::RATE as usize / 2];
        fs::write(&path, audio::wav(audio::RATE, 1, &samples)).unwrap();
        path
    }

    /// Updates `media` until `done` says so, failing after a few seconds.
    fn until(
        media: &mut ShotMedia,
        project: &mut Project,
        done: impl Fn(&ShotMedia, &Project) -> bool,
    ) -> Vec<String> {
        let ctx = egui::Context::default();
        let mut errors = Vec::new();
        for _ in 0..500 {
            media.update(&ctx, project, &mut errors);
            if done(media, project) {
                return errors;
            }
            thread::sleep(Duration::from_millis(10));
        }
        panic!("timed out: {errors:?}");
    }

    fn seconds(peaks: Option<&Peaks>) -> f64 {
        peaks.map_or(0.0, Peaks::seconds)
    }

    #[test]
    fn sounds_are_imported_and_mixed_where_the_shot_places_them() {
        let (dir, mut project, shot) = project();
        let key = project.shot(shot).unwrap().key();
        let mut media = ShotMedia::default();
        // Placed on frame 13, a second into the shot at 12 fps.
        media.import_audio(&project, key, vec![line(dir.path())], 13);
        assert_eq!(media.importing(key), 1);
        let errors = until(&mut media, &mut project, |media, _| {
            (seconds(media.waveform()) - 1.5).abs() < 0.01
        });
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(media.importing(key), 0);
        let clips = project.shot(shot).unwrap().audio().clips.clone();
        assert_eq!(clips.len(), 1);
        assert!(project.audio_path(shot, &clips[0].file).is_file());
        // The copy staged while it was read is gone.
        assert_eq!(fs::read_dir(project.import_dir()).unwrap().count(), 0);
        assert_eq!(media.mix().end(), u64::from(audio::RATE) * 3 / 2);
        let peaks = media.waveform().unwrap();
        assert_eq!(peaks.between(0.0, 0.9), 0.0);
        assert!((peaks.between(1.1, 1.4) - 0.5).abs() < 0.01);

        // Moving it, or turning it down, changes the mix.
        project
            .set_audio_clip(
                shot,
                Clip {
                    frame: 1,
                    volume: 50,
                    ..clips[0].clone()
                },
            )
            .unwrap();
        until(&mut media, &mut project, |media, _| {
            (seconds(media.waveform()) - 0.5).abs() < 0.01
        });
        assert!((media.waveform().unwrap().between(0.1, 0.4) - 0.25).abs() < 0.01);

        // Soloing another sound leaves it out, until solo is cleared (AU15).
        media.set_solo(vec![SoundKey::Clip("other.wav".into())]);
        assert!(media.mix().is_empty());
        media.set_solo(vec![SoundKey::Clip(clips[0].file.clone())]);
        assert!(!media.mix().is_empty());
        media.set_solo(Vec::new());

        // Muted, it is left out of the mix (AU5).
        let clip = project.shot(shot).unwrap().audio().clips[0].clone();
        project
            .set_audio_clip(
                shot,
                Clip {
                    heard: false,
                    ..clip.clone()
                },
            )
            .unwrap();
        until(&mut media, &mut project, |media, _| media.mix().is_empty());
        project.set_audio_clip(shot, clip).unwrap();
        until(&mut media, &mut project, |media, _| !media.mix().is_empty());

        // Taking it off leaves no audio.
        project.remove_audio_clip(shot, &clips[0].file).unwrap();
        until(&mut media, &mut project, |media, _| {
            media.waveform().is_none()
        });
        assert!(media.mix().is_empty());
    }

    /// Sounds and videos off a locked card or a shared drive.
    #[test]
    fn a_read_only_file_is_imported_and_left_as_it_is() {
        let (dir, mut project, shot) = project();
        let key = project.shot(shot).unwrap().key();
        let source = line(dir.path());
        let mut permissions = fs::metadata(&source).unwrap().permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&source, permissions.clone()).unwrap();
        let mut media = ShotMedia::default();
        media.import_audio(&project, key, vec![source.clone()], 1);
        let errors = until(&mut media, &mut project, |media, _| {
            media.importing(key) == 0
        });
        assert!(errors.is_empty(), "{errors:?}");
        let file = &project.shot(shot).unwrap().audio().clips[0].file;
        let added = project.audio_path(shot, file);
        assert_eq!(fs::read(&added).unwrap(), fs::read(&source).unwrap());
        assert!(!fs::metadata(&added).unwrap().permissions().readonly());
        assert_eq!(fs::metadata(&source).unwrap().permissions(), permissions);
        assert_eq!(fs::read_dir(project.import_dir()).unwrap().count(), 0);

        // A video is staged the same way.
        let video =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../brick-reference/testdata/silent.mp4");
        let (from, staged) = (dir.path().join("walk.mp4"), dir.path().join("in/walk.mp4"));
        fs::copy(video, &from).unwrap();
        fs::set_permissions(&from, permissions).unwrap();
        stage(&from, &staged).unwrap();
        assert_eq!(fs::read(&staged).unwrap(), fs::read(&from).unwrap());
    }

    #[test]
    fn a_file_that_cannot_be_read_is_not_added() {
        let (dir, mut project, shot) = project();
        let key = project.shot(shot).unwrap().key();
        let bad = dir.path().join("notes.wav");
        fs::write(&bad, b"not a sound").unwrap();
        let mut media = ShotMedia::default();
        media.import_audio(&project, key, vec![bad], 1);
        let errors = until(&mut media, &mut project, |media, _| {
            media.importing(key) == 0
        });
        assert_eq!(errors.len(), 1);
        assert!(project.shot(shot).unwrap().audio().is_empty());
        assert_eq!(fs::read_dir(project.import_dir()).unwrap().count(), 0);
    }

    // As above, the video is decoded by OpenH264 only on Linux.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_reference_video_without_sound_is_silent() {
        let (_dir, mut project, shot) = project();
        let key = project.shot(shot).unwrap().key();
        let video =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../brick-reference/testdata/silent.mp4");
        let mut media = ShotMedia::default();
        media.import_video(&project, key, video);
        let sound = |media: &ShotMedia, project: &Project| {
            let reference = project.shot(shot)?.audio().reference.as_ref()?;
            media
                .sound(&SoundKey::Reference(reference.file.clone()))
                .cloned()
        };
        let errors = until(&mut media, &mut project, |media, project| {
            matches!(media.video(), Some((Slot::Ready(_), _)))
                && !matches!(sound(media, project), None | Some(Slot::Loading { .. }))
        });
        assert!(errors.is_empty(), "{errors:?}");
        match sound(&media, &project) {
            Some(Slot::Ready(sound)) => assert_eq!(sound.frames(), 0),
            other => panic!("the sound is {other:?}"),
        }
    }

    // The video is decoded by OpenH264 on Linux, and by the operating
    // system elsewhere, which a build machine may not have.
    #[cfg(target_os = "linux")]
    #[test]
    fn replacing_a_reference_rejects_the_old_picture_and_audio() {
        let (dir, mut project, shot) = project();
        let key = project.shot(shot).unwrap().key();
        let mut media = ShotMedia::default();
        let file = "take.mp4";
        let source = dir.path().join(file);
        let test = Path::new(env!("CARGO_MANIFEST_DIR")).join("../brick-reference/testdata");
        fs::copy(test.join("count.mp4"), &source).unwrap();
        media.import_video(&project, key, source.clone());
        assert!(
            until(&mut media, &mut project, |m, _| m.waveform().is_some()
                && matches!(m.video(), Some((Slot::Ready(_), _))))
            .is_empty()
        );
        let old = media.video().unwrap().0.ready().unwrap().clone();
        let revision = project.shot(shot).unwrap().media_version(file);
        fs::copy(test.join("silent.mp4"), &source).unwrap();
        media.import_video(&project, key, source);
        let sound = SoundKey::Reference(file.into());
        assert!(
            until(&mut media, &mut project, |m, _| m.importing(key) == 0
                && matches!(m.video(), Some((Slot::Ready(_), _)))
                && matches!(m.sound(&sound), Some(Slot::Ready(_))))
            .is_empty()
        );
        media.receive(
            Done::Video {
                revision,
                shot: key,
                file: file.into(),
                fps: media.fps,
                result: Ok(old.clone()),
            },
            &mut project,
            &mut vec![],
        );
        media.receive(
            Done::Sound {
                revision,
                shot: key,
                key: sound.clone(),
                result: Err("late".into()),
            },
            &mut project,
            &mut vec![],
        );
        assert!(!Arc::ptr_eq(
            &old,
            media.video().unwrap().0.ready().unwrap()
        ));
        assert_eq!(media.sound(&sound).unwrap().ready().unwrap().frames(), 0);
        assert!(media.mix().is_empty());
        assert!(media.waveform().is_none());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_reference_video_is_read_for_the_frame_rate() {
        let (_dir, mut project, shot) = project();
        let key = project.shot(shot).unwrap().key();
        let video =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../brick-reference/testdata/count.mp4");
        let mut media = ShotMedia::default();
        media.import_video(&project, key, video);
        let errors = until(&mut media, &mut project, |media, _| {
            matches!(media.video(), Some((Slot::Ready(_), _))) && media.waveform().is_some()
        });
        assert!(errors.is_empty(), "{errors:?}");
        let Some((Slot::Ready(video), _)) = media.video() else {
            unreachable!()
        };
        // A second at 12 fps.
        assert_eq!(video.len(), 12);
        // Its audio is part of the shot's audio.
        assert!(media.waveform().unwrap().between(0.2, 0.8) > 0.1);
        assert_eq!(media.no_picture(20), t!("reference-ended"));

        // Started later, it has not begun on the first frames.
        let mut reference = project
            .shot(shot)
            .unwrap()
            .audio()
            .reference
            .clone()
            .unwrap();
        reference.frame = 5;
        reference.audio = false;
        project.set_reference_settings(shot, reference).unwrap();
        until(&mut media, &mut project, |media, _| {
            media.waveform().is_none()
        });
        assert_eq!(media.no_picture(2), t!("reference-not-started", frame = 5));
    }
}
