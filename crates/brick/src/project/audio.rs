//! A shot's audio: the audio files placed on its timeline and its reference
//! video, saved in `shot.conf` (AU1-AU6, P12). The files are kept in the
//! shot's `audio/` and `reference/` folders (P16).

use serde::{Deserialize, Serialize};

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
    /// The audio files, in the order they were added. A TOML array of
    /// tables.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clips: Vec<Clip>,
}

impl ShotAudio {
    /// Whether the shot has neither, so `shot.conf` leaves it out.
    pub fn is_empty(&self) -> bool {
        self.reference.is_none() && self.clips.is_empty()
    }

    pub fn clip(&self, file: &str) -> Option<&Clip> {
        self.clips.iter().find(|c| c.file == file)
    }

    /// Volumes within those offered, as a file edited by hand may not keep
    /// them.
    pub fn tidy(&mut self) {
        for clip in &mut self.clips {
            clip.volume = clip.volume.min(MAX_VOLUME);
        }
        if let Some(reference) = &mut self.reference {
            reference.volume = reference.volume.min(MAX_VOLUME);
        }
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
