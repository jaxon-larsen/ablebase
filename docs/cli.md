# JSON & CLI Reference

Start with [the résumé builder](builder.md) for schema 2 workflows, including sections, placements, design, history and strict build validation. For new selections, `resume build` uses a template and `pack` uses the original format. Both can work with saved selections.

Desktop and CLI use the [shared dispatcher](../crates/ablebase-build/src/dispatch.rs). Send one request per invocation of `ablebase json`. The envelope uses `schema_version: 2`.

See [the bot CLI guide](bot-cli.md) for a complete edit and verification example.

## Invocation

```text
ablebase json [--db <path>] < request.json > response.json
```

In `json` mode, **stdout contains only the JSON response envelope**; diagnostics go to stderr.

Human subcommands wrap the same handlers:

```text
ablebase match --job <id>
ablebase score --job <id> [--accept-matches] [--skills <id,id,…>]
ablebase resume build [--job <id>] [--starter <name-or-id>] [--pages <n>] [--fit-policy warn|strict] [--format pdf|docx] [--selection <id>] [--skills <id,id,...>] [--accept-matches] [--general-skills] [--max-projects <n>] [--refill | --fresh] [--fill-strategy ranked|existing_entries_first|none] [--exclude-tags <tag,…>]
ablebase pack [--job <id>] [--pages 1] [--max-projects <n>] [--refill | --fresh] [--fill-strategy ranked|existing_entries_first|none] [--exclude-tags <tag,…>] [--selection <id>] [--general] [--density compact|standard|spacious] [--label <str>] [--format pdf|docx] [--no-rules | --enforce-rules] [--accept-matches] [--skills <id,id,…>]
ablebase render --selection <id> [--out <dir-or-file>] [--format pdf|docx] [--no-trim] [--check-links]
ablebase edit --selection <id> [--dry-run] --target <ref> --scope once|library [--text <str>] [--field <name>] [--confirm-library] [--render [--check-links]] [--format pdf|docx] [--out <dir-or-file>]
ablebase selection list
ablebase selection get --id <id>
ablebase history undo --selection <id>
ablebase history redo --selection <id>
ablebase selection patch --id <id> [--dry-run] [--title-only] [--include <id,…>] [--exclude <id,…>] [--unhide <id,…>] [--pin-bullets <ref,…>] [--pin-entities <id,…>] [--bullet-order <ref,…>] [--entity-order <id,…>]
ablebase validate --selection <id> [--strict] [--check-links]
ablebase check-links [--selection <id>] [--include-excluded] [--strict]
ablebase revision list [--target <id>] [--limit 50]
ablebase revision revert --id <revision_id>
ablebase job load --file <path> [--id <listing_id>] [--all] [--status <status>]
ablebase job list
ablebase library repair
ablebase update [--check] [--version <semver>] [--json]
ablebase --version
ablebase export-site --out <json-or-site-root> [--include-excluded] [--resume <selection_id>=<dest_path>]...
```

For `render` and `edit --render`, an omitted `--format` is inferred from a `.docx` `--out` path and otherwise defaults to `pdf`. An explicit `--format` that disagrees with a `.pdf`/`.docx` `--out` extension is an error, and `edit` checks this before applying the edit.

Global `--db <path>` overrides DB resolution (`--db` → `ABLEBASE_DB` → `state.json` `last_db_path` → platform app-data `library.db`; see [architecture.md](architecture.md#host-db-discovery)).

## Envelope and error codes

### Request and response

```json
{ "schema_version": 2, "id": "req-1", "command": "score", "params": { "job_id": "job/acme", "accept_matches": true } }
```

Success: `{ "schema_version": 2, "id": "req-1", "ok": true, "result": {} }` (exit `0`).
Error: `{ "schema_version": 2, "id": "req-1", "ok": false, "error": { "code": "not_found", "message": "...", "details": {} } }`.

| Code | Exit | Meaning |
|---|---|---|
| `unsupported_schema` | 2 | Unsupported `schema_version` |
| `unknown_command` | 2 | Command not recognized |
| `invalid_params` | 2 | Parameter validation failed |
| `not_found` | 3 | Missing slug or id |
| `conflict` | 1 | Slug/state conflict |
| `db_error` | 1 | SQLite error |
| `render_error` | 1 | Typst/PDF render failure |
| `page_overflow` | 1 | Strict PDF fit or `--no-trim` overflow |
| `pack_error` | 1 | Packer failure |
| `internal` | 1 | Unexpected internal error |

## Commands

See [builder JSON commands](builder.md#json-commands) for `resume.build`, presets, entries, sections, placements, review, and draft history.

### Library settings and site export

| Command | Params | Result |
|---|---|---|
| `library.export` | `path` (zip out), optional `include_jobs` (bool, default `false`) | `{ "path": "..." }` |
| `library.import` | `path`, `mode` (`merge` \| `replace`, default `merge`), optional `include_settings` (bool) | `{ "upserted": n }` |
| `library.repair` | _(none)_ | `{ "renames": [{ "from", "to" }], "warnings": [...], "settings_changes": [...], "backup_path": "..." \| null }` (re-runs the open-time migrations; see below) |
| `settings.get` | _(none)_ | current DB `LibrarySettings` |
| `settings.set` | `settings` (full `LibrarySettings` object) | updated `LibrarySettings` |
| `settings.patch` | partial `LibrarySettings` fields, bare or wrapped as `settings: {…}` (see below) | updated `LibrarySettings` |
| `settings.preset` | `preset` (`"neutral"` \| `"tech-starter"`) | updated `LibrarySettings` |
| `skill.set_heading` | `skill_id`, `heading` (string or `null` to clear) | `{ skill_id, heading, skill_headings, skill_heading_overrides }` |
| `site.export` | `out` (JSON path or site root), optional `include_excluded` (bool), optional `resumes` (`[{ selection_id, pdf_path \| path }]`) | `{ "json_path": "...", "entity_count": n, "has_profile": bool, "pdfs": [...] }` (supports `.pdf` and `.docx` targets with `sha256`) |
| `revision.list` | optional `target_id`, optional `limit` (default `50`) | `{ "items": [...] }` |
| `revision.revert` | `id` (integer revision id) | `{ "reverted": id, "action": "...", "target_kind": "...", "target_id": "..." }` |

`settings.patch` merges into the stored settings rather than replacing them. Section objects (`pack`, `render`, `presentation`, `scoring`, `rules`) merge field by field. The string-map fields `scoring.aliases`, `presentation.category_map`, `presentation.section_titles`, and `presentation.skill_heading_overrides` deep-merge entry by entry, and a `null` entry deletes that key. Every other field (scalars and lists) is replaced wholesale, and `null` there is a value (for example `presentation.max_skills: null` means no cap), never a removal; non-nullable fields reject `null`. The merged result is validated like `settings.set`.

`settings.set` and `settings.patch` reject unknown keys. Use the [settings reference](architecture.md#library-settings-reference) for supported fields and defaults. The only supported `render.template` is `"default"`. Starter outlines and styles are configured separately.

Opening a library persists settings version migrations. Invalid stored values produce migration warnings and safe runtime defaults. Correct them with a validated write.

`library.repair` (`ablebase library repair`) re-runs the open-time migrations: the skill-id rewrite (see [architecture.md](architecture.md)) and the settings check, and also migrates any retired `presentation.category_map.devops` entry into per-skill `skill_heading_overrides` before removing `category_map.devops`. That rewrite is saved through the same validation as `settings.set`: if the stored settings fail validation, nothing is written and `warnings` says why. If the devops entry names a heading that is not in `skill_headings`, the entry is still removed (the app already ignored it), no skills are moved, and `warnings` names the heading and the affected skills. Settings writes, including this one, are not recorded in `revision.list`. Run it after fixing whatever a migration warning names, for example a colliding skill id or stale `category_map.devops`. It returns the ids it renamed, the warnings that still need a manual fix, `settings_changes` (one note per settings rewrite it made, empty when it wrote nothing), and the backup written before the rename (`null` when nothing was renamed or the library is in memory).

`site.export` writes the library snapshot to the supplied `.json` path or to `src/data/ablebase.json` under a supplied site directory. `include_excluded` includes records and bullets marked `exclude_from_portfolio`. Optional resume destinations render existing selections to local files. The consuming website owns publishing and deployment.

### Host ML ranking tiers

Ranking starts in `off` (lexical + secondary BM25) mode. Run `embed.enable` (with optional `{ "tier": "lightweight" }`, default `"lightweight"`) to save the host tier preference, then run `embed.preflight` to prepare and verify the active tier's model. The supported tiers are `off` and `lightweight`. To opt into Lightweight for a single process, set `ABLEBASE_SEMANTIC=1` when invoking `embed.preflight`, `score`, or `pack`. `ABLEBASE_LEXICAL_ONLY=1` takes precedence over both host state and `ABLEBASE_SEMANTIC=1`. Only `embed.preflight` can download model files.

These JSON commands return the host ML tier status (`tier`, `saved_tier`, `available_tiers`, `enabled`, `ready`, `cached`, `model_bytes`, `can_delete`):

| Command | Behavior |
|---|---|
| `embed.status` | Read `tier`, `saved_tier`, `available_tiers`, `enabled`, `saved_enabled`, and any `override_reason`. `cached` indicates a complete model snapshot. `ready` indicates a verified model loaded in this process. |
| `embed.enable` | Accepts optional `{ "tier": "lightweight" \| "off" }` (default `"lightweight"`). Saves the host tier preference. Run `embed.preflight` separately to prepare the model. |
| `embed.preflight` | Accepts optional `{ "tier": "lightweight" }`. Downloads missing files and verifies the SHA-256 checksum. If a complete snapshot in the default cache fails to load, retry fetches a fresh copy and verifies it before replacing the old files. Replace invalid files in a custom cache yourself. An error keeps the saved preference. |
| `embed.disable` | Sets the host tier to `off` and invalidates any ongoing preparation. |
| `embed.delete` | Delete managed model files (including legacy MiniLM directories) while ML ranking is `off`. `can_delete` describes cache ownership and tier state, and `model_bytes` counts managed files. If preparation holds the cache lock, retry after it finishes. |

### Entities and links

Kinds: `experience`, `education`, `project`, `skill`, `award`, `certification`, `class`, `publication`, `bullet`, `profile`.

| Command | Params | Result |
|---|---|---|
| `entity.kinds` | _(none)_ | `{ "items": [KindDescriptor…] }` form field maps for Desktop |
| `entity.get` | `kind`, `id` | entity object |
| `entity.list` | `kind`, optional filters | `{ "items": [...] }` |
| `entity.upsert` | `kind`, `entity` (`id` fixed to `"profile"` for profile) | `{ "id": "..." }` (merges omitted fields on existing ids; rejects unknown fields, bad ids, blank required fields, and duplicate/aliased skills) |
| `entity.delete` | `kind`, `id` | `{ "deleted": true, "orphaned_skills": [...], "warnings": [...] }` |
| `link.list` | optional `entity_id` | `{ "items": [{ "from_id", "to_id", "rel" }] }` (deduplicated per unordered pair, canonical direction) |
| `link.upsert` | `from_id`, `to_id`, optional `rel` | `{ "ok": true }` (stores one canonical undirected row per pair; rejects self-links, skill-to-skill links, and missing target ids) |
| `link.delete` | `from_id`, `to_id`, optional `rel` (ignored; deletes both directions and all `rel` values) | `{ "deleted": n }` |

Entity JSON uses [typed model](../crates/ablebase-core/src/models.rs) field names in snake_case with friendly collection names (`keywords`, `tags`, `links`, `coauthors`). `exclude` controls resume selection. `exclude_from_portfolio` controls public library export. When an upsert omits `exclude_from_portfolio`, existing records keep their portfolio setting and new records inherit `exclude`.

### Job / Score / Pack / Edit / Render

| Command | Params | Result |
|---|---|---|
| `job.upsert` | `job` object (`id`, `jd_text`, …) | `{ "id": "..." }` |
| `job.load` | `path` (YAML/JSON queue file), optional `listing_id`, `all`, `status` | `loaded` and `count`, plus `skipped` and `skipped_count` for empty job descriptions with `--all` |
| `job.get` | `id` | job object |
| `job.list` | _(none)_ | `{ "items": [...] }` |
| `match` (alias `job.match`) | `job_id` | `MatchProposal`: `{ job_id, mode, matched, unresolved, unmatched_jd_terms }` (see [Match → confirm → pack](#match-confirm-pack)) |
| `selection.list` | _(none)_ | `{ "items": [...] }` |
| `selection.get` | `id` | saved selection plus `document_map` (ordered PDF blocks after overrides), `printed` (entity, bullet and skill IDs that print after `presentation.hidden`) and `unresolved_bullets` (stale IDs) |
| `selection.patch` | `id`, optional `dry_run`, `title_only`, `include` (ID list or `{ entities, bullets, skills }` lists), `exclude` / `unhide` (ID lists), `pin_bullets`, `pin_entities`, `bullet_order` / `entity_order` (ID lists; `null` or `[]` restores default order) | updated selection |
| `selection.evidence` | `id` | evidence picker catalog (`included_ids`, section/group/choice tree with eligibility) |
| `selection.apply_evidence` | `id`, `include` / `exclude` / `unhide` (same shape as patch) | updated selection (pins newly included bullets/entities) |
| `score` | `job_id`, `accept_matches` (bool) and/or `confirmed_skills` (skill ids); one is required for tailored jobs | `ScoreResult` ([scoring.md](scoring.md)) |
| `pack` | `job_id` (optional with an existing `selection_id`, `general: true` or inline `job`), optional `job`, `general`, `page_target`, `fit_policy`, `max_projects`, `refill`, `fresh`, `fill_strategy`, `exclude_tags`, `strict_page_target`, `selection_id`, `density`, `label`, `file_kind`, `enforce_rules` (bool), `accept_matches` (bool) and/or `confirmed_skills` (skill ids; required for new or fresh tailored drafts) | `PackResult` (includes `trimmed`, `overflow_pages`, `fill_ratio`) |
| `resume.edit` | `selection_id`, `target`, optional `dry_run` for one-time edits, `scope` (`once` \| `library`), optional `text` / `value`, optional `field`, `confirm_library` (required `true` for `library`) | `{ "selection", "scope", "target", "field" }` |
| `validate` | `selection_id`, optional `strict` (bool), optional `check_links` (bool) | `{ "ok", "selection_id", "enforced", "errors", "warnings", "skill_heading_counts", "links"? }` |
| `links.check` | optional `selection_id`, optional `include_excluded` (bool), optional `strict` (bool) | `{ "ok", "checked", "broken", "inconclusive", "items": [...] }` |
| `render` | `selection_id`, optional `out_dir` (default `output`; `--out` in CLI accepts a directory or `.pdf`/`.docx` file path), optional `format` (`pdf` \| `docx`; inferred from `.docx` `--out` in CLI). A `.pdf`/`.docx` `out_dir` whose extension disagrees with `format` is an `InvalidParams` error (for example `--format pdf --out x.docx`); other paths are treated as directories, optional `check_links` (bool), optional `no_trim` (bool; rejects PDF overflow instead of preserving overflow pages) | PDF returns `{ "render_id", "pdf_path", "page_count", "overflow_pages", "fill_ratio", "trimmed", "pdf_bytes", "pdf_sha256", "document_map", "document_map_path" }`. DOCX returns `{ "render_id", "docx_path", "docx_bytes", "docx_sha256", "document_map" }`. |

### Editing a selection

- `selection.patch`, `selection.apply_evidence` and `resume.edit` accept a full bullet ID or the parent ID followed by a colon and the current zero-based library position. Positions use `bullet.position` independently of print order. Unknown references fail with `invalid_params`. Use the full ID for subsequent edits.
- The CLI resolves saved position references in memory and stores stable IDs on the next draft write. A migrated alias takes priority over a reused position. If both forms have text overrides, the stable ID wins. Missing references appear in `unresolved_bullets`. You can unhide a missing bullet by its exact stored key.
- `exclude` removes an entry and remembers its selected bullets. Include the parent again to restore them. A new entry in either format gets its available bullets. Name bullets alongside the parent for a subset. For a heading alone, use `--title-only` or an explicit empty `include.bullets` list. Original-format projects and roles require bullets.
- Template includes need one matching visible section. A failed include leaves the draft untouched and returns `candidate_section_ids` in error details. Use `placement.add` to specify a section. It returns `placed`, `placement_id`, `visible`, `visibility_reason` and warnings. A hidden source stays hidden until you explicitly unhide it. A hidden section must be shown separately. If an entry appears in several visible placements, add a new bullet to the specific placement via `resume.get` and `resume.update`. A patch with no unique destination fails without saving.

### Packing and confirmation

- A new selection ranks and packs automatically. On a saved selection, `pack --selection <id>` and `resume.build` keep choices, order, layout and page target by default. They report PDF overflow without trimming. Use `resume.refit` to preview trimming. Use `--refill` to allow additions, or `--fresh` to regenerate automatic picks. Both respect explicit exclusions. A fresh build retains manual placements, pins and draft overrides. The two flags are mutually exclusive. To switch a draft to a different job, use a new selection ID or pass `--fresh`. A fresh tailored build requires `--accept-matches` or `--skills`, even for the same job.
- Project limits are opt-in. Set `--max-projects N` for one build or use a starter section's `max_entries`, `per_entry` and `max_bullets`. Only visible placements and bullets count against section limits. Refilling checks new skills against the skills already on the draft. Protected projects count toward an explicit cap. A conflicting cap fails without changing the draft.
- `--exclude-tags internal,archived` filters automatic candidates by tag. JSON accepts an array of strings. `--fill-strategy ranked` uses normal ranking for leftover space, `existing_entries_first` prefers additional bullets on selected entries and `none` skips extra fill. These options apply to the current invocation.
- A new pack defaults to `selection/{job_id}`, including `selection/job/general` for a general build. Both formats report the estimated budget and measured PDF overflow when applicable. Check `warnings` and `omitted_required_skills` after fitting. See [reading a build report](packer.md#reading-a-build-report).
- `--no-rules` makes validation advisory. General builds default to advisory validation unless overridden. Automatic selection still applies eligibility and capacity checks.

### Wording, ordering and history

Use `resume.edit` for one change. Set `scope: "once"` to update this draft. With `scope: "library"`, send `confirm_library: true` (`--confirm-library`) to update the shared entry and record a library revision. A library edit clears conflicting one-time text overrides.

| Edit | Fields and behavior |
| --- | --- |
| Wording and display | `text`, `name`, `skill_category` and `show_project_type` control displayed values. |
| Draft properties | `label`, `density` and `file_kind` affect the current draft. |
| Education | For `field_override` use `education/<id>/<field>` as the target. Use `clear_field_override` to return to the library value. See [education display fields](architecture.md#per-resume-field-overrides) and [batch editing](builder.md#json-commands). |
| Visibility | `hidden` and `unhide` affect draft visibility independently of placement. |
| Order | `section_order`, `bullet_order` and `entity_order` take an ID array via `value` or a JSON array string via `text`. An empty list clears an order override. |

Bullet order applies within each entry. Entity order applies within a section or skill heading. Unlisted items retain their default order. The outline from `resume.get` uses the same order as the exported document. Moving items in that outline supersedes conflicting overrides for the edited group.

Preview a `selection patch` or one-time `edit` with `--dry-run`. JSON also accepts `dry_run: true` on `selection.apply_evidence`, `resume.update`, and placement and section edits. The result includes `before`, `after`, `page_count_before`, `page_count_after`, `changes` and `warnings`. Preview leaves the draft and history unchanged. Use `history.undo` and `history.redo` with `selection_id` to step through saved draft changes.

### Validation and export

`render` uses the saved presentation and library layout settings. It records the file hash and writes a `*.map.json` file beside PDF exports. Word controls DOCX pagination.

`render` stays offline by default. It warns about unchecked links and preserves the saved content. `--no-trim` rejects PDF overflow. `render --check-links` and `edit --render --check-links` opt into network checks, report warnings and keep the export. For a blocking check, validate before rendering.

```sh
ablebase --db library.db validate --selection selection/demo --check-links --strict &&
  ablebase --db library.db render --selection selection/demo --no-trim --out resume.pdf
```

- `validate` checks draft rules. With `--check-links` it reports broken links as errors. Add `--strict` to fail on inconclusive checks too. Inspect the result's `ok` field when using JSON. The `validate` and `check-links` subcommands exit 1 on a failed check.
- `links.check` with `selection_id` checks profile links and URLs displayed by visible entries. Template checks skip grouped rows and standalone bullets that omit the parent's links. Original-format drafts check active projects and publications alongside the profile.
- Without `selection_id`, `links.check` checks library profile, project, certification and publication URLs. Use `include_excluded: true` to include excluded entries.

<a id="match-confirm-pack"></a>
## Match → confirm → pack

A tailored build settles the skill set before ranking evidence. Desktop and the CLI call the same three steps.

1. **Match:** `match` (`ablebase match --job <id>`, accepting `job/<slug>` or bare `<slug>`, as do `score`, `pack`, and `job.get`) returns a proposal:
   - `matched`: skills the matcher accepts, each with `skill_id`, `name`, `term` (text found in the JD), `priority` (`required` / `preferred` / `context`), and `reason` (`name`, `skill alias '…'`, or `library alias '…'`).
   - `unresolved`: skills whose spelling appears but whose `case_sensitive` / `needs_context` flags rejected every occurrence. They are never dropped silently; confirm them to count them.
   - `unmatched_jd_terms`: JD terms from library vocabulary or `common_missing_terms` that no skill claims (candidates to add as skills).
   - General jobs return `mode: "general"` with empty lists.
2. **Confirm:** pick the skill ids. Accept all (`accept_matches: true`, `--accept-matches`) confirms exactly `matched`. An edited list (`confirmed_skills`, `--skills a,b,c`) may drop matches, include unresolved skills, or hand-add library skills absent from the JD. `--accept-matches --skills x` confirms the matches plus `x`. `--skills=` (or JSON `confirmed_skills: []`) confirms nothing.
3. **Pack** using the confirmed IDs. A new or fresh tailored build and every tailored `score` require confirmation. Unknown or excluded IDs fail with `invalid_params`. General jobs reject `confirmed_skills`. The saved selection records the confirmed list.

`score` accepts the same `accept_matches` / `confirmed_skills` fields. A draft named with `--selection` can reuse its confirmation for the same job during measurement and refill. For a fresh tailored build, pass `selection.get` → `confirmed_skills` back as `--skills`. How confirmation changes fit is in [scoring.md](scoring.md#confirmation).

<a id="job-load-field-aliases"></a>
## `job.load` field aliases

Queue files may be one object, an array, or `{ listings: [...] }` (YAML or JSON). Each listing needs `id` (`job/` is prefixed when missing). Other fields take the first non-blank of these keys:

| Job field | Accepted keys |
|---|---|
| `jd_text` | `jd_text`, `jd` |
| `source_url` | `source_url`, `url`, `link` |
| `company` | `company`, `employer` |
| `title` | `title` |
| `mode` | `mode` (`job` default, or `general`) |

`status` is read only for the `--status` filter. A `job` listing with no JD text fails, or is reported in `skipped` under `--all`. Paths come from `--file`; nothing in the engine assumes a queue location.

<a id="automation-loop"></a>
## Automation Loop

1. Create or update library entries and their links.
2. Store the job with `job.upsert` or `job.load`.
3. Run `match` and review matched and unresolved terms.
4. Confirm with `accept_matches` or `confirmed_skills` when calling `resume.build`. Choose the starter, page target, format, project limit and fit policy for the application.
5. Inspect `resume.get` and use `placement.add`, `placement.remove`, `resume.update` or `resume.edit` for changes. Keep identifiers exactly as returned.
6. Validate the draft against the requested constraints and export. Use `validate --check-links --strict` when the workflow requires verified links.
7. Optionally export the portfolio graph with `site.export`.

### Queue example

Use one library for the entire run. Stop on a nonzero exit status. The queue paths are examples.

```text
ablebase job load --file /workspace/shared-queue/queue.yaml --all --status ready
ablebase job list
ablebase match --job job/acme-backend
ablebase resume build --job job/acme-backend --starter technical --pages 1 --format pdf --fit-policy strict --accept-matches
ablebase validate --check-links --strict --selection selection/job/acme-backend
ablebase render --no-trim --selection selection/job/acme-backend --out /workspace/shared-queue/out-2
```
