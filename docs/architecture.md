# System Architecture: Ablebase

> Living architecture. Update when boundaries change. Cite source when code exists.

## High-level overview

Ablebase is a **local evidence library** that can **build a job-tailored resume**:

- **Library first** — profile, experience, education, projects, skills, awards, certifications, classes, and publications
- **Build resume** — layout (+ file kind later) + job description → score → pack (page budget) → Typst PDF
- **Edit resume** — SVG/PDF preview + document map; edit a block with scope `once` (selection presentation) or `library`; recompile
- **CLI / JSON API** — same capabilities for humans, scripts, and future LLM agents (see [cli.md](cli.md))
- **Desktop** — Tauri 2 + SvelteKit (`apps/desktop`): library UI + Build resume + click-to-edit
- **Site export** — public graph JSON (+ optional resume PDFs) for portfolio sites
- **No in-app LLM** — local deterministic + optional embedding ranking only

```mermaid
flowchart TB
  Desktop[Tauri Svelte UI]
  CLI[ablebase-cli]
  Core[ablebase-core]
  Opt[ablebase-optimize]
  Rend[ablebase-render]
  DB[(SQLite library)]

  Desktop --> Core
  CLI --> Core
  CLI --> Opt
  CLI --> Rend
  Core --> DB
  Opt --> Core
  Rend --> Core
```

## Domain boundaries

- **Library (`ablebase-core`):** durable evidence + `exclude`; slug PKs — see [schema.md](schema.md)
- **Score / pack (`ablebase-optimize` + core scoring):** JD relevance → greedy selection under page budget
- **Selection:** which entities/bullets/skills appear for a job + optional `presentation` overrides (same SQLite file)
- **Render (`ablebase-render`):** Typst in-process → PDF + document map under `--out` / `out_dir`; `render` rows store paths
- **Config:** Per-library `settings` inside `library.db` (presentation, layout presets, skill categories, scoring rules); host `state.json` for `last_db_path` — see [config.md](config.md)

## Data flow (create / edit resume)

1. User/agent provides JD text (or general/portfolio mode).
2. `score` ranks bullets/entities/skills via hybrid MiniLM when available, else local-heuristic (see [scoring.md](scoring.md)).
3. `pack` greedily fills calibrated block budget → `Selection` ([packer.md](packer.md)).
4. User may toggle inclusion (`selection.patch`) or edit text/presentation (`resume.edit` with `once` \| `library`).
5. `render` compiles Typst → PDF and emits a **document map** for outline / future PDF hit-testing.

Presentation resolve: selection override (`presentation_json`) → library `settings` (`library.db`) → built-in defaults → library text.

Desktop Phase 4: SVG/PDF preview + outline (from document map) → edit pane → `resume.edit` → re-render.
