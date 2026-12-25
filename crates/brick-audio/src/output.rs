//! Playing a shot's audio in time with its frames (AU8). Sound goes to the
//! operating system's default output: on Linux by speaking the PulseAudio
//! protocol, which PipeWire serves too, so no LGPL sound library is loaded
//! (R6), and through Core Audio or WASAPI elsewhere.
//!
//! The output is opened on a thread of its own when playback starts and
//! closed when it stops, so the UI never waits for it (AT1).

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use super::{Mix, RATE};

/// The part of a shot's audio that plays, and when.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Segment {
    /// Where it starts, in frames at [`RATE`] from the start of the shot's
    /// first frame.
    pub from: i64,
    /// How long it runs, in frames at [`RATE`].
    pub len: u64,
    /// Whether it starts over when it ends, as looping playback does (AT7).
    pub looping: bool,
    /// When its first frame is heard: when the first frame of playback is
    /// shown.
    pub started: Clock,
}

/// When playback started, which may be earlier than the computer's clock
/// goes back to, as it can be soon after the computer starts: playback
/// that goes on from a frame far into a take started that long ago. It is
/// kept as an instant the clock reaches and the time played before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Clock {
    at: Instant,
    before: Duration,
}

impl Clock {
    /// `ago` before `now`.
    pub fn back(now: Instant, ago: Duration) -> Clock {
        match now.checked_sub(ago) {
            Some(at) => Clock {
                at,
                before: Duration::ZERO,
            },
            None => Clock {
                at: now,
                before: ago,
            },
        }
    }

    /// How long after it `then` is, or zero when `then` is earlier.
    pub fn since(self, then: Instant) -> Duration {
        match then.checked_duration_since(self.at) {
            Some(after) => self.before.saturating_add(after),
            None => self.before.saturating_sub(self.at - then),
        }
    }

    /// How long ago it was.
    pub fn elapsed(self) -> Duration {
        self.since(Instant::now())
    }
}

impl From<Instant> for Clock {
    fn from(at: Instant) -> Clock {
        Clock {
            at,
            before: Duration::ZERO,
        }
    }
}

impl Segment {
    /// Where in the shot's audio the frame `at` frames into the segment is,
    /// or `None` once a segment that does not loop has ended.
    fn position(&self, at: i64) -> Option<i64> {
        if self.len == 0 {
            return None;
        }
        let len = self.len as i64;
        if self.looping {
            Some(self.from + at.rem_euclid(len))
        } else {
            (0..len).contains(&at).then_some(self.from + at)
        }
    }
}

/// Audio playing.
struct Playing {
    mix: Mix,
    segment: Segment,
    /// How loud the whole mix plays, 1 being as mixed (F36).
    gain: f32,
    /// How far into the segment the next frame written is, in frames at
    /// [`RATE`]. Set from the clock when the output first asks for sound,
    /// so sound that starts late still lines up with the frames.
    at: Option<f64>,
    /// Counts what the player has played, to tell this from what follows.
    id: u64,
}

impl Playing {
    /// Whether all of a segment that does not loop has been written out.
    fn done(&self) -> bool {
        !self.segment.looping && self.at.is_some_and(|at| at >= self.segment.len as f64)
    }

    /// Fills `out`, `channels` samples a frame at `rate`, with what plays
    /// next, heard `latency` after now.
    fn fill(&mut self, out: &mut [f32], channels: usize, rate: u32, latency: Duration) {
        let segment = self.segment;
        let at = self.at.get_or_insert_with(|| {
            let heard = Instant::now() + latency;
            segment.started.since(heard).as_secs_f64() * f64::from(RATE)
        });
        let step = f64::from(RATE) / f64::from(rate.max(1));
        for frame in out.chunks_exact_mut(channels.max(1)) {
            let mut sample = [0.0; 2];
            if let Some(position) = segment.position(at.floor() as i64) {
                self.mix.add_to(position, &mut sample);
            }
            let [left, right] = sample.map(|s| (s * self.gain).clamp(-1.0, 1.0));
            match frame {
                [mono] => *mono = f32::midpoint(left, right),
                [l, r, rest @ ..] => {
                    *l = left;
                    *r = right;
                    rest.fill(0.0);
                }
                [] => {}
            }
            *at += step;
        }
    }
}

/// What plays, shared with the output's thread.
type Shared = Arc<Mutex<Option<Playing>>>;

/// Fills `out`, `channels` samples a frame at `rate`, with what plays next,
/// heard `latency` after now, or silence when nothing does.
fn fill(shared: &Shared, out: &mut [f32], channels: usize, rate: u32, latency: Duration) {
    out.fill(0.0);
    // A thread that panicked holding the lock leaves silence.
    let Ok(mut playing) = shared.lock() else {
        return;
    };
    if let Some(playing) = playing.as_mut() {
        playing.fill(out, channels, rate, latency);
    }
}

/// Says why the output cannot play, from the output's own error, ready to
/// show (U5).
pub type Unavailable = fn(String) -> String;

/// Plays a shot's audio on the default output (AU8).
pub struct Player {
    shared: Shared,
    /// Asks the output's thread to open the output for what plays, by its
    /// id, or to close it.
    open: Option<Sender<Option<u64>>>,
    /// Counts what it has played ([`Playing::id`]).
    played: u64,
    errors: Receiver<String>,
    error_sender: Sender<String>,
    unavailable: Unavailable,
    /// How loud everything it plays is, 1 being as mixed (F36).
    gain: f32,
}

impl Default for Player {
    fn default() -> Self {
        Self::new(|error| t!("audio-output-unavailable", error = error))
    }
}

impl Player {
    /// A player whose errors say what could not be played with
    /// `unavailable`.
    pub fn new(unavailable: Unavailable) -> Self {
        let (error_sender, errors) = mpsc::channel();
        Self {
            shared: Arc::default(),
            open: None,
            played: 0,
            errors,
            error_sender,
            unavailable,
            gain: 1.0,
        }
    }

    /// Sets how loud everything it plays is, 1 being as mixed, heard at
    /// once in what is playing (F36).
    pub fn set_gain(&mut self, gain: f32) {
        let gain = gain.max(0.0);
        if self.gain == gain {
            return;
        }
        self.gain = gain;
        if let Ok(mut playing) = self.shared.lock()
            && let Some(playing) = playing.as_mut()
        {
            playing.gain = gain;
        }
    }

    /// Plays all of `mix` once, from its start as soon as the output is
    /// open rather than from where a clock is by then, in place of anything
    /// playing. A sound effect is heard whole however long the output takes
    /// to open (C17).
    pub fn play_whole(&mut self, mix: Mix) {
        let segment = Segment {
            from: 0,
            len: mix.end(),
            looping: false,
            started: Instant::now().into(),
        };
        if mix.is_empty() {
            self.stop();
            return;
        }
        self.played += 1;
        if let Ok(mut playing) = self.shared.lock() {
            *playing = Some(Playing {
                mix,
                segment,
                gain: self.gain,
                at: Some(0.0),
                id: self.played,
            });
        }
        self.ask(Some(self.played));
    }

    /// Whether what [`Player::play_whole`] played has been written out
    /// whole, or nothing plays. Looping playback never finishes.
    pub fn finished(&self) -> bool {
        self.shared
            .lock()
            .map_or(true, |playing| playing.as_ref().is_none_or(Playing::done))
    }

    /// Plays `segment` of `mix`, in place of anything playing.
    pub fn play(&mut self, mix: Mix, segment: Segment) {
        if mix.is_empty() {
            self.stop();
            return;
        }
        self.played += 1;
        if let Ok(mut playing) = self.shared.lock() {
            *playing = Some(Playing {
                mix,
                segment,
                gain: self.gain,
                at: None,
                id: self.played,
            });
        }
        self.ask(Some(self.played));
    }

    /// Stops what is playing.
    pub fn stop(&mut self) {
        let was = self
            .shared
            .lock()
            .ok()
            .and_then(|mut playing| playing.take())
            .is_some();
        if was {
            self.ask(None);
        }
    }

    /// Why the output could not play since this was last asked, to show
    /// (U5).
    pub fn errors(&self) -> Vec<String> {
        self.errors.try_iter().collect()
    }

    fn ask(&mut self, open: Option<u64>) {
        let sender = self.open.get_or_insert_with(|| {
            let (sender, asked) = mpsc::channel();
            let shared = self.shared.clone();
            let errors = self.error_sender.clone();
            let unavailable = self.unavailable;
            thread::spawn(move || run(&asked, &shared, &errors, unavailable));
            sender
        });
        // The thread only ends when the player is dropped.
        let _ = sender.send(open);
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Opens and closes the output as asked, until the player is dropped.
fn run(
    asked: &Receiver<Option<u64>>,
    shared: &Shared,
    errors: &Sender<String>,
    unavailable: Unavailable,
) {
    let mut output = None;
    while let Ok(open) = asked.recv() {
        // Only the latest wish counts.
        let open = asked.try_iter().last().unwrap_or(open);
        let Some(id) = open else {
            output = None;
            continue;
        };
        if output.is_none() {
            match backend::Output::open(shared.clone(), errors.clone(), unavailable) {
                Ok(opened) => output = Some(opened),
                Err(e) => {
                    // Nothing will take it to its end. What has been played
                    // since is tried on its own.
                    if let Ok(mut playing) = shared.lock() {
                        playing.take_if(|playing| playing.id == id);
                    }
                    let _ = errors.send(e);
                }
            }
        }
    }
}

#[cfg(target_os = "linux")]
mod backend {
    //! The PulseAudio protocol, spoken without a C library.

    use std::sync::mpsc::Sender;
    use std::time::Duration;

    use futures_executor::block_on;
    use pulseaudio::{AsPlaybackSource, protocol};

    use super::{RATE, Shared, Unavailable, fill};

    /// How much sound the server is asked to keep ready, which is about how
    /// long it takes to be heard.
    const BUFFERED: Duration = Duration::from_millis(40);

    /// About how long after it is written a sample is heard.
    const LATENCY: Duration = Duration::from_millis(25);

    /// Frames filled at a time.
    const CHUNK: usize = 256;

    pub(super) struct Output {
        stream: Option<pulseaudio::PlaybackStream>,
        _client: pulseaudio::Client,
    }

    impl Output {
        pub(super) fn open(
            shared: Shared,
            _errors: Sender<String>,
            unavailable: Unavailable,
        ) -> Result<Self, String> {
            let unavailable = |e: pulseaudio::ClientError| unavailable(e.to_string());
            let client = pulseaudio::Client::from_env(c"Brick").map_err(unavailable)?;
            let frame_bytes = 2 * std::mem::size_of::<f32>();
            let bytes =
                |time: Duration| (time.as_secs_f64() * f64::from(RATE)) as u32 * frame_bytes as u32;
            let params = protocol::PlaybackStreamParams {
                sample_spec: protocol::SampleSpec {
                    format: protocol::SampleFormat::Float32Le,
                    channels: 2,
                    sample_rate: RATE,
                },
                channel_map: protocol::ChannelMap::stereo(),
                cvolume: Some(protocol::ChannelVolume::norm(2)),
                sink_name: Some(protocol::DEFAULT_SINK.to_owned()),
                buffer_attr: protocol::stream::BufferAttr {
                    target_length: bytes(BUFFERED),
                    minimum_request_length: bytes(BUFFERED / 4),
                    ..Default::default()
                },
                flags: protocol::stream::StreamFlags {
                    adjust_latency: true,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut samples = [0.0f32; CHUNK * 2];
            let callback = move |buffer: &mut [u8]| {
                for bytes in buffer.chunks_mut(CHUNK * frame_bytes) {
                    let out = &mut samples[..bytes.len() / std::mem::size_of::<f32>()];
                    fill(&shared, out, 2, RATE, LATENCY);
                    for (sample, bytes) in out.iter().zip(bytes.as_chunks_mut::<4>().0) {
                        bytes.copy_from_slice(&sample.to_le_bytes());
                    }
                }
                // Never 0, which would end the stream.
                buffer.len()
            };
            let stream =
                block_on(client.create_playback_stream(params, callback.as_playback_source()))
                    .map_err(unavailable)?;
            Ok(Self {
                stream: Some(stream),
                _client: client,
            })
        }
    }

    impl Drop for Output {
        fn drop(&mut self) {
            if let Some(stream) = self.stream.take() {
                let _ = block_on(stream.delete());
            }
        }
    }
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
mod backend {
    //! Core Audio on macOS and WASAPI on Windows, through cpal.

    use std::sync::mpsc::Sender;

    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use cpal::{FromSample, SampleFormat, SizedSample};

    use super::{Shared, Unavailable, fill};

    pub(super) struct Output {
        _stream: cpal::Stream,
    }

    impl Output {
        pub(super) fn open(
            shared: Shared,
            errors: Sender<String>,
            unavailable: Unavailable,
        ) -> Result<Self, String> {
            let device = cpal::default_host()
                .default_output_device()
                .ok_or_else(|| t!("audio-output-none"))?;
            let config = device
                .default_output_config()
                .map_err(|e| unavailable(e.to_string()))?;
            let stream = match config.sample_format() {
                SampleFormat::F32 => {
                    build::<f32>(&device, config.config(), shared, errors, unavailable)
                }
                SampleFormat::I16 => {
                    build::<i16>(&device, config.config(), shared, errors, unavailable)
                }
                SampleFormat::U16 => {
                    build::<u16>(&device, config.config(), shared, errors, unavailable)
                }
                SampleFormat::I32 => {
                    build::<i32>(&device, config.config(), shared, errors, unavailable)
                }
                format => Err(unavailable(format!("{format:?}"))),
            }?;
            stream.play().map_err(|e| unavailable(e.to_string()))?;
            Ok(Self { _stream: stream })
        }
    }

    fn build<T>(
        device: &cpal::Device,
        config: cpal::StreamConfig,
        shared: Shared,
        errors: Sender<String>,
        unavailable: Unavailable,
    ) -> Result<cpal::Stream, String>
    where
        T: SizedSample + FromSample<f32>,
    {
        let channels = usize::from(config.channels);
        let rate = config.sample_rate;
        let mut samples = Vec::new();
        device
            .build_output_stream(
                config,
                move |data: &mut [T], info: &cpal::OutputCallbackInfo| {
                    let time = info.timestamp();
                    let latency = time.playback.duration_since(time.callback);
                    samples.resize(data.len(), 0.0);
                    fill(&shared, &mut samples, channels, rate, latency);
                    for (out, sample) in data.iter_mut().zip(&samples) {
                        *out = T::from_sample(*sample);
                    }
                },
                move |e| {
                    let _ = errors.send(unavailable(e.to_string()));
                },
                None,
            )
            .map_err(|e| unavailable(e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::super::{Sound, Source};
    use super::*;

    fn segment(from: i64, len: u64, looping: bool, started: Instant) -> Segment {
        Segment {
            from,
            len,
            looping,
            started: started.into(),
        }
    }

    #[test]
    fn a_clock_reaches_back_past_where_the_computer_clock_starts() {
        let now = Instant::now();
        let ago = Duration::from_millis(500);
        assert_eq!(Clock::from(now).since(now + ago), ago);
        // No clock goes back this far, so the time before it is kept.
        let far = Clock::back(now, Duration::MAX);
        assert_eq!(
            far,
            Clock {
                at: now,
                before: Duration::MAX
            }
        );
        assert_eq!(far.since(now + ago), Duration::MAX);
        // Kept as a later instant and the time before it, it reads the same
        // either side of that instant.
        let kept = Clock {
            at: now + 2 * ago,
            before: 3 * ago,
        };
        assert_eq!(kept.since(now + 2 * ago), 3 * ago);
        assert_eq!(kept.since(now + 3 * ago), 4 * ago);
        assert_eq!(kept.since(now), ago);
        assert_eq!(kept.since(now + ago), 2 * ago);
        // A start still to come is zero until it comes.
        let later = Clock::from(now + ago);
        assert_eq!(later.since(now), Duration::ZERO);
        assert_eq!(later.since(now + 2 * ago), ago);
    }

    #[test]
    fn segments_end_or_loop() {
        let now = Instant::now();
        let once = segment(100, 10, false, now);
        assert_eq!(once.position(0), Some(100));
        assert_eq!(once.position(9), Some(109));
        assert_eq!(once.position(10), None);
        let looping = segment(100, 10, true, now);
        assert_eq!(looping.position(10), Some(100));
        assert_eq!(looping.position(25), Some(105));
        assert_eq!(segment(0, 0, true, now).position(0), None);
    }

    #[test]
    fn sound_starts_where_the_clock_is() {
        // A rising ramp, so each frame says where it is.
        let samples: Vec<f32> = (0..RATE as usize)
            .flat_map(|i| {
                let level = i as f32 / RATE as f32;
                [level, level]
            })
            .collect();
        let mix = Mix {
            sources: vec![Source {
                sound: Arc::new(Sound::from_stereo(&samples)),
                offset: 0,
                gain: 1.0,
                cut: None,
            }],
        };
        // Playback started half a second ago, so the sound written now is
        // heard half a second in, and later with latency.
        let started = Instant::now()
            .checked_sub(Duration::from_millis(500))
            .unwrap();
        let mut playing = Playing {
            mix: mix.clone(),
            segment: segment(0, u64::from(RATE), false, started),
            gain: 1.0,
            at: None,
            id: 1,
        };
        let mut out = [0.0; 8];
        playing.fill(&mut out, 2, RATE, Duration::from_millis(100));
        assert!((out[0] - 0.6).abs() < 0.02, "{out:?}");
        // The next frame follows on, in both channels.
        assert!(out[2] > out[0] && out[3] == out[2]);

        // A mono output at half the rate takes every other frame.
        let mut playing = Playing {
            mix,
            segment: segment(0, u64::from(RATE), false, Instant::now()),
            gain: 1.0,
            at: Some(4800.0),
            id: 1,
        };
        let mut out = [0.0; 2];
        playing.fill(&mut out, 1, RATE / 2, Duration::ZERO);
        assert!((out[0] - 0.1).abs() < 1e-3);
        assert!((out[1] - (4802.0 / RATE as f32)).abs() < 1e-3);
    }

    #[test]
    fn nothing_plays_after_a_segment_ends() {
        let mix = Mix {
            sources: vec![Source {
                sound: Arc::new(Sound::from_stereo(&[0.5; 200])),
                offset: 0,
                gain: 1.0,
                cut: None,
            }],
        };
        let mut playing = Playing {
            mix,
            segment: segment(0, 2, false, Instant::now()),
            gain: 1.0,
            at: Some(0.0),
            id: 1,
        };
        assert!(!playing.done());
        let mut out = [0.0; 8];
        playing.fill(&mut out, 2, RATE, Duration::ZERO);
        assert!(out[0] > 0.4 && out[2] > 0.4);
        assert_eq!(&out[4..], [0.0; 4]);
        assert!(playing.done());
        // A loop is never done.
        playing.segment.looping = true;
        assert!(!playing.done());
    }

    #[test]
    fn a_whole_sound_starts_at_its_beginning_however_late() {
        let mix = Mix {
            sources: vec![Source {
                sound: Arc::new(Sound::from_stereo(&[0.5; 200])),
                offset: 0,
                gain: 1.0,
                cut: None,
            }],
        };
        // Asked for long after it was started, as when the output is slow to
        // open, its first frame is still heard first.
        let mut playing = Playing {
            mix,
            segment: segment(
                0,
                100,
                false,
                Instant::now().checked_sub(Duration::from_secs(5)).unwrap(),
            ),
            gain: 1.0,
            at: Some(0.0),
            id: 1,
        };
        let mut out = [0.0; 4];
        playing.fill(&mut out, 2, RATE, Duration::from_millis(100));
        assert!(out[0] > 0.4, "{out:?}");
    }

    #[test]
    fn the_player_gain_scales_what_plays() {
        let mix = Mix {
            sources: vec![Source {
                sound: Arc::new(Sound::from_stereo(&[0.5; 200])),
                offset: 0,
                gain: 1.0,
                cut: None,
            }],
        };
        let mut playing = Playing {
            mix,
            segment: segment(0, 100, false, Instant::now()),
            gain: 0.5,
            at: Some(0.0),
            id: 1,
        };
        let mut out = [0.0; 4];
        playing.fill(&mut out, 2, RATE, Duration::ZERO);
        assert!((out[0] - 0.25).abs() < 1e-3, "{out:?}");
        // Louder than the output allows is held at its most.
        playing.gain = 4.0;
        playing.fill(&mut out, 2, RATE, Duration::ZERO);
        assert_eq!(out[0], 1.0);
    }
}
