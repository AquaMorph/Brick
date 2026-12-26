//! Brick's own folders for its settings (P11) and logs (B4), in the
//! operating system's standard places. They must stay where they are, or the
//! next version starts without the settings people have.

use std::path::PathBuf;

/// The folder the application settings are in (P11), or `None` when the
/// platform has no config directory.
pub fn config_dir() -> Option<PathBuf> {
    let dir = dirs::config_dir()?;
    Some(if cfg!(target_os = "macos") {
        dir.join("Brick")
    } else if cfg!(windows) {
        dir.join(r"Brick\config")
    } else {
        dir.join("brick")
    })
}

/// The operating system's standard log directory for Brick (B4).
pub fn log_dir() -> Option<PathBuf> {
    if cfg!(target_os = "macos") {
        Some(dirs::home_dir()?.join("Library/Logs/Brick"))
    } else if cfg!(windows) {
        Some(dirs::data_local_dir()?.join(r"Brick\data\logs"))
    } else {
        Some(dirs::state_dir()?.join("brick/logs"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The folder an environment variable names, when it is a full path.
    #[cfg(not(target_os = "macos"))]
    fn variable(name: &str) -> Option<PathBuf> {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn settings_and_logs_stay_where_they_are() {
        let home = dirs::home_dir().unwrap();
        assert_eq!(
            config_dir().unwrap(),
            home.join("Library/Application Support/Brick")
        );
        assert_eq!(log_dir().unwrap(), home.join("Library/Logs/Brick"));
    }

    #[test]
    #[cfg(windows)]
    fn settings_and_logs_stay_where_they_are() {
        let roaming = variable("APPDATA").unwrap();
        let local = variable("LOCALAPPDATA").unwrap();
        assert_eq!(config_dir().unwrap(), roaming.join(r"Brick\config"));
        assert_eq!(log_dir().unwrap(), local.join(r"Brick\data\logs"));
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn settings_and_logs_stay_where_they_are() {
        let home = dirs::home_dir().unwrap();
        let config = variable("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config"));
        let state = variable("XDG_STATE_HOME").unwrap_or_else(|| home.join(".local/state"));
        assert_eq!(config_dir().unwrap(), config.join("brick"));
        assert_eq!(log_dir().unwrap(), state.join("brick/logs"));
    }
}
