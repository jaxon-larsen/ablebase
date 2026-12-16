//! JSON zip library import/export — docs/cli.md / docs/schema.md

use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::db::Db;
use crate::error::{Error, Result};
use crate::models::*;

const MANIFEST: &str = "ablebase-library.json";
const FORMAT_VERSION: i64 = 2;

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Extensions {
    // Preserve tombstones even on replace. An identity may never change kind.
    identities: Vec<(String, String, bool, Option<String>)>,
    entries: Vec<(String, String, String, String, Option<String>)>,
    state: Vec<(String, String, String)>,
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
    #[serde(default)]
    pub jobs: Vec<Job>,
    #[serde(default)]
    pub selections: Vec<Selection>,
    #[serde(default, deserialize_with = "deserialize_migrated_settings")]
    pub settings: Option<LibrarySettings>,
}

impl Db {
    pub fn export_library_bundle(&self, include_jobs: bool) -> Result<LibraryBundle> {
        Ok(LibraryBundle {
            format_version: FORMAT_VERSION,
            extensions: Extensions{
                identities:self.conn().prepare("SELECT id,kind,retired,legacy FROM identity_registry ORDER BY id")?.query_map([],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?)))?.collect::<rusqlite::Result<_>>()?,
                entries:self.conn().prepare("SELECT id,preset,CASE WHEN preset='custom' THEN data ELSE '{}' END,fields,portfolio_description FROM entry ORDER BY id")?.query_map([],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?)))?.collect::<rusqlite::Result<_>>()?,
                state:self.conn().prepare("SELECT collection,key,value FROM builder_state WHERE ?1 OR collection='preset' ORDER BY collection,key")?.query_map([include_jobs],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?.collect::<rusqlite::Result<_>>()?,
            },
            profile: self.get_profile().ok(),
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
            jobs: if include_jobs {
                self.list_jobs()?
            } else {
                vec![]
            },
            selections: if include_jobs {
                self.list_selections()?
            } else {
                vec![]
            },
            settings: Some(self.get_settings()?),
        })
    }

    pub fn import_library_bundle(
        &self,
        bundle: &LibraryBundle,
        mode: ImportMode,
        include_settings: Option<bool>,
    ) -> Result<usize> {
        self.with_immediate_tx(|| {
            self.import_library_bundle_inner(bundle, mode, include_settings, true)
        })
    }

    pub(crate) fn import_library_bundle_inner(
        &self,
        bundle: &LibraryBundle,
        mode: ImportMode,
        include_settings: Option<bool>,
        record_replace_revision: bool,
    ) -> Result<usize> {
        if !matches!(bundle.format_version, 1 | FORMAT_VERSION) {
            return Err(Error::InvalidParams(format!(
                "unsupported library format_version: {}",
                bundle.format_version
            )));
        }
        // A v1 archive carries positional references. Allocate each identity once,
        // reusing its alias when this library has already seen the same backup.
        if bundle.format_version == 1 {
            use rusqlite::OptionalExtension;
            let mut aliases = std::collections::HashMap::new();
            let mut migrated: LibraryBundle =
                crate::store::decode(&serde_json::json!(bundle).to_string())?;
            for b in &mut migrated.bullets {
                if b.id
                    .split_once(':')
                    .is_some_and(|(_, key)| uuid::Uuid::parse_str(key).is_ok())
                {
                    continue;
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
                aliases.insert(b.id.clone(), mapped.clone());
                b.id = mapped;
            }
            for selection in &mut migrated.selections {
                let mut v = serde_json::json!(&*selection);
                crate::revision::rewrite_ids(&mut v, &aliases);
                *selection = crate::store::decode(&v.to_string())?;
            }
            migrated.format_version = FORMAT_VERSION;
            return self.import_library_bundle_inner(
                &migrated,
                mode,
                include_settings,
                record_replace_revision,
            );
        }
        let validated_settings = match &bundle.settings {
            Some(s) => {
                let mut cloned = s.clone();
                // Backups from older versions may carry legacy values; load tolerantly.
                cloned.normalize_for_load()?;
                Some(cloned)
            }
            None => None,
        };

        self.with_savepoint("ablebase_import", || {
            let pre_replace_json = if mode == ImportMode::Replace {
                let snapshot = if record_replace_revision {
                    let s = self.export_library_bundle(true)?;
                    Some(serde_json::to_string(&s).map_err(|e| {
                        Error::Internal(format!("serialize pre-replace snapshot: {e}"))
                    })?)
                } else {
                    None
                };
                self.clear_library()?;
                match &validated_settings {
                    Some(s) => {
                        self.upsert_settings(s)?;
                    }
                    None => {
                        self.delete_settings()?;
                    }
                }
                snapshot
            } else {
                if let Some(s) = &validated_settings {
                    let should_apply = match include_settings {
                        Some(flag) => flag,
                        None => !self.has_settings()?,
                    };
                    if should_apply {
                        self.upsert_settings(s)?;
                    }
                }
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
            for (collection,key,value) in &bundle.extensions.state {
                self.set_state(collection,key,&crate::store::decode(value)?)?;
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
            for e in &bundle.bullets {
                self.upsert_bullet(e.clone())?;
                n += 1;
            }
            for (id,preset,data,fields,description) in &bundle.extensions.entries {
                if preset=="custom" {
                    self.write_entry(preset,id,&crate::store::decode::<serde_json::Value>(data)?)?;
                    n+=1;
                }
                self.conn().execute("UPDATE entry SET fields=?2,portfolio_description=?3 WHERE id=?1",rusqlite::params![id,fields,description])?;
            }
            let mut sorted_links = bundle.links.clone();
            Db::sort_links_canonical_first(&mut sorted_links);
            for l in sorted_links {
                self.insert_canonical_link(l, true)?;
                n += 1;
            }
            let preserve_updated_at = mode == ImportMode::Replace;
            for e in &bundle.jobs {
                self.write_job(e.clone(), preserve_updated_at)?;
                n += 1;
            }
            for e in &bundle.selections {
                self.write_selection(e.clone(), preserve_updated_at)?;
                n += 1;
            }
            if let Some(pre) = pre_replace_json {
                self.record_revision(crate::revision::NewRevision {
                    action: "replace_import",
                    target_kind: "library",
                    target_id: "library",
                    field: None,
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
        let tables = [
            "render",
            "selection",
            "job",
            "entity_link",
            "bullet",
            "entry",
            "builder_state",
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

pub fn export_zip(db: &Db, path: &Path, include_jobs: bool) -> Result<()> {
    let bundle = db.export_library_bundle(include_jobs)?;
    let json = serde_json::to_vec_pretty(&bundle).map_err(|e| Error::Internal(e.to_string()))?;
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| Error::Internal(format!("create export dir: {e}")))?;
        }
    }
    let file = File::create(path).map_err(|e| Error::Internal(e.to_string()))?;
    let mut zip = ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    zip.start_file(MANIFEST, opts)
        .map_err(|e| Error::Internal(e.to_string()))?;
    zip.write_all(&json)
        .map_err(|e| Error::Internal(e.to_string()))?;
    zip.finish().map_err(|e| Error::Internal(e.to_string()))?;
    Ok(())
}

pub fn import_zip(
    db: &Db,
    path: &Path,
    mode: ImportMode,
    include_settings: Option<bool>,
) -> Result<usize> {
    // The archive is user-supplied input: unreadable / corrupt zips are the caller's problem.
    let file = File::open(path)
        .map_err(|e| Error::InvalidParams(format!("open library zip '{}': {e}", path.display())))?;
    let mut zip = ZipArchive::new(file).map_err(|e| {
        Error::InvalidParams(format!("invalid library zip '{}': {e}", path.display()))
    })?;
    let mut entry = zip
        .by_name(MANIFEST)
        .map_err(|e| Error::InvalidParams(format!("zip missing {MANIFEST}: {e}")))?;
    let mut buf = String::new();
    entry
        .read_to_string(&mut buf)
        .map_err(|e| Error::InvalidParams(format!("corrupt library zip entry {MANIFEST}: {e}")))?;
    let bundle: LibraryBundle =
        serde_json::from_str(&buf).map_err(|e| Error::InvalidParams(e.to_string()))?;
    db.import_library_bundle(&bundle, mode, include_settings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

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

        let db2 = Db::open_in_memory().unwrap();
        let n = import_zip(&db2, &path, ImportMode::Replace, None).unwrap();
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
    fn zip_preserves_and_merges_settings() {
        let db = Db::open_in_memory().unwrap();
        let mut settings = LibrarySettings::preset("tech-starter").unwrap();
        settings.render.paper_size = PaperSize::A4;
        settings.render.accent_color = "#224466".into();
        db.upsert_settings(&settings).unwrap();

        let dir = tempdir().unwrap();
        let path = dir.path().join("with_settings.zip");
        export_zip(&db, &path, false).unwrap();

        // Replace into fresh DB imports settings
        let db_replace = Db::open_in_memory().unwrap();
        import_zip(&db_replace, &path, ImportMode::Replace, None).unwrap();
        assert_eq!(db_replace.get_settings().unwrap(), settings);

        // Merge into DB with existing settings preserves existing unless include_settings=true
        let db_merge = Db::open_in_memory().unwrap();
        let mut existing = LibrarySettings::neutral_default();
        existing.render.font_preset = FontPreset::Serif;
        db_merge.upsert_settings(&existing).unwrap();

        import_zip(&db_merge, &path, ImportMode::Merge, None).unwrap();
        assert_eq!(
            db_merge.get_settings().unwrap().render.font_preset,
            FontPreset::Serif
        );
        assert_eq!(
            db_merge.get_settings().unwrap().render.paper_size,
            PaperSize::UsLetter
        );

        import_zip(&db_merge, &path, ImportMode::Merge, Some(true)).unwrap();
        assert_eq!(db_merge.get_settings().unwrap(), settings);
    }

    #[test]
    fn backup_restore_preserves_saved_job_and_draft_dates() {
        let db = Db::open_in_memory().unwrap();
        let job: Job = serde_json::from_value(serde_json::json!({
            "id": "job/example",
            "jd_text": "Data engineer",
            "created_at": "2025-04-01T00:00:00Z"
        }))
        .unwrap();
        let draft: Selection = serde_json::from_value(serde_json::json!({
            "id": "selection/example",
            "job_id": "job/example",
            "label": "Reviewed draft",
            "page_target": 1,
            "included": {},
            "presentation": { "file_kind": "docx" },
            "created_at": "2025-04-02T00:00:00Z"
        }))
        .unwrap();
        db.upsert_job(job).unwrap();
        db.upsert_selection(draft).unwrap();
        db.conn()
            .execute_batch(
                "UPDATE job SET updated_at = '2025-04-03T00:00:00Z';
                 UPDATE selection SET updated_at = '2025-04-04T00:00:00Z';",
            )
            .unwrap();

        let dir = tempdir().unwrap();
        let path = dir.path().join("backup.zip");
        export_zip(&db, &path, true).unwrap();
        let restored = Db::open_in_memory().unwrap();
        import_zip(&restored, &path, ImportMode::Replace, Some(true)).unwrap();

        let job = restored.get_job("job/example").unwrap();
        let draft = restored.get_selection("selection/example").unwrap();
        assert_eq!(job.created_at, "2025-04-01T00:00:00Z");
        assert_eq!(draft.created_at, "2025-04-02T00:00:00Z");
        assert_eq!(job.updated_at, "2025-04-03T00:00:00Z");
        assert_eq!(draft.updated_at, "2025-04-04T00:00:00Z");
        assert_eq!(draft.presentation.file_kind, Some(ResumeFileKind::Docx));

        restored.upsert_job(job).unwrap();
        restored.upsert_selection(draft).unwrap();
        assert_ne!(
            restored.get_job("job/example").unwrap().updated_at,
            "2025-04-03T00:00:00Z"
        );
        assert_ne!(
            restored
                .get_selection("selection/example")
                .unwrap()
                .updated_at,
            "2025-04-04T00:00:00Z"
        );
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
        import_zip(&db, &zip_path, ImportMode::Replace, None).unwrap();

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
