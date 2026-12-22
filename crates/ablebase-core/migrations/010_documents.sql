-- Create only on fresh databases. Legacy files are conversion inputs.
DROP TABLE render;
DROP TABLE selection;
DROP TABLE job;
DROP TABLE builder_state;
CREATE TABLE resume (
    id TEXT PRIMARY KEY NOT NULL,
    revision INTEGER NOT NULL CHECK(revision > 0),
    label TEXT NOT NULL CHECK(length(trim(label)) > 0),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    document TEXT NOT NULL CHECK(json_valid(document) AND json_type(document)='object')
);
CREATE TABLE resume_history (
    resume_id TEXT NOT NULL REFERENCES resume(id) ON DELETE CASCADE,
    revision INTEGER NOT NULL CHECK(revision > 0),
    stack TEXT NOT NULL CHECK(stack IN ('undo','redo')),
    label TEXT NOT NULL,
    document TEXT NOT NULL CHECK(json_valid(document)),
    PRIMARY KEY(resume_id, revision)
);
CREATE TABLE export_receipt (
    id TEXT PRIMARY KEY NOT NULL,
    resume_id TEXT NOT NULL REFERENCES resume(id) ON DELETE CASCADE,
    revision INTEGER NOT NULL CHECK(revision > 0),
    format TEXT NOT NULL CHECK(format IN ('pdf','docx')),
    path TEXT NOT NULL,
    sha256 TEXT NOT NULL CHECK(length(sha256)=64 AND sha256 NOT GLOB '*[^0-9a-f]*'),
    created_at TEXT NOT NULL
);
CREATE TABLE template (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL CHECK(length(trim(name)) > 0),
    revision INTEGER NOT NULL CHECK(revision > 0),
    definition TEXT NOT NULL CHECK(json_valid(definition) AND json_type(definition)='object')
);
CREATE TABLE bullet_variant (
    id TEXT PRIMARY KEY NOT NULL,
    bullet_id TEXT NOT NULL REFERENCES bullet(id) ON DELETE CASCADE,
    text TEXT NOT NULL CHECK(length(trim(text)) > 0)
);
CREATE INDEX variant_source ON bullet_variant(bullet_id);
INSERT INTO meta(key,value) VALUES('default_template_id','professional');
UPDATE meta SET value='10' WHERE key='schema_version';
