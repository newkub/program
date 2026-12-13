# cli-tools

A standalone dev-tools launcher — package-manager tools plus custom tools, dual-mode ratatui TUI + CLI, clean architecture.

[API References](#api-references) · [Development](#development) · [License](#license)

## Introduction

One registry of dev tools — run, chain, pin, and track them from TUI or shell.

`cli-tools` discovers package-manager tools and user-defined `tools.toml` entries, then runs them in the foreground with optional chaining, pinning, update commands, PATH checks, and a usage log. Bare `cli-tools` opens the ratatui TUI; subcommands give scriptable `--json` output.

## Features

The capability set of the crate.

| Feature | Description | Concept | Principle |
|---|---|---|---|
| Tool Registry | Package-manager tools + custom `[tools.<name>]` entries | `ToolList::load` | One list, many sources |
| Dual Mode | Bare `cli-tools`/`tui` → ratatui TUI; subcommands → text/`--json` | `cli::dispatch` outcomes | Same core, two surfaces |
| Run & Chain | `run <name> [-- args]`, `chain <n1,n2,...> [--parallel]` | foreground exec + exit codes | Stop on first failure |
| Pin & Update | `pin`/`unpin`, `update` runs the tool's update command | `pins.json`, `tools.toml` `update` field | Favorites stay fresh |
| Health & Stats | `check` PATH probes, `usage` run/update/check stats | `usage.jsonl` append log | Know what you actually run |
| Clean Architecture | `domain → application → adapters → presentation` | ports/adapters | Testable core, swappable IO |

## How it Works

`cli::dispatch` parses argv into an `Outcome` (Interactive/Done/Exit); the TUI or `commands::*` use cases read/write the data dir (`tools.toml`, `pins.json`, `usage.jsonl`, `settings.json`) through adapters.

```text
argv ──► cli::dispatch ──► Outcome::Interactive → presentation::tui (ratatui)
                     └──► Outcome::Done/Exit   → cli::commands (list/run/chain/add/…)
                                                        │
                              application use cases ◄────┤
                                                        ▼
                              adapters: tools sources · exec · settings · paths
                              data dir: tools.toml · pins.json · usage.jsonl · settings.json
```

## Get Started

Prerequisites — Rust 1.70+ (`rustup`); verify with `cargo --version`.

```bash
git clone https://github.com/wrikka/cli-tools && cd cli-tools
cargo build --release
./target/release/cli-tools help
```

Expected: usage text listing `list`, `run`, `chain`, `add`, `pin`, `update`, `check`, `usage`.

## Usage

Subcommands for scripting; bare invocation for the TUI.

### TUI

```bash
cli-tools          # interactive tool browser/launcher
cli-tools tui      # explicit
```

### CLI

```bash
cli-tools list [--group <g>] [--json]
cli-tools run <name> [args]             # `run foo -- --flag` also works
cli-tools chain <n1,n2,...> [--parallel]
cli-tools add <name> "desc ;; cmd ;; update" [--group <g>]
cli-tools pin <name>
cli-tools unpin <name>
cli-tools update <name>
cli-tools check [name]                  # no arg = PATH check all tools
cli-tools usage [--since today|week|month|Nd] [--all] [--json]
```

## Configuration

Data-dir state files and global flags.

| Variable / file | Required | Purpose |
|---|---|---|
| `--data-dir <dir>` / `CLI_TOOLS_HOME` | no | Data directory (default `~/cli-tools`) |
| `<data>/tools.toml` | no | Custom tools: `[tools.<name>]` `desc`/`cmd`/`update`/`group`/`env` |
| `<data>/pins.json` | no | Pinned tools |
| `<data>/usage.jsonl` | no | Append-only run/update/check stats |
| `<data>/settings.json` | no | Key→value settings |
| `--json` / `-j` | no | Machine-readable output (global) |

## For Agents

Agent-facing contract for contributors.

- `src/application/ports.rs` — port traits adapters implement
- `src/cli/mod.rs` `print_usage` — canonical command surface
- `<data>/tools.toml` — declarative tool definitions agents can add via `cli-tools add`

## API References

Subcommands and flags.

### `cli-tools <command>`

| API | Option | Description |
|---|---|---|
| `cli-tools <command>` | `--` | `tui`, `list`, `run`, `chain`, `add`, `pin`, `unpin`, `update`, `check`, `usage`, `help` |
| | `--data-dir <dir>` | Data dir (env `CLI_TOOLS_HOME`, default `~/cli-tools`) |
| | `--json` / `-j` | Machine-readable output (global) |
| | `list --group <g>` | List only tools in group `<g>` |
| | `run <name> [args]` | Run a tool in the foreground; `--` separator supported |
| | `chain <n1,n2,...>` | Run tools in order, stop on first failure |
| | `chain --parallel` | Run all concurrently, report every exit code |
| | `add <name> "spec"` | Add/update a custom tool; spec = `"desc ;; cmd ;; update"` |
| | `pin` / `unpin <name>` | Pin/unpin a tool |
| | `update <name>` | Run the tool's update command |
| | `check [name]` | Verify binary on PATH; with a name also probes `<cmd> --version` |
| | `usage --since <spec>` | Stats; spec = `today`/`week`/`month`/`Nd`; `--all` = everything |

## Resources

Documentation and project files.

- `Cargo.toml` — crate metadata and dependencies
- `src/cli/mod.rs` — dispatch and canonical usage text
- `src/application/paths.rs` — data-dir file layout

## Development

```bash
git clone https://github.com/wrikka/cli-tools && cd cli-tools
cargo check
cargo test
cargo clippy --all-targets
cargo run            # TUI
cargo run -- help    # CLI help
```

| Task | Command |
|---|---|
| Check | `cargo check` |
| Tests | `cargo test` |
| Lint | `cargo clippy --all-targets` |
| Run TUI | `cargo run` |
| Run CLI | `cargo run -- <cmd>` |

## License

MIT — declared in `Cargo.toml` (`license = "MIT"`).
