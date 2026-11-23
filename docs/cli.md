# JSON CLI Contract v0

Primary automation surface for Skillsbase. Human subcommands are thin sugar over the same core API. `schema_version` is required on every request and response.

## Invocation

```text
skillsbase json < request.json > response.json
# or:  echo '...' | skillsbase json
```

Optional sugar (same handlers):

```text
skillsbase score --job <id>
skillsbase pack --job <id> [--pages 1]
skillsbase render --selection <id>
skillsbase library export --out library.zip
```

When JSON mode is active (subcommand `json`, or stdin is a JSON envelope): **stdout is only the response envelope**. Diagnostics go to stderr.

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
| `library.export` | `path` (zip out) | `{ "path": "..." }` |
| `library.import` | `path`, `mode`: `merge` \| `replace` | `{ "upserted": n }` |

### Entity CRUD (subset)

Kinds: `experience`, `education`, `project`, `skill`, `award`, `bullet`, `profile`.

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
| `score` | `job_id` | `ScoreResult` ([scoring.md](scoring.md)) |
| `pack` | `job_id`, optional `page_target`, optional `selection_id` to overwrite | `{ "selection_id", "included", ... }` |
| `selection.get` | `id` | selection object |
| `selection.patch` | `id`, `include` / `exclude` lists | updated selection |
| `render` | `selection_id`, optional `template_id` | `{ "render_id", "pdf_path", "page_count" }` |

`pack` runs score if no fresh snapshot is requested otherwise; v0 may always re-score inside pack for simplicity (document in result: `scored: true`).

## Result shapes (normative sketches)

Entity and job objects mirror [schema.md](schema.md) field names in snake_case JSON.

`ScoreResult` — see scoring spec.

`included` (from pack):

```json
{
  "section_order": ["education", "experience", "projects", "skills"],
  "entities": ["education/demo-bs", "experience/demo-intern"],
  "bullets": ["experience/demo-intern:0", "experience/demo-intern:1"],
  "skills": ["skills/languages/python"]
}
```

## Versioning

- Additive fields: OK within same `schema_version` if clients ignore unknowns.
- Breaking command/param/result changes: bump `schema_version`.
- v0 is unstable until first tagged release; still require the field so tooling can fail loud.

## Human sugar (outside JSON envelope)

| Subcommand | Notes |
|---|---|
| `score` / `pack` / `render` | Thin wrappers over the same handlers |
| `migrate-legacy --from <path>` | One-shot YAML → SQLite; not a JSON `command` (local cutover only) |

## Non-goals (v0 JSON surface)

- MCP
- Streaming / multi-request sessions
- JSON Resume import as a named command
- Exposing migrator as a versioned JSON `command` (CLI sugar is enough)
