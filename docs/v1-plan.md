# Skillsbase V1 — Execution Plan

Canonical plan for agents and humans working in `C:\Users\Jaxon\coding\skillsbase`.

## Paths

| Path | Role |
|---|---|
| `C:\Users\Jaxon\coding\skillsbase` | **This repo** — public product |
| `C:\Users\Jaxon\Documents\skillsbase` | Legacy Python system — **leave running; do not gut** |
| `skillsbase-workflow` (later) | Private multi-agent ops; CLI consumer only |

No rename of Documents required. No dual-run sync bridge.

## Implementation order

1. License + git hygiene  
2. Pre-code specs: scoring, schema, JSON CLI v0, packer/budget, TOML keys  
3. Typst in-process spike → budget model  
4. Rust core + greedy pack + Typst + JSON CLI  
5. Demo fixtures + tests (no personal Documents data in git)  
6. One-shot migrator from Documents legacy (local)  
7. Tauri + Svelte thin desktop  
8. Later: private workflow sibling  

Items 1–6 are largely done in-tree; remaining product work is stronger tests, calibration tightening, then desktop.

## Architecture

See [architecture.md](architecture.md). Layering rule: if a first-time human must understand it, it is product; agent job ops are a CLI consumer, not core UX.

## Specs (committed)

- [scoring.md](scoring.md) · [schema.md](schema.md) · [cli.md](cli.md) · [packer.md](packer.md) · [config.md](config.md) · [technical.md](technical.md) · [testing.md](testing.md)

## Defer

HiGHS, MCP, gated entity modules, WASM, Protocol 2 in-product, free-text `bounds.strict`.
