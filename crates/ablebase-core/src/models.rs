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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading: Option<String>,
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
    /// Extra job-description spellings for this skill.
    #[serde(default)]
    pub aliases: Vec<String>,
    /// Match the name and `aliases` only with the exact case written (e.g. `Go`, `AI`).
    #[serde(default)]
    pub case_sensitive: bool,
    /// Neighbor terms; a JD hit counts only when one appears within
    /// [`crate::matching::CONTEXT_WINDOW_CHARS`] of it. Otherwise the hit is `unresolved`.
    #[serde(default)]
    pub needs_context: Vec<String>,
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

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Included {
    #[serde(default)]
    pub entities: Vec<String>,
    #[serde(default)]
    pub bullets: Vec<String>,
    #[serde(default)]
    pub skills: Vec<String>,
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
    /// True when tailored scoring fell below `scoring.lexical_fit_threshold` and used general ranking.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub low_fit_fallback: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    /// True when a tailored posting explicitly confirms no skills.
    pub confirmed_none: bool,
    /// Embedding model id used for tailored scoring (`local-heuristic` when general / lexical-only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub embedding_model: Option<String>,
    /// SHA-256 (hex) of the embedding model weights used for tailored scoring.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub embedding_checksum: Option<String>,
    /// Non-fatal scoring notes (e.g. embeddings unavailable, lexical-only fallback used).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ResumeFileKind {
    #[default]
    Pdf,
    Docx,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScoringSettings {
    pub common_missing_terms: Vec<String>,
    /// Vocabulary / JD tokens ignored for matching and missing-term reports.
    #[serde(default = "default_stop_terms")]
    pub stop_terms: Vec<String>,
    /// Percent weight for ML reranker score in hybrid blend (0..=100). Lexical gets the rest.
    #[serde(default = "default_embed_weight_pct")]
    pub embed_weight_pct: u8,
    /// When few skills match the JD directly, blend this percent of general-mode ranking (0..=100).
    #[serde(default = "default_sparse_blend_pct")]
    pub sparse_blend_pct: u8,
    /// Sparse→general fade percents at 0 / 1 / 2 direct skill-name hits (3+ → 0).
    #[serde(default = "default_sparse_fade_pcts")]
    pub sparse_fade_pcts: [u8; 3],
    /// Minimum sum of direct skill-name passage weights to keep tailored ranking.
    /// Below this, pack uses general-mode order. `0` disables the fallback.
    #[serde(default = "default_lexical_fit_threshold")]
    pub lexical_fit_threshold: u8,
    /// Short heading lines marking HR boilerplate passages (weight 0).
    #[serde(default = "default_boilerplate_headings")]
    pub boilerplate_headings: Vec<String>,
    /// Short heading lines resetting passage priority to context (weight 1).
    #[serde(default = "default_intro_headings")]
    pub intro_headings: Vec<String>,
}

fn default_embed_weight_pct() -> u8 {
    30
}

fn default_sparse_blend_pct() -> u8 {
    50
}

fn default_sparse_fade_pcts() -> [u8; 3] {
    [100, 60, 30]
}

fn default_lexical_fit_threshold() -> u8 {
    1
}

fn default_boilerplate_headings() -> Vec<String> {
    [
        "equal opportunity",
        "eeo",
        "compensation",
        "salary",
        "perks",
        "how to apply",
        "who we are",
        "why join",
        "benefits",
    ]
    .into_iter()
    .map(str::to_string)
    .collect()
}

fn default_intro_headings() -> Vec<String> {
    ["responsibilities", "what you", "about"]
        .into_iter()
        .map(str::to_string)
        .collect()
}

impl Default for ScoringSettings {
    fn default() -> Self {
        Self {
            common_missing_terms: Vec::new(),
            stop_terms: default_stop_terms(),
            embed_weight_pct: default_embed_weight_pct(),
            sparse_blend_pct: default_sparse_blend_pct(),
            sparse_fade_pcts: default_sparse_fade_pcts(),
            lexical_fit_threshold: default_lexical_fit_threshold(),
            boilerplate_headings: default_boilerplate_headings(),
            intro_headings: default_intro_headings(),
        }
    }
}

/// Neutral stop list: articles + common US HR boilerplate only.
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
    ]
    .into_iter()
    .map(str::to_string)
    .collect()
}

pub fn is_valid_hex_color(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 7 && b[0] == b'#' && b[1..].iter().all(|c| c.is_ascii_hexdigit())
}
