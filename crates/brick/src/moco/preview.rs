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

/// Where the keys put the rig on a frame. Axes without keys, or
/// disabled, are not in it, as they are left where they are (MC4, MC30).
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
            let Some(value) = axis.sent_to(moco, frame_of(index)) else {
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

/// A frame a draft passed over, which shows the one taken before it until
/// it is taken itself (MC29).
struct Held {
    /// The timeline position of the frame it shows.
    from: usize,
    /// Where the keys put the rig on the frame passed over.
    pose: Pose,
    /// Whether they still do.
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
    /// Whether it takes the frames from one to another, all or a draft of
    /// them, which are then what plays, rather than only those out of date.
    whole: bool,
    /// When it takes those out of date, one in how many it takes, and the
    /// end of the shot.
    hold: (usize, usize),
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
    /// Those drafts passed over, by timeline position.
    held: BTreeMap<usize, Held>,
    /// For each position of the shot, the first of those in a row around it
    /// that the keys put the rig in one place on.
    still: Vec<usize>,
    /// For each position of the shot, that of the frame kept that shows
    /// where the rig is there: its own, or another the rig stays put since.
    pictures: Vec<Option<usize>>,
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
    /// Starts taking `positions`, in order, of `moco` with `axes`. Those
    /// passed over between them are held (MC29).
    pub(super) fn record(
        &mut self,
        positions: impl IntoIterator<Item = usize>,
        moco: &ShotMoco,
        axes: &[Axis],
    ) {
        self.start(positions.into_iter().collect(), true, moco, axes);
    }

    /// The positions before `end` to take for what is out of date or was
    /// never taken (MC19): every one, or for a draft (MC29) one in `step`
    /// where there is nothing to show, or what is held is held for longer
    /// than that, and the last.
    pub(super) fn due(&self, end: usize, step: usize) -> Vec<usize> {
        let mut due = Vec::new();
        // The frame just taken, until one kept comes after it.
        let mut taken: Option<usize> = None;
        for index in 0..end {
            if self.current(index) {
                taken = None;
                continue;
            }
            // The frame just taken shows the rig here too.
            if taken.is_some_and(|taken| self.same_place(taken, index)) {
                continue;
            }
            let near = |from: Option<usize>| from.is_some_and(|from| index - from < step);
            let held = near(taken) || near(self.source(index));
            if !held || (step > 1 && index + 1 == end) {
                due.push(index);
                taken = Some(index);
            }
        }
        due
    }

    /// Whether the rig stays put from timeline position `from` to `to`.
    fn same_place(&self, from: usize, to: usize) -> bool {
        let start = |index: usize| self.still.get(index).copied().unwrap_or(index);
        start(from) == start(to)
    }

    /// Starts taking the positions before `end` that are due, each held over
    /// those passed over after it.
    pub(super) fn update(&mut self, end: usize, step: usize, moco: &ShotMoco, axes: &[Axis]) {
        self.start(self.due(end, step).into(), false, moco, axes);
        if let Some(run) = &mut self.run {
            run.hold = (step, end);
        }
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
            hold: (1, 0),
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

    /// The timeline positions still to take, in order.
    pub(super) fn left(&self) -> impl Iterator<Item = usize> {
        self.running()
            .into_iter()
            .flat_map(|run| run.queue.iter().copied())
    }

    /// Whether a frame was taken at timeline position `index`, whether or
    /// not it is out of date.
    pub(super) fn has(&self, index: usize) -> bool {
        self.kept.contains_key(&index)
    }

    /// The timeline position of a frame taken that shows where the keys put
    /// the rig at `index`: its own, or one the rig stays put between.
    fn picture(&self, index: usize) -> Option<usize> {
        match self.pictures.get(index) {
            Some(picture) => *picture,
            None => (self.kept.get(&index))
                .filter(|kept| kept.current)
                .map(|_| index),
        }
    }

    /// Whether a frame taken shows where the keys put the rig at timeline
    /// position `index`.
    pub(super) fn current(&self, index: usize) -> bool {
        self.picture(index).is_some()
    }

    /// Finds the pictures of every position again.
    fn find_pictures(&mut self) {
        let own = |index: &usize| self.kept.get(index).is_some_and(|kept| kept.current);
        let mut pictures = vec![None; self.still.len()];
        // The one before, or else the one after, while the rig stays put.
        for index in 0..pictures.len() {
            let before = index.checked_sub(1);
            let before = before.filter(|&before| self.still[before] == self.still[index]);
            pictures[index] = Some(index)
                .filter(own)
                .or_else(|| before.and_then(|before| pictures[before]));
        }
        for index in (1..pictures.len()).rev() {
            if self.still[index - 1] == self.still[index] && pictures[index - 1].is_none() {
                pictures[index - 1] = pictures[index];
            }
        }
        self.pictures = pictures;
    }

    /// The timeline position of the frame shown at `index`: its own while
    /// that is up to date, or else the one a draft holds there (MC29).
    pub(super) fn source(&self, index: usize) -> Option<usize> {
        self.picture(index).or_else(|| {
            let held = self.held.get(&index).filter(|held| held.current)?;
            self.picture(held.from)
        })
    }

    /// Whether every one of `positions` has a frame to show.
    pub(super) fn all_shown(&self, mut positions: Range<usize>) -> bool {
        positions.all(|index| self.source(index).is_some())
    }

    /// Whether a draft holds any of `positions`.
    pub(super) fn draft(&self, mut positions: Range<usize>) -> bool {
        positions.any(|index| !self.current(index) && self.source(index).is_some())
    }

    /// How many positions before `end` are up to date.
    pub(super) fn count(&self, end: usize) -> usize {
        (0..end).filter(|&index| self.current(index)).count()
    }

    /// Compares the frames kept with the keys and axes as they are now, in a
    /// shot of `end` frames. A change during a recording stops it, as it is
    /// of the keys before.
    pub(super) fn compare(&mut self, moco: &ShotMoco, axes: &[Axis], end: usize) {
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
        if self.still.len() == end && self.seen.as_ref().is_some_and(|(m, a)| same(m, a)) {
            return;
        }
        for (&index, kept) in &mut self.kept {
            kept.current = kept.pose == Pose::at(index, moco, axes);
        }
        for (&index, held) in &mut self.held {
            held.current = held.pose == Pose::at(index, moco, axes);
        }
        self.still.clear();
        let mut before = None;
        for index in 0..end {
            let pose = Some(Pose::at(index, moco, axes));
            let start = match self.still.last() {
                Some(&start) if pose == before => start,
                _ => index,
            };
            self.still.push(start);
            before = pose;
        }
        self.find_pictures();
        self.seen = Some((moco.clone(), axes.to_vec()));
    }

    /// Where the rig was, or would have been, on every frame remembered.
    fn poses_mut(&mut self) -> impl Iterator<Item = &mut Pose> {
        let kept = self.kept.values_mut().map(|kept| &mut kept.pose);
        kept.chain(self.held.values_mut().map(|held| &mut held.pose))
    }

    /// Measures where the rig was from a zero set since, `by` steps from the
    /// one before, by controller and motor, as the same key is then another
    /// place (MC15).
    pub(super) fn rezero(&mut self, by: &BTreeMap<String, BTreeMap<u8, i64>>) {
        for pose in self.poses_mut() {
            for ((controller, motor), at) in &mut pose.motors {
                if let Some(by) = by.get(controller).and_then(|motors| motors.get(motor)) {
                    *at += by;
                }
            }
        }
        self.seen = None;
    }

    /// Follows a controller to its new name (MC11).
    pub(super) fn rename(&mut self, from: &str, to: &str) {
        for pose in self.poses_mut() {
            let motors = std::mem::take(&mut pose.motors);
            pose.motors = motors
                .into_iter()
                .map(|((name, motor), at)| {
                    let name = if name == from { to.to_owned() } else { name };
                    ((name, motor), at)
                })
                .collect();
        }
        self.seen = None;
    }

    /// The frames to play: those of the last move recorded, or else those in
    /// a row with a frame to show that the playhead is on, or the nearest
    /// before it, or the first. `None` while frames are taken, or with none.
    pub(super) fn recorded(&self, playhead: usize) -> Option<Range<usize>> {
        if self.taking() {
            return None;
        }
        if let Some(range) = &self.range
            && self.all_shown(range.clone())
        {
            return Some(range.clone());
        }
        let mut found: Option<Range<usize>> = None;
        let end = [Some(self.pictures.len())]
            .into_iter()
            .chain([self.kept.last_key_value().map(|(&index, _)| index + 1)])
            .chain([self.held.last_key_value().map(|(&index, _)| index + 1)])
            .flatten()
            .max()
            .unwrap_or(0);
        for index in (0..end).filter(|&index| self.source(index).is_some()) {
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
        let Some(mut run) = self.run.take() else {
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
        self.find_pictures();
        if self.shown == Some(at) {
            self.shown = None;
        }
        if run.whole {
            let done = self.range.take().unwrap_or(at..at);
            for index in done.end..at {
                let held = Held {
                    from: done.end - 1,
                    pose: Pose::at(index, &run.moco, &run.axes),
                    current: true,
                };
                self.held.insert(index, held);
            }
            self.range = Some(done.start..at + 1);
        }
        run.taken += 1;
        run.settled_at = None;
        run.queue.pop_front();
        // It is held up to the next frame there is, or to be taken.
        let (step, end) = run.hold;
        let next = run.queue.front().copied().unwrap_or(end);
        for index in at + 1..(at + step).min(next).min(end) {
            match self.picture(index) {
                Some(picture) if picture == at => continue,
                Some(_) => break,
                None => {}
            }
            let held = Held {
                from: at,
                pose: Pose::at(index, &run.moco, &run.axes),
                current: true,
            };
            self.held.insert(index, held);
        }
        match run.queue.front() {
            Some(&next) => run.at = next,
            None => run.taking = false,
        }
        self.run = Some(run);
    }

    /// The frame shown at timeline position `index` (MC29), as a texture, if
    /// there is one up to date.
    pub(super) fn texture(
        &mut self,
        ctx: &egui::Context,
        index: usize,
    ) -> Option<&egui::TextureHandle> {
        let index = self.source(index)?;
        let kept = self.kept.get(&index)?;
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
        preview.compare(&before, &axes, 9);
        assert_eq!(stale(&preview, 9).len(), 9, "none are taken yet");
        preview.record(0..9, &before, &axes);
        take(&mut preview);
        assert_eq!(preview.count(9), 9);
        assert_eq!(preview.recorded(8), Some(0..9));

        let after = keyed(&[(1, 0.0), (5, 400.0), (9, 80.0)]);
        preview.compare(&after, &axes, 9);
        assert_eq!(stale(&preview, 9), [5, 6, 7, 8]);
        assert!(preview.has(5));
        assert_eq!(preview.recorded(8), Some(0..5));
        preview.compare(&before, &axes, 9);
        assert_eq!(preview.count(9), 9);

        preview.compare(&after, &axes, 9);
        preview.update(9, 1, &after, &axes);
        assert_eq!((preview.at(), preview.progress()), (Some(5), Some((0, 4))));
        take(&mut preview);
        assert_eq!(preview.count(9), 9);
        assert_eq!(preview.recorded(8), Some(0..9));
        // With nothing out of date, there is nothing to take.
        preview.update(9, 1, &after, &axes);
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
        preview.compare(&moco, &renamed, 9);
        assert_eq!(preview.count(9), 9);
        preview.compare(&moco, &[motor(1, 3)], 9);
        assert_eq!(preview.count(9), 0);
        let fade = Fade::Linear;
        let (frame, value) = (1, 5.0);
        moco.set_key(2, MocoKey { frame, value, fade });
        preview.compare(&moco, &axes, 9);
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
        preview.compare(&moco, &axes, 9);
        assert_eq!(preview.count(9), 0);
        preview.rezero(&by(100));
        preview.compare(&moco, &axes, 9);
        assert_eq!(preview.count(9), 9);

        let mut named = motor(1, 1);
        named.motor = Some(Motor::new("crane", 1));
        preview.rename("rig", "crane");
        preview.compare(&moco, &[named], 9);
        assert_eq!(preview.count(9), 9);
    }

    /// MC29: a draft holds each frame it takes over those it passes over,
    /// which count as out of date until they are taken too.
    #[test]
    fn a_draft_holds_its_frames_until_the_rest_are_taken() {
        let axes = [motor(1, 1)];
        let moco = keyed(&MOVE);
        let mut preview = Preview::default();
        preview.compare(&moco, &axes, 9);
        preview.record([0, 4, 8], &moco, &axes);
        take(&mut preview);
        assert_eq!(preview.count(9), 3);
        assert_eq!(preview.recorded(0), Some(0..9));
        assert!(preview.draft(0..9));
        let sources = |preview: &Preview| -> Vec<Option<usize>> {
            (0..9).map(|index| preview.source(index)).collect()
        };
        let from = [0, 0, 0, 0, 4, 4, 4, 4, 8].map(Some);
        assert_eq!(sources(&preview), from);

        // A change takes away only what is held where it moves the rig.
        preview.compare(&keyed(&[(1, 0.0), (5, 400.0), (9, 80.0)]), &axes, 9);
        assert_eq!(preview.recorded(8), Some(0..5));
        preview.compare(&moco, &axes, 9);
        assert_eq!(sources(&preview), from);

        // The rest are what is out of date, and stopping keeps the draft.
        preview.update(9, 1, &moco, &axes);
        assert_eq!((preview.at(), preview.progress()), (Some(1), Some((0, 6))));
        preview.keep(Frame {
            width: 1,
            height: 1,
            rgba: vec![0; 4],
        });
        preview.stop();
        assert_eq!(preview.source(1), Some(1));
        assert_eq!(preview.source(2), Some(0));
        assert_eq!(preview.recorded(0), Some(0..9));
        preview.update(9, 1, &moco, &axes);
        take(&mut preview);
        assert_eq!(preview.count(9), 9);
        assert!(!preview.draft(0..9));
        // A draft of frames up to date leaves those it passes over so.
        preview.record([0, 4, 8], &moco, &axes);
        take(&mut preview);
        assert_eq!(preview.count(9), 9);
        assert!(!preview.draft(0..9));
    }

    /// MC29: a draft of what is out of date takes only some of it, nothing
    /// when a draft as fine is there, and more when it is to be finer.
    #[test]
    fn what_is_out_of_date_is_drafted_too() {
        let axes = [motor(1, 1)];
        let moco = keyed(&MOVE);
        let mut preview = Preview::default();
        preview.compare(&moco, &axes, 9);
        assert_eq!(preview.due(9, 1), (0..9).collect::<Vec<_>>());
        assert_eq!(preview.due(9, 4), [0, 4, 8]);
        preview.update(9, 4, &moco, &axes);
        take(&mut preview);
        assert_eq!(preview.recorded(0), Some(0..9));
        assert_eq!(preview.count(9), 3);
        assert!(preview.due(9, 4).is_empty());
        assert_eq!(preview.due(9, 2), [2, 6]);
        assert_eq!(preview.due(9, 1), [1, 2, 3, 5, 6, 7]);

        // A change is drafted where it moves the rig.
        let after = keyed(&[(1, 0.0), (5, 400.0), (9, 80.0)]);
        preview.compare(&after, &axes, 9);
        assert_eq!(preview.due(9, 4), [5, 8]);
        preview.update(9, 4, &after, &axes);
        take(&mut preview);
        let sources: Vec<_> = (4..9).map(|index| preview.source(index)).collect();
        assert_eq!(sources, [4, 5, 5, 5, 8].map(Some));
        assert_eq!(preview.recorded(0), Some(0..9));

        // Also where it moves only frames that were passed over.
        let between = keyed(&[(1, 0.0), (3, 0.0), (5, 400.0), (9, 80.0)]);
        preview.compare(&between, &axes, 9);
        assert_eq!(preview.due(9, 4), [3], "it stays put before that");
        preview.update(9, 4, &between, &axes);
        take(&mut preview);
        assert_eq!(preview.source(2), Some(0));
        assert_eq!(preview.source(3), Some(3));
        assert_eq!(preview.source(4), Some(4));
        assert!(preview.due(9, 4).is_empty());
    }

    /// MC19: one frame taken where the rig stays put is of every frame it
    /// does on, before and after, and only one of them is taken.
    #[test]
    fn frames_the_rig_stays_put_on_share_one() {
        let axes = [motor(1, 1)];
        // At 0 on the first three frames, and at 200 from the fifth.
        let moco = keyed(&[(1, 0.0), (3, 0.0), (5, 200.0)]);
        let mut preview = Preview::default();
        preview.compare(&moco, &axes, 9);
        assert_eq!(preview.due(9, 1), [0, 3, 4]);
        preview.record([2, 6], &moco, &axes);
        take(&mut preview);
        assert_eq!(stale(&preview, 9), [3]);
        assert_eq!(preview.count(9), 8);
        assert_eq!(preview.source(0), Some(2));
        assert_eq!(preview.source(8), Some(6));
        assert_eq!(preview.source(3), Some(2), "held by the draft");
        assert!(preview.draft(0..9));
        assert!(!preview.draft(4..9));
        preview.update(9, 1, &moco, &axes);
        assert_eq!(preview.progress(), Some((0, 1)));
        take(&mut preview);
        assert_eq!(preview.count(9), 9);
        assert_eq!(preview.recorded(0), Some(0..9));

        // A longer shot stays where the last key puts it.
        preview.compare(&moco, &axes, 20);
        assert_eq!(preview.count(20), 20);
        // Moving a key the rig stayed put to parts them.
        preview.compare(&keyed(&[(1, 0.0), (3, 50.0), (5, 200.0)]), &axes, 9);
        assert_eq!(stale(&preview, 9), [0, 1, 2, 3]);

        // A draft holds the last of them until the next it takes.
        let mut preview = Preview::default();
        preview.compare(&moco, &axes, 9);
        assert_eq!(preview.due(9, 4), [0, 4]);
        preview.update(9, 4, &moco, &axes);
        take(&mut preview);
        assert_eq!(stale(&preview, 9), [3]);
        assert_eq!(preview.source(3), Some(0));
        assert!(preview.due(9, 4).is_empty());
    }

    /// MC29: a draft stopped early ends at the last frame it took.
    #[test]
    fn a_draft_stopped_early_plays_as_far_as_it_got() {
        let axes = [motor(1, 1)];
        let moco = keyed(&MOVE);
        let mut preview = Preview::default();
        preview.record([2, 6, 8], &moco, &axes);
        for _ in 0..2 {
            preview.keep(Frame {
                width: 1,
                height: 1,
                rgba: vec![0; 4],
            });
        }
        preview.stop();
        assert_eq!(preview.recorded(4), Some(2..7));
        assert_eq!(preview.source(7), None);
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
        preview.compare(&keyed(&[(1, 0.0), (5, 400.0)]), &axes, 9);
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
