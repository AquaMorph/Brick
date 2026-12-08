//! A project on disk: Project > Scene > Shot > Take > Frames (P1, P4).
//!
//! Every change made through [`Project`] is written to disk before the call
//! returns (P6), so the in-memory model always matches the project directory.
//! Captures are the exception: their images are written in the background so
//! capturing never blocks the UI (AT12), and a capture joins the project once
//! its images are on disk (P7), when [`Project::poll_saved`] reports it.

mod audio;
mod copy;
pub(crate) mod disk;
mod drawings;
mod lighting;
mod writer;
mod xsheet;

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;
use std::fs::{File, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use crate::camera::{CameraSettings, Capture, Setting};
use crate::guides::Guides;

pub use audio::{Clip, DEFAULT_VOLUME, MAX_VOLUME, Reference, ShotAudio};
pub use disk::Usage;
pub use drawings::{
    Anchor, Drawing, Drawings, Ease, Kind, MAX_SPACES, MAX_WIDTH, MIN_WIDTH, Point, Rgb,
    TICK_SIZES, TickStyle, Ticks,
};
pub use lighting::{
    ADDRESSES, Abilities, Channel, Color, Entity, Fade, Fixture, KELVINS, Key, Light, Look,
    MAX_CHANNELS, MAX_INTENSITY, Output, Preset, ShotLighting, UNIVERSES, default_look, hsv_to_rgb,
    rgb_to_hsv,
};
pub use writer::Waker;
pub use xsheet::{Block, COLUMN_WIDTHS, Column, ColumnId, Tag, Titles, XSheet};

use writer::{Step, Writer};

const PROJECT_CONF: &str = "project.conf";
const SCENE_CONF: &str = "scene.conf";
const SHOT_CONF: &str = "shot.conf";
/// A shot's reference drawings, beside its `shot.conf` (AT29, P12).
const DRAWINGS_CONF: &str = "drawings.conf";
/// Beside `shot.conf`, a shot's lighting keys (LT6, P12).
const LIGHTING_CONF: &str = "lighting.conf";
const TAKE_CONF: &str = "take.conf";
/// Extension of the config file beside each test shot recording the camera
/// settings it was taken with (P15).
const TEST_CONF_EXTENSION: &str = "conf";
/// Test shots of a shot (P15).
const TESTS_DIR: &str = "tests";
/// JPEGs of about 2K of a take's captures, relative to the take (P14).
const HIGH_RES_DIR: &str = "frames/preview/high_res";
/// Live view frames grabbed at the moment of capture, relative to the take
/// (P14).
const LOW_RES_DIR: &str = "frames/preview/low_res";
/// The final images of a take's captures, RAW files or JPEGs, relative to
/// the take (P14).
const FULL_RES_DIR: &str = "frames/full_res";
/// The final images of a shot's test shots, relative to its `tests/` folder
/// (P15).
const TEST_FULL_RES_DIR: &str = "full_res";
/// File locked while a project is open, so only one instance can open it (P10).
const LOCK_FILE: &str = ".lock";
/// Generated data that can be rebuilt at any time (P9).
const CACHE_DIR: &str = ".cache";
/// The copy of the film script imported into the project (DT12).
const SCRIPT_DIR: &str = "script";
/// A shot's audio files (P16, AU2).
const AUDIO_DIR: &str = "audio";
/// A shot's reference video (P16, AU4).
const REFERENCE_DIR: &str = "reference";
/// Where an audio file or video is copied while it is imported, before it
/// joins its shot (AU2, AU4).
const IMPORT_DIR: &str = "import";
/// Where reference videos are kept as read, in the cache (P9).
const REFERENCE_CACHE_DIR: &str = "reference";

pub use copy::copy_project;

/// Longest scene or shot name accepted, keeping directory paths well within
/// platform path limits.
pub const MAX_NAME_LEN: usize = 64;

/// A failure reading or changing the project.
#[derive(Debug)]
pub enum Error {
    Io { path: PathBuf, source: io::Error },
    Config { path: PathBuf, message: String },
    Invalid(String),
}

impl Error {
    fn io(path: &Path, source: io::Error) -> Self {
        Error::Io {
            path: path.to_owned(),
            source,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io { path, source } => f.write_str(&t!(
                "project-io-error",
                path = path.display().to_string(),
                error = source.to_string()
            )),
            Error::Config { path, message } => f.write_str(&t!(
                "project-invalid-config",
                path = path.display().to_string(),
                error = message.as_str()
            )),
            Error::Invalid(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

/// One of the supported animation frame rates (W1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u32", into = "u32")]
pub struct FrameRate(u32);

impl FrameRate {
    pub const SUPPORTED: [u32; 5] = [8, 12, 15, 24, 30];

    pub fn fps(self) -> u32 {
        self.0
    }
}

impl Default for FrameRate {
    /// 24 fps (P3).
    fn default() -> Self {
        FrameRate(24)
    }
}

impl TryFrom<u32> for FrameRate {
    type Error = String;

    fn try_from(fps: u32) -> std::result::Result<Self, String> {
        if Self::SUPPORTED.contains(&fps) {
            Ok(FrameRate(fps))
        } else {
            let supported: Vec<String> = Self::SUPPORTED.iter().map(u32::to_string).collect();
            Err(t!(
                "project-unsupported-fps",
                fps = fps,
                supported = supported.join(", ")
            ))
        }
    }
}

impl From<FrameRate> for u32 {
    fn from(rate: FrameRate) -> u32 {
        rate.0
    }
}

/// Identifies a shot by the positions of its scene and itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShotId {
    pub scene: usize,
    pub shot: usize,
}

/// Identifies a take by its shot and its take number (DT2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TakeId {
    pub scene: usize,
    pub shot: usize,
    pub take: u32,
}

impl TakeId {
    pub fn shot_id(self) -> ShotId {
        ShotId {
            scene: self.scene,
            shot: self.shot,
        }
    }
}

/// Identifies a shot for as long as the project is open, even when shots are
/// reordered or renamed. Used for work that finishes later, such as a capture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ShotKey(u64);

impl ShotKey {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        ShotKey(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

impl ShotId {
    pub fn take(self, take: u32) -> TakeId {
        TakeId {
            scene: self.scene,
            shot: self.shot,
            take,
        }
    }
}

// Config file formats (P12).

#[derive(Serialize, Deserialize)]
struct ProjectConf {
    name: String,
    frame_rate: FrameRate,
    /// The file name of the imported film script in `script/` (DT12).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    script: Option<String>,
    /// The active take (W7), by one based scene and shot position.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    active: Option<ActiveConf>,
    /// The id the next light added gets. Light ids are never reused (LT2).
    #[serde(default = "first_number", skip_serializing_if = "is_first")]
    next_light: u32,
    /// The composition guides over camera images (CT4, AT20). As a TOML
    /// table.
    #[serde(default)]
    guides: Guides,
    /// The lights on the set (LT2). Last, as a TOML array of tables.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    lights: Vec<Light>,
}

#[derive(Serialize, Deserialize)]
struct ActiveConf {
    scene: usize,
    shot: usize,
    take: u32,
}

#[derive(Serialize, Deserialize)]
struct SceneConf {
    name: String,
    #[serde(default)]
    notes: String,
    /// Whether the scene is marked as done (DT14).
    #[serde(default, skip_serializing_if = "is_false")]
    done: bool,
    /// The script scene this scene was imported from (DT10). Last, as a TOML
    /// table.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    script: Option<ScriptLink>,
}

/// The scene of a film script that a project scene was imported from, so
/// importing a revised script updates the scene instead of adding it again
/// (DT10, DT11).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScriptLink {
    /// The scene heading as the script writes it, such as
    /// `INT. KITCHEN - NIGHT`.
    pub heading: String,
    /// The scene number the script gives it, if any, such as `12A`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct ShotConf {
    name: String,
    #[serde(default)]
    notes: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    chosen_take: Option<u32>,
    /// The number the next new take gets. Take numbers are never reused.
    #[serde(default = "first_number")]
    next_take: u32,
    /// The number the next test shot gets. Image numbers are never reused
    /// (P5).
    #[serde(default = "first_number")]
    next_test: u32,
    /// Camera settings applied whenever a take of this shot is active (CT7).
    #[serde(default, skip_serializing_if = "CameraSettings::is_empty")]
    camera: CameraSettings,
    /// The shot's plan, frame by frame (AT23). As a TOML table.
    #[serde(default, skip_serializing_if = "XSheet::is_empty")]
    xsheet: XSheet,
    /// The shot's audio and reference video (AU1). Last, as a TOML table.
    #[serde(default, skip_serializing_if = "ShotAudio::is_empty")]
    audio: ShotAudio,
}

fn first_number() -> u32 {
    1
}

fn is_first(number: &u32) -> bool {
    *number == first_number()
}

fn is_false(value: &bool) -> bool {
    !value
}

/// The config file beside a test shot (P15).
#[derive(Serialize, Deserialize)]
struct TestConf {
    /// The camera settings the test shot was taken with.
    #[serde(default)]
    camera: CameraSettings,
}

#[derive(Serialize, Deserialize)]
struct TakeConf {
    #[serde(default)]
    notes: String,
    /// The number the next captured frame gets. Image numbers are never
    /// reused (P5).
    #[serde(default = "first_number")]
    next_frame: u32,
    /// Image numbers in playback order. A held frame repeats an image number
    /// (AT10).
    #[serde(default)]
    frames: Vec<u32>,
}

pub struct Scene {
    dir: String,
    name: String,
    notes: String,
    done: bool,
    script: Option<ScriptLink>,
    shots: Vec<Shot>,
}

impl Scene {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn notes(&self) -> &str {
        &self.notes
    }

    pub fn shots(&self) -> &[Shot] {
        &self.shots
    }

    /// The script scene this scene was imported from (DT10).
    pub fn script(&self) -> Option<&ScriptLink> {
        self.script.as_ref()
    }

    /// Whether the scene is marked as done (DT14).
    pub fn done(&self) -> bool {
        self.done
    }

    /// Whether the scene can be marked as done: it has shots, and every one
    /// has a chosen take (DT14).
    pub fn complete(&self) -> bool {
        !self.shots.is_empty() && self.shots.iter().all(|s| s.chosen_take.is_some())
    }

    /// How many frames the chosen takes of the scene's shots hold, holds
    /// included (DT14, DT15).
    pub fn chosen_frames(&self) -> usize {
        self.shots
            .iter()
            .filter_map(|shot| shot.take(shot.chosen_take?))
            .map(|take| take.frames.len())
            .sum()
    }

    fn conf(&self) -> SceneConf {
        SceneConf {
            name: self.name.clone(),
            notes: self.notes.clone(),
            done: self.done,
            script: self.script.clone(),
        }
    }
}

pub struct Shot {
    key: ShotKey,
    dir: String,
    name: String,
    notes: String,
    chosen_take: Option<u32>,
    next_take: u32,
    next_test: u32,
    camera: CameraSettings,
    xsheet: XSheet,
    audio: ShotAudio,
    /// Reference drawings over the Animation tab's viewer (AT29), saved
    /// in `drawings.conf` rather than `shot.conf`.
    drawings: Drawings,
    /// How the lights look on each frame (LT6), saved in `lighting.conf`
    /// rather than `shot.conf`.
    lighting: ShotLighting,
    /// Test shots in capture order (CT5).
    tests: Vec<TestShot>,
    takes: Vec<Take>,
}

impl Shot {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn notes(&self) -> &str {
        &self.notes
    }

    pub fn takes(&self) -> &[Take] {
        &self.takes
    }

    pub fn take(&self, number: u32) -> Option<&Take> {
        self.takes.iter().find(|t| t.number == number)
    }

    /// The take export uses by default (DT6).
    pub fn chosen_take(&self) -> Option<u32> {
        self.chosen_take
    }

    pub fn key(&self) -> ShotKey {
        self.key
    }

    /// The camera settings saved for this shot (CT7).
    pub fn camera(&self) -> &CameraSettings {
        &self.camera
    }

    /// Test shots, oldest first (CT5).
    pub fn tests(&self) -> &[TestShot] {
        &self.tests
    }

    pub fn test(&self, number: u32) -> Option<&TestShot> {
        self.tests.iter().find(|t| t.number == number)
    }

    /// The shot's plan, frame by frame (AT23).
    pub fn xsheet(&self) -> &XSheet {
        &self.xsheet
    }

    /// The shot's audio files and reference video (AU1).
    pub fn audio(&self) -> &ShotAudio {
        &self.audio
    }

    /// The shot's reference drawings (AT29).
    pub fn drawings(&self) -> &Drawings {
        &self.drawings
    }

    /// How the project's lights look on each of the shot's frames (LT6).
    pub fn lighting(&self) -> &ShotLighting {
        &self.lighting
    }

    fn conf(&self) -> ShotConf {
        ShotConf {
            name: self.name.clone(),
            notes: self.notes.clone(),
            chosen_take: self.chosen_take,
            next_take: self.next_take,
            next_test: self.next_test,
            camera: self.camera.clone(),
            xsheet: self.xsheet.clone(),
            audio: self.audio.clone(),
        }
    }
}

/// A test shot of a shot (CT5, P15).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestShot {
    number: u32,
    camera: CameraSettings,
}

impl TestShot {
    pub fn number(&self) -> u32 {
        self.number
    }

    /// The camera settings the test shot was taken with.
    pub fn camera(&self) -> &CameraSettings {
        &self.camera
    }
}

pub struct Take {
    number: u32,
    notes: String,
    frames: Vec<u32>,
    next_frame: u32,
    /// The captured images in the take's folders, by number (P5).
    images: BTreeMap<u32, StoredImage>,
}

/// Which files a captured image has besides its high resolution preview
/// (P14).
#[derive(Debug, Clone, PartialEq, Eq)]
struct StoredImage {
    low_res: bool,
    /// The final image's extension, such as `cr3` or `jpg`.
    full: Option<String>,
}

impl StoredImage {
    /// The image's files, relative to its take.
    fn files(&self, number: u32) -> Vec<PathBuf> {
        let mut files = vec![Path::new(HIGH_RES_DIR).join(image_name(number, "jpg"))];
        if self.low_res {
            files.push(Path::new(LOW_RES_DIR).join(image_name(number, "jpg")));
        }
        if let Some(extension) = &self.full {
            files.push(Path::new(FULL_RES_DIR).join(image_name(number, extension)));
        }
        files
    }
}

/// Which preview of a captured frame to show (P14).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Preview {
    /// The live view frame grabbed at the moment of capture.
    Low,
    /// The JPEG of about 2K.
    High,
}

/// A captured image that a frame edit moved to the trash, so the edit can be
/// undone (P8, AT11).
#[derive(Debug)]
pub struct TrashedImage {
    number: u32,
    stored: StoredImage,
    /// Each file relative to its take, and where it is in the trash.
    files: Vec<(PathBuf, PathBuf)>,
}

/// An audio file or reference video that a change to a shot's audio moved
/// to the trash, so the change can be undone (P8, AU14).
#[derive(Debug)]
pub struct TrashedAudio {
    /// Where it was, relative to the project.
    relative: PathBuf,
    /// Where it is in the trash.
    trashed: PathBuf,
}

/// A capture whose images the writer is writing.
enum Pending {
    Frame {
        shot: ShotKey,
        take: u32,
        number: u32,
        /// Where the frame goes in the take (AT13).
        at: usize,
        stored: StoredImage,
    },
    Test {
        shot: ShotKey,
        number: u32,
        camera: CameraSettings,
    },
}

/// A capture that is written, or failed to be, reported by
/// [`Project::poll_saved`].
#[derive(Debug)]
pub enum Saved {
    /// A frame joined its take at `at`, changing its frames from `before` to
    /// `after`.
    Frame {
        shot: ShotKey,
        take: u32,
        at: usize,
        before: Vec<u32>,
        after: Vec<u32>,
    },
    /// A frame could not be saved. Its take is unchanged (C7).
    FrameFailed(Error),
    /// A test shot joined its shot.
    Test { shot: ShotKey, number: u32 },
    /// A test shot could not be saved.
    TestFailed(Error),
}

impl Take {
    pub fn number(&self) -> u32 {
        self.number
    }

    pub fn notes(&self) -> &str {
        &self.notes
    }

    /// Image numbers in playback order, holds included.
    pub fn frames(&self) -> &[u32] {
        &self.frames
    }

    /// The image number the next frame captured into the take gets (P5).
    pub fn next_frame(&self) -> u32 {
        self.next_frame
    }

    fn conf(&self) -> TakeConf {
        TakeConf {
            notes: self.notes.clone(),
            next_frame: self.next_frame,
            frames: self.frames.clone(),
        }
    }
}

pub struct Project {
    /// Writes captured images in the background (AT12). Declared first so
    /// that, when the project is dropped, its writes finish before the lock
    /// is released (P10).
    writer: Writer,
    /// Captures handed to the writer, oldest first.
    pending: VecDeque<Pending>,
    /// Captures done since [`Project::poll_saved`] last reported them.
    saved: Vec<Saved>,
    /// Called when the writer finishes a capture.
    wake: Option<Waker>,
    /// Held for as long as the project is open (P10). The operating system
    /// releases the lock when the file is dropped or the process exits.
    _lock: File,
    root: PathBuf,
    name: String,
    frame_rate: FrameRate,
    /// The file name of the imported film script in `script/` (DT12).
    script: Option<String>,
    guides: Guides,
    /// The lights on the set (LT2).
    lights: Vec<Light>,
    /// The id the next light added gets (LT2).
    next_light: u32,
    scenes: Vec<Scene>,
    active: Option<TakeId>,
}

impl Project {
    /// Creates an empty project in `root`, which may already exist but must
    /// not already hold a project.
    pub fn create(root: &Path, name: &str, frame_rate: FrameRate) -> Result<Self> {
        let name = clean_name(name)?;
        let conf_path = root.join(PROJECT_CONF);
        if conf_path.exists() {
            return Err(Error::Invalid(t!(
                "project-exists",
                path = root.display().to_string()
            )));
        }
        disk::create_dir(root)?;
        let project = Project {
            writer: Writer::default(),
            pending: VecDeque::new(),
            saved: Vec::new(),
            wake: None,
            _lock: lock(root)?,
            root: root.to_owned(),
            name,
            frame_rate,
            script: None,
            guides: Guides::default(),
            lights: Vec::new(),
            next_light: 1,
            scenes: Vec::new(),
            active: None,
        };
        project.save_project_conf()?;
        Ok(project)
    }

    /// Whether `root` holds a project.
    pub fn exists(root: &Path) -> bool {
        root.join(PROJECT_CONF).is_file()
    }

    /// Opens the project in `root`. Directory names that do not match their
    /// position and name (P13), for example after a crash part way through a
    /// reorder, are corrected.
    pub fn open(root: &Path) -> Result<Self> {
        let lock = lock(root)?;
        let conf: ProjectConf = disk::read_config(&root.join(PROJECT_CONF))?;
        let mut scenes = Vec::new();
        for dir in disk::level_dirs(root, SCENE_CONF)? {
            scenes.push(load_scene(&root.join(&dir), dir)?);
        }
        let mut project = Project {
            writer: Writer::default(),
            pending: VecDeque::new(),
            saved: Vec::new(),
            wake: None,
            _lock: lock,
            root: root.to_owned(),
            name: conf.name,
            frame_rate: conf.frame_rate,
            script: conf.script,
            guides: Guides {
                shade: conf.guides.shade.clamp(0.0, 1.0),
                ..conf.guides
            },
            next_light: conf
                .next_light
                .max(conf.lights.iter().map(|l| l.id + 1).max().unwrap_or(1)),
            lights: tidy_lights(conf.lights),
            scenes,
            active: None,
        };
        // Keys of lights the project no longer has are left out (LT2).
        let lights: BTreeSet<u32> = project.lights.iter().map(|l| l.id).collect();
        for shot in project.scenes.iter_mut().flat_map(|s| s.shots.iter_mut()) {
            shot.lighting.retain_lights(|id| lights.contains(&id));
        }
        project.active = conf.active.and_then(|a| {
            let id = TakeId {
                scene: a.scene.checked_sub(1)?,
                shot: a.shot.checked_sub(1)?,
                take: a.take,
            };
            project.take(id).map(|_| id)
        });
        disk::finish_discards(root);
        project.sync_scene_dirs()?;
        for scene in 0..project.scenes.len() {
            project.sync_shot_dirs(scene)?;
        }
        Ok(project)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// Renames the project (F20). Only the name shown in the program changes;
    /// the project directory keeps its name.
    pub fn set_name(&mut self, name: &str) -> Result<()> {
        let name = clean_name(name)?;
        if name == self.name {
            return Ok(());
        }
        let previous = std::mem::replace(&mut self.name, name);
        if let Err(e) = self.save_project_conf() {
            self.name = previous;
            return Err(e);
        }
        Ok(())
    }

    pub fn frame_rate(&self) -> FrameRate {
        self.frame_rate
    }

    /// Changes the project frame rate (P3, F20). Captured frames are left as
    /// they are; only how fast they play changes.
    pub fn set_frame_rate(&mut self, frame_rate: FrameRate) -> Result<()> {
        if frame_rate == self.frame_rate {
            return Ok(());
        }
        let previous = self.frame_rate;
        self.frame_rate = frame_rate;
        if let Err(e) = self.save_project_conf() {
            self.frame_rate = previous;
            return Err(e);
        }
        Ok(())
    }

    /// The composition guides shown over camera images, shared by the
    /// Cinematography and Animation tabs (CT4, AT20).
    pub fn guides(&self) -> Guides {
        self.guides
    }

    pub fn set_guides(&mut self, guides: Guides) -> Result<()> {
        let guides = Guides {
            shade: guides.shade.clamp(0.0, 1.0),
            ..guides
        };
        if guides == self.guides {
            return Ok(());
        }
        let previous = self.guides;
        self.guides = guides;
        if let Err(e) = self.save_project_conf() {
            self.guides = previous;
            return Err(e);
        }
        Ok(())
    }

    /// The copy of the film script last imported (DT12), if there is one.
    /// The file may be missing if it was removed outside Brick.
    pub fn script_path(&self) -> Option<PathBuf> {
        Some(self.root.join(SCRIPT_DIR).join(self.script.as_ref()?))
    }

    /// Whether the copy of the film script the project keeps is named
    /// `name` and holds `contents` (DT12).
    pub fn has_script(&self, name: &str, contents: &[u8]) -> bool {
        let name = Path::new(name).file_name().and_then(|n| n.to_str());
        self.script
            .as_deref()
            .is_some_and(|kept| Some(kept) == name)
            && self
                .script_path()
                .is_some_and(|path| std::fs::read(path).is_ok_and(|kept| kept == contents))
    }

    /// Keeps a copy of an imported film script in `script/`, named `name`
    /// (DT12). The copy it replaces, and anything else in `script/`, goes to
    /// the trash (P8). A script the same as the copy is left as it is.
    pub fn set_script(&mut self, name: &str, contents: &[u8]) -> Result<()> {
        let name = Path::new(name)
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|n| !n.starts_with('.'))
            .ok_or_else(|| Error::Invalid(t!("project-bad-script-name", name = name)))?
            .to_owned();
        if self.has_script(&name, contents) {
            return Ok(());
        }
        let dir = self.root.join(SCRIPT_DIR);
        let path = dir.join(&name);
        let earlier: Vec<PathBuf> = match std::fs::read_dir(&dir) {
            Ok(entries) => entries
                .flatten()
                .map(|e| Path::new(SCRIPT_DIR).join(e.file_name()))
                .collect(),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(Error::io(&dir, e)),
        };
        if !earlier.is_empty() {
            disk::move_all_to_trash(&self.root, &earlier)?;
        }
        disk::create_dir(&dir)?;
        disk::write_file(&path, contents)?;
        let previous = self.script.replace(name);
        if let Err(e) = self.save_project_conf() {
            self.script = previous;
            return Err(e);
        }
        Ok(())
    }

    /// What the project trash holds (P8).
    pub fn trash_usage(&self) -> Result<Usage> {
        disk::usage(&self.root.join(disk::TRASH_DIR))
    }

    /// Permanently deletes everything in the project trash (P8). The caller
    /// must have the user's confirmation (R3). Frame edits that put images
    /// in the trash can no longer be undone afterward.
    pub fn empty_trash(&mut self) -> Result<()> {
        disk::discard(&self.root, disk::TRASH_DIR)
    }

    /// What the generated data in `.cache/` takes up (P9).
    pub fn cache_usage(&self) -> Result<Usage> {
        disk::usage(&self.root.join(CACHE_DIR))
    }

    /// Deletes the generated data in `.cache/`, which is rebuilt on demand
    /// (P9).
    pub fn clear_cache(&mut self) -> Result<()> {
        disk::discard(&self.root, CACHE_DIR)
    }

    pub fn scenes(&self) -> &[Scene] {
        &self.scenes
    }

    pub fn scene(&self, scene: usize) -> Option<&Scene> {
        self.scenes.get(scene)
    }

    pub fn shot(&self, id: ShotId) -> Option<&Shot> {
        self.scenes.get(id.scene)?.shots.get(id.shot)
    }

    pub fn take(&self, id: TakeId) -> Option<&Take> {
        self.shot(id.shot_id())?.take(id.take)
    }

    /// The take that capture and playback work on (W7).
    pub fn active(&self) -> Option<TakeId> {
        self.active
    }

    /// The low resolution preview of the first frame of a take, used as its
    /// thumbnail (DT5).
    pub fn take_thumbnail(&self, id: TakeId) -> Option<PathBuf> {
        let image = *self.take(id)?.frames.first()?;
        Some(self.frame_path(id, image, Preview::Low))
    }

    /// Where a captured frame's preview is stored (P14). A frame without a
    /// low resolution preview uses its high resolution one for both.
    pub fn frame_path(&self, id: TakeId, number: u32, preview: Preview) -> PathBuf {
        let low_res = self
            .take(id)
            .and_then(|take| take.images.get(&number))
            .is_some_and(|image| image.low_res);
        let dir = if preview == Preview::Low && low_res {
            LOW_RES_DIR
        } else {
            HIGH_RES_DIR
        };
        self.take_path(id).join(dir).join(image_name(number, "jpg"))
    }

    /// Where a captured frame's final image is stored, if it has one (P14).
    pub fn full_path(&self, id: TakeId, number: u32) -> Option<PathBuf> {
        let extension = self.take(id)?.images.get(&number)?.full.as_ref()?;
        Some(
            self.take_path(id)
                .join(FULL_RES_DIR)
                .join(image_name(number, extension)),
        )
    }

    // Scenes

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

    fn add_scene_with(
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
        disk::write_config(&path.join(SCENE_CONF), &scene.conf())?;
        self.scenes.push(scene);
        Ok(index)
    }

    pub fn rename_scene(&mut self, scene: usize, name: &str) -> Result<()> {
        let name = clean_name(name)?;
        let path = self.scene_path(scene);
        let entry = self.scene_mut(scene)?;
        let mut conf = entry.conf();
        conf.name = name.clone();
        disk::write_config(&path.join(SCENE_CONF), &conf)?;
        entry.name = name;
        self.sync_scene_dirs()
    }

    pub fn set_scene_notes(&mut self, scene: usize, notes: &str) -> Result<()> {
        let path = self.scene_path(scene);
        let entry = self.scene_mut(scene)?;
        let mut conf = entry.conf();
        conf.notes = notes.to_owned();
        disk::write_config(&path.join(SCENE_CONF), &conf)?;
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
        disk::write_config(&path.join(SCENE_CONF), &conf)?;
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
        disk::write_config(&path.join(SCENE_CONF), &conf)?;
        entry.done = done;
        Ok(())
    }

    /// Marks a done scene as not done once a shot of it has no chosen take
    /// (DT14).
    fn undo_incomplete(&mut self, scene: usize) -> Result<()> {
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
        let mut old: Vec<Option<Scene>> = self.scenes.drain(..).map(Some).collect();
        self.scenes = order.iter().filter_map(|&i| old[i].take()).collect();
        if let Some(active) = &mut self.active {
            active.scene = order
                .iter()
                .position(|&i| i == active.scene)
                .unwrap_or(active.scene);
        }
        self.sync_scene_dirs()?;
        self.save_project_conf()
    }

    /// Moves the scene at `from` so it ends up at position `to`.
    pub fn move_scene(&mut self, from: usize, to: usize) -> Result<()> {
        if from >= self.scenes.len() || to >= self.scenes.len() {
            return Err(Error::Invalid(t!("project-no-scene")));
        }
        let scene = self.scenes.remove(from);
        self.scenes.insert(to, scene);
        if let Some(active) = &mut self.active {
            active.scene = moved_index(active.scene, from, to);
        }
        self.sync_scene_dirs()?;
        self.save_project_conf()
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
        self.sync_scene_dirs()?;
        self.save_project_conf()
    }

    // Shots

    /// Appends a shot to a scene and returns its id.
    pub fn add_shot(&mut self, scene: usize, name: &str) -> Result<ShotId> {
        let name = clean_name(name)?;
        let scene_path = self.scene_path(scene);
        let entry = self.scene_mut(scene)?;
        let index = entry.shots.len();
        let shot = Shot {
            key: ShotKey::new(),
            dir: disk::level_dir_name(index + 1, &name),
            name,
            notes: String::new(),
            chosen_take: None,
            next_take: 1,
            next_test: 1,
            camera: CameraSettings::default(),
            xsheet: XSheet::default(),
            audio: ShotAudio::default(),
            drawings: Drawings::default(),
            lighting: ShotLighting::default(),
            tests: Vec::new(),
            takes: Vec::new(),
        };
        let path = scene_path.join(&shot.dir);
        disk::create_dir(&path)?;
        disk::write_config(&path.join(SHOT_CONF), &shot.conf())?;
        entry.shots.push(shot);
        self.undo_incomplete(scene)?;
        Ok(ShotId { scene, shot: index })
    }

    pub fn rename_shot(&mut self, id: ShotId, name: &str) -> Result<()> {
        let name = clean_name(name)?;
        self.update_shot(id, |shot| shot.name = name)?;
        self.sync_shot_dirs(id.scene)
    }

    pub fn set_shot_notes(&mut self, id: ShotId, notes: &str) -> Result<()> {
        self.update_shot(id, |shot| shot.notes = notes.to_owned())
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

    /// Writes `text` in a cell of a shot's X-sheet, on the row at timeline
    /// position `index` (AT23, AT25).
    #[cfg(test)]
    pub fn set_xsheet_cell(
        &mut self,
        id: ShotId,
        index: usize,
        column: impl Into<ColumnId>,
        text: &str,
    ) -> Result<()> {
        let mut xsheet = self.shot(id).map(|s| s.xsheet.clone()).unwrap_or_default();
        xsheet.set_cell(index, column, text);
        self.set_xsheet(id, xsheet)
    }

    /// Gives a column of a shot's X-sheet `title`, or its default when
    /// empty (AT27).
    #[cfg(test)]
    pub fn set_xsheet_title(
        &mut self,
        id: ShotId,
        column: impl Into<ColumnId>,
        title: &str,
    ) -> Result<()> {
        let mut xsheet = self.shot(id).map(|s| s.xsheet.clone()).unwrap_or_default();
        xsheet.set_title(column, title);
        self.set_xsheet(id, xsheet)
    }

    /// Sets the planned length of a shot's X-sheet, in frames (AT23).
    #[cfg(test)]
    pub fn set_xsheet_length(&mut self, id: ShotId, length: u32) -> Result<()> {
        let mut xsheet = self.shot(id).map(|s| s.xsheet.clone()).unwrap_or_default();
        xsheet.set_length(length);
        self.set_xsheet(id, xsheet)
    }

    /// Gives a shot `xsheet` in place of the one it has, as a change to it
    /// is made or undone (AT40-AT44).
    pub fn set_xsheet(&mut self, id: ShotId, xsheet: XSheet) -> Result<()> {
        if self.shot(id).is_some_and(|shot| shot.xsheet == xsheet) {
            return Ok(());
        }
        self.update_shot(id, |shot| shot.xsheet = xsheet)
    }

    /// Saves a shot's reference drawings in its `drawings.conf`, which is
    /// removed when there are none (AT29, P12).
    pub fn set_drawings(&mut self, id: ShotId, drawings: Drawings) -> Result<()> {
        let Some(shot) = self.shot(id) else {
            return Err(Error::Invalid(t!("project-no-shot")));
        };
        if shot.drawings == drawings {
            return Ok(());
        }
        let path = self.root.join(self.shot_relative(id)).join(DRAWINGS_CONF);
        if drawings.is_empty() {
            match std::fs::remove_file(&path) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(Error::io(&path, e)),
                _ => {}
            }
        } else {
            disk::write_config(&path, &drawings)?;
        }
        self.scenes[id.scene].shots[id.shot].drawings = drawings;
        Ok(())
    }

    // Lighting (LT1-LT7)

    /// The lights on the set, in the order they were added (LT2).
    pub fn lights(&self) -> &[Light] {
        &self.lights
    }

    pub fn light(&self, id: u32) -> Option<&Light> {
        self.lights.iter().find(|light| light.id == id)
    }

    /// Adds a light to the project, giving it the next id (LT2). Returns
    /// its id.
    pub fn add_light(&mut self, mut light: Light) -> Result<u32> {
        light.name = clean_name(&light.name)?;
        light.id = self.next_light;
        self.lights.push(light);
        self.next_light += 1;
        if let Err(e) = self.save_project_conf() {
            self.lights.pop();
            self.next_light -= 1;
            return Err(e);
        }
        Ok(self.next_light - 1)
    }

    /// Changes a light's name, how it is reached, or how it looks without
    /// keys (LT2).
    pub fn set_light(&mut self, mut light: Light) -> Result<()> {
        light.name = clean_name(&light.name)?;
        let Some(index) = self.lights.iter().position(|l| l.id == light.id) else {
            return Err(Error::Invalid(t!("project-no-light")));
        };
        if self.lights[index] == light {
            return Ok(());
        }
        let previous = std::mem::replace(&mut self.lights[index], light);
        if let Err(e) = self.save_project_conf() {
            self.lights[index] = previous;
            return Err(e);
        }
        Ok(())
    }

    /// Takes a light off the set, with its keys in every shot (LT2).
    pub fn remove_light(&mut self, id: u32) -> Result<()> {
        let Some(index) = self.lights.iter().position(|l| l.id == id) else {
            return Ok(());
        };
        // The keys go first, so a light is never left with keys it lost
        // only in part.
        let shots: Vec<ShotId> = self
            .scenes
            .iter()
            .enumerate()
            .flat_map(|(scene, s)| {
                s.shots
                    .iter()
                    .enumerate()
                    .filter(|(_, shot)| !shot.lighting.keys(id).is_empty())
                    .map(move |(shot, _)| ShotId { scene, shot })
            })
            .collect();
        for shot in shots {
            let Some(mut lighting) = self.shot(shot).map(|s| s.lighting.clone()) else {
                continue;
            };
            lighting.retain_lights(|light| light != id);
            self.set_lighting(shot, lighting)?;
        }
        let light = self.lights.remove(index);
        if let Err(e) = self.save_project_conf() {
            self.lights.insert(index, light);
            return Err(e);
        }
        Ok(())
    }

    /// Saves a shot's lighting keys in its `lighting.conf`, which is removed
    /// when there are none (LT6, P12).
    pub fn set_lighting(&mut self, id: ShotId, mut lighting: ShotLighting) -> Result<()> {
        let Some(shot) = self.shot(id) else {
            return Err(Error::Invalid(t!("project-no-shot")));
        };
        lighting.tidy();
        if shot.lighting == lighting {
            return Ok(());
        }
        let path = self.root.join(self.shot_relative(id)).join(LIGHTING_CONF);
        if lighting.is_empty() {
            match std::fs::remove_file(&path) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(Error::io(&path, e)),
                _ => {}
            }
        } else {
            disk::write_config(&path, &lighting)?;
        }
        self.scenes[id.scene].shots[id.shot].lighting = lighting;
        Ok(())
    }

    // Audio (AU1-AU6)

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
            dir.join(n).exists() || shot.audio.clip(n).is_some()
        });
        let mut audio = shot.audio.clone();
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
        Ok(file)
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
        let relative = self.shot_relative(id).join(AUDIO_DIR).join(file);
        self.set_audio_trashing(id, audio, &relative)
    }

    /// Makes the video `staged`, copied into the import folder, a shot's
    /// reference video, starting on its first frame with its audio heard
    /// (AU4, AU5). It is kept in the shot's `reference/` folder as `name`.
    /// The video it replaces, and anything else in the folder, goes to the
    /// trash (P8).
    pub fn set_reference(&mut self, id: ShotId, staged: &Path, name: &str) -> Result<()> {
        let mut audio = self.shot_audio(id)?;
        let name = kept_name(name)?;
        let relative_dir = self.shot_relative(id).join(REFERENCE_DIR);
        let dir = self.root.join(&relative_dir);
        let earlier: Vec<PathBuf> = match std::fs::read_dir(&dir) {
            Ok(entries) => entries
                .flatten()
                .map(|e| relative_dir.join(e.file_name()))
                .collect(),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(Error::io(&dir, e)),
        };
        if !earlier.is_empty() {
            disk::move_all_to_trash(&self.root, &earlier)?;
        }
        disk::create_dir(&dir)?;
        disk::rename(staged, &dir.join(&name))?;
        audio.reference = Some(Reference {
            file: name,
            frame: 1,
            audio: true,
            volume: DEFAULT_VOLUME,
        });
        self.set_audio(id, audio)
    }

    /// Changes where a shot's reference video starts, whether its audio is
    /// heard, and how loud (AU4-AU6). Its file stays the same.
    pub fn set_reference_settings(&mut self, id: ShotId, settings: Reference) -> Result<()> {
        let mut audio = self.shot_audio(id)?;
        let reference = audio
            .reference
            .as_mut()
            .ok_or_else(|| Error::Invalid(t!("project-no-audio")))?;
        *reference = Reference {
            file: reference.file.clone(),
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
        let relative = self
            .shot_relative(id)
            .join(REFERENCE_DIR)
            .join(&reference.file);
        self.set_audio_trashing(id, audio, &relative)
    }

    fn shot_audio(&self, id: ShotId) -> Result<ShotAudio> {
        self.shot(id)
            .map(|shot| shot.audio.clone())
            .ok_or_else(|| Error::Invalid(t!("project-no-shot")))
    }

    fn set_audio(&mut self, id: ShotId, audio: ShotAudio) -> Result<()> {
        if self.shot(id).is_some_and(|shot| shot.audio == audio) {
            return Ok(());
        }
        self.update_shot(id, |shot| shot.audio = audio)
    }

    /// Saves `audio`, which no longer has the file at `relative`, and moves
    /// the file to the trash (P8), returning it. A file already gone is no
    /// matter.
    fn set_audio_trashing(
        &mut self,
        id: ShotId,
        audio: ShotAudio,
        relative: &Path,
    ) -> Result<Vec<TrashedAudio>> {
        let trashed = self.trash_audio_files(vec![relative.to_owned()])?;
        if let Err(e) = self.set_audio(id, audio) {
            self.untrash_audio_files(&trashed);
            return Err(e);
        }
        Ok(trashed)
    }

    /// Sets a shot's audio to `audio`, as undoing or redoing a change on the
    /// Audio tab does (AU14). The files in `trashed` are brought back from
    /// the trash first, each taken out of it once it is back; on failure the
    /// rest stay in it. The files of sounds `audio` no longer has go to the
    /// trash and are returned, to be brought back in turn.
    pub fn restore_audio(
        &mut self,
        id: ShotId,
        audio: ShotAudio,
        trashed: &mut Vec<TrashedAudio>,
    ) -> Result<Vec<TrashedAudio>> {
        let current = self.shot_audio(id)?;
        while let Some(file) = trashed.last() {
            disk::restore_from_trash(&file.trashed, &self.root.join(&file.relative))?;
            trashed.pop();
        }
        let kept = self.audio_files(id, &audio);
        let gone = self
            .audio_files(id, &current)
            .into_iter()
            .filter(|file| !kept.contains(file))
            .collect();
        let removed = self.trash_audio_files(gone)?;
        if let Err(e) = self.set_audio(id, audio) {
            self.untrash_audio_files(&removed);
            return Err(e);
        }
        Ok(removed)
    }

    /// The files of a shot's sounds, relative to the project (P16).
    fn audio_files(&self, id: ShotId, audio: &ShotAudio) -> Vec<PathBuf> {
        let shot = self.shot_relative(id);
        let clips = audio
            .clips
            .iter()
            .map(|clip| shot.join(AUDIO_DIR).join(&clip.file));
        let reference = audio
            .reference
            .iter()
            .map(|reference| shot.join(REFERENCE_DIR).join(&reference.file));
        clips.chain(reference).collect()
    }

    /// Moves the files at `relative` that are there to the trash (P8).
    fn trash_audio_files(&self, mut relative: Vec<PathBuf>) -> Result<Vec<TrashedAudio>> {
        relative.retain(|file| self.root.join(file).exists());
        let moved = disk::move_all_to_trash(&self.root, &relative)?;
        Ok(relative
            .into_iter()
            .zip(moved)
            .map(|(relative, trashed)| TrashedAudio { relative, trashed })
            .collect())
    }

    /// Puts back files [`Project::trash_audio_files`] moved, after the
    /// change they were moved for failed.
    fn untrash_audio_files(&self, trashed: &[TrashedAudio]) {
        for file in trashed {
            let _ = disk::restore_from_trash(&file.trashed, &self.root.join(&file.relative));
        }
    }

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

    /// Moves a shot within its scene so it ends up at position `to`.
    pub fn move_shot(&mut self, id: ShotId, to: usize) -> Result<()> {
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
        self.sync_shot_dirs(id.scene)?;
        self.save_project_conf()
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
        self.sync_shot_dirs(scene)?;
        self.sync_shot_dirs(id.scene)?;
        self.save_project_conf()?;
        self.undo_incomplete(scene)?;
        self.undo_incomplete(id.scene)?;
        Ok(ShotId {
            scene,
            shot: position,
        })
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
        self.sync_shot_dirs(id.scene)?;
        self.save_project_conf()?;
        self.undo_incomplete(id.scene)
    }

    // Takes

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
    fn saved(&mut self, result: Result<()>) {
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
                Ok((at, before, after)) => {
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
                        before,
                        after,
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
    /// the take's frames before and after.
    fn insert_frame(
        &mut self,
        shot: ShotKey,
        take: u32,
        number: u32,
        at: usize,
        stored: StoredImage,
    ) -> Result<(usize, Vec<u32>, Vec<u32>)> {
        let id = self
            .find_shot(shot)
            .map(|s| s.take(take))
            .filter(|id| self.take(*id).is_some())
            .ok_or_else(|| Error::Invalid(t!("project-no-take")))?;
        let before = self.take(id).map_or_else(Vec::new, |t| t.frames.clone());
        let at = at.min(before.len());
        self.update_take(id, |take| {
            take.images.insert(number, stored);
            take.frames.insert(at, number);
        })?;
        let after = self.take(id).map_or_else(Vec::new, |t| t.frames.clone());
        Ok((at, before, after))
    }

    /// Adds a written test shot to its shot. Its number needs no saving:
    /// its files hold it (P5).
    fn insert_test(&mut self, shot: ShotKey, number: u32, camera: CameraSettings) -> Result<()> {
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
        if self.active == Some(id) {
            self.active = None;
            self.save_project_conf()?;
        }
        self.undo_incomplete(id.scene)
    }

    // Internals

    fn scene_mut(&mut self, scene: usize) -> Result<&mut Scene> {
        self.scenes
            .get_mut(scene)
            .ok_or_else(|| Error::Invalid(t!("project-no-scene")))
    }

    fn take_mut(&mut self, id: TakeId) -> Option<&mut Take> {
        self.scenes
            .get_mut(id.scene)?
            .shots
            .get_mut(id.shot)?
            .takes
            .iter_mut()
            .find(|t| t.number == id.take)
    }

    /// Applies `change` to a take after writing it to `take.conf`.
    fn update_take(&mut self, id: TakeId, change: impl FnOnce(&mut Take)) -> Result<()> {
        if self.take(id).is_none() {
            return Err(Error::Invalid(t!("project-no-take")));
        }
        let path = self.take_path(id).join(TAKE_CONF);
        let Some(take) = self.take_mut(id) else {
            return Err(Error::Invalid(t!("project-no-take")));
        };
        let old = (take.notes.clone(), take.next_frame, take.frames.clone());
        let images = take.images.clone();
        change(take);
        if let Err(e) = disk::write_config(&path, &take.conf()) {
            (take.notes, take.next_frame, take.frames) = old;
            take.images = images;
            return Err(e);
        }
        Ok(())
    }

    fn scene_path(&self, scene: usize) -> PathBuf {
        match self.scenes.get(scene) {
            Some(s) => self.root.join(&s.dir),
            None => self.root.clone(),
        }
    }

    fn shot_relative(&self, id: ShotId) -> PathBuf {
        let scene = &self.scenes[id.scene];
        Path::new(&scene.dir).join(&scene.shots[id.shot].dir)
    }

    fn take_path(&self, id: TakeId) -> PathBuf {
        self.root
            .join(self.shot_relative(id.shot_id()))
            .join(disk::take_dir_name(id.take))
    }

    /// Applies `change` to a shot after writing it to `shot.conf`.
    fn update_shot(&mut self, id: ShotId, change: impl FnOnce(&mut Shot)) -> Result<()> {
        if self.shot(id).is_none() {
            return Err(Error::Invalid(t!("project-no-shot")));
        }
        let path = self.root.join(self.shot_relative(id)).join(SHOT_CONF);
        let shot = &mut self.scenes[id.scene].shots[id.shot];
        let old = shot.conf();
        change(shot);
        if let Err(e) = disk::write_config(&path, &shot.conf()) {
            shot.name = old.name;
            shot.notes = old.notes;
            shot.chosen_take = old.chosen_take;
            shot.next_take = old.next_take;
            shot.next_test = old.next_test;
            shot.camera = old.camera;
            shot.xsheet = old.xsheet;
            shot.audio = old.audio;
            return Err(e);
        }
        Ok(())
    }

    fn save_project_conf(&self) -> Result<()> {
        let conf = ProjectConf {
            name: self.name.clone(),
            frame_rate: self.frame_rate,
            script: self.script.clone(),
            active: self.active.map(|a| ActiveConf {
                scene: a.scene + 1,
                shot: a.shot + 1,
                take: a.take,
            }),
            next_light: self.next_light,
            guides: self.guides,
            lights: self.lights.clone(),
        };
        disk::write_config(&self.root.join(PROJECT_CONF), &conf)
    }

    fn sync_scene_dirs(&mut self) -> Result<()> {
        // Captures are written to the directories as they are now.
        self.finish_saving();
        let wanted: Vec<String> = self
            .scenes
            .iter()
            .enumerate()
            .map(|(i, s)| disk::level_dir_name(i + 1, &s.name))
            .collect();
        let mut current: Vec<&mut String> = self.scenes.iter_mut().map(|s| &mut s.dir).collect();
        disk::sync_dir_names(&self.root, &mut current, &wanted)
    }

    fn sync_shot_dirs(&mut self, scene: usize) -> Result<()> {
        // Captures are written to the directories as they are now.
        self.finish_saving();
        let path = self.scene_path(scene);
        let scene = self.scene_mut(scene)?;
        let wanted: Vec<String> = scene
            .shots
            .iter()
            .enumerate()
            .map(|(i, s)| disk::level_dir_name(i + 1, &s.name))
            .collect();
        let mut current: Vec<&mut String> = scene.shots.iter_mut().map(|s| &mut s.dir).collect();
        disk::sync_dir_names(&path, &mut current, &wanted)
    }
}

/// Lights as a file edited by hand may leave them: each id once, with the
/// looks within those offered (LT2).
fn tidy_lights(lights: Vec<Light>) -> Vec<Light> {
    let mut tidied: Vec<Light> = Vec::new();
    for mut light in lights {
        if tidied.iter().any(|l| l.id == light.id) {
            continue;
        }
        light.rest = light.rest.map(Look::clamped);
        tidied.push(light);
    }
    tidied
}

fn load_scene(path: &Path, dir: String) -> Result<Scene> {
    let conf: SceneConf = disk::read_config(&path.join(SCENE_CONF))?;
    let mut shots = Vec::new();
    for shot_dir in disk::level_dirs(path, SHOT_CONF)? {
        shots.push(load_shot(&path.join(&shot_dir), shot_dir)?);
    }
    let mut scene = Scene {
        dir,
        name: conf.name,
        notes: conf.notes,
        done: conf.done,
        script: conf.script,
        shots,
    };
    // A chosen take removed outside Brick leaves the scene unfinished.
    scene.done &= scene.complete();
    Ok(scene)
}

fn load_shot(path: &Path, dir: String) -> Result<Shot> {
    let mut conf: ShotConf = disk::read_config(&path.join(SHOT_CONF))?;
    conf.xsheet.tidy();
    conf.audio.tidy();
    let drawings_path = path.join(DRAWINGS_CONF);
    let mut drawings: Drawings = if drawings_path.exists() {
        disk::read_config(&drawings_path)?
    } else {
        Drawings::default()
    };
    drawings.tidy();
    let lighting_path = path.join(LIGHTING_CONF);
    let mut lighting: ShotLighting = if lighting_path.exists() {
        disk::read_config(&lighting_path)?
    } else {
        ShotLighting::default()
    };
    lighting.tidy();
    let mut takes = Vec::new();
    for take_dir in disk::level_dirs(path, TAKE_CONF)? {
        let Some(number) = disk::dir_number(&take_dir) else {
            continue;
        };
        if take_dir != disk::take_dir_name(number) {
            continue;
        }
        let take_path = path.join(&take_dir);
        let take: TakeConf = disk::read_config(&take_path.join(TAKE_CONF))?;
        let images = load_images(&take_path)?;
        // A capture cut off part way through still holds its number (P5).
        let highest = images
            .keys()
            .chain(&take.frames)
            .copied()
            .chain(numbers_in(&take_path.join(FULL_RES_DIR))?)
            .chain(numbers_in(&take_path.join(LOW_RES_DIR))?)
            .max()
            .unwrap_or(0);
        takes.push(Take {
            number,
            notes: take.notes,
            frames: take.frames,
            next_frame: take.next_frame.max(highest + 1),
            images,
        });
    }
    let highest = takes.iter().map(|t| t.number).max().unwrap_or(0);
    let chosen_take = conf
        .chosen_take
        .filter(|n| takes.iter().any(|t| t.number == *n));
    let tests_dir = path.join(TESTS_DIR);
    let mut tests = Vec::new();
    for number in disk::image_numbers(&tests_dir, "jpg")? {
        let conf = tests_dir.join(image_name(number, TEST_CONF_EXTENSION));
        // A test shot without its config file, or with one that cannot be
        // read, still shows; it just has no settings to offer. Nothing saves
        // over the file, so reading it as empty loses nothing (P15).
        let camera = disk::read_config::<TestConf>(&conf)
            .map(|conf| conf.camera)
            .unwrap_or_default();
        tests.push(TestShot { number, camera });
    }
    // A test shot cut off part way through still holds its number (P5).
    let highest_test = numbers_in(&tests_dir)?
        .chain(numbers_in(&tests_dir.join(TEST_FULL_RES_DIR))?)
        .max()
        .unwrap_or(0);
    Ok(Shot {
        key: ShotKey::new(),
        dir,
        name: conf.name,
        notes: conf.notes,
        chosen_take,
        next_take: conf.next_take.max(highest + 1),
        next_test: conf.next_test.max(highest_test + 1),
        camera: conf.camera,
        xsheet: conf.xsheet,
        audio: conf.audio,
        drawings,
        lighting,
        tests,
        takes,
    })
}

/// The captured images in a take's folders (P14). An image counts as captured
/// once its high resolution preview exists.
fn load_images(take: &Path) -> Result<BTreeMap<u32, StoredImage>> {
    let mut images: BTreeMap<u32, StoredImage> =
        disk::image_numbers(&take.join(HIGH_RES_DIR), "jpg")?
            .into_iter()
            .map(|n| {
                let stored = StoredImage {
                    low_res: false,
                    full: None,
                };
                (n, stored)
            })
            .collect();
    for n in disk::image_numbers(&take.join(LOW_RES_DIR), "jpg")? {
        if let Some(image) = images.get_mut(&n) {
            image.low_res = true;
        }
    }
    for (n, extension) in disk::image_files(&take.join(FULL_RES_DIR))? {
        if let Some(image) = images.get_mut(&n) {
            image.full = Some(extension);
        }
    }
    Ok(images)
}

#[cfg(test)]
impl Project {
    /// [`Project::add_frame`], waiting for the frame to be written, and
    /// returning its number.
    pub fn add_frame_now(
        &mut self,
        id: TakeId,
        at: usize,
        capture: &Capture,
        preview: Option<&[u8]>,
    ) -> Result<u32> {
        let number = self
            .take(id)
            .ok_or_else(|| Error::Invalid(t!("project-no-take")))?
            .next_frame;
        self.add_frame(id, at, copy_capture(capture), preview.map(<[u8]>::to_vec))?;
        self.finish_saving();
        match self.saved.pop() {
            Some(Saved::Frame { .. }) => Ok(number),
            Some(Saved::FrameFailed(e)) => Err(e),
            other => panic!("unexpected {other:?}"),
        }
    }

    /// [`Project::add_test_shot`], waiting for the test shot to be written,
    /// and returning its number.
    pub fn add_test_shot_now(
        &mut self,
        id: ShotId,
        capture: &Capture,
        camera: &CameraSettings,
    ) -> Result<u32> {
        self.add_test_shot(id, copy_capture(capture), camera.clone())?;
        self.finish_saving();
        match self.saved.pop() {
            Some(Saved::Test { number, .. }) => Ok(number),
            Some(Saved::TestFailed(e)) => Err(e),
            other => panic!("unexpected {other:?}"),
        }
    }
}

#[cfg(test)]
fn copy_capture(capture: &Capture) -> Capture {
    Capture {
        full: crate::camera::Original {
            extension: capture.full.extension.clone(),
            data: capture.full.data.clone(),
        },
        high_res: capture.high_res.clone(),
    }
}

/// The name a file the user picked is kept under in the project: its own
/// name, which must not be hidden (DT12, AU2, AU4).
fn kept_name(name: &str) -> Result<String> {
    Path::new(name)
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| !n.starts_with('.'))
        .map(str::to_owned)
        .ok_or_else(|| Error::Invalid(t!("project-bad-file-name", name = name)))
}

/// The numbers of the captured images and their config files in `dir`
/// (P5).
fn numbers_in(dir: &Path) -> Result<impl Iterator<Item = u32>> {
    Ok(disk::image_files(dir)?
        .into_iter()
        .map(|(number, _)| number))
}

/// The file name of a captured image: a six digit number (P5).
fn image_name(number: u32, extension: &str) -> String {
    format!("{number:06}.{extension}")
}

/// Takes the lock that keeps a second instance from opening the project
/// (P10).
fn lock(root: &Path) -> Result<File> {
    let path = root.join(LOCK_FILE);
    let file = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .map_err(|e| Error::io(&path, e))?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => Err(Error::Invalid(t!(
            "project-already-open",
            path = root.display().to_string()
        ))),
        Err(TryLockError::Error(e)) => Err(Error::io(&path, e)),
    }
}

/// The directory name for a new project called `name`: the name with
/// characters that are not letters, digits, `-`, or `_` replaced by
/// underscores (P4).
pub fn project_dir_name(name: &str) -> String {
    name.trim()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// Trims a project, scene, or shot name and checks it can be used.
fn clean_name(name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(Error::Invalid(t!("project-name-empty")));
    }
    if name.chars().count() > MAX_NAME_LEN {
        return Err(Error::Invalid(t!(
            "project-name-too-long",
            max = MAX_NAME_LEN
        )));
    }
    Ok(name.to_owned())
}

/// Where the item at `index` ends up after the item at `from` moves to `to`.
fn moved_index(index: usize, from: usize, to: usize) -> usize {
    if index == from {
        to
    } else if from < index && index <= to {
        index - 1
    } else if to <= index && index < from {
        index + 1
    } else {
        index
    }
}

/// Where the item at `index` ends up after the item at `removed` is removed,
/// or `None` if it was the removed item.
fn removed_index(index: usize, removed: usize) -> Option<usize> {
    match index.cmp(&removed) {
        std::cmp::Ordering::Less => Some(index),
        std::cmp::Ordering::Equal => None,
        std::cmp::Ordering::Greater => Some(index - 1),
    }
}

#[cfg(test)]
mod tests;
