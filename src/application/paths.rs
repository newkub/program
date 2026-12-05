//! Data-dir resolution — single source for where cli-tools stores state.
//!
//! Priority: explicit `--data-dir` > `CLI_TOOLS_HOME` env > `~/cli-tools`.
//! Custom tools live in `<data>/tools.toml`, pins in `<data>/pins.json`,
//! usage log in `<data>/usage.jsonl`, settings in `<data>/settings.json`.

use std::path::{Path, PathBuf};

/// Resolve the data dir. `flag` is the `--data-dir` CLI value (if any).
#[must_use]
pub fn data_dir(flag: Option<&Path>) -> PathBuf {
    if let Some(d) = flag {
        if !d.as_os_str().is_empty() {
            return d.to_path_buf();
        }
    }
    if let Ok(d) = std::env::var("CLI_TOOLS_HOME") {
        if !d.trim().is_empty() {
            return PathBuf::from(d);
        }
    }
    home_dir().join("cli-tools")
}

/// `$HOME` on unix, `%USERPROFILE%` on Windows, `.` as last resort.
#[must_use]
pub fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

/// `<data>/tools.toml` — custom `[tools]` definitions.
#[must_use]
pub fn tools_toml(data: &Path) -> PathBuf {
    data.join("tools.toml")
}

/// `<data>/pins.json` — JSON array of pinned tool names.
#[must_use]
pub fn pins_path(data: &Path) -> PathBuf {
    data.join("pins.json")
}

/// `<data>/usage.jsonl` — append-only usage event log.
#[must_use]
pub fn usage_path(data: &Path) -> PathBuf {
    data.join("usage.jsonl")
}

/// `<data>/settings.json`.
#[must_use]
pub fn settings_path(data: &Path) -> PathBuf {
    data.join("settings.json")
}
