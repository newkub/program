//! Tools use case — wraps the `ToolsOps` port.

use crate::domain::{RunOutput, Tool};
use crate::shared::kernel::Result;

use super::ports::ToolsOps;

/// Dev-tools operations facade.
pub struct ToolsUseCase<A: ToolsOps> {
    adapter: A,
}

impl<A: ToolsOps> ToolsUseCase<A> {
    /// Wrap an adapter.
    pub fn new(adapter: A) -> Self {
        Self { adapter }
    }

    /// All tool rows.
    pub fn list(&self) -> Vec<Tool> {
        self.adapter.list()
    }

    /// Status line.
    pub fn status(&self) -> &str {
        self.adapter.status()
    }

    /// Resolve `name_or_idx` to a row index: decimal index, exact
    /// (case-insensitive) name, or unique name prefix.
    #[must_use]
    pub fn resolve(&self, name_or_idx: &str) -> Option<usize> {
        let rows = self.adapter.list();
        if let Ok(i) = name_or_idx.parse::<usize>() {
            if i < rows.len() {
                return Some(i);
            }
        }
        let want = name_or_idx.trim().to_lowercase();
        if let Some(i) = rows.iter().position(|t| t.name.to_lowercase() == want) {
            return Some(i);
        }
        let mut hits: Vec<usize> = rows
            .iter()
            .enumerate()
            .filter(|(_, t)| t.name.to_lowercase().starts_with(&want))
            .map(|(i, _)| i)
            .collect();
        if hits.len() == 1 {
            hits.pop()
        } else {
            None
        }
    }

    /// Tool name at `idx`.
    #[must_use]
    pub fn name_at(&self, idx: usize) -> Option<String> {
        self.adapter.list().get(idx).map(|t| t.name.clone())
    }

    /// Probe version for row `idx`.
    pub fn check_version(&mut self, idx: usize) {
        self.adapter.check_version(idx);
    }

    /// Run update for row `idx`.
    pub fn update(&self, idx: usize) -> Result<String> {
        self.adapter.update(idx)
    }

    /// Run row `idx` detached.
    pub fn run(&self, idx: usize) -> Result<()> {
        self.adapter.run(idx)
    }

    /// Run `tool` in the foreground; `args` appended, `capture` pipes
    /// output (otherwise stdio inherited). Records usage.
    pub fn exec(&self, tool: &Tool, args: &[String], capture: bool) -> Result<RunOutput> {
        self.adapter.exec(tool, args, capture)
    }

    /// Rescan all sources.
    pub fn rescan(&mut self) {
        self.adapter.rescan();
    }

    /// Pinned tool names.
    pub fn pins(&self) -> Vec<String> {
        self.adapter.pins()
    }

    /// Is `name` pinned?
    #[must_use]
    pub fn pinned(&self, name: &str) -> bool {
        self.adapter.pins().iter().any(|n| n == name)
    }

    /// Pin/unpin `name`.
    pub fn pin(&mut self, name: &str, pinned: bool) {
        self.adapter.pin(name, pinned);
    }

    /// Usage report for today (UTC).
    pub fn usage(&self) -> crate::domain::UsageReport {
        self.adapter.usage()
    }

    /// All recorded usage events.
    pub fn usage_events_all(&self) -> Vec<crate::domain::UsageEvent> {
        self.adapter.usage_events()
    }

    /// Replace the adapter wholesale (background scan result).
    pub fn replace(&mut self, adapter: A) {
        self.adapter = adapter;
    }
}
