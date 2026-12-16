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
    /// Extra job-description spellings for this skill (in addition to `scoring.aliases`).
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

impl Job {
    /// Validate `id` and `mode` for upserts, normalizing blank `mode` to `"job"`.
    pub fn validate_and_normalize(&mut self) -> crate::error::Result<()> {
        if self.id.trim().is_empty() || self.id.chars().any(char::is_whitespace) {
            return Err(crate::error::Error::InvalidParams(
                "job id must be non-empty without whitespace".into(),
            ));
        }
        if self.mode.trim().is_empty() {
            self.mode = default_job_mode();
        } else if self.mode != "job" && self.mode != "general" {
            return Err(crate::error::Error::InvalidParams(format!(
                "job mode must be job|general, got {}",
                self.mode
            )));
        }
        Ok(())
    }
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

impl Included {
    /// Drop included entities whose kind requires bullets (`experience` / `project`) when no
    /// bullet for that entity remains in `self.bullets`.
    pub fn prune_orphaned_parents(&mut self) {
        let active_parents: std::collections::HashSet<&str> = self
            .bullets
            .iter()
            .filter_map(|b| crate::BulletRef::entity_id_of(b))
            .collect();
        self.entities.retain(|id| {
            let needs_bullets =
                EntityKind::from_id(id).is_some_and(|k| k.requires_included_bullets());
            !needs_bullets || active_parents.contains(id.as_str())
        });
    }
}

/// One-resume presentation overrides (`selection.presentation_json`).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PresentationOverrides {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outline: Option<crate::builder::Outline>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub density: Option<Density>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_kind: Option<ResumeFileKind>,
    /// Per-selection rule enforcement override (`None` inherits library settings).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enforce_rules: Option<bool>,
    #[serde(default)]
    pub section_order: Option<Vec<String>>,
    /// Bullet refs printed first within their entry, in this order. Unlisted bullets follow
    /// in library position order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bullet_order: Vec<String>,
    /// Entity and skill ids printed first within their section (skills: within their
    /// heading), in this order. Unlisted ids keep the section's default order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub entity_order: Vec<String>,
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
    /// Per-field display overrides for this resume only, keyed `{entity_id}/{field}`
    /// (e.g. `education/bs/graduation`). The library row is never modified.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub fields: BTreeMap<String, String>,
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
    /// Skill ids confirmed for this build (match → confirm → pack). `None` for general
    /// builds and selections packed before confirmation existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirmed_skills: Option<Vec<String>>,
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
    /// True when tailored scoring fell below `scoring.lexical_fit_threshold` and returned
    /// general-mode ranking instead. Snapshots saved before this field existed deserialize as
    /// `false`; [`crate::matching::confirmed_skill_filter`] covers them.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub low_fit_fallback: bool,
    /// Set by the packer (never the scorer) when the user explicitly confirmed no skills
    /// (`--skills=` without `--accept-matches`). It rides in the selection's score snapshot so
    /// PDF fitting applies the same "only pinned skills" filter.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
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

/// Stored `library_settings.settings_version`.
///
/// * `1` — tech-flavored implicit defaults (five skill headings, tech stop terms, aws/azure/gcp
///   umbrellas).
/// * `2` — neutral defaults for brand-new libraries (flat `Skills` heading, slim stop terms,
///   empty `umbrella_clouds`). Older stored settings are migrated by
///   [`LibrarySettings::migrate_stored_value`], which materializes the v1 defaults for any
///   missing keys so existing libraries build byte-identical packs.
pub const LIBRARY_SETTINGS_VERSION: u32 = 2;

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
            skill_headings: crate::presentation::DEFAULT_SKILL_HEADINGS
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
    /// Deprecated; see [`SkillLinkMode`]. Read from stored settings / bundles only: never
    /// serialized, and rejected on `settings.set` / `settings.patch`.
    #[serde(skip_serializing)]
    pub skill_link_mode: SkillLinkMode,
    pub max_skills_per_heading: Option<usize>,
    pub detect_duplicate_skills: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub duplicate_skill_groups: Vec<Vec<String>>,
    pub min_course_number: Option<u32>,
    /// Cap indirect cloud-family skills (e.g. "AWS IAM" under "aws"); active whenever
    /// `umbrella_clouds` is non-empty.
    #[serde(default = "default_max_umbrella_skills")]
    pub max_umbrella_skills: usize,
    /// Canonical cloud families for the umbrella cap (`aws`, `azure`, `gcp`, …).
    /// Empty (the neutral default) disables the umbrella cap.
    #[serde(default)]
    pub umbrella_clouds: Vec<String>,
    /// When true, `validate` issues are errors (`require_ok` fails). Evidence, duplicates, the
    /// course floor, `max_skills_per_heading` (whenever set), and the umbrella cap (whenever
    /// `umbrella_clouds` is non-empty) always gate pack/fit regardless of this flag.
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
            // Neutral libraries start with no cloud umbrella; tech-starter seeds aws/azure/gcp.
            umbrella_clouds: Vec::new(),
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
    pub common_missing_terms: Vec<String>,
    /// Vocabulary / JD tokens ignored for matching and missing-term reports.
    #[serde(default = "default_stop_terms")]
    pub stop_terms: Vec<String>,
    /// Allowlisted embedding model id (`all-MiniLM-L6-v2-q`, …).
    #[serde(default = "default_embedding_model")]
    pub embedding_model: String,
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
    /// Minimum sum of direct skill-name passage weights to keep tailored ranking.
    /// Below this, pack uses general-mode order. `0` disables the fallback.
    #[serde(default = "default_lexical_fit_threshold")]
    pub lexical_fit_threshold: u8,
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

fn default_lexical_fit_threshold() -> u8 {
    1
}

impl Default for ScoringSettings {
    fn default() -> Self {
        Self {
            aliases: BTreeMap::new(),
            common_missing_terms: Vec::new(),
            stop_terms: default_stop_terms(),
            embedding_model: default_embedding_model(),
            embedding_checksum: None,
            embed_weight_pct: default_embed_weight_pct(),
            sparse_blend_pct: default_sparse_blend_pct(),
            semantic_only_floor_pct: default_semantic_only_floor_pct(),
            semantic_only_ceiling_pct: default_semantic_only_ceiling_pct(),
            sparse_fade_pcts: default_sparse_fade_pcts(),
            lexical_fit_threshold: default_lexical_fit_threshold(),
        }
    }
}

/// Neutral stop list: articles + common US HR boilerplate only.
/// Role/domain words (`data`, `software`, …) live in the tech-starter preset.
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

/// Pre-v2 implicit skill headings (also the `tech-starter` preset).
fn legacy_skill_headings() -> Vec<String> {
    crate::presentation::SKILL_HEADINGS
        .iter()
        .map(|s| (*s).to_string())
        .collect()
}

fn tech_starter_stop_terms() -> Vec<String> {
    let mut terms = default_stop_terms();
    terms.extend(
        [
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
        .map(str::to_string),
    );
    terms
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
                s.presentation.skill_headings = legacy_skill_headings();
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
                s.scoring.stop_terms = tech_starter_stop_terms();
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
                    ("iam", "aws iam"),
                    ("s3", "amazon s3"),
                    ("cognito", "amazon cognito"),
                    ("cloudformation", "aws cloudformation"),
                    ("cloudfront", "amazon cloudfront"),
                    ("amplify", "aws amplify"),
                    ("bedrock", "amazon bedrock"),
                ] {
                    s.scoring.aliases.insert(a.to_string(), c.to_string());
                }
                s.rules.umbrella_clouds = default_umbrella_clouds();
                s.rules.duplicate_skill_groups = vec![
                    vec!["containerization".into(), "docker".into()],
                    vec!["automated testing".into(), "pytest".into()],
                ];
                // "go" is ordinary English; the watchlist uses the unambiguous spelling.
                s.scoring.common_missing_terms = vec![
                    "rust",
                    "golang",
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
            return Err(crate::Error::InvalidParams(
                "presentation.min_skills must be >= 1".into(),
            ));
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
        for (skill_id, heading) in &self.presentation.skill_heading_overrides {
            if !self.presentation.skill_headings.contains(heading) {
                return Err(crate::Error::InvalidParams(format!(
                    "presentation.skill_heading_overrides[{skill_id}] = \"{heading}\" is not one of skill_headings {:?}",
                    self.presentation.skill_headings
                )));
            }
        }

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

        self.scoring.common_missing_terms =
            dedup_preserve_trimmed(std::mem::take(&mut self.scoring.common_missing_terms), true);
        // Empty stop_terms is intentional (neutral "no stops"); do not reset to defaults.
        self.scoring.stop_terms =
            dedup_preserve_trimmed(std::mem::take(&mut self.scoring.stop_terms), true);
        if self.scoring.embedding_model.trim().is_empty() {
            self.scoring.embedding_model = default_embedding_model();
        } else {
            self.scoring.embedding_model = self.scoring.embedding_model.trim().to_string();
        }
        if !crate::embed::ALLOWLISTED_MODELS.contains(&self.scoring.embedding_model.as_str()) {
            return Err(crate::Error::InvalidParams(format!(
                "scoring.embedding_model '{}' is not allowlisted (expected one of: {})",
                self.scoring.embedding_model,
                crate::embed::ALLOWLISTED_MODELS.join(", ")
            )));
        }
        self.scoring.embedding_checksum = self
            .scoring
            .embedding_checksum
            .take()
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty());
        if let Some(sum) = &self.scoring.embedding_checksum {
            if sum.len() != 64 || !sum.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(crate::Error::InvalidParams(
                    "scoring.embedding_checksum must be 64 hex characters (SHA-256) when set"
                        .into(),
                ));
            }
        }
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
        let fade = self.scoring.sparse_fade_pcts;
        if fade[0] < fade[1] || fade[1] < fade[2] {
            return Err(crate::Error::InvalidParams(
                "scoring.sparse_fade_pcts must be non-increasing".into(),
            ));
        }
        if self.scoring.semantic_only_floor_pct < self.scoring.semantic_only_ceiling_pct {
            return Err(crate::Error::InvalidParams(
                "scoring.semantic_only_floor_pct must be >= semantic_only_ceiling_pct".into(),
            ));
        }
        if self.scoring.lexical_fit_threshold > 40 {
            return Err(crate::Error::InvalidParams(
                "scoring.lexical_fit_threshold must be 0..=40".into(),
            ));
        }
        if self.rules.max_umbrella_skills == 0 {
            return Err(crate::Error::InvalidParams(
                "rules.max_umbrella_skills must be >= 1".into(),
            ));
        }
        // Empty umbrella_clouds is intentional for neutral libraries.
        self.rules.umbrella_clouds =
            dedup_preserve_trimmed(std::mem::take(&mut self.rules.umbrella_clouds), true);

        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Strict API payload shape (settings.set / settings.patch) and tolerant DB load
// ---------------------------------------------------------------------------

/// Top-level settings keys accepted over the API.
pub(crate) const SETTINGS_TOP_KEYS: &[&str] = &[
    "settings_version",
    "pack",
    "render",
    "presentation",
    "scoring",
    "rules",
];

/// Known keys per section. `true` = may be omitted from a full `settings.set` body
/// (serialized only when set, or legacy/inert fields clients need not echo back).
pub(crate) const SETTINGS_SECTION_KEYS: &[(&str, &[(&str, bool)])] = &[
    ("pack", &[("page_target", false)]),
    (
        "render",
        &[
            // Only "default" exists; omitted means "default" (serde default).
            ("template", true),
            ("paper_size", false),
            ("density", false),
            ("font_preset", false),
            ("accent_color", false),
        ],
    ),
    (
        "presentation",
        &[
            ("section_order", false),
            ("section_titles", false),
            ("skill_headings", false),
            ("category_map", false),
            ("skill_heading_overrides", false),
            ("show_project_type", false),
            ("show_gpa", false),
            ("min_skills", false),
            ("max_skills", false),
        ],
    ),
    (
        "scoring",
        &[
            ("aliases", false),
            ("common_missing_terms", false),
            ("stop_terms", false),
            ("embedding_model", false),
            ("embedding_checksum", true),
            ("embed_weight_pct", false),
            ("sparse_blend_pct", false),
            ("semantic_only_floor_pct", false),
            ("semantic_only_ceiling_pct", false),
            ("sparse_fade_pcts", false),
            ("lexical_fit_threshold", false),
        ],
    ),
    (
        "rules",
        &[
            ("require_evidence", false),
            ("max_skills_per_heading", false),
            ("detect_duplicate_skills", false),
            ("duplicate_skill_groups", true),
            ("min_course_number", false),
            ("max_umbrella_skills", false),
            ("umbrella_clouds", false),
            ("enforce_rules", false),
        ],
    ),
];

/// Keys older versions accepted that the API now rejects on write, with the reason. Stored
/// settings and library bundles that still contain them load fine (serde ignores the inert
/// ones; `skill_link_mode` migrates to `require_evidence`).
pub(crate) const REMOVED_SETTINGS_KEYS: &[(&str, &str, &str)] = &[
    ("scoring", "downrank_soft_roles", "it had no effect"),
    ("scoring", "downranked_tags", "it had no effect"),
    ("scoring", "soft_markers", "it had no effect"),
    ("scoring", "technical_jd_markers", "it had no effect"),
    ("scoring", "boost_rules", "it had no effect"),
    (
        "scoring",
        "embedding_model_path",
        "custom ONNX paths are not supported; use an allowlisted scoring.embedding_model",
    ),
    ("rules", "skill_link_mode", "use rules.require_evidence"),
];

/// String→string map fields: patched entry-wise, with `null` deleting a key.
/// Tuple is `(section, field, lowercase_keys)`.
pub(crate) const SETTINGS_MAP_FIELDS: &[(&str, &str, bool)] = &[
    ("scoring", "aliases", true),
    ("presentation", "category_map", true),
    ("presentation", "section_titles", true),
    ("presentation", "skill_heading_overrides", false),
];

fn section_keys(section: &str) -> Option<&'static [(&'static str, bool)]> {
    SETTINGS_SECTION_KEYS
        .iter()
        .find(|(name, _)| *name == section)
        .map(|(_, keys)| *keys)
}

/// Reject unknown top-level and nested keys in a (possibly partial) settings object.
pub(crate) fn reject_unknown_settings_keys(value: &Value, ctx: &str) -> crate::Result<()> {
    let obj = value
        .as_object()
        .ok_or_else(|| crate::Error::InvalidParams(format!("{ctx} must be a JSON object")))?;
    for (key, part) in obj {
        if !SETTINGS_TOP_KEYS.contains(&key.as_str()) {
            return Err(crate::Error::InvalidParams(format!(
                "{ctx}: unknown settings key '{key}' (expected one of: {})",
                SETTINGS_TOP_KEYS.join(", ")
            )));
        }
        let Some(known) = section_keys(key) else {
            continue; // settings_version scalar
        };
        let section = part.as_object().ok_or_else(|| {
            crate::Error::InvalidParams(format!("{ctx}: '{key}' must be a JSON object"))
        })?;
        for sub in section.keys() {
            if let Some((_, _, why)) = REMOVED_SETTINGS_KEYS
                .iter()
                .find(|(s, k, _)| s == key && k == sub)
            {
                return Err(crate::Error::InvalidParams(format!(
                    "{ctx}: '{key}.{sub}' is no longer accepted ({why}); remove it"
                )));
            }
            if !known.iter().any(|(name, _)| name == sub) {
                return Err(crate::Error::InvalidParams(format!(
                    "{ctx}: unknown settings key '{key}.{sub}'"
                )));
            }
        }
    }
    Ok(())
}

/// A full `settings.set` body names every section and every non-optional field.
fn require_complete_settings(value: &Value) -> crate::Result<()> {
    let obj = value
        .as_object()
        .ok_or_else(|| crate::Error::InvalidParams("settings must be a JSON object".into()))?;
    for key in SETTINGS_TOP_KEYS {
        if !obj.contains_key(*key) {
            return Err(crate::Error::InvalidParams(format!(
                "settings.set requires the full settings object; missing '{key}' (use settings.patch for partial updates)"
            )));
        }
    }
    for (section, keys) in SETTINGS_SECTION_KEYS {
        let Some(map) = obj.get(*section).and_then(Value::as_object) else {
            continue;
        };
        for (name, optional) in *keys {
            if !optional && !map.contains_key(*name) {
                return Err(crate::Error::InvalidParams(format!(
                    "settings.set requires the full settings object; missing '{section}.{name}' (use settings.patch for partial updates)"
                )));
            }
        }
    }
    Ok(())
}

impl LibrarySettings {
    /// Strict API path for `settings.set`: the body must be a complete settings object with no
    /// unknown keys. Does not normalize; callers still run [`Self::normalize_and_validate`].
    pub fn from_strict_value(value: &Value) -> crate::Result<Self> {
        reject_unknown_settings_keys(value, "settings")?;
        require_complete_settings(value)?;
        serde_json::from_value(value.clone())
            .map_err(|e| crate::Error::InvalidParams(e.to_string()))
    }

    /// Upgrade a stored (or imported) settings JSON value to [`LIBRARY_SETTINGS_VERSION`].
    ///
    /// Before v2, omitted `presentation.skill_headings`, `scoring.stop_terms`, and
    /// `rules.umbrella_clouds` implicitly meant the tech defaults (Languages/Libraries/Tools/
    /// Platforms/Other headings, tech-starter stop terms, `aws`/`azure`/`gcp`). v2 flipped the
    /// defaults for brand-new libraries to neutral values, so this materializes the previous
    /// defaults for every *missing* key (explicit values, including empty lists, are kept)
    /// before the neutral defaults can apply, then bumps `settings_version`.
    ///
    /// Returns `true` when the value changed (callers may persist the upgrade).
    pub fn migrate_stored_value(value: &mut Value) -> bool {
        let Some(obj) = value.as_object_mut() else {
            return false;
        };
        let version = obj
            .get("settings_version")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let mut changed = false;

        let legacy: [(&str, &str, Value); 3] = [
            (
                "presentation",
                "skill_headings",
                serde_json::json!(legacy_skill_headings()),
            ),
            (
                "scoring",
                "stop_terms",
                serde_json::json!(tech_starter_stop_terms()),
            ),
            (
                "rules",
                "umbrella_clouds",
                serde_json::json!(default_umbrella_clouds()),
            ),
        ];
        for (section, key, default) in legacy {
            let entry = obj
                .entry(section.to_string())
                .or_insert_with(|| Value::Object(Default::default()));
            let Some(map) = entry.as_object_mut() else {
                continue; // malformed section: let deserialization report it
            };
            if !map.contains_key(key) {
                map.insert(key.to_string(), default);
                changed = true;
            }
        }

        if version < u64::from(LIBRARY_SETTINGS_VERSION) {
            obj.insert(
                "settings_version".into(),
                Value::from(LIBRARY_SETTINGS_VERSION),
            );
            changed = true;
        }
        changed
    }

    /// Parse stored settings JSON, applying [`Self::migrate_stored_value`] first.
    /// Returns the settings plus, when a version upgrade applied, the upgraded JSON value (the
    /// only thing the open-time migration persists). Does not normalize.
    pub fn from_stored_value(mut value: Value) -> crate::Result<(Self, Option<Value>)> {
        let migrated = Self::migrate_stored_value(&mut value);
        let settings = serde_json::from_value(value.clone())
            .map_err(|e| crate::Error::Internal(format!("parse library_settings: {e}")))?;
        Ok((settings, migrated.then_some(value)))
    }

    /// Tolerant normalization for settings already stored in the DB (runtime view only).
    ///
    /// Unlike [`Self::normalize_and_validate`] (the strict write path), legacy values written by
    /// older versions still load. Each value that cannot be used as stored is replaced *for this
    /// in-memory copy only* and reported in the returned warnings: an unsupported
    /// `render.template` (uses `default`), `min_skills: 0` (uses the default, capped by
    /// `max_skills`), a non-allowlisted embedding model (uses the default model), a malformed
    /// checksum (ignored), heading overrides naming a missing heading and the retired
    /// `category_map.devops` key (ignored). Callers must not persist the result as a silent
    /// rewrite. Anything else invalid is still an error.
    pub fn normalize_for_load(&mut self) -> crate::Result<Vec<String>> {
        let mut warnings = Vec::new();
        let template = self.render.template.trim();
        if !template.is_empty() && template != "default" {
            warnings.push(format!(
                "render.template \"{template}\" is not supported; stored value left as-is, using \"default\""
            ));
            self.render.template = "default".into();
        }
        if self.presentation.min_skills == 0 {
            let runtime = default_min_skills()
                .min(self.presentation.max_skills.unwrap_or(usize::MAX))
                .max(1);
            warnings.push(format!(
                "presentation.min_skills is 0 (invalid); stored value left as-is, using {runtime}"
            ));
            self.presentation.min_skills = runtime;
        }
        let headings: Vec<String> = self
            .presentation
            .skill_headings
            .iter()
            .map(|h| h.trim().to_string())
            .collect();
        self.presentation.skill_heading_overrides.retain(|skill_id, heading| {
            let known = headings.iter().any(|h| h == heading.trim());
            if !known {
                warnings.push(format!(
                    "presentation.skill_heading_overrides[{skill_id}] = \"{heading}\" names no skill heading; ignored (stored value left as-is)"
                ));
            }
            known
        });
        if self
            .presentation
            .category_map
            .keys()
            .any(|k| k.trim().eq_ignore_ascii_case("devops"))
        {
            warnings.push(
                "presentation.category_map.devops is no longer supported (use skill_heading_overrides); ignored"
                    .into(),
            );
        }
        let model = self.scoring.embedding_model.trim();
        if !model.is_empty() && !crate::embed::ALLOWLISTED_MODELS.contains(&model) {
            warnings.push(format!(
                "scoring.embedding_model \"{model}\" is not allowlisted; stored value left as-is, using {}",
                crate::embed::DEFAULT_MODEL_ID
            ));
            self.scoring.embedding_model = default_embedding_model();
        }
        if let Some(sum) = &self.scoring.embedding_checksum {
            let sum = sum.trim();
            if !sum.is_empty() && (sum.len() != 64 || !sum.bytes().all(|b| b.is_ascii_hexdigit())) {
                warnings.push(
                    "scoring.embedding_checksum is not a 64-hex SHA-256; ignored (stored value left as-is)"
                        .into(),
                );
                self.scoring.embedding_checksum = None;
            }
        }
        self.normalize_and_validate()?;
        Ok(warnings)
    }
}

/// `serde(deserialize_with)` helper: library bundles from older versions run through
/// [`LibrarySettings::migrate_stored_value`] so their implicit tech defaults survive import.
pub fn deserialize_migrated_settings<'de, D>(
    deserializer: D,
) -> std::result::Result<Option<LibrarySettings>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let raw = Option::<Value>::deserialize(deserializer)?;
    match raw {
        None | Some(Value::Null) => Ok(None),
        Some(mut value) => {
            LibrarySettings::migrate_stored_value(&mut value);
            serde_json::from_value(value)
                .map(Some)
                .map_err(serde::de::Error::custom)
        }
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
