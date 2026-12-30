//! JSON zip library import/export — docs/cli.md / docs/schema.md

use std::fs::File;
use std::io::{Read, Seek, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::db::Db;
use crate::error::{Error, Result};
use crate::models::*;

const MANIFEST: &str = "ablebase-library.json";
pub const FORMAT_VERSION: i64 = 3;
const MAX_MANIFEST: u64 = 64 * 1024 * 1024;

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Extensions {
    #[serde(default)]
    documents: Option<DocumentArchive>,
    // Preserve tombstones even on replace. An identity may never change kind.
    identities: Vec<(String, String, bool, Option<String>)>,
    entries: Vec<(String, String, String, String, Option<String>)>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct LibraryBundle {
    pub format_version: i64,
    #[serde(default)]
    pub extensions: Extensions,
    #[serde(default)]
    pub profile: Option<Profile>,
    #[serde(default)]
    pub experience: Vec<Experience>,
    #[serde(default)]
    pub education: Vec<Education>,
    #[serde(default)]
    pub projects: Vec<Project>,
    #[serde(default)]
    pub skills: Vec<Skill>,
    #[serde(default)]
    pub awards: Vec<Award>,
    #[serde(default)]
    pub certifications: Vec<Certification>,
    #[serde(default)]
    pub classes: Vec<Class>,
    #[serde(default)]
    pub publications: Vec<Publication>,
    #[serde(default)]
    pub bullets: Vec<Bullet>,
    #[serde(default)]
    pub links: Vec<EntityLink>,
}

// Only a full replacement swaps revision logs. Keep preceding full replacements
// in a flat stack so repeated imports never re-escape nested JSON strings.
#[derive(Serialize, Deserialize)]
struct Replacement {
    snapshot: LibraryBundle,
    prior: Vec<(i64, LibraryBundle)>,
}

impl LibraryBundle {
    pub(crate) fn revert_summary(&self) -> serde_json::Value {
        let documents = self.extensions.documents.as_ref();
        let resumes: Vec<_> = documents
            .into_iter()
            .flat_map(|d| &d.resumes)
            .map(|r| serde_json::json!({"id":r.resume_id,"label":r.label,"revision":r.revision}))
            .collect();
        serde_json::json!({
            "entries": self.extensions.entries.len(),
            "resumes": resumes,
            "templates": documents.map_or(0, |d| d.templates.len()),
            "receipts": documents.map_or(0, |d| d.receipts.len())
        })
    }
}

pub(crate) fn replacement_summary(old: &str, full: bool) -> Result<serde_json::Value> {
    let snapshot = if full {
        crate::store::decode::<Replacement>(old)?.snapshot
    } else {
        crate::store::decode::<LibraryBundle>(old)?
    };
    Ok(snapshot.revert_summary())
}

impl Replacement {
    fn capture(mut snapshot: LibraryBundle) -> Result<String> {
        let mut prior = Vec::new();
        if let Some(archive) = &mut snapshot.extensions.documents {
            for row in &mut archive.revisions {
                if row.action == "replace_import" && row.field.as_deref() == Some("full") {
                    let previous: Self =
                        crate::store::decode(row.old_value.take().as_deref().ok_or_else(
                            || Error::InvalidParams("missing replacement snapshot".into()),
                        )?)?;
                    prior = previous.prior;
                    prior.push((row.id, previous.snapshot));
                    break;
                }
            }
        }
        Ok(serde_json::to_string(&Self { snapshot, prior })?)
    }
}

impl Db {
    pub fn export_library_bundle(&self, include_documents: bool) -> Result<LibraryBundle> {
        Ok(LibraryBundle {
            format_version: FORMAT_VERSION,
            extensions: Extensions{
                documents: include_documents.then(|| self.document_archive()).transpose()?,
                identities:self.conn().prepare("SELECT id,kind,retired,legacy FROM identity_registry ORDER BY id")?.query_map([],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?)))?.collect::<rusqlite::Result<_>>()?,
                entries:self.conn().prepare("SELECT id,preset,CASE WHEN preset='custom' THEN data ELSE '{}' END,fields,portfolio_description FROM entry ORDER BY id")?.query_map([],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?)))?.collect::<rusqlite::Result<_>>()?,
            },
            profile: match self.get_profile() {
                Ok(profile) => Some(profile),
                Err(Error::NotFound(_)) => None,
                Err(error) => return Err(error),
            },
            experience: self.list_experience()?,
            education: self.list_education()?,
            projects: self.list_projects()?,
            skills: self.list_skills()?,
            awards: self.list_awards()?,
            certifications: self.list_certifications()?,
            classes: self.list_classes()?,
            publications: self.list_publications()?,
            bullets: self.list_bullets(None)?,
            links: self.list_entity_links(None)?,
        })
    }

    pub fn import_library_bundle(&self, bundle: &LibraryBundle, mode: ImportMode) -> Result<usize> {
        self.with_immediate_tx(|| self.import_library_bundle_inner(bundle, mode, true))
    }

    pub(crate) fn revert_full_import(&self, old: &str) -> Result<()> {
        let Replacement {
            mut snapshot,
            mut prior,
        } = crate::store::decode(old)?;
        let archive = snapshot
            .extensions
            .documents
            .as_mut()
            .ok_or_else(|| Error::InvalidParams("missing document archive".into()))?;
        if let Some((id, previous)) = prior.pop() {
            let row = archive
                .revisions
                .iter_mut()
                .find(|row| row.id == id)
                .ok_or_else(|| Error::InvalidParams("missing replacement revision".into()))?;
            row.old_value = Some(serde_json::to_string(&Replacement {
                snapshot: previous,
                prior,
            })?);
        }
        self.restore_revisions(&archive.revisions)?;
        self.import_library_bundle_inner(&snapshot, ImportMode::Replace, false)?;
        Ok(())
    }

    pub(crate) fn import_library_bundle_inner(
        &self,
        bundle: &LibraryBundle,
        mode: ImportMode,
        record_replace_revision: bool,
    ) -> Result<usize> {
        if !matches!(bundle.format_version, 1..=FORMAT_VERSION) {
            return Err(Error::InvalidParams(format!(
                "unsupported library format_version: {}",
                bundle.format_version
            )));
        }
        // A v1 archive carries positional references. Allocate each identity once,
        // reusing its alias when this library has already seen the same backup.
        if bundle.format_version == 1 {
            use rusqlite::OptionalExtension;

            let mut migrated: LibraryBundle =
                crate::store::decode(&serde_json::json!(bundle).to_string())?;
            for b in &mut migrated.bullets {
                if b.id
                    .split_once(':')
                    .is_some_and(|(_, key)| uuid::Uuid::parse_str(key).is_ok())
                {
                    continue;
                }
                if b.id != format!("{}:{}", b.entity_id, b.position) {
                    return Err(Error::InvalidParams(
                        "invalid positional bullet identity".into(),
                    ));
                }
                let mapped = self
                    .conn()
                    .query_row(
                        "SELECT id FROM identity_registry WHERE legacy=?1",
                        [&b.id],
                        |r| r.get::<_, String>(0),
                    )
                    .optional()?
                    .unwrap_or_else(|| format!("{}:{}", b.entity_id, crate::store::new_id()));
                migrated.extensions.identities.push((
                    mapped.clone(),
                    "bullet".into(),
                    false,
                    Some(b.id.clone()),
                ));

                b.id = mapped;
            }
            migrated.format_version = 2;
            return self.import_library_bundle_inner(&migrated, mode, record_replace_revision);
        }
        let current = bundle.format_version == FORMAT_VERSION;
        let full = current && bundle.extensions.documents.is_some();
        self.with_savepoint("ablebase_import", || {
            let pre_replace_json = if mode == ImportMode::Replace {
                let snapshot = if record_replace_revision {
                    let mut s = self.export_library_bundle(true)?;
                    Some(if full {
                        Replacement::capture(s)?
                    } else {
                        // Evidence-only imports leave the live revision log in place.
                        if let Some(archive) = &mut s.extensions.documents {
                            archive.revisions.clear();
                        }
                        serde_json::to_string(&s)?
                    })
                } else {
                    None
                };
                self.clear_library()?;
                snapshot
            } else {
                None
            };

            for (id, kind, retired, legacy) in &bundle.extensions.identities {
                let mut legacy = legacy.clone();
                if let Some(ref leg) = legacy {
                    let owned_elsewhere: bool = self.conn().query_row(
                        "SELECT EXISTS(SELECT 1 FROM identity_registry WHERE legacy=?1 AND id!=?2)",
                        rusqlite::params![leg, id],
                        |r| r.get(0),
                    )?;
                    if owned_elsewhere {
                        legacy = None;
                    }
                }
                let n = self.conn().execute(
                    "INSERT INTO identity_registry VALUES(?1,?2,?3,?4) ON CONFLICT(id) DO UPDATE SET legacy=coalesce(identity_registry.legacy,excluded.legacy) WHERE kind=excluded.kind AND (legacy IS NULL OR excluded.legacy IS NULL OR legacy=excluded.legacy)",
                    rusqlite::params![id, kind, retired, legacy],
                )?;
                if n == 0 {
                    return Err(Error::Conflict(format!("different identity provenance for {id}")));
                }
            }
            let mut n = 0usize;
            if let Some(p) = &bundle.profile {
                self.upsert_profile(p.clone())?;
                n += 1;
            }
            for e in &bundle.experience {
                self.upsert_experience(e.clone())?;
                n += 1;
            }
            for e in &bundle.education {
                self.upsert_education(e.clone())?;
                n += 1;
            }
            for e in &bundle.projects {
                self.upsert_project(e.clone())?;
                n += 1;
            }
            for e in &bundle.skills {
                self.upsert_skill(e.clone())?;
                n += 1;
            }
            for e in &bundle.awards {
                self.upsert_award(e.clone())?;
                n += 1;
            }
            for e in &bundle.certifications {
                self.upsert_certification(e.clone())?;
                n += 1;
            }
            for e in &bundle.classes {
                self.upsert_class(e.clone())?;
                n += 1;
            }
            for e in &bundle.publications {
                self.upsert_publication(e.clone())?;
                n += 1;
            }
            for (id,preset,data,fields,description) in &bundle.extensions.entries {
                if preset=="custom" {
                    self.write_entry(preset,id,&crate::store::decode::<serde_json::Value>(data)?)?;
                    n+=1;
                }
                self.conn().execute("UPDATE entry SET fields=?2,portfolio_description=?3 WHERE id=?1",rusqlite::params![id,fields,description])?;
            }
            for e in &bundle.bullets {
                self.upsert_bullet(e.clone())?;
                n += 1;
            }
            let mut sorted_links = bundle.links.clone();
            Db::sort_links_canonical_first(&mut sorted_links);
            for l in sorted_links {
                self.insert_canonical_link(l, true)?;
                n += 1;
            }
            if current && mode == ImportMode::Replace {
                if let Some(archive) = &bundle.extensions.documents {
                    self.restore_documents(archive, record_replace_revision)?;
                }
            }
            if let Some(pre) = pre_replace_json {
                self.record_revision(crate::revision::NewRevision {
                    action: "replace_import",
                    target_kind: "library",
                    target_id: "library",
                    field: full.then_some("full"),
                    old_value: Some(&pre),
                    new_value: None,
                    source: "api",
                })?;
            }
            Ok(n)
        })
    }

    fn with_savepoint<T>(&self, name: &str, f: impl FnOnce() -> Result<T>) -> Result<T> {
        self.conn()
            .execute_batch(&format!("SAVEPOINT {name};"))
            .map_err(Error::from)?;
        match f() {
            Ok(val) => match self
                .conn()
                .execute_batch(&format!("RELEASE SAVEPOINT {name};"))
            {
                Ok(()) => Ok(val),
                Err(e) => {
                    let _ = self.conn().execute_batch(&format!(
                        "ROLLBACK TO SAVEPOINT {name}; RELEASE SAVEPOINT {name};"
                    ));
                    Err(Error::from(e))
                }
            },
            Err(err) => {
                let _ = self.conn().execute_batch(&format!(
                    "ROLLBACK TO SAVEPOINT {name}; RELEASE SAVEPOINT {name};"
                ));
                Err(err)
            }
        }
    }

    fn clear_library(&self) -> Result<()> {
        // Order: dependents first, then entity tables from EntityKind.
        self.conn().execute(
            "UPDATE meta SET value='professional' WHERE key='default_template_id'",
            [],
        )?;
        let tables = [
            "resume",
            "template",
            "bullet_variant",
            "entity_link",
            "bullet",
            "entry",
        ];
        for table in tables {
            self.conn()
                .execute(&format!("DELETE FROM {table}"), [])
                .map_err(Error::from)?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ImportMode {
    Merge,
    Replace,
}

impl ImportMode {
    pub fn parse(s: &str) -> Result<Self> {
        match s {
            "merge" => Ok(Self::Merge),
            "replace" => Ok(Self::Replace),
            other => Err(Error::InvalidParams(format!(
                "mode must be merge|replace, got {other}"
            ))),
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ExportReceipt {
    id: String,
    resume_id: String,
    revision: u64,
    format: String,
    path: String,
    sha256: String,
    created_at: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct DocumentArchive {
    default_template_id: String,
    resumes: Vec<crate::document::Resume>,
    templates: Vec<(String, String, u64, String)>,
    variants: Vec<(String, String, String)>,
    history: Vec<(String, u64, String, String, String)>,
    receipts: Vec<ExportReceipt>,
    revisions: Vec<crate::revision::LibraryRevision>,
}

impl Db {
    fn document_archive(&self) -> Result<DocumentArchive> {
        let conn = self.conn();
        let ids = conn
            .prepare("SELECT id FROM resume ORDER BY id")?
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let resumes = ids
            .iter()
            .map(|id| self.resume(id))
            .collect::<Result<_>>()?;
        let default_template_id = conn.query_row(
            "SELECT value FROM meta WHERE key='default_template_id'",
            [],
            |row| row.get(0),
        )?;
        let templates = conn
            .prepare("SELECT id,name,revision,definition FROM template ORDER BY id")?
            .query_map([], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
            })?
            .collect::<rusqlite::Result<_>>()?;
        let variants = self.variant_rows(None)?;
        let history = conn.prepare(
            "SELECT resume_id,revision,stack,label,document FROM resume_history ORDER BY resume_id,revision"
        )?.query_map([], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?))
        })?.collect::<rusqlite::Result<_>>()?;
        let receipts = conn.prepare(
            "SELECT id,resume_id,revision,format,path,sha256,created_at FROM export_receipt ORDER BY id"
        )?.query_map([], |row| Ok(ExportReceipt {
            id:row.get(0)?, resume_id:row.get(1)?, revision:row.get(2)?, format:row.get(3)?,
            path:row.get(4)?, sha256:row.get(5)?, created_at:row.get(6)?,
        }))?.collect::<rusqlite::Result<_>>()?;
        let revisions = conn
            .prepare(
                "SELECT id,action,target_kind,target_id,field,old_value,new_value,source,created_at
             FROM library_revision ORDER BY id",
            )?
            .query_map([], crate::revision::LibraryRevision::from_row)?
            .collect::<rusqlite::Result<_>>()?;
        Ok(DocumentArchive {
            default_template_id,
            resumes,
            templates,
            variants,
            history,
            receipts,
            revisions,
        })
    }

    fn restore_documents(&self, archive: &DocumentArchive, restore_revisions: bool) -> Result<()> {
        use rusqlite::params;
        let conn = self.conn();
        for (id, name, revision, definition) in &archive.templates {
            if id.trim().is_empty() || crate::builder::STARTERS.iter().any(|t| t.0 == id) {
                return Err(Error::InvalidParams(format!(
                    "invalid custom template id: {id}"
                )));
            }
            crate::store::decode::<crate::template::Definition>(definition)?.into_outline()?;
            conn.execute(
                "INSERT INTO template VALUES(?1,?2,?3,?4)",
                params![id, name, revision, definition],
            )?;
        }
        self.set_default_template(&archive.default_template_id)?;
        self.restore_variants(&archive.variants)?;
        for resume in &archive.resumes {
            self.insert_resume(resume)?;
        }
        for (id, revision, stack, label, document) in &archive.history {
            crate::store::decode::<crate::document::Document>(document)?.validate()?;
            conn.execute(
                "INSERT INTO resume_history VALUES(?1,?2,?3,?4,?5)",
                params![id, revision, stack, label, document],
            )?;
        }
        for receipt in &archive.receipts {
            conn.execute(
                "INSERT INTO export_receipt VALUES(?1,?2,?3,?4,?5,?6,?7)",
                params![
                    receipt.id,
                    receipt.resume_id,
                    receipt.revision,
                    receipt.format,
                    receipt.path,
                    receipt.sha256,
                    receipt.created_at
                ],
            )?;
        }
        if restore_revisions {
            self.restore_revisions(&archive.revisions)?;
        }
        Ok(())
    }

    fn restore_revisions(&self, revisions: &[crate::revision::LibraryRevision]) -> Result<()> {
        let conn = self.conn();
        conn.execute("DELETE FROM library_revision", [])?;
        let mut insert = conn.prepare(
                "INSERT INTO library_revision(id,action,target_kind,target_id,field,old_value,new_value,source,created_at)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)"
            )?;
        for r in revisions {
            insert.execute(rusqlite::params![
                r.id,
                r.action,
                r.target_kind,
                r.target_id,
                r.field,
                r.old_value,
                r.new_value,
                r.source,
                r.created_at
            ])?;
        }
        Ok(())
    }
}

fn read_manifest(file: &mut File, limit: u64) -> std::io::Result<Vec<u8>> {
    file.rewind()?;
    let mut archive = ZipArchive::new(file)?;
    let entry = archive.by_name(MANIFEST)?;
    if entry.size() > limit {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "library manifest exceeds size limit",
        ));
    }
    let mut bytes = Vec::new();
    entry.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "library manifest exceeds size limit",
        ));
    }
    Ok(bytes)
}

pub fn export_zip(db: &Db, path: &Path, include_documents: bool) -> Result<()> {
    db.check_export_path(path)?;
    let tx = db.conn().unchecked_transaction()?;
    let bundle = db.export_library_bundle(include_documents)?;
    tx.commit()?;
    write_zip(&bundle, path)
}

pub(crate) fn write_zip(bundle: &LibraryBundle, path: &Path) -> Result<()> {
    let json = serde_json::to_vec_pretty(bundle)?;
    if json.len() as u64 > MAX_MANIFEST {
        return Err(Error::InvalidParams(
            "library manifest exceeds size limit".into(),
        ));
    }
    crate::files::publish(path, |file| {
        let mut zip = ZipWriter::new(&mut *file);
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        zip.start_file(MANIFEST, opts)?;
        zip.write_all(&json)?;
        zip.finish()?;
        if read_manifest(file, MAX_MANIFEST)? != json {
            return Err(std::io::Error::other("backup verification failed"));
        }
        Ok(())
    })
    .map_err(|e| Error::Internal(format!("write backup: {e}")))
}

pub(crate) fn read_zip(path: &Path) -> Result<Vec<u8>> {
    let mut file = File::open(path)
        .map_err(|e| Error::InvalidParams(format!("open library zip '{}': {e}", path.display())))?;
    let bytes = read_manifest(&mut file, MAX_MANIFEST)
        .map_err(|e| Error::InvalidParams(format!("invalid library zip: {e}")))?;
    Ok(bytes)
}

pub fn import_zip(db: &Db, path: &Path, mode: ImportMode) -> Result<usize> {
    let bundle: LibraryBundle = serde_json::from_slice(&read_zip(path)?)
        .map_err(|e| Error::InvalidParams(e.to_string()))?;
    db.import_library_bundle(&bundle, mode)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn oversized_manifest_and_invalid_template_leave_destination_unchanged() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("oversized.zip");
        let mut zip = ZipWriter::new(File::create(&path).unwrap());
        zip.start_file(
            MANIFEST,
            SimpleFileOptions::default().compression_method(CompressionMethod::Deflated),
        )
        .unwrap();
        std::io::copy(&mut std::io::repeat(0).take(MAX_MANIFEST + 1), &mut zip).unwrap();
        zip.finish().unwrap();
        let db = Db::open_in_memory().unwrap();
        db.entry_write(
            &serde_json::json!({"preset":"project","data":{"name":"Keep"}}),
            true,
        )
        .unwrap();
        let snapshot = || serde_json::to_value(db.export_library_bundle(true).unwrap()).unwrap();
        let before = snapshot();
        let error = import_zip(&db, &path, ImportMode::Replace).unwrap_err();
        assert!(error.to_string().contains("manifest exceeds size limit"));
        assert_eq!(snapshot(), before);

        let mut bundle = Db::open_in_memory()
            .unwrap()
            .export_library_bundle(true)
            .unwrap();
        bundle
            .extensions
            .documents
            .as_mut()
            .unwrap()
            .templates
            .push(("custom".into(), "Corrupt".into(), 1, "invalid".into()));
        assert!(db
            .import_library_bundle(&bundle, ImportMode::Replace)
            .is_err());
        assert_eq!(snapshot(), before);
    }

    #[test]
    fn full_replace_reverts_destination_revision_history() {
        let dir = tempdir().unwrap();
        let destination = Db::create(&dir.path().join("destination.db")).unwrap();
        let source = Db::open_in_memory().unwrap();
        for (db, target) in [(&destination, "original"), (&source, "incoming")] {
            db.record_revision(crate::revision::NewRevision {
                action: "entry_update",
                target_kind: "entry",
                target_id: target,
                field: None,
                old_value: Some("{}"),
                new_value: None,
                source: "api",
            })
            .unwrap();
        }
        let bundle = source.export_library_bundle(true).unwrap();
        destination
            .import_library_bundle(&bundle, ImportMode::Replace)
            .unwrap();
        assert_eq!(destination.get_revision(1).unwrap().target_id, "incoming");
        let replace = destination.list_revisions(Some("library"), 1).unwrap()[0].id;
        destination
            .import_library_bundle(&bundle, ImportMode::Replace)
            .unwrap();
        let second = destination.list_revisions(Some("library"), 1).unwrap()[0].id;
        let p2 = destination.preview_revert(second).unwrap();
        destination
            .revert_revision_checked(second, p2["preview_id"].as_str().unwrap(), false)
            .unwrap();
        let p1 = destination.preview_revert(replace).unwrap();
        destination
            .revert_revision_checked(replace, p1["preview_id"].as_str().unwrap(), false)
            .unwrap();
        assert_eq!(destination.get_revision(1).unwrap().target_id, "original");
        assert_eq!(
            destination.list_revisions(None, 10).unwrap()[0].action,
            "revert"
        );
    }

    #[test]
    fn roundtrip_zip() {
        let db = Db::open_in_memory().unwrap();
        db.upsert_profile(Profile {
            id: "profile".into(),
            full_name: "Alex".into(),
            headline: None,
            email: None,
            phone: None,
            location: None,
            links: serde_json::json!({}),
            summary: None,
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_skill(Skill {
            id: "skills/languages/python".into(),
            name: "Python".into(),
            category: Some("languages".into()),
            heading: None,
            skill_kind: "skill".into(),
            years: None,
            started: None,
            notes: None,
            keywords: vec!["python".into()],
            tags: vec![],
            aliases: vec![],
            case_sensitive: false,
            needs_context: vec![],
            exclude: false,
            exclude_from_portfolio: None,
            sort_hint: 0,
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_certification(Certification {
            id: "certifications/aws-cloud-practitioner".into(),
            name: "AWS Certified Cloud Practitioner".into(),
            issuer: Some("Amazon Web Services".into()),
            date: Some("2025-03".into()),
            expires: Some("2028-03".into()),
            credential_id: Some("AWS-CCP-DEMO-0001".into()),
            url: None,
            notes: None,
            keywords: vec!["aws".into()],
            tags: vec![],
            exclude: false,
            exclude_from_portfolio: None,
            sort_hint: 0,
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_entity_link(EntityLink {
            from_id: "certifications/aws-cloud-practitioner".into(),
            to_id: "skills/languages/python".into(),
            rel: "skills".into(),
        })
        .unwrap();

        let dir = tempdir().unwrap();
        let path = dir.path().join("lib.zip");
        export_zip(&db, &path, false).unwrap();

        let mut file = File::open(&path).unwrap();
        assert!(read_manifest(&mut file, 32).is_err());
        let raw = read_manifest(&mut file, MAX_MANIFEST).unwrap();
        let json: serde_json::Value = serde_json::from_slice(&raw).unwrap();
        assert_eq!(json["format_version"], 3);
        let db2 = Db::open_in_memory().unwrap();
        let n = import_zip(&db2, &path, ImportMode::Replace).unwrap();
        assert!(n >= 4);
        assert_eq!(db2.get_profile().unwrap().full_name, "Alex");
        assert_eq!(
            db2.get_skill("skills/languages/python").unwrap().name,
            "Python"
        );
        assert_eq!(
            db2.get_certification("certifications/aws-cloud-practitioner")
                .unwrap()
                .issuer
                .as_deref(),
            Some("Amazon Web Services")
        );
        assert_eq!(db2.list_entity_links(None).unwrap().len(), 1);
    }

    #[test]
    fn zip_import_deduplicates_two_direction_links_including_skill_pairs() {
        let dir = tempdir().unwrap();
        let zip_path = dir.path().join("dual-links.zip");
        let manifest = serde_json::json!({
            "format_version": 2,
            "exported_at": "2026-01-01T00:00:00Z",
            "profile": {
                "id": "profile",
                "full_name": "Alex",
                "email": null,
                "phone": null,
                "location": null,
                "links": [],
                "summary": null
            },
            "skills": [
                { "id": "skills/b", "name": "B" },
                { "id": "skills/a", "name": "A" }
            ],
            "projects": [
                { "id": "projects/demo", "name": "Demo" }
            ],
            "links": [
                { "from_id": "projects/demo", "to_id": "skills/a", "rel": "tools" },
                { "from_id": "skills/a", "to_id": "projects/demo", "rel": "skills" },
                { "from_id": "skills/b", "to_id": "skills/a", "rel": "related" },
                { "from_id": "skills/a", "to_id": "skills/b", "rel": "skills" }
            ]
        });
        {
            use std::io::Write;
            let file = std::fs::File::create(&zip_path).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            zip.start_file(
                "ablebase-library.json",
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
            zip.write_all(manifest.to_string().as_bytes()).unwrap();
            zip.finish().unwrap();
        }

        let db = Db::open_in_memory().unwrap();
        import_zip(&db, &zip_path, ImportMode::Replace).unwrap();

        let raw_count: i64 = db
            .conn()
            .query_row("SELECT COUNT(*) FROM entity_link", [], |r| r.get(0))
            .unwrap();
        assert_eq!(raw_count, 2);
        assert_eq!(
            db.list_entity_links(None).unwrap(),
            vec![
                EntityLink {
                    from_id: "skills/a".into(),
                    to_id: "projects/demo".into(),
                    rel: "skills".into(),
                },
                EntityLink {
                    from_id: "skills/a".into(),
                    to_id: "skills/b".into(),
                    rel: "skills".into(),
                },
            ]
        );
    }
}
