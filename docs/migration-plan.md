# Desktop redesign migration plan

**The 0.4 redesign covered phases 1–6 and the portfolio preview in phase 7.** The phase notes preserve their original build numbers. The [release notes](../.github/release-notes.md) identify 0.4.1 as the first published redesign. See [release evidence](#release-evidence) for remaining checks. Use the [design specification](workflow-proposal.md) for intended behavior, the [functionality inventory](functionality-inventory.md) for the `a5f2fe8` baseline and the [principles](principles.md) for constraints.

[Delivery phases](#delivery-phases) · [Shared contracts](#shared-contracts-and-migration-decisions) · [Editor test cases](#selection-and-save-cases) · [Automation](#automation-coverage) · [Rollback](#data-rehearsal-and-rollback) · [Release checks](#release-evidence)

Start with the shared shell and a real, read-only Library slice. Move one workflow at a time behind the existing Desktop routes. Keep the working path available until the replacement passes its checks, then remove the superseded controls and tests for obsolete presentation. Keep tests for behavior. Do not ship two engines, import prototype data or replace the native bridge with browser storage.

## After the cutover

The [current Desktop guide](builder.md) covers the separate history page, direct related-entry search, portfolio choices and first-save behavior. Both starting paths and saved drafts now share one editor, outline and picker. See the [remaining usability checks](desktop-simplification.md). These UI changes leave saved libraries, drafts and backups on the existing formats.

The [Windows smoke suite](releases.md#windows-desktop-smoke-test) exercises the save boundary against stored IDs. It also checks A4 sheet dimensions, the last page after saving, keyboard section order, focus and Undo. The opt-in Library benchmark runs separately.

## What changes where

| Area | Desktop work | Shared work and dependencies | Phase |
| --- | --- | --- | --- |
| App shell | Tokens, logo, themes, navigation, focus, pending changes and recovery access | Keep active path capture, current library and native dialogs. No file rewrite for preferences or theme reads. | 1 |
| Library | Continuous grouped reading, search, filtering, sorting, typed editing, inline bullets, one field composer, relationship management | Keep all typed records. Define preference and field mappings, visibility rules, safe multi-write behavior and history eligibility before enabling new writes. | 1–2 |
| Saved work | Search, sort, row actions and one download menu | Keep independent copies, receipts, revisions, saved snapshots and verified Word handoff. | 3 |
| Creation | Two assembly paths, match review, shared controls and picker, empty manual start | Add read-only proposed build and checked commit if needed. Derive sections in shared code. Preserve matching, limits, scoring, exact confirmation and packing. | 4 |
| Editor | Page hit targets, included-only lists, local and shared inline creation, scope choices, review and Undo | Fix occurrence-safe selection. Add preview and confirmation for unsaved shared content. Preserve local placement operations, visibility and variant identity. | 4–5 |
| Layout and export | Separate Style, Layout, selection rules and page target. Preview formatting changes on the saved selection. Defer additional compositions. | Version layout data if needed. Resolve reading order, measure PDF, map page targets and render Word through the same document. | 5–6 |
| Settings and recovery | Group library actions, history, private backups, portfolio, model controls and updates | Preserve conversion, restore, update and host paths. Reuse the actual portfolio writer for preview. | 1, 2, 7 |
| Automation | No Desktop screen required for every API command | Maintain noninteractive equivalents for every semantic operation, errors and revision guarantees. | All |

**No capability deletion is implied by removing a control.** The [decision table](workflow-proposal.md#decisions-at-a-glance) lists UI removals. An empty outline remains available inside manual assembly. Keep standalone placement creation in both clients. Keep legacy visibility, detailed section rules, numeric data, link keys, starter IDs and receipts. Favorites are deferred and have no production flag to migrate.

## Delivery phases

Each phase is reviewable independently. Start a changed behavior with a failing test at the closest public boundary. Verify the slice, record the result and pause for review before the next phase. The phase notes describe the original implementation rounds. Keep the [baseline observations](functionality-inventory.md#verification-notes) separate from verification of a release candidate.

### 0. Capture the baseline

**Recorded on Windows, 0.3.2, `a5f2fe8049923e408d602207bc1f6a3d1f46c267`.** Before changing the UI, the Svelte check reported zero errors and warnings, the static build completed and 27 release tests passed. The existing debug Desktop and CLI passed the native smoke workflow with isolated WebView2 data. Set `ABLEBASE_SMOKE_CAPTURE=1` when running the [Windows smoke test](releases.md#windows-desktop-smoke-test) to retain screenshots under a unique ignored directory. The first run captured the Library, narrow and wide search, templates, match review and proof.

Run `node dogfood/redesign-baseline.mjs <cli>` from the repository root with the archived baseline script (`dogfood/redesign-baseline.mjs`). The Windows CLI from CI run 51257316415 matched the full commit. It produced a one-page tailored draft, two receipts, a second draft with local and repeated content, a deleted source, a saved alternative and a custom template. The control ZIP restored into a fresh database. The comparison ignores regenerated built-in section IDs, receipt order for tied timestamps and entry update timestamps.

**Pre-existing issues.** Applying unchanged visible IDs dropped a hidden child. Reverting a creation returned `invalid_params` despite the visible Revert action. After adding a custom research entry to the control fixture, backup succeeded but restore preview rejected the archive with `identity or entry metadata mismatch`. Treat the picker and restore findings as blockers for their respective migration phases. The script reports those observations separately so fixes can be distinguished from regressions. No personal data was tested. The pinned CI workspace run passed the [legacy ZIP](../crates/ablebase-core/src/upgrade/restore.rs) and [upgrade](../crates/ablebase-core/src/upgrade.rs) cases, the CLI automation loop and the document-order test. These Rust tests were not repeated locally.

Use disposable fictional databases with a pinned build of `a5f2fe8`. Record current CLI and Desktop results, reference screenshots, revision counts and rendered documents. Include an empty library, all nine built-ins, a custom type, at least two identical-looking bullets, a deleted source, a legacy hidden child, saved alternatives, a manually written placement, a repeated employer, conflicting skill aliases, long links and an overlong résumé. Keep private output under ignored `dogfood/`. Only synthetic fixtures belong in tests.

- Save the current [command and edit inventory](functionality-inventory.md#automation-coverage), [schema](schema.md), default and custom templates, draft history, acknowledgments and receipts. Include a ZIP 3 archive, an earlier archive and supported older database fixtures.
- Reproduce the hidden-selection loss, unsupported Revert and pending-form reload risks. Mark expected failures explicitly. Keep the [automation loop](../crates/ablebase-cli/tests/automation_loop.rs), [cutover](../crates/ablebase-cli/tests/cutover.rs) and [document-order test](../crates/ablebase-build/tests/builder_flow.rs) as controls.
- **Exit when** each current workflow has a reproducible fixture or named manual check, with known failures distinguished from regressions. A clean install and a returning user can be compared against the same inputs.

### 1. Shell and read-only Library

**Implemented for review on Windows, 0.3.2, working tree based on `a5f2fe8049923e408d602207bc1f6a3d1f46c267`.** Start in [app.css](../apps/desktop/src/app.css), the [root layout](../apps/desktop/src/routes/+layout.svelte), [Library route](../apps/desktop/src/routes/+page.svelte), [navigation guard](../apps/desktop/src/lib/changes.svelte.ts) and [bridge client](../apps/desktop/src/lib/api.ts). Reuse route state. Extract shared controls for real repeated behavior. Move tokens and brand assets into production ownership without a runtime dependency on the studies.

- Build the masthead, active file menu, Library and Résumés navigation, light/dark controls, typography, accessible dialog/menu behavior and a grouped Library backed by the current API. Keep links to existing editors and Settings usable.
- **Exit when** searching a hidden-in-a-collapsed-group bullet reveals it. Filtering a custom type and sorting by date change no stored priority, ranking or revision. Navigate away and back with focus and query restored. Fail a library switch and verify the prior file remains active. Test no file, empty file, no results, failed load and long content in both themes.

### 2. Library writes and recovery

**Implemented for review on Windows, 0.3.2, working tree based on `a5f2fe8049923e408d602207bc1f6a3d1f46c267`.** See the [editing guide](builder.md#edit-library-entries) and [API contract](cli.md#library-evidence-in-api-3). New entries and bullets default to portfolio inclusion. New labeled fields default to Library only. New printable text includes its label. Existing numeric priorities and legacy formatting survive unrelated changes. Typed links and labeled fields share one editor.

The [native smoke test](../apps/desktop/scripts/smoke-windows.mjs) checks unrelated edits across all 63 descriptors, case sensitivity, legacy priorities, duplicate labels, custom types, alias selection, field validation, batch paste, relationship changes, bullet identity and history controls. The [CLI regression cases](../crates/ablebase-cli/tests/cutover.rs) exercise transaction rollback and retry with three bullets and two skills, private content, shared link updates, recovery and a full ZIP round trip with custom evidence. The baseline custom-type restore and unsupported creation Revert findings are addressed. Phase 4 addressed hidden selection with occurrence-specific edits. The [selection test](../apps/desktop/scripts/selection.mjs) checks that hidden copies survive unrelated changes.

Use this client pair for [new labeled fields](schema.md). No schema conversion runs on open. Older clients lack destination handling. Keep the private pre-change backup for rollback. No personal library or in-place downgrade was tested.

### 3. Saved résumés browser

**Implemented for review on Windows, 0.3.2, working tree based on `a5f2fe8049923e408d602207bc1f6a3d1f46c267`.** The [saved browser](../apps/desktop/src/routes/build/+page.svelte) opens existing drafts directly. **New résumé** opens the [setup screen](../apps/desktop/src/routes/build/new/+page.svelte). Row menus and the editor share [downloads](../apps/desktop/src/lib/download.svelte.ts). See the [browsing guide](builder.md#manage-saved-résumés).

The [Windows test](../apps/desktop/scripts/saved-resumes.mjs) exercised search, sorting and rename with twelve fictional drafts. Editing a duplicate left the original intact. Deleting the duplicate preserved Library records and the exported files. PDFs from the list and editor had identical extracted text for the same revision. Canceling a download created no receipt. The test supplied save paths and verified PDF and Word receipts. Native file selection and opening Word still need a manual check.

### 4. Creation and selection

**Implemented for review on Windows, 0.3.2, working tree based on `a5f2fe8049923e408d602207bc1f6a3d1f46c267`.** The [creation screen](../apps/desktop/src/routes/build/new/+page.svelte) and [shared picker](../apps/desktop/src/lib/components/SelectionPicker.svelte) use [reviewed assembly](cli.md#review-a-draft-before-saving). Manual proposals start with contact details. Opening **Add from Library** reveals unchecked entries grouped by type. Choosing items adds sections as needed. Fresh automatic proposals put eligible experience before education. Style changes preserve the reviewed selection. Applying template recommendations is explicit.

[Assembly](../crates/ablebase-build/src/generate/assembly.rs) reuses [scoring](scoring.md), [generation](../crates/ablebase-build/src/generate.rs), [packing](../crates/ablebase-optimize/src/generation.rs) and [document edits](../crates/ablebase-build/src/manual.rs). The [generation suite](../crates/ablebase-cli/tests/generation.rs) checks read-only preview, stale input, exact skill confirmation, duplicate occurrences, limits and strict fitting. The [Windows workflow](../apps/desktop/scripts/smoke-windows.mjs) exercises both paths, cancel, Back, manual choices across searches, ordering and template reuse. The [selection test](../apps/desktop/scripts/selection.mjs) checks a no-op, removes one of two copies, verifies local and hidden content on reopen and restores the original document with Undo. Existing scripts can still intentionally replace a whole section with `set_selection`. Desktop uses only explicit changes.

### 5. Editor and sharing

**Implemented for review on Windows, 0.3.2.** The [editor](../apps/desktop/src/lib/components/Editor.svelte) and [outline](../apps/desktop/src/lib/components/DocumentOutline.svelte) address individual placements. [Editing and sharing](builder.md#what-happens-to-a-saved-draft) covers page and keyboard editing, scoped selection, hidden items, review and sharing. The [shared save contract](cli.md#saving-draft-evidence-in-api-3) supports pending edits, selected children, contact fields and explicit paragraph mapping. New entries and bullets default to portfolio inclusion.

The [Windows editor checks](../apps/desktop/scripts/editor.mjs) cover wrapped occurrences, ordering, undo and redo, source alternatives, selective profile sharing and conflict recovery. The [dispatcher suite](../crates/ablebase-cli/tests/editing.rs) checks the shared transaction and independent histories. See [document compatibility](schema.md) before opening drafts with hidden contact details on older clients.

### 6. Layout, fitting and export

**Implemented for review on Windows.** The [editor](../apps/desktop/src/lib/components/Editor.svelte) uses the study's compact section list, wider page and separate Style and Layout tools. Section handles appear when multiple sections are visible. The page stack scrolls independently. Long tool panels scroll independently. Direct wording edits and the keyboard-accessible outline stay available. The editor keeps the real PDF and precise placement targets. The study's floating edits could cover neighboring lines, so fields and sharing decisions stay beside the page.

[Style](../apps/desktop/src/lib/components/TemplateGallery.svelte) shows each built-in appearance once in the editor plus saved designs. Creation retains all nine starters and their optional setup recommendations. [Layout](../apps/desktop/src/lib/components/LayoutTools.svelte) owns the page target, export requirement, display choices and typography. [Fit to target](packer.md#formatting-an-existing-résumé) changes formatting only. Content suggestions remain explicit and separate.

The [Windows checks](../apps/desktop/scripts/layout.mjs) cover preview, cancel, apply, undo and both download menus. [Dispatcher tests](../crates/ablebase-cli/tests/editing.rs) cover protected files, independent Word export and preserving the setting through history and backup. The dispatcher suite also checks all five single-column styles on Letter and A4, compares PDF and Word exports with the preview, checks PDF text and URL annotations with Poppler and inspects Word text and link relationships. Opening the document in Word remains a manual check.

#### Future layouts

1. Add a date column that aligns role dates consistently. Test missing, long and wrapped dates alongside long organization names.
2. Add a two-column design with a skills rail. Define the reading order for group headings, standalone skills and repeated sections, including continuation pages. Keep the user's saved order in both exports.

Preserve single-column rendering by default. Before exposing either choice, verify A4 and Letter, long names, empty sections, wrapped and repeated bullets, multipage breaks, visible links, hit regions, PDF extraction order, measurements and real Word editing. Keep layout settings in saved designs without changing selection rules.

### 7. Settings, recovery and release

**Portfolio implemented for review on Windows.** The Library and Settings open the same [portfolio preview](../apps/desktop/src/lib/components/PortfolioPreview.svelte). The [reviewed export](builder.md#preview-a-portfolio) includes only the public graph. The [Windows checks](../apps/desktop/scripts/portfolio.mjs) cover both entry points and a concurrent edit. The [dispatcher test](../crates/ablebase-cli/tests/editing.rs) verifies an existing file survives a stale export.

#### Visual review

Compared the Library study (`dogfood/prototypes/library/editorial/index.html`) and résumé study (`dogfood/prototypes/resumes/index.html`) with the Windows `0.4.0` app at desktop width, 900px search, narrow 390px layouts and both themes against the [visual spec](workflow-proposal.md#visual-system-and-shell). In `0.4.0`, the five built-in résumé styles, spacing hierarchy, title-to-contact clearance, Education/Skills formatting, contact ordering, and the centered underline-tab creation setup were brought into alignment with the studies. The remaining differences are intentional:

| Area | Prototype | App (`0.4.0`) | Reason |
| --- | --- | --- | --- |
| Masthead switcher | `Alex Rivera · Demo` label | Active SQLite filename (e.g. `demo.db`) | Reflects the real open library when switching local files. |
| Saved résumés | Borderless search and sort controls | Visible input borders | Preserves light-theme field boundaries and contrast. |
| Library | Starts with `Experience` and includes a portfolio shortcut | `Profile` first in `All entries`, with the same `Portfolio preview` shortcut | Keeps contact details and public-export review accessible. Revisit profile order if users routinely scroll past it. |
| Creation setup | `690px` column, compact `Style` dropdown modal, `Job description (optional)` with `Use sample job`, no section rules | `46rem` column, visible horizontal `Style` gallery, `Posting (optional)` without sample copy, collapsible `Sections` disclosure | Side-by-side cards make style differences easier to judge (consider clearer overflow cues on narrow windows); `46rem` fits three cards cleanly; `Sections` preserves template-specific rules and limits; no bundled mock posting in production. |
| Editor rail | No revision label, contact editor, or refill tool | `Revision N`, `Contact details`, and `Content suggestions` | Surfaces revision/staleness state for Undo and exports, contact visibility/baseline editing, and refill/refit suggestions separately from formatting-only fitting. |
| Editor tools | Centered modal dialogs (`Style`, `Layout`, `Add from Library`, `Compare with Library`) over a dimmed mock page | Side panel beside the live Typst PDF | Keeps the real PDF unobstructed during layout previews, direct edits, and Library-sharing confirmations without covering neighboring lines. |
| Narrow editor (`390px`) | Quick buttons stacked above a scaled HTML mock paper | `Outline` / `Page preview` toggle | Keeps controls and page text readable without zooming tiny PDF text. |
| Rendered résumés | System `Segoe UI` / CSS fonts; inline `\|` dates in the populated mock editor | Bundled `Liberation Sans` / `Libertinus Serif` via Typst; right-aligned dates; `6pt` title-to-contact gap; clean structured Education/Skills formatting; single-column only | Bundled fonts keep offline PDF/SVG output deterministic; right-aligned dates match the study's style preview; `6pt` clears descenders; Education/Skills print real Library fields cleanly without raw keys or redundant `Skills:` labels. Additional column layouts remain in [Future layouts](#future-layouts). |

#### Remaining release checks

Finish [Settings](../apps/desktop/src/routes/settings/+page.svelte), [conversion](../apps/desktop/src/lib/Upgrade.svelte), [updates](../apps/desktop/src/lib/updater.svelte.ts) and [verified Word opening](../apps/desktop/src-tauri/src/word.rs). Retire obsolete routes or components only after checking all callers and links. Refresh user guides, automation examples, fixtures and release notes together.

- **Exit when** the [data rehearsal](#data-rehearsal-and-rollback) passes. Exercise model disabled, cache missing, repair failure with lexical fallback, explicit deletion and overrides using the [embedding contract](../crates/ablebase-cli/tests/embedding_contract.rs). Check portfolio disclosures, unavailable updates, dismissal, installation and CLI synchronization on a safe release fixture. Verify that a changed Word file cannot be opened through its old receipt.

## Shared contracts and migration decisions

| Decision point | Required before | Safe work while open |
| --- | --- | --- |
| Priority and field mapping settled in phase 2 | Preserve sign and exact numeric values until changed | Keep ordered fields and distinct link keys per output. See [Library evidence](cli.md#library-evidence-in-api-3). |
| Reviewed assembly and selection settled in phase 4 | Check the initial proposal and the final preview before saving. | [Assembly contract](cli.md#review-a-draft-before-saving) and individual placement edits. |
| Inline sharing settled in phase 5 | Preview the exact shared changes and confirm before writing. | New entries and bullets follow Library portfolio defaults. Profile sharing requires explicit field selection. |
| PDF policy settled in phase 6 | Protected drafts block over-target PDF downloads. | The aligned dates and skills rail designs remain future work. |

Preserve the [architecture boundary](architecture.md). Svelte owns presentation and transient input. Tauri owns native operations. Desktop and CLI use [Build](../crates/ablebase-build/src/dispatch.rs). Core owns validation, documents, histories and storage. Optimize chooses and fits. Render owns page measurement and delivery. The following are **proposed implementation defaults**. Validate mappings with fixtures before enabling writes.

| Topic | Proposed migration and failure behavior |
| --- | --- |
| Priority | Keep the integer `sort_hint` through existing clients and backups. Lower values sort first in [general scoring](../crates/ablebase-core/src/scoring.rs). Project negative, zero and positive values to Prefer, Automatic and Deprioritize. For new explicit changes use −1, 0 and 1 respectively. Omit the field on unrelated patches. Preserve exact magnitudes, missing values and tie ordering. A temporary list sort never writes. Check entities, skills, inherited bullet ranking and weak-fit fallback before accepting this mapping. |
| Fields and links | Project legacy URL keys, contact and placement link maps, and labeled text into one editor. Keep origin, structured key, kind, role, label, value and effective destinations. Old absence must not broaden disclosure. New fields start private. Detect collisions before converting to a label-keyed map. Preserve both values and require distinct output labels where necessary. Never coerce a link to generic text or duplicate it on save. Extend shared validation, snapshot, review, sharing, portfolio and ZIP support before offering unsupported round trips. |
| Library writes | Keep existing atomic parent/skill handling. Prefer a transaction for parent, multi-line bullets and associations. If using separate existing writes, return saved IDs, retain only failed rows for retry and never recreate the parent. Check links and unsaved changes before reloading a form. Revert eligibility comes from the history operation, including the presence of prior data. |
| Draft creation | Existing `resume.create` saves an empty document and `resume.build` persists a generated one. Add a non-persisting assembly preview and one validated commit for a reviewed selection. Share the generation path with automation. Bind the proposal to the library, evidence versions, posting, exact confirmed set, rules, choices and style. Reject stale inputs before writing. Preserve manual versus automatic status per choice so refit still works. |
| Section suggestions | Keep saved templates and explicit section overrides intact. For a fresh suggestion derive candidate sections from eligible Library kinds and applicable rules, then use confirmed skills, relevance and measured capacity. Suppress empty suggestions. Preserve user-authored empty and repeated sections. Continue first-eligible-section routing. Do not reinterpret a missing override or an explicit empty array in existing scripts. Benchmark general, student, technical and academic libraries before settling order. |
| Inline sharing | [Shared saving](../crates/ablebase-build/src/evidence/save.rs) accepts saved placements and pending edits. For a new item or unsaved wording, preview the pending edit and shared mutation together. Extend the shared transaction to revalidate draft revision, source values, mappings, parent and proposed reuse, then commit both or neither. Return the fresh IDs, source/variant references and revisions. Reject stale previews. Cancel leaves both sides unchanged. Preserve the existing later-share path for saved local items. |
| Layout | Treat existing styles as the single-column default on read. Extend saved style and template definitions with validated arrangement and region rules only when needed. Keep one semantic order and stable edit map. Reuse layout in preview, packing, PDF and Word. Reject an unsupported layout with a recovery path instead of silently deleting settings. |
| Fit policy | Store the optional requirement on the draft. Default older drafts to unrestricted export. [Preview formatting](cli.md#layout-and-pdf-limits) independently of refill and refit. |

### Selection and save cases

The [bulk selection API](../crates/ablebase-build/src/adjust.rs) reports visible source IDs. Intentional replacement can discard hidden placements and mark retained ones manual. Source IDs alone cannot describe two differently edited copies. Track changes by section, parent placement and placement ID. Use source IDs to add evidence. Prefer an atomic batch of explicit adds, moves and removals. Preserve intentional bulk replacement for automation with documented scope. If changing existing replacement semantics would break scripts, gate the change on a versioned contract and migration examples.

| Fixture and action | Required result |
| --- | --- |
| Open and save an unchanged picker containing hidden, automatic and repeated items | No write. Revision, history, IDs, visibility, manual flags and wording stay identical. |
| Filter, add one source and remove one of two occurrences | Only the named changes occur. The other copy, hidden children and local-only paragraphs survive. Clearing checked items never clears unrelated sections or filtered-out rows implicitly. |
| Remove a role with edited children, save and reopen | Absent from normal editing lists. Undo restores the original subtree with IDs. The Library is unchanged. A later fresh add uses current wording. |
| Add a new item inline to an empty manual draft | Local choice saves a printable, unsourced placement. No Library mutation. Sharing later creates or links the intended evidence after preview. |
| Share a new role with selected bullets or a bullet under a local parent | Preview shows every proposed parent and child. Missing parent, incompatible kind, invalid link, ambiguity or stale revision prevents any unconfirmed write. Retry cannot create a duplicate. |
| Edit one sourced bullet, select a variant, then update the primary | Check scope at each save. Only the chosen occurrence and explicitly selected shared value change. Other drafts retain text. Draft Undo never reverts Library history. |
| Source is deleted or a CLI changes the draft during editing | Keep saved text and exportability. Flag missing data or stale revision. No accidental source recreation, auto-merge or silent loss of pending input. |
| Run review and acknowledge a mixed valid/stale batch | Entire invalid batch fails. Changed comparisons reopen. Intentional wording differences stay distinct from actionable warnings. |

## Automation coverage

The [current command reference](cli.md) remains authoritative. The disposition below covers all **49 commands** (the 48 in the [baseline](functionality-inventory.md#automation-coverage) plus `resume.assemble`). Extend denotes a proposed addition to behavior. It does not authorize a silent breaking change.

| Commands | Disposition |
| --- | --- |
| `library.info`, `library.open`, `library.create`, `library.upgrade` | Keep inspection, database selection, environment overrides and side-by-side conversion. The optional [initial snapshot](cli.md#library-evidence-in-api-3) adds entries to the open response on request. |
| `library.backup`, `library.restore`, `library.settings`, `library.revisions`, `library.revert` | Keep preview, confirmation and recovery. Extend serialization for new durable choices and expose supported reversals. |
| `entry.list`, `entry.get`, `entry.create`, `entry.update`, `entry.delete`, `entry.link`, `entry.unlink` | Keep typed patches, relationships, aliases and IDs. Extend field handling and safe capture. Preserve direct bullet and alternative inspection. |
| `template.list`, `template.get`, `template.sections`, `template.preview`, `template.save`, `template.delete` | Keep discovery, reusable definitions, samples and deletion. Extend layouts and separate optional recommendations. |
| `resume.list`, `resume.get`, `resume.create`, `resume.duplicate`, `resume.delete` | Keep manual creation and snapshot lifecycle. Extend reviewed creation without changing empty starts. |
| `resume.match`, `resume.score`, `resume.build`, `resume.assemble` | Keep explicit confirmation, standalone analysis, detailed reports, file postings, explicit acceptance and Word-only builds. `resume.assemble` handles reviewed preview and commit. |
| `resume.evidence`, `resume.edit`, `resume.refill`, `resume.refit` | Preserve candidate reasons, atomic dry runs, manual protection, limits and page overrides. Fix occurrence safety. |
| `resume.undo`, `resume.redo`, `resume.save_evidence` | Keep revision checks, alternatives and separate histories. Extend pending shared saves. |
| `resume.preview`, `resume.review`, `resume.acknowledge`, `resume.export`, `resume.exports` | Preserve edit regions, offline output, optional network checks, issue rules and receipts. Extend layouts. |
| `portfolio.export` | Keep the public JSON boundary. Reuse it for preview. |
| `embed.status`, `embed.enable`, `embed.disable`, `embed.preflight`, `embed.delete` | Keep opt-in management, host overrides and fallback. |

All **19 edit operations** have an intended destination.

| Operations | Destination |
| --- | --- |
| `rename`, `set_profile`, `set_style`, `set_page_target`, `fit_to_target` | Draft menu, contact editor, Style and Layout. Keep whole-page validation and complete design values. |
| `add_section`, `update_section`, `move_section`, `remove_section` | Outline and section controls. Preserve populated-removal confirmation. |
| `add_placement`, `add_child`, `update_placement` | Create here and local edits. Keep paragraphs, independent skills, groups and child bullets. |
| `move_placement`, `duplicate_placement`, `remove_placement` | Named occurrence actions, compatible parent checks and reversible removal. |
| `add_evidence`, `set_selection` | Existing evidence picker and explicit bulk selection. Distinguish intentional replacement from an unchanged selection. |
| `select_variant`, `use_library` | Saved wording and field-level comparison. |

Keep API-only inspection, relationship IDs, structured input, batch operations and report detail. Native dialogs, verified Word opening, update UI and remembered paths stay host-specific. Keep independent CLI `update` support. Review request IDs, structured errors, exit codes, flag and JSON parity, TypeScript types, help, [bot walkthrough](bot-cli.md) and [command table](architecture-cutover.md) whenever the contract changes.

## Data rehearsal and rollback

1. **Separate view changes from data changes.** Start from API 3, SQLite 10 and ZIP 3. These versions are independent. Reading existing files or preferences must not rewrite them. Reuse existing fields for lossless changes. Assess document, template, undo/redo snapshot and archive readers before adding durable fields. If an older writer could discard data, prevent unsafe writes with explicit version checks. Decide version increments from the actual compatibility test.
2. **Capture recoverable inputs.** On disposable copies, verify a private backup and record counts, IDs, typed and unknown values, bullets and variants, relationships, default, templates, drafts, contact baselines, posting, confirmed sets, acknowledgments, history and receipts. Keep original exported documents separately. Never treat portfolio JSON as a backup.
3. **Rehearse supported upgrades.** Keep schemas 5–9 on the current inspected, side-by-side evidence conversion path. Preview destination, skips, alias conflicts and overrides. Preserve original drafts and settings in the original file. Never use this evidence-only path to move a current library. If a new schema is necessary, validate a full copy of current state before activation. Cancel, conflicts, unavailable storage or failed validation keep the original active.
4. **Round-trip and compare.** Open, edit one unrelated fact, close, reopen via the other client, preview and export. Compare identities, exact legacy priorities, private/public boundaries, hidden and local content, repeated placements, saved wording, variants, history and receipt associations. Check output order and page count for unchanged designs. Test missing fields, unsupported future versions, malformed input, interruption and concurrent writes.
5. **Exercise actual restores.** Preview then apply merge and replace only to throwaway databases. Merge keeps destination drafts and skips archived document state. Full replacement requires a fresh preview ID and confirmation, writes a verified backup and restores the incoming history. Test repeated replacement and revert, legacy ZIP omissions, size limits, invalid templates and stale confirmations against [interchange](../crates/ablebase-core/src/interchange.rs). No partial application.
6. **Stop or roll back.** Stop rollout for data loss, broadened disclosure, incorrect attribution, an unintended shared edit, incompatible clients, broken restore or silent export changes. For UI-only changes restore the last verified compatible client pair. For changed storage keep the newer file and any new work separately. Reopen the untouched original or restore a verified pre-change backup into a separate destination with the matching client pair. Verify counts and sample exports before switching. Identify and reconcile intervening changes explicitly. Never downgrade a database in place or overwrite newer work automatically.

## Release evidence

Use the [verification record](releases.md#verification-record) for each release candidate. This summary separates the redesign work from release sign-off.

| Status | Redesign evidence |
| --- | --- |
| Implemented | Library, saved résumés, creation, editor, layout, exports and portfolio preview. Additional layouts remain [proposals](#future-layouts). |
| Automatically verified | Local Windows runs on the 0.4.1 release candidate exercised the full [WebView2 suite](releases.md#windows-desktop-smoke-test), Rust workspace tests and all ten style and paper combinations. The save dialog uses supplied paths. |
| Manually verified | The [visual review](#visual-review) compared the 0.4.0 screens with the studies at desktop and narrow widths in both themes. |
| Outstanding | Exact-commit CI and [hosted Windows evidence](releases.md#hosted-windows-evidence), native dialogs, real Word editing and handoff, model-cache integration, update and restore rehearsal, accessibility and observed user tasks below. |

Before release, record fresh results for these checks.

- Run `npm --prefix apps/desktop run check:tracked`, `git diff --check`, `npm --prefix apps/desktop run check`, `npm --prefix apps/desktop run build` and `npm --prefix apps/desktop run test:release`. Check new files separately. Run `cargo clippy --locked --workspace --all-features --all-targets -- -D warnings` and `cargo test --locked --workspace --all-features`. Check free space before Windows Cargo builds. Require PDF text and hyperlink extraction on Linux CI. Report any local extraction skip when Poppler is unavailable.
- Exercise the real Tauri app with a disposable database. A browser study or Vite alone cannot verify native dialogs, file switching, Word handoff, update handling or the shared engine. Check 1280 × 840, 900 × 600, increased text size, both themes, reduced motion, keyboard-only editing, focus return and a narrow reading view.
- Observe someone find a project by skill, create an item locally, reuse it later, revise a single copy, remove an entry, fit one page and export both formats. Ask what changed in the Library and another draft. Record wrong turns and incorrect predictions, especially confusion between removal, hiding and exclusion. Verify the saved state against those predictions.
- Close every migration blocker before retiring old UI. Document known limitations and the recovery path. Move shipped behavior into the current guides and retire completed proposal material in line with the [docs index](README.md).
