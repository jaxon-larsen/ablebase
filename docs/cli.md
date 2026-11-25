# JSON CLI Contract v1

Automation shell over the core engine. Human subcommands are thin sugar over the same API. `schema_version` is required on every request and response.

## Invocation

```text
ablebase json < request.json > response.json
# or:  echo '...' | ablebase json
```

Optional sugar (same handlers):

```text
ablebase score --job <id>
ablebase pack --job <id> [--pages 1] [--selection <id>] [--general]
ablebase render --selection <id> [--out <dir>]
ablebase export-site --out <json-or-site-root> [--include-excluded] [--resume <selection_id>=<pdf_path>]...
```

Global: `--db <path>` overrides the configured SQLite file.

`library.export` / `library.import` are **JSON commands only** in v1 (no `library` human subcommand yet). `site.export` also has human sugar (`export-site`).

When JSON mode is active (subcommand `json`): **stdout is only the response envelope**. Diagnostics go to stderr.

## Envelope

### Request

```json
{
  "schema_version": 1,
  "id": "optional-client-correlation-id",
  "command": "score",
  "params": {}
}
```

| Field | Required | Notes |
|---|---|---|
| `schema_version` | yes | Integer; current = `1`. Unknown major → error `unsupported_schema` |
| `id` | no | Echoed in response for clients that multiplex |
| `command` | yes | Dot or bare name from command table |
| `params` | yes | Object; may be `{}` |

### Success response

```json
{
  "schema_version": 1,
  "id": "optional-client-correlation-id",
  "ok": true,
  "result": {}
}
```

### Error response

```json
{
  "schema_version": 1,
  "id": "optional-client-correlation-id",
  "ok": false,
  "error": {
    "code": "not_found",
    "message": "job not found: job/acme",
    "details": {}
  }
}
```

Process exit: `0` if `ok: true`, non-zero otherwise (map common codes: `2` usage/validation, `3` not found, `1` generic).

## Error codes (v1)

| Code | Meaning |
|---|---|
| `unsupported_schema` | `schema_version` not supported |
| `unknown_command` | Command not in v1 table |
| `invalid_params` | Params fail validation |
| `not_found` | Slug / id missing |
| `conflict` | Duplicate slug / state conflict |
| `db_error` | SQLite failure |
| `render_error` | Typst / PDF failure |
| `pack_error` | Packer could not produce a selection |
| `internal` | Unexpected bug |

## Database location

Resolved from `--db` flag → `ABLEBASE_DB` → `%LOCALAPPDATA%\ablebase\state.json` (`last_db_path`) → platform app-data `library.db` (see [config.md](config.md)). Use `--db <path>` (or `ABLEBASE_DB`) to target a specific file.

## Commands (v1)

### Library

| Command | Params | Result |
|---|---|---|
| `library.export` | `path` (zip out); optional `include_jobs` (bool, default `false`) | `{ "path": "..." }` |
| `library.import` | `path`, `mode`: `merge` \| `replace` (default `merge`), optional `include_settings` (bool) | `{ "upserted": n }` |
| `settings.get` | _(none)_ | current DB `LibrarySettings` |
| `settings.set` | `settings` (full `LibrarySettings` object) | updated `LibrarySettings` |
| `settings.preset` | `preset` (`"neutral"` \| `"tech-starter"`) | updated `LibrarySettings` |
| `site.export` | `out` (JSON path or site repo root); optional `include_excluded` (bool), `resumes` (`[{ selection_id, pdf_path }]`) | `{ "json_path": "...", "entity_count": n, "has_profile": bool, "pdfs": [...] }` |

### Entity CRUD (subset)

Kinds: `experience`, `education`, `project`, `skill`, `award`, `certification`, `class`, `publication`, `bullet`, `profile`.

| Command | Params | Result |
|---|---|---|
| `entity.get` | `kind`, `id` | entity object |
| `entity.list` | `kind`, optional filters | `{ "items": [...] }` |
| `entity.upsert` | `kind`, `entity` (must include `id` slug except profile) | `{ "id": "..." }` |
| `entity.delete` | `kind`, `id` | `{ "deleted": true }` |
| `link.list` | optional `entity_id` | `{ "items": [{ "from_id", "to_id", "rel" }] }` |
| `link.upsert` | `from_id`, `to_id`, optional `rel` | `{ "ok": true }` |
| `link.delete` | `from_id`, `to_id`, optional `rel` | `{ "deleted": n }` |

Profile uses `kind: "profile"` and fixed `id: "profile"`. Bullets include `entity_id`, `position`, `text`.

### Job / selection / score / pack / render

| Command | Params | Result |
|---|---|---|
| `job.upsert` | `job` object (`id`, `jd_text`, …) | `{ "id": "..." }` |
| `job.get` | `id` | job object |
| `job.list` | _(none)_ | `{ "items": [...] }` |
| `selection.list` | _(none)_ | `{ "items": [...] }` |
| `score` | `job_id` | `ScoreResult` ([scoring.md](scoring.md)) |
| `pack` | `job_id` (optional when `general: true`), optional `general` (bool), optional `page_target`, optional `selection_id` to overwrite | pack result (below) |
| `selection.get` | `id` | selection object (includes `presentation`) |
| `selection.patch` | `id`, `include` / `exclude` lists | updated selection (inclusion only) |
| `resume.edit` | `selection_id`, `target`, `scope` (`once` \| `library`), optional `text` / `value`, optional `field` | `{ "selection", "scope", "target" }` — then call `render` to recompile |
| `render` | `selection_id`, optional `out_dir` (default `output`); layout settings from DB | `{ "render_id", "pdf_path", "page_count", "pdf_bytes", "document_map", "document_map_path" }` |

`pack` always re-scores (`scored: true`). When `--general` / `general: true` is used, `score_general` assigns every non-excluded bullet, entity, and skill a uniform `0.5` score (no JD matching), so the packer selects items in alphabetical ID tie-break order — treat `selection/job/general` as a starter draft to curate with `selection.patch` or `resume.edit`. Default `selection_id` when `selection_id` is omitted: `selection/{job_id}` (or `selection/job/general` when `--general` / `general: true` creates `job/general`). Pack preserves existing `presentation` on the selection when overwriting.

`pdf_bytes` is the PDF size in bytes (not base64 content). Sugar `--out` maps to `out_dir`.

### `resume.edit` details

| `scope` | Effect |
|---|---|
| `once` | Write into selection `presentation` (text override, skill heading, labels, hide). Library unchanged. |
| `library` | Upsert the underlying bullet/skill/entity from `text`; clear any conflicting one-time text override for that `target`. |

`target` is a stable ref: bullet id (`experience/x:0`), skill id, entity id, or presentation key (`labels.show_project_type`, `section_order`).

`field` (optional): `text` (default for bullets), `name` (skills/entities), `skill_category` (resume heading for a skill), `show_project_type`, `section_order`, `hidden`.

`document_map` is an ordered list of `{ id, kind, section, text }` for UI click/outline without parsing the PDF. Also written next to the PDF as `*.map.json`.

## Result shapes (normative sketches)

Entity and job objects mirror [schema.md](schema.md) field names in snake_case JSON.

`ScoreResult` — see scoring spec.

Pack result:

```json
{
  "selection_id": "selection/job/demo-data-engineer",
  "included": {
    "section_order": ["education", "skills", "experience", "projects", "publications", "classes", "certifications", "awards"],
    "entities": ["education/cascade-bs", "experience/northwind"],
    "bullets": ["experience/northwind:0", "experience/northwind:1"],
    "skills": ["skills/languages/python"]
  },
  "used_units": 72.0,
  "budget_units": 100.0,
  "dropped": [{ "id": "experience/x:9", "reason": "over_budget" }],
  "calibration_version": "2026-11-24-layout-presets",
  "scored": true
}
```

Entity/job JSON uses friendly names (`keywords`, `tags`, `links`) — not the SQL `*_json` column names.

## Versioning

- Additive fields: OK within same `schema_version` if clients ignore unknowns.
- Breaking command/param/result changes: bump `schema_version`.
- `schema_version` started at `0` and bumped to `1` alongside schema 5 (`class`, `publication`, `notes`, `exclude`, `link.*`, `site.export`).

## Automation loop (Phase 3)

Minimal agent/script recipe — same commands as the demo seed path:

1. **Update library** — `entity.upsert` / `entity.delete` / `link.upsert` (timestamps optional; omit `created_at` / `updated_at`)
2. **Upsert job** — `job.upsert` with `jd_text` (and optional title/company), or use `general: true`
3. **Pack** — `pack` with `job_id` (or sugar `ablebase pack --job <id>` / `--general`) → writes `selection/{job_id}`
4. **Tweak (optional)** — `selection.patch` include/exclude, or `resume.edit` (`once` \| `library`)
5. **Render** — `render` with `selection_id` → `pdf_path`, `page_count`, `document_map` / `*.map.json`
6. **Publish (optional)** — `site.export` / `ablebase export-site --out <site-root>`

**Layout / file kind (v1):** only the built-in `default` Typst layout (with DB `render` presets for paper size, spacing density, font preset, and accent color) and **PDF**. Extra layouts/kinds are deferred.

**Verify:** `fixtures/demo/seed.jsonl` → pack → render (`crates/ablebase-cli/tests/render_smoke.rs`); update-then-rebuild in `crates/ablebase-cli/tests/automation_loop.rs`; classes/publications in `crates/ablebase-cli/tests/class_publication_smoke.rs`.

## Human sugar (outside JSON envelope)

| Subcommand | Notes |
|---|---|
| `score` / `pack` / `render` | Thin wrappers; print response envelope to stdout |
| `edit --selection … --target … --scope once\|library [--text …] [--field …] [--render]` | Wrapper for `resume.edit`; `--render` recompiles PDF |
| `export-site --out …` | Writes public graph JSON (`src/data/ablebase.json` when `--out` is a site repo root) and optional resume PDFs |

## Non-goals (v1 JSON surface)

- MCP
- Streaming / multi-request sessions
- JSON Resume import as a named command
- `params.db` inside JSON (use global `--db` for now)
