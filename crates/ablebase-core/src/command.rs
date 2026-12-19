//! Typed JSON command params and the protocol `Command` enum.
//! Wire format stays `{ "command": "...", "params": { ... } }` (see [`crate::api::Request`]).

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use crate::error::{Error, Result};
use crate::interchange::ImportMode;
use crate::models::{Density, Job, ResumeFileKind};

/// Deserialize `params` into a typed struct, mapping serde failures to `invalid_params`.
pub fn parse_params<T: DeserializeOwned>(params: &Value) -> Result<T> {
    serde_json::from_value(params.clone()).map_err(|e| Error::InvalidParams(e.to_string()))
}

fn null_as_default<'de, D, T>(deserializer: D) -> std::result::Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + DeserializeOwned,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IdParams {
    pub id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobIdParams {
    pub job_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EntityGetParams {
    pub kind: String,
    pub id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EntityListParams {
    pub kind: String,
    #[serde(default)]
    pub entity_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EntityUpsertParams {
    pub kind: String,
    pub entity: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LinkListParams {
    #[serde(default)]
    pub entity_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LinkUpsertParams {
    pub from_id: String,
    pub to_id: String,
    #[serde(default)]
    pub rel: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LinkDeleteParams {
    pub from_id: String,
    pub to_id: String,
    #[serde(default)]
    pub rel: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobUpsertParams {
    pub job: Job,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScoreParams {
    pub job_id: String,
    #[serde(default, deserialize_with = "null_as_default")]
    pub accept_matches: bool,
    #[serde(default)]
    pub confirmed_skills: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResumeEditParams {
    pub selection_id: String,
    pub target: String,
    pub scope: String,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub value: Option<Value>,
    #[serde(default)]
    pub field: Option<String>,
    #[serde(default, deserialize_with = "null_as_default")]
    pub confirm_library: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidateParams {
    pub selection_id: String,
    #[serde(default, deserialize_with = "null_as_default")]
    pub strict: bool,
    #[serde(default, deserialize_with = "null_as_default")]
    pub check_links: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LinksCheckParams {
    #[serde(default)]
    pub selection_id: Option<String>,
    #[serde(default, deserialize_with = "null_as_default")]
    pub include_excluded: bool,
    #[serde(default, deserialize_with = "null_as_default")]
    pub strict: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RevisionListParams {
    #[serde(default)]
    pub target_id: Option<String>,
    #[serde(default)]
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RevisionRevertParams {
    pub id: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SettingsPresetParams {
    pub preset: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillSetHeadingParams {
    pub skill_id: String,
    #[serde(default)]
    pub heading: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum FitPolicy {
    #[default]
    Warn,
    Strict,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FillStrategy {
    #[default]
    Ranked,
    ExistingEntriesFirst,
    None,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackParams {
    #[serde(default)]
    pub fresh: bool,
    #[serde(default)]
    pub fill_strategy: FillStrategy,
    #[serde(default)]
    pub exclude_tags: Vec<String>,
    #[serde(default)]
    pub max_projects: Option<usize>,
    #[serde(default)]
    pub refill: bool,
    #[serde(default)]
    pub starter: Option<String>,
    #[serde(default)]
    pub fit_policy: FitPolicy,
    #[serde(default)]
    pub general_skills: bool,
    #[serde(default)]
    pub job_id: Option<String>,
    /// Inline job to upsert atomically as part of the pack transaction (Desktop Build flow).
    #[serde(default)]
    pub job: Option<Job>,
    #[serde(default, deserialize_with = "null_as_default")]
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
    #[serde(default, deserialize_with = "null_as_default")]
    pub accept_matches: bool,
    /// Exact confirmed skill ids (may include unresolved or hand-added skills); `[]` confirms
    /// none. Tailored packs need this field or `accept_matches`.
    #[serde(default)]
    pub confirmed_skills: Option<Vec<String>>,
    /// Enforce Desktop page-target ranges (general 2..=10, tailored 1|2) and JD presence.
    #[serde(default, deserialize_with = "null_as_default")]
    pub strict_page_target: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenderParams {
    #[serde(default)]
    pub check_links: bool,
    pub selection_id: String,
    #[serde(default)]
    pub out_dir: Option<String>,
    #[serde(default)]
    pub format: ResumeFileKind,
    #[serde(default, deserialize_with = "null_as_default")]
    pub no_trim: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibraryExportParams {
    pub path: String,
    #[serde(default, deserialize_with = "null_as_default")]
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
    #[serde(default, deserialize_with = "null_as_default")]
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
    #[serde(default, deserialize_with = "null_as_default")]
    pub include_excluded: bool,
    #[serde(default)]
    pub resumes: Vec<SiteResumeSpec>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct EmbedTierParams {
    pub tier: Option<String>,
}

/// Protocol commands. Host-only variants (`Pack`, `Render`, `SiteExport`) need
/// [`ablebase_build::handle_request`]; the rest run in [`crate::api::App::handle`].
#[derive(Debug, Clone)]
pub enum Command {
    EntityGet(EntityGetParams),
    EntityList(EntityListParams),
    EntityUpsert(EntityUpsertParams),
    EntityDelete(EntityGetParams),
    LinkList(LinkListParams),
    LinkUpsert(LinkUpsertParams),
    LinkDelete(LinkDeleteParams),
    JobUpsert(JobUpsertParams),
    JobLoad(JobLoadParams),
    JobGet(IdParams),
    JobList,
    Match(JobIdParams),
    Score(ScoreParams),
    SelectionGet(IdParams),
    SelectionList,
    SelectionPatch(Value),
    SelectionEvidence(IdParams),
    SelectionApplyEvidence(Value),
    ResumeEdit(ResumeEditParams),
    Validate(ValidateParams),
    LinksCheck(LinksCheckParams),
    RevisionList(RevisionListParams),
    RevisionRevert(RevisionRevertParams),
    SettingsGet,
    SettingsSet(Value),
    SettingsPreset(SettingsPresetParams),
    SettingsPatch(Value),
    SkillSetHeading(SkillSetHeadingParams),
    EntityKinds,
    LibraryExport(LibraryExportParams),
    LibraryImport(LibraryImportParams),
    LibraryRepair,
    EmbedPreflight(EmbedTierParams),
    EmbedStatus,
    EmbedEnable(EmbedTierParams),
    EmbedDisable,
    EmbedDelete,
    Pack(PackParams),
    Render(RenderParams),
    SiteExport(SiteExportParams),
}

impl Command {
    pub fn parse(command: &str, params: &Value) -> Result<Self> {
        Ok(match command {
            "entity.get" => Self::EntityGet(parse_params(params)?),
            "entity.list" => Self::EntityList(parse_params(params)?),
            "entity.upsert" => Self::EntityUpsert(parse_params(params)?),
            "entity.delete" => Self::EntityDelete(parse_params(params)?),
            "link.list" => Self::LinkList(parse_params(params)?),
            "link.upsert" => Self::LinkUpsert(parse_params(params)?),
            "link.delete" => Self::LinkDelete(parse_params(params)?),
            "job.upsert" => Self::JobUpsert(parse_params(params)?),
            "job.load" => Self::JobLoad(parse_params(params)?),
            "job.get" => Self::JobGet(parse_params(params)?),
            "job.list" => Self::JobList,
            "match" | "job.match" => Self::Match(parse_params(params)?),
            "score" => Self::Score(parse_params(params)?),
            "selection.get" => Self::SelectionGet(parse_params(params)?),
            "selection.list" => Self::SelectionList,
            "selection.patch" => Self::SelectionPatch(params.clone()),
            "selection.evidence" => Self::SelectionEvidence(parse_params(params)?),
            "selection.apply_evidence" => Self::SelectionApplyEvidence(params.clone()),
            "resume.edit" => Self::ResumeEdit(parse_params(params)?),
            "validate" => Self::Validate(parse_params(params)?),
            "links.check" => Self::LinksCheck(parse_params(params)?),
            "revision.list" => Self::RevisionList(parse_params(params)?),
            "revision.revert" => Self::RevisionRevert(parse_params(params)?),
            "settings.get" => Self::SettingsGet,
            "settings.set" => Self::SettingsSet(params.clone()),
            "settings.preset" => Self::SettingsPreset(parse_params(params)?),
            "settings.patch" => Self::SettingsPatch(params.clone()),
            "skill.set_heading" => Self::SkillSetHeading(parse_params(params)?),
            "entity.kinds" => Self::EntityKinds,
            "library.export" => Self::LibraryExport(parse_params(params)?),
            "library.import" => Self::LibraryImport(parse_params(params)?),
            "library.repair" => Self::LibraryRepair,
            "embed.preflight" => Self::EmbedPreflight(if params.is_null() {
                Default::default()
            } else {
                parse_params(params)?
            }),
            "embed.status" => Self::EmbedStatus,
            "embed.enable" => Self::EmbedEnable(if params.is_null() {
                Default::default()
            } else {
                parse_params(params)?
            }),
            "embed.disable" => Self::EmbedDisable,
            "embed.delete" => Self::EmbedDelete,
            "pack" | "resume.build" => Self::Pack(parse_params(params)?),
            "render" => Self::Render(parse_params(params)?),
            "site.export" => Self::SiteExport(parse_params(params)?),
            other => return Err(Error::UnknownCommand(other.into())),
        })
    }
}
