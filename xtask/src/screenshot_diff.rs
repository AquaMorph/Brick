//! Compares two sets of the website's screenshots (B32), drawn by the same
//! machine from two commits, and says which changed. The screenshots are
//! drawn the same to the pixel every time on one machine, so any pixel
//! that differs is a change the commit made.
//!
//! `cargo xtask screenshots --compare BEFORE AFTER OUT` writes, for each
//! screenshot that changed, the two versions and an image of the change into
//! OUT, and `OUT/summary.md`, a list of what changed in Markdown.

use std::fs::{self, File};
use std::io::BufWriter;
use std::path::Path;

/// One screenshot, or a size of the app's icon, as 8-bit RGBA.
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// What became of one screenshot.
#[derive(Debug, PartialEq)]
enum Change {
    Same,
    Added,
    Removed,
    /// Drawn at another size.
    Resized,
    /// The share of its pixels that differ, from 0 to 1.
    Pixels(f64),
}

pub fn run(before: &Path, after: &Path, out: &Path) -> Result<(), String> {
    fs::create_dir_all(out).map_err(|e| format!("cannot create {}: {e}", out.display()))?;
    let (old_names, new_names) = (pngs(before)?, pngs(after)?);
    if old_names.is_empty() || new_names.is_empty() {
        let empty = if old_names.is_empty() { before } else { after };
        return Err(format!("no screenshots to compare in {}", empty.display()));
    }
    let mut names: Vec<String> = old_names.iter().chain(&new_names).cloned().collect();
    names.sort();
    names.dedup();

    let mut lines = Vec::new();
    for name in &names {
        // Whether each is there is read from the listings, and each listed is
        // read, so one that cannot be read is an error, never "no change".
        let old = read_listed(&old_names, before, name)?;
        let new = read_listed(&new_names, after, name)?;
        let change = compare(old.as_ref(), new.as_ref());
        let stem = name.trim_end_matches(".png");
        let line = match &change {
            Change::Same => continue,
            Change::Added => format!("- `{name}` is new"),
            Change::Removed => format!("- `{name}` is no longer drawn"),
            Change::Resized => format!("- `{name}` is drawn at another size"),
            Change::Pixels(share) => {
                format!("- `{name}`: {:.2}% of its pixels changed", share * 100.0)
            }
        };
        lines.push(line);
        if let Some(old) = &old {
            write(&out.join(format!("{stem}-before.png")), old)?;
        }
        if let Some(new) = &new {
            write(&out.join(format!("{stem}-after.png")), new)?;
        }
        if let (Change::Pixels(_), Some(old), Some(new)) = (&change, &old, &new) {
            write(
                &out.join(format!("{stem}-change.png")),
                &highlight(old, new),
            )?;
        }
    }

    let summary = if lines.is_empty() {
        "No screenshot changed.\n".to_owned()
    } else {
        format!(
            "{} of {} screenshots changed. Each is in the run's artifact as it was and as it \
             is now, where there is one, and when it is drawn at the same size, with its \
             changed pixels in red.\n\n{}\n",
            lines.len(),
            names.len(),
            lines.join("\n")
        )
    };
    print!("{summary}");
    let path = out.join("summary.md");
    fs::write(&path, summary).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

/// The names of the PNG files in `dir`.
fn pngs(dir: &Path) -> Result<Vec<String>, String> {
    let fail = |e: std::io::Error| format!("cannot read {}: {e}", dir.display());
    let mut names = Vec::new();
    for entry in fs::read_dir(dir).map_err(fail)? {
        let name = entry.map_err(fail)?.file_name();
        let name = name
            .into_string()
            .map_err(|name| format!("{} holds a file named {name:?}", dir.display()))?;
        if name.ends_with(".png") {
            names.push(name);
        }
    }
    Ok(names)
}

fn compare(old: Option<&Picture>, new: Option<&Picture>) -> Change {
    match (old, new) {
        (None, None) => Change::Same,
        (None, Some(_)) => Change::Added,
        (Some(_), None) => Change::Removed,
        (Some(old), Some(new)) if (old.width, old.height) != (new.width, new.height) => {
            Change::Resized
        }
        (Some(old), Some(new)) => {
            let changed = old
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .zip(new.rgba.as_chunks::<4>().0)
                .filter(|(a, b)| a != b)
                .count();
            if changed == 0 {
                Change::Same
            } else {
                Change::Pixels(
                    changed as f64 / (u64::from(new.width) * u64::from(new.height)) as f64,
                )
            }
        }
    }
}

/// `new` faded, with each pixel that differs from `old` in red.
fn highlight(old: &Picture, new: &Picture) -> Picture {
    let rgba = old
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .zip(new.rgba.as_chunks::<4>().0)
        .flat_map(|(a, b)| {
            if a == b {
                let fade = |c: u8| 160 + c / 3;
                [fade(b[0]), fade(b[1]), fade(b[2]), 255]
            } else {
                [230, 30, 30, 255]
            }
        })
        .collect();
    Picture {
        width: new.width,
        height: new.height,
        rgba,
    }
}

fn read_listed(listed: &[String], dir: &Path, name: &str) -> Result<Option<Picture>, String> {
    if listed.iter().any(|listed| listed == name) {
        read(&dir.join(name)).map(Some)
    } else {
        Ok(None)
    }
}

fn read(path: &Path) -> Result<Picture, String> {
    let fail = |e: &dyn std::fmt::Display| format!("cannot read {}: {e}", path.display());
    let file = File::open(path).map_err(|e| fail(&e))?;
    let mut decoder = png::Decoder::new(std::io::BufReader::new(file));
    decoder.set_transformations(
        png::Transformations::normalize_to_color8() | png::Transformations::ALPHA,
    );
    let mut reader = decoder.read_info().map_err(|e| fail(&e))?;
    let mut buffer = vec![
        0;
        reader
            .output_buffer_size()
            .ok_or_else(|| fail(&"too large"))?
    ];
    let info = reader.next_frame(&mut buffer).map_err(|e| fail(&e))?;
    buffer.truncate(info.buffer_size());
    let rgba = match info.color_type {
        png::ColorType::Rgba => buffer,
        png::ColorType::GrayscaleAlpha => buffer
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|&[gray, alpha]| [gray, gray, gray, alpha])
            .collect(),
        other => return Err(fail(&format!("unexpected color type {other:?}"))),
    };
    Ok(Picture {
        width: info.width,
        height: info.height,
        rgba,
    })
}

/// Writes `picture` as a PNG.
pub fn write(path: &Path, picture: &Picture) -> Result<(), String> {
    let fail = |e: &dyn std::fmt::Display| format!("cannot write {}: {e}", path.display());
    let file = File::create(path).map_err(|e| fail(&e))?;
    let mut encoder = png::Encoder::new(BufWriter::new(file), picture.width, picture.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| fail(&e))?;
    writer.write_image_data(&picture.rgba).map_err(|e| fail(&e))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(width: u32, height: u32, rgba: &[u8]) -> Picture {
        Picture {
            width,
            height,
            rgba: rgba.to_vec(),
        }
    }

    #[test]
    fn changes_are_named() {
        let a = picture(2, 1, &[1, 2, 3, 255, 4, 5, 6, 255]);
        let b = picture(2, 1, &[1, 2, 3, 255, 4, 5, 7, 255]);
        let wide = picture(1, 2, &[1, 2, 3, 255, 4, 5, 6, 255]);
        assert_eq!(compare(Some(&a), Some(&a)), Change::Same);
        assert_eq!(compare(Some(&a), Some(&b)), Change::Pixels(0.5));
        assert_eq!(compare(Some(&a), Some(&wide)), Change::Resized);
        assert_eq!(compare(None, Some(&a)), Change::Added);
        assert_eq!(compare(Some(&a), None), Change::Removed);
    }

    #[test]
    fn screenshots_round_trip_and_are_compared() {
        let dir =
            std::env::temp_dir().join(format!("brick-screenshot-diff-{}", std::process::id()));
        let (before, after, out) = (dir.join("before"), dir.join("after"), dir.join("out"));
        for d in [&before, &after] {
            fs::create_dir_all(d).unwrap();
        }
        let a = picture(2, 1, &[1, 2, 3, 255, 4, 5, 6, 255]);
        let b = picture(2, 1, &[1, 2, 3, 255, 9, 9, 9, 255]);
        write(&before.join("same.png"), &a).unwrap();
        write(&after.join("same.png"), &a).unwrap();
        write(&before.join("tab.png"), &a).unwrap();
        write(&after.join("tab.png"), &b).unwrap();
        write(&after.join("new.png"), &a).unwrap();
        run(&before, &after, &out).unwrap();
        let summary = fs::read_to_string(out.join("summary.md")).unwrap();
        assert!(
            summary.starts_with("2 of 3 screenshots changed."),
            "{summary}"
        );
        assert!(summary.contains("`tab.png`: 50.00% of its pixels changed"));
        assert!(summary.contains("`new.png` is new"));
        assert!(!summary.contains("same.png"));
        assert_eq!(read(&out.join("tab-after.png")).unwrap().rgba, b.rgba);
        assert!(out.join("tab-change.png").is_file());
        // Nothing drawn, or nothing there, is an error, not "no change".
        let empty = dir.join("empty");
        fs::create_dir_all(&empty).unwrap();
        assert!(run(&empty, &after, &out).is_err());
        assert!(run(&dir.join("missing"), &after, &out).is_err());
        // A screenshot listed but unreadable is an error too, such as one
        // that is a link to nothing, which is no file to look at.
        #[cfg(unix)]
        {
            let gone = dir.join("gone.png");
            std::os::unix::fs::symlink(&gone, before.join("linked.png")).unwrap();
            std::os::unix::fs::symlink(&gone, after.join("linked.png")).unwrap();
            assert!(run(&before, &after, &out).is_err());
            fs::remove_file(before.join("linked.png")).unwrap();
            fs::remove_file(after.join("linked.png")).unwrap();
        }
        fs::write(before.join("broken.png"), b"not a png").unwrap();
        fs::write(after.join("broken.png"), b"not a png").unwrap();
        assert!(run(&before, &after, &out).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }
}
