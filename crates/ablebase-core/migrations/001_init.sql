-- Skillsbase schema v1 — see docs/schema.md

CREATE TABLE meta (
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL
);

INSERT INTO meta (key, value) VALUES ('schema_version', '1');

CREATE TABLE profile (
  id           TEXT PRIMARY KEY CHECK (id = 'profile'),
  full_name    TEXT NOT NULL,
  headline     TEXT,
  email        TEXT,
  phone        TEXT,
  location     TEXT,
  links_json   TEXT NOT NULL DEFAULT '{}',
  summary      TEXT,
  updated_at   TEXT NOT NULL
);

CREATE TABLE experience (
  id              TEXT PRIMARY KEY,
  title           TEXT NOT NULL,
  organization    TEXT NOT NULL,
  location        TEXT,
  start_date      TEXT,
  end_date        TEXT,
  employment_type TEXT,
  keywords_json   TEXT NOT NULL DEFAULT '[]',
  tags_json       TEXT NOT NULL DEFAULT '[]',
  exclude         INTEGER NOT NULL DEFAULT 0,
  sort_hint       INTEGER NOT NULL DEFAULT 0,
  created_at      TEXT NOT NULL,
  updated_at      TEXT NOT NULL
);

CREATE TABLE education (
  id             TEXT PRIMARY KEY,
  institution    TEXT NOT NULL,
  location       TEXT,
  degree         TEXT,
  minor          TEXT,
  gpa            TEXT,
  graduation     TEXT,
  status         TEXT,
  keywords_json  TEXT NOT NULL DEFAULT '[]',
  tags_json      TEXT NOT NULL DEFAULT '[]',
  exclude        INTEGER NOT NULL DEFAULT 0,
  sort_hint      INTEGER NOT NULL DEFAULT 0,
  created_at     TEXT NOT NULL,
  updated_at     TEXT NOT NULL
);

CREATE TABLE project (
  id             TEXT PRIMARY KEY,
  name           TEXT NOT NULL,
  project_type   TEXT,
  status         TEXT,
  date           TEXT,
  url            TEXT,
  github         TEXT,
  keywords_json  TEXT NOT NULL DEFAULT '[]',
  tags_json      TEXT NOT NULL DEFAULT '[]',
  exclude        INTEGER NOT NULL DEFAULT 0,
  sort_hint      INTEGER NOT NULL DEFAULT 0,
  created_at     TEXT NOT NULL,
  updated_at     TEXT NOT NULL
);

CREATE TABLE skill (
  id             TEXT PRIMARY KEY,
  name           TEXT NOT NULL,
  category       TEXT,
  skill_kind     TEXT NOT NULL DEFAULT 'skill',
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

CREATE TABLE award (
  id             TEXT PRIMARY KEY,
  name           TEXT NOT NULL,
  issuer         TEXT,
  date           TEXT,
  keywords_json  TEXT NOT NULL DEFAULT '[]',
  tags_json      TEXT NOT NULL DEFAULT '[]',
  exclude        INTEGER NOT NULL DEFAULT 0,
  sort_hint      INTEGER NOT NULL DEFAULT 0,
  created_at     TEXT NOT NULL,
  updated_at     TEXT NOT NULL
);

CREATE TABLE bullet (
  id           TEXT PRIMARY KEY,
  entity_id    TEXT NOT NULL,
  entity_kind  TEXT NOT NULL,
  position     INTEGER NOT NULL,
  text         TEXT NOT NULL,
  exclude      INTEGER NOT NULL DEFAULT 0,
  UNIQUE (entity_id, position)
);

CREATE INDEX idx_bullet_entity ON bullet(entity_id);

CREATE TABLE entity_link (
  from_id   TEXT NOT NULL,
  to_id     TEXT NOT NULL,
  rel       TEXT NOT NULL DEFAULT 'related',
  PRIMARY KEY (from_id, to_id, rel)
);

CREATE TABLE job (
  id           TEXT PRIMARY KEY,
  title        TEXT,
  company      TEXT,
  source_url   TEXT,
  jd_text      TEXT NOT NULL DEFAULT '',
  mode         TEXT NOT NULL DEFAULT 'job',
  created_at   TEXT NOT NULL,
  updated_at   TEXT NOT NULL
);

CREATE TABLE selection (
  id              TEXT PRIMARY KEY,
  job_id          TEXT NOT NULL REFERENCES job(id) ON DELETE CASCADE,
  label           TEXT,
  page_target     REAL NOT NULL DEFAULT 1.0,
  included_json   TEXT NOT NULL DEFAULT '{}',
  score_snapshot  TEXT,
  created_at      TEXT NOT NULL,
  updated_at      TEXT NOT NULL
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
