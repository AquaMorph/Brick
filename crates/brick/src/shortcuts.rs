//! Help > Keyboard Shortcuts (F13): every command with its shortcuts as the
//! user set them (K3, K5), drawn as keys, grouped by where they work, with a
//! list of the groups to jump between, a search, and the shortcuts found by
//! pressing them.

use std::sync::Arc;

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Event, FontId, Key, Margin, Modifiers, Pos2, Rect,
    Role, Sense, Stroke, StrokeKind, Vec2, WidgetInfo,
    text::{LayoutJob, TextFormat, TextWrapping},
};

use crate::app::Tab;
use crate::firmware_keys;
use crate::keymap::{self, Command, Group, Keymap, Shortcut, is_modifier};
use crate::project_settings::{CARD_MARGIN, primary, secondary};
use crate::theme;

const SIDEBAR_WIDTH: f32 = 184.0;
/// Space between the list of groups and the shortcuts.
const SIDEBAR_GAP: f32 = 24.0;
/// Width of the list of shortcuts, its scroll bar included.
const LIST_WIDTH: f32 = 580.0;
/// Height of the list of shortcuts, which scrolls when it is taller.
const LIST_HEIGHT: f32 = 540.0;
/// Room the dialog leaves above and below itself, so it fits the window.
const WINDOW_MARGIN: f32 = 230.0;
const SEARCH_WIDTH: f32 = 250.0;
const GROUP_HEIGHT: f32 = 32.0;
const ROW_HEIGHT: f32 = 36.0;
/// Least space between a command's name and its keys.
const NAME_GAP: f32 = 16.0;
/// Height of a key, its lip included.
const CAP_HEIGHT: f32 = 22.0;
/// How far a key stands above its lip, and sinks when it is pressed.
const CAP_LIP: f32 = 2.0;
/// Width of the narrowest key, square for a letter.
const CAP_MIN_WIDTH: f32 = 22.0;
/// Width of the space bar, wider than the other keys as it is on a keyboard.
const SPACE_WIDTH: f32 = 56.0;
/// Space either side of a key's name.
const CAP_PADDING: f32 = 7.0;
const CAP_GAP: f32 = 4.0;
/// Space either side of the "or" between a command's shortcuts.
const OR_GAP: f32 = 8.0;
/// Seconds the rows of a shortcut found by pressing it glow for.
const GLOW: f64 = 1.6;
/// Seconds a key found by pressing it takes to go down, and again to come
/// back up.
const PRESS: f64 = 0.12;
/// How far down the list, as a share of its height, a group's heading can be
/// and still be the group shown.
const SPY_LINE: f32 = 0.3;

/// What the user asked of the dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Still open.
    Open,
    Close,
    /// Close, and change the shortcuts in Settings (K3), searching for what
    /// was searched for here.
    Change(String),
}

/// A shortcut pressed to find the commands it runs.
#[derive(Debug, Clone)]
struct Found {
    shortcut: Shortcut,
    commands: Vec<Command>,
    /// When it was pressed, in egui's time.
    at: f64,
}

/// Where the list is to scroll to on the next frame it is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Jump {
    /// A group's heading, gliding there or at once.
    Group(Group, bool),
    /// A command's row, gliding there.
    Command(Command),
    /// The top of the list, at once.
    Top,
}

/// The Keyboard Shortcuts dialog (F13).
#[derive(Debug, Clone)]
pub struct ShortcutsDialog {
    /// The group of the tab shown when the dialog opened, if it has one.
    here: Option<Group>,
    /// What the list is narrowed to, by command name or keys.
    search: String,
    /// The shortcut last pressed.
    found: Option<Found>,
    jump: Option<Jump>,
    /// The group last picked from the list at the left, marked there until
    /// the list is scrolled by hand.
    picked: Option<Group>,
    /// The group whose heading is at the top of the list.
    shown: Option<Group>,
    /// Whether the dialog is yet to be drawn.
    opening: bool,
}

impl ShortcutsDialog {
    /// Opens at the shortcuts of `tab`, the tab shown, or at the top when
    /// no project is open.
    pub fn new(tab: Option<Tab>) -> Self {
        let here = tab.and_then(group_of);
        Self {
            here,
            search: String::new(),
            found: None,
            jump: here.map(|group| Jump::Group(group, false)),
            picked: None,
            shown: None,
            opening: true,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Outcome {
        let search_id = egui::Id::unique("shortcuts_search");
        if std::mem::take(&mut self.opening) {
            // Each time it opens, keys find shortcuts rather than search,
            // whatever the search was left with last time.
            ctx.memory_mut(|m| m.surrender_focus(search_id));
        }
        self.read_keys(ctx, search_id);
        let keymap = keymap::current(ctx);
        let mut outcome = Outcome::Open;
        let frame = egui::Frame::window(&ctx.global_style()).inner_margin(Margin::same(22));
        let modal = egui::Modal::new(egui::Id::unique("shortcuts_dialog"))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width(SIDEBAR_WIDTH + SIDEBAR_GAP + LIST_WIDTH);
                ui.spacing_mut().item_spacing.y = 0.0;
                self.header(ui, search_id);
                ui.add_space(14.0);
                ui.separator();
                ui.add_space(12.0);

                let rows = Rows::new(ui.ctx(), &keymap, &self.search);
                let height =
                    (ui.ctx().content_rect().height() - WINDOW_MARGIN).clamp(220.0, LIST_HEIGHT);
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    self.sidebar(ui, &rows);
                    ui.add_space(SIDEBAR_GAP);
                    self.list(ui, &rows, height);
                });

                ui.add_space(16.0);
                ui.separator();
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    let change =
                        secondary(&t!("shortcuts-change")).min_size(Vec2::new(150.0, 30.0));
                    if ui
                        .add(change)
                        .on_hover_text(t!("shortcuts-change-tooltip"))
                        .clicked()
                    {
                        outcome = Outcome::Change(self.search.trim().to_owned());
                    }
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        if ui.add(primary(&t!("close"))).clicked() {
                            outcome = Outcome::Close;
                        }
                    });
                });
            });
        if outcome == Outcome::Open && modal.should_close() {
            outcome = Outcome::Close;
        }
        outcome
    }

    /// Takes the keys pressed before the dialog is drawn. While the search
    /// has focus they type, and Escape clears it, then leaves it. Otherwise a
    /// shortcut pressed is found in the list, and Ctrl+F (Cmd+F on macOS)
    /// starts a search.
    fn read_keys(&mut self, ctx: &egui::Context, search_id: egui::Id) {
        let searching = ctx.memory(|m| m.has_focus(search_id));
        if searching {
            ctx.input_mut(|i| firmware_keys::take_unused(i, true));
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                if self.search.is_empty() {
                    ctx.memory_mut(|m| m.surrender_focus(search_id));
                } else {
                    self.search.clear();
                    self.jump = Some(Jump::Top);
                }
            }
            return;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::F)) {
            ctx.memory_mut(|m| m.request_focus(search_id));
            return;
        }
        let keymap = keymap::current(ctx);
        // A button moved to with Tab is pressed with Enter or Space.
        let button_focused = ctx.memory(|m| m.focused().is_some());
        let found = ctx.input_mut(|input| {
            let held: Vec<Key> = input
                .keys_down
                .iter()
                .copied()
                .filter(|key| !is_modifier(*key))
                .collect();
            let mut found = None;
            input.events.retain(|event| {
                let Event::Key {
                    key,
                    physical_key,
                    pressed: true,
                    repeat,
                    modifiers,
                } = event
                else {
                    return true;
                };
                // Escape closes the dialog, and the modifiers wait for a key.
                if *key == Key::Escape || is_modifier(*key) {
                    return true;
                }
                if button_focused && modifiers.is_none() && matches!(key, Key::Enter | Key::Space) {
                    return true;
                }
                if *repeat {
                    return false;
                }
                let pressed = press(&keymap, *key, *physical_key, *modifiers, &held);
                // Tab still moves between the buttons unless it runs
                // something.
                if *key == Key::Tab && pressed.1.is_empty() {
                    return true;
                }
                found = Some(pressed);
                false
            });
            found
        });
        if let Some((shortcut, commands)) = found {
            self.jump = commands.first().copied().map(Jump::Command);
            self.picked = None;
            self.found = Some(Found {
                shortcut,
                commands,
                at: ctx.input(|i| i.time),
            });
        }
    }

    /// The title, under it what is pressed or how to find a shortcut, and
    /// the search at the right.
    fn header(&mut self, ui: &mut egui::Ui, search_id: egui::Id) {
        let width = ui.available_width();
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.allocate_ui_with_layout(
                Vec2::new(width - SEARCH_WIDTH, 52.0),
                egui::Layout::top_down(Align::Min),
                |ui| {
                    ui.set_min_width(width - SEARCH_WIDTH);
                    ui.label(
                        egui::RichText::new(t!("menu-keyboard-shortcuts"))
                            .size(17.0)
                            .strong(),
                    );
                    ui.add_space(8.0);
                    self.echo(ui, search_id);
                },
            );
            self.search_field(ui, search_id);
        });
    }

    /// What the keyboard is doing: the modifiers held, the shortcut last
    /// pressed with what it runs, or how to find one.
    fn echo(&mut self, ui: &mut egui::Ui, search_id: egui::Id) {
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), CAP_HEIGHT), Sense::hover());
        let painter = ui.painter_at(rect.expand(2.0));
        let now = ui.input(|i| i.time);
        let held = ui.input(|i| i.modifiers);
        let key_held = ui.input(|i| i.keys_down.iter().any(|key| !is_modifier(*key)));
        let searching = ui.memory(|m| m.has_focus(search_id));
        let small = FontId::proportional(13.0);
        let hint = |text: String| {
            painter.text(
                rect.left_center(),
                Align2::LEFT_CENTER,
                text,
                small.clone(),
                theme::text_dim(),
            );
        };

        if searching {
            hint(t!("shortcuts-searching"));
            return;
        }
        let holding =
            (held.command || held.ctrl || held.alt || held.shift || held.mac_cmd) && !key_held;
        if holding {
            // The modifiers light up as they are held, waiting for a key.
            let mut held_shortcut = Shortcut::key(Key::A);
            held_shortcut.command = held.command || held.mac_cmd;
            held_shortcut.ctrl = cfg!(target_os = "macos") && held.ctrl;
            held_shortcut.alt = held.alt;
            held_shortcut.shift = held.shift;
            let caps = modifier_caps(ui.ctx(), held_shortcut);
            let mut x = rect.left();
            for cap in &caps {
                x += paint_cap(
                    &painter,
                    ui.ctx(),
                    Pos2::new(x, rect.top()),
                    cap,
                    Lit::Found,
                    0.0,
                ) + CAP_GAP;
            }
            painter.text(
                Pos2::new(x + 6.0, rect.center().y),
                Align2::LEFT_CENTER,
                t!("shortcuts-holding"),
                small,
                theme::text_dim(),
            );
            return;
        }
        let Some(found) = &self.found else {
            hint(t!("shortcuts-hint"));
            return;
        };
        let age = now - found.at;
        let caps = shortcut_caps(ui.ctx(), found.shortcut);
        let mut x = rect.left();
        for cap in &caps {
            x += paint_cap(
                &painter,
                ui.ctx(),
                Pos2::new(x, rect.top()),
                cap,
                Lit::Found,
                pressed(age),
            ) + CAP_GAP;
        }
        x += 10.0;
        let at = Pos2::new(x, rect.center().y);
        match found.commands.as_slice() {
            [] => {
                painter.text(
                    at,
                    Align2::LEFT_CENTER,
                    t!("shortcuts-found-none"),
                    small,
                    theme::text_dim(),
                );
            }
            [command] => {
                let name = painter.text(
                    at,
                    Align2::LEFT_CENTER,
                    command.label(),
                    FontId::proportional(14.0),
                    theme::text(),
                );
                painter.text(
                    Pos2::new(name.right() + 8.0, rect.center().y),
                    Align2::LEFT_CENTER,
                    command.group().scope(),
                    small,
                    theme::text_dim(),
                );
            }
            many => {
                painter.text(
                    at,
                    Align2::LEFT_CENTER,
                    t!("shortcuts-found-many", count = many.len()),
                    FontId::proportional(14.0),
                    theme::text(),
                );
            }
        }
        if age < GLOW {
            ui.ctx().request_repaint();
        }
    }

    /// An outlined field with a magnifying glass, and a cross that clears it
    /// once something is typed.
    fn search_field(&mut self, ui: &mut egui::Ui, search_id: egui::Id) {
        let focused = ui.memory(|m| m.has_focus(search_id));
        let stroke = if focused {
            theme::brick_hover()
        } else {
            theme::border()
        };
        egui::Frame::new()
            .fill(theme::background())
            .stroke(Stroke::new(1.0, stroke))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::symmetric(8, 5))
            .show(ui, |ui| {
                ui.set_width(SEARCH_WIDTH - 18.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let (glass, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                    let color = if focused {
                        theme::text()
                    } else {
                        theme::text_dim()
                    };
                    paint_magnifier(ui.painter(), glass.center(), 5.0, color);
                    let clear = 16.0;
                    let field = ui.add(
                        egui::TextEdit::singleline(&mut self.search)
                            .id(search_id)
                            .hint_text(t!(
                                "shortcuts-search",
                                shortcut = Shortcut::key(Key::F).with_command().format(ui.ctx())
                            ))
                            .frame(egui::Frame::NONE)
                            .desired_width(ui.available_width() - clear - 6.0),
                    );
                    if field.changed() {
                        self.found = None;
                        self.picked = None;
                        self.jump = Some(Jump::Top);
                    }
                    if !self.search.is_empty() {
                        let (rect, response) =
                            ui.allocate_exact_size(Vec2::splat(clear), Sense::click());
                        let color = if response.hovered() {
                            theme::brick_hover()
                        } else {
                            theme::text_dim()
                        };
                        paint_cross(ui.painter(), rect.center(), 3.5, color);
                        let response = response
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(t!("shortcuts-search-clear"));
                        response.widget_info(|| {
                            WidgetInfo::labeled(Role::Button, true, t!("shortcuts-search-clear"))
                        });
                        if response.clicked() {
                            self.search.clear();
                            self.jump = Some(Jump::Top);
                            ui.memory_mut(|m| m.request_focus(search_id));
                        }
                    }
                });
            });
    }

    /// The groups, each with how many commands it lists. Clicking one glides
    /// the list to it, and the one in view is marked with a brick red bar
    /// (U2), as Settings marks its page. The tab shown has a dot.
    fn sidebar(&mut self, ui: &mut egui::Ui, rows: &Rows) {
        ui.vertical(|ui| {
            ui.set_width(SIDEBAR_WIDTH);
            ui.spacing_mut().item_spacing.y = 2.0;
            let marked = self.picked.or(self.shown);
            for group in Group::ALL {
                let count = rows.count(group);
                let enabled = count > 0;
                let sense = if enabled {
                    Sense::click()
                } else {
                    Sense::hover()
                };
                let (rect, response) =
                    ui.allocate_exact_size(Vec2::new(SIDEBAR_WIDTH, GROUP_HEIGHT), sense);
                let selected = enabled && marked == Some(group);
                let painter = ui.painter();
                if selected || (enabled && response.hovered()) {
                    painter.rect_filled(rect, CornerRadius::same(3), theme::surface());
                }
                if selected {
                    let bar = Rect::from_min_size(rect.min, Vec2::new(3.0, rect.height()));
                    painter.rect_filled(bar, CornerRadius::same(1), theme::brick());
                }
                let color = match (enabled, selected) {
                    (false, _) => theme::text_dim().gamma_multiply(0.5),
                    (true, true) => theme::text(),
                    (true, false) => theme::text_dim(),
                };
                let title = painter.text(
                    rect.left_center() + Vec2::new(14.0, 0.0),
                    Align2::LEFT_CENTER,
                    group.title(),
                    FontId::proportional(14.0),
                    color,
                );
                if self.here == Some(group) {
                    painter.circle_filled(
                        Pos2::new(title.right() + 8.0, rect.center().y),
                        3.0,
                        theme::brick_hover(),
                    );
                }
                painter.text(
                    rect.right_center() - Vec2::new(12.0, 0.0),
                    Align2::RIGHT_CENTER,
                    count.to_string(),
                    FontId::proportional(12.0),
                    color,
                );
                let response = if self.here == Some(group) {
                    response.on_hover_text(t!("shortcuts-this-tab-tooltip"))
                } else {
                    response
                };
                let response = if enabled {
                    response.on_hover_cursor(egui::CursorIcon::PointingHand)
                } else {
                    response
                };
                response.widget_info(|| {
                    WidgetInfo::selected(Role::Button, enabled, selected, group.title())
                });
                if response.clicked() {
                    self.picked = Some(group);
                    self.jump = Some(Jump::Group(group, true));
                }
            }
        });
    }

    /// The commands of each group, in cards headed by where the group works.
    fn list(&mut self, ui: &mut egui::Ui, rows: &Rows, height: f32) {
        ui.vertical(|ui| {
            ui.set_width(LIST_WIDTH);
            theme::scroll_bars(ui);
            let mut area = egui::ScrollArea::vertical()
                .id_salt("shortcuts_list")
                .min_scrolled_height(height)
                .max_height(height)
                .auto_shrink([false, false]);
            if self.jump == Some(Jump::Top) {
                area = area.vertical_scroll_offset(0.0);
                self.jump = None;
            }
            let jump = self.jump.take();
            // Scrolling by hand lets the list at the left follow it again.
            // Read before the list takes the scroll.
            let list = Rect::from_min_size(ui.cursor().min, Vec2::new(LIST_WIDTH, height));
            if ui.input(|i| i.smooth_scroll_delta.y != 0.0) && ui.rect_contains_pointer(list) {
                self.picked = None;
            }
            let now = ui.input(|i| i.time);
            let mut headings = Vec::new();
            let output = area.show(ui, |ui| {
                ui.set_width(LIST_WIDTH - theme::SCROLL_BAR_SPACE);
                ui.spacing_mut().item_spacing.y = 0.0;
                let top = ui.min_rect().top();
                if rows.is_empty() {
                    self.no_match(ui);
                    return;
                }
                for (index, group) in rows.groups().enumerate() {
                    if index > 0 {
                        ui.add_space(22.0);
                    }
                    let heading = self.heading(ui, group);
                    headings.push((group, heading.top() - top));
                    match jump {
                        Some(Jump::Group(wanted, glide)) if wanted == group => {
                            let animation = if glide {
                                ui.style().scroll_animation
                            } else {
                                egui::style::ScrollAnimation::none()
                            };
                            ui.scroll_to_rect_animation(heading, Some(Align::TOP), animation);
                        }
                        _ => {}
                    }
                    ui.add_space(8.0);
                    crate::project_settings::card(ui, |ui| {
                        for (index, command) in rows.commands(group).enumerate() {
                            if index > 0 {
                                crate::project_settings::divider(ui);
                            }
                            let row = self.row(ui, rows, command, now);
                            if jump == Some(Jump::Command(command)) {
                                ui.scroll_to_rect(row, Some(Align::Center));
                            }
                        }
                    });
                }
                ui.add_space(4.0);
            });
            self.shown = spy(
                &headings,
                output.state.clamped_offset().y,
                output.inner_rect.height(),
                output.content_size.y,
            );
        });
    }

    /// A group's title and where it works, with a mark on the tab shown.
    fn heading(&self, ui: &mut egui::Ui, group: Group) -> Rect {
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 18.0), Sense::hover());
        let painter = ui.painter();
        let title = painter.text(
            rect.left_center(),
            Align2::LEFT_CENTER,
            group.title().to_uppercase(),
            FontId::new(
                11.0,
                egui::FontFamily::Name(crate::markdown::BOLD_FAMILY.into()),
            ),
            theme::text_dim(),
        );
        let scope = painter.text(
            Pos2::new(title.right() + 10.0, rect.center().y),
            Align2::LEFT_CENTER,
            group.scope(),
            FontId::proportional(12.0),
            theme::text_dim(),
        );
        if self.here == Some(group) {
            let galley = painter.layout_no_wrap(
                t!("shortcuts-this-tab"),
                FontId::proportional(11.0),
                theme::on_brick(),
            );
            let pill = Rect::from_min_size(
                Pos2::new(scope.right() + 10.0, rect.center().y - 8.0),
                Vec2::new(galley.size().x + 14.0, 16.0),
            );
            painter.rect_filled(pill, CornerRadius::same(8), theme::brick());
            painter.galley(
                pill.center() - galley.size() / 2.0,
                galley,
                theme::on_brick(),
            );
        }
        rect
    }

    /// A command's name, with what was searched for lit, and its shortcuts
    /// as keys at the right. The rows of a shortcut pressed glow brick red,
    /// fading to a mark that stays until another is pressed.
    fn row(&self, ui: &mut egui::Ui, rows: &Rows, command: Command, now: f64) -> Rect {
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW_HEIGHT), Sense::hover());
        let row = rect.expand2(Vec2::new(f32::from(CARD_MARGIN), 0.0));
        let painter = ui.painter();
        let found = self
            .found
            .as_ref()
            .filter(|found| found.commands.contains(&command));
        if let Some(found) = found {
            let age = now - found.at;
            let glow = (1.0 - (age / GLOW).clamp(0.0, 1.0)) as f32;
            // Eased, so it lingers before it fades.
            let glow = glow * glow * (3.0 - 2.0 * glow);
            painter.rect_filled(
                row,
                CornerRadius::ZERO,
                theme::brick().gamma_multiply(0.14 + 0.3 * glow),
            );
            let bar = Rect::from_min_size(row.min, Vec2::new(3.0, row.height()));
            painter.rect_filled(bar, CornerRadius::ZERO, theme::brick_hover());
            if age < GLOW {
                ui.ctx().request_repaint();
            }
        } else if response.hovered() {
            painter.rect_filled(row, CornerRadius::ZERO, theme::surface());
        }

        // The keys, laid out from the right.
        let ctx = ui.ctx().clone();
        let shortcuts = rows.keymap.get(command);
        let or = painter.layout_no_wrap(
            t!("shortcuts-or"),
            FontId::proportional(12.0),
            theme::text_dim(),
        );
        let mut x = rect.right();
        let top = rect.center().y - CAP_HEIGHT / 2.0;
        if shortcuts.is_empty() {
            let none = painter.text(
                Pos2::new(x, rect.center().y),
                Align2::RIGHT_CENTER,
                t!("shortcuts-none"),
                FontId::proportional(13.0),
                theme::text_dim().gamma_multiply(0.7),
            );
            x = none.left();
        }
        for (index, shortcut) in shortcuts.iter().enumerate().rev() {
            let caps = shortcut_caps(&ctx, *shortcut);
            let lit = match found {
                Some(found) if found.shortcut == *shortcut => Lit::Found,
                _ if rows.key_matches(&ctx, *shortcut) => Lit::Search,
                _ => Lit::None,
            };
            let press = found.map_or(0.0, |found| {
                if lit == Lit::Found {
                    pressed(now - found.at)
                } else {
                    0.0
                }
            });
            let width = caps_width(&ctx, &caps);
            x -= width;
            let mut at = x;
            for cap in &caps {
                at += paint_cap(painter, &ctx, Pos2::new(at, top), cap, lit, press) + CAP_GAP;
            }
            if index > 0 {
                x -= OR_GAP + or.size().x;
                painter.galley(
                    Pos2::new(x, rect.center().y - or.size().y / 2.0),
                    or.clone(),
                    theme::text_dim(),
                );
                x -= OR_GAP;
            }
        }

        // The name, cut short with an ellipsis if the keys leave no room.
        let name_width = (x - rect.left() - NAME_GAP).max(40.0);
        let mut job = rows.name_job(&command.label());
        job.wrap = TextWrapping::truncate_at_width(name_width);
        let galley = painter.layout_job(job);
        painter.galley(
            Pos2::new(rect.left(), rect.center().y - galley.size().y / 2.0),
            galley,
            theme::text(),
        );

        let keys = keymap::format(&ctx, command).unwrap_or_else(|| t!("shortcuts-none"));
        response.widget_info(|| {
            WidgetInfo::labeled(Role::Label, true, format!("{}: {keys}", command.label()))
        });
        rect
    }

    /// What the list shows when nothing matches the search.
    fn no_match(&self, ui: &mut egui::Ui) {
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 220.0), Sense::hover());
        let painter = ui.painter();
        let center = rect.center() - Vec2::new(0.0, 30.0);
        paint_magnifier(painter, center, 14.0, theme::text_dim().gamma_multiply(0.6));
        painter.text(
            center + Vec2::new(0.0, 40.0),
            Align2::CENTER_CENTER,
            t!("shortcuts-no-match", search = self.search.trim()),
            FontId::proportional(15.0),
            theme::text(),
        );
        painter.text(
            center + Vec2::new(0.0, 64.0),
            Align2::CENTER_CENTER,
            t!("shortcuts-no-match-detail"),
            FontId::proportional(13.0),
            theme::text_dim(),
        );
    }
}

/// The group of the shortcuts that work on `tab`. The Direct tab has none.
fn group_of(tab: Tab) -> Option<Group> {
    match tab {
        Tab::Direct => None,
        Tab::Audio => Some(Group::Audio),
        Tab::Lighting => Some(Group::Lighting),
        Tab::Cinematography => Some(Group::Cinematography),
        Tab::Moco => Some(Group::Moco),
        Tab::Animation => Some(Group::Animation),
        Tab::Export => Some(Group::Export),
    }
}

/// The shortcut a key press makes, with the keys held with it, and the
/// commands that have it, in every group. As when running a command (K3),
/// keys held together count first, and failing that the key on its own. A
/// key controller firmware sends finds what it runs too (K10).
fn press(
    keymap: &Keymap,
    key: Key,
    physical_key: Option<Key>,
    modifiers: Modifiers,
    held: &[Key],
) -> (Shortcut, Vec<Command>) {
    if let Some(firmware) = firmware_keys::pressed(key, physical_key, modifiers) {
        return (firmware.shortcut(), firmware.commands.to_vec());
    }
    let single = Shortcut::from_event(key, physical_key, modifiers);
    let together = held
        .iter()
        .try_fold(single, |shortcut, held| shortcut.with_key(*held))
        .filter(|together| *together != single);
    let runs = |shortcut: Shortcut| -> Vec<Command> {
        Command::ALL
            .into_iter()
            .filter(|command| keymap.get(*command).contains(&shortcut))
            .collect()
    };
    together
        .into_iter()
        .map(|shortcut| (shortcut, runs(shortcut)))
        .find(|(_, commands)| !commands.is_empty())
        .unwrap_or_else(|| (single, runs(single)))
}

/// The group whose heading is the last at or above a line near the top of
/// the list, or the last group once the list is scrolled to its end.
fn spy(headings: &[(Group, f32)], offset: f32, view: f32, content: f32) -> Option<Group> {
    if content > view && offset >= content - view - 1.0 {
        return headings.last().map(|(group, _)| *group);
    }
    let line = offset + view * SPY_LINE;
    headings
        .iter()
        .take_while(|(_, top)| *top <= line)
        .last()
        .or(headings.first())
        .map(|(group, _)| *group)
}

/// The commands the search leaves, in the order Settings lists them.
struct Rows {
    keymap: Arc<Keymap>,
    /// The search, trimmed and in lower case.
    search: String,
    commands: Vec<Command>,
}

impl Rows {
    fn new(ctx: &egui::Context, keymap: &Arc<Keymap>, search: &str) -> Self {
        let search = search.trim().to_lowercase();
        let commands = Command::ALL
            .into_iter()
            .filter(|command| {
                search.is_empty()
                    || command.label().to_lowercase().contains(&search)
                    || keymap
                        .get(*command)
                        .iter()
                        .any(|s| s.format(ctx).to_lowercase().contains(&search))
            })
            .collect();
        Self {
            keymap: keymap.clone(),
            search,
            commands,
        }
    }

    fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }

    fn count(&self, group: Group) -> usize {
        self.commands(group).count()
    }

    fn commands(&self, group: Group) -> impl Iterator<Item = Command> + '_ {
        self.commands
            .iter()
            .copied()
            .filter(move |command| command.group() == group)
    }

    /// The groups with a command left, in order.
    fn groups(&self) -> impl Iterator<Item = Group> + '_ {
        Group::ALL
            .into_iter()
            .filter(|group| self.count(*group) > 0)
    }

    fn key_matches(&self, ctx: &egui::Context, shortcut: Shortcut) -> bool {
        !self.search.is_empty() && shortcut.format(ctx).to_lowercase().contains(&self.search)
    }

    /// A command's name with each place the search matches it lit.
    fn name_job(&self, name: &str) -> LayoutJob {
        let plain = TextFormat::simple(FontId::proportional(14.0), theme::text());
        let lit = TextFormat {
            color: theme::brick_hover(),
            underline: Stroke::new(1.0, theme::brick_hover()),
            ..plain.clone()
        };
        let mut job = LayoutJob::default();
        let lower = name.to_lowercase();
        // Lower case can change a name's length in other scripts; then it
        // is shown unlit.
        if self.search.is_empty() || lower.len() != name.len() {
            job.append(name, 0.0, plain);
            return job;
        }
        let mut at = 0;
        for (start, matched) in lower.match_indices(&self.search) {
            if !name.is_char_boundary(start) || !name.is_char_boundary(start + matched.len()) {
                continue;
            }
            job.append(&name[at..start], 0.0, plain.clone());
            job.append(&name[start..start + matched.len()], 0.0, lit.clone());
            at = start + matched.len();
        }
        job.append(&name[at..], 0.0, plain);
        job
    }
}

/// What is written on a key.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Cap {
    Text(String),
    /// An arrow key, drawn as an arrow pointing this way.
    Arrow(Vec2),
    /// The space bar, drawn wide as it is on a keyboard.
    Space,
}

/// The keys of a shortcut: its modifiers, as the platform names them, then
/// its keys.
fn shortcut_caps(ctx: &egui::Context, shortcut: Shortcut) -> Vec<Cap> {
    let mut caps = modifier_caps(ctx, shortcut);
    caps.extend(shortcut.keys().map(|key| match key {
        Key::ArrowLeft => Cap::Arrow(Vec2::new(-1.0, 0.0)),
        Key::ArrowRight => Cap::Arrow(Vec2::new(1.0, 0.0)),
        Key::ArrowUp => Cap::Arrow(Vec2::new(0.0, -1.0)),
        Key::ArrowDown => Cap::Arrow(Vec2::new(0.0, 1.0)),
        Key::Space => Cap::Space,
        key => Cap::Text(keymap::key_label(key).to_owned()),
    }));
    caps
}

/// A shortcut's modifiers, a key each: `Ctrl`, `Shift` and so on, or the
/// symbols macOS draws them with.
fn modifier_caps(ctx: &egui::Context, shortcut: Shortcut) -> Vec<Cap> {
    let names = ctx.format_modifiers(Modifiers {
        alt: shortcut.alt,
        ctrl: shortcut.ctrl,
        shift: shortcut.shift,
        mac_cmd: false,
        command: shortcut.command,
    });
    if names.is_ascii() {
        names
            .split('+')
            .filter(|name| !name.is_empty())
            .map(|name| Cap::Text(name.to_owned()))
            .collect()
    } else {
        names
            .chars()
            .map(|symbol| Cap::Text(symbol.into()))
            .collect()
    }
}

const CAP_FONT: f32 = 12.0;

fn cap_width(ctx: &egui::Context, cap: &Cap) -> f32 {
    match cap {
        Cap::Text(text) => {
            let width = ctx.fonts_mut(|fonts| {
                fonts
                    .layout_no_wrap(text.clone(), FontId::proportional(CAP_FONT), Color32::WHITE)
                    .size()
                    .x
            });
            (width + 2.0 * CAP_PADDING).max(CAP_MIN_WIDTH)
        }
        Cap::Arrow(_) => CAP_MIN_WIDTH,
        Cap::Space => SPACE_WIDTH,
    }
}

fn caps_width(ctx: &egui::Context, caps: &[Cap]) -> f32 {
    let keys: f32 = caps.iter().map(|cap| cap_width(ctx, cap)).sum();
    keys + CAP_GAP * caps.len().saturating_sub(1) as f32
}

/// How a key is lit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lit {
    None,
    /// Its shortcut matches the search: outlined in brick red.
    Search,
    /// Its shortcut was pressed: brick red (U2).
    Found,
}

/// How far down a key pressed `age` seconds ago is, from 0 up to 1 down.
fn pressed(age: f64) -> f32 {
    if !(0.0..2.0 * PRESS).contains(&age) {
        return 0.0;
    }
    (1.0 - (age / PRESS - 1.0).abs()) as f32
}

/// Paints a key with its top left at `at`, sunk `press` of the way into its
/// lip, and returns its width. A key is a rounded cap standing on a darker
/// lip, as a key stands on a keyboard.
fn paint_cap(
    painter: &egui::Painter,
    ctx: &egui::Context,
    at: Pos2,
    cap: &Cap,
    lit: Lit,
    press: f32,
) -> f32 {
    let width = cap_width(ctx, cap);
    let dark = ctx.global_style().visuals.dark_mode;
    let (fill, edge, lip, ink) = match lit {
        Lit::Found => (
            theme::brick(),
            theme::brick_hover(),
            theme::brick().lerp_to_gamma(Color32::BLACK, 0.45),
            theme::on_brick(),
        ),
        _ if dark => (
            theme::surface().lerp_to_gamma(theme::text(), 0.1),
            theme::border().lerp_to_gamma(theme::text(), 0.12),
            theme::background().lerp_to_gamma(theme::border(), 0.6),
            theme::text(),
        ),
        _ => (
            Color32::WHITE,
            theme::border(),
            theme::border().lerp_to_gamma(theme::text(), 0.15),
            theme::text(),
        ),
    };
    let (edge, ink) = if lit == Lit::Search {
        (theme::brick_hover(), theme::brick_hover())
    } else {
        (edge, ink)
    };
    let radius = CornerRadius::same(4);
    let base = Rect::from_min_size(at, Vec2::new(width, CAP_HEIGHT));
    painter.rect_filled(base, radius, lip);
    let sink = CAP_LIP * press;
    let top = Rect::from_min_size(
        at + Vec2::new(0.0, sink),
        Vec2::new(width, CAP_HEIGHT - CAP_LIP),
    );
    painter.rect(
        top,
        radius,
        fill,
        Stroke::new(1.0, edge),
        StrokeKind::Inside,
    );
    match cap {
        Cap::Text(text) => {
            painter.text(
                top.center(),
                Align2::CENTER_CENTER,
                text,
                FontId::proportional(CAP_FONT),
                ink,
            );
        }
        Cap::Arrow(direction) => paint_arrow(painter, top.center(), *direction, ink),
        Cap::Space => {
            painter.text(
                top.center(),
                Align2::CENTER_CENTER,
                keymap::key_label(Key::Space),
                FontId::proportional(CAP_FONT),
                ink,
            );
        }
    }
    width
}

fn paint_arrow(painter: &egui::Painter, center: Pos2, direction: Vec2, color: Color32) {
    let half = 4.5;
    let head = 3.2;
    let stroke = Stroke::new(1.4, color);
    let tip = center + direction * half;
    let tail = center - direction * half;
    let side = direction.rot90();
    painter.line_segment([tail, tip], stroke);
    painter.line_segment([tip, tip - direction * head + side * head], stroke);
    painter.line_segment([tip, tip - direction * head - side * head], stroke);
}

/// A magnifying glass whose lens has radius `radius`.
fn paint_magnifier(painter: &egui::Painter, center: Pos2, radius: f32, color: Color32) {
    let lens = center - Vec2::splat(radius * 0.25);
    let width = (radius * 0.28).max(1.4);
    painter.circle_stroke(lens, radius, Stroke::new(width, color));
    let handle = Vec2::splat(std::f32::consts::FRAC_1_SQRT_2);
    painter.line_segment(
        [lens + handle * radius, lens + handle * radius * 1.9],
        Stroke::new(width * 1.2, color),
    );
}

/// A small cross, as on a button that clears.
fn paint_cross(painter: &egui::Painter, center: Pos2, arm: f32, color: Color32) {
    let stroke = Stroke::new(1.4, color);
    painter.line_segment(
        [center - Vec2::splat(arm), center + Vec2::splat(arm)],
        stroke,
    );
    painter.line_segment(
        [center + Vec2::new(-arm, arm), center + Vec2::new(arm, -arm)],
        stroke,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_pressed_finds_every_command_it_runs() {
        let keymap = Keymap::default();
        let (shortcut, commands) = press(&keymap, Key::Space, None, Modifiers::NONE, &[]);
        assert_eq!(shortcut, Shortcut::key(Key::Space));
        assert_eq!(
            commands,
            [
                Command::PlayAudio,
                Command::PlayLighting,
                Command::PlayMoco,
                Command::PlayStop,
                Command::ExportPlay
            ]
        );
        let (_, commands) = press(&keymap, Key::J, None, Modifiers::NONE, &[]);
        assert!(commands.is_empty());
        // What a controller sends.
        let (_, commands) = press(&keymap, Key::K, None, firmware_keys::MODIFIERS, &[]);
        assert_eq!(commands, [Command::LightingAddKey, Command::MocoAddKey]);
    }

    #[test]
    fn keys_held_together_are_found_before_the_key_alone() {
        let mut keymap = Keymap::default();
        let together = Shortcut::key(Key::A).with_key(Key::S).unwrap();
        keymap.add(Command::Guides, together).unwrap();
        let (shortcut, commands) = press(&keymap, Key::S, None, Modifiers::NONE, &[Key::A]);
        assert_eq!(shortcut, together);
        assert_eq!(commands, [Command::Guides]);
        // A key held that makes nothing with it leaves the key alone.
        let (shortcut, commands) = press(&keymap, Key::G, None, Modifiers::NONE, &[Key::Q]);
        assert_eq!(shortcut, Shortcut::key(Key::G));
        assert_eq!(commands, [Command::Guides]);
    }

    #[test]
    fn the_group_in_view_follows_the_scroll() {
        let headings = [
            (Group::File, 0.0),
            (Group::Window, 300.0),
            (Group::Audio, 600.0),
        ];
        assert_eq!(spy(&headings, 0.0, 500.0, 1200.0), Some(Group::File));
        assert_eq!(spy(&headings, 200.0, 500.0, 1200.0), Some(Group::Window));
        assert_eq!(spy(&headings, 450.0, 500.0, 1200.0), Some(Group::Audio));
        // At the end the last group is in view, however short.
        assert_eq!(spy(&headings, 700.0, 500.0, 1200.0), Some(Group::Audio));
        assert_eq!(spy(&[], 0.0, 500.0, 0.0), None);
    }

    #[test]
    fn the_search_narrows_by_name_or_keys() {
        let ctx = egui::Context::default();
        let keymap = Arc::new(Keymap::default());
        let rows = Rows::new(&ctx, &keymap, "  KEY ");
        assert!(rows.commands(Group::Lighting).count() > 0);
        assert_eq!(rows.count(Group::File), 0);
        let rows = Rows::new(&ctx, &keymap, "home");
        assert!(rows.commands.contains(&Command::First));
        assert!(rows.key_matches(&ctx, Shortcut::key(Key::Home)));
        assert!(!rows.key_matches(&ctx, Shortcut::key(Key::End)));
        assert!(Rows::new(&ctx, &keymap, "no such thing").is_empty());
    }

    #[test]
    fn a_name_lights_every_match() {
        let ctx = egui::Context::default();
        let keymap = Arc::new(Keymap::default());
        let rows = Rows::new(&ctx, &keymap, "frame");
        let job = rows.name_job("Frame by frame");
        let lit: Vec<&str> = job
            .sections
            .iter()
            .filter(|s| s.format.color == theme::brick_hover())
            .map(|s| &job.text[s.byte_range.start.0..s.byte_range.end.0])
            .collect();
        assert_eq!(lit, ["Frame", "frame"]);
    }

    #[test]
    fn a_key_goes_down_and_comes_back_up() {
        assert_eq!(pressed(0.0), 0.0);
        assert!((pressed(PRESS) - 1.0).abs() < 1e-6);
        assert_eq!(pressed(2.0 * PRESS), 0.0);
        assert_eq!(pressed(-1.0), 0.0);
    }

    #[test]
    fn opens_at_the_tab_shown() {
        let dialog = ShortcutsDialog::new(Some(Tab::Lighting));
        assert_eq!(dialog.here, Some(Group::Lighting));
        assert_eq!(dialog.jump, Some(Jump::Group(Group::Lighting, false)));
        assert_eq!(ShortcutsDialog::new(Some(Tab::Direct)).jump, None);
        assert_eq!(ShortcutsDialog::new(None).here, None);
    }
}
