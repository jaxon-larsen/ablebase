//! Evidence-only cutover. Old libraries are never migrated in place.
use crate::{Db, Entity, EntityKind, Error, Result, Skill};
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

fn invalid(reason: impl Into<String>) -> Error {
    Error::InvalidParams(reason.into())
}
fn io(e: std::io::Error) -> Error {
    Error::Internal(format!("recovery file: {e}"))
}

fn checksum(path: &Path) -> Result<String> {
    let mut hash = Sha256::new();
    std::io::copy(&mut fs::File::open(path).map_err(io)?, &mut hash).map_err(io)?;
    Ok(format!("{:x}", hash.finalize()))
}

fn absolute(path: &Path) -> Result<PathBuf> {
    let path = std::path::absolute(path).map_err(io)?;
    if path
        .components()
        .any(|c| matches!(c,std::path::Component::Normal(p) if p.to_string_lossy().contains(':')))
    {
        return Err(invalid("alternate streams are unsupported"));
    }
    Ok(path)
}

fn unused(path: &Path) -> Result<()> {
    for suffix in ["", "-wal", "-shm", "-journal"] {
        let mut candidate = path.as_os_str().to_owned();
        candidate.push(suffix);
        match fs::symlink_metadata(&candidate) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(io(e)),
            Ok(_) => {
                return Err(Error::Conflict(format!(
                    "destination or journal exists: {}",
                    Path::new(&candidate).display()
                )))
            }
        }
    }
    Ok(())
}

fn snapshot(source: &Path, dest: &Path) -> Result<()> {
    let input = Connection::open_with_flags(source, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    copy_database(&input, dest)
}

fn copy_database(input: &Connection, dest: &Path) -> Result<()> {
    let mut output = Connection::open(dest)?;
    let step = rusqlite::backup::Backup::new(input, &mut output)?.step(-1)?;
    if !matches!(step, rusqlite::backup::StepResult::Done) {
        return Err(Error::Conflict("source busy during backup".into()));
    }
    // A self-contained file, including every committed WAL frame.
    output.pragma_update(None, "journal_mode", "DELETE")?;
    drop(output);
    fs::OpenOptions::new()
        .write(true)
        .open(dest)
        .map_err(io)?
        .sync_all()
        .map_err(io)
}

fn count(c: &Connection, table: &str) -> Result<i64> {
    Ok(c.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))?)
}

fn fractions(value: &Value, found: &mut Vec<f64>) {
    match value {
        Value::Array(a) => {
            for v in a {
                fractions(v, found)
            }
        }
        Value::Object(o) => {
            for (k, v) in o {
                if matches!(k.as_str(), "page_target" | "pages") {
                    if let Some(n) = v.as_f64().filter(|n| n.fract() != 0.) {
                        found.push(n)
                    }
                }
                fractions(v, found)
            }
        }
        _ => {}
    }
}

fn settings_report(settings: &Value, skills: &mut [Skill]) -> Value {
    let mut owners: BTreeMap<String, BTreeSet<usize>> = BTreeMap::new();
    let key = |s: &str| s.trim().to_lowercase();
    for (i, s) in skills.iter().enumerate() {
        for term in std::iter::once(&s.name).chain(&s.aliases) {
            owners.entry(key(term)).or_default().insert(i);
        }
    }
    let aliases = settings.pointer("/scoring/aliases");
    let mut proposals = BTreeMap::<String, Vec<(&str, &Value)>>::new();
    for (a, v) in aliases.and_then(Value::as_object).into_iter().flatten() {
        proposals.entry(key(a)).or_default().push((a, v));
    }
    let mut report = json!({"transferred":[],"duplicates":[],"conflicts":[],"unmatched":[]});
    for (folded, terms) in proposals {
        let targets: BTreeSet<_> = terms
            .iter()
            .filter_map(|(_, t)| t.as_str().map(key))
            .collect();
        for (alias, target) in terms {
            let mut row = json!({"alias":alias,"target":target});
            let group = match target.as_str().and_then(|s| owners.get(&key(s))) {
                _ if folded.is_empty() || targets.len() != 1 => "conflicts",
                None => "unmatched",
                Some(ids) if ids.len() != 1 => "conflicts",
                Some(ids) => {
                    let skill = &mut skills[*ids.first().unwrap()];
                    row["skill_id"] = json!(skill.id);
                    match owners.get(&folded) {
                        Some(existing) if existing == ids => "duplicates",
                        Some(_) => "conflicts",
                        None if skill.aliases.iter().any(|a| key(a) == folded) => "duplicates",
                        None => {
                            skill.aliases.push(alias.trim().to_owned());
                            "transferred"
                        }
                    }
                }
            };
            report[group].as_array_mut().unwrap().push(row)
        }
    }
    report
}

fn verify(db: &Db) -> Result<()> {
    let c = db.conn();
    let integrity: String = c.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
    if integrity != "ok" || c.prepare("PRAGMA foreign_key_check")?.exists([])? {
        return Err(invalid("library integrity check failed"));
    }
    let broken:bool=c.query_row("SELECT EXISTS(
 SELECT id FROM entry e WHERE NOT EXISTS(SELECT 1 FROM identity_registry i WHERE i.id=e.id AND i.kind=e.preset AND i.retired=0)
 UNION ALL SELECT id FROM bullet b WHERE NOT EXISTS(SELECT 1 FROM identity_registry i WHERE i.id=b.id AND i.kind='bullet' AND i.retired=0)
 UNION ALL SELECT id FROM identity_registry i WHERE retired NOT IN(0,1) OR (NOT retired AND NOT EXISTS(SELECT 1 FROM entry WHERE id=i.id) AND NOT EXISTS(SELECT 1 FROM bullet WHERE id=i.id))
 UNION ALL SELECT from_id FROM entity_link l WHERE from_id=to_id OR NOT EXISTS(SELECT 1 FROM entry WHERE id=l.from_id) OR NOT EXISTS(SELECT 1 FROM entry WHERE id=l.to_id)
 )",[],|r|r.get(0))?;
    if broken {
        return Err(invalid("inconsistent identities or broken evidence links"));
    }
    for r in db.records()? {
        if r.id.trim().is_empty() || r.data["id"] != r.id || !r.data.is_object() {
            return Err(invalid("invalid entry identity"));
        }
        for f in r
            .fields
            .as_array()
            .ok_or_else(|| invalid("invalid fields"))?
        {
            crate::builder::required(f, "label")?;
            if !f["value"].is_string() {
                return Err(invalid("invalid field value"));
            }
            if f["role"] == "skills" {
                for id in f["value"].as_str().unwrap().split(',') {
                    db.get_skill(id.trim())?;
                }
            }
        }
        if r.id.starts_with("custom/") {
            crate::builder::required(&r.data, "title")?;
        } else {
            let kind =
                EntityKind::parse(&r.preset).ok_or_else(|| invalid("unknown evidence kind"))?;
            if !kind.id_matches(&r.id) {
                return Err(invalid(format!("wrong identity for {}", r.id)));
            }
            db.validate_entity(&mut db.get_entity(kind, &r.id)?)?;
        }
    }
    for b in db.list_bullets(None)? {
        if b.id.is_empty() || b.entity_kind.is_empty() {
            return Err(invalid("missing bullet identity"));
        }
        db.validate_entity(&mut Entity::Bullet(b))?;
    }
    Ok(())
}

// Copy validated records into the current schema. No source triggers, discarded
// metadata, revision history or layout state can travel into the new database.
pub(crate) fn convert(snapshot: &Path) -> Result<(Db, Value)> {
    let raw = Connection::open_with_flags(snapshot, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let version = Db::inspect(snapshot)?;
    let mut fractional = Vec::new();
    for n in raw
        .prepare("SELECT page_target FROM selection")?
        .query_map([], |r| r.get::<_, f64>(0))?
        .flatten()
    {
        if n.fract() != 0. {
            fractional.push(n)
        }
    }
    let mut presets = 0;
    if version == "9" {
        for row in raw
            .prepare("SELECT value FROM builder_state WHERE collection='preset'")?
            .query_map([], |r| r.get::<_, String>(0))?
        {
            presets += 1;
            if let Ok(s) = row {
                if let Ok(v) = serde_json::from_str(&s) {
                    fractions(&v, &mut fractional)
                }
            }
        }
    }
    let settings = raw
        .query_row(
            "SELECT value FROM meta WHERE key='library_settings'",
            [],
            |r| r.get::<_, String>(0),
        )
        .optional()?
        .map(|s| {
            serde_json::from_str(&s).unwrap_or(json!({"warning":"unreadable settings skipped"}))
        })
        .unwrap_or(Value::Null);
    fractions(&settings, &mut fractional);
    let old = Db::legacy_evidence(snapshot)?;
    verify(&old)?;
    let mut skills = old.list_skills()?;
    let aliases = settings_report(&settings, &mut skills);
    let out = Db::open_in_memory()?;
    let source = old.conn();
    let mut mapping = BTreeMap::new();
    out.with_immediate_tx(|| {
        let dest = out.conn();
        let identities = source
            .prepare("SELECT id,kind,retired,legacy FROM identity_registry")?
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, bool>(2)?,
                    r.get::<_, Option<String>>(3)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for (id, kind, retired, legacy) in identities {
            dest.execute(
                "INSERT INTO identity_registry VALUES(?1,?2,?3,?4)",
                rusqlite::params![id, kind, retired, legacy],
            )?;
            if let Some(name) = legacy {
                mapping.insert(name, id);
            }
        }
        let mut stmt =
            source.prepare("SELECT id,preset,data,fields,portfolio_description FROM entry")?;
        let mut rows = stmt.query([])?;
        while let Some(r) = rows.next()? {
            dest.execute(
                "INSERT INTO entry VALUES(?1,?2,?3,?4,?5)",
                rusqlite::params![
                    r.get::<_, rusqlite::types::Value>(0)?,
                    r.get::<_, rusqlite::types::Value>(1)?,
                    r.get::<_, rusqlite::types::Value>(2)?,
                    r.get::<_, rusqlite::types::Value>(3)?,
                    r.get::<_, rusqlite::types::Value>(4)?
                ],
            )?;
        }
        for skill in &skills {
            dest.execute(
                "UPDATE entry SET data=json_set(data,'$.aliases',json(?2)) WHERE id=?1",
                rusqlite::params![skill.id, serde_json::to_string(&skill.aliases)?],
            )?;
        }
        for b in old.list_bullets(None)? {
            out.upsert_bullet(b)?;
        }
        let mut stmt = source.prepare("SELECT from_id,to_id,rel FROM entity_link")?;
        let mut rows = stmt.query([])?;
        while let Some(r) = rows.next()? {
            dest.execute(
                "INSERT INTO entity_link VALUES(?1,?2,?3)",
                rusqlite::params![
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?
                ],
            )?;
        }
        for table in ["entry", "identity_registry", "bullet", "entity_link"] {
            if count(dest, table)? != count(source, table)? {
                return Err(invalid(format!("conversion count mismatch for {table}")));
            }
        }
        verify(&out)
    })?;
    let report = json!({"source_schema":version,"drafts":count(&raw,"selection")?,"postings":count(&raw,"job")?,"presets":presets,
 "revisions":if version=="5"{0}else{count(&raw,"library_revision")?},"settings":settings,"fractional_page_targets":fractional,"aliases":aliases,
 "entries":count(source,"entry")?,"bullets":count(source,"bullet")?,"links":count(source,"entity_link")?,"id_map":mapping,
 "reset":["drafts","postings","confirmations","presets","settings","history","receipts"],"default_template_id":"professional"});
    Ok((out, report))
}

mod reader;
mod restore;
pub use reader::retain_reader;
pub use restore::Restore;

fn private_dir(parent: &Path) -> Result<tempfile::TempDir> {
    let mut builder = tempfile::Builder::new();
    builder.prefix(".ablebase-recovery-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o700));
    }
    builder.tempdir_in(parent).map_err(io)
}

// A read-only SQLite handle cannot reserve a writer slot, even with BEGIN
// IMMEDIATE. Never use this connection to read evidence or commit changes.
fn reserve(path: &Path) -> Result<Connection> {
    let c = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    if c.is_readonly(rusqlite::DatabaseName::Main)? {
        return Err(invalid("cannot exclude other writers"));
    }
    c.set_db_config(
        rusqlite::config::DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE,
        true,
    )?;
    c.busy_timeout(std::time::Duration::from_millis(250))?;
    c.execute_batch("BEGIN IMMEDIATE; PRAGMA query_only=ON;")
        .map_err(|e| Error::Conflict(format!("close other library writers and retry: {e}")))?;
    Ok(c)
}

fn fingerprint(value: &Value) -> String {
    format!("{:x}", Sha256::digest(value.to_string()))
}

fn accepted(confirm: bool, id: Option<&str>, actual: &str) -> Result<()> {
    if (confirm || id.is_some()) && (!confirm || id != Some(actual)) {
        return Err(Error::Conflict(
            "missing or stale confirmation. Preview again".into(),
        ));
    }
    Ok(())
}

fn check_space(available: u64, needed: u64) -> Result<()> {
    if available < needed {
        return Err(Error::Conflict(format!(
            "insufficient disk space for recovery and staging ({needed} bytes required)"
        )));
    }
    Ok(())
}

fn published(path: &Path, hash: &str, source_hash: &str) -> Result<Connection> {
    let guard = reserve(path)?;
    let db = Db::read_current(path)?;
    let marker: String = db.conn().query_row(
        "SELECT value FROM meta WHERE key='conversion_source'",
        [],
        |r| r.get(0),
    )?;
    let mode: String = guard.pragma_query_value(None, "journal_mode", |r| r.get(0))?;
    if mode != "delete" || marker != source_hash || checksum(path)? != hash {
        return Err(Error::Conflict(
            "published library changed. Use a fresh destination".into(),
        ));
    }
    verify(&db)?;
    db.default_template_id()?;
    db.resume_list()?;
    Ok(guard)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Upgrade {
    destination: Option<PathBuf>,
    recovery_dir: Option<PathBuf>,
    reader: Option<PathBuf>,
    preview_id: Option<String>,
    #[serde(default)]
    confirm: bool,
}

impl Upgrade {
    pub fn run(self, path: &Path, explicit: bool) -> Result<Value> {
        let source = absolute(path)?;
        if Db::inspect(&source)? == crate::db::CURRENT_SCHEMA {
            return Err(invalid("library already uses the current schema"));
        }
        if let Some(dest) = crate::HostState::converted_to(&source) {
            Db::read_current(&dest)?.resume_list()?;
            return Ok(json!({"status":"already_activated","source":source,"destination":dest}));
        }
        if self.recovery_dir.is_some() && (self.destination.is_none() || self.reader.is_some()) {
            return Err(invalid("resume requires destination and recovery_dir only"));
        }
        let destination = absolute(&self.destination.unwrap_or_else(|| {
            source.with_file_name(format!(
                "{}-v10.db",
                source.file_stem().unwrap_or_default().to_string_lossy()
            ))
        }))?;
        if !destination.extension().is_some_and(|e| {
            e.eq_ignore_ascii_case("db")
                || e.eq_ignore_ascii_case("sqlite")
                || e.eq_ignore_ascii_case("sqlite3")
        }) {
            return Err(invalid("choose a .db, .sqlite or .sqlite3 destination"));
        }
        let parent = destination
            .parent()
            .ok_or_else(|| invalid("missing parent"))?;
        let resume = self.recovery_dir.as_deref().map(absolute).transpose()?;
        if resume.is_none() {
            unused(&destination)?
        }
        let reader = match &resume {
            Some(dir) => dir
                .join("reader")
                .join(reader::retained().file_name().unwrap()),
            None => absolute(&self.reader.unwrap_or_else(reader::retained))?,
        };
        let _source_guard = self.confirm.then(|| reserve(&source)).transpose()?;
        let size = fs::metadata(&source).map_err(io)?.len();
        check_space(fs2::available_space(parent).map_err(io)?, size)?;
        let work = private_dir(parent)?;
        let file = work.path().join("source.db");
        snapshot(&source, &file)?;
        let source_hash = checksum(&file)?;
        let token = fingerprint(&json!([source, destination, reader, resume, source_hash]));
        accepted(self.confirm, self.preview_id.as_deref(), &token)?;
        let (db, mut report) = convert(&file)?;
        report["source"] = json!(source);
        report["source_sha256"] = json!(source_hash);
        report["destination"] = json!(destination);
        report["reader"] = json!(reader);
        report["reader_available"] = json!(reader.is_file());
        report["reader_files"] = reader::manifest();
        let ranking = crate::embed::status();
        if ranking.enabled && !ranking.cached {
            report["warning"] = json!("Ranking model unavailable. Using lexical matching.")
        }
        report["ranking_tier"] = json!(ranking.tier);
        report["explicit_path"] = json!(explicit);
        report["ABLEBASE_DB"] = json!(std::env::var_os("ABLEBASE_DB"));
        report["preview_id"] = json!(token);
        report["status"] = json!("preview");
        let previous = if let Some(dir) = &resume {
            let manifest: Value =
                serde_json::from_slice(&fs::read(dir.join("manifest.json")).map_err(io)?)?;
            if manifest["source"] != report["source"]
                || manifest["destination"] != report["destination"]
                || manifest["source_sha256"] != source_hash
                || checksum(&dir.join("source.db"))? != source_hash
                || manifest["reader_files"] != reader::manifest()
            {
                return Err(Error::Conflict(
                    "source or recovery kit changed. Use a fresh destination".into(),
                ));
            }
            let hash = manifest["destination_sha256"]
                .as_str()
                .ok_or_else(|| invalid("missing destination checksum"))?;
            let guard = published(&destination, hash, &source_hash)?;
            report["recovery_dir"] = json!(dir);
            report["id_map"] = manifest["id_map"].clone();
            report["destination_sha256"] = json!(hash);
            Some(guard)
        } else {
            None
        };
        if !self.confirm {
            if previous.is_none() {
                report.as_object_mut().unwrap().remove("id_map");
            }
            return Ok(report);
        }
        let reader_size = fs::metadata(&reader)
            .map_err(|_| invalid("select the previous v0.2.2 CLI and its adjacent runtime"))?
            .len();
        check_space(
            fs2::available_space(parent).map_err(io)?,
            fs::metadata(&file)
                .map_err(io)?
                .len()
                .saturating_mul(2)
                .saturating_add(reader_size),
        )?;
        let retained = reader::exercise(&reader, &file, work.path())?;
        if checksum(&file)? != source_hash {
            return Err(invalid("snapshot changed during verification"));
        }
        let _destination_guard = if let Some(guard) = previous {
            guard
        } else {
            db.conn().execute(
                "INSERT INTO meta VALUES ('conversion_source',?1)",
                [&source_hash],
            )?;
            let stage = tempfile::NamedTempFile::new_in(parent).map_err(io)?;
            copy_database(db.conn(), stage.path())?;
            let hash = checksum(stage.path())?;
            drop(published(stage.path(), &hash, &source_hash)?);
            report["reader"] = json!(retained);
            report["recovery_dir"] = json!(work.path());
            report["destination_sha256"] = json!(hash);
            report["status"] = json!("verified");
            for (name,bytes) in [
      ("manifest.json",serde_json::to_vec_pretty(&report)?),
      ("RECOVERY.md",b"Close Ablebase and all writers. Keep both libraries and this folder private. Verify SHA-256 checksums against manifest.json. Copy source.db to a fresh writable location. Run the included reader with --db pointing to that COPY and selection list. Never open the protected snapshot directly. New edits do not synchronize. To finish interrupted activation, preview library.upgrade on the unchanged original with destination and recovery_dir from the manifest, then confirm that preview.".to_vec())
    ]{
       let path=work.path().join(name);
       fs::write(&path,bytes).map_err(io)?;
       fs::OpenOptions::new().write(true).open(path).map_err(io)?.sync_all().map_err(io)?;
    }
            unused(&destination)?;
            let dir = work.keep();
            stage.persist_noclobber(&destination).map_err(|e| {
                Error::Conflict(format!(
                    "publish failed: {e}. Recovery kit at {}",
                    dir.display()
                ))
            })?;
            published(&destination, &hash, &source_hash).map_err(|e| {
                Error::Conflict(format!(
                    "verification failed: {e}. Recovery kit at {}",
                    dir.display()
                ))
            })?
        };
        crate::HostState::activate(&source, &destination).map_err(|e| {
            Error::Conflict(format!(
                "activation pending at {} with recovery_dir {}: {e}",
                destination.display(),
                report["recovery_dir"]
            ))
        })?;
        report["status"] = json!("activated");
        Ok(report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn conversion_switch_is_recoverable() {
        for journal in ["DELETE", "WAL"] {
            let root = tempfile::tempdir().unwrap();
            let source = root.path().join("source.db");
            let copy = root.path().join("snapshot.db");
            let writer = Connection::open(&source).unwrap();
            writer.pragma_update(None, "journal_mode", journal).unwrap();
            writer.busy_timeout(std::time::Duration::ZERO).unwrap();
            writer.execute_batch("CREATE TABLE t(value); INSERT INTO t VALUES(42); BEGIN IMMEDIATE; INSERT INTO t VALUES (0)").unwrap();
            assert!(reserve(&source).is_err());
            writer.execute_batch("ROLLBACK").unwrap();
            let before = fs::read(&source).unwrap();
            let guard = reserve(&source).unwrap();
            assert!(writer.execute("INSERT INTO t VALUES(123)", []).is_err());
            snapshot(&source, &copy).unwrap();
            assert!(snapshot(&source, root.path()).is_err());
            assert!(writer.execute("INSERT INTO t VALUES(123)", []).is_err());
            let result: i64 = Connection::open(&copy)
                .unwrap()
                .query_row("SELECT sum(value) FROM t", [], |r| r.get(0))
                .unwrap();
            assert_eq!(result, 42);
            drop(guard);
            assert_eq!(before, fs::read(&source).unwrap());
            writer.execute("INSERT INTO t VALUES(123)", []).unwrap();
            snapshot(&source, &root.path().join("changed.db")).unwrap();
            assert_ne!(
                checksum(&copy).unwrap(),
                checksum(&root.path().join("changed.db")).unwrap()
            );
        }
        assert!(check_space(30, 31).is_err());
    }

    #[test]
    fn obsolete_draft_corruption_is_isolated() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("legacy.db");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(include_str!("../migrations/001_init.sql"))
            .unwrap();
        conn.execute_batch(
            "INSERT INTO skill(id,name,created_at,updated_at) VALUES('skills/rust','Rust','','');
             INSERT INTO job(id,created_at,updated_at) VALUES('job/demo','','');
             INSERT INTO selection(id,job_id,included_json,presentation_json,created_at,updated_at)
             VALUES('draft','job/demo','{not-json','{also-bad','','');",
        )
        .unwrap();
        drop(conn);
        let (converted, report) = convert(&path).unwrap();
        assert_eq!(report["drafts"], 1);
        assert_eq!(converted.get_skill("skills/rust").unwrap().name, "Rust");
        let bad = root.path().join("bad-evidence.db");
        fs::copy(&path, &bad).unwrap();
        let conn = Connection::open(&bad).unwrap();
        conn.execute(
            "INSERT INTO entity_link VALUES('skills/rust','experience/missing','related')",
            [],
        )
        .unwrap();
        drop(conn);
        assert!(convert(&bad).is_err());
        let missing = root.path().join("missing.db");
        let err = Upgrade {
            destination: Some(root.path().join("out.db")),
            recovery_dir: None,
            reader: None,
            preview_id: None,
            confirm: false,
        }
        .run(&missing, true);
        assert!(err.is_err());
        assert!(!root.path().join("out.db").exists());
    }
}
