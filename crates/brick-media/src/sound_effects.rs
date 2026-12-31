//! Sound effects heard when a capture starts, when it is done, and when a
//! frame is removed (C17), each turned off or swapped for a sound of the user's choosing in Settings
//! (F35). Brick's own sounds are built into the program, so they are
//! installed with it on every platform.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use serde::{Deserialize, Serialize};

use brick_audio::{self as audio, Mix, Player, Sound, Source};
use brick_project::Waker;

/// The loudest the sound effects can be set to, in percent: as they were
/// recorded.
pub const MAX_VOLUME: u8 = 100;

/// How loud the sound effects play until the user picks otherwise, in
/// percent, quiet enough to sit under the shot's audio and the room (F35).
pub const DEFAULT_VOLUME: u8 = 30;

/// How many sound effects there are.
const COUNT: usize = 3;

/// A moment a sound effect is heard at (C17).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// The camera is asked for a frame or a test shot.
    CaptureStart,
    /// The camera delivered the frame or test shot.
    CaptureDone,
    /// The user removed a frame.
    FrameRemoved,
}

impl Effect {
    pub const ALL: [Effect; COUNT] = [
        Effect::CaptureStart,
        Effect::CaptureDone,
        Effect::FrameRemoved,
    ];

    fn index(self) -> usize {
        self as usize
    }

    /// Brick's own sound, a WAV file kept in Git LFS (B19).
    pub fn builtin(self) -> &'static [u8] {
        match self {
            Effect::CaptureStart => include_bytes!("../sounds/capture-start.wav"),
            Effect::CaptureDone => include_bytes!("../sounds/capture-done.wav"),
            Effect::FrameRemoved => include_bytes!("../sounds/frame-removed.wav"),
        }
    }

    pub fn title(self) -> String {
        match self {
            Effect::CaptureStart => t!("sound-capture-start"),
            Effect::CaptureDone => t!("sound-capture-done"),
            Effect::FrameRemoved => t!("sound-frame-removed"),
        }
    }

    pub fn detail(self) -> String {
        match self {
            Effect::CaptureStart => t!("sound-capture-start-detail"),
            Effect::CaptureDone => t!("sound-capture-done-detail"),
            Effect::FrameRemoved => t!("sound-frame-removed-detail"),
        }
    }
}

/// Whether a sound effect is heard, and the sound it plays (F35).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct EffectSettings {
    pub enabled: bool,
    /// The audio file the user picked, or `None` for Brick's own sound.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<PathBuf>,
}

impl Default for EffectSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            file: None,
        }
    }
}

/// The sound effects as picked in Settings (F35), on with Brick's own sounds
/// by default.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SoundSettings {
    /// Whether any sound effect is heard. Off silences them all, whatever
    /// each one's own switch says.
    pub enabled: bool,
    /// How loud every sound effect plays, in percent of how it was
    /// recorded, as a lane's volume is on the Audio tab (AU6).
    pub volume: u8,
    pub capture_start: EffectSettings,
    pub capture_done: EffectSettings,
    pub frame_removed: EffectSettings,
}

impl Default for SoundSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            volume: DEFAULT_VOLUME,
            capture_start: EffectSettings::default(),
            capture_done: EffectSettings::default(),
            frame_removed: EffectSettings::default(),
        }
    }
}

impl SoundSettings {
    pub fn effect(&self, effect: Effect) -> &EffectSettings {
        match effect {
            Effect::CaptureStart => &self.capture_start,
            Effect::CaptureDone => &self.capture_done,
            Effect::FrameRemoved => &self.frame_removed,
        }
    }

    pub fn effect_mut(&mut self, effect: Effect) -> &mut EffectSettings {
        match effect {
            Effect::CaptureStart => &mut self.capture_start,
            Effect::CaptureDone => &mut self.capture_done,
            Effect::FrameRemoved => &mut self.frame_removed,
        }
    }

    /// How loud the sound effects play, 1 being as they were recorded. A
    /// volume above the most offered gives the most.
    pub fn gain(&self) -> f32 {
        f32::from(self.volume.min(MAX_VOLUME)) / 100.0
    }

    /// Whether `effect` is heard: both it and sound effects as a whole are
    /// on.
    pub fn heard(&self, effect: Effect) -> bool {
        self.enabled && self.effect(effect).enabled
    }
}

/// A sound effect's sound read from its file, or Brick's own.
struct Read {
    effect: Effect,
    file: Option<PathBuf>,
    sound: Result<Sound, String>,
}

/// Plays the sound effects (C17). Each sound is read in the background
/// once, so a capture never waits for it, and each effect plays on an output
/// of its own, so a capture that is done at once does not cut off the sound
/// of it starting.
pub struct SoundEffects {
    /// Woken when a sound has been read.
    wake: Waker,
    settings: SoundSettings,
    /// One for each effect, in the order of [`Effect::ALL`].
    players: [Player; COUNT],
    /// Each effect's sound once read, with the file it was read from.
    ready: [Option<(Option<PathBuf>, Arc<Sound>)>; COUNT],
    reading: Vec<(Effect, Option<PathBuf>)>,
    /// The sound each effect plays once it has been read.
    waiting: [Option<Option<PathBuf>>; COUNT],
    /// How loud each effect plays when it starts, 1 being as recorded.
    gains: [f32; COUNT],
    /// Picked files that could not be read, which give way to Brick's own
    /// sound until the user picks again (U5).
    failed: Vec<(Effect, PathBuf)>,
    read: Receiver<Read>,
    read_sender: Sender<Read>,
    errors: Vec<String>,
    /// Whether [`SoundEffects::configure`] has been called.
    configured: bool,
    /// Plays nothing, so the tests make no noise and open no output.
    silent: bool,
}

impl SoundEffects {
    /// Calls `wake` when a sound has been read, for [`SoundEffects::poll`]
    /// to take it. A `silent` one reads sounds but plays none.
    pub fn new(wake: Waker, silent: bool) -> Self {
        let (read_sender, read) = mpsc::channel();
        let unavailable: audio::Unavailable = |error| t!("sound-unplayable", error = error);
        Self {
            wake,
            settings: SoundSettings::default(),
            players: Effect::ALL.map(|_| Player::new(unavailable)),
            ready: [const { None }; COUNT],
            reading: Vec::new(),
            waiting: [const { None }; COUNT],
            gains: [1.0; COUNT],
            failed: Vec::new(),
            read,
            read_sender,
            errors: Vec::new(),
            configured: false,
            silent,
        }
    }

    /// Takes the sound effects picked in Settings (F35), and starts reading
    /// the sounds that are heard, so the first capture does not wait for
    /// them.
    pub fn configure(&mut self, settings: &SoundSettings) {
        if self.configured && self.settings == *settings {
            return;
        }
        self.configured = true;
        // A file picked again is tried again.
        let files = |s: &SoundSettings| Effect::ALL.map(|e| s.effect(e).file.clone());
        if files(&self.settings) != files(settings) {
            self.failed.clear();
        }
        self.settings = settings.clone();
        for effect in Effect::ALL {
            if self.settings.heard(effect) {
                let file = self.file(effect, self.settings.effect(effect).file.clone());
                self.prepare(effect, file);
            }
        }
    }

    /// Plays `effect`, unless it is turned off (C17).
    pub fn play(&mut self, effect: Effect) {
        if !self.settings.heard(effect) {
            return;
        }
        let file = self.settings.effect(effect).file.clone();
        self.preview(effect, file.as_deref(), self.settings.gain());
    }

    /// Plays `effect` with the sound in `file`, or Brick's own with `None`,
    /// `gain` loud, even when it is turned off, to hear it in Settings
    /// (F35).
    pub fn preview(&mut self, effect: Effect, file: Option<&Path>, gain: f32) {
        self.gains[effect.index()] = gain;
        let file = self.file(effect, file.map(Path::to_owned));
        if !self.start(effect, file.as_deref()) {
            self.waiting[effect.index()] = Some(file.clone());
            self.prepare(effect, file);
        }
    }

    /// Takes the sounds read since last asked, plays those waiting for
    /// them, and closes the outputs of sounds that have ended. Returns why
    /// a sound could not be read or played, to show (U5).
    pub fn poll(&mut self) -> Vec<String> {
        while let Ok(read) = self.read.try_recv() {
            self.reading
                .retain(|(effect, file)| (*effect, file) != (read.effect, &read.file));
            let index = read.effect.index();
            match read.sound {
                Ok(sound) => self.ready[index] = Some((read.file.clone(), Arc::new(sound))),
                Err(error) => {
                    self.errors.push(match &read.file {
                        Some(file) => t!(
                            "sound-unreadable",
                            effect = read.effect.title(),
                            path = file.display().to_string(),
                            error = error
                        ),
                        None => t!(
                            "sound-builtin-unreadable",
                            effect = read.effect.title(),
                            error = error
                        ),
                    });
                    if let Some(file) = read.file.clone() {
                        self.failed.push((read.effect, file));
                        // Brick's own sound plays in its place.
                        if self.waiting[index].as_ref() == Some(&read.file) {
                            self.waiting[index] = Some(None);
                            self.prepare(read.effect, None);
                        }
                    } else if self.waiting[index] == Some(None) {
                        self.waiting[index] = None;
                    }
                }
            }
            if let Some(file) = self.waiting[index].clone()
                && self.start(read.effect, file.as_deref())
            {
                self.waiting[index] = None;
            }
        }
        for player in &mut self.players {
            if player.finished() {
                player.stop();
            }
            self.errors.extend(player.errors());
        }
        std::mem::take(&mut self.errors)
    }

    /// Whether a sound is still heard, so its output is to be closed by a
    /// later [`SoundEffects::poll`].
    pub fn playing(&self) -> bool {
        self.players.iter().any(|player| !player.finished())
    }

    /// The file `effect` plays for `file`: Brick's own sound in place of one
    /// that could not be read.
    fn file(&self, effect: Effect, file: Option<PathBuf>) -> Option<PathBuf> {
        file.filter(|file| !self.failed.contains(&(effect, file.clone())))
    }

    /// Plays `effect` with the sound read from `file` if it has been read,
    /// and returns whether it had.
    fn start(&mut self, effect: Effect, file: Option<&Path>) -> bool {
        let Some((_, sound)) = self.ready[effect.index()]
            .as_ref()
            .filter(|(read, _)| read.as_deref() == file)
        else {
            return false;
        };
        if !self.silent {
            let mix = Mix {
                sources: vec![Source {
                    sound: Arc::clone(sound),
                    offset: 0,
                    gain: self.gains[effect.index()],
                    cut: None,
                }],
            };
            self.players[effect.index()].play_whole(mix);
        }
        true
    }

    /// Reads the sound in `file` for `effect` in the background, unless it
    /// is read or being read.
    fn prepare(&mut self, effect: Effect, file: Option<PathBuf>) {
        let ready = self.ready[effect.index()]
            .as_ref()
            .is_some_and(|(read, _)| *read == file);
        let key = (effect, file);
        if ready || self.reading.contains(&key) {
            return;
        }
        self.reading.push(key.clone());
        let (effect, file) = key;
        let sender = self.read_sender.clone();
        let wake = Arc::clone(&self.wake);
        thread::spawn(move || {
            let sound = match &file {
                Some(file) => audio::decode(file),
                None => audio::decode_bytes(effect.builtin(), "wav"),
            };
            let _ = sender.send(Read {
                effect,
                file,
                sound,
            });
            wake();
        });
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;

    fn silent() -> SoundEffects {
        SoundEffects::new(Arc::new(|| {}), true)
    }

    /// Polls `effects` until nothing is being read, and returns the errors.
    fn settle(effects: &mut SoundEffects) -> Vec<String> {
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut errors = Vec::new();
        loop {
            errors.extend(effects.poll());
            if effects.reading.is_empty() || Instant::now() > deadline {
                return errors;
            }
            thread::yield_now();
        }
    }

    #[test]
    fn brick_own_sounds_are_built_in_and_can_be_read() {
        // A clone without Git LFS has pointers in their place (B19).
        for effect in Effect::ALL {
            let sound = audio::decode_bytes(effect.builtin(), "wav")
                .unwrap_or_else(|e| panic!("{effect:?}: {e}; is Git LFS installed?"));
            assert!(sound.frames() > 0);
        }
    }

    #[test]
    fn sounds_are_on_by_default_and_each_can_be_turned_off() {
        let mut settings = SoundSettings::default();
        assert!(Effect::ALL.into_iter().all(|e| settings.heard(e)));
        settings.capture_start.enabled = false;
        assert!(!settings.heard(Effect::CaptureStart));
        assert!(settings.heard(Effect::CaptureDone));
        settings.capture_start.enabled = true;
        settings.enabled = false;
        assert!(Effect::ALL.into_iter().all(|e| !settings.heard(e)));
    }

    #[test]
    fn heard_sounds_are_read_ahead_and_played() {
        let mut effects = silent();
        let mut settings = SoundSettings::default();
        settings.capture_done.enabled = false;
        effects.configure(&settings);
        assert!(settle(&mut effects).is_empty());
        assert!(effects.ready[Effect::CaptureStart.index()].is_some());
        assert!(effects.ready[Effect::CaptureDone.index()].is_none());

        effects.play(Effect::CaptureStart);
        assert_eq!(effects.waiting, [const { None }; COUNT]);
        // One turned off is not even read.
        effects.play(Effect::CaptureDone);
        assert_eq!(effects.waiting, [const { None }; COUNT]);
        assert!(effects.reading.is_empty());
        // But it can still be heard in Settings.
        effects.preview(Effect::CaptureDone, None, 1.0);
        assert!(settle(&mut effects).is_empty());
        assert_eq!(effects.waiting, [const { None }; COUNT]);
    }

    #[test]
    fn a_picked_sound_that_cannot_be_read_gives_way_to_brick_own() {
        let dir = tempfile::tempdir().unwrap();
        let broken = dir.path().join("broken.wav");
        std::fs::write(&broken, b"not a sound").unwrap();
        let mut effects = silent();
        let mut settings = SoundSettings::default();
        settings.capture_start.file = Some(broken.clone());
        effects.configure(&settings);
        let errors = settle(&mut effects);
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors[0].contains("broken.wav"), "{errors:?}");

        // Playing it plays Brick's own, without saying so again.
        effects.play(Effect::CaptureStart);
        assert!(settle(&mut effects).is_empty());
        assert_eq!(effects.waiting, [const { None }; COUNT]);
        let (file, _) = effects.ready[Effect::CaptureStart.index()]
            .as_ref()
            .unwrap();
        assert_eq!(*file, None);

        // A good file picked in its place is played.
        let good = dir.path().join("good.wav");
        std::fs::write(&good, audio::wav(48_000, 1, &[8_000; 4_800])).unwrap();
        settings.capture_start.file = Some(good.clone());
        effects.configure(&settings);
        assert!(settle(&mut effects).is_empty());
        let (file, sound) = effects.ready[Effect::CaptureStart.index()]
            .as_ref()
            .unwrap();
        assert_eq!(file.as_deref(), Some(good.as_path()));
        assert_eq!(sound.frames(), 4_800);
    }

    #[test]
    fn volume_is_30_percent_by_default_and_kept_in_range() {
        let mut settings = SoundSettings::default();
        assert!((settings.gain() - 0.3).abs() < 1e-6);
        settings.volume = 40;
        assert!((settings.gain() - 0.4).abs() < 1e-6);
        settings.volume = 250;
        assert_eq!(settings.gain(), 1.0);
    }

    #[test]
    fn settings_saved_before_sounds_existed_hear_them() {
        let settings: SoundSettings = toml::from_str("").unwrap();
        assert_eq!(settings, SoundSettings::default());
        let settings: SoundSettings =
            toml::from_str("[capture_done]\nfile = \"/sounds/beep.wav\"\n").unwrap();
        assert!(settings.heard(Effect::CaptureDone));
        assert_eq!(
            settings.capture_done.file.as_deref(),
            Some(Path::new("/sounds/beep.wav"))
        );
    }

    #[test]
    fn the_default_sounds_are_read_ahead_too() {
        let mut effects = silent();
        effects.configure(&SoundSettings::default());
        assert_eq!(effects.reading.len(), COUNT);
        assert!(settle(&mut effects).is_empty());
        effects.configure(&SoundSettings::default());
        assert!(effects.reading.is_empty());
    }
}
