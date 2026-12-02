use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::command::{Command, LibraryExportParams, LibraryImportParams};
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

    /// Shared envelope + process exit code for CLI / JSON hosts.
    pub fn from_result(id: Option<String>, res: std::result::Result<Value, Error>) -> (Self, i32) {
        match res {
            Ok(v) => (Self::ok(id, v), 0),
            Err(e) => {
                let code = e.exit_code();
                (Self::err(id, &e), code)
            }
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
        let cmd = Command::parse(&req.command, &req.params)?;
        self.execute(cmd)
    }

    /// Run a parsed command. Host-only commands (`pack` / `render` / `site.export`)
    /// must go through `ablebase_build::handle_request`.
    pub fn execute(&mut self, cmd: Command) -> Result<Value> {
        match cmd {
            Command::EntityGet(p) => self.entity_get(&p),
            Command::EntityList(p) => self.entity_list(&p),
            Command::EntityUpsert(p) => self.entity_upsert(&p),
            Command::EntityDelete(p) => self.entity_delete(&p),
            Command::LinkList(p) => self.link_list(&p),
            Command::LinkUpsert(p) => self.link_upsert(&p),
            Command::LinkDelete(p) => self.link_delete(&p),
            Command::JobUpsert(p) => self.job_upsert(&p),
            Command::JobGet(p) => self.job_get(&p),
            Command::JobList => self.job_list(),
            Command::Score(p) => self.score(&p),
            Command::SelectionGet(p) => self.selection_get(&p),
            Command::SelectionList => self.selection_list(),
            Command::SelectionPatch(p) => self.selection_patch(&p),
            Command::SelectionEvidence(p) => self.selection_evidence(&p),
            Command::SelectionApplyEvidence(p) => self.selection_apply_evidence(&p),
            Command::ResumeEdit(p) => self.resume_edit(&p),
            Command::Validate(p) => self.validate(&p),
            Command::LinksCheck(p) => self.links_check(&p),
            Command::RevisionList(p) => self.revision_list(&p),
            Command::RevisionRevert(p) => self.revision_revert(&p),
            Command::SettingsGet => self.settings_get(),
            Command::SettingsSet(p) => self.settings_set(&p),
            Command::SettingsPreset(p) => self.settings_preset(&p),
            Command::SettingsPatch(p) => self.settings_patch(&p),
            Command::SkillSetHeading(p) => self.skill_set_heading(&p),
            Command::EntityKinds => self.entity_kinds(),
            Command::LibraryExport(p) => self.library_export(&p),
            Command::LibraryImport(p) => self.library_import(&p),
            Command::Pack(_) | Command::Render(_) | Command::SiteExport(_) => {
                Err(Error::UnknownCommand(
                    "pack/render/site.export require ablebase_build::handle_request".into(),
                ))
            }
        }
    }

    fn entity_kinds(&self) -> Result<Value> {
        Ok(json!({
            "items": crate::form_schema::library_kind_descriptors(),
        }))
    }

    fn selection_evidence(&self, params: &Value) -> Result<Value> {
        let id = param_str(params, "id")?;
        Ok(serde_json::to_value(crate::evidence::selection_evidence(
            &self.db, id,
        )?)?)
    }

    fn selection_apply_evidence(&self, params: &Value) -> Result<Value> {
        let id = param_str(params, "id")?;
        crate::evidence::apply_evidence(&self.db, id, params)
    }

    fn skill_set_heading(&self, params: &Value) -> Result<Value> {
        let skill_id = param_str(params, "skill_id")?;
        let heading = match params.get("heading") {
            None | Some(Value::Null) => None,
            Some(Value::String(s)) => Some(s.as_str()),
            Some(_) => {
                return Err(Error::InvalidParams(
                    "heading must be a string or null".into(),
                ))
            }
        };
        crate::evidence::skill_set_heading(&self.db, skill_id, heading)
    }

    fn settings_patch(&self, params: &Value) -> Result<Value> {
        crate::evidence::settings_patch(&self.db, params)
    }

    fn library_export(&self, params: &LibraryExportParams) -> Result<Value> {
        crate::interchange::export_zip(&self.db, Path::new(&params.path), params.include_jobs)?;
        Ok(json!({ "path": params.path }))
    }

    fn library_import(&self, params: &LibraryImportParams) -> Result<Value> {
        let upserted = crate::interchange::import_zip(
            &self.db,
            Path::new(&params.path),
            params.mode,
            params.include_settings,
        )?;
        Ok(json!({ "upserted": upserted }))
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

    fn links_check(&self, params: &Value) -> Result<Value> {
        let selection_id = params.get("selection_id").and_then(|v| v.as_str());
        let include_excluded = params
            .get("include_excluded")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let strict = params
            .get("strict")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let report = crate::links::check_links(&self.db, selection_id, include_excluded, strict)?;
        Ok(serde_json::to_value(report)?)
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
        self.db.get_entity(kind, id)?.to_value()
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
            crate::evidence::apply_selection_patch_fields(&mut sel, params)?;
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
                    let (lib_kind, lib_id) = crate::entity::infer_library_target(target)?;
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
    } else if crate::BulletRef::entity_id_of(target).is_some() {
        "text"
    } else if EntityKind::Skill.id_matches(target) {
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
    db.apply_entity_primary_edit(target, field, &new_text)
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
    fn entity_kinds_and_skill_heading_and_settings_patch() {
        let mut app = App {
            db: Db::open_in_memory().unwrap(),
        };
        let kinds = app
            .handle(Request {
                schema_version: SCHEMA_VERSION,
                id: None,
                command: "entity.kinds".into(),
                params: json!({}),
            })
            .unwrap();
        let items = kinds["items"].as_array().unwrap();
        assert!(items.iter().any(|k| k["kind"] == "skill"));
        assert!(
            items.iter().find(|k| k["kind"] == "experience").unwrap()["fields"]
                .as_array()
                .unwrap()
                .iter()
                .any(|f| f["name"] == "title")
        );

        app.handle(Request {
            schema_version: SCHEMA_VERSION,
            id: None,
            command: "entity.upsert".into(),
            params: json!({
                "kind": "skill",
                "entity": { "id": "skills/lang/rust", "name": "Rust", "skill_kind": "skill" }
            }),
        })
        .unwrap();
        let set = app
            .handle(Request {
                schema_version: SCHEMA_VERSION,
                id: None,
                command: "skill.set_heading".into(),
                params: json!({ "skill_id": "skills/lang/rust", "heading": "Languages" }),
            })
            .unwrap();
        assert_eq!(set["heading"], "Languages");
        let settings = app
            .handle(Request {
                schema_version: SCHEMA_VERSION,
                id: None,
                command: "settings.get".into(),
                params: json!({}),
            })
            .unwrap();
        assert_eq!(
            settings["presentation"]["skill_heading_overrides"]["skills/lang/rust"],
            "Languages"
        );

        let patched = app
            .handle(Request {
                schema_version: SCHEMA_VERSION,
                id: None,
                command: "settings.patch".into(),
                params: json!({ "render": { "accent_color": "#112233" } }),
            })
            .unwrap();
        assert_eq!(patched["render"]["accent_color"], "#112233");
    }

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
