//! Focus peaking, zebra stripes and comparison processing for the viewer.
use super::*;
use crate::controls::{PICK_WIDTH, color_tile, rail_slider, switch_row};
use brick_image::monitor::{self, Aids};
use std::sync::{Arc, mpsc};

const MENU_WIDTH: f32 = 240.0;
const SENSITIVITY: u16 = 65;
const THRESHOLD: u16 = 95;
const COLORS: [[u8; 3]; 6] = [
    [255, 69, 58],
    [255, 214, 10],
    [0, 255, 90],
    [70, 211, 255],
    [255, 80, 206],
    [255, 255, 255],
];

/// Application-wide preferences shared by all scenes, shots and takes (CT18).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(crate) struct Monitor {
    /// Temporarily hide the selected aids without changing their settings.
    hidden: bool,
    peaking: bool,
    sensitivity: u16,
    color: [u8; 3],
    zebra: bool,
    percent: u16,
}

impl Default for Monitor {
    fn default() -> Self {
        Self {
            hidden: false,
            peaking: false,
            sensitivity: SENSITIVITY,
            color: COLORS[2],
            zebra: false,
            percent: THRESHOLD,
        }
    }
}

impl Monitor {
    pub fn clamped(mut self) -> Self {
        self.sensitivity = self.sensitivity.clamp(1, 100);
        self.percent = self.percent.clamp(50, 100);
        self.hidden &= self.peaking || self.zebra;
        self
    }

    pub fn menu(&mut self, ui: &mut egui::Ui, picking: &mut bool) {
        let configured = self.peaking || self.zebra;
        let on = self.aids().is_some();
        let (label, arrow) = ui
            .scope(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let icon = if on { Icon::Eye } else { Icon::EyeClosed };
                let label = ui.add(ToolButton::icon_text(icon, t!("cine-monitor")).toggle(on));
                let arrow = ui
                    .add(
                        ToolButton::icon(Icon::Collapse, t!("cine-monitor-hint"))
                            .min_width(PICK_WIDTH)
                            .toggle(on),
                    )
                    .on_hover_text(t!("cine-monitor-hint"));
                (label, arrow)
            })
            .inner;
        let anchor = label.rect.union(arrow.rect);
        // With no aids selected, either half opens the menu to choose one.
        let trigger = if configured {
            if label.on_hover_text(t!("cine-monitor-toggle")).clicked() {
                self.hidden = !self.hidden;
            }
            arrow
        } else {
            arrow.union(label.on_hover_text(t!("cine-monitor-hint")))
        };
        let popup = egui::Popup::menu(&trigger)
            .anchor(anchor)
            .width(MENU_WIDTH)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| self.options(ui, picking));
        if !self.peaking && !self.zebra {
            self.hidden = false;
        }
        if popup.is_none() {
            *picking = false;
        }
    }

    fn options(&mut self, ui: &mut egui::Ui, picking: &mut bool) {
        ui.set_width(MENU_WIDTH);
        ui.spacing_mut().item_spacing.y = 2.0;
        if switch_row(ui, t!("cine-peaking"), self.peaking, theme::text())
            .on_hover_text(t!("cine-peaking-hint"))
            .clicked()
        {
            self.peaking = !self.peaking;
            *picking = false;
        }
        ui.add_enabled_ui(self.peaking, |ui| {
            level(
                ui,
                t!("cine-sensitivity"),
                &mut self.sensitivity,
                1..=100,
                SENSITIVITY,
                "",
            );
            ui.add_space(4.0);
            self.colors(ui, picking);
        });
        ui.add_space(6.0);
        ui.separator();
        if switch_row(ui, t!("cine-zebras"), self.zebra, theme::text())
            .on_hover_text(t!("cine-zebras-hint"))
            .clicked()
        {
            self.zebra = !self.zebra;
        }
        ui.add_enabled_ui(self.zebra, |ui| {
            level(
                ui,
                t!("cine-threshold"),
                &mut self.percent,
                50..=100,
                THRESHOLD,
                "%",
            );
        });
    }

    fn colors(&mut self, ui: &mut egui::Ui, picking: &mut bool) {
        ui.horizontal(|ui| {
            let gap = 2.0;
            ui.spacing_mut().item_spacing.x = gap;
            let width = (ui.available_width() + gap) / (COLORS.len() + 1) as f32 - gap;
            for rgb in COLORS {
                let [r, g, b] = rgb;
                let name = t!("cine-peak-color", hex = format!("#{r:02X}{g:02X}{b:02X}"));
                let color = Color32::from_rgb(r, g, b);
                if color_tile(
                    ui,
                    width,
                    !*picking && self.color == rgb,
                    &name,
                    Some(color),
                )
                .on_hover_text(name)
                .clicked()
                {
                    self.color = rgb;
                    *picking = false;
                }
            }
            let name = t!("cine-custom-color");
            let [r, g, b] = self.color;
            let custom = !COLORS.contains(&self.color);
            let chip = custom.then_some(Color32::from_rgb(r, g, b));
            if color_tile(ui, width, custom || *picking, &name, chip)
                .on_hover_text(name)
                .clicked()
            {
                *picking = !*picking;
            }
        });
        if *picking {
            ui.add_space(4.0);
            let labels = [
                t!("lighting-channel-red"),
                t!("lighting-channel-green"),
                t!("lighting-channel-blue"),
            ];
            for (channel, label) in labels.into_iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.allocate_ui_with_layout(
                        Vec2::new(46.0, ROW_HEIGHT),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.set_min_width(46.0);
                            ui.add(egui::Label::new(dim(&label)).truncate());
                        },
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let field = ui.add_sized(
                            [38.0, ROW_HEIGHT],
                            egui::DragValue::new(&mut self.color[channel]).range(0..=255),
                        );
                        let rgb = self.color;
                        let slider = egui::Slider::new(&mut self.color[channel], 0..=255);
                        let response = rail_slider(ui, slider, move |share| {
                            let mut color = rgb;
                            color[channel] = (share * 255.0).round() as u8;
                            Color32::from_rgb(color[0], color[1], color[2])
                        });
                        for id in [field.id, response.id] {
                            ui.ctx()
                                .accesskit_node_builder(id, |node| node.set_label(label.clone()));
                        }
                    });
                });
            }
        }
    }

    pub fn aids(self) -> Option<Aids> {
        (!self.hidden && (self.peaking || self.zebra)).then_some(Aids {
            peaking: self
                .peaking
                .then_some(((101 - self.sensitivity) * 2, self.color)),
            zebra: self
                .zebra
                .then_some((self.percent * 255).div_ceil(100) as u8),
        })
    }
}

/// Match the camera controls: name and readout above a full-width rail.
fn level(
    ui: &mut egui::Ui,
    label: String,
    value: &mut u16,
    range: RangeInclusive<u16>,
    default: u16,
    suffix: &str,
) {
    setting_line(ui, &label, |ui, _| {
        ui.label(format!("{value}{suffix}"));
    });
    theme::slider_rail(ui);
    ui.spacing_mut().slider_width = ui.available_width();
    let slider = egui::Slider::new(value, range)
        .show_value(false)
        .trailing_fill(true);
    let response = ui.add(slider).interact(Sense::click());
    ui.ctx()
        .accesskit_node_builder(response.id, |node| node.set_label(label));
    if response
        .on_hover_text(t!(
            "cine-monitor-reset",
            value = format!("{default}{suffix}")
        ))
        .double_clicked()
    {
        *value = default;
    }
}

#[derive(Clone)]
pub(super) enum Pixels {
    Live(Arc<crate::camera::Frame>),
    Test(Arc<egui::ColorImage>),
}

impl Pixels {
    fn same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Live(a), Self::Live(b)) => Arc::ptr_eq(a, b),
            (Self::Test(a), Self::Test(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }
    fn image(&self) -> egui::ColorImage {
        match self {
            Self::Live(f) => egui::ColorImage::from_rgba_unmultiplied(
                [f.width as usize, f.height as usize],
                &f.rgba,
            ),
            Self::Test(image) => (**image).clone(),
        }
    }
}

#[derive(Clone)]
pub(super) enum Effect {
    Mark(Aids),
    Difference(Arc<egui::ColorImage>),
}

impl Effect {
    fn same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Mark(a), Self::Mark(b)) => a == b,
            (Self::Difference(a), Self::Difference(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }
}

/// A single outstanding job per pane. Never queue old live frames behind a slow one.
#[derive(Default)]
pub(super) struct Processor {
    pending: Option<mpsc::Receiver<(Pixels, Effect, egui::ColorImage)>>,
    ready: Option<(Pixels, Effect, egui::TextureHandle)>,
}

impl Processor {
    pub fn texture(
        &mut self,
        ctx: &egui::Context,
        pixels: Pixels,
        effect: Effect,
    ) -> Option<egui::TextureHandle> {
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok((input, kind, image)) => {
                    self.ready = Some((
                        input,
                        kind,
                        ctx.load_texture("monitor", image, egui::TextureOptions::LINEAR),
                    ));
                    self.pending = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => self.pending = None,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        let mut previous = None;
        if let Some((last, kind, texture)) = &self.ready
            && effect.same(kind)
        {
            if pixels.same(last) {
                return Some(texture.clone());
            }
            if let (Pixels::Live(a), Pixels::Live(b)) = (&pixels, last)
                && (a.width, a.height) == (b.width, b.height)
            {
                previous = Some(texture.clone());
            }
        }
        if self.pending.is_none() {
            let (tx, rx) = mpsc::channel();
            self.pending = Some(rx);
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let mut image = pixels.image();
                let size = image.resolution();
                match &effect {
                    Effect::Mark(aids) => monitor::mark(image.as_raw_mut(), size[0], *aids),
                    Effect::Difference(a) => {
                        monitor::difference(image.as_raw_mut(), size, a.as_raw(), a.resolution());
                    }
                }
                let _ = tx.send((pixels, effect, image));
                ctx.request_repaint();
            });
        }
        previous
    }
}
