//! A controller's settings kept in a file, to load onto it, or another
//! board, later (MC11).

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::Snapshot;
use crate::protocol::config_requests;

/// The extension of a file of a controller's settings.
pub const EXTENSION: &str = "toml";

/// A controller's settings and each axis's, as `config` gives them (MF11).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    /// The board they were read from, such as `teensy40`, for a person.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub board: String,
    /// The controller's own, but its name, which stays the board's.
    #[serde(default)]
    pub controller: BTreeMap<String, String>,
    /// Each axis's, by its number.
    #[serde(default)]
    pub axes: BTreeMap<String, BTreeMap<String, String>>,
}

impl Settings {
    /// The settings of the controller `snapshot` is of.
    pub fn of(snapshot: &Snapshot) -> Settings {
        Settings {
            board: snapshot
                .info
                .as_ref()
                .map(|info| info.board.clone())
                .unwrap_or_default(),
            controller: snapshot
                .controller
                .fields
                .iter()
                .filter(|(key, _)| key != "name")
                .cloned()
                .collect(),
            axes: snapshot
                .axes
                .iter()
                .map(|(axis, config)| (axis.to_string(), config.fields.iter().cloned().collect()))
                .collect(),
        }
    }

    pub fn read(path: &Path) -> Result<Settings, String> {
        let text = std::fs::read_to_string(path).map_err(|e| {
            t!(
                "moco-settings-read",
                file = path.display().to_string(),
                error = e.to_string()
            )
        })?;
        toml::from_str(&text).map_err(|e| {
            t!(
                "moco-settings-read",
                file = path.display().to_string(),
                error = e.to_string()
            )
        })
    }

    pub fn write(&self, path: &Path) -> Result<(), String> {
        let text = toml::to_string(self).map_err(|e| e.to_string())?;
        std::fs::write(path, text).map_err(|e| {
            t!(
                "moco-settings-write",
                file = path.display().to_string(),
                error = e.to_string()
            )
        })
    }

    /// The `config` requests that make the controller `snapshot` is of
    /// hold these settings, setting only those that differ, and only for
    /// axes it has (MF11). An axis's driver goes before its own settings.
    pub fn requests(&self, snapshot: &Snapshot) -> Vec<String> {
        let differ = |wanted: &BTreeMap<String, String>, has: &[(String, String)]| {
            // In the order the controller gives them, then any others.
            let mut values: Vec<(String, String)> = has
                .iter()
                .filter_map(|(key, value)| {
                    let want = wanted.get(key)?;
                    (want != value).then(|| (key.clone(), want.clone()))
                })
                .collect();
            for (key, value) in wanted {
                if !has.iter().any(|(k, _)| k == key) {
                    values.push((key.clone(), value.clone()));
                }
            }
            values
        };
        let mut controller = self.controller.clone();
        controller.remove("name");
        let mut requests = config_requests(None, &differ(&controller, &snapshot.controller.fields));
        for (axis, config) in &snapshot.axes {
            if let Some(wanted) = self.axes.get(&axis.to_string()) {
                let mut values = differ(wanted, &config.fields);
                // A driver changed starts its settings from the board's
                // defaults, so all of them are given after it.
                if values.iter().any(|(key, _)| key == "driver") {
                    values = wanted.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
                }
                requests.extend(config_requests(Some(*axis), &values));
            }
        }
        requests
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{AxisConfig, ControllerConfig};

    fn words(text: &str) -> Vec<String> {
        text.split(' ').map(str::to_owned).collect()
    }

    fn snapshot() -> Snapshot {
        let mut snapshot = Snapshot {
            controller: ControllerConfig::parse(&words("name=slider jog=1000")),
            ..Snapshot::default()
        };
        snapshot.axes.insert(
            1,
            AxisConfig::parse(&words(
                "axis=1 driver=stepdir ready=1 step=2 dir=3 en=- steplow=0 reverse=0 enhigh=0 \
                 speed=2000 accel=4000 min=-1000000000 max=1000000000 scale=1 unit=- name=- settle=0 backlash=40",
            ))
            .unwrap(),
        );
        snapshot
    }

    #[test]
    fn settings_are_kept_and_loaded_without_the_name() {
        let board = snapshot();
        let mut settings = Settings::of(&board);
        assert!(!settings.controller.contains_key("name"));
        let dir = std::env::temp_dir().join(format!("brick-moco-settings-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("rig.toml");
        settings.write(&path).unwrap();
        assert_eq!(Settings::read(&path).unwrap(), settings);
        std::fs::remove_dir_all(&dir).unwrap();
        // Nothing differs, so nothing is sent.
        assert!(settings.requests(&board).is_empty());
        settings
            .axes
            .get_mut("1")
            .unwrap()
            .insert("speed".into(), "6000".into());
        settings.controller.insert("jog".into(), "500".into());
        settings.controller.insert("name".into(), "other".into());
        // Axes the board does not have are left out.
        settings
            .axes
            .insert("9".into(), BTreeMap::from([("speed".into(), "1".into())]));
        assert_eq!(
            settings.requests(&board),
            ["config jog=500", "config 1 speed=6000"]
        );
    }

    /// MF11: a changed driver takes the board's own pins and limits, so all
    /// of an axis's settings follow it, also those that already matched. One
    /// left out would drive another wire than the one saved.
    #[test]
    fn a_changed_driver_has_every_setting_sent_after_it() {
        let mut board = snapshot();
        let wanted = Settings::of(&board);
        for (key, value) in &mut board.axes.get_mut(&1).unwrap().fields {
            if key == "driver" {
                *value = "none".into();
            }
        }
        let requests = wanted.requests(&board);
        assert!(
            requests[0].starts_with("config 1 driver=stepdir"),
            "{requests:?}"
        );
        let sent: Vec<&str> = requests.iter().flat_map(|r| r.split(' ').skip(2)).collect();
        for (key, value) in &wanted.axes["1"] {
            let setting = format!("{key}={value}");
            assert_eq!(
                sent.iter().filter(|word| **word == setting).count(),
                1,
                "{setting}: {requests:?}"
            );
        }
        assert!(requests.iter().all(|r| r.starts_with("config 1 ")));
    }
}
