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
        match self.get_entity_opt(kind, id)? {
            Some(entity) => Ok(Some(entity.to_value()?.to_string())),
            None => Ok(None),
        }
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
        self.upsert_entity_from_value_with_options(kind, entity, true)
    }

    pub(crate) fn upsert_entity_from_value_with_options(
        &self,
        kind: EntityKind,
        entity: &Value,
        check_skill_dups: bool,
    ) -> Result<String> {
        let incoming = entity
            .as_object()
            .ok_or_else(|| Error::InvalidParams("entity must be a JSON object".into()))?;
        let id = resolve_and_validate_entity_id(kind, incoming)?;
        let existing = self.get_entity_opt(kind, &id)?;

        let effective_val = if let Some(ref old_entity) = existing {
            merge_entity_json(kind, old_entity.to_value()?, incoming, &id)?
        } else {
            let mut obj = incoming.clone();
            obj.insert("id".into(), Value::String(id.clone()));
            Value::Object(obj)
        };

        let mut parsed = deserialize_entity(kind, effective_val)?;
        self.validate_entity(&mut parsed)?;

        if check_skill_dups {
            if let crate::Entity::Skill(ref new_skill) = parsed {
                let name_changed = match existing {
                    Some(crate::Entity::Skill(ref old_skill)) => !old_skill
                        .name
                        .trim()
                        .eq_ignore_ascii_case(new_skill.name.trim()),
                    _ => true,
                };
                if name_changed {
                    let settings = self.get_settings()?;
                    for other in self.list_skills()? {
                        if other.id == new_skill.id {
                            continue;
                        }
                        if crate::validate::skills_conflict_with_groups(
                            new_skill,
                            &other,
                            &settings.scoring.aliases,
                            &settings.rules.duplicate_skill_groups,
                        ) {
                            return Err(Error::Conflict(format!(
                                "skill '{}' ({}) duplicates or aliases existing skill '{}' ({})",
                                new_skill.name, new_skill.id, other.name, other.id
                            )));
                        }
                    }
                }
            }
        }

        self.upsert_entity(parsed)
    }

    fn validate_entity(&self, entity: &mut crate::Entity) -> Result<()> {
        fn require_non_blank(val: &str, field: &str) -> Result<()> {
            if val.trim().is_empty() {
                return Err(Error::InvalidParams(format!("{field} must not be blank")));
            }
            Ok(())
        }
        match entity {
            crate::Entity::Profile(p) => require_non_blank(&p.full_name, "full_name"),
            crate::Entity::Experience(e) => {
                require_non_blank(&e.title, "title")?;
                require_non_blank(&e.organization, "organization")
            }
            crate::Entity::Education(e) => require_non_blank(&e.institution, "institution"),
            crate::Entity::Project(p) => require_non_blank(&p.name, "name"),
            crate::Entity::Skill(s) => {
                require_non_blank(&s.name, "name")?;
                if s.skill_kind.trim().is_empty() {
                    s.skill_kind = "skill".into();
                } else if s.skill_kind != "skill" && s.skill_kind != "tool" {
                    return Err(Error::InvalidParams(format!(
                        "skill_kind must be skill|tool, got {}",
                        s.skill_kind
                    )));
                }
                Ok(())
            }
            crate::Entity::Award(a) => require_non_blank(&a.name, "name"),
            crate::Entity::Certification(c) => require_non_blank(&c.name, "name"),
            crate::Entity::Class(c) => {
                require_non_blank(&c.code, "code")?;
                require_non_blank(&c.name, "name")
            }
            crate::Entity::Publication(p) => require_non_blank(&p.title, "title"),
            crate::Entity::Bullet(b) => {
                require_non_blank(&b.entity_id, "entity_id")?;
                require_non_blank(&b.text, "text")?;
                if b.position < 0 {
                    return Err(Error::InvalidParams(
                        "bullet position must be >= 0".into(),
                    ));
                }
                // Scoring/packing key bullets as `entity_id:position`.
                let expected_id = format!("{}:{}", b.entity_id, b.position);
                if b.id.trim().is_empty() {
                    b.id = expected_id;
                } else if b.id != expected_id {
                    return Err(Error::InvalidParams(format!(
                        "bullet id '{}' must equal '{}'",
                        b.id, expected_id
                    )));
                }
                let parent_kind = EntityKind::from_id(&b.entity_id).ok_or_else(|| {
                    Error::InvalidParams(format!("invalid bullet parent id: {}", b.entity_id))
                })?;
                if !parent_kind.has_bullets() {
                    return Err(Error::InvalidParams(format!(
                        "entity kind {} cannot own bullets",
                        parent_kind.as_str()
                    )));
                }
                if b.entity_kind.trim().is_empty() {
                    b.entity_kind = parent_kind.as_str().to_string();
                } else if b.entity_kind != parent_kind.as_str() {
                    return Err(Error::InvalidParams(format!(
                        "bullet entity_kind '{}' does not match parent kind '{}'",
                        b.entity_kind,
                        parent_kind.as_str()
                    )));
                }
                if self.get_entity_opt(parent_kind, &b.entity_id)?.is_none() {
                    return Err(Error::NotFound(format!(
                        "bullet parent {}:{}",
                        parent_kind.as_str(),
                        b.entity_id
                    )));
                }
                Ok(())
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
                    self.upsert_entity_from_value_with_options(kind, &snap.entity, false)?;
                    for b in snap.bullets {
                        self.upsert_bullet(b)?;
                    }
                    for l in snap.links {
                        match self.upsert_entity_link(l) {
                            Ok(()) | Err(Error::NotFound(_)) => {}
                            Err(e) => return Err(e),
                        }
                    }
                }
                "upsert" | "resume_edit_library" | "revert" => {
                    let kind = EntityKind::parse(&rev.target_kind).ok_or_else(|| {
                        Error::InvalidParams(format!("unknown kind: {}", rev.target_kind))
                    })?;
                    let val: Value = serde_json::from_str(old)
                        .map_err(|e| Error::Internal(format!("parse entity snapshot: {e}")))?;
                    self.upsert_entity_from_value_with_options(kind, &val, false)?;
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

pub(crate) fn resolve_and_validate_entity_id(
    kind: EntityKind,
    obj: &serde_json::Map<String, Value>,
) -> Result<String> {
    if kind == EntityKind::Profile {
        if let Some(raw) = obj.get("id") {
            let s = raw
                .as_str()
                .ok_or_else(|| Error::InvalidParams("profile id must be a string".into()))?;
            if !s.is_empty() && s != "profile" {
                return Err(Error::InvalidParams(format!(
                    "profile id must be 'profile', got '{s}'"
                )));
            }
        }
        return Ok("profile".into());
    }
    let id = match obj.get("id") {
        Some(Value::String(s)) if !s.is_empty() => s.clone(),
        Some(Value::String(_)) | None if kind == EntityKind::Bullet => {
            let eid = obj
                .get("entity_id")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| Error::InvalidParams("missing bullet id or entity_id".into()))?;
            let pos = obj
                .get("position")
                .and_then(Value::as_i64)
                .ok_or_else(|| Error::InvalidParams("missing bullet id or position".into()))?;
            format!("{eid}:{pos}")
        }
        _ => return Err(Error::InvalidParams("missing non-empty entity id".into())),
    };
    if id.chars().any(char::is_whitespace) {
        return Err(Error::InvalidParams(format!(
            "entity id '{id}' must not contain whitespace"
        )));
    }
    if kind != EntityKind::Bullet {
        if id.contains(':') {
            return Err(Error::InvalidParams(format!(
                "non-bullet id '{id}' must not contain ':'"
            )));
        }
        let has_slug = kind
            .id_prefixes()
            .iter()
            .any(|prefix| id.starts_with(prefix) && id.len() > prefix.len());
        if !has_slug {
            return Err(Error::InvalidParams(format!(
                "{} id '{id}' must start with {} followed by a slug",
                kind.as_str(),
                kind.id_prefixes().join(" or ")
            )));
        }
    }
    Ok(id)
}

fn merge_entity_json(
    kind: EntityKind,
    mut existing: Value,
    incoming: &serde_json::Map<String, Value>,
    id: &str,
) -> Result<Value> {
    let dst = existing
        .as_object_mut()
        .ok_or_else(|| Error::Internal("existing entity must be object".into()))?;
    for (k, v) in incoming {
        if k == "created_at" && (v.is_null() || v.as_str().is_some_and(str::is_empty)) {
            continue;
        }
        if kind == EntityKind::Profile && k == "links" {
            if let (Some(Value::Object(dst_links)), Some(src_links)) =
                (dst.get_mut("links"), v.as_object())
            {
                for (lk, lv) in src_links {
                    if lv.is_null() {
                        dst_links.remove(lk);
                    } else {
                        dst_links.insert(lk.clone(), lv.clone());
                    }
                }
                continue;
            }
        }
        dst.insert(k.clone(), v.clone());
    }
    dst.insert("id".into(), Value::String(id.to_string()));
    Ok(existing)
}

fn deserialize_entity(kind: EntityKind, val: Value) -> Result<crate::Entity> {
    let parsed = match kind {
        EntityKind::Profile => {
            let p: Profile =
                serde_json::from_value(val).map_err(|e| Error::InvalidParams(e.to_string()))?;
            crate::Entity::Profile(p)
        }
        EntityKind::Experience => {
            let e: Experience =
                serde_json::from_value(val).map_err(|e| Error::InvalidParams(e.to_string()))?;
            crate::Entity::Experience(e)
        }
        EntityKind::Education => {
            let e: Education =
                serde_json::from_value(val).map_err(|e| Error::InvalidParams(e.to_string()))?;
            crate::Entity::Education(e)
        }
        EntityKind::Project => {
            let e: Project =
                serde_json::from_value(val).map_err(|e| Error::InvalidParams(e.to_string()))?;
            crate::Entity::Project(e)
        }
        EntityKind::Skill => {
            let e: Skill =
                serde_json::from_value(val).map_err(|e| Error::InvalidParams(e.to_string()))?;
            crate::Entity::Skill(e)
        }
        EntityKind::Award => {
            let e: Award =
                serde_json::from_value(val).map_err(|e| Error::InvalidParams(e.to_string()))?;
            crate::Entity::Award(e)
        }
        EntityKind::Certification => {
            let e: Certification =
                serde_json::from_value(val).map_err(|e| Error::InvalidParams(e.to_string()))?;
            crate::Entity::Certification(e)
        }
        EntityKind::Class => {
            let e: Class =
                serde_json::from_value(val).map_err(|e| Error::InvalidParams(e.to_string()))?;
            crate::Entity::Class(e)
        }
        EntityKind::Publication => {
            let e: Publication =
                serde_json::from_value(val).map_err(|e| Error::InvalidParams(e.to_string()))?;
            crate::Entity::Publication(e)
        }
        EntityKind::Bullet => {
            let e: Bullet =
                serde_json::from_value(val).map_err(|e| Error::InvalidParams(e.to_string()))?;
            crate::Entity::Bullet(e)
        }
    };
    Ok(parsed)
}
