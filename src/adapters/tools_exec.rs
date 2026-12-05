//! Process execution for tools — the single runner shared by the CLI
//! (`run`/`chain`/`check`) and the TUI (`x` detached launch).
//!
//! Every path funnels through here so command construction (shell
//! wrapping + extra args), per-tool `env` injection, usage recording,
//! and output capture behave identically everywhere.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::domain::{now_ts, RunOutput, Tool, UsageEvent};
use crate::shared::kernel::{Error, Result};

/// Run `tool`'s first command in the foreground.
///
/// `args` are appended to the shell command line (quoted). `capture`
/// pipes stdout+stderr into [`RunOutput::output`]; otherwise stdio is
/// inherited so the tool behaves like an interactive run (stdin
/// passthrough included). Records a `run` usage event either way.
pub fn run_tool(
    data_dir: &Path,
    tool: &Tool,
    args: &[String],
    capture: bool,
) -> Result<RunOutput> {
    let line = command_line(tool, args);
    if line.is_empty() {
        return Err(Error::Tool("no command".into()));
    }
    let started = Instant::now();
    let mut cmd = shell_cmd(&line);
    inject_env(&mut cmd, &tool.env);
    let spawned = cmd
        .stdin(Stdio::inherit())
        .stdout(if capture { Stdio::piped() } else { Stdio::inherit() })
        .stderr(if capture { Stdio::piped() } else { Stdio::inherit() })
        .spawn();
    let mut child = match spawned {
        Ok(c) => c,
        Err(e) => {
            record_usage(data_dir, "run", &tool.name, false);
            return Err(Error::Tool(format!("run: {e}")));
        }
    };
    let (code, output) = if capture {
        match child.wait_with_output() {
            Ok(out) => {
                let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
                let err = String::from_utf8_lossy(&out.stderr);
                if !err.is_empty() {
                    if !text.is_empty() && !text.ends_with('\n') {
                        text.push('\n');
                    }
                    text.push_str(&err);
                }
                (out.status.code(), text)
            }
            Err(e) => {
                record_usage(data_dir, "run", &tool.name, false);
                return Err(Error::Tool(e.to_string()));
            }
        }
    } else {
        match child.wait() {
            Ok(st) => (st.code(), String::new()),
            Err(e) => {
                record_usage(data_dir, "run", &tool.name, false);
                return Err(Error::Tool(e.to_string()));
            }
        }
    };
    record_usage(data_dir, "run", &tool.name, code == Some(0));
    Ok(RunOutput {
        tool: tool.name.clone(),
        exit_code: code,
        duration_ms: started.elapsed().as_millis() as u64,
        output,
    })
}

/// Launch `tool`'s first command detached (TUI `x` semantics: returns
/// as soon as the process is spawned; usage `ok` = spawn success).
pub fn run_detached(data_dir: &Path, tool: &Tool) -> Result<()> {
    let line = tool.commands.first().cloned().unwrap_or_default();
    if line.is_empty() {
        return Err(Error::Tool("no command".into()));
    }
    let mut cmd = detached_cmd(&line);
    inject_env(&mut cmd, &tool.env);
    match cmd.spawn() {
        Ok(_) => {
            record_usage(data_dir, "run", &tool.name, true);
            Ok(())
        }
        Err(e) => {
            record_usage(data_dir, "run", &tool.name, false);
            Err(Error::Tool(format!("run: {e}")))
        }
    }
}

/// Shell command line for `tool` + extra args (each shell-quoted).
#[must_use]
pub fn command_line(tool: &Tool, args: &[String]) -> String {
    let Some(base) = tool.commands.first() else {
        return String::new();
    };
    if args.is_empty() {
        return base.clone();
    }
    let mut line = base.clone();
    for a in args {
        line.push(' ');
        line.push_str(&shell_quote(a));
    }
    line
}

/// First token of the tool's first command — the binary `check` probes
/// (`cargo install --list` → `cargo`).
#[must_use]
pub fn tool_binary(tool: &Tool) -> String {
    tool.commands
        .first()
        .and_then(|c| c.split_whitespace().next())
        .unwrap_or("")
        .trim_matches('"')
        .to_string()
}

/// `which`-style PATH lookup, cross-platform, no subprocess.
///
/// On Windows tries `PATHEXT` extensions (`.EXE`, `.CMD`, `.BAT`, …);
/// on Unix requires the executable bit. A `bin` containing a path
/// separator is checked directly.
#[must_use]
pub fn which(bin: &str) -> Option<PathBuf> {
    let bin = bin.trim();
    if bin.is_empty() {
        return None;
    }
    if bin.contains(['/', '\\']) {
        return executable_file(Path::new(bin));
    }
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let cand = dir.join(bin);
        if let Some(p) = executable_file(&cand) {
            return Some(p);
        }
        #[cfg(windows)]
        {
            let exts = std::env::var_os("PATHEXT")
                .map(|v| {
                    v.to_string_lossy()
                        .split(';')
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                        .collect::<Vec<_>>()
                })
                .unwrap_or_else(|| vec![".EXE".into(), ".CMD".into(), ".BAT".into(), ".COM".into()]);
            for ext in exts {
                // Append the extension: `cargo` + `.EXE` → `cargo.EXE`
                // (with_extension would clobber an existing extension).
                let mut name = cand.as_os_str().to_owned();
                if ext.starts_with('.') {
                    name.push(ext.as_str());
                } else {
                    name.push(format!(".{ext}"));
                }
                if let Some(p) = executable_file(Path::new(&name)) {
                    return Some(p);
                }
            }
        }
    }
    None
}

/// `<cmd> --version` first line for `tool`, 5s timeout.
pub(crate) fn probe_version(tool: &Tool) -> Result<String> {
    let line = run_shell(&command_line(tool, &[]), &tool.env, Duration::from_secs(5))?;
    Ok(line.lines().next().unwrap_or("").trim().to_string())
}

/// Shell command with timeout and extra env; returns stdout (or stderr
/// fallback). Shared by `check_version` and `update`.
pub(crate) fn run_shell(
    cmd: &str,
    env: &BTreeMap<String, String>,
    timeout: Duration,
) -> Result<String> {
    let mut child = shell_cmd(cmd);
    inject_env(&mut child, env);
    let mut child = child
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| Error::Tool(format!("shell: {e}")))?;
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(100));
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

/// Append a usage event to `<data>/usage.jsonl`.
pub(crate) fn record_usage(data_dir: &Path, action: &str, tool: &str, ok: bool) {
    let path = crate::application::paths::usage_path(data_dir);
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

/// `cmd /c <line>` on Windows, `sh -c <line>` elsewhere.
fn shell_cmd(line: &str) -> Command {
    #[cfg(windows)]
    let cmd = {
        let mut c = Command::new("cmd");
        c.args(["/c", line]);
        c
    };
    #[cfg(not(windows))]
    let cmd = {
        let mut c = Command::new("sh");
        c.args(["-c", line]);
        c
    };
    cmd
}

/// Detached launcher: Windows `cmd /c start "" <line>` (new console
/// window semantics preserved from the original TUI `x`), `sh -c` spawn
/// elsewhere.
fn detached_cmd(line: &str) -> Command {
    #[cfg(windows)]
    let cmd = {
        let mut c = Command::new("cmd");
        c.args(["/c", "start", "", line]);
        c
    };
    #[cfg(not(windows))]
    let cmd = {
        let mut c = Command::new("sh");
        c.args(["-c", line]);
        c
    };
    cmd
}

/// Inject per-tool env vars into the child process.
fn inject_env(cmd: &mut Command, env: &BTreeMap<String, String>) {
    for (k, v) in env {
        cmd.env(k, v);
    }
}

/// Quote one arg for embedding in a shell command line.
fn shell_quote(arg: &str) -> String {
    if arg.is_empty() {
        return "''".into();
    }
    let needs = arg
        .chars()
        .any(|c| c.is_whitespace() || matches!(c, '"' | '\'' | '$' | '`' | '|' | '&' | ';' | '<' | '>' | '(' | ')' | '*'));
    if !needs {
        return arg.to_string();
    }
    #[cfg(windows)]
    {
        format!("\"{}\"", arg.replace('"', "\\\""))
    }
    #[cfg(not(windows))]
    {
        format!("'{}'", arg.replace('\'', "'\\''"))
    }
}

/// `Some(path)` when `p` is a file (and executable on Unix).
fn executable_file(p: &Path) -> Option<PathBuf> {
    if !p.is_file() {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(p).ok()?.permissions().mode();
        if mode & 0o111 == 0 {
            return None;
        }
    }
    Some(p.to_path_buf())
}
