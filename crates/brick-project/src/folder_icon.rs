//! The files that give a project's folder its icon (P17), which the
//! program writes and a copy of the project leaves out (F6).

/// Where Finder keeps a folder's own icon, on macOS.
pub const MACOS_ICON: &str = "Icon\r";
/// What has Explorer show a folder's icon, and the icon, on Windows.
pub const WINDOWS_DESKTOP_INI: &str = "desktop.ini";
pub const WINDOWS_ICON: &str = ".brick-folder.ico";
/// The icon Dolphin and Nautilus are pointed at, on Linux.
pub const LINUX_ICON: &str = ".brick-folder.png";

/// The files at the root of a project that hold its folder's icon, on any
/// system. Save Project As leaves them out (F6), as they only work beside
/// the system's own marks on the folder, which a copy does not have; the
/// copy gets its own icon when it is opened.
pub const FILES: [&str; 4] = [MACOS_ICON, WINDOWS_DESKTOP_INI, WINDOWS_ICON, LINUX_ICON];
