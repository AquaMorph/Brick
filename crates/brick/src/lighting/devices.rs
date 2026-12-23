//! The dialog holding the project's DMX devices (LT18): each one's name, the
//! protocol it is sent, and its address or serial port. Nothing is sent over
//! an address half typed, as the devices change only when they are saved.

use eframe::egui::{self, Align, Key as KeyPress, Layout, Margin, RichText, Vec2};

use crate::controls::{Icon, ToolButton};
use crate::project_settings::{card, divider, primary, row, secondary};
use crate::theme;
use brick_project::{DmxConnection, DmxDevice, Light, MAX_NAME_LEN, Output};

use super::dmx::{self, SerialPort, protocol_label};

/// Width of the dialog.
const WIDTH: f32 = 560.0;
/// The tallest the list of devices gets before it scrolls.
const MAX_HEIGHT: f32 = 560.0;

/// What the user asked the dialog to do.
pub enum DevicesAction {
    /// Save the devices, those with id 0 being new.
    Save(Vec<DmxDevice>),
    Cancel,
}

pub struct DevicesDialog {
    /// The devices as edited.
    devices: Vec<DmxDevice>,
    /// The serial ports found, once a USB interface is shown.
    ports: Option<Vec<SerialPort>>,
    error: Option<String>,
}

impl DevicesDialog {
    pub fn new(devices: &[DmxDevice]) -> Self {
        Self {
            devices: devices.to_vec(),
            ports: None,
            error: None,
        }
    }

    /// Adds a device named by the first number not taken.
    fn add(&mut self) {
        let name = (1..)
            .map(|number: u32| t!("lighting-device-name", number = number))
            .find(|name| self.devices.iter().all(|device| device.name != *name));
        self.devices.push(DmxDevice {
            name: name.unwrap_or_default(),
            ..DmxDevice::default()
        });
    }

    /// Why the devices as edited can't be saved, if they can't.
    fn check(&self) -> Result<(), String> {
        if self.devices.iter().any(|d| d.name.trim().is_empty()) {
            return Err(t!("lighting-devices-error-name"));
        }
        for (index, device) in self.devices.iter().enumerate() {
            let same = self.devices[index + 1..]
                .iter()
                .find(|other| device.connection.same_place(&other.connection));
            if let Some(other) = same {
                return Err(t!(
                    "lighting-devices-error-same",
                    first = device.name.trim(),
                    second = other.name.trim()
                ));
            }
        }
        Ok(())
    }

    /// Draws the dialog. `lights` are the project's, to say which use each
    /// device.
    pub fn show(&mut self, ctx: &egui::Context, lights: &[Light]) -> Option<DevicesAction> {
        let mut action = None;
        let frame = egui::Frame::window(&ctx.global_style()).inner_margin(Margin::same(22));
        let modal = egui::Modal::new(egui::Id::unique("dmx_devices"))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width(WIDTH);
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(
                    RichText::new(t!("lighting-devices-title"))
                        .size(17.0)
                        .strong(),
                );
                ui.add_space(6.0);
                note(ui, t!("lighting-devices-detail"));
                ui.add_space(14.0);
                let height = (ctx.content_rect().height() - 260.0).clamp(160.0, MAX_HEIGHT);
                egui::ScrollArea::vertical()
                    .max_height(height)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.set_width(WIDTH - theme::SCROLL_BAR_SPACE);
                        self.list(ui, lights);
                    });
                if ui
                    .add(ToolButton::text(t!("lighting-devices-add")))
                    .clicked()
                {
                    self.add();
                }
                if let Some(error) = &self.error {
                    ui.add_space(10.0);
                    ui.label(RichText::new(error).color(theme::brick_hover()));
                }
                ui.add_space(20.0);
                action = self.footer(ui);
            });
        if action.is_none() && modal.should_close() {
            action = Some(DevicesAction::Cancel);
        }
        action
    }

    /// Each device in a card of its own.
    fn list(&mut self, ui: &mut egui::Ui, lights: &[Light]) {
        if self.devices.is_empty() {
            card(ui, |ui| {
                ui.add_space(14.0);
                ui.label(RichText::new(t!("lighting-devices-none")).color(theme::text_dim()));
                ui.add_space(14.0);
            });
            ui.add_space(10.0);
        }
        let mut removed = None;
        let ports = &mut self.ports;
        for (index, device) in self.devices.iter_mut().enumerate() {
            ui.push_id(index, |ui| {
                card(ui, |ui| {
                    if name_row(ui, device, lights) {
                        removed = Some(index);
                    }
                    divider(ui);
                    protocol_row(ui, &mut device.connection);
                    divider(ui);
                    connection_row(ui, &mut device.connection, ports);
                });
            });
            ui.add_space(10.0);
        }
        if let Some(index) = removed {
            self.devices.remove(index);
        }
    }

    /// Cancel and Save.
    fn footer(&mut self, ui: &mut egui::Ui) -> Option<DevicesAction> {
        let mut action = None;
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let enter =
                ui.input(|i| i.key_pressed(KeyPress::Enter)) && !ui.ctx().text_edit_focused();
            if ui.add(primary(&t!("project-settings-save"))).clicked() || enter {
                match self.check() {
                    Ok(()) => action = Some(DevicesAction::Save(self.devices.clone())),
                    Err(e) => self.error = Some(e),
                }
            }
            if ui.add(secondary(&t!("cancel"))).clicked() {
                action = Some(DevicesAction::Cancel);
            }
        });
        action
    }
}

/// A device's name, how many lights are on it, and the button taking it
/// away. Returns whether that was clicked.
fn name_row(ui: &mut egui::Ui, device: &mut DmxDevice, lights: &[Light]) -> bool {
    let mut remove = false;
    let on_it = lights
        .iter()
        .filter(|light| {
            matches!(&light.output, Output::Dmx(f) if device.id != 0 && f.device == Some(device.id))
        })
        .count();
    row(ui, &t!("name"), |ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let label = t!("lighting-devices-remove");
            remove = ui
                .add(ToolButton::icon(Icon::Trash, label.clone()))
                .on_hover_text(if on_it > 0 {
                    format!("{label}\n{}", t!("lighting-devices-remove-hint"))
                } else {
                    label
                })
                .clicked();
            if on_it > 0 {
                ui.label(
                    RichText::new(t!("lighting-devices-lights", count = on_it))
                        .color(theme::text_dim()),
                );
            }
            ui.add(
                egui::TextEdit::singleline(&mut device.name)
                    .char_limit(MAX_NAME_LEN)
                    .desired_width(f32::INFINITY),
            );
        });
    });
    remove
}

/// The protocol the device is sent, picked with toggles.
fn protocol_row(ui: &mut egui::Ui, connection: &mut DmxConnection) {
    row(ui, &t!("lighting-device-protocol"), |ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let offered = [
            DmxConnection::ArtNet {
                address: String::new(),
            },
            DmxConnection::Sacn {
                address: String::new(),
            },
            DmxConnection::UsbPro {
                port: String::new(),
                serial: String::new(),
            },
        ];
        for protocol in offered {
            let on = std::mem::discriminant(connection) == std::mem::discriminant(&protocol);
            let button = ToolButton::text(protocol_label(&protocol))
                .toggle(on)
                .min_width(64.0);
            if ui.add(button).clicked() && !on {
                *connection = protocol;
            }
        }
    });
}

/// Where a network device is sent to, or the serial port of a USB one.
fn connection_row(
    ui: &mut egui::Ui,
    connection: &mut DmxConnection,
    ports: &mut Option<Vec<SerialPort>>,
) {
    let (address, hint, tooltip) = match connection {
        DmxConnection::ArtNet { address } => (
            address,
            t!("lighting-device-broadcast"),
            t!("lighting-device-art-net-tooltip"),
        ),
        DmxConnection::Sacn { address } => (
            address,
            t!("lighting-device-multicast"),
            t!("lighting-device-sacn-tooltip"),
        ),
        DmxConnection::UsbPro { .. } => {
            port_row(ui, connection, ports.get_or_insert_with(dmx::serial_ports));
            return;
        }
    };
    row(ui, &t!("lighting-device-send-to"), |ui| {
        ui.add(
            egui::TextEdit::singleline(address)
                .hint_text(hint)
                .desired_width(f32::INFINITY),
        )
        .on_hover_text(tooltip);
    });
}

/// The serial port of a USB interface, picked from those found, with an
/// action to look for ports again.
fn port_row(ui: &mut egui::Ui, connection: &mut DmxConnection, ports: &mut Vec<SerialPort>) {
    row(ui, &t!("lighting-device-port"), |ui| {
        let refresh_width = 80.0;
        let here = |port: &&SerialPort| connection.is_on(&port.path, port.serial.as_deref());
        let current = match (ports.iter().find(here), &*connection) {
            (Some(port), _) => port.label.clone(),
            (None, DmxConnection::UsbPro { port, .. }) if !port.is_empty() => {
                t!("lighting-device-unplugged", port = port.as_str())
            }
            _ => t!("lighting-device-pick-port"),
        };
        let width = ui.available_width() - refresh_width - ui.spacing().item_spacing.x - 8.0;
        let mut picked = None;
        egui::ComboBox::from_id_salt("dmx_port")
            .width(width)
            .truncate()
            .selected_text(current)
            .show_ui(ui, |ui| {
                if ports.is_empty() {
                    note(ui, t!("lighting-device-no-ports"));
                }
                for port in ports.iter() {
                    if ui.selectable_label(here(&port), &port.label).clicked() {
                        picked = Some(DmxConnection::UsbPro {
                            port: port.path.clone(),
                            serial: port.serial.clone().unwrap_or_default(),
                        });
                    }
                }
            });
        if let Some(picked) = picked {
            *connection = picked;
        }
        let refresh = egui::Button::new(t!("lighting-dialog-refresh"))
            .min_size(Vec2::new(refresh_width, 0.0));
        if ui
            .add(refresh)
            .on_hover_text(t!("lighting-device-refresh-tooltip"))
            .clicked()
        {
            *ports = dmx::serial_ports();
        }
    });
}

/// A dim line of explanation.
fn note(ui: &mut egui::Ui, text: String) {
    ui.label(RichText::new(text).size(12.0).color(theme::text_dim()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn devices_added_are_named_apart_and_need_a_name() {
        let mut dialog = DevicesDialog::new(&[]);
        assert!(dialog.check().is_ok(), "a project may have none");
        dialog.add();
        dialog.add();
        dialog.devices.remove(0);
        dialog.add();
        let names: Vec<&str> = dialog.devices.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["DMX 2", "DMX 1"]);
        // Both broadcast, so each would undo what the other sent.
        assert!(dialog.check().is_err());
        for (device, address) in dialog.devices.iter_mut().zip(["10.0.0.8", "10.0.0.9"]) {
            device.connection = DmxConnection::ArtNet {
                address: address.into(),
            };
        }
        assert!(dialog.check().is_ok());
        dialog.devices[0].name = "  ".into();
        assert!(dialog.check().is_err());
    }
}
