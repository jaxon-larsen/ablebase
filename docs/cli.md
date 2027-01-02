# CLI and JSON API

Desktop, flags and JSON call the same [dispatcher](../crates/ablebase-build/src/dispatch.rs). For a first run see the [demo](../README.md#build-a-demo-pdf-in-powershell) or [automation walkthrough](bot-cli.md).

## Quick start (API 3)

API 3 rejects requests from v0.2.2 and earlier. Use `library.info` to inspect an older library (schemas 5–9) read-only, and `library.upgrade` to copy validated evidence side-by-side into a new schema 10 database while keeping the original intact.

Send one request per invocation of `ablebase --db <path> json`. These requests create a fresh library, inspect its version and save a full backup. Use an unused database path for creation.

```jsonl
{"schema_version":3,"id":"new","command":"library.create","params":{}}
{"schema_version":3,"id":"inspect","command":"library.info","params":{}}
{"schema_version":3,"id":"copy","command":"library.backup","params":{"path":"backup.zip"}}
```

### Manual draft in API 3

Start with the empty library created above. Replace `<id>` with the returned `result.resume_id` after creation. Each line is a separate request.

```jsonl
{"schema_version":3,"command":"resume.create","params":{"label":"First draft","template_id":"blank","sections":[{"id":"jobs","title":"Experience"}]}}
{"schema_version":3,"command":"resume.edit","params":{"resume_id":"<id>","expected_revision":1,"edits":[{"op":"set_profile","fields":{"full_name":"Alex Example"}},{"op":"add_placement","section_id":"jobs","placement":{"id":"one","kind":"role","fields":{"title":"Engineer","organization":"Example"},"links":{"Work":"https://example.org"},"children":[{"kind":"bullet","fields":{"text":"Built a dashboard"}}]}}]}}
{"schema_version":3,"command":"resume.get","params":{"resume_id":"<id>"}}
{"schema_version":3,"command":"resume.preview","params":{"resume_id":"<id>"}}
{"schema_version":3,"command":"resume.export","params":{"resume_id":"<id>","format":"pdf","path":"draft.pdf"}}
```

Omit `template_id` to use the library default. Omit `sections` for the template outline or supply an empty array to start without sections. The optional whole-number `page_target` uses zero for unlimited pages.

Each edit batch saves once and returns the updated document with assigned IDs. Use the latest revision for the next batch. Supply `dry_run: true` in the params for a preview without saving. A stale revision or invalid edit leaves the whole batch unsaved.

- `set_profile` and `update_placement` merge supplied string fields and replace the links map when supplied. Use `placement_id` to target an item and `hidden` to hide or restore it and its children. An optional `hidden_contact` array on `set_profile` replaces the hidden keys, for example `["phone","links.Work"]`. Omit it to preserve existing visibility or send `[]` to show all. Hidden values remain in the document. All field values are printable. Keep private information out of these fields.
- `add_section` takes a title and optional ID. `add_placement` takes a section ID and a placement. A role or entry requires a title and accepts bullet children with text. A skill group (`skill_group`) requires a title and accepts skill children with a name. Standalone skills, bullets and paragraphs are also supported. Paragraphs require text. Use `add_child` with `parent_id` and `placement` to append a child.
- Preview returns SVG, page counts, the ordered `document_map` and `printed` IDs. Export returns the same map and IDs with the saved revision, receipt ID, path and SHA-256. Use `docx` with a `.docx` path for Word. Only PDF reports pagination.

Run `ablebase json --help` for the current command list. An unrecognized command returns `unknown_command`. A recognized command with an unsupported format or edit operation returns `invalid_params`. Both exit with code 2 before opening SQLite. If a request ID cannot be read, the JSON error carries a null ID.

### Library evidence in API 3

By default, `library.open` validates the selected database and returns `db_path` and `schema_version`. To load the Library in the same request, send this API 3 envelope.

```json
{"schema_version":3,"command":"library.open","params":{"include_entries":true}}
```

The response adds `result.library` with the same `entries`, `links` and `kinds` as an unfiltered `entry.list`. Entries, bullets and links share one SQLite read transaction. Use a fresh `entry.list` to see subsequent changes. Treat both responses as private Library data.

The following example creates, updates and reads shared data. Replace `<role-id>` with the first response's `result.entry_id`. Use the bullet's own returned ID for future updates.

```jsonl
{"schema_version":3,"command":"entry.create","params":{"kind":"experience","title":"Engineer","organization":"Example","skills":[{"name":"Kubernetes","aliases":["K8s"]}]}}
{"schema_version":3,"command":"entry.create","params":{"kind":"bullet","parent_id":"<role-id>","text":"Shipped a Kubernetes deployment"}}
{"schema_version":3,"command":"entry.update","params":{"entry_id":"<role-id>","location":"Remote"}}
{"schema_version":3,"command":"entry.get","params":{"entry_id":"<role-id>"}}
```

- `entry.list` takes an optional `kind`. Use `entry.get` or `entry.delete` with `entry_id`. A bullet lookup includes its variants. Updates patch supplied data and preserve other fields.
- Supply `skills` on creation or update to link evidence. A name or alias with one match reuses that skill. An unmatched name creates one. Resolve ambiguity with `{"skill_id":"<id>"}`. The parent, skills and links commit together. Use `entry.link` and `entry.unlink` with `from_id` and `to_id` to change a relationship separately.
- New entries and bullets are included in portfolios by default. When creating either with `exclude: true`, specify `exclude_from_portfolio: false` to keep it in the portfolio. If omitted on creation, the portfolio flag follows `exclude`. The flags are independent on update.
- On a parent, optional `changes` groups bullet and relationship operations in the same transaction. `bullets` contains objects with `text` (required on create, optional on update), optional `exclude`, `exclude_from_portfolio` and `expected` (`text`, `exclude`, `exclude_from_portfolio` values loaded by the client), and an `id` only for an existing bullet of this parent. Omitted bullet properties stay unchanged; mismatched `expected` values return `conflict`. The response includes `bullet_ids` in input order. `delete_bullets`, `link` and `unlink` are arrays of bullet IDs, other entry IDs and other entry IDs respectively. Omitted or empty arrays leave existing associations alone. A failed operation rolls back the request.
- `fields` replaces the complete ordered list. Pass `expected_fields` with the loaded array to reject concurrent overwrites, `expected_data` with loaded values for patched keys and `expected_description` with the original public description. Explicit `null` expects no description. Omitting an expectation skips that check. Preserve unedited objects, legacy `value`, `role` and `hidden` keys, labels and IDs. Legacy rows with `hidden: true` stay in the Library and are omitted from new résumé details. Scoring still reads those values. For a new object supply an ID unique within the entry, `kind` of `link` or `text`, `label`, `content` and optional `destination` of `library` (default), `resume`, `portfolio` or `both`. Labels must not have leading or trailing whitespace. Links require HTTP or HTTPS (case-insensitive) and distinct labels within each output map. See [publication limits](builder.md#edit-library-entries). Clear a legacy profile link with a null value at its key.
- Desktop maps negative, zero and positive `sort_hint` to Prefer, Automatic and Deprioritize. A deliberate change writes −1, 0 or 1. Omit it to retain the exact stored number.

```json
{"schema_version":3,"command":"entry.create","params":{"kind":"experience","title":"Engineer","organization":"Northwind","skills":[{"name":"Python"}],"fields":[{"id":"team","kind":"text","label":"Team size","content":"6","destination":"resume"}],"changes":{"bullets":[{"text":"Built a reporting dashboard"},{"text":"Automated release checks"}]}}}
```

### Generation in API 3

Run one JSON request at a time through `ablebase --db <path> json`. Use a synthetic schema 10 library with [shared evidence](#library-evidence-in-api-3). A manual draft stays separate from the evidence pool.

```jsonl
{"schema_version":3,"command":"resume.build","params":{"label":"General","page_target":1}}
{"schema_version":3,"command":"resume.match","params":{"posting":{"text":"Requirements: K8s"}}}
{"schema_version":3,"command":"resume.score","params":{"posting":{"text":"Requirements: K8s"},"accept_matches":true}}
{"schema_version":3,"command":"resume.build","params":{"posting":{"text":"Requirements: K8s"},"confirmed_skills":[],"template_id":"technical","page_target":2,"strict_fit":true}}
```

The last example deliberately confirms no skills. To select specific matches, supply their `skill_id` values instead. To accept all unambiguous proposals, use `accept_matches: true` alone. A posting requires exactly one confirmation method for score and build. Omit both the posting and confirmation for general ranking. A posting can be a string, an object with `text`, or an object with `path` pointing to UTF-8 text or a JSON file with `text` or `jd_text`.

The `resume.match` response includes a `skills` map keyed by eligible library skill ID. Each value has `name`, `aliases`, `category`, `linked`, `possible_duplicates` (other IDs) and `general_score`. Shared normalized names or aliases are advisory. General scores allow sorting additional choices without expanding the confirmed set.

Match and score are read-only. Build returns a new `resume_id`, revision 1 and a `report` with ranking, selection, warnings and omitted required skills. PDF builds measure the actual template and report page count, fill ratio and trimmed source IDs. Zero pages means unlimited. Strict fit requires a positive whole PDF target and saves nothing on overflow. Set `format` to `docx` to leave pagination to Word. Use `resume.preview` or `resume.export` with the returned ID to inspect or write the saved copy.

### Review a draft before saving

Use `resume.assemble` for the same selection workflow as Desktop. The first call reads the current Library and renders a proposal in memory. A manual proposal starts with available contact details. An automatic one uses the existing scoring and packing engine. A posting requires an explicit `confirmed_skills` array, which can be empty. Keep the initial inputs fixed when sending edits. A different posting, Library or set of generation rules needs a new proposal.

```json
{"schema_version":3,"command":"resume.assemble","params":{"mode":"automatic","label":"General","template_id":"professional","page_target":1}}
{"schema_version":3,"command":"resume.assemble","params":{"mode":"manual","label":"Portfolio","page_target":0}}
```

- Supply `mode` and `label`. A template supplies style and a default page target. Omitting `sections` suggests headings from Library types, with experience before education. Only populated suggestions appear. Explicit section definitions preserve order, repeated and empty sections. An explicit empty array starts without sections. Direct `resume.create` and `resume.build` keep their original template defaults.
- The reply includes `document`, `page_count`, `overflow_pages`, `svg`, `document_map`, `edit_regions`, `report`, `suggestions`, `candidates`, `basis_id` and `preview_id`. To refine the selection, repeat the initial inputs with the returned `basis_id` and the complete ordered `edits` array. Use `add_section` with an explicit ID before adding evidence to a new section. Give each `add_evidence` a unique `placement_id`. Reference the specific placement in `remove_placement` or `move_placement`. Section updates, moves and removals, `set_style` and `set_page_target` are supported. Edits run after initial packing and never trigger a second automatic selection.
- Repeat the reviewed request with `confirm: true` and its latest `preview_id` to save revision 1. Stale evidence or a changed proposal requires another review. `strict_fit: true` allows an overlong preview and rejects saving it. Strict fit requires a positive PDF target.
- For flags use `ablebase resume assemble --mode automatic --label General --page-target 1`, then repeat with `--confirm --preview-id <id>`. Use `--params-file` for edits. Each confirmed invocation creates a separate résumé. Cancel by omitting the confirmation request. To edit wording, use [resume.edit](#editing-and-review-in-api-3) with the saved ID and revision. Use the occurrence ID from the reviewed document to distinguish repeated text.

### Templates and limits in API 3

Use `template.list` and `template.sections` with empty params to discover templates and section choices. In Desktop, **Use this section order** copies the selected template’s `sections` into assembly. **Use this page target** applies `page_target` independently. Use `template.get` with `template_id` for one design. Use `template.preview` with the same ID (CLI `template preview --template-id professional`) for a first-page `svg` and sample `document_map` rendered with fictional text. Both create and build accept an ordered `sections` override. An empty array removes all sections. A title can be changed independently of the source kinds. Set `linked_only: true` on a section accepting skills to require a link to evidence for automatic selection. It defaults to false.

```jsonl
{"schema_version":3,"command":"resume.build","params":{"page_target":0,"sections":[{"title":"Leadership","sources":["experience"],"tags":["lead"],"max_entries":2,"per_entry":3},{"title":"Other work","sources":["experience"],"max_bullets":4},{"title":"Skills","sources":["skill"],"skill_target":4,"max_entries":6,"max_skills_per_heading":3},{"title":"Coursework","sources":["class"],"min_course_number":300}]}}
{"schema_version":3,"command":"template.save","params":{"resume_id":"<resume-id>","name":"Leadership"}}
{"schema_version":3,"command":"library.settings","params":{"default_template_id":"<template-id>"}}
{"schema_version":3,"command":"template.delete","params":{"template_id":"<template-id>","expected_revision":1}}
```

Save creates a custom design from the draft without copying its placements or posting. Use the returned template ID in subsequent requests. Read `library.settings` with empty params. Deleting the selected custom template resets the default to Professional. Existing documents retain their own copies.

### Editing and review in API 3

Use `resume.list` to find an ID and `resume.get` to read the current revision and ordered placements. Use the **placement ID** to edit one occurrence. Use the **source ID** for a shared record. An edit batch either saves together or leaves the revision unchanged.

For a new generated draft, replace the placeholders below with the returned IDs. Preview the edit first, then remove `dry_run` and repeat to save. The acknowledgment example assumes that save returned revision 2. Use the actual current revision each time.

```jsonl
{"schema_version":3,"command":"resume.edit","params":{"resume_id":"<id>","expected_revision":1,"dry_run":true,"edits":[{"op":"update_placement","placement_id":"<bullet-placement>","fields":{"text":"Deployed Kubernetes"}}]}}
{"schema_version":3,"command":"resume.review","params":{"resume_id":"<id>"}}
{"schema_version":3,"command":"resume.acknowledge","params":{"resume_id":"<id>","expected_revision":2,"issue_ids":["<difference-id>"]}}
```

| Operation in `resume.edit` | Parameters and behavior |
| --- | --- |
| `rename`, `set_style`, `set_page_target` | Supply `label`, a complete `style` or a whole `page_target`. Changing a limit leaves existing content in place. |
| `update_section` | Supply `section_id` and the title, hidden flag, `manual_only`, sources, tags, exclude_tags, order or limits to change. Set `manual_only: true` to skip automatic additions. Omit a limit to preserve it or use null to clear it. |
| `move_section`, `remove_section` | Supply `section_id`. Moves use zero-based `index`. Preview a populated removal with `dry_run`, then supply `remove_placements: true` to apply. |
| `duplicate_placement`, `remove_placement`, `move_placement` | Supply `placement_id`. Duplicates have independent child IDs. Moves take an `index` and optionally a destination `section_id` or `parent_id`. A sourced bullet can move under another placement of its original employer or entry. To attribute wording elsewhere, explicitly add a local bullet and remove the old placement. |
| `add_evidence`, `set_selection` | Read `resume.evidence` with `resume_id` and optional `section_id` for candidates, reasons, `confirmed`/`confirmation_reason`, variants and `selected_ids`. `manual_only: true` sections remain eligible for manual selection. Add one `source_id` to a section or set its `source_ids` array. Explicit choices keep their placement IDs and wording and are protected during refit. An empty array clears that section's evidence selection. Choose a specific parent placement with `parent_id` for a repeated role. For incremental changes send only named `remove_placement` and `add_evidence` edits, optionally assigning a unique `placement_id` to each addition. Skip empty batches. Bulk `set_selection` replaces sourced content including hidden occurrences and marks retained sources manual. Pass `preview_id` returned by `dry_run: true` when applying to reject intervening Library edits. |
| `use_library`, `select_variant` | Copy a current `field` into one placement, including `links.url` or a profile field on `profile` (pass optional `expected_issue_id` from `resume.review` to reject changed Library wording). Select alternative bullet wording with `placement_id` and `variant_id`. Null selects primary wording. |

**Preview.** The saved `resume.preview` reply includes `can_undo` and `can_redo`. Each page has a corresponding array in `edit_regions`. Rectangles carry the document map `id` and page-relative `x`, `y`, `width` and `height` from the top left, as fractions of the page. A wrapped line can have multiple rectangles.

**Draft design.** For `set_style`, take `document.style` from `resume.get` and send the complete object with your changes. `paper_size` accepts `us-letter` (default) or `a4`. `show_gpa` defaults to true and `show_project_type` to false. Both control display of the saved fields across preview, PDF and Word. `name` labels the design. Sizes, margins, spacing and indent use points. Save a template to reuse the design. Each draft keeps its own fields and visibility choices.

**Review.** Preview, review and export return `warnings`, `warning_count` and separate `differences`. A deliberate wording change stays out of the warning count. Acknowledge only issues offering `acknowledge` in `allowed_actions`. One stale, foreign or ineligible ID rejects the entire batch. A new comparison reopens the issue. Overflow, missing required skills and failed link checks cannot be dismissed. Set `check_links: true` to request HTTP checks on visible links. Export uses saved wording even if a source has disappeared. Opening a draft never rewrites saved details. If sourced details still contain a private legacy value, review adds `hidden_fields` without repeating that private text. An exact stale copy offers `use_library` with the current public details. An edited copy offers `edit` only. `resume.export` returns `conflict` before writing a file or receipt while that warning remains. Deleted sources cannot be classified this way; inspect those drafts and replace affected exports.

A `resume.edit` preview ID applies to the submitted edits, revision and Library state. Send the same edits on save. If you omitted placement or section IDs in the preview, omit them again. Read generated IDs from the saved document. `omitted_required_skill` warnings keep their `source_id` and include a `source_name` when available.

**History and fitting.** Use `resume.undo` or `resume.redo` with `resume_id` and `expected_revision`. Both return a new revision and leave shared records unchanged. `resume.refill` adds eligible content and `resume.refit` proposes removals while protecting manual choices. Both take the same IDs and an optional `page_target`. They preview by default and return `preview_id`. Repeat with `apply: true` (and optional `preview_id` to reject stale proposals) to save. Read `added` and `removed` as placement IDs. Use the saved response for newly assigned IDs. Pass optional `expected_revision` to `resume.export` to reject exporting a revision other than the one displayed.

Use `resume.duplicate` with a new `label` and the original `resume_id` for an independent copy. Use `resume.exports` with `resume_id` for receipts. `resume.delete` requires the ID and expected revision and removes the draft, its history and receipts. Previously exported files stay on disk.

### Layout and PDF limits

`resume.build`, `resume.assemble` and `resume.create` accept `strict_fit: true` with a positive PDF page target. The choice stays with the saved document. Strict build and assembly confirmation reject overflow. Later edits can exceed the target. If the saved PDF exceeds a required target, `resume.export` returns `page_overflow` (exit 1) before replacing a file or recording a receipt. A Word export still works.

For an existing draft use `set_page_target` with `page_target` and optional `strict_fit`. A positive target preserves the flag when omitted. Zero means unlimited and clears the flag. A request for zero with explicit strict fit is invalid. For assembly use the top-level flag.

To preview a formatting change, end a `resume.edit` dry run with `fit_to_target`. The request can include pending style and page target edits.

```jsonl
{"schema_version":3,"command":"resume.edit","params":{"resume_id":"<id>","expected_revision":2,"dry_run":true,"edits":[{"op":"set_page_target","page_target":1,"strict_fit":true},{"op":"fit_to_target"}]}}
```

Inspect `fit.before`, `page_count`, `document.style` and `fit.status`. The status is `already_fits`, `fitted` or `overflow`. An impossible fit returns the original input style. To accept a suggestion, send the same revision and intended target edits with a final `set_style` containing the complete returned style. Omit `fit_to_target` and `dry_run`. One undo restores the prior document. Use `resume.refill` and `resume.refit` separately for content changes.

### Saving draft evidence in API 3

Choose `create` for a new source, `update` for selected fields on an existing source or `alternative` for another wording of the same bullet. Preview the exact operation first. Check the proposed patch, links and any skill reuse. Repeat with the returned `preview_id` and explicit confirmation. Use the latest revision in both requests. The examples assume revision 2. If you just acknowledged a difference, substitute the revision returned by that operation.

```jsonl
{"schema_version":3,"command":"resume.save_evidence","params":{"resume_id":"<id>","expected_revision":2,"placement_id":"<bullet-placement>","action":"alternative","fields":["text"]}}
{"schema_version":3,"command":"resume.save_evidence","params":{"resume_id":"<id>","expected_revision":2,"placement_id":"<bullet-placement>","action":"alternative","fields":["text"],"preview_id":"<preview-id>","confirm":true}}
```

Use field names in `fields`, supported link keys in `links` and inline skill choices in `skills`. A new bullet uses its sourced parent. For a standalone bullet supply a Library `parent_id`. For an unsourced parent, select a compatible Library parent explicitly or create the local parent and selected bullets together. A new generic entry needs its library `kind`. A stale preview fails without changing either side. Saving an alternative returns the original `source_id` and a new `variant_id`. Only the primary text participates in automatic selection.

For a role or entry, `links` can also name labeled HTTP or HTTPS links from the placement. Review `shared_links` and `link_destinations` alongside the typed `patch`. Each destination maps the submitted `key` to the stored `label`, including links in legacy fields. Shared link labels must be distinct after trimming and lowercasing, including for contact links. Updating an existing link (matched case-insensitively) retains its existing storage and destination. Newly shared links are always saved in `fields` with `destination: "resume"` (résumé-only), even when named `github` or `url`. Existing bullets also bind their current Library parent into `preview_id`. Private fields with the same label stay private.

To save an unsaved edit with its Library change, include one `pending` operation. Use `add_placement`, `add_child`, `update_placement` without a visibility change or `set_profile`. Supply stable IDs for new placements and children. The edit must target the shared item or one of its selected local bullets. For example, given a section named by ID `jobs`, this preview shares one of two new bullets.

```jsonl
{"schema_version":3,"command":"resume.save_evidence","params":{"resume_id":"<id>","expected_revision":2,"action":"create","placement_id":"role-1","fields":["title","organization"],"child_ids":["public-1"],"pending":{"op":"add_placement","section_id":"jobs","placement":{"id":"role-1","kind":"role","fields":{"title":"Planner","organization":"Metro"},"children":[{"id":"public-1","kind":"bullet","fields":{"text":"Analyzed three routes."}},{"id":"local-1","kind":"bullet","fields":{"text":"Reviewed a budget."}}]}}}}
```

- Review `before`, `patch`, `parent`, `children`, `shared_links`, and any `reuse` or `skill_changes`. An optional `mapped_fields` object supplies explicit string values keyed by supported typed destinations such as start and end dates. Keep formatted or unmapped values local unless you can supply a valid destination. New entries and bullets default to portfolio inclusion.
- Repeat the identical request with `confirm: true` and the returned `preview_id`. The transaction rechecks revision, pending document, target, selected children and relevant skill choices. On success inspect `revision`, `source_id`, `variant_id` and any `created_children`. Undo affects the résumé only. A conflict requires a fresh preview.
- For contact sharing use `kind: "profile"`, `placement_id: "profile"`, explicit `fields` and/or `links` and optionally a pending `set_profile`. Choose `create` only if no profile exists. Supported keys are `full_name`, `headline`, `email`, `location` and `phone`. To update an existing profile summary instead, supply the paragraph placement ID and `fields: ["text"]`. Contact visibility stays local.

## Invocation

Use `ablebase --db <path> group operation` or send a single UTF-8 request to `ablebase --db <path> json`. Run `ablebase json --help` to list operations. The CLI spells underscores within operation names as hyphens, for example `resume save-evidence`. Supply nested values with `--params` or `--params-file` containing just the parameters object. Named flags may add other fields. Repeating a field or supplying an unknown parameter fails.

```sh
ablebase --db sample.db library create
ablebase --db sample.db entry create --kind experience --title Engineer --organization Example
ablebase --db sample.db resume create --label Manual
ablebase --db sample.db resume build --page-target 1
ablebase --db sample.db resume match --posting "Requirements: Python"
ablebase --db sample.db resume build --posting "Requirements: Python" --accept-matches
```

## Envelope and error codes

An optional string `id` identifies the request. Read `schema_version`, `id` and `ok` before consuming `result`. Failures include `error.code`, `error.message` and details where available. Programmatic clients should use `json` for structured errors on stdout. Invalid shell syntax and unknown flag groups use the command-line parser's stderr. The independent `ablebase update --check` checks the host installation without opening SQLite.

| Exit | Meaning |
| --- | --- |
| 0 | Success. Inspect warnings even on success. |
| 1 | Conflict, database, packing, overflow, rendering or other runtime failure. Refetch stale revisions before retrying. |
| 2 | Malformed input, unsupported schema, unknown command, invalid parameters or ambiguous placement. |
| 3 | Requested record was not found. |

## v3 command migration

Replace the entire v2 envelope. There is no compatibility mode. Store the returned IDs, revisions and paths. Keep any external mapping to older drafts separately.

| Previous interface | Current operation and flags | Result or change |
| --- | --- | --- |
| `job.load`, `job.upsert`, `job.list`, `job.get`, queue ingestion | Pass `--posting` or `--posting-file` directly. Use `resume get --resume-id ID` to reopen. | The saved document owns the posting. No job ID is created. |
| Skill forms, `entity.*`, `link.*` | `entry create --kind KIND`, `entry update/get/delete --entry-id ID`, `entry list`, `entry link/unlink --params-file FILE` | Creates and updates return `entry_id`. List returns `entries`, `kinds` and `links`. Use `--parent-id` and `--text` for a bullet. |
| `preset.*`, `settings.*` | `template list/get/sections/save/delete` and `library settings` | Resolve a `template_id`. Save with `--resume-id ID --name NAME`. Only the default template is a library preference. |
| `match`, `job.match`, `score` | `resume match` and `resume score` | Inspect `matched` and `unresolved`. For tailored scoring and building, supply `--skills ID,ID`, `--skills=` or `--accept-matches`. |
| `pack` or `resume.build` with job or selection ID | `resume build --template-id professional --page-target 1`, optionally `--strict-fit`. Use `resume create` for manual work. | Each success returns a new `resume_id` and `revision`. Build adds a `report`. |
| `selection.get/evidence/patch/apply_evidence` | `resume get/evidence/edit` with `--resume-id ID`, optional evidence `--section-id` and edit `--expected-revision N --params-file FILE` | Read the document, candidates and selected IDs. Save changes atomically. |
| Draft overrides, placement and shared edits | `resume edit`, `resume save-evidence`, `template save` | Preview edits with `--dry-run`. Shared changes require `preview_id` and confirmation. |
| Remeasure, `--refill`, old refit, `--fresh` | `resume preview/refill/refit` or start another `resume build` | Review proposed additions and removals. Repeat refill or refit with `--apply` to save. |
| `review.get`, `validate`, link checks | `resume review`, optionally `--check-links`, then `resume acknowledge` | Inspect `warnings` and `differences`. Send eligible `issue_ids` with the current revision. |
| `history.undo/redo/exports`, `render` | `resume undo/redo/exports`, `resume export --resume-id ID --format pdf --path draft.pdf` | Undo and redo advance the revision. Verify the receipt's `revision` and `sha256` against the published file. |
| `site.export` and attachments | `portfolio export --path portfolio.json` and separate `resume export` calls | Returns `path`, `entity_count` and `has_profile`. |
| Library import, restore and upgrade | `library backup --path archive.zip`, `library upgrade [--destination new.db]`, `library restore --path archive.zip --mode merge\|replace` | Preview first, then repeat with `--preview-id ID --confirm`. Replacement saves a verified backup before overwriting. Side-by-side upgrade leaves the original untouched. |

### Library settings and site export

The CLI uses the requested path for that invocation. Desktop remembers successful explicit opens and creations. See [opening and reading evidence](#library-evidence-in-api-3) for the optional Library snapshot.

`library revisions` returns up to 50 items by default. Supply `target_id` to filter or `limit` to change the count. [Change history](builder.md#review-shared-changes) uses each item's `id`, `action`, `target_id`, `target_kind`, `source`, `created_at` and `can_revert`. Only offer a revert when `can_revert` is true.

Call `library revert` with `id` first to preview field-level diffs, privacy flags, and conflicts (`preview_id`), then repeat with `confirm: true` and `preview_id` (plus optional `overwrite_conflicts: true` if newer edits overlap the reverted fields). Reversing a recorded entry or bullet revert uses the same comparison. Older entry and bullet updates without a recorded new value are flagged with `legacy_full_snapshot: true`. Newer revisions record `new_value` so unrelated subsequent edits (such as a later privacy exclusion) stay untouched. Reverting an entry edit leaves saved drafts intact. Reversing a deletion fails with `conflict` if the record or one of its children already exists, even with `overwrite_conflicts`.

For `replace_import`, the preview compares the current and incoming library, including résumé names, revisions and template and receipt counts. The preview ID covers the full backup state. Any intervening draft or Library change requires another preview. Applying the revert replaces saved documents and history and returns the path to a verified pre-revert ZIP in `backup`.

Send `portfolio.export` with `{"preview":true}`. Preview rejects `path` and `preview_id`. For the CLI, put that object in `preview.json` and run `ablebase portfolio export --params-file preview.json`. The result includes the filtered public graph in `portfolio` and a `preview_id`. The separate `entries` index includes names of excluded built-in entries for review. Keep the response private. Only the graph goes into the file. `excluded_count` counts hidden built-in entries, `custom_count` counts unsupported entries and `omitted_bullets` includes bullets of omitted parents.

Pass the returned ID with `ablebase portfolio export --path portfolio.json --preview-id <id>` to require the same public content and generation date. A mismatch returns `conflict` without touching the destination. Direct CLI export without an ID still writes the current graph. Neither form includes a résumé file.

### Host ML ranking tiers

`embed status` reports the host preference and cache state. Use `embed preflight --tier lightweight` to prepare the model, `embed enable --tier lightweight` to select it, `embed disable` to use lexical ranking, and `embed delete` to remove managed model files. See [scoring](scoring.md#available-ranking-tiers) for fallback and cache controls.
