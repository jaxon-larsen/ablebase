//! Resume presentation defaults, section titles, and skill-heading resolution.
//! Resolve order: selection override → library settings → built-in defaults → library text.

use crate::models::{
    Density, PaperSize, PresentationOverrides, PresentationSettings, Skill, KNOWN_SECTIONS,
};

/// Flat heading for brand-new libraries (`PresentationSettings::default()`).
pub const DEFAULT_SKILL_HEADINGS: &[&str] = &["Skills"];

/// Pre-v2 implicit tech headings; materialized by the settings migration and the
/// `tech-starter` preset, and used as a fallback when a configured list is empty.
pub const SKILL_HEADINGS: &[&str] = &["Languages", "Libraries", "Tools", "Platforms", "Other"];

pub fn layout_budget_scale(density: Density, paper_size: PaperSize) -> f32 {
    let density_factor = match density {
        Density::Compact => 1.15,
        Density::Standard => 1.0,
        Density::Spacious => 0.85,
    };
    let paper_factor = match paper_size {
        PaperSize::UsLetter => 1.0,
        PaperSize::A4 => 1.03,
    };
    density_factor * paper_factor
}

/// Skill limits belong to the configuration, independently of page count.
pub fn skill_section_bounds_from_prefs(
    prefs: &PresentationSettings,
    _page_target: f32,
) -> (usize, Option<usize>) {
    (prefs.min_skills, prefs.max_skills)
}

pub fn default_section_order() -> Vec<String> {
    KNOWN_SECTIONS.iter().map(|s| (*s).to_string()).collect()
}

pub fn default_section_title(section: &str) -> &'static str {
    match section {
        "education" => "Education",
        "skills" => "Technical Skills",
        "experience" => "Work Experience",
        "projects" => "Selected Projects",
        "publications" => "Publications",
        "classes" => "Relevant Coursework",
        "certifications" => "Certifications",
        "awards" => "Awards",
        _ => "Section",
    }
}

pub fn resolve_section_title(section: &str, prefs: &PresentationSettings) -> String {
    if let Some(custom) = prefs.section_titles.get(section) {
        let trimmed = custom.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    default_section_title(section).to_string()
}

/// Effective section order: selection → library settings → built-in.
pub fn resolve_section_order(
    overrides: &PresentationOverrides,
    prefs: &PresentationSettings,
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
    prefs: &PresentationSettings,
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

/// Per-resume field override (`presentation.fields["{entity_id}/{field}"]`), falling back to
/// the library value. An override of `""` blanks the field for this resume.
pub fn resolve_field<'a>(
    overrides: &'a PresentationOverrides,
    entity_id: &str,
    field: &str,
    library_value: Option<&'a str>,
) -> Option<&'a str> {
    match overrides.fields.get(&format!("{entity_id}/{field}")) {
        Some(v) => Some(v.as_str()),
        None => library_value,
    }
}

/// Shared by the one-field edit command and the Desktop draft form.
pub fn set_education_override(
    p: &mut PresentationOverrides,
    key: &str,
    value: Option<&str>,
) -> crate::Result<()> {
    let Some((id, field)) = key
        .rsplit_once('/')
        .filter(|(id, _)| crate::EntityKind::Education.id_matches(id))
    else {
        return Err(crate::Error::InvalidParams(format!(
            "expected education/<id>/<field>, got {key}"
        )));
    };
    if !matches!(
        field,
        "institution" | "location" | "degree" | "minor" | "gpa" | "graduation" | "status"
    ) || id.ends_with('/')
    {
        return Err(crate::Error::InvalidParams(format!(
            "unsupported education field: {key}"
        )));
    }
    if let Some(value) = value {
        if field == "institution" && value.trim().is_empty() {
            return Err(crate::Error::InvalidParams(
                "institution cannot be blank".into(),
            ));
        }
        p.fields.insert(key.into(), value.trim().into());
    } else {
        p.fields.remove(key);
    }
    Ok(())
}

pub fn is_hidden(overrides: &PresentationOverrides, id: &str) -> bool {
    overrides.hidden.iter().any(|h| h == id)
}

/// Stable-sort `items` so ids listed in `order` come first, in that order; unlisted items
/// keep their existing relative order after them.
pub fn apply_manual_order<T>(items: &mut [T], order: &[String], id: impl Fn(&T) -> &str) {
    if order.is_empty() {
        return;
    }
    items.sort_by_key(|item| {
        order
            .iter()
            .position(|o| o == id(item))
            .unwrap_or(order.len())
    });
}

/// Resume skill row heading for a skill.
/// Precedence:
/// 1. Per-selection override (`overrides.skill_categories`)
/// 2. Per-skill DB override (`prefs.skill_heading_overrides`)
/// 3. Configured `prefs.category_map` (case-insensitive key)
/// 4. Case-insensitive exact match of `skill.category` against `prefs.skill_headings`
/// 5. Generic category/kind hints mapped onto configured `prefs.skill_headings`
/// 6. `"Other"` (if configured) or the last configured heading
pub fn resolve_skill_heading(
    skill: &Skill,
    overrides: &PresentationOverrides,
    prefs: &PresentationSettings,
) -> String {
    let headings: Vec<&str> = if prefs.skill_headings.is_empty() {
        SKILL_HEADINGS.to_vec()
    } else {
        prefs.skill_headings.iter().map(String::as_str).collect()
    };

    if let Some(c) = overrides.skill_categories.get(&skill.id) {
        let trimmed = c.trim();
        if !trimmed.is_empty() && headings.contains(&trimmed) {
            return trimmed.to_string();
        }
    }

    if let Some(c) = prefs.skill_heading_overrides.get(&skill.id) {
        let trimmed = c.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }

    if let Some(cat) = skill
        .category
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let low = cat.to_lowercase();
        if let Some(mapped) = prefs.category_map.get(&low) {
            let trimmed = mapped.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }

        if let Some(exact) = headings.iter().find(|h| h.eq_ignore_ascii_case(cat)) {
            return (*exact).to_string();
        }

        if low.contains("language") {
            if let Some(h) = find_heading(&headings, &["languages", "language"]) {
                return h;
            }
        }
        if low.contains("librar") || low.contains("framework") {
            if let Some(h) = find_heading(
                &headings,
                &["libraries", "frameworks & libraries", "frameworks"],
            ) {
                return h;
            }
        }
        if low.contains("platform") || low.contains("database") {
            if let Some(h) = find_heading(&headings, &["platforms", "platform"]) {
                return h;
            }
        }
        if low.contains("tool") || low.contains("developer") {
            if let Some(h) = find_heading(&headings, &["tools", "tool"]) {
                return h;
            }
        }
    }

    if skill.skill_kind.eq_ignore_ascii_case("tool") {
        if let Some(h) = find_heading(&headings, &["tools", "tool"]) {
            return h;
        }
    }

    if let Some(other) = find_heading(&headings, &["other"]) {
        return other;
    }

    headings.last().copied().unwrap_or("Other").to_string()
}

fn find_heading(headings: &[&str], candidates: &[&str]) -> Option<String> {
    for c in candidates {
        if let Some(found) = headings.iter().find(|h| h.eq_ignore_ascii_case(c)) {
            return Some((*found).to_string());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::LibrarySettings;

    fn sample_skill(id: &str, category: Option<&str>, skill_kind: &str) -> Skill {
        Skill {
            id: id.into(),
            name: "Sample".into(),
            category: category.map(str::to_string),
            skill_kind: skill_kind.into(),
            years: None,
            started: None,
            notes: None,
            keywords: vec![],
            tags: vec![],
            aliases: vec![],
            case_sensitive: false,
            needs_context: vec![],
            exclude: false,
            exclude_from_portfolio: None,
            sort_hint: 0,
            created_at: String::new(),
            updated_at: String::new(),
        }
    }

    #[test]
    fn neutral_does_not_sniff_slugs() {
        let prefs = PresentationSettings::default();
        let overrides = PresentationOverrides::default();
        let ml = sample_skill("skills/ai-ml/machine-learning", Some("ai-ml"), "skill");
        assert_eq!(resolve_skill_heading(&ml, &overrides, &prefs), "Skills");

        // New libraries use a single flat heading: no slug/kind sniffing into tech headings.
        let pandas = sample_skill("tools/analytics/pandas", Some("analytics"), "tool");
        assert_eq!(resolve_skill_heading(&pandas, &overrides, &prefs), "Skills");
        assert_eq!(prefs.skill_headings, vec!["Skills".to_string()]);

        // The tech-starter preset keeps the five classic headings and tool sniffing.
        let tech = LibrarySettings::preset("tech-starter")
            .unwrap()
            .presentation;
        assert_eq!(resolve_skill_heading(&ml, &overrides, &tech), "Other");
        assert_eq!(resolve_skill_heading(&pandas, &overrides, &tech), "Tools");
    }

    #[test]
    fn category_map_and_overrides_apply_in_precedence_order() {
        let mut settings = LibrarySettings::preset("tech-starter").unwrap();
        settings
            .presentation
            .skill_heading_overrides
            .insert("tools/analytics/pandas".into(), "Libraries".into());

        let pandas = sample_skill("tools/analytics/pandas", Some("analytics"), "tool");
        assert_eq!(
            resolve_skill_heading(
                &pandas,
                &PresentationOverrides::default(),
                &settings.presentation
            ),
            "Libraries"
        );

        let mut sel_overrides = PresentationOverrides::default();
        sel_overrides
            .skill_categories
            .insert("tools/analytics/pandas".into(), "Platforms".into());
        assert_eq!(
            resolve_skill_heading(&pandas, &sel_overrides, &settings.presentation),
            "Platforms"
        );

        let dbt = sample_skill("tools/analytics/dbt", Some("analytics"), "tool");
        assert_eq!(
            resolve_skill_heading(
                &dbt,
                &PresentationOverrides::default(),
                &settings.presentation
            ),
            "Tools"
        );
    }

    #[test]
    fn neutral_matches_custom_skill_headings_case_insensitively() {
        let prefs = PresentationSettings {
            skill_headings: vec!["Clinical".into(), "Software".into(), "Other".into()],
            ..PresentationSettings::default()
        };
        let ehr = sample_skill("skills/epic-ehr", Some("clinical"), "skill");
        assert_eq!(
            resolve_skill_heading(&ehr, &PresentationOverrides::default(), &prefs),
            "Clinical"
        );
    }

    #[test]
    fn resolves_custom_section_titles() {
        let mut prefs = PresentationSettings::default();
        assert_eq!(
            resolve_section_title("experience", &prefs),
            "Work Experience"
        );
        prefs
            .section_titles
            .insert("experience".into(), "Clinical Experience".into());
        assert_eq!(
            resolve_section_title("experience", &prefs),
            "Clinical Experience"
        );
    }
}
