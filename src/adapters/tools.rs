//! Dev tools list — aggregates global packages from package managers
//! (cargo/npm/bun/scoop/winget/mise/brew/pipx, any OS) plus custom
//! `<data-dir>/tools.toml` `[tools]` entries:
//! `name = "desc ;; cmd ;; update-cmd"`.
//! Pins persist to `<data-dir>/pins.json`; run/update/check events are
//! appended to `<data-dir>/usage.jsonl`.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::domain::{now_ts, utc_day, usage_report, Tool, UsageEvent, UsageReport};
use crate::shared::kernel::{Error, Result};

use super::tools_sources as src;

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
        for t in custom_tools(data_dir) {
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
        let cmd = t.commands.first().cloned().unwrap_or_default();
        if cmd.is_empty() {
            return;
        }
        let version = probe_version(&cmd).unwrap_or_else(|_| "?".into());
        let name = self.tools[idx].name.clone();
        self.tools[idx].version = version;
        self.record("check", &name, true);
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
        let cmd = t.update.clone();
        let out = run_shell(&cmd, std::time::Duration::from_secs(300));
        self.record("update", &name, out.is_ok());
        out
    }

    /// Run the tool's first command detached.
    pub fn run(&self, idx: usize) -> Result<()> {
        let Some(t) = self.tools.get(idx) else {
            return Err(Error::Tool("no tool".into()));
        };
        let Some(cmd) = t.commands.first() else {
            return Err(Error::Tool("no command".into()));
        };
        #[cfg(windows)]
        let status = Command::new("cmd")
            .args(["/c", "start", "", cmd])
            .spawn()
            .map(|_| ());
        #[cfg(not(windows))]
        let status = Command::new("sh").args(["-c", cmd]).spawn().map(|_| ());
        let res = status.map_err(|e| Error::Tool(format!("run: {e}")));
        self.record("run", &t.name, res.is_ok());
        res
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

    /// Append one event to `usage.jsonl`.
    fn record(&self, action: &str, tool: &str, ok: bool) {
        let path = crate::application::paths::usage_path(&self.data_dir);
        if let Some(p) = path.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        let ev = UsageEvent {
            ts: now_ts(),
            tool: tool.to_string(),
            action: action.to_string(),
            ok,
        };
        if let Ok(line) = serde_json::to_string(&ev) {
            use std::io::Write;
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
                let _ = writeln!(f, "{line}");
            }
        }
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
    fn rescan(&mut self) {
        *self = ToolList::load(&self.data_dir);
    }
    fn pins(&self) -> Vec<String> {
        ToolList::pins(self)
    }
    fn pin(&mut self, name: &str, pinned: bool) {
        ToolList::pin(self, name, pinned);
    }
    fn usage(&self) -> UsageReport {
        ToolList::usage(self)
    }
    fn usage_events(&self) -> Vec<UsageEvent> {
        ToolList::usage_events(self)
    }
}

/// Custom tools from `<data>/tools.toml` `[tools]` —
/// `name = "desc ;; cmd ;; update"`.
fn custom_tools(data_dir: &Path) -> Vec<Tool> {
    let mut out = vec![];
    let mut in_tools = false;
    let Ok(text) = std::fs::read_to_string(crate::application::paths::tools_toml(data_dir))
    else {
        return out;
    };
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_tools = line == "[tools]";
            continue;
        }
        if !in_tools {
            continue;
        }
        let Some((name, val)) = line.split_once('=') else {
            continue;
        };
        let val = val.trim().trim_matches('"');
        let parts: Vec<&str> = val.split(";;").map(str::trim).collect();
        out.push(Tool {
            name: name.trim().to_string(),
            desc: parts.first().copied().unwrap_or("").to_string(),
            commands: parts
                .get(1)
                .map(|c| vec![c.to_string()])
                .unwrap_or_default(),
            version: String::new(),
            source: "custom".into(),
            update: parts.get(2).copied().unwrap_or("").to_string(),
            location: String::new(),
        });
    }
    out
}

/// `<cmd> --version` first line, 5s timeout.
fn probe_version(cmd: &str) -> Result<String> {
    let line = run_shell(&format!("{cmd} --version"), std::time::Duration::from_secs(5))?;
    Ok(line.lines().next().unwrap_or("").trim().to_string())
}

/// Shell command with timeout; returns stdout (or stderr fallback).
fn run_shell(cmd: &str, timeout: std::time::Duration) -> Result<String> {
    #[cfg(windows)]
    let mut child = Command::new("cmd")
        .args(["/c", cmd])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| Error::Tool(format!("shell: {e}")))?;
    #[cfg(not(windows))]
    let mut child = Command::new("sh")
        .args(["-c", cmd])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| Error::Tool(format!("shell: {e}")))?;
    let deadline = std::time::Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            Ok(None) => {
                let _ = child.kill();
                return Err(Error::Tool("command timeout".into()));
            }
            Err(e) => return Err(Error::Tool(e.to_string())),
        }
    }
    let out = child
        .wait_with_output()
        .map_err(|e| Error::Tool(e.to_string()))?;
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    if text.trim().is_empty() {
        text = String::from_utf8_lossy(&out.stderr).into_owned();
    }
    Ok(text)
}
