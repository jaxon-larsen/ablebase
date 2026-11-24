# JSON CLI Contract v0

Thin dogfood / automation shell over the core engine — **not** a product focus. Keep it minimal but usable. Human subcommands are thin sugar over the same API. `schema_version` is required on every request and response.

## Invocation

```text
skillsbase json < request.json > response.json
# or:  echo '...' | skillsbase json
```

Optional sugar (same handlers):

```text
skillsbase score --job <id>
skillsbase pack --job <id> [--pages 1] [--selection <id>]
skillsbase render --selection <id> [--out <dir>]
skillsbase migrate-legacy --from <path>
```

Global: `--db <path>` overrides the configured SQLite file.

`library.export` / `library.import` are **JSON commands only** in v0 (no `library` human subcommand yet).

When JSON mode is active (subcommand `json`): **stdout is only the response envelope**. Diagnostics go to stderr.

## Envelope

### Request

```json
{
  "schema_version": 0,
  "id": "optional-client-correlation-id",
  "command": "score",
  "params": {}
}
```

| Field | Required | Notes |
|---|---|---|
| `schema_version` | yes | Integer; v0 = `0`. Unknown major → error `unsupported_schema` |
| `id` | no | Echoed in response for clients that multiplex |
| `command` | yes | Dot or bare name from command table |
| `params` | yes | Object; may be `{}` |

### Success response

```json
{
  "schema_version": 0,
  "id": "optional-client-correlation-id",
  "ok": true,
  "result": {}
}
```

### Error response

```json
{
  "schema_version": 0,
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

## Error codes (v0)

| Code | Meaning |
|---|---|
| `unsupported_schema` | `schema_version` not supported |
| `unknown_command` | Command not in v0 table |
| `invalid_params` | Params fail validation |
| `not_found` | Slug / id missing |
| `conflict` | Duplicate slug / state conflict |
| `db_error` | SQLite failure |
| `render_error` | Typst / PDF failure |
| `pack_error` | Packer could not produce a selection |
| `internal` | Unexpected bug |

## Database location

Resolved from `skillsbase.toml` / defaults (app data dir). Optional param override: `params.db` path for advanced use; sugar flag `--db`.

## Commands (v0)

### Library

| Command | Params | Result |
|---|---|---|
| `library.export` | `path` (zip out); optional `include_jobs` (bool, default `false`) | `{ "path": "..." }` |
| `library.import` | `path`, `mode`: `merge` \| `replace` (default `merge`) | `{ "upserted": n }` |

### Entity CRUD (subset)

Kinds: `experience`, `education`, `project`, `skill`, `award`, `certification`, `bullet`, `profile`.

| Command | Params | Result |
|---|---|---|
| `entity.get` | `kind`, `id` | entity object |
| `entity.list` | `kind`, optional filters | `{ "items": [...] }` |
| `entity.upsert` | `kind`, `entity` (must include `id` slug except profile) | `{ "id": "..." }` |
| `entity.delete` | `kind`, `id` | `{ "deleted": true }` |

Profile uses `kind: "profile"` and fixed `id: "profile"`. Bullets include `entity_id`, `position`, `text`.

### Job / selection / score / pack / render

| Command | Params | Result |
|---|---|---|
| `job.upsert` | `job` object (`id`, `jd_text`, …) | `{ "id": "..." }` |
| `job.get` | `id` | job object |
| `job.list` | _(none)_ | `{ "items": [...] }` |
| `selection.list` | _(none)_ | `{ "items": [...] }` |
| `score` | `job_id` | `ScoreResult` ([scoring.md](scoring.md)) |
| `pack` | `job_id`, optional `page_target`, optional `selection_id` to overwrite | pack result (below) |
| `selection.get` | `id` | selection object (includes `presentation`) |
| `selection.patch` | `id`, `include` / `exclude` lists | updated selection (inclusion only) |
| `resume.edit` | `selection_id`, `target`, `scope` (`once` \| `library`), optional `text` / `value`, optional `field` | `{ "selection", "scope", "target" }` — then call `render` to recompile |
| `render` | `selection_id`, optional `out_dir` (default `output`); `template_id` from config | `{ "render_id", "pdf_path", "page_count", "pdf_bytes", "document_map", "document_map_path" }` |

`pack` always re-scores in v0 (`scored: true`). Default `selection_id` when omitted: `selection/{job_id}`. Pack preserves existing `presentation` on the selection when overwriting.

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
    "section_order": ["education", "experience", "projects", "skills", "certifications", "awards"],
    "entities": ["education/cascade-bs", "experience/northwind"],
    "bullets": ["experience/northwind:0", "experience/northwind:1"],
    "skills": ["skills/languages/python"]
  },
  "used_units": 72.0,
  "budget_units": 100.0,
  "dropped": [{ "id": "experience/x:9", "reason": "over_budget" }],
  "calibration_version": "2026-11-23-provisional",
  "scored": true
}
```

Entity/job JSON uses friendly names (`keywords`, `tags`, `links`) — not the SQL `*_json` column names.

## Versioning

- Additive fields: OK within same `schema_version` if clients ignore unknowns.
- Breaking command/param/result changes: bump `schema_version`.
- v0 is unstable until first tagged release; still require the field so tooling can fail loud.

## Automation loop (Phase 3)

Minimal agent/script recipe — same commands as the demo seed path:

1. **Update library** — `entity.upsert` / `entity.delete` (timestamps optional; omit `created_at` / `updated_at`)
2. **Upsert job** — `job.upsert` with `jd_text` (and optional title/company)
3. **Pack** — `pack` with `job_id` (or sugar `skillsbase pack --job <id>`) → writes `selection/{job_id}`
4. **Tweak (optional)** — `selection.patch` include/exclude, or `resume.edit` (`once` \| `library`)
5. **Render** — `render` with `selection_id` → `pdf_path`, `page_count`, `document_map` / `*.map.json`

**Layout / file kind (v0):** only the built-in `default` Typst layout and **PDF**. Config key `render.template` exists; extra layouts/kinds are deferred. Choose layout in the desktop UI later (Phase 4).

**Verify:** `fixtures/demo/seed.jsonl` → pack → render (`cli/tests/render_smoke.rs`); update-then-rebuild in `cli/tests/automation_loop.rs`.

## Human sugar (outside JSON envelope)

| Subcommand | Notes |
|---|---|
| `score` / `pack` / `render` | Thin wrappers; print response envelope to stdout |
| `edit --selection … --target … --scope once\|library [--text …] [--field …] [--render]` | Wrapper for `resume.edit`; `--render` recompiles PDF |
| `migrate-legacy --from <path>` | One-shot YAML → SQLite; not a JSON `command` (local cutover only). Accepts legacy root or `content/` dir. |

## Non-goals (v0 JSON surface)

- MCP
- Streaming / multi-request sessions
- JSON Resume import as a named command
- Exposing migrator as a versioned JSON `command` (CLI sugar is enough)
- `params.db` inside JSON (use global `--db` for now)
