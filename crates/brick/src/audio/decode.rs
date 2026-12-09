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

    let mut rate = params.sample_rate.unwrap_or(RATE);
    // Left and right at the file's sample rate, interleaved.
    let mut stereo: Vec<f32> = Vec::new();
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
        rate = decoded.spec().rate();
        let channels = decoded.spec().channels().count().max(1);
        decoded.copy_to_vec_interleaved(&mut samples);
        for frame in samples.chunks_exact(channels) {
            let left = frame[0];
            stereo.push(left);
            stereo.push(frame.get(1).copied().unwrap_or(left));
        }
        if stereo.len() as f64 / 2.0 >= MAX_LENGTH.as_secs_f64() * f64::from(rate) {
            stereo.truncate((MAX_LENGTH.as_secs_f64() * f64::from(rate)) as usize * 2);
            break;
        }
    }
    if stereo.is_empty() {
        return Err(Failure::Empty);
    }
    Ok(Sound::from_stereo(&resample(&stereo, rate)))
}

fn unreadable(error: Error) -> String {
    match error {
        Error::Unsupported(_) => t!("audio-unsupported"),
        e => t!("audio-unreadable", error = e.to_string()),
    }
}

/// Stereo samples at `rate`, interleaved, at [`RATE`] instead, each new
/// sample read between the two around it.
fn resample(stereo: &[f32], rate: u32) -> Vec<f32> {
    if rate == RATE || rate == 0 {
        return stereo.to_vec();
    }
    let frames = stereo.len() / 2;
    let out_frames = (frames as u64 * u64::from(RATE) / u64::from(rate)) as usize;
    let step = f64::from(rate) / f64::from(RATE);
    let mut out = Vec::with_capacity(out_frames * 2);
    for index in 0..out_frames {
        let at = index as f64 * step;
        let before = (at.floor() as usize).min(frames - 1);
        let after = (before + 1).min(frames - 1);
        let t = (at - before as f64) as f32;
        for channel in 0..2 {
            let a = stereo[before * 2 + channel];
            let b = stereo[after * 2 + channel];
            out.push(a + (b - a) * t);
        }
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A 16 bit PCM WAV file of `channels` channels at `rate`, holding
    /// `samples` interleaved.
    pub(crate) fn wav(rate: u32, channels: u16, samples: &[i16]) -> Vec<u8> {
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
        let stereo: Vec<f32> = (0..441).flat_map(|i| [i as f32, 0.0]).collect();
        let out = resample(&stereo, 44_100);
        assert_eq!(out.len() / 2, 480);
        // Read between the samples around it.
        assert!((out[2] - 44_100.0 / 48_000.0).abs() < 1e-3);
    }
}
