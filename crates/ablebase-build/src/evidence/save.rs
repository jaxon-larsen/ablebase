use super::*;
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

impl Save {
    pub fn run(self, path: &Path) -> Result<Value> {
        let mut output = Value::Null;
        let revision = if self.confirm {
            let db = Db::open_documents(path)?;
            db.change_resume(&self.resume_id, self.expected_revision, |r| {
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
        let parent = r
            .document
            .sections
            .iter()
            .flat_map(|s| &s.placements)
            .find(|p| p.children.iter().any(|c| c.id == self.placement_id))
            .and_then(|p| p.source_id.clone());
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
        if self.fields.is_empty() && self.links.is_empty() && self.skills.is_empty() {
            return Err(invalid("select fields, links or skills"));
        }
        let mut data = Map::new();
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
            data.insert(dest.into(), json!(value));
        }
        for key in &self.links {
            if !matches!(key.as_str(), "url" | "github") {
                return Err(invalid("choose url or github for shared links"));
            }
            data.insert(
                key.clone(),
                json!(p
                    .links
                    .get(key)
                    .ok_or_else(|| invalid("unknown placement link"))?),
            );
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
        let parent_snapshot = parent_id.as_deref().map(|id| get(db, id)).transpose()?;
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
                self.resume_id,
                self.expected_revision,
                self.placement_id,
                self.action,
                kind,
                before,
                data,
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
        let mut result = json!({"preview_id":token,"action":self.action,"kind":kind,"before":before,"patch":data,"parent_id":parent_id,"skills":self.skills});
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
            scratch = db.evidence_preview(target, kind == "skill" || !self.skills.is_empty())?;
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
                    fields: None,
                    description: None,
                    skills: vec![],
                    data,
                }
                .write(db, create)?;
                id = written["entry_id"].as_str().map(str::to_owned);
            }
            let shared = id.ok_or_else(|| invalid("missing source ID"))?;
            result["skill_ids"] = json!(link_skills(db, &shared, &self.skills)?);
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
