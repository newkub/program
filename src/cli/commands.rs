//! Subcommand implementations for the `cli-tools` CLI.
//!
//! Everything goes through `ToolsUseCase<ToolList>` (the `ToolsOps`
//! port) so the CLI shares the TUI's runner, stores, and usage log.

use std::path::Path;

use cli_tools::adapters::tools::ToolList;
use cli_tools::adapters::tools_exec as exec;
use cli_tools::adapters::tools_toml;
use cli_tools::application::tools::ToolsUseCase;
use cli_tools::domain::{
    now_ts, since_cutoff, usage_report, RunOutput, Tool, UsageEvent, UsageReport,
};
use serde_json::{json, Value};

use super::resolve;

/// `list [--group <g>]` — table or JSON array of tool rows.
pub fn list(uc: &ToolsUseCase<ToolList>, json_out: bool, group: Option<&str>) {
    let rows = uc.list();
    let pins = uc.pins();
    let rows: Vec<Tool> = match group {
        Some(g) => rows.into_iter().filter(|t| t.group == g).collect(),
        None => rows,
    };
    if json_out {
        let v: Vec<Value> = rows.iter().map(|t| tool_json(t, pins.contains(&t.name))).collect();
        println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default());
        return;
    }
    if rows.is_empty() {
        println!("(no tools)");
        return;
    }
    for t in &rows {
        let pin = if pins.contains(&t.name) { "*" } else { " " };
        let ver = if t.version.is_empty() { "-" } else { &t.version };
        let grp = if t.group.is_empty() {
            String::new()
        } else {
            format!(" [{}]", t.group)
        };
        println!(
            "{pin} {:<24} {:<12} {:<8} {}{}",
            t.name, ver, t.source, t.location, grp
        );
        if !t.desc.is_empty() && t.desc != format!("{} package", t.source) {
            println!("    {}", t.desc);
        }
    }
    println!("-- {} tool(s), {} pinned", rows.len(), pins.len());
}

/// `run <name> [args...]` — foreground run; returns the tool's exit
/// code (`None` = signal/unknown). `--json` captures output.
pub fn run(
    uc: &ToolsUseCase<ToolList>,
    name: &str,
    args: &[String],
    json_out: bool,
) -> Result<Option<i32>, String> {
    let (_i, t) = resolve(uc, name)?;
    let out = uc.exec(&t, args, json_out).map_err(|e| e.to_string())?;
    if json_out {
        println!("{}", serde_json::to_string_pretty(&out).unwrap_or_default());
    } else {
        let code = out
            .exit_code
            .map(|c| c.to_string())
            .unwrap_or_else(|| "signal".into());
        println!("{}: exit {code} ({}ms)", t.name, out.duration_ms);
    }
    Ok(out.exit_code)
}

/// `chain <n1,n2,...> [--parallel]` — sequential (stop on first
/// non-zero exit) or concurrent; returns first non-zero exit code.
pub fn chain(
    uc: &ToolsUseCase<ToolList>,
    spec: &str,
    parallel: bool,
    json_out: bool,
) -> Result<Option<i32>, String> {
    let names: Vec<&str> = spec
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if names.is_empty() {
        return Err("chain needs at least one tool name".into());
    }
    let mut tools = Vec::with_capacity(names.len());
    for n in &names {
        let (_i, t) = resolve(uc, n)?;
        tools.push(t);
    }

    let results: Vec<RunOutput> = if parallel {
        // Concurrent: always capture so outputs don't interleave.
        let captured = std::thread::scope(|s| {
            let handles: Vec<_> = tools
                .iter()
                .map(|t| s.spawn(|| uc.exec(t, &[], true)))
                .collect();
            handles
                .into_iter()
                .map(|h| h.join().unwrap_or_else(|_| Err(cli_tools::shared::kernel::Error::Tool("thread panicked".into()))))
                .collect::<Vec<_>>()
        });
        let mut out = Vec::with_capacity(captured.len());
        for r in captured {
            out.push(r.map_err(|e| e.to_string())?);
        }
        out
    } else {
        let mut out = Vec::with_capacity(tools.len());
        for t in &tools {
            // Sequential: inherit stdio unless --json (needs capture).
            let r = uc.exec(t, &[], json_out).map_err(|e| e.to_string())?;
            let failed = r.exit_code != Some(0);
            out.push(r);
            if failed {
                break; // stop on first non-zero exit
            }
        }
        out
    };

    let ok_count = results.iter().filter(|r| r.exit_code == Some(0)).count();
    let first_bad = results.iter().find(|r| r.exit_code != Some(0)).and_then(|r| r.exit_code);

    if json_out {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "ok": first_bad.is_none(),
                "succeeded": ok_count,
                "total": results.len(),
                "results": results,
            }))
            .unwrap_or_default()
        );
    } else {
        for r in &results {
            // Parallel mode captured output — replay it per tool.
            let text = r.output.trim_end();
            if !text.is_empty() {
                println!("── {} ──\n{text}", r.tool);
            }
            let code = r
                .exit_code
                .map(|c| c.to_string())
                .unwrap_or_else(|| "signal".into());
            println!("{}: exit {code} ({}ms)", r.tool, r.duration_ms);
        }
        println!(
            "chain: {ok_count}/{} succeeded{}",
            results.len(),
            if results.len() < tools.len() {
                " (stopped early)"
            } else {
                ""
            }
        );
    }
    Ok(first_bad)
}

/// `add <name> "desc ;; cmd ;; update" [--group <g>]` — upsert a
/// `[tools.<name>]` entry in `<data>/tools.toml`.
pub fn add(dir: &Path, rest: &[String], group: Option<&str>) -> Result<(), String> {
    let Some(name) = rest.first() else {
        return Err("missing argument — usage: cli-tools add <name> \"desc ;; cmd ;; update\"".into());
    };
    let name = cli_tools::application::validate::name(name)?;
    // Join remaining args so an unquoted spec still parses.
    let spec = rest[1..].join(" ");
    let parts: Vec<&str> = spec.split(";;").map(str::trim).collect();
    let cmd = parts.get(1).copied().unwrap_or("").trim();
    if cmd.is_empty() {
        return Err(
            "spec needs a command — usage: cli-tools add <name> \"desc ;; cmd ;; update\"".into(),
        );
    }
    let tool = Tool {
        name: name.clone(),
        desc: parts.first().copied().unwrap_or("").to_string(),
        commands: vec![cmd.to_string()],
        version: String::new(),
        source: "custom".into(),
        update: parts.get(2).copied().unwrap_or("").to_string(),
        location: String::new(),
        group: group.unwrap_or("").to_string(),
        env: Default::default(),
    };
    tools_toml::upsert(dir, &tool).map_err(|e| e.to_string())?;
    println!("added {name} → {}", cli_tools::application::paths::tools_toml(dir).display());
    Ok(())
}

/// `pin <name>` / `unpin <name>`.
pub fn pin(uc: &mut ToolsUseCase<ToolList>, name: &str, pin: bool) -> Result<(), String> {
    let (_i, t) = resolve(uc, name)?;
    uc.pin(&t.name.clone(), pin);
    println!("{} {}", if pin { "pinned" } else { "unpinned" }, t.name);
    Ok(())
}

/// `update <name|idx>` — run the tool's update command.
pub fn update(uc: &ToolsUseCase<ToolList>, name: &str) -> Result<(), String> {
    let (i, t) = resolve(uc, name)?;
    let out = uc.update(i).map_err(|e| e.to_string())?;
    let tail = out
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("updated")
        .to_string();
    println!("updated {}: {tail}", t.name);
    Ok(())
}

/// `check` (no arg) — verify every tool's command binary exists on
/// PATH (`which`-style lookup; no subprocess, no usage events).
pub fn check_all(uc: &ToolsUseCase<ToolList>, json_out: bool) {
    let rows = uc.list();
    let results: Vec<Value> = rows
        .iter()
        .map(|t| {
            let bin = exec::tool_binary(t);
            let path = if bin.is_empty() { None } else { exec::which(&bin) };
            json!({
                "name": t.name,
                "ok": path.is_some(),
                "binary": bin,
                "path": path.map(|p| p.display().to_string()),
            })
        })
        .collect();
    if json_out {
        println!("{}", serde_json::to_string_pretty(&results).unwrap_or_default());
        return;
    }
    let mut missing = 0usize;
    for r in &results {
        let ok = r["ok"].as_bool().unwrap_or(false);
        if !ok {
            missing += 1;
        }
        let path = r["path"].as_str().unwrap_or("-");
        println!(
            "{} {:<28} {}",
            if ok { "ok  " } else { "MISS" },
            r["name"].as_str().unwrap_or("?"),
            path
        );
    }
    println!(
        "-- {} tool(s), {} missing on PATH",
        results.len(),
        missing
    );
}

/// `check <name|idx>` — PATH lookup + `<cmd> --version` probe.
pub fn check_one(
    uc: &mut ToolsUseCase<ToolList>,
    name: &str,
    json_out: bool,
) -> Result<(), String> {
    let (i, t) = resolve(uc, name)?;
    uc.check_version(i);
    let ver = uc
        .list()
        .get(i)
        .map(|t| t.version.clone())
        .unwrap_or_default();
    let bin = exec::tool_binary(&t);
    let found = (!bin.is_empty())
        .then(|| exec::which(&bin))
        .flatten()
        .map(|p| p.display().to_string());
    if json_out {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "name": t.name,
                "version": ver,
                "found": found.is_some(),
                "path": found,
            }))
            .unwrap_or_default()
        );
    } else {
        match &found {
            Some(p) => println!("{}: {} ({})", t.name, ver, p),
            None => println!("{}: {} (binary not on PATH: {})", t.name, ver, bin),
        }
    }
    Ok(())
}

/// `usage [--all] [--since <spec>]` — run/update/check stats.
/// Window: `--all` → everything; `--since today|week|month|Nd` →
/// timestamp cutoff; default → today (UTC).
pub fn usage(
    uc: &ToolsUseCase<ToolList>,
    json_out: bool,
    all: bool,
    since: Option<&str>,
) -> Result<(), String> {
    let cutoff = match since {
        Some(s) => {
            let c = since_cutoff(s, now_ts());
            if c.is_none() && !matches!(s.trim().to_lowercase().as_str(), "" | "all") {
                return Err(format!(
                    "invalid --since '{s}' — expected today|week|month|Nd"
                ));
            }
            c
        }
        None => None,
    };
    let events = uc.usage_events_all();
    // `--since all` (or empty) means no cutoff — same as `--all`.
    let since_all = since
        .map(|s| matches!(s.trim().to_lowercase().as_str(), "" | "all"))
        .unwrap_or(false);
    let filtered: Vec<UsageEvent> = if all || since_all {
        events
    } else if let Some(c) = cutoff {
        events.into_iter().filter(|e| e.ts >= c).collect()
    } else {
        // Default: today (UTC) — same window as `uc.usage()`.
        let day = cli_tools::domain::utc_day(now_ts()) * 86_400;
        events.into_iter().filter(|e| e.ts >= day).collect()
    };

    if json_out {
        let v: Vec<Value> = filtered
            .iter()
            .map(|e| {
                json!({
                    "ts": e.ts,
                    "tool": e.tool,
                    "action": e.action,
                    "ok": e.ok,
                })
            })
            .collect();
        println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default());
        return Ok(());
    }

    let report: UsageReport = if all || since.is_some() {
        aggregate_report(&filtered)
    } else {
        usage_report(cli_tools::domain::utc_day(now_ts()), &filtered)
    };
    if report.total == 0 {
        println!("(no usage recorded)");
        return Ok(());
    }
    let label = if all || since_all {
        "all time".to_string()
    } else if let Some(s) = since {
        format!("since {s}")
    } else {
        "today (UTC)".to_string()
    };
    println!("{label}: {} event(s)", report.total);
    for (tool, n) in report.by_tool.iter().take(15) {
        println!("  {tool:<24} {n}");
    }
    for (action, n) in report.by_action.iter() {
        println!("  {action:<24} {n}");
    }
    for e in &report.recent {
        println!(
            "  {} {} {} {}",
            e.ts,
            e.action,
            e.tool,
            if e.ok { "ok" } else { "fail" }
        );
    }
    Ok(())
}

/// Aggregate arbitrary events into a pseudo-day report (for `--all` /
/// `--since` windows that span multiple UTC days).
fn aggregate_report(events: &[UsageEvent]) -> UsageReport {
    let mut by_tool: std::collections::BTreeMap<String, u64> = Default::default();
    let mut by_action: std::collections::BTreeMap<String, u64> = Default::default();
    for e in events {
        *by_tool.entry(e.tool.clone()).or_default() += 1;
        *by_action.entry(e.action.clone()).or_default() += 1;
    }
    let mut by_tool: Vec<(String, u64)> = by_tool.into_iter().collect();
    by_tool.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let mut by_action: Vec<(String, u64)> = by_action.into_iter().collect();
    by_action.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let mut recent: Vec<UsageEvent> = events.to_vec();
    recent.sort_by(|a, b| b.ts.cmp(&a.ts));
    recent.truncate(10);
    UsageReport {
        day: 0,
        total: events.len() as u64,
        by_tool,
        by_action,
        recent,
    }
}

fn tool_json(t: &Tool, pinned: bool) -> Value {
    json!({
        "name": t.name,
        "desc": t.desc,
        "commands": t.commands,
        "version": t.version,
        "source": t.source,
        "update": t.update,
        "location": t.location,
        "group": t.group,
        "env": t.env,
        "pinned": pinned,
    })
}
