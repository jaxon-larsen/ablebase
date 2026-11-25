# SQLite Schema Sketch (V1)

Single SQLite file as source of truth: library + jobs + selections + renders. Primary keys are **stable string slugs** (paths like `experience/acme-intern`).

## Conventions

| Rule | Detail |
|---|---|
| PK | `TEXT` slug, unique globally across entity kinds |
| Soft flags | `exclude` INTEGER 0/1 — never invent; user may hide from packer |
| Timestamps | ISO-8601 UTC text (`created_at`, `updated_at`) |
| JSON columns | Only for open lists that stay small (keywords, links, contact URLs) — prefer child tables when queried |
| Schema | `001_init.sql` initializes SQLite at `meta.schema_version = '5'` |
| WAL | Enable when desktop + CLI share the file; `busy_timeout` set |

Domain V1 entities: **Profile**, **Experience**, **Education**, **Projects**, **Skills**, **Awards**, **Certifications**, **Classes**, **Publications**.

## Meta

```sql
CREATE TABLE meta (
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL
);
-- Schema initializes directly at schema_version = '5'.
```

## Profile (singleton)

```sql
CREATE TABLE profile (
  id           TEXT PRIMARY KEY CHECK (id = 'profile'),
  full_name    TEXT NOT NULL,
  headline     TEXT,
  email        TEXT,
  phone        TEXT,
  location     TEXT,
  links_json   TEXT NOT NULL DEFAULT '{}',  -- {github, linkedin, website, ...}
  summary      TEXT,
  updated_at   TEXT NOT NULL
);
```

## Shared entity columns

Experience, education, projects, skills, awards, certifications, classes, and publications share:

- `id TEXT PRIMARY KEY` — slug
- `name` / role title fields (kind-specific)
- `keywords_json TEXT` — JSON array of strings
- `tags_json TEXT` — JSON array (editorial; not required for scoring)
- `exclude INTEGER NOT NULL DEFAULT 0` — hide from both **resume scoring/packing** and **site export** (unless `--include-excluded` is passed)
- optional `notes TEXT` — prose for wiki/export (and keyword matching); not resume bullets (schema 5+)
- `created_at`, `updated_at`

### Experience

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
  sort_hint       INTEGER NOT NULL DEFAULT 0,
  created_at      TEXT NOT NULL,
  updated_at      TEXT NOT NULL
);
```

### Education

```sql
CREATE TABLE education (
  id             TEXT PRIMARY KEY,  -- education/...
  institution    TEXT NOT NULL,
  location       TEXT,
  degree         TEXT,
  minor          TEXT,
  gpa            TEXT,
  graduation     TEXT,              -- expected or conferred year/month
  status         TEXT,              -- in-progress, conferred, ...
  notes          TEXT,
  keywords_json  TEXT NOT NULL DEFAULT '[]',
  tags_json      TEXT NOT NULL DEFAULT '[]',
  exclude        INTEGER NOT NULL DEFAULT 0,
  sort_hint      INTEGER NOT NULL DEFAULT 0,
  created_at     TEXT NOT NULL,
  updated_at     TEXT NOT NULL
);
```

### Projects

```sql
CREATE TABLE project (
  id             TEXT PRIMARY KEY,  -- projects/...
  name           TEXT NOT NULL,
  project_type   TEXT,              -- personal, academic, professional
  status         TEXT,
  date           TEXT,
  url            TEXT,
  github         TEXT,
  notes          TEXT,
  keywords_json  TEXT NOT NULL DEFAULT '[]',
  tags_json      TEXT NOT NULL DEFAULT '[]',
  exclude        INTEGER NOT NULL DEFAULT 0,
  sort_hint      INTEGER NOT NULL DEFAULT 0,
  created_at     TEXT NOT NULL,
  updated_at     TEXT NOT NULL
);
```

### Skills (tools merged)

Skills and tools share the `skill` table with optional `category` and `skill_kind` (`skill` | `tool`).

```sql
CREATE TABLE skill (
  id             TEXT PRIMARY KEY,  -- skills/... or migrated tools/...
  name           TEXT NOT NULL,
  category       TEXT,              -- languages, devops, databases, ...
  skill_kind     TEXT NOT NULL DEFAULT 'skill',  -- skill | tool
  years          REAL,
  started        TEXT,
  notes          TEXT,
  keywords_json  TEXT NOT NULL DEFAULT '[]',
  tags_json      TEXT NOT NULL DEFAULT '[]',
  exclude        INTEGER NOT NULL DEFAULT 0,
  sort_hint      INTEGER NOT NULL DEFAULT 0,
  created_at     TEXT NOT NULL,
  updated_at     TEXT NOT NULL
);
```

### Awards

Honors, competitions, and scholarships (`awards/*`), with optional `issuer`.

```sql
CREATE TABLE award (
  id             TEXT PRIMARY KEY,  -- awards/...
  name           TEXT NOT NULL,
  issuer         TEXT,
  date           TEXT,
  notes          TEXT,
  keywords_json  TEXT NOT NULL DEFAULT '[]',
  tags_json      TEXT NOT NULL DEFAULT '[]',
  exclude        INTEGER NOT NULL DEFAULT 0,
  sort_hint      INTEGER NOT NULL DEFAULT 0,
  created_at     TEXT NOT NULL,
  updated_at     TEXT NOT NULL
);
```

### Certifications

Own category — not awards. Slugs `certifications/...`.

```sql
CREATE TABLE certification (
  id             TEXT PRIMARY KEY,  -- certifications/...
  name           TEXT NOT NULL,
  issuer         TEXT,
  date           TEXT,              -- earned / issued
  expires        TEXT,              -- optional
  credential_id  TEXT,              -- optional exam/credential number
  url            TEXT,              -- verification / badge URL
  notes          TEXT,
  keywords_json  TEXT NOT NULL DEFAULT '[]',
  tags_json      TEXT NOT NULL DEFAULT '[]',
  exclude        INTEGER NOT NULL DEFAULT 0,
  sort_hint      INTEGER NOT NULL DEFAULT 0,
  created_at     TEXT NOT NULL,
  updated_at     TEXT NOT NULL
);
```

### Classes

```sql
CREATE TABLE class (
  id             TEXT PRIMARY KEY,  -- classes/...
  code           TEXT NOT NULL,
  name           TEXT NOT NULL,
  semester       TEXT,
  institution    TEXT,
  notes          TEXT,
  keywords_json  TEXT NOT NULL DEFAULT '[]',
  tags_json      TEXT NOT NULL DEFAULT '[]',
  exclude        INTEGER NOT NULL DEFAULT 0,
  sort_hint      INTEGER NOT NULL DEFAULT 0,
  created_at     TEXT NOT NULL,
  updated_at     TEXT NOT NULL
);
```

### Publications

```sql
CREATE TABLE publication (
  id             TEXT PRIMARY KEY,  -- publications/...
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
  sort_hint      INTEGER NOT NULL DEFAULT 0,
  created_at     TEXT NOT NULL,
  updated_at     TEXT NOT NULL
);
```

## Bullets

```sql
CREATE TABLE bullet (
  id           TEXT PRIMARY KEY,     -- stable slug or entity_id + index key
  entity_id    TEXT NOT NULL,        -- experience|project|education|award|certification|publication
  entity_kind  TEXT NOT NULL,        -- experience | project | education | award | certification | publication
  position     INTEGER NOT NULL,     -- 0-based order within entity
  text         TEXT NOT NULL,
  exclude      INTEGER NOT NULL DEFAULT 0,
  UNIQUE (entity_id, position)
);
CREATE INDEX idx_bullet_entity ON bullet(entity_id);
```

Scoring refs use `entity_id:position`.

## Entity links

Directed links between library entities (experience → skills, project → skills, …).

```sql
CREATE TABLE entity_link (
  from_id   TEXT NOT NULL,
  to_id     TEXT NOT NULL,
  rel       TEXT NOT NULL DEFAULT 'related',  -- related | skill | ...
  PRIMARY KEY (from_id, to_id, rel)
);
```

## Jobs / selections / renders

```sql
CREATE TABLE job (
  id           TEXT PRIMARY KEY,     -- job slug
  title        TEXT,
  company      TEXT,
  source_url   TEXT,
  jd_text      TEXT NOT NULL DEFAULT '',
  mode         TEXT NOT NULL DEFAULT 'job',  -- job | general
  created_at   TEXT NOT NULL,
  updated_at   TEXT NOT NULL
);

CREATE TABLE selection (
  id              TEXT PRIMARY KEY,
  job_id          TEXT NOT NULL REFERENCES job(id) ON DELETE CASCADE,
  label           TEXT,
  page_target     REAL NOT NULL DEFAULT 1.0,
  -- frozen packer output
  included_json   TEXT NOT NULL DEFAULT '{}',
  -- { entities: [...], bullets: [...], skills: [...], section_order: [...] }
  score_snapshot  TEXT,              -- optional JSON ScoreResult for audit
  -- one-resume presentation overrides (resume.edit scope=once); see PresentationOverrides
  presentation_json TEXT NOT NULL DEFAULT '{}',
  created_at      TEXT NOT NULL,
  updated_at      TEXT NOT NULL
);
CREATE INDEX idx_selection_job ON selection(job_id);

CREATE TABLE render (
  id            TEXT PRIMARY KEY,
  selection_id  TEXT NOT NULL REFERENCES selection(id) ON DELETE CASCADE,
  template_id   TEXT NOT NULL DEFAULT 'default',
  pdf_path      TEXT,                -- under app data dir
  page_count    INTEGER,
  typst_hash    TEXT,                -- input fingerprint for reproducibility
  created_at    TEXT NOT NULL
);
CREATE INDEX idx_render_selection ON render(selection_id);
```

## Interchange note

JSON zip export (`format_version: 1`, manifest `ablebase-library.json`) mirrors library tables including `entity_link` and `settings`; optional `include_jobs` adds jobs/selections. Import upserts by slug (`merge` | `replace`). On `replace`, tables are cleared then re-imported from the zip atomically. JSON Resume ingress is deferred.

## API JSON vs SQL columns

CLI/API entity objects use friendly field names (`keywords`, `tags`, `links`) while SQLite stores `keywords_json` / `tags_json` / `links_json`. Prefer the friendly names in docs and fixtures.

### PresentationOverrides (`presentation_json`)

```json
{
  "section_order": ["education", "skills", "experience", "projects", "publications", "classes", "certifications", "awards"],
  "skill_categories": { "skills/ai-ml/machine-learning": "Other" },
  "text": { "experience/northwind:2": "One-time bullet wording" },
  "hidden": ["projects/ablebase:0"],
  "labels": { "show_project_type": false }
}
```

Resolve order for display: selection override → library `settings` (`meta` key `'library_settings'`) → built-in defaults → library text.

## Surface coverage (schema 5+)

| Kind / field | Library API | Desktop UI | Resume score/pack/render | Site export |
|---|---|---|---|---|
| Experience…certification | yes | yes | yes | yes (`!exclude`) |
| Class / publication | yes | yes | yes | yes (`!exclude`) |
| `notes` / `exclude` | yes | yes | `exclude` filters | yes (`exclude` filters unless `--include-excluded`) |
| `settings` (`meta`) | yes (`settings.*`) | yes (**Settings** tab) | yes (via library defaults) | n/a |

## Out of schema (V1)

- Free-text `bounds.strict`
- Multi-user / cloud sync
- Arbitrary user-authored Typst templates inside SQLite
