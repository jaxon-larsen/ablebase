-- Add certifications as a first-class library category (docs/schema.md)

CREATE TABLE certification (
  id             TEXT PRIMARY KEY,
  name           TEXT NOT NULL,
  issuer         TEXT,
  date           TEXT,
  expires        TEXT,
  credential_id  TEXT,
  url            TEXT,
  keywords_json  TEXT NOT NULL DEFAULT '[]',
  tags_json      TEXT NOT NULL DEFAULT '[]',
  exclude        INTEGER NOT NULL DEFAULT 0,
  sort_hint      INTEGER NOT NULL DEFAULT 0,
  created_at     TEXT NOT NULL,
  updated_at     TEXT NOT NULL
);

UPDATE meta SET value = '2' WHERE key = 'schema_version';
