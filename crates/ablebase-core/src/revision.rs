//! SQLite library revision log and revert support — Phase 6.5.

use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::db::Db;
use crate::error::{Error, Result};
use crate::interchange::{ImportMode, LibraryBundle};
use crate::models::*;
use crate::timeutil::now_iso;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibraryRevision {
    pub id: i64,
    pub action: String,
    pub target_kind: String,
    pub target_id: String,
    pub field: Option<String>,
    pub old_value: Option<String>,
    pub new_value: Option<String>,
    pub source: String,
    pub created_at: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct DeleteSnapshot {
    entity: Value,
    #[serde(default)]
    bullets: Vec<Bullet>,
    #[serde(default)]
    links: Vec<EntityLink>,
}

#[derive(Debug, Clone, Copy)]
pub struct NewRevision<'a> {
    pub action: &'a str,
    pub target_kind: &'a str,
    pub target_id: &'a str,
    pub field: Option<&'a str>,
    pub old_value: Option<&'a str>,
    pub new_value: Option<&'a str>,
    pub source: &'a str,
}

impl Db {
    pub fn record_revision(&self, rev: NewRevision<'_>) -> Result<i64> {
        let now = now_iso();
        self.conn().execute(
            "INSERT INTO library_revision (action, target_kind, target_id, field, old_value, new_value, source, created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
            params![
                rev.action,
                rev.target_kind,
                rev.target_id,
                rev.field,
                rev.old_value,
                rev.new_value,
                rev.source,
                now
            ],
        )?;
        Ok(self.conn().last_insert_rowid())
    }

    pub fn list_revisions(
        &self,
        target_id: Option<&str>,
        limit: usize,
    ) -> Result<Vec<LibraryRevision>> {
        let cap = limit.clamp(1, 500) as i64;
        let map_row = |r: &rusqlite::Row<'_>| -> rusqlite::Result<LibraryRevision> {
            Ok(LibraryRevision {
                id: r.get(0)?,
                action: r.get(1)?,
                target_kind: r.get(2)?,
                target_id: r.get(3)?,
                field: r.get(4)?,
                old_value: r.get(5)?,
                new_value: r.get(6)?,
                source: r.get(7)?,
                created_at: r.get(8)?,
            })
        };
        match target_id {
            Some(tid) => {
                let mut stmt = self.conn().prepare(
                    "SELECT id, action, target_kind, target_id, field, old_value, new_value, source, created_at
                     FROM library_revision WHERE target_id = ?1 ORDER BY id DESC LIMIT ?2",
                )?;
                let rows = stmt.query_map(params![tid, cap], map_row)?;
                rows.collect::<std::result::Result<Vec<_>, _>>()
                    .map_err(Error::from)
            }
            None => {
                let mut stmt = self.conn().prepare(
                    "SELECT id, action, target_kind, target_id, field, old_value, new_value, source, created_at
                     FROM library_revision ORDER BY id DESC LIMIT ?1",
                )?;
                let rows = stmt.query_map(params![cap], map_row)?;
                rows.collect::<std::result::Result<Vec<_>, _>>()
                    .map_err(Error::from)
            }
        }
    }

    pub fn get_revision(&self, id: i64) -> Result<LibraryRevision> {
        self.conn()
            .query_row(
                "SELECT id, action, target_kind, target_id, field, old_value, new_value, source, created_at
                 FROM library_revision WHERE id = ?1",
                params![id],
                |r| {
                    Ok(LibraryRevision {
                        id: r.get(0)?,
                        action: r.get(1)?,
                        target_kind: r.get(2)?,
                        target_id: r.get(3)?,
                        field: r.get(4)?,
                        old_value: r.get(5)?,
                        new_value: r.get(6)?,
                        source: r.get(7)?,
                        created_at: r.get(8)?,
                    })
                },
            )
            .optional()?
            .ok_or_else(|| Error::NotFound(format!("revision:{id}")))
    }

    pub fn snapshot_entity_json(&self, kind: EntityKind, id: &str) -> Result<Option<String>> {
        let val = match kind {
            EntityKind::Profile => match self.get_profile() {
                Ok(v) => Some(serde_json::to_value(v).map_err(|e| Error::Internal(e.to_string()))?),
                Err(Error::NotFound(_)) => None,
                Err(e) => return Err(e),
            },
            EntityKind::Experience => match self.get_experience(id) {
                Ok(v) => Some(serde_json::to_value(v).map_err(|e| Error::Internal(e.to_string()))?),
                Err(Error::NotFound(_)) => None,
                Err(e) => return Err(e),
            },
            EntityKind::Education => match self.get_education(id) {
                Ok(v) => Some(serde_json::to_value(v).map_err(|e| Error::Internal(e.to_string()))?),
                Err(Error::NotFound(_)) => None,
                Err(e) => return Err(e),
            },
            EntityKind::Project => match self.get_project(id) {
                Ok(v) => Some(serde_json::to_value(v).map_err(|e| Error::Internal(e.to_string()))?),
                Err(Error::NotFound(_)) => None,
                Err(e) => return Err(e),
            },
            EntityKind::Skill => match self.get_skill(id) {
                Ok(v) => Some(serde_json::to_value(v).map_err(|e| Error::Internal(e.to_string()))?),
                Err(Error::NotFound(_)) => None,
                Err(e) => return Err(e),
            },
            EntityKind::Award => match self.get_award(id) {
                Ok(v) => Some(serde_json::to_value(v).map_err(|e| Error::Internal(e.to_string()))?),
                Err(Error::NotFound(_)) => None,
                Err(e) => return Err(e),
            },
            EntityKind::Certification => match self.get_certification(id) {
                Ok(v) => Some(serde_json::to_value(v).map_err(|e| Error::Internal(e.to_string()))?),
                Err(Error::NotFound(_)) => None,
                Err(e) => return Err(e),
            },
            EntityKind::Class => match self.get_class(id) {
                Ok(v) => Some(serde_json::to_value(v).map_err(|e| Error::Internal(e.to_string()))?),
                Err(Error::NotFound(_)) => None,
                Err(e) => return Err(e),
            },
            EntityKind::Publication => match self.get_publication(id) {
                Ok(v) => Some(serde_json::to_value(v).map_err(|e| Error::Internal(e.to_string()))?),
                Err(Error::NotFound(_)) => None,
                Err(e) => return Err(e),
            },
            EntityKind::Bullet => match self.get_bullet(id) {
                Ok(v) => Some(serde_json::to_value(v).map_err(|e| Error::Internal(e.to_string()))?),
                Err(Error::NotFound(_)) => None,
                Err(e) => return Err(e),
            },
        };
        Ok(val.map(|v| v.to_string()))
    }

    pub fn snapshot_delete_json(&self, kind: EntityKind, id: &str) -> Result<String> {
        let Some(entity_json) = self.snapshot_entity_json(kind, id)? else {
            return Err(Error::NotFound(format!("{}:{id}", kind.as_str())));
        };
        let entity: Value =
            serde_json::from_str(&entity_json).map_err(|e| Error::Internal(e.to_string()))?;
        let bullets = if kind == EntityKind::Bullet {
            Vec::new()
        } else {
            self.list_bullets(Some(id))?
        };
        let links = if kind == EntityKind::Bullet || kind == EntityKind::Profile {
            Vec::new()
        } else {
            self.list_entity_links(Some(id))?
        };
        let snap = DeleteSnapshot {
            entity,
            bullets,
            links,
        };
        serde_json::to_string(&snap).map_err(|e| Error::Internal(e.to_string()))
    }

    pub fn upsert_entity_from_value(&self, kind: EntityKind, entity: &Value) -> Result<String> {
        match kind {
            EntityKind::Profile => {
                let p: Profile = serde_json::from_value(entity.clone())
                    .map_err(|e| Error::InvalidParams(e.to_string()))?;
                self.upsert_profile(p)
            }
            EntityKind::Experience => {
                let e: Experience = serde_json::from_value(entity.clone())
                    .map_err(|e| Error::InvalidParams(e.to_string()))?;
                self.upsert_experience(e)
            }
            EntityKind::Education => {
                let e: Education = serde_json::from_value(entity.clone())
                    .map_err(|e| Error::InvalidParams(e.to_string()))?;
                self.upsert_education(e)
            }
            EntityKind::Project => {
                let e: Project = serde_json::from_value(entity.clone())
                    .map_err(|e| Error::InvalidParams(e.to_string()))?;
                self.upsert_project(e)
            }
            EntityKind::Skill => {
                let e: Skill = serde_json::from_value(entity.clone())
                    .map_err(|e| Error::InvalidParams(e.to_string()))?;
                self.upsert_skill(e)
            }
            EntityKind::Award => {
                let e: Award = serde_json::from_value(entity.clone())
                    .map_err(|e| Error::InvalidParams(e.to_string()))?;
                self.upsert_award(e)
            }
            EntityKind::Certification => {
                let e: Certification = serde_json::from_value(entity.clone())
                    .map_err(|e| Error::InvalidParams(e.to_string()))?;
                self.upsert_certification(e)
            }
            EntityKind::Class => {
                let e: Class = serde_json::from_value(entity.clone())
                    .map_err(|e| Error::InvalidParams(e.to_string()))?;
                self.upsert_class(e)
            }
            EntityKind::Publication => {
                let e: Publication = serde_json::from_value(entity.clone())
                    .map_err(|e| Error::InvalidParams(e.to_string()))?;
                self.upsert_publication(e)
            }
            EntityKind::Bullet => {
                let e: Bullet = serde_json::from_value(entity.clone())
                    .map_err(|e| Error::InvalidParams(e.to_string()))?;
                self.upsert_bullet(e)
            }
        }
    }

    pub fn revert_revision(&self, id: i64) -> Result<Value> {
        self.with_immediate_tx(|| {
            let rev = self.get_revision(id)?;
            let old = rev.old_value.as_deref().ok_or_else(|| {
                Error::InvalidParams(format!("revision {id} has no old_value to revert"))
            })?;
            match rev.action.as_str() {
                "replace_import" => {
                    let bundle: LibraryBundle = serde_json::from_str(old)
                        .map_err(|e| Error::Internal(format!("parse bundle snapshot: {e}")))?;
                    self.import_library_bundle_inner(
                        &bundle,
                        ImportMode::Replace,
                        Some(true),
                        false,
                    )?;
                }
                "delete" => {
                    let kind = EntityKind::parse(&rev.target_kind).ok_or_else(|| {
                        Error::InvalidParams(format!("unknown kind: {}", rev.target_kind))
                    })?;
                    let snap: DeleteSnapshot = serde_json::from_str(old)
                        .map_err(|e| Error::Internal(format!("parse delete snapshot: {e}")))?;
                    self.upsert_entity_from_value(kind, &snap.entity)?;
                    for b in snap.bullets {
                        self.upsert_bullet(b)?;
                    }
                    for l in snap.links {
                        self.upsert_entity_link(l)?;
                    }
                }
                "upsert" | "resume_edit_library" | "revert" => {
                    let kind = EntityKind::parse(&rev.target_kind).ok_or_else(|| {
                        Error::InvalidParams(format!("unknown kind: {}", rev.target_kind))
                    })?;
                    let val: Value = serde_json::from_str(old)
                        .map_err(|e| Error::Internal(format!("parse entity snapshot: {e}")))?;
                    self.upsert_entity_from_value(kind, &val)?;
                }
                other => {
                    return Err(Error::InvalidParams(format!(
                        "unsupported revision action for revert: {other}"
                    )));
                }
            }
            self.record_revision(NewRevision {
                action: "revert",
                target_kind: &rev.target_kind,
                target_id: &rev.target_id,
                field: rev.field.as_deref(),
                old_value: rev.new_value.as_deref(),
                new_value: rev.old_value.as_deref(),
                source: "api",
            })?;
            Ok(json!({
                "reverted": id,
                "action": rev.action,
                "target_kind": rev.target_kind,
                "target_id": rev.target_id,
            }))
        })
    }
}
