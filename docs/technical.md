# Technical Notes: Ablebase

## Target stack (V1)

| Layer | Choice |
|---|---|
| Language | Rust |
| DB | SQLite (slug PKs; WAL + busy timeout); [schema.md](schema.md) |
| Scoring | Hybrid MiniLM when available, else local-heuristic; [scoring.md](scoring.md) |
| Packer | Greedy + calibrated block costs; [packer.md](packer.md) |
| PDF | Typst 0.15 in-process (`ablebase-render`) |
| CLI | Minimal JSON envelope + sugar; [cli.md](cli.md) |
| Desktop | Tauri 2 + SvelteKit (`apps/desktop`) |
| Config | `library.db` `settings` + host `state.json`; [config.md](config.md) |

## Interchange

- Export/import: JSON zip via `library.export` / `library.import` (manifest `ablebase-library.json`)
- Site: `export-site` / `site.export` → `src/data/ablebase.json` (+ optional PDFs)
- Later: JSON Resume ingress

## Conventions

- No personal data fixtures in git (demo persona only)
- `schema_version` on CLI payloads (API envelope `1`; DB migrations separate)
- Config keys only for implemented features
- Crates: `ablebase-core`, `ablebase-optimize`, `ablebase-render`, `ablebase-cli`, `ablebase-desktop`

## Verification

```bash
cargo test --workspace
cargo clippy --workspace -- -D warnings
cargo build -p ablebase-cli
```

CI should cache Cargo `target/` — first Typst-linked compile is heavy (~minutes cold).
