//! How much room an export takes, and how much the destination has (EX13).

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use super::{Format, Layout, Options, Plan, Source, encoded_len};

/// How many frames are written as JPEG or PNG to measure how large the
/// others come out.
const SAMPLES: usize = 3;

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

/// The space free on the disk `dest` is on, or would be made on.
pub fn free_space(dest: &Path) -> Option<u64> {
    if !dest.is_absolute() {
        return None;
    }
    let existing = dest.ancestors().find(|p| p.exists())?;
    fs4::available_space(existing).ok()
}

/// How much room writing `plan` with `options` takes, or `None` when no
/// frame can be read or `cancel` is set meanwhile.
pub fn measure(plan: &Plan, options: Options, cancel: &AtomicBool) -> Option<Size> {
    let frames = measure_frames(&plan.frames, options, cancel)?;
    if options.layout == Layout::Sequence {
        return Some(frames);
    }
    // The shots' sounds are copied beside their frames (EX17).
    let sounds = plan.shots.iter().flat_map(|shot| &shot.sounds);
    let sizes: Option<u64> = sounds
        .map(|sound| fs::metadata(&sound.path).ok().map(|m| m.len()))
        .sum();
    Some(match (frames, sizes) {
        (Size::Exact(frames), Some(sounds)) => Size::Exact(frames + sounds),
        (frames, sounds) => Size::About(frames.bytes() + sounds.unwrap_or(0)),
    })
}

fn measure_frames(frames: &[Source], options: Options, cancel: &AtomicBool) -> Option<Size> {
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
                let path = source.original();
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
                if let Ok(len) = encoded_len(source, options.format, options.height) {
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

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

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
        assert_eq!(
            measure_frames(&frames, options, &cancel),
            Some(Size::Exact(1200))
        );
        // A file that is gone is left out of a size that is no longer exact.
        let gone = source(&dir.path().join("gone.jpg").display().to_string());
        assert_eq!(
            measure_frames(&[a, gone], options, &cancel),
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
            ..Default::default()
        };
        let one = encoded_len(&frames[0], Format::Png, None).unwrap();
        assert_eq!(
            measure_frames(&frames, options, &cancel),
            Some(Size::About(one * 4))
        );
        // Nothing readable, nothing to go on.
        let unreadable = vec![source("missing.jpg")];
        assert_eq!(measure_frames(&unreadable, options, &cancel), None);
    }

    #[test]
    fn free_space_is_where_the_folder_would_be_made() {
        let dir = tempfile::tempdir().unwrap();
        let free = free_space(&dir.path().join("not").join("made").join("yet"));
        assert!(free.is_some_and(|f| f > 0));
        assert_eq!(free_space(Path::new("relative")), None);
    }
}
