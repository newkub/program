//! # `cli-tools`
//!
//! Standalone dev-tools launcher: lists globally installed packages from
//! package managers (cargo/npm/bun/scoop/winget/mise/brew/pipx) plus custom
//! tools defined in `<data-dir>/tools.toml`, and runs/updates them.
//! Interactive ratatui TUI by default, plus non-interactive subcommands
//! (`list`/`run`/`pin`/`unpin`/`update`/`check`/`usage`). Follows Clean
//! Architecture: `domain` (pure models) → `application` (use cases + ports)
//! → `adapters` (tool scanners, JSON stores) → `presentation` (TUI) /
//! `cli` (binary arg parsing).

pub mod adapters;
pub mod application;
pub mod domain;
pub mod presentation;
pub mod shared;
