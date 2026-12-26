//! Reading a reference video on Linux: H.264 in an MP4 or QuickTime file,
//! decoded by OpenH264 (AU4). Linux has no video decoder of its own that is
//! not LGPL (R6).

use std::collections::VecDeque;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;
use std::time::Duration;

use image::RgbaImage;
use openh264::decoder::{DecodedYUV, Decoder, DecoderConfig, Flush};
use openh264::formats::YUVSource;
use re_mp4::{Mp4, Sample, StsdBoxContent, TrackKind};

use super::rotation;

/// Start code put before each NAL unit, as OpenH264 reads them.
const START_CODE: [u8; 4] = [0, 0, 0, 1];

pub(super) struct Reader {
    file: BufReader<File>,
    /// The video track's samples in decoding order.
    samples: Vec<Sample>,
    next: usize,
    /// The bytes before each NAL unit giving its length.
    length_size: usize,
    /// The sequence and picture parameter sets, in Annex B form, given to
    /// the decoder before each picture that starts afresh.
    parameters: Vec<u8>,
    decoder: Decoder,
    /// When each picture starts, earliest first. The decoder returns
    /// pictures in the order they are shown, so each one takes the next.
    times: VecDeque<Duration>,
    /// Pictures decoded and not yet handed out.
    pictures: VecDeque<RgbaImage>,
    flushed: bool,
    duration: Option<Duration>,
    rotation: u32,
    /// Annex B bytes of the sample being decoded.
    annex_b: Vec<u8>,
}

impl Reader {
    pub(super) fn open(path: &Path) -> Result<Self, String> {
        let unreadable =
            |e: &dyn std::fmt::Display| t!("reference-unreadable", error = e.to_string());
        let file = File::open(path).map_err(|e| unreadable(&e))?;
        let size = file.metadata().map_err(|e| unreadable(&e))?.len();
        let mut file = BufReader::new(file);
        let mp4 = Mp4::read(&mut file, size).map_err(|_| t!("reference-unsupported-format"))?;
        let track = mp4
            .tracks()
            .values()
            .find(|t| t.kind == Some(TrackKind::Video))
            .ok_or_else(|| t!("reference-no-video"))?;
        let trak = track.trak(&mp4);
        let StsdBoxContent::Avc1(avc1) = &trak.mdia.minf.stbl.stsd.contents else {
            let codec = track.codec_string(&mp4).unwrap_or_default();
            return Err(t!("reference-unsupported-codec", codec = codec));
        };
        let config = &avc1.avcc;
        let mut parameters = Vec::new();
        for set in config
            .sequence_parameter_sets
            .iter()
            .chain(&config.picture_parameter_sets)
        {
            parameters.extend_from_slice(&START_CODE);
            parameters.extend_from_slice(&set.bytes);
        }
        let mut times: Vec<i64> = track
            .samples
            .iter()
            .map(|s| s.composition_timestamp)
            .collect();
        times.sort_unstable();
        let timescale = track.timescale.max(1) as f64;
        let first = times.first().copied().unwrap_or(0);
        let times = times
            .into_iter()
            .map(|t| Duration::from_secs_f64((t - first).max(0) as f64 / timescale))
            .collect();
        let matrix = &trak.tkhd.matrix;
        let unit = f64::from(1 << 16);
        let decoder = Decoder::with_api_config(
            openh264::OpenH264API::from_source(),
            DecoderConfig::new().flush_after_decode(Flush::NoFlush),
        )
        .map_err(|e| unreadable(&e))?;
        Ok(Self {
            file,
            samples: track.samples.clone(),
            next: 0,
            length_size: usize::from(config.length_size_minus_one & 3) + 1,
            parameters,
            decoder,
            times,
            pictures: VecDeque::new(),
            flushed: false,
            duration: Some(Duration::from_secs_f64(track.duration as f64 / timescale)),
            rotation: rotation(
                f64::from(matrix.a) / unit,
                f64::from(matrix.b) / unit,
                f64::from(matrix.c) / unit,
                f64::from(matrix.d) / unit,
            ),
            annex_b: Vec::new(),
        })
    }

    pub(super) fn duration(&self) -> Option<Duration> {
        self.duration
    }

    pub(super) fn rotation(&self) -> u32 {
        self.rotation
    }

    /// The next picture and when it starts, in the order they are shown, or
    /// `None` after the last.
    pub(super) fn next(&mut self) -> Result<Option<(Duration, RgbaImage)>, String> {
        loop {
            if let Some(picture) = self.pictures.pop_front() {
                let time = self.times.pop_front().unwrap_or_default();
                return Ok(Some((time, picture)));
            }
            if self.next < self.samples.len() {
                let sample = self.samples[self.next];
                self.next += 1;
                self.decode(&sample)?;
            } else if !self.flushed {
                self.flushed = true;
                let remaining = self
                    .decoder
                    .flush_remaining()
                    .map_err(|e| t!("reference-unreadable", error = e.to_string()))?;
                self.pictures.extend(remaining.iter().map(rgba));
            } else {
                return Ok(None);
            }
        }
    }

    /// Decodes one sample, keeping the picture it gives, if any.
    fn decode(&mut self, sample: &Sample) -> Result<(), String> {
        let unreadable = |e: std::io::Error| t!("reference-unreadable", error = e.to_string());
        let size = usize::try_from(sample.size).map_err(|_| t!("reference-unsupported-format"))?;
        let mut data = vec![0; size];
        self.file
            .seek(SeekFrom::Start(sample.offset))
            .map_err(unreadable)?;
        self.file.read_exact(&mut data).map_err(unreadable)?;
        self.annex_b.clear();
        if sample.is_sync {
            self.annex_b.extend_from_slice(&self.parameters);
        }
        let mut rest = &data[..];
        while rest.len() > self.length_size {
            let (length, after) = rest.split_at(self.length_size);
            let length = length
                .iter()
                .fold(0usize, |n, byte| (n << 8) | usize::from(*byte));
            let Some(unit) = after.get(..length) else {
                break;
            };
            self.annex_b.extend_from_slice(&START_CODE);
            self.annex_b.extend_from_slice(unit);
            rest = &after[length..];
        }
        // A damaged picture is skipped, as players do.
        if let Ok(Some(picture)) = self.decoder.decode(&self.annex_b) {
            self.pictures.push_back(rgba(&picture));
        }
        Ok(())
    }
}

fn rgba(picture: &DecodedYUV<'_>) -> RgbaImage {
    let (width, height) = picture.dimensions();
    let mut pixels = vec![0; width * height * 4];
    picture.write_rgba8(&mut pixels);
    RgbaImage::from_raw(width as u32, height as u32, pixels).unwrap_or_default()
}
