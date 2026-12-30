## What's new in 0.4.0

- **Redesigned Desktop workspace:** new masthead, grouped editorial Library browser, single-row saved résumés list, focused two-path creation flow (`Build for me` and `Choose entries myself`) with reviewed selection before saving, and a page-centered editor with compact outline, direct wording edits, and narrow `Outline` / `Page preview` switching.
- **Upgraded résumé typography (PDF & Word):** refreshed all five built-in styles (`Modern`, `Classic`, `Compact`, `Editorial`, `Minimal`) with accent-colored titles, crisp tracked headings and rules, proper section/entry/bullet spacing hierarchy, clean Education field formatting, ordered contact details, and non-redundant skill labels.
- **Formatting-only fit & strict PDF limits:** separate `Style` and `Layout` tools preview formatting changes on the saved selection without altering chosen evidence, and optional `Require PDF to fit` blocks over-target PDF downloads while keeping Word export available.
- **Privacy, concurrency & recovery safety:** partial bullet edits with conflict checks, explicit destinations for newly shared links, 3-way conflict-aware Library reverts with detailed previews, reviewed `portfolio.json` preview and export shared by Library and Settings, stale-preview validation across edits/suggestions/reviews/exports, and unsaved-change protection on app updates.
- **Updated app icon:** Desktop now ships the stacked-A Ablebase mark on a warm cream rounded square.

### Upgrading an existing library

Existing libraries using SQLite schema 10 (from 0.3.x) open directly with no conversion. Older libraries (schemas 5–9) are **never migrated in place**: opening one prompts you to copy validated evidence into a new file (`<name>-v10.db`), leaving the original untouched with its old drafts, postings, presets, settings and histories.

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
