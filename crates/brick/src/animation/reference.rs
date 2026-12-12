//! The shot's reference video beside the viewer, in the X-sheet's place, or
//! in a window of its own, showing its picture for the frame in the viewer
//! (AU10, AU11).

use eframe::egui::{self, Color32, Layout, RichText, Stroke};

use crate::cinematography::fit;
use crate::direct::dim;
use crate::media::{ShotMedia, Slot};
use crate::project::Project;
use crate::theme;

use super::xsheet::xsheet_frame;
use super::{AnimationTab, Shown, full_uv};

/// The timeline position the viewer shows.
fn position(shown: Shown) -> usize {
    match shown {
        Shown::Frame(index) | Shown::Live(index) | Shown::Black(index) => index,
    }
}

impl AnimationTab {
    /// The reference video in the X-sheet's place beside the viewer (AU10).
    pub(super) fn reference_panel(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        media: &mut ShotMedia,
        shown: Shown,
    ) {
        reference_view(ui, project, media, position(shown));
    }
}

/// Shows the reference video in a window of its own (AU11). Returns false
/// once the user closes the window.
pub(super) fn reference_window(
    ctx: &egui::Context,
    project: &Project,
    media: &mut ShotMedia,
    shown: Shown,
) -> bool {
    let builder = egui::ViewportBuilder::default()
        .with_title(t!("reference-window-title"))
        .with_inner_size([560.0, 380.0])
        .with_min_inner_size([240.0, 180.0]);
    ctx.show_viewport_immediate(
        egui::ViewportId::from_hash_of("brick_reference_window"),
        builder,
        |ui, _| {
            egui::CentralPanel::no_frame()
                .frame(xsheet_frame())
                .show(ui, |ui| {
                    reference_view(ui, project, media, position(shown));
                });
            !ui.ctx().input(|i| i.viewport().close_requested())
        },
    )
}

/// The reference video's picture for the frame at timeline position
/// `index`, filling the room there is, with its name and where it starts
/// above it.
fn reference_view(ui: &mut egui::Ui, project: &Project, media: &mut ShotMedia, index: usize) {
    let reference = project
        .active()
        .and_then(|take| project.shot(take.shot_id()))
        .and_then(|shot| shot.audio().reference.clone());
    let Some(reference) = reference else {
        ui.centered_and_justified(|ui| {
            ui.label(dim(t!("reference-none")));
        });
        return;
    };
    ui.horizontal(|ui| {
        ui.label(RichText::new(t!("reference-title")).strong());
        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add(egui::Label::new(dim(reference.file.clone())).truncate());
        });
    });
    ui.add_space(6.0);
    let state = media.video().map(|(slot, progress)| match slot {
        Slot::Loading { .. } => Err(Some(progress)),
        Slot::Failed(e) => Ok(Err(e.clone())),
        Slot::Ready(_) => Ok(Ok(())),
    });
    match state {
        None | Some(Err(_)) => {
            let progress = state.and_then(Result::err).flatten().unwrap_or(0.0);
            ui.label(dim(t!("reference-reading")));
            ui.add(egui::ProgressBar::new(progress).desired_height(6.0));
        }
        Some(Ok(Err(error))) => {
            ui.label(RichText::new(error).color(theme::brick_hover()));
        }
        Some(Ok(Ok(()))) => {
            let area = ui.available_rect_before_wrap();
            let ctx = ui.ctx().clone();
            match media.picture(&ctx, index) {
                Some(texture) => {
                    let rect = fit(area, texture.aspect_ratio());
                    let painter = ui.painter_at(area);
                    painter.rect_filled(area, 0.0, theme::surface());
                    painter.image(texture.id(), rect, full_uv(), Color32::WHITE);
                    painter.rect_stroke(
                        rect,
                        0.0,
                        Stroke::new(1.0, theme::border()),
                        egui::StrokeKind::Outside,
                    );
                }
                None => {
                    let text = media.no_picture(index);
                    ui.centered_and_justified(|ui| {
                        ui.label(dim(text));
                    });
                }
            }
        }
    }
}
