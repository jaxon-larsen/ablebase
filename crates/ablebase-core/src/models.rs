use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntityKind {
    Profile,
    Experience,
    Education,
    Project,
    Skill,
    Award,
    Certification,
    Class,
    Publication,
    Bullet,
}

impl EntityKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Profile => "profile",
            Self::Experience => "experience",
            Self::Education => "education",
            Self::Project => "project",
            Self::Skill => "skill",
            Self::Award => "award",
            Self::Certification => "certification",
            Self::Class => "class",
            Self::Publication => "publication",
            Self::Bullet => "bullet",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "profile" => Some(Self::Profile),
            "experience" => Some(Self::Experience),
            "education" => Some(Self::Education),
            "project" => Some(Self::Project),
            "skill" => Some(Self::Skill),
            "award" => Some(Self::Award),
            "certification" => Some(Self::Certification),
            "class" => Some(Self::Class),
            "publication" => Some(Self::Publication),
            "bullet" => Some(Self::Bullet),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub id: String,
    pub full_name: String,
    #[serde(default)]
    pub headline: Option<String>,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub phone: Option<String>,
    #[serde(default)]
    pub location: Option<String>,
    #[serde(default)]
    pub links: Value,
    #[serde(default)]
    pub summary: Option<String>,
    #[serde(default)]
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Experience {
    pub id: String,
    pub title: String,
    pub organization: String,
    #[serde(default)]
    pub location: Option<String>,
    #[serde(default)]
    pub start_date: Option<String>,
    #[serde(default)]
    pub end_date: Option<String>,
    #[serde(default)]
    pub employment_type: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub exclude: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exclude_from_portfolio: Option<bool>,
    #[serde(default)]
    pub sort_hint: i64,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Education {
    pub id: String,
    pub institution: String,
    #[serde(default)]
    pub location: Option<String>,
    #[serde(default)]
    pub degree: Option<String>,
    #[serde(default)]
    pub minor: Option<String>,
    #[serde(default)]
    pub gpa: Option<String>,
    #[serde(default)]
    pub graduation: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub exclude: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exclude_from_portfolio: Option<bool>,
    #[serde(default)]
    pub sort_hint: i64,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Project {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub project_type: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub date: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub github: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub exclude: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exclude_from_portfolio: Option<bool>,
    #[serde(default)]
    pub sort_hint: i64,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Skill {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default = "default_skill_kind")]
    pub skill_kind: String,
    #[serde(default)]
    pub years: Option<f64>,
    #[serde(default)]
    pub started: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub exclude: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exclude_from_portfolio: Option<bool>,
    #[serde(default)]
    pub sort_hint: i64,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
}

fn default_skill_kind() -> String {
    "skill".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Award {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub issuer: Option<String>,
    #[serde(default)]
    pub date: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub exclude: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exclude_from_portfolio: Option<bool>,
    #[serde(default)]
    pub sort_hint: i64,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Certification {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub issuer: Option<String>,
    #[serde(default)]
    pub date: Option<String>,
    #[serde(default)]
    pub expires: Option<String>,
    #[serde(default)]
    pub credential_id: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub exclude: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exclude_from_portfolio: Option<bool>,
    #[serde(default)]
    pub sort_hint: i64,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Class {
    pub id: String,
    pub code: String,
    pub name: String,
    #[serde(default)]
    pub semester: Option<String>,
    #[serde(default)]
    pub institution: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub exclude: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exclude_from_portfolio: Option<bool>,
    #[serde(default)]
    pub sort_hint: i64,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Publication {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub pub_type: Option<String>,
    #[serde(default)]
    pub venue: Option<String>,
    #[serde(default)]
    pub date: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub coauthors: Vec<String>,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub exclude: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exclude_from_portfolio: Option<bool>,
    #[serde(default)]
    pub sort_hint: i64,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EntityLink {
    pub from_id: String,
    pub to_id: String,
    #[serde(default = "default_link_rel")]
    pub rel: String,
}

fn default_link_rel() -> String {
    "related".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bullet {
    pub id: String,
    pub entity_id: String,
    pub entity_kind: String,
    pub position: i64,
    pub text: String,
    #[serde(default)]
    pub exclude: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exclude_from_portfolio: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Job {
    pub id: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub company: Option<String>,
    #[serde(default)]
    pub source_url: Option<String>,
    #[serde(default)]
    pub jd_text: String,
    #[serde(default = "default_job_mode")]
    pub mode: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
}

fn default_job_mode() -> String {
    "job".into()
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Included {
    #[serde(default)]
    pub section_order: Vec<String>,
    #[serde(default)]
    pub entities: Vec<String>,
    #[serde(default)]
    pub bullets: Vec<String>,
    #[serde(default)]
    pub skills: Vec<String>,
}

/// One-resume presentation overrides (`selection.presentation_json`).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PresentationOverrides {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub density: Option<Density>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_kind: Option<ResumeFileKind>,
    /// Per-selection rule enforcement override (`None` inherits library settings).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enforce_rules: Option<bool>,
    #[serde(default)]
    pub section_order: Option<Vec<String>>,
    /// skill id → resume heading (Languages | Libraries | Tools | Platforms | Other)
    #[serde(default)]
    pub skill_categories: BTreeMap<String, String>,
    /// bullet/entity/skill id → display text for this resume only
    #[serde(default)]
    pub text: BTreeMap<String, String>,
    #[serde(default)]
    pub hidden: Vec<String>,
    /// Manually selected bullet refs protected from automatic PDF trimming.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pinned_bullets: Vec<String>,
    /// Manually selected/pinned entity IDs (e.g. lower-division class overrides).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pinned_entities: Vec<String>,
    #[serde(default)]
    pub labels: PresentationLabels,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PresentationLabels {
    #[serde(default)]
    pub show_project_type: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentBlock {
    pub id: String,
    pub kind: String,
    pub section: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Selection {
    pub id: String,
    pub job_id: String,
    #[serde(default)]
    pub label: Option<String>,
    pub page_target: f32,
    pub included: Included,
    #[serde(default)]
    pub score_snapshot: Option<Value>,
    #[serde(default)]
    pub presentation: PresentationOverrides,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScoreResult {
    pub engine: String,
    pub schema_version: i64,
    pub bullet_scores: std::collections::BTreeMap<String, f32>,
    pub entity_scores: std::collections::BTreeMap<String, f32>,
    pub skill_scores: std::collections::BTreeMap<String, f32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub required_skills: Vec<String>,
    pub matched_terms: Vec<String>,
    pub missing_critical_terms: Vec<String>,
    pub fit_summary: String,
    /// Embedding model id used for tailored scoring (`local-heuristic` when general / lexical-only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub embedding_model: Option<String>,
    /// SHA-256 (hex) of the embedding model weights used for tailored scoring.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub embedding_checksum: Option<String>,
}

pub const LIBRARY_SETTINGS_VERSION: u32 = 1;

pub const KNOWN_SECTIONS: &[&str] = &[
    "education",
    "skills",
    "experience",
    "projects",
    "publications",
    "classes",
    "certifications",
    "awards",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum PaperSize {
    #[default]
    UsLetter,
    A4,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum Density {
    Compact,
    #[default]
    Standard,
    Spacious,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ResumeFileKind {
    #[default]
    Pdf,
    Docx,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum FontPreset {
    #[default]
    Sans,
    Serif,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LibrarySettings {
    pub settings_version: u32,
    pub pack: PackSettings,
    pub render: RenderSettings,
    pub presentation: PresentationSettings,
    pub scoring: ScoringSettings,
    pub rules: RulesSettings,
}

impl Default for LibrarySettings {
    fn default() -> Self {
        Self::neutral_default()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PackSettings {
    pub page_target: f32,
}

impl Default for PackSettings {
    fn default() -> Self {
        Self { page_target: 1.0 }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RenderSettings {
    pub template: String,
    pub paper_size: PaperSize,
    pub density: Density,
    pub font_preset: FontPreset,
    pub accent_color: String,
}

impl Default for RenderSettings {
    fn default() -> Self {
        Self {
            template: "default".into(),
            paper_size: PaperSize::UsLetter,
            density: Density::Standard,
            font_preset: FontPreset::Sans,
            accent_color: "#0B57D0".into(),
        }
    }
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PresentationSettings {
    pub section_order: Vec<String>,
    pub section_titles: BTreeMap<String, String>,
    pub skill_headings: Vec<String>,
    pub category_map: BTreeMap<String, String>,
    pub skill_heading_overrides: BTreeMap<String, String>,
    pub show_project_type: bool,
    #[serde(default = "default_true")]
    pub show_gpa: bool,
    /// Minimum skills to reserve in the pack budget (clamped to eligible scored skills).
    #[serde(default = "default_min_skills")]
    pub min_skills: usize,
    /// Soft maximum skills to print; `None` means no cap (e.g. long comprehensive resumes).
    #[serde(default = "default_max_skills")]
    pub max_skills: Option<usize>,
}

fn default_min_skills() -> usize {
    10
}

fn default_max_skills() -> Option<usize> {
    Some(16)
}

impl Default for PresentationSettings {
    fn default() -> Self {
        Self {
            section_order: crate::presentation::default_section_order(),
            section_titles: BTreeMap::new(),
            skill_headings: crate::presentation::SKILL_HEADINGS
                .iter()
                .map(|s| (*s).to_string())
                .collect(),
            category_map: BTreeMap::new(),
            skill_heading_overrides: BTreeMap::new(),
            show_project_type: false,
            show_gpa: true,
            min_skills: default_min_skills(),
            max_skills: default_max_skills(),
        }
    }
}

/// Deprecated: superseded by [`RulesSettings::require_evidence`]. Retained so old settings
/// JSON still deserializes; `normalize_and_validate` migrates `Library`/`Selection` to
/// `require_evidence = true`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SkillLinkMode {
    #[default]
    Off,
    Library,
    Selection,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RulesSettings {
    /// Skills must be backed by an `entity_link` to a non-excluded library entity.
    pub require_evidence: bool,
    /// Deprecated; see [`SkillLinkMode`]. Read for backward compatibility only.
    pub skill_link_mode: SkillLinkMode,
    pub max_skills_per_heading: Option<usize>,
    pub detect_duplicate_skills: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub duplicate_skill_groups: Vec<Vec<String>>,
    pub min_course_number: Option<u32>,
    /// Cap indirect cloud-family skills (e.g. "AWS IAM" under "aws") when heading caps apply.
    #[serde(default = "default_max_umbrella_skills")]
    pub max_umbrella_skills: usize,
    /// Canonical cloud families for the umbrella cap (`aws`, `azure`, `gcp`, …).
    #[serde(default = "default_umbrella_clouds")]
    pub umbrella_clouds: Vec<String>,
    /// When true, `validate` issues are errors and heading / umbrella caps apply in pack.
    /// Evidence, duplicates, and course floor always gate.
    pub enforce_rules: bool,
}

fn default_max_umbrella_skills() -> usize {
    3
}

fn default_umbrella_clouds() -> Vec<String> {
    ["aws", "azure", "gcp"]
        .into_iter()
        .map(str::to_string)
        .collect()
}

impl Default for RulesSettings {
    fn default() -> Self {
        Self {
            require_evidence: false,
            skill_link_mode: SkillLinkMode::Off,
            max_skills_per_heading: None,
            detect_duplicate_skills: false,
            duplicate_skill_groups: Vec::new(),
            min_course_number: None,
            max_umbrella_skills: default_max_umbrella_skills(),
            umbrella_clouds: default_umbrella_clouds(),
            enforce_rules: false,
        }
    }
}

impl RulesSettings {
    /// Whether skills need library `entity_link` evidence (honors legacy `skill_link_mode`).
    pub fn evidence_required(&self) -> bool {
        self.require_evidence || self.skill_link_mode != SkillLinkMode::Off
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScoringSettings {
    pub aliases: BTreeMap<String, String>,
    /// Legacy (inert): retained for settings/API compatibility; scoring no longer applies it.
    pub downrank_soft_roles: bool,
    /// Legacy (inert): see `downrank_soft_roles`.
    pub downranked_tags: Vec<String>,
    /// Legacy (inert): see `downrank_soft_roles`.
    pub soft_markers: Vec<String>,
    /// Legacy (inert): see `downrank_soft_roles`.
    pub technical_jd_markers: Vec<String>,
    pub common_missing_terms: Vec<String>,
    /// Legacy (inert): retained for compatibility; no lexical boosts are applied.
    pub boost_rules: Vec<String>,
    /// Vocabulary / JD tokens ignored for matching and missing-term reports.
    #[serde(default = "default_stop_terms")]
    pub stop_terms: Vec<String>,
    /// Allowlisted embedding model id (`all-MiniLM-L6-v2-q`, …).
    #[serde(default = "default_embedding_model")]
    pub embedding_model: String,
    /// Custom ONNX path (not supported yet; empty / unset uses the allowlisted model).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub embedding_model_path: Option<String>,
    /// Expected SHA-256 (hex) of the model weights. Unset: default model uses the built-in pin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub embedding_checksum: Option<String>,
    /// Percent weight for embedding similarity in hybrid blend (0..=100). Lexical gets the rest.
    #[serde(default = "default_embed_weight_pct")]
    pub embed_weight_pct: u8,
    /// When few skills match the JD directly, blend this percent of general-mode ranking (0..=100).
    #[serde(default = "default_sparse_blend_pct")]
    pub sparse_blend_pct: u8,
    /// Minimum cosine ×100 for promoting a zero-lexical hit (default 35 → 0.35).
    #[serde(default = "default_semantic_only_floor_pct")]
    pub semantic_only_floor_pct: u8,
    /// Cap ×100 on promoted zero-lexical scores (default 18 → 0.18).
    #[serde(default = "default_semantic_only_ceiling_pct")]
    pub semantic_only_ceiling_pct: u8,
    /// Sparse→general fade percents at 0 / 1 / 2 direct skill-name hits (3+ → 0).
    #[serde(default = "default_sparse_fade_pcts")]
    pub sparse_fade_pcts: [u8; 3],
}

fn default_embedding_model() -> String {
    crate::embed::DEFAULT_MODEL_ID.to_string()
}

fn default_embed_weight_pct() -> u8 {
    30
}

fn default_sparse_blend_pct() -> u8 {
    50
}

fn default_semantic_only_floor_pct() -> u8 {
    35
}

fn default_semantic_only_ceiling_pct() -> u8 {
    18
}

fn default_sparse_fade_pcts() -> [u8; 3] {
    [100, 60, 30]
}

impl Default for ScoringSettings {
    fn default() -> Self {
        Self {
            aliases: BTreeMap::new(),
            downrank_soft_roles: false,
            downranked_tags: Vec::new(),
            soft_markers: Vec::new(),
            technical_jd_markers: Vec::new(),
            common_missing_terms: Vec::new(),
            boost_rules: Vec::new(),
            stop_terms: default_stop_terms(),
            embedding_model: default_embedding_model(),
            embedding_model_path: None,
            embedding_checksum: None,
            embed_weight_pct: default_embed_weight_pct(),
            sparse_blend_pct: default_sparse_blend_pct(),
            semantic_only_floor_pct: default_semantic_only_floor_pct(),
            semantic_only_ceiling_pct: default_semantic_only_ceiling_pct(),
            sparse_fade_pcts: default_sparse_fade_pcts(),
        }
    }
}

fn default_stop_terms() -> Vec<String> {
    [
        "office",
        "location",
        "hybrid",
        "onsite",
        "equal",
        "opportunity",
        "employer",
        "status",
        "the",
        "and",
        "for",
        "with",
        "you",
        "our",
        "will",
        "are",
        "this",
        "that",
        "from",
        "have",
        "data",
        "software",
        "engineer",
        "engineering",
        "intern",
        "internship",
        "developer",
        "development",
        "skills",
        "skill",
        "sets",
        "set",
        "training",
        "experience",
        "work",
        "team",
        "ability",
        "knowledge",
        "system",
        "systems",
        "project",
        "projects",
        "code",
        "coding",
    ]
    .into_iter()
    .map(str::to_string)
    .collect()
}

impl LibrarySettings {
    pub fn neutral_default() -> Self {
        Self {
            settings_version: LIBRARY_SETTINGS_VERSION,
            pack: PackSettings::default(),
            render: RenderSettings::default(),
            presentation: PresentationSettings::default(),
            scoring: ScoringSettings::default(),
            rules: RulesSettings::default(),
        }
    }

    pub fn preset(name: &str) -> crate::Result<Self> {
        match name.trim().to_lowercase().as_str() {
            "neutral" => Ok(Self::neutral_default()),
            "tech-starter" => {
                let mut s = Self::neutral_default();
                for (k, v) in [
                    ("languages", "Languages"),
                    ("markup-and-formats", "Languages"),
                    ("libraries", "Libraries"),
                    ("frameworks", "Libraries"),
                    ("frameworks-libraries", "Libraries"),
                    ("tools", "Tools"),
                    ("developer-tools", "Tools"),
                    ("runtimes-engines", "Tools"),
                    ("analytics", "Tools"),
                    ("databases", "Platforms"),
                    ("platforms", "Platforms"),
                ] {
                    s.presentation
                        .category_map
                        .insert(k.to_string(), v.to_string());
                }
                for (a, c) in [
                    ("py", "python"),
                    ("js", "javascript"),
                    ("ts", "typescript"),
                    ("k8s", "kubernetes"),
                    ("postgres", "postgresql"),
                    ("golang", "go"),
                    ("node", "nodejs"),
                    ("react.js", "react"),
                    ("next.js", "nextjs"),
                    ("amazon web services", "aws"),
                ] {
                    s.scoring.aliases.insert(a.to_string(), c.to_string());
                }
                s.rules.duplicate_skill_groups = vec![
                    vec!["containerization".into(), "docker".into()],
                    vec!["automated testing".into(), "pytest".into()],
                ];
                // Soft-role / boost_rules fields stay at Default (inert); do not seed them.
                s.scoring.common_missing_terms = vec![
                    "rust",
                    "go",
                    "python",
                    "java",
                    "typescript",
                    "javascript",
                    "kubernetes",
                    "docker",
                    "aws",
                    "azure",
                    "gcp",
                    "kafka",
                    "spark",
                    "terraform",
                    "graphql",
                    "mongodb",
                    "postgresql",
                    "redis",
                    "react",
                    "svelte",
                    "pytorch",
                    "tensorflow",
                    "machine learning",
                    "ml",
                    "ai",
                ]
                .into_iter()
                .map(str::to_string)
                .collect();
                Ok(s)
            }
            other => Err(crate::Error::InvalidParams(format!(
                "unknown settings preset: {other} (expected neutral|tech-starter)"
            ))),
        }
    }

    pub fn normalize_and_validate(&mut self) -> crate::Result<()> {
        if self.settings_version == 0 {
            self.settings_version = LIBRARY_SETTINGS_VERSION;
        } else if self.settings_version > LIBRARY_SETTINGS_VERSION {
            return Err(crate::Error::InvalidParams(format!(
                "unsupported settings_version: {}",
                self.settings_version
            )));
        }

        if !self.pack.page_target.is_finite() || !(0.5..=10.0).contains(&self.pack.page_target) {
            return Err(crate::Error::InvalidParams(format!(
                "pack.page_target must be between 0.5 and 10.0, got {}",
                self.pack.page_target
            )));
        }

        if self.rules.max_skills_per_heading == Some(0) {
            return Err(crate::Error::InvalidParams(
                "rules.max_skills_per_heading must be >= 1 when set".into(),
            ));
        }

        if self.rules.skill_link_mode != SkillLinkMode::Off {
            self.rules.require_evidence = true;
            self.rules.skill_link_mode = SkillLinkMode::Off;
        }

        self.render.template = self.render.template.trim().to_string();
        if self.render.template.is_empty() {
            self.render.template = "default".into();
        }
        if self.render.template != "default" {
            return Err(crate::Error::InvalidParams(format!(
                "unsupported render.template: {} (only \"default\" is supported)",
                self.render.template
            )));
        }

        self.render.accent_color = self.render.accent_color.trim().to_string();
        if !is_valid_hex_color(&self.render.accent_color) {
            return Err(crate::Error::InvalidParams(format!(
                "render.accent_color must be a 6-digit hex color like #0B57D0, got {}",
                self.render.accent_color
            )));
        }

        self.presentation.skill_headings =
            dedup_preserve_trimmed(std::mem::take(&mut self.presentation.skill_headings), false);
        if self.presentation.skill_headings.is_empty() {
            return Err(crate::Error::InvalidParams(
                "presentation.skill_headings must not be empty".into(),
            ));
        }

        let mut section_order =
            dedup_preserve_trimmed(std::mem::take(&mut self.presentation.section_order), true);
        if section_order.is_empty() {
            section_order = crate::presentation::default_section_order();
        }
        for sec in &section_order {
            if !KNOWN_SECTIONS.contains(&sec.as_str()) {
                return Err(crate::Error::InvalidParams(format!(
                    "unknown section in section_order: {sec}"
                )));
            }
        }
        self.presentation.section_order = section_order;

        self.presentation.section_titles = std::mem::take(&mut self.presentation.section_titles)
            .into_iter()
            .filter_map(|(k, v)| {
                let k = k.trim().to_lowercase();
                let v = v.trim().to_string();
                if k.is_empty() || v.is_empty() || !KNOWN_SECTIONS.contains(&k.as_str()) {
                    None
                } else {
                    Some((k, v))
                }
            })
            .collect();

        self.presentation.category_map = std::mem::take(&mut self.presentation.category_map)
            .into_iter()
            .filter_map(|(k, v)| {
                let k = k.trim().to_lowercase();
                let v = v.trim().to_string();
                // Drop legacy devops→Tools mapping (issue #14); use skill_heading_overrides instead.
                if k.is_empty() || v.is_empty() || k == "devops" {
                    None
                } else {
                    Some((k, v))
                }
            })
            .collect();

        if self.presentation.min_skills == 0 {
            self.presentation.min_skills = default_min_skills();
        }
        if let Some(max) = self.presentation.max_skills {
            if max < self.presentation.min_skills {
                return Err(crate::Error::InvalidParams(format!(
                    "presentation.max_skills ({max}) must be >= min_skills ({})",
                    self.presentation.min_skills
                )));
            }
        }

        self.presentation.skill_heading_overrides =
            std::mem::take(&mut self.presentation.skill_heading_overrides)
                .into_iter()
                .filter_map(|(k, v)| {
                    let k = k.trim().to_string();
                    let v = v.trim().to_string();
                    if k.is_empty() || v.is_empty() {
                        None
                    } else {
                        Some((k, v))
                    }
                })
                .collect();

        self.scoring.aliases = std::mem::take(&mut self.scoring.aliases)
            .into_iter()
            .filter_map(|(k, v)| {
                let k = k.trim().to_lowercase();
                let v = v.trim().to_lowercase();
                if k.is_empty() || v.is_empty() {
                    None
                } else {
                    Some((k, v))
                }
            })
            .collect();

        self.scoring.downranked_tags =
            dedup_preserve_trimmed(std::mem::take(&mut self.scoring.downranked_tags), true);
        // Preserve intentional trailing/leading space in markers like "ml " or " ai"?
        // Trim only if empty, keep lowercase so word-boundary markers behave identically.
        self.scoring.soft_markers = dedup_markers(std::mem::take(&mut self.scoring.soft_markers));
        self.scoring.technical_jd_markers =
            dedup_markers(std::mem::take(&mut self.scoring.technical_jd_markers));
        self.scoring.common_missing_terms =
            dedup_preserve_trimmed(std::mem::take(&mut self.scoring.common_missing_terms), true);
        self.scoring.boost_rules =
            dedup_preserve_trimmed(std::mem::take(&mut self.scoring.boost_rules), true);
        self.scoring.stop_terms =
            dedup_preserve_trimmed(std::mem::take(&mut self.scoring.stop_terms), true);
        if self.scoring.stop_terms.is_empty() {
            self.scoring.stop_terms = default_stop_terms();
        }
        if self.scoring.embedding_model.trim().is_empty() {
            self.scoring.embedding_model = default_embedding_model();
        } else {
            self.scoring.embedding_model = self.scoring.embedding_model.trim().to_string();
        }
        self.scoring.embedding_model_path = self
            .scoring
            .embedding_model_path
            .take()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        self.scoring.embedding_checksum = self
            .scoring
            .embedding_checksum
            .take()
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty());
        if self.scoring.embed_weight_pct > 100 {
            return Err(crate::Error::InvalidParams(
                "scoring.embed_weight_pct must be 0..=100".into(),
            ));
        }
        if self.scoring.sparse_blend_pct > 100 {
            return Err(crate::Error::InvalidParams(
                "scoring.sparse_blend_pct must be 0..=100".into(),
            ));
        }
        if self.scoring.semantic_only_floor_pct > 100 {
            return Err(crate::Error::InvalidParams(
                "scoring.semantic_only_floor_pct must be 0..=100".into(),
            ));
        }
        if self.scoring.semantic_only_ceiling_pct > 100 {
            return Err(crate::Error::InvalidParams(
                "scoring.semantic_only_ceiling_pct must be 0..=100".into(),
            ));
        }
        for (i, pct) in self.scoring.sparse_fade_pcts.iter().enumerate() {
            if *pct > 100 {
                return Err(crate::Error::InvalidParams(format!(
                    "scoring.sparse_fade_pcts[{i}] must be 0..=100"
                )));
            }
        }
        if self.rules.max_umbrella_skills == 0 {
            return Err(crate::Error::InvalidParams(
                "rules.max_umbrella_skills must be >= 1".into(),
            ));
        }
        self.rules.umbrella_clouds =
            dedup_preserve_trimmed(std::mem::take(&mut self.rules.umbrella_clouds), true);
        if self.rules.umbrella_clouds.is_empty() {
            self.rules.umbrella_clouds = default_umbrella_clouds();
        }

        Ok(())
    }
}

pub fn is_valid_hex_color(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 7 && b[0] == b'#' && b[1..].iter().all(|c| c.is_ascii_hexdigit())
}

fn dedup_preserve_trimmed(items: Vec<String>, lowercase: bool) -> Vec<String> {
    let mut out = Vec::new();
    for item in items {
        let mut s = item.trim().to_string();
        if lowercase {
            s = s.to_lowercase();
        }
        if !s.is_empty() && !out.iter().any(|existing: &String| existing == &s) {
            out.push(s);
        }
    }
    out
}

fn dedup_markers(items: Vec<String>) -> Vec<String> {
    let mut out = Vec::new();
    for item in items {
        let s = item.to_lowercase();
        if !s.trim().is_empty() && !out.iter().any(|existing: &String| existing == &s) {
            out.push(s);
        }
    }
    out
}
