//! Typed JSON command params and the protocol `Command` enum.
//! Wire format stays `{ "command": "...", "params": { ... } }` (see [`crate::api::Request`]).

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{Error, Result};
use crate::interchange::ImportMode;
use crate::models::{Density, ResumeFileKind};

/// Deserialize `params` into a typed struct, mapping serde failures to `invalid_params`.
pub fn parse_params<T: DeserializeOwned>(params: &Value) -> Result<T> {
    serde_json::from_value(params.clone()).map_err(|e| Error::InvalidParams(e.to_string()))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackParams {
    #[serde(default)]
    pub job_id: Option<String>,
    #[serde(default)]
    pub general: bool,
    #[serde(default)]
    pub page_target: Option<f32>,
    #[serde(default)]
    pub selection_id: Option<String>,
    #[serde(default)]
    pub density: Option<Density>,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub file_kind: Option<ResumeFileKind>,
    #[serde(default)]
    pub enforce_rules: Option<bool>,
    /// Accept-all: confirm every `matched` skill from `match` (plus any `confirmed_skills`).
    #[serde(default)]
    pub accept_matches: bool,
    /// Exact confirmed skill ids (may include unresolved or hand-added skills); `[]` confirms
    /// none. Tailored packs need this field or `accept_matches`.
    #[serde(default)]
    pub confirmed_skills: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenderParams {
    pub selection_id: String,
    #[serde(default)]
    pub out_dir: Option<String>,
    #[serde(default)]
    pub format: ResumeFileKind,
    #[serde(default)]
    pub no_trim: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibraryExportParams {
    pub path: String,
    #[serde(default)]
    pub include_jobs: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibraryImportParams {
    pub path: String,
    #[serde(default = "default_merge_mode")]
    pub mode: ImportMode,
    #[serde(default)]
    pub include_settings: Option<bool>,
}

fn default_merge_mode() -> ImportMode {
    ImportMode::Merge
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobLoadParams {
    pub path: String,
    #[serde(default, alias = "id")]
    pub listing_id: Option<String>,
    #[serde(default)]
    pub all: bool,
    #[serde(default)]
    pub status: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SiteResumeSpec {
    pub selection_id: String,
    #[serde(alias = "pdf_path")]
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SiteExportParams {
    pub out: String,
    #[serde(default)]
    pub include_excluded: bool,
    #[serde(default)]
    pub resumes: Vec<SiteResumeSpec>,
}

/// Protocol commands. Host-only variants (`Pack`, `Render`, `SiteExport`) need
/// [`ablebase_build::handle_request`]; the rest run in [`crate::api::App::handle`].
#[derive(Debug, Clone)]
pub enum Command {
    EntityGet(Value),
    EntityList(Value),
    EntityUpsert(Value),
    EntityDelete(Value),
    LinkList(Value),
    LinkUpsert(Value),
    LinkDelete(Value),
    JobUpsert(Value),
    JobLoad(JobLoadParams),
    JobGet(Value),
    JobList,
    Match(Value),
    Score(Value),
    SelectionGet(Value),
    SelectionList,
    SelectionPatch(Value),
    SelectionEvidence(Value),
    SelectionApplyEvidence(Value),
    ResumeEdit(Value),
    Validate(Value),
    LinksCheck(Value),
    RevisionList(Value),
    RevisionRevert(Value),
    SettingsGet,
    SettingsSet(Value),
    SettingsPreset(Value),
    SettingsPatch(Value),
    SkillSetHeading(Value),
    EntityKinds,
    LibraryExport(LibraryExportParams),
    LibraryImport(LibraryImportParams),
    LibraryRepair,
    EmbedPreflight,
    EmbedStatus,
    EmbedEnable,
    EmbedDisable,
    EmbedDelete,
    Pack(PackParams),
    Render(RenderParams),
    SiteExport(SiteExportParams),
}

impl Command {
    pub fn parse(command: &str, params: &Value) -> Result<Self> {
        Ok(match command {
            "entity.get" => Self::EntityGet(params.clone()),
            "entity.list" => Self::EntityList(params.clone()),
            "entity.upsert" => Self::EntityUpsert(params.clone()),
            "entity.delete" => Self::EntityDelete(params.clone()),
            "link.list" => Self::LinkList(params.clone()),
            "link.upsert" => Self::LinkUpsert(params.clone()),
            "link.delete" => Self::LinkDelete(params.clone()),
            "job.upsert" => Self::JobUpsert(params.clone()),
            "job.load" => Self::JobLoad(parse_params(params)?),
            "job.get" => Self::JobGet(params.clone()),
            "job.list" => Self::JobList,
            "match" | "job.match" => Self::Match(params.clone()),
            "score" => Self::Score(params.clone()),
            "selection.get" => Self::SelectionGet(params.clone()),
            "selection.list" => Self::SelectionList,
            "selection.patch" => Self::SelectionPatch(params.clone()),
            "selection.evidence" => Self::SelectionEvidence(params.clone()),
            "selection.apply_evidence" => Self::SelectionApplyEvidence(params.clone()),
            "resume.edit" => Self::ResumeEdit(params.clone()),
            "validate" => Self::Validate(params.clone()),
            "links.check" => Self::LinksCheck(params.clone()),
            "revision.list" => Self::RevisionList(params.clone()),
            "revision.revert" => Self::RevisionRevert(params.clone()),
            "settings.get" => Self::SettingsGet,
            "settings.set" => Self::SettingsSet(params.clone()),
            "settings.preset" => Self::SettingsPreset(params.clone()),
            "settings.patch" => Self::SettingsPatch(params.clone()),
            "skill.set_heading" => Self::SkillSetHeading(params.clone()),
            "entity.kinds" => Self::EntityKinds,
            "library.export" => Self::LibraryExport(parse_params(params)?),
            "library.import" => Self::LibraryImport(parse_params(params)?),
            "library.repair" => Self::LibraryRepair,
            "embed.preflight" => Self::EmbedPreflight,
            "embed.status" => Self::EmbedStatus,
            "embed.enable" => Self::EmbedEnable,
            "embed.disable" => Self::EmbedDisable,
            "embed.delete" => Self::EmbedDelete,
            "pack" => Self::Pack(parse_params(params)?),
            "render" => Self::Render(parse_params(params)?),
            "site.export" => Self::SiteExport(parse_params(params)?),
            other => return Err(Error::UnknownCommand(other.into())),
        })
    }
}
