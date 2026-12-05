//! Non-interactive subcommands for `cli-tools`.
//!
//! All commands go through the `ToolsOps` port (`ToolsUseCase`) so the
//! CLI and the TUI share the same adapter/storage layer. Argument
//! parsing and dispatch live here; subcommand implementations in
//! [`commands`].

mod commands;

use std::path::PathBuf;

use cli_tools::adapters::tools::ToolList;
use cli_tools::application::paths;
use cli_tools::application::tools::ToolsUseCase;
use cli_tools::domain::Tool;

/// Result of dispatching CLI args.
pub enum Outcome {
    /// Launch the interactive TUI with this data dir.
    Interactive(PathBuf),
    /// Command finished; exit 0.
    Done,
    /// Command finished; propagate this exit code (tool/chain failure).
    Exit(i32),
}

/// Parsed global flags + positional args.
struct Args {
    data_dir: Option<PathBuf>,
    json: bool,
    all: bool,
    /// `list --group <g>` filter.
    group: Option<String>,
    /// `usage --since <spec>` (`today|week|month|Nd`).
    since: Option<String>,
    /// `chain --parallel`.
    parallel: bool,
    positional: Vec<String>,
}

/// Parse argv (after the binary name). `--data-dir`, `--group`,
/// `--since` accept `=v` or a following value; `--json`/`--all`/
/// `--parallel` are flags; `--` ends flag parsing (rest are positional,
/// used by `run <name> -- <args>`). Unknown `--*` → error.
fn parse(args: &[String]) -> Result<Args, String> {
    let mut a = Args {
        data_dir: None,
        json: false,
        all: false,
        group: None,
        since: None,
        parallel: false,
        positional: vec![],
    };
    let mut i = 0;
    while i < args.len() {
        let s = &args[i];
        if s == "--" {
            // Everything after `--` is positional (tool args for `run`).
            a.positional.extend(args[i + 1..].iter().cloned());
            break;
        } else if let Some(v) = s.strip_prefix("--data-dir=") {
            a.data_dir = Some(PathBuf::from(v));
        } else if s == "--data-dir" {
            i += 1;
            a.data_dir = args.get(i).map(PathBuf::from);
            if a.data_dir.is_none() {
                return Err("--data-dir needs a value".into());
            }
        } else if let Some(v) = s.strip_prefix("--group=") {
            a.group = Some(v.to_string());
        } else if s == "--group" {
            i += 1;
            a.group = args.get(i).cloned();
            if a.group.is_none() {
                return Err("--group needs a value".into());
            }
        } else if let Some(v) = s.strip_prefix("--since=") {
            a.since = Some(v.to_string());
        } else if s == "--since" {
            i += 1;
            a.since = args.get(i).cloned();
            if a.since.is_none() {
                return Err("--since needs a value".into());
            }
        } else if s == "--json" || s == "-j" {
            a.json = true;
        } else if s == "--all" {
            a.all = true;
        } else if s == "--parallel" {
            a.parallel = true;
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
            commands::list(&tools, a.json, a.group.as_deref());
            Ok(Outcome::Done)
        }
        "run" => {
            let (name, tool_args) = split_name_args(rest, "run <name|idx> [-- <args...>]")?;
            let code = commands::run(&tools, name, tool_args, a.json)?;
            Ok(exit_outcome(code))
        }
        "chain" => {
            let spec = one_arg(rest, "chain <name1,name2,...> [--parallel]")?;
            let code = commands::chain(&tools, spec, a.parallel, a.json)?;
            Ok(exit_outcome(code))
        }
        "add" => {
            commands::add(&dir, rest, a.group.as_deref())?;
            Ok(Outcome::Done)
        }
        "pin" | "unpin" => {
            let name = one_arg(rest, &format!("{cmd} <name>"))?;
            commands::pin(&mut tools, name, cmd == "pin")?;
            Ok(Outcome::Done)
        }
        "update" => {
            let name = one_arg(rest, "update <name|idx>")?;
            commands::update(&tools, name)?;
            Ok(Outcome::Done)
        }
        "check" => {
            // No arg → PATH check across all tools; one arg → probe one.
            match rest {
                [] => {
                    commands::check_all(&tools, a.json);
                }
                [name] => commands::check_one(&mut tools, name, a.json)?,
                _ => return Err("too many arguments — usage: cli-tools check [name|idx]".into()),
            }
            Ok(Outcome::Done)
        }
        "usage" => {
            no_args(rest)?;
            commands::usage(&tools, a.json, a.all, a.since.as_deref())?;
            Ok(Outcome::Done)
        }
        other => Err(format!("unknown command '{other}' — try `cli-tools help`")),
    }
}

/// `Some(Exit(code))` for non-zero tool exit codes, else `Done`.
fn exit_outcome(code: Option<i32>) -> Outcome {
    match code {
        Some(c) if c != 0 => Outcome::Exit(c),
        _ => Outcome::Done,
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
         \x20   list [--group <g>]       list tools (pm packages + tools.toml)\n\
         \x20   run <name|idx> [args]    run a tool in the foreground; extra args\n\
         \x20                             are appended (`run foo -- --flag` also works)\n\
         \x20   chain <n1,n2,...>        run tools in order, stop on first failure\n\
         \x20       [--parallel]         (or --parallel: run all, report every exit code)\n\
         \x20   add <name> \"spec\"        add/update a custom tool in tools.toml\n\
         \x20       [--group <g>]        spec = \"desc ;; cmd ;; update\"\n\
         \x20   pin <name>               pin a tool\n\
         \x20   unpin <name>             unpin a tool\n\
         \x20   update <name|idx>        run the tool's update command\n\
         \x20   check [name|idx]         verify binary on PATH (no arg = all tools);\n\
         \x20                             with a name also probes `<cmd> --version`\n\
         \x20   usage [--since <spec>]   run/update/check stats; spec =\n\
         \x20                             today|week|month|Nd (--all = everything)\n\
         \n\
         FLAGS:\n\
         \x20   --data-dir <dir>         data dir (env CLI_TOOLS_HOME, default ~/cli-tools)\n\
         \x20   --json / -j              machine-readable output\n\
         \x20   --group <g>              list: only tools in group <g>\n\
         \x20   --since <spec>           usage: today|week|month|Nd\n\
         \x20   --all                    usage: all recorded events\n\
         \x20   --parallel               chain: run tools concurrently\n\
         \n\
         State: <data>/tools.toml ([tools.<name>] desc/cmd/update/group/env),\n\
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

/// `run <name> [args...]` — first positional is the tool, the rest are
/// forwarded to the tool's command line.
fn split_name_args<'a>(
    args: &'a [String],
    usage: &str,
) -> Result<(&'a str, &'a [String]), String> {
    match args {
        [] => Err(format!("missing argument — usage: cli-tools {usage}")),
        [name, rest @ ..] => Ok((name.as_str(), rest)),
    }
}

/// Resolve `name_or_idx` or return a "not found" error.
pub(crate) fn resolve(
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
