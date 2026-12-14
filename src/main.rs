//! `program` — dual-mode entry point.
//!
//! - `program` (no args) or `program tui` → interactive ratatui TUI.
//! - `program <subcommand>` → non-interactive text/`--json` output.
//!
//! Global flags: `--data-dir <path>` (or `PROGRAM_HOME` env, default
//! `~/program`), `--json`.

mod cli;

use std::process::ExitCode;

use program::presentation::tui;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match cli::dispatch(args) {
        Ok(cli::Outcome::Interactive(dir)) => match tui::run(dir) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("program: {e}");
                ExitCode::FAILURE
            }
        },
        Ok(cli::Outcome::Done) => ExitCode::SUCCESS,
        Ok(cli::Outcome::Exit(code)) => ExitCode::from(code.clamp(0, 255) as u8),
        Err(e) => {
            eprintln!("program: {e}");
            ExitCode::from(2)
        }
    }
}
