//! A shot's keys on the tracks of its lights (LT6) and of its rig's axes
//! (MC4), each saved in a file of its own (P12).

use serde::{Deserialize, Serialize};

/// What a track holds from one of a shot's frames on.
pub trait Keyed: Copy {
    /// The frame, one based like the X-sheet's rows (AT23).
    fn frame(&self) -> u32;
    /// The key with what it holds within what is offered, as a file edited
    /// by hand may not keep it.
    fn clamped(self) -> Self;
}

/// The keys of one light or axis in a shot.
pub trait Track {
    type Key: Keyed;
    fn new(id: u32, keys: Vec<Self::Key>) -> Self;
    /// The id of the light or the axis.
    fn id(&self) -> u32;
    /// The keys, in frame order, one a frame at most.
    fn keys(&self) -> &Vec<Self::Key>;
    fn keys_mut(&mut self) -> &mut Vec<Self::Key>;
}

/// A shot's keys, a track for each light or axis that has any.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tracks<T> {
    /// A TOML array of tables.
    #[serde(default = "Vec::new", skip_serializing_if = "Vec::is_empty")]
    pub tracks: Vec<T>,
}

impl<T> Default for Tracks<T> {
    fn default() -> Self {
        Self { tracks: Vec::new() }
    }
}

impl<T: Track> Tracks<T> {
    /// Whether the shot has no keys, so its file is left out.
    pub fn is_empty(&self) -> bool {
        self.tracks.iter().all(|track| track.keys().is_empty())
    }

    /// The keys of a light or axis, in frame order.
    pub fn keys(&self, id: u32) -> &[T::Key] {
        self.tracks
            .iter()
            .find(|track| track.id() == id)
            .map_or(&[], |track| track.keys())
    }

    pub fn key(&self, id: u32, frame: u32) -> Option<&T::Key> {
        self.keys(id).iter().find(|key| key.frame() == frame)
    }

    /// The keys of a light or axis to change, on a new track when it has
    /// none.
    fn keys_mut(&mut self, id: u32) -> &mut Vec<T::Key> {
        let index = self
            .tracks
            .iter()
            .position(|track| track.id() == id)
            .unwrap_or_else(|| {
                self.tracks.push(T::new(id, Vec::new()));
                self.tracks.len() - 1
            });
        self.tracks[index].keys_mut()
    }

    /// Puts `key` on its track, in place of a key on that frame.
    pub fn set_key(&mut self, id: u32, key: T::Key) {
        let keys = self.keys_mut(id);
        keys.retain(|k| k.frame() != key.frame());
        let at = keys.partition_point(|k| k.frame() < key.frame());
        keys.insert(at, key);
    }

    /// Takes away the key on `frame`. Returns it, if there was one.
    pub fn remove_key(&mut self, id: u32, frame: u32) -> Option<T::Key> {
        let track = self.tracks.iter_mut().find(|t| t.id() == id)?;
        let index = track.keys().iter().position(|k| k.frame() == frame)?;
        let key = track.keys_mut().remove(index);
        self.tracks.retain(|t| !t.keys().is_empty());
        Some(key)
    }

    /// The last frame with a key on any track, or 0 without keys.
    pub fn last_frame(&self) -> u32 {
        self.tracks
            .iter()
            .filter_map(|track| track.keys().last())
            .map(Keyed::frame)
            .max()
            .unwrap_or(0)
    }

    /// Without the keys of lights or axes the project no longer has (LT2,
    /// MC2).
    pub fn retain(&mut self, kept: impl Fn(u32) -> bool) {
        self.tracks.retain(|track| kept(track.id()));
    }

    /// Keys in frame order, one a frame and a track a light or axis at most,
    /// from frame 1 on, within what is offered, as a file edited by hand may
    /// not keep them.
    pub fn tidy(&mut self) {
        let mut tidied = Self::default();
        for track in std::mem::take(&mut self.tracks) {
            let keys = tidied.keys_mut(track.id());
            for key in track.keys() {
                if key.frame() > 0 && !keys.iter().any(|k| k.frame() == key.frame()) {
                    keys.push(key.clamped());
                }
            }
            keys.sort_by_key(Keyed::frame);
        }
        tidied.tracks.retain(|track| !track.keys().is_empty());
        *self = tidied;
    }
}
