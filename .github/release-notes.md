## What's new in 0.3.2

- **Balanced 1-page defaults:** automatic generation now keeps eligible skills alongside competing experience bullets on crowded 1-page résumés without requiring manual section limits.
- **Restored builder polish:** template layout previews (`template.preview`), interactive proof pages with click-to-edit, in-app Word preview, clean design labels (including paper size, GPA, and project type toggles), duplicate-skill warnings, opt-in `linked_only` filtering, and manual **Check for updates** in Settings.
- **One-click library upgrade:** removed the mandatory `v0.2.2` reader/recovery bundle requirement per Principle 13. Opening a pre-0.3 database opens a simple confirmation card that copies validated evidence into a new file (`<name>-v10.db`) while leaving your original untouched.
- **Release & CI hardening:** fixed `fieldset.panel` card borders/padding across Desktop, removed raw JSON preview dumps, verified API command parity in CI (`check-docs.mjs`), and enabled Rust cache saving for Linux and macOS release builds.

### Upgrading an existing library

Existing libraries are **never migrated in place**. Opening a pre-0.3 database prompts you to copy your evidence (entries, bullets, links, identities, exclusions, descriptions and unambiguous skill aliases) into a new file (`<name>-v10.db`), leaving the original untouched with its old drafts, postings, presets, settings and histories.

From the CLI:

```sh
ablebase --db <old.db> library upgrade --destination <new.db>
ablebase --db <old.db> library upgrade --destination <new.db> --preview-id <id> --confirm
```

Update any scripts or `ABLEBASE_DB` overrides to point at the new database.

## Downloads

Windows, macOS, and Linux installers are unsigned at the OS level. Ablebase verifies signed desktop updates.

- Desktop ships ONNX Runtime in `resources/` when available at build time and checks `ablebase-releases` for updates.
- Standalone CLI (`ablebase-cli-*`) ships with ONNX Runtime side-by-side and supports `ablebase update`.
- Ranking defaults to `off` (lexical + BM25). Enable Lightweight ML in Settings or via `embed.enable` + `embed.preflight`.
