//! Domain layer — pure models and helpers. No I/O, no framework deps.

use serde::{Deserialize, Serialize};

/// One tool row — a runnable dev tool discovered by a package-manager scan
/// or defined in `tools.toml`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Tool {
    /// Display name (binary / package name).
    pub name: String,
    /// One-line description.
    pub desc: String,
    /// Runnable command lines (first = default run target).
    pub commands: Vec<String>,
    /// Detected version (`--version` first line; may be empty/"?").
    pub version: String,
    /// Source label: cargo/npm/bun/scoop/winget/mise/brew/pipx/custom.
    pub source: String,
    /// Update command (empty = no known update).
    pub update: String,
    /// Install location hint (bin dir / package root).
    pub location: String,
}

/// One recorded usage event (appended to `usage.jsonl`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UsageEvent {
    /// Unix timestamp (seconds).
    pub ts: u64,
    /// Tool name.
    pub tool: String,
    /// Action: `run`, `update`, or `check`.
    pub action: String,
    /// Whether the action succeeded.
    pub ok: bool,
}

/// Aggregated usage for one UTC day.
#[derive(Debug, Default, Clone, Serialize)]
pub struct UsageReport {
    /// UTC day index (`ts / 86400`) this report covers.
    pub day: u64,
    /// Total events today.
    pub total: u64,
    /// `(tool, count)` sorted by count desc.
    pub by_tool: Vec<(String, u64)>,
    /// `(action, count)` sorted by count desc.
    pub by_action: Vec<(String, u64)>,
    /// Most recent events today (newest first, capped).
    pub recent: Vec<UsageEvent>,
}

/// Current unix time in seconds (0 on clock failure).
#[must_use]
pub fn now_ts() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// UTC day index for a unix timestamp.
#[must_use]
pub fn utc_day(ts: u64) -> u64 {
    ts / 86_400
}

/// Build a [`UsageReport`] for `day` from raw events.
#[must_use]
pub fn usage_report(day: u64, events: &[UsageEvent]) -> UsageReport {
    let today: Vec<&UsageEvent> = events.iter().filter(|e| utc_day(e.ts) == day).collect();
    let mut by_tool: std::collections::BTreeMap<String, u64> = Default::default();
    let mut by_action: std::collections::BTreeMap<String, u64> = Default::default();
    for e in &today {
        *by_tool.entry(e.tool.clone()).or_default() += 1;
        *by_action.entry(e.action.clone()).or_default() += 1;
    }
    let mut by_tool: Vec<(String, u64)> = by_tool.into_iter().collect();
    by_tool.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let mut by_action: Vec<(String, u64)> = by_action.into_iter().collect();
    by_action.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let mut recent: Vec<UsageEvent> = today.into_iter().cloned().collect();
    recent.sort_by(|a, b| b.ts.cmp(&a.ts));
    recent.truncate(10);
    UsageReport {
        day,
        total: events.iter().filter(|e| utc_day(e.ts) == day).count() as u64,
        by_tool,
        by_action,
        recent,
    }
}

/// Heuristic one-line description per common command flag (usage pane).
#[must_use]
pub fn cmd_desc(cmd: &str) -> &'static str {
    if cmd.contains("--version") || cmd.contains(" -V") || cmd.ends_with(" -v") {
        "print version"
    } else if cmd.contains("--help") || cmd.contains(" -h") {
        "show help"
    } else if cmd.contains("update") || cmd.contains("upgrade") {
        "self-update"
    } else if cmd.contains("install") {
        "install package"
    } else if cmd.contains("remove") || cmd.contains("uninstall") {
        "remove package"
    } else {
        "run"
    }
}

/// Markdown usage doc for a tool (usage pane / `check --help` fallback).
#[must_use]
pub fn usage_md(t: &Tool) -> String {
    let mut s = format!("# {}\n\n{}\n\n", t.name, t.desc);
    s.push_str(&format!(
        "- **version:** {}\n- **source:** {} ({})\n",
        if t.version.is_empty() { "?" } else { &t.version },
        t.source,
        t.location
    ));
    if !t.update.is_empty() {
        s.push_str(&format!("- **update:** `{}`\n", t.update));
    }
    s.push_str("\n## Commands\n\n| Command | What it does |\n|---|---|\n");
    for c in &t.commands {
        s.push_str(&format!("| `{c}` | {} |\n", cmd_desc(c)));
    }
    s.push_str("\n## Usage\n\n```bash\n");
    if let Some(first) = t.commands.first() {
        s.push_str(first);
        s.push_str(" --help\n");
    }
    s.push_str("```\n");
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn day_index() {
        assert_eq!(utc_day(0), 0);
        assert_eq!(utc_day(86_400), 1);
    }

    #[test]
    fn report_aggregates_today_only() {
        let today = utc_day(now_ts());
        let ev = |day: u64, tool: &str| UsageEvent {
            ts: day * 86_400 + 60,
            tool: tool.into(),
            action: "run".into(),
            ok: true,
        };
        let events = vec![ev(today, "cargo"), ev(today, "cargo"), ev(today + 1, "npm")];
        let r = usage_report(today, &events);
        assert_eq!(r.total, 2);
        assert_eq!(r.by_tool[0], ("cargo".to_string(), 2));
    }
}
