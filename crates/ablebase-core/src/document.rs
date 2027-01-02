//! Saved wording belongs to the document. Source IDs are advisory, never foreign keys.
use crate::{
    builder::Style,
    store::{decode, new_id},
    timeutil::now_iso,
    Db, Error, Result,
};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Resume {
    pub resume_id: String,
    pub revision: u64,
    pub label: String,
    pub created_at: String,
    pub updated_at: String,
    pub document: Document,
}

/// Current wording of dates and statuses copied from the Library. Zero is raw text.
pub const PRESENTATION: u32 = 1;

fn is_zero(n: &u32) -> bool {
    *n == 0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Document {
    #[serde(default)]
    pub contact_baseline: Option<Contact>,
    pub version: u32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub presentation: u32,
    #[serde(deserialize_with = "crate::template::deserialize_pages")]
    pub page_target: u32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub strict_fit: bool,
    pub style: Style,
    pub profile: BTreeMap<String, String>,
    #[serde(default)]
    pub profile_links: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hidden_contact: Vec<String>,
    pub posting: Option<String>,
    pub confirmed_skills: Option<Vec<String>>,
    pub required_skills: Vec<String>,
    pub sections: Vec<Section>,
    pub acknowledgments: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Contact {
    pub fields: BTreeMap<String, String>,
    pub links: BTreeMap<String, String>,
}

impl Document {
    pub fn placements(&self) -> impl Iterator<Item = &Placement> {
        self.sections
            .iter()
            .flat_map(|s| &s.placements)
            .flat_map(|p| std::iter::once(p).chain(&p.children))
    }
    pub fn visible(&self) -> impl Iterator<Item = &Placement> {
        self.sections
            .iter()
            .filter(|s| !s.hidden)
            .flat_map(|s| &s.placements)
            .filter(|p| !p.hidden)
            .flat_map(|p| std::iter::once(p).chain(p.children.iter().filter(|c| !c.hidden)))
    }
}

pub type Section = crate::builder::Section<Placement>;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Placement {
    pub id: String,
    pub source_id: Option<String>,
    pub variant_id: Option<String>,
    pub kind: String,
    pub hidden: bool,
    pub manual: bool,
    pub fields: BTreeMap<String, String>,
    pub links: BTreeMap<String, String>,
    pub children: Vec<Placement>,
}

impl Document {
    pub fn validate(&self) -> Result<()> {
        self.style.validate()?;
        if self.strict_fit && self.page_target == 0 {
            return Err(Error::InvalidParams(
                "Require PDF to fit needs a positive page target".into(),
            ));
        }
        if self.version != 1
            || self.presentation > PRESENTATION
            || self.posting.as_ref().is_some_and(|s| s.trim().is_empty())
            || self.posting.is_some() != self.confirmed_skills.is_some()
        {
            return Err(Error::InvalidParams(
                "invalid document version or posting confirmation".into(),
            ));
        }
        validate_links("profile", &self.profile_links)?;
        let mut ids = HashSet::from(["profile", "profile/contact"]);
        for section in &self.sections {
            check_id(&section.id, &mut ids)?;
            section.validate_limits()?;
            if section.title.trim().is_empty() {
                return Err(Error::InvalidParams(format!(
                    "{}.title cannot be blank",
                    section.id
                )));
            }
            for item in &section.placements {
                item.validate(None, &mut ids)?;
            }
        }
        Ok(())
    }
}

fn check_id<'a>(id: &'a str, ids: &mut HashSet<&'a str>) -> Result<()> {
    if id.is_empty() || id.chars().any(|c| c.is_control() || c.is_whitespace()) || !ids.insert(id) {
        return Err(Error::InvalidParams(format!(
            "invalid or duplicate id: {id}"
        )));
    }
    Ok(())
}

fn validate_links(id: &str, links: &BTreeMap<String, String>) -> Result<()> {
    for (label, url) in links {
        let lower = url.to_ascii_lowercase();
        let valid = ["https://", "http://", "mailto:"].iter().any(|prefix| {
            lower
                .strip_prefix(prefix)
                .is_some_and(|rest| !rest.is_empty() && !rest.starts_with('/'))
        });
        if !valid
            || label.trim().is_empty()
            || url.chars().any(|c| c.is_whitespace() || c.is_control())
        {
            return Err(Error::InvalidParams(format!(
                "{id}.links: invalid link {label}"
            )));
        }
    }
    Ok(())
}

impl Placement {
    fn validate<'a>(&'a self, parent: Option<&str>, ids: &mut HashSet<&'a str>) -> Result<()> {
        check_id(&self.id, ids)?;
        validate_links(&self.id, &self.links)?;
        let required = match (parent, self.kind.as_str()) {
            (None, "role" | "entry" | "skill_group") => "title",
            (None | Some("skill_group"), "skill") => "name",
            (None | Some("role" | "entry"), "bullet") | (None, "paragraph") => "text",
            _ => {
                return Err(Error::InvalidParams(format!(
                    "{}.kind: invalid placement {}",
                    self.id, self.kind
                )))
            }
        };
        if self
            .fields
            .get(required)
            .is_none_or(|s| s.trim().is_empty())
        {
            return Err(Error::InvalidParams(format!(
                "{}.fields.{required} cannot be blank",
                self.id
            )));
        }
        if self.variant_id.is_some() && (self.kind != "bullet" || self.source_id.is_none()) {
            return Err(Error::InvalidParams(format!(
                "{}.variant_id requires a source bullet",
                self.id
            )));
        }
        for child in &self.children {
            child.validate(Some(&self.kind), ids)?;
        }
        Ok(())
    }
}

impl Db {
    pub fn create_variant(&self, bullet: &str, text: &str) -> Result<String> {
        let id = new_id();
        self.get_bullet(bullet)?;
        self.conn().execute(
            "INSERT INTO bullet_variant(id,bullet_id,text) VALUES(?1,?2,?3)",
            params![id, bullet, text],
        )?;
        self.record_revision(crate::revision::NewRevision {
            action: "alternative",
            target_kind: "bullet",
            target_id: bullet,
            field: Some(&id),
            old_value: None,
            new_value: Some(&serde_json::to_string(text)?),
            source: "resume",
        })?;
        Ok(id)
    }

    pub fn variant_rows(&self, source: Option<&str>) -> Result<Vec<(String, String, String)>> {
        let mut stmt = self.conn().prepare(
            "SELECT id,bullet_id,text FROM bullet_variant WHERE ?1 IS NULL OR bullet_id=?1
             OR bullet_id IN (SELECT id FROM bullet WHERE entity_id=?1) ORDER BY id",
        )?;
        let rows = stmt.query_map([source], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub(crate) fn restore_variants(&self, variants: &[(String, String, String)]) -> Result<()> {
        let mut stmt = self
            .conn()
            .prepare("INSERT INTO bullet_variant(id,bullet_id,text) VALUES(?1,?2,?3)")?;
        for (id, bullet, text) in variants {
            stmt.execute(params![id, bullet, text])?;
        }
        Ok(())
    }

    pub fn variants(&self, id: &str) -> Result<BTreeMap<String, String>> {
        let mut stmt = self
            .conn()
            .prepare("SELECT id,text FROM bullet_variant WHERE bullet_id=?1 ORDER BY id")?;
        let rows = stmt.query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn default_template_id(&self) -> Result<String> {
        Ok(self.conn().query_row(
            "SELECT value FROM meta WHERE key='default_template_id'",
            [],
            |row| row.get(0),
        )?)
    }

    pub fn record_receipt(
        &self,
        resume: &Resume,
        format: &str,
        path: &std::path::Path,
        hash: &str,
    ) -> Result<String> {
        let id = new_id();
        self.conn().execute(
            "INSERT INTO export_receipt(id,resume_id,revision,format,path,sha256,created_at)
             VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![
                id,
                resume.resume_id,
                resume.revision,
                format,
                path.to_string_lossy(),
                hash,
                now_iso()
            ],
        )?;
        Ok(id)
    }

    pub fn create_resume(&self, label: String, document: Document) -> Result<Resume> {
        let now = now_iso();
        let resume = Resume {
            resume_id: new_id(),
            revision: 1,
            label,
            created_at: now.clone(),
            updated_at: now,
            document,
        };
        self.insert_resume(&resume)?;
        Ok(resume)
    }

    pub(crate) fn insert_resume(&self, resume: &Resume) -> Result<()> {
        resume.document.validate()?;
        if resume.label.trim().is_empty() || resume.resume_id.trim().is_empty() {
            return Err(Error::InvalidParams("missing resume id or label".into()));
        }
        self.conn().execute(
            "INSERT INTO resume(id,revision,label,created_at,updated_at,document)
             VALUES (?1,?2,?3,?4,?5,?6)",
            params![
                resume.resume_id,
                resume.revision,
                resume.label,
                resume.created_at,
                resume.updated_at,
                serde_json::to_string(&resume.document)?
            ],
        )?;
        Ok(())
    }

    pub fn resume(&self, id: &str) -> Result<Resume> {
        let (revision, label, created_at, updated_at, raw) = self
            .conn()
            .query_row(
                "SELECT revision,label,created_at,updated_at,document FROM resume WHERE id=?1",
                [id],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get::<_, String>(4)?,
                    ))
                },
            )
            .optional()?
            .ok_or_else(|| Error::NotFound(id.into()))?;
        let document: Document = decode(&raw)?;
        document.validate()?;
        Ok(Resume {
            resume_id: id.into(),
            revision,
            label,
            created_at,
            updated_at,
            document,
        })
    }

    pub fn save_resume(
        &self,
        id: &str,
        expected_revision: u64,
        document: &Document,
    ) -> Result<Resume> {
        self.change_resume(id, expected_revision, |r| {
            r.document = document.clone();
            Ok(())
        })
    }

    pub fn change_resume(
        &self,
        id: &str,
        expected_revision: u64,
        change: impl FnOnce(&mut Resume) -> Result<()>,
    ) -> Result<Resume> {
        self.with_immediate_tx(|| {
            let mut current = self.resume(id)?;
            if current.revision != expected_revision {
                return Err(Error::Conflict("stale resume revision".into()));
            }
            change(&mut current)?;
            current.document.validate()?;
            if current.label.trim().is_empty(){return Err(Error::InvalidParams("blank label".into()));}
            let conn = self.conn();
            conn.execute(
                "DELETE FROM resume_history WHERE resume_id=?1 AND stack='redo'", [id],
            )?;
            conn.execute(
                "INSERT INTO resume_history SELECT id,revision,'undo',label,document
                 FROM resume WHERE id=?1", [id],
            )?;
            conn.execute(
                "DELETE FROM resume_history WHERE resume_id=?1 AND revision NOT IN
                 (SELECT revision FROM resume_history WHERE resume_id=?1 ORDER BY revision DESC LIMIT 100)",
                [id],
            )?;
            conn.execute(
                "UPDATE resume SET revision=revision+1,updated_at=?2,document=?3,label=?4 WHERE id=?1",
                params![id, now_iso(), serde_json::to_string(&current.document)?,current.label],
            )?;
            self.resume(id)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draft_round_trip_and_stale_save() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.db");
        let db = Db::open(&path).unwrap();
        let mut doc = Document {
            contact_baseline: None,
            hidden_contact: vec![],
            version: 1,
            presentation: 0,
            page_target: 1,
            strict_fit: false,
            style: Style::default(),
            profile: BTreeMap::new(),
            profile_links: BTreeMap::new(),
            posting: Some("Example".into()),
            confirmed_skills: Some(vec![]),
            required_skills: vec![],
            acknowledgments: vec![],
            sections: vec![Section {
                id: "roles".into(),
                title: "Experience".into(),
                hidden: false,
                sources: vec![],
                placements: vec![Placement {
                    id: "role".into(),
                    source_id: None,
                    variant_id: None,
                    kind: "role".into(),
                    hidden: false,
                    manual: true,
                    fields: BTreeMap::from([("title".into(), "Engineer".into())]),
                    links: BTreeMap::new(),
                    children: vec![],
                }],
                ..Default::default()
            }],
        };
        let id = db
            .create_resume("Demo".into(), doc.clone())
            .unwrap()
            .resume_id;
        doc.sections[0].title = "Roles".into();
        db.save_resume(&id, 1, &doc).unwrap();
        assert!(db.save_resume(&id, 1, &doc).is_err());
        drop(db);
        let db = Db::open(&path).unwrap();
        let saved = db.resume(&id).unwrap();
        assert_eq!(saved.revision, 2);
        assert_eq!(saved.document.sections[0].title, "Roles");
        assert_eq!(
            saved.document.sections[0].placements[0].fields["title"],
            "Engineer"
        );
        assert_eq!(saved.document.confirmed_skills, Some(vec![]));
        let zip = dir.path().join("full.zip");
        db.conn().execute_batch(
            "INSERT INTO entry(id,preset,data) VALUES('projects/demo','project','{\"id\":\"projects/demo\",\"name\":\"Demo\"}');
             INSERT INTO bullet(id,entity_id,entity_kind,position,text) VALUES('projects/demo:original','projects/demo','project',0,'Primary');
             INSERT INTO bullet_variant VALUES('alternate','projects/demo:original','Alternative');
             INSERT INTO library_revision(action,target_kind,target_id,created_at) VALUES('create','project','projects/demo','2026-01-01');"
        ).unwrap();
        db.conn().execute(
            "INSERT INTO export_receipt VALUES('receipt',?1,2,'pdf','demo.pdf',?2,'2026-01-01')",
            params![id,"a".repeat(64)],
        ).unwrap();
        let personal = db.save_template(&id, "Personal").unwrap();
        db.set_default_template(&personal.template_id).unwrap();
        crate::interchange::export_zip(&db, &zip, true).unwrap();
        let restored = Db::open_in_memory().unwrap();
        crate::interchange::import_zip(&restored, &zip, crate::interchange::ImportMode::Replace)
            .unwrap();
        assert_eq!(restored.resume(&id).unwrap().revision, 2);
        assert_eq!(restored.get_revision(1).unwrap().target_id, "projects/demo");
        let variant:String = restored.conn().query_row(
            "SELECT text FROM bullet_variant WHERE id='alternate' AND bullet_id='projects/demo:original'",
            [], |row| row.get(0),
        ).unwrap();
        assert_eq!(variant, "Alternative");
        let hash: String = restored
            .conn()
            .query_row(
                "SELECT sha256 FROM export_receipt WHERE resume_id=?1 AND revision=2",
                [&id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(hash, "a".repeat(64));
        let heading:String = restored.conn().query_row(
            "SELECT json_extract(document,'$.sections[0].title') FROM resume_history WHERE resume_id=?1",
            [&id], |row| row.get(0),
        ).unwrap();
        assert_eq!(heading, "Experience");
        let template: String = restored
            .conn()
            .query_row(
                "SELECT value FROM meta WHERE key='default_template_id'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(template, personal.template_id);
        assert!(restored.template(&template).unwrap().definition.sections[0]
            .placements
            .is_empty());
        db.conn()
            .execute("UPDATE resume SET document='{}'", [])
            .unwrap();
        assert!(db.resume(&id).is_err());
    }
}
