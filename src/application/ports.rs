//! Port traits — the boundary between application logic and adapters.

use crate::domain::{RunOutput, Tool, UsageEvent, UsageReport};
use crate::shared::kernel::Result;

/// Dev-tools backend port.
pub trait ToolsOps {
    /// All tool rows (sorted by name).
    fn list(&self) -> Vec<Tool>;
    /// Status line (`"N tools"`).
    fn status(&self) -> &str;
    /// Probe `<cmd> --version` for row `idx` (updates `version`).
    fn check_version(&mut self, idx: usize);
    /// Run update command for row `idx`; returns output tail.
    fn update(&self, idx: usize) -> Result<String>;
    /// Run row `idx` first command detached.
    fn run(&self, idx: usize) -> Result<()>;
    /// Run `tool` in the foreground; `args` appended to the command,
    /// `capture` pipes stdout+stderr into [`RunOutput::output`]
    /// (otherwise stdio is inherited). Records a `run` usage event.
    fn exec(&self, tool: &Tool, args: &[String], capture: bool) -> Result<RunOutput>;
    /// Rescan all sources.
    fn rescan(&mut self);
    /// Pinned tool names.
    fn pins(&self) -> Vec<String>;
    /// Pin/unpin `name`.
    fn pin(&mut self, name: &str, pinned: bool);
    /// Usage report for today (UTC).
    fn usage(&self) -> UsageReport;
    /// All recorded usage events (for `--all` / JSON dumps).
    fn usage_events(&self) -> Vec<UsageEvent>;
}

/// Settings backend port.
pub trait SettingsOps {
    /// All `(key, label, current)` rows.
    fn rows(&self) -> Vec<(String, String, String)>;
    /// Current value.
    fn get(&self, key: &str, default: &str) -> String;
    /// Persist a value.
    fn set(&mut self, key: &str, value: &str);
}
