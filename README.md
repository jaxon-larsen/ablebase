# Skillsbase

Local tool to **record** your skills, projects, credentials, and what you’ve done — then **build a resume** tailored to a job from that library only.

Library first. Build resume: choose a layout, paste a job description, get a one-page PDF (no invented claims). No in-app LLM; CLI/JSON grows so scripts can drive the same flows. Data stays in local SQLite.

## Quick start (demo → PDF)

```bash
cargo build -p skillsbase-cli
# seed fictional persona (PowerShell)
Get-Content fixtures/demo/seed.jsonl | ForEach-Object {
  $_ | cargo run -q -p skillsbase-cli -- json --db library.db
}
cargo run -q -p skillsbase-cli -- pack --job job/demo-data-engineer --db library.db
cargo run -q -p skillsbase-cli -- render --selection selection/job/demo-data-engineer --out output --db library.db
```

PDF lands at `output/selection_job_demo-data-engineer.pdf`.

JSON automation: `echo '{...}' | cargo run -q -p skillsbase-cli -- json` (see [docs/cli.md](docs/cli.md)).

Legacy YAML (local only; do not commit personal data):

```bash
cargo run -q -p skillsbase-cli -- migrate-legacy --from "C:\Users\Jaxon\Documents\skillsbase" --db library.db
```

## Stack

Rust workspace · SQLite · Typst in-process · JSON CLI · Tauri + Svelte (desktop later)

Crates: `skillsbase-core`, `skillsbase-optimize`, `skillsbase-render`, `skillsbase-cli`

## Docs

[V1 plan](docs/v1-plan.md) · [Architecture](docs/architecture.md) · [Scoring](docs/scoring.md) · [Selection model](docs/selection-model.md) · [Schema](docs/schema.md) · [CLI](docs/cli.md) · [Packer](docs/packer.md) · [Config](docs/config.md) · [Testing](docs/testing.md)

Local agent config (gitignored): `.agents/`

## Related

Legacy Python workflow (still live): `C:\Users\Jaxon\Documents\skillsbase` — do not commit personal evidence here.
