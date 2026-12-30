//! Previewing a move (MC6). The rig takes time to get into position, so a
//! move cannot be watched live at the frame rate: instead the rig is sent
//! to each frame in turn, and once it is in position a frame of live view
//! is kept there; the frames kept then play at the project frame rate, as
//! the move will look once animated.

use std::sync::Arc;

use eframe::egui;

use crate::camera::{Cameras, Frame};
use brick_moco::Rig;
use brick_project::{Axis, ShotMoco};

/// The widest a frame is kept, in pixels, so a long move fits in memory.
const KEPT_WIDTH: u32 = 640;

/// A move being previewed, or previewed.
pub(super) struct Preview {
    /// The keys and axes it was taken of, so it goes once they change.
    moco: ShotMoco,
    axes: Vec<Axis>,
    /// The timeline positions it covers, from `from` to before `end`.
    pub(super) from: usize,
    pub(super) end: usize,
    /// A frame of live view for each position taken so far, in order.
    frames: Vec<Arc<Frame>>,
    /// Whether frames are still being taken.
    taking: bool,
    /// Identifies this replay so ordinary transport playback stays one-shot.
    pub(super) replay: Option<(usize, std::time::Instant)>,
    /// The live view frame count once the rig was in position for the next
    /// frame, so the frame kept is one shown after it got there.
    settled_at: Option<u64>,
    /// The frame shown, by position, as a texture.
    texture: Option<(usize, egui::TextureHandle)>,
}

impl Preview {
    /// Starts taking the positions from `from` to before `end` of `moco`
    /// with `axes`.
    pub(super) fn start(from: usize, end: usize, moco: &ShotMoco, axes: &[Axis]) -> Self {
        Self {
            moco: moco.clone(),
            axes: axes.to_vec(),
            from,
            end: end.max(from + 1),
            frames: Vec::new(),
            taking: true,
            replay: None,
            settled_at: None,
            texture: None,
        }
    }

    /// Whether frames are still being taken.
    pub(super) fn taking(&self) -> bool {
        self.taking
    }

    /// Stops taking frames, keeping those taken.
    pub(super) fn stop(&mut self) {
        self.taking = false;
    }

    /// The timeline position being taken.
    pub(super) fn at(&self) -> usize {
        self.from + self.frames.len()
    }

    /// How many frames are taken, of how many.
    pub(super) fn progress(&self) -> (usize, usize) {
        (self.frames.len(), self.end - self.from)
    }

    /// Whether it was taken of these keys and axes, in any order.
    pub(super) fn is_of(&self, moco: &ShotMoco, axes: &[Axis]) -> bool {
        self.moco == *moco
            && self.axes.len() == axes.len()
            && axes.iter().all(|axis| self.axes.contains(axis))
    }

    /// Takes the next frame once the rig is in position for it: sends the
    /// rig there, waits for it to settle and for live view to show a frame
    /// after that, and keeps that frame. Returns whether it is still
    /// taking.
    pub(super) fn step(&mut self, rig: &mut Rig, cameras: &mut Cameras) -> bool {
        if !self.taking {
            return false;
        }
        let at = self.at();
        if at >= self.end || !cameras.is_connected() {
            self.taking = false;
            return false;
        }
        let frame = u32::try_from(at + 1).unwrap_or(u32::MAX);
        rig.move_to(cameras, &self.axes, &self.moco, frame);
        if !rig.settled() {
            self.settled_at = None;
            return true;
        }
        match self.settled_at {
            None => self.settled_at = Some(cameras.live_sequence()),
            Some(sequence) if cameras.live_sequence() > sequence => {
                if let Some(live) = cameras.live_frame() {
                    self.frames.push(Arc::new(shrink(live, KEPT_WIDTH)));
                    self.settled_at = None;
                }
            }
            Some(_) => {}
        }
        if self.at() >= self.end {
            self.taking = false;
        }
        self.taking
    }

    /// The frame kept at timeline position `index`, as a texture, if one
    /// was taken there.
    pub(super) fn texture(
        &mut self,
        ctx: &egui::Context,
        index: usize,
    ) -> Option<&egui::TextureHandle> {
        let frame = self.frames.get(index.checked_sub(self.from)?)?;
        if self
            .texture
            .as_ref()
            .is_none_or(|(shown, _)| *shown != index)
        {
            let size = [frame.width as usize, frame.height as usize];
            let image = egui::ColorImage::from_rgba_unmultiplied(size, &frame.rgba);
            match &mut self.texture {
                Some((shown, texture)) => {
                    texture.set(image, egui::TextureOptions::LINEAR);
                    *shown = index;
                }
                None => {
                    let texture =
                        ctx.load_texture("moco_preview", image, egui::TextureOptions::LINEAR);
                    self.texture = Some((index, texture));
                }
            }
        }
        self.texture.as_ref().map(|(_, texture)| texture)
    }
}

/// `frame` no wider than `width`, every pixel kept taken from the one
/// nearest it.
fn shrink(frame: &Frame, width: u32) -> Frame {
    if frame.width <= width || frame.width == 0 {
        return Frame {
            width: frame.width,
            height: frame.height,
            rgba: frame.rgba.clone(),
        };
    }
    let height = (u64::from(frame.height) * u64::from(width) / u64::from(frame.width)).max(1);
    let height = u32::try_from(height).unwrap_or(1);
    let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
    for y in 0..height {
        let from_y = u64::from(y) * u64::from(frame.height) / u64::from(height);
        for x in 0..width {
            let from_x = u64::from(x) * u64::from(frame.width) / u64::from(width);
            let at = ((from_y * u64::from(frame.width) + from_x) * 4) as usize;
            rgba.extend_from_slice(frame.rgba.get(at..at + 4).unwrap_or(&[0, 0, 0, 255]));
        }
    }
    Frame {
        width,
        height,
        rgba,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kept_frames_are_shrunk_to_their_shape() {
        let frame = Frame {
            width: 1280,
            height: 720,
            rgba: vec![7; 1280 * 720 * 4],
        };
        let kept = shrink(&frame, 640);
        assert_eq!((kept.width, kept.height), (640, 360));
        assert_eq!(kept.rgba.len(), 640 * 360 * 4);
        assert!(kept.rgba.iter().all(|&c| c == 7));
        let small = shrink(&kept, 640);
        assert_eq!((small.width, small.height), (640, 360));
    }
}
