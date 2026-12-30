//! The Brick MOCO controllers on the MOCO tab: those found on the USB
//! serial ports, each known by its name (MC9); naming them, and editing,
//! keeping, and loading their settings (MC11); saying where their motors are
//! (MC20); and adding their motors as axes (MC10).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use brick_moco::protocol::{POSITIONS, config_requests, valid_name};
use brick_moco::{Controller, Link, SetupState, Snapshot, settings};
use eframe::egui::{Margin, Rect, Sense, Stroke};

use super::units::{PRESETS, convert};
use super::*;
use crate::controls::{segmented_with_hints, switch_sized};
use crate::file_dialog::{self, Pending};
use crate::number_field;
use crate::project_settings::{CARD_MARGIN, card, divider, primary, secondary, section};

/// The Controllers dialog's width.
const WIDTH: f32 = 756.0;

/// Room for the eleven rows and two titles in the taller motor column.
const PAGE_HEIGHT: f32 = 446.0;

/// Height of a row in a motor column.
const MOTOR_ROW: f32 = 32.0;

/// Width of the controller's name and jog time, beside Name It.
const CONTROLLER_FIELD_WIDTH: f32 = 220.0;

/// Width of a value in a motor's settings, leaving room for its unit.
const FIELD_WIDTH: f32 = 140.0;

/// Settings that are on or off, as `0` or `1` (MF13).
const SWITCHES: [&str; 3] = ["steplow", "reverse", "enhigh"];

/// Settings that may be left empty, as `-` (MF11, MF13).
const OPTIONAL: [&str; 5] = ["en", "unit", "name", "small", "large"];

/// How far a lane's buttons move a motor, in its unit (MC10, MF11).
const LANE_STEPS: [&str; 2] = ["small", "large"];

/// The settings that are words rather than numbers.
const TEXTS: [&str; 2] = ["unit", "name"];

/// The settings a calibration sends (MC12).
const CALIBRATED: [&str; 2] = ["unit", "scale"];

/// The drivers an axis may have (MF13).
const DRIVERS: [&str; 2] = ["stepdir", "none"];

/// What the Controllers toolbar button says: how many controllers are
/// connected, or that none is (MC9).
fn summary(rig: &Rig) -> String {
    let connected = rig.controllers().all().filter(|c| c.connected()).count();
    if connected == 0 {
        t!("moco-controllers-none")
    } else {
        t!("moco-controllers-count", count = connected)
    }
}

/// How a controller is, for its row in the dialog.
fn state(controller: &Controller, snapshot: &Snapshot) -> String {
    match (&snapshot.link, &snapshot.info) {
        (Link::Connected, Some(info)) => t!(
            "moco-controller-connected-detail",
            board = info.board.as_str(),
            firmware = info.firmware.as_str(),
            axes = info.axes,
            port = controller.port()
        ),
        (Link::Failed(why), _) => why.clone(),
        _ => t!("moco-controller-finding-detail", port = controller.port()),
    }
}

/// What was sent to the controller shown, until it is done.
#[derive(Debug, Clone, PartialEq)]
enum Sent {
    /// The settings changed.
    Apply,
    /// The settings changed, then saved on the board.
    Save,
    /// The scale measured for motor `axis`, `saved` on a board that can
    /// keep it (MC12).
    Calibration { axis: u8, saved: bool },
    /// The controller named `to`, from `from` when it had a name.
    Name { from: Option<String>, to: String },
}

/// Which settings the dialog shows: the controller's own, or an axis's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Page {
    Controller,
    Axis(u8),
}

/// The Controllers dialog, open (MC9, MC11).
pub(super) struct Dialog {
    port: Option<String>,
    page: Page,
    outgoing: Option<(Page, f64)>,
    frame: Vec<egui::epaint::ClippedShape>,
    previous: Vec<egui::epaint::ClippedShape>,
    motion: brick_ui::motion::TabMotion<Page>,
    name: String,
    /// Its settings as it had them when the draft was made.
    base: settings::Settings,
    draft: settings::Settings,
    measurements: BTreeMap<u8, Measurement>,
    /// The position entered for the motor shown, in steps, until it is set
    /// (MC20).
    position: Option<i64>,
    /// The Home entered for it, in steps, until it is set (MC22).
    home: Option<i64>,
    /// What was sent to it, until it is done.
    sent: Option<(u64, Sent)>,
    /// What the last action did, or why it failed.
    note: Option<Result<String, String>>,
    export: Option<Pending<PathBuf>>,
    import: Option<Pending<PathBuf>>,
}

/// What the dialog asks of the tab.
pub(super) enum DialogAction {
    Close,
    /// A controller's name changed, so the project's motors on it follow.
    Renamed {
        from: String,
        to: String,
    },
    /// Says where a motor is, in steps, without moving it (MC20).
    Place {
        port: String,
        number: u8,
        at: i64,
    },
}

impl Dialog {
    pub(super) fn new() -> Self {
        Self {
            port: None,
            page: Page::Controller,
            outgoing: None,
            frame: Vec::new(),
            previous: Vec::new(),
            motion: Default::default(),
            name: String::new(),
            base: settings::Settings::default(),
            draft: settings::Settings::default(),
            measurements: BTreeMap::new(),
            position: None,
            home: None,
            sent: None,
            note: None,
            export: None,
            import: None,
        }
    }

    /// Shows the controller on `port`, with its settings as it has them.
    fn pick(&mut self, port: String, snapshot: &Snapshot) {
        self.measurements.clear();
        self.position = None;
        self.home = None;
        self.port = Some(port);
        self.page = Page::Controller;
        self.outgoing = None;
        self.frame.clear();
        self.previous.clear();
        self.motion = Default::default();
        self.name = snapshot.controller.name.clone().unwrap_or_default();
        self.base = settings::Settings::of(snapshot);
        self.draft = self.base.clone();
        self.sent = None;
        self.note = None;
    }

    /// The dialog. `placing` is whether a motor's position can be set now.
    pub(super) fn show(
        &mut self,
        ctx: &egui::Context,
        rig: &mut Rig,
        ends: &mut Ends,
        placing: bool,
    ) -> Option<DialogAction> {
        let mut action = None;
        let frame = egui::Frame::window(&ctx.global_style()).inner_margin(Margin::same(22));
        let modal = egui::Modal::new(egui::Id::unique("moco_controllers"))
            .frame(frame)
            .show(ctx, |ui| {
                let empty = rig.controllers().all().next().is_none();
                ui.set_width(if empty { 460.0 } else { WIDTH });
                // Leave room for the frame even when the list needs to scroll.
                ui.set_max_height(ctx.content_rect().height() - 64.0);
                ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::new(1.0, theme::border());
                ui.horizontal(|ui| {
                    ui.set_min_height(30.0);
                    ui.label(
                        RichText::new(t!("moco-controllers-title"))
                            .size(17.0)
                            .strong(),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(secondary(&t!("moco-controller-look-again")))
                            .on_hover_text(t!("moco-controller-look-again-hint"))
                            .clicked()
                        {
                            rig.controllers_mut().look_again();
                        }
                        #[cfg(all(debug_assertions, unix, not(feature = "screenshots")))]
                        self.virtual_rig(ui, rig);
                    });
                });
                ui.add_space(10.0);
                egui::ScrollArea::vertical()
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        self.list(ui, rig);
                        if self.port.is_some() {
                            action = self.body(ui, rig, ends, placing);
                        } else {
                            ui.add_space(16.0);
                            ui.horizontal(|ui| {
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    action = self.done(ui);
                                });
                            });
                        }
                    });
            });
        if action.is_none() && modal.should_close() && self.sent.is_none() {
            action = Some(DialogAction::Close);
        }
        // Connecting, and settings being sent, show as they go.
        if rig.controllers().all().any(|c| !c.connected()) || self.sent.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        action
    }

    /// Adds or takes away the virtual rig, in development builds (MC13). The
    /// firmware's simulator does not build on Windows (MF17), and the
    /// website's screenshots show the program as it is released.
    #[cfg(all(debug_assertions, unix, not(feature = "screenshots")))]
    fn virtual_rig(&self, ui: &mut egui::Ui, rig: &mut Rig) {
        let controllers = rig.controllers_mut();
        let added = controllers.has_virtual_rig();
        let label = if added {
            t!("moco-virtual-rig-remove")
        } else {
            t!("moco-virtual-rig-add")
        };
        // Settings on their way to it would never be done.
        if ui
            .add_enabled(self.sent.is_none(), secondary(&label))
            .on_hover_text(t!("moco-virtual-rig-hint"))
            .on_disabled_hover_text(t!("moco-settings-sending"))
            .clicked()
        {
            controllers.set_virtual_rig(!added);
            ui.ctx().request_repaint();
        }
    }

    /// Kept open while settings are sent, so a name changed reaches the
    /// project's motors.
    fn done(&self, ui: &mut egui::Ui) -> Option<DialogAction> {
        ui.add_enabled(
            self.sent.is_none(),
            secondary(&t!("moco-controllers-close")),
        )
        .on_disabled_hover_text(t!("moco-settings-sending"))
        .clicked()
        .then_some(DialogAction::Close)
    }

    /// The controllers found, to pick one (MC9).
    fn list(&mut self, ui: &mut egui::Ui, rig: &mut Rig) {
        let mut picked = None;
        card(ui, |ui| {
            let mut first = true;
            for controller in rig.controllers().all() {
                if !first {
                    divider(ui);
                }
                first = false;
                let snapshot = controller.snapshot();
                let name = controller.name();
                let title = match &name {
                    Some(name) => name.clone(),
                    None if controller.connected() => t!("moco-controller-unnamed"),
                    None => controller.port().to_owned(),
                };
                let twice = name
                    .as_deref()
                    .is_some_and(|name| rig.controllers().count_named(name) > 1);
                let shown = self.port.as_deref() == Some(controller.port());
                let mut detail = state(controller, &snapshot);
                if twice {
                    detail = t!("moco-controller-twice-detail", detail = detail);
                }
                let response = ui
                    .horizontal(|ui| {
                        ui.set_min_size(Vec2::new(ui.available_width(), 40.0));
                        ui.allocate_ui(Vec2::new(152.0, 20.0), |ui| {
                            ui.set_width(152.0);
                            ui.add(egui::Label::new(RichText::new(&title).strong()).truncate());
                        });
                        ui.add(egui::Label::new(dim(detail).size(12.0)).wrap());
                    })
                    .response
                    .interact(Sense::click());
                response.widget_info(|| {
                    egui::WidgetInfo::selected(
                        egui::Role::RadioButton,
                        controller.connected(),
                        shown,
                        &title,
                    )
                });
                if shown || response.hovered() && controller.connected() {
                    let start = response.rect.min - Vec2::new(f32::from(CARD_MARGIN), 0.0);
                    let bar = Rect::from_min_size(start, Vec2::new(3.0, response.rect.height()));
                    ui.painter().rect_filled(
                        bar,
                        0.0,
                        if shown {
                            theme::brick()
                        } else {
                            theme::text_dim()
                        },
                    );
                }
                if response.clicked() && !shown && controller.connected() {
                    picked = Some((controller.port().to_owned(), snapshot));
                }
            }
            if first {
                ui.add_space(10.0);
                ui.add(egui::Label::new(dim(t!("moco-controllers-empty"))).wrap());
                ui.add_space(10.0);
            }
        });
        if let Some((port, snapshot)) = picked {
            self.pick(port, &snapshot);
        }
        // The first connected is shown until one is picked, and another
        // once the one shown is unplugged.
        let shown = self
            .port
            .as_deref()
            .and_then(|port| rig.controllers().on_port(port))
            .is_some_and(Controller::connected);
        if !shown {
            match rig.controllers().all().find(|c| c.connected()) {
                Some(controller) => {
                    let (port, snapshot) = (controller.port().to_owned(), controller.snapshot());
                    self.pick(port, &snapshot);
                }
                None => self.port = None,
            }
        }
    }

    /// The controller shown: its name, its settings, and the actions that
    /// send, keep, and load them (MC11).
    fn body(
        &mut self,
        ui: &mut egui::Ui,
        rig: &mut Rig,
        ends: &mut Ends,
        placing: bool,
    ) -> Option<DialogAction> {
        let port = self.port.clone()?;
        let snapshot = rig.controllers().on_port(&port)?.snapshot();
        if snapshot.link != Link::Connected {
            return None;
        }
        let action = self.follow(rig, &port, &snapshot);
        self.take_files(&snapshot);
        // Ends saved, which other edits in the draft leave out (MC17).
        if let Some(saved) = ends.take_saved(&port) {
            let number = saved.number().to_string();
            let draft = self.draft.axes.entry(number).or_default();
            draft.extend(saved.settings());
            self.note = Some(Ok(if saved.kept {
                t!("moco-settings-saved")
            } else {
                t!("moco-settings-applied")
            }));
        }

        let current = snapshot.controller.name.as_deref();
        ui.add_space(12.0);
        self.pages(ui, &snapshot);
        let mut placed = None;
        let layer = ui.layer_id();
        let start = ui.ctx().graphics_mut(|g| g.entry(layer).next_idx());
        let page = ui.push_id((&port, self.page), |ui| {
            ui.set_min_height(PAGE_HEIGHT);
            match self.page {
                Page::Controller => self.controller_fields(ui, rig, &port, &snapshot),
                Page::Axis(number) => {
                    let at = self.fields(ui, &snapshot, number, (rig, ends), &port, placing);
                    placed = at.map(|at| DialogAction::Place {
                        port: port.clone(),
                        number,
                        at,
                    });
                }
            }
        });
        if !ui.ctx().will_discard() {
            self.slide(ui, page.response.rect, start);
        }

        // Limits lifted to calibrate a motor's ends are never saved (MC17).
        let busy = self.sent.is_some() || ends.holds(&port);
        ui.add_space(12.0);
        let requests = self.draft.requests(&snapshot);
        let mut close = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if ui
                .add_enabled(!busy, secondary(&t!("moco-settings-import")))
                .on_hover_text(t!("moco-settings-import-hint"))
                .clicked()
            {
                let dialog = rfd::AsyncFileDialog::new()
                    .set_title(t!("moco-settings-import-title"))
                    .add_filter(t!("moco-settings-filter"), &[settings::EXTENSION]);
                self.import = Some(file_dialog::pick_file(ui.ctx(), dialog));
            }
            if ui
                .add(secondary(&t!("moco-settings-export")))
                .on_hover_text(t!("moco-settings-export-hint"))
                .clicked()
            {
                let file = format!(
                    "{}.{}",
                    current.unwrap_or(self.draft.board.as_str()),
                    settings::EXTENSION
                );
                let dialog = rfd::AsyncFileDialog::new()
                    .set_title(t!("moco-settings-export-title"))
                    .set_file_name(file)
                    .add_filter(t!("moco-settings-filter"), &[settings::EXTENSION]);
                self.export = Some(file_dialog::save_file(ui.ctx(), dialog));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                close = self.done(ui);
                ui.add_space(6.0);
                // Saving keeps every setting through a power cycle, those
                // changed before as well as these.
                if ui
                    .add_enabled(!busy, primary(&t!("moco-settings-save")))
                    .on_hover_text(t!("moco-settings-save-hint"))
                    .clicked()
                    && let Some(controller) = rig.controllers_mut().on_port_mut(&port)
                {
                    let mut requests = requests.clone();
                    requests.push("save".into());
                    self.sent = Some((controller.setup(requests), Sent::Save));
                    self.note = None;
                }
                if ui
                    .add_enabled(
                        !busy && !requests.is_empty(),
                        secondary(&t!("moco-settings-apply")),
                    )
                    .on_hover_text(t!("moco-settings-apply-hint"))
                    .on_disabled_hover_text(t!("moco-settings-unchanged"))
                    .clicked()
                    && let Some(controller) = rig.controllers_mut().on_port_mut(&port)
                {
                    self.sent = Some((controller.setup(requests.clone()), Sent::Apply));
                    self.note = None;
                }
                if ui
                    .add_enabled(
                        !busy && self.draft != self.base,
                        secondary(&t!("moco-settings-revert")),
                    )
                    .on_hover_text(t!("moco-settings-revert-hint"))
                    .clicked()
                {
                    self.draft = self.base.clone();
                    self.note = None;
                }
            });
        });
        let note = match (&self.sent, &self.note) {
            (Some(_), _) => Some(Ok(t!("moco-settings-sending"))),
            (None, Some(note)) => Some(note.clone()),
            (None, None) if !requests.is_empty() => Some(Ok(t!("moco-settings-changed"))),
            (None, None) => None,
        };
        ui.add_space(6.0);
        ui.scope(|ui| {
            // Reserve one line, with room to wrap longer messages.
            ui.set_min_height(16.0);
            if let Some(note) = note {
                let (text, color) = match note {
                    Ok(text) => (text, theme::text_dim()),
                    Err(text) => (text, theme::brick_hover()),
                };
                ui.add(egui::Label::new(RichText::new(text).size(12.0).color(color)).wrap());
            }
        });
        action.or(close).or(placed)
    }

    /// Follows what was sent, and takes the board's settings into the
    /// draft as they change, unless it was edited since.
    fn follow(&mut self, rig: &Rig, port: &str, snapshot: &Snapshot) -> Option<DialogAction> {
        let mut action = None;
        if let Some((id, sent)) = &self.sent {
            let state = rig
                .controllers()
                .on_port(port)
                .and_then(|c| c.setup_state(*id));
            match state {
                Some(SetupState::Running) => {}
                Some(SetupState::Done) => {
                    self.note = Some(Ok(match sent {
                        Sent::Apply | Sent::Calibration { saved: false, .. } => {
                            t!("moco-settings-applied")
                        }
                        Sent::Save | Sent::Calibration { saved: true, .. } => {
                            t!("moco-settings-saved")
                        }
                        Sent::Name { to, .. } => t!("moco-controller-renamed", name = to.as_str()),
                    }));
                    if let Sent::Name {
                        from: Some(from),
                        to,
                    } = sent
                    {
                        action = Some(DialogAction::Renamed {
                            from: from.clone(),
                            to: to.clone(),
                        });
                    }
                    // What it has now, as it read them again.
                    let mut has = settings::Settings::of(snapshot);
                    if let Sent::Calibration { axis, .. } = sent {
                        // Only the calibration was sent, so other edits
                        // stay in the draft.
                        let axis = axis.to_string();
                        if let Some(values) = has.axes.remove(&axis) {
                            let draft = self.draft.axes.entry(axis).or_default();
                            draft.extend(
                                values
                                    .into_iter()
                                    .filter(|(key, _)| CALIBRATED.contains(&key.as_str())),
                            );
                        }
                    } else {
                        self.draft = has;
                    }
                    self.sent = None;
                }
                Some(SetupState::Failed(why)) => {
                    self.note = Some(Err(why));
                    self.sent = None;
                }
                None => self.sent = None,
            }
        }
        let board = settings::Settings::of(snapshot);
        if board != self.base {
            if self.draft == self.base {
                self.draft = board.clone();
            }
            self.base = board;
        }
        action
    }

    /// Takes a file picked to load settings from or keep them in.
    fn take_files(&mut self, snapshot: &Snapshot) {
        if let Some(path) = file_dialog::take(&mut self.import) {
            match settings::Settings::read(&path) {
                Ok(loaded) => {
                    // Onto the settings the board has, for the axes it
                    // has; its name and board stay its own.
                    let mut draft = self.base.clone();
                    draft.controller.extend(
                        loaded
                            .controller
                            .into_iter()
                            .filter(|(key, _)| key != "name"),
                    );
                    for (axis, values) in loaded.axes {
                        if let Some(has) = draft.axes.get_mut(&axis) {
                            has.extend(values);
                        }
                    }
                    self.draft = draft;
                    let same = self.draft.requests(snapshot).is_empty();
                    self.note = Some(Ok(if same {
                        t!("moco-settings-imported-same", file = file_name(&path))
                    } else {
                        t!("moco-settings-imported", file = file_name(&path))
                    }));
                }
                Err(why) => self.note = Some(Err(why)),
            }
        }
        if let Some(mut path) = file_dialog::take(&mut self.export) {
            if path.extension().is_none() {
                path.set_extension(settings::EXTENSION);
            }
            self.note = Some(
                self.draft
                    .write(&path)
                    .map(|()| t!("moco-settings-exported", file = file_name(&path))),
            );
        }
    }

    // Keep layout stationary and slide the painted pages. A second click
    // takes the visible composite as its starting point, even mid-slide.
    fn slide(&mut self, ui: &mut egui::Ui, bounds: Rect, start: egui::layers::ShapeIdx) {
        let layer = ui.layer_id();
        let clip = bounds.intersect(ui.clip_rect());
        let origin = bounds.min.to_vec2();
        let translate = |x| egui::emath::TSTransform::from_translation(Vec2::new(x, 0.0));
        if let Some((previous, since)) = self.outgoing {
            let t = (ui.input(|i| i.time) - since) / 0.175;
            if t < 1.0 {
                let progress = egui::emath::easing::quadratic_in_out(t as f32);
                let direction = if self.page > previous { 1.0 } else { -1.0 };
                let distance = direction * (bounds.width() + 16.0);
                ui.interact(
                    bounds,
                    ui.scope_id().with("sliding"),
                    Sense::click_and_drag(),
                );
                ui.ctx().request_repaint();
                ui.ctx().graphics_mut(|g| {
                    let list = g.entry(layer);
                    for i in start.0..list.next_idx().0 {
                        list.mutate_shape(egui::layers::ShapeIdx(i), |s| {
                            s.transform(translate(distance * (1.0 - progress)));
                            s.clip_rect = s.clip_rect.intersect(clip);
                        });
                    }
                    for mut s in self.previous.iter().cloned() {
                        s.transform(egui::emath::TSTransform::from_translation(
                            origin - Vec2::new(distance * progress, 0.0),
                        ));
                        let rect = s.clip_rect.intersect(clip);
                        if rect.is_positive() {
                            list.add(rect, s.shape);
                        }
                    }
                });
            } else {
                self.outgoing = None;
                self.previous.clear();
            }
        }
        self.frame.clear();
        ui.ctx().graphics_mut(|g| {
            for mut s in g.entry(layer).all_entries().skip(start.0).cloned() {
                s.clip_rect = s.clip_rect.intersect(clip);
                if s.clip_rect.is_positive() {
                    s.transform(egui::emath::TSTransform::from_translation(-origin));
                    self.frame.push(s);
                }
            }
        });
    }

    /// The controller's own settings and each axis's, one page at a time.
    fn pages(&mut self, ui: &mut egui::Ui, snapshot: &Snapshot) {
        let mut pages = vec![(Page::Controller, t!("moco-settings-controller"))];
        for &number in snapshot.axes.keys() {
            pages.push((Page::Axis(number), t!("moco-motor-item", number = number)));
        }
        // Keep even eight motors on one line, with their names on hover.
        ui.scope(|ui| {
            // Keep the selected page distinct from the one under the pointer.
            ui.visuals_mut().widgets.hovered.weak_bg_fill = theme::brick().gamma_multiply(0.28);
            let previous = self.page;
            if segmented_with_hints(
                ui,
                ui.available_width(),
                &mut self.page,
                &pages,
                Some(&mut self.motion),
                |page| {
                    let Page::Axis(number) = page else {
                        return None;
                    };
                    let name = snapshot.axes.get(&number)?.name.as_deref()?;
                    Some(t!("moco-motor-item-named", number = number, name = name))
                },
            ) {
                self.position = None;
                self.home = None;
                self.previous = std::mem::take(&mut self.frame);
                self.outgoing = Some((previous, ui.input(|i| i.time)));
                ui.ctx()
                    .request_discard("refresh selected controller page accessibility state");
            }
        });
    }

    /// The name is saved separately from the settings draft (MC11).
    fn controller_fields(
        &mut self,
        ui: &mut egui::Ui,
        rig: &mut Rig,
        port: &str,
        snapshot: &Snapshot,
    ) {
        let current = &snapshot.controller.name;
        ui.add_space(16.0);
        card(ui, |ui| {
            let taken = ui
                .horizontal(|ui| {
                    ui.set_min_height(60.0);
                    controller_label(
                        ui,
                        &t!("moco-controller-name"),
                        &t!("moco-controllers-detail"),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut self.name)
                            .id(name_field())
                            .char_limit(15)
                            .hint_text(t!("moco-controller-name-placeholder"))
                            .margin(Margin::symmetric(8, 6))
                            .desired_width(CONTROLLER_FIELD_WIDTH),
                    )
                    .on_hover_text(t!("moco-controller-name-hint"));
                    let name = self.name.trim();
                    let valid = valid_name(name);
                    let changed = current.as_deref() != Some(name);
                    let taken = valid && changed && rig.controllers().count_named(name) > 0;
                    if ui
                        .add_enabled(
                            valid && changed && self.sent.is_none(),
                            secondary(&t!("moco-controller-rename")),
                        )
                        .on_hover_text(t!("moco-controller-rename-hint"))
                        .on_disabled_hover_text(if valid || !changed {
                            t!("moco-controller-rename-hint")
                        } else {
                            t!("moco-controller-name-invalid")
                        })
                        .clicked()
                        && let Some(controller) = rig.controllers_mut().on_port_mut(port)
                    {
                        let id =
                            controller.setup(vec![format!("config name={name}"), "save".into()]);
                        let to = name.to_owned();
                        let from = current.clone();
                        self.sent = Some((id, Sent::Name { from, to }));
                        self.note = None;
                    }
                    taken
                })
                .inner;
            if taken {
                let name = self.name.trim();
                ui.label(
                    RichText::new(t!("moco-controller-name-taken", name = name))
                        .size(12.0)
                        .color(theme::brick_hover()),
                );
                ui.add_space(6.0);
            }
            for (key, _) in &snapshot.controller.fields {
                if key != "name"
                    && let Some(value) = self.draft.controller.get_mut(key)
                {
                    divider(ui);
                    let (label, hint) = setting_label(key);
                    ui.horizontal(|ui| {
                        ui.set_min_height(60.0);
                        controller_label(ui, &label, &hint);
                        ui.add_enabled_ui(self.sent.is_none(), |ui| {
                            setting_field(ui, key, value, &label, &hint, CONTROLLER_FIELD_WIDTH);
                        });
                    });
                }
            }
        });
    }

    /// A motor's settings, grouped by what they do. A setting added in
    /// newer firmware still appears under its own key (MC11). Returns where
    /// the motor is said to be, once it is set (MC20).
    fn fields(
        &mut self,
        ui: &mut egui::Ui,
        snapshot: &Snapshot,
        number: u8,
        (rig, ends): (&mut Rig, &mut Ends),
        port: &str,
        placing: bool,
    ) -> Option<i64> {
        let config = snapshot.axes.get(&number)?;
        let at = snapshot.positions.get(&number).copied();
        let mut placed = None;
        let values = self.draft.axes.entry(number.to_string()).or_default();
        let mut keys: Vec<&str> = config.fields.iter().map(|(key, _)| key.as_str()).collect();
        let before = values.clone();
        ui.spacing_mut().item_spacing.x = 16.0;
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.add_enabled_ui(self.sent.is_none(), |ui| {
            ui.columns_const(|[left, right]| {
                let mut group = |ui: &mut egui::Ui, title, order: &[&str]| {
                    let found: Vec<_> = order
                        .iter()
                        .copied()
                        .filter(|key| keys.contains(key))
                        .collect();
                    keys.retain(|key| !order.contains(key));
                    setting_group(ui, title, &found, values);
                };
                group(
                    left,
                    t!("moco-settings-motion"),
                    &["speed", "accel", "backlash", "settle", "min", "max"],
                );
                group(
                    left,
                    t!("moco-settings-display"),
                    &["name", "unit", "scale", "small", "large"],
                );
                let measurement = self.measurements.entry(number).or_default();
                let supported = config.fields.iter().any(|(key, _)| key == "scale")
                    && config.fields.iter().any(|(key, _)| key == "unit");
                let finding = ends.is_of(port, number);
                if finding {
                    keys.retain(|key| {
                        !["driver", "step", "dir", "en"].contains(key) && !SWITCHES.contains(key)
                    });
                    ends.show(right, rig, snapshot, config);
                } else if supported && measurement.open {
                    keys.retain(|key| {
                        !["driver", "step", "dir", "en"].contains(key) && !SWITCHES.contains(key)
                    });
                    if let Some(controller) = rig.controllers_mut().on_port_mut(port) {
                        let moved = measurement.show(right, values, controller, snapshot, config);
                        // Sent at once, as a scale left in the draft shows
                        // and moves by the old one (MC12).
                        if std::mem::take(&mut measurement.used) {
                            let calibrated: Vec<_> = CALIBRATED
                                .iter()
                                .filter_map(|&key| Some((key.to_owned(), values.get(key)?.clone())))
                                .collect();
                            let mut requests = config_requests(Some(number), &calibrated);
                            let saved = snapshot.persistent_points;
                            if saved {
                                requests.push("save".into());
                            }
                            let sent = Sent::Calibration {
                                axis: number,
                                saved,
                            };
                            self.sent = Some((controller.setup(requests), sent));
                            self.note = None;
                        }
                        if moved {
                            rig.forget();
                        }
                    }
                } else {
                    group(
                        right,
                        t!("moco-settings-wiring"),
                        &[
                            "driver", "step", "dir", "en", "steplow", "reverse", "enhigh",
                        ],
                    );
                    // Not until limits lifted before are back.
                    let ready = config.ready && !ends.holds(port);
                    let position = (at.filter(|_| config.ready), &mut self.position, placing);
                    let home = HomeRow {
                        home: snapshot.home.get(&number).copied(),
                        entered: &mut self.home,
                        typed: snapshot.home_typed,
                        kept: snapshot.persistent_points,
                    };
                    match calibration(right, config, supported, ready, position, home) {
                        Some(Calibrate::Position(at)) => {
                            // A Home entered was measured from the old zero.
                            self.home = None;
                            placed = Some(at);
                        }
                        Some(Calibrate::Home(to)) => {
                            if let Some(controller) = rig.controllers().on_port(port) {
                                match to {
                                    Some(to) => controller.set_home_at([(number, to)].into()),
                                    None => controller.set_home(std::iter::once(number)),
                                }
                            }
                        }
                        Some(Calibrate::Scale) => {
                            *measurement = Measurement {
                                open: true,
                                ..Default::default()
                            };
                        }
                        Some(Calibrate::Ends) => ends.start(port, config),
                        None => {}
                    }
                }
            });
            setting_group(ui, t!("moco-settings-other"), &keys, values);
        });
        let values = &self.draft.axes[&number.to_string()];
        if values.get("unit") != before.get("unit") {
            self.note = unit_note(&before, values).map(Ok);
        }
        placed
    }
}

/// What of a motor to calibrate.
enum Calibrate {
    /// Its steps per unit (MC12).
    Scale,
    /// Where its travel begins and ends (MC17).
    Ends,
    /// Where it is now, in steps (MC20).
    Position(i64),
    /// Its Home, to a position in steps, or else to where it is now (MC22).
    Home(Option<i64>),
}

/// What is found by moving the motor rather than typed, as the controller
/// has it, each with a button to calibrate it: its scale when `scaled`, and
/// its ends while `ready`. `position` is where the motor is, the one entered,
/// and whether it can be set (MC20). `home` is its Home (MC22).
fn calibration(
    ui: &mut egui::Ui,
    config: &brick_moco::protocol::AxisConfig,
    scaled: bool,
    ready: bool,
    (at, entered, placing): (Option<i64>, &mut Option<i64>, bool),
    home: HomeRow,
) -> Option<Calibrate> {
    let unit = MotorUnit::of(config);
    let mut asked = None;
    section(ui, &t!("moco-settings-calibration"));
    card(ui, |ui| {
        if let Some(at) = position_row(ui, unit.as_ref(), at, entered, placing) {
            asked = Some(Calibrate::Position(at));
        }
        divider(ui);
        if let Some(to) = home.show(ui, unit.as_ref(), config, at, placing) {
            asked = Some(Calibrate::Home(to));
        }
        divider(ui);
        if scaled {
            let value = unit.as_ref().map(|unit| {
                let value = config.scale.to_string();
                t!(
                    "moco-calibrate-result",
                    value = value,
                    unit = unit.name.as_str()
                )
            });
            let value = value.unwrap_or_else(|| t!("moco-ends-unset"));
            let (name, hint) = (t!("moco-calibrate"), t!("moco-calibrate-hint"));
            if calibration_row(ui, &t!("moco-setting-scale"), &value, &name, hint, true) {
                asked = Some(Calibrate::Scale);
            }
            divider(ui);
        }
        let value = if config.limited() {
            let show = |at: i64| match &unit {
                Some(unit) => unit.number(at as f64),
                None => at.to_string(),
            };
            let steps = t!("moco-setting-steps");
            t!(
                "moco-ends-range",
                min = show(config.min),
                max = show(config.max),
                unit = unit.as_ref().map_or(steps, |unit| unit.name.clone())
            )
        } else {
            t!("moco-ends-unset")
        };
        let (name, hint) = (t!("moco-ends"), t!("moco-ends-hint"));
        if calibration_row(ui, &t!("moco-ends-row"), &value, &name, hint, ready) {
            asked = Some(Calibrate::Ends);
        }
    });
    asked
}

/// Where the motor is, in its unit or else in steps, to type or drag to where
/// it really is, and a button that sets it without moving it (MC20). Returns
/// the position once it is set.
fn position_row(
    ui: &mut egui::Ui,
    unit: Option<&MotorUnit>,
    at: Option<i64>,
    entered: &mut Option<i64>,
    placing: bool,
) -> Option<i64> {
    ui.horizontal(|ui| {
        ui.set_min_height(MOTOR_ROW);
        ui.spacing_mut().item_spacing.x = 8.0;
        let hint = t!("moco-position-hint");
        ui.allocate_ui(Vec2::new(124.0, 22.0), |ui| {
            ui.set_width(124.0);
            ui.add(egui::Label::new(t!("moco-motor-position")).truncate())
                .on_hover_text(&hint);
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().button_padding.y = 2.0;
            // Following the motor until another is entered.
            let to = entered.or(at).filter(|to| at.is_some_and(|at| at != *to));
            let enabled = placing && to.is_some();
            let button = secondary(&t!("moco-position-button")).min_size(Vec2::new(76.0, 26.0));
            let button = ui.add_enabled(enabled, button);
            button.widget_info(|| {
                let name = t!("moco-position-set-button");
                egui::WidgetInfo::labeled(egui::accesskit::Role::Button, enabled, name)
            });
            let set = button
                .on_hover_text(&hint)
                .on_disabled_hover_text(t!("moco-position-disabled"))
                .clicked();
            let Some(at) = at else {
                ui.label(dim("—"));
                return None;
            };
            let mut value = entered.unwrap_or(at);
            let shown = value as f64;
            // A hundredth of the unit for each point dragged.
            let speed = unit.map_or(1.0, |unit| (unit.scale / 100.0).max(0.25));
            let field = egui::DragValue::new(&mut value)
                .range(POSITIONS)
                .speed(speed);
            let field = match unit {
                Some(_) => MotorUnit::field(unit, shown, field),
                None => field.suffix(format!(" {}", t!("moco-setting-steps"))),
            };
            let size = Vec2::new(ui.available_width(), 23.0);
            let field = ui.add_sized(size, field);
            ui.ctx()
                .accesskit_node_builder(field.id, |node| node.set_label(t!("moco-motor-position")));
            if field.changed() {
                *entered = Some(value).filter(|value| *value != at);
            }
            field.on_hover_text(&hint);
            if set { entered.take() } else { None }
        })
        .inner
    })
    .inner
}

/// Where a motor's Home is, measured from zero (MC22).
struct HomeRow<'a> {
    home: Option<i64>,
    /// The one entered, until it is set.
    entered: &'a mut Option<i64>,
    /// Whether the controller can set it to a position entered.
    typed: bool,
    /// Whether the controller keeps it through a restart (MF19).
    kept: bool,
}

impl HomeRow<'_> {
    /// Its Home, in its unit or else in steps, to type or drag to another,
    /// and a button that sets it to the one entered or, with none entered, to
    /// where the motor is. Returns which, once it is clicked.
    fn show(
        self,
        ui: &mut egui::Ui,
        unit: Option<&MotorUnit>,
        config: &brick_moco::protocol::AxisConfig,
        at: Option<i64>,
        placing: bool,
    ) -> Option<Option<i64>> {
        let steps = t!("moco-setting-steps");
        let suffix = unit.map_or(steps.as_str(), |unit| unit.name.as_str());
        let show = |at: i64| match unit {
            Some(unit) => format!("{} {suffix}", unit.number(at as f64)),
            None => format!("{at} {suffix}"),
        };
        let hint = if !self.typed {
            t!("moco-home-older-hint")
        } else if self.kept {
            t!("moco-home-hint")
        } else {
            t!("moco-home-unkept-hint")
        };
        ui.horizontal(|ui| {
            ui.set_min_height(MOTOR_ROW);
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.allocate_ui(Vec2::new(124.0, 22.0), |ui| {
                ui.set_width(124.0);
                ui.add(egui::Label::new(t!("moco-home-row")).truncate())
                    .on_hover_text(&hint);
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().button_padding.y = 2.0;
                let entered = *self.entered;
                let reached = entered.is_none_or(|to| (config.min..=config.max).contains(&to));
                // Not to where it already is.
                let enabled =
                    placing && at.is_some() && reached && (entered.is_some() || at != self.home);
                let (label, name, does) = if entered.is_some() {
                    let does = t!("moco-home-set-hint");
                    (t!("moco-position-button"), t!("moco-set-home"), does)
                } else {
                    let does = t!("moco-lane-set-home-hint");
                    (t!("moco-home-here-button"), t!("moco-home-here"), does)
                };
                let button = secondary(&label).min_size(Vec2::new(76.0, 26.0));
                let button = ui.add_enabled(enabled, button);
                button.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::accesskit::Role::Button, enabled, &name)
                });
                let why = if !reached {
                    let exact = |at: i64| match unit {
                        Some(unit) => format!("{} {suffix}", unit.exact(at as f64)),
                        None => show(at),
                    };
                    let (min, max) = (exact(config.min), exact(config.max));
                    t!("moco-home-out-of-reach", min = min, max = max)
                } else if entered.is_some() {
                    t!("moco-home-moving")
                } else {
                    t!("moco-home-disabled")
                };
                let set = button
                    .on_hover_text(does)
                    .on_disabled_hover_text(why)
                    .clicked();
                if let (true, Some(at)) = (self.typed, at) {
                    let shown = entered.or(self.home);
                    // Entered from where the motor is while there is none.
                    let mut value = shown.unwrap_or(at);
                    let steps_shown = value as f64;
                    let speed = unit.map_or(1.0, |unit| (unit.scale / 100.0).max(0.25));
                    let field = egui::DragValue::new(&mut value)
                        .range(POSITIONS)
                        .speed(speed);
                    let field = if shown.is_none() {
                        field
                            .custom_formatter(|_, _| t!("moco-ends-unset"))
                            .custom_parser(move |text| match unit {
                                Some(unit) => unit.parse(text),
                                None => text.trim().replace('−', "-").parse().ok(),
                            })
                    } else if unit.is_some() {
                        MotorUnit::field(unit, steps_shown, field)
                    } else {
                        field.suffix(format!(" {steps}"))
                    };
                    let size = Vec2::new(ui.available_width(), 23.0);
                    let field = ui.add_sized(size, field);
                    ui.ctx().accesskit_node_builder(field.id, |node| {
                        node.set_label(t!("moco-home-row"));
                    });
                    if field.changed() {
                        *self.entered = Some(value).filter(|value| Some(*value) != self.home);
                    }
                    field.on_hover_text(&hint);
                } else {
                    let value = self.home.map_or_else(|| t!("moco-ends-unset"), show);
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.add(egui::Label::new(dim(&value)).truncate())
                            .on_hover_text(&hint);
                    });
                }
                set.then(|| self.entered.take())
            })
            .inner
        })
        .inner
    }
}

/// A row as tall as a setting's: what it is, what it is now, and a button
/// calibrating it, which `name` tells from the others. Returns whether it
/// was clicked.
fn calibration_row(
    ui: &mut egui::Ui,
    label: &str,
    value: &str,
    name: &str,
    hint: String,
    enabled: bool,
) -> bool {
    ui.horizontal(|ui| {
        ui.set_min_height(MOTOR_ROW);
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.allocate_ui(Vec2::new(124.0, 22.0), |ui| {
            ui.set_width(124.0);
            ui.add(egui::Label::new(label).truncate());
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().button_padding.y = 2.0;
            let button = secondary(&t!("moco-calibrate-button")).min_size(Vec2::new(76.0, 26.0));
            let button = ui.add_enabled(enabled, button);
            button.widget_info(|| {
                egui::WidgetInfo::labeled(egui::accesskit::Role::Button, enabled, name)
            });
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add(egui::Label::new(dim(value)).truncate());
            });
            button
                .on_hover_text(hint)
                .on_disabled_hover_text(t!("moco-ends-disabled"))
                .clicked()
        })
        .inner
    })
    .inner
}

/// Travel measured over a known motor move.
#[derive(Default)]
struct Measurement {
    steps: String,
    travel: String,
    open: bool,
    origin: Option<i64>,
    manual: bool,
    pending: Option<u64>,
    /// Whether the scale measured was just taken, to send it.
    used: bool,
}

impl Measurement {
    fn scale(&self) -> Option<String> {
        let steps = self.steps.trim().parse::<u64>().ok()?;
        let travel = self.travel.trim().parse::<f64>().ok()?;
        let scale = steps as f64 / travel;
        // Firmware reports scale to four decimal places (MF11).
        (0.0001..=1_000_000.0)
            .contains(&scale)
            .then(|| format!("{scale:.4}"))
    }

    fn show(
        &mut self,
        ui: &mut egui::Ui,
        values: &mut BTreeMap<String, String>,
        controller: &mut Controller,
        snapshot: &Snapshot,
        config: &brick_moco::protocol::AxisConfig,
    ) -> bool {
        use brick_moco::{MoveState, protocol::Motion};
        let mut moved = false;
        let axis = config.axis;
        let at = snapshot.positions.get(&axis).copied();
        if let Some(id) = self.pending
            && !matches!(
                controller.move_state(id),
                Some(MoveState::Waiting | MoveState::Running { .. })
            )
        {
            self.pending = None;
        }
        let idle = self.pending.is_none() && snapshot.motion == Motion::Idle;
        let ready = idle && config.ready && at.is_some();
        if !idle {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(30));
        }
        // Wait for the first idle position if opened during a move.
        if ready && !self.manual && self.origin.is_none() {
            self.origin = at;
        }
        if let (Some(start), Some(position)) = (self.origin, at) {
            self.steps = position.abs_diff(start).to_string();
        }
        let current = values.get("unit").cloned();
        let unit = current.as_deref().filter(|u| !u.is_empty() && *u != "-");
        section(ui, &t!("moco-calibrate"));
        card(ui, |ui| {
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width() - 100.0, 54.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.label(dim(t!("moco-calibrate-steps")).size(12.0));
                        ui.add_space(4.0);
                        if self.origin.is_some() {
                            ui.label(egui::RichText::new(&self.steps).size(16.0));
                        } else {
                            let field = ui.add(
                                egui::TextEdit::singleline(&mut self.steps)
                                    .desired_width(154.0)
                                    .margin(Margin::symmetric(8, 6)),
                            );
                            number_field::mark(&field);
                        }
                    },
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if !idle {
                        if ui.add(secondary(&t!("moco-stop-rig"))).clicked() {
                            controller.stop();
                        }
                    } else {
                        if ui
                            .add_enabled(ready, secondary(&t!("moco-count-reset")))
                            .clicked()
                        {
                            self.manual = false;
                            self.origin = at;
                            self.steps = "0".into();
                            self.travel.clear();
                        }
                    }
                });
            });
            ui.add_space(8.0);
            if self.origin.is_some() {
                ui.horizontal(|ui| {
                    ui.set_min_height(32.0);
                    ui.spacing_mut().item_spacing.x = 3.0;
                    let width = (ui.available_width() - 25.0) / 6.0;
                    for delta in [-1000, -100, -1, 1, 100, 1000] {
                        if delta == 1 {
                            ui.add_space(10.0);
                        }
                        let target = at
                            .and_then(|p| p.checked_add(delta))
                            .filter(|p| (config.min..=config.max).contains(p));
                        let button = egui::Button::new(format!("{delta:+}"))
                            .min_size(Vec2::new(width, 32.0));
                        if ui
                            .add_enabled(ready && target.is_some(), button)
                            .on_hover_text(t!(
                                "moco-nudge-hint",
                                steps = delta.unsigned_abs(),
                                at = format!("{delta:+}")
                            ))
                            .clicked()
                            && let Some(target) = target
                        {
                            self.pending =
                                Some(controller.move_to(BTreeMap::from([(axis, target)])));
                            self.travel.clear();
                            moved = true;
                            ui.ctx().request_repaint();
                        }
                    }
                });
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.set_min_height(24.0);
                ui.label(dim(t!("moco-calibrate-help")).size(12.0));
                if self.origin.is_some() {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add_enabled(
                                idle,
                                egui::Button::new(t!("moco-count-manual")).frame(false),
                            )
                            .clicked()
                        {
                            self.manual = true;
                            self.origin = None;
                        }
                    });
                }
            });
            ui.add_space(10.0);
            divider(ui);
            ui.horizontal(|ui| {
                ui.set_min_height(58.0);
                ui.label(t!("moco-calibrate-travel"));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.label(dim(unit.unwrap_or("—")));
                    let field = ui.add(
                        egui::TextEdit::singleline(&mut self.travel)
                            .id(travel_field())
                            .hint_text("0.00")
                            .desired_width(108.0)
                            .margin(Margin::symmetric(8, 6)),
                    );
                    number_field::mark(&field);
                });
            });
            divider(ui);
            let scale = self.scale();
            ui.horizontal(|ui| {
                ui.set_min_height(48.0);
                ui.label(dim(t!("moco-setting-scale")));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if let (Some(unit), Some(value)) = (unit, scale.as_deref()) {
                        let value = value.trim_end_matches('0').trim_end_matches('.');
                        ui.label(
                            egui::RichText::new(t!(
                                "moco-calibrate-result",
                                value = value,
                                unit = unit
                            ))
                            .strong()
                            .size(16.0),
                        );
                    } else {
                        ui.label(dim("—"));
                    }
                });
            });
            if unit.is_none() {
                ui.label(dim(t!("moco-calibrate-unit")));
            } else if scale.is_none() && !self.steps.is_empty() && !self.travel.is_empty() {
                ui.label(t!("moco-calibrate-invalid"));
            }
            ui.add_space(8.0);
            divider(ui);
            ui.add_space(12.0);
            ui.allocate_ui_with_layout(
                Vec2::new(ui.available_width(), 30.0),
                Layout::right_to_left(Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if ui
                        .add_enabled(
                            unit.is_some()
                                && scale.is_some()
                                && idle
                                && !moved
                                && (self.origin.is_none() || ready),
                            primary(&t!("moco-calibrate-use")),
                        )
                        .on_hover_text(t!("moco-calibrate-use-hint"))
                        .clicked()
                        && let Some(scale) = scale
                    {
                        self.origin = None;
                        values.insert("scale".into(), scale);
                        self.open = false;
                        self.used = true;
                    }
                    if ui
                        .add_enabled(idle, secondary(&t!("moco-calibrate-back")))
                        .clicked()
                    {
                        self.origin = None;
                        self.open = false;
                    }
                },
            );
            ui.add_space(12.0);
        });
        moved
    }
}

/// A controller setting has room to explain what it does below its label.
fn controller_label(ui: &mut egui::Ui, label: &str, hint: &str) {
    let width =
        ui.available_width() - CONTROLLER_FIELD_WIDTH - 90.0 - 2.0 * ui.spacing().item_spacing.x;
    let height = ui.text_style_height(&egui::TextStyle::Body) + 14.0 + ui.spacing().item_spacing.y;
    ui.allocate_ui_with_layout(
        Vec2::new(width, height),
        Layout::top_down(Align::Min),
        |ui| {
            ui.set_width(width);
            ui.label(label);
            ui.label(dim(hint).size(12.0));
        },
    );
}

fn setting_group(
    ui: &mut egui::Ui,
    title: String,
    keys: &[&str],
    values: &mut BTreeMap<String, String>,
) {
    if keys.is_empty() {
        return;
    }
    section(ui, &title);
    card(ui, |ui| {
        for (index, &key) in keys.iter().enumerate() {
            // The large step is in the small one's row.
            if !values.contains_key(key) || key == LANE_STEPS[1] {
                continue;
            }
            if index > 0 {
                divider(ui);
            }
            let steps = key == LANE_STEPS[0];
            let (label, hint) = if steps {
                (
                    t!("moco-setting-steps-row"),
                    t!("moco-setting-steps-row-hint"),
                )
            } else {
                setting_label(key)
            };
            ui.horizontal(|ui| {
                ui.set_min_height(MOTOR_ROW);
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.allocate_ui(Vec2::new(124.0, 22.0), |ui| {
                    ui.set_width(124.0);
                    ui.add(egui::Label::new(&label).truncate())
                        .on_hover_text(&hint);
                });
                ui.spacing_mut().interact_size.y = 23.0;
                if key == "unit" {
                    unit_field(ui, values, &label, &hint);
                } else if steps {
                    let width = (FIELD_WIDTH - ui.spacing().item_spacing.x) / 2.0;
                    for key in LANE_STEPS {
                        if let Some(value) = values.get_mut(key) {
                            let (label, hint) = setting_label(key);
                            setting_field(ui, key, value, &label, &hint, width);
                        }
                    }
                    let unit = values.get("unit").filter(|unit| *unit != "-");
                    let unit = unit.cloned().unwrap_or_else(|| t!("moco-setting-steps"));
                    ui.label(dim(unit).size(12.0));
                } else if let Some(value) = values.get_mut(key) {
                    setting_field(ui, key, value, &label, &hint, FIELD_WIDTH);
                }
            });
        }
    });
}

/// The unit, picked from those offered, or none, or typed for any other.
/// Steps per unit follows it where one unit converts to the other (MC11).
fn unit_field(ui: &mut egui::Ui, values: &mut BTreeMap<String, String>, label: &str, hint: &str) {
    let Some(unit) = values.get("unit").cloned() else {
        return;
    };
    let none = unit == "-" || unit.is_empty();
    let known = PRESETS.iter().any(|preset| preset.name == unit);
    let shown = if none {
        t!("moco-unit-none")
    } else {
        unit.clone()
    };
    let mut picked = None;
    let response = egui::ComboBox::from_id_salt("moco_setting_unit")
        .width(FIELD_WIDTH)
        .selected_text(&shown)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show_ui(ui, |ui| {
            if ui.selectable_label(none, t!("moco-unit-none")).clicked() {
                picked = Some("-".to_owned());
                ui.close();
            }
            for preset in &PRESETS {
                let title = t!("moco-unit-item", unit = preset.name, name = preset.title());
                if ui.selectable_label(unit == preset.name, title).clicked() {
                    picked = Some(preset.name.to_owned());
                    ui.close();
                }
            }
            ui.separator();
            ui.label(dim(t!("moco-unit-custom")).size(12.0));
            // Kept as it is typed, so the unit is not changed at each letter.
            let id = unit_text_field();
            let mut text = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_else(|| {
                if none || known {
                    String::new()
                } else {
                    unit.clone()
                }
            });
            // Outlined, as a menu's controls are not.
            let field = egui::Frame::new()
                .stroke(Stroke::new(1.0, theme::border()))
                .show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut text)
                            .id(id)
                            .char_limit(7)
                            .hint_text(t!("moco-unit-custom-placeholder"))
                            .margin(Margin::symmetric(8, 4))
                            .desired_width(FIELD_WIDTH - 16.0),
                    )
                })
                .inner
                .on_hover_text(t!("moco-unit-custom-hint"));
            if field.changed() {
                // Only what a name on the controller takes (MF11).
                text.retain(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
                ui.data_mut(|d| d.insert_temp(id, text.clone()));
            }
            if field.lost_focus() {
                ui.data_mut(|d| d.remove::<String>(id));
                let entered = ui.input(|i| i.key_pressed(egui::Key::Enter));
                if !text.is_empty() && !ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    // A unit clicked in the list is the one meant.
                    picked = picked.take().or(Some(text));
                }
                if entered {
                    ui.close();
                }
            }
        });
    if response.inner.is_none() {
        // Closed, what was typed and not used is let go of.
        ui.data_mut(|d| d.remove::<String>(unit_text_field()));
    }
    let response = response.response;
    response.widget_info(|| {
        let mut info = egui::WidgetInfo::labeled(egui::accesskit::Role::ComboBox, true, label);
        info.current_text_value = Some(shown.clone());
        info
    });
    response.on_hover_text(hint);
    if let Some(to) = picked.filter(|to| *to != unit) {
        if let Some(scale) = values.get_mut("scale")
            && let Some(converted) = convert(scale, &unit, &to)
        {
            *scale = converted;
        }
        // They stay as long, or suit the new unit when it measures something
        // else.
        for key in LANE_STEPS {
            if let Some(step) = values.get_mut(key) {
                *step = convert(step, &to, &unit).unwrap_or_else(|| "-".to_owned());
            }
        }
        values.insert("unit".into(), to);
    }
}

/// What to say once a motor's settings changed from `before` to another unit:
/// that its steps per unit did not follow, as it is then for the wrong unit.
/// One never set, at 1, is not.
fn unit_note(
    before: &BTreeMap<String, String>,
    values: &BTreeMap<String, String>,
) -> Option<String> {
    let unit = values.get("unit").filter(|unit| *unit != "-")?;
    let scale = values.get("scale")?;
    let set = scale.parse::<f64>().is_ok_and(|scale| scale != 1.0);
    let follows = convert(before.get("scale")?, before.get("unit")?, unit).is_some();
    (set && !follows).then(|| {
        t!(
            "moco-unit-unconverted",
            scale = scale.as_str(),
            unit = unit.as_str()
        )
    })
}

/// The field a unit not in the list is typed in.
pub(super) fn unit_text_field() -> egui::Id {
    egui::Id::unique("moco_unit_text")
}

/// The field the controller's name is typed in.
pub(super) fn name_field() -> egui::Id {
    egui::Id::unique("moco_controller_name")
}

/// The field the travel measured for a calibration is typed in (MC12).
pub(super) fn travel_field() -> egui::Id {
    egui::Id::unique("moco_calibration_travel")
}

/// A file's name, for a note.
fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// The control for one setting: a switch, the driver, or its value typed.
fn setting_field(
    ui: &mut egui::Ui,
    key: &str,
    value: &mut String,
    label: &str,
    hint: &str,
    width: f32,
) {
    if SWITCHES.contains(&key) {
        let on = value == "1";
        if switch_sized(ui, Vec2::new(38.0, 20.0), on, label.to_owned())
            .on_hover_text(hint)
            .clicked()
        {
            if on { "0" } else { "1" }.clone_into(value);
        }
    } else if key == "driver" {
        egui::ComboBox::from_id_salt("moco_setting_driver")
            .width(width)
            .selected_text(value.as_str())
            .show_ui(ui, |ui| {
                for driver in DRIVERS {
                    if ui.selectable_label(value == driver, driver).clicked() {
                        driver.clone_into(value);
                    }
                }
            })
            .response
            .on_hover_text(hint);
    } else {
        // None is `-` to the controller, and empty here.
        let optional = OPTIONAL.contains(&key);
        let mut text = if optional && value == "-" {
            String::new()
        } else {
            value.clone()
        };
        let response = ui
            .add(
                egui::TextEdit::singleline(&mut text)
                    .margin(Margin::symmetric(8, 4))
                    .hint_text(match key {
                        "small" => t!("moco-setting-small-short"),
                        "large" => t!("moco-setting-large-short"),
                        _ => String::new(),
                    })
                    .desired_width(width),
            )
            .on_hover_text(hint);
        if !TEXTS.contains(&key) {
            number_field::mark(&response);
        }
        let unit = match key {
            "speed" => Some(t!("moco-setting-speed-unit")),
            "accel" => Some(t!("moco-setting-accel-unit")),
            "min" | "max" | "backlash" => Some(t!("moco-setting-steps")),
            "jog" | "settle" => Some(t!("moco-setting-ms")),
            _ => None,
        };
        if let Some(unit) = unit {
            ui.label(dim(unit).size(12.0));
        }
        if response.changed() {
            // A value is one word (MF3).
            let text: String = text.split_whitespace().collect();
            *value = if optional && text.is_empty() {
                "-".to_owned()
            } else {
                text
            };
        }
    }
}

/// A setting's name and what it does, or its key for one this version of
/// Brick does not know (MF11, MF13).
fn setting_label(key: &str) -> (String, String) {
    match key {
        "jog" => (t!("moco-setting-jog"), t!("moco-setting-jog-hint")),
        "driver" => (t!("moco-setting-driver"), t!("moco-setting-driver-hint")),
        "step" => (t!("moco-setting-step"), t!("moco-setting-step-hint")),
        "dir" => (t!("moco-setting-dir"), t!("moco-setting-dir-hint")),
        "en" => (t!("moco-setting-en"), t!("moco-setting-en-hint")),
        "steplow" => (t!("moco-setting-steplow"), t!("moco-setting-steplow-hint")),
        "reverse" => (t!("moco-setting-reverse"), t!("moco-setting-reverse-hint")),
        "enhigh" => (t!("moco-setting-enhigh"), t!("moco-setting-enhigh-hint")),
        "speed" => (t!("moco-setting-speed"), t!("moco-setting-speed-hint")),
        "backlash" => (
            t!("moco-setting-backlash"),
            t!("moco-setting-backlash-hint"),
        ),
        "settle" => (t!("moco-setting-settle"), t!("moco-setting-settle-hint")),
        "accel" => (t!("moco-setting-accel"), t!("moco-setting-accel-hint")),
        "min" => (t!("moco-setting-min"), t!("moco-setting-min-hint")),
        "max" => (t!("moco-setting-max"), t!("moco-setting-max-hint")),
        "scale" => (t!("moco-setting-scale"), t!("moco-setting-scale-hint")),
        "unit" => (t!("moco-setting-unit"), t!("moco-setting-unit-hint")),
        "small" => (t!("moco-setting-small"), t!("moco-setting-small-hint")),
        "large" => (t!("moco-setting-large"), t!("moco-setting-large-hint")),
        "name" => (t!("moco-setting-name"), t!("moco-setting-name-hint")),
        _ => (key.to_owned(), t!("moco-setting-other-hint", key = key)),
    }
}

impl MocoTab {
    /// The Controllers button, which opens the dialog of those found, and
    /// says how many are connected (MC9).
    pub(super) fn controllers_button(&mut self, ui: &mut egui::Ui, rig: &Rig) {
        if ui
            .add(ToolButton::icon_text(Icon::MocoRig, summary(rig)))
            .on_hover_text(t!("moco-controllers-hint"))
            .clicked()
        {
            self.controllers = Some(Dialog::new());
        }
    }
}

/// Each connected controller's motors, under its name, each to add as an
/// axis unless one is already (MC10). A controller without a name is named
/// in the Controllers dialog first, as a motor is known by its controller's
/// name (MC9).
pub(super) fn add_motor_menu(
    ui: &mut egui::Ui,
    axes: &[Axis],
    rig: &Rig,
    changes: &mut Vec<Change>,
    tab: &mut MocoTab,
) {
    let connected: Vec<&Controller> = rig.controllers().all().filter(|c| c.connected()).collect();
    if connected.is_empty() {
        ui.add(egui::Label::new(dim(t!("moco-motor-no-controller")).size(12.0)).wrap());
    }
    let single = connected.len() == 1;
    for controller in connected {
        let Some(name) = controller.name() else {
            ui.add_enabled(
                false,
                egui::Button::new(t!("moco-controller-unnamed-on", port = controller.port())),
            )
            .on_disabled_hover_text(t!("moco-motor-unnamed"));
            continue;
        };
        if rig.controllers().count_named(&name) > 1 {
            ui.add_enabled(false, egui::Button::new(name.as_str()))
                .on_disabled_hover_text(t!("moco-error-controller-twice", name = name.as_str()));
            continue;
        }
        if single {
            ui.label(dim(&name));
            motor_items(ui, axes, &name, &controller.snapshot(), changes);
        } else {
            ui.menu_button(name.as_str(), |ui| {
                motor_items(ui, axes, &name, &controller.snapshot(), changes);
            });
        }
    }
    ui.separator();
    if ui.button(t!("moco-open-controllers")).clicked() {
        tab.controllers = Some(Dialog::new());
        ui.close();
    }
}

/// The motors of the controller named `name`.
fn motor_items(
    ui: &mut egui::Ui,
    axes: &[Axis],
    name: &str,
    snapshot: &Snapshot,
    changes: &mut Vec<Change>,
) {
    let count = snapshot
        .info
        .as_ref()
        .map_or(*MOTORS.end(), |info| info.axes.min(*MOTORS.end()));
    for number in *MOTORS.start()..=count {
        let config = snapshot.axes.get(&number);
        let named = config.and_then(|c| c.name.clone());
        let label = match &named {
            Some(axis) => t!(
                "moco-motor-item-named",
                number = number,
                name = axis.as_str()
            ),
            None => t!("moco-motor-item", number = number),
        };
        let mut motor = Motor::new(name, number);
        let taken = axes
            .iter()
            .any(|axis| axis.motor.as_ref().is_some_and(|m| m.same(&motor)));
        let ready = config.is_none_or(|c| c.ready);
        let response = ui
            .add_enabled(!taken && ready, egui::Button::new(label))
            .on_disabled_hover_text(if taken {
                t!("moco-axis-added")
            } else {
                t!("moco-motor-not-ready")
            });
        if response.clicked() {
            if let Some(lane) = config.and_then(reach::suited) {
                (motor.min, motor.max) = lane.into_inner();
            }
            changes.push(Change::AddAxis(Axis {
                motor: Some(motor),
                ..Axis::new(
                    AxisKind::Motor,
                    named.unwrap_or_else(|| t!("moco-motor-item", number = number)),
                )
            }));
            ui.close();
        }
    }
}

#[cfg(test)]
mod calibration_tests {
    use super::Measurement;

    #[test]
    fn measured_travel_respects_controller_precision_and_limits() {
        let scale = |steps: &str, travel: &str| {
            Measurement {
                steps: steps.into(),
                travel: travel.into(),
                ..Default::default()
            }
            .scale()
        };
        assert_eq!(scale(" 3200 ", "180").as_deref(), Some("17.7778"));
        assert_eq!(scale("500", "12.5").as_deref(), Some("40.0000"));
        assert_eq!(scale("1", "10000").as_deref(), Some("0.0001"));
        assert_eq!(scale("1000000", "1").as_deref(), Some("1000000.0000"));
        for (steps, travel) in [
            ("0", "1"),
            ("1.2", "1"),
            ("1", "0"),
            ("1", "-1"),
            ("1", "NaN"),
            ("1", "inf"),
            ("1", "10001"),
            ("1000001", "1"),
        ] {
            assert_eq!(scale(steps, travel), None);
        }
    }
}

#[cfg(test)]
mod unit_tests {
    use super::*;
    use crate::ui_test::{click, context, input, named, run};

    struct Field {
        ctx: egui::Context,
        values: BTreeMap<String, String>,
    }

    impl Field {
        fn new(unit: &str, scale: &str) -> Self {
            let values = [("unit", unit), ("scale", scale)];
            Self {
                ctx: context(),
                values: values.map(|(k, v)| (k.to_owned(), v.to_owned())).into(),
            }
        }

        fn pass(&mut self, events: Vec<egui::Event>) -> egui::FullOutput {
            let size = Vec2::new(500.0, 500.0);
            run(&self.ctx, input(size, events), |ui| {
                unit_field(ui, &mut self.values, "Unit", "");
            })
        }

        fn press(&mut self, name: &str) {
            self.pass(Vec::new());
            let output = self.pass(Vec::new());
            let at = named(&self.ctx, &output, name).rect.center();
            for events in click(at) {
                self.pass(events);
            }
            self.pass(Vec::new());
        }

        fn enter(&mut self, text: &str, end: egui::Key) {
            self.press("Unit");
            self.ctx.memory_mut(|m| m.request_focus(unit_text_field()));
            self.pass(Vec::new());
            self.pass(vec![egui::Event::Text(text.into())]);
            for pressed in [true, false] {
                self.pass(vec![egui::Event::Key {
                    key: end,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }]);
            }
            self.pass(Vec::new());
        }

        fn has(&self) -> (&str, &str) {
            (&self.values["unit"], &self.values["scale"])
        }
    }

    fn item(preset: &str) -> String {
        let preset = PRESETS.iter().find(|p| p.name == preset).unwrap();
        t!("moco-unit-item", unit = preset.name, name = preset.title())
    }

    #[test]
    fn a_unit_picked_takes_its_steps_with_it() {
        let mut field = Field::new("mm", "80");
        field.press("Unit");
        field.press(&item("in"));
        assert_eq!(field.has(), ("in", "2032"));
        let before = field.values.clone();
        field.press("Unit");
        field.press(&item("deg"));
        assert_eq!(field.has(), ("deg", "2032"));
        assert!(unit_note(&before, &field.values).is_some());
        field.press("Unit");
        field.press(&t!("moco-unit-none"));
        assert_eq!(field.has(), ("-", "2032"));
        assert!(unit_note(&before, &field.values).is_none());
    }

    /// MC11: a lane's steps stay as long in another unit, and are left to
    /// suit one they do not convert to.
    #[test]
    fn a_unit_picked_takes_the_lanes_steps_with_it() {
        let mut field = Field::new("mm", "80");
        field.values.insert("small".into(), "5".into());
        field.values.insert("large".into(), "-".into());
        field.press("Unit");
        field.press(&item("cm"));
        assert_eq!(field.has().0, "cm");
        assert_eq!(field.values["small"], "0.5");
        assert_eq!(field.values["large"], "-");
        field.press("Unit");
        field.press(&item("deg"));
        assert_eq!(field.has().0, "deg");
        assert_eq!(field.values["small"], "-");
    }

    #[test]
    fn another_unit_is_typed() {
        let mut field = Field::new("-", "1");
        field.enter("f t%", egui::Key::Escape);
        assert_eq!(field.has(), ("-", "1"));
        field.enter("f t%", egui::Key::Enter);
        assert_eq!(field.has(), ("ft", "1"));
        // Clicking away uses it as well.
        let mut field = Field::new("-", "1");
        field.press("Unit");
        field.ctx.memory_mut(|m| m.request_focus(unit_text_field()));
        field.pass(Vec::new());
        field.pass(vec![egui::Event::Text("um".into())]);
        for events in click(egui::pos2(450.0, 450.0)) {
            field.pass(events);
        }
        field.pass(Vec::new());
        assert_eq!(field.has(), ("um", "1"));
    }
}
