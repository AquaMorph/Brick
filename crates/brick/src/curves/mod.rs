//! The timing of a move between two keys, shared by Lighting and MOCO.
//! Time and progress run from 0 to 1 independently of the values at
//! either end. The lane shows the values, the editor can also show progress.

use crate::controls::{BUTTON_HEIGHT, Icon, ToolButton};
use crate::direct::{dim, section_title};
use crate::lane_timeline::LaneTimeline;
use crate::theme;
use brick_project::Fade;
use eframe::egui::{self, Align, Color32, Layout, Pos2, Rect, Sense, Stroke, Vec2};

mod graph;
mod plot;
use plot::Drag;
pub use plot::{Plot, paint_track};

const FADE_BUTTON_HEIGHT: f32 = 32.0;

#[derive(Default)]
pub struct Editor {
    collapsed: bool,
    progress: bool,
    drag: Option<Drag>,
}

/// Which of a selected key's two fades the editor shows: the one from the
/// key before into it, or the one from it to the key after (LT7).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Side {
    In,
    #[default]
    Out,
}

/// The side of a key whose fade shows: the one picked, or the other where
/// the key has only that one.
pub fn shown_side(picked: Side, into: bool, out: bool) -> Side {
    match picked {
        Side::In if !into && out => Side::Out,
        Side::Out if !out && into => Side::In,
        side => side,
    }
}

/// A fade's name, and what it does.
pub fn fade_label(fade: Fade) -> (String, String) {
    match fade {
        Fade::Smooth => (t!("lighting-fade-smooth"), t!("lighting-fade-smooth-hint")),
        Fade::Linear => (t!("lighting-fade-linear"), t!("lighting-fade-linear-hint")),
        Fade::Hold => (t!("lighting-fade-hold"), t!("lighting-fade-hold-hint")),
        Fade::SlowOut => (t!("slow-out"), t!("lighting-fade-slow-out-hint")),
        Fade::SlowIn => (t!("slow-in"), t!("lighting-fade-slow-in-hint")),
        Fade::Curve(_) => (t!("lighting-fade-curve"), t!("lighting-fade-curve-hint")),
    }
}

/// Both adjacent intervals are relative to the selected key. Falling
/// back at an endpoint leaves the user's choice for interior keys intact.
pub struct Sides<'a> {
    pub picked: &'a mut Side,
    pub into: bool,
    pub out: bool,
}

impl Sides<'_> {
    fn buttons(&mut self, ui: &mut egui::Ui) {
        let shown = shown_side(*self.picked, self.into, self.out);
        for (choice, available, name, hint, none) in [
            (
                Side::In,
                self.into,
                t!("lighting-fade-in"),
                t!("lighting-fade-in-hint"),
                t!("lighting-fade-in-none"),
            ),
            (
                Side::Out,
                self.out,
                t!("lighting-fade-out"),
                t!("lighting-fade-out-hint"),
                t!("lighting-fade-out-none"),
            ),
        ] {
            if ui
                .add_enabled(available, ToolButton::text(name).toggle(shown == choice))
                .on_hover_text(hint)
                .on_disabled_hover_text(none)
                .clicked()
            {
                *self.picked = choice;
            }
        }
    }
}

/// A preset replaces all selected fades. Reverse acts on each separately.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FadePick {
    To(Fade),
    Reverse,
}

impl FadePick {
    pub fn apply(self, fade: Fade) -> Fade {
        match self {
            Self::To(to) => to,
            Self::Reverse => fade.reversed(),
        }
    }
}

/// A button for each fade offered by name, drawing its curve, the one the
/// key has filled; a curve of the user's own fills none.
fn fade_buttons(ui: &mut egui::Ui, current: Option<Fade>) -> Option<FadePick> {
    let mut picked = None;
    let count = Fade::NAMED.len() as f32;
    let gap = 3.0;
    let width = ((ui.available_width() - gap * (count - 1.0)) / count).max(28.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for named in Fade::NAMED {
            let (rect, response) =
                ui.allocate_exact_size(Vec2::new(width, FADE_BUTTON_HEIGHT), Sense::click());
            let on = current == Some(named);
            let (fill, color) = if on {
                (theme::brick(), theme::on_brick())
            } else if response.hovered() {
                (ui.visuals().widgets.hovered.weak_bg_fill, theme::text())
            } else {
                (theme::background(), theme::text_dim())
            };
            let painter = ui.painter();
            painter.rect_filled(rect, 0.0, fill);
            painter.rect_stroke(
                rect,
                0.0,
                Stroke::new(1.0, theme::border()),
                egui::StrokeKind::Inside,
            );
            let room = Rect::from_center_size(rect.center(), Vec2::new(22.0, 18.0));
            Plot::rising(room).paint(painter, named, Stroke::new(1.6, color));
            let (name, hint) = fade_label(named);
            response.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), on, &name)
            });
            if response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(format!("{name}\n{hint}"))
                .clicked()
            {
                picked = Some(FadePick::To(named));
            }
        }
    });
    picked
}

/// The ordinate can be a percentage of the move, or the actual value.
/// Keeping its sign makes pulling a falling curve down speed up the move.
struct Scale {
    label: String,
    ends: [f32; 2],
    /// What follows a value: `%`, or nothing for a count such as steps.
    suffix: &'static str,
}

impl Scale {
    fn progress() -> Self {
        Self {
            label: t!("curve-progress"),
            ends: [0.0, 100.0],
            suffix: "%",
        }
    }

    fn at(&self, t: f32) -> f32 {
        egui::lerp(self.ends[0]..=self.ends[1], t)
    }
}

/// Only convert an edited coordinate back, preserving exact presets.
fn fields(ui: &mut egui::Ui, fade: &mut Fade, scale: &Scale) {
    let Some(mut ease) = fade.ease() else {
        ui.add(egui::Label::new(dim(t!("curve-hold-hint")).size(12.0)).wrap());
        return;
    };
    let width = (ui.available_width() - 50.0) / 2.0;
    let time = Scale {
        label: t!("curve-time"),
        ends: [0.0, 100.0],
        suffix: "%",
    };
    let axes = [&time, scale];
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.add_space(46.0);
        for axis in &axes {
            ui.add_sized([width, 15.0], egui::Label::new(dim(&axis.label).size(11.0)));
        }
    });
    for (name, handle) in [t!("curve-start"), t!("curve-end")]
        .iter()
        .zip(&mut ease.handles)
    {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.allocate_ui_with_layout(
                Vec2::new(42.0, 24.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.set_min_width(42.0);
                    ui.label(dim(name).size(12.0));
                },
            );
            for (axis, v) in axes.iter().zip(handle) {
                let [a, b] = axis.ends;
                let mut percent = axis.at(*v);
                let response = ui.add_sized(
                    [width, 24.0],
                    egui::DragValue::new(&mut percent)
                        .range(a.min(b)..=a.max(b))
                        .suffix(axis.suffix)
                        .speed((b - a).abs() / 400.0)
                        .max_decimals(if (b - a).abs() < 10.0 { 2 } else { 1 }),
                );
                if response.changed() {
                    *v = (percent - a) / (b - a);
                    changed = true;
                }
                response.on_hover_text(t!(
                    "curve-coordinate-hint",
                    handle = name.as_str(),
                    axis = axis.label.as_str()
                ));
            }
        });
    }
    if changed {
        *fade = Fade::from_ease(ease);
    }
}

fn preset_row(ui: &mut egui::Ui, current: Option<Fade>) -> Option<FadePick> {
    let mut reverse = false;
    ui.horizontal(|ui| {
        ui.set_min_height(BUTTON_HEIGHT);
        match current {
            Some(fade) => ui.label(fade_label(fade).0),
            None => ui
                .label(t!("curve-mixed"))
                .on_hover_text(t!("curve-mixed-hint")),
        };
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            reverse = ui
                .add_enabled(
                    current != Some(Fade::Hold),
                    ToolButton::text(t!("lighting-fade-reverse")),
                )
                .on_hover_text(t!("lighting-fade-reverse-hint"))
                .clicked();
        });
    });
    fade_buttons(ui, current).or(reverse.then_some(FadePick::Reverse))
}

/// A single interval can be scrubbed and shown in the lane's units.
/// A selection spans different intervals, so both axes use percentages.
pub enum Target<'a> {
    Interval {
        name: &'a str,
        frames: [u32; 2],
        sides: Option<Sides<'a>>,
        property: String,
        values: [f32; 2],
        /// What follows a value: `%`, or nothing for a count such as a
        /// motor's steps.
        suffix: &'static str,
        summary: &'a dyn Fn(f32) -> String,
        fade: Fade,
        locked: bool,
    },
    Selection {
        count: usize,
        fade: Fade,
        mixed: bool,
    },
    Empty {
        needs_keys: bool,
    },
}

impl Target<'_> {
    /// The active side and range stay in reach when the graph is folded.
    fn context(&mut self, ui: &mut egui::Ui, collapsed: bool) {
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            ui.label(section_title(&t!("curve-editor")));
            ui.separator();
            match self {
                Target::Interval {
                    name,
                    frames: [from, to],
                    sides,
                    locked,
                    ..
                } => {
                    if let Some(sides) = sides {
                        sides.buttons(ui);
                        ui.separator();
                    }
                    if *locked {
                        ui.add_enabled(
                            false,
                            ToolButton::icon(Icon::Locked, t!("lighting-locked")),
                        )
                        .on_disabled_hover_text(t!("lighting-locked"));
                    }
                    ui.add(
                        egui::Label::new(t!("lighting-fade-span", from = *from, to = *to))
                            .truncate(),
                    );
                    if ui.available_width() > 42.0 {
                        ui.separator();
                        ui.add(egui::Label::new(*name).truncate());
                    }
                }
                Target::Selection { count, .. } => {
                    ui.label(t!("lighting-keys-selected", count = *count));
                    ui.separator();
                    ui.add(egui::Label::new(dim(t!("lighting-fade-each"))).truncate());
                }
                Target::Empty { needs_keys } => {
                    if !collapsed {
                        let hint = if *needs_keys {
                            t!("curve-add-keys")
                        } else {
                            t!("curve-select")
                        };
                        ui.add(egui::Label::new(dim(hint)).truncate());
                    }
                }
            }
        });
    }
}

#[derive(Default)]
pub struct Response {
    pub seek: Option<u32>,
    pub edit: Option<FadePick>,
    hover: Option<(u32, f32)>,
}

impl Editor {
    pub fn fresh(&self) -> Self {
        Self {
            collapsed: self.collapsed,
            progress: self.progress,
            drag: None,
        }
    }

    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    pub fn end_drag(&mut self) -> bool {
        self.drag.take().is_some()
    }

    /// Keep a header at the bottom of the lanes in every state. The strip
    /// has its own panel ID so folding never overwrites the resized height.
    pub fn panel(
        &mut self,
        ui: &mut egui::Ui,
        mut target: Target<'_>,
        timeline: &mut LaneTimeline,
    ) -> Response {
        let open = !self.collapsed && !matches!(target, Target::Empty { .. });
        let panel = if open {
            let max = (ui.available_height() - 162.0).max(214.0);
            egui::Panel::bottom("curve_editor")
                .resizable(true)
                .default_size(260.0)
                .size_range(214.0..=max)
        } else {
            egui::Panel::bottom("curve_strip")
                .resizable(false)
                .exact_size(BUTTON_HEIGHT + 12.0)
        };
        panel
            .frame(
                egui::Frame::new()
                    .fill(theme::background())
                    .inner_margin(egui::Margin::symmetric(14, if open { 10 } else { 6 })),
            )
            .show(ui, |ui| {
                let area = ui.available_rect_before_wrap();
                ui.expand_to_include_rect(area);
                let bar = Rect::from_min_size(area.min, Vec2::new(area.width(), BUTTON_HEIGHT));
                let mut response = Response::default();
                if open {
                    let body =
                        Rect::from_min_max(Pos2::new(area.left(), bar.bottom() + 6.0), area.max);
                    // Keep the interval under the playhead still while editing.
                    if ui.rect_contains_pointer(body) && ui.input(|i| i.pointer.primary_pressed()) {
                        timeline.playing = None;
                    }
                    response = self.body(ui, body, &target, timeline.playhead + 1);
                }
                self.header(ui, bar, &mut target, response.hover);
                response
            })
            .inner
    }

    fn header(
        &mut self,
        ui: &mut egui::Ui,
        bar: Rect,
        target: &mut Target<'_>,
        hover: Option<(u32, f32)>,
    ) {
        // Register the strip first so the In/Out buttons on top of it
        // still work for someone editing directly in a lane.
        let restore = self.collapsed
            && ui
                .interact(bar, ui.make_persistent_id("restore_curves"), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked();
        let mut header = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(bar)
                .layout(Layout::right_to_left(Align::Center)),
        );
        let ui = &mut header;
        ui.spacing_mut().item_spacing.x = 4.0;
        if !self.collapsed && matches!(target, Target::Empty { .. }) {
            target.context(ui, false);
            return;
        }
        let button = if self.collapsed {
            ToolButton::icon_text(Icon::Expand, t!("curve-expand"))
        } else {
            ToolButton::icon_text(Icon::Collapse, t!("curve-collapse"))
        };
        let toggle = ui.add(button).clicked();
        ui.separator();
        if self.collapsed {
            let label = match target {
                Target::Interval { fade, .. }
                | Target::Selection {
                    fade, mixed: false, ..
                } => Some(fade_label(*fade).0),
                Target::Selection { .. } => Some(t!("curve-mixed")),
                Target::Empty { .. } => None,
            };
            if let Some(label) = label {
                ui.label(dim(label));
            }
        } else if let Target::Interval {
            values,
            property,
            summary,
            ..
        } = target
        {
            let changes = changes_value(*values);
            let progress = self.progress || !changes;
            if ui
                .add(ToolButton::text(t!("curve-progress")).toggle(progress))
                .on_hover_text(t!("curve-progress-hint"))
                .clicked()
            {
                self.progress = true;
            }
            if ui
                .add_enabled(
                    changes,
                    ToolButton::text(property.as_str()).toggle(!progress),
                )
                .on_hover_text(t!("curve-value-hint"))
                .on_disabled_hover_text(t!("curve-flat-hint"))
                .clicked()
            {
                self.progress = false;
            }
            if ui.available_width() > 550.0 {
                ui.add_space(10.0);
                if let Some((frame, position)) = hover {
                    ui.label(t!(
                        "curve-readout",
                        frame = frame,
                        value = summary(position)
                    ));
                } else {
                    ui.label(
                        dim(t!("curve-range", from = summary(0.0), to = summary(1.0))).size(12.0),
                    );
                }
            }
        }
        target.context(ui, self.collapsed);
        if restore || toggle {
            self.collapsed = !self.collapsed;
        }
    }

    fn body(
        &mut self,
        ui: &mut egui::Ui,
        body: Rect,
        target: &Target<'_>,
        playhead: usize,
    ) -> Response {
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(body));
        let (original, mixed, scale, interval) = match target {
            Target::Interval {
                values,
                property,
                suffix,
                frames,
                fade,
                locked,
                ..
            } => {
                if *locked {
                    ui.disable();
                }
                let scale = if self.progress || !changes_value(*values) {
                    Scale::progress()
                } else {
                    Scale {
                        label: property.clone(),
                        ends: *values,
                        suffix,
                    }
                };
                (*fade, false, scale, Some((*frames, playhead)))
            }
            Target::Selection { fade, mixed, .. } => (*fade, *mixed, Scale::progress(), None),
            Target::Empty { .. } => return Response::default(),
        };
        let split = (body.width() * 0.42).clamp(184.0, 204.0);
        let rail = Rect::from_min_size(body.min, Vec2::new(split, body.height()));
        let mut tools = ui.new_child(egui::UiBuilder::new().max_rect(rail));
        let picked = preset_row(&mut tools, (!mixed).then_some(original));
        let mut fade = picked.map_or(original, |pick| pick.apply(original));
        tools.add_space(8.0);
        fields(&mut tools, &mut fade, &scale);
        if tools.available_height() >= 28.0 && fade != Fade::Hold {
            tools.add_space(8.0);
            tools.label(dim(t!("curve-drag-hint")).size(11.5));
        }
        let graph = Rect::from_min_max(Pos2::new(rail.right() + 16.0, body.top()), body.max);
        let mut response = self.graph(&mut ui, graph, interval, &mut fade, &scale);
        response.edit = response
            .edit
            .or(picked)
            .or_else(|| (fade != original).then_some(FadePick::To(fade)));
        response
    }
}

fn changes_value([from, to]: [f32; 2]) -> bool {
    // Compare at the precision of the intensity control. Subtracting
    // stored floats can turn one tenth into slightly less than 0.1.
    (from * 10.0).round() != (to * 10.0).round()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_test::{click, named};

    #[test]
    fn a_single_intensity_step_keeps_the_value_view_available() {
        assert!(changes_value([70.0, 70.1]));
        assert!(changes_value([70.1, 70.0]));
        assert!(!changes_value([70.0, 70.0]));
    }

    #[test]
    fn the_strip_survives_deselection_and_restores_the_resized_graph() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut editor = Editor::default();
        let mut timeline = LaneTimeline::new(204.0);
        let mut side = Side::Out;
        let mut pass = |selected: bool, events| {
            let input = egui::RawInput {
                events,
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(540.0, 600.0))),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                let target = if selected {
                    Target::Interval {
                        name: "Fill",
                        sides: Some(Sides {
                            picked: &mut side,
                            into: true,
                            out: true,
                        }),
                        frames: [10, 20],
                        property: t!("lighting-intensity"),
                        values: [20.0, 60.0],
                        suffix: "%",
                        summary: &|t| format!("{t:.2}"),
                        fade: Fade::Linear,
                        locked: false,
                    }
                } else {
                    Target::Empty { needs_keys: false }
                };
                let response = editor.panel(ui, target, &mut timeline);
                assert!(response.edit.is_none() && response.seek.is_none());
            });
            output.textures_delta.clear();
            output
        };
        let output = pass(true, Vec::new());
        let graph = |output| named(&ctx, output, &t!("curve-graph")).rect;
        let initial = graph(&output);
        let top = named(&ctx, &output, &t!("curve-collapse"))
            .rect
            .center_top()
            - Vec2::new(0.0, 10.0);
        let end = top - Vec2::new(0.0, 48.0);
        let [hover, press, _] = click(top);
        pass(true, hover);
        pass(true, press);
        pass(true, vec![egui::Event::PointerMoved(end)]);
        pass(true, click(end)[2].clone());
        let output = pass(true, Vec::new());
        let resized = graph(&output);
        assert!(resized.height() > initial.height());
        for action in [
            t!("curve-progress"),
            t!("curve-collapse"),
            t!("lighting-fade-in"),
        ] {
            let output = pass(true, Vec::new());
            for events in click(named(&ctx, &output, &action).rect.center()) {
                pass(true, events);
            }
        }
        let empty = pass(false, Vec::new());
        let restore = named(&ctx, &empty, &t!("curve-expand"));
        // The empty space across the bar is also a restore target.
        for events in click(Pos2::new(230.0, restore.rect.center().y)) {
            pass(false, events);
        }
        let idle = pass(false, Vec::new());
        assert!(
            !crate::ui_test::drawn(&ctx, &idle)
                .iter()
                .any(|w| w.name == t!("curve-collapse") || w.name == t!("curve-expand"))
        );
        let output = pass(true, Vec::new());
        assert_eq!(graph(&output), resized);
        assert_eq!(named(&ctx, &output, &t!("curve-progress")).on, Some(true));
        assert_eq!(side, Side::In);
    }
}
