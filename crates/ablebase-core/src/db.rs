use std::path::Path;

use rusqlite::{Connection, OptionalExtension};

use crate::error::{Error, Result};

const MIGRATION_001: &str = include_str!("../migrations/001_init.sql");
const MIGRATION_002: &str = include_str!("../migrations/002_certification.sql");
const MIGRATION_003: &str = include_str!("../migrations/003_presentation.sql");
const MIGRATION_004: &str = include_str!("../migrations/004_award_issuer.sql");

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
        // WAL when multi-process later; fine for CLI dogfood now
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
                // Fresh: 001 already includes award.issuer; bump meta to 4 without
                // re-running ALTER from 004 (would fail: column already exists).
                self.conn.execute_batch(MIGRATION_001)?;
                self.conn.execute_batch(MIGRATION_002)?;
                self.conn.execute_batch(MIGRATION_003)?;
                self.conn.execute(
                    "UPDATE meta SET value = '4' WHERE key = 'schema_version'",
                    [],
                )?;
            }
            Some("1") => {
                self.conn.execute_batch(MIGRATION_002)?;
                self.conn.execute_batch(MIGRATION_003)?;
                self.conn.execute_batch(MIGRATION_004)?;
            }
            Some("2") => {
                self.conn.execute_batch(MIGRATION_003)?;
                self.conn.execute_batch(MIGRATION_004)?;
            }
            Some("3") => {
                self.conn.execute_batch(MIGRATION_004)?;
            }
            Some("4") => {}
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
        assert_eq!(db.schema_version().unwrap(), "4");
    }
}
