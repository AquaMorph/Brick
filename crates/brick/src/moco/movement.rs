//! Build a move on the selected lane and revisit either end without
//! changing the interval shown in Curves.
use super::*;

impl MocoTab {
    /// Selects the selected axis's key the playhead has moved onto, or none
    /// between its keys. Several selected keys stay selected (MC24).
    pub(super) fn follow_frame(&mut self, moco: &ShotMoco) {
        if self.several() || self.marquee.is_some() {
            return;
        }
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

    /// The frames previewed that play over and over, or would (MC6).
    pub(super) fn recorded(&self) -> Option<std::ops::Range<usize>> {
        self.preview.recorded(self.timeline.playhead)
    }

    /// The playback under way, when it is looping the preview.
    pub(super) fn looping(&self) -> Option<(usize, std::time::Instant)> {
        (self.timeline.playing).filter(|playing| self.preview.replay == Some(*playing))
    }

    /// The current move of `axis`: the keys either side of the playhead, or
    /// off either end of the keys, the nearest two. `None` with fewer.
    pub(super) fn shown_move(&self, moco: &ShotMoco, axis: u32) -> Option<[MocoKey; 2]> {
        self.interval(moco, axis).or_else(|| match moco.keys(axis) {
            [first, second, ..] if self.playhead_frame() <= first.frame => Some([*first, *second]),
            [.., before, last] => Some([*before, *last]),
            _ => None,
        })
    }

    /// The selected axis's move, and going to a frame. Returns where it is
    /// drawn, so what is beside it knows the room left (MC23).
    pub(super) fn movement(
        &mut self,
        ui: &mut egui::Ui,
        axis: &Axis,
        moco: &ShotMoco,
        movers: Movers<'_>,
        fps: u32,
        changes: &mut Vec<Change>,
    ) -> egui::Rect {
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
                    let Some([start, end]) = self.shown_move(moco, axis.id) else {
                        return;
                    };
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
                        // As wide for any position in the lane, so nothing
                        // beside it moves as this one changes.
                        let range = axis.range();
                        let widest = [*range.start(), *range.end()].map(|value| {
                            let value = format_value(axis, value, unit.as_ref());
                            t!("moco-endpoint", frame = key.frame, value = value)
                        });
                        if ui
                            .add(
                                ToolButton::text(label)
                                    .room_for(widest)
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
                    if start.value == end.value {
                        ui.label(dim(t!("moco-hold-guide")));
                    }
                }
            }
        })
        .response
        .rect
    }
}
