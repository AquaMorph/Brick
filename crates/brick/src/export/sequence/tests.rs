use std::collections::BTreeMap;
use std::io::Cursor;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use super::*;
use crate::camera::{Capture, Original};
use crate::export::ExportTab;
use brick_project::FrameRate;

fn jpeg(width: u32, height: u32, shade: u8) -> Vec<u8> {
    let image = image::RgbImage::from_pixel(width, height, image::Rgb([shade, 40, 20]));
    let mut bytes = Vec::new();
    JpegEncoder::new(Cursor::new(&mut bytes))
        .encode_image(&image)
        .unwrap();
    bytes
}

/// A capture whose final image is a RAW file holding a 128x96 JPEG, or a
/// 128x96 JPEG, with a 64x48 preview.
fn capture(shade: u8, raw: bool) -> Capture {
    let full = jpeg(128, 96, shade);
    Capture {
        orientation: Default::default(),
        full: if raw {
            Original {
                extension: "cr3".to_owned(),
                data: brick_camera::raw::cr3(&full, &[shade; 16]),
            }
        } else {
            Original {
                extension: "jpg".to_owned(),
                data: full,
            }
        },
        high_res: jpeg(64, 48, shade),
    }
}

fn new_project() -> (tempfile::TempDir, Project) {
    let dir = tempfile::tempdir().unwrap();
    let project = Project::create(&dir.path().join("Film"), "Film", FrameRate::default()).unwrap();
    (dir, project)
}

/// A take with `count` frames, the second of them held once.
fn take_with_frames(project: &mut Project, shot: ShotId, count: u8, raw: bool) -> TakeId {
    let take = project.add_take(shot).unwrap();
    for shade in 0..count {
        project
            .add_frame_now(take, usize::MAX, &capture(shade * 40, raw), None)
            .unwrap();
    }
    let mut frames = project.take(take).unwrap().frames().to_vec();
    if frames.len() > 1 {
        frames.insert(1, frames[1]);
    }
    project.set_frames(take, frames).unwrap();
    take
}

fn info() -> SequenceInfo {
    SequenceInfo {
        project: "Film".into(),
        frame_rate: 12,
        frame_count: 0,
        pattern: String::new(),
    }
}

fn run(frames: &[Source], dest: &Path, options: Options, cancel: bool) -> Result<Outcome, String> {
    let written = AtomicUsize::new(0);
    let cancel = AtomicBool::new(cancel);
    let progress = Progress {
        written: &written,
        cancel: &cancel,
        notify: &|| {},
    };
    let mut info = info();
    info.frame_count = frames.len();
    write(frames, dest, options, info, &progress)
}

/// Every file under `root` with its contents, the lock file aside.
fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut stack = vec![root.to_owned()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else if path.file_name().unwrap() != ".lock" {
                files.insert(path.clone(), fs::read(&path).unwrap());
            }
        }
    }
    files
}

/// The color at `(x, y)` of an exported image, as a share of its width
/// and height.
fn color_at(path: &Path, x: f32, y: f32) -> [u8; 3] {
    let image = image::open(path).unwrap().to_rgb8();
    let at = |share: f32, size: u32| ((share * size as f32) as u32).min(size - 1);
    image
        .get_pixel(at(x, image.width()), at(y, image.height()))
        .0
}

/// Whether two colors are the same but for what JPEG compression changes.
fn alike(a: [u8; 3], b: [u8; 3]) -> bool {
    a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 8)
}

/// `jpeg` with an Exif orientation tag saying it is to be shown turned a
/// quarter turn clockwise, as a camera held on its side writes it.
fn turned(jpeg: &[u8]) -> Vec<u8> {
    let mut exif = b"Exif\0\0".to_vec();
    // Big endian, with the first directory right after the header.
    exif.extend_from_slice(b"MM\0\x2a\0\0\0\x08");
    // One entry: the orientation, a short, 6.
    exif.extend_from_slice(&1u16.to_be_bytes());
    exif.extend_from_slice(&0x0112u16.to_be_bytes());
    exif.extend_from_slice(&3u16.to_be_bytes());
    exif.extend_from_slice(&1u32.to_be_bytes());
    exif.extend_from_slice(&[0, 6, 0, 0]);
    // No next directory.
    exif.extend_from_slice(&0u32.to_be_bytes());
    // After the start of image marker, an APP1 segment holding it.
    let mut out = jpeg[..2].to_vec();
    out.extend_from_slice(&[0xFF, 0xE1]);
    out.extend_from_slice(&u16::try_from(exif.len() + 2).unwrap().to_be_bytes());
    out.extend_from_slice(&exif);
    out.extend_from_slice(&jpeg[2..]);
    out
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn redraws_reuse_the_plan_until_the_scope_or_sequence_changes() {
    let (_dir, mut project) = new_project();
    let scene = project.add_scene("One").unwrap();
    let shot = project.add_shot(scene, "Wide").unwrap();
    let first = take_with_frames(&mut project, shot, 2, false);
    let second = take_with_frames(&mut project, shot, 1, true);
    project.set_chosen_take(shot, Some(first.take)).unwrap();
    let mut tab = ExportTab::default();
    let film = tab.plan(&project);
    assert!(Arc::ptr_eq(&film, &tab.plan(&project)));
    project.set_take_notes(first, "Good").unwrap();
    project.set_shot_notes(shot, "Opening").unwrap();
    tab.options.format = Format::Png;
    assert!(Arc::ptr_eq(&film, &tab.plan(&project)));

    // A new frame order of the same length must still invalidate the plan.
    project.set_frames(first, vec![2, 2, 1]).unwrap();
    let reordered = tab.plan(&project);
    assert_eq!(reordered.frames[0], film.frames[1]);
    assert_eq!(reordered.frames[2], film.frames[0]);
    assert!(Arc::ptr_eq(&reordered, &tab.plan(&project)));
    project.set_chosen_take(shot, Some(second.take)).unwrap();
    assert_eq!(tab.plan(&project).takes, [second]);
    tab.select(Scope::Take(first));
    assert_eq!(tab.plan(&project).takes, [first]);
    project
        .add_frame_now(first, 0, &capture(60, false), None)
        .unwrap();
    assert_eq!(tab.plan(&project).frames.len(), 4);
    // A background job holding the previous plan keeps its snapshot.
    assert_eq!(film.frames.len(), 3);
    assert!(film.frames[0].high_res.ends_with("000001.jpg"));
}

#[test]
fn cached_plan_follows_paths_and_hierarchy_edits() {
    let (_dir, mut project) = new_project();
    let mut tab = ExportTab::default();
    let scene = project.add_scene("One").unwrap();
    assert!(tab.plan(&project).parts.is_empty());
    let shot = project.add_shot(scene, "Wide").unwrap();
    assert_eq!(tab.plan(&project).skipped, [shot]);
    let take = take_with_frames(&mut project, shot, 1, false);
    project.set_chosen_take(shot, Some(take.take)).unwrap();
    assert_eq!(tab.plan(&project).takes, [take]);
    project.rename_scene(scene, "Two").unwrap();
    assert!(tab.plan(&project).frames[0].high_res.is_file());
    project.rename_shot(shot, "Close").unwrap();
    assert!(tab.plan(&project).frames[0].high_res.is_file());
    let other = project.add_scene("Other").unwrap();
    let moved = project.move_shot_to(shot, other, 0).unwrap();
    assert_eq!(tab.plan(&project).takes, [moved.take(take.take)]);
    project.remove_take(moved.take(take.take)).unwrap();
    assert_eq!(tab.plan(&project).skipped, [moved]);
    project.remove_scene(other).unwrap();
    assert!(tab.plan(&project).parts.is_empty());
}

#[test]
fn take_plan_repeats_held_frames_in_order() {
    let (_dir, mut project) = new_project();
    let scene = project.add_scene("One").unwrap();
    let shot = project.add_shot(scene, "Wide").unwrap();
    let take = take_with_frames(&mut project, shot, 3, false);

    let plan = Plan::new(&project, Scope::Take(take));
    let numbers: Vec<String> = plan
        .frames
        .iter()
        .map(|s| {
            s.high_res
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    assert_eq!(
        numbers,
        ["000001.jpg", "000002.jpg", "000002.jpg", "000003.jpg"]
    );
    assert_eq!(plan.takes, [take]);
    assert!(plan.skipped.is_empty());
}

#[test]
fn film_plan_uses_chosen_takes_and_names_shots_without_one() {
    let (_dir, mut project) = new_project();
    let first = project.add_scene("One").unwrap();
    let second = project.add_scene("Two").unwrap();
    let wide = project.add_shot(first, "Wide").unwrap();
    let close = project.add_shot(first, "Close").unwrap();
    let insert = project.add_shot(second, "Insert").unwrap();

    take_with_frames(&mut project, wide, 1, false);
    let chosen = take_with_frames(&mut project, wide, 2, false);
    project.set_chosen_take(wide, Some(chosen.take)).unwrap();
    take_with_frames(&mut project, close, 2, false);
    let last = take_with_frames(&mut project, insert, 1, false);
    project.set_chosen_take(insert, Some(last.take)).unwrap();

    let film = Plan::new(&project, Scope::Film);
    assert_eq!(film.takes, [chosen, last]);
    assert_eq!(film.skipped, [close]);
    assert_eq!(film.frames.len(), 3 + 1);

    let scene = Plan::new(&project, Scope::Scene(first));
    assert_eq!(scene.takes, [chosen]);
    assert_eq!(scene.skipped, [close]);

    let shot = Plan::new(&project, Scope::Shot(close));
    assert!(shot.frames.is_empty());
    assert_eq!(shot.skipped, [close]);
}

#[test]
fn plan_parts_play_in_film_order_with_the_shots_left_out() {
    let (_dir, mut project) = new_project();
    let scene = project.add_scene("One").unwrap();
    let wide = project.add_shot(scene, "Wide").unwrap();
    let close = project.add_shot(scene, "Close").unwrap();
    let insert = project.add_shot(scene, "Insert").unwrap();
    let first = take_with_frames(&mut project, wide, 2, false);
    project.set_chosen_take(wide, Some(first.take)).unwrap();
    let last = take_with_frames(&mut project, insert, 1, false);
    project.set_chosen_take(insert, Some(last.take)).unwrap();

    let film = Plan::new(&project, Scope::Film);
    assert_eq!(
        film.parts,
        [
            Part::Take {
                take: first,
                start: 0,
                len: 3,
            },
            Part::Missing(close),
            Part::Take {
                take: last,
                start: 3,
                len: 1,
            },
        ]
    );
    // Each frame is found in its take, holds included (EX3).
    assert_eq!(film.locate(0), Some((first, 0)));
    assert_eq!(film.locate(2), Some((first, 2)));
    assert_eq!(film.locate(3), Some((last, 0)));
    assert_eq!(film.locate(4), None);
}

#[test]
fn destination_must_be_empty_and_outside_the_project() {
    let (dir, project) = new_project();
    let root = project.root();
    assert!(check_destination(root, Path::new("")).is_err());
    assert!(check_destination(root, Path::new("relative/frames")).is_err());
    assert!(check_destination(root, root).is_err());
    assert!(check_destination(root, &root.join("not_yet/frames")).is_err());

    let missing = dir.path().join("out/frames");
    assert!(check_destination(root, &missing).is_ok());

    let empty = dir.path().join("empty");
    fs::create_dir(&empty).unwrap();
    fs::write(empty.join(".DS_Store"), b"").unwrap();
    assert!(check_destination(root, &empty).is_ok());

    fs::write(empty.join("frame_00001.jpg"), b"old").unwrap();
    assert!(check_destination(root, &empty).is_err());

    let file = dir.path().join("file");
    fs::write(&file, b"").unwrap();
    assert!(check_destination(root, &file).is_err());
}

#[test]
fn original_export_copies_files_unchanged_and_writes_holds_separately() {
    let (dir, mut project) = new_project();
    let scene = project.add_scene("One").unwrap();
    let shot = project.add_shot(scene, "Wide").unwrap();
    let take = take_with_frames(&mut project, shot, 3, true);
    let before = snapshot(project.root());

    let plan = Plan::new(&project, Scope::Take(take));
    let dest = dir.path().join("out");
    let options = Options {
        format: Format::Original,
        height: None,
    };
    assert_eq!(
        run(&plan.frames, &dest, options, false),
        Ok(Outcome::Finished)
    );

    assert_eq!(
        names(&dest),
        [
            "frame_00001.cr3",
            "frame_00002.cr3",
            "frame_00003.cr3",
            "frame_00004.cr3",
            "sequence.txt",
        ]
    );
    for (index, source) in plan.frames.iter().enumerate() {
        let n = index + 1;
        let raw = fs::read(dest.join(format!("frame_{n:05}.cr3"))).unwrap();
        assert_eq!(raw, fs::read(source.full.as_ref().unwrap()).unwrap());
    }

    let text = fs::read_to_string(dest.join(SEQUENCE_FILE)).unwrap();
    let info: toml::Table = toml::from_str(&text).unwrap();
    assert_eq!(info["frame_rate"].as_integer(), Some(12));
    assert_eq!(info["frame_count"].as_integer(), Some(4));
    assert_eq!(info["pattern"].as_str(), Some("frame_%05d.cr3"));

    // Export never changes the project (EX5).
    assert_eq!(snapshot(project.root()), before);
}

/// EX4: frames keep their final image's extension, so a take captured
/// partly as RAW and partly as JPEG gives both.
#[test]
fn original_export_keeps_each_extension() {
    let (dir, mut project) = new_project();
    let scene = project.add_scene("One").unwrap();
    let shot = project.add_shot(scene, "Wide").unwrap();
    let take = project.add_take(shot).unwrap();
    project
        .add_frame_now(take, usize::MAX, &capture(10, true), None)
        .unwrap();
    project
        .add_frame_now(take, usize::MAX, &capture(20, false), None)
        .unwrap();
    let plan = Plan::new(&project, Scope::Take(take));
    let dest = dir.path().join("out");
    assert_eq!(
        run(&plan.frames, &dest, Options::default(), false),
        Ok(Outcome::Finished)
    );
    assert_eq!(
        names(&dest),
        ["frame_00001.cr3", "frame_00002.jpg", "sequence.txt"]
    );
    let text = fs::read_to_string(dest.join(SEQUENCE_FILE)).unwrap();
    let info: toml::Table = toml::from_str(&text).unwrap();
    assert_eq!(info["pattern"].as_str(), Some("frame_%05d.*"));
}

/// EX10: a RAW frame is written from the full size JPEG it holds, not its
/// preview, and from its preview when it holds none.
#[test]
fn raw_frames_are_written_from_the_jpeg_they_hold() {
    let (dir, mut project) = new_project();
    let scene = project.add_scene("One").unwrap();
    let shot = project.add_shot(scene, "Wide").unwrap();
    let take = take_with_frames(&mut project, shot, 1, true);
    let mut frames = Plan::new(&project, Scope::Take(take)).frames;
    let options = Options {
        format: Format::Png,
        height: None,
    };
    let dest = dir.path().join("out");
    assert_eq!(run(&frames, &dest, options, false), Ok(Outcome::Finished));
    let image = image::open(dest.join("frame_00001.png")).unwrap();
    assert_eq!((image.width(), image.height()), (128, 96));

    // One that holds no JPEG, or a damaged one, is written from its preview.
    let damaged = brick_camera::raw::cr3(&[0xff, 0xd8, 0xff, 0xe0, 0, 0, 0, 0], b"sensor data");
    assert!(brick_camera::raw::embedded_jpeg(&damaged).is_some());
    for (name, data) in [("none", b"sensor data".to_vec()), ("damaged", damaged)] {
        let unreadable = dir.path().join(format!("{name}.cr3"));
        fs::write(&unreadable, data).unwrap();
        frames[0].full = Some(unreadable);
        let dest = dir.path().join(name);
        assert_eq!(run(&frames, &dest, options, false), Ok(Outcome::Finished));
        let image = image::open(dest.join("frame_00001.png")).unwrap();
        assert_eq!((image.width(), image.height()), (64, 48));
    }
}

#[test]
fn reencoded_frames_are_scaled_down_but_never_up() {
    let (dir, mut project) = new_project();
    let scene = project.add_scene("One").unwrap();
    let shot = project.add_shot(scene, "Wide").unwrap();
    let take = take_with_frames(&mut project, shot, 2, false);
    let plan = Plan::new(&project, Scope::Take(take));

    let png = dir.path().join("png");
    let options = Options {
        format: Format::Png,
        height: Some(24),
    };
    assert_eq!(
        run(&plan.frames, &png, options, false),
        Ok(Outcome::Finished)
    );
    assert_eq!(
        names(&png),
        [
            "frame_00001.png",
            "frame_00002.png",
            "frame_00003.png",
            "sequence.txt"
        ]
    );
    let image = image::open(png.join("frame_00002.png")).unwrap();
    assert_eq!((image.width(), image.height()), (32, 24));
    let held = fs::read(png.join("frame_00003.png")).unwrap();
    assert_eq!(held, fs::read(png.join("frame_00002.png")).unwrap());

    let jpeg = dir.path().join("jpeg");
    let options = Options {
        format: Format::Jpeg,
        height: Some(1080),
    };
    assert_eq!(
        run(&plan.frames, &jpeg, options, false),
        Ok(Outcome::Finished)
    );
    let image = image::open(jpeg.join("frame_00001.jpg")).unwrap();
    assert_eq!((image.width(), image.height()), (128, 96));
}

/// EX10: each frame is written in its own colors, in the order it plays,
/// its holds repeating it.
#[test]
fn reencoded_frames_keep_their_colors_and_order() {
    let (dir, mut project) = new_project();
    let scene = project.add_scene("One").unwrap();
    let shot = project.add_shot(scene, "Wide").unwrap();
    // Shades 0, 40, 40 held, and 80.
    let take = take_with_frames(&mut project, shot, 3, false);
    let plan = Plan::new(&project, Scope::Take(take));
    for (format, extension) in [(Format::Png, "png"), (Format::Jpeg, "jpg")] {
        let dest = dir.path().join(extension);
        let options = Options {
            format,
            height: None,
        };
        assert_eq!(
            run(&plan.frames, &dest, options, false),
            Ok(Outcome::Finished)
        );
        for (n, shade) in [(1, 0), (2, 40), (3, 40), (4, 80)] {
            let color = color_at(&dest.join(format!("frame_{n:05}.{extension}")), 0.5, 0.5);
            assert!(alike(color, [shade, 40, 20]), "{extension} {n}: {color:?}");
        }
    }
}

/// EX10: a frame captured with the camera on its side is written upright.
#[test]
fn frames_are_written_upright() {
    let (dir, mut project) = new_project();
    let scene = project.add_scene("One").unwrap();
    let shot = project.add_shot(scene, "Wide").unwrap();
    let take = project.add_take(shot).unwrap();
    // Red on the left half and blue on the right, as stored.
    let picture = image::RgbImage::from_fn(128, 96, |x, _| {
        if x < 64 {
            image::Rgb([200, 40, 20])
        } else {
            image::Rgb([20, 40, 200])
        }
    });
    let mut stored = Vec::new();
    JpegEncoder::new(Cursor::new(&mut stored))
        .encode_image(&picture)
        .unwrap();
    let capture = Capture {
        orientation: Default::default(),
        full: Original {
            extension: "jpg".to_owned(),
            data: turned(&stored),
        },
        high_res: jpeg(64, 48, 0),
    };
    project.add_frame_now(take, 0, &capture, None).unwrap();
    let plan = Plan::new(&project, Scope::Take(take));
    let dest = dir.path().join("out");
    let options = Options {
        format: Format::Png,
        height: None,
    };
    assert_eq!(
        run(&plan.frames, &dest, options, false),
        Ok(Outcome::Finished)
    );
    let frame = dest.join("frame_00001.png");
    let image = image::open(&frame).unwrap();
    assert_eq!((image.width(), image.height()), (96, 128));
    // Turned a quarter clockwise, the left half is on top.
    assert!(alike(color_at(&frame, 0.5, 0.25), [200, 40, 20]));
    assert!(alike(color_at(&frame, 0.5, 0.75), [20, 40, 200]));
}

/// C19, EX10: a frame taken with the camera upside down is written turned
/// as JPEG or PNG, as its preview was, and as the camera made it as an
/// original.
#[test]
fn frames_of_a_camera_mounted_upside_down_are_written_turned() {
    let (dir, mut project) = new_project();
    let scene = project.add_scene("One").unwrap();
    let shot = project.add_shot(scene, "Wide").unwrap();
    let take = project.add_take(shot).unwrap();
    // Red on the left half and blue on the right, as the camera gave it.
    let picture = image::RgbImage::from_fn(128, 96, |x, _| {
        if x < 64 {
            image::Rgb([200, 40, 20])
        } else {
            image::Rgb([20, 40, 200])
        }
    });
    let mut stored = Vec::new();
    JpegEncoder::new(Cursor::new(&mut stored))
        .encode_image(&picture)
        .unwrap();
    for raw in [false, true] {
        let capture = Capture {
            orientation: Orientation {
                upside_down: true,
                mirrored: false,
            },
            full: if raw {
                Original {
                    extension: "cr3".to_owned(),
                    data: brick_camera::raw::cr3(&stored, &[1; 16]),
                }
            } else {
                Original {
                    extension: "jpg".to_owned(),
                    data: stored.clone(),
                }
            },
            high_res: jpeg(64, 48, 0),
        };
        project.add_frame_now(take, 9, &capture, None).unwrap();
    }
    let plan = Plan::new(&project, Scope::Take(take));
    for (format, extension) in [(Format::Png, "png"), (Format::Jpeg, "jpg")] {
        let dest = dir.path().join(extension);
        let options = Options {
            format,
            height: None,
        };
        assert_eq!(
            run(&plan.frames, &dest, options, false),
            Ok(Outcome::Finished)
        );
        for n in 1..=2 {
            let frame = dest.join(format!("frame_{n:05}.{extension}"));
            assert!(alike(color_at(&frame, 0.25, 0.5), [20, 40, 200]));
            assert!(alike(color_at(&frame, 0.75, 0.5), [200, 40, 20]));
        }
    }
    let dest = dir.path().join("originals");
    let options = Options {
        format: Format::Original,
        height: None,
    };
    assert_eq!(
        run(&plan.frames, &dest, options, false),
        Ok(Outcome::Finished)
    );
    assert_eq!(fs::read(dest.join("frame_00001.jpg")).unwrap(), stored);
}

#[test]
fn canceled_export_removes_what_it_wrote() {
    let (dir, mut project) = new_project();
    let scene = project.add_scene("One").unwrap();
    let shot = project.add_shot(scene, "Wide").unwrap();
    let take = take_with_frames(&mut project, shot, 2, false);
    let plan = Plan::new(&project, Scope::Take(take));

    let dest = dir.path().join("out");
    assert_eq!(
        run(&plan.frames, &dest, Options::default(), true),
        Ok(Outcome::Canceled)
    );
    assert!(!dest.exists());
}

#[test]
fn cancel_keeps_files_added_while_the_export_runs() {
    let (dir, mut project) = new_project();
    let scene = project.add_scene("One").unwrap();
    let shot = project.add_shot(scene, "Wide").unwrap();
    let take = take_with_frames(&mut project, shot, 1, false);
    project.set_frames(take, vec![1, 1]).unwrap();
    let plan = Plan::new(&project, Scope::Take(take));
    let dest = dir.path().join("images");
    check_destination(project.root(), &dest).unwrap();
    let cancel = AtomicBool::new(false);
    let progress = Progress {
        written: &AtomicUsize::new(0),
        cancel: &cancel,
        notify: &|| {
            fs::write(dest.join(SEQUENCE_FILE), "another file").unwrap();
            fs::write(dest.join("frame_00002.jpg"), "keep").unwrap();
            cancel.store(true, Ordering::Relaxed);
        },
    };
    assert_eq!(
        write(&plan.frames, &dest, Options::default(), info(), &progress),
        Ok(Outcome::Canceled)
    );
    assert_eq!(names(&dest), ["frame_00002.jpg", SEQUENCE_FILE]);
    assert_eq!(fs::read(dest.join(SEQUENCE_FILE)).unwrap(), b"another file");
    assert_eq!(fs::read(dest.join("frame_00002.jpg")).unwrap(), b"keep");
}

#[test]
fn cleanup_leaves_a_replacement_at_the_same_path() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("frame_00001.jpg");
    let output = Output::new(path.clone());
    output.write(|file| file.write_all(b"export")).unwrap();
    fs::rename(&path, dir.path().join("moved.jpg")).unwrap();
    fs::write(&path, b"replacement").unwrap();
    output.cleanup();
    assert_eq!(fs::read(path).unwrap(), b"replacement");
}

#[test]
fn cleanup_removes_partial_files_after_a_write_error() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("frame_00001.jpg");
    let output = Output::new(path.clone());
    let result = output.write(|file| {
        file.write_all(b"partial")?;
        Err(io::Error::other("disk full"))
    });
    assert!(result.is_err());
    output.cleanup();
    assert!(!path.exists());
}

#[test]
fn a_late_collision_never_overwrites_or_removes_another_file() {
    let (dir, mut project) = new_project();
    let scene = project.add_scene("One").unwrap();
    let shot = project.add_shot(scene, "Wide").unwrap();
    let take = take_with_frames(&mut project, shot, 1, false);
    project.set_frames(take, vec![1, 1]).unwrap();
    let plan = Plan::new(&project, Scope::Take(take));
    for (format, name) in [
        (Format::Original, "frame_00001.jpg"),
        (Format::Jpeg, "frame_00002.jpg"),
        (Format::Png, "frame_00001.png"),
        (Format::Original, SEQUENCE_FILE),
    ] {
        let dest = dir.path().join(format!("out-{name}"));
        fs::create_dir(&dest).unwrap();
        check_destination(project.root(), &dest).unwrap();
        fs::write(dest.join(name), "keep").unwrap();
        let options = Options {
            format,
            height: None,
        };
        assert!(run(&plan.frames, &dest, options, false).is_err());
        assert_eq!(names(&dest), [name]);
        assert_eq!(fs::read(dest.join(name)).unwrap(), b"keep");
    }
}

#[test]
fn failed_export_removes_what_it_wrote_and_keeps_the_destination() {
    let (dir, mut project) = new_project();
    let scene = project.add_scene("One").unwrap();
    let shot = project.add_shot(scene, "Wide").unwrap();
    let take = take_with_frames(&mut project, shot, 2, false);
    let mut frames = Plan::new(&project, Scope::Take(take)).frames;
    frames.push(Source {
        orientation: Default::default(),
        high_res: dir.path().join("missing.jpg"),
        full: None,
    });

    let dest = dir.path().join("out");
    fs::create_dir(&dest).unwrap();
    fs::write(dest.join(".hidden"), b"keep").unwrap();
    assert!(run(&frames, &dest, Options::default(), false).is_err());
    assert_eq!(names(&dest), [".hidden"]);
}

#[test]
fn frame_numbers_widen_for_long_sequences() {
    assert_eq!(digits(1), 5);
    assert_eq!(digits(99_999), 5);
    assert_eq!(digits(100_000), 6);
}

#[test]
fn job_runs_in_the_background() {
    let (dir, mut project) = new_project();
    project
        .set_frame_rate(FrameRate::try_from(12).unwrap())
        .unwrap();
    let scene = project.add_scene("One").unwrap();
    let shot = project.add_shot(scene, "Wide").unwrap();
    let take = take_with_frames(&mut project, shot, 3, false);
    let plan = Arc::new(Plan::new(&project, Scope::Take(take)));

    let dest = dir.path().join("out");
    let job = Job::start(
        &project,
        Arc::clone(&plan),
        dest.clone(),
        Options::default(),
        || {},
    )
    .unwrap();
    let started = Instant::now();
    let result = loop {
        if let Some(result) = job.poll() {
            break result;
        }
        assert!(started.elapsed() < Duration::from_secs(30));
        thread::sleep(Duration::from_millis(5));
    };
    assert_eq!(result, Ok(Outcome::Finished));
    assert_eq!(job.written(), 4);
    assert_eq!(job.total(), 4);
    // The sequence file has the project's name and frame rate (EX6).
    let text = fs::read_to_string(dest.join(SEQUENCE_FILE)).unwrap();
    let info: toml::Table = toml::from_str(&text).unwrap();
    assert_eq!(info["project"].as_str(), Some("Film"));
    assert_eq!(info["frame_rate"].as_integer(), Some(12));
    assert_eq!(info["frame_count"].as_integer(), Some(4));

    // The finished export is not empty, so a second one is refused there.
    assert!(Job::start(&project, plan, dest, Options::default(), || {}).is_err());
}

#[test]
fn canceling_a_running_export_releases_the_tab_and_cleans_up() {
    let (dir, mut project) = new_project();
    let scene = project.add_scene("One").unwrap();
    let shot = project.add_shot(scene, "Wide").unwrap();
    let take = take_with_frames(&mut project, shot, 1, false);
    // One image with holds is one worker group. Pause after the first
    // write, so even the fastest disk cannot race the cancel request.
    project.set_frames(take, vec![1; 4]).unwrap();
    let plan = Arc::new(Plan::new(&project, Scope::Take(take)));
    let dest = dir.path().join("out");
    let (started, first) = mpsc::channel();
    let (resume, wait) = mpsc::channel();
    let wait = Mutex::new(Some(wait));
    let job = Job::start(
        &project,
        plan,
        dest.clone(),
        Options::default(),
        move || {
            if let Some(wait) = wait.lock().unwrap().take() {
                started.send(()).unwrap();
                wait.recv_timeout(Duration::from_secs(10)).unwrap();
            }
        },
    )
    .unwrap();
    let mut tab = ExportTab {
        job: Some(job),
        ..Default::default()
    };
    first.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(dest.join("frame_00001.jpg").exists());
    tab.cancel();
    resume.send(()).unwrap();
    let ctx = eframe::egui::Context::default();
    let mut errors = vec![];
    let start = Instant::now();
    while tab.is_running() {
        tab.poll(&ctx, &mut errors);
        assert!(start.elapsed() < Duration::from_secs(10));
        thread::sleep(Duration::from_millis(2));
    }
    assert!(errors.is_empty(), "{errors:?}");
    assert!(matches!(
        tab.finished,
        Some(crate::export::Finished::Canceled)
    ));
    assert!(!dest.exists());
    assert_eq!(project.take(take).unwrap().frames(), [1; 4]);
}

/// EX9: quitting waits for an export to remove what it wrote, so the files
/// left never look like a whole sequence.
#[test]
fn quitting_waits_for_a_running_export_to_clean_up() {
    let (dir, mut project) = new_project();
    let scene = project.add_scene("One").unwrap();
    let shot = project.add_shot(scene, "Wide").unwrap();
    let take = take_with_frames(&mut project, shot, 1, false);
    project.set_frames(take, vec![1; 4]).unwrap();
    let plan = Arc::new(Plan::new(&project, Scope::Take(take)));
    let dest = dir.path().join("out");
    let (started, first) = mpsc::channel();
    let started = Mutex::new(Some(started));
    let canceled: Arc<OnceLock<Arc<AtomicBool>>> = Arc::default();
    let told = Arc::clone(&canceled);
    // Held after its first frame until it is told to stop.
    let job = Job::start(
        &project,
        plan,
        dest.clone(),
        Options::default(),
        move || {
            if let Some(started) = started.lock().unwrap().take() {
                started.send(()).unwrap();
                let from = Instant::now();
                while !told.get().is_some_and(|c| c.load(Ordering::Relaxed)) {
                    assert!(from.elapsed() < Duration::from_secs(10), "never stopped");
                    thread::sleep(Duration::from_millis(1));
                }
            }
        },
    )
    .unwrap();
    canceled.set(Arc::clone(&job.cancel)).unwrap();
    first.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(dest.join("frame_00001.jpg").exists());
    let mut tab = ExportTab {
        job: Some(job),
        ..Default::default()
    };
    let mut errors = vec![];
    tab.cancel_and_wait(&mut errors);
    assert!(!dest.exists());
    assert!(!tab.is_running());
    assert!(errors.is_empty(), "{errors:?}");
}

/// EX9: a frame that fails once its file is begun, as on a full disk, goes
/// with those before it, whether the folder was there or not.
#[test]
fn a_frame_that_fails_part_way_is_removed_with_those_before_it() {
    let (dir, mut project) = new_project();
    let scene = project.add_scene("One").unwrap();
    let shot = project.add_shot(scene, "Wide").unwrap();
    let take = take_with_frames(&mut project, shot, 2, false);
    let mut frames = Plan::new(&project, Scope::Take(take)).frames;
    // Wider than a JPEG can be, which its encoder finds out as it writes.
    let wide = dir.path().join("wide.png");
    image::RgbImage::new(65_536, 1).save(&wide).unwrap();
    frames.push(Source {
        orientation: Default::default(),
        high_res: wide,
        full: None,
    });
    let options = Options {
        format: Format::Jpeg,
        height: None,
    };
    let made = dir.path().join("made");
    let error = run(&frames, &made, options, false).unwrap_err();
    assert!(error.contains("frame_00004.jpg"), "{error}");
    assert!(!made.exists());
    let there = dir.path().join("there");
    fs::create_dir(&there).unwrap();
    fs::write(there.join(".hidden"), b"keep").unwrap();
    assert!(run(&frames, &there, options, false).is_err());
    assert_eq!(names(&there), [".hidden"]);
}

#[test]
fn a_canceled_export_removes_the_folders_it_made() {
    let (dir, mut project) = new_project();
    let scene = project.add_scene("One").unwrap();
    let shot = project.add_shot(scene, "Wide").unwrap();
    let take = take_with_frames(&mut project, shot, 2, false);
    let plan = Plan::new(&project, Scope::Take(take));
    let mine = dir.path().join("exports");
    fs::create_dir(&mine).unwrap();
    let dest = mine.join("film/v1/out");
    assert_eq!(
        run(&plan.frames, &dest, Options::default(), true),
        Ok(Outcome::Canceled)
    );
    // Only what was there before it is left (EX9).
    assert!(names(&mine).is_empty());
}

#[test]
fn a_destination_never_leads_back_into_the_project() {
    let (dir, project) = new_project();
    let film = project.root().file_name().unwrap();
    let dest = dir.path().join("missing/..").join(film).join("out");
    assert_eq!(
        check_destination(project.root(), &dest),
        Err(t!("export-error-parent-destination"))
    );
    assert_eq!(
        check_destination(project.root(), &dir.path().join("out")),
        Ok(())
    );
}

/// EX9: the folders a failed export made are known, so they are removed, and
/// one that was there or that something else made is left.
#[test]
fn only_the_folders_made_are_known_when_making_one_fails() {
    let dir = tempfile::tempdir().unwrap();
    let there = dir.path().join("there");
    fs::create_dir(&there).unwrap();
    let dest = there.join("a").join("b");
    let (created, made) = make_folders(&dest);
    made.unwrap();
    assert_eq!(created, [there.join("a").as_path(), dest.as_path()]);
    let (created, made) = make_folders(&dest);
    assert!(created.is_empty() && made.is_ok());
    // A name too long for any file system, inside one that can be made.
    let dest = there.join("c").join("x".repeat(300));
    let (created, made) = make_folders(&dest);
    assert!(made.is_err());
    assert_eq!(created, [there.join("c").as_path()]);
}
