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
            "bullet" => Some(Self::Bullet),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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
    pub keywords: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub exclude: bool,
    #[serde(default)]
    pub sort_hint: i64,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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
    pub keywords: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub exclude: bool,
    #[serde(default)]
    pub sort_hint: i64,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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
    pub keywords: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub exclude: bool,
    #[serde(default)]
    pub sort_hint: i64,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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
pub struct Award {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub issuer: Option<String>,
    #[serde(default)]
    pub date: Option<String>,
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub exclude: bool,
    #[serde(default)]
    pub sort_hint: i64,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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
    pub keywords: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub exclude: bool,
    #[serde(default)]
    pub sort_hint: i64,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Bullet {
    pub id: String,
    pub entity_id: String,
    pub entity_kind: String,
    pub position: i64,
    pub text: String,
    #[serde(default)]
    pub exclude: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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
    pub matched_terms: Vec<String>,
    pub missing_critical_terms: Vec<String>,
    pub fit_summary: String,
}
