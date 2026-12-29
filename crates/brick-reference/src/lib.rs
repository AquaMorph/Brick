//! A shot's reference video (AU4): read in the background into a picture for
//! every frame of the shot it runs over, at the project frame rate, to be
//! shown beside the animation (AU10, AU11).
//!
//! Its pictures are kept in memory as small JPEGs, so a long video does not
//! fill the memory, and decoded again as they are shown.

#[macro_use]
extern crate brick_i18n;

#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod reader;
#[cfg(any(target_os = "macos", target_os = "windows"))]
#[path = "native.rs"]
mod reader;

mod cache;

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;

use image::{RgbImage, RgbaImage};

#[cfg(feature = "fuzzing")]
pub use cache::fuzz as fuzz_cache;

/// The longest part of a video that is read (AU4).
pub const MAX_LENGTH: Duration = Duration::from_secs(5 * 60);

/// The longest side of a picture kept for showing.
const MAX_SIDE: u32 = 640;

/// How finely its pictures are compressed, from 1 to 100.
const QUALITY: u8 = 85;

/// A reference video read for a frame rate.
#[derive(Debug, Default)]
pub struct Video {
    /// The picture shown on each frame from the one the video starts on, as
    /// a JPEG. Frames with the same picture share it.
    frames: Vec<Arc<[u8]>>,
}

impl Video {
    /// A video showing the JPEGs `frames`, one for each frame.
    pub fn new(frames: Vec<Arc<[u8]>>) -> Self {
        Self { frames }
    }

    /// How many frames it runs over.
    pub fn len(&self) -> usize {
        self.frames.len()
    }

    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    /// The JPEG of the picture shown `index` frames after it starts.
    pub fn frame(&self, index: usize) -> Option<&Arc<[u8]>> {
        self.frames.get(index)
    }
}

/// How far reading a video has got, from 0 to 1000, and whether to stop.
#[derive(Debug, Default)]
pub struct Progress {
    permille: AtomicU32,
    cancel: AtomicBool,
}

impl Progress {
    /// From 0 to 1.
    pub fn fraction(&self) -> f32 {
        self.permille.load(Ordering::Relaxed) as f32 / 1000.0
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    fn canceled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

/// Reads the video at `path` into a picture for each frame at `fps` from
/// where it starts: the picture shown at that moment, the latest one that
/// starts before it. Pictures are turned upright as the video says. The
/// error says why it cannot be read, ready to show.
pub fn read(path: &Path, fps: u32, progress: &Progress) -> Result<Video, String> {
    let mut reader = reader::Reader::open(path)?;
    let rotation = reader.rotation();
    let duration = reader.duration().filter(|d| !d.is_zero());
    let mut sampler = Sampler::new(fps, rotation);
    while let Some((time, picture)) = reader.next()? {
        if progress.canceled() {
            return Err(t!("reference-canceled"));
        }
        if time > MAX_LENGTH {
            break;
        }
        if let Some(duration) = duration {
            let done = (time.as_secs_f64() / duration.as_secs_f64()).clamp(0.0, 1.0);
            progress
                .permille
                .store((done * 1000.0) as u32, Ordering::Relaxed);
        }
        sampler.add(time, picture)?;
    }
    sampler.finish()
}

/// Reads the video at `path` as [`read`] does, unless it was read for
/// `fps` before and kept in `cache_dir` (P9): then the kept pictures are
/// used. A video read is kept there for next time; if keeping it fails,
/// it is read again next time.
pub fn read_cached(
    path: &Path,
    cache_dir: &Path,
    fps: u32,
    progress: &Progress,
) -> Result<Video, String> {
    let key = cache::Key::of(path, fps);
    let file = key.as_ref().map(|key| key.file(cache_dir));
    if let (Some(key), Some(file)) = (&key, &file)
        && let Some(video) = cache::load(file, key)
    {
        return Ok(video);
    }
    let video = read(path, fps, progress)?;
    if let (Some(key), Some(file)) = (&key, &file) {
        let _ = cache::save(file, key, &video);
    }
    Ok(video)
}

/// Whether the video at `path` can be read: it opens and gives a picture.
/// The error says why not, ready to show.
pub fn check(path: &Path) -> Result<(), String> {
    let mut reader = reader::Reader::open(path)?;
    match reader.next()? {
        Some(_) => Ok(()),
        None => Err(t!("reference-empty")),
    }
}

/// Turns pictures, as a video shows them, into a picture for each frame.
struct Sampler {
    fps: u32,
    rotation: u32,
    frames: Vec<Arc<[u8]>>,
    current: Option<Current>,
}

/// The latest picture, from when it starts, and its JPEG once made.
struct Current {
    time: Duration,
    picture: RgbaImage,
    jpeg: Option<Arc<[u8]>>,
}

impl Sampler {
    fn new(fps: u32, rotation: u32) -> Self {
        Self {
            fps: fps.max(1),
            rotation,
            frames: Vec::new(),
            current: None,
        }
    }

    fn frame_time(&self, index: usize) -> f64 {
        index as f64 / f64::from(self.fps)
    }

    /// Takes the next picture, which starts at `time`.
    fn add(&mut self, time: Duration, picture: RgbaImage) -> Result<(), String> {
        // The frames before it show the picture before it, or this one
        // when it is the first.
        if self.current.is_some() {
            while self.frame_time(self.frames.len()) < time.as_secs_f64() {
                let jpeg = self.current_jpeg()?;
                self.frames.push(jpeg);
            }
        }
        self.current = Some(Current {
            time,
            picture,
            jpeg: None,
        });
        Ok(())
    }

    /// The JPEG of the latest picture, made the first time it is used.
    fn current_jpeg(&mut self) -> Result<Arc<[u8]>, String> {
        let rotation = self.rotation;
        let Some(current) = &mut self.current else {
            return Err(t!("reference-empty"));
        };
        if let Some(jpeg) = &current.jpeg {
            return Ok(jpeg.clone());
        }
        let made = encode(&current.picture, rotation)?;
        current.jpeg = Some(made.clone());
        Ok(made)
    }

    fn finish(mut self) -> Result<Video, String> {
        let Some(current) = &self.current else {
            return Err(t!("reference-empty"));
        };
        // The last picture shows on the frames it starts before, and on
        // the next one at least.
        let end = current.time.as_secs_f64();
        let last = self.current_jpeg()?;
        self.frames.push(last.clone());
        while self.frame_time(self.frames.len()) <= end {
            self.frames.push(last.clone());
        }
        Ok(Video {
            frames: self.frames,
        })
    }
}

/// A picture turned `rotation` degrees clockwise, scaled to fit
/// [`MAX_SIDE`], as a JPEG.
fn encode(picture: &RgbaImage, rotation: u32) -> Result<Arc<[u8]>, String> {
    let (width, height) = picture.dimensions();
    let scale = (MAX_SIDE as f32 / width.max(height).max(1) as f32).min(1.0);
    let size = |side: u32| ((side as f32 * scale).round() as u32).max(1);
    let small = image::imageops::thumbnail(picture, size(width), size(height));
    let upright = match rotation {
        90 => image::imageops::rotate90(&small),
        180 => image::imageops::rotate180(&small),
        270 => image::imageops::rotate270(&small),
        _ => small,
    };
    let rgb: RgbImage = image::DynamicImage::ImageRgba8(upright).to_rgb8();
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, QUALITY)
        .encode_image(&rgb)
        .map_err(|e| t!("reference-unreadable", error = e.to_string()))?;
    Ok(jpeg.into())
}

/// How many degrees clockwise a picture turns to stand upright, from the
/// first four values of a video's display matrix: `a`, `b`, `c`, and `d`.
/// Only quarter turns are understood; anything else is left as it is.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn rotation(a: f64, b: f64, c: f64, d: f64) -> u32 {
    let near = |x: f64, y: f64| (x - y).abs() < 0.01;
    if near(a, 0.0) && near(d, 0.0) && b > 0.0 && c < 0.0 {
        90
    } else if near(b, 0.0) && near(c, 0.0) && a < 0.0 && d < 0.0 {
        180
    } else if near(a, 0.0) && near(d, 0.0) && b < 0.0 && c > 0.0 {
        270
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(level: u8) -> RgbaImage {
        RgbaImage::from_pixel(64, 32, image::Rgba([level, level, level, 255]))
    }

    fn ms(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    fn size(video: &Video) -> (u32, u32) {
        let picture = image::load_from_memory(&video.frames[0]).unwrap();
        (picture.width(), picture.height())
    }

    /// The brightness of each frame's picture.
    fn levels(video: &Video) -> Vec<u8> {
        video
            .frames
            .iter()
            .map(|jpeg| image::load_from_memory(jpeg).unwrap().to_rgb8()[(10, 10)][0])
            .map(|level| ((f32::from(level) / 50.0).round() * 50.0) as u8)
            .collect()
    }

    #[test]
    fn each_frame_shows_the_picture_showing_then() {
        // A 25 fps video sampled at 12 fps: frames at 0, 83, 167, 250 ms.
        let mut sampler = Sampler::new(12, 0);
        for (index, level) in [0, 50, 100, 150, 200, 250, 250].into_iter().enumerate() {
            sampler.add(ms(index as u64 * 40), picture(level)).unwrap();
        }
        let video = sampler.finish().unwrap();
        // 0 ms: the first; 83 ms: the third (80 ms); 167 ms: the fifth
        // (160 ms); 250 ms: the last, which starts at 240 ms.
        assert_eq!(levels(&video), [0, 100, 200, 250]);
        assert_eq!(size(&video), (64, 32));

        // A picture held for longer shows on every frame it covers, and a
        // video starting late shows its first picture from the start.
        let mut sampler = Sampler::new(10, 0);
        sampler.add(ms(50), picture(0)).unwrap();
        sampler.add(ms(350), picture(200)).unwrap();
        let video = sampler.finish().unwrap();
        assert_eq!(levels(&video), [0, 0, 0, 0, 200]);
        // Frames with the same picture share it.
        assert!(Arc::ptr_eq(&video.frames[0], &video.frames[3]));
    }

    #[test]
    fn a_video_without_pictures_says_so() {
        assert!(Sampler::new(24, 0).finish().is_err());
    }

    #[test]
    fn pictures_are_turned_upright_and_kept_small() {
        let tall = RgbaImage::new(1920, 1080);
        let jpeg = encode(&tall, 90).unwrap();
        let read = image::load_from_memory(&jpeg).unwrap();
        assert_eq!((read.width(), read.height()), (360, 640));
        let jpeg = encode(&RgbaImage::new(320, 200), 0).unwrap();
        let read = image::load_from_memory(&jpeg).unwrap();
        assert_eq!((read.width(), read.height()), (320, 200));
    }

    /// A test video: ten frames at 10 fps, each brighter than the one
    /// before, in H.264 High profile with B-frames, so pictures are decoded
    /// out of the order they are shown, and a second of AAC audio.
    fn test_video(name: &str) -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("testdata")
            .join(name)
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_video_is_read_in_the_order_it_is_shown() {
        let mut reader = reader::Reader::open(&test_video("count.mp4")).unwrap();
        assert_eq!(reader.rotation(), 0);
        assert_eq!(reader.duration(), Some(Duration::from_secs(1)));
        let mut pictures = Vec::new();
        while let Some((time, picture)) = reader.next().unwrap() {
            pictures.push((time, picture[(32, 24)][0]));
        }
        assert_eq!(pictures.len(), 10);
        for (index, pair) in pictures.windows(2).enumerate() {
            assert!(pair[1].1 > pair[0].1, "picture {index}: {pictures:?}");
            assert_eq!(pair[1].0.checked_sub(pair[0].0).unwrap(), ms(100));
        }
        assert_eq!(pictures[0].0, Duration::ZERO);

        // Read at 12 fps, each frame showing the picture showing then.
        let progress = Progress::default();
        let video = read(&test_video("count.mp4"), 12, &progress).unwrap();
        // The last picture, from 900 ms, still shows at 917 ms.
        assert_eq!(video.len(), 12);
        assert_eq!(size(&video), (64, 48));
        assert!(progress.fraction() > 0.85);

        // A phone video held upright is turned to stand.
        let video = read(&test_video("rotated.mp4"), 10, &progress).unwrap();
        assert_eq!(size(&video), (48, 64));
    }

    #[test]
    fn a_videos_audio_is_read() {
        let sound = brick_audio::decode(&test_video("count.mp4")).unwrap();
        let seconds = sound.frames() as f64 / f64::from(brick_audio::RATE);
        assert!((0.9..1.1).contains(&seconds), "{seconds}");
        assert!(sound.peaks().between(0.2, 0.8) > 0.1);
    }

    #[test]
    fn a_file_that_is_not_a_video_says_why() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("clip.mp4");
        std::fs::write(&path, b"not a video").unwrap();
        assert!(read(&path, 12, &Progress::default()).is_err());
        let progress = Progress::default();
        progress.cancel();
        let why = read(&test_video("count.mp4"), 12, &progress).unwrap_err();
        // Elsewhere the system may lack a decoder for the video.
        if cfg!(target_os = "linux") {
            assert_eq!(why, t!("reference-canceled"));
        }
    }

    #[test]
    fn a_video_read_before_is_not_read_again() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("clip.mp4");
        let cache_dir = dir.path().join("cache");
        std::fs::write(&path, b"not a video").unwrap();
        let progress = Progress::default();
        assert!(read_cached(&path, &cache_dir, 12, &progress).is_err());

        // What is kept is used without reading the video.
        let key = cache::Key::of(&path, 12).unwrap();
        let mut sampler = Sampler::new(12, 0);
        sampler.add(ms(0), picture(100)).unwrap();
        let kept = sampler.finish().unwrap();
        cache::save(&key.file(&cache_dir), &key, &kept).unwrap();
        let video = read_cached(&path, &cache_dir, 12, &progress).unwrap();
        assert_eq!(levels(&video), [100]);
        // But not for another frame rate.
        assert!(read_cached(&path, &cache_dir, 24, &progress).is_err());
    }

    #[test]
    fn display_matrices_give_quarter_turns() {
        assert_eq!(rotation(1.0, 0.0, 0.0, 1.0), 0);
        // A phone held upright.
        assert_eq!(rotation(0.0, 1.0, -1.0, 0.0), 90);
        assert_eq!(rotation(-1.0, 0.0, 0.0, -1.0), 180);
        assert_eq!(rotation(0.0, -1.0, 1.0, 0.0), 270);
        assert_eq!(rotation(0.7, 0.7, -0.7, 0.7), 0);
    }
}
