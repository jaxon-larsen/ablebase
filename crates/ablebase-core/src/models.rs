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
    pub matched_terms: Vec<String>,
    pub missing_critical_terms: Vec<String>,
    pub fit_summary: String,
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
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SkillLinkMode {
    #[default]
    Off,
    Library,
    Selection,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct RulesSettings {
    pub skill_link_mode: SkillLinkMode,
    pub max_skills_per_heading: Option<usize>,
    pub detect_duplicate_skills: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub duplicate_skill_groups: Vec<Vec<String>>,
    pub min_course_number: Option<u32>,
    pub enforce_rules: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ScoringSettings {
    pub aliases: BTreeMap<String, String>,
    pub downrank_soft_roles: bool,
    pub downranked_tags: Vec<String>,
    pub soft_markers: Vec<String>,
    pub technical_jd_markers: Vec<String>,
    pub common_missing_terms: Vec<String>,
    pub boost_rules: Vec<String>,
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
                    ("devops", "Tools"),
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
                    ("js", "javascript"),
                    ("ts", "typescript"),
                    ("k8s", "kubernetes"),
                    ("postgres", "postgresql"),
                    ("golang", "go"),
                    ("node", "nodejs"),
                    ("react.js", "react"),
                    ("next.js", "nextjs"),
                ] {
                    s.scoring.aliases.insert(a.to_string(), c.to_string());
                }
                s.scoring.downrank_soft_roles = true;
                s.scoring.downranked_tags = vec![
                    "volunteer",
                    "personal",
                    "hobby",
                    "non-tech",
                    "community",
                    "extracurricular",
                    "soft-skill",
                    "soft-skills",
                    "leadership",
                ]
                .into_iter()
                .map(str::to_string)
                .collect();
                s.scoring.soft_markers = vec![
                    "volunteer",
                    "personal interests",
                    "hobbies",
                    "counselor",
                    "interview",
                    "tutoring",
                    "mentoring",
                    "teaching",
                    "counseling",
                    "customer service",
                ]
                .into_iter()
                .map(str::to_string)
                .collect();
                s.scoring.technical_jd_markers = vec![
                    "software",
                    "engineer",
                    "developer",
                    "python",
                    "java",
                    "machine learning",
                    "data engineer",
                    "ml ",
                    " ai",
                    "internship",
                    "intern",
                    "backend",
                    "frontend",
                    "full-stack",
                    "full stack",
                ]
                .into_iter()
                .map(str::to_string)
                .collect();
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
                    "data",
                    "software",
                    "engineer",
                    "internship",
                    "intern",
                ]
                .into_iter()
                .map(str::to_string)
                .collect();
                s.scoring.boost_rules = vec!["automation".into()];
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
                if k.is_empty() || v.is_empty() {
                    None
                } else {
                    Some((k, v))
                }
            })
            .collect();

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
