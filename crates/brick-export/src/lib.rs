//! Writing frames out of the project as a numbered image sequence (EX1-EX10).
//!
//! The project is only ever read (EX5): a [`Plan`] holds the paths of the
//! images to write, and the sequence is written from those paths on
//! background threads.

#[macro_use]
extern crate brick_i18n;

pub mod develop;
pub mod estimate;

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Options {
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
    /// One entry for every frame written, in order. A held frame is
    /// repeated (EX3).
    pub frames: Vec<Source>,
    /// The takes the frames come from, in order.
    pub takes: Vec<TakeId>,
    /// Shots in the scope left out because they have no chosen take (EX7).
    pub skipped: Vec<ShotId>,
    /// The takes and the shots left out, in order.
    pub parts: Vec<Part>,
}

impl Plan {
    /// Works out which frames `scope` exports (EX2).
    pub fn new(project: &Project, scope: Scope) -> Self {
        let mut plan = Plan::default();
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
        self.takes.push(id);
        self.parts.push(Part::Take {
            take: id,
            start: self.frames.len(),
            len: take.frames().len(),
        });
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
#[derive(Debug, Serialize)]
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
            frame_count: plan.frames.len(),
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
            let result = write(&plan.frames, &dest, options, info, &progress);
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

/// Writes `frames` to `dest` as a numbered sequence with its text file
/// (EX1, EX3, EX6). A canceled or failed export removes the files it wrote
/// (EX9).
fn write(
    frames: &[Source],
    dest: &Path,
    options: Options,
    mut info: SequenceInfo,
    progress: &Progress<'_>,
) -> Result<Outcome, String> {
    let digits = digits(frames.len());
    let extensions: Vec<String> = frames
        .iter()
        .map(|source| source.extension(options.format))
        .collect();
    let shared = extensions
        .first()
        .filter(|first| extensions.iter().all(|e| e == *first))
        .map_or("*", String::as_str);
    info.pattern = format!("frame_%0{digits}d.{shared}");
    let outputs: Vec<Output> = extensions
        .iter()
        .enumerate()
        .map(|(i, extension)| {
            Output::new(dest.join(format!("frame_{:0digits$}.{extension}", i + 1)))
        })
        .collect();
    let sequence = Output::new(dest.join(SEQUENCE_FILE));
    let (created, made) = make_folders(dest);
    let result = made
        .and_then(|()| write_frames(frames, &outputs, options, progress))
        .and_then(|outcome| {
            if outcome == Outcome::Finished {
                write_info(&sequence, &info)?;
            }
            Ok(outcome)
        });

    if result != Ok(Outcome::Finished) {
        for output in outputs {
            output.cleanup();
        }
        sequence.cleanup();
        // Only while empty, so never one something else was put in.
        for folder in created.into_iter().rev() {
            if fs::remove_dir(folder).is_err() {
                break;
            }
        }
    }
    result
}

/// Makes the folder `dest` and those it is in, and returns the ones made,
/// the destination last, also when making one failed. One that something
/// else made meanwhile is not ours to remove.
fn make_folders(dest: &Path) -> (Vec<&Path>, Result<(), String>) {
    let mut missing: Vec<&Path> = dest.ancestors().take_while(|p| !p.exists()).collect();
    let mut created = Vec::new();
    while let Some(folder) = missing.pop() {
        match fs::create_dir(folder) {
            Ok(()) => created.push(folder),
            Err(_) if folder.is_dir() => {}
            Err(e) => return (created, Err(write_error(folder, &e))),
        }
    }
    (created, Ok(()))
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
