# Architecture and configuration

[Desktop](../apps/desktop/src/lib/api.ts) captures the current library path on each invocation. The [Tauri bridge](../apps/desktop/src-tauri/src/lib.rs) handles discovery, native dialogs and updates. [CLI flags](../crates/ablebase-cli/src/main.rs) construct the same API 3 request as JSON stdin. Both clients call the [typed dispatcher](../crates/ablebase-build/src/dispatch.rs). Commands validate the envelope and payload before opening a database. Host maintenance runs independently of the active library.

## Loading the Library

Desktop inspects the schema before opening an existing library. When the destination is the Library, it requests [entries with the open response](cli.md#library-evidence-in-api-3) and uses that result once. The dispatcher reads the entries, bullets and links in a single SQLite read transaction. Normal opens without that option still validate the library.

On subsequent visits and after a write, Desktop requests a fresh list so CLI edits and shared changes are visible. The [Library index](../apps/desktop/src/lib/library.svelte.ts) covers the whole result, including rows beyond the visible batch. The [browser](../apps/desktop/src/lib/components/LibraryBrowser.svelte) renders more rows as the user approaches the end. Session navigation retains filters, focus, scroll and the number of rows requested per file. Only editable forms need deeply reactive copies.

## How a draft becomes a document

1. Core owns [SQLite](schema.md), typed evidence, revisions, [templates](../crates/ablebase-core/src/template.rs) and [documents](../crates/ablebase-core/src/document.rs).
2. Build creates an empty outline or [generates a snapshot](../crates/ablebase-build/src/generate.rs). A posting goes through [matching and scoring](scoring.md) with explicit confirmation. Optimize [ranks and fits](packer.md) eligible evidence using a measurement callback. [Assembly](../crates/ablebase-build/src/generate/assembly.rs) reuses generation, document edits and PDF preview to review a draft in memory. It rebuilds the proposal in an immediate transaction, checks the inputs and measured result against the reviewed version and writes only on confirmation. Each saved build gets a new ID.
3. [Edits](../crates/ablebase-build/src/manual.rs) target stable placement IDs. Documents own the copied content and retain optional source and variant IDs. A revision check guards mutations. [Review](../crates/ablebase-build/src/review.rs) compares sources with the saved version. An explicit, previewed shared change creates a separate library revision.
4. Render [resolves the document](../crates/ablebase-render/src/resolved.rs) into ordered paragraphs, attribution and printed IDs. Preview, PDF and Word share this representation. Template cards use the same renderer with fictional placements. The preview maps Typst link rectangles to placement IDs. Only the preview is compiled with those editing links, so none reach the PDF or its tags. The PDF marks the name as the title and sections as headings, and is exported as PDF/A-2a and PDF/UA-1 when its text allows. Word puts all paragraph spacing above each paragraph because readers disagree on adjoining gaps. Export computes a receipt over the published bytes. Desktop can open the most recent Word export by receipt ID after checking its path and digest against the live export.

## Desktop navigation and the first save

| View | Data and actions |
| --- | --- |
| Library at `/` | The [entry form](../apps/desktop/src/lib/entryForm.ts) sends changed facts and explicit bullet and association operations. Related-entry search uses the same index as the browser. Typing a search never queues an edit. |
| Change history at `/history` | The page requests `library.revisions` and resolves entry and bullet IDs against a fresh `entry.list`. Names reflect the current Library. Missing entries fall back to a type and short ID. The full ID and source remain in Details. [Revert](cli.md#library-settings-and-site-export) requires a separate preview and confirmation. |
| Résumés at `/build` | The [saved list](../apps/desktop/src/routes/build/+page.svelte) reads `resume.list`. Both the Library and this list link to **New résumé**. |
| New résumé at `/build/new` | [Setup](../apps/desktop/src/routes/build/new/+page.svelte) opens the same editor for automatic and manual drafts. The [in-memory draft](../apps/desktop/src/lib/assemblyDraft.svelte.ts) replays grouped selection and section edits against the reviewed `basis_id`. Only confirmation writes a new résumé. |
| Saved résumé at `/resume/<id>` | The [editor](../apps/desktop/src/lib/components/Editor.svelte) loads the saved document and receipts. The page and [outline](../apps/desktop/src/lib/components/DocumentOutline.svelte) resolve the same occurrence ID. |

[ProofPages](../apps/desktop/src/lib/components/ProofPages.svelte) renders individual SVG sheets and maps each edit region to its occurrence. Zoom affects display only. Before the first save, choosing a line opens a confirmation. Cancel keeps the proposal in memory. On confirmation the client submits the reviewed request, then passes the page index, view, zoom and optional edit ID through navigation state. The editor restores the expanded section IDs, outline scroll and relative position within the visible sheet. It consumes this navigation state once. The first save replaces the setup route in browser history. Wording changes use the saved document’s revision checks.

## Portfolio and application workflows

`portfolio.export` writes a separate JSON view of library evidence. Desktop previews the filtered graph from the [site exporter](../crates/ablebase-core/src/site_export.rs). The exporter reads a consistent snapshot and checks the preview ID against the graph it will write atomically. The visibility summary stays outside that graph. Portfolio visibility is independent of résumé exclusion. Keep private backups separate from published content. External tools own application records, submission status and the mapping between applications, draft IDs, revisions and files. Keep exported files alongside the receipts if exact reproduction matters.

## Desktop settings and shared writes

The host remembers the last successful Desktop selection and the [ranking tier](scoring.md#available-ranking-tiers). Models stay on this machine. A fresh installation can create a library with **Create library** or `library create`. Desktop follows the system theme until a light or dark theme is chosen. The selection is stored in the local WebView profile. The Library and Résumés views keep separate searches, sort orders and positions in memory per database for the session.

Both the saved list and the editor use the [download handler](../apps/desktop/src/lib/download.svelte.ts), which calls `resume.export` only after a destination is chosen.

The shared [Library picker](../apps/desktop/src/lib/components/SelectionPicker.svelte) submits explicit placement operations. Before first save, [EditorSession](../apps/desktop/src/lib/editorSession.svelte.ts) previews those operations with `resume.assemble`. Applying them updates the in-memory proposal as a single undo step. On a saved résumé, it previews with `resume.edit` and commits against the current revision and preview ID. [Shared saves](../crates/ablebase-build/src/evidence/save.rs) apply a related pending document edit to a temporary copy and validate Library writes in a scratch database. Confirmation rechecks the preview in the draft transaction and commits both histories together. [Contact sharing](../crates/ablebase-build/src/evidence/save/profile.rs) copies only selected fields and links. Draft undo leaves the Library intact.

The [layout tools](../apps/desktop/src/lib/components/LayoutTools.svelte) preview the actual document through `resume.edit` dry runs. [Formatting suggestions](../crates/ablebase-build/src/manual/fit.rs) use the PDF measurement path. Both download menus check protected drafts before asking for a file path. The [exporter](../crates/ablebase-build/src/manual.rs) enforces the saved requirement again using the generated PDF before any file or receipt write.

The [evidence writer](../crates/ablebase-build/src/evidence.rs) commits the whole request in one immediate transaction. [Field publication](../crates/ablebase-core/src/publication.rs) validates destinations, identities and output labels. Draft creation and source review use the same snapshot projection. Public portfolio data goes through the site exporter.

## Configuration and host discovery

### Active DB Resolution Order

Desktop and CLI use the first applicable source.

1. Explicit override: `--db <path>` (CLI) or **Open library…** / **New library…** in the Desktop library menu
2. `ABLEBASE_DB` environment variable
3. Host pointer `%LOCALAPPDATA%\ablebase\state.json` (`last_db_path`, used only when that database file still exists)
4. Platform app-data default (`%APPDATA%\ablebase\library.db` on Windows)

Opening or creating a library in Desktop updates `state.json`.

### Library settings reference

`library.settings` holds `default_template_id`, initially `professional`. An explicit template wins. Each draft receives its own copy. Deleting the selected custom template resets the default to Professional. Edit skill headings, aliases and context on the skill itself. Save reusable layout, source filters and limits as a template. The [draft design](builder.md#design-and-page-size) carries paper size and field visibility. Both writers receive the same resolved text, and the PDF fitter measures the selected paper size.

See [schema upgrades](schema.md#schema-10-and-upgrades) for old databases.
