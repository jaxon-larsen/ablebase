ALTER TABLE skill ADD COLUMN aliases_json TEXT NOT NULL DEFAULT '[]';
ALTER TABLE skill ADD COLUMN case_sensitive INTEGER NOT NULL DEFAULT 0;
ALTER TABLE skill ADD COLUMN needs_context_json TEXT NOT NULL DEFAULT '[]';

ALTER TABLE selection ADD COLUMN confirmed_skills_json TEXT;

UPDATE meta SET value = '8' WHERE key = 'schema_version';
