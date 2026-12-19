## What's new in 0.2.2

- Repacking a saved draft preserves your choices. Use `--refill` to add evidence or `--fresh` to rebuild. Set a project limit with `--max-projects` when needed.
- Preview edits, undo changes, and override education details on one résumé without changing your library.
- Desktop and CLI now agree on bullet order, visibility, and packing limits. PDF exports preserve explicit line breaks in bullets.
- Rendering stays offline by default. Run `ablebase validate --selection <id> --check-links --strict` before export to catch broken or inconclusive links.

## Downloads

Windows, macOS, and Linux installers are unsigned at the OS level. Ablebase verifies signed desktop updates.

- Desktop ships ONNX Runtime in `resources/` when available at build time and checks `ablebase-releases` for updates.
- Standalone CLI (`ablebase-cli-*`) ships with ONNX Runtime side-by-side and supports `ablebase update`.
- Ranking defaults to `off` (lexical + BM25). Enable Lightweight ML in Settings or via `embed.enable` + `embed.preflight`.
