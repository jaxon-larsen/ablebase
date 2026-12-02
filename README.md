# Ablebase

Local tool to **record** your skills, projects, credentials, and experience — then **build a resume** tailored to a job from verified library evidence only.

No in-app LLM; deterministic lexical + local `all-MiniLM-L6-v2` hybrid ranking with offline fallback, calibrated greedy page packing, in-process Typst PDF rendering, and JSON/CLI automation over local SQLite.

## Install (end users)

Download an unsigned installer from [GitHub Releases](https://github.com/jaxon-larsen/ablebase/releases):

| Platform | Artifact |
|---|---|
| Windows | `.exe` (NSIS) or `.msi` |
| macOS | `.dmg` |
| Linux | `.AppImage` or `.deb` |

On first run, **Ablebase** creates a library under platform app data (`%APPDATA%\ablebase\library.db` on Windows). Use **Open…** / **New…** in the header to switch databases. In **Build resume**, paste a job description for a tailored resume or choose **Comprehensive** for a longer general-purpose draft. Choose a layout, page target, and file kind, then use **Save as** to export a PDF or an editable Word document. In **Settings**, set paper size, save portfolio JSON with **Export library…**, or back up and restore the full library.

> Builds are unsigned for v0.1 — Windows SmartScreen / macOS Gatekeeper may warn.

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
cargo run -q -p ablebase-cli -- pack --job job/demo-data-engineer --db library.db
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

Set `ABLEBASE_LEXICAL_ONLY=1` to skip loading the ONNX embedding model in offline/CI runs. On Windows builds, `crates/ablebase-core/build.rs` caches `onnxruntime.dll` under `%LOCALAPPDATA%\ablebase\onnxruntime\<ver>\` (`ORT_DYLIB_PATH` overrides).

## Stack & Docs

Rust workspace (`ablebase-core`, `ablebase-optimize`, `ablebase-render`, `ablebase-cli`, `apps/desktop`) · SQLite · Typst 0.15 · Tauri 2 + SvelteKit

[Architecture & config](docs/architecture.md) · [Schema](docs/schema.md) · [Scoring](docs/scoring.md) · [Packer](docs/packer.md) · [CLI & JSON API](docs/cli.md) · [Potential upgrades](docs/upgrades.md)
