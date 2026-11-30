//! The File, View, Window, and Help menus (F1, F2, F11, F12, F17, F18, U9,
//! U10) and their shortcuts (F10, F19).
//!
//! On macOS the menus live in the system menu bar, which also handles the
//! shortcuts. On Linux and Windows they are drawn in a menu bar above the tab
//! bar and the shortcuts are read from egui input.

use std::path::PathBuf;

#[cfg(not(target_os = "macos"))]
use eframe::egui;
use eframe::egui::{Key, KeyboardShortcut, Modifiers};

use crate::app::Tab;
use crate::help::HelpAction;
use crate::settings::RecentProject;
use crate::theme::ThemeChoice;
use crate::ui_scale::UiScale;

/// Something the user picked from the menu bar, the project picker, or a
/// shortcut.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileAction {
    New,
    Open,
    OpenRecent(PathBuf),
    ClearRecent,
    SaveAs,
    /// File > Project Settings (F20).
    ProjectSettings,
    /// Settings, for the application settings (F21).
    Settings,
    Close,
    Quit,
    Help(HelpAction),
    /// A theme picked from View > Theme (U9).
    Theme(ThemeChoice),
    /// A scale picked from View > UI Scale (U10).
    UiScale(UiScale),
    /// A tab picked from the Window menu (F18).
    Tab(Tab),
}

const NEW: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::N);
const OPEN: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::O);
const SAVE_AS: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::S);
const CLOSE: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::W);
const QUIT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Q);
const SETTINGS: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Comma);

/// The Window menu shortcuts, one per tab in [`Tab::ALL`] order (F19).
const TABS: [KeyboardShortcut; 4] = [
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::Num1),
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::Num2),
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::Num3),
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::Num4),
];

/// The File menu shortcuts as listed in Help > Keyboard Shortcuts (F13).
pub fn shortcut_list() -> Vec<(KeyboardShortcut, String)> {
    vec![
        (NEW, t!("shortcut-new-project")),
        (OPEN, t!("shortcut-open-project")),
        (SAVE_AS, t!("shortcut-save-project-as")),
        (CLOSE, t!("shortcut-close-project")),
        (SETTINGS, t!("shortcut-settings")),
        (QUIT, t!("shortcut-quit")),
    ]
}

/// The Window menu shortcuts as listed in Help > Keyboard Shortcuts (F13).
pub fn tab_shortcut_list() -> Vec<(KeyboardShortcut, String)> {
    Tab::ALL
        .into_iter()
        .zip(TABS)
        .map(|(tab, shortcut)| (shortcut, t!("shortcut-switch-tab", tab = tab.title())))
        .collect()
}

/// Reads the File and Window menu shortcuts. They work on every tab, even
/// while a text field has focus (F10, F19).
#[cfg(not(target_os = "macos"))]
pub fn shortcuts(ctx: &egui::Context, has_project: bool) -> Option<FileAction> {
    ctx.input_mut(|input| {
        if input.consume_shortcut(&SAVE_AS) {
            has_project.then_some(FileAction::SaveAs)
        } else if input.consume_shortcut(&NEW) {
            Some(FileAction::New)
        } else if input.consume_shortcut(&OPEN) {
            Some(FileAction::Open)
        } else if input.consume_shortcut(&CLOSE) {
            has_project.then_some(FileAction::Close)
        } else if input.consume_shortcut(&QUIT) {
            Some(FileAction::Quit)
        } else if input.consume_shortcut(&SETTINGS) {
            Some(FileAction::Settings)
        } else {
            consume_tab_shortcut(input).and_then(|tab| has_project.then_some(FileAction::Tab(tab)))
        }
    })
}

/// Consumes a Window menu shortcut (F19) and returns its tab. Shift turns
/// the digit into another character (`!` for 1 on a US layout, other ones
/// elsewhere), so the key is matched by where it is on the keyboard.
#[cfg(not(target_os = "macos"))]
fn consume_tab_shortcut(input: &mut egui::InputState) -> Option<Tab> {
    let found = input.events.iter().enumerate().find_map(|(index, event)| {
        let egui::Event::Key {
            key,
            physical_key,
            pressed: true,
            modifiers,
            ..
        } = event
        else {
            return None;
        };
        if !modifiers.command || !modifiers.shift || modifiers.alt {
            return None;
        }
        let digit = physical_key.unwrap_or(*key);
        Tab::ALL
            .into_iter()
            .zip(TABS)
            .find(|(_, shortcut)| shortcut.logical_key == digit)
            .map(|(tab, _)| (index, tab))
    })?;
    let (index, tab) = found;
    input.events.remove(index);
    Some(tab)
}

/// The menu bar drawn above the tab bar on Linux and Windows (F1, F11, F17,
/// U9, U10).
#[cfg(not(target_os = "macos"))]
pub fn menu_bar(
    ui: &mut egui::Ui,
    has_project: bool,
    recent: &[RecentProject],
    theme: ThemeChoice,
    scale: UiScale,
    tab: Tab,
) -> Option<FileAction> {
    let mut action = None;
    egui::MenuBar::new()
        .style(menu_style)
        .config(egui::containers::menu::MenuConfig::new().style(menu_style))
        .ui(ui, |ui| {
            ui.menu_button(t!("menu-file"), |ui| {
                ui.set_min_width(240.0);
                if menu_item(ui, &t!("menu-new-project"), &NEW, true) {
                    action = Some(FileAction::New);
                }
                if menu_item(ui, &t!("menu-open-project"), &OPEN, true) {
                    action = Some(FileAction::Open);
                }
                ui.menu_button(t!("menu-open-recent"), |ui| {
                    if let Some(picked) = recent_items(ui, recent) {
                        action = Some(picked);
                    }
                });
                ui.separator();
                if menu_item(ui, &t!("menu-save-project-as"), &SAVE_AS, has_project) {
                    action = Some(FileAction::SaveAs);
                }
                // No shortcut, so it is never opened by accident (F20).
                let settings = egui::Button::new(t!("menu-project-settings"));
                if ui.add_enabled(has_project, settings).clicked() {
                    action = Some(FileAction::ProjectSettings);
                }
                if menu_item(ui, &t!("menu-settings"), &SETTINGS, true) {
                    action = Some(FileAction::Settings);
                }
                ui.separator();
                if menu_item(ui, &t!("menu-close-project"), &CLOSE, has_project) {
                    action = Some(FileAction::Close);
                }
                ui.separator();
                if menu_item(ui, &t!("menu-quit"), &QUIT, true) {
                    action = Some(FileAction::Quit);
                }
            });
            ui.menu_button(t!("menu-view"), |ui| {
                ui.set_min_width(240.0);
                ui.menu_button(t!("menu-theme"), |ui| {
                    ui.set_min_width(200.0);
                    for choice in ThemeChoice::MENU {
                        let button = egui::Button::selectable(choice == theme, choice.label());
                        if ui.add(button).clicked() {
                            action = Some(FileAction::Theme(choice));
                        }
                    }
                });
                ui.menu_button(t!("menu-ui-scale"), |ui| {
                    ui.set_min_width(120.0);
                    for choice in UiScale::MENU {
                        let button = egui::Button::selectable(choice == scale, choice.label());
                        if ui.add(button).clicked() {
                            action = Some(FileAction::UiScale(choice));
                        }
                    }
                });
            });
            ui.menu_button(t!("menu-window"), |ui| {
                ui.set_min_width(240.0);
                for (choice, shortcut) in Tab::ALL.into_iter().zip(TABS) {
                    let shortcut = ui.ctx().format_shortcut(&shortcut);
                    let check = check_mark(has_project && choice == tab);
                    let button = egui::Button::new((check, choice.title())).shortcut_text(shortcut);
                    if ui.add_enabled(has_project, button).clicked() {
                        action = Some(FileAction::Tab(choice));
                    }
                }
            });
            ui.menu_button(t!("menu-help"), |ui| {
                ui.set_min_width(240.0);
                for help in HelpAction::MENU {
                    if ui.button(help.label()).clicked() {
                        action = Some(FileAction::Help(help));
                    }
                }
            });
        });
    action
}

/// Roomy menu entries whose hover highlight spans the menu edge to edge and
/// leaves no gaps between neighbouring entries (U1).
#[cfg(not(target_os = "macos"))]
fn menu_style(style: &mut egui::Style) {
    egui::containers::menu::menu_style(style);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.item_spacing.y = 0.0;
    style.spacing.menu_margin = egui::Margin::symmetric(0, 4);
}

/// A check mark marking the current entry of a menu, or the same space left
/// blank so the labels beside it line up (F18).
#[cfg(not(target_os = "macos"))]
fn check_mark<'a>(checked: bool) -> egui::Atom<'a> {
    egui::Atom::paint(egui::Vec2::splat(12.0), move |ui, args| {
        if !checked {
            return;
        }
        let r = args.rect;
        let points = [
            r.left_center() + egui::vec2(1.0, 0.0),
            egui::pos2(r.left() + r.width() * 0.4, r.bottom() - 2.0),
            r.right_top() + egui::vec2(-1.0, 2.0),
        ];
        let stroke = egui::Stroke::new(1.5, args.fallback_text_color);
        ui.painter().line(points.to_vec(), stroke);
    })
}

/// A menu entry showing its shortcut. Returns whether it was clicked.
#[cfg(not(target_os = "macos"))]
fn menu_item(ui: &mut egui::Ui, label: &str, shortcut: &KeyboardShortcut, enabled: bool) -> bool {
    let shortcut = ui.ctx().format_shortcut(shortcut);
    let button = egui::Button::new(label).shortcut_text(shortcut);
    ui.add_enabled(enabled, button).clicked()
}

/// The Open Recent submenu (F5).
#[cfg(not(target_os = "macos"))]
fn recent_items(ui: &mut egui::Ui, recent: &[RecentProject]) -> Option<FileAction> {
    ui.set_min_width(320.0);
    let mut action = None;
    if recent.is_empty() {
        ui.add_enabled(false, egui::Button::new(t!("menu-no-recent")));
    }
    for project in recent {
        let button = egui::Button::new(recent_label(project));
        if ui.add_enabled(project.exists(), button).clicked() {
            action = Some(FileAction::OpenRecent(project.path.clone()));
        }
    }
    ui.separator();
    if ui
        .add_enabled(
            !recent.is_empty(),
            egui::Button::new(t!("menu-clear-recent")),
        )
        .clicked()
    {
        action = Some(FileAction::ClearRecent);
    }
    action
}

/// A recent project's name and path (F5).
pub fn recent_label(project: &RecentProject) -> String {
    t!(
        "menu-recent-project",
        name = project.name.as_str(),
        path = project.path.display().to_string()
    )
}

#[cfg(target_os = "macos")]
pub use native::NativeMenu;

/// The File, View, Window, and Help menus in the macOS system menu bar (F1,
/// F11, F17, U9, U10).
#[cfg(target_os = "macos")]
mod native {
    use std::sync::{Arc, mpsc};

    use muda::accelerator::{Accelerator, Code, Modifiers};
    use muda::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};

    use super::{FileAction, HelpAction, RecentProject, Tab, ThemeChoice, UiScale, recent_label};

    const CLEAR_RECENT: &str = "clear_recent";
    const RECENT_PREFIX: &str = "recent:";
    const HELP_PREFIX: &str = "help:";
    const THEME_PREFIX: &str = "theme:";
    const SCALE_PREFIX: &str = "scale:";
    const TAB_PREFIX: &str = "tab:";
    /// The Window menu shortcut keys, in [`Tab::ALL`] order (F19).
    const TAB_KEYS: [Code; 4] = [Code::Digit1, Code::Digit2, Code::Digit3, Code::Digit4];

    pub struct NativeMenu {
        _menu: Menu,
        recent: Submenu,
        save_as: MenuItem,
        project_settings: MenuItem,
        close: MenuItem,
        /// The View > Theme entries, in [`ThemeChoice::MENU`] order (U9).
        themes: Vec<CheckMenuItem>,
        /// The View > UI Scale entries, in [`UiScale::MENU`] order (U10).
        scales: Vec<CheckMenuItem>,
        /// The Window menu tab entries, in [`Tab::ALL`] order (F18).
        tabs: Vec<CheckMenuItem>,
        /// What the menu currently shows, to rebuild it only on change.
        shown: Option<(bool, Vec<(RecentProject, bool)>)>,
        events: mpsc::Receiver<MenuEvent>,
    }

    impl NativeMenu {
        /// Installs the menu bar. Must run on the main thread after the
        /// application has launched.
        pub fn install(ctx: &eframe::egui::Context) -> muda::Result<Self> {
            let cmd = |code| Some(Accelerator::new(Modifiers::META, code));
            let new = MenuItem::with_id("new", t!("menu-new-project"), true, cmd(Code::KeyN));
            let open = MenuItem::with_id("open", t!("menu-open-project"), true, cmd(Code::KeyO));
            let recent = Submenu::new(t!("menu-open-recent"), true);
            let save_as = MenuItem::with_id(
                "save_as",
                t!("menu-save-project-as"),
                false,
                Some(Accelerator::new(
                    Modifiers::META | Modifiers::SHIFT,
                    Code::KeyS,
                )),
            );
            // No shortcut, so it is never opened by accident (F20).
            let project_settings =
                MenuItem::with_id("project_settings", t!("menu-project-settings"), false, None);
            let close =
                MenuItem::with_id("close", t!("menu-close-project"), false, cmd(Code::KeyW));
            let quit = MenuItem::with_id("quit", t!("menu-quit-brick"), true, cmd(Code::KeyQ));
            // Settings goes in the application menu on macOS (F21).
            let settings =
                MenuItem::with_id("settings", t!("menu-settings"), true, cmd(Code::Comma));

            let help_item = |index: usize, action: HelpAction| {
                MenuItem::with_id(format!("{HELP_PREFIX}{index}"), action.label(), true, None)
            };
            // About Brick goes in the application menu on macOS (F12).
            let about = HelpAction::MENU
                .iter()
                .position(|action| *action == HelpAction::About)
                .expect("the Help menu has About Brick");
            let app = Submenu::new(t!("app-name"), true);
            app.append_items(&[
                &help_item(about, HelpAction::About),
                &PredefinedMenuItem::separator(),
                &settings,
                &PredefinedMenuItem::separator(),
                &PredefinedMenuItem::services(None),
                &PredefinedMenuItem::separator(),
                &PredefinedMenuItem::hide(None),
                &PredefinedMenuItem::hide_others(None),
                &PredefinedMenuItem::show_all(None),
            ])?;
            let file = Submenu::new(t!("menu-file"), true);
            file.append_items(&[
                &new,
                &open,
                &recent,
                &PredefinedMenuItem::separator(),
                &save_as,
                &project_settings,
                &PredefinedMenuItem::separator(),
                &close,
                &PredefinedMenuItem::separator(),
                &quit,
            ])?;
            let themes: Vec<CheckMenuItem> = ThemeChoice::MENU
                .iter()
                .enumerate()
                .map(|(index, choice)| {
                    CheckMenuItem::with_id(
                        format!("{THEME_PREFIX}{index}"),
                        choice.label(),
                        true,
                        false,
                        None,
                    )
                })
                .collect();
            let theme = Submenu::new(t!("menu-theme"), true);
            for item in &themes {
                theme.append(item)?;
            }
            let scales: Vec<CheckMenuItem> = UiScale::MENU
                .iter()
                .enumerate()
                .map(|(index, choice)| {
                    CheckMenuItem::with_id(
                        format!("{SCALE_PREFIX}{index}"),
                        choice.label(),
                        true,
                        false,
                        None,
                    )
                })
                .collect();
            let scale = Submenu::new(t!("menu-ui-scale"), true);
            for item in &scales {
                scale.append(item)?;
            }
            let view = Submenu::new(t!("menu-view"), true);
            view.append_items(&[&theme, &scale])?;
            let tabs: Vec<CheckMenuItem> = Tab::ALL
                .iter()
                .zip(TAB_KEYS)
                .enumerate()
                .map(|(index, (tab, key))| {
                    CheckMenuItem::with_id(
                        format!("{TAB_PREFIX}{index}"),
                        tab.title(),
                        false,
                        false,
                        Some(Accelerator::new(Modifiers::META | Modifiers::SHIFT, key)),
                    )
                })
                .collect();
            // Minimize, Zoom, and Bring All to Front follow platform
            // convention (F18).
            let window = Submenu::new(t!("menu-window"), true);
            window.append_items(&[
                &PredefinedMenuItem::minimize(None),
                &PredefinedMenuItem::maximize(None),
                &PredefinedMenuItem::separator(),
            ])?;
            for item in &tabs {
                window.append(item)?;
            }
            window.append_items(&[
                &PredefinedMenuItem::separator(),
                &PredefinedMenuItem::bring_all_to_front(None),
            ])?;
            let help = Submenu::new(t!("menu-help"), true);
            for (index, action) in HelpAction::MENU.into_iter().enumerate() {
                if action != HelpAction::About {
                    help.append(&help_item(index, action))?;
                }
            }
            let menu = Menu::new();
            menu.append_items(&[&app, &file, &view, &window, &help])?;
            menu.init_for_nsapp();
            window.set_as_windows_menu_for_nsapp();
            help.set_as_help_menu_for_nsapp();

            // Menu events arrive outside the egui event loop, so wake it up.
            let (sender, events) = mpsc::channel();
            let ctx = ctx.clone();
            MenuEvent::set_event_handler(Some(Arc::new(move |event| {
                let _ = sender.send(event);
                ctx.request_repaint();
            })));

            Ok(Self {
                _menu: menu,
                recent,
                save_as,
                project_settings,
                close,
                themes,
                scales,
                tabs,
                shown: None,
                events,
            })
        }

        /// Brings the enabled items, the Open Recent submenu, and the checked
        /// theme, UI scale, and tab up to date.
        pub fn update(
            &mut self,
            has_project: bool,
            recent: &[RecentProject],
            theme: ThemeChoice,
            scale: UiScale,
            tab: Tab,
        ) {
            // Clicking a check item toggles it, so set every one each time.
            for (item, choice) in self.themes.iter().zip(ThemeChoice::MENU) {
                if item.is_checked() != (choice == theme) {
                    item.set_checked(choice == theme);
                }
            }
            for (item, choice) in self.scales.iter().zip(UiScale::MENU) {
                if item.is_checked() != (choice == scale) {
                    item.set_checked(choice == scale);
                }
            }
            for (item, choice) in self.tabs.iter().zip(Tab::ALL) {
                let checked = has_project && choice == tab;
                if item.is_checked() != checked {
                    item.set_checked(checked);
                }
                if item.is_enabled() != has_project {
                    item.set_enabled(has_project);
                }
            }
            let wanted: (bool, Vec<(RecentProject, bool)>) = (
                has_project,
                recent.iter().map(|r| (r.clone(), r.exists())).collect(),
            );
            if self.shown.as_ref() == Some(&wanted) {
                return;
            }
            self.save_as.set_enabled(has_project);
            self.project_settings.set_enabled(has_project);
            self.close.set_enabled(has_project);

            while self.recent.remove_at(0).is_some() {}
            if wanted.1.is_empty() {
                let none = MenuItem::new(t!("menu-no-recent"), false, None);
                let _ = self.recent.append(&none);
            }
            for (index, (project, exists)) in wanted.1.iter().enumerate() {
                let item = MenuItem::with_id(
                    format!("{RECENT_PREFIX}{index}"),
                    recent_label(project),
                    *exists,
                    None,
                );
                let _ = self.recent.append(&item);
            }
            let _ = self.recent.append(&PredefinedMenuItem::separator());
            let clear = MenuItem::with_id(
                CLEAR_RECENT,
                t!("menu-clear-recent"),
                !wanted.1.is_empty(),
                None,
            );
            let _ = self.recent.append(&clear);
            self.shown = Some(wanted);
        }

        /// The next action picked from the menu, if any.
        pub fn poll(&mut self) -> Option<FileAction> {
            while let Ok(event) = self.events.try_recv() {
                let id = event.id.as_ref();
                let action = match id {
                    "new" => Some(FileAction::New),
                    "open" => Some(FileAction::Open),
                    "save_as" => Some(FileAction::SaveAs),
                    "project_settings" => Some(FileAction::ProjectSettings),
                    "settings" => Some(FileAction::Settings),
                    "close" => Some(FileAction::Close),
                    "quit" => Some(FileAction::Quit),
                    CLEAR_RECENT => Some(FileAction::ClearRecent),
                    _ if id.starts_with(THEME_PREFIX) => id
                        .strip_prefix(THEME_PREFIX)
                        .and_then(|i| i.parse::<usize>().ok())
                        .and_then(|i| ThemeChoice::MENU.get(i))
                        .map(|choice| FileAction::Theme(*choice)),
                    _ if id.starts_with(SCALE_PREFIX) => id
                        .strip_prefix(SCALE_PREFIX)
                        .and_then(|i| i.parse::<usize>().ok())
                        .and_then(|i| UiScale::MENU.get(i))
                        .map(|choice| FileAction::UiScale(*choice)),
                    _ if id.starts_with(TAB_PREFIX) => id
                        .strip_prefix(TAB_PREFIX)
                        .and_then(|i| i.parse::<usize>().ok())
                        .and_then(|i| Tab::ALL.get(i))
                        .map(|tab| FileAction::Tab(*tab)),
                    _ if id.starts_with(HELP_PREFIX) => id
                        .strip_prefix(HELP_PREFIX)
                        .and_then(|i| i.parse::<usize>().ok())
                        .and_then(|i| HelpAction::MENU.get(i))
                        .map(|action| FileAction::Help(*action)),
                    _ => id
                        .strip_prefix(RECENT_PREFIX)
                        .and_then(|i| i.parse::<usize>().ok())
                        .and_then(|i| self.shown.as_ref()?.1.get(i))
                        .map(|(project, _)| FileAction::OpenRecent(project.path.clone())),
                };
                if action.is_some() {
                    return action;
                }
            }
            None
        }
    }
}

#[cfg(all(test, not(target_os = "macos")))]
mod tests {
    use eframe::egui::{Event, RawInput};

    use super::*;

    /// The action the shortcuts read from one key press.
    fn press(key: Key, modifiers: Modifiers, has_project: bool) -> Option<FileAction> {
        press_physical(key, None, modifiers, has_project)
    }

    /// Like [`press`], with the key's place on the keyboard given apart from
    /// the character it types.
    fn press_physical(
        key: Key,
        physical_key: Option<Key>,
        modifiers: Modifiers,
        has_project: bool,
    ) -> Option<FileAction> {
        let ctx = egui::Context::default();
        let input = RawInput {
            events: vec![Event::Key {
                key,
                physical_key,
                pressed: true,
                repeat: false,
                modifiers,
            }],
            ..Default::default()
        };
        let mut action = None;
        let mut output = ctx.run_ui(input, |ui| action = shortcuts(ui.ctx(), has_project));
        // No renderer takes the textures in a test.
        output.textures_delta.clear();
        action
    }

    #[test]
    fn tab_shortcuts_match_f19() {
        let command = Modifiers::COMMAND.plus(Modifiers::SHIFT);
        assert_eq!(
            press(Key::Num1, command, true),
            Some(FileAction::Tab(Tab::Direct))
        );
        assert_eq!(
            press(Key::Num2, command, true),
            Some(FileAction::Tab(Tab::Cinematography))
        );
        assert_eq!(
            press(Key::Num3, command, true),
            Some(FileAction::Tab(Tab::Animation))
        );
        assert_eq!(
            press(Key::Num4, command, true),
            Some(FileAction::Tab(Tab::Export))
        );
        assert_eq!(press(Key::Num5, command, true), None);
        assert_eq!(press(Key::Num1, Modifiers::NONE, true), None);
        assert_eq!(press(Key::Num1, Modifiers::COMMAND, true), None);
        assert_eq!(press(Key::Num1, Modifiers::SHIFT, true), None);
    }

    #[test]
    fn tab_shortcuts_follow_the_physical_key() {
        let command = Modifiers::COMMAND.plus(Modifiers::SHIFT);
        // Shift+1 types `!` on a US layout.
        assert_eq!(
            press_physical(Key::Exclamationmark, Some(Key::Num1), command, true),
            Some(FileAction::Tab(Tab::Direct))
        );
        assert_eq!(
            press_physical(
                Key::Exclamationmark,
                Some(Key::Num1),
                Modifiers::SHIFT,
                true
            ),
            None
        );
    }

    #[test]
    fn tab_shortcuts_need_a_project() {
        let command = Modifiers::COMMAND.plus(Modifiers::SHIFT);
        assert_eq!(press(Key::Num1, command, false), None);
        assert_eq!(
            press(Key::N, Modifiers::COMMAND, false),
            Some(FileAction::New)
        );
    }

    #[test]
    fn settings_shortcut_works_without_a_project() {
        assert_eq!(
            press(Key::Comma, Modifiers::COMMAND, false),
            Some(FileAction::Settings)
        );
    }

    #[test]
    fn every_tab_has_a_listed_shortcut() {
        assert_eq!(tab_shortcut_list().len(), Tab::ALL.len());
    }
}
