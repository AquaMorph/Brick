//! The File, View, Capture, Window, and Help menus (F1, F2, F11, F12, F17,
//! F18, F40, U9, U10) and their shortcuts (F10, F19).
//!
//! On macOS the menus live in the system menu bar, which also handles the
//! first shortcut of each entry. On Linux and Windows they are drawn in a
//! menu bar above the tab bar. Every other shortcut is read from egui input
//! (K5).

use std::path::PathBuf;

use eframe::egui;

use crate::app::Tab;
use crate::full_screen_viewer::Choice;
use crate::help::HelpAction;
use crate::keymap::{self, Command, Shortcut};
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
    /// Opens a recent project's folder in the file manager, from the project
    /// picker (P2).
    OpenRecentFolder(PathBuf),
    /// Forgets one recent project, from the project picker (P2).
    RemoveRecent(PathBuf),
    ClearRecent,
    SaveAs,
    /// File > Project Settings (F20).
    ProjectSettings,
    /// Settings, for the application settings (F21).
    Settings,
    /// The monitor picked from View > Full Screen Viewer, or `None` for Off
    /// (U15).
    FullScreenViewer(Option<String>),
    Close,
    Quit,
    Help(HelpAction),
    /// A theme picked from View > Theme (U9).
    Theme(ThemeChoice),
    /// A scale picked from View > UI Scale (U10).
    UiScale(UiScale),
    /// A tab picked from the Window menu (F18).
    Tab(Tab),
    /// The tab after, or before, the one shown (F19).
    NextTab,
    PreviousTab,
    /// Capture this many frames one after another, from the Capture menu
    /// (F40, AT45).
    Capture(u32),
    /// Ask how many frames to capture, from Capture > Custom (F40, AT46).
    CaptureCustom,
}

/// The numbers of frames the Capture menu captures (F40).
pub const CAPTURE_MENU: std::ops::RangeInclusive<u32> = 1..=10;

/// A Capture menu entry capturing `count` frames (F40).
pub fn capture_label(count: u32) -> String {
    t!("menu-capture-frames", count = count)
}

/// The command whose shortcut a Capture menu entry capturing `count`
/// frames shows (F40).
#[cfg(not(target_os = "macos"))]
fn capture_command(count: u32) -> Command {
    match u8::try_from(count) {
        Ok(count) if count > 1 => Command::CaptureFrames(count),
        _ => Command::Capture,
    }
}

/// Whether the Capture menu can be used: on the Animation tab with a
/// project open (F40).
pub fn can_capture(has_project: bool, tab: Tab) -> bool {
    has_project && tab == Tab::Animation
}

/// Reads the File and Window menu shortcuts. They work on every tab, even
/// while a text field has focus (F10, F19). Shortcuts `in_menu` accepts are
/// left to the system menu bar, which reads them itself (K5). Every one
/// pressed since the last frame counts, as a controller's wheel can turn
/// faster than the program draws.
pub fn shortcuts(
    ctx: &egui::Context,
    has_project: bool,
    in_menu: impl Fn(Command, Shortcut) -> bool,
) -> Vec<FileAction> {
    let keymap = keymap::current(ctx);
    let found = ctx.input_mut(|input| {
        keymap.consume(input, |command, shortcut| {
            command.group().everywhere() && !in_menu(command, shortcut)
        })
    });
    found
        .into_iter()
        .filter(|(_, repeat)| !repeat)
        .filter_map(|(command, _)| command_action(command, has_project))
        .collect()
}

/// The action a File or Window menu shortcut stands for, if it can be done.
fn command_action(command: Command, has_project: bool) -> Option<FileAction> {
    match command {
        Command::NewProject => Some(FileAction::New),
        Command::OpenProject => Some(FileAction::Open),
        Command::SaveProjectAs => has_project.then_some(FileAction::SaveAs),
        Command::CloseProject => has_project.then_some(FileAction::Close),
        Command::Settings => Some(FileAction::Settings),
        Command::Quit => Some(FileAction::Quit),
        Command::Tab(tab) => has_project.then_some(FileAction::Tab(tab)),
        Command::NextTab => has_project.then_some(FileAction::NextTab),
        Command::PreviousTab => has_project.then_some(FileAction::PreviousTab),
        _ => None,
    }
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
    viewer: &[Choice],
) -> Option<FileAction> {
    let mut action = None;
    egui::MenuBar::new()
        .style(menu_style)
        .config(egui::containers::menu::MenuConfig::new().style(menu_style))
        .ui(ui, |ui| {
            ui.menu_button(t!("menu-file"), |ui| {
                ui.set_min_width(240.0);
                if menu_item(ui, &t!("menu-new-project"), Command::NewProject, true) {
                    action = Some(FileAction::New);
                }
                if menu_item(ui, &t!("menu-open-project"), Command::OpenProject, true) {
                    action = Some(FileAction::Open);
                }
                ui.menu_button(t!("menu-open-recent"), |ui| {
                    if let Some(picked) = recent_items(ui, recent) {
                        action = Some(picked);
                    }
                });
                ui.separator();
                if menu_item(
                    ui,
                    &t!("menu-save-project-as"),
                    Command::SaveProjectAs,
                    has_project,
                ) {
                    action = Some(FileAction::SaveAs);
                }
                // No shortcut, so it is never opened by accident (F20).
                let settings = egui::Button::new(t!("menu-project-settings"));
                if ui.add_enabled(has_project, settings).clicked() {
                    action = Some(FileAction::ProjectSettings);
                }
                if menu_item(ui, &t!("menu-settings"), Command::Settings, true) {
                    action = Some(FileAction::Settings);
                }
                ui.separator();
                if menu_item(
                    ui,
                    &t!("menu-close-project"),
                    Command::CloseProject,
                    has_project,
                ) {
                    action = Some(FileAction::Close);
                }
                ui.separator();
                if menu_item(ui, &t!("menu-quit"), Command::Quit, true) {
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
                ui.separator();
                ui.menu_button(t!("menu-full-screen-viewer"), |ui| {
                    ui.set_min_width(240.0);
                    for choice in viewer {
                        let atoms = (check_mark(choice.checked), choice.label.as_str());
                        let button = egui::Button::new(atoms);
                        if ui.add_enabled(choice.enabled, button).clicked() {
                            action = Some(FileAction::FullScreenViewer(choice.monitor.clone()));
                        }
                    }
                });
            });
            ui.menu_button(t!("app-settings-capture"), |ui| {
                ui.set_min_width(220.0);
                let enabled = can_capture(has_project, tab);
                for count in CAPTURE_MENU {
                    let command = capture_command(count);
                    if menu_item(ui, &capture_label(count), command, enabled) {
                        action = Some(FileAction::Capture(count));
                    }
                }
                ui.separator();
                if menu_item(
                    ui,
                    &t!("menu-capture-custom"),
                    Command::CaptureCustom,
                    enabled,
                ) {
                    action = Some(FileAction::CaptureCustom);
                }
            });
            ui.menu_button(t!("menu-window"), |ui| {
                ui.set_min_width(240.0);
                for choice in Tab::ALL {
                    let shortcut = keymap::menu_text(ui.ctx(), Command::Tab(choice));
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
/// leaves no gaps between neighboring entries (U1).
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

/// A menu entry showing its command's first shortcut (K5). Returns whether
/// it was clicked.
#[cfg(not(target_os = "macos"))]
fn menu_item(ui: &mut egui::Ui, label: &str, command: Command, enabled: bool) -> bool {
    let shortcut = keymap::menu_text(ui.ctx(), command);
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

    use muda::accelerator::{Accelerator, Modifiers};
    use muda::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};

    use super::{
        CAPTURE_MENU, Choice, Command, FileAction, HelpAction, RecentProject, Shortcut, Tab,
        ThemeChoice, UiScale, can_capture, capture_label, recent_label,
    };
    use crate::keymap::Keymap;

    const CLEAR_RECENT: &str = "clear_recent";
    const RECENT_PREFIX: &str = "recent:";
    const HELP_PREFIX: &str = "help:";
    const THEME_PREFIX: &str = "theme:";
    const SCALE_PREFIX: &str = "scale:";
    const TAB_PREFIX: &str = "tab:";
    const VIEWER_PREFIX: &str = "viewer:";
    const CAPTURE_PREFIX: &str = "capture:";
    const CAPTURE_CUSTOM: &str = "capture_custom";

    /// A menu entry that shows its command's first shortcut (K5).
    enum Entry {
        Item(MenuItem),
        Check(CheckMenuItem),
    }

    impl Entry {
        fn set_accelerator(&self, accelerator: Option<Accelerator>) -> muda::Result<()> {
            match self {
                Entry::Item(item) => item.set_accelerator(accelerator),
                Entry::Check(item) => item.set_accelerator(accelerator),
            }
        }
    }

    pub struct NativeMenu {
        _menu: Menu,
        recent: Submenu,
        save_as: MenuItem,
        project_settings: MenuItem,
        /// The Full Screen Viewer submenu, and what its entries show (U15).
        viewer: Submenu,
        choices: Vec<(Choice, CheckMenuItem)>,
        close: MenuItem,
        /// The View > Theme entries, in [`ThemeChoice::MENU`] order (U9).
        themes: Vec<CheckMenuItem>,
        /// The View > UI Scale entries, in [`UiScale::MENU`] order (U10).
        scales: Vec<CheckMenuItem>,
        /// The Window menu tab entries, in [`Tab::ALL`] order (F18).
        tabs: Vec<CheckMenuItem>,
        /// The Capture menu entries, Custom last (F40).
        captures: Vec<MenuItem>,
        /// The entries with a command's shortcut.
        entries: Vec<(Command, Entry)>,
        /// The shortcut each command's entry shows and reads, so egui input
        /// leaves it alone (K5).
        accelerators: Vec<(Command, Shortcut)>,
        /// The shortcuts the entries were last given, `Some(None)` for none.
        shown_keymap: Option<Option<Keymap>>,
        /// What the menu currently shows, to rebuild it only on change.
        shown: Option<(bool, Vec<(RecentProject, bool)>)>,
        events: mpsc::Receiver<MenuEvent>,
    }

    /// The menu accelerator of a shortcut, or `None` when the menu bar
    /// cannot show its key, which egui input then reads instead.
    fn accelerator(shortcut: Shortcut) -> Option<Accelerator> {
        use eframe::egui::Key;
        let mut mods = Modifiers::empty();
        for (held, modifier) in [
            (shortcut.command, Modifiers::META),
            (shortcut.ctrl, Modifiers::CONTROL),
            (shortcut.alt, Modifiers::ALT),
            (shortcut.shift, Modifiers::SHIFT),
        ] {
            if held {
                mods |= modifier;
            }
        }
        let name = match shortcut.single_key()? {
            Key::Equals => "Equal",
            Key::OpenBracket => "BracketLeft",
            Key::CloseBracket => "BracketRight",
            Key::Backtick => "Backquote",
            key => key.name(),
        };
        let code = name.parse::<Accelerator>().ok()?.key();
        Some(Accelerator::new(mods, code))
    }

    impl NativeMenu {
        /// Installs the menu bar. Must run on the main thread after the
        /// application has launched. The shortcuts are shown once
        /// [`Self::update`] is called.
        pub fn install(ctx: &eframe::egui::Context) -> muda::Result<Self> {
            let new = MenuItem::with_id("new", t!("menu-new-project"), true, None);
            let open = MenuItem::with_id("open", t!("menu-open-project"), true, None);
            let recent = Submenu::new(t!("menu-open-recent"), true);
            let save_as = MenuItem::with_id("save_as", t!("menu-save-project-as"), false, None);
            // No shortcut, so it is never opened by accident (F20).
            let project_settings =
                MenuItem::with_id("project_settings", t!("menu-project-settings"), false, None);
            let viewer = Submenu::new(t!("menu-full-screen-viewer"), true);
            let close = MenuItem::with_id("close", t!("menu-close-project"), false, None);
            let quit = MenuItem::with_id("quit", t!("menu-quit-brick"), true, None);
            // Settings goes in the application menu on macOS (F21).
            let settings = MenuItem::with_id("settings", t!("menu-settings"), true, None);

            let help_item = |index: usize, action: HelpAction| {
                MenuItem::with_id(format!("{HELP_PREFIX}{index}"), action.label(), true, None)
            };
            // About Brick goes in the application menu on macOS (F12).
            #[expect(clippy::expect_used, reason = "HelpAction::MENU is a constant")]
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
            view.append_items(&[&theme, &scale, &PredefinedMenuItem::separator(), &viewer])?;
            let mut captures: Vec<MenuItem> = CAPTURE_MENU
                .map(|count| {
                    MenuItem::with_id(
                        format!("{CAPTURE_PREFIX}{count}"),
                        capture_label(count),
                        false,
                        None,
                    )
                })
                .collect();
            let capture = Submenu::new(t!("app-settings-capture"), true);
            for item in &captures {
                capture.append(item)?;
            }
            let custom = MenuItem::with_id(CAPTURE_CUSTOM, t!("menu-capture-custom"), false, None);
            capture.append_items(&[&PredefinedMenuItem::separator(), &custom])?;
            captures.push(custom);
            let tabs: Vec<CheckMenuItem> = Tab::ALL
                .iter()
                .enumerate()
                .map(|(index, tab)| {
                    CheckMenuItem::with_id(
                        format!("{TAB_PREFIX}{index}"),
                        tab.title(),
                        false,
                        false,
                        None,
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
            menu.append_items(&[&app, &file, &view, &capture, &window, &help])?;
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

            let mut entries = vec![
                (Command::NewProject, Entry::Item(new)),
                (Command::OpenProject, Entry::Item(open)),
                (Command::SaveProjectAs, Entry::Item(save_as.clone())),
                (Command::CloseProject, Entry::Item(close.clone())),
                (Command::Settings, Entry::Item(settings)),
                (Command::Quit, Entry::Item(quit)),
            ];
            for (tab, item) in Tab::ALL.into_iter().zip(&tabs) {
                entries.push((Command::Tab(tab), Entry::Check(item.clone())));
            }

            Ok(Self {
                _menu: menu,
                recent,
                save_as,
                project_settings,
                viewer,
                choices: Vec::new(),
                close,
                themes,
                scales,
                tabs,
                captures,
                entries,
                accelerators: Vec::new(),
                shown_keymap: None,
                shown: None,
                events,
            })
        }

        /// Whether the menu bar reads `shortcut` for `command` itself (K5).
        pub fn handles(&self, command: Command, shortcut: Shortcut) -> bool {
            self.accelerators.contains(&(command, shortcut))
        }

        /// Gives each entry its command's first shortcut, or none while
        /// `keymap` is `None`, so a shortcut being recorded in Settings
        /// reaches the program instead of the menu (K3, K5).
        fn update_accelerators(&mut self, keymap: Option<&Keymap>) {
            if self.shown_keymap.as_ref().map(Option::as_ref) == Some(keymap) {
                return;
            }
            self.accelerators.clear();
            for (command, entry) in &self.entries {
                let first = keymap.and_then(|k| k.get(*command).first().copied());
                let accelerator = first.and_then(accelerator);
                if let (Some(shortcut), Some(_)) = (first, &accelerator) {
                    self.accelerators.push((*command, shortcut));
                }
                let _ = entry.set_accelerator(accelerator);
            }
            self.shown_keymap = Some(keymap.cloned());
        }

        /// Brings the shortcuts, the enabled items, the Open Recent submenu,
        /// and the checked theme, UI scale, and tab up to date.
        pub fn update(
            &mut self,
            has_project: bool,
            recent: &[RecentProject],
            theme: ThemeChoice,
            scale: UiScale,
            tab: Tab,
            keymap: Option<&Keymap>,
        ) {
            self.update_accelerators(keymap);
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
            let capture = can_capture(has_project, tab);
            for item in &self.captures {
                if item.is_enabled() != capture {
                    item.set_enabled(capture);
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

        /// Brings the Full Screen Viewer submenu up to date (U15).
        pub fn update_viewer(&mut self, choices: Vec<Choice>) {
            // Clicking a check item toggles it, so its mark is checked each
            // time.
            if self.choices.len() == choices.len()
                && (self.choices.iter().zip(&choices))
                    .all(|((shown, item), c)| shown == c && item.is_checked() == c.checked)
            {
                return;
            }
            while self.viewer.remove_at(0).is_some() {}
            self.choices = choices
                .into_iter()
                .enumerate()
                .map(|(index, choice)| {
                    let id = format!("{VIEWER_PREFIX}{index}");
                    let item = CheckMenuItem::with_id(
                        id,
                        &choice.label,
                        choice.enabled,
                        choice.checked,
                        None,
                    );
                    let _ = self.viewer.append(&item);
                    (choice, item)
                })
                .collect();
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
                    CAPTURE_CUSTOM => Some(FileAction::CaptureCustom),
                    _ if id.starts_with(CAPTURE_PREFIX) => id
                        .strip_prefix(CAPTURE_PREFIX)
                        .and_then(|n| n.parse::<u32>().ok())
                        .filter(|n| CAPTURE_MENU.contains(n))
                        .map(FileAction::Capture),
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
                    _ if id.starts_with(VIEWER_PREFIX) => id
                        .strip_prefix(VIEWER_PREFIX)
                        .and_then(|i| i.parse::<usize>().ok())
                        .and_then(|i| self.choices.get(i))
                        .map(|(choice, _)| FileAction::FullScreenViewer(choice.monitor.clone())),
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

#[cfg(test)]
mod tests {
    use eframe::egui::{Event, Key, Modifiers, RawInput};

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
        crate::ui_test::run(&ctx, input, |ui| {
            action = shortcuts(ui.ctx(), has_project, |_, _| false).pop();
        });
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
            Some(FileAction::Tab(Tab::Audio))
        );
        assert_eq!(
            press(Key::Num3, command, true),
            Some(FileAction::Tab(Tab::Lighting))
        );
        assert_eq!(
            press(Key::Num4, command, true),
            Some(FileAction::Tab(Tab::Cinematography))
        );
        assert_eq!(
            press(Key::Num5, command, true),
            Some(FileAction::Tab(Tab::Moco))
        );
        assert_eq!(
            press(Key::Num6, command, true),
            Some(FileAction::Tab(Tab::Animation))
        );
        assert_eq!(
            press(Key::Num7, command, true),
            Some(FileAction::Tab(Tab::Export))
        );
        assert_eq!(press(Key::Num8, command, true), None);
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
    fn shortcuts_follow_the_keymap() {
        let ctx = egui::Context::default();
        let mut keymap = keymap::Keymap::default();
        keymap
            .add(Command::NewProject, Shortcut::key(Key::F2))
            .unwrap();
        keymap.remove(Command::Quit, Shortcut::key(Key::Q).with_command());
        keymap::install(&ctx, keymap);
        let press = |key, modifiers, in_menu: &dyn Fn(Command, Shortcut) -> bool| {
            let input = RawInput {
                events: vec![crate::ui_test::key(key, modifiers, true)],
                ..Default::default()
            };
            let mut action = None;
            crate::ui_test::run(&ctx, input, |ui| {
                action = shortcuts(ui.ctx(), true, in_menu).pop();
            });
            let release = RawInput {
                events: vec![crate::ui_test::key(key, modifiers, false)],
                ..Default::default()
            };
            crate::ui_test::run(&ctx, release, |_| {});
            action
        };
        let none = |_, _| false;
        // Every shortcut of a command works.
        assert_eq!(
            press(Key::F2, Modifiers::NONE, &none),
            Some(FileAction::New)
        );
        assert_eq!(
            press(Key::N, Modifiers::COMMAND, &none),
            Some(FileAction::New)
        );
        assert_eq!(press(Key::Q, Modifiers::COMMAND, &none), None);
        // A shortcut the system menu bar reads is left to it.
        let menu = |command, shortcut| {
            command == Command::NewProject && shortcut == Shortcut::key(Key::N).with_command()
        };
        assert_eq!(press(Key::N, Modifiers::COMMAND, &menu), None);
        assert_eq!(
            press(Key::F2, Modifiers::NONE, &menu),
            Some(FileAction::New)
        );
    }

    #[test]
    fn file_shortcuts_match_f10() {
        let command = Modifiers::COMMAND;
        let shifted = command.plus(Modifiers::SHIFT);
        assert_eq!(press(Key::N, command, true), Some(FileAction::New));
        assert_eq!(press(Key::O, command, true), Some(FileAction::Open));
        assert_eq!(press(Key::S, shifted, true), Some(FileAction::SaveAs));
        assert_eq!(press(Key::W, command, true), Some(FileAction::Close));
        assert_eq!(press(Key::Comma, command, true), Some(FileAction::Settings));
        assert_eq!(press(Key::Q, command, true), Some(FileAction::Quit));
        // Saving and closing need a project open; quitting does not.
        assert_eq!(press(Key::S, shifted, false), None);
        assert_eq!(press(Key::W, command, false), None);
        assert_eq!(press(Key::Q, command, false), Some(FileAction::Quit));
    }

    #[test]
    fn settings_shortcut_works_without_a_project() {
        assert_eq!(
            press(Key::Comma, Modifiers::COMMAND, false),
            Some(FileAction::Settings)
        );
    }
}
