//! Reading the pictures of a video file, for a shot's reference video
//! (AU4). AVFoundation decodes whatever the system can play, H.264, HEVC,
//! and ProRes among them.

use std::io;
use std::path::Path;
use std::time::Duration;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_av_foundation::{
    AVAssetReader, AVAssetReaderOutput, AVAssetReaderStatus, AVAssetReaderTrackOutput,
    AVMediaTypeVideo, AVURLAsset,
};
use objc2_core_media::CMTime;
use objc2_core_video::{kCVPixelBufferPixelFormatTypeKey, kCVPixelFormatType_32BGRA};
use objc2_foundation::{NSDictionary, NSNumber, NSString, NSURL};

use crate::{copy_frame, other};

/// A picture of a video.
pub struct VideoFrame<'a> {
    /// When it starts showing, from the start of the video.
    pub time: Duration,
    pub width: u32,
    pub height: u32,
    /// Rows of `width * 4` bytes, top first, blue first.
    pub bgra: &'a [u8],
}

/// Reads a video file's pictures in the order they are shown.
pub struct VideoReader {
    reader: Retained<AVAssetReader>,
    output: Retained<AVAssetReaderTrackOutput>,
    duration: Option<Duration>,
    rotation: u32,
    /// The latest picture's pixels.
    pixels: Vec<u8>,
}

impl VideoReader {
    /// Opens the video file at `path` and starts reading its first video
    /// track.
    pub fn open(path: &Path) -> io::Result<VideoReader> {
        let path = path
            .to_str()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "the path is not text"))?;
        let url = NSURL::fileURLWithPath(&NSString::from_str(path));
        // SAFETY: a file URL with no options is a valid asset to inspect.
        let asset = unsafe { AVURLAsset::URLAssetWithURL_options(&url, None) };
        // SAFETY: `AVMediaTypeVideo` is a constant AVFoundation defines.
        let video = unsafe { AVMediaTypeVideo }.ok_or_else(|| other("no video media type"))?;
        // SAFETY: the media type is one AVFoundation defines. Reading the
        // tracks synchronously blocks until they load, which suits the
        // background thread videos are read on.
        #[allow(deprecated)]
        let tracks = unsafe { asset.tracksWithMediaType(video) };
        let track = tracks
            .firstObject()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "the file has no video"))?;
        // SAFETY: plain property reads on a valid asset and track.
        let (transform, duration) = unsafe { (track.preferredTransform(), asset.duration()) };
        // SAFETY: the reader is made for the asset the track belongs to.
        let reader = unsafe { AVAssetReader::assetReaderWithAsset_error(&asset) }
            .map_err(|e| other(e.localizedDescription()))?;
        // SAFETY: the settings dictionary uses a documented key with an
        // NSNumber value, and the track is one of the reader's asset's.
        let output = unsafe {
            let format = NSNumber::new_u32(kCVPixelFormatType_32BGRA);
            let key: &NSString = kCVPixelBufferPixelFormatTypeKey.as_ref();
            let settings = NSDictionary::<NSString, AnyObject>::from_slices(&[key], &[&*format]);
            AVAssetReaderTrackOutput::assetReaderTrackOutputWithTrack_outputSettings(
                &track,
                Some(&settings),
            )
        };
        let as_output: &AVAssetReaderOutput = &output;
        // SAFETY: the output is checked before it is added, and reading
        // starts only after it is.
        let started = unsafe {
            // The pixels are copied out at once, so they need not be copied
            // for Brick first.
            as_output.setAlwaysCopiesSampleData(false);
            reader.canAddOutput(as_output) && {
                reader.addOutput(as_output);
                reader.startReading()
            }
        };
        if !started {
            // SAFETY: plain property read on a valid reader.
            let error = unsafe { reader.error() };
            return Err(other(error.map_or_else(
                || "the video cannot be read".to_owned(),
                |e| e.localizedDescription().to_string(),
            )));
        }
        Ok(VideoReader {
            reader,
            output,
            duration: seconds(duration),
            rotation: rotation(transform.a, transform.b, transform.c, transform.d),
            pixels: Vec::new(),
        })
    }

    /// How long the video runs, if it says.
    pub fn duration(&self) -> Option<Duration> {
        self.duration
    }

    /// How many degrees clockwise its pictures turn to stand upright: 0,
    /// 90, 180, or 270.
    pub fn rotation(&self) -> u32 {
        self.rotation
    }

    /// The next picture, or `None` after the last.
    pub fn next_frame(&mut self) -> io::Result<Option<VideoFrame<'_>>> {
        let (time, width, height) = loop {
            let as_output: &AVAssetReaderOutput = &self.output;
            // SAFETY: reading started when the reader was opened, and only
            // this reader's thread asks for samples.
            let Some(sample) = (unsafe { as_output.copyNextSampleBuffer() }) else {
                // SAFETY: plain property reads on a valid reader.
                return match unsafe { self.reader.status() } {
                    AVAssetReaderStatus::Failed => {
                        // SAFETY: as above.
                        let error = unsafe { self.reader.error() };
                        Err(other(error.map_or_else(
                            || "the video cannot be read".to_owned(),
                            |e| e.localizedDescription().to_string(),
                        )))
                    }
                    _ => Ok(None),
                };
            };
            // SAFETY: `sample` is a valid buffer the output returned.
            let time = unsafe { sample.presentation_time_stamp() };
            if let Some(bgra) = copy_frame(&sample) {
                self.pixels = bgra.data;
                break (seconds(time).unwrap_or_default(), bgra.width, bgra.height);
            }
        };
        Ok(Some(VideoFrame {
            time,
            width,
            height,
            bgra: &self.pixels,
        }))
    }
}

/// A Core Media time as a duration, or `None` when it is not a valid time
/// from the start.
fn seconds(time: CMTime) -> Option<Duration> {
    if time.timescale <= 0 || time.value < 0 {
        return None;
    }
    Some(Duration::from_secs_f64(
        time.value as f64 / f64::from(time.timescale),
    ))
}

/// How many degrees clockwise a picture turns to stand upright, from its
/// transform. Only quarter turns are understood.
fn rotation(a: f64, b: f64, c: f64, d: f64) -> u32 {
    let near = |x: f64| x.abs() < 0.01;
    if near(a) && near(d) && b > 0.0 && c < 0.0 {
        90
    } else if near(b) && near(c) && a < 0.0 && d < 0.0 {
        180
    } else if near(a) && near(d) && b < 0.0 && c > 0.0 {
        270
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transforms_give_quarter_turns() {
        assert_eq!(rotation(1.0, 0.0, 0.0, 1.0), 0);
        assert_eq!(rotation(0.0, 1.0, -1.0, 0.0), 90);
        assert_eq!(rotation(-1.0, 0.0, 0.0, -1.0), 180);
        assert_eq!(rotation(0.0, -1.0, 1.0, 0.0), 270);
    }
}
