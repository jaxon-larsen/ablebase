# SQLite Schema

## Storage in version 9

The migration in [009_entries.sql](../crates/ablebase-core/migrations/009_entries.sql) replaces the individual evidence tables shown in the version 8 reference below. `entry` stores each record once, with its preset, JSON data, additional fields and separate public description. The typed interfaces project built-in presets from these records. `entity_link` treats links as undirected and stores one canonical row per unordered `{from_id, to_id}` pair (skill/tool ID first when present, otherwise lexicographically smaller ID first). `bullet.position` controls order. New bullets use `parent:uuid` IDs. `identity_registry` tracks original aliases and retired identities. `builder_state` stores presets, reports, draft history and export records.

See [builder operations and migration](builder.md). The CLI envelope and library archive both use version 2, independently of the SQLite schema.

## Version 8 reference

Single SQLite file (`library.db`) storing library evidence, revision snapshots, settings, jobs, selections, and render records. Primary keys are stable string slugs (e.g. `experience/acme-intern`). Ablebase initializes or upgrades supported libraries to schema version 9 and uses WAL mode and `busy_timeout`.

## Conventions

- **Primary keys:** globally unique `TEXT` slugs.
- **Visibility** is independent for resumes and the portfolio. `exclude` removes evidence from resume scoring and selection. `exclude_from_portfolio` removes evidence from normal portfolio export. A hidden parent also hides its bullets from that output. Existing saved drafts can be edited through **Choose evidence**. Upgrading an older library copies `exclude` into the new portfolio field once.
- **Timestamps:** ISO-8601 UTC text (`created_at`, `updated_at`); omitted on API upserts are auto-populated.
- **API vs SQL fields:** CLI/API JSON uses friendly field names (`keywords`, `tags`, `links`, `coauthors`) rather than SQL `*_json` column names.

## Core Tables

### `meta` & Settings

```sql
CREATE TABLE meta (
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL
);
-- schema_version = '8'; optional key 'library_settings' holds serialized LibrarySettings JSON.
```

### `profile` (singleton)

```sql
CREATE TABLE profile (
  id         TEXT PRIMARY KEY CHECK (id = 'profile'),
  full_name  TEXT NOT NULL,
  headline   TEXT,
  email      TEXT,
  phone      TEXT,
  location   TEXT,
  links_json TEXT NOT NULL DEFAULT '{}',
  summary    TEXT,
  updated_at TEXT NOT NULL
);
```

### Evidence Tables

Evidence entities share `keywords_json`, `tags_json`, `exclude`, `exclude_from_portfolio`, optional `notes`, `sort_hint`, `created_at`, and `updated_at`.

```sql
CREATE TABLE experience (
  id              TEXT PRIMARY KEY,  -- experience/...
  title           TEXT NOT NULL,
  organization    TEXT NOT NULL,
  location        TEXT,
  start_date      TEXT,              -- YYYY-MM or YYYY
  end_date        TEXT,              -- YYYY-MM, YYYY, or 'present'
  employment_type TEXT,              -- internship, full-time, part-time, ...
  notes           TEXT,
  keywords_json   TEXT NOT NULL DEFAULT '[]',
  tags_json       TEXT NOT NULL DEFAULT '[]',
  exclude         INTEGER NOT NULL DEFAULT 0,
  exclude_from_portfolio INTEGER NOT NULL DEFAULT 0,
  sort_hint       INTEGER NOT NULL DEFAULT 0,
  created_at      TEXT NOT NULL,
  updated_at      TEXT NOT NULL
);

CREATE TABLE education (
  id             TEXT PRIMARY KEY,   -- education/...
  institution    TEXT NOT NULL,
  location       TEXT,
  degree         TEXT,
  minor          TEXT,
  gpa            TEXT,
  graduation     TEXT,
  status         TEXT,
  notes          TEXT,
  keywords_json  TEXT NOT NULL DEFAULT '[]',
  tags_json      TEXT NOT NULL DEFAULT '[]',
  exclude        INTEGER NOT NULL DEFAULT 0,
  exclude_from_portfolio INTEGER NOT NULL DEFAULT 0,
  sort_hint      INTEGER NOT NULL DEFAULT 0,
  created_at     TEXT NOT NULL,
  updated_at     TEXT NOT NULL
);

CREATE TABLE project (
  id             TEXT PRIMARY KEY,   -- projects/...
  name           TEXT NOT NULL,
  project_type   TEXT,               -- personal, academic, professional
  status         TEXT,
  date           TEXT,
  url            TEXT,
  github         TEXT,
  notes          TEXT,
  keywords_json  TEXT NOT NULL DEFAULT '[]',
  tags_json      TEXT NOT NULL DEFAULT '[]',
  exclude        INTEGER NOT NULL DEFAULT 0,
  exclude_from_portfolio INTEGER NOT NULL DEFAULT 0,
  sort_hint      INTEGER NOT NULL DEFAULT 0,
  created_at     TEXT NOT NULL,
  updated_at     TEXT NOT NULL
);

CREATE TABLE skill (
  id             TEXT PRIMARY KEY,   -- skills/... or tools/...
  name           TEXT NOT NULL,
  category       TEXT,               -- languages, devops, databases, ...
  skill_kind     TEXT NOT NULL DEFAULT 'skill',  -- skill | tool
  years          REAL,
  started        TEXT,
  notes          TEXT,
  keywords_json  TEXT NOT NULL DEFAULT '[]',
  tags_json      TEXT NOT NULL DEFAULT '[]',
  aliases_json   TEXT NOT NULL DEFAULT '[]',     -- extra JD spellings (API: aliases)
  case_sensitive INTEGER NOT NULL DEFAULT 0,     -- name + aliases match exact case only
  needs_context_json TEXT NOT NULL DEFAULT '[]', -- neighbor words required near a hit (API: needs_context)
  exclude        INTEGER NOT NULL DEFAULT 0,
  exclude_from_portfolio INTEGER NOT NULL DEFAULT 0,
  sort_hint      INTEGER NOT NULL DEFAULT 0,
  created_at     TEXT NOT NULL,
  updated_at     TEXT NOT NULL
);

CREATE TABLE award (
  id             TEXT PRIMARY KEY,   -- awards/...
  name           TEXT NOT NULL,
  issuer         TEXT,
  date           TEXT,
  notes          TEXT,
  keywords_json  TEXT NOT NULL DEFAULT '[]',
  tags_json      TEXT NOT NULL DEFAULT '[]',
  exclude        INTEGER NOT NULL DEFAULT 0,
  exclude_from_portfolio INTEGER NOT NULL DEFAULT 0,
  sort_hint      INTEGER NOT NULL DEFAULT 0,
  created_at     TEXT NOT NULL,
  updated_at     TEXT NOT NULL
);

CREATE TABLE certification (
  id             TEXT PRIMARY KEY,   -- certifications/...
  name           TEXT NOT NULL,
  issuer         TEXT,
  date           TEXT,
  expires        TEXT,
  credential_id  TEXT,
  url            TEXT,
  notes          TEXT,
  keywords_json  TEXT NOT NULL DEFAULT '[]',
  tags_json      TEXT NOT NULL DEFAULT '[]',
  exclude        INTEGER NOT NULL DEFAULT 0,
  exclude_from_portfolio INTEGER NOT NULL DEFAULT 0,
  sort_hint      INTEGER NOT NULL DEFAULT 0,
  created_at     TEXT NOT NULL,
  updated_at     TEXT NOT NULL
);

CREATE TABLE class (
  id             TEXT PRIMARY KEY,   -- classes/...
  code           TEXT NOT NULL,
  name           TEXT NOT NULL,
  semester       TEXT,
  institution    TEXT,
  notes          TEXT,
  keywords_json  TEXT NOT NULL DEFAULT '[]',
  tags_json      TEXT NOT NULL DEFAULT '[]',
  exclude        INTEGER NOT NULL DEFAULT 0,
  exclude_from_portfolio INTEGER NOT NULL DEFAULT 0,
  sort_hint      INTEGER NOT NULL DEFAULT 0,
  created_at     TEXT NOT NULL,
  updated_at     TEXT NOT NULL
);

CREATE TABLE publication (
  id             TEXT PRIMARY KEY,   -- publications/...
  title          TEXT NOT NULL,
  pub_type       TEXT,
  venue          TEXT,
  date           TEXT,
  url            TEXT,
  coauthors_json TEXT NOT NULL DEFAULT '[]',
  notes          TEXT,
  keywords_json  TEXT NOT NULL DEFAULT '[]',
  tags_json      TEXT NOT NULL DEFAULT '[]',
  exclude        INTEGER NOT NULL DEFAULT 0,
  exclude_from_portfolio INTEGER NOT NULL DEFAULT 0,
  sort_hint      INTEGER NOT NULL DEFAULT 0,
  created_at     TEXT NOT NULL,
  updated_at     TEXT NOT NULL
);
```

### `bullet` & `entity_link`

```sql
CREATE TABLE bullet (
  id           TEXT PRIMARY KEY,     -- entity_id:position or slug
  entity_id    TEXT NOT NULL,
  entity_kind  TEXT NOT NULL,        -- experience | project | education | award | certification | class | publication
  position     INTEGER NOT NULL,     -- 0-based order
  text         TEXT NOT NULL,
  exclude      INTEGER NOT NULL DEFAULT 0,
  exclude_from_portfolio INTEGER NOT NULL DEFAULT 0,
  UNIQUE (entity_id, position)
);
CREATE INDEX idx_bullet_entity ON bullet(entity_id);

CREATE TABLE entity_link (
  from_id   TEXT NOT NULL,
  to_id     TEXT NOT NULL,
  rel       TEXT NOT NULL DEFAULT 'related',
  PRIMARY KEY (from_id, to_id, rel)
);
-- Undirected at runtime: writes store at most one row per unordered {from_id, to_id} pair
-- (skills/... or tools/... as from_id when one side is a skill/tool; otherwise smaller id first).
```

### Jobs, Selections, & Renders

```sql
CREATE TABLE job (
  id           TEXT PRIMARY KEY,
  title        TEXT,
  company      TEXT,
  source_url   TEXT,
  jd_text      TEXT NOT NULL DEFAULT '',
  mode         TEXT NOT NULL DEFAULT 'job',  -- job | general
  created_at   TEXT NOT NULL,
  updated_at   TEXT NOT NULL
);

CREATE TABLE selection (
  id                TEXT PRIMARY KEY,
  job_id            TEXT NOT NULL REFERENCES job(id) ON DELETE CASCADE,
  label             TEXT,
  page_target       REAL NOT NULL DEFAULT 1.0,
  included_json     TEXT NOT NULL DEFAULT '{}',
  score_snapshot    TEXT,
  presentation_json TEXT NOT NULL DEFAULT '{}', -- density, file_kind, enforce_rules, section_order, bullet_order, entity_order, skill_categories, text, hidden, pinned_*, fields
  confirmed_skills_json TEXT,                   -- skill ids confirmed for this build (API: confirmed_skills); NULL for general / pre-confirmation selections
  created_at        TEXT NOT NULL,
  updated_at        TEXT NOT NULL
);
CREATE INDEX idx_selection_job ON selection(job_id);

CREATE TABLE render (
  id            TEXT PRIMARY KEY,
  selection_id  TEXT NOT NULL REFERENCES selection(id) ON DELETE CASCADE,
  template_id   TEXT NOT NULL DEFAULT 'default',
  pdf_path      TEXT,
  page_count    INTEGER,
  typst_hash    TEXT,
  created_at    TEXT NOT NULL
);
CREATE INDEX idx_render_selection ON render(selection_id);

CREATE TABLE library_revision (
  id          INTEGER PRIMARY KEY AUTOINCREMENT,
  action      TEXT NOT NULL,         -- upsert | delete | resume_edit_library | replace_import | revert
  target_kind TEXT NOT NULL,
  target_id   TEXT NOT NULL,
  field       TEXT,
  old_value   TEXT,
  new_value   TEXT,
  source      TEXT NOT NULL DEFAULT 'api',
  created_at  TEXT NOT NULL
);
CREATE INDEX idx_library_revision_target ON library_revision(target_id);
```

### `PresentationOverrides` (`presentation_json`)

```json
{
  "density": "standard",
  "file_kind": "pdf",
  "section_order": ["education", "skills", "experience", "projects", "publications", "classes", "certifications", "awards"],
  "bullet_order": ["experience/northwind:2"],
  "entity_order": ["projects/ablebase", "skills/languages/python"],
  "skill_categories": { "skills/ai-ml/machine-learning": "Other" },
  "text": { "experience/northwind:2": "One-time bullet wording" },
  "hidden": ["projects/ablebase:0"],
  "pinned_bullets": ["experience/northwind:2"],
  "pinned_entities": ["classes/cs1420"],
  "fields": { "education/bs/graduation": "Dec 2028" },
  "labels": { "show_project_type": false }
}
```

## Zip Interchange

`library.export` / `library.import` read and write zip archives (`format_version: 1`, manifest `ablebase-library.json`) containing all library entities, `bullets`, `links`, optional `settings`, and optional `jobs` + `selections`. Archives carry both visibility flags. Older archives that contain only `exclude` use it for both flags on newly restored records. Imports parse the manifest before writing and apply changes atomically in a SQLite transaction. `merge` upserts by slug. `replace` clears and repopulates the library and preserves the archived update dates for jobs and selections when present.
