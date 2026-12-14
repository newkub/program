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
- `src/mcp/` is the crate's MCP stdio server (`program mcp`,
  JSON-RPC 2.0) — an optional surface alongside the TUI/CLI, same
  pattern as the sibling CLI submodules.

## Rules

- Keep the clean-architecture layering; `domain/` stays pure.
- Path deps use `../../packages/rs-lib-*` (e.g.
  `ratatui-ui = { path = "../../packages/rs-lib-ratatui-ui" }`), which
  resolves only inside the platform checkout — a standalone clone of
  `newkub/program` cannot build the crate.

## Expected Outcome

- `cargo test` green inside the platform checkout.
