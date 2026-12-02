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
const FORMAT_VERSION: i64 = 1;

#[derive(Debug, Serialize, Deserialize)]
pub struct LibraryBundle {
    pub format_version: i64,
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
    #[serde(default)]
    pub settings: Option<LibrarySettings>,
}

impl Db {
    pub fn export_library_bundle(&self, include_jobs: bool) -> Result<LibraryBundle> {
        Ok(LibraryBundle {
            format_version: FORMAT_VERSION,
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
        if bundle.format_version != FORMAT_VERSION {
            return Err(Error::InvalidParams(format!(
                "unsupported library format_version: {}",
                bundle.format_version
            )));
        }
        let validated_settings = match &bundle.settings {
            Some(s) => {
                let mut cloned = s.clone();
                cloned.normalize_and_validate()?;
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
            for l in &bundle.links {
                self.upsert_entity_link(l.clone())?;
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
        for table in [
            "render",
            "selection",
            "job",
            "entity_link",
            "bullet",
            "publication",
            "class",
            "certification",
            "award",
            "skill",
            "project",
            "education",
            "experience",
            "profile",
        ] {
            self.conn()
                .execute(&format!("DELETE FROM {table}"), [])
                .map_err(Error::from)?;
        }
        Ok(())
    }

    pub fn list_jobs(&self) -> Result<Vec<Job>> {
        let mut stmt = self.conn().prepare(
            "SELECT id, title, company, source_url, jd_text, mode, created_at, updated_at FROM job ORDER BY id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(Job {
                id: r.get(0)?,
                title: r.get(1)?,
                company: r.get(2)?,
                source_url: r.get(3)?,
                jd_text: r.get(4)?,
                mode: r.get(5)?,
                created_at: r.get(6)?,
                updated_at: r.get(7)?,
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Error::from)
    }

    pub fn list_selections(&self) -> Result<Vec<Selection>> {
        let mut stmt = self.conn().prepare(
            "SELECT id, job_id, label, page_target, included_json, score_snapshot, presentation_json, created_at, updated_at
             FROM selection ORDER BY id",
        )?;
        let rows = stmt.query_map([], |r| {
            let included_s: String = r.get(4)?;
            let score_s: Option<String> = r.get(5)?;
            let presentation_s: String = r.get(6)?;
            Ok(Selection {
                id: r.get(0)?,
                job_id: r.get(1)?,
                label: r.get(2)?,
                page_target: r.get(3)?,
                included: serde_json::from_str(&included_s).unwrap_or_default(),
                score_snapshot: score_s.and_then(|s| serde_json::from_str(&s).ok()),
                presentation: serde_json::from_str(&presentation_s).unwrap_or_default(),
                created_at: r.get(7)?,
                updated_at: r.get(8)?,
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Error::from)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
    let file = File::open(path).map_err(|e| Error::Internal(e.to_string()))?;
    let mut zip = ZipArchive::new(file).map_err(|e| Error::Internal(e.to_string()))?;
    let mut entry = zip
        .by_name(MANIFEST)
        .map_err(|e| Error::InvalidParams(format!("zip missing {MANIFEST}: {e}")))?;
    let mut buf = String::new();
    entry
        .read_to_string(&mut buf)
        .map_err(|e| Error::Internal(e.to_string()))?;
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
}
