//! What the fuzz targets in `crates/brick/fuzz` run (B12): the program's
//! readers of files from outside it or written by an earlier run, which a
//! damaged or hand edited file must never make panic, and the X-sheet's
//! edits, which must always leave a sheet that saves and reads back.
//!
//! Built only with the `fuzzing` feature.

use std::fs;
use std::path::PathBuf;

use crate::project::Project;

/// Reads `data` as a Canon RAW file, for its JPEG and its stabilizer
/// setting (EX10, C16), and as a JPEG, for the stabilizer setting.
pub fn raw(data: &[u8]) {
    let _ = brick_camera::raw::embedded_jpeg(data);
    let _ = brick_camera::raw::stabilizer(data);
}

/// Reads `data` as the body of a reference video's cache file (P9).
pub fn reference_cache(data: &[u8]) {
    crate::reference::fuzz_cache(data);
}

/// Reads `data` as an X-sheet as `shot.conf` holds it, up to the first NUL
/// byte, then edits it as the bytes after it say (AT40-AT44).
pub fn xsheet(data: &[u8]) {
    crate::project::fuzz_xsheet(data);
}

/// The configuration files of a project of one scene with one shot and one
/// take, in the order `project` fills them.
const PROJECT_FILES: [&str; 6] = [
    "project.conf",
    "0001_SCENE_1/scene.conf",
    "0001_SCENE_1/0001_SHOT_1/shot.conf",
    "0001_SCENE_1/0001_SHOT_1/0001_TAKE/take.conf",
    "0001_SCENE_1/0001_SHOT_1/drawings.conf",
    "0001_SCENE_1/0001_SHOT_1/lighting.conf",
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

/// Reads fuzz input a piece at a time, as zeros once it runs out.
pub(crate) struct Bytes<'a>(pub &'a [u8]);

impl Bytes<'_> {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn u8(&mut self) -> u8 {
        let Some((&first, rest)) = self.0.split_first() else {
            return 0;
        };
        self.0 = rest;
        first
    }

    pub fn u16(&mut self) -> u16 {
        u16::from_le_bytes([self.u8(), self.u8()])
    }

    pub fn u32(&mut self) -> u32 {
        u32::from_le_bytes([self.u8(), self.u8(), self.u8(), self.u8()])
    }

    pub fn bool(&mut self) -> bool {
        self.u8() & 1 == 1
    }

    /// A row index: mostly near the top of a sheet, sometimes near the
    /// largest frame number, where frame numbers overflow.
    pub fn index(&mut self) -> usize {
        let flag = self.u8();
        let offset = usize::from(self.u16());
        if flag & 0x80 == 0 {
            offset
        } else {
            (u32::MAX as usize).saturating_sub(offset)
        }
    }

    /// Text of up to 255 bytes.
    pub fn text(&mut self) -> String {
        let len = usize::from(self.u8()).min(self.0.len());
        let (text, rest) = self.0.split_at(len);
        self.0 = rest;
        String::from_utf8_lossy(text).into_owned()
    }
}
