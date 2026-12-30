//! Previewing a move (MC6). The rig takes time to get into position, so a
//! move cannot be watched live at the frame rate: instead the rig is sent
//! to each frame in turn, and once it is in position a frame of live view
//! is kept there; the frames kept then play at the project frame rate, as
//! the move will look once animated. Each frame kept remembers where the
//! rig was, so changing the keys only puts out of date those the rig is
//! elsewhere on, and they can be taken again without the rest (MC19).

use std::collections::{BTreeMap, VecDeque};
use std::ops::Range;

use eframe::egui;

use crate::camera::{Cameras, Frame};
use brick_moco::Rig;
use brick_project::{Axis, AxisKind, ShotMoco};

/// The widest a frame is kept, in pixels, so a long move fits in memory.
const KEPT_WIDTH: u32 = 640;

/// Where the keys put the rig on a frame. Axes without keys are not in it,
/// as they are left where they are (MC4).
#[derive(Debug, Clone, Default, PartialEq)]
struct Pose {
    focus: Option<f32>,
    /// The steps each motor is sent to, by its controller's name and number.
    motors: BTreeMap<(String, u8), i64>,
}

impl Pose {
    /// Where `moco` puts `axes` at timeline position `index`.
    fn at(index: usize, moco: &ShotMoco, axes: &[Axis]) -> Self {
        let mut pose = Self::default();
        for axis in axes {
            let Some(value) = moco.value(axis.id, frame_of(index)) else {
                continue;
            };
            match (axis.kind, &axis.motor) {
                (AxisKind::Focus, _) => pose.focus = Some(value),
                (AxisKind::Motor, Some(motor)) => {
                    let key = (motor.controller.clone(), motor.axis);
                    pose.motors.insert(key, axis.clamp(value) as i64);
                }
                (AxisKind::Motor, None) => {}
            }
        }
        pose
    }
}

/// A frame of live view kept, and where the rig was for it.
struct Kept {
    picture: Frame,
    pose: Pose,
    /// Whether the keys still put the rig there.
    current: bool,
}

/// Frames being taken, or last taken.
struct Run {
    /// The keys and axes they are taken of.
    moco: ShotMoco,
    axes: Vec<Axis>,
    /// The timeline positions still to take, in order.
    queue: VecDeque<usize>,
    /// The position being taken, or the last once done.
    at: usize,
    taken: usize,
    of: usize,
    /// Whether it takes every frame from one to another, which are then
    /// what plays, rather than only those out of date.
    whole: bool,
    taking: bool,
    /// The live view frame count once the rig was in position for the next
    /// frame, so the frame kept is one shown after it got there.
    settled_at: Option<u64>,
}

/// The frames of live view kept of the shot's move, and taking them.
#[derive(Default)]
pub(super) struct Preview {
    /// By timeline position.
    kept: BTreeMap<usize, Kept>,
    run: Option<Run>,
    /// The positions the last recording of a whole move covers so far.
    range: Option<Range<usize>>,
    /// The keys and axes the frames kept were last compared with.
    seen: Option<(ShotMoco, Vec<Axis>)>,
    /// Identifies this replay so ordinary transport playback stays one-shot.
    pub(super) replay: Option<(usize, std::time::Instant)>,
    /// The frame shown, by position, if `texture` still holds it.
    shown: Option<usize>,
    texture: Option<egui::TextureHandle>,
}

impl Preview {
    /// Starts taking every position in `range` of `moco` with `axes`.
    pub(super) fn record(&mut self, range: Range<usize>, moco: &ShotMoco, axes: &[Axis]) {
        self.start(range.collect(), true, moco, axes);
    }

    /// Starts taking the positions before `end` that are out of date or were
    /// never taken (MC19).
    pub(super) fn update(&mut self, end: usize, moco: &ShotMoco, axes: &[Axis]) {
        let queue = (0..end).filter(|&index| !self.current(index)).collect();
        self.start(queue, false, moco, axes);
    }

    fn start(&mut self, queue: VecDeque<usize>, whole: bool, moco: &ShotMoco, axes: &[Axis]) {
        let Some(&at) = queue.front() else {
            return;
        };
        self.replay = None;
        self.range = None;
        self.run = Some(Run {
            moco: moco.clone(),
            axes: axes.to_vec(),
            at,
            taken: 0,
            of: queue.len(),
            queue,
            whole,
            taking: true,
            settled_at: None,
        });
    }

    fn running(&self) -> Option<&Run> {
        self.run.as_ref().filter(|run| run.taking)
    }

    /// Whether frames are being taken.
    pub(super) fn taking(&self) -> bool {
        self.running().is_some()
    }

    /// Stops taking frames, keeping those taken.
    pub(super) fn stop(&mut self) {
        if let Some(run) = &mut self.run {
            run.taking = false;
        }
    }

    /// The timeline position being taken, while there is one.
    pub(super) fn at(&self) -> Option<usize> {
        self.running().map(|run| run.at)
    }

    /// How many frames are taken, of how many, now or the last time.
    pub(super) fn progress(&self) -> Option<(usize, usize)> {
        self.run.as_ref().map(|run| (run.taken, run.of))
    }

    /// Whether a frame was taken at timeline position `index`, whether or
    /// not it is out of date.
    pub(super) fn has(&self, index: usize) -> bool {
        self.kept.contains_key(&index)
    }

    /// Whether the frame taken at timeline position `index` shows where the
    /// keys put the rig there.
    pub(super) fn current(&self, index: usize) -> bool {
        self.kept.get(&index).is_some_and(|kept| kept.current)
    }

    /// Whether every one of `positions` is up to date.
    pub(super) fn all_current(&self, mut positions: Range<usize>) -> bool {
        positions.all(|index| self.current(index))
    }

    /// How many positions before `end` are up to date.
    pub(super) fn count(&self, end: usize) -> usize {
        self.kept.range(..end).filter(|(_, k)| k.current).count()
    }

    /// Compares the frames kept with the keys and axes as they are now. A
    /// change during a recording stops it, as it is of the keys before.
    pub(super) fn compare(&mut self, moco: &ShotMoco, axes: &[Axis]) {
        // In any order, as moving a lane moves nothing else.
        let same = |of: &ShotMoco, with: &[Axis]| {
            of == moco && with.len() == axes.len() && axes.iter().all(|axis| with.contains(axis))
        };
        if self
            .running()
            .is_some_and(|run| !same(&run.moco, &run.axes))
        {
            self.stop();
        }
        if self.seen.as_ref().is_some_and(|(m, a)| same(m, a)) {
            return;
        }
        for (&index, kept) in &mut self.kept {
            kept.current = kept.pose == Pose::at(index, moco, axes);
        }
        self.seen = Some((moco.clone(), axes.to_vec()));
    }

    /// Measures where the rig was from a zero set since, `by` steps from the
    /// one before, by controller and motor, as the same key is then another
    /// place (MC15).
    pub(super) fn rezero(&mut self, by: &BTreeMap<String, BTreeMap<u8, i64>>) {
        for kept in self.kept.values_mut() {
            for ((controller, motor), at) in &mut kept.pose.motors {
                if let Some(by) = by.get(controller).and_then(|motors| motors.get(motor)) {
                    *at += by;
                }
            }
        }
        self.seen = None;
    }

    /// Follows a controller to its new name (MC11).
    pub(super) fn rename(&mut self, from: &str, to: &str) {
        for kept in self.kept.values_mut() {
            let motors = std::mem::take(&mut kept.pose.motors);
            kept.pose.motors = motors
                .into_iter()
                .map(|((name, motor), at)| {
                    let name = if name == from { to.to_owned() } else { name };
                    ((name, motor), at)
                })
                .collect();
        }
        self.seen = None;
    }

    /// The frames to play: those of the last move recorded, or else the up
    /// to date ones in a row that the playhead is on, or the nearest before
    /// it, or the first. `None` while frames are taken, or with none.
    pub(super) fn recorded(&self, playhead: usize) -> Option<Range<usize>> {
        if self.taking() {
            return None;
        }
        if let Some(range) = &self.range
            && self.all_current(range.clone())
        {
            return Some(range.clone());
        }
        let mut found: Option<Range<usize>> = None;
        for (&index, _) in self.kept.iter().filter(|(_, kept)| kept.current) {
            match &mut found {
                Some(range) if range.end == index => range.end += 1,
                Some(_) if index > playhead => break,
                _ => found = Some(index..index + 1),
            }
        }
        found
    }

    /// Takes the next frame once the rig is in position for it: sends the
    /// rig there, waits for it to settle and for live view to show a frame
    /// after that, and keeps that frame. Returns whether it is still
    /// taking.
    pub(super) fn step(&mut self, rig: &mut Rig, cameras: &mut Cameras) -> bool {
        let Some(run) = self.run.as_mut().filter(|run| run.taking) else {
            return false;
        };
        if !cameras.is_connected() {
            run.taking = false;
            return false;
        }
        rig.move_to(cameras, &run.axes, &run.moco, frame_of(run.at));
        if !rig.settled() {
            run.settled_at = None;
            return true;
        }
        match run.settled_at {
            None => run.settled_at = Some(cameras.live_sequence()),
            Some(sequence) if cameras.live_sequence() > sequence => {
                if let Some(live) = cameras.live_frame() {
                    self.keep(shrink(live, KEPT_WIDTH));
                }
            }
            Some(_) => {}
        }
        self.taking()
    }

    /// Keeps `picture` for the position being taken, and goes on to the
    /// next.
    fn keep(&mut self, picture: Frame) {
        let Some(run) = &mut self.run else {
            return;
        };
        let at = run.at;
        let pose = Pose::at(at, &run.moco, &run.axes);
        self.kept.insert(
            at,
            Kept {
                picture,
                pose,
                current: true,
            },
        );
        if self.shown == Some(at) {
            self.shown = None;
        }
        if run.whole {
            let from = self.range.as_ref().map_or(at, |range| range.start);
            self.range = Some(from..at + 1);
        }
        run.taken += 1;
        run.settled_at = None;
        run.queue.pop_front();
        match run.queue.front() {
            Some(&next) => run.at = next,
            None => run.taking = false,
        }
    }

    /// The frame kept at timeline position `index`, as a texture, if one
    /// was taken there and is up to date.
    pub(super) fn texture(
        &mut self,
        ctx: &egui::Context,
        index: usize,
    ) -> Option<&egui::TextureHandle> {
        let kept = self.kept.get(&index).filter(|kept| kept.current)?;
        if self.shown != Some(index) {
            let size = [kept.picture.width as usize, kept.picture.height as usize];
            let image = egui::ColorImage::from_rgba_unmultiplied(size, &kept.picture.rgba);
            match &mut self.texture {
                Some(texture) => texture.set(image, egui::TextureOptions::LINEAR),
                None => {
                    let options = egui::TextureOptions::LINEAR;
                    self.texture = Some(ctx.load_texture("moco_preview", image, options));
                }
            }
            self.shown = Some(index);
        }
        self.texture.as_ref()
    }
}

/// The frame, one based, at timeline position `index`.
fn frame_of(index: usize) -> u32 {
    u32::try_from(index + 1).unwrap_or(u32::MAX)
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
    use brick_project::{Fade, MocoKey, Motor};

    fn motor(id: u32, number: u8) -> Axis {
        Axis {
            id,
            motor: Some(Motor::new("rig", number)),
            ..Axis::new(AxisKind::Motor, "Pan".into())
        }
    }

    /// A move of axis 1 along `keys`, by frame and steps.
    fn keyed(keys: &[(u32, f32)]) -> ShotMoco {
        let mut moco = ShotMoco::default();
        for &(frame, value) in keys {
            let fade = Fade::Linear;
            moco.set_key(1, MocoKey { frame, value, fade });
        }
        moco
    }

    /// Takes every frame waiting.
    fn take(preview: &mut Preview) {
        while preview.taking() {
            preview.keep(Frame {
                width: 1,
                height: 1,
                rgba: vec![0; 4],
            });
        }
    }

    fn stale(preview: &Preview, end: usize) -> Vec<usize> {
        (0..end).filter(|&index| !preview.current(index)).collect()
    }

    const MOVE: [(u32, f32); 3] = [(1, 0.0), (5, 400.0), (9, 0.0)];

    /// MC19: only the frames a change puts the rig elsewhere on are out of
    /// date, putting the key back makes them up to date again, and only they
    /// are taken again.
    #[test]
    fn a_change_puts_only_the_frames_it_moves_out_of_date() {
        let axes = [motor(1, 1)];
        let before = keyed(&MOVE);
        let mut preview = Preview::default();
        preview.compare(&before, &axes);
        assert_eq!(stale(&preview, 9).len(), 9, "none are taken yet");
        preview.record(0..9, &before, &axes);
        take(&mut preview);
        assert_eq!(preview.count(9), 9);
        assert_eq!(preview.recorded(8), Some(0..9));

        let after = keyed(&[(1, 0.0), (5, 400.0), (9, 80.0)]);
        preview.compare(&after, &axes);
        assert_eq!(stale(&preview, 9), [5, 6, 7, 8]);
        assert!(preview.has(5));
        assert_eq!(preview.recorded(8), Some(0..5));
        preview.compare(&before, &axes);
        assert_eq!(preview.count(9), 9);

        preview.compare(&after, &axes);
        preview.update(9, &after, &axes);
        assert_eq!((preview.at(), preview.progress()), (Some(5), Some((0, 4))));
        take(&mut preview);
        assert_eq!(preview.count(9), 9);
        assert_eq!(preview.recorded(8), Some(0..9));
        // With nothing out of date, there is nothing to take.
        preview.update(9, &after, &axes);
        assert!(!preview.taking());
    }

    /// MC19: the axes' order, names, and times to settle move nothing, but
    /// another axis keyed, or the axis made another motor, does.
    #[test]
    fn only_what_moves_the_rig_puts_frames_out_of_date() {
        let axes = [motor(1, 1), motor(2, 2)];
        let mut moco = keyed(&MOVE);
        let mut preview = Preview::default();
        preview.record(0..9, &moco, &axes);
        take(&mut preview);
        let mut renamed = [motor(2, 2), motor(1, 1)];
        renamed[1].name = "Slide".into();
        renamed[1].settle = 3.0;
        preview.compare(&moco, &renamed);
        assert_eq!(preview.count(9), 9);
        preview.compare(&moco, &[motor(1, 3)]);
        assert_eq!(preview.count(9), 0);
        let fade = Fade::Linear;
        let (frame, value) = (1, 5.0);
        moco.set_key(2, MocoKey { frame, value, fade });
        preview.compare(&moco, &axes);
        assert_eq!(preview.count(9), 0);
    }

    /// MC19: the frames are of places, so a new zero puts them out of date
    /// and undoing it does not, and a controller's name is only a name.
    #[test]
    fn frames_follow_the_rig_to_another_zero_and_name() {
        let axes = [motor(1, 1)];
        let moco = keyed(&MOVE);
        let mut preview = Preview::default();
        preview.record(0..9, &moco, &axes);
        take(&mut preview);
        let by = |steps| BTreeMap::from([("rig".to_owned(), BTreeMap::from([(1, steps)]))]);
        preview.rezero(&by(-100));
        preview.compare(&moco, &axes);
        assert_eq!(preview.count(9), 0);
        preview.rezero(&by(100));
        preview.compare(&moco, &axes);
        assert_eq!(preview.count(9), 9);

        let mut named = motor(1, 1);
        named.motor = Some(Motor::new("crane", 1));
        preview.rename("rig", "crane");
        preview.compare(&moco, &[named]);
        assert_eq!(preview.count(9), 9);
    }

    /// MC6: a recording stopped early plays only what it took.
    #[test]
    fn a_recording_stopped_early_keeps_its_frames() {
        let axes = [motor(1, 1)];
        let moco = keyed(&MOVE);
        let mut preview = Preview::default();
        preview.record(2..6, &moco, &axes);
        let picture = || Frame {
            width: 1,
            height: 1,
            rgba: vec![0; 4],
        };
        preview.keep(picture());
        preview.keep(picture());
        assert_eq!(preview.recorded(4), None, "still taking");
        // Keys changed elsewhere end it.
        preview.compare(&keyed(&[(1, 0.0), (5, 400.0)]), &axes);
        assert!(!preview.taking());
        assert_eq!(preview.recorded(4), Some(2..4));
    }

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
