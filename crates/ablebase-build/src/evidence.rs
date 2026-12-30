//! Explicit shared writes. Ordinary draft edits never route here.
use ablebase_core::{revision::NewRevision, Db, EntityLink, Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::path::Path;
mod save;
pub(crate) use save::Save;

fn invalid(s: impl Into<String>) -> Error {
    Error::InvalidParams(s.into())
}
fn record(
    db: &Db,
    action: &str,
    kind: &str,
    id: &str,
    old: Option<&str>,
    new: Option<&str>,
) -> Result<()> {
    db.record_revision(NewRevision {
        action,
        target_kind: kind,
        target_id: id,
        old_value: old,
        new_value: new,
        field: None,
        source: "api",
    })?;
    Ok(())
}

#[derive(Deserialize, Serialize)]
#[serde(untagged, deny_unknown_fields)]
enum Inline {
    Existing {
        skill_id: String,
    },
    Named {
        name: String,
        #[serde(default)]
        aliases: Vec<String>,
        category: Option<String>,
    },
}

fn candidates(db: &Db, name: &str) -> Result<Vec<String>> {
    let fold = ablebase_core::validate::fold_name;
    let key = fold(name);
    Ok(db
        .list_skills()?
        .into_iter()
        .filter(|s| {
            std::iter::once(&s.name)
                .chain(&s.aliases)
                .any(|n| fold(n) == key)
        })
        .map(|s| s.id)
        .collect())
}

fn link_skills(db: &Db, parent: &str, skills: &[Inline]) -> Result<Vec<String>> {
    let mut ids = Vec::new();
    for skill in skills {
        let id = match skill {
            Inline::Existing { skill_id } => {
                if !db.list_skills()?.iter().any(|s| s.id == *skill_id) {
                    return Err(invalid(format!("unknown skill_id: {skill_id}")));
                }
                skill_id.clone()
            }
            Inline::Named {
                name,
                aliases,
                category,
            } => {
                let matches = candidates(db, name)?;
                match matches.as_slice() {
                    [id] => id.clone(),
                    [] => {
                        let id=db.entry_write(&json!({"preset":"skill","data":{"name":name,"aliases":aliases,"category":category}}),true)?;
                        record(db, "create", "skill", &id, None, None)?;
                        id
                    }
                    _ => {
                        return Err(invalid(format!(
                            "ambiguous skill {name}, specify skill_id from {matches:?}"
                        )))
                    }
                }
            }
        };
        let link = EntityLink {
            from_id: parent.into(),
            to_id: id.clone(),
            rel: "skills".into(),
        };
        db.upsert_entity_link(link)?;
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    Ok(ids)
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Changes {
    bullets: Vec<BulletEdit>,
    delete_bullets: Vec<String>,
    link: Vec<String>,
    unlink: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BulletExpected {
    text: Option<String>,
    exclude: Option<bool>,
    exclude_from_portfolio: Option<bool>,
}

fn check_bullet_expected(
    current: &ablebase_core::Bullet,
    expected: Option<&BulletExpected>,
) -> Result<()> {
    let Some(exp) = expected else {
        return Ok(());
    };
    if let Some(text) = &exp.text {
        if &current.text != text {
            return Err(Error::Conflict(
                "bullet wording changed; reload and review before saving".into(),
            ));
        }
    }
    if let Some(exclude) = exp.exclude {
        if current.exclude != exclude {
            return Err(Error::Conflict(
                "bullet résumé visibility changed; reload and review before saving".into(),
            ));
        }
    }
    if let Some(portfolio) = exp.exclude_from_portfolio {
        if current.exclude_from_portfolio.unwrap_or(current.exclude) != portfolio {
            return Err(Error::Conflict(
                "bullet portfolio visibility changed; reload and review before saving".into(),
            ));
        }
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BulletEdit {
    id: Option<String>,
    text: Option<String>,
    exclude: Option<bool>,
    exclude_from_portfolio: Option<bool>,
    expected: Option<BulletExpected>,
}

impl Changes {
    fn apply(self, db: &Db, parent: &str) -> Result<Vec<String>> {
        let mut seen = std::collections::HashSet::new();
        for id in self
            .delete_bullets
            .iter()
            .chain(self.bullets.iter().filter_map(|b| b.id.as_ref()))
        {
            if !seen.insert(id) || db.get_bullet(id)?.entity_id != parent {
                return Err(invalid("duplicate bullet or incorrect parent"));
            }
        }
        for id in self.delete_bullets {
            db.delete_with_revision("bullet", &id)?;
        }
        let mut ids = Vec::new();
        for b in self.bullets {
            let create = b.id.is_none();
            let mut data = Map::new();
            if let Some(text) = b.text {
                data.insert("text".into(), json!(text));
            } else if create {
                return Err(invalid("blank bullet"));
            }
            if let Some(v) = b.exclude {
                data.insert("exclude".into(), json!(v));
            }
            if let Some(v) = b.exclude_from_portfolio {
                data.insert("exclude_from_portfolio".into(), json!(v));
            }
            let result = Write {
                kind: Some("bullet".into()),
                entry_id: b.id,
                parent_id: create.then(|| parent.to_owned()),
                expected: b.expected,
                data,
                ..Default::default()
            }
            .write(db, create)?;
            ids.push(result["entry_id"].as_str().unwrap().to_owned());
        }
        for other in self.unlink {
            if db.delete_entity_link(parent, &other, None)? > 0 {
                record(db, "unlink", "entry", parent, None, None)?;
            }
        }
        for other in self.link {
            let skill = ablebase_core::EntityKind::Skill;
            let rel = if skill.id_matches(parent) || skill.id_matches(&other) {
                "skills"
            } else {
                "related"
            };
            db.upsert_entity_link(EntityLink {
                from_id: parent.into(),
                to_id: other,
                rel: rel.into(),
            })?;
            record(db, "link", "entry", parent, None, None)?;
        }
        Ok(ids)
    }
}

// Missing skips the check. Explicit null means there was no description.
fn expected_description<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<Option<String>>, D::Error> {
    Option::deserialize(d).map(Some)
}

#[derive(Default, Deserialize)]
pub(crate) struct Write {
    kind: Option<String>,
    entry_id: Option<String>,
    parent_id: Option<String>,
    #[serde(default)]
    skills: Vec<Inline>,
    fields: Option<Value>,
    description: Option<String>,
    changes: Option<Changes>,
    expected: Option<BulletExpected>,
    #[serde(default, deserialize_with = "expected_description")]
    expected_description: Option<Option<String>>,
    expected_fields: Option<Value>,
    expected_data: Option<Map<String, Value>>,
    #[serde(flatten)]
    data: Map<String, Value>,
}

impl Write {
    pub fn run(self, path: &Path, create: bool) -> Result<Value> {
        if create == self.entry_id.is_some() {
            return Err(invalid("entry_id required only for updates"));
        }
        if self.data.contains_key("id") {
            return Err(invalid("use entry_id"));
        }
        let db = Db::open_documents(path)?;
        db.with_immediate_tx(|| self.write(&db, create))
    }
    fn write(self, db: &Db, create: bool) -> Result<Value> {
        let kind = match self.kind {
            Some(k) => k,
            None if !create => {
                let id = self.entry_id.as_deref().unwrap_or_default();
                if ablebase_core::BulletRef::entity_id_of(id).is_some() {
                    "bullet".into()
                } else {
                    db.record(id)?.preset
                }
            }
            _ => return Err(invalid("missing kind")),
        };
        if kind.trim().is_empty() {
            return Err(invalid("blank kind"));
        }
        let id = if kind == "bullet" {
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Patch {
                text: Option<String>,
                exclude: Option<bool>,
                exclude_from_portfolio: Option<bool>,
            }
            let patch: Patch = serde_json::from_value(Value::Object(self.data))
                .map_err(|e| invalid(e.to_string()))?;
            if self.description.is_some()
                || self.fields.is_some()
                || !self.skills.is_empty()
                || self.changes.is_some()
            {
                return Err(invalid("link skills to the parent entry"));
            }
            if let Some(id) = self.entry_id {
                if self.parent_id.is_some() {
                    return Err(invalid("cannot reparent a source bullet"));
                }
                let mut b = db.get_bullet(&id)?;
                check_bullet_expected(&b, self.expected.as_ref())?;
                let old = serde_json::to_string(&b)?;
                if let Some(text) = patch.text {
                    if text.trim().is_empty() {
                        return Err(invalid("blank bullet"));
                    }
                    b.text = text;
                }
                if let Some(exclude) = patch.exclude {
                    b.exclude = exclude;
                }
                if patch.exclude_from_portfolio.is_some() {
                    b.exclude_from_portfolio = patch.exclude_from_portfolio;
                }
                let new_val = serde_json::to_string(&b)?;
                db.upsert_bullet(b)?;
                record(db, "upsert", "bullet", &id, Some(&old), Some(&new_val))?;
                id
            } else {
                db.create_bullet(
                    self.parent_id
                        .as_deref()
                        .ok_or_else(|| invalid("missing parent_id"))?,
                    patch.text.as_deref().unwrap_or_default(),
                    patch.exclude.unwrap_or_default(),
                    patch
                        .exclude_from_portfolio
                        .or(patch.exclude)
                        .unwrap_or_default(),
                )?
            }
        } else {
            if self.parent_id.is_some() {
                return Err(invalid("parent_id is only for bullets"));
            }
            if !create {
                let existing = db.record(self.entry_id.as_deref().unwrap_or_default())?;
                if existing.preset != kind {
                    return Err(invalid("entry type cannot change"));
                }
                if self
                    .expected_description
                    .as_ref()
                    .is_some_and(|value| value != &existing.description)
                {
                    return Err(Error::Conflict(
                        "Public description changed. Reload and review before saving.".into(),
                    ));
                }
                if let Some(exp_fields) = &self.expected_fields {
                    if &existing.fields != exp_fields {
                        return Err(Error::Conflict(
                            "entry fields changed; reload and review before saving".into(),
                        ));
                    }
                }
                if let Some(exp_data) = &self.expected_data {
                    for (key, exp) in exp_data {
                        if kind == "profile" && key == "links" {
                            if let Some(exp_links) = exp.as_object() {
                                let cur_links =
                                    existing.data.get("links").and_then(Value::as_object);
                                for (lk, lv) in exp_links {
                                    let cur =
                                        cur_links.and_then(|m| m.get(lk)).unwrap_or(&Value::Null);
                                    if cur != lv {
                                        return Err(Error::Conflict(format!(
                                            "profile link '{lk}' changed; reload and review before saving"
                                        )));
                                    }
                                }
                                continue;
                            }
                        }
                        if existing.data.get(key).unwrap_or(&Value::Null) != exp {
                            return Err(Error::Conflict(format!(
                                "entry field '{key}' changed; reload and review before saving"
                            )));
                        }
                    }
                }
            }
            if !create
                && self.data.is_empty()
                && self.description.is_none()
                && self.fields.is_none()
            {
                self.entry_id.unwrap_or_default()
            } else {
                let mut request = json!({"preset":kind,"id":self.entry_id,"data":self.data});
                if let Some(fields) = self.fields {
                    request["fields"] = fields;
                }
                if let Some(text) = self.description {
                    request["description"] = json!(text);
                }
                db.entry_write(&request, create)?
            }
        };
        if create {
            record(db, "create", &kind, &id, None, None)?;
        }
        let skill_ids = link_skills(db, &id, &self.skills)?;
        let mut result = json!({"entry_id":id,"skill_ids":skill_ids});
        if let Some(changes) = self.changes {
            result["bullet_ids"] = json!(changes.apply(db, &id)?);
        }
        Ok(result)
    }
}

pub(crate) fn get(db: &Db, id: &str) -> Result<Value> {
    if ablebase_core::BulletRef::entity_id_of(id).is_some() {
        return Ok(
            json!({"entry_id":id,"kind":"bullet","data":db.get_bullet(id)?,"variants":db.variants(id)?}),
        );
    }
    let r = db.record(id)?;
    Ok(
        json!({"entry_id":id,"kind":r.preset,"data":r.data,"fields":r.fields,"bullets":r.bullets,"links":db.list_entity_links(Some(id))?}),
    )
}
pub(crate) fn delete(path: &Path, id: &str) -> Result<Value> {
    Db::open_documents(path)?.delete_entry(id)?;
    Ok(json!({"deleted":id}))
}
pub(crate) fn link(path: &Path, link: EntityLink, remove: bool) -> Result<Value> {
    let db = Db::open_documents(path)?;
    db.with_immediate_tx(|| {
        if remove {
            db.delete_entity_link(&link.from_id, &link.to_id, None)?;
        } else {
            db.upsert_entity_link(link.clone())?;
        }
        record(
            &db,
            if remove { "unlink" } else { "link" },
            "entry",
            &link.from_id,
            None,
            None,
        )?;
        Ok(json!(link))
    })
}
