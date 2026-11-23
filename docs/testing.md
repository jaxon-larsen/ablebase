# Testing: Skillsbase

## Goals

- Reproducible score/pack/render for fixed fixtures
- No personal Documents data in CI
- Page-budget behavior covered by unit tests + PDF smoke

## Current

- Unit: config defaults, SQLite migrate, scoring ranking, greedy budget, zip roundtrip (`cargo test --workspace`)
- Manual dogfood: `fixtures/demo/seed.jsonl` → pack → render (1-page PDF)

## Still needed

1. CLI envelope golden I/O (`schema_version`)
2. Render smoke in CI (demo → `page_count`)
3. Scoring fixture matrix vs quality bar (private JDs; document overlap in [scoring.md](scoring.md))
4. Packer calibration regressions when template/costs change

## Commands

```bash
cargo test --workspace
cargo build -p skillsbase-cli
```

Migrator: local-only against Documents legacy — not CI.
