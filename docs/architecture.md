# System Architecture: Skillsbase

> Living architecture. Update when boundaries change. Cite source when code exists.

## High-level overview

Skillsbase is a **local evidence library** that can **build a job-tailored resume**:

- **Library first** — profile, experience, education, projects, skills, awards, certifications
- **Build resume** — layout (+ file kind later) + job description → score → pack (page budget) → Typst PDF
- **Edit resume** — view PDF + document map; edit a block with scope `once` (selection presentation) or `library`; recompile
- **CLI / JSON API** — same capabilities for humans, scripts, and future LLM agents (see [cli.md](cli.md))
- **Desktop** — Tauri 2 + SvelteKit (`apps/desktop`): library UI + Build resume + document-map edit (`once` \| `library`)
- **Not in this repo** — multi-agent job queue (private `skillsbase-workflow` consumer); no in-app LLM

```mermaid
flowchart TB
  Desktop[Tauri Svelte UI later]
  CLI[ablebase-cli]
  Core[ablebase-core]
  Opt[ablebase-optimize]
  Rend[ablebase-render]
  DB[(SQLite library)]
  Legacy[Documents skillsbase legacy]
  Workflow[Private workflow later]

  Desktop --> Core
  CLI --> Core
  CLI --> Opt
  CLI --> Rend
  Workflow -->|CLI only| CLI
  Core --> DB
  Opt --> Core
  Rend --> Core
  Legacy -.->|migrate-legacy| DB
```

## Domain boundaries

- **Library (`ablebase-core`):** durable evidence + `exclude`; slug PKs — see [schema.md](schema.md)
- **Score / pack (`ablebase-optimize` + core scoring):** JD relevance → greedy selection under page budget
- **Selection:** which entities/bullets/skills appear for a job + optional `presentation` overrides (same SQLite file)
- **Render (`ablebase-render`):** Typst in-process → PDF + document map under `--out` / `out_dir`; `render` rows store paths
- **Config:** `ablebase.toml` (or `skillsbase.toml`) with layered presentation prefs — see [config.md](config.md); no product workflow engine

## Data flow (create / edit resume)

1. User/agent provides JD text (or general/portfolio mode).
2. `score` ranks bullets/entities/skills via hybrid MiniLM when available, else local-heuristic (see [scoring.md](scoring.md)).
3. `pack` greedily fills calibrated block budget → `Selection` ([packer.md](packer.md)).
4. User may toggle inclusion (`selection.patch`) or edit text/presentation (`resume.edit` with `once` \| `library`).
5. `render` compiles Typst → PDF and emits a **document map** for outline / future PDF hit-testing.

Presentation resolve: selection override → toml prefs → built-in defaults → library text.

Desktop Phase 4: PDF preview + outline (from document map) → edit pane → `resume.edit` → re-render.

## Explicit non-boundaries (legacy only)

Protocol 2 CAS, commute rules, personal graduation paths, Gemini quota — stay in Documents legacy / future private workflow repo.
