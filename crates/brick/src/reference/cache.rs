//! Reference videos as read, kept in the project cache (P9) so a video is
//! read once rather than every time its shot is opened.
//!
//! A cached video is one file named after the video's path and the frame
//! rate it was read for. It holds each different picture once and, for
//! every frame, which picture it shows. It is only used while the video's
//! size and modification time are the ones it was read from.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::UNIX_EPOCH;

use super::Video;

/// Starts every cache file. Changed whenever the file layout, or how
/// pictures are made, changes, so older files are read again.
const MAGIC: &[u8; 8] = b"BRKREF01";

/// What a cached video was read from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key {
    path: String,
    size: u64,
    modified: u128,
    fps: u32,
}

impl Key {
    /// The key of the video at `path` read for `fps`, or none when the
    /// video cannot be looked at.
    pub fn of(path: &Path, fps: u32) -> Option<Self> {
        let meta = fs::metadata(path).ok()?;
        let modified = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
        Some(Self {
            path: path.to_string_lossy().into_owned(),
            size: meta.len(),
            modified: modified.as_nanos(),
            fps,
        })
    }

    /// The cache file in `dir` for the video and frame rate. Its size and
    /// modification time are checked inside the file, so a changed video
    /// replaces the file rather than leaving the old one behind.
    pub fn file(&self, dir: &Path) -> PathBuf {
        let name = format!("{:016x}-{}.bin", fnv1a(self.path.as_bytes()), self.fps);
        dir.join(name)
    }
}

/// A hash that stays the same across builds, unlike the standard one.
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// The video cached at `file` for `key`, or none when there is none or it
/// was read from something else.
pub fn load(file: &Path, key: &Key) -> Option<Video> {
    let bytes = fs::read(file).ok()?;
    decode(&bytes, key)
}

/// Keeps `video`, read for `key`, at `file`. The file is written aside and
/// moved into place, so it is never seen half written.
pub fn save(file: &Path, key: &Key, video: &Video) -> io::Result<()> {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = file.with_extension(format!(
        "tmp.{}.{}",
        std::process::id(),
        COUNT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::write(&tmp, encode(key, video))?;
    fs::rename(&tmp, file).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })
}

fn encode(key: &Key, video: &Video) -> Vec<u8> {
    let mut pictures: Vec<&Arc<[u8]>> = Vec::new();
    let mut shows = Vec::with_capacity(video.frames.len());
    for frame in &video.frames {
        // Frames sharing a picture follow one another.
        if !pictures.last().is_some_and(|last| Arc::ptr_eq(last, frame)) {
            pictures.push(frame);
        }
        shows.push(pictures.len() as u32 - 1);
    }

    let mut out = Vec::new();
    out.extend_from_slice(MAGIC);
    put_bytes(&mut out, key.path.as_bytes());
    out.extend_from_slice(&key.size.to_le_bytes());
    out.extend_from_slice(&key.modified.to_le_bytes());
    out.extend_from_slice(&key.fps.to_le_bytes());
    out.extend_from_slice(&(pictures.len() as u32).to_le_bytes());
    for picture in pictures {
        put_bytes(&mut out, picture);
    }
    out.extend_from_slice(&(shows.len() as u32).to_le_bytes());
    for index in shows {
        out.extend_from_slice(&index.to_le_bytes());
    }
    out
}

fn put_bytes(out: &mut Vec<u8>, bytes: &[u8]) {
    out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(bytes);
}

fn decode(bytes: &[u8], key: &Key) -> Option<Video> {
    let mut input = Input(bytes);
    if input.take(MAGIC.len())? != MAGIC {
        return None;
    }
    let read = Key {
        path: String::from_utf8(input.bytes()?.to_vec()).ok()?,
        size: u64::from_le_bytes(input.array()?),
        modified: u128::from_le_bytes(input.array()?),
        fps: input.u32()?,
    };
    if read != *key {
        return None;
    }
    let count = input.u32()? as usize;
    let mut pictures: Vec<Arc<[u8]>> = Vec::with_capacity(count.min(input.0.len()));
    for _ in 0..count {
        pictures.push(input.bytes()?.into());
    }
    let count = input.u32()? as usize;
    let mut frames = Vec::with_capacity(count.min(input.0.len() / 4));
    for _ in 0..count {
        frames.push(pictures.get(input.u32()? as usize)?.clone());
    }
    (input.0.is_empty() && !frames.is_empty()).then_some(Video { frames })
}

/// Reads `data` as what follows the key in a cache file, for the key the
/// file was written for (B12).
#[cfg(feature = "fuzzing")]
pub(crate) fn fuzz(data: &[u8]) {
    let key = Key {
        path: "reference.mp4".to_owned(),
        size: 1,
        modified: 2,
        fps: 24,
    };
    let mut file = encode(&key, &Video { frames: Vec::new() });
    // The empty video's picture and frame counts.
    file.truncate(file.len() - 8);
    file.extend_from_slice(data);
    let _ = decode(&file, &key);
}

/// What is left to read of a cache file.
struct Input<'a>(&'a [u8]);

impl<'a> Input<'a> {
    fn take(&mut self, len: usize) -> Option<&'a [u8]> {
        if self.0.len() < len {
            return None;
        }
        let (taken, rest) = self.0.split_at(len);
        self.0 = rest;
        Some(taken)
    }

    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.take(N)?.try_into().ok()
    }

    fn u32(&mut self) -> Option<u32> {
        self.array().map(u32::from_le_bytes)
    }

    fn bytes(&mut self) -> Option<&'a [u8]> {
        let len = self.u32()? as usize;
        self.take(len)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn video() -> Video {
        let a: Arc<[u8]> = Arc::from(&b"first"[..]);
        let b: Arc<[u8]> = Arc::from(&b"second"[..]);
        Video {
            frames: vec![a.clone(), a.clone(), b.clone(), a],
        }
    }

    fn key() -> Key {
        Key {
            path: "/project/0001_A/reference/walk.mp4".into(),
            size: 1234,
            modified: 5678,
            fps: 12,
        }
    }

    #[test]
    fn a_saved_video_is_loaded_as_it_was() {
        let dir = tempfile::tempdir().unwrap();
        let file = key().file(dir.path());
        save(&file, &key(), &video()).unwrap();
        let loaded = load(&file, &key()).unwrap();
        let frames: Vec<&[u8]> = loaded.frames.iter().map(|f| &f[..]).collect();
        assert_eq!(frames, [&b"first"[..], b"first", b"second", b"first"]);
        // Frames that shared a picture still share it.
        assert!(Arc::ptr_eq(&loaded.frames[0], &loaded.frames[1]));
        // Nothing is left beside it.
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn a_changed_video_is_not_loaded() {
        let dir = tempfile::tempdir().unwrap();
        let file = key().file(dir.path());
        save(&file, &key(), &video()).unwrap();
        let changed = Key {
            modified: 9999,
            ..key()
        };
        assert_eq!(changed.file(dir.path()), file);
        assert!(load(&file, &changed).is_none());
        let resized = Key { size: 1, ..key() };
        assert!(load(&file, &resized).is_none());
    }

    #[test]
    fn each_frame_rate_has_its_own_file() {
        let dir = tempfile::tempdir().unwrap();
        let other = Key { fps: 24, ..key() };
        assert_ne!(other.file(dir.path()), key().file(dir.path()));
    }

    #[test]
    fn a_damaged_file_is_not_loaded() {
        let bytes = encode(&key(), &video());
        for len in 0..bytes.len() {
            assert!(decode(&bytes[..len], &key()).is_none(), "{len} bytes");
        }
        let mut bad = bytes.clone();
        bad[0] = b'X';
        assert!(decode(&bad, &key()).is_none());
        assert!(decode(&bytes, &key()).is_some());
    }
}
