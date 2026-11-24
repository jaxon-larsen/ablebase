-- Per-selection presentation overrides for resume.edit (scope=once)

ALTER TABLE selection ADD COLUMN presentation_json TEXT NOT NULL DEFAULT '{}';

UPDATE meta SET value = '3' WHERE key = 'schema_version';
