//! The rig following the shot's keys as they are changed, so live view
//! shows what a change does, while moving the playhead and playing never
//! move it (MC5, MC18).

use std::time::{Duration, Instant};

use super::*;

/// How long the keys stay as they are before a rig still on its way to
/// where they put it before is turned around. Sooner, dragging would only
/// ever start and stop the motors.
const STEADY: Duration = Duration::from_millis(150);

/// Keys changed that the rig has not been sent to yet.
#[derive(Debug, Clone, Copy)]
struct Pending {
    /// The frame the playhead was on, one based.
    frame: u32,
    since: Instant,
}

/// What the rig follows of the keys.
#[derive(Default)]
pub(super) struct Follow {
    /// Whether it follows them, as remembered.
    pub on: bool,
    /// The keys it last took notice of.
    keys: Option<ShotMoco>,
    pending: Option<Pending>,
    /// Whether the rig was last sent somewhere to follow the keys.
    led: bool,
    /// Whether the user stopped the rig, which leaves it alone until the
    /// change under way is over.
    halted: bool,
}

impl Follow {
    /// Leaves the rig where it is until the keys are changed anew.
    pub(super) fn halt(&mut self) {
        self.pending = None;
        self.halted = true;
    }

    /// Forgets a change not sent yet, as once the rig was sent somewhere
    /// else.
    pub(super) fn settle(&mut self) {
        self.pending = None;
        self.led = false;
    }
}

/// Whether carrying out `change` leaves the rig where it is: keying where an
/// axis is moves nothing, and neither does setting up the axes.
fn leaves_rig(change: &Change) -> bool {
    match change {
        Change::Put { from, .. } => from.is_none(),
        Change::Remove { .. } => false,
        Change::PutAll(_)
        | Change::AddAxis(_)
        | Change::SetAxis(_)
        | Change::RemoveAxis(_)
        | Change::MoveAxis { .. } => true,
    }
}

impl MocoTab {
    /// Whether the rig was last sent somewhere to follow the keys, so why it
    /// cannot get there shows where the tab says where it is, rather than as
    /// an error for every step of a drag.
    pub fn leads_rig(&self) -> bool {
        self.follow.led
    }

    /// Notes what `changes`, about to be carried out, mean for the rig: an
    /// axis keyed follows its keys again. Returns whether the rig stays
    /// where it is.
    pub(super) fn note_keyed(changes: &[Change], rig: &mut Rig) -> bool {
        for change in changes {
            match change {
                Change::Put { axis, .. } => rig.keyed(*axis),
                Change::PutAll(keys) => keys.iter().for_each(|(axis, _)| rig.keyed(*axis)),
                _ => {}
            }
        }
        changes.iter().any(leaves_rig)
    }

    /// Sends the rig to the playhead's frame once `moco`, the keys as shown,
    /// puts an axis elsewhere there than before, one place at a time so it
    /// keeps up with a drag. `stay` leaves it where it is.
    pub(super) fn follow_keys(
        &mut self,
        ctx: &egui::Context,
        axes: &[Axis],
        moco: ShotMoco,
        stay: bool,
        cameras: &mut Cameras,
        rig: &mut Rig,
    ) {
        let changing = self.held.is_some() || self.drag.is_some();
        let idle = !self.follow.on
            || self.follow.halted
            || self.timeline.playing.is_some()
            || self.previewing()
            || rig.emergency();
        self.follow.halted &= changing;
        if idle {
            self.follow.keys = Some(moco);
            self.follow.pending = None;
            return;
        }
        // A key dragged to other frames takes the playhead with it, and a
        // number is typed a digit at a time. The rig waits for the end of
        // both rather than go everywhere between.
        let moved_on = self.held.is_some_and(|h| h.key.frame != h.from)
            || self.drag.is_some_and(|d| d.moved.frame != d.key.frame);
        if moved_on || ctx.text_edit_focused() {
            return;
        }
        let frame = self.playhead_frame();
        if self.follow.keys.as_ref() != Some(&moco) {
            let before = self.follow.keys.replace(moco.clone());
            let elsewhere = |axis: &&Axis| {
                let value = moco.value(axis.id, frame);
                value.is_some() && before.as_ref().map(|b| b.value(axis.id, frame)) != Some(value)
            };
            let elsewhere: Vec<u32> = axes.iter().filter(elsewhere).map(|a| a.id).collect();
            if !stay && before.is_some() && !elsewhere.is_empty() {
                for axis in elsewhere {
                    rig.keyed(axis);
                }
                self.follow.pending = Some(Pending {
                    frame,
                    since: Instant::now(),
                });
            }
        }
        let Some(pending) = self.follow.pending else {
            return;
        };
        // A picture being taken keeps the rig (MC8), and so does moving it
        // by hand. On its way to where the keys were, it gets there first,
        // unless they have been left alone for a moment.
        let left = STEADY.saturating_sub(pending.since.elapsed());
        let busy = rig.under_way() && (rig.frame().is_none() || !left.is_zero());
        if busy || self.capturing || cameras.is_capturing() {
            ctx.request_repaint_after(Duration::from_millis(16));
            return;
        }
        self.follow.pending = None;
        self.follow.led = true;
        rig.retry();
        rig.follow_keys(cameras, axes, &moco, pending.frame);
        ctx.request_repaint();
    }
}
