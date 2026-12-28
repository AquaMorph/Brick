//! The live view overlay: onion skinning or the difference from the frame
//! before the capture point, and its menu (AT8, AT18).

use eframe::egui::{self, Color32, Rect, Vec2};

use serde::{Deserialize, Serialize};

use crate::camera::{Cameras, Connection};
use crate::cinematography::{placeholder, spinner};
use crate::controls::{Icon, ToolButton, slider};
use crate::difference::{self, Difference};
use crate::theme;
use brick_project::{Preview, Project, TakeId};

use super::AnimationTab;
use super::frame_cache::FrameKey;
use super::transport::{COUNT_SIZE, frame_count_value};
use super::viewer::tag;

/// The most frames onion skinning can show (AT8).
const MAX_ONION_FRAMES: usize = 5;

/// How strongly onion skin frames can show over live view (AT8).
const ONION_OPACITY: std::ops::RangeInclusive<f32> = 0.1..=0.9;

/// The onion skin opacity at first, and after a double click on its slider:
/// the middle of its range.
pub(super) const DEFAULT_ONION_OPACITY: f32 = 0.5;

/// How much a command changes the onion skin opacity.
const OPACITY_STEP: f32 = 0.05;

/// How much fainter each older onion skin frame is than the one after it.
const ONION_FALLOFF: f32 = 0.6;

const OVERLAY_MENU_WIDTH: f32 = 180.0;

/// What is shown over live view while the overlay is on (AT8, AT18).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Overlay {
    #[default]
    Onion,
    Difference,
}

impl Overlay {
    const ALL: [Overlay; 2] = [Overlay::Onion, Overlay::Difference];

    pub(super) fn icon(self) -> Icon {
        match self {
            Overlay::Onion => Icon::Onion,
            Overlay::Difference => Icon::Difference,
        }
    }

    pub(super) fn label(self) -> String {
        match self {
            Overlay::Onion => t!("anim-onion"),
            Overlay::Difference => t!("difference"),
        }
    }

    pub(super) fn hint(self) -> String {
        match self {
            Overlay::Onion => t!("anim-onion-hint"),
            Overlay::Difference => t!("anim-difference-hint"),
        }
    }
}

/// The onion skin opacity slider (AT8). A double click returns it to its
/// default.
fn opacity_slider(ui: &mut egui::Ui, opacity: &mut f32) -> egui::Response {
    slider(ui, opacity, ONION_OPACITY, DEFAULT_ONION_OPACITY)
}

impl AnimationTab {
    /// Shows onion skinning `steps` stronger, or fainter below zero (AT8).
    pub(super) fn step_onion_opacity(&mut self, steps: f32) {
        let step = (self.onion_opacity / OPACITY_STEP).round() + steps;
        self.show_onion((step * OPACITY_STEP).clamp(*ONION_OPACITY.start(), *ONION_OPACITY.end()));
    }

    /// Shows onion skinning at `opacity`, in place of the difference view.
    pub(super) fn show_onion(&mut self, opacity: f32) {
        self.onion_opacity = opacity;
        self.overlay = Overlay::Onion;
        self.overlay_on = true;
    }

    /// The overlay menu: which overlay the toggle shows, and onion
    /// skinning's opacity and number of frames (AT8, AT18).
    pub(super) fn overlay_menu(&mut self, ui: &mut egui::Ui) {
        ui.spacing_mut().item_spacing.y = 2.0;
        for overlay in Overlay::ALL {
            let item = ToolButton::icon_text(overlay.icon(), overlay.label())
                .min_width(OVERLAY_MENU_WIDTH)
                .toggle(self.overlay == overlay);
            if ui.add(item).on_hover_text(overlay.hint()).clicked() {
                // Picking an overlay shows it.
                self.overlay = overlay;
                self.overlay_on = true;
            }
        }
        ui.separator();
        ui.add_enabled_ui(self.overlay == Overlay::Onion, |ui| {
            egui::Grid::new("animation_onion_settings")
                .num_columns(2)
                .spacing(Vec2::new(8.0, 6.0))
                .show(ui, |ui| {
                    ui.label(t!("anim-onion-opacity"));
                    ui.spacing_mut().slider_width = COUNT_SIZE.x;
                    // The rail would vanish into the menu's own fill.
                    theme::slider_rail(ui);
                    opacity_slider(ui, &mut self.onion_opacity)
                        .on_hover_text(t!("anim-opacity-hint"));
                    ui.end_row();
                    ui.label(t!("anim-onion-frames"));
                    ui.add_sized(
                        COUNT_SIZE,
                        frame_count_value(&mut self.onion_frames, 0..=MAX_ONION_FRAMES),
                    )
                    .on_hover_text(t!("anim-onion-frames-hint"));
                    ui.end_row();
                });
        });
    }

    /// The frames onion skinned over live view: as many as picked of those
    /// just before the capture point, in timeline order (AT8, AT13).
    pub(super) fn onion_skins<'a>(&self, frames: &'a [u32]) -> &'a [u32] {
        let point = self.capture_point(frames.len());
        &frames[point.saturating_sub(self.onion_frames)..point]
    }

    /// Live view with the earlier frames onion skinned over it (AT8), or
    /// the difference from the frame before the capture point (AT18).
    /// Returns whether there is live view rather than a message.
    pub(super) fn live(
        &mut self,
        ui: &mut egui::Ui,
        area: Rect,
        project: &Project,
        take: TakeId,
        frames: &[u32],
        cameras: &mut Cameras,
    ) -> bool {
        let ctx = ui.ctx().clone();
        let Some(texture) = cameras.live_texture(&ctx) else {
            match cameras.connection() {
                Connection::Connecting(_) => spinner(ui, area),
                Connection::Lost(info, reason) => placeholder(
                    ui,
                    area,
                    &t!("cine-live-lost", name = info.name.as_str()),
                    &t!("cine-live-lost-detail", reason = reason.as_str()),
                ),
                Connection::None | Connection::Connected(_) => placeholder(
                    ui,
                    area,
                    &t!("anim-no-live-view"),
                    &t!("anim-no-live-view-detail"),
                ),
            }
            return false;
        };
        let texture = texture.clone();
        // The difference and onion skins are live view sized, so they are
        // cropped the same way.
        let (frame, uv) = self.place(area, &texture, project);
        let point = self.capture_point(frames.len());
        let mut parts = Vec::new();

        // While a capture runs live view is pitch black, with nothing over
        // it that could light the set (C18).
        let blacked_out = cameras.is_blacked_out();
        let previous = point.checked_sub(1).map(|i| (i, frames[i]));
        let difference = self.overlay_on && self.overlay == Overlay::Difference && !blacked_out;
        match (difference, previous, cameras.live_frame()) {
            (true, Some((index, number)), Some(live)) => {
                let path = project.frame_path(take, number, Preview::Low);
                let difference = self.difference.get_or_insert_with(Difference::default);
                match difference.show(&ctx, &path, live) {
                    difference::State::Ready(shown) => {
                        ui.painter().image(shown.id(), frame, uv, Color32::WHITE);
                    }
                    difference::State::Loading => {
                        ui.painter().rect_filled(frame, 0.0, Color32::BLACK);
                        spinner(ui, frame);
                    }
                    difference::State::Failed(e) => {
                        ui.painter().rect_filled(frame, 0.0, Color32::BLACK);
                        placeholder(
                            ui,
                            frame,
                            &t!("anim-frame-unreadable", frame = index + 1),
                            e,
                        );
                    }
                }
                parts.push(t!("anim-tag-difference", frame = index + 1));
            }
            (true, None, _) => {
                // Nothing to subtract, so live view shows as it is.
                ui.painter().image(texture.id(), frame, uv, Color32::WHITE);
                parts.push(t!("anim-tag-difference-none"));
            }
            _ => {
                ui.painter().image(texture.id(), frame, uv, Color32::WHITE);
            }
        }

        let painter = ui.painter();
        if self.overlay_on && self.overlay == Overlay::Onion && !blacked_out {
            // The oldest first, so the newest is drawn on top.
            for (age, number) in self.onion_skins(frames).iter().rev().enumerate().rev() {
                let key = FrameKey::play(*number, Preview::Low);
                // The newest first.
                self.frames.request(
                    key,
                    project.frame_path(take, *number, Preview::Low),
                    age as u32,
                );
                if let Some(skin) = self.frames.ready(&key) {
                    let alpha = self.onion_opacity * ONION_FALLOFF.powi(age as i32);
                    let tint = Color32::from_white_alpha((alpha * 255.0).round() as u8);
                    painter.image(skin.id(), frame, uv, tint);
                }
            }
        }

        if !blacked_out {
            self.paint_guides(painter, frame, uv, Some(texture.id()), project);
        }
        theme::live_border(painter, frame);
        if let Some(countdown) = &self.countdown {
            countdown.paint(painter, frame);
        }
        self.paint_rig(painter, frame);

        // Live view is told apart by its border (U6), so the tag only
        // shows what the view compares against and what the next capture
        // does.
        if cameras.is_capturing() {
            parts.push(t!("anim-tag-capturing"));
        }
        if let Some(frame) = self.editor.replacing_frame() {
            parts.push(t!("anim-tag-replaces", frame = frame));
        } else if self.editor.capture_at().is_some() {
            parts.push(t!("anim-tag-inserts-at", frame = point + 1));
        }
        if !parts.is_empty() {
            tag(painter, area, &parts.join("  ·  "), theme::brick());
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::Pos2;

    use super::*;

    #[test]
    fn onion_skins_are_the_frames_just_before_the_capture_point() {
        let frames = [1, 2, 3, 4, 5];
        let mut tab = AnimationTab {
            onion_frames: 2,
            ..AnimationTab::default()
        };
        // At the end of the take, the last two captured.
        assert_eq!(tab.onion_skins(&frames), [4, 5]);
        // Moved, the two before it, never the ones after (AT13).
        tab.editor.set_capture_at(Some(3));
        assert_eq!(tab.onion_skins(&frames), [2, 3]);
        // Only as many as there are.
        tab.editor.set_capture_at(Some(1));
        assert_eq!(tab.onion_skins(&frames), [1]);
        tab.editor.set_capture_at(Some(0));
        assert!(tab.onion_skins(&frames).is_empty());
        tab.editor.set_capture_at(None);
        tab.onion_frames = MAX_ONION_FRAMES;
        assert_eq!(tab.onion_skins(&frames), frames);
        assert!(tab.onion_skins(&[]).is_empty());
        // None asked for.
        tab.onion_frames = 0;
        assert!(tab.onion_skins(&frames).is_empty());
    }

    #[test]
    fn default_onion_opacity_is_the_middle_of_its_range() {
        let middle = (ONION_OPACITY.start() + ONION_OPACITY.end()) / 2.0;
        assert!((DEFAULT_ONION_OPACITY - middle).abs() < f32::EPSILON);
    }

    #[test]
    fn stepping_the_onion_opacity_shows_it_and_stays_in_range() {
        let mut tab = AnimationTab {
            overlay: Overlay::Difference,
            ..AnimationTab::default()
        };
        tab.step_onion_opacity(1.0);
        assert!((tab.onion_opacity - 0.55).abs() < 1e-5);
        assert!(tab.overlay_on && tab.overlay == Overlay::Onion);
        for _ in 0..40 {
            tab.step_onion_opacity(1.0);
        }
        assert_eq!(tab.onion_opacity, *ONION_OPACITY.end());
        for _ in 0..40 {
            tab.step_onion_opacity(-1.0);
        }
        assert_eq!(tab.onion_opacity, *ONION_OPACITY.start());
    }

    #[test]
    fn double_click_resets_the_onion_opacity() {
        let ctx = egui::Context::default();
        let mut opacity = 0.8;
        let mut time = 0.0;
        // Runs one UI frame and returns where the slider is.
        let mut frame = |events: Vec<egui::Event>, opacity: &mut f32| {
            time += 0.05;
            let input = egui::RawInput {
                time: Some(time),
                events,
                ..Default::default()
            };
            let mut slider = Rect::NOTHING;
            crate::ui_test::run(&ctx, input, |ui| {
                slider = opacity_slider(ui, opacity).rect;
            });
            slider
        };
        let slider = frame(Vec::new(), &mut opacity);
        // Near the low end, so the clicks themselves move the handle away
        // from the default.
        let at = Pos2::new(slider.left() + 12.0, slider.center().y);
        let button = |pressed| crate::ui_test::button(at, pressed);
        frame(vec![egui::Event::PointerMoved(at)], &mut opacity);
        frame(vec![button(true)], &mut opacity);
        frame(vec![button(false)], &mut opacity);
        assert!(opacity < DEFAULT_ONION_OPACITY - 0.1, "{opacity}");
        frame(vec![button(true)], &mut opacity);
        frame(vec![button(false)], &mut opacity);
        assert_eq!(opacity, DEFAULT_ONION_OPACITY);
    }
}
