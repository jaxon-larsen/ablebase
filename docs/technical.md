# Technical Notes: Skillsbase

## Target stack (V1)

| Layer | Choice |
|---|---|
| Language | Rust |
| DB | SQLite (slug PKs; WAL + busy timeout); [schema.md](schema.md) |
| Scoring | Local-heuristic; [scoring.md](scoring.md) |
| Packer | Greedy + calibrated block costs; [packer.md](packer.md) |
| PDF | Typst 0.15 in-process (`skillsbase-render`; spike in `prototypes/typst-spike`) |
| Packer | `skillsbase-optimize` greedy + provisional calibration |
| CLI | Minimal JSON envelope + sugar for dogfood; [cli.md](cli.md) — not a feature focus |
| Desktop | Tauri 2 + Svelte after engine quality |
| Config | `skillsbase.toml`; [config.md](config.md) |

## Interchange

- Export/import: JSON zip via JSON commands `library.export` / `library.import` (no human `library` subcommand yet)
- Legacy: `skillsbase migrate-legacy --from …` (lossy; tools→skills; skips classes/publications; writes `entity_link` when present)
- Later: JSON Resume ingress; platform app-data DB default when no config file

## Conventions

- No personal data fixtures in git (demo persona only)
- `schema_version` on CLI payloads
- Config keys only for implemented features
- Crates: `skillsbase-core`, `skillsbase-optimize`, `skillsbase-render`, `skillsbase-cli`

## Verification

```bash
cargo test --workspace
cargo clippy --workspace -- -D warnings
cargo build -p skillsbase-cli
```

CI should cache Cargo `target/` — first Typst-linked compile is heavy (~minutes cold).
