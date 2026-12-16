-- The only copy of each record. Typed accessors project built-in field presets.
CREATE TABLE entry (
 id TEXT PRIMARY KEY,
 preset TEXT NOT NULL,
 data TEXT NOT NULL CHECK(json_valid(data) AND json_extract(data,'$.id') = id),
 fields TEXT NOT NULL DEFAULT '[]' CHECK(json_valid(fields)),
 portfolio_description TEXT
);
CREATE INDEX entry_preset ON entry(preset, json_extract(data,'$.sort_hint'), id);
CREATE TABLE identity_registry (
 id TEXT PRIMARY KEY,
 kind TEXT NOT NULL,
 retired INTEGER NOT NULL DEFAULT 0,
 legacy TEXT UNIQUE
);
CREATE TABLE builder_state (
 collection TEXT NOT NULL,
 key TEXT NOT NULL,
 value TEXT NOT NULL CHECK(json_valid(value)),
 PRIMARY KEY(collection,key)
);
CREATE TRIGGER entry_retire AFTER DELETE ON entry BEGIN
 UPDATE identity_registry SET retired=1 WHERE id=old.id;
END;
CREATE TRIGGER bullet_retire AFTER DELETE ON bullet BEGIN
 UPDATE identity_registry SET retired=1 WHERE id=old.id;
END;
CREATE TRIGGER entry_register AFTER INSERT ON entry BEGIN
 INSERT INTO identity_registry(id, kind) VALUES(new.id,new.preset)
 ON CONFLICT(id) DO UPDATE SET retired=0;
END;
CREATE TRIGGER bullet_register AFTER INSERT ON bullet BEGIN
 INSERT INTO identity_registry(id, kind) VALUES(new.id,'bullet')
 ON CONFLICT(id) DO UPDATE SET retired=0;
END;
UPDATE meta SET value='9' WHERE key='schema_version';
