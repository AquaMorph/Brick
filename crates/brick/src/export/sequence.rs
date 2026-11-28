//! Writing frames out of the project as a numbered image sequence (EX1-EX10).
//!
//! The project is only ever read (EX5): a [`Plan`] holds the paths of the
//! images to write, and the sequence is written from those paths on
//! background threads.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, BufWriter};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;

use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader};
use serde::Serialize;

use crate::project::{Preview, Project, ShotId, TakeId};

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
    /// The captured JPEGs, copied unchanged.
    #[default]
    Original,
    Jpeg,
    Png,
}

impl Format {
    fn extension(self) -> &'static str {
        match self {
            Format::Original | Format::Jpeg => "jpg",
            Format::Png => "png",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Options {
    pub format: Format,
    /// Copy each frame's RAW file beside it. Only for [`Format::Original`]
    /// (EX10).
    pub raw: bool,
    /// The height frames are scaled down to, or `None` to keep their size.
    /// Only for [`Format::Jpeg`] and [`Format::Png`] (EX10).
    pub height: Option<u32>,
}

/// The captured files one frame is written from.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Source {
    /// The full resolution JPEG (C4).
    pub jpeg: PathBuf,
    pub raw: Option<PathBuf>,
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
}

impl Plan {
    /// Works out which frames `scope` exports (EX2).
    pub fn new(project: &Project, scope: Scope) -> Self {
        let mut plan = Plan::default();
        let add_shot = |plan: &mut Plan, id: ShotId| match project
            .shot(id)
            .and_then(|shot| shot.chosen_take())
        {
            Some(take) => plan.add_take(project, id.take(take)),
            None => plan.skipped.push(id),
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

    fn add_take(&mut self, project: &Project, id: TakeId) {
        let Some(take) = project.take(id) else {
            return;
        };
        self.takes.push(id);
        self.frames
            .extend(take.frames().iter().map(|&number| Source {
                jpeg: project.frame_path(id, number, Preview::High),
                raw: project.raw_path(id, number),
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
    /// The frame file names in the `printf` style video tools read.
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
            return Err(t!("export-error-not-a-folder", path = shown));
        }
        let entries = fs::read_dir(dest).map_err(|e| {
            t!(
                "export-error-read-destination",
                path = shown.clone(),
                error = e.to_string()
            )
        })?;
        for entry in entries {
            let entry = entry.map_err(|e| {
                t!(
                    "export-error-read-destination",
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
    Cancelled,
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
    /// Checks the destination and starts writing `frames` to it. `on_progress`
    /// is called from the background threads whenever a frame is written.
    pub fn start(
        project: &Project,
        frames: Vec<Source>,
        dest: PathBuf,
        options: Options,
        on_progress: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self, String> {
        check_destination(project.root(), &dest)?;
        if frames.is_empty() {
            return Err(t!("export-error-nothing"));
        }
        let info = SequenceInfo {
            project: project.name().to_owned(),
            frame_rate: project.frame_rate().fps(),
            frame_count: frames.len(),
            pattern: String::new(),
        };
        let written = Arc::new(AtomicUsize::new(0));
        let cancel = Arc::new(AtomicBool::new(false));
        let (sender, done) = mpsc::channel();
        let job = Job {
            dest: dest.clone(),
            total: frames.len(),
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
            let result = write(&frames, &dest, options, info, &progress);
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

    pub fn is_cancelling(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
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

/// Writes `frames` to `dest` as a numbered sequence with its text file
/// (EX1, EX3, EX6). A cancelled or failed export removes the files it wrote
/// (EX9).
fn write(
    frames: &[Source],
    dest: &Path,
    options: Options,
    mut info: SequenceInfo,
    progress: &Progress<'_>,
) -> Result<Outcome, String> {
    let digits = digits(frames.len());
    let name = |index: usize, extension: &str| format!("frame_{:0digits$}.{extension}", index + 1);
    let extension = options.format.extension();
    info.pattern = format!("frame_%0{digits}d.{extension}");
    let outputs: Vec<PathBuf> = (0..frames.len())
        .map(|i| dest.join(name(i, extension)))
        .collect();
    let raw_outputs: Vec<Option<PathBuf>> = frames
        .iter()
        .enumerate()
        .map(|(i, source)| {
            let raw = source.raw.as_ref().filter(|_| copies_raw(options))?;
            let raw_extension = raw.extension()?.to_string_lossy();
            Some(dest.join(name(i, &raw_extension)))
        })
        .collect();

    let created = !dest.exists();
    let result = fs::create_dir_all(dest)
        .map_err(|e| write_error(dest, &e))
        .and_then(|()| write_frames(frames, &outputs, &raw_outputs, options, progress))
        .and_then(|outcome| {
            if outcome == Outcome::Finished {
                write_info(&dest.join(SEQUENCE_FILE), &info)?;
            }
            Ok(outcome)
        });

    if result != Ok(Outcome::Finished) {
        // Only files this export wrote are removed. The destination held
        // none of these names before (EX8).
        for path in outputs.iter().chain(raw_outputs.iter().flatten()) {
            let _ = fs::remove_file(path);
        }
        let _ = fs::remove_file(dest.join(SEQUENCE_FILE));
        if created {
            let _ = fs::remove_dir(dest);
        }
    }
    result
}

/// How many digits frame numbers have, so the files of a long sequence
/// still sort in order (EX1).
fn digits(count: usize) -> usize {
    MIN_DIGITS.max(count.to_string().len())
}

fn copies_raw(options: Options) -> bool {
    options.format == Format::Original && options.raw
}

/// Writes every frame, sharing the work between threads. Each image is read
/// once and the frames holding it are copies of the first one written
/// (EX3).
fn write_frames(
    frames: &[Source],
    outputs: &[PathBuf],
    raw_outputs: &[Option<PathBuf>],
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
        .map_or(1, |n| n.get())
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
                    let result =
                        write_group(source, group, outputs, raw_outputs, options, progress);
                    if let Err(e) = result {
                        stop.store(true, Ordering::Relaxed);
                        let mut failure = failure.lock().unwrap_or_else(|e| e.into_inner());
                        failure.get_or_insert(e);
                        return;
                    }
                }
            });
        }
    });

    if let Some(e) = failure.into_inner().unwrap_or_else(|e| e.into_inner()) {
        return Err(e);
    }
    if progress.cancel.load(Ordering::Relaxed) {
        return Ok(Outcome::Cancelled);
    }
    Ok(Outcome::Finished)
}

/// Writes the frames at `indices`, which all show `source`.
fn write_group(
    source: &Source,
    indices: &[usize],
    outputs: &[PathBuf],
    raw_outputs: &[Option<PathBuf>],
    options: Options,
    progress: &Progress<'_>,
) -> Result<(), String> {
    let first = &outputs[indices[0]];
    match options.format {
        Format::Original => copy(&source.jpeg, first)?,
        Format::Jpeg | Format::Png => {
            let image = scale(decode(&source.jpeg)?, options.height);
            encode(&image, options.format, first)?;
        }
    }
    for &index in indices {
        if index != indices[0] {
            copy(first, &outputs[index])?;
        }
        if let (Some(from), Some(to)) = (&source.raw, &raw_outputs[index]) {
            copy(from, to)?;
        }
        progress.written.fetch_add(1, Ordering::Relaxed);
        (progress.notify)();
    }
    Ok(())
}

fn copy(from: &Path, to: &Path) -> Result<(), String> {
    if !from.is_file() {
        return Err(t!(
            "export-error-read",
            path = from.display().to_string(),
            error = io::Error::from(io::ErrorKind::NotFound).to_string()
        ));
    }
    fs::copy(from, to)
        .map(|_| ())
        .map_err(|e| write_error(to, &e))
}

/// Decodes a captured JPEG and turns it upright according to its
/// orientation tag (EX10).
fn decode(path: &Path) -> Result<DynamicImage, String> {
    let read_error = |e: &dyn std::fmt::Display| {
        t!(
            "export-error-read",
            path = path.display().to_string(),
            error = e.to_string()
        )
    };
    let mut decoder = ImageReader::open(path)
        .and_then(ImageReader::with_guessed_format)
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
                .div_ceil(u64::from(image.height()))
                .max(1);
            let width = u32::try_from(width).unwrap_or(u32::MAX);
            image.resize_exact(width, height, FilterType::Lanczos3)
        }
        _ => image,
    }
}

fn encode(image: &DynamicImage, format: Format, path: &Path) -> Result<(), String> {
    let rgb = image.to_rgb8();
    let file = File::create(path).map_err(|e| write_error(path, &e))?;
    let mut writer = BufWriter::new(file);
    let result = match format {
        Format::Png => rgb.write_to(&mut writer, ImageFormat::Png),
        Format::Original | Format::Jpeg => {
            JpegEncoder::new_with_quality(&mut writer, JPEG_QUALITY).encode_image(&rgb)
        }
    };
    result.map_err(|e| write_error(path, &e))?;
    writer
        .into_inner()
        .map_err(|e| write_error(path, e.error()))
        .map(|_| ())
}

fn write_info(path: &Path, info: &SequenceInfo) -> Result<(), String> {
    let text = toml::to_string(info).map_err(|e| write_error(path, &e))?;
    fs::write(path, text).map_err(|e| write_error(path, &e))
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
