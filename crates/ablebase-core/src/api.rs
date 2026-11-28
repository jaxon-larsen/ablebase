use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::config::Config;
use crate::db::Db;
use crate::error::{Error, Result};
use crate::models::*;
use crate::scoring;

pub const SCHEMA_VERSION: i64 = 1;

#[derive(Debug, Deserialize)]
pub struct Request {
    pub schema_version: i64,
    #[serde(default)]
    pub id: Option<String>,
    pub command: String,
    #[serde(default)]
    pub params: Value,
}

#[derive(Debug, Serialize)]
pub struct Response {
    pub schema_version: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<ErrorBody>,
}

#[derive(Debug, Serialize)]
pub struct ErrorBody {
    pub code: String,
    pub message: String,
    pub details: Value,
}

impl Response {
    pub fn ok(id: Option<String>, result: Value) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            id,
            ok: true,
            result: Some(result),
            error: None,
        }
    }

    pub fn err(id: Option<String>, e: &Error) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            id,
            ok: false,
            result: None,
            error: Some(ErrorBody {
                code: e.code().into(),
                message: e.to_string(),
                details: e.details(),
            }),
        }
    }
}

pub struct App {
    pub db: Db,
}

impl App {
    pub fn open(db_override: Option<&std::path::Path>) -> Result<Self> {
        let path = db_override
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| Config::load().db_path);
        let db = Db::open(&path)?;
        Ok(Self { db })
    }

    pub fn handle(&mut self, req: Request) -> Result<Value> {
        if req.schema_version != SCHEMA_VERSION {
            return Err(Error::UnsupportedSchema(req.schema_version));
        }
        match req.command.as_str() {
            "entity.get" => self.entity_get(&req.params),
            "entity.list" => self.entity_list(&req.params),
            "entity.upsert" => self.entity_upsert(&req.params),
            "entity.delete" => self.entity_delete(&req.params),
            "link.list" => self.link_list(&req.params),
            "link.upsert" => self.link_upsert(&req.params),
            "link.delete" => self.link_delete(&req.params),
            "job.upsert" => self.job_upsert(&req.params),
            "job.get" => self.job_get(&req.params),
            "job.list" => self.job_list(),
            "score" => self.score(&req.params),
            "selection.get" => self.selection_get(&req.params),
            "selection.list" => self.selection_list(),
            "selection.patch" => self.selection_patch(&req.params),
            "resume.edit" => self.resume_edit(&req.params),
            "validate" => self.validate(&req.params),
            "revision.list" => self.revision_list(&req.params),
            "revision.revert" => self.revision_revert(&req.params),
            "settings.get" => self.settings_get(),
            "settings.set" => self.settings_set(&req.params),
            "settings.preset" => self.settings_preset(&req.params),
            other => Err(Error::UnknownCommand(other.into())),
        }
    }

    fn validate(&self, params: &Value) -> Result<Value> {
        let selection_id = param_str(params, "selection_id")?;
        let strict = params
            .get("strict")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let result = crate::validate::validate_selection(&self.db, selection_id, strict)?;
        Ok(serde_json::to_value(result)?)
    }

    fn revision_list(&self, params: &Value) -> Result<Value> {
        let target_id = params.get("target_id").and_then(|v| v.as_str());
        let limit = params.get("limit").and_then(|v| v.as_u64()).unwrap_or(50) as usize;
        Ok(json!({ "items": self.db.list_revisions(target_id, limit)? }))
    }

    fn revision_revert(&self, params: &Value) -> Result<Value> {
        let id = params
            .get("id")
            .and_then(|v| v.as_i64())
            .ok_or_else(|| Error::InvalidParams("missing integer param: id".into()))?;
        self.db.revert_revision(id)
    }

    fn settings_get(&self) -> Result<Value> {
        Ok(serde_json::to_value(self.db.get_settings()?)?)
    }

    fn settings_set(&self, params: &Value) -> Result<Value> {
        let raw = params.get("settings").unwrap_or(params);
        let parsed: LibrarySettings =
            serde_json::from_value(raw.clone()).map_err(|e| Error::InvalidParams(e.to_string()))?;
        self.db.with_immediate_tx(|| {
            let saved = self.db.upsert_settings(&parsed)?;
            Ok(serde_json::to_value(saved)?)
        })
    }

    fn settings_preset(&self, params: &Value) -> Result<Value> {
        let name = param_str(params, "preset")?;
        let preset = LibrarySettings::preset(name)?;
        self.db.with_immediate_tx(|| {
            let saved = self.db.upsert_settings(&preset)?;
            Ok(serde_json::to_value(saved)?)
        })
    }

    fn job_list(&self) -> Result<Value> {
        Ok(json!({ "items": self.db.list_jobs()? }))
    }

    fn selection_list(&self) -> Result<Value> {
        Ok(json!({ "items": self.db.list_selections()? }))
    }

    fn link_list(&self, params: &Value) -> Result<Value> {
        let entity_id = params.get("entity_id").and_then(|v| v.as_str());
        Ok(json!({ "items": self.db.list_entity_links(entity_id)? }))
    }

    fn link_upsert(&self, params: &Value) -> Result<Value> {
        let from_id = param_str(params, "from_id")?.to_string();
        let to_id = param_str(params, "to_id")?.to_string();
        let rel = params
            .get("rel")
            .and_then(|v| v.as_str())
            .unwrap_or("related")
            .to_string();
        self.db.upsert_entity_link(EntityLink {
            from_id,
            to_id,
            rel,
        })?;
        Ok(json!({ "ok": true }))
    }

    fn link_delete(&self, params: &Value) -> Result<Value> {
        let from_id = param_str(params, "from_id")?;
        let to_id = param_str(params, "to_id")?;
        let rel = params.get("rel").and_then(|v| v.as_str());
        let deleted = self.db.delete_entity_link(from_id, to_id, rel)?;
        Ok(json!({ "deleted": deleted }))
    }

    fn entity_get(&self, params: &Value) -> Result<Value> {
        let kind = param_kind(params)?;
        let id = param_str(params, "id")?;
        let v = match kind {
            EntityKind::Profile => serde_json::to_value(self.db.get_profile()?)?,
            EntityKind::Experience => serde_json::to_value(self.db.get_experience(id)?)?,
            EntityKind::Education => serde_json::to_value(self.db.get_education(id)?)?,
            EntityKind::Project => serde_json::to_value(self.db.get_project(id)?)?,
            EntityKind::Skill => serde_json::to_value(self.db.get_skill(id)?)?,
            EntityKind::Award => serde_json::to_value(self.db.get_award(id)?)?,
            EntityKind::Certification => serde_json::to_value(self.db.get_certification(id)?)?,
            EntityKind::Class => serde_json::to_value(self.db.get_class(id)?)?,
            EntityKind::Publication => serde_json::to_value(self.db.get_publication(id)?)?,
            EntityKind::Bullet => serde_json::to_value(self.db.get_bullet(id)?)?,
        };
        Ok(v)
    }

    fn entity_list(&self, params: &Value) -> Result<Value> {
        let kind = param_kind(params)?;
        let items = match kind {
            EntityKind::Profile => {
                let p = self.db.get_profile().ok();
                json!(p.into_iter().collect::<Vec<_>>())
            }
            EntityKind::Experience => serde_json::to_value(self.db.list_experience()?)?,
            EntityKind::Education => serde_json::to_value(self.db.list_education()?)?,
            EntityKind::Project => serde_json::to_value(self.db.list_projects()?)?,
            EntityKind::Skill => serde_json::to_value(self.db.list_skills()?)?,
            EntityKind::Award => serde_json::to_value(self.db.list_awards()?)?,
            EntityKind::Certification => serde_json::to_value(self.db.list_certifications()?)?,
            EntityKind::Class => serde_json::to_value(self.db.list_classes()?)?,
            EntityKind::Publication => serde_json::to_value(self.db.list_publications()?)?,
            EntityKind::Bullet => {
                let eid = params.get("entity_id").and_then(|v| v.as_str());
                serde_json::to_value(self.db.list_bullets(eid)?)?
            }
        };
        Ok(json!({ "items": items }))
    }

    fn entity_upsert(&self, params: &Value) -> Result<Value> {
        let kind = param_kind(params)?;
        let entity = params
            .get("entity")
            .ok_or_else(|| Error::InvalidParams("missing entity".into()))?;
        let target_id_hint = if kind == EntityKind::Profile {
            Some("profile".to_string())
        } else {
            entity
                .get("id")
                .and_then(|v| v.as_str())
                .map(str::to_string)
        };
        self.db.with_immediate_tx(|| {
            let old_json = match target_id_hint.as_deref() {
                Some(id) if !id.is_empty() => self.db.snapshot_entity_json(kind, id)?,
                _ => None,
            };
            let id = self.db.upsert_entity_from_value(kind, entity)?;
            if let Some(old) = old_json {
                let new_json = self.db.snapshot_entity_json(kind, &id)?;
                self.db.record_revision(crate::revision::NewRevision {
                    action: "upsert",
                    target_kind: kind.as_str(),
                    target_id: &id,
                    field: None,
                    old_value: Some(&old),
                    new_value: new_json.as_deref(),
                    source: "api",
                })?;
            }
            Ok(json!({ "id": id }))
        })
    }

    fn entity_delete(&self, params: &Value) -> Result<Value> {
        let kind = param_kind(params)?;
        let id = param_str(params, "id")?;
        self.db.with_immediate_tx(|| {
            let snap = self.db.snapshot_delete_json(kind, id)?;
            self.db.delete_entity(kind, id)?;
            self.db.record_revision(crate::revision::NewRevision {
                action: "delete",
                target_kind: kind.as_str(),
                target_id: id,
                field: None,
                old_value: Some(&snap),
                new_value: None,
                source: "api",
            })?;
            Ok(json!({ "deleted": true }))
        })
    }

    fn job_upsert(&self, params: &Value) -> Result<Value> {
        let job_v = params
            .get("job")
            .cloned()
            .ok_or_else(|| Error::InvalidParams("missing job".into()))?;
        let job: Job =
            serde_json::from_value(job_v).map_err(|e| Error::InvalidParams(e.to_string()))?;
        let id = self.db.upsert_job(job)?;
        Ok(json!({ "id": id }))
    }

    fn job_get(&self, params: &Value) -> Result<Value> {
        let id = param_str(params, "id")?;
        Ok(serde_json::to_value(self.db.get_job(id)?)?)
    }

    fn score(&self, params: &Value) -> Result<Value> {
        let job_id = param_str(params, "job_id")?;
        let result = scoring::score_job(&self.db, job_id)?;
        Ok(serde_json::to_value(result)?)
    }

    fn selection_get(&self, params: &Value) -> Result<Value> {
        let id = param_str(params, "id")?;
        Ok(serde_json::to_value(self.db.get_selection(id)?)?)
    }

    fn selection_patch(&self, params: &Value) -> Result<Value> {
        let id = param_str(params, "id")?;
        self.db.with_immediate_tx(|| {
            let mut sel = self.db.get_selection(id)?;
            let include = params.get("include");
            if let Some(typed) = include.filter(|value| value.is_object()) {
                let typed: Included = serde_json::from_value(typed.clone())
                    .map_err(|e| Error::InvalidParams(e.to_string()))?;
                for (current, added) in [
                    (&mut sel.included.entities, typed.entities),
                    (&mut sel.included.bullets, typed.bullets),
                    (&mut sel.included.skills, typed.skills),
                ] {
                    for id in added {
                        if !current.contains(&id) {
                            current.push(id);
                        }
                    }
                }
            } else if let Some(inc) = include.and_then(Value::as_array) {
                for item in inc {
                    if let Some(s) = item.as_str() {
                        if s.contains(':') {
                            if !sel.included.bullets.iter().any(|b| b == s) {
                                sel.included.bullets.push(s.to_string());
                            }
                        } else if s.starts_with("skills/")
                            || s.contains("/skills/")
                            || s.starts_with("tools/")
                            || s.contains("/tools/")
                        {
                            if !sel.included.skills.iter().any(|b| b == s) {
                                sel.included.skills.push(s.to_string());
                            }
                        } else if !sel.included.entities.iter().any(|b| b == s) {
                            sel.included.entities.push(s.to_string());
                        }
                    }
                }
            }
            if let Some(exc) = params.get("exclude").and_then(|v| v.as_array()) {
                for item in exc {
                    if let Some(s) = item.as_str() {
                        sel.included.bullets.retain(|b| b != s);
                        sel.included.skills.retain(|b| b != s);
                        sel.included.entities.retain(|b| b != s);
                    }
                }
            }
            if let Some(unhide) = params.get("unhide").and_then(Value::as_array) {
                sel.presentation.hidden.retain(|id| {
                    !unhide
                        .iter()
                        .any(|value| value.as_str() == Some(id.as_str()))
                });
            }
            let pinned = &mut sel.presentation.pinned_bullets;
            pinned.retain(|id| sel.included.bullets.contains(id));
            if let Some(pin_bullets) = params.get("pin_bullets").and_then(Value::as_array) {
                for id in pin_bullets.iter().filter_map(Value::as_str) {
                    if sel.included.bullets.iter().any(|bullet| bullet == id)
                        && !pinned.iter().any(|bullet| bullet == id)
                    {
                        pinned.push(id.to_string());
                    }
                }
            }
            let pinned_entities = &mut sel.presentation.pinned_entities;
            pinned_entities.retain(|id| sel.included.entities.contains(id));
            if let Some(pin_ent) = params.get("pin_entities").and_then(Value::as_array) {
                for id in pin_ent.iter().filter_map(Value::as_str) {
                    if sel.included.entities.iter().any(|entity| entity == id)
                        && !pinned_entities.iter().any(|entity| entity == id)
                    {
                        pinned_entities.push(id.to_string());
                    }
                }
            }
            self.db.upsert_selection(sel)?;
            let saved = self.db.get_selection(id)?;
            Ok(serde_json::to_value(saved)?)
        })
    }

    fn resume_edit(&self, params: &Value) -> Result<Value> {
        let selection_id = param_str(params, "selection_id")?;
        let target = param_str(params, "target")?;
        let scope = param_str(params, "scope")?;
        let field = params
            .get("field")
            .and_then(|v| v.as_str())
            .unwrap_or_else(|| infer_edit_field(target));

        let text = params
            .get("text")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .or_else(|| {
                params.get("value").and_then(|v| match v {
                    Value::String(s) => Some(s.clone()),
                    Value::Bool(b) => Some(b.to_string()),
                    Value::Number(n) => Some(n.to_string()),
                    Value::Array(_) | Value::Object(_) => Some(v.to_string()),
                    _ => None,
                })
            });

        self.db.with_immediate_tx(|| {
            let mut sel = self.db.get_selection(selection_id)?;

            match scope {
                "once" => {
                    apply_once_edit(&self.db, &mut sel, target, field, text.as_deref(), params)?;
                    self.db.upsert_selection(sel.clone())?;
                }
                "library" => {
                    if params.get("confirm_library").and_then(|v| v.as_bool()) != Some(true) {
                        return Err(Error::InvalidParams(
                            "library scope requires confirm_library: true (--confirm-library)"
                                .into(),
                        ));
                    }
                    let new_text = text.as_deref().ok_or_else(|| {
                        Error::InvalidParams("library scope requires text/value".into())
                    })?;
                    let (lib_kind, lib_id) = infer_library_target(target)?;
                    let old_json = self.db.snapshot_entity_json(lib_kind, lib_id)?;
                    apply_library_edit(&self.db, target, field, new_text)?;
                    let new_json = self.db.snapshot_entity_json(lib_kind, lib_id)?;
                    self.db.record_revision(crate::revision::NewRevision {
                        action: "resume_edit_library",
                        target_kind: lib_kind.as_str(),
                        target_id: lib_id,
                        field: Some(field),
                        old_value: old_json.as_deref(),
                        new_value: new_json.as_deref(),
                        source: "api",
                    })?;
                    // Clear conflicting one-time text override
                    sel.presentation.text.remove(target);
                    self.db.upsert_selection(sel.clone())?;
                }
                other => {
                    return Err(Error::InvalidParams(format!(
                        "scope must be once|library, got {other}"
                    )));
                }
            }

            Ok(json!({
                "selection": sel,
                "scope": scope,
                "target": target,
                "field": field,
            }))
        })
    }
}

fn infer_library_target(target: &str) -> Result<(EntityKind, &str)> {
    if target.contains(':') {
        Ok((EntityKind::Bullet, target))
    } else if target.starts_with("skills/") || target.starts_with("tools/") {
        Ok((EntityKind::Skill, target))
    } else if target.starts_with("experience/") {
        Ok((EntityKind::Experience, target))
    } else if target.starts_with("projects/") || target.starts_with("project/") {
        Ok((EntityKind::Project, target))
    } else if target.starts_with("education/") {
        Ok((EntityKind::Education, target))
    } else if target.starts_with("awards/") || target.starts_with("award/") {
        Ok((EntityKind::Award, target))
    } else if target.starts_with("certifications/") || target.starts_with("certification/") {
        Ok((EntityKind::Certification, target))
    } else if target.starts_with("classes/") || target.starts_with("class/") {
        Ok((EntityKind::Class, target))
    } else if target.starts_with("publications/") || target.starts_with("publication/") {
        Ok((EntityKind::Publication, target))
    } else if target == "profile" || target.starts_with("profile.") {
        Ok((EntityKind::Profile, "profile"))
    } else {
        Err(Error::InvalidParams(format!(
            "cannot library-edit target: {target}"
        )))
    }
}

fn infer_edit_field(target: &str) -> &'static str {
    if target == "section_order" || target.starts_with("section_order") {
        "section_order"
    } else if target == "labels.show_project_type" || target == "show_project_type" {
        "show_project_type"
    } else if target == "density" || target == "file_kind" || target == "label" {
        if target == "density" {
            "density"
        } else if target == "file_kind" {
            "file_kind"
        } else {
            "label"
        }
    } else if target.starts_with("skill_category:") {
        "skill_category"
    } else if target.contains(':') {
        "text"
    } else if target.starts_with("skills/") || target.starts_with("tools/") {
        "name"
    } else {
        "text"
    }
}

fn require_non_blank(text: Option<&str>, msg: &str) -> Result<String> {
    let t = text.ok_or_else(|| Error::InvalidParams(msg.into()))?;
    let trimmed = t.trim();
    if trimmed.is_empty() {
        return Err(Error::InvalidParams("text must not be blank".into()));
    }
    Ok(trimmed.to_string())
}

fn apply_once_edit(
    db: &crate::Db,
    sel: &mut Selection,
    target: &str,
    field: &str,
    text: Option<&str>,
    params: &Value,
) -> Result<()> {
    match field {
        "text" => {
            let t = require_non_blank(text, "missing text for once edit")?;
            sel.presentation.text.insert(target.to_string(), t);
        }
        "density" => {
            let raw = text.ok_or_else(|| Error::InvalidParams("missing density value".into()))?;
            let density: Density = serde_json::from_value(Value::String(raw.trim().to_lowercase()))
                .map_err(|_| {
                    Error::InvalidParams(format!(
                        "density must be compact|standard|spacious, got {raw}"
                    ))
                })?;
            sel.presentation.density = Some(density);
        }
        "file_kind" => {
            let raw = text.ok_or_else(|| Error::InvalidParams("missing file_kind value".into()))?;
            let fk: ResumeFileKind =
                serde_json::from_value(Value::String(raw.trim().to_lowercase())).map_err(|_| {
                    Error::InvalidParams(format!("file_kind must be pdf|docx, got {raw}"))
                })?;
            sel.presentation.file_kind = Some(fk);
        }
        "label" => {
            let trimmed = text
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            sel.label = trimmed;
        }
        "skill_category" => {
            let heading = text
                .ok_or_else(|| Error::InvalidParams("missing value for skill_category".into()))?;
            let skill_id = target.strip_prefix("skill_category:").unwrap_or(target);
            let allowed = db.get_settings()?.presentation.skill_headings;
            if !allowed.iter().any(|h| h == heading) {
                return Err(Error::InvalidParams(format!(
                    "skill_category must be one of {:?}",
                    allowed
                )));
            }
            sel.presentation
                .skill_categories
                .insert(skill_id.to_string(), heading.to_string());
        }
        "show_project_type" => {
            let v = match text {
                Some("true") | Some("1") => true,
                Some("false") | Some("0") => false,
                Some(other) => {
                    return Err(Error::InvalidParams(format!(
                        "show_project_type must be bool, got {other}"
                    )));
                }
                None => params
                    .get("value")
                    .and_then(|v| v.as_bool())
                    .ok_or_else(|| {
                        Error::InvalidParams("missing value for show_project_type".into())
                    })?,
            };
            sel.presentation.labels.show_project_type = Some(v);
        }
        "section_order" => {
            let order: Vec<String> =
                if let Some(arr) = params.get("value").and_then(|v| v.as_array()) {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(|s| s.to_string()))
                        .collect()
                } else if let Some(t) = text {
                    serde_json::from_str(t).map_err(|e| Error::InvalidParams(e.to_string()))?
                } else {
                    return Err(Error::InvalidParams("missing section_order value".into()));
                };
            sel.presentation.section_order = Some(order);
        }
        "hidden" => {
            if !sel.presentation.hidden.iter().any(|h| h == target) {
                sel.presentation.hidden.push(target.to_string());
            }
        }
        "unhide" => {
            sel.presentation.hidden.retain(|h| h != target);
        }
        "name" => {
            // One-time display name for skill/entity
            let t = require_non_blank(text, "missing text for name override")?;
            sel.presentation.text.insert(target.to_string(), t);
        }
        other => {
            return Err(Error::InvalidParams(format!("unknown field: {other}")));
        }
    }
    Ok(())
}

fn apply_library_edit(db: &crate::Db, target: &str, field: &str, new_text: &str) -> Result<()> {
    let new_text = require_non_blank(Some(new_text), "library scope requires text/value")?;
    if target.contains(':') {
        // bullet
        let mut b = db.get_bullet(target)?;
        b.text = new_text.to_string();
        db.upsert_bullet(b)?;
        return Ok(());
    }
    if target.starts_with("skills/") || target.starts_with("tools/") {
        let mut s = db.get_skill(target)?;
        match field {
            "name" | "text" => s.name = new_text.to_string(),
            other => {
                return Err(Error::InvalidParams(format!(
                    "library skill edit field must be name, got {other}"
                )));
            }
        }
        db.upsert_skill(s)?;
        return Ok(());
    }
    if target.starts_with("experience/") {
        let mut e = db.get_experience(target)?;
        e.title = new_text.to_string();
        db.upsert_experience(e)?;
        return Ok(());
    }
    if target.starts_with("projects/") || target.starts_with("project/") {
        let mut p = db.get_project(target)?;
        p.name = new_text.to_string();
        db.upsert_project(p)?;
        return Ok(());
    }
    if target.starts_with("education/") {
        let mut e = db.get_education(target)?;
        e.institution = new_text.to_string();
        db.upsert_education(e)?;
        return Ok(());
    }
    if target.starts_with("awards/") || target.starts_with("award/") {
        let mut a = db.get_award(target)?;
        a.name = new_text.to_string();
        db.upsert_award(a)?;
        return Ok(());
    }
    if target.starts_with("certifications/") || target.starts_with("certification/") {
        let mut c = db.get_certification(target)?;
        c.name = new_text.to_string();
        db.upsert_certification(c)?;
        return Ok(());
    }
    if target.starts_with("classes/") || target.starts_with("class/") {
        let mut c = db.get_class(target)?;
        c.name = new_text.to_string();
        db.upsert_class(c)?;
        return Ok(());
    }
    if target.starts_with("publications/") || target.starts_with("publication/") {
        let mut p = db.get_publication(target)?;
        p.title = new_text.to_string();
        db.upsert_publication(p)?;
        return Ok(());
    }
    if target == "profile" || target.starts_with("profile.") {
        let mut p = db.get_profile().unwrap_or(Profile {
            id: "profile".into(),
            full_name: "Candidate".into(),
            headline: None,
            email: None,
            phone: None,
            location: None,
            links: serde_json::json!({}),
            summary: None,
            updated_at: String::new(),
        });
        if target == "profile" || target == "profile.full_name" {
            p.full_name = new_text.to_string();
        } else if target == "profile.summary" {
            p.summary = Some(new_text.to_string());
        } else {
            return Err(Error::InvalidParams(format!(
                "unsupported profile target: {target}"
            )));
        }
        db.upsert_profile(p)?;
        return Ok(());
    }
    Err(Error::InvalidParams(format!(
        "cannot library-edit target: {target}"
    )))
}

fn param_kind(params: &Value) -> Result<EntityKind> {
    let s = param_str(params, "kind")?;
    EntityKind::parse(s).ok_or_else(|| Error::InvalidParams(format!("unknown kind: {s}")))
}

fn param_str<'a>(params: &'a Value, key: &str) -> Result<&'a str> {
    params
        .get(key)
        .and_then(|v| v.as_str())
        .ok_or_else(|| Error::InvalidParams(format!("missing string param: {key}")))
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::Internal(e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    #[test]
    fn upsert_cert_omits_timestamps() {
        let mut app = App {
            db: Db::open_in_memory().unwrap(),
        };
        let upserted = app
            .handle(Request {
                schema_version: SCHEMA_VERSION,
                id: None,
                command: "entity.upsert".into(),
                params: json!({
                    "kind": "certification",
                    "entity": {
                        "id": "certifications/aws-saa",
                        "name": "AWS Certified Solutions Architect – Associate",
                        "issuer": "Amazon Web Services",
                        "date": "2024-06",
                        "keywords": ["aws", "cloud"]
                    }
                }),
            })
            .unwrap();
        assert_eq!(upserted["id"], "certifications/aws-saa");
        let listed = app
            .handle(Request {
                schema_version: SCHEMA_VERSION,
                id: None,
                command: "entity.list".into(),
                params: json!({ "kind": "certification" }),
            })
            .unwrap();
        let items = listed["items"].as_array().unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["id"], "certifications/aws-saa");
        assert!(!items[0]["created_at"].as_str().unwrap().is_empty());
        assert!(!items[0]["updated_at"].as_str().unwrap().is_empty());
    }

    #[test]
    fn settings_api_and_dynamic_skill_category_edit() {
        let mut app = App {
            db: Db::open_in_memory().unwrap(),
        };
        let initial = app
            .handle(Request {
                schema_version: SCHEMA_VERSION,
                id: None,
                command: "settings.get".into(),
                params: json!({}),
            })
            .unwrap();
        assert_eq!(initial["scoring"]["downrank_soft_roles"], false);

        let preset = app
            .handle(Request {
                schema_version: SCHEMA_VERSION,
                id: None,
                command: "settings.preset".into(),
                params: json!({ "preset": "tech-starter" }),
            })
            .unwrap();
        assert_eq!(preset["scoring"]["downrank_soft_roles"], true);

        let mut custom: LibrarySettings = serde_json::from_value(preset).unwrap();
        custom.presentation.skill_headings = vec!["Core".into(), "Other".into()];
        let updated = app
            .handle(Request {
                schema_version: SCHEMA_VERSION,
                id: None,
                command: "settings.set".into(),
                params: json!({ "settings": custom }),
            })
            .unwrap();
        assert_eq!(
            updated["presentation"]["skill_headings"],
            json!(["Core", "Other"])
        );

        app.db
            .upsert_job(Job {
                id: "job/demo".into(),
                title: None,
                company: None,
                source_url: None,
                jd_text: String::new(),
                mode: "job".into(),
                created_at: String::new(),
                updated_at: String::new(),
            })
            .unwrap();
        app.db
            .upsert_selection(Selection {
                id: "selection/demo".into(),
                job_id: "job/demo".into(),
                label: None,
                page_target: 1.0,
                included: Included::default(),
                score_snapshot: None,
                presentation: PresentationOverrides::default(),
                created_at: String::new(),
                updated_at: String::new(),
            })
            .unwrap();

        let edited = app
            .handle(Request {
                schema_version: SCHEMA_VERSION,
                id: None,
                command: "resume.edit".into(),
                params: json!({
                    "selection_id": "selection/demo",
                    "target": "skill_category:skills/python",
                    "scope": "once",
                    "text": "Core"
                }),
            })
            .unwrap();
        assert_eq!(
            edited["selection"]["presentation"]["skill_categories"]["skills/python"],
            "Core"
        );
    }

    #[test]
    fn library_write_guard_and_revision_revert_cover_edit_delete_and_replace() {
        let mut app = App {
            db: Db::open_in_memory().unwrap(),
        };
        app.handle(Request {
            schema_version: SCHEMA_VERSION,
            id: None,
            command: "entity.upsert".into(),
            params: json!({
                "kind": "skill",
                "entity": {
                    "id": "skills/languages/rust",
                    "name": "Rust",
                    "category": "languages",
                    "keywords": ["rust"]
                }
            }),
        })
        .unwrap();
        app.db
            .upsert_job(Job {
                id: "job/r".into(),
                title: None,
                company: None,
                source_url: None,
                jd_text: String::new(),
                mode: "job".into(),
                created_at: String::new(),
                updated_at: String::new(),
            })
            .unwrap();
        app.db
            .upsert_selection(Selection {
                id: "selection/r".into(),
                job_id: "job/r".into(),
                label: None,
                page_target: 1.0,
                included: Included::default(),
                score_snapshot: None,
                presentation: PresentationOverrides::default(),
                created_at: String::new(),
                updated_at: String::new(),
            })
            .unwrap();

        // Guard rejects library edit without confirm_library: true
        let err = app
            .handle(Request {
                schema_version: SCHEMA_VERSION,
                id: None,
                command: "resume.edit".into(),
                params: json!({
                    "selection_id": "selection/r",
                    "target": "skills/languages/rust",
                    "scope": "library",
                    "text": "Rust Lang"
                }),
            })
            .unwrap_err();
        assert!(err.to_string().contains("confirm_library"));

        // Blank text rejected
        let blank_err = app
            .handle(Request {
                schema_version: SCHEMA_VERSION,
                id: None,
                command: "resume.edit".into(),
                params: json!({
                    "selection_id": "selection/r",
                    "target": "skills/languages/rust",
                    "scope": "once",
                    "text": "   "
                }),
            })
            .unwrap_err();
        assert!(blank_err.to_string().contains("blank"));

        // Confirmed library edit logs revision and reverts cleanly
        app.handle(Request {
            schema_version: SCHEMA_VERSION,
            id: None,
            command: "resume.edit".into(),
            params: json!({
                "selection_id": "selection/r",
                "target": "skills/languages/rust",
                "scope": "library",
                "text": "Rust Lang",
                "confirm_library": true
            }),
        })
        .unwrap();
        assert_eq!(
            app.db.get_skill("skills/languages/rust").unwrap().name,
            "Rust Lang"
        );

        let revs = app
            .db
            .list_revisions(Some("skills/languages/rust"), 10)
            .unwrap();
        assert_eq!(revs.len(), 1);
        app.db.revert_revision(revs[0].id).unwrap();
        assert_eq!(
            app.db.get_skill("skills/languages/rust").unwrap().name,
            "Rust"
        );

        // Delete snapshots entity + bullets and reverts cleanly
        app.handle(Request {
            schema_version: SCHEMA_VERSION,
            id: None,
            command: "entity.delete".into(),
            params: json!({ "kind": "skill", "id": "skills/languages/rust" }),
        })
        .unwrap();
        assert!(app.db.get_skill("skills/languages/rust").is_err());
        let del_rev = app
            .db
            .list_revisions(Some("skills/languages/rust"), 10)
            .unwrap()
            .into_iter()
            .find(|r| r.action == "delete")
            .unwrap();
        app.db.revert_revision(del_rev.id).unwrap();
        assert_eq!(
            app.db.get_skill("skills/languages/rust").unwrap().name,
            "Rust"
        );

        // Replace import keeps library_revision intact and can be reverted without double-logging
        let new_bundle = crate::interchange::LibraryBundle {
            format_version: 1,
            profile: None,
            experience: vec![],
            education: vec![],
            projects: vec![],
            skills: vec![],
            awards: vec![],
            certifications: vec![],
            classes: vec![],
            publications: vec![],
            bullets: vec![],
            links: vec![],
            jobs: vec![],
            selections: vec![],
            settings: None,
        };
        app.db
            .import_library_bundle(&new_bundle, crate::interchange::ImportMode::Replace, None)
            .unwrap();
        assert!(app.db.get_skill("skills/languages/rust").is_err());
        let rep_revs = app.db.list_revisions(Some("library"), 10).unwrap();
        assert_eq!(rep_revs.len(), 1);
        assert_eq!(rep_revs[0].action, "replace_import");
        app.db.revert_revision(rep_revs[0].id).unwrap();
        assert_eq!(
            app.db.get_skill("skills/languages/rust").unwrap().name,
            "Rust"
        );
        let after_revert = app.db.list_revisions(Some("library"), 10).unwrap();
        assert_eq!(after_revert.len(), 2);
        assert_eq!(after_revert[0].action, "revert");

        // Flat include array treats tools/ IDs as skills
        app.handle(Request {
            schema_version: SCHEMA_VERSION,
            id: None,
            command: "entity.upsert".into(),
            params: json!({
                "kind": "skill",
                "entity": {
                    "id": "tools/platforms/linux",
                    "name": "Linux",
                    "category": "tools",
                    "keywords": ["linux"]
                }
            }),
        })
        .unwrap();
        app.handle(Request {
            schema_version: SCHEMA_VERSION,
            id: None,
            command: "selection.patch".into(),
            params: json!({
                "id": "selection/r",
                "include": ["tools/platforms/linux"]
            }),
        })
        .unwrap();
        let patched_sel = app.db.get_selection("selection/r").unwrap();
        assert!(patched_sel
            .included
            .skills
            .contains(&"tools/platforms/linux".to_string()));
        assert!(!patched_sel
            .included
            .entities
            .contains(&"tools/platforms/linux".to_string()));
    }
}
