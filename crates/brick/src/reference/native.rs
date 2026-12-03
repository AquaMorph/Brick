//! Reading a reference video with the operating system's own decoders:
//! Media Foundation on Windows and AVFoundation on macOS (AU4).

use std::path::Path;
use std::time::Duration;

#[cfg(target_os = "macos")]
use brick_avfoundation::video::VideoReader;
#[cfg(target_os = "windows")]
use brick_mediafoundation::video::VideoReader;
use image::RgbaImage;

pub(super) struct Reader(VideoReader);

impl Reader {
    pub(super) fn open(path: &Path) -> Result<Self, String> {
        VideoReader::open(path)
            .map(Self)
            .map_err(|e| t!("reference-unreadable", error = e.to_string()))
    }

    pub(super) fn duration(&self) -> Option<Duration> {
        self.0.duration()
    }

    pub(super) fn rotation(&self) -> u32 {
        self.0.rotation()
    }

    /// The next picture and when it starts, in the order they are shown, or
    /// `None` after the last.
    pub(super) fn next(&mut self) -> Result<Option<(Duration, RgbaImage)>, String> {
        let unreadable =
            |e: &dyn std::fmt::Display| t!("reference-unreadable", error = e.to_string());
        let Some(frame) = self.0.next_frame().map_err(|e| unreadable(&e))? else {
            return Ok(None);
        };
        let mut rgba = frame.bgra.to_vec();
        for pixel in rgba.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
            pixel[3] = 255;
        }
        let picture = RgbaImage::from_raw(frame.width, frame.height, rgba)
            .ok_or_else(|| t!("reference-unsupported-format"))?;
        Ok(Some((frame.time, picture)))
    }
}
