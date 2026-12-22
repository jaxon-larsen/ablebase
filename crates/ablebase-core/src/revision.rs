//! SQLite library revision log and revert support — Phase 6.5.

use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::db::Db;
use crate::error::{Error, Result};
use crate::interchange::{ImportMode, LibraryBundle};
use crate::models::*;
use crate::timeutil::now_iso;

/// Longest accepted entity name / title (in characters).
pub const MAX_NAME_CHARS: usize = 500;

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

impl LibraryRevision {
    pub(crate) fn from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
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
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct DeleteSnapshot {
    entity: Value,
    // Typed entity snapshots omit these columns. Older revisions lack them.
    #[serde(default)]
    fields: Option<Value>,
    #[serde(default)]
    portfolio_description: Option<String>,

    #[serde(default)]
    bullets: Vec<Bullet>,
    #[serde(default)]
    links: Vec<EntityLink>,
    #[serde(default)]
    variants: Vec<(String, String, String)>,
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
        match target_id {
            Some(tid) => {
                let mut stmt = self.conn().prepare(
                    "SELECT id, action, target_kind, target_id, field, old_value, new_value, source, created_at
                     FROM library_revision WHERE target_id = ?1 ORDER BY id DESC LIMIT ?2",
                )?;
                let rows = stmt.query_map(params![tid, cap], LibraryRevision::from_row)?;
                rows.collect::<std::result::Result<Vec<_>, _>>()
                    .map_err(Error::from)
            }
            None => {
                let mut stmt = self.conn().prepare(
                    "SELECT id, action, target_kind, target_id, field, old_value, new_value, source, created_at
                     FROM library_revision ORDER BY id DESC LIMIT ?1",
                )?;
                let rows = stmt.query_map(params![cap], LibraryRevision::from_row)?;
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
                LibraryRevision::from_row,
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

    pub fn delete_entry(&self, id: &str) -> Result<()> {
        self.with_immediate_tx(|| {
            let preset: String = if crate::BulletRef::entity_id_of(id).is_some() {
                "bullet".into()
            } else {
                self.conn()
                    .query_row("SELECT preset FROM entry WHERE id=?1", [id], |row| {
                        row.get(0)
                    })
                    .optional()?
                    .ok_or_else(|| Error::NotFound(id.into()))?
            };
            self.delete_with_revision(&preset, id)
        })
    }

    pub(crate) fn delete_with_revision(&self, preset: &str, id: &str) -> Result<()> {
        let snap = self.snapshot_delete_json(preset, id)?;
        self.delete_preset(preset, id)?;
        self.record_revision(crate::revision::NewRevision {
            action: "delete",
            target_kind: preset,
            target_id: id,
            field: None,
            old_value: Some(&snap),
            new_value: None,
            source: "api",
        })?;

        Ok(())
    }

    fn snapshot_delete_json(&self, preset: &str, id: &str) -> Result<String> {
        let entity = if preset == "custom" {
            self.read_entry(preset, id)?
        } else {
            let kind = EntityKind::parse(preset)
                .ok_or_else(|| Error::InvalidParams("unknown preset".into()))?;
            self.get_entity_opt(kind, id)?
                .ok_or_else(|| Error::NotFound(format!("{preset}:{id}")))?
                .to_value()?
        };
        let bullets = if preset == "bullet" {
            Vec::new()
        } else {
            self.list_bullets(Some(id))?
        };
        let links = if preset == "bullet" || preset == "profile" {
            Vec::new()
        } else {
            self.list_entity_links(Some(id))?
        };
        let (fields, portfolio_description) = if preset == "bullet" {
            (None, None)
        } else {
            let (fields, description): (String, Option<String>) = self.conn().query_row(
                "SELECT fields, portfolio_description FROM entry WHERE id=?1",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?;
            (Some(crate::store::decode(&fields)?), description)
        };
        let snap = DeleteSnapshot {
            variants: self.variant_rows(Some(id))?,
            entity,
            fields,
            portfolio_description,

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
        // `strict` is the live API path: new skill ids must be ASCII lowercase slugs  . Revert / restore paths pass `false` so historical
        // snapshots can always be put back.
        strict: bool,
    ) -> Result<String> {
        let incoming = entity
            .as_object()
            .ok_or_else(|| Error::InvalidParams("entity must be a JSON object".into()))?;
        let id = resolve_entity_id(kind, incoming, strict)?;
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

        self.upsert_entity(parsed)
    }

    pub(crate) fn validate_entity(&self, entity: &mut crate::Entity) -> Result<()> {
        fn require_non_blank(val: &str, field: &str) -> Result<()> {
            if val.trim().is_empty() {
                return Err(Error::InvalidParams(format!("{field} must not be blank")));
            }
            Ok(())
        }
        /// Required single-line label (name / title / …): non-blank, no line breaks, bounded.
        fn require_name(val: &str, field: &str) -> Result<()> {
            require_non_blank(val, field)?;
            if val.contains(['\n', '\r']) {
                return Err(Error::InvalidParams(format!(
                    "{field} must be a single line (no newlines)"
                )));
            }
            if val.chars().count() > MAX_NAME_CHARS {
                return Err(Error::InvalidParams(format!(
                    "{field} must be at most {MAX_NAME_CHARS} characters"
                )));
            }
            Ok(())
        }
        match entity {
            crate::Entity::Profile(p) => require_name(&p.full_name, "full_name"),
            crate::Entity::Experience(e) => {
                require_name(&e.title, "title")?;
                require_name(&e.organization, "organization")
            }
            crate::Entity::Education(e) => require_name(&e.institution, "institution"),
            crate::Entity::Project(p) => require_name(&p.name, "name"),
            crate::Entity::Skill(s) => {
                require_name(&s.name, "name")?;
                if let Some(years) = s.years {
                    if !years.is_finite() || years < 0.0 {
                        return Err(Error::InvalidParams(format!(
                            "years must be a non-negative number, got {years}"
                        )));
                    }
                }
                if s.skill_kind.trim().is_empty() {
                    s.skill_kind = "skill".into();
                } else if s.skill_kind != "skill" && s.skill_kind != "tool" {
                    return Err(Error::InvalidParams(format!(
                        "skill_kind must be skill|tool, got {}",
                        s.skill_kind
                    )));
                }
                for (field, terms) in [
                    ("aliases", &mut s.aliases),
                    ("needs_context", &mut s.needs_context),
                ] {
                    let mut seen = std::collections::HashSet::new();
                    let mut cleaned = Vec::with_capacity(terms.len());
                    for term in terms.iter() {
                        let term = term.trim();
                        if term.is_empty() {
                            return Err(Error::InvalidParams(format!(
                                "{field} entries must not be blank"
                            )));
                        }
                        require_name(term, field)?;
                        if seen.insert(term.to_lowercase()) {
                            cleaned.push(term.to_string());
                        }
                    }
                    *terms = cleaned;
                }
                Ok(())
            }
            crate::Entity::Award(a) => require_name(&a.name, "name"),
            crate::Entity::Certification(c) => require_name(&c.name, "name"),
            crate::Entity::Class(c) => {
                require_name(&c.code, "code")?;
                require_name(&c.name, "name")
            }
            crate::Entity::Publication(p) => require_name(&p.title, "title"),
            crate::Entity::Bullet(b) => {
                require_non_blank(&b.entity_id, "entity_id")?;
                require_non_blank(&b.text, "text")?;
                if b.position < 0 {
                    return Err(Error::InvalidParams("bullet position must be >= 0".into()));
                }
                // Old numeric keys are accepted for legacy imports. An alias is
                // read-only and may never shadow the stable migrated identity.
                if self.conn().query_row(
                    "SELECT EXISTS(SELECT 1 FROM identity_registry WHERE legacy=?1)",
                    [&b.id],
                    |r| r.get::<_, bool>(0),
                )? {
                    return Err(Error::Conflict(
                        "Use the stable bullet ID from entry.list".into(),
                    ));
                }
                let expected_id = format!("{}:{}", b.entity_id, b.position);
                if b.id.trim().is_empty() {
                    b.id = expected_id;
                } else if b.id != expected_id
                    && !b
                        .id
                        .strip_prefix(&format!("{}:", b.entity_id))
                        .is_some_and(|tail| uuid::Uuid::parse_str(tail).is_ok())
                {
                    return Err(Error::InvalidParams(format!(
                        "bullet id '{}' must equal '{}'",
                        b.id, expected_id
                    )));
                }
                if b.entity_id.starts_with("custom/")
                    && self.conn().query_row(
                        "SELECT EXISTS(SELECT 1 FROM entry WHERE id=?1 AND preset='custom')",
                        [&b.entity_id],
                        |r| r.get::<_, bool>(0),
                    )?
                {
                    b.entity_kind = "custom".into();
                    return Ok(());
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
            // The incoming library's aliases must never rewrite the destination snapshot.
            let full = rev.action == "replace_import" && rev.field.as_deref() == Some("full");
            let serialized;
            let old = if full {
                old
            } else {
                let mut old_value: Value = crate::store::decode(old)?;
                let aliases = self
                    .conn()
                    .prepare("SELECT legacy,id FROM identity_registry WHERE legacy IS NOT NULL")?
                    .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                    .collect::<rusqlite::Result<std::collections::HashMap<String, String>>>()?;
                rewrite_ids(&mut old_value, &aliases);
                serialized = old_value.to_string();
                serialized.as_str()
            };
            match rev.action.as_str() {
                "replace_import" if full => self.revert_full_import(old)?,
                "replace_import" => {
                    let bundle: LibraryBundle = serde_json::from_str(old)
                        .map_err(|e| Error::Internal(format!("parse bundle snapshot: {e}")))?;
                    self.import_library_bundle_inner(&bundle, ImportMode::Replace, false)?;
                }
                "entry_update" => {
                    let snapshot: crate::builder::Record = crate::store::decode(old)?;
                    self.entry_write_inner(&serde_json::json!(snapshot), false, false)?;
                }
                "delete" => {
                    let snap: DeleteSnapshot = serde_json::from_str(old)
                        .map_err(|e| Error::Internal(format!("parse delete snapshot: {e}")))?;
                    let restored_id = if rev.target_kind == "custom" {
                        self.write_entry("custom", &rev.target_id, &snap.entity)?
                    } else {
                        let kind = EntityKind::parse(&rev.target_kind).ok_or_else(|| {
                            Error::InvalidParams(format!("unknown kind: {}", rev.target_kind))
                        })?;
                        self.upsert_entity_from_value_with_options(kind, &snap.entity, false)?
                    };
                    if let Some(fields) = snap.fields {
                        self.conn().execute(
                            "UPDATE entry SET fields=?2, portfolio_description=?3 WHERE id=?1",
                            params![restored_id, fields.to_string(), snap.portfolio_description],
                        )?;
                    }
                    for b in snap.bullets {
                        self.upsert_bullet(b)?;
                    }
                    self.restore_variants(&snap.variants)?;
                    let mut links = snap.links;
                    Self::sort_links_canonical_first(&mut links);
                    for l in links {
                        match self.insert_canonical_link(l, true) {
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
                new_value: if full { None } else { rev.old_value.as_deref() },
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

pub fn check_skill_slug(id: &str) -> std::result::Result<(), String> {
    if !EntityKind::Skill.id_matches(id) {
        return Err(format!("skill id '{id}' must start with skills/ or tools/"));
    }
    if !id.is_ascii() {
        return Err(format!("skill id '{id}' must be ASCII"));
    }
    if id.bytes().any(|b| b.is_ascii_uppercase()) {
        return Err(format!("skill id '{id}' must be lowercase"));
    }
    if let Some(bad) = id
        .chars()
        .find(|c| !(c.is_ascii_lowercase() || c.is_ascii_digit() || "._-/".contains(*c)))
    {
        return Err(format!(
            "skill id '{id}' contains '{bad}' (allowed: a-z 0-9 . _ - and / separators)"
        ));
    }
    if id.contains("//") || id.ends_with('/') {
        return Err(format!("skill id '{id}' has an empty path segment"));
    }
    if id.split('/').any(|seg| seg == "." || seg == "..") {
        return Err(format!(
            "skill id '{id}' must not contain '.' or '..' segments"
        ));
    }
    Ok(())
}

pub(crate) fn resolve_entity_id(
    kind: EntityKind,
    obj: &serde_json::Map<String, Value>,
    strict: bool,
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
        if id.contains("//") {
            return Err(Error::InvalidParams(format!(
                "entity id '{id}' must not contain '//'"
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
        if strict && kind == EntityKind::Skill {
            check_skill_slug(&id).map_err(Error::InvalidParams)?;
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

// ---------------------------------------------------------------------------
pub(crate) fn rewrite_ids(
    value: &mut Value,
    map: &std::collections::HashMap<String, String>,
) -> bool {
    fn rewrite_str(s: &str, map: &std::collections::HashMap<String, String>) -> Option<String> {
        if let Some(n) = map.get(s) {
            return Some(n.clone());
        }
        let (head, tail) = s.rsplit_once(':')?;
        if tail.is_empty() || !tail.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        map.get(head).map(|n| format!("{n}:{tail}"))
    }
    match value {
        Value::String(s) => match rewrite_str(s, map) {
            Some(n) => {
                *s = n;
                true
            }
            None => false,
        },
        Value::Array(items) => {
            let mut changed = false;
            for item in items {
                changed |= rewrite_ids(item, map);
            }
            changed
        }
        Value::Object(obj) => {
            let mut changed = false;
            let old = std::mem::take(obj);
            for (key, mut val) in old {
                if matches!(
                    key.as_str(),
                    "text" | "notes" | "label" | "title" | "summary" | "jd_text"
                ) && val.is_string()
                {
                    obj.insert(key, val);
                    continue;
                }
                if key == "text" {
                    if let Value::Object(texts) = &mut val {
                        let inner = std::mem::take(texts);
                        for (k, v) in inner {
                            match rewrite_str(&k, map) {
                                Some(nk) => {
                                    changed = true;
                                    texts.insert(nk, v);
                                }
                                None => {
                                    texts.insert(k, v);
                                }
                            }
                        }
                        obj.insert(key, val);
                        continue;
                    }
                }
                changed |= rewrite_ids(&mut val, map);
                match rewrite_str(&key, map) {
                    Some(nk) => {
                        changed = true;
                        obj.insert(nk, val);
                    }
                    None => {
                        obj.insert(key, val);
                    }
                }
            }
            changed
        }
        _ => false,
    }
}
