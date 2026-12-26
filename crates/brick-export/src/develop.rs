//! Develops RAW files for export with Canon's EDSDK for RAW Develop (EX10).
//!
//! Canon's RAW engine reads files from anywhere, and a damaged file can crash
//! it. So each file is developed by a short lived copy of the program started
//! with [`ARG`], which writes the developed picture to its output. If it
//! crashes, only that frame falls back to the JPEG inside the RAW file.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use image::DynamicImage;

/// The command line argument that has the program develop the RAW file
/// named after it and exit.
pub const ARG: &str = "--develop-raw";
/// Starts the developed picture written to the output.
const MAGIC: &[u8; 4] = b"BRKD";
/// The exit code of a copy of the program whose EDSDK cannot develop RAW
/// files at all, such as the plain EDSDK.
const REFUSED: i32 = 3;
/// The EDSDK's error for a feature it does not have.
const NOT_SUPPORTED: u32 = 0x0000_0007;

/// Set once the program has looked for [`ARG`] as it started. A program that
/// never does, such as a test, cannot be started again to develop a file.
static ANSWERS: AtomicBool = AtomicBool::new(false);
/// Set once the EDSDK has refused to develop, so it is not asked again.
static CANNOT_DEVELOP: AtomicBool = AtomicBool::new(false);
/// RAW files are developed one at a time, since each takes a lot of memory
/// and the engine uses every core by itself.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// Develops the RAW file named on the command line and exits, when the
/// program was started with [`ARG`]. Returns otherwise.
pub fn run_if_asked() {
    ANSWERS.store(true, Ordering::Relaxed);
    let mut args = std::env::args_os().skip(1);
    if args.next().is_none_or(|arg| arg != ARG) {
        return;
    }
    let code = match args.next() {
        Some(path) => develop_here(Path::new(&path)),
        None => 1,
    };
    std::process::exit(code);
}

/// Develops a RAW file in this process and writes it to the output. Returns
/// the exit code.
fn develop_here(path: &Path) -> i32 {
    match brick_edsdk::develop(path) {
        Ok(picture) => {
            let mut out = std::io::stdout().lock();
            let written = out
                .write_all(&encode_header(
                    picture.width,
                    picture.height,
                    picture.orientation,
                ))
                .and_then(|()| out.write_all(&picture.rgb))
                .and_then(|()| out.flush());
            i32::from(!written.is_ok())
        }
        Err(brick_edsdk::Error::NotInstalled | brick_edsdk::Error::Sdk(NOT_SUPPORTED)) => REFUSED,
        Err(_) => 1,
    }
}

/// A RAW file developed and turned upright, or `None` when this build
/// cannot develop it or the program never called [`run_if_asked`].
pub fn develop(path: &Path) -> Option<DynamicImage> {
    if !brick_edsdk::AVAILABLE
        || !ANSWERS.load(Ordering::Relaxed)
        || CANNOT_DEVELOP.load(Ordering::Relaxed)
    {
        return None;
    }
    let program = std::env::current_exe().ok()?;
    let output = {
        let _turn = ONE_AT_A_TIME
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Command::new(program)
            .arg(ARG)
            .arg(path)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()?
    };
    if output.status.code() == Some(REFUSED) {
        CANNOT_DEVELOP.store(true, Ordering::Relaxed);
        return None;
    }
    if !output.status.success() {
        return None;
    }
    decode(&output.stdout)
}

fn encode_header(width: u32, height: u32, orientation: u32) -> Vec<u8> {
    let mut header = MAGIC.to_vec();
    for value in [width, height, orientation] {
        header.extend_from_slice(&value.to_le_bytes());
    }
    header
}

/// The picture a copy of the program wrote, turned upright.
fn decode(output: &[u8]) -> Option<DynamicImage> {
    let rest = output.strip_prefix(MAGIC)?;
    let value = |at: usize| {
        let bytes: [u8; 4] = rest.get(at..at + 4)?.try_into().ok()?;
        Some(u32::from_le_bytes(bytes))
    };
    let (width, height, orientation) = (value(0)?, value(4)?, value(8)?);
    let rgb = rest.get(12..)?.to_vec();
    let image = image::RgbImage::from_raw(width, height, rgb)?;
    let mut image = DynamicImage::ImageRgb8(image);
    if let Some(orientation) = u8::try_from(orientation)
        .ok()
        .and_then(image::metadata::Orientation::from_exif)
    {
        image.apply_orientation(orientation);
    }
    Some(image)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn developed_pictures_are_read_back_upright() {
        let mut output = encode_header(3, 2, 6);
        output.extend((0..18).map(|n| n as u8));
        let image = decode(&output).unwrap();
        // Orientation 6 turns the picture a quarter turn clockwise.
        assert_eq!((image.width(), image.height()), (2, 3));

        let mut short = encode_header(3, 2, 1);
        short.extend([0; 17]);
        assert!(decode(&short).is_none());
        assert!(decode(b"").is_none());
        assert!(decode(b"BRKD").is_none());
    }
}
