# Architecture and configuration

[Desktop](../apps/desktop/src/lib/api.ts) captures the current library path on each invocation. The [Tauri bridge](../apps/desktop/src-tauri/src/lib.rs) handles discovery, native dialogs and updates. [CLI flags](../crates/ablebase-cli/src/main.rs) construct the same API 3 request as JSON stdin. Both clients call the [typed dispatcher](../crates/ablebase-build/src/dispatch.rs). Commands validate the envelope and payload before opening a database. Host maintenance runs independently of the active library.

## How a draft becomes a document

1. Core owns [SQLite](schema.md), typed evidence, revisions, [templates](../crates/ablebase-core/src/template.rs) and [documents](../crates/ablebase-core/src/document.rs).
2. Build creates an empty outline or [generates a snapshot](../crates/ablebase-build/src/generate.rs). A posting goes through [matching and scoring](scoring.md) with explicit confirmation. Optimize [ranks and fits](packer.md) eligible evidence using a measurement callback. Each build gets a new ID.
3. [Edits](../crates/ablebase-build/src/manual.rs) target stable placement IDs. Documents own the copied content and retain optional source and variant IDs. A revision check guards mutations. [Review](../crates/ablebase-build/src/review.rs) compares sources with the saved version. An explicit, previewed shared change creates a separate library revision.
4. Render [resolves the document](../crates/ablebase-render/src/resolved.rs) into ordered paragraphs, attribution and printed IDs. Preview, PDF and Word share this representation. Template cards use the same renderer with fictional placements. The preview maps Typst link rectangles to placement IDs. The PDF excludes those editing links. Export computes a receipt over the published bytes. Desktop can open the most recent Word export by receipt ID after checking its path and digest against the live export.

## Portfolio and application workflows

`portfolio.export` writes a separate JSON view of library evidence. Portfolio visibility is independent of résumé exclusion. Keep private backups separate from published content. External tools own application records, submission status and the mapping between applications, draft IDs, revisions and files. Keep exported files alongside the receipts if exact reproduction matters.

## Configuration and host discovery

The host remembers the last successful Desktop selection and the [ranking tier](scoring.md#available-ranking-tiers). Models stay on this machine. A fresh installation can create a library with **New…** or `library create`.

### Active DB Resolution Order

Desktop and CLI use the first applicable source.

1. Explicit override: `--db <path>` (CLI) or **Open…** / **New…** (Desktop)
2. `ABLEBASE_DB` environment variable
3. Host pointer `%LOCALAPPDATA%\ablebase\state.json` (`last_db_path`, used only when that database file still exists)
4. Platform app-data default (`%APPDATA%\ablebase\library.db` on Windows)

Opening or creating a library in Desktop updates `state.json`.

### Library settings reference

`library.settings` holds `default_template_id`, initially `professional`. An explicit template wins. Each draft receives its own copy. Deleting the selected custom template resets the default to Professional. Edit skill headings, aliases and context on the skill itself. Save reusable layout, source filters and limits as a template. The [draft design](builder.md#design-and-page-size) carries paper size and field visibility. Both writers receive the same resolved text, and the PDF fitter measures the selected paper size.

See [command migration](cli.md#v3-command-migration) for previous settings, and [the conversion plan](architecture-cutover.md#upgrade-and-recovery) for old databases.
