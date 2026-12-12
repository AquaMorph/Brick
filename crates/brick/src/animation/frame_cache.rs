//! The active take's frames, decoded in the background for the timeline,
//! onion skinning, and playback (AT6).

use std::collections::HashSet;

use crate::frame_cache::{self, CacheKey, Priority};
use crate::project::Preview;

pub(super) use crate::frame_cache::Slot;

/// Longest side of a timeline thumbnail, in pixels. Frames decoded for
/// playback, viewing a captured frame, and onion skinning take the side
/// picked in Settings (F38).
const THUMB_SIDE: u32 = 256;

/// How soon a timeline thumbnail is decoded: after the frames the viewer
/// shows, plays, and onion skins, which are wanted more urgently.
pub(super) const THUMB_PRIORITY: Priority = 1000;

/// How large a decoded frame is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Size {
    Thumb,
    Play,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct FrameKey {
    number: u32,
    preview: Preview,
    size: Size,
}

impl FrameKey {
    pub(super) fn thumb(number: u32) -> Self {
        Self {
            number,
            preview: Preview::Low,
            size: Size::Thumb,
        }
    }

    pub(super) fn play(number: u32, preview: Preview) -> Self {
        Self {
            number,
            preview,
            size: Size::Play,
        }
    }
}

impl CacheKey for FrameKey {
    fn max_side(&self, play_side: u32) -> u32 {
        match self.size {
            Size::Thumb => THUMB_SIDE,
            Size::Play => play_side,
        }
    }
}

/// The active take's frames, decoded on a few background threads and kept as
/// textures for the timeline, onion skinning, and playback (AT6).
pub(super) type FrameCache = frame_cache::FrameCache<FrameKey>;

impl FrameCache {
    /// Only the visible strip and a few neighboring cards need thumbnails.
    pub(super) fn retain_thumbnails(&mut self, wanted: &HashSet<FrameKey>) {
        self.retain(|key| key.size != Size::Thumb || wanted.contains(key));
    }

    /// Frees playback size frames that are not in `wanted`, keeping
    /// thumbnails.
    pub(super) fn retain_playback(&mut self, wanted: &HashSet<FrameKey>) {
        self.retain(|key| key.size == Size::Thumb || wanted.contains(key));
    }
}
