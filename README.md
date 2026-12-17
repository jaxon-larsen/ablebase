# Ablebase

Local tool to **record** your skills, projects, credentials, and experience — then **build a resume** tailored to a job from verified library evidence only.

Ablebase uses deterministic passage-weighted lexical and BM25 ranking with opt-in local ML cross-encoder reranking, calibrated greedy page packing, in-process Typst PDF rendering, and JSON/CLI automation over local SQLite.

## Install (end users)

Download the installer for your platform from [GitHub Releases](https://github.com/jaxon-larsen/ablebase-releases/releases). The installers are unsigned at the operating system level. Ablebase verifies signed desktop updates.

| Platform | Artifact |
|---|---|
| Windows | `.exe` (NSIS) or `.msi` |
| macOS | `.dmg` |
| Linux | `.AppImage` or `.deb` |

On first run, **Ablebase** creates a library under platform app data (`%APPDATA%\ablebase\library.db` on Windows). Use **Open…** / **New…** in the header to switch databases, and link skills to supporting evidence in the Library view.

Open **Résumés** to browse templates or return to a saved draft. Choose a page target and format, then optionally paste a job description to review matching skills. In the [résumé builder](docs/builder.md), add evidence from the library or click a heading, entry, date or bullet in the preview to edit it. Apply any pending changes and use **Save as…** to export a PDF or editable Word document.

In **Settings**, configure resume defaults, ML resume-generation tools, and validation rules, save portfolio JSON with **Export library…**, back up and restore the full library, or revert recent library edits.

> Builds are unsigned — Windows SmartScreen / macOS Gatekeeper may warn.

## Develop

```bash
# CLI
cargo build -p ablebase-cli

# Desktop (opens the Tauri window — not a browser tab)
cd apps/desktop
npm install
npm start          # same as: npm run tauri dev
```

Use the **Ablebase** window that opens (`npm run dev` starts Vite without Tauri IPC). Target a specific database via `--db <path>` or `ABLEBASE_DB`.

### Demo → PDF (CLI)

```powershell
cargo build -p ablebase-cli
# seed fictional persona (PowerShell)
Get-Content fixtures/demo/seed.jsonl | ForEach-Object {
  $_ | cargo run -q -p ablebase-cli -- json --db library.db
}
cargo run -q -p ablebase-cli -- match --job job/demo-data-engineer --db library.db
cargo run -q -p ablebase-cli -- resume build --starter technical --fit-policy strict --pages 1 --job job/demo-data-engineer --accept-matches --db library.db
cargo run -q -p ablebase-cli -- render --selection selection/job/demo-data-engineer --out output --db library.db
```

The rendered PDF lands at `output/selection_job_demo-data-engineer.pdf`. Export a portfolio snapshot with `ablebase export-site --out <site-root>` (optional `--resume <selection_id>=<pdf_path>`).

### Tests & checks

```bash
cargo test --workspace --all-features
cargo clippy --workspace --all-features --all-targets -- -D warnings

cd apps/desktop
npm run check && npm run build
```

Ranking starts in `off` (lexical + BM25) mode. Select **Lightweight** under **Settings → Ranking** (`ML resume-generation tools`) to download and prepare the local cross-encoder reranker (~40 MB). Builds use the local cache. See [CLI ML tier preparation](docs/cli.md#host-ml-ranking-tiers) for automation. On Windows, builds cache `onnxruntime.dll` under `%LOCALAPPDATA%\ablebase-build-cache\onnxruntime\<ver>\`. Use `ORT_DYLIB_PATH` to supply an existing runtime.

## Stack & Docs

Rust workspace (`ablebase-core`, `ablebase-optimize`, `ablebase-render`, `ablebase-cli`, `apps/desktop`) · SQLite · Typst 0.15 · Tauri 2 + SvelteKit

[Résumé builder](docs/builder.md) · [Architecture & config](docs/architecture.md) · [Schema](docs/schema.md) · [Scoring](docs/scoring.md) · [Packer](docs/packer.md) · [CLI & JSON API](docs/cli.md) · [Potential upgrades](docs/upgrades.md)
