Unsigned OS installers (signed with Tauri updater key) and standalone CLI archives for Windows, macOS, and Linux.

- Desktop ships ONNX Runtime in `resources/` when available at build time and checks `ablebase-releases` for updates.
- Standalone CLI (`ablebase-cli-*`) ships with ONNX Runtime side-by-side and supports `ablebase update`.
- Ranking defaults to `off` (lexical + BM25). Enable Lightweight ML in Settings or via `embed.enable` + `embed.preflight`.
