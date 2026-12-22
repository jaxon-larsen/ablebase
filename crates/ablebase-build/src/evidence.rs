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
fn record(db: &Db, action: &str, kind: &str, id: &str, old: Option<&str>) -> Result<()> {
    db.record_revision(NewRevision {
        action,
        target_kind: kind,
        target_id: id,
        old_value: old,
        new_value: None,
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
                        record(db, "create", "skill", &id, None)?;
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

#[derive(Deserialize)]
pub(crate) struct Write {
    kind: Option<String>,
    entry_id: Option<String>,
    parent_id: Option<String>,
    #[serde(default)]
    skills: Vec<Inline>,
    fields: Option<Value>,
    description: Option<String>,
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
            if self.description.is_some() || self.fields.is_some() || !self.skills.is_empty() {
                return Err(invalid("link skills to the parent entry"));
            }
            if let Some(id) = self.entry_id {
                if self.parent_id.is_some() {
                    return Err(invalid("cannot reparent a source bullet"));
                }
                let mut b = db.get_bullet(&id)?;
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
                db.upsert_bullet(b)?;
                record(db, "upsert", "bullet", &id, Some(&old))?;
                id
            } else {
                db.create_bullet(
                    self.parent_id
                        .as_deref()
                        .ok_or_else(|| invalid("missing parent_id"))?,
                    patch.text.as_deref().unwrap_or_default(),
                    patch.exclude.unwrap_or_default(),
                    patch.exclude_from_portfolio.unwrap_or_default(),
                )?
            }
        } else {
            if self.parent_id.is_some() {
                return Err(invalid("parent_id is only for bullets"));
            }
            let mut request = json!({"preset":kind,"id":self.entry_id,"data":self.data});
            if let Some(fields) = self.fields {
                request["fields"] = fields;
            }
            if let Some(text) = self.description {
                request["description"] = json!(text);
            }
            db.entry_write(&request, create)?
        };
        if create {
            record(db, "create", &kind, &id, None)?;
        }
        let skill_ids = link_skills(db, &id, &self.skills)?;
        Ok(json!({"entry_id":id,"skill_ids":skill_ids}))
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
        )?;
        Ok(json!(link))
    })
}
