//! The Brick MOCO controller on the MOCO tab: picking its serial port and
//! seeing whether it is connected (MC9), and adding its motors as axes
//! (MC10).

use brick_moco::{Link, SerialPort, Snapshot};
use brick_project::STEPS;

use super::*;

/// What the Controller button says: none picked, looking, its board, or
/// that it was not found (MC9).
fn summary(snapshot: Option<&Snapshot>) -> String {
    match snapshot {
        None => t!("moco-controller-none"),
        Some(snapshot) => match (&snapshot.link, &snapshot.info) {
            (Link::Connected, Some(info)) => t!(
                "moco-controller-connected",
                board = info.name.clone().unwrap_or_else(|| info.board.clone())
            ),
            (Link::Failed(_), _) => t!("moco-controller-failed"),
            _ => t!("moco-controller-finding"),
        },
    }
}

impl MocoTab {
    /// The Controller button, whose menu picks the controller's serial port
    /// from those found, USB ones first, or none, and says how it is (MC9).
    pub(super) fn controller_menu(&mut self, ui: &mut egui::Ui, rig: &Rig) {
        let snapshot = rig.snapshot();
        let button = ui
            .add(ToolButton::icon_text(
                Icon::MocoRig,
                summary(snapshot.as_ref()),
            ))
            .on_hover_text(t!("moco-controller-hint"));
        let current = rig.controller().map(|c| c.port().to_owned());
        let popup = egui::Popup::menu(&button).show(|ui| {
            ui.set_min_width(260.0);
            let state = match snapshot.as_ref() {
                None => t!("moco-controller-none-detail"),
                Some(snapshot) => match (&snapshot.link, &snapshot.info) {
                    (Link::Connected, Some(info)) => t!(
                        "moco-controller-connected-detail",
                        board = info.board.as_str(),
                        firmware = info.firmware.as_str(),
                        axes = info.axes
                    ),
                    (Link::Failed(why), _) => why.clone(),
                    _ => t!("moco-controller-finding-detail"),
                },
            };
            ui.add(egui::Label::new(dim(state).size(12.0)).wrap());
            ui.separator();
            let ports = self.ports.get_or_insert_with(brick_moco::serial_ports);
            let mut listed: Vec<SerialPort> = ports.clone();
            // The port picked is listed while it is unplugged, too.
            if let Some(path) = &current
                && !listed.iter().any(|port| &port.path == path)
            {
                listed.insert(
                    0,
                    SerialPort {
                        path: path.clone(),
                        label: t!("moco-controller-missing", port = path.as_str()),
                    },
                );
            }
            if ui
                .selectable_label(current.is_none(), t!("moco-controller-none"))
                .clicked()
            {
                self.picked_port = Some(None);
                ui.close();
            }
            for port in listed {
                if ui
                    .selectable_label(current.as_ref() == Some(&port.path), port.label)
                    .clicked()
                {
                    self.picked_port = Some(Some(port.path));
                    ui.close();
                }
            }
            if ports.is_empty() {
                ui.label(dim(t!("moco-controller-no-ports")).size(12.0));
            }
            ui.separator();
            if ui.button(t!("moco-controller-look-again")).clicked() {
                self.ports = Some(brick_moco::serial_ports());
            }
        });
        // Looked for again each time the menu opens.
        if popup.is_none() {
            self.ports = None;
        }
    }
}

/// The controller's motors, each to add as an axis unless one is already
/// (MC10). Without a controller connected, every motor a controller can
/// have is offered.
pub(super) fn add_motor_menu(
    ui: &mut egui::Ui,
    axes: &[Axis],
    rig: &Rig,
    changes: &mut Vec<Change>,
) {
    let snapshot = rig
        .snapshot()
        .filter(|snapshot| snapshot.link == Link::Connected);
    let count = snapshot
        .as_ref()
        .and_then(|s| s.info.as_ref())
        .map_or(*MOTORS.end(), |info| info.axes.min(*MOTORS.end()));
    if snapshot.is_none() {
        ui.add(egui::Label::new(dim(t!("moco-motor-no-controller")).size(12.0)).wrap());
    }
    for number in *MOTORS.start()..=count {
        let config = snapshot.as_ref().and_then(|s| s.axes.get(&number));
        let named = config.and_then(|c| c.name.clone());
        let label = match &named {
            Some(name) => t!(
                "moco-motor-item-named",
                number = number,
                name = name.as_str()
            ),
            None => t!("moco-motor-item", number = number),
        };
        let taken = axes
            .iter()
            .any(|axis| axis.motor.is_some_and(|motor| motor.axis == number));
        let ready = config.is_none_or(|c| c.ready);
        let response = ui
            .add_enabled(!taken && ready, egui::Button::new(label))
            .on_disabled_hover_text(if taken {
                t!("moco-axis-added")
            } else {
                t!("moco-motor-not-ready")
            });
        if response.clicked() {
            let mut motor = Motor::new(number);
            // The controller's soft limits make the lane, where set.
            if let Some(config) = config.filter(|c| c.limited()) {
                let clamp = |steps: i64| (steps as f32).clamp(*STEPS.start(), *STEPS.end());
                motor.min = clamp(config.min);
                motor.max = clamp(config.max);
            }
            changes.push(Change::AddAxis(Axis {
                motor: Some(motor),
                ..Axis::new(
                    AxisKind::Motor,
                    named.unwrap_or_else(|| t!("moco-motor-name", number = number)),
                )
            }));
            ui.close();
        }
    }
}
