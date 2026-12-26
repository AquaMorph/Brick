//! Writing frames out of the project as numbered image sequences (EX1-EX10),
//! with a timeline that places them and their sounds (EX15-EX17).
//!
//! The project is only ever read (EX5): a [`Plan`] holds the paths of the
//! images to write, and the sequence is written from those paths on
//! background threads.

#[macro_use]
extern crate brick_i18n;

pub mod develop;
pub mod estimate;
mod timeline;

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::thread;

use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader};
use serde::Serialize;

use brick_camera::Orientation;
use brick_project::{Preview, Project, ShotId, TakeId};

use timeline::{AUDIO_DIR, Pictures, Timeline};
pub use timeline::{ShotFiles, ShotSound};

/// Quality of frames written as JPEG (EX4).
const JPEG_QUALITY: u8 = 95;
/// The text file describing the sequence (EX6).
pub const SEQUENCE_FILE: &str = "sequence.txt";
/// Frame numbers have at least this many digits (EX1).
const MIN_DIGITS: usize = 5;

/// What is exported (EX2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Scope {
    /// The chosen take of every shot.
    #[default]
    Film,
    /// The chosen take of every shot in a scene.
    Scene(usize),
    /// A shot's chosen take.
    Shot(ShotId),
    /// One take, chosen or not.
    Take(TakeId),
}

impl Scope {
    pub fn exists(self, project: &Project) -> bool {
        match self {
            Scope::Film => true,
            Scope::Scene(scene) => project.scene(scene).is_some(),
            Scope::Shot(shot) => project.shot(shot).is_some(),
            Scope::Take(take) => project.take(take).is_some(),
        }
    }
}

/// How frames are written (EX4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Format {
    /// The final images, RAW files or JPEGs, copied unchanged (P14).
    #[default]
    Original,
    Jpeg,
    Png,
}

/// How the files written are laid out (EX15).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Layout {
    /// A folder for each shot, its sounds with it, and a timeline of them.
    #[default]
    Shots,
    /// Every frame in one sequence, without sound.
    Sequence,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Options {
    pub layout: Layout,
    pub format: Format,
    /// The height frames are scaled down to, or `None` to keep their size.
    /// Only for [`Format::Jpeg`] and [`Format::Png`] (EX10).
    pub height: Option<u32>,
}

/// The captured files one frame is written from (P14).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Source {
    /// The JPEG of about 2K.
    pub high_res: PathBuf,
    /// The final image, a RAW file or a JPEG.
    pub full: Option<PathBuf>,
    /// How the high resolution preview was turned, which the final image
    /// was not (C19).
    pub orientation: Orientation,
}

impl Source {
    /// The file written for [`Format::Original`]: the final image, or the
    /// high resolution preview of a frame that has none.
    pub fn original(&self) -> &Path {
        self.full.as_deref().unwrap_or(&self.high_res)
    }

    /// The extension of the file written for this frame in `format`.
    fn extension(&self, format: Format) -> String {
        match format {
            Format::Original => self
                .original()
                .extension()
                .map_or_else(|| "jpg".to_owned(), |e| e.to_string_lossy().to_lowercase()),
            Format::Jpeg => "jpg".to_owned(),
            Format::Png => "png".to_owned(),
        }
    }
}

/// One part of what is exported, in the order the film plays (EX11).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// A take's frames, `len` of them from position `start` in the plan's
    /// frames.
    Take {
        take: TakeId,
        start: usize,
        len: usize,
    },
    /// A shot left out because it has no chosen take (EX7).
    Missing(ShotId),
}

/// The frames an export writes, worked out from the project before
/// anything is written.
#[derive(Debug, Default)]
pub struct Plan {
    /// What is exported: the film, a scene, or a shot.
    pub name: String,
    /// One entry for every frame written, in order. A held frame is
    /// repeated (EX3).
    pub frames: Vec<Source>,
    /// The takes the frames come from, in order.
    pub takes: Vec<TakeId>,
    /// Shots in the scope left out because they have no chosen take (EX7).
    pub skipped: Vec<ShotId>,
    /// The takes and the shots left out, in order.
    pub parts: Vec<Part>,
    /// The shots the frames are of, with the sounds heard with them, in
    /// order (EX15).
    pub shots: Vec<ShotFiles>,
}

impl Plan {
    /// Works out which frames `scope` exports (EX2).
    pub fn new(project: &Project, scope: Scope) -> Self {
        let shot_name = |id| project.shot(id).map(brick_project::Shot::name);
        let name = match scope {
            Scope::Film => Some(project.name()),
            Scope::Scene(scene) => project.scene(scene).map(brick_project::Scene::name),
            Scope::Shot(id) => shot_name(id),
            Scope::Take(id) => shot_name(id.shot_id()),
        };
        let mut plan = Plan {
            name: name.unwrap_or_default().to_owned(),
            ..Plan::default()
        };
        let add_shot = |plan: &mut Plan, id: ShotId| match project
            .shot(id)
            .and_then(brick_project::Shot::chosen_take)
        {
            Some(take) => plan.add_take(project, id.take(take)),
            None => {
                plan.skipped.push(id);
                plan.parts.push(Part::Missing(id));
            }
        };
        let shots_of = |scene: usize| {
            let count = project.scene(scene).map_or(0, |s| s.shots().len());
            (0..count).map(move |shot| ShotId { scene, shot })
        };
        match scope {
            Scope::Film => {
                for scene in 0..project.scenes().len() {
                    for id in shots_of(scene) {
                        add_shot(&mut plan, id);
                    }
                }
            }
            Scope::Scene(scene) => {
                for id in shots_of(scene) {
                    add_shot(&mut plan, id);
                }
            }
            Scope::Shot(id) => add_shot(&mut plan, id),
            Scope::Take(id) => plan.add_take(project, id),
        }
        plan
    }

    /// How many frames, holds aside, have no final image and are written
    /// from their high resolution previews.
    pub fn previews_used(&self) -> usize {
        self.frames
            .iter()
            .filter(|source| source.full.is_none())
            .map(|source| &source.high_res)
            .collect::<HashSet<_>>()
            .len()
    }

    /// The take the frame at position `index` comes from, and where it is
    /// in the take's frames.
    pub fn locate(&self, index: usize) -> Option<(TakeId, usize)> {
        self.parts.iter().find_map(|part| match *part {
            Part::Take { take, start, len } if (start..start + len).contains(&index) => {
                Some((take, index - start))
            }
            Part::Take { .. } | Part::Missing(_) => None,
        })
    }

    fn add_take(&mut self, project: &Project, id: TakeId) {
        let Some(take) = project.take(id) else {
            return;
        };
        let (start, len) = (self.frames.len(), take.frames().len());
        self.takes.push(id);
        self.parts.push(Part::Take {
            take: id,
            start,
            len,
        });
        if len > 0 {
            self.shots.extend(ShotFiles::new(project, id, start, len));
        }
        self.frames
            .extend(take.frames().iter().map(|&number| Source {
                high_res: project.frame_path(id, number, Preview::High),
                // One deleted since the project was opened is gone too.
                full: project.full_path(id, number).filter(|p| p.is_file()),
                orientation: take.orientation(number),
            }));
    }
}

/// The contents of the text file written with the sequence (EX6). Like
/// config files, it is not translated (L6).
#[derive(Debug, Clone, Serialize)]
struct SequenceInfo {
    project: String,
    frame_rate: u32,
    frame_count: usize,
    /// The frame file names in the `printf` style video tools read. When the
    /// frames' extensions differ, it ends in `*`.
    pattern: String,
}

/// Checks that frames can be written to `dest`: a full path outside the
/// project that is empty, hidden files aside, or does not exist yet (EX8).
pub fn check_destination(project_root: &Path, dest: &Path) -> Result<(), String> {
    if dest.as_os_str().is_empty() {
        return Err(t!("export-error-no-destination"));
    }
    if !dest.is_absolute() {
        return Err(t!("export-error-relative-destination"));
    }
    // Folders made on the way could lead back into the project.
    if dest.components().any(|c| c == Component::ParentDir) {
        return Err(t!("export-error-parent-destination"));
    }
    let shown = dest.display().to_string();
    // The nearest part of the path that exists says where it really is,
    // following links.
    let existing = dest.ancestors().find(|p| p.exists()).unwrap_or(dest);
    if let (Ok(dest_real), Ok(root_real)) = (existing.canonicalize(), project_root.canonicalize())
        && dest_real.starts_with(&root_real)
    {
        return Err(t!("export-error-inside-project", path = shown));
    }
    if dest.exists() {
        if !dest.is_dir() {
            return Err(t!("error-not-folder", path = shown));
        }
        let entries = fs::read_dir(dest).map_err(|e| {
            t!(
                "export-error-read",
                path = shown.clone(),
                error = e.to_string()
            )
        })?;
        for entry in entries {
            let entry = entry.map_err(|e| {
                t!(
                    "export-error-read",
                    path = shown.clone(),
                    error = e.to_string()
                )
            })?;
            if !entry.file_name().to_string_lossy().starts_with('.') {
                return Err(t!("export-error-not-empty", path = shown));
            }
        }
    }
    Ok(())
}

/// How an export ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Finished,
    Canceled,
}

/// An export running on background threads (EX9).
pub struct Job {
    dest: PathBuf,
    total: usize,
    written: Arc<AtomicUsize>,
    cancel: Arc<AtomicBool>,
    done: mpsc::Receiver<Result<Outcome, String>>,
}

impl Job {
    /// Checks the destination and starts writing `plan` to it. `on_progress`
    /// is called from the background threads whenever a frame is written.
    pub fn start(
        project: &Project,
        plan: Arc<Plan>,
        dest: PathBuf,
        options: Options,
        on_progress: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self, String> {
        check_destination(project.root(), &dest)?;
        if plan.frames.is_empty() {
            return Err(t!("export-error-nothing"));
        }
        let info = SequenceInfo {
            project: project.name().to_owned(),
            frame_rate: project.frame_rate().fps(),
            frame_count: 0,
            pattern: String::new(),
        };
        let written = Arc::new(AtomicUsize::new(0));
        let cancel = Arc::new(AtomicBool::new(false));
        let (sender, done) = mpsc::channel();
        let job = Job {
            dest: dest.clone(),
            total: plan.frames.len(),
            written: Arc::clone(&written),
            cancel: Arc::clone(&cancel),
            done,
        };
        thread::spawn(move || {
            let progress = Progress {
                written: &written,
                cancel: &cancel,
                notify: &on_progress,
            };
            let result = write(&plan, &dest, options, &info, &progress);
            let _ = sender.send(result);
            on_progress();
        });
        Ok(job)
    }

    pub fn dest(&self) -> &Path {
        &self.dest
    }

    pub fn total(&self) -> usize {
        self.total
    }

    pub fn written(&self) -> usize {
        self.written.load(Ordering::Relaxed)
    }

    /// Asks the export to stop. It removes what it wrote before it ends.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    pub fn is_canceling(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    /// Waits for the export to end.
    pub fn wait(&self) -> Result<Outcome, String> {
        self.done.recv().map_err(|_| t!("export-error-stopped"))?
    }

    /// What says the export is to stop.
    #[cfg(feature = "test-support")]
    pub fn stop_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.cancel)
    }

    /// The export's result once it has ended.
    pub fn poll(&self) -> Option<Result<Outcome, String>> {
        match self.done.try_recv() {
            Ok(result) => Some(result),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Err(t!("export-error-stopped"))),
        }
    }
}

impl Drop for Job {
    /// An export nobody waits for any more stops.
    fn drop(&mut self) {
        self.cancel();
    }
}

/// Shared between the threads writing one export.
struct Progress<'a> {
    written: &'a AtomicUsize,
    cancel: &'a AtomicBool,
    notify: &'a (dyn Fn() + Sync),
}

/// An output name is only ours after exclusive creation. Other programs
/// can put files in the destination after we checked it (EX8, EX9).
struct Output {
    path: PathBuf,
    created: OnceLock<FileStamp>,
}

/// Check for a replacement at the same path before deleting it. Some Unix
/// filesystems lack creation times, so use the device and inode there too.
#[derive(PartialEq, Eq)]
struct FileStamp {
    created: Option<std::time::SystemTime>,
    len: u64,
    #[cfg(unix)]
    inode: (u64, u64),
}

impl FileStamp {
    fn of(metadata: fs::Metadata) -> Self {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        Self {
            created: metadata.created().ok(),
            len: metadata.len(),
            #[cfg(unix)]
            inode: (metadata.dev(), metadata.ino()),
        }
    }
}

impl Output {
    fn new(path: PathBuf) -> Self {
        Self {
            path,
            created: OnceLock::new(),
        }
    }

    fn write(&self, fill: impl FnOnce(&mut File) -> io::Result<()>) -> Result<(), String> {
        let failed = |e: io::Error| write_error(&self.path, &e);
        let mut file = File::create_new(&self.path).map_err(failed)?;
        let result = fill(&mut file);
        // Include partial files if writing later fails.
        let metadata = file.metadata().map_err(failed)?;
        let _ = self.created.set(FileStamp::of(metadata));
        result.map_err(failed)
    }

    fn cleanup(self) {
        if let Some(created) = self.created.into_inner()
            && let Ok(current) = self.path.symlink_metadata()
            && current.is_file()
            && FileStamp::of(current) == created
        {
            let _ = fs::remove_file(self.path);
        }
    }
}

/// Frames written to one folder as a sequence of its own.
struct Sequence<'a> {
    folder: PathBuf,
    /// What its files' names start with.
    prefix: &'a str,
    frames: &'a [Source],
    /// The shot it is of, unless it is of all of them.
    shot: Option<&'a ShotFiles>,
    digits: usize,
    extensions: Vec<String>,
}

impl<'a> Sequence<'a> {
    fn new(
        folder: PathBuf,
        prefix: &'a str,
        frames: &'a [Source],
        shot: Option<&'a ShotFiles>,
        format: Format,
    ) -> Self {
        Self {
            folder,
            prefix,
            frames,
            shot,
            digits: digits(frames.len()),
            extensions: frames.iter().map(|s| s.extension(format)).collect(),
        }
    }

    /// The files its frames are written to.
    fn outputs(&self) -> impl Iterator<Item = Output> {
        let digits = self.digits;
        self.extensions.iter().enumerate().map(move |(i, ext)| {
            let name = format!("{}{:0digits$}.{ext}", self.prefix, i + 1);
            Output::new(self.folder.join(name))
        })
    }

    /// Its frames' names in the `printf` style (EX6).
    fn pattern(&self) -> String {
        let mut extensions = self.extensions.iter();
        let shared = extensions
            .next()
            .filter(|first| extensions.all(|e| e == *first))
            .map_or("*", String::as_str);
        format!("{}%0{}d.{shared}", self.prefix, self.digits)
    }

    /// Adds its frames to `timeline`. One clip's files have one extension,
    /// so a shot with several has a clip for each run of them (EX4).
    fn place(&self, shot: &ShotFiles, timeline: &mut Timeline) {
        let mut first = 1;
        for run in self.extensions.chunk_by(|a, b| a == b) {
            timeline.add_pictures(&Pictures {
                shot: &shot.name,
                folder: &self.folder,
                prefix: self.prefix,
                extension: &run[0],
                first,
                len: run.len(),
                digits: self.digits,
            });
            first += run.len();
        }
    }
}

/// Writes the frames of `plan` to `dest`, each sequence with its text file
/// (EX1, EX3, EX6), and by shot, their sounds and the timeline (EX15-EX17).
/// A canceled or failed export removes the files it wrote (EX9).
fn write(
    plan: &Plan,
    dest: &Path,
    options: Options,
    info: &SequenceInfo,
    progress: &Progress<'_>,
) -> Result<Outcome, String> {
    let sequences: Vec<Sequence<'_>> = match options.layout {
        Layout::Sequence => vec![Sequence::new(
            dest.to_owned(),
            "frame_",
            &plan.frames,
            None,
            options.format,
        )],
        Layout::Shots => (plan.shots.iter())
            .map(|shot| {
                Sequence::new(
                    dest.join(&shot.folder),
                    &shot.prefix,
                    &plan.frames[shot.start..shot.start + shot.len],
                    Some(shot),
                    options.format,
                )
            })
            .collect(),
    };
    let outputs: Vec<Output> = sequences.iter().flat_map(Sequence::outputs).collect();
    let mut timeline = Timeline::new(info.frame_rate);
    let mut written = Written::default();
    let result = write_sounds(&sequences, &mut timeline, progress, &mut written)
        .and_then(|outcome| match outcome {
            Outcome::Finished => write_frames(&plan.frames, &outputs, options, progress),
            Outcome::Canceled => Ok(outcome),
        })
        .and_then(|outcome| {
            if outcome == Outcome::Finished {
                write_texts(&sequences, info, &mut written)?;
                if options.layout == Layout::Shots {
                    let text = timeline.finish(&plan.name);
                    let output = written.file(dest.join(timeline::file_name(&plan.name)));
                    output.write(|file| file.write_all(text.as_bytes()))?;
                }
            }
            Ok(outcome)
        });
    if result != Ok(Outcome::Finished) {
        for output in outputs.into_iter().chain(written.files) {
            output.cleanup();
        }
        // Only while empty, so never one something else was put in.
        for folder in written.folders.into_iter().rev() {
            let _ = fs::remove_dir(folder);
        }
    }
    result
}

/// Makes the folders of `sequences`, writes the sounds of their shots, and
/// places both on `timeline`. The sounds come before the frames, so one that
/// cannot be read is told of at once.
fn write_sounds(
    sequences: &[Sequence<'_>],
    timeline: &mut Timeline,
    progress: &Progress<'_>,
    written: &mut Written,
) -> Result<Outcome, String> {
    for sequence in sequences {
        make_folders(&sequence.folder, &mut written.folders)?;
        let Some(shot) = sequence.shot else {
            continue;
        };
        for sound in &shot.sounds {
            if progress.cancel.load(Ordering::Relaxed) {
                return Ok(Outcome::Canceled);
            }
            write_sound(sequence, shot, sound, timeline, written)?;
        }
        sequence.place(shot, timeline);
    }
    Ok(Outcome::Finished)
}

/// Writes the text file of each sequence (EX6).
fn write_texts(
    sequences: &[Sequence<'_>],
    info: &SequenceInfo,
    written: &mut Written,
) -> Result<(), String> {
    for sequence in sequences {
        let info = SequenceInfo {
            frame_count: sequence.frames.len(),
            pattern: sequence.pattern(),
            ..info.clone()
        };
        write_info(written.file(sequence.folder.join(SEQUENCE_FILE)), &info)?;
    }
    Ok(())
}

/// Copies a sound heard with a shot to its folder, unchanged, and places it
/// (EX17). A video without sound is left out.
fn write_sound(
    sequence: &Sequence<'_>,
    shot: &ShotFiles,
    sound: &ShotSound,
    timeline: &mut Timeline,
    written: &mut Written,
) -> Result<(), String> {
    let decoded = brick_background::guarded(
        || {
            if sound.video {
                brick_audio::decode_video(&sound.path)
            } else {
                brick_audio::decode(&sound.path)
            }
        },
        Err,
    )
    .map_err(|error| {
        t!(
            "export-error-shot-sound",
            path = sound.path.display().to_string(),
            error = error
        )
    })?;
    if decoded.frames() == 0 {
        return Ok(());
    }
    let seconds = decoded.frames() as f64 / f64::from(brick_audio::RATE);
    let folder = sequence.folder.join(AUDIO_DIR);
    let name = sound.path.file_name().unwrap_or_default().to_string_lossy();
    let file = folder.join(format!("{}{name}", shot.prefix));
    if timeline.add_sound(sound, &file, seconds, shot.len) {
        make_folders(&folder, &mut written.folders)?;
        copy(&sound.path, written.file(file))?;
    }
    Ok(())
}

/// What an export wrote besides the frames, to remove if it ends early.
#[derive(Default)]
struct Written {
    files: Vec<Output>,
    folders: Vec<PathBuf>,
}

impl Written {
    /// A file to write at `path`.
    fn file(&mut self, path: PathBuf) -> &Output {
        self.files.push(Output::new(path));
        &self.files[self.files.len() - 1]
    }
}

/// Makes the folder `dest` and those it is in, and adds the ones made to
/// `created`, the destination last, also when making one failed. One that
/// something else made meanwhile is not ours to remove.
fn make_folders(dest: &Path, created: &mut Vec<PathBuf>) -> Result<(), String> {
    let mut missing: Vec<&Path> = dest.ancestors().take_while(|p| !p.exists()).collect();
    while let Some(folder) = missing.pop() {
        match fs::create_dir(folder) {
            Ok(()) => created.push(folder.to_owned()),
            Err(_) if folder.is_dir() => {}
            Err(e) => return Err(write_error(folder, &e)),
        }
    }
    Ok(())
}

/// How many digits frame numbers have, so the files of a long sequence
/// still sort in order (EX1).
fn digits(count: usize) -> usize {
    MIN_DIGITS.max(count.to_string().len())
}

/// Writes every frame, sharing the work between threads. Each image is read
/// once and the frames holding it are copies of the first one written
/// (EX3).
fn write_frames(
    frames: &[Source],
    outputs: &[Output],
    options: Options,
    progress: &Progress<'_>,
) -> Result<Outcome, String> {
    // Frames grouped by the image they show, in order of first use.
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut group_of: HashMap<&Source, usize> = HashMap::new();
    for (index, source) in frames.iter().enumerate() {
        let group = *group_of.entry(source).or_insert_with(|| {
            groups.push(Vec::new());
            groups.len() - 1
        });
        groups[group].push(index);
    }

    let next = AtomicUsize::new(0);
    let failure: Mutex<Option<String>> = Mutex::new(None);
    let stop = AtomicBool::new(false);
    let workers = thread::available_parallelism()
        .map_or(1, std::num::NonZero::get)
        .min(groups.len())
        .max(1);
    thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    if stop.load(Ordering::Relaxed) || progress.cancel.load(Ordering::Relaxed) {
                        return;
                    }
                    let Some(group) = groups.get(next.fetch_add(1, Ordering::Relaxed)) else {
                        return;
                    };
                    let source = &frames[group[0]];
                    let result = write_group(source, group, outputs, options, progress);
                    if let Err(e) = result {
                        stop.store(true, Ordering::Relaxed);
                        failure
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner)
                            .get_or_insert(e);
                        return;
                    }
                }
            });
        }
    });

    if let Some(e) = failure
        .into_inner()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
    {
        return Err(e);
    }
    if progress.cancel.load(Ordering::Relaxed) {
        return Ok(Outcome::Canceled);
    }
    Ok(Outcome::Finished)
}

/// Writes the frames at `indices`, which all show `source`.
fn write_group(
    source: &Source,
    indices: &[usize],
    outputs: &[Output],
    options: Options,
    progress: &Progress<'_>,
) -> Result<(), String> {
    let first = &outputs[indices[0]];
    match options.format {
        Format::Original => copy(source.original(), first)?,
        Format::Jpeg | Format::Png => {
            let image = scale(full_image(source)?, options.height);
            encode(&image, options.format, first)?;
        }
    }
    for &index in indices {
        if index != indices[0] {
            if progress.cancel.load(Ordering::Relaxed) {
                break;
            }
            copy(&first.path, &outputs[index])?;
        }
        progress.written.fetch_add(1, Ordering::Relaxed);
        (progress.notify)();
    }
    Ok(())
}

fn copy(from: &Path, to: &Output) -> Result<(), String> {
    // Opening something else, such as a pipe, could wait forever.
    if !from.is_file() {
        let missing = io::Error::from(io::ErrorKind::NotFound);
        return Err(read_error(from, &missing));
    }
    let mut input = File::open(from).map_err(|e| read_error(from, &e))?;
    to.write(|file| io::copy(&mut input, file).map(|_| ()))
}

/// The picture a frame is written from as JPEG or PNG (EX10): its final
/// image when that is a JPEG; a RAW final image developed by the EDSDK for
/// RAW Develop, or the full size JPEG it holds when it cannot be developed;
/// and the high resolution preview when there is neither. A picture made
/// from the final image is turned as the preview was (C19).
fn full_image(source: &Source) -> Result<DynamicImage, String> {
    let Some(full) = &source.full else {
        return decode(&source.high_res);
    };
    let turn = |mut image: DynamicImage| {
        image.apply_orientation(source.orientation.exif());
        image
    };
    if ImageFormat::from_path(full).is_ok_and(|f| f == ImageFormat::Jpeg) {
        return decode(full).map(turn);
    }
    if let Some(image) = develop::develop(full) {
        return Ok(turn(image));
    }
    let data = fs::read(full).map_err(|e| read_error(full, &e))?;
    // One that holds no JPEG, or a damaged one, cannot be read (EX10).
    match brick_camera::raw::embedded_jpeg(&data).map(|jpeg| decode_bytes(full, jpeg)) {
        Some(Ok(image)) => Ok(turn(image)),
        Some(Err(_)) | None => decode(&source.high_res),
    }
}

fn read_error(path: &Path, error: &dyn std::fmt::Display) -> String {
    t!(
        "export-error-read",
        path = path.display().to_string(),
        error = error.to_string()
    )
}

/// Decodes a captured JPEG file.
fn decode(path: &Path) -> Result<DynamicImage, String> {
    let data = fs::read(path).map_err(|e| read_error(path, &e))?;
    decode_bytes(path, &data)
}

/// Decodes a captured image read from `path` and turns it upright
/// according to its orientation tag (EX10).
fn decode_bytes(path: &Path, data: &[u8]) -> Result<DynamicImage, String> {
    let read_error = |e: &dyn std::fmt::Display| read_error(path, e);
    let mut decoder = ImageReader::new(io::Cursor::new(data))
        .with_guessed_format()
        .map_err(|e| read_error(&e))?
        .into_decoder()
        .map_err(|e| read_error(&e))?;
    let orientation = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut image = DynamicImage::from_decoder(decoder).map_err(|e| read_error(&e))?;
    image.apply_orientation(orientation);
    Ok(image)
}

/// Scales an image down to `height`, keeping its aspect ratio. An image no
/// taller than `height` is left as it is (EX10).
pub fn scale(image: DynamicImage, height: Option<u32>) -> DynamicImage {
    match height {
        Some(height) if height > 0 && image.height() > height => {
            let width = (u64::from(image.width()) * u64::from(height))
                .div_ceil(u64::from(image.height())) as u32;
            image.resize_exact(width, height, FilterType::Lanczos3)
        }
        _ => image,
    }
}

fn encode(image: &DynamicImage, format: Format, output: &Output) -> Result<(), String> {
    output.write(|file| {
        let mut writer = BufWriter::new(file);
        encode_to(image, format, &mut writer).map_err(io::Error::other)?;
        writer.flush()
    })
}

/// Encodes `image` as a frame written in `format` into `writer`.
fn encode_to(
    image: &DynamicImage,
    format: Format,
    writer: &mut (impl io::Write + io::Seek),
) -> image::ImageResult<()> {
    let rgb = image.to_rgb8();
    match format {
        Format::Png => rgb.write_to(writer, ImageFormat::Png),
        Format::Original | Format::Jpeg => {
            JpegEncoder::new_with_quality(writer, JPEG_QUALITY).encode_image(&rgb)
        }
    }
}

/// How many bytes `source` takes written as JPEG or PNG at `height`, made
/// as an export makes it (EX10, EX13).
pub fn encoded_len(source: &Source, format: Format, height: Option<u32>) -> Result<u64, String> {
    let image = scale(full_image(source)?, height);
    let mut bytes = io::Cursor::new(Vec::new());
    encode_to(&image, format, &mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes.into_inner().len() as u64)
}

fn write_info(output: &Output, info: &SequenceInfo) -> Result<(), String> {
    let text = toml::to_string(info).map_err(|e| write_error(&output.path, &e))?;
    output.write(|file| file.write_all(text.as_bytes()))
}

fn write_error(path: &Path, error: &dyn std::fmt::Display) -> String {
    t!(
        "export-error-write",
        path = path.display().to_string(),
        error = error.to_string()
    )
}

#[cfg(test)]
mod tests;
