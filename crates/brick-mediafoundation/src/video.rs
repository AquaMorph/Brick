//! Reading the pictures of a video file, for a shot's reference video
//! (AU4). Media Foundation decodes what Windows can play: H.264 always, and
//! HEVC and others where their decoders are installed.

use std::io;
use std::path::Path;
use std::time::Duration;

use windows::Win32::Media::MediaFoundation::{
    IMFSourceReader, MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE, MF_MT_VIDEO_ROTATION, MF_PD_DURATION,
    MF_SOURCE_READER_ALL_STREAMS, MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING,
    MF_SOURCE_READER_MEDIASOURCE, MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED,
    MF_SOURCE_READERF_ENDOFSTREAM, MF_SOURCE_READERF_ERROR, MFCreateAttributes, MFCreateMediaType,
    MFCreateSourceReaderFromURL, MFMediaType_Video, MFVideoFormat_RGB32,
};
use windows::Win32::System::Com::StructuredStorage::PropVariantClear;
use windows::Win32::System::Variant::VT_UI8;
use windows::core::HSTRING;

use crate::{Layout, STREAM, copy_frame, error, read_layout, startup};

/// A picture of a video.
pub struct VideoFrame<'a> {
    /// When it starts showing, from the start of the video.
    pub time: Duration,
    pub width: u32,
    pub height: u32,
    /// Rows of `width * 4` bytes, top first, blue first.
    pub bgra: &'a [u8],
}

/// Reads a video file's pictures in the order they are shown. It stays on
/// the thread that opened it.
pub struct VideoReader {
    reader: IMFSourceReader,
    layout: Layout,
    duration: Option<Duration>,
    rotation: u32,
    /// The latest picture's pixels.
    pixels: Vec<u8>,
}

impl VideoReader {
    /// Opens the video file at `path` and starts reading its first video
    /// stream.
    pub fn open(path: &Path) -> io::Result<VideoReader> {
        startup()?;
        let mut attributes = None;
        // SAFETY: the out pointer points at a valid local.
        unsafe { MFCreateAttributes(&mut attributes, 1) }.map_err(error)?;
        let attributes = attributes.ok_or_else(|| io::Error::other("no attribute store"))?;
        // SAFETY: setting a documented source reader attribute. Advanced
        // video processing decodes the video and converts it to RGB.
        unsafe { attributes.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1) }
            .map_err(error)?;
        // SAFETY: the URL is a valid wide string and the attributes are
        // valid for the call.
        let reader = unsafe { MFCreateSourceReaderFromURL(&HSTRING::from(path), &attributes) }
            .map_err(error)?;
        // SAFETY: plain calls on a valid reader with its own stream
        // constants. A video media type in RGB32 is an output type the
        // reader's video processor supports.
        let (rotation, layout) = unsafe {
            reader
                .SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)
                .map_err(error)?;
            reader.SetStreamSelection(STREAM, true).map_err(error)?;
            let rotation = reader
                .GetNativeMediaType(STREAM, 0)
                .and_then(|native| native.GetUINT32(&MF_MT_VIDEO_ROTATION))
                .unwrap_or(0);
            let output = MFCreateMediaType().map_err(error)?;
            output
                .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                .map_err(error)?;
            output
                .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)
                .map_err(error)?;
            reader
                .SetCurrentMediaType(STREAM, None, &output)
                .map_err(error)?;
            (rotation, read_layout(&reader)?)
        };
        Ok(VideoReader {
            duration: duration(&reader),
            reader,
            layout,
            rotation: rotation % 360,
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
        loop {
            let mut flags = 0u32;
            let mut time = 0i64;
            let mut sample = None;
            // SAFETY: the reader is in synchronous mode, as no callback was
            // given, and only its own thread reads from it. The out pointers
            // point at valid locals.
            unsafe {
                self.reader.ReadSample(
                    STREAM,
                    0,
                    None,
                    Some(&mut flags),
                    Some(&mut time),
                    Some(&mut sample),
                )
            }
            .map_err(error)?;
            let flagged = |flag: i32| flags & flag as u32 != 0;
            if flagged(MF_SOURCE_READERF_ERROR.0) {
                return Err(io::Error::other("the video cannot be read"));
            }
            if flagged(MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0) {
                self.layout = read_layout(&self.reader)?;
            }
            if let Some(frame) = sample.and_then(|s| copy_frame(&s, self.layout)) {
                self.pixels = frame.data;
                return Ok(Some(VideoFrame {
                    // Media Foundation counts time in hundreds of nanoseconds.
                    time: Duration::from_nanos(time.max(0) as u64 * 100),
                    width: frame.width,
                    height: frame.height,
                    bgra: &self.pixels,
                }));
            }
            if flagged(MF_SOURCE_READERF_ENDOFSTREAM.0) {
                return Ok(None);
            }
        }
    }
}

/// How long the reader's video runs, if it says.
fn duration(reader: &IMFSourceReader) -> Option<Duration> {
    // SAFETY: the duration is a documented attribute of the reader's media
    // source.
    let mut value = unsafe {
        reader.GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION)
    }
    .ok()?;
    // SAFETY: the union is only read as the type its tag gives, and the
    // value is cleared once after, as its documentation requires.
    let hundreds = unsafe {
        let inner = &value.Anonymous.Anonymous;
        let hundreds = (inner.vt == VT_UI8).then(|| inner.Anonymous.uhVal);
        let _ = PropVariantClear(&mut value);
        hundreds
    }?;
    Some(Duration::from_nanos(hundreds.saturating_mul(100)))
}
