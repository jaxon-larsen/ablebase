use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::command::{
    Command, EntityGetParams, EntityListParams, EntityUpsertParams, IdParams, JobIdParams,
    JobLoadParams, JobUpsertParams, LibraryExportParams, LibraryImportParams, LinkDeleteParams,
    LinkListParams, LinkUpsertParams, LinksCheckParams, ResumeEditParams, RevisionListParams,
    RevisionRevertParams, ScoreParams, SettingsPresetParams, SkillSetHeadingParams, ValidateParams,
};
use crate::config::Config;
use crate::db::Db;
use crate::error::{Error, Result};
use crate::models::*;
use crate::scoring;

pub const SCHEMA_VERSION: i64 = 2;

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
            Command::EntityGet(p) => self.entity_get(p),
            Command::EntityList(p) => self.entity_list(p),
            Command::EntityUpsert(p) => self.entity_upsert(p),
            Command::EntityDelete(p) => self.entity_delete(p),
            Command::LinkList(p) => self.link_list(p),
            Command::LinkUpsert(p) => self.link_upsert(p),
            Command::LinkDelete(p) => self.link_delete(p),
            Command::JobUpsert(p) => self.job_upsert(p),
            Command::JobLoad(p) => self.job_load(&p),
            Command::JobGet(p) => self.job_get(p),
            Command::JobList => self.job_list(),
            Command::Match(p) => self.match_job(p),
            Command::Score(p) => self.score(p),
            Command::SelectionGet(p) => self.selection_get(p),
            Command::SelectionList => self.selection_list(),
            Command::SelectionPatch(p) => self.selection_patch(&p),
            Command::SelectionEvidence(p) => self.selection_evidence(p),
            Command::SelectionApplyEvidence(p) => self.selection_apply_evidence(&p),
            Command::ResumeEdit(p) => self.resume_edit(p),
            Command::Validate(p) => self.validate(p),
            Command::LinksCheck(p) => self.links_check(p),
            Command::RevisionList(p) => self.revision_list(p),
            Command::RevisionRevert(p) => self.revision_revert(p),
            Command::SettingsGet => self.settings_get(),
            Command::SettingsSet(p) => self.settings_set(&p),
            Command::SettingsPreset(p) => self.settings_preset(p),
            Command::SettingsPatch(p) => self.settings_patch(&p),
            Command::SkillSetHeading(p) => self.skill_set_heading(p),
            Command::EntityKinds => self.entity_kinds(),
            Command::LibraryExport(p) => self.library_export(&p),
            Command::LibraryImport(p) => self.library_import(&p),
            Command::LibraryRepair => self.library_repair(),
            Command::EmbedPreflight(p) => self.prepare_embed_preflight(p)?.run(),
            Command::EmbedStatus => self.embed_status(),
            Command::EmbedEnable(p) => {
                let tier = match p.tier.as_deref() {
                    Some(raw) => crate::config::MlTier::parse(raw)?,
                    None => crate::config::MlTier::Lightweight,
                };
                crate::embed::set_tier(tier)?;
                self.embed_status()
            }
            Command::EmbedDisable => {
                crate::embed::set_tier(crate::config::MlTier::Off)?;
                self.embed_status()
            }
            Command::EmbedDelete => {
                crate::embed::delete_cached_models().map_err(Error::InvalidParams)?;
                self.embed_status()
            }
            Command::Pack(_) | Command::Render(_) | Command::SiteExport(_) => {
                Err(Error::UnknownCommand(
                    "pack/render/site.export require ablebase_build::handle_request".into(),
                ))
            }
        }
    }

    /// Re-run open-time data migrations (skill-id rewrite, settings version) after the user
    /// fixed what blocked them. `warnings` is what still needs a manual fix.
    fn library_repair(&mut self) -> Result<Value> {
        let report = self.db.repair()?;
        Ok(json!({
            "renames": report
                .renames
                .iter()
                .map(|(from, to)| json!({ "from": from, "to": to }))
                .collect::<Vec<_>>(),
            "warnings": report.warnings,
            "settings_changes": report.settings_changes,
            "backup_path": report.backup_path.map(|p| p.display().to_string()),
        }))
    }

    fn entity_kinds(&self) -> Result<Value> {
        Ok(json!({
            "items": crate::form_schema::library_kind_descriptors(),
        }))
    }

    fn selection_evidence(&self, params: IdParams) -> Result<Value> {
        Ok(serde_json::to_value(crate::evidence::selection_evidence(
            &self.db, &params.id,
        )?)?)
    }

    fn selection_apply_evidence(&self, params: &Value) -> Result<Value> {
        let id = param_str(params, "id")?;
        crate::evidence::apply_evidence(&self.db, id, params)
    }

    fn skill_set_heading(&self, params: SkillSetHeadingParams) -> Result<Value> {
        crate::evidence::skill_set_heading(&self.db, &params.skill_id, params.heading.as_deref())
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

    /// Snapshot the active tier and opt-in before dispatching the long-running work.
    pub fn prepare_embed_preflight(
        &self,
        params: crate::command::EmbedTierParams,
    ) -> Result<crate::embed::Preflight> {
        let tier = params
            .tier
            .as_deref()
            .map(crate::config::MlTier::parse)
            .transpose()?;
        crate::embed::Preflight::new(tier)
    }

    fn embed_status(&self) -> Result<Value> {
        Ok(serde_json::to_value(crate::embed::status())?)
    }

    fn validate(&self, params: ValidateParams) -> Result<Value> {
        let mut result =
            crate::validate::validate_selection(&self.db, &params.selection_id, params.strict)?;
        let links_report = if params.check_links {
            let report = crate::links::check_links(
                &self.db,
                Some(&params.selection_id),
                false,
                params.strict,
            )?;
            if !report.ok {
                for item in report.items.iter().filter(|i| {
                    i.status == crate::links::LinkStatus::Broken
                        || (params.strict && i.status == crate::links::LinkStatus::Inconclusive)
                }) {
                    result.errors.push(crate::validate::ValidationIssue {
                        code: "broken_link".into(),
                        message: format!(
                            "{} ({}) failed link check ({}): {}",
                            item.target,
                            item.field,
                            item.http_status
                                .map(|c| c.to_string())
                                .unwrap_or_else(|| "network error".into()),
                            item.url
                        ),
                        target: Some(item.target.clone()),
                    });
                }
                result.ok = false;
            }
            Some(report)
        } else {
            None
        };
        let mut json = serde_json::to_value(&result)?;
        if let (Some(obj), Some(report)) = (json.as_object_mut(), links_report) {
            obj.insert("links".into(), serde_json::to_value(report)?);
        }
        Ok(json)
    }

    fn links_check(&self, params: LinksCheckParams) -> Result<Value> {
        let report = crate::links::check_links(
            &self.db,
            params.selection_id.as_deref(),
            params.include_excluded,
            params.strict,
        )?;
        Ok(serde_json::to_value(report)?)
    }

    fn revision_list(&self, params: RevisionListParams) -> Result<Value> {
        let limit = params.limit.unwrap_or(50);
        Ok(json!({ "items": self.db.list_revisions(params.target_id.as_deref(), limit)? }))
    }

    fn revision_revert(&self, params: RevisionRevertParams) -> Result<Value> {
        self.db.revert_revision(params.id)
    }

    fn settings_get(&self) -> Result<Value> {
        Ok(serde_json::to_value(self.db.get_settings()?)?)
    }

    fn settings_set(&self, params: &Value) -> Result<Value> {
        // Full-object replace only: a missing `settings` wrapper (e.g. a bare `{"rules":{}}`)
        // is rejected rather than silently resetting every other field to defaults.
        let raw = params.get("settings").ok_or_else(|| {
            Error::InvalidParams(
                "settings.set requires params.settings (the full LibrarySettings object); use settings.patch for partial updates"
                    .into(),
            )
        })?;
        let parsed = LibrarySettings::from_strict_value(raw)?;
        self.db.with_immediate_tx(|| {
            let saved = self.db.upsert_settings(&parsed)?;
            Ok(serde_json::to_value(saved)?)
        })
    }

    fn settings_preset(&self, params: SettingsPresetParams) -> Result<Value> {
        let preset = LibrarySettings::preset(&params.preset)?;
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

    fn link_list(&self, params: LinkListParams) -> Result<Value> {
        Ok(json!({ "items": self.db.list_entity_links(params.entity_id.as_deref())? }))
    }

    fn link_upsert(&self, params: LinkUpsertParams) -> Result<Value> {
        self.db.upsert_entity_link(EntityLink {
            from_id: params.from_id,
            to_id: params.to_id,
            rel: params.rel.unwrap_or_else(|| "related".into()),
        })?;
        Ok(json!({ "ok": true }))
    }

    fn link_delete(&self, params: LinkDeleteParams) -> Result<Value> {
        let deleted =
            self.db
                .delete_entity_link(&params.from_id, &params.to_id, params.rel.as_deref())?;
        Ok(json!({ "deleted": deleted }))
    }

    fn entity_get(&self, params: EntityGetParams) -> Result<Value> {
        let kind = parse_kind(&params.kind)?;
        self.db.get_entity(kind, &params.id)?.to_value()
    }

    fn entity_list(&self, params: EntityListParams) -> Result<Value> {
        let kind = parse_kind(&params.kind)?;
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
                serde_json::to_value(self.db.list_bullets(params.entity_id.as_deref())?)?
            }
        };
        Ok(json!({ "items": items }))
    }

    fn entity_upsert(&self, params: EntityUpsertParams) -> Result<Value> {
        let kind = parse_kind(&params.kind)?;
        let entity = &params.entity;
        // Resolve the same way upsert does so bullet updates that omit composite `id`
        // (entity_id + position only) still snapshot old_json and record a revision.
        let target_id_hint = if kind == EntityKind::Profile {
            Some("profile".to_string())
        } else {
            entity
                .as_object()
                .and_then(|obj| crate::revision::resolve_and_validate_entity_id(kind, obj).ok())
        };
        self.db.with_immediate_tx(|| {
            let old_json = match target_id_hint.as_deref() {
                Some(id) if !id.is_empty() => self.db.snapshot_entity_json(kind, id)?,
                _ => None,
            };
            if let Some(id) = target_id_hint.as_deref() {
                if old_json.is_none() && self.db.is_retired(id)? {
                    return Err(Error::Conflict(format!("retired identity: {id}")));
                }
            }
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

    fn entity_delete(&self, params: EntityGetParams) -> Result<Value> {
        let kind = parse_kind(&params.kind)?;
        let id = params.id.as_str();
        self.db.with_immediate_tx(|| {
            let linked_skill_ids: Vec<String> =
                if kind != EntityKind::Bullet && kind != EntityKind::Skill {
                    self.db
                        .list_entity_links(Some(id))?
                        .into_iter()
                        .filter_map(|l| {
                            let other = if l.from_id == id { l.to_id } else { l.from_id };
                            EntityKind::Skill.id_matches(&other).then_some(other)
                        })
                        .collect()
                } else {
                    Vec::new()
                };
            let snap = self.db.snapshot_delete_json(kind, id)?;
            self.db.delete_entity(kind, id)?;
            if kind == EntityKind::Skill {
                let mut settings = self.db.get_settings()?;
                if settings
                    .presentation
                    .skill_heading_overrides
                    .remove(id)
                    .is_some()
                {
                    self.db.upsert_settings(&settings)?;
                }
            }
            self.db.record_revision(crate::revision::NewRevision {
                action: "delete",
                target_kind: kind.as_str(),
                target_id: id,
                field: None,
                old_value: Some(&snap),
                new_value: None,
                source: "api",
            })?;

            let mut orphaned_skills = Vec::new();
            let mut warnings = Vec::new();
            if !linked_skill_ids.is_empty() {
                let evidence_ids = crate::validate::non_excluded_evidence_ids(&self.db)?;
                let mut seen = std::collections::HashSet::new();
                for sid in linked_skill_ids {
                    if !seen.insert(sid.clone()) {
                        continue;
                    }
                    if let Ok(skill) = self.db.get_skill(&sid) {
                        if skill.exclude {
                            continue;
                        }
                        let still_backed =
                            self.db.list_entity_links(Some(&sid))?.into_iter().any(|l| {
                                let other = if l.from_id == sid {
                                    &l.to_id
                                } else {
                                    &l.from_id
                                };
                                evidence_ids.contains(other)
                            });
                        if !still_backed {
                            orphaned_skills.push(json!({
                                "id": skill.id,
                                "name": skill.name,
                            }));
                        }
                    }
                }
                if !orphaned_skills.is_empty() {
                    let names: Vec<&str> = orphaned_skills
                        .iter()
                        .filter_map(|s| s.get("name").and_then(Value::as_str))
                        .collect();
                    warnings.push(format!(
                        "Deleting '{}' left {} skill(s) with no backing evidence: {}",
                        id,
                        names.len(),
                        names.join(", ")
                    ));
                }
            }
            Ok(json!({
                "deleted": true,
                "orphaned_skills": orphaned_skills,
                "warnings": warnings,
            }))
        })
    }

    fn job_upsert(&self, params: JobUpsertParams) -> Result<Value> {
        let mut job = params.job;
        job.validate_and_normalize()?;
        let id = self.db.upsert_job(job)?;
        Ok(json!({ "id": id }))
    }

    fn job_load(&self, params: &JobLoadParams) -> Result<Value> {
        let raw = std::fs::read_to_string(Path::new(&params.path))
            .map_err(|e| Error::InvalidParams(format!("read job file '{}': {e}", params.path)))?;
        let doc: Value = serde_yaml::from_str(&raw)
            .map_err(|e| Error::InvalidParams(format!("parse job file '{}': {e}", params.path)))?;
        let listings: Vec<Value> = if let Some(arr) = doc.get("listings").and_then(Value::as_array)
        {
            arr.clone()
        } else if let Some(arr) = doc.as_array() {
            arr.clone()
        } else if doc.is_object() {
            vec![doc]
        } else {
            return Err(Error::InvalidParams(
                "job file must contain an object, array, or { listings: [...] }".into(),
            ));
        };

        // Listing ids are the job identity: the same slug twice in one file is ambiguous.
        let mut first_seen: std::collections::HashMap<String, usize> =
            std::collections::HashMap::new();
        for (index, item) in listings.iter().enumerate() {
            let Some(raw_id) = item
                .get("id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                continue;
            };
            let slug = raw_id.strip_prefix("job/").unwrap_or(raw_id).to_string();
            if let Some(prev) = first_seen.insert(slug.clone(), index) {
                return Err(Error::InvalidParams(format!(
                    "listings[{index}]: duplicate listing id '{slug}' (first used by listings[{prev}])"
                )));
            }
        }

        let total = listings.len();
        let indexed = listings.into_iter().enumerate();
        let selected: Vec<(usize, Value)> = if let Some(ref target) = params.listing_id {
            let needle = target.trim();
            let found: Vec<(usize, Value)> = indexed
                .filter(|(_, item)| {
                    item.get("id")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .is_some_and(|raw_id| raw_id == needle || format!("job/{raw_id}") == needle)
                })
                .collect();
            if found.is_empty() {
                return Err(Error::NotFound(format!("listing:{needle}")));
            }
            found
        } else if params.all {
            indexed
                .filter(|(_, item)| {
                    params.status.as_deref().is_none_or(|want| {
                        item.get("status")
                            .and_then(Value::as_str)
                            .is_some_and(|s| s.eq_ignore_ascii_case(want))
                    })
                })
                .collect()
        } else if total == 1 {
            indexed.collect()
        } else {
            return Err(Error::InvalidParams(format!(
                "file contains {total} listings; pass listing_id (--id) or all: true (--all)"
            )));
        };

        let (loaded, skipped) = self.db.with_immediate_tx(|| {
            let mut loaded = Vec::new();
            let mut skipped: Vec<String> = Vec::new();
            for (index, item) in selected {
                let ctx = format!("listings[{index}]");
                let raw_id = item
                    .get("id")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        Error::InvalidParams(format!("{ctx}: listing missing non-empty id"))
                    })?;
                if raw_id.chars().any(char::is_whitespace) {
                    return Err(Error::InvalidParams(format!(
                        "{ctx}: listing id '{raw_id}' must not contain whitespace"
                    )));
                }
                let job_id = if raw_id.starts_with("job/") {
                    raw_id.to_string()
                } else {
                    format!("job/{raw_id}")
                };
                let slug = job_id.strip_prefix("job/").unwrap_or(job_id.as_str());
                if slug.is_empty() {
                    return Err(Error::InvalidParams(format!(
                        "{ctx}: listing id '{raw_id}' has an empty job slug"
                    )));
                }
                // First non-blank of each alias list (docs/cli.md#job-load-field-aliases).
                let opt_str = |keys: &[&str]| -> Option<String> {
                    keys.iter()
                        .filter_map(|k| item.get(*k).and_then(Value::as_str))
                        .map(str::trim)
                        .find(|s| !s.is_empty())
                        .map(str::to_string)
                };
                let jd_text = opt_str(&["jd_text", "jd"]).unwrap_or_default();
                let mode = item
                    .get("mode")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("job")
                    .to_string();
                if mode != "job" && mode != "general" {
                    return Err(Error::InvalidParams(format!(
                        "{ctx}: listing '{raw_id}' has invalid mode '{mode}' (expected job|general)"
                    )));
                }
                if mode == "job" && jd_text.is_empty() {
                    if params.all {
                        skipped.push(job_id.clone());
                        continue;
                    }
                    return Err(Error::InvalidParams(format!(
                        "{ctx}: listing '{raw_id}' has empty jd/jd_text"
                    )));
                }
                let title = opt_str(&["title"]);
                let company = opt_str(&["company", "employer"]);
                let source_url = opt_str(&["source_url", "url", "link"]);
                let saved_id = self
                    .db
                    .upsert_job(Job {
                        id: job_id,
                        title: title.clone(),
                        company: company.clone(),
                        source_url,
                        jd_text,
                        mode,
                        created_at: String::new(),
                        updated_at: String::new(),
                    })
                    .map_err(|e| e.with_context(&ctx))?;
                loaded.push(json!({
                    "id": saved_id,
                    "title": title,
                    "company": company,
                }));
            }
            Ok((loaded, skipped))
        })?;

        Ok(json!({
            "loaded": loaded,
            "count": loaded.len(),
            "skipped": skipped,
            "skipped_count": skipped.len(),
        }))
    }

    fn job_get(&self, params: IdParams) -> Result<Value> {
        let id = self.db.resolve_job_id(&params.id)?;
        Ok(serde_json::to_value(self.db.get_job(&id)?)?)
    }

    fn match_job(&self, params: JobIdParams) -> Result<Value> {
        let job_id = self.db.resolve_job_id(&params.job_id)?;
        Ok(serde_json::to_value(crate::matching::match_job(
            &self.db, &job_id,
        )?)?)
    }

    fn score(&self, params: ScoreParams) -> Result<Value> {
        let job_id = self.db.resolve_job_id(&params.job_id)?;
        let confirmed = crate::matching::resolve_confirmed_skills(
            &self.db,
            &job_id,
            params.accept_matches,
            params.confirmed_skills.as_deref(),
        )?;
        let result = scoring::score_job_confirmed(&self.db, &job_id, confirmed.as_deref())?;
        Ok(serde_json::to_value(result)?)
    }

    fn selection_get(&self, params: IdParams) -> Result<Value> {
        Ok(serde_json::to_value(self.db.get_selection(&params.id)?)?)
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

    fn resume_edit(&self, params: ResumeEditParams) -> Result<Value> {
        let selection_id = params.selection_id.as_str();
        let target = params.target.as_str();
        let scope = params.scope.as_str();
        let field = params
            .field
            .as_deref()
            .unwrap_or_else(|| infer_edit_field(target));

        let text = params.text.clone().or_else(|| {
            params.value.as_ref().and_then(|v| match v {
                Value::String(s) => Some(s.clone()),
                Value::Bool(b) => Some(b.to_string()),
                Value::Number(n) => Some(n.to_string()),
                Value::Array(_) | Value::Object(_) => Some(v.to_string()),
                _ => None,
            })
        });

        self.db.with_immediate_tx(|| {
            let mut sel = self.db.get_selection(selection_id)?;
            let prior = sel.clone();
            match scope {
                "once" => {
                    apply_once_edit(
                        &self.db,
                        &mut sel,
                        target,
                        field,
                        text.as_deref(),
                        params.value.as_ref(),
                    )?;
                    crate::builder::save_draft(&self.db, &mut sel, Some(&prior))?;
                }
                "library" => {
                    if !params.confirm_library {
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
                    crate::builder::save_draft(&self.db, &mut sel, Some(&prior))?;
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
    } else if target == "bullet_order" {
        "bullet_order"
    } else if target == "entity_order" {
        "entity_order"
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
    value: Option<&Value>,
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
                None => value.and_then(|v| v.as_bool()).ok_or_else(|| {
                    Error::InvalidParams("missing value for show_project_type".into())
                })?,
            };
            sel.presentation.labels.show_project_type = Some(v);
        }
        "section_order" => {
            sel.presentation.section_order = Some(id_list_value(value, text, field)?);
        }
        // Manual print order within a section; `[]` restores the default order.
        "bullet_order" => {
            sel.presentation.bullet_order = id_list_value(value, text, field)?;
        }
        "entity_order" => {
            sel.presentation.entity_order = id_list_value(value, text, field)?;
        }
        "hidden" => {
            if !sel.presentation.hidden.iter().any(|h| h == target) {
                sel.presentation.hidden.push(target.to_string());
            }
        }
        "unhide" => {
            sel.presentation.hidden.retain(|h| h != target);
        }
        // Per-resume field override; `target` is `{entity_id}/{field}` (e.g.
        // `education/bs/graduation`). Blank text is allowed and blanks the field on this resume.
        "field_override" => {
            let value = text
                .ok_or_else(|| Error::InvalidParams("missing value for field_override".into()))?;
            let supported = target.rsplit_once('/').is_some_and(|(id, field)| {
                EntityKind::Education.id_matches(id) && field == "graduation"
            });
            if !supported {
                return Err(Error::InvalidParams(format!(
                    "field_override target must be `education/<id>/graduation`, got {target}"
                )));
            }
            sel.presentation
                .fields
                .insert(target.to_string(), value.trim().to_string());
        }
        "clear_field_override" => {
            sel.presentation.fields.remove(target);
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

/// An id list from `value` (JSON array) or `text` (JSON array string).
fn id_list_value(value: Option<&Value>, text: Option<&str>, field: &str) -> Result<Vec<String>> {
    if let Some(arr) = value.and_then(|v| v.as_array()) {
        return Ok(arr
            .iter()
            .filter_map(|v| v.as_str().map(|s| s.to_string()))
            .collect());
    }
    let t = text.ok_or_else(|| Error::InvalidParams(format!("missing {field} value")))?;
    serde_json::from_str(t).map_err(|e| Error::InvalidParams(format!("{field}: {e}")))
}

fn apply_library_edit(db: &crate::Db, target: &str, field: &str, new_text: &str) -> Result<()> {
    let new_text = require_non_blank(Some(new_text), "library scope requires text/value")?;
    db.apply_entity_primary_edit(target, field, &new_text)
}

fn parse_kind(s: &str) -> Result<EntityKind> {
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
        // Neutral libraries have a single "Skills" heading; opt into the tech headings.
        app.db
            .upsert_settings(&LibrarySettings::preset("tech-starter").unwrap())
            .unwrap();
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
        assert!(initial["scoring"].get("downrank_soft_roles").is_none());
        assert_eq!(initial["scoring"]["lexical_fit_threshold"], 1);

        let preset = app
            .handle(Request {
                schema_version: SCHEMA_VERSION,
                id: None,
                command: "settings.preset".into(),
                params: json!({ "preset": "tech-starter" }),
            })
            .unwrap();
        for inert in ["downrank_soft_roles", "boost_rules", "soft_markers"] {
            assert!(preset["scoring"].get(inert).is_none(), "{inert}");
        }
        assert_eq!(preset["scoring"]["aliases"]["amazon web services"], "aws");
        assert_eq!(preset["rules"]["max_umbrella_skills"], 3);
        assert_eq!(
            preset["rules"]["umbrella_clouds"],
            json!(["aws", "azure", "gcp"])
        );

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
                confirmed_skills: None,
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
                confirmed_skills: None,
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

        // A typed delete must preserve the builder fields and skill heading as well.
        let skill_id = "skills/languages/rust";
        let fields = json!([{"label":"Level", "value":"Advanced", "role":"", "hidden":false}]);
        app.db
            .entry_write_inner(
                &json!({
                    "id": skill_id, "preset":"skill", "data":{}, "fields": fields,
                    "description":"Systems programming"
                }),
                false,
                false,
            )
            .unwrap();
        let mut settings = app.db.get_settings().unwrap();
        settings
            .presentation
            .skill_headings
            .push("Languages".into());
        settings
            .presentation
            .skill_heading_overrides
            .insert(skill_id.into(), "Languages".into());
        app.db.upsert_settings(&settings).unwrap();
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
        let restored = app.db.records().unwrap().remove(0);
        assert_eq!(restored.fields, fields);
        assert_eq!(restored.description.as_deref(), Some("Systems programming"));
        assert_eq!(
            app.db
                .get_settings()
                .unwrap()
                .presentation
                .skill_heading_overrides[skill_id],
            "Languages"
        );
        assert_eq!(
            app.db.get_skill("skills/languages/rust").unwrap().name,
            "Rust"
        );

        // Replace import keeps library_revision intact and can be reverted without double-logging
        let new_bundle = crate::interchange::LibraryBundle {
            extensions: Default::default(),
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

    #[test]
    fn write_validation_partial_merge_duplicates_links_orphans_and_job_load() {
        let mut app = App {
            db: Db::open_in_memory().unwrap(),
        };

        // 1. Partial edit merges onto existing record instead of wiping omitted fields.
        app.handle(Request {
            schema_version: SCHEMA_VERSION,
            id: None,
            command: "entity.upsert".into(),
            params: json!({
                "kind": "skill",
                "entity": {
                    "id": "skills/languages/go",
                    "name": "Go",
                    "category": "languages",
                    "years": 2.5,
                    "started": "2023",
                    "notes": "Backend services",
                    "keywords": ["golang", "goroutines"],
                    "tags": ["systems"]
                }
            }),
        })
        .unwrap();

        app.handle(Request {
            schema_version: SCHEMA_VERSION,
            id: None,
            command: "entity.upsert".into(),
            params: json!({
                "kind": "skill",
                "entity": {
                    "id": "skills/languages/go",
                    "name": "Go Lang"
                }
            }),
        })
        .unwrap();

        let go = app.db.get_skill("skills/languages/go").unwrap();
        assert_eq!(go.name, "Go Lang");
        assert_eq!(go.category.as_deref(), Some("languages"));
        assert_eq!(go.years, Some(2.5));
        assert_eq!(go.started.as_deref(), Some("2023"));
        assert_eq!(go.notes.as_deref(), Some("Backend services"));
        assert_eq!(go.keywords, vec!["golang", "goroutines"]);
        assert_eq!(go.tags, vec!["systems"]);

        // 2. Reject invalid ids, blank required fields, wrong prefixes, and misspelled keys.
        for bad_entity in [
            json!({ "id": "rust2", "name": "Rust" }),
            json!({ "id": "skills/bad id", "name": "Bad Space" }),
            json!({ "id": "projects/wrong-kind", "name": "Wrong Kind" }),
            json!({ "id": "skills/blank", "name": "   " }),
            json!({ "id": "skills/typo", "name": "Typo", "keywrds": ["oops"] }),
        ] {
            assert!(
                app.handle(Request {
                    schema_version: SCHEMA_VERSION,
                    id: None,
                    command: "entity.upsert".into(),
                    params: json!({ "kind": "skill", "entity": bad_entity }),
                })
                .is_err(),
                "expected invalid skill payload to fail: {bad_entity}"
            );
        }

        // 3. Reject duplicate / aliased skills on write (aliases + duplicate groups come from
        // settings; tech-starter seeds them).
        let mut dup_settings = crate::models::LibrarySettings::preset("tech-starter").unwrap();
        dup_settings.rules.detect_duplicate_skills = true;
        app.db.upsert_settings(&dup_settings).unwrap();
        for (id, name) in [
            ("skills/languages/python", "Python"),
            ("skills/tools/docker", "Docker"),
            ("skills/testing/pytest", "Pytest"),
        ] {
            app.handle(Request {
                schema_version: SCHEMA_VERSION,
                id: None,
                command: "entity.upsert".into(),
                params: json!({
                    "kind": "skill",
                    "entity": { "id": id, "name": name }
                }),
            })
            .unwrap();
        }
        for (dup_id, dup_name) in [
            ("skills/languages/python-copy", "PYTHON"),
            ("skills/languages/py", "py"),
            ("skills/tools/containerization", "Containerization"),
            ("skills/testing/automated-testing", "Automated Testing"),
        ] {
            assert!(
                app.handle(Request {
                    schema_version: SCHEMA_VERSION,
                    id: None,
                    command: "entity.upsert".into(),
                    params: json!({
                        "kind": "skill",
                        "entity": { "id": dup_id, "name": dup_name }
                    }),
                })
                .is_err(),
                "expected duplicate/alias skill '{dup_name}' to be rejected"
            );
        }

        // 4. Reject bad link targets, self-links, and heading overrides on nonexistent skills.
        assert!(app
            .handle(Request {
                schema_version: SCHEMA_VERSION,
                id: None,
                command: "link.upsert".into(),
                params: json!({
                    "from_id": "skills/languages/python",
                    "to_id": "skills/languages/python",
                    "rel": "skills"
                }),
            })
            .is_err());
        assert!(app
            .handle(Request {
                schema_version: SCHEMA_VERSION,
                id: None,
                command: "link.upsert".into(),
                params: json!({
                    "from_id": "skills/languages/python",
                    "to_id": "projects/does-not-exist",
                    "rel": "skills"
                }),
            })
            .is_err());
        assert!(app
            .handle(Request {
                schema_version: SCHEMA_VERSION,
                id: None,
                command: "skill.set_heading".into(),
                params: json!({
                    "skill_id": "skills/nope",
                    "heading": "Languages"
                }),
            })
            .is_err());
        assert!(!app
            .db
            .get_settings()
            .unwrap()
            .presentation
            .skill_heading_overrides
            .contains_key("skills/nope"));

        // 5. Deleting a project warns when linked skills become unbacked.
        app.handle(Request {
            schema_version: SCHEMA_VERSION,
            id: None,
            command: "entity.upsert".into(),
            params: json!({
                "kind": "project",
                "entity": { "id": "projects/vision-app", "name": "Vision App" }
            }),
        })
        .unwrap();
        app.handle(Request {
            schema_version: SCHEMA_VERSION,
            id: None,
            command: "entity.upsert".into(),
            params: json!({
                "kind": "skill",
                "entity": { "id": "skills/cv", "name": "Computer Vision" }
            }),
        })
        .unwrap();
        app.handle(Request {
            schema_version: SCHEMA_VERSION,
            id: None,
            command: "link.upsert".into(),
            params: json!({
                "from_id": "skills/cv",
                "to_id": "projects/vision-app",
                "rel": "skills"
            }),
        })
        .unwrap();

        let del = app
            .handle(Request {
                schema_version: SCHEMA_VERSION,
                id: None,
                command: "entity.delete".into(),
                params: json!({ "kind": "project", "id": "projects/vision-app" }),
            })
            .unwrap();
        assert_eq!(
            del["orphaned_skills"],
            json!([{ "id": "skills/cv", "name": "Computer Vision" }])
        );
        assert!(!del["warnings"].as_array().unwrap().is_empty());

        // 6. job.load reads YAML queue files directly into job.upsert.
        let yaml_path = std::env::temp_dir().join(format!(
            "ablebase_job_load_test_{}.yaml",
            std::process::id()
        ));
        std::fs::write(
            &yaml_path,
            r#"listings:
  - id: green-backend-1
    company: Acme Corp
    title: Backend Intern
    url: https://example.com/jobs/1
    status: queued
    jd: "Requirements: Python and SQL."
  - id: green-done-2
    company: Beta Inc
    title: ML Intern
    status: applied
    jd: "Requirements: PyTorch."
"#,
        )
        .unwrap();
        let loaded = app
            .handle(Request {
                schema_version: SCHEMA_VERSION,
                id: None,
                command: "job.load".into(),
                params: json!({
                    "path": yaml_path.to_string_lossy(),
                    "all": true,
                    "status": "queued"
                }),
            })
            .unwrap();
        let _ = std::fs::remove_file(&yaml_path);
        assert_eq!(loaded["count"], 1);
        let job = app.db.get_job("job/green-backend-1").unwrap();
        assert_eq!(job.company.as_deref(), Some("Acme Corp"));
        assert!(app.db.get_job("job/green-done-2").is_err());
    }

    #[test]
    fn bullet_upsert_without_composite_id_still_records_revision() {
        let mut app = App {
            db: Db::open_in_memory().unwrap(),
        };
        app.handle(Request {
            schema_version: SCHEMA_VERSION,
            id: None,
            command: "entity.upsert".into(),
            params: json!({
                "kind": "experience",
                "entity": {
                    "id": "experience/acme",
                    "title": "Engineer",
                    "organization": "Acme"
                }
            }),
        })
        .unwrap();

        // Create via entity_id + position only (no composite id).
        app.handle(Request {
            schema_version: SCHEMA_VERSION,
            id: None,
            command: "entity.upsert".into(),
            params: json!({
                "kind": "bullet",
                "entity": {
                    "entity_id": "experience/acme",
                    "entity_kind": "experience",
                    "position": 0,
                    "text": "Shipped the first cut"
                }
            }),
        })
        .unwrap();
        let created = app.db.get_bullet("experience/acme:0").unwrap();
        assert_eq!(created.text, "Shipped the first cut");
        assert!(
            app.db
                .list_revisions(Some("experience/acme:0"), 10)
                .unwrap()
                .is_empty(),
            "creates should not record upsert revisions"
        );

        // Update the same way — must snapshot old_json and log a revision.
        app.handle(Request {
            schema_version: SCHEMA_VERSION,
            id: None,
            command: "entity.upsert".into(),
            params: json!({
                "kind": "bullet",
                "entity": {
                    "entity_id": "experience/acme",
                    "entity_kind": "experience",
                    "position": 0,
                    "text": "Shipped the rewritten cut"
                }
            }),
        })
        .unwrap();
        assert_eq!(
            app.db.get_bullet("experience/acme:0").unwrap().text,
            "Shipped the rewritten cut"
        );
        let revs = app
            .db
            .list_revisions(Some("experience/acme:0"), 10)
            .unwrap();
        assert_eq!(revs.len(), 1);
        assert_eq!(revs[0].action, "upsert");
        assert!(
            revs[0]
                .old_value
                .as_deref()
                .unwrap_or("")
                .contains("Shipped the first cut"),
            "old_value should capture prior bullet text: {:?}",
            revs[0].old_value
        );
    }

    #[test]
    fn json_validate_supports_check_links_over_command_seam() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::thread;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = [0u8; 512];
                let _ = stream.read(&mut buf);
                let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
            }
        });

        let mut app = App {
            db: Db::open_in_memory().unwrap(),
        };
        app.db
            .upsert_profile(Profile {
                id: "profile".into(),
                full_name: "Link Tester".into(),
                headline: None,
                email: None,
                phone: None,
                location: None,
                links: json!({ "website": format!("http://{addr}/missing") }),
                summary: None,
                updated_at: String::new(),
            })
            .unwrap();
        app.db
            .upsert_job(Job {
                id: "job/v".into(),
                title: None,
                company: None,
                source_url: None,
                jd_text: String::new(),
                mode: "general".into(),
                created_at: String::new(),
                updated_at: String::new(),
            })
            .unwrap();
        app.db
            .upsert_selection(Selection {
                id: "selection/v".into(),
                job_id: "job/v".into(),
                label: None,
                page_target: 1.0,
                included: Included::default(),
                score_snapshot: None,
                presentation: PresentationOverrides::default(),
                confirmed_skills: None,
                created_at: String::new(),
                updated_at: String::new(),
            })
            .unwrap();

        let res = app
            .handle(Request {
                schema_version: SCHEMA_VERSION,
                id: None,
                command: "validate".into(),
                params: json!({
                    "selection_id": "selection/v",
                    "check_links": true,
                }),
            })
            .unwrap();
        server.join().unwrap();
        assert_eq!(res["ok"], false);
        assert_eq!(res["links"]["broken"], 1);
        assert!(res["errors"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["code"] == "broken_link"));
    }
}
