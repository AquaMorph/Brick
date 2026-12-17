//! The Lighting page of the Settings dialog: the Home Assistant server,
//! tested as it is set, and the DMX interface's port (F31).

use std::sync::mpsc;
use std::thread;

use eframe::egui::{self, RichText, Vec2};

use crate::controls::ToolButton;
use crate::lighting::dmx::{self, Protocol};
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
    /// The Home Assistant server, with a test of whether it answers, and the
    /// DMX output (F31).
    pub(super) fn lighting(&mut self, ui: &mut egui::Ui) {
        section(ui, &t!("app-settings-home-assistant"));
        card(ui, |ui| {
            row(ui, &t!("app-settings-ha-address"), |ui| {
                let field = egui::TextEdit::singleline(&mut self.lighting.home_assistant.url)
                    .hint_text("http://homeassistant.local:8123")
                    .desired_width(f32::INFINITY);
                if ui.add(field).changed() {
                    self.server_test = None;
                }
            });
            divider(ui);
            row(ui, &t!("app-settings-ha-token"), |ui| {
                let test_width = 80.0;
                let field = egui::TextEdit::singleline(&mut self.lighting.home_assistant.token)
                    .password(true)
                    .hint_text(t!("app-settings-ha-token-hint"))
                    .desired_width(ui.available_width() - test_width - ui.spacing().item_spacing.x);
                if ui.add(field).changed() {
                    self.server_test = None;
                }
                let running = matches!(self.server_test, Some(ServerTest::Running(_)));
                let test = egui::Button::new(t!("app-settings-ha-test"))
                    .min_size(Vec2::new(test_width, 0.0));
                if ui
                    .add_enabled(self.lighting.home_assistant.is_set() && !running, test)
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

        section(ui, &t!("app-settings-dmx"));
        card(ui, |ui| {
            row(ui, &t!("app-settings-dmx-output"), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for protocol in Protocol::ALL {
                    let button = ToolButton::text(protocol.label())
                        .toggle(self.lighting.dmx.protocol == protocol)
                        .min_width(64.0);
                    if ui.add(button).clicked() {
                        self.lighting.dmx.protocol = protocol;
                    }
                }
            });
            match self.lighting.dmx.protocol {
                Protocol::Off => {}
                Protocol::ArtNet => {
                    divider(ui);
                    row(ui, &t!("app-settings-dmx-send-to"), |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.lighting.dmx.art_net_address)
                                .hint_text(t!("app-settings-dmx-broadcast"))
                                .desired_width(f32::INFINITY),
                        )
                        .on_hover_text(t!("app-settings-dmx-art-net-tooltip"));
                    });
                }
                Protocol::Sacn => {
                    divider(ui);
                    row(ui, &t!("app-settings-dmx-send-to"), |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.lighting.dmx.sacn_address)
                                .hint_text(t!("app-settings-dmx-multicast"))
                                .desired_width(f32::INFINITY),
                        )
                        .on_hover_text(t!("app-settings-dmx-sacn-tooltip"));
                    });
                }
                Protocol::UsbPro => {
                    divider(ui);
                    self.port_row(ui);
                }
            }
        });
        ui.add_space(6.0);
        explanation(ui, &t!("app-settings-dmx-explanation"));
    }

    /// The serial port of the USB interface, picked from those found or
    /// typed, with an action to look for ports again (F31).
    fn port_row(&mut self, ui: &mut egui::Ui) {
        let ports = self.ports.get_or_insert_with(dmx::serial_ports);
        row(ui, &t!("app-settings-dmx-port"), |ui| {
            let refresh_width = 80.0;
            let current = ports
                .iter()
                .find(|p| p.path == self.lighting.dmx.port)
                .map_or_else(
                    || match self.lighting.dmx.port.as_str() {
                        "" => t!("app-settings-dmx-pick-port"),
                        typed => typed.to_owned(),
                    },
                    |p| p.label.clone(),
                );
            let width = ui.available_width() - refresh_width - ui.spacing().item_spacing.x - 8.0;
            egui::ComboBox::from_id_salt("dmx_port")
                .width(width)
                .selected_text(current)
                .show_ui(ui, |ui| {
                    if ports.is_empty() {
                        ui.label(
                            RichText::new(t!("app-settings-dmx-no-ports")).color(theme::text_dim()),
                        );
                    }
                    for port in ports.iter() {
                        let chosen = port.path == self.lighting.dmx.port;
                        if ui.selectable_label(chosen, &port.label).clicked() {
                            self.lighting.dmx.port.clone_from(&port.path);
                        }
                    }
                });
            let refresh = egui::Button::new(t!("lighting-dialog-refresh"))
                .min_size(Vec2::new(refresh_width, 0.0));
            if ui
                .add(refresh)
                .on_hover_text(t!("app-settings-dmx-refresh-tooltip"))
                .clicked()
            {
                *ports = dmx::serial_ports();
            }
        });
    }

    /// Asks the server for its lights in the background, to say whether it
    /// answers and the token is taken (F31).
    fn test_server(&mut self) {
        let server = match Server::new(&self.lighting.home_assistant) {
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
