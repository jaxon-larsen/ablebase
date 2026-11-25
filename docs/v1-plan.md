# Ablebase V1 — Execution Plan

Canonical plan for working in the Ablebase repository.

## What we’re building

A **simple local tool** to record skills, projects, credentials, and descriptions of what you’ve done — and turn that library into a **job-tailored resume**. Library first; Build resume second (layout + paste JD). No invented claims. Grow a CLI/JSON surface for scripts/agents. Selection ranking is a **hybrid lexical + MiniLM** scorer (not a generative LLM); lexical-only remains the offline fallback.

## Approved phases

1. **Library solid** — add/edit/list evidence; **certifications** as their own category  

2. **Build resume** — layout-first (file kind second, PDF now) → JD → one-page PDF you’d send  
3. **Automation surface** — JSON/CLI for update library + generate/review/obtain resume (MCP only if needed)  
4. **Desktop** — Tauri + Svelte: library first, Build resume, Settings tab (DB-native config & zip import/export)  

Foundation in-tree: Rust engine, SQLite (`schema_version = '5'`), DB-native `LibrarySettings` + presets, score/pack/Typst, CLI/JSON API, Desktop shell (Library, Build resume, Settings), demo CI fixtures.

## Architecture

See [architecture.md](architecture.md). Layering: library + resume engine are the product; CLI is the automation shell; desktop is a thin UI over the same API.

## Specs (committed)

- [scoring.md](scoring.md) · [schema.md](schema.md) · [cli.md](cli.md) · [packer.md](packer.md) · [config.md](config.md) · [technical.md](technical.md) · [testing.md](testing.md)

## Defer

In-app LLM, HiGHS, MCP (until CLI friction), gated entity modules, WASM, Protocol 2 in-product, free-text `bounds.strict`.
