# Testing: Ablebase

## Goals

- Reproducible score/pack/render for fixed fixtures
- No personal data in CI
- Page-budget behavior covered by unit tests + PDF smoke

## Current

- Unit: config defaults, SQLite schema, scoring ranking, greedy budget, zip roundtrip (`cargo test --workspace`)
- Render smoke: `crates/ablebase-cli/tests/render_smoke.rs` — demo seed → pack → render → `page_count == 1` (forces `ABLEBASE_LEXICAL_ONLY=1` so CI needs no ONNX)
- Manual testing: pack → render against a local database (not CI)

## Still needed (engine first)

1. Packer calibration regressions when template/`CALIBRATION_VERSION` changes
2. Scoring fixture matrix vs quality bar (document benchmark overlap in [scoring.md](scoring.md))
3. Site-export / `exclude` filter tests (`ablebase-core::site_export`)
4. Optional: wire/test `entity_link` once scoring/packing consume links

CLI envelope goldens are low priority — keep the CLI lean until the engine quality bar is solid.

## Commands

```bash
cargo test --workspace
# hybrid scoring locally (downloads MiniLM once; needs matching ONNX Runtime on Windows)
cargo run -q -p ablebase-cli -- json --db library.db
cargo build -p ablebase-cli
```
