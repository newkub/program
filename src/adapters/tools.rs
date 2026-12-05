//! Dev tools list — aggregates global packages from package managers
//! (cargo/npm/bun/scoop/winget/mise/brew/pipx, any OS) plus custom
//! `<data-dir>/tools.toml` `[tools]` entries. Pins persist to
//! `<data-dir>/pins.json`; run/update/check events are appended to
//! `<data-dir>/usage.jsonl`.
//!
//! Process execution lives in `tools_exec`; `tools.toml` parsing in
//! `tools_toml` — this file owns list assembly + JSON stores.

use std::path::{Path, PathBuf};

use crate::domain::{now_ts, utc_day, usage_report, RunOutput, Tool, UsageEvent, UsageReport};
use crate::shared::kernel::{Error, Result};

use super::tools_exec as exec;
use super::tools_sources as src;
use super::tools_toml;

/// Aggregated tool list + data-dir-backed stores (pins, usage log).
#[derive(Debug)]
pub struct ToolList {
    tools: Vec<Tool>,
    status: String,
    data_dir: PathBuf,
}

impl ToolList {
    /// Scan all package managers + `tools.toml` under `data_dir`.
    #[must_use]
    pub fn load(data_dir: &Path) -> Self {
        let mut list = Self {
            tools: vec![],
            status: String::new(),
            data_dir: data_dir.to_path_buf(),
        };
        let mut push = |source: &str, pkgs: Vec<src::Pkg>| {
            for p in pkgs {
                list.tools.push(Tool {
                    name: p.name.clone(),
                    desc: format!("{source} package"),
                    commands: vec![p.name.clone()],
                    version: p.version,
                    source: source.into(),
                    update: p.update,
                    location: crate::adapters::tools_sources::location_for(source, &p.name),
                    group: String::new(),
                    env: Default::default(),
                });
            }
        };
        push("cargo", src::cargo());
        push("npm", src::npm());
        push("bun", src::bun());
        push("scoop", src::scoop());
        push("winget", src::winget());
        push("mise", src::mise());
        push("brew", src::brew());
        push("pipx", src::pipx());
        for t in tools_toml::load(data_dir) {
            list.tools.push(t);
        }
        for t in list.tools.iter_mut() {
            if t.location.is_empty() {
                t.location = crate::adapters::tools_sources::location_for(&t.source, &t.name);
            }
        }
        list.tools.sort_by(|a, b| a.name.cmp(&b.name));
        list.status = format!("{} tools", list.tools.len());
        list
    }

    /// Empty list — used while a background scan is in flight.
    #[must_use]
    pub fn empty(data_dir: &Path) -> Self {
        Self {
            tools: vec![],
            status: "scanning…".into(),
            data_dir: data_dir.to_path_buf(),
        }
    }

    /// Probe `<cmd> --version` for `idx`.
    pub fn check_version(&mut self, idx: usize) {
        let Some(t) = self.tools.get(idx) else { return };
        if t.commands.is_empty() {
            return;
        }
        let tool = t.clone();
        let version = exec::probe_version(&tool).unwrap_or_else(|_| "?".into());
        let name = self.tools[idx].name.clone();
        self.tools[idx].version = version;
        exec::record_usage(&self.data_dir, "check", &name, true);
    }

    /// Run update for `idx`; returns output tail.
    pub fn update(&self, idx: usize) -> Result<String> {
        let Some(t) = self.tools.get(idx) else {
            return Err(Error::Tool("no tool".into()));
        };
        let name = t.name.clone();
        if t.update.is_empty() {
            return Err(Error::Tool("no update command".into()));
        }
        let tool = t.clone();
        let out = exec::run_shell(&tool.update, &tool.env, std::time::Duration::from_secs(300));
        exec::record_usage(&self.data_dir, "update", &name, out.is_ok());
        out
    }

    /// Run row `idx` detached (TUI `x`).
    pub fn run(&self, idx: usize) -> Result<()> {
        let Some(t) = self.tools.get(idx) else {
            return Err(Error::Tool("no tool".into()));
        };
        exec::run_detached(&self.data_dir, t)
    }

    /// Run `tool` in the foreground; `args` appended, `capture` pipes
    /// output into [`RunOutput::output`] (otherwise stdio inherited).
    /// Records a `run` usage event.
    pub fn exec(&self, tool: &Tool, args: &[String], capture: bool) -> Result<RunOutput> {
        exec::run_tool(&self.data_dir, tool, args, capture)
    }

    /// Pinned tool names from `<data>/pins.json`.
    #[must_use]
    pub fn pins(&self) -> Vec<String> {
        let path = crate::application::paths::pins_path(&self.data_dir);
        std::fs::read_to_string(&path)
            .ok()
            .and_then(|t| serde_json::from_str::<Vec<String>>(&t).ok())
            .unwrap_or_default()
    }

    /// Pin/unpin `name`, persisting `pins.json`.
    pub fn pin(&mut self, name: &str, pinned: bool) {
        let mut pins = self.pins();
        if let Some(i) = pins.iter().position(|n| n == name) {
            if !pinned {
                pins.remove(i);
            }
        } else if pinned {
            pins.push(name.to_string());
            pins.sort();
        }
        let path = crate::application::paths::pins_path(&self.data_dir);
        if let Some(p) = path.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        let _ = std::fs::write(&path, serde_json::to_string(&pins).unwrap_or_default());
    }

    /// Usage report for today (UTC) from `usage.jsonl`.
    #[must_use]
    pub fn usage(&self) -> UsageReport {
        let events = self.usage_events();
        usage_report(utc_day(now_ts()), &events)
    }

    /// All usage events (newest file order preserved).
    #[must_use]
    pub fn usage_events(&self) -> Vec<UsageEvent> {
        let path = crate::application::paths::usage_path(&self.data_dir);
        let Ok(text) = std::fs::read_to_string(&path) else {
            return vec![];
        };
        text.lines()
            .filter_map(|l| serde_json::from_str::<UsageEvent>(l).ok())
            .collect()
    }
}

impl crate::application::ports::ToolsOps for ToolList {
    fn list(&self) -> Vec<Tool> {
        self.tools.clone()
    }
    fn status(&self) -> &str {
        &self.status
    }
    fn check_version(&mut self, idx: usize) {
        ToolList::check_version(self, idx);
    }
    fn update(&self, idx: usize) -> Result<String> {
        ToolList::update(self, idx)
    }
    fn run(&self, idx: usize) -> Result<()> {
        ToolList::run(self, idx)
    }
    fn exec(&self, tool: &Tool, args: &[String], capture: bool) -> Result<RunOutput> {
        ToolList::exec(self, tool, args, capture)
    }
    fn rescan(&mut self) {
        *self = ToolList::load(&self.data_dir);
    }
    fn pins(&self) -> Vec<String> {
        ToolList::pins(self)
    }
    fn pin(&mut self, name: &str, pinned: bool) {
        ToolList::pin(self, name, pinned)
    }
    fn usage(&self) -> UsageReport {
        ToolList::usage(self)
    }
    fn usage_events(&self) -> Vec<UsageEvent> {
        ToolList::usage_events(self)
    }
}
