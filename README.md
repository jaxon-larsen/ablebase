# Ablebase

Local tool to **record** your skills, projects, credentials, and experience — then **build a resume** tailored to a job from verified library evidence only.

Ablebase uses deterministic lexical ranking with optional local MiniLM, calibrated greedy page packing, in-process Typst PDF rendering, and JSON/CLI automation over local SQLite.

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
cargo run -q -p ablebase-cli -- match --job job/demo-data-engineer --db library.db
cargo run -q -p ablebase-cli -- pack --job job/demo-data-engineer --accept-matches --db library.db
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

Ranking starts in lexical mode. Enable **Semantic ranking** in Desktop Settings to prepare the selected MiniLM model. Builds use the local cache. See [CLI model preparation](docs/cli.md#semantic-ranking) for automation. On Windows, builds cache `onnxruntime.dll` under `%LOCALAPPDATA%\ablebase-build-cache\onnxruntime\<ver>\`. Use `ORT_DYLIB_PATH` to supply an existing runtime.

## What's new (unreleased)

- **Match → confirm → pack.** A tailored build first proposes skills (`match`): matched, unresolved, and job terms no skill claims. Desktop shows it as a checklist before building; bots must pass `pack --accept-matches` or an edited `--skills a,b,c` (a tailored pack with neither is rejected). Confirmed skills drive fit, and the selection stores them. See [CLI](docs/cli.md#match-confirm-pack).
- **Vocabulary in data, not code.** The old engine rules for `go` / `ai` are gone. Skills carry their own `aliases`, `case_sensitive`, and `needs_context` flags; a flagged-out hit shows up as unresolved instead of being silently dropped. See [Scoring](docs/scoring.md#matching).
- **Bot-editable print order.** `bullet_order` / `entity_order` overrides (via `selection.patch` or `resume.edit`) reorder bullets and entries within a section; `job.load` accepts `jd`, `url` / `link`, and `employer` aliases.
- **Absolute scoring + general fallback.** Tailored scores are no longer stretched to `1.0` by the best hit: they are normalized against the required-passage weight, so a weak JD match stays weak. When a JD names fewer than `scoring.lexical_fit_threshold` skills directly, pack falls back to general-mode ranking instead of promoting noise. See [Scoring](docs/scoring.md).
- **Neutral defaults for new libraries, upgrades for old ones.** New libraries start with a single `Skills` heading, a slim stop list, and no cloud umbrella cap; the `tech-starter` preset restores the Languages/Libraries/Tools/Platforms/Other layout. Existing libraries are migrated (`settings_version` 2) with their previous tech defaults written explicitly, so their packs do not change. See [Architecture](docs/architecture.md#settings-versions--migration).
- **Packer contract.** `max_skills_per_heading` and the cloud umbrella cap now always gate when configured (including Comprehensive builds); `enforce_rules` only controls whether `validate` issues are errors. `presentation.min_skills` is a real minimum with a `warnings` note when it cannot be met. See [Packer](docs/packer.md).
- **Per-resume overrides and award detail.** Override a graduation date for one resume without editing the library (`resume.edit` `field_override`), and print selected award/certification bullets in PDF and Word (library notes stay private and never print).

## Stack & Docs

Rust workspace (`ablebase-core`, `ablebase-optimize`, `ablebase-render`, `ablebase-cli`, `apps/desktop`) · SQLite · Typst 0.15 · Tauri 2 + SvelteKit

[Architecture & config](docs/architecture.md) · [Schema](docs/schema.md) · [Scoring](docs/scoring.md) · [Packer](docs/packer.md) · [CLI & JSON API](docs/cli.md) · [Potential upgrades](docs/upgrades.md)
