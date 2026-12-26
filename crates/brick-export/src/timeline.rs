//! The shots written with a timeline: which there are, the sounds heard with
//! them, and the OpenTimelineIO file that places both (EX15-EX17).

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use brick_project::{Project, TakeId};

/// The name of the timeline's file, at the root of the export: `name`, what
/// is exported, since editors name the timeline after its file (EX16).
/// Characters some system does not take in a file name are left out.
pub fn file_name(name: &str) -> String {
    let kept = |c: &char| c.is_alphanumeric() || " -_".contains(*c);
    // Far under what file systems take, in any script.
    let name: String = name.chars().filter(kept).take(60).collect();
    match name.trim() {
        "" => "timeline.otio".to_owned(),
        name => format!("{name}.otio"),
    }
}
/// The folder in a shot's folder its sounds are written to (EX15).
pub const AUDIO_DIR: &str = "audio";
/// The rate image sequences are said to be at. DaVinci Resolve takes every
/// image sequence it imports to be at 24 fps whatever the timeline says, so
/// each clip says how much faster or slower than that it plays (EX16).
const MEDIA_RATE: u32 = 24;

/// A shot written to a folder of its own (EX15).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShotFiles {
    pub name: String,
    /// Its folder, relative to the destination.
    pub folder: PathBuf,
    /// What its files' names start with, different for every shot. Editors
    /// can take files of the same name in two folders for one another.
    pub prefix: String,
    /// Its frames, `len` of them from position `start` in the plan's.
    pub start: usize,
    pub len: usize,
    pub sounds: Vec<ShotSound>,
}

/// A sound heard with a shot (AU5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShotSound {
    pub path: PathBuf,
    /// The frame of the shot it starts on, one based, which can be before
    /// the shot (AU3).
    pub frame: i32,
    /// In percent of how it was recorded (AU6).
    pub volume: u16,
    /// Whether it is the reference video, which may have no sound.
    pub video: bool,
}

impl ShotFiles {
    /// The shot of `take`, whose `len` frames are from position `start` in
    /// the plan's.
    pub fn new(project: &Project, take: TakeId, start: usize, len: usize) -> Option<Self> {
        let id = take.shot_id();
        let shot = project.shot(id)?;
        let audio = shot.audio();
        let clips = audio
            .clips
            .iter()
            .filter(|c| c.heard)
            .map(|clip| ShotSound {
                path: project.audio_path(id, &clip.file),
                frame: clip.frame,
                volume: clip.volume,
                video: false,
            });
        let reference = audio.reference.iter().filter(|r| r.audio);
        let reference = reference.map(|reference| ShotSound {
            path: project.reference_path(id, &reference.file),
            frame: reference.frame,
            volume: reference.volume,
            video: true,
        });
        Some(Self {
            name: shot.name().to_owned(),
            folder: project.shot_relative(id),
            prefix: format!("{:04}_{:04}_", id.scene + 1, id.shot + 1),
            start,
            len,
            // One that starts once the take is over is never heard.
            sounds: clips
                .chain(reference)
                .filter(|sound| i64::from(sound.frame) <= len as i64)
                .collect(),
        })
    }
}

/// Frames in a row in one folder with one extension.
pub struct Pictures<'a> {
    pub shot: &'a str,
    pub folder: &'a Path,
    pub prefix: &'a str,
    /// The file extension, without its dot.
    pub extension: &'a str,
    /// The number of the first of them.
    pub first: usize,
    pub len: usize,
    pub digits: usize,
}

/// A timeline being put together, a shot at a time.
pub struct Timeline {
    fps: u32,
    /// Its own frame rate: one every editor has, which the project's goes
    /// into evenly.
    rate: u32,
    /// How many of its frames there are so far.
    end: i64,
    pictures: Vec<Value>,
    /// Each track's clips, and where the last of them ends.
    sounds: Vec<(i64, Vec<Value>)>,
}

impl Timeline {
    pub fn new(fps: u32) -> Self {
        Self {
            fps,
            rate: if 24 % fps == 0 { 24 } else { 30 },
            end: 0,
            pictures: Vec::new(),
            sounds: Vec::new(),
        }
    }

    /// How many of the timeline's frames `frames` of the project's are.
    fn ticks(&self, frames: i64) -> i64 {
        frames * i64::from(self.rate / self.fps)
    }

    /// Adds the pictures after those there are.
    pub fn add_pictures(&mut self, pictures: &Pictures<'_>) {
        let len = self.ticks(pictures.len as i64);
        self.end += len;
        let effects = if self.fps == MEDIA_RATE {
            json!([])
        } else {
            json!([{
                "OTIO_SCHEMA": "LinearTimeWarp.1",
                "name": "",
                "metadata": {},
                "effect_name": "LinearTimeWarp",
                "time_scalar": f64::from(self.fps) / f64::from(MEDIA_RATE),
            }])
        };
        self.pictures.push(clip(
            pictures.shot,
            range(0, len, self.rate),
            effects,
            json!({}),
            json!({
                "OTIO_SCHEMA": "ImageSequenceReference.1",
                "name": pictures.shot,
                "metadata": {},
                "available_range": range(0, pictures.len as i64, MEDIA_RATE),
                "available_image_bounds": null,
                "target_url_base": path(pictures.folder),
                "name_prefix": pictures.prefix,
                "name_suffix": format!(".{}", pictures.extension),
                "start_frame": pictures.first,
                "frame_step": 1,
                "rate": f64::from(MEDIA_RATE),
                "frame_zero_padding": pictures.digits,
                "missing_frame_policy": "error",
            }),
        ));
    }

    /// Adds the sound written to `file`, `seconds` long, to the shot of
    /// `len` frames about to be added, cut to the part heard with it.
    /// Returns whether any of it is.
    pub fn add_sound(&mut self, sound: &ShotSound, file: &Path, seconds: f64, len: usize) -> bool {
        // Whole frames, as an editor counts them, so a clip never runs past
        // the end of its file.
        let whole = ((seconds * f64::from(self.rate)) as i64).max(1);
        let start = self.ticks(i64::from(sound.frame) - 1);
        let from = start.max(0);
        let to = (start + whole).min(self.ticks(len as i64));
        if from >= to {
            return false;
        }
        let at = self.end + from;
        // Sounds heard at once need a track each.
        let track = match self.sounds.iter().position(|(end, _)| *end <= at) {
            Some(track) => track,
            None => {
                self.sounds.push((0, Vec::new()));
                self.sounds.len() - 1
            }
        };
        let (end, clips) = &mut self.sounds[track];
        if *end < at {
            clips.push(json!({
                "OTIO_SCHEMA": "Gap.1",
                "name": "",
                "metadata": {},
                "source_range": range(0, at - *end, self.rate),
                "effects": [],
                "markers": [],
                "enabled": true,
            }));
        }
        *end = at + to - from;
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        clips.push(clip(
            &name,
            range(from - start, to - from, self.rate),
            json!([]),
            // OpenTimelineIO has no volume of its own.
            json!({ "brick": { "volume_percent": sound.volume } }),
            json!({
                "OTIO_SCHEMA": "ExternalReference.1",
                "name": name,
                "metadata": {},
                "available_range": range(0, whole, self.rate),
                "available_image_bounds": null,
                "target_url": path(file),
            }),
        ));
        true
    }

    /// The timeline's file.
    pub fn finish(self, name: &str) -> String {
        let rate = self.rate;
        let track = |kind: &str, name: String, children: Vec<Value>| {
            json!({
                "OTIO_SCHEMA": "Track.1",
                "name": name,
                "kind": kind,
                "metadata": {},
                "source_range": null,
                "effects": [],
                "markers": [],
                "enabled": true,
                "children": children,
            })
        };
        let mut tracks = vec![track("Video", "Video 1".to_owned(), self.pictures)];
        for (index, (_, clips)) in self.sounds.into_iter().enumerate() {
            tracks.push(track("Audio", format!("Audio {}", index + 1), clips));
        }
        let timeline = json!({
            "OTIO_SCHEMA": "Timeline.1",
            "name": name,
            "metadata": {},
            "global_start_time": time(0, rate),
            "tracks": {
                "OTIO_SCHEMA": "Stack.1",
                "name": "tracks",
                "metadata": {},
                "source_range": null,
                "effects": [],
                "markers": [],
                "enabled": true,
                "children": tracks,
            },
        });
        format!("{timeline:#}\n")
    }
}

fn clip(name: &str, range: Value, effects: Value, metadata: Value, media: Value) -> Value {
    json!({
        "OTIO_SCHEMA": "Clip.2",
        "name": name,
        "metadata": metadata,
        "source_range": range,
        "effects": effects,
        "markers": [],
        "enabled": true,
        "media_references": { "DEFAULT_MEDIA": media },
        "active_media_reference_key": "DEFAULT_MEDIA",
    })
}

fn time(value: i64, rate: u32) -> Value {
    json!({
        "OTIO_SCHEMA": "RationalTime.1",
        "rate": f64::from(rate),
        "value": value as f64,
    })
}

fn range(start: i64, duration: i64, rate: u32) -> Value {
    json!({
        "OTIO_SCHEMA": "TimeRange.1",
        "start_time": time(start, rate),
        "duration": time(duration, rate),
    })
}

/// A full path as DaVinci Resolve writes it and reads it back. It opens
/// neither relative paths nor `file://` ones.
fn path(path: &Path) -> String {
    path.display().to_string()
}
