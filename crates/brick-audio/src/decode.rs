//! Reading an audio file, or the audio of a video, into a [`Sound`] (AU2,
//! AU4).

use std::fs::File;
use std::io::Cursor;
use std::path::Path;

use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::MetadataOptions;

use super::{MAX_LENGTH, RATE, Sound};

/// Reads the first audio track of the file at `path` into memory, resampled
/// to [`RATE`] in stereo. A mono sound plays in both channels, and only the
/// first two channels of a sound with more are kept. Only the first
/// [`MAX_LENGTH`] is read. The error says why the file cannot be read, ready
/// to show.
pub fn decode(path: &Path) -> Result<Sound, String> {
    read(path).map_err(|failure| match failure {
        Failure::NoTrack => t!("audio-no-track"),
        Failure::Empty => t!("audio-silent"),
        Failure::Unreadable(e) => e,
    })
}

/// Reads the audio file held in `bytes`, whose kind its `extension` hints
/// at, as [`decode`] does, such as a sound built into the program (C17).
pub fn decode_bytes(bytes: &'static [u8], extension: &str) -> Result<Sound, String> {
    read_from(Box::new(Cursor::new(bytes)), Some(extension)).map_err(|failure| match failure {
        Failure::NoTrack => t!("audio-no-track"),
        Failure::Empty => t!("audio-silent"),
        Failure::Unreadable(e) => e,
    })
}

/// Reads the audio of the video at `path` as [`decode`] does. A video
/// without sound is no error: its sound is empty.
pub fn decode_video(path: &Path) -> Result<Sound, String> {
    match read(path) {
        Ok(sound) => Ok(sound),
        Err(Failure::NoTrack | Failure::Empty) => Ok(Sound::default()),
        Err(Failure::Unreadable(e)) => Err(e),
    }
}

/// Why a file's audio is not read.
enum Failure {
    /// It has no audio track.
    NoTrack,
    /// Its audio track has no samples.
    Empty,
    /// It cannot be read, said ready to show.
    Unreadable(String),
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        Failure::Unreadable(unreadable(error))
    }
}

fn read(path: &Path) -> Result<Sound, Failure> {
    let file = File::open(path)
        .map_err(|e| Failure::Unreadable(t!("audio-unreadable", error = e.to_string())))?;
    read_from(Box::new(file), path.extension().and_then(|e| e.to_str()))
}

/// Reads the first audio track of `source`, whose kind its `extension`
/// hints at.
fn read_from(source: Box<dyn MediaSource>, extension: Option<&str>) -> Result<Sound, Failure> {
    let stream = MediaSourceStream::new(source, Default::default());
    let mut hint = Hint::new();
    if let Some(extension) = extension {
        hint.with_extension(extension);
    }
    let mut format = symphonia::default::get_probe().probe(
        &hint,
        stream,
        FormatOptions::default(),
        MetadataOptions::default(),
    )?;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or(Failure::NoTrack)?;
    let track_id = track.id;
    let params = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .ok_or(Failure::NoTrack)?
        .clone();
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(&params, &AudioDecoderOptions::default())?;

    let mut converter = Converter::default();
    let mut samples: Vec<f32> = Vec::new();
    loop {
        let packet = match format.next_packet() {
            Ok(Some(packet)) => packet,
            Ok(None) | Err(Error::ResetRequired) => break,
            // A file cut short keeps what was read of it.
            Err(Error::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(e.into()),
        };
        if packet.track_id != track_id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(decoded) => decoded,
            // A damaged packet is skipped, as players do.
            Err(Error::DecodeError(_)) => continue,
            Err(e) => return Err(e.into()),
        };
        let rate = decoded.spec().rate();
        let channels = decoded.spec().channels().count().max(1);
        decoded.copy_to_vec_interleaved(&mut samples);
        converter.push(&samples, channels, rate);
        if converter.full() {
            break;
        }
    }
    let sound = converter.finish();
    if sound.frames() == 0 {
        return Err(Failure::Empty);
    }
    Ok(sound)
}

fn unreadable(error: Error) -> String {
    match error {
        Error::Unsupported(_) => t!("audio-unsupported"),
        e => t!("audio-unreadable", error = e.to_string()),
    }
}

/// Convert each packet directly to the final PCM buffer. Interpolation
/// across a packet boundary needs only the previous stereo frame.
#[derive(Default)]
struct Converter {
    pcm: Vec<i16>,
    previous: [f32; 2],
    rate: u32,
    input: u64,
    base: usize,
}

const MAX_FRAMES: usize = MAX_LENGTH.as_secs() as usize * RATE as usize;
impl Converter {
    fn full(&self) -> bool {
        self.pcm.len() / 2 >= MAX_FRAMES
    }

    fn push(&mut self, samples: &[f32], channels: usize, rate: u32) {
        let rate = if rate == 0 { RATE } else { rate };
        if self.rate != rate {
            self.flush();
            self.rate = rate;
        }
        for frame in samples.chunks_exact(channels) {
            if self.full() {
                break;
            }
            let now = [frame[0], frame.get(1).copied().unwrap_or(frame[0])];
            if rate == RATE {
                self.pcm.extend(now.map(Sound::sample));
                continue;
            }
            // Positions in units of 1/RATE of an input frame. Using the
            // absolute index keeps packet boundaries from accumulating drift.
            let right = self.input * u64::from(RATE);
            while !self.full() {
                let at = ((self.pcm.len() - self.base) / 2) as u64 * u64::from(rate);
                if at >= right {
                    break;
                }
                let t = 1.0 - (right - at) as f32 / RATE as f32;
                for (a, b) in self.previous.into_iter().zip(now) {
                    self.pcm.push(Sound::sample(a + (b - a) * t));
                }
            }
            self.previous = now;
            self.input += 1;
        }
    }

    fn flush(&mut self) {
        if self.input > 0 {
            // Hold the final sample to the exact duration of the stream.
            let frames = self.input * u64::from(RATE) / u64::from(self.rate);
            let end = (self.base + 2 * frames as usize).min(MAX_FRAMES * 2);
            self.pcm.truncate(end);
            while self.pcm.len() < end {
                self.pcm.extend(self.previous.map(Sound::sample));
            }
        }
        self.base = self.pcm.len();
        self.input = 0;
    }

    fn finish(mut self) -> Sound {
        self.flush();
        Sound::from_pcm(self.pcm)
    }
}

/// A 16 bit PCM WAV file of `channels` channels at `rate`, holding
/// `samples` interleaved. Tests write sounds to read with it.
pub fn wav(rate: u32, channels: u16, samples: &[i16]) -> Vec<u8> {
    let data = (samples.len() * 2) as u32;
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * u32::from(channels) * 2).to_le_bytes());
    out.extend_from_slice(&(channels * 2).to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data.to_le_bytes());
    for sample in samples {
        out.extend_from_slice(&sample.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wav_file_is_read_in_stereo_at_the_mixing_rate() {
        let dir = tempfile::tempdir().unwrap();
        // Half a second of mono at 24 kHz, half loud.
        let path = dir.path().join("line.wav");
        std::fs::write(&path, wav(24_000, 1, &vec![16_384; 12_000])).unwrap();
        let sound = decode(&path).unwrap();
        assert_eq!(sound.frames(), RATE as usize / 2);
        let [left, right] = sound.frame(1000);
        assert!((left - 0.5).abs() < 1e-3 && (right - 0.5).abs() < 1e-3);

        // Stereo keeps its channels apart.
        let path = dir.path().join("stereo.wav");
        let samples: Vec<i16> = (0..4800).flat_map(|_| [8_192, -8_192]).collect();
        std::fs::write(&path, wav(RATE, 2, &samples)).unwrap();
        let sound = decode(&path).unwrap();
        assert_eq!(sound.frames(), 4800);
        let [left, right] = sound.frame(10);
        assert!((left - 0.25).abs() < 1e-3 && (right + 0.25).abs() < 1e-3);
    }

    /// AU2: every kind of file offered is read, so a decoder left out of the
    /// build is missed here rather than by whoever adds such a file. Each
    /// holds a fifth of a second of a tone, half loud, at the left alone.
    #[test]
    fn every_format_offered_is_read() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata");
        let dir = tempfile::tempdir().unwrap();
        let tone: Vec<i16> = (0..9_600_u16)
            .flat_map(|i| {
                let turns = f32::from(i) * 440.0 / RATE as f32;
                let left = (turns * std::f32::consts::TAU).sin() * 16_384.0;
                [left as i16, 0]
            })
            .collect();
        std::fs::write(dir.path().join("tone.wav"), wav(RATE, 2, &tone)).unwrap();
        for extension in crate::EXTENSIONS {
            // Other names for a kind of file already here.
            let kind = match extension {
                "wave" => "wav",
                "oga" => "ogg",
                "aif" => "aiff",
                kind => kind,
            };
            let made = if kind == "wav" { dir.path() } else { &folder };
            let named = dir.path().join(format!("named.{extension}"));
            std::fs::copy(made.join(format!("tone.{kind}")), &named).unwrap();
            check(&named);
        }
        check(&folder.join("lossless.m4a"));

        fn check(path: &Path) {
            let name = path.file_name().unwrap().display();
            let sound = decode(path).unwrap_or_else(|e| panic!("{name}: {e}"));
            // Codecs pad to whole blocks, of up to 2048 frames, at each end.
            let frames = sound.frames();
            assert!(
                (9_600..9_600 + 2 * 2_048).contains(&frames),
                "{name}: {frames}"
            );
            let loudest = |channel: usize| {
                let heard = (0..frames).map(|i| sound.frame(i)[channel].abs());
                heard.fold(0.0, f32::max)
            };
            assert!((loudest(0) - 0.5).abs() < 0.05, "{name}: {}", loudest(0));
            assert!(loudest(1) < 0.02, "{name}: {}", loudest(1));
        }
    }

    #[test]
    fn a_file_that_is_not_audio_says_why() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.wav");
        std::fs::write(&path, b"not a sound").unwrap();
        assert!(decode(&path).is_err());
        assert!(decode(&dir.path().join("missing.wav")).is_err());
    }

    #[test]
    fn a_video_without_sound_is_silent_not_unreadable() {
        // The test video with its audio track taken out.
        let video = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/silent.mp4");
        assert_eq!(decode(&video).unwrap_err(), t!("audio-no-track"));
        assert_eq!(decode_video(&video).unwrap().frames(), 0);
        // So is one whose audio track holds nothing.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("empty.wav");
        std::fs::write(&path, wav(RATE, 2, &[])).unwrap();
        assert_eq!(decode(&path).unwrap_err(), t!("audio-silent"));
        assert_eq!(decode_video(&path).unwrap().frames(), 0);
        // One that cannot be read at all still says why.
        let path = dir.path().join("notes.mp4");
        std::fs::write(&path, b"not a video").unwrap();
        assert!(decode_video(&path).is_err());
    }

    #[test]
    fn resampling_keeps_the_length_in_time() {
        let stereo: Vec<f32> = (0..441).flat_map(|i| [(i % 2) as f32, 0.]).collect();
        for rate in [22_050, 44_100, 48_000, 96_000] {
            let mut whole = Converter::default();
            whole.push(&stereo, 2, rate);
            let mut packets = Converter::default();
            for packet in stereo.chunks(14) {
                packets.push(packet, 2, rate);
            }
            let out = packets.finish();
            assert_eq!(out.samples, whole.finish().samples);
            assert_eq!(out.frames(), 441 * RATE as usize / rate as usize);
            if rate == 44_100 {
                assert!((out.frame(1)[0] - 44_100. / 48_000.).abs() < 1e-3);
            }
        }
    }
}
