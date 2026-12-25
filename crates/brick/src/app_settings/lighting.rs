//! The Lighting page of the Settings dialog: the Home Assistant server,
//! tested as it is set (F31).

use std::sync::mpsc;
use std::thread;

use eframe::egui::{self, RichText, Vec2};

use crate::lighting::home_assistant::Server;
use crate::project_settings::{card, divider, row, section};
use crate::theme;

use super::{AppSettingsDialog, explanation};

/// Asking the Home Assistant server whether it answers (F31).
pub(super) enum ServerTest {
    Running(mpsc::Receiver<Result<usize, String>>),
    Done(Result<usize, String>),
}

impl AppSettingsDialog {
    /// The Home Assistant server, with a test of whether it answers
    /// (F31).
    pub(super) fn lighting(&mut self, ui: &mut egui::Ui) {
        section(ui, &t!("home-assistant"));
        card(ui, |ui| {
            row(ui, &t!("app-settings-ha-address"), |ui| {
                let field =
                    egui::TextEdit::singleline(&mut self.edited.lighting.home_assistant.url)
                        .hint_text("http://homeassistant.local:8123")
                        .desired_width(f32::INFINITY);
                if ui.add(field).changed() {
                    self.server_test = None;
                }
            });
            divider(ui);
            row(ui, &t!("app-settings-ha-token"), |ui| {
                let test_width = 80.0;
                let field =
                    egui::TextEdit::singleline(&mut self.edited.lighting.home_assistant.token)
                        .password(true)
                        .hint_text(t!("app-settings-ha-token-hint"))
                        .desired_width(
                            ui.available_width() - test_width - ui.spacing().item_spacing.x,
                        );
                if ui.add(field).changed() {
                    self.server_test = None;
                }
                let running = matches!(self.server_test, Some(ServerTest::Running(_)));
                let test = egui::Button::new(t!("app-settings-ha-test"))
                    .min_size(Vec2::new(test_width, 0.0));
                if ui
                    .add_enabled(
                        self.edited.lighting.home_assistant.is_set() && !running,
                        test,
                    )
                    .on_hover_text(t!("app-settings-ha-test-tooltip"))
                    .clicked()
                {
                    self.test_server();
                }
            });
            if let Some(test) = &self.server_test {
                divider(ui);
                row(ui, "", |ui| match test {
                    ServerTest::Running(_) => {
                        ui.spinner();
                        ui.label(
                            RichText::new(t!("app-settings-ha-testing")).color(theme::text_dim()),
                        );
                    }
                    ServerTest::Done(Ok(lights)) => {
                        ui.label(t!("app-settings-ha-answered", count = *lights));
                    }
                    ServerTest::Done(Err(e)) => {
                        ui.add(
                            egui::Label::new(RichText::new(e).color(theme::brick_hover())).wrap(),
                        );
                    }
                });
            }
        });
        ui.add_space(6.0);
        explanation(ui, &t!("app-settings-ha-explanation"));
    }

    /// Asks the server for its lights in the background, to say whether it
    /// answers and the token is taken (F31).
    fn test_server(&mut self) {
        let server = match Server::new(&self.edited.lighting.home_assistant) {
            Ok(server) => server,
            Err(e) => {
                self.server_test = Some(ServerTest::Done(Err(e)));
                return;
            }
        };
        let (send, answer) = mpsc::channel();
        thread::spawn(move || {
            let _ = send.send(server.lights().map(|lights| lights.len()));
        });
        self.server_test = Some(ServerTest::Running(answer));
    }
}
