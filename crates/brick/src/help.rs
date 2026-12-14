//! The Help menu (F11-F16, F39, F41): the documentation, the keyboard
//! shortcut list, bug reports, feature requests, the log folder, and About
//! Brick.

use std::io;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::thread;

use eframe::egui;

use crate::app::Tab;
use crate::shortcuts::{Outcome, ShortcutsDialog};
use crate::{about, title_card};

/// Where the project lives, linked from About Brick (F16).
pub const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");
/// The documentation on the website, opened from the Help menu (F39).
pub const DOCUMENTATION: &str = concat!(env!("CARGO_PKG_HOMEPAGE"), "docs/");
/// The version shown in About Brick, bug reports, and feature requests (F14,
/// F16, F41).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// The short hash of the commit a development build was built from (B16).
/// Empty in release builds and builds from outside a git clone.
pub const COMMIT: &str = env!("BRICK_COMMIT");
/// When a development build was built, in UTC (B16). Empty in release
/// builds.
pub const BUILT: &str = env!("BRICK_BUILT");

/// The version with, in a development build, the commit and when it was
/// built (B16), as bug reports give it (F14).
pub fn full_version() -> String {
    let build: Vec<&str> = [COMMIT, BUILT]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect();
    if build.is_empty() {
        VERSION.to_owned()
    } else {
        format!("{VERSION} ({})", build.join(", "))
    }
}

/// Something picked from the Help menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelpAction {
    Documentation,
    Shortcuts,
    ReportBug,
    RequestFeature,
    OpenLogFolder,
    About,
}

impl HelpAction {
    /// The Help menu entries in order (F12).
    pub const MENU: [HelpAction; 6] = [
        HelpAction::Documentation,
        HelpAction::Shortcuts,
        HelpAction::ReportBug,
        HelpAction::RequestFeature,
        HelpAction::OpenLogFolder,
        HelpAction::About,
    ];

    pub fn label(self) -> String {
        match self {
            HelpAction::Documentation => t!("menu-documentation"),
            HelpAction::Shortcuts => t!("menu-keyboard-shortcuts"),
            HelpAction::ReportBug => t!("menu-report-bug"),
            HelpAction::RequestFeature => t!("menu-request-feature"),
            HelpAction::OpenLogFolder => t!("menu-open-log-folder"),
            HelpAction::About => t!("menu-about"),
        }
    }
}

/// A dialog opened from the Help menu.
#[derive(Debug, Clone)]
pub enum HelpDialog {
    Shortcuts(Box<ShortcutsDialog>),
    About,
}

/// What a Help dialog asks of the program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HelpOutcome {
    Open,
    Close,
    /// Close, and open Settings at the keyboard shortcuts (K3) searching
    /// for this.
    ChangeShortcuts(String),
}

impl HelpDialog {
    /// The keyboard shortcuts, opened at those of `tab`, the tab shown
    /// (F13).
    pub fn shortcuts(tab: Option<Tab>) -> Self {
        HelpDialog::Shortcuts(Box::new(ShortcutsDialog::new(tab)))
    }

    /// Shows the dialog and says whether it is still open.
    pub fn show(&mut self, ctx: &egui::Context) -> Result<HelpOutcome, String> {
        match self {
            HelpDialog::Shortcuts(dialog) => Ok(match dialog.show(ctx) {
                Outcome::Open => HelpOutcome::Open,
                Outcome::Close => HelpOutcome::Close,
                Outcome::Change(search) => HelpOutcome::ChangeShortcuts(search),
            }),
            HelpDialog::About => {
                let mut close = false;
                let mut error = None;
                let modal = egui::Modal::new(egui::Id::unique("help_dialog"))
                    .frame(title_card::frame(ctx))
                    .show(ctx, |ui| match about::show(ui) {
                        Ok(clicked) => close = clicked,
                        Err(e) => error = Some(e),
                    });
                match error {
                    Some(e) => Err(e),
                    None if close || modal.should_close() => Ok(HelpOutcome::Close),
                    None => Ok(HelpOutcome::Open),
                }
            }
        }
    }
}

/// Opens the bug report form with the version and operating system filled in
/// (F14). The browser does the rest; Brick itself sends nothing (R12).
pub fn report_bug() -> io::Result<()> {
    open_external(&bug_report_url(&os_description()))
}

fn bug_report_url(os: &str) -> String {
    new_issue_url(
        "bug_report.yml",
        &[("version", &full_version()), ("os", os)],
    )
}

/// Opens the feature request form with the version filled in (F41). The
/// browser does the rest; Brick itself sends nothing (R12).
pub fn request_feature() -> io::Result<()> {
    open_external(&feature_request_url())
}

fn feature_request_url() -> String {
    new_issue_url("feature_request.yml", &[("version", &full_version())])
}

/// The new issue page with an issue form of `.github/ISSUE_TEMPLATE` and its
/// fields filled in by id (F14, F41).
fn new_issue_url(template: &str, fields: &[(&str, &str)]) -> String {
    let mut url = format!("{REPOSITORY}/issues/new?template={template}");
    for (id, value) in fields {
        url.push_str(&format!("&{id}={}", percent_encode(value)));
    }
    url
}

/// Encodes everything but the URL unreserved characters.
fn percent_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 3);
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// The operating system's name and version, for bug reports (F14).
pub(crate) fn os_description() -> String {
    os_version().unwrap_or_else(|| std::env::consts::OS.to_owned())
}

#[cfg(target_os = "linux")]
fn os_version() -> Option<String> {
    let release = std::fs::read_to_string("/etc/os-release").ok();
    let name = release
        .as_deref()
        .and_then(|r| r.lines().find_map(|l| l.strip_prefix("PRETTY_NAME=")))
        .map(|n| n.trim_matches('"').to_owned())
        .unwrap_or_else(|| "Linux".to_owned());
    let kernel = std::fs::read_to_string("/proc/sys/kernel/osrelease").ok();
    Some(match kernel {
        Some(k) => format!("{name} (Linux {})", k.trim()),
        None => name,
    })
}

#[cfg(target_os = "macos")]
fn os_version() -> Option<String> {
    let output = Command::new("sw_vers")
        .arg("-productVersion")
        .output()
        .ok()?;
    let version = String::from_utf8(output.stdout).ok()?;
    Some(format!("macOS {}", version.trim()))
}

#[cfg(target_os = "windows")]
fn os_version() -> Option<String> {
    use std::os::windows::process::CommandExt;
    /// Keeps a console window from flashing up.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let output = Command::new("cmd")
        .args(["/c", "ver"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    let version = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    (!version.is_empty()).then_some(version)
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
fn os_version() -> Option<String> {
    None
}

/// The operating system's standard log directory for Brick (B4).
pub fn log_dir() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        directories::BaseDirs::new().map(|dirs| dirs.home_dir().join("Library/Logs/Brick"))
    }
    #[cfg(not(target_os = "macos"))]
    {
        directories::ProjectDirs::from("", "", "Brick").map(|dirs| {
            dirs.state_dir()
                .unwrap_or_else(|| dirs.data_local_dir())
                .join("logs")
        })
    }
}

/// Shows the log directory in the file manager, creating it if no log has
/// been written yet (F15).
pub fn open_log_folder() -> Result<(), String> {
    let dir = log_dir().ok_or_else(|| t!("error-no-log-dir"))?;
    std::fs::create_dir_all(&dir)
        .and_then(|()| open_external(&dir.to_string_lossy()))
        .map_err(|e| {
            t!(
                "error-open-log-folder",
                path = dir.display().to_string(),
                error = e.to_string()
            )
        })
}

/// Opens a URL in the default browser or a folder in the file manager.
pub(crate) fn open_external(target: &str) -> io::Result<()> {
    let mut command = if cfg!(target_os = "macos") {
        Command::new("open")
    } else if cfg!(target_os = "windows") {
        Command::new("explorer")
    } else {
        Command::new("xdg-open")
    };
    let mut child = command
        .arg(target)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    // Reap the opener when it exits so it does not linger.
    thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn development_builds_name_their_commit_and_time() {
        let version = full_version();
        assert!(version.starts_with(VERSION));
        if cfg!(debug_assertions) {
            assert!(BUILT.ends_with(" UTC"), "{BUILT}");
            assert!(version.contains(BUILT), "{version}");
            assert!(version.contains(COMMIT), "{version}");
        } else {
            assert_eq!(version, VERSION);
        }
    }

    /// The value of a field of a URL's query.
    fn query_field<'a>(url: &'a str, id: &str) -> Option<&'a str> {
        let query = url.split_once('?')?.1;
        query
            .split('&')
            .find_map(|pair| pair.strip_prefix(id)?.strip_prefix('='))
    }

    /// Whether an issue form has a field with this id.
    fn form_has_field(form: &str, id: &str) -> bool {
        form.lines().any(|line| line.trim() == format!("id: {id}"))
    }

    #[test]
    fn bug_report_fills_in_the_system() {
        let url = bug_report_url("Plan 9 & friends");
        assert!(url.starts_with("https://github.com/AquaMorph/Brick/issues/new?"));
        assert_eq!(query_field(&url, "template"), Some("bug_report.yml"));
        assert_eq!(
            query_field(&url, "version"),
            Some(percent_encode(&full_version()).as_str())
        );
        assert_eq!(query_field(&url, "os"), Some("Plan%209%20%26%20friends"));
    }

    #[test]
    fn feature_request_fills_in_the_version() {
        let url = feature_request_url();
        assert!(url.starts_with("https://github.com/AquaMorph/Brick/issues/new?"));
        assert_eq!(query_field(&url, "template"), Some("feature_request.yml"));
        assert_eq!(
            query_field(&url, "version"),
            Some(percent_encode(&full_version()).as_str())
        );
    }

    #[test]
    fn the_forms_have_the_fields_brick_fills_in() {
        let bug = include_str!("../../../.github/ISSUE_TEMPLATE/bug_report.yml");
        let feature = include_str!("../../../.github/ISSUE_TEMPLATE/feature_request.yml");
        for (form, url) in [
            (bug, bug_report_url("Linux")),
            (feature, feature_request_url()),
        ] {
            let query = url.split_once('?').unwrap().1;
            for (id, _) in query.split('&').filter_map(|p| p.split_once('=')) {
                if id != "template" {
                    assert!(form_has_field(form, id), "{id} is not in the form");
                }
            }
        }
    }

    #[test]
    fn documentation_is_the_website_docs() {
        assert_eq!(DOCUMENTATION, "https://brick.aquamorph.com/docs/");
    }

    #[test]
    fn percent_encoding_keeps_unreserved_characters() {
        assert_eq!(percent_encode("a-Z_0.~"), "a-Z_0.~");
        assert_eq!(percent_encode("a b/é"), "a%20b%2F%C3%A9");
    }

    #[test]
    fn every_help_action_is_in_the_menu() {
        for action in [
            HelpAction::Documentation,
            HelpAction::Shortcuts,
            HelpAction::ReportBug,
            HelpAction::RequestFeature,
            HelpAction::OpenLogFolder,
            HelpAction::About,
        ] {
            assert!(HelpAction::MENU.contains(&action));
        }
    }
}
