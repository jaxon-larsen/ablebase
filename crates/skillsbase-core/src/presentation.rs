//! Resume presentation defaults and skill-heading map (legacy v2).
//! Resolve order: selection override → toml prefs → built-in → library.

use crate::config::PresentationConfig;
use crate::models::{PresentationOverrides, Skill};

pub const SKILL_HEADINGS: &[&str] = &[
    "Languages",
    "Libraries",
    "Tools",
    "Platforms",
    "Other",
];

pub fn default_section_order() -> Vec<String> {
    vec![
        "education".into(),
        "skills".into(),
        "experience".into(),
        "projects".into(),
        "certifications".into(),
        "awards".into(),
    ]
}

/// Effective section order: selection → config → built-in.
pub fn resolve_section_order(
    overrides: &PresentationOverrides,
    prefs: &PresentationConfig,
) -> Vec<String> {
    if let Some(o) = &overrides.section_order {
        if !o.is_empty() {
            return o.clone();
        }
    }
    if !prefs.section_order.is_empty() {
        return prefs.section_order.clone();
    }
    default_section_order()
}

pub fn resolve_show_project_type(
    overrides: &PresentationOverrides,
    prefs: &PresentationConfig,
) -> bool {
    overrides
        .labels
        .show_project_type
        .unwrap_or(prefs.show_project_type)
}

pub fn resolve_text<'a>(
    overrides: &'a PresentationOverrides,
    id: &str,
    library_text: &'a str,
) -> &'a str {
    overrides
        .text
        .get(id)
        .map(|s| s.as_str())
        .unwrap_or(library_text)
}

pub fn is_hidden(overrides: &PresentationOverrides, id: &str) -> bool {
    overrides.hidden.iter().any(|h| h == id)
}

/// Resume skill row heading for a skill id (legacy five categories).
pub fn skill_heading(skill: &Skill, overrides: &PresentationOverrides) -> String {
    if let Some(c) = overrides.skill_categories.get(&skill.id) {
        if SKILL_HEADINGS.iter().any(|h| *h == c.as_str()) {
            return c.clone();
        }
    }
    default_skill_heading(&skill.id, skill.category.as_deref(), &skill.skill_kind)
}

pub fn default_skill_heading(skill_id: &str, category: Option<&str>, skill_kind: &str) -> String {
    let id = skill_id.to_lowercase();

    if id.contains("/languages/")
        || id == "skills/python"
        || id == "skills/languages"
        || id.ends_with("/powershell")
            && id.contains("languages")
    {
        return "Languages".into();
    }
    if id.contains("markup-and-formats") {
        return "Languages".into();
    }
    if id.starts_with("skills/") {
        if id.contains("/devops/") {
            return "Tools".into();
        }
        // ai-ml, leadership, soft-skills, etc. → Other (legacy)
        return "Other".into();
    }

    if id.contains("frameworks-libraries")
        || id.contains("/frameworks/")
        || id.contains("/libraries/")
    {
        return "Libraries".into();
    }
    if id.contains("/platforms/") || id.contains("/databases/") {
        return "Platforms".into();
    }
    if id.contains("/analytics/") {
        if ["pandas", "numpy", "matplotlib", "scipy"]
            .iter()
            .any(|l| id.contains(l))
        {
            return "Libraries".into();
        }
        return "Tools".into();
    }
    if id.contains("/developer-tools/") {
        return "Tools".into();
    }
    if id.contains("/runtimes-engines/") {
        return "Tools".into();
    }
    if id.starts_with("tools/") {
        return "Tools".into();
    }

    // Fall back to stored category / kind without inventing AI/ML rows.
    let raw = category.unwrap_or("").to_lowercase();
    if raw.contains("language") {
        return "Languages".into();
    }
    if raw.contains("librar") || raw.contains("framework") {
        return "Libraries".into();
    }
    if raw.contains("platform") || raw.contains("database") {
        return "Platforms".into();
    }
    if raw.contains("tool") || raw.contains("devops") || raw.contains("developer") {
        return "Tools".into();
    }
    if skill_kind == "tool" {
        return "Tools".into();
    }
    "Other".into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ml_skill_maps_to_other() {
        assert_eq!(
            default_skill_heading("skills/ai-ml/machine-learning", Some("ai-ml"), "skill"),
            "Other"
        );
    }

    #[test]
    fn python_is_languages() {
        assert_eq!(
            default_skill_heading("skills/languages/python", Some("languages"), "skill"),
            "Languages"
        );
    }

    #[test]
    fn github_actions_is_platforms() {
        assert_eq!(
            default_skill_heading(
                "tools/platforms/github-actions",
                Some("platforms"),
                "tool"
            ),
            "Platforms"
        );
    }
}
