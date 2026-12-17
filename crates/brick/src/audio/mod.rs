//! Sound: audio files and the audio of a reference video decoded into
//! memory, placed in a shot's audio and mixed as it plays, its waveform, and
//! playing it (AU1-AU12).

mod decode;
mod output;

/// Bound simultaneous long-file decodes, including imports and export
/// previews. Even compact stereo PCM can occupy 220 MiB per file (AU2).
pub(crate) fn workers() -> &'static crate::background::Pool {
    static POOL: std::sync::OnceLock<crate::background::Pool> = std::sync::OnceLock::new();
    // Budget the maximum length per worker, even for compressed files
    // whose final size isn't known when they enter the queue.
    const PCM_BUDGET: usize = 512 * 1024 * 1024;
    const MAX_PCM: usize = MAX_LENGTH.as_secs() as usize * RATE as usize * 2 * size_of::<i16>();
    POOL.get_or_init(|| crate::background::Pool::new((PCM_BUDGET / MAX_PCM).max(1)))
}

use std::sync::Arc;
use std::time::Duration;

#[cfg(test)]
pub(crate) use decode::tests::wav;
pub use decode::{decode, decode_bytes, decode_video};
pub use output::{Clock, Player, Segment, Unavailable};

/// Audio file extensions offered when adding audio (AU2) or picking a sound
/// effect (F35).
pub const EXTENSIONS: [&str; 12] = [
    "wav", "wave", "mp3", "flac", "ogg", "oga", "m4a", "aac", "aif", "aiff", "aifc", "caf",
];

/// The sample rate every sound is decoded to, mixed at, and played at.
pub const RATE: u32 = 48_000;

/// The longest part of a file that is read (AU2). The rest is left out, so
/// a long file cannot fill the memory.
pub const MAX_LENGTH: Duration = Duration::from_secs(20 * 60);

/// How many peaks a second of sound has in its waveform.
pub const PEAKS_PER_SECOND: u32 = 400;

/// Frames at [`RATE`] each peak of a waveform covers.
const PEAK_FRAMES: usize = (RATE / PEAKS_PER_SECOND) as usize;

/// Stereo audio at [`RATE`], decoded into memory.
#[derive(Debug, Default)]
pub struct Sound {
    /// Left and right samples, interleaved.
    samples: Vec<i16>,
    peaks: Peaks,
}

impl Sound {
    fn sample(value: f32) -> i16 {
        (value.clamp(-1., 1.) * f32::from(i16::MAX)).round() as i16
    }

    #[cfg(test)]
    fn from_stereo(samples: &[f32]) -> Self {
        Self::from_pcm(samples.iter().copied().map(Self::sample).collect())
    }

    fn from_pcm(samples: Vec<i16>) -> Self {
        let mut sound = Self {
            samples,
            peaks: Peaks::default(),
        };
        sound.peaks = Peaks(
            (0..sound.frames().div_ceil(PEAK_FRAMES))
                .map(|peak| {
                    let start = peak * PEAK_FRAMES * 2;
                    let end = (start + PEAK_FRAMES * 2).min(sound.samples.len());
                    sound.samples[start..end]
                        .iter()
                        .map(|s| f32::from(s.unsigned_abs()) / f32::from(i16::MAX))
                        .fold(0.0, f32::max)
                        .min(1.0)
                })
                .collect(),
        );
        sound
    }

    /// How many stereo frames it has.
    pub fn frames(&self) -> usize {
        self.samples.len() / 2
    }

    /// Its waveform.
    pub fn peaks(&self) -> &Peaks {
        &self.peaks
    }

    /// The left and right samples of frame `index`, which must be in it.
    fn frame(&self, index: usize) -> [f32; 2] {
        let scale = 1.0 / f32::from(i16::MAX);
        [
            f32::from(self.samples[index * 2]) * scale,
            f32::from(self.samples[index * 2 + 1]) * scale,
        ]
    }
}

/// A waveform: the loudest sample, from 0 to 1, of each stretch of a sound
/// [`PEAKS_PER_SECOND`] long.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Peaks(Vec<f32>);

impl Peaks {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// How long the waveform runs.
    pub fn seconds(&self) -> f64 {
        self.0.len() as f64 / f64::from(PEAKS_PER_SECOND)
    }

    /// The loudest peak from `from` to `to` seconds into the waveform, or 0
    /// where it has none.
    pub fn between(&self, from: f64, to: f64) -> f32 {
        let rate = f64::from(PEAKS_PER_SECOND);
        let first = (from * rate).floor().max(0.0) as usize;
        // At least the peak `from` is in, however short the stretch.
        let last = ((to * rate).ceil().max(0.0) as usize).max(first + 1);
        self.0
            .get(first.min(self.0.len())..last.min(self.0.len()))
            .map_or(0.0, |peaks| peaks.iter().copied().fold(0.0, f32::max))
    }
}

/// A sound placed in a shot's audio (AU3).
#[derive(Debug, Clone)]
pub struct Source {
    pub sound: Arc<Sound>,
    /// Where the sound starts, in frames at [`RATE`] from the start of the
    /// shot's first frame. A negative offset starts it before the shot, so
    /// only its later part is heard.
    pub offset: i64,
    /// How loud it is, 1 being as it was recorded (AU6).
    pub gain: f32,
    /// Audible interval in the film, independent of the clip's offset (EX11).
    pub cut: Option<std::ops::Range<i64>>,
}

impl Source {
    /// When it is heard, in frames at [`RATE`] from the start of the
    /// shot's first frame, or `None` if the cut leaves none of it.
    fn heard(&self) -> Option<std::ops::Range<i64>> {
        let mut heard = self.offset..self.offset + self.sound.frames() as i64;
        if let Some(cut) = &self.cut {
            heard = heard.start.max(cut.start)..heard.end.min(cut.end);
        }
        (!heard.is_empty()).then_some(heard)
    }
}

/// The sounds of a shot's audio, mixed as it plays (AU7).
#[derive(Debug, Clone, Default)]
pub struct Mix {
    pub sources: Vec<Source>,
}

impl Mix {
    pub fn is_empty(&self) -> bool {
        self.end() == 0
    }

    /// Where the last sound ends, in frames at [`RATE`] from the start of
    /// the shot's first frame. Nothing before the shot counts.
    pub fn end(&self) -> u64 {
        self.sources
            .iter()
            .filter_map(|source| source.heard().map(|heard| heard.end))
            .max()
            .map_or(0, |end| end.max(0) as u64)
    }

    /// Adds the stereo frames from `at` frames from the start of the shot's
    /// first frame onward into `out`, left and right interleaved.
    pub fn add_to(&self, at: i64, out: &mut [f32]) {
        let frames = (out.len() / 2) as i64;
        for source in &self.sources {
            // The part of `out` the source plays in.
            let Some(heard) = source.heard() else {
                continue;
            };
            let start = (heard.start - at).clamp(0, frames);
            let end = (heard.end - at).clamp(0, frames);
            for index in start..end {
                let [left, right] = source.sound.frame((at + index - source.offset) as usize);
                let index = index as usize * 2;
                out[index] += left * source.gain;
                out[index + 1] += right * source.gain;
            }
        }
    }

    /// The waveform of the mix from the start of the shot's first frame to
    /// the end of its last sound (AU7).
    pub fn peaks(&self) -> Peaks {
        let end = self.end() as usize;
        let mut buffer = vec![0.0; PEAK_FRAMES * 2];
        let peaks = (0..end.div_ceil(PEAK_FRAMES))
            .map(|peak| {
                buffer.fill(0.0);
                self.add_to((peak * PEAK_FRAMES) as i64, &mut buffer);
                buffer.iter().map(|s| s.abs()).fold(0.0, f32::max).min(1.0)
            })
            .collect();
        Peaks(peaks)
    }
}

/// Where to start drawing a waveform in columns `column` wide, from `left`,
/// with the view's left edge at `edge`: on a column of its own just left
/// of the view, so the columns of a waveform scrolled partly out of view
/// stay where they are on the sound, and do not shift with every pixel
/// scrolled.
pub fn first_column(left: f32, edge: f32, column: f32) -> f32 {
    let skipped = ((edge - column - left) / column).floor().max(0.0);
    left + skipped * column
}

/// How many frames at [`RATE`] a shot's frames at `fps` run for.
pub fn frames_at_rate(frames: i64, fps: u32) -> i64 {
    frames * i64::from(RATE) / i64::from(fps.max(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waveform_columns_stay_on_the_sound_as_it_scrolls_out_of_view() {
        // A waveform fully in view starts at its left.
        assert_eq!(first_column(10.0, 0.0, 2.0), 10.0);
        // Partly scrolled out, it starts on one of its own columns just
        // left of the view, however far it has been scrolled.
        for edge in [20.0, 20.3, 20.7, 21.1, 21.9] {
            let x = first_column(10.0, edge, 2.0);
            assert_eq!((x - 10.0) % 2.0, 0.0, "{edge}");
            assert!(x <= edge && x > edge - 4.0, "{edge} {x}");
        }
    }

    /// A sound of `frames` stereo frames, each `level` loud.
    fn tone(frames: usize, level: f32) -> Arc<Sound> {
        Arc::new(Sound::from_stereo(&vec![level; frames * 2]))
    }

    /// A sound of `frames` stereo frames, `left` and `right` loud.
    fn stereo(frames: usize, left: f32, right: f32) -> Arc<Sound> {
        let samples: Vec<f32> = (0..frames).flat_map(|_| [left, right]).collect();
        Arc::new(Sound::from_stereo(&samples))
    }

    /// The left or right channel of interleaved `samples`, to two decimals.
    fn channel(samples: &[f32], right: bool) -> Vec<f32> {
        samples
            .chunks(2)
            .map(|f| (f[usize::from(right)] * 100.0).round() / 100.0)
            .collect()
    }

    #[test]
    fn sounds_are_mixed_where_they_are_placed() {
        let mix = Mix {
            sources: vec![
                Source {
                    sound: tone(4, 0.25),
                    offset: 2,
                    gain: 1.0,
                    cut: None,
                },
                Source {
                    sound: stereo(4, 0.25, 0.1),
                    offset: -2,
                    gain: 2.0,
                    cut: None,
                },
            ],
        };
        assert_eq!(mix.end(), 6);
        let mut out = vec![0.0; 16];
        mix.add_to(0, &mut out);
        // The second sound started two frames before the shot.
        assert_eq!(
            channel(&out, false),
            [0.5, 0.5, 0.25, 0.25, 0.25, 0.25, 0.0, 0.0]
        );
        // Each channel is mixed on its own.
        assert_eq!(
            channel(&out, true),
            [0.2, 0.2, 0.25, 0.25, 0.25, 0.25, 0.0, 0.0]
        );
        // Starting part way in.
        let mut out = vec![0.0; 4];
        mix.add_to(5, &mut out);
        assert!((out[0] - 0.25).abs() < 1e-3 && out[2] == 0.0, "{out:?}");
    }

    #[test]
    fn a_cut_sound_stops_where_it_is_cut() {
        let mix = Mix {
            sources: vec![Source {
                sound: tone(8, 0.5),
                offset: 1,
                gain: 1.0,
                cut: Some(0..4),
            }],
        };
        assert_eq!(mix.end(), 4);
        let mut out = vec![0.0; 12];
        mix.add_to(0, &mut out);
        let left: Vec<f32> = out
            .chunks(2)
            .map(|f| (f[0] * 10.0).round() / 10.0)
            .collect();
        assert_eq!(left, [0.0, 0.5, 0.5, 0.5, 0.0, 0.0]);
    }

    #[test]
    fn a_clip_before_a_cut_skips_its_hidden_samples() {
        let mix = Mix {
            sources: vec![Source {
                sound: Arc::new(Sound::from_stereo(&[
                    0.1, 0.1, 0.2, 0.2, 0.3, 0.3, 0.4, 0.4,
                ])),
                offset: 1,
                gain: 1.,
                cut: Some(3..4),
            }],
        };
        let mut out = [0.; 6];
        mix.add_to(2, &mut out);
        assert_eq!(&out[..2], &[0., 0.]);
        assert!((out[2] - 0.3).abs() < 0.001);
        assert_eq!(&out[4..], &[0., 0.]);
    }

    #[test]
    fn a_sound_outside_its_cut_is_never_heard() {
        for offset in [-20, 10] {
            let mix = Mix {
                sources: vec![Source {
                    sound: tone(4, 0.5),
                    offset,
                    gain: 1.0,
                    cut: Some(2..6),
                }],
            };
            assert!(mix.is_empty());
            let mut out = [0.0; 16];
            mix.add_to(0, &mut out);
            assert!(out.iter().all(|s| *s == 0.0));
        }
    }

    #[test]
    fn a_sound_before_the_shot_does_not_count() {
        let mix = Mix {
            sources: vec![Source {
                sound: tone(4, 0.5),
                offset: -10,
                gain: 1.0,
                cut: None,
            }],
        };
        assert_eq!(mix.end(), 0);
        assert!(mix.is_empty());
        assert!(mix.peaks().is_empty());
        assert!(Mix::default().is_empty());
    }

    #[test]
    fn waveform_holds_the_loudest_sample_of_each_stretch() {
        let mut samples = vec![0.0; PEAK_FRAMES * 3 * 2];
        samples[PEAK_FRAMES * 2 + 5] = -0.5;
        let sound = Sound::from_stereo(&samples);
        assert_eq!(sound.frames(), PEAK_FRAMES * 3);
        let peaks = sound.peaks();
        assert_eq!(peaks.0.len(), 3);
        assert_eq!(peaks.0[0], 0.0);
        assert!((peaks.0[1] - 0.5).abs() < 1e-3);
        let second = 1.0 / f64::from(PEAKS_PER_SECOND);
        assert!((peaks.between(second, 2.0 * second) - 0.5).abs() < 1e-3);
        assert_eq!(peaks.between(0.0, second), 0.0);
        // A stretch shorter than a peak still finds the peak it is in.
        assert!((peaks.between(1.2 * second, 1.3 * second) - 0.5).abs() < 1e-3);
        assert_eq!(peaks.between(10.0, 11.0), 0.0);

        // The mix's waveform adds the sounds together, clipped at 1.
        let mix = Mix {
            sources: vec![
                Source {
                    sound: tone(PEAK_FRAMES, 0.75),
                    offset: 0,
                    gain: 1.0,
                    cut: None,
                },
                Source {
                    sound: tone(PEAK_FRAMES * 2, 0.75),
                    offset: 0,
                    gain: 1.0,
                    cut: None,
                },
            ],
        };
        let peaks = mix.peaks();
        assert_eq!(peaks.0.len(), 2);
        assert_eq!(peaks.0[0], 1.0);
        assert!((peaks.0[1] - 0.75).abs() < 1e-3);
    }

    #[test]
    fn frames_convert_to_samples() {
        assert_eq!(frames_at_rate(12, 12), i64::from(RATE));
        assert_eq!(frames_at_rate(-24, 24), -i64::from(RATE));
        assert_eq!(frames_at_rate(1, 30), 1600);
    }
}
