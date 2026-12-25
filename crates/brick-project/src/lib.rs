//! A project on disk: Project > Scene > Shot > Take > Frames (P1, P4).
//!
//! Every change made through [`Project`] is written to disk before the call
//! returns (P6), so the in-memory model always matches the project directory.
//! Captures are the exception: the writer saves the images and the frame
//! order in the background (AT12). A capture joins the project only after
//! those writes succeed (P7), when [`Project::poll_saved`] reports it.

#[macro_use]
extern crate brick_i18n;

mod audio;
mod backup;
mod copy;
pub mod disk;
mod dmx;
mod drawings;
pub mod folder_icon;
#[cfg(feature = "fuzzing")]
mod fuzz;
pub mod guides;
mod lighting;
mod moco;
mod mouths;
mod restore;
mod scenes;
mod takes;
mod writer;
mod xsheet;

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;
use std::fs::{File, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use brick_camera::{CameraSettings, Capture, Orientation, Setting};

use crate::guides::Guides;

pub use audio::{Clip, DEFAULT_VOLUME, MAX_VOLUME, Reference, ShotAudio};
pub use disk::Usage;
pub use dmx::{DmxConnection, DmxDevice};
pub use drawings::{
    Anchor, Drawing, Drawings, Ease, Kind, MAX_SPACES, MAX_WIDTH, MIN_WIDTH, Point, Rgb,
    TICK_SIZES, TickStyle, Ticks,
};
pub use lighting::{
    ADDRESSES, Abilities, Channel, Color, Entity, Fade, Fixture, KELVINS, Key, Light, Look,
    MAX_CHANNELS, MAX_INTENSITY, Output, Preset, ShotLighting, UNIVERSES, default_look, hsv_to_rgb,
    rgb_to_hsv,
};
pub use moco::{Axis, AxisKind, MOTORS, MocoKey, Motor, SETTLE_TIMES, STEPS, ShotMoco};
pub use mouths::{Character, LAST_MOUTH_FRAME, Mouth, MouthMark, next_character_id};
pub use restore::{Removed, RemovedKind, RemovedPreview};
pub use writer::Waker;
#[cfg(feature = "fuzzing")]
pub use xsheet::fuzz as fuzz_xsheet;
pub use xsheet::{Block, COLUMN_WIDTHS, Column, ColumnId, Tag, Titles, XSheet};

use disk::Recovered;
use writer::{Step, Writer};

/// The version of the project's files this Brick reads and writes (P20). Raise
/// it with any change an earlier Brick would lose or misread, a new field in
/// a config file included, since it leaves out what it does not know when it
/// saves.
const FORMAT: u32 = 3;
const PROJECT_CONF: &str = "project.conf";
const SCENE_CONF: &str = "scene.conf";
const SHOT_CONF: &str = "shot.conf";
/// A shot's reference drawings, beside its `shot.conf` (AT29, P12).
const DRAWINGS_CONF: &str = "drawings.conf";
/// Beside `shot.conf`, a shot's lighting keys (LT6, P12).
const LIGHTING_CONF: &str = "lighting.conf";
/// Beside `shot.conf`, a shot's MOCO keys (MC1, P12).
const MOCO_CONF: &str = "moco.conf";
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

pub use backup::{Verified, back_up};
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
                "io-error",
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

/// The one field of `project.conf` read before the rest, which a newer Brick
/// may write in a way this one cannot read (P20).
#[derive(Deserialize)]
struct FormatConf {
    #[serde(default = "first_number")]
    format: u32,
}

#[derive(Serialize, Deserialize)]
struct ProjectConf {
    /// The version of the project's files (P20). Projects made before it was
    /// kept are version 1.
    #[serde(default = "first_number")]
    format: u32,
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
    /// The id the next axis of the MOCO rig added gets. Axis ids are never
    /// reused (MC2).
    #[serde(default = "first_number", skip_serializing_if = "is_first")]
    next_axis: u32,
    /// The id the next DMX device added gets. Device ids are never reused
    /// (LT18).
    #[serde(default = "first_number", skip_serializing_if = "is_first")]
    next_dmx_device: u32,
    /// The DMX devices fixtures are reached through (LT18), as a TOML array
    /// of tables, as are the lists after it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    dmx_devices: Vec<DmxDevice>,
    /// The lights on the set (LT2).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    lights: Vec<Light>,
    /// The axes of the MOCO rig (MC2), as a TOML array of tables.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    axes: Vec<Axis>,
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
    /// How the camera is mounted for the shot (C19), once it has been
    /// used with a camera.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    orientation: Option<Orientation>,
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
    /// The images in the order whose previews were turned half a turn,
    /// as the camera was mounted upside down (C19).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    upside_down: Vec<u32>,
    /// The images in the order whose previews were mirrored (C19).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    mirrored: Vec<u32>,
}

impl TakeConf {
    /// A take's config file with the frame order `frames`, recording how
    /// each image in it was turned, by `orientation` (C19).
    fn new(take: &Take, frames: Vec<u32>, orientation: impl Fn(u32) -> Orientation) -> Self {
        let numbers: BTreeSet<u32> = frames.iter().copied().collect();
        let turned = |flip: fn(Orientation) -> bool| {
            numbers
                .iter()
                .copied()
                .filter(|&n| flip(orientation(n)))
                .collect()
        };
        Self {
            notes: take.notes.clone(),
            next_frame: take.next_frame,
            upside_down: turned(|o| o.upside_down),
            mirrored: turned(|o| o.mirrored),
            frames,
        }
    }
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
    // A replacement can reuse both the filename and all its settings.
    // Versions distinguish the bytes throughout this session.
    media_versions: BTreeMap<String, u64>,
    dir: String,
    name: String,
    notes: String,
    chosen_take: Option<u32>,
    next_take: u32,
    next_test: u32,
    camera: CameraSettings,
    orientation: Option<Orientation>,
    xsheet: XSheet,
    audio: ShotAudio,
    /// Reference drawings over the Animation tab's viewer (AT29), saved
    /// in `drawings.conf` rather than `shot.conf`.
    drawings: Drawings,
    /// How the lights look on each frame (LT6), saved in `lighting.conf`
    /// rather than `shot.conf`.
    lighting: ShotLighting,
    /// How the camera is moved and set on each frame (MC1), saved in
    /// `moco.conf` rather than `shot.conf`.
    moco: ShotMoco,
    /// Test shots in capture order (CT5).
    tests: Vec<TestShot>,
    takes: Vec<Take>,
}

impl Shot {
    pub fn media_version(&self, file: &str) -> u64 {
        self.media_versions.get(file).copied().unwrap_or(0)
    }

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

    /// How the camera is mounted for this shot (C19), or `None` before it
    /// has been used with a camera.
    pub fn orientation(&self) -> Option<Orientation> {
        self.orientation
    }

    /// Test shots, oldest first (CT5).
    pub fn tests(&self) -> &[TestShot] {
        &self.tests
    }

    /// The number the next test shot will be given (CT5).
    pub fn next_test(&self) -> u32 {
        self.next_test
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

    /// How the camera is moved and set on each of the shot's frames (MC1).
    pub fn moco(&self) -> &ShotMoco {
        &self.moco
    }

    fn conf(&self) -> ShotConf {
        ShotConf {
            name: self.name.clone(),
            notes: self.notes.clone(),
            chosen_take: self.chosen_take,
            next_take: self.next_take,
            next_test: self.next_test,
            camera: self.camera.clone(),
            orientation: self.orientation,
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
    order_version: u64,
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
    /// How the previews were turned; the final image is not (C19).
    orientation: Orientation,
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
    /// Where it was, relative to its shot, whose folder may be renamed or
    /// moved before the file is brought back.
    relative: PathBuf,
    /// Where it is in the trash.
    trashed: PathBuf,
}

/// A capture awaiting its turn or being written.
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
        /// Boxed, as it is much larger than the other variant.
        camera: Box<CameraSettings>,
    },
}

/// A capture that is written, or failed to be, reported by
/// [`Project::poll_saved`].
#[derive(Debug)]
pub enum Saved {
    /// One inserted image and the version of its take before insertion.
    Frame {
        shot: ShotKey,
        take: u32,
        at: usize,
        number: u32,
        previous: u64,
        version: u64,
    },
    /// A frame could not be saved. Its take is unchanged (C7).
    FrameFailed(Error),
    /// A test shot joined its shot.
    Test { shot: ShotKey, number: u32 },
    /// A test shot could not be saved.
    TestFailed(Error),
}

impl Take {
    /// Changes only when the frame order changes, including external
    /// edits that invalidate the animation tab's undo history.
    pub fn order_version(&self) -> u64 {
        self.order_version
    }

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

    /// How an image's previews were turned when it was captured, which its
    /// final image was not (C19).
    pub fn orientation(&self, number: u32) -> Orientation {
        self.images
            .get(&number)
            .map_or_else(Orientation::default, |image| image.orientation)
    }

    fn conf(&self) -> TakeConf {
        TakeConf::new(self, self.frames.clone(), |n| self.orientation(n))
    }
}

/// Distinguishes frame sequences even across projects opened in the same
/// session. Only the current value needs to match, never its ordering.
fn next_sequence_version() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

pub struct Project {
    /// Writes captured images in the background (AT12). Declared first so
    /// that, when the project is dropped, its writes finish before the lock
    /// is released (P10).
    writer: Writer,
    recovery_errors: Vec<Error>,
    /// Only one job at a time may snapshot the committed frame order.
    writing: Option<Pending>,
    pending: VecDeque<(Pending, Vec<Step>)>,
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
    /// The DMX devices fixtures are reached through (LT18).
    dmx_devices: Vec<DmxDevice>,
    /// The id the next DMX device added gets (LT18).
    next_dmx_device: u32,
    /// The axes of the MOCO rig (MC2).
    axes: Vec<Axis>,
    /// The id the next axis added gets (MC2).
    next_axis: u32,
    scenes: Vec<Scene>,
    /// Changes with the hierarchy, chosen takes, image paths and frame order.
    sequence_version: u64,
    active: Option<TakeId>,
}

impl Project {
    /// Creates an empty project in `root`, which may already exist but must
    /// not already hold a project.
    pub fn create(root: &Path, name: &str, frame_rate: FrameRate) -> Result<Self> {
        let name = clean_name(name)?;
        let conf_path = root.join(PROJECT_CONF);
        if conf_path.exists() || Self::exists(root) {
            return Err(Error::Invalid(t!(
                "project-exists",
                path = root.display().to_string()
            )));
        }
        disk::create_dir(root)?;
        let project = Project {
            writer: Writer::default(),
            recovery_errors: Vec::new(),
            writing: None,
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
            dmx_devices: Vec::new(),
            next_dmx_device: 1,
            axes: Vec::new(),
            next_axis: 1,
            scenes: Vec::new(),
            sequence_version: next_sequence_version(),
            active: None,
        };
        project.save_project_conf()?;
        Ok(project)
    }

    /// Whether `root` holds a project.
    pub fn exists(root: &Path) -> bool {
        disk::has_config(&root.join(PROJECT_CONF))
    }

    /// Opens the project in `root`. Directory names that do not match their
    /// position and name (P13), for example after a crash part way through a
    /// reorder, are corrected. A project saved by a newer Brick than this one
    /// understands is refused, unchanged (P20).
    pub fn open(root: &Path) -> Result<Self> {
        let lock = lock(root)?;
        let conf_path = root.join(PROJECT_CONF);
        let FormatConf { format } = disk::peek_config(&conf_path)?;
        if format > FORMAT {
            return Err(Error::Invalid(t!("project-newer")));
        }
        let mut repairs = Vec::new();
        let conf: ProjectConf = match disk::recover_config(&conf_path)? {
            Recovered::Good(conf) => conf,
            Recovered::Restored(conf, note) => {
                repairs.push(Error::Invalid(note));
                conf
            }
            // How fast the film plays cannot be guessed.
            Recovered::Lost(e) => return Err(e),
        };
        let mut scenes = Vec::new();
        for dir in disk::level_dirs(root, SCENE_CONF, holds_shots)? {
            scenes.push(load_scene(&root.join(&dir), dir, &mut repairs)?);
        }
        let mut project = Project {
            writer: Writer::default(),
            recovery_errors: repairs,
            writing: None,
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
            next_light: conf.next_light.max(
                conf.lights
                    .iter()
                    .map(|l| l.id.saturating_add(1))
                    .max()
                    .unwrap_or(1),
            ),
            // Past the devices fixtures are on too, some of which may be gone.
            next_dmx_device: conf.next_dmx_device.max(
                conf.dmx_devices
                    .iter()
                    .map(|device| device.id)
                    .chain(conf.lights.iter().filter_map(|light| match &light.output {
                        Output::Dmx(fixture) => fixture.device,
                        Output::HomeAssistant(_) => None,
                    }))
                    .max()
                    .map_or(1, |id| id.saturating_add(1)),
            ),
            dmx_devices: dmx::tidy_devices(conf.dmx_devices),
            lights: tidy_lights(conf.lights),
            next_axis: conf.next_axis.max(
                conf.axes
                    .iter()
                    .map(|a| a.id.saturating_add(1))
                    .max()
                    .unwrap_or(1),
            ),
            axes: moco::tidy_axes(conf.axes),
            scenes,
            sequence_version: next_sequence_version(),
            active: None,
        };
        // Keys of lights the project no longer has are left out (LT2).
        let lights: BTreeSet<u32> = project.lights.iter().map(|l| l.id).collect();
        // And of axes it no longer has (MC2).
        let axes: BTreeSet<u32> = project.axes.iter().map(|a| a.id).collect();
        for shot in project.scenes.iter_mut().flat_map(|s| s.shots.iter_mut()) {
            shot.lighting.retain_lights(|id| lights.contains(&id));
            shot.moco.retain_axes(|id| axes.contains(&id));
            // Each key within its own axis's range (MC4).
            for track in &mut shot.moco.tracks {
                if let Some(axis) = project.axes.iter().find(|a| a.id == track.axis) {
                    for key in &mut track.keys {
                        key.value = axis.clamp(key.value);
                    }
                }
            }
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
        // Configs have loaded. If a repair is blocked, the exact on-disk
        // paths are still known and the project can be used (R13).
        if let Err(e) = project.sync_scene_dirs() {
            project.recovery_errors.push(e);
        }
        for scene in 0..project.scenes.len() {
            if let Err(e) = project.sync_shot_dirs(scene) {
                project.recovery_errors.push(e);
            }
        }
        // From here on its files are saved in this version, which an older
        // Brick must not open (P20).
        if format < FORMAT
            && let Err(e) = project.save_project_conf()
        {
            project.recovery_errors.push(e);
        }
        Ok(project)
    }

    /// What was found damaged when the project was opened, or something was
    /// restored from its trash, and what was done about it (P21).
    pub fn recovery_errors(&mut self) -> impl Iterator<Item = Error> + '_ {
        self.recovery_errors.drain(..)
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
        disk::create_dir(&dir)?;
        // The new script is whole on the disk before the earlier one goes,
        // so a failure never leaves the project without either.
        let staged = disk::unused_name(&dir, ".incoming");
        disk::write_file(&staged, contents)?;
        let (same, others): (Vec<_>, Vec<_>) =
            (earlier.into_iter()).partition(|e| disk::same_entry(&self.root.join(e), &path));
        let placed = disk::move_all_to_trash(&self.root, &same).and_then(|trashed| {
            disk::rename(&staged, &path).inspect_err(|_| {
                for (kept, was) in trashed.iter().zip(&same) {
                    let _ = disk::restore_from_trash(kept, &self.root.join(was));
                }
            })
        });
        if let Err(e) = placed {
            let _ = disk::remove_partial(&staged);
            return Err(e);
        }
        let previous = self.script.replace(name);
        if let Err(e) = self.save_project_conf() {
            self.script = previous;
            return Err(e);
        }
        // The import is done. Whatever cannot be moved away now goes with
        // the next one.
        let _ = disk::move_all_to_trash(&self.root, &others);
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

    /// Identifies the inputs to the export plan (EX2, EX3, EX14). Playback
    /// settings, audio and notes do not affect which files it lists.
    pub fn sequence_version(&self) -> u64 {
        self.sequence_version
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

    /// The files of the image last captured into a take (P14), or none
    /// while it has no images, to judge how much room the next capture
    /// takes.
    pub fn last_capture_files(&self, id: TakeId) -> Vec<PathBuf> {
        let Some((number, stored)) = self.take(id).and_then(|take| take.images.last_key_value())
        else {
            return Vec::new();
        };
        let dir = self.take_path(id);
        stored
            .files(*number)
            .into_iter()
            .map(|file| dir.join(file))
            .collect()
    }

    // Scenes

    // Shots

    // Lighting (LT1-LT7)

    // Audio (AU1-AU6)

    // Takes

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
        if let Err(e) = disk::save_config(&path, &shot.conf()) {
            shot.name = old.name;
            shot.notes = old.notes;
            shot.chosen_take = old.chosen_take;
            shot.next_take = old.next_take;
            shot.next_test = old.next_test;
            shot.camera = old.camera;
            shot.orientation = old.orientation;
            shot.xsheet = old.xsheet;
            shot.audio = old.audio;
            return Err(e);
        }
        if shot.chosen_take != old.chosen_take {
            self.sequence_version = next_sequence_version();
        }
        Ok(())
    }

    fn save_project_conf(&self) -> Result<()> {
        let conf = ProjectConf {
            format: FORMAT,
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
            next_dmx_device: self.next_dmx_device,
            dmx_devices: self.dmx_devices.clone(),
            lights: self.lights.clone(),
            next_axis: self.next_axis,
            axes: self.axes.clone(),
        };
        disk::save_config(&self.root.join(PROJECT_CONF), &conf)
    }

    fn sync_scene_dirs(&mut self) -> Result<()> {
        // Even a partial rename can change the paths of captured frames.
        self.sequence_version = next_sequence_version();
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
        self.sequence_version = next_sequence_version();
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

/// Reads the config file at `path`. When neither it nor its copy can be read,
/// `rebuild` gives what takes its place, and the damaged file is kept (P21).
/// What was done is added to `repairs`.
fn load_level<T: Serialize + DeserializeOwned>(
    path: &Path,
    repairs: &mut Vec<Error>,
    lost: impl FnOnce(String, Option<String>) -> String,
    rebuild: impl FnOnce() -> Result<T>,
) -> Result<T> {
    match disk::recover_config(path)? {
        Recovered::Good(conf) => Ok(conf),
        Recovered::Restored(conf, note) => {
            repairs.push(Error::Invalid(note));
            Ok(conf)
        }
        Recovered::Lost(_) => {
            let conf = rebuild()?;
            let kept = disk::keep_lost(path)?;
            disk::save_config(path, &conf)?;
            let kept = Some(kept).filter(|kept| !kept.is_empty());
            repairs.push(Error::Invalid(lost(path.display().to_string(), kept)));
            Ok(conf)
        }
    }
}

/// Reads one of the config files a shot has only when there is something to
/// keep in it. One that cannot be read, nor its copy, is kept aside and the
/// shot goes without (P21).
fn load_optional<T: Default + DeserializeOwned>(
    path: &Path,
    repairs: &mut Vec<Error>,
) -> Result<T> {
    // Without the file itself there is nothing to restore: a user may have
    // deleted it to start over.
    if !path.exists() {
        return Ok(T::default());
    }
    match disk::recover_config(path)? {
        Recovered::Good(conf) => Ok(conf),
        Recovered::Restored(conf, note) => {
            repairs.push(Error::Invalid(note));
            Ok(conf)
        }
        Recovered::Lost(_) => {
            let kept = disk::keep_lost(path)?;
            disk::remove_config(path)?;
            repairs.push(Error::Invalid(t!(
                "project-config-lost",
                path = path.display().to_string(),
                kept = kept
            )));
            Ok(T::default())
        }
    }
}

/// The name of a scene or shot whose config file is lost, from its folder,
/// which keeps its name in upper case (P13).
fn name_from_dir(dir: &str) -> String {
    clean_name(&restore::dir_title(dir)).unwrap_or_else(|_| dir.to_owned())
}

/// Whether a folder without a config file holds a captured image where a
/// take has them. One that cannot be read is an error, as footage would go
/// missing without a word otherwise (P21).
fn holds_frames(take: &Path) -> Result<bool> {
    Ok(!disk::image_numbers(&take.join(HIGH_RES_DIR), "jpg")?.is_empty())
}

/// Whether a folder without a config file holds a take.
fn holds_takes(shot: &Path) -> Result<bool> {
    Ok(!disk::level_dirs(shot, TAKE_CONF, holds_frames)?.is_empty())
}

/// Whether a folder without a config file holds a shot.
fn holds_shots(scene: &Path) -> Result<bool> {
    Ok(!disk::level_dirs(scene, SHOT_CONF, holds_takes)?.is_empty())
}

/// What a scene's or shot's lost config file cost, for the user.
fn config_lost(path: String, kept: Option<String>) -> String {
    match kept {
        Some(kept) => t!("project-config-lost", path = path, kept = kept),
        None => t!("project-config-gone", path = path),
    }
}

fn load_scene(path: &Path, dir: String, repairs: &mut Vec<Error>) -> Result<Scene> {
    let conf = load_level(&path.join(SCENE_CONF), repairs, config_lost, || {
        Ok(SceneConf {
            name: name_from_dir(&dir),
            notes: String::new(),
            done: false,
            script: None,
        })
    })?;
    let mut shots = Vec::new();
    for shot_dir in disk::level_dirs(path, SHOT_CONF, holds_takes)? {
        shots.push(load_shot(&path.join(&shot_dir), shot_dir, repairs)?);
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

fn load_take(take_path: &Path, number: u32, repairs: &mut Vec<Error>) -> Result<Take> {
    let (mut images, reserved) = load_images(take_path)?;
    let take = load_level(
        &take_path.join(TAKE_CONF),
        repairs,
        |path, kept| match kept {
            Some(kept) => t!("project-take-lost", path = path, kept = kept),
            None => t!("project-take-gone", path = path),
        },
        // Images are numbered as they are captured, and those removed from
        // the take are in the trash, so this is close to what it was.
        || {
            Ok(TakeConf {
                notes: String::new(),
                next_frame: reserved + 1,
                frames: images.keys().copied().collect(),
                upside_down: Vec::new(),
                mirrored: Vec::new(),
            })
        },
    )?;
    for &number in &take.upside_down {
        if let Some(image) = images.get_mut(&number) {
            image.orientation.upside_down = true;
        }
    }
    for &number in &take.mirrored {
        if let Some(image) = images.get_mut(&number) {
            image.orientation.mirrored = true;
        }
    }
    // Include holes in the order as well as incomplete files on disk (P5).
    let highest = take.frames.iter().copied().max().unwrap_or(0).max(reserved);
    Ok(Take {
        order_version: next_sequence_version(),
        number,
        notes: take.notes,
        frames: take.frames,
        // A take edited by hand may hold the last number there is.
        next_frame: take.next_frame.max(highest.saturating_add(1)),
        images,
    })
}

fn load_shot(path: &Path, dir: String, repairs: &mut Vec<Error>) -> Result<Shot> {
    let mut conf = load_level(&path.join(SHOT_CONF), repairs, config_lost, || {
        Ok(ShotConf {
            name: name_from_dir(&dir),
            notes: String::new(),
            chosen_take: None,
            next_take: 1,
            next_test: 1,
            camera: CameraSettings::default(),
            orientation: None,
            xsheet: XSheet::default(),
            audio: ShotAudio::default(),
        })
    })?;
    conf.xsheet.tidy();
    conf.audio.tidy();
    let drawings_path = path.join(DRAWINGS_CONF);
    let mut drawings: Drawings = load_optional(&drawings_path, repairs)?;
    drawings.tidy();
    let lighting_path = path.join(LIGHTING_CONF);
    let mut lighting: ShotLighting = load_optional(&lighting_path, repairs)?;
    lighting.tidy();
    let moco_path = path.join(MOCO_CONF);
    let mut moco: ShotMoco = load_optional(&moco_path, repairs)?;
    moco.tidy();
    let mut takes = Vec::new();
    for take_dir in disk::level_dirs(path, TAKE_CONF, holds_frames)? {
        let Some(number) = disk::dir_number(&take_dir) else {
            continue;
        };
        if take_dir != disk::take_dir_name(number) {
            continue;
        }
        takes.push(load_take(&path.join(&take_dir), number, repairs)?);
    }
    let highest = takes.iter().map(|t| t.number).max().unwrap_or(0);
    let chosen_take = conf
        .chosen_take
        .filter(|n| takes.iter().any(|t| t.number == *n));
    let tests_dir = path.join(TESTS_DIR);
    let mut tests = Vec::new();
    let test_files = disk::image_files(&tests_dir)?;
    let mut highest_test = test_files.last().map_or(0, |p| p.0);
    for (number, extension) in test_files {
        if extension != "jpg" {
            continue;
        }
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
    if let Some((last, _)) = disk::image_files(&tests_dir.join(TEST_FULL_RES_DIR))?.last() {
        highest_test = highest_test.max(*last);
    }
    Ok(Shot {
        media_versions: Default::default(),
        key: ShotKey::new(),
        dir,
        name: conf.name,
        notes: conf.notes,
        chosen_take,
        next_take: conf.next_take.max(highest + 1),
        next_test: conf.next_test.max(highest_test + 1),
        camera: conf.camera,
        orientation: conf.orientation,
        xsheet: conf.xsheet,
        audio: conf.audio,
        drawings,
        lighting,
        moco,
        tests,
        takes,
    })
}

/// The captured images in a take's folders (P14). An image counts as captured
/// once its high resolution preview exists.
fn load_images(take: &Path) -> Result<(BTreeMap<u32, StoredImage>, u32)> {
    let mut images: BTreeMap<u32, StoredImage> =
        disk::image_numbers(&take.join(HIGH_RES_DIR), "jpg")?
            .into_iter()
            .map(|n| {
                let stored = StoredImage {
                    low_res: false,
                    full: None,
                    orientation: Orientation::default(),
                };
                (n, stored)
            })
            .collect();
    let mut reserved = images.keys().next_back().copied().unwrap_or(0);
    for (n, ext) in disk::image_files(&take.join(LOW_RES_DIR))? {
        reserved = reserved.max(n);
        if ext == "jpg"
            && let Some(image) = images.get_mut(&n)
        {
            image.low_res = true;
        }
    }
    for (n, extension) in disk::image_files(&take.join(FULL_RES_DIR))? {
        reserved = reserved.max(n);
        if let Some(image) = images.get_mut(&n) {
            image.full = Some(extension);
        }
    }
    Ok((images, reserved))
}

#[cfg(any(test, feature = "test-support"))]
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

#[cfg(any(test, feature = "test-support"))]
fn copy_capture(capture: &Capture) -> Capture {
    Capture {
        full: brick_camera::Original {
            extension: capture.full.extension.clone(),
            data: capture.full.data.clone(),
        },
        high_res: capture.high_res.clone(),
        orientation: capture.orientation,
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

/// The number after `number`, which is about to be given out. A project
/// edited by hand may have none left, and numbers are never reused (P5).
fn number_after(number: u32) -> Result<u32> {
    number
        .checked_add(1)
        .ok_or_else(|| Error::Invalid(t!("project-no-numbers")))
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
