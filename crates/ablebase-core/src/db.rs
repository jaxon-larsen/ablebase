use std::path::Path;

use rusqlite::{Connection, OptionalExtension};

use crate::error::{Error, Result};

const MIGRATION_001: &str = include_str!("../migrations/001_init.sql");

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
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| Error::Internal(format!("create db dir: {e}")))?;
            }
        }
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.pragma_update(None, "busy_timeout", 5000i64)?;
        // WAL when multi-process; safe default for CLI + desktop access
        let _ = conn.pragma_update(None, "journal_mode", "WAL");
        let db = Self { conn };
        db.migrate()?;
        Ok(db)
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        let db = Self { conn };
        db.migrate()?;
        Ok(db)
    }

    pub fn conn(&self) -> &Connection {
        &self.conn
    }

    pub fn conn_mut(&mut self) -> &mut Connection {
        &mut self.conn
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

    fn migrate(&self) -> Result<()> {
        let version: Option<String> = self
            .conn
            .query_row(
                "SELECT value FROM meta WHERE key = 'schema_version'",
                [],
                |r| r.get(0),
            )
            .optional()
            .or_else(|e| {
                // meta table missing → fresh DB
                if e.sqlite_error_code() == Some(rusqlite::ErrorCode::Unknown) {
                    Ok(None)
                } else {
                    // also catch "no such table"
                    let msg = e.to_string();
                    if msg.contains("no such table") {
                        Ok(None)
                    } else {
                        Err(e)
                    }
                }
            })?;

        match version.as_deref() {
            None => {
                self.conn.execute_batch(MIGRATION_001)?;
            }
            Some("5") => {
                self.conn.execute_batch(MIGRATION_006)?;
            }
            Some("6") => {}
            Some(other) => {
                return Err(Error::Internal(format!(
                    "unsupported db schema_version: {other}"
                )));
            }
        }
        Ok(())
    }

    pub fn schema_version(&self) -> Result<String> {
        let v: String = self.conn.query_row(
            "SELECT value FROM meta WHERE key = 'schema_version'",
            [],
            |r| r.get(0),
        )?;
        Ok(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrate_fresh_in_memory() {
        let db = Db::open_in_memory().unwrap();
        assert_eq!(db.schema_version().unwrap(), "6");
    }

    #[test]
    fn migrates_v5_to_v6_idempotently() {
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
        let db = Db { conn };
        db.migrate().unwrap();
        assert_eq!(db.schema_version().unwrap(), "6");
        assert_eq!(db.get_skill("skills/rust").unwrap().name, "Rust");
        // Idempotent when opened again at v6
        db.migrate().unwrap();
        assert_eq!(db.schema_version().unwrap(), "6");
    }
}
