//! `tools` — dual-mode entry point.
//!
//! - `tools` (no args) or `tools tui` → interactive ratatui TUI.
//! - `tools <subcommand>` → non-interactive text/`--json` output.
//!
//! Global flags: `--data-dir <path>` (or `TOOLS_HOME` env, default
//! `~/tools`), `--json`.

mod cli;

use std::process::ExitCode;

use tools::presentation::tui;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match cli::dispatch(args) {
        Ok(cli::Outcome::Interactive(dir)) => match tui::run(dir) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("tools: {e}");
                ExitCode::FAILURE
            }
        },
        Ok(cli::Outcome::Done) => ExitCode::SUCCESS,
        Ok(cli::Outcome::Exit(code)) => ExitCode::from(code.clamp(0, 255) as u8),
        Err(e) => {
            eprintln!("tools: {e}");
            ExitCode::from(2)
        }
    }
}
