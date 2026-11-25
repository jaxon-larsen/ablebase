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
            "settings.get" => self.settings_get(),
            "settings.set" => self.settings_set(&req.params),
            "settings.preset" => self.settings_preset(&req.params),
            other => Err(Error::UnknownCommand(other.into())),
        }
    }

    fn settings_get(&self) -> Result<Value> {
        Ok(serde_json::to_value(self.db.get_settings()?)?)
    }

    fn settings_set(&self, params: &Value) -> Result<Value> {
        let raw = params.get("settings").unwrap_or(params);
        let parsed: LibrarySettings = serde_json::from_value(raw.clone())
            .map_err(|e| Error::InvalidParams(e.to_string()))?;
        let saved = self.db.upsert_settings(&parsed)?;
        Ok(serde_json::to_value(saved)?)
    }

    fn settings_preset(&self, params: &Value) -> Result<Value> {
        let name = param_str(params, "preset")?;
        let preset = LibrarySettings::preset(name)?;
        let saved = self.db.upsert_settings(&preset)?;
        Ok(serde_json::to_value(saved)?)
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
        let id = match kind {
            EntityKind::Profile => {
                let p: Profile = serde_json::from_value(entity.clone())
                    .map_err(|e| Error::InvalidParams(e.to_string()))?;
                self.db.upsert_profile(p)?
            }
            EntityKind::Experience => {
                let e: Experience = serde_json::from_value(entity.clone())
                    .map_err(|e| Error::InvalidParams(e.to_string()))?;
                self.db.upsert_experience(e)?
            }
            EntityKind::Education => {
                let e: Education = serde_json::from_value(entity.clone())
                    .map_err(|e| Error::InvalidParams(e.to_string()))?;
                self.db.upsert_education(e)?
            }
            EntityKind::Project => {
                let e: Project = serde_json::from_value(entity.clone())
                    .map_err(|e| Error::InvalidParams(e.to_string()))?;
                self.db.upsert_project(e)?
            }
            EntityKind::Skill => {
                let e: Skill = serde_json::from_value(entity.clone())
                    .map_err(|e| Error::InvalidParams(e.to_string()))?;
                self.db.upsert_skill(e)?
            }
            EntityKind::Award => {
                let e: Award = serde_json::from_value(entity.clone())
                    .map_err(|e| Error::InvalidParams(e.to_string()))?;
                self.db.upsert_award(e)?
            }
            EntityKind::Certification => {
                let e: Certification = serde_json::from_value(entity.clone())
                    .map_err(|e| Error::InvalidParams(e.to_string()))?;
                self.db.upsert_certification(e)?
            }
            EntityKind::Class => {
                let e: Class = serde_json::from_value(entity.clone())
                    .map_err(|e| Error::InvalidParams(e.to_string()))?;
                self.db.upsert_class(e)?
            }
            EntityKind::Publication => {
                let e: Publication = serde_json::from_value(entity.clone())
                    .map_err(|e| Error::InvalidParams(e.to_string()))?;
                self.db.upsert_publication(e)?
            }
            EntityKind::Bullet => {
                let e: Bullet = serde_json::from_value(entity.clone())
                    .map_err(|e| Error::InvalidParams(e.to_string()))?;
                self.db.upsert_bullet(e)?
            }
        };
        Ok(json!({ "id": id }))
    }

    fn entity_delete(&self, params: &Value) -> Result<Value> {
        let kind = param_kind(params)?;
        let id = param_str(params, "id")?;
        self.db.delete_entity(kind, id)?;
        Ok(json!({ "deleted": true }))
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
        let mut sel = self.db.get_selection(id)?;
        if let Some(inc) = params.get("include").and_then(|v| v.as_array()) {
            for item in inc {
                if let Some(s) = item.as_str() {
                    if s.contains(':') {
                        if !sel.included.bullets.iter().any(|b| b == s) {
                            sel.included.bullets.push(s.to_string());
                        }
                    } else if s.starts_with("skills/") || s.contains("/skills/") {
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
        self.db.upsert_selection(sel.clone())?;
        Ok(serde_json::to_value(sel)?)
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

        let mut sel = self.db.get_selection(selection_id)?;

        match scope {
            "once" => {
                apply_once_edit(&self.db, &mut sel, target, field, text.as_deref(), params)?;
                self.db.upsert_selection(sel.clone())?;
            }
            "library" => {
                let new_text = text.ok_or_else(|| {
                    Error::InvalidParams("library scope requires text/value".into())
                })?;
                apply_library_edit(&self.db, target, field, &new_text)?;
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
    }
}

fn infer_edit_field(target: &str) -> &'static str {
    if target == "section_order" || target.starts_with("section_order") {
        "section_order"
    } else if target == "labels.show_project_type" || target == "show_project_type" {
        "show_project_type"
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
            let t = text.ok_or_else(|| Error::InvalidParams("missing text for once edit".into()))?;
            sel.presentation.text.insert(target.to_string(), t.to_string());
        }
        "skill_category" => {
            let heading = text.ok_or_else(|| {
                Error::InvalidParams("missing value for skill_category".into())
            })?;
            let skill_id = target
                .strip_prefix("skill_category:")
                .unwrap_or(target);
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
                    .ok_or_else(|| Error::InvalidParams("missing value for show_project_type".into()))?,
            };
            sel.presentation.labels.show_project_type = Some(v);
        }
        "section_order" => {
            let order: Vec<String> = if let Some(arr) = params.get("value").and_then(|v| v.as_array())
            {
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
            let t = text.ok_or_else(|| Error::InvalidParams("missing text for name override".into()))?;
            sel.presentation.text.insert(target.to_string(), t.to_string());
        }
        other => {
            return Err(Error::InvalidParams(format!("unknown field: {other}")));
        }
    }
    Ok(())
}

fn apply_library_edit(db: &crate::Db, target: &str, field: &str, new_text: &str) -> Result<()> {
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
        assert_eq!(updated["presentation"]["skill_headings"], json!(["Core", "Other"]));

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
}
