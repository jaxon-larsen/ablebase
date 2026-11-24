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

Install, then open **Ablebase**. On first run with no config file, the app creates a library under platform app data (`%APPDATA%\ablebase\library.db` on Windows). Use **Open library…** / **New library…** in the header to switch databases.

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

With a repo `ablebase.toml` (or `skillsbase.toml`), the DB path resolves next to that file (local dogfood). Override with `ABLEBASE_DB` (or `SKILLSBASE_DB`).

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

Legacy YAML migrator (local only; do not commit personal data):

```bash
cargo run -q -p ablebase-cli -- migrate-legacy --from "<path-to-legacy-skillsbase>" --db library.db
```

### Package desktop locally

```bash
cd apps/desktop
npm run tauri build
```

## Stack

Rust workspace · SQLite · Typst in-process · JSON CLI · Tauri 2 + SvelteKit

Crates: `ablebase-core`, `ablebase-optimize`, `ablebase-render`, `ablebase-cli`, `ablebase-desktop` (`apps/desktop`)

Version: **0.1.0** (workspace + `tauri.conf.json` + `package.json`).

Related publish path (legacy Python today; not required for v0.1 desktop): export a public `graph.json` plus curated portfolio PDFs into the [portfolio site](https://jaxon-larsen.github.io) (`src/data/skillsbase/graph.json`, `assets/Resume-*.pdf`). Private library stays local; the site only gets the published snapshot.

## Docs

[V1 plan](docs/v1-plan.md) · [Architecture](docs/architecture.md) · [Scoring](docs/scoring.md) · [Selection model](docs/selection-model.md) · [Schema](docs/schema.md) · [CLI](docs/cli.md) · [Packer](docs/packer.md) · [Config](docs/config.md) · [Testing](docs/testing.md)

Local agent notes (gitignored): `.agents/`
