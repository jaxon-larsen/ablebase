use std::path::Path;

use rusqlite::{Connection, OptionalExtension};

use crate::error::{Error, Result};

const MIGRATION_001: &str = include_str!("../migrations/001_init.sql");
const MIGRATION_007: &str = include_str!("../migrations/007_portfolio_visibility.sql");
const MIGRATION_008: &str = include_str!("../migrations/008_skill_match_flags.sql");
pub const CURRENT_SCHEMA: &str = "10";
const DOCUMENTS: &str = include_str!("../migrations/010_documents.sql");

const MIGRATION_006: &str = "
CREATE TABLE IF NOT EXISTS library_revision (
  id          INTEGER PRIMARY KEY AUTOINCREMENT,
  action      TEXT NOT NULL,
  target_kind TEXT NOT NULL,
  target_id   TEXT NOT NULL,
  field       TEXT,
  old_value   TEXT,
  new_value   TEXT,
  source      TEXT NOT NULL DEFAULT 'api',
  created_at  TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_library_revision_target ON library_revision(target_id);
UPDATE meta SET value = '6' WHERE key = 'schema_version';
";

pub struct Db {
    conn: Connection,
}
impl Db {
    fn from_conn(conn: Connection) -> Self {
        Self { conn }
    }
    /// Conversion works on an isolated snapshot of the source.
    pub(crate) fn preview_copy(&self) -> Result<Self> {
        let mut copy = Connection::open_in_memory()?;
        rusqlite::backup::Backup::new(&self.conn, &mut copy)?.run_to_completion(
            128,
            std::time::Duration::from_millis(1),
            None,
        )?;
        copy.pragma_update(None, "foreign_keys", "ON")?;
        Ok(Self::from_conn(copy))
    }

    /// Only the rows needed by a single proposed evidence write. The caller reads
    /// the original values and computes the confirmation token on the live connection.
    pub fn evidence_preview(&self, target: Option<&str>, skills: bool) -> Result<Self> {
        let scratch = Self::open_in_memory()?;
        let bullet = target
            .filter(|id| crate::BulletRef::entity_id_of(id).is_some())
            .map(|id| self.get_bullet(id))
            .transpose()?;
        let entry = bullet.as_ref().map(|b| b.entity_id.as_str()).or(target);
        let mut entries = self.conn.prepare(
            "SELECT id,preset,data,fields FROM entry
             WHERE id=?1 OR (preset='skill' AND ?2) OR preset='profile'",
        )?;
        let mut rows = entries.query(rusqlite::params![entry, skills])?;
        {
            let mut insert = scratch
                .conn
                .prepare("INSERT INTO entry(id,preset,data,fields) VALUES(?1,?2,?3,?4)")?;
            while let Some(row) = rows.next()? {
                insert.execute([
                    row.get::<_, String>(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                ])?;
            }
        }
        if let Some(b) = bullet {
            scratch.upsert_bullet(b)?;
        }
        Ok(scratch)
    }

    fn read_only(path: &Path) -> Result<Self> {
        if !path
            .try_exists()
            .map_err(|e| Error::Internal(e.to_string()))?
        {
            return Err(Error::NotFound(path.display().to_string()));
        }
        let conn = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        Ok(Self::from_conn(conn))
    }

    pub fn inspect(path: &Path) -> Result<String> {
        let version = Self::read_only(path)?.schema_version()?;
        match version.as_str() {
            "5" | "6" | "7" | "8" | "9" | CURRENT_SCHEMA => Ok(version),
            _ => Err(Error::InvalidParams(format!(
                "unsupported db schema_version: {version}"
            ))),
        }
    }

    pub fn read_current(path: &Path) -> Result<Self> {
        let db = Self::read_only(path)?;
        let version = db.schema_version()?;
        match version.as_str() {
            CURRENT_SCHEMA => Ok(db),
            "5" | "6" | "7" | "8" | "9" => Err(Error::Conflict(format!(
                "{} uses schema {version}. Side-by-side conversion required before use{}",
                path.display(),
                crate::HostState::converted_to(path)
                    .map(|p| format!(". Converted library: {}", p.display()))
                    .unwrap_or_default()
            ))),
            _ => Err(Error::InvalidParams(format!(
                "unsupported db schema_version: {version}"
            ))),
        }
    }

    pub fn open_existing(path: &Path) -> Result<Self> {
        Self::open_documents(path)
    }
    /// Open a current document store without reading or repairing library facts.
    pub fn open_documents(path: &Path) -> Result<Self> {
        Self::read_current(path)?;
        let conn = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        let db = Self::from_conn(conn);
        if db.schema_version()? != CURRENT_SCHEMA {
            return Err(Error::Conflict("database changed during open".into()));
        }
        db.conn.pragma_update(None, "foreign_keys", "ON")?;
        db.conn.pragma_update(None, "busy_timeout", 5000i64)?;
        db.conn.pragma_update(None, "journal_mode", "WAL")?;
        Ok(db)
    }

    pub fn create(path: &Path) -> Result<Self> {
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        std::fs::create_dir_all(parent).map_err(|e| Error::Internal(e.to_string()))?;
        let temp =
            tempfile::NamedTempFile::new_in(parent).map_err(|e| Error::Internal(e.to_string()))?;
        {
            let db = Self::from_conn(Connection::open(temp.path())?);
            db.with_immediate_tx(|| db.initialize())?;
        }
        temp.persist_noclobber(path)
            .map_err(|e| Error::Conflict(format!("create {}: {e}", path.display())))?;
        Self::open_existing(path)
    }

    pub fn open(path: &Path) -> Result<Self> {
        if path
            .try_exists()
            .map_err(|e| Error::Internal(e.to_string()))?
        {
            return Self::open_existing(path);
        }
        match Self::create(path) {
            Err(Error::Conflict(_)) if path.is_file() => Self::open_existing(path),
            result => result,
        }
    }

    fn initialize(&self) -> Result<()> {
        self.conn.execute_batch(MIGRATION_001)?;
        self.conn.execute_batch(MIGRATION_007)?;
        self.conn.execute_batch(MIGRATION_008)?;
        self.migrate_entries()?;
        self.conn.execute_batch(DOCUMENTS)?;
        Ok(())
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        let db = Self::from_conn(conn);
        db.with_immediate_tx(|| db.initialize())?;
        Ok(db)
    }

    pub(crate) fn conn(&self) -> &Connection {
        &self.conn
    }

    pub fn with_immediate_tx<F, T>(&self, f: F) -> Result<T>
    where
        F: FnOnce() -> Result<T>,
    {
        let tx = rusqlite::Transaction::new_unchecked(
            &self.conn,
            rusqlite::TransactionBehavior::Immediate,
        )?;
        let out = f()?;
        tx.commit()?;
        Ok(out)
    }

    /// Prepare evidence on a disposable copy. Activation and recovery are separate.
    pub fn legacy_evidence(path: &Path) -> Result<Self> {
        let input = Self::from_conn(Connection::open_with_flags(
            path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )?);
        if !matches!(
            input.schema_version()?.as_str(),
            "5" | "6" | "7" | "8" | "9"
        ) {
            return Err(Error::InvalidParams("expected schema 5 through 9".into()));
        }
        let copy = input.preview_copy()?;
        // Discard obsolete rows before the old positional ID rewrite can decode them.
        copy.conn
            .execute_batch("DELETE FROM render; DELETE FROM selection; DELETE FROM job;")?;
        copy.migrate()?;
        copy.conn
            .execute_batch("DELETE FROM library_revision; DELETE FROM builder_state;")?;
        Ok(copy)
    }

    fn migrate(&self) -> Result<()> {
        if self.read_schema_version()?.as_deref() == Some("9") {
            return Ok(());
        }
        self.with_immediate_tx(|| {
            let needs_007 = match self.read_schema_version()?.as_deref() {
                None => {
                    self.conn.execute_batch(MIGRATION_001)?;
                    true
                }
                Some("5") => {
                    self.conn.execute_batch(MIGRATION_006)?;
                    true
                }
                Some("6") => true,
                Some("7") => false,
                Some("8") => return self.migrate_entries(),
                Some("9") => return Ok(()),
                Some(other) => {
                    return Err(Error::Internal(format!(
                        "unsupported db schema_version: {other}"
                    )));
                }
            };
            if needs_007 {
                self.conn.execute_batch(MIGRATION_007)?;
            }
            self.conn.execute_batch(MIGRATION_008)?;
            self.migrate_entries()
        })
    }

    fn read_schema_version(&self) -> Result<Option<String>> {
        match self
            .conn
            .query_row(
                "SELECT value FROM meta WHERE key = 'schema_version'",
                [],
                |r| r.get(0),
            )
            .optional()
        {
            Err(e) if e.to_string().contains("no such table: meta") => Ok(None),
            result => Ok(result?),
        }
    }

    pub fn schema_version(&self) -> Result<String> {
        self.read_schema_version()?
            .ok_or_else(|| Error::Internal("missing db schema_version".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn convert_evidence_v5_through_v9() {
        let dir = tempfile::tempdir().unwrap();
        for version in 5..=11 {
            if version == 10 {
                continue;
            }
            let path = dir.path().join(format!("v{version}.db"));
            let conn = Connection::open(&path).unwrap();
            if version == 5 {
                conn.execute_batch(
                    &MIGRATION_001
                        .split("CREATE TABLE library_revision")
                        .next()
                        .unwrap()
                        .replace("'6'", "'5'"),
                )
                .unwrap();
            } else {
                conn.execute_batch(MIGRATION_001).unwrap();
            }
            conn.execute_batch("INSERT INTO skill(id,name,created_at,updated_at) VALUES('skills/rust','Rust','','');
                INSERT INTO experience(id,title,organization,created_at,updated_at) VALUES('experience/demo','Developer','Example','','');
                INSERT INTO entity_link VALUES('experience/demo','skills/rust','related');
                INSERT INTO meta VALUES('library_settings','{\"scoring\":{\"aliases\":{\"rs\":\"Rust\",\"RUST\":\"Rust\",\"missing\":\"Absent\"}}}');
                INSERT INTO bullet(id,entity_id,entity_kind,position,text) VALUES('experience/demo:0','experience/demo','experience' ,0,'Used Rust')").unwrap();
            if version >= 7 {
                conn.execute_batch(MIGRATION_007).unwrap();
            }
            if version >= 8 {
                conn.execute_batch(MIGRATION_008).unwrap();
            }
            let source = Db::from_conn(conn);
            if version >= 9 {
                source.migrate_entries().unwrap();
            }
            if version > 10 {
                source
                    .conn
                    .execute("UPDATE meta SET value='11' WHERE key='schema_version'", [])
                    .unwrap();
            }
            source.conn.execute_batch("INSERT INTO job(id,created_at,updated_at) VALUES('job/demo','','');
                INSERT INTO selection(id,job_id,included_json,presentation_json,created_at,updated_at)
                VALUES('draft','job/demo','invalid','{}','',''); UPDATE selection SET page_target=1.5;").unwrap();
            drop(source);
            let before = std::fs::read(&path).unwrap();
            assert!(Db::open(&path).is_err());
            if version < 10 {
                assert_eq!(Db::inspect(&path).unwrap(), version.to_string());
                let copy = Db::legacy_evidence(&path).unwrap();
                assert_eq!(copy.get_skill("skills/rust").unwrap().name, "Rust");
                let id: String = copy
                    .conn
                    .query_row(
                        "SELECT id FROM identity_registry WHERE legacy='experience/demo:0'",
                        [],
                        |r| r.get(0),
                    )
                    .unwrap();
                assert_eq!(copy.get_bullet(&id).unwrap().text, "Used Rust");
                let (new, report) = crate::upgrade::convert(&path).unwrap();
                assert_eq!(new.get_skill("skills/rust").unwrap().aliases, ["rs"]);
                assert_eq!(report["aliases"]["duplicates"][0]["alias"], "RUST");
                assert_eq!(report["aliases"]["unmatched"][0]["alias"], "missing");
                assert_eq!(report["fractional_page_targets"][0], 1.5);
                assert_eq!(report["drafts"], 1);
                assert_eq!(report["postings"], 1);
                assert_eq!(report["links"], 1);
                let mapped = report["id_map"]["experience/demo:0"].as_str().unwrap();
                assert_eq!(new.get_bullet(mapped).unwrap().text, "Used Rust");
                if version == 9 {
                    assert_eq!(mapped, id);
                }
                assert!(new.list_revisions(None, 10).unwrap().is_empty());
            } else {
                assert!(Db::inspect(&path).is_err());
            }
            assert_eq!(std::fs::read(path).unwrap(), before);
        }
    }

    #[test]
    fn migrate_fresh_in_memory() {
        let db = Db::open_in_memory().unwrap();
        assert_eq!(db.schema_version().unwrap(), CURRENT_SCHEMA);
    }

    #[test]
    fn migrates_v6_visibility_without_reapplying_it_on_reopen() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(MIGRATION_001).unwrap();
        conn.execute_batch(
            "INSERT INTO skill (id, name, exclude, created_at, updated_at) VALUES
               ('skills/private', 'Private', 1, '', ''), ('skills/public', 'Public', 0, '', '');
             INSERT INTO bullet (id, entity_id, entity_kind, position, text, exclude) VALUES
               ('projects/demo:0', 'projects/demo', 'project', 0, 'Private detail', 1);",
        )
        .unwrap();
        let db = Db::from_conn(conn);
        db.migrate().unwrap();
        let mut skill = db.get_skill("skills/private").unwrap();
        assert!(skill.exclude);
        assert_eq!(skill.exclude_from_portfolio, Some(true));
        assert_eq!(
            db.get_skill("skills/public")
                .unwrap()
                .exclude_from_portfolio,
            Some(false)
        );
        assert_eq!(
            db.get_bullet("projects/demo:0")
                .unwrap()
                .exclude_from_portfolio,
            Some(true)
        );
        skill.exclude_from_portfolio = Some(false);
        db.upsert_skill(skill).unwrap();
        db.migrate().unwrap();
        let skill = db.get_skill("skills/private").unwrap();
        assert!(skill.exclude);
        assert_eq!(skill.exclude_from_portfolio, Some(false));
    }

    #[test]
    fn migrates_v5_to_current_schema_idempotently() {
        let conn = Connection::open_in_memory().unwrap();
        let v5_sql = include_str!("../migrations/001_init.sql")
            .replace("'6'", "'5'")
            .split("CREATE TABLE library_revision")
            .next()
            .unwrap()
            .to_string();
        conn.execute_batch(&v5_sql).unwrap();
        conn.execute(
            "INSERT INTO skill (id, name, keywords_json, tags_json, created_at, updated_at)
             VALUES ('skills/rust', 'Rust', '[]', '[]', '2026-01-01', '2026-01-01')",
            [],
        )
        .unwrap();
        let db = Db::from_conn(conn);
        db.migrate().unwrap();
        assert_eq!(db.schema_version().unwrap(), "9");
        assert_eq!(db.get_skill("skills/rust").unwrap().name, "Rust");
        // Idempotent when opened at the current schema.
        db.migrate().unwrap();
        assert_eq!(db.schema_version().unwrap(), "9");
    }
}
