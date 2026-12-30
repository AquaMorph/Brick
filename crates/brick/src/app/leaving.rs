//! Closing the program while the MOCO rig is away from Home: asking whether
//! to return it first, and closing once it is there (MC21).

use super::*;
use crate::project_settings::{primary, secondary};

/// How often the program is drawn while the rig returns, to see it is there.
const RETURN_REDRAW: Duration = Duration::from_millis(50);

/// How far closing the program has got.
pub(super) enum Leaving {
    /// Asking whether to return the rig, with why it did not get there when
    /// it was sent before.
    Asking(Option<String>),
    /// Returning it, by the moves sent, or `None` until the camera is done
    /// with the frame it is taking.
    Returning(Option<Vec<(String, u64)>>),
    /// The program closes.
    Sure,
}

impl Leaving {
    /// Whether nothing else may move the rig.
    pub(super) fn keeps_rig(&self) -> bool {
        !matches!(self, Self::Asking(_))
    }
}

/// What was picked in the dialog.
enum Picked {
    Return,
    Close,
    Cancel,
}

impl BrickApp {
    /// Keeps the window open to ask first, when it is to close with the rig
    /// away from Home.
    pub(super) fn ask_before_closing(&mut self, ctx: &egui::Context) {
        if !ctx.input(|i| i.viewport().close_requested()) {
            return;
        }
        match self.leaving {
            Some(Leaving::Sure) => return,
            None if !self.rig.away() => return,
            None => self.leaving = Some(Leaving::Asking(None)),
            Some(_) => {}
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        // Closed from the taskbar, it may be out of sight.
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    }

    /// Shows the dialog, and closes the program once the rig is home.
    pub(super) fn show_leaving(&mut self, ctx: &egui::Context) {
        self.follow_return(ctx);
        let picked = match &self.leaving {
            None | Some(Leaving::Sure) => return,
            Some(Leaving::Asking(why)) => {
                let can_return = !self.rig.emergency() && self.rig.away();
                dialog(ctx, |ui| {
                    ui.label(RichText::new(t!("moco-leave-title")).size(17.0).strong());
                    ui.add_space(10.0);
                    ui.label(direct::dim(t!("moco-leave-detail")));
                    if self.rig.emergency() {
                        ui.add_space(10.0);
                        ui.label(t!("moco-leave-emergency"));
                    } else if let Some(why) = why {
                        ui.add_space(10.0);
                        ui.label(t!("moco-leave-failed", why = why.as_str()));
                    }
                    can_return
                })
            }
            Some(Leaving::Returning(_)) => dialog(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spinner();
                    let title = RichText::new(t!("moco-leave-returning"));
                    ui.label(title.size(17.0).strong());
                });
                ui.add_space(10.0);
                ui.label(direct::dim(t!("moco-leave-returning-detail")));
                // Its button stays, so a double click of it does not land
                // on the one beside it.
                false
            }),
        };
        match picked {
            None => {}
            Some(Picked::Return) => {
                // A capture waiting for the rig would take it elsewhere.
                self.held_capture = None;
                self.animation.stop_series();
                self.leaving = Some(Leaving::Returning(None));
                ctx.request_repaint();
            }
            Some(Picked::Close) => self.close_for_good(ctx),
            Some(Picked::Cancel) => {
                if matches!(self.leaving, Some(Leaving::Returning(_))) {
                    self.rig.stop();
                }
                self.leaving = None;
            }
        }
    }

    /// Sends the rig home once the camera is done, and sees it get there.
    fn follow_return(&mut self, ctx: &egui::Context) {
        let Some(Leaving::Returning(moves)) = &mut self.leaving else {
            return;
        };
        // A frame being taken keeps the rig still (MC8).
        if moves.is_none() && !self.cameras.is_capturing() {
            *moves = Some(self.rig.go_home());
        }
        match moves.as_ref().map(|moves| self.rig.arrived(moves)) {
            Some(Ok(true)) => self.close_for_good(ctx),
            Some(Err(why)) => {
                // Those still on their way stop too, until it is asked again.
                self.rig.stop();
                self.leaving = Some(Leaving::Asking(Some(why)));
            }
            Some(Ok(false)) | None => ctx.request_repaint_after(RETURN_REDRAW),
        }
    }

    fn close_for_good(&mut self, ctx: &egui::Context) {
        self.leaving = Some(Leaving::Sure);
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
}

/// The dialog, with `contents` over its buttons. They return whether the rig
/// can be returned.
fn dialog(ctx: &egui::Context, contents: impl FnOnce(&mut egui::Ui) -> bool) -> Option<Picked> {
    let frame = egui::Frame::window(&ctx.global_style()).inner_margin(egui::Margin::same(22));
    let modal = egui::Modal::new(egui::Id::unique("moco_leaving"))
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_width(440.0);
            let can_return = contents(ui);
            ui.add_space(18.0);
            let mut picked = None;
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if ui
                    .add_enabled(can_return, primary(&t!("moco-leave-return")))
                    .on_hover_text(t!("moco-leave-return-hint"))
                    .clicked()
                {
                    picked = Some(Picked::Return);
                }
                let size = egui::vec2(110.0, 30.0);
                if theme::destructive_button(ui, t!("moco-leave-close"), size, true)
                    .on_hover_text(t!("moco-leave-close-hint"))
                    .clicked()
                {
                    picked = Some(Picked::Close);
                }
                if ui.add(secondary(&t!("cancel"))).clicked() {
                    picked = Some(Picked::Cancel);
                }
            });
            picked
        });
    let closed = modal.should_close().then_some(Picked::Cancel);
    modal.inner.or(closed)
}
