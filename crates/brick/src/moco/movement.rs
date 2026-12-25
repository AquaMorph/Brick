//! Keep the selected key with the playhead as it moves.
use super::*;

impl MocoTab {
    pub(super) fn follow_frame(&mut self, moco: &ShotMoco) {
        let frame = self.playhead_frame();
        self.key = self
            .axis
            .and_then(|axis| moco.key(axis, frame))
            .map(|k| k.frame);
    }

    pub(super) fn seek(&mut self, index: usize, moco: &ShotMoco) {
        self.timeline.go_to(index);
        self.follow_frame(moco);
    }
}
