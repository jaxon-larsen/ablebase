use std::path::Path;

use rusqlite::{Connection, OptionalExtension};

use crate::error::{Error, Result};

const MIGRATION_001: &str = include_str!("../migrations/001_init.sql");
const MIGRATION_007: &str = include_str!("../migrations/007_portfolio_visibility.sql");
const MIGRATION_008: &str = include_str!("../migrations/008_skill_match_flags.sql");
const CURRENT_SCHEMA: &str = "8";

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
    migration_warnings: Vec<String>,
    /// Base name for skill-id migration snapshots (`None` for in-memory libraries).
    skill_id_backup: Option<std::path::PathBuf>,
}

/// Base for snapshots written before a skill-id rewrite: `<file>.bak-id-migrate`, timestamped
/// per run (`<file>.bak-id-migrate-<utc>`).
fn skill_id_backup_path(path: &Path) -> std::path::PathBuf {
    let mut name = path
        .file_name()
        .map(|n| n.to_os_string())
        .unwrap_or_default();
    name.push(".bak-id-migrate");
    path.with_file_name(name)
}

impl Db {
    fn from_conn(conn: Connection) -> Self {
        Self {
            conn,
            migration_warnings: Vec::new(),
            skill_id_backup: None,
        }
    }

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
        let mut db = Self::from_conn(conn);
        db.skill_id_backup = Some(skill_id_backup_path(path));
        db.migrate()?;
        db.run_data_migrations()?;
        for warning in &db.migration_warnings {
            eprintln!("ablebase: warning: {warning}");
        }
        Ok(db)
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        let mut db = Self::from_conn(conn);
        db.migrate()?;
        db.run_data_migrations()?;
        Ok(db)
    }

    /// Skill ids, then stored settings. Data migrations that cannot apply (id collisions,
    /// legacy settings values) become [`Self::migration_warnings`] instead of failing the
    /// open; this replaces any previous warnings.
    fn run_data_migrations(&mut self) -> Result<crate::revision::MigrationReport> {
        let backup = self.skill_id_backup.clone();
        let report = self.migrate_skill_ids_with_backup(backup.as_deref())?;
        let mut warnings = report.warnings.clone();
        match self.migrate_stored_settings() {
            Ok(settings_warnings) => warnings.extend(settings_warnings),
            Err(e) => warnings.push(format!("library settings migration skipped: {e}")),
        }
        self.migration_warnings = warnings;
        Ok(report)
    }

    /// Re-run the open-time data migrations (skill-id rewrite, settings version) after the
    /// user fixed what blocked them, e.g. renamed one of two colliding skills, and migrate a
    /// retired `category_map.devops` entry. Returns the renames and settings changes
    /// performed; [`Self::migration_warnings`] is refreshed to what still needs fixing, and the
    /// report's `warnings` adds anything the devops migration could not do cleanly.
    pub fn repair(&mut self) -> Result<crate::revision::MigrationReport> {
        let devops = self.repair_retired_devops_category_map()?;
        let mut report = self.run_data_migrations()?;
        report.warnings = self.migration_warnings.clone();
        report.warnings.extend(devops.warnings);
        report.settings_changes = devops.changes;
        Ok(report)
    }

    /// Non-fatal problems found while migrating this library on open (or the last
    /// [`Self::repair`]).
    pub fn migration_warnings(&self) -> &[String] {
        &self.migration_warnings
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

    fn migrate(&self) -> Result<()> {
        if self.read_schema_version()?.as_deref() == Some(CURRENT_SCHEMA) {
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
                Some(CURRENT_SCHEMA) => return Ok(()),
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
            Ok(())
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
        assert_eq!(db.schema_version().unwrap(), CURRENT_SCHEMA);
        assert_eq!(db.get_skill("skills/rust").unwrap().name, "Rust");
        // Idempotent when opened at the current schema.
        db.migrate().unwrap();
        assert_eq!(db.schema_version().unwrap(), CURRENT_SCHEMA);
    }
}
