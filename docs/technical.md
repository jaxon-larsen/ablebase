# Technical Notes: Skillsbase

## Target stack (V1)

| Layer | Choice |
|---|---|
| Language | Rust |
| DB | SQLite (slug PKs; WAL + busy timeout); [schema.md](schema.md) |
| Scoring | Local-heuristic; [scoring.md](scoring.md) |
| Packer | Greedy + calibrated block costs; [packer.md](packer.md) |
| PDF | Typst 0.15 in-process; spike in `prototypes/typst-spike` |
| CLI | JSON envelope + sugar; [cli.md](cli.md) |
| Desktop | Tauri 2 + Svelte (after CLI) |
| Config | `skillsbase.toml`; [config.md](config.md) |

## Interchange

- Export/import: JSON zip (`library.export` / `library.import`)
- Legacy: `skillsbase migrate-legacy --from …` (lossy; tools→skills; skips classes/publications)
- Later: JSON Resume ingress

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
