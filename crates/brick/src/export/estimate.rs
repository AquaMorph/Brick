//! How much room an export takes, worked out in the background before it is
//! written, and how much the destination has (EX13).

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui;

use super::sequence::{self, Format, Options, Plan, Source};

/// How many frames are written as JPEG or PNG to measure how large the
/// others come out.
const SAMPLES: usize = 3;

/// How often the free space at the destination is looked at again.
const FREE_SPACE_EVERY: Duration = Duration::from_secs(2);

/// How much room an export takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Size {
    /// Known to the byte: the files copied as they are.
    Exact(u64),
    /// Worked out from a few frames written as JPEG or PNG.
    About(u64),
}

impl Size {
    pub fn bytes(self) -> u64 {
        match self {
            Size::Exact(bytes) | Size::About(bytes) => bytes,
        }
    }
}

type Key = (Arc<Plan>, Options);

/// The size of the export last asked for, worked out in the background.
#[derive(Default)]
pub struct Estimate {
    key: Option<Key>,
    size: Option<Size>,
    working: Option<Receiver<Option<Size>>>,
    /// Tells the thread working out an export no longer asked for to stop.
    cancel: Arc<AtomicBool>,
    free: Option<(PathBuf, Instant, Option<u64>)>,
}

impl Estimate {
    /// The size of writing `plan` with `options`, once it is known.
    /// Asking for another export starts working it out again.
    pub fn size(
        &mut self,
        ctx: &egui::Context,
        plan: &Arc<Plan>,
        options: Options,
    ) -> Option<Size> {
        // The height only changes JPEG and PNG frames.
        let options = match options.format {
            Format::Original => Options {
                height: None,
                ..options
            },
            Format::Jpeg | Format::Png => options,
        };
        let same = self
            .key
            .as_ref()
            .is_some_and(|(cached, o)| *o == options && Arc::ptr_eq(cached, plan));
        if !same {
            self.cancel.store(true, Ordering::Relaxed);
            let cancel = Arc::new(AtomicBool::new(false));
            self.cancel = Arc::clone(&cancel);
            self.key = Some((Arc::clone(plan), options));
            self.size = None;
            let (sender, receiver) = mpsc::channel();
            self.working = Some(receiver);
            let plan = Arc::clone(plan);
            let ctx = ctx.clone();
            thread::spawn(move || {
                let size =
                    brick_background::guarded(|| measure(&plan.frames, options, &cancel), |_| None);
                if !cancel.load(Ordering::Relaxed) {
                    let _ = sender.send(size);
                    ctx.request_repaint();
                }
            });
        }
        if let Some(receiver) = &self.working
            && let Ok(size) = receiver.try_recv()
        {
            self.size = size;
            self.working = None;
        }
        self.size
    }

    /// Whether the size is still being worked out.
    pub fn is_working(&self) -> bool {
        self.working.is_some()
    }

    /// The space free where `dest` is, or would be, made. Looked at again
    /// every few seconds, as other programs use the disk too.
    pub fn free_space(&mut self, dest: &Path) -> Option<u64> {
        if let Some((path, when, free)) = &self.free
            && path == dest
            && when.elapsed() < FREE_SPACE_EVERY
        {
            return *free;
        }
        let free = free_space(dest);
        self.free = Some((dest.to_owned(), Instant::now(), free));
        free
    }
}

impl Drop for Estimate {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

/// The space free on the disk `dest` is on, or would be made on.
fn free_space(dest: &Path) -> Option<u64> {
    if !dest.is_absolute() {
        return None;
    }
    let existing = dest.ancestors().find(|p| p.exists())?;
    fs4::available_space(existing).ok()
}

/// How much room writing `frames` with `options` takes, or `None` when no
/// frame can be read.
fn measure(frames: &[Source], options: Options, cancel: &AtomicBool) -> Option<Size> {
    if frames.is_empty() {
        return Some(Size::Exact(0));
    }
    match options.format {
        Format::Original => {
            // A held frame is written again for each frame it holds (EX3).
            let mut sizes: HashMap<&Path, Option<u64>> = HashMap::new();
            let mut total = 0;
            let mut exact = true;
            for source in frames {
                if cancel.load(Ordering::Relaxed) {
                    return None;
                }
                let path = sequence::original_path(source);
                let size = *sizes
                    .entry(path)
                    .or_insert_with(|| fs::metadata(path).ok().map(|m| m.len()));
                match size {
                    Some(size) => total += size,
                    None => exact = false,
                }
            }
            Some(if exact {
                Size::Exact(total)
            } else {
                Size::About(total)
            })
        }
        Format::Jpeg | Format::Png => {
            let mut measured = Vec::new();
            for source in samples(frames) {
                if cancel.load(Ordering::Relaxed) {
                    return None;
                }
                if let Ok(len) = sequence::encoded_len(source, options.format, options.height) {
                    measured.push(len);
                }
            }
            let each = measured.iter().sum::<u64>() / (measured.len() as u64).max(1);
            (!measured.is_empty()).then(|| Size::About(each * frames.len() as u64))
        }
    }
}

/// A few of the different images among `frames`, spread from the first to
/// the last.
fn samples(frames: &[Source]) -> Vec<&Source> {
    let mut seen = HashSet::new();
    let distinct: Vec<&Source> = frames.iter().filter(|s| seen.insert(*s)).collect();
    if distinct.len() <= SAMPLES {
        return distinct;
    }
    let last = distinct.len() - 1;
    (0..SAMPLES)
        .map(|i| distinct[i * last / (SAMPLES - 1)])
        .collect()
}

/// A number of bytes as people read it: "820 KB", "1.4 GB".
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1000.0 && unit < UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    let number = if unit == 0 || value >= 100.0 {
        format!("{value:.0}")
    } else {
        format!("{value:.1}")
    };
    t!("export-bytes", number = number, unit = UNITS[unit])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(name: &str) -> Source {
        Source {
            orientation: Default::default(),
            high_res: PathBuf::from(name),
            full: None,
        }
    }

    #[test]
    fn samples_spread_over_the_different_images() {
        let frames: Vec<Source> = ["a", "a", "b", "c", "c", "d", "e"]
            .iter()
            .map(|n| source(n))
            .collect();
        let names: Vec<_> = samples(&frames)
            .iter()
            .map(|s| s.high_res.display().to_string())
            .collect();
        assert_eq!(names, ["a", "c", "e"]);
        let two = [source("a"), source("b"), source("a")];
        assert_eq!(samples(&two).len(), 2);
    }

    #[test]
    fn original_size_counts_every_held_frame() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a.jpg");
        let b = dir.path().join("b.cr3");
        fs::write(&a, [0; 100]).unwrap();
        fs::write(&b, [0; 1000]).unwrap();
        let a = Source {
            orientation: Default::default(),
            high_res: a,
            full: None,
        };
        let b = Source {
            orientation: Default::default(),
            high_res: dir.path().join("b.jpg"),
            full: Some(b),
        };
        let options = Options::default();
        let cancel = AtomicBool::new(false);
        let frames = [a.clone(), a.clone(), b];
        assert_eq!(measure(&frames, options, &cancel), Some(Size::Exact(1200)));
        // A file that is gone is left out of a size that is no longer exact.
        let gone = source(&dir.path().join("gone.jpg").display().to_string());
        assert_eq!(
            measure(&[a, gone], options, &cancel),
            Some(Size::About(100))
        );
    }

    #[test]
    fn jpeg_size_is_measured_from_frames_written() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.jpg");
        image::RgbImage::from_fn(64, 32, |x, y| image::Rgb([x as u8 * 4, y as u8 * 8, 0]))
            .save(&path)
            .unwrap();
        let frames = vec![source(&path.display().to_string()); 4];
        let cancel = AtomicBool::new(false);
        let options = Options {
            format: Format::Png,
            height: None,
        };
        let one = sequence::encoded_len(&frames[0], Format::Png, None).unwrap();
        assert_eq!(
            measure(&frames, options, &cancel),
            Some(Size::About(one * 4))
        );
        // Nothing readable, nothing to go on.
        let unreadable = vec![source("missing.jpg")];
        assert_eq!(measure(&unreadable, options, &cancel), None);
    }

    #[test]
    fn free_space_is_where_the_folder_would_be_made() {
        let dir = tempfile::tempdir().unwrap();
        let free = free_space(&dir.path().join("not").join("made").join("yet"));
        assert!(free.is_some_and(|f| f > 0));
        assert_eq!(free_space(Path::new("relative")), None);
    }

    #[test]
    fn bytes_read_as_people_say_them() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(999), "999 B");
        assert_eq!(format_bytes(1_400), "1.4 KB");
        assert_eq!(format_bytes(820_000), "820 KB");
        assert_eq!(format_bytes(12_345_678), "12.3 MB");
        assert_eq!(format_bytes(1_400_000_000), "1.4 GB");
    }

    #[test]
    fn only_an_exact_shortfall_disables_export() {
        use crate::{export::ExportTab, ui_test};
        use brick_project::{FrameRate, Project};
        let dir = tempfile::tempdir().unwrap();
        let project =
            Project::create(&dir.path().join("Film"), "Film", FrameRate::default()).unwrap();
        let dest = dir.path().join("Frames");
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let plan = Arc::new(Plan {
            frames: vec![source("frame.jpg")],
            ..Default::default()
        });
        // Supply the cached estimates directly. No disk needs filling.
        for (size, disabled) in [
            (Size::Exact(101), true),
            (Size::Exact(100), false),
            (Size::About(101), false),
        ] {
            let mut tab = ExportTab {
                dest: dest.display().to_string(),
                ..Default::default()
            };
            tab.estimate.key = Some((plan.clone(), tab.options));
            tab.estimate.size = Some(size);
            tab.estimate.free = Some((dest.clone(), Instant::now(), Some(100)));
            let mut errors = vec![];
            let mut output = ctx.run_ui(Default::default(), |ui| {
                tab.export_button(ui, &project, &plan, &mut errors);
            });
            output.textures_delta.clear();
            assert_eq!(
                ui_test::named(&ctx, &output, &t!("export-start")).disabled,
                disabled,
                "{size:?}"
            );
            assert!(errors.is_empty());
        }
    }
}
