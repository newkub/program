//! Settings store — JSON key→value map at `<data-dir>/settings.json`.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde_json::{Map, Value};

/// Settings key→value store.
#[derive(Debug, Default)]
pub struct Settings {
    map: BTreeMap<String, String>,
    path: PathBuf,
}

/// Known setting keys with allowed values.
pub const OPTIONS: &[(&str, &str, &[&str])] = &[
    ("ui.mouse", "Mouse capture", &["off", "on"]),
    ("ui.footer", "Footer hints", &["off", "on"]),
];

impl Settings {
    /// Load settings from `<data-dir>/settings.json` (missing = defaults).
    #[must_use]
    pub fn load(data_dir: &std::path::Path) -> Self {
        let path = crate::application::paths::settings_path(data_dir);
        Self {
            map: read_json(&path),
            path,
        }
    }

    /// Get a value (default `d`).
    #[must_use]
    pub fn get(&self, key: &str, default: &str) -> String {
        self.map.get(key).cloned().unwrap_or_else(|| default.into())
    }

    /// Set + persist.
    pub fn set(&mut self, key: &str, value: &str) {
        let Ok(key) = crate::application::validate::setting_key(key) else {
            return;
        };
        self.map.insert(key, value.into());
        self.save();
    }

    /// Cycle a bool-ish option.
    pub fn toggle(&mut self, key: &str) {
        let cur = self.get(key, "off");
        self.set(key, if cur == "on" { "off" } else { "on" });
    }

    /// All options with current values.
    #[must_use]
    pub fn rows(&self) -> Vec<(String, String, String)> {
        OPTIONS
            .iter()
            .map(|(k, label, _)| (k.to_string(), label.to_string(), self.get(k, "off")))
            .collect()
    }

    fn save(&self) {
        if let Some(p) = self.path.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        let mut o = Map::new();
        for (k, v) in &self.map {
            o.insert(k.clone(), Value::String(v.clone()));
        }
        let _ = std::fs::write(&self.path, Value::Object(o).to_string());
    }
}

/// Read `settings.json` (object of string values).
fn read_json(path: &std::path::Path) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    if let Ok(text) = std::fs::read_to_string(path) {
        if let Ok(Value::Object(o)) = serde_json::from_str::<Value>(&text) {
            for (k, val) in o {
                if let Some(s) = val.as_str() {
                    map.insert(k, s.to_string());
                }
            }
        }
    }
    map
}

impl crate::application::ports::SettingsOps for Settings {
    fn rows(&self) -> Vec<(String, String, String)> {
        Settings::rows(self)
    }
    fn get(&self, key: &str, default: &str) -> String {
        Settings::get(self, key, default)
    }
    fn set(&mut self, key: &str, value: &str) {
        Settings::set(self, key, value);
    }
}
