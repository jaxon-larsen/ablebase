# System Architecture: Skillsbase

> Living architecture. Update when boundaries change. Cite source when code exists.

## High-level overview

Skillsbase is a **local-first** resume engine:

- **Library** — user evidence (profile, experience, education, projects, skills, awards)
- **Core API** — validate, score (JD vs evidence), pack (page budget), render (Typst PDF)
- **CLI** — versioned JSON envelope (primary automation surface; see [cli.md](cli.md))
- **Desktop** (later) — Tauri + Svelte thin UI over the same API
- **Not in this repo** — multi-agent job queue (private `skillsbase-workflow` consumer)

```mermaid
flowchart TB
  Desktop[Tauri Svelte UI]
  CLI[JSON CLI]
  Core[skillsbase-core]
  DB[(SQLite library)]
  Pack[Greedy packer]
  PDF[Typst renderer]
  Legacy[Documents skillsbase legacy]
  Workflow[Private workflow later]

  Desktop --> Core
  CLI --> Core
  Workflow -->|CLI only| CLI
  Core --> DB
  Core --> Pack
  Core --> PDF
  Legacy -.->|one-shot migrator at cutover| DB
```

## Domain boundaries

- **Library:** durable evidence + claim flags (`exclude`, structured limits later); slug PKs — see [schema.md](schema.md)
- **Selection:** which entities/bullets/skills appear for a job (same SQLite file)
- **Render:** Typst template → PDF bytes / files under app data; `render` rows point at paths
- **Config:** `skillsbase.toml` (V1); no product workflow engine; no DB settings overrides

## Data flow (create resume)

1. User/agent provides JD text (or general/portfolio mode).
2. `score` ranks bullets/entities/skills via local-heuristic (see [scoring.md](scoring.md)).
3. `pack` greedily fills calibrated block budget → `Selection` ([packer.md](packer.md)).
4. User may toggle selection via CLI/UI.
5. `render` compiles Typst → PDF.

## Explicit non-boundaries (legacy only)

Protocol 2 CAS, commute rules, personal graduation paths, Gemini quota — stay in Documents legacy / future private workflow repo.
