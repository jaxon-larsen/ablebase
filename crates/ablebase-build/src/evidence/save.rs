use super::*;
mod profile;
use crate::manual::placement_mut;
use ablebase_core::document::Resume;

#[derive(Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Action {
    Create,
    Update,
    Alternative,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Save {
    resume_id: String,
    expected_revision: u64,
    placement_id: String,
    action: Action,
    pending: Option<Box<crate::manual::Pending>>,
    #[serde(default)]
    child_ids: Vec<String>,
    #[serde(default)]
    mapped_fields: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    fields: Vec<String>,
    #[serde(default)]
    links: Vec<String>,
    #[serde(default)]
    skills: Vec<Inline>,
    kind: Option<String>,
    parent_id: Option<String>,
    skill_id: Option<String>,
    #[serde(default)]
    confirm: bool,
    preview_id: Option<String>,
}

pub(super) struct LinkTargets<'a> {
    pub(super) fields: &'a mut Vec<Value>,
    pub(super) legacy_links: &'a mut Map<String, Value>,
    pub(super) data: &'a mut Map<String, Value>,
    pub(super) shared_links: &'a mut Map<String, Value>,
}

/// Shared link upsert across profile and supporting entries.
/// Existing links update in place (retaining their current destination).
/// Newly shared links always go into `fields` with `destination: "resume"`.
pub(super) fn upsert_shared_link(
    kind: &str,
    before: &Value,
    out: &mut LinkTargets<'_>,
    key: &str,
    url: &str,
) -> Value {
    let trimmed = key.trim();
    let normalized = trimmed.to_lowercase();
    out.shared_links.insert(key.to_owned(), json!(url));
    if let Some(field) = out.fields.iter_mut().find(|f| {
        f["kind"] == "link"
            && f["label"]
                .as_str()
                .is_some_and(|l| l.trim().to_lowercase() == normalized)
            && ablebase_core::publication::destination(f, "resume")
    }) {
        field["content"] = json!(url);
        let dest = if field["destination"] == "both" {
            "both"
        } else {
            "resume"
        };
        let label = field["label"].as_str().unwrap_or(trimmed).to_owned();
        return json!({"key": key, "label": label, "destination": dest, "existing": true, "storage": "fields"});
    }
    if kind == "profile" {
        if let Some(existing_key) = before["data"]["links"].as_object().and_then(|map| {
            map.keys()
                .find(|k| k.trim().to_lowercase() == normalized)
                .cloned()
        }) {
            out.legacy_links.insert(existing_key.clone(), json!(url));
            return json!({"key": key, "label": existing_key, "destination": "both", "existing": true, "storage": "legacy"});
        }
    } else {
        let legacy_keys: &[&str] = match kind {
            "project" => &["url", "github"],
            "certification" | "publication" => &["url"],
            _ => &[],
        };
        if let Some(&lk) = legacy_keys.iter().find(|lk| {
            lk.eq_ignore_ascii_case(trimmed)
                && before["data"][**lk]
                    .as_str()
                    .is_some_and(|v| !v.trim().is_empty())
        }) {
            out.data.insert(lk.to_owned(), json!(url));
            return json!({"key": key, "label": lk, "destination": "both", "existing": true, "storage": "legacy"});
        }
    }
    out.fields.push(json!({
        "id": ablebase_core::store::new_id(),
        "kind": "link",
        "label": trimmed,
        "content": url,
        "destination": "resume",
    }));
    json!({"key": key, "label": trimmed, "destination": "resume", "existing": false, "storage": "fields"})
}

impl Save {
    pub fn run(mut self, path: &Path) -> Result<Value> {
        let mut labels = std::collections::HashSet::new();
        for label in &self.links {
            if !labels.insert(label.trim().to_lowercase()) {
                return Err(invalid(format!("Choose a distinct link label for {label}")));
            }
        }
        let pending = self.pending.take();
        let mut output = Value::Null;
        let revision = if self.confirm {
            let db = Db::open_documents(path)?;
            db.change_resume(&self.resume_id, self.expected_revision, |r| {
                if let Some(edit) = pending {
                    edit.apply(&db, r, &self.placement_id, &self.child_ids)?;
                }
                output = self.apply(&db, r)?;
                Ok(())
            })?
            .revision
        } else {
            let db = Db::read_current(path)?;
            let mut r = db.resume(&self.resume_id)?;
            if r.revision != self.expected_revision {
                return Err(Error::Conflict("stale resume revision".into()));
            }
            if let Some(edit) = pending {
                edit.apply(&db, &mut r, &self.placement_id, &self.child_ids)?;
            }
            output = self.apply(&db, &mut r)?;
            r.document.validate()?;
            r.revision
        };
        output["revision"] = json!(revision);
        output["resume_id"] = json!(self.resume_id);
        output["applied"] = json!(self.confirm);
        Ok(output)
    }

    fn apply(&self, db: &Db, r: &mut Resume) -> Result<Value> {
        if self.kind.as_deref() == Some("profile") {
            return self.profile(db, r);
        }
        let snapshot = ablebase_render::sha256_hex(&serde_json::to_vec(&r.document)?);
        let mut parent = None;
        if let Some(owner) = r
            .document
            .sections
            .iter_mut()
            .flat_map(|s| &mut s.placements)
            .find(|p| {
                p.children
                    .iter()
                    .any(|c| c.id == self.placement_id && c.kind == "bullet")
            })
        {
            if let Some(chosen) = &self.parent_id {
                if owner
                    .source_id
                    .as_ref()
                    .is_some_and(|current| current != chosen)
                {
                    return Err(invalid("A sourced bullet cannot change employers"));
                }
                if owner.source_id.is_none() {
                    let entry = db.record(chosen)?;
                    if matches!(entry.preset.as_str(), "profile" | "skill")
                        || (owner.kind == "role") != (entry.preset == "experience")
                    {
                        return Err(invalid("Choose a compatible Library parent"));
                    }
                    owner.source_id = Some(chosen.clone());
                    for child in &owner.children {
                        crate::manual::check_parent(child, owner)?;
                    }
                }
            }
            parent = owner.source_id.clone();
        }
        let presentation = r.document.presentation;
        let p = placement_mut(&mut r.document, &self.placement_id)?;
        let source = p.source_id.as_deref();
        let before = if self.action == Action::Create {
            Value::Null
        } else {
            get(
                db,
                source.ok_or_else(|| invalid("placement has no source"))?,
            )?
        };
        let kind = match p.kind.as_str() {
            "role" => "experience",
            "skill" => "skill",
            "bullet" => "bullet",
            "entry" => self
                .kind
                .as_deref()
                .or_else(|| before["kind"].as_str())
                .ok_or_else(|| invalid("provide an entry kind"))?,
            _ => return Err(invalid("select an individual entry, skill or bullet")),
        };
        if p.kind == "entry" && matches!(kind, "profile" | "skill" | "bullet" | "experience") {
            return Err(invalid("Choose an entry type compatible with this item"));
        }
        if self.action == Action::Create
            && source.is_some()
            && p.children.iter().any(|child| child.source_id.is_some())
        {
            return Err(invalid(
                "A new entry cannot take another entry’s sourced bullets",
            ));
        }
        if self.fields.is_empty()
            && self.links.is_empty()
            && self.skills.is_empty()
            && self.child_ids.is_empty()
            && self.mapped_fields.is_empty()
        {
            return Err(invalid("select fields, links or skills"));
        }
        let mut children = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for id in &self.child_ids {
            let child = p
                .children
                .iter()
                .find(|c| &c.id == id)
                .ok_or_else(|| invalid("unknown child placement"))?;
            if !seen.insert(id)
                || child.kind != "bullet"
                || child.source_id.is_some()
                || child.hidden
            {
                return Err(invalid("select distinct local bullets under this entry"));
            }
            children.push(json!({"placement_id":id,"text":child.fields["text"]}));
        }
        // Unedited résumé wording must not replace the fact it was formatted from.
        let displayed = match source {
            Some(id)
                if self.action == Action::Update && matches!(p.kind.as_str(), "role" | "entry") =>
            {
                crate::generate::snapshot::entry(&db.record(id)?, &Default::default(), presentation)
                    .fields
            }
            _ => Default::default(),
        };
        let mut data = Map::new();
        let mut expected = false;
        for key in &self.fields {
            let value = p
                .fields
                .get(key)
                .ok_or_else(|| invalid(format!("unknown field {key}")))?;
            let dest = match (kind, key.as_str()) {
                ("project" | "class" | "award" | "certification", "title") => "name",
                ("education", "title") => "institution",
                ("education", "gpa") | ("project", "project_type") => key,
                ("bullet", "text") => "text",
                ("skill", "name") => "name",
                (
                    _,
                    "title" | "organization" | "location" | "degree" | "minor" | "graduation"
                    | "issuer" | "code" | "semester" | "venue" | "status",
                ) => key,
                _ => return Err(invalid(format!("no shared field mapping for {key}"))),
            };
            let unchanged = displayed.get(key) == Some(value) && before["data"][dest].is_string();
            let value = if unchanged {
                before["data"][dest].clone()
            } else if let Some((date, marked)) = (kind == "education" && key == "graduation")
                .then(|| crate::generate::display::stored_graduation(value))
                .flatten()
            {
                expected = marked;
                json!(date)
            } else {
                json!(value)
            };
            data.insert(dest.into(), value);
        }
        for (key, value) in &self.mapped_fields {
            let allowed = ablebase_core::EntityKind::parse(kind)
                .is_some_and(|k| k.has_bullets() && k.form_fields().iter().any(|f| f.name == key));
            if !allowed
                || matches!(key.as_str(), "notes" | "coauthors" | "url" | "github")
                || data.insert(key.clone(), json!(value)).is_some()
            {
                return Err(invalid(format!("Cannot map this value to {key}")));
            }
        }
        // The stored date drops "Expected", so keep that fact as the status.
        let has_status = before["data"]["status"]
            .as_str()
            .is_some_and(|s| !s.trim().is_empty());
        if expected && !has_status && !data.contains_key("status") {
            data.insert("status".into(), json!("In progress"));
        }
        let mut fields = before["fields"].as_array().cloned().unwrap_or_default();
        let mut shared_links = Map::new();
        let mut link_destinations = Vec::new();
        let mut unused_legacy = Map::new();
        for key in &self.links {
            let url = p
                .links
                .get(key)
                .ok_or_else(|| invalid("unknown placement link"))?;
            if !ablebase_core::publication::web_address(url) || matches!(kind, "skill" | "bullet") {
                return Err(invalid("select a web link on a supporting entry"));
            }
            let mut targets = LinkTargets {
                fields: &mut fields,
                legacy_links: &mut unused_legacy,
                data: &mut data,
                shared_links: &mut shared_links,
            };
            link_destinations.push(upsert_shared_link(kind, &before, &mut targets, key, url));
        }
        let parent_id = if kind == "bullet" && self.action == Action::Create {
            Some(
                self.parent_id
                    .clone()
                    .or(parent)
                    .ok_or_else(|| invalid("save the parent first or provide parent_id"))?,
            )
        } else {
            None
        };
        if self.parent_id.is_some() && parent_id.is_none() {
            return Err(invalid("parent_id only applies to a new bullet"));
        }
        // Existing bullets also bind their current Library parent into the preview token.
        let parent_snapshot = if let Some(pid) = parent_id.as_deref() {
            Some(get(db, pid)?)
        } else if kind == "bullet" {
            match source {
                Some(sid) => Some(get(db, &db.get_bullet(sid)?.entity_id)?),
                None => None,
            }
        } else {
            None
        };
        let reuse_skill = kind == "skill" && self.action == Action::Create;
        if self.skill_id.is_some() && !reuse_skill {
            return Err(invalid(
                "skill_id requires creating a skill placement reference",
            ));
        }
        if kind == "bullet" && !self.skills.is_empty() {
            return Err(invalid("link skills to the parent entry"));
        }
        let skill_snapshot = if self.skills.is_empty() && !reuse_skill {
            vec![]
        } else {
            db.list_skills()?
        };
        let token = ablebase_render::sha256_hex(
            json!([
                snapshot,
                children,
                self.resume_id,
                self.expected_revision,
                self.placement_id,
                self.action,
                kind,
                before,
                data,
                shared_links,
                link_destinations,
                parent_snapshot,
                self.skills,
                self.skill_id,
                skill_snapshot
            ])
            .to_string()
            .as_bytes(),
        );
        if self.confirm && self.preview_id.as_deref() != Some(&token) {
            return Err(Error::Conflict(
                "preview changed, preview the shared write again".into(),
            ));
        }
        let mut result = json!({"preview_id":token,"action":self.action,"kind":kind,"before":before,"patch":data,"shared_links":shared_links,"link_destinations":link_destinations,"parent_id":parent_id,"skills":self.skills});
        result["children"] = json!(children);
        result["parent"] = json!(parent_snapshot);
        // Validate with the same writers, without copying drafts, history or unrelated entries.
        let scratch;
        let db = if self.confirm {
            db
        } else {
            let target = if self.action == Action::Create {
                parent_id.as_deref()
            } else {
                source
            };
            let needs_skills = kind == "skill"
                || !self.skills.is_empty()
                || fields.iter().any(|f| f["role"] == "skills");
            scratch = db.evidence_preview(target, needs_skills)?;
            &scratch
        };
        if self.action == Action::Alternative {
            if kind != "bullet"
                || !self.skills.is_empty()
                || data.len() != 1
                || !data.contains_key("text")
            {
                return Err(invalid("an alternative requires only bullet text"));
            }
            let id = source.ok_or_else(|| invalid("alternative requires a source"))?;
            p.variant_id = Some(db.create_variant(id, &p.fields["text"])?);
        } else {
            if self.action == Action::Update && p.variant_id.is_some() {
                return Err(invalid("select primary wording before updating a source"));
            }
            let create = self.action == Action::Create;
            let mut id = if create { None } else { p.source_id.clone() };
            if create && kind == "skill" {
                let matches = candidates(
                    db,
                    data.get("name")
                        .and_then(Value::as_str)
                        .ok_or_else(|| invalid("select name"))?,
                )?;
                if let Some(selected) = &self.skill_id {
                    if !matches.contains(selected) {
                        return Err(invalid("skill_id must match this name or alias"));
                    }
                    id = Some(selected.clone());
                    result["reuse"] = json!(selected);
                } else {
                    match matches.as_slice() {
                        [] => {}
                        [one] => {
                            id = Some(one.clone());
                            result["reuse"] = json!(one);
                        }
                        _ => {
                            return Err(invalid(format!(
                                "ambiguous skill, select an existing ID from {matches:?}"
                            )))
                        }
                    }
                }
            }
            if !create || id.is_none() {
                let written = Write {
                    kind: Some(kind.into()),
                    entry_id: id,
                    parent_id,
                    fields: (!shared_links.is_empty()).then(|| json!(fields)),
                    data,
                    ..Default::default()
                }
                .write(db, create)?;
                id = written["entry_id"].as_str().map(str::to_owned);
            }
            let shared = id.ok_or_else(|| invalid("missing source ID"))?;
            let skill_ids = link_skills(db, &shared, &self.skills)?;
            result["skill_changes"]=json!(skill_ids.iter().map(|id|{
                let prior=skill_snapshot.iter().any(|s|s.id==*id);
                let name=db.get_skill(id)?.name;
                Ok(json!({"name":name,"reuse":prior,"skill_id":(prior||self.confirm).then_some(id)}))
            }).collect::<Result<Vec<Value>>>()?);
            result["skill_ids"] = json!(skill_ids);
            let mut created = Vec::new();
            for child in &mut p.children {
                if !seen.contains(&child.id) {
                    continue;
                }
                let id = db.create_bullet(&shared, &child.fields["text"], false, false)?;
                record(db, "create", "bullet", &id, None, None)?;
                child.source_id = Some(id.clone());
                created.push(json!({"placement_id":child.id,"source_id":id}));
            }
            if self.confirm {
                result["created_children"] = json!(created);
            }
            p.source_id = Some(shared);
            p.variant_id = None;
        }
        if self.confirm {
            result["source_id"] = json!(p.source_id);
            result["variant_id"] = json!(p.variant_id);
        }
        Ok(result)
    }
}
