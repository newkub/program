//! Non-interactive subcommands for `cli-tools`.
//!
//! All commands go through the `ToolsOps` port (`ToolsUseCase`) so the CLI
//! and the TUI share the same adapter/storage layer.

use std::path::PathBuf;

use cli_tools::adapters::tools::ToolList;
use cli_tools::application::paths;
use cli_tools::application::tools::ToolsUseCase;
use cli_tools::domain::Tool;
use serde_json::{json, Value};

/// Result of dispatching CLI args.
pub enum Outcome {
    /// Launch the interactive TUI with this data dir.
    Interactive(PathBuf),
    /// Command finished; exit 0.
    Done,
}

/// Parsed global flags + positional args.
struct Args {
    data_dir: Option<PathBuf>,
    json: bool,
    all: bool,
    positional: Vec<String>,
}

/// Parse argv (after the binary name). `--data-dir` accepts `=v` or a
/// following value; `--json`/`--all` are flags. Unknown `--*` → error.
fn parse(args: &[String]) -> Result<Args, String> {
    let mut a = Args {
        data_dir: None,
        json: false,
        all: false,
        positional: vec![],
    };
    let mut i = 0;
    while i < args.len() {
        let s = &args[i];
        if let Some(v) = s.strip_prefix("--data-dir=") {
            a.data_dir = Some(PathBuf::from(v));
        } else if s == "--data-dir" {
            i += 1;
            a.data_dir = args.get(i).map(PathBuf::from);
            if a.data_dir.is_none() {
                return Err("--data-dir needs a value".into());
            }
        } else if s == "--json" || s == "-j" {
            a.json = true;
        } else if s == "--all" {
            a.all = true;
        } else if let Some(v) = s.strip_prefix("--") {
            return Err(format!("unknown flag --{v}"));
        } else {
            a.positional.push(s.clone());
        }
        i += 1;
    }
    Ok(a)
}

/// Dispatch argv → TUI launch or a subcommand. Errors are usage errors.
pub fn dispatch(args: Vec<String>) -> Result<Outcome, String> {
    let a = parse(&args)?;
    let dir = paths::data_dir(a.data_dir.as_deref());
    let mut tools = ToolsUseCase::new(ToolList::load(&dir));

    let Some(cmd) = a.positional.first().map(String::as_str) else {
        return Ok(Outcome::Interactive(dir));
    };
    let rest = &a.positional[1..];

    match cmd {
        "tui" => Ok(Outcome::Interactive(dir)),
        "help" | "--help" | "-h" => {
            print_usage();
            Ok(Outcome::Done)
        }
        "list" => {
            no_args(rest)?;
            cmd_list(&tools, a.json);
            Ok(Outcome::Done)
        }
        "run" => {
            let name = one_arg(rest, "run <name|idx>")?;
            cmd_run(&tools, name)?;
            Ok(Outcome::Done)
        }
        "pin" | "unpin" => {
            let name = one_arg(rest, &format!("{cmd} <name>"))?;
            cmd_pin(&mut tools, name, cmd == "pin")?;
            Ok(Outcome::Done)
        }
        "update" => {
            let name = one_arg(rest, "update <name|idx>")?;
            cmd_update(&tools, name)?;
            Ok(Outcome::Done)
        }
        "check" => {
            let name = one_arg(rest, "check <name|idx>")?;
            cmd_check(&mut tools, name, a.json)?;
            Ok(Outcome::Done)
        }
        "usage" => {
            no_args(rest)?;
            cmd_usage(&tools, a.json, a.all);
            Ok(Outcome::Done)
        }
        other => Err(format!("unknown command '{other}' — try `cli-tools help`")),
    }
}

fn print_usage() {
    println!(
        "cli-tools — dev-tools launcher CLI + TUI\n\
         \n\
         USAGE:\n\
         \x20   cli-tools [tui] [--data-dir <dir>]        interactive TUI (default)\n\
         \x20   cli-tools <cmd> [args] [--json] [--data-dir <dir>]\n\
         \n\
         COMMANDS:\n\
         \x20   list                      list discovered tools (pm packages + tools.toml)\n\
         \x20   run <name|idx>            launch a tool (detached, like TUI `x`)\n\
         \x20   pin <name>                pin a tool\n\
         \x20   unpin <name>              unpin a tool\n\
         \x20   update <name|idx>         run the tool's update command\n\
         \x20   check <name|idx>          probe `<cmd> --version`\n\
         \x20   usage [--all]             today's run/update/check stats (UTC day)\n\
         \n\
         FLAGS:\n\
         \x20   --data-dir <dir>          data dir (env CLI_TOOLS_HOME, default ~/cli-tools)\n\
         \x20   --json / -j               machine-readable output\n\
         \x20   --all                     usage: all recorded events, not just today\n\
         \n\
         State: <data>/tools.toml ([tools] `name = \"desc ;; cmd ;; update\"`),\n\
         \x20       <data>/pins.json, <data>/usage.jsonl, <data>/settings.json."
    );
}

fn no_args(args: &[String]) -> Result<(), String> {
    if args.is_empty() {
        Ok(())
    } else {
        Err(format!("unexpected argument '{}'", args[0]))
    }
}

fn one_arg<'a>(args: &'a [String], usage: &str) -> Result<&'a str, String> {
    match args {
        [name] => Ok(name.as_str()),
        [] => Err(format!("missing argument — usage: cli-tools {usage}")),
        _ => Err(format!("too many arguments — usage: cli-tools {usage}")),
    }
}

/// Resolve `name_or_idx` or return a "not found" error.
fn resolve(
    uc: &ToolsUseCase<ToolList>,
    name_or_idx: &str,
) -> Result<(usize, Tool), String> {
    let rows = uc.list();
    let Some(i) = uc.resolve(name_or_idx) else {
        return Err(format!("tool not found: {name_or_idx}"));
    };
    let t = rows.get(i).cloned().ok_or("index out of range")?;
    Ok((i, t))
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
        "pinned": pinned,
    })
}

fn cmd_list(uc: &ToolsUseCase<ToolList>, json: bool) {
    let rows = uc.list();
    let pins = uc.pins();
    if json {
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
        println!(
            "{pin} {:<24} {:<12} {:<8} {}",
            t.name, ver, t.source, t.location
        );
        if !t.desc.is_empty() && t.desc != format!("{} package", t.source) {
            println!("    {}", t.desc);
        }
    }
    println!("-- {} tool(s), {} pinned", rows.len(), pins.len());
}

fn cmd_run(uc: &ToolsUseCase<ToolList>, name: &str) -> Result<(), String> {
    let (i, t) = resolve(uc, name)?;
    let cmd = t.commands.first().cloned().unwrap_or_default();
    uc.run(i).map_err(|e| e.to_string())?;
    println!("launched {}: {cmd}", t.name);
    Ok(())
}

fn cmd_pin(uc: &mut ToolsUseCase<ToolList>, name: &str, pin: bool) -> Result<(), String> {
    // Resolve by index too, but persist by tool name.
    let (i, t) = resolve(uc, name)?;
    let _ = i;
    uc.pin(&t.name.clone(), pin);
    println!("{} {}", if pin { "pinned" } else { "unpinned" }, t.name);
    Ok(())
}

fn cmd_update(uc: &ToolsUseCase<ToolList>, name: &str) -> Result<(), String> {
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

fn cmd_check(
    uc: &mut ToolsUseCase<ToolList>,
    name: &str,
    json: bool,
) -> Result<(), String> {
    let (i, t) = resolve(uc, name)?;
    uc.check_version(i);
    let ver = uc
        .list()
        .get(i)
        .map(|t| t.version.clone())
        .unwrap_or_default();
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({"name": t.name, "version": ver}))
                .unwrap_or_default()
        );
    } else {
        println!("{}: {}", t.name, ver);
    }
    Ok(())
}

fn cmd_usage(uc: &ToolsUseCase<ToolList>, json: bool, all: bool) {
    let events = uc.usage_events_all();
    if json {
        let v: Vec<Value> = events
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
        return;
    }
    let report = if all {
        // Aggregate every recorded event into one pseudo-day report.
        let mut r = cli_tools::domain::usage_report(0, &[]);
        let mut by_tool: std::collections::BTreeMap<String, u64> = Default::default();
        for e in &events {
            *by_tool.entry(e.tool.clone()).or_default() += 1;
        }
        r.total = events.len() as u64;
        r.by_tool = by_tool.into_iter().collect();
        r.by_tool.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        r.by_action = vec![];
        r
    } else {
        uc.usage()
    };
    if report.total == 0 {
        println!("(no usage recorded today)");
        return;
    }
    let label = if all { "all time" } else { "today (UTC)" };
    println!("{label}: {} event(s)", report.total);
    for (tool, n) in report.by_tool.iter().take(15) {
        println!("  {tool:<24} {n}");
    }
    if !all {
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
    }
}

