//! What the fuzz targets run (B12): the program's
//! readers of files from outside it or written by an earlier run, which a
//! damaged or hand edited file must never make panic, and the X-sheet's
//! edits, which must always leave a sheet that saves and reads back.
//!
//! It uses the crates that hold them rather than the program, whose window
//! and drawing would take minutes to build and are never reached.

use std::fs;
use std::path::PathBuf;

use brick_project::Project;

/// Reads `data` as a Canon RAW file, for its JPEG and its stabilizer
/// setting (EX10, C16), and as a JPEG, for the stabilizer setting.
pub fn raw(data: &[u8]) {
    let _ = brick_camera::raw::embedded_jpeg(data);
    let _ = brick_camera::raw::stabilizer(data);
}

/// Reads `data` as a camera's JPEG with the fast decoder, whole, shrunk,
/// and added to an average of frames (R15).
pub fn jpeg(data: &[u8]) {
    let readable = brick_image::readable(data);
    let decoded = brick_image::decode(data);
    assert_eq!(readable, decoded.is_some());
    let _ = brick_image::shrink(data, 64, 80);
    let mut sum = brick_image::Sum::new();
    let _ = sum.add_jpeg(data);
    let _ = sum.encode(80);
}

/// Reads `data` as the body of a reference video's cache file (P9).
pub fn reference_cache(data: &[u8]) {
    brick_reference::fuzz_cache(data);
}

/// Reads `data` as an X-sheet as `shot.conf` holds it, up to the first NUL
/// byte, then edits it as the bytes after it say (AT40-AT44).
pub fn xsheet(data: &[u8]) {
    brick_project::fuzz_xsheet(data);
}

/// The configuration files of a project of one scene with one shot and one
/// take, in the order `project` fills them.
const PROJECT_FILES: [&str; 8] = [
    "project.conf",
    "0001_SCENE_1/scene.conf",
    "0001_SCENE_1/0001_SHOT_1/shot.conf",
    "0001_SCENE_1/0001_SHOT_1/0001_TAKE/take.conf",
    "0001_SCENE_1/0001_SHOT_1/drawings.conf",
    "0001_SCENE_1/0001_SHOT_1/lighting.conf",
    "0001_SCENE_1/0001_SHOT_1/moco.conf",
    // Read when the shot's own is damaged (P21).
    "0001_SCENE_1/0001_SHOT_1/shot.conf.bak",
];

/// Opens a project whose configuration files are `data` split at its NUL
/// bytes, in the order of `PROJECT_FILES`; the files past the parts there
/// are left out (R13).
pub fn project(data: &[u8]) {
    let root = project_root();
    let _ = fs::remove_dir_all(&root);
    for (name, contents) in PROJECT_FILES.iter().zip(data.split(|&b| b == 0)) {
        let path = root.join(name);
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).expect("creating a fuzz project folder");
        }
        fs::write(&path, contents).expect("writing a fuzz project file");
    }
    if let Ok(project) = Project::open(&root) {
        exercise(&project);
    }
}

/// A folder of this process's own, so fuzzers can run side by side.
fn project_root() -> PathBuf {
    std::env::temp_dir().join(format!("brick-fuzz-project-{}", std::process::id()))
}

/// Reads what the program reads of a project once it is open.
fn exercise(project: &Project) {
    let _ = project.active();
    for scene in project.scenes() {
        let _ = scene.complete();
        for shot in scene.shots() {
            let xsheet = shot.xsheet();
            for column in xsheet.columns() {
                let _ = xsheet.title(column);
                for index in 0..xsheet.written().min(512) {
                    let _ = xsheet.cell(index, column);
                    let _ = xsheet.line(index, column);
                }
            }
        }
    }
}
