//! The MOCO tab's details at the right: a small monitor of live view, or of
//! the preview at the playhead, where the rig is, and under them the
//! selected axis and its key, or where it is at the playhead (MC2-MC6).

use eframe::egui::{self, Align, Align2, Color32, FontId, Layout, Pos2, Rect, Sense, Stroke};

use super::rig::Status;
use super::*;
use crate::audio_tab::preview_size;
use crate::camera::Connection;
use crate::cinematography::fit;
use crate::controls::rail_slider;
use crate::direct::section_title;
use crate::lighting::{VALUE_HEIGHT, VALUE_WIDTH, fade_buttons, field_line};
use crate::project::SETTLE_TIMES;

/// The most of the details' height the monitor takes, so the timeline and
/// the keys stay the tab's focus (MC3).
const MONITOR_SHARE: f32 = 0.36;

impl MocoTab {
    /// The monitor and where the rig is, above the selected axis and its
    /// key, or where it is at the playhead (MC3-MC5).
    pub(super) fn details(
        &mut self,
        ui: &mut egui::Ui,
        axes: &[Axis],
        moco: &ShotMoco,
        cameras: &mut Cameras,
        rig: &Rig,
        changes: &mut Vec<Change>,
    ) {
        self.monitor(ui, cameras);
        ui.add_space(6.0);
        self.rig_status(ui, cameras, rig);
        ui.add_space(8.0);
        ui.separator();
        ui.add_space(6.0);
        let Some(axis) = self
            .axis
            .and_then(|id| axes.iter().find(|a| a.id == id))
            .cloned()
        else {
            ui.add(
                egui::Label::new(dim(if axes.is_empty() {
                    t!("moco-add-axis-first")
                } else {
                    t!("moco-select-axis")
                }))
                .wrap(),
            );
            return;
        };
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                self.axis_details(ui, &axis, cameras, changes);
                ui.add_space(16.0);
                let selected = self.key.and_then(|frame| moco.key(axis.id, frame)).copied();
                match selected {
                    Some(key) => self.key_details(ui, &axis, moco, key, changes),
                    None => self.playhead_details(ui, &axis, moco, cameras),
                }
            });
    }

    /// Live view, framed in brick red (U6), or the frame the preview took
    /// at the playhead, small at the top of the details (MC3, MC6).
    fn monitor(&mut self, ui: &mut egui::Ui, cameras: &mut Cameras) {
        let ctx = ui.ctx().clone();
        let live = cameras.live_texture(&ctx).cloned();
        let playhead = self.timeline.playhead;
        let taking = self
            .preview
            .as_ref()
            .is_some_and(super::preview::Preview::taking);
        let previewed = if taking {
            None
        } else {
            self.preview
                .as_mut()
                .and_then(|preview| preview.texture(&ctx, playhead))
                .cloned()
        };
        ui.horizontal(|ui| {
            ui.label(section_title(&if previewed.is_some() {
                t!("moco-monitor-preview", frame = playhead + 1)
            } else {
                t!("moco-monitor-live")
            }));
        });
        ui.add_space(4.0);
        let shown = previewed.as_ref().or(live.as_ref());
        let aspect = shown.map_or(3.0 / 2.0, eframe::egui::TextureHandle::aspect_ratio);
        let size = preview_size(
            ui.available_width(),
            aspect,
            ui.available_height() * MONITOR_SHARE,
        );
        let (area, _) = ui.allocate_exact_size(size, Sense::hover());
        let painter = ui.painter_at(area);
        painter.rect_filled(area, 0.0, theme::surface());
        let whole = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        if let Some(texture) = &previewed {
            let frame = fit(area, texture.aspect_ratio());
            painter.image(texture.id(), frame, whole, Color32::WHITE);
            painter.rect_stroke(
                frame,
                0.0,
                Stroke::new(1.0, theme::border()),
                egui::StrokeKind::Inside,
            );
            return;
        }
        match &live {
            Some(texture) => {
                let frame = fit(area, texture.aspect_ratio());
                painter.image(texture.id(), frame, whole, Color32::WHITE);
                theme::live_border(&painter, frame);
            }
            None => {
                let text = match cameras.connection() {
                    Connection::None => t!("lighting-no-camera"),
                    Connection::Lost(info, _) => t!("cine-live-lost", name = info.name.as_str()),
                    Connection::Connecting(_) | Connection::Connected(_) => {
                        t!("lighting-camera-starting")
                    }
                };
                painter.text(
                    area.center(),
                    Align2::CENTER_CENTER,
                    text,
                    FontId::proportional(13.0),
                    theme::text_dim(),
                );
            }
        }
    }

    /// Where the rig is, or how far a preview has got (MC5, MC6).
    fn rig_status(&self, ui: &mut egui::Ui, cameras: &Cameras, rig: &Rig) {
        let text = match &self.preview {
            Some(preview) if preview.taking() => {
                let (taken, of) = preview.progress();
                let waiting = match rig.status(cameras) {
                    Status::Moving { left, .. } => {
                        t!(
                            "moco-preview-moving",
                            seconds = format!("{:.1}", left.as_secs_f32())
                        )
                    }
                    _ => t!("moco-preview-taking"),
                };
                t!(
                    "moco-preview-progress",
                    frame = preview.at() + 1,
                    taken = taken,
                    of = of,
                    waiting = waiting
                )
            }
            _ => match (rig.status(cameras), rig.frame()) {
                (Status::Moving { left, .. }, Some(frame)) => t!(
                    "moco-rig-moving",
                    frame = frame,
                    seconds = format!("{:.1}", left.as_secs_f32())
                ),
                (Status::InPosition, Some(frame)) => t!("moco-rig-in-position", frame = frame),
                _ => t!("moco-rig-idle"),
            },
        };
        ui.add(egui::Label::new(dim(text).size(12.0)).wrap());
    }

    /// The selected axis: its name, whether the rig can move it now, how
    /// long it takes to settle, and an action to remove it (MC2, MC5).
    fn axis_details(
        &mut self,
        ui: &mut egui::Ui,
        axis: &Axis,
        cameras: &Cameras,
        changes: &mut Vec<Change>,
    ) {
        ui.horizontal(|ui| {
            ui.label(section_title(&t!("moco-axis-section")));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let remove = t!("moco-remove-axis");
                if ui
                    .add(ToolButton::icon(Icon::Trash, remove.clone()))
                    .on_hover_text(format!("{remove}\n{}", t!("moco-remove-axis-hint")))
                    .clicked()
                {
                    self.removing = Some(axis.id);
                }
            });
        });
        ui.add_space(6.0);
        // The name is saved once typing ends.
        let mut name = match &self.naming {
            Some((id, name)) if *id == axis.id => name.clone(),
            _ => axis.name.clone(),
        };
        let mut done = false;
        field_line(ui, &t!("moco-axis-name"), |ui| {
            let response = ui.add_sized(
                [2.0 * VALUE_WIDTH, VALUE_HEIGHT],
                egui::TextEdit::singleline(&mut name),
            );
            done = response.lost_focus();
        });
        if done {
            self.naming = None;
            if name.trim() != axis.name {
                changes.push(Change::SetAxis(Axis {
                    name: name.trim().to_owned(),
                    ..axis.clone()
                }));
            }
        } else if name != axis.name {
            self.naming = Some((axis.id, name));
        }
        let mut settle = axis.settle;
        field_line(ui, &t!("moco-axis-settle"), |ui| {
            ui.add_sized(
                [VALUE_WIDTH, VALUE_HEIGHT],
                egui::DragValue::new(&mut settle)
                    .range(SETTLE_TIMES)
                    .speed(0.05)
                    .max_decimals(1)
                    .suffix(" s"),
            )
            .on_hover_text(t!("moco-axis-settle-hint"));
        });
        if settle != axis.settle {
            changes.push(Change::SetAxis(Axis {
                settle,
                ..axis.clone()
            }));
        }
        ui.add_space(4.0);
        let reach = match axis.kind {
            AxisKind::Focus => {
                if rig::reachable(axis.kind, cameras) {
                    t!("moco-focus-digital")
                } else if !cameras.is_connected() {
                    t!("moco-no-camera")
                } else if cameras.drives_focus() {
                    t!("moco-focus-relative")
                } else {
                    t!("moco-focus-unsupported")
                }
            }
        };
        ui.add(egui::Label::new(dim(reach).size(12.0)).wrap());
    }

    /// The selected key: its frame, its position, its fade to the next key,
    /// and an action to remove it (MC4).
    fn key_details(
        &mut self,
        ui: &mut egui::Ui,
        axis: &Axis,
        moco: &ShotMoco,
        key: MocoKey,
        changes: &mut Vec<Change>,
    ) {
        let mut edited = key;
        ui.horizontal(|ui| {
            ui.label(section_title(&t!("moco-key-section")));
            ui.add_space(4.0);
            ui.add_sized(
                [VALUE_WIDTH + 20.0, VALUE_HEIGHT],
                frame_field(&mut edited.frame),
            )
            .on_hover_text(t!("lighting-frame-hint"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let hint = keymap::hint(ui.ctx(), Command::MocoRemove, t!("moco-remove-key-hint"));
                let remove = t!("moco-remove-key");
                if ui
                    .add(ToolButton::icon(Icon::Trash, remove.clone()))
                    .on_hover_text(format!("{remove}\n{hint}"))
                    .clicked()
                {
                    changes.push(Change::Remove {
                        axis: axis.id,
                        frame: key.frame,
                    });
                }
            });
        });
        ui.add_space(8.0);
        value_field(ui, axis.kind, &mut edited.value);
        ui.add_space(14.0);
        ui.label(section_title(&t!("lighting-fade")));
        ui.add_space(6.0);
        if moco.keys(axis.id).iter().any(|k| k.frame > key.frame) {
            fade_buttons(ui, &mut edited.fade);
        } else {
            ui.add(egui::Label::new(dim(t!("moco-fade-last")).size(12.0)).wrap());
        }
        if edited != key {
            self.hold(moco, axis.id, key.frame, edited);
        }
    }

    /// Where the axis is at the playhead with no key selected, with the
    /// same slider as a key's, so changing it keys the axis on the
    /// playhead's frame and selects that key (MC4).
    fn playhead_details(
        &mut self,
        ui: &mut egui::Ui,
        axis: &Axis,
        moco: &ShotMoco,
        cameras: &Cameras,
    ) {
        let frame = self.playhead_frame();
        ui.label(section_title(&t!("moco-playhead-section", frame = frame)));
        ui.add_space(8.0);
        let keyed = moco.key(axis.id, frame).copied();
        let value = axis.kind.clamp(
            moco.value(axis.id, frame)
                .or_else(|| rig::current(axis.kind, cameras))
                .unwrap_or_else(|| axis.kind.middle()),
        );
        let mut edited = value;
        value_field(ui, axis.kind, &mut edited);
        ui.add_space(8.0);
        ui.add(egui::Label::new(dim(t!("moco-playhead-hint"))).wrap());
        if edited != value {
            let key = MocoKey {
                frame,
                value: edited,
                fade: keyed.map_or(Fade::default(), |key| key.fade),
            };
            self.hold(moco, axis.id, frame, key);
        }
    }
}

/// A position on a slider across the axis's range, which a double click
/// returns to the middle, and typed beside it, in whole steps (MC4).
fn value_field(ui: &mut egui::Ui, kind: AxisKind, value: &mut f32) {
    let range = kind.range();
    let (label, near, far, hint) = match kind {
        AxisKind::Focus => (
            t!("moco-axis-focus"),
            t!("moco-near"),
            t!("moco-far"),
            t!("moco-focus-field-hint"),
        ),
    };
    field_line(ui, &label, |ui| {
        ui.add_sized(
            [VALUE_WIDTH, VALUE_HEIGHT],
            egui::DragValue::new(value)
                .range(range.clone())
                .max_decimals(0)
                .speed(0.5)
                .suffix("%"),
        )
        .on_hover_text(hint);
    });
    ui.horizontal(|ui| {
        ui.label(dim(near).size(11.0));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(dim(far).size(11.0));
            let slider = egui::Slider::new(value, range).step_by(1.0);
            let response = rail_slider(ui, slider, |_| theme::brick())
                .interact(Sense::click())
                .on_hover_text(t!("moco-value-hint"));
            if response.double_clicked() {
                *value = kind.middle();
            }
        });
    });
    *value = kind.clamp(*value);
}
