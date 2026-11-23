# Testing: Skillsbase

## Goals

- Reproducible score/pack/render for fixed fixtures
- No personal Documents data in CI
- Page-budget behavior covered by unit tests + PDF smoke

## Current

- Unit: config defaults, SQLite migrate, scoring ranking, greedy budget, zip roundtrip (`cargo test --workspace`)
- Render smoke: `crates/skillsbase-cli/tests/render_smoke.rs` — demo seed → pack → render → `page_count == 1` (forces `SKILLSBASE_LEXICAL_ONLY=1` so CI needs no ONNX)
- Manual dogfood: migrate → pack → render against `dogfood.db` (personal; not CI)

## Still needed (engine first)

1. Packer calibration regressions when template/`CALIBRATION_VERSION` changes
2. Scoring fixture matrix vs quality bar (private JDs; document overlap in [scoring.md](scoring.md))
3. Optional: wire/test `entity_link` once scoring/packing consume links

CLI envelope goldens are low priority — keep the CLI dogfoodable; do not invest in CLI test matrices until the engine quality bar is solid.

## Commands

```bash
cargo test --workspace
# hybrid scoring locally (downloads MiniLM once; needs matching ONNX Runtime on Windows)
cargo run -q -p skillsbase-cli -- json --db dogfood.db
cargo build -p skillsbase-cli
```

Migrator: local-only against Documents legacy — not CI.
