# Ablebase

Local tool to **record** your skills, projects, credentials, and what you’ve done — then **build a resume** tailored to a job from that library only.

Library first. Build resume: choose a layout, paste a job description, get a one-page PDF (no invented claims). No in-app LLM; CLI/JSON grows so scripts can drive the same flows. Data stays in local SQLite.

## Install (end users)

Download an unsigned installer from [GitHub Releases](https://github.com/jaxon-larsen/ablebase/releases) for your OS:

| Platform | Artifact |
|---|---|
| Windows | `.exe` (NSIS) or `.msi` |
| macOS | `.dmg` |
| Linux | `.AppImage` or `.deb` |

Install, then open **Ablebase**. On first run, the app creates a library under platform app data (`%APPDATA%\ablebase\library.db` on Windows). Use **Open…** / **New…** in the header to switch databases (your choice is remembered across Desktop and CLI in `%LOCALAPPDATA%\ablebase\state.json`), and configure resume layout, skill categories, scoring rules, and `.zip` backups in **Settings**.

> Builds are unsigned for v0.1 — Windows SmartScreen / macOS Gatekeeper may warn. Prefer installing from a Release you trust.

## Develop

```bash
# CLI
cargo build -p ablebase-cli

# Desktop (Tauri window — not a browser tab)
cd apps/desktop
npm install
npm start          # same as: npm run tauri dev
```

Use the **Ablebase** window that opens. `npm run dev` only starts Vite; Tauri APIs fail there.

Pass `--db <path>` or set `ABLEBASE_DB` to target a specific database file in CLI or Desktop.

### Demo → PDF (CLI)

```bash
cargo build -p ablebase-cli
# seed fictional persona (PowerShell)
Get-Content fixtures/demo/seed.jsonl | ForEach-Object {
  $_ | cargo run -q -p ablebase-cli -- json --db library.db
}
cargo run -q -p ablebase-cli -- pack --job job/demo-data-engineer --db library.db
cargo run -q -p ablebase-cli -- render --selection selection/job/demo-data-engineer --out output --db library.db
```

PDF lands at `output/selection_job_demo-data-engineer.pdf`.

JSON automation loop: [docs/cli.md](docs/cli.md#automation-loop-phase-3).

### Package desktop locally

```bash
cd apps/desktop
npm run tauri build
```

## Stack

Rust workspace · SQLite · Typst in-process · JSON CLI · Tauri 2 + SvelteKit

Crates: `ablebase-core`, `ablebase-optimize`, `ablebase-render`, `ablebase-cli`, `ablebase-desktop` (`apps/desktop`)

Version: **0.1.0** (workspace + `tauri.conf.json` + `package.json`).

Related publish path: `ablebase export-site --out <portfolio-repo>` writes `src/data/ablebase.json` (and optional resume PDFs under paths you pass with `--resume`). Your local database stays private; the site only receives the exported snapshot.

## Docs

[V1 plan](docs/v1-plan.md) · [Architecture](docs/architecture.md) · [Scoring](docs/scoring.md) · [Selection model](docs/selection-model.md) · [Schema](docs/schema.md) · [CLI](docs/cli.md) · [Packer](docs/packer.md) · [Config](docs/config.md) · [Testing](docs/testing.md)

Local agent notes (gitignored): `.agents/`
