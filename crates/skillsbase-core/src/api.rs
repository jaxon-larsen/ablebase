use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::config::Config;
use crate::db::Db;
use crate::error::{Error, Result};
use crate::models::*;
use crate::scoring;

pub const SCHEMA_VERSION: i64 = 0;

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
    pub config: Config,
    pub db: Db,
}

impl App {
    pub fn open(config: Config, db_override: Option<&std::path::Path>) -> Result<Self> {
        let path = db_override
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| config.database_path());
        let db = Db::open(&path)?;
        Ok(Self { config, db })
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
            "job.upsert" => self.job_upsert(&req.params),
            "job.get" => self.job_get(&req.params),
            "score" => self.score(&req.params),
            "selection.get" => self.selection_get(&req.params),
            "selection.patch" => self.selection_patch(&req.params),
            other => Err(Error::UnknownCommand(other.into())),
        }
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
