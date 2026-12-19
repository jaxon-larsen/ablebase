# Ablebase

Ablebase is a local evidence library that builds a general or job-tailored résumé and exports PDF or Word. Desktop and the CLI share one SQLite library, ranking and packing engine, and exporters. There is no in-app LLM.

- Before changing scoring, matching, packing, settings, or the Desktop/CLI contract, read [docs/principles.md](docs/principles.md).
- Start with the [docs index](docs/README.md). Use [architecture](docs/architecture.md), [scoring](docs/scoring.md), and [CLI](docs/cli.md) for implementation work.
- When local `.agents/` rules or skills are present, follow the matching ones. Update `docs/` when architecture, interfaces, or commands change.

## Commands

Run these from the repository root. Use Rust 1.88 or newer, Node.js 22, and the platform Tauri build dependencies.

```sh
cargo build --locked -p ablebase-cli
npm --prefix apps/desktop ci
npm --prefix apps/desktop start
cargo clippy --locked --workspace --all-features --all-targets -- -D warnings
cargo test --locked --workspace --all-features
npm --prefix apps/desktop run test:release
npm --prefix apps/desktop run check
npm --prefix apps/desktop run build
```

`npm start` opens the Tauri window. The Vite dev server alone has no native bridge. Use `--db <path>` or `ABLEBASE_DB` to choose a library. Details: [README](README.md), [release checklist](docs/releases.md).

## Local constraints

- Do not commit, push, stash, or edit unrelated uncommitted files unless you were asked to.
- Save project plans, recommendations and follow-up work in [docs/](docs/README.md). Link new plans from the docs index. Keep proposals separate from instructions for shipped behavior.
- Personal snapshots and dogfood output go in gitignored `dogfood/` inside this repo (for example `dogfood/before/`), never loose under `C:\Users\Jaxon\coding\`.
- On SpaghettiSteed, prefer the CI `ablebase-cli-Windows` / `ablebase-cli-Linux` artifact for the commit under test instead of compiling the full app. Check free space on `C:` before any `cargo` build, share one build per test round, and delete scratch `target` folders when the round no longer needs them.
- Linux CI requires Poppler `pdftotext`. Local tests may skip PDF extraction only when that binary is absent.
