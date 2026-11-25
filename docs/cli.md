# JSON & CLI Reference

Automation surface and CLI subcommands over `ablebase-core`, `ablebase-optimize`, and `ablebase-render`. Every JSON request and response requires `schema_version` (`1`).

## Invocation

```text
ablebase json [--db <path>] < request.json > response.json
```

In `json` mode, **stdout contains only the JSON response envelope**; diagnostics go to stderr.

Human subcommands wrap the same handlers:

```text
ablebase score --job <id>
ablebase pack [--job <id>] [--pages 1] [--selection <id>] [--general]
ablebase render --selection <id> [--out <dir>]
ablebase edit --selection <id> --target <ref> --scope once|library [--text <str>] [--field <name>] [--render]
ablebase export-site --out <json-or-site-root> [--include-excluded] [--resume <selection_id>=<pdf_path>]...
```

Global `--db <path>` overrides DB resolution (`--db` → `ABLEBASE_DB` → `state.json` `last_db_path` → platform app-data `library.db`; see [architecture.md](architecture.md#host-db-discovery)).

## Envelope & Error Codes

### Request / Response

```json
{ "schema_version": 1, "id": "req-1", "command": "score", "params": { "job_id": "job/acme" } }
```

Success: `{ "schema_version": 1, "id": "req-1", "ok": true, "result": {} }` (exit `0`).  
Error: `{ "schema_version": 1, "id": "req-1", "ok": false, "error": { "code": "not_found", "message": "...", "details": {} } }`.

| Code | Exit | Meaning |
|---|---|---|
| `unsupported_schema` | 2 | Unsupported `schema_version` |
| `unknown_command` | 2 | Command not recognized |
| `invalid_params` | 2 | Parameter validation failed |
| `not_found` | 3 | Missing slug or id |
| `conflict` | 1 | Slug/state conflict |
| `db_error` | 1 | SQLite error |
| `render_error` | 1 | Typst/PDF render failure |
| `pack_error` | 1 | Packer failure |
| `internal` | 1 | Unexpected internal error |

## Commands

### Library, Settings, & Site Export

| Command | Params | Result |
|---|---|---|
| `library.export` | `path` (zip out), optional `include_jobs` (bool, default `false`) | `{ "path": "..." }` |
| `library.import` | `path`, `mode` (`merge` \| `replace`, default `merge`), optional `include_settings` (bool) | `{ "upserted": n }` |
| `settings.get` | _(none)_ | current DB `LibrarySettings` |
| `settings.set` | `settings` (full `LibrarySettings` object) | updated `LibrarySettings` |
| `settings.preset` | `preset` (`"neutral"` \| `"tech-starter"`) | updated `LibrarySettings` |
| `site.export` | `out` (JSON path or site root), optional `include_excluded` (bool), optional `resumes` (`[{ selection_id, pdf_path }]`) | `{ "json_path": "...", "entity_count": n, "has_profile": bool, "pdfs": [...] }` |

### Entity & Link CRUD

Kinds: `experience`, `education`, `project`, `skill`, `award`, `certification`, `class`, `publication`, `bullet`, `profile`.

| Command | Params | Result |
|---|---|---|
| `entity.get` | `kind`, `id` | entity object |
| `entity.list` | `kind`, optional filters | `{ "items": [...] }` |
| `entity.upsert` | `kind`, `entity` (`id` fixed to `"profile"` for profile) | `{ "id": "..." }` |
| `entity.delete` | `kind`, `id` | `{ "deleted": true }` |
| `link.list` | optional `entity_id` | `{ "items": [{ "from_id", "to_id", "rel" }] }` |
| `link.upsert` | `from_id`, `to_id`, optional `rel` | `{ "ok": true }` |
| `link.delete` | `from_id`, `to_id`, optional `rel` | `{ "deleted": n }` |

Entity JSON uses [schema.md](schema.md) field names in snake_case with friendly collection names (`keywords`, `tags`, `links`, `coauthors`).

### Job / Score / Pack / Edit / Render

| Command | Params | Result |
|---|---|---|
| `job.upsert` | `job` object (`id`, `jd_text`, …) | `{ "id": "..." }` |
| `job.get` | `id` | job object |
| `job.list` | _(none)_ | `{ "items": [...] }` |
| `selection.list` | _(none)_ | `{ "items": [...] }` |
| `selection.get` | `id` | selection object (includes `presentation`) |
| `selection.patch` | `id`, `include` / `exclude` lists | updated selection (inclusion only) |
| `score` | `job_id` | `ScoreResult` ([scoring.md](scoring.md)) |
| `pack` | `job_id` (optional with `general: true`), optional `general`, `page_target`, `selection_id` | `PackResult` |
| `resume.edit` | `selection_id`, `target`, `scope` (`once` \| `library`), optional `text` / `value`, optional `field` | `{ "selection", "scope", "target" }` |
| `render` | `selection_id`, optional `out_dir` (default `output`; `--out` in CLI) | `{ "render_id", "pdf_path", "page_count", "pdf_bytes", "document_map", "document_map_path" }` |

Notes:
- `pack` always re-scores (`scored: true`), defaults `selection_id` to `selection/{job_id}` (`selection/job/general` for `general: true`), and preserves existing `presentation` when overwriting.
- `resume.edit` with `scope: "once"` updates `selection.presentation_json`; `scope: "library"` updates the evidence row and clears conflicting one-time text overrides. Valid `field` values: `text`, `name`, `skill_category`, `show_project_type`, `section_order`, `hidden`.
- `render` uses the DB `render` layout settings (`template`, `paper_size`, `density`, `font_preset`, `accent_color`), reports `pdf_bytes` as file length, and writes `*.map.json` beside the PDF.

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

<a id="automation-loop"></a>
## Automation Loop

1. Update evidence: `entity.upsert` / `entity.delete` / `link.upsert`
2. Store target JD: `job.upsert` (or pass `general: true` directly to `pack`)
3. Pack selection: `pack` → `selection/{job_id}`
4. Optional edits: `selection.patch` or `resume.edit`
5. Compile PDF & outline: `render` → `pdf_path`, `page_count`, `document_map`, `*.map.json`
6. Optional publish: `site.export` / `ablebase export-site --out <site-root>`
