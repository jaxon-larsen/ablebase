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

- `set_profile` and `update_placement` merge supplied string fields and replace the links map when supplied. Use `placement_id` to target an item and `hidden` to hide or restore it and its children. All field values are printable. Keep private information out of these fields.
- `add_section` takes a title and optional ID. `add_placement` takes a section ID and a placement. A role or entry requires a title and accepts bullet children with text. A skill group (`skill_group`) requires a title and accepts skill children with a name. Standalone skills, bullets and paragraphs are also supported. Paragraphs require text. Use `add_child` with `parent_id` and `placement` to append a child.
- Preview returns SVG, page counts, the ordered `document_map` and `printed` IDs. Export returns the same map and IDs with the saved revision, receipt ID, path and SHA-256. Use `docx` with a `.docx` path for Word. Only PDF reports pagination.

Run `ablebase json --help` for the current command list. An unrecognized command returns `unknown_command`. A recognized command with an unsupported format or edit operation returns `invalid_params`. Both exit with code 2 before opening SQLite. If a request ID cannot be read, the JSON error carries a null ID.

### Library evidence in API 3

These requests write shared data. Replace `<role-id>` with the first response's `result.entry_id`. Use the bullet's own returned ID for future updates.

```jsonl
{"schema_version":3,"command":"entry.create","params":{"kind":"experience","title":"Engineer","organization":"Example","skills":[{"name":"Kubernetes","aliases":["K8s"]}]}}
{"schema_version":3,"command":"entry.create","params":{"kind":"bullet","parent_id":"<role-id>","text":"Shipped a Kubernetes deployment"}}
{"schema_version":3,"command":"entry.update","params":{"entry_id":"<role-id>","location":"Remote"}}
{"schema_version":3,"command":"entry.get","params":{"entry_id":"<role-id>"}}
```

- `entry.list` takes an optional `kind`. Use `entry.get` or `entry.delete` with `entry_id`. A bullet lookup includes its variants. Updates patch supplied data and preserve other fields.
- Supply `skills` on creation or update to link evidence. A name or alias with one match reuses that skill. An unmatched name creates one. Resolve ambiguity with `{"skill_id":"<id>"}`. The parent, skills and links commit together. Use `entry.link` and `entry.unlink` with `from_id` and `to_id` to change a relationship separately.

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

### Templates and limits in API 3

Use `template.list` and `template.sections` with empty params to discover templates and section choices. Use `template.get` with `template_id` for one design. Use `template.preview` with the same ID (CLI `template preview --template-id professional`) for a first-page `svg` and sample `document_map` rendered with fictional text. Both create and build accept an ordered `sections` override. An empty array removes all sections. A title can be changed independently of the source kinds. Set `linked_only: true` on a section accepting skills to require a link to evidence for automatic selection. It defaults to false.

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
| `update_section` | Supply `section_id` and the title, hidden flag, sources, tags, exclude_tags, order or limits to change. Omit a limit to preserve it or use null to clear it. |
| `move_section`, `remove_section` | Supply `section_id`. Moves use zero-based `index`. Preview a populated removal with `dry_run`, then supply `remove_placements: true` to apply. |
| `duplicate_placement`, `remove_placement`, `move_placement` | Supply `placement_id`. Duplicates have independent child IDs. Moves take an `index` and optionally a destination `section_id` or `parent_id`. A sourced bullet can move under another placement of its original employer or entry. To attribute wording elsewhere, explicitly add a local bullet and remove the old placement. |
| `add_evidence`, `set_selection` | Read `resume.evidence` with `resume_id` and optional `section_id` for candidates, reasons, variants and `selected_ids`. Add one `source_id` to a section or set its `source_ids` array. Explicit choices keep their placement IDs and wording and are protected during refit. An empty array clears that section's evidence selection. Choose a specific parent placement with `parent_id` for a repeated role. |
| `use_library`, `select_variant` | Copy a current `field` into one placement, including `links.url` or a profile field on `profile`. Select alternative bullet wording with `placement_id` and `variant_id`. Null selects primary wording. |

**Preview.** Each page in `resume.preview` has a corresponding array in `edit_regions`. Rectangles carry the document map `id` and page-relative `x`, `y`, `width` and `height` from the top left, as fractions of the page. A wrapped line can have multiple rectangles.

**Draft design.** For `set_style`, take `document.style` from `resume.get` and send the complete object with your changes. `paper_size` accepts `us-letter` (default) or `a4`. `show_gpa` defaults to true and `show_project_type` to false. Both control display of the saved fields across preview, PDF and Word. `name` labels the design. Sizes, margins, spacing and indent use points. Save a template to reuse the design. Each draft keeps its own fields and visibility choices.

**Review.** Preview, review and export return `warnings`, `warning_count` and separate `differences`. A deliberate wording change stays out of the warning count. Acknowledge only issues offering `acknowledge` in `allowed_actions`. One stale, foreign or ineligible ID rejects the entire batch. A new comparison reopens the issue. Overflow, missing required skills and failed link checks cannot be dismissed. Set `check_links: true` to request HTTP checks on visible links. Export uses saved wording even if a source has disappeared.

**History and fitting.** Use `resume.undo` or `resume.redo` with `resume_id` and `expected_revision`. Both return a new revision and leave shared records unchanged. `resume.refill` adds eligible content and `resume.refit` proposes removals while protecting manual choices. Both take the same IDs and an optional `page_target`. They preview by default. Repeat with `apply: true` to save. Read `added` and `removed` as placement IDs. Use the saved response for newly assigned IDs.

Use `resume.duplicate` with a new `label` and the original `resume_id` for an independent copy. Use `resume.exports` with `resume_id` for receipts. `resume.delete` requires the ID and expected revision and removes the draft, its history and receipts. Previously exported files stay on disk.

### Saving draft evidence in API 3

Choose `create` for a new source, `update` for selected fields on an existing source or `alternative` for another wording of the same bullet. Preview the exact operation first. Check the proposed patch, links and any skill reuse. Repeat with the returned `preview_id` and explicit confirmation. Use the latest revision in both requests. The examples assume revision 2. If you just acknowledged a difference, substitute the revision returned by that operation.

```jsonl
{"schema_version":3,"command":"resume.save_evidence","params":{"resume_id":"<id>","expected_revision":2,"placement_id":"<bullet-placement>","action":"alternative","fields":["text"]}}
{"schema_version":3,"command":"resume.save_evidence","params":{"resume_id":"<id>","expected_revision":2,"placement_id":"<bullet-placement>","action":"alternative","fields":["text"],"preview_id":"<preview-id>","confirm":true}}
```

Use field names in `fields`, supported link keys in `links` and inline skill choices in `skills`. For a new bullet, save its parent first or supply a library `parent_id`. A new generic entry needs its library `kind`. A stale preview fails without changing either side. Saving an alternative returns the original `source_id` and a new `variant_id`. Only the primary text participates in automatic selection.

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

`library open` validates the selected current database and returns `db_path` and `schema_version`. The CLI uses the requested path for that invocation. Desktop remembers successful explicit opens and creations. `library revisions` returns `items` with optional `target_id` and `limit` filters. Supply a numeric `id` to `library revert` using `--params`. Reverting shared data leaves saved draft wording intact.

`portfolio.export` writes library JSON filtered by portfolio visibility. Review profile, links and descriptions before publication. It contains no résumé file. Keep full backups private.

### Host ML ranking tiers

`embed status` reports the host preference and cache state. Use `embed preflight --tier lightweight` to prepare the model, `embed enable --tier lightweight` to select it, `embed disable` to use lexical ranking, and `embed delete` to remove managed model files. See [scoring](scoring.md#available-ranking-tiers) for fallback and cache controls.
