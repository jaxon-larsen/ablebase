-- Award issuer (docs/schema.md + legacy YAML)

ALTER TABLE award ADD COLUMN issuer TEXT;

UPDATE meta SET value = '4' WHERE key = 'schema_version';
