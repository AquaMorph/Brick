//! Build a move on the selected lane and revisit either end without
//! changing the interval shown in Curves.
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

    pub(super) fn record(&mut self, from: usize, end: usize, moco: &ShotMoco, axes: &[Axis]) {
        self.timeline.playing = None;
        self.retry_rig = true;
        self.preview.record(from..end.max(from + 1), moco, axes);
    }

    /// Takes the frames before `end` that are out of date again (MC19).
    pub(super) fn update_preview(&mut self, end: usize, moco: &ShotMoco, axes: &[Axis]) {
        self.timeline.playing = None;
        self.retry_rig = true;
        self.preview.update(end, moco, axes);
    }

    /// The frames previewed that play over and over, or would (MC6).
    pub(super) fn recorded(&self) -> Option<std::ops::Range<usize>> {
        self.preview.recorded(self.timeline.playhead)
    }

    /// The playback under way, when it is looping the preview.
    pub(super) fn looping(&self) -> Option<(usize, std::time::Instant)> {
        (self.timeline.playing).filter(|playing| self.preview.replay == Some(*playing))
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn movement(
        &mut self,
        ui: &mut egui::Ui,
        axis: &Axis,
        axes: &[Axis],
        moco: &ShotMoco,
        movers: Movers<'_>,
        fps: u32,
        changes: &mut Vec<Change>,
    ) {
        let taking = self.previewing();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if taking {
                ui.disable();
            }
            let mut frame = self.playhead_frame();
            if ui
                .add_sized(
                    [112.0, crate::controls::BUTTON_HEIGHT],
                    frame_field(&mut frame),
                )
                .on_hover_text(t!("moco-seek"))
                .changed()
            {
                self.seek(frame as usize - 1, moco);
            }
            ui.separator();
            let keys = moco.keys(axis.id);
            match keys {
                [] => {
                    if ui
                        .add(ToolButton::icon_text(Icon::Keyframe, t!("moco-first-key")).primary())
                        .clicked()
                    {
                        changes.push(self.new_key(axis, moco, movers));
                    }
                    ui.label(dim(t!("moco-start-guide")));
                }
                [first] => {
                    // Offer a one-second hold when still on the first key.
                    // Else respect the frame the animator chose, even before it.
                    let next = if frame != first.frame {
                        frame
                    } else {
                        (frame + fps.max(1)).min(*FRAMES.end())
                    };
                    if ui
                        .add_enabled(
                            next != first.frame,
                            ToolButton::icon_text(
                                Icon::Keyframe,
                                t!("moco-second-key", frame = next),
                            )
                            .primary(),
                        )
                        .on_hover_text(t!("moco-second-hint"))
                        .clicked()
                    {
                        self.seek(next as usize - 1, moco);
                        changes.push(self.new_key(axis, moco, movers));
                    }
                    ui.label(dim(t!("moco-end-guide")));
                }
                _ => {
                    // Off either end of the keys, the nearest move.
                    let [start, end] = self.interval(moco, axis.id).unwrap_or_else(|| {
                        if frame <= keys[0].frame {
                            [keys[0], keys[1]]
                        } else {
                            [keys[keys.len() - 2], keys[keys.len() - 1]]
                        }
                    });
                    let unit = MotorUnit::for_axis(axis, movers.rig);
                    for (key, side) in [(start, Side::Out), (end, Side::In)] {
                        if side == Side::In {
                            ui.label(dim(t!("moco-motor-lane-to")));
                        }
                        let label = t!(
                            "moco-endpoint",
                            frame = key.frame,
                            value = format_value(axis, key.value, unit.as_ref())
                        );
                        if ui
                            .add(
                                ToolButton::text(label)
                                    .framed()
                                    .toggle(self.key == Some(key.frame)),
                            )
                            .on_hover_text(t!("moco-endpoint-hint"))
                            .clicked()
                        {
                            self.select(axis.id, key.frame);
                            self.side = side;
                        }
                    }
                    let refused = record_refused(axes, moco, movers);
                    if ui
                        .add_enabled(
                            refused.is_none(),
                            ToolButton::icon_text(Icon::Film, t!("moco-record-move")).framed(),
                        )
                        .on_hover_text(t!("moco-record-hint", start = start.frame, end = end.frame))
                        .on_disabled_hover_text(refused.unwrap_or_default())
                        .clicked()
                    {
                        self.record(start.frame as usize - 1, end.frame as usize, moco, axes);
                    }
                    if start.value == end.value {
                        ui.label(dim(t!("moco-hold-guide")));
                    }
                }
            }
        });
    }
}
