//! What every fuzz target checks: reading a script, whatever its bytes, and
//! estimating the length of the scenes it gives (DT13) returns without
//! panicking.

use std::io::{Cursor, Write};

use brick_script::estimate;

/// Reads `data` as a script file in the format named by `extension`.
pub fn file(extension: &str, data: &[u8]) {
    if let Ok(scenes) = brick_script::parse(extension, data) {
        for scene in &scenes {
            estimate::lines(scene);
        }
    }
}

/// Reads `data` as a script in an archive format, whose script is the file
/// `entry` in a zip archive. Random bytes are rarely a zip archive, so the
/// first byte picks whether the rest is the archive itself, which fuzzes
/// reading the archive, or the file inside one, which fuzzes reading the
/// script.
pub fn archive(extension: &str, entry: &str, data: &[u8]) {
    match data.split_first() {
        Some((flag, rest)) if flag & 1 == 1 => file(extension, &zip(entry, rest)),
        Some((_, rest)) => file(extension, rest),
        None => file(extension, data),
    }
}

/// A zip archive holding `contents` as the file `name`.
fn zip(name: &str, contents: &[u8]) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    writer
        .start_file(name, options)
        .expect("starting a file in memory");
    writer.write_all(contents).expect("writing to memory");
    writer
        .finish()
        .expect("finishing an archive in memory")
        .into_inner()
}
