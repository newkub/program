---
name: program-cli
description: Wrikka program — standalone dev-tools launcher (package-manager tools plus custom tools, dual-mode ratatui TUI + CLI)
related:
  - follow-agents-md
  - follow-monorepo
---

# AGENTS.md — apps/program (crate `program`, was `tools`)

## Goal

Standalone dev-tools launcher — package-manager tools plus custom
tools, dual-mode ratatui TUI + CLI, clean architecture. See
`README.md` for the full surface.

## Scope

- Standalone crate: own `Cargo.toml` + `Cargo.lock` — NOT a bun/moon
  workspace and NOT part of the root cargo workspace.
- Entry points: `src/lib.rs` + `src/main.rs`.

## Rules

- Keep the clean-architecture layering; `domain/` stays pure.
- Known gap (deps audit, `.agents/reports/deps-audit.md`): path deps
  under `../packages/packages/rs-lib-*` resolve to paths that do not
  exist — verify `Cargo.toml` before assuming the crate builds.

## Expected Outcome

- `cargo test` green once the broken path deps are resolved.
