//! Configurable resume validation rules — Phase 6.3.

use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::db::Db;
use crate::error::Result;
use crate::models::{LibrarySettings, RulesSettings, Selection, Skill, SkillLinkMode};
use crate::presentation::resolve_skill_heading;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ValidationIssue {
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ValidateResult {
    pub ok: bool,
    pub selection_id: String,
    pub enforced: bool,
    pub errors: Vec<ValidationIssue>,
    pub warnings: Vec<ValidationIssue>,
}

pub fn parse_course_number(code: &str) -> Option<u32> {
    let mut digits = String::new();
    for ch in code.chars() {
        if ch.is_ascii_digit() {
            digits.push(ch);
        } else if !digits.is_empty() {
            break;
        }
    }
    if digits.is_empty() {
        None
    } else {
        digits.parse::<u32>().ok()
    }
}

/// Normalize a skill name into canonical lowercase tokens, preserving `c++`/`c#`/`f#`
/// and mapping aliases on both full phrases and individual tokens.
pub fn normalize_skill_tokens(name: &str, aliases: &BTreeMap<String, String>) -> Vec<String> {
    let lower = name.trim().to_lowercase();
    let canonical_whole = aliases.get(&lower).cloned().unwrap_or(lower);
    let mut tokens = Vec::new();
    let mut cur = String::new();
    for ch in canonical_whole.chars() {
        if ch.is_ascii_alphanumeric() || ch == '+' || ch == '#' || (ch == '.' && !cur.is_empty()) {
            cur.push(ch);
        } else if !cur.is_empty() {
            let trimmed = cur.trim_matches('.');
            if !trimmed.is_empty() {
                let mapped = aliases
                    .get(trimmed)
                    .cloned()
                    .unwrap_or_else(|| trimmed.to_string());
                tokens.push(mapped);
            }
            cur.clear();
        }
    }
    if !cur.is_empty() {
        let trimmed = cur.trim_matches('.');
        if !trimmed.is_empty() {
            let mapped = aliases
                .get(trimmed)
                .cloned()
                .unwrap_or_else(|| trimmed.to_string());
            tokens.push(mapped);
        }
    }
    tokens
}

fn is_token_subset(shorter: &[String], longer: &[String]) -> bool {
    if shorter.is_empty() || shorter.len() >= longer.len() || longer.len() < 2 {
        return false;
    }
    shorter.iter().all(|tok| longer.contains(tok))
}

pub fn skills_conflict(a: &Skill, b: &Skill, aliases: &BTreeMap<String, String>) -> bool {
    let ta = normalize_skill_tokens(&a.name, aliases);
    let tb = normalize_skill_tokens(&b.name, aliases);
    if ta.is_empty() || tb.is_empty() {
        return false;
    }
    if ta == tb {
        return true;
    }
    is_token_subset(&ta, &tb) || is_token_subset(&tb, &ta)
}

pub fn validate_selection(db: &Db, selection_id: &str, strict: bool) -> Result<ValidateResult> {
    let sel = db.get_selection(selection_id)?;
    let settings = db.get_settings()?;
    validate_selection_record(db, &sel, &settings, strict)
}

pub fn validate_selection_record(
    db: &Db,
    sel: &Selection,
    settings: &LibrarySettings,
    strict: bool,
) -> Result<ValidateResult> {
    let rules: &RulesSettings = &settings.rules;
    let hidden: HashSet<&str> = sel.presentation.hidden.iter().map(String::as_str).collect();
    let mut issues: Vec<ValidationIssue> = Vec::new();

    // Active skills (included and not hidden)
    let mut active_skills: Vec<Skill> = Vec::new();
    for sid in &sel.included.skills {
        if hidden.contains(sid.as_str()) {
            continue;
        }
        if let Ok(skill) = db.get_skill(sid) {
            if !skill.exclude {
                active_skills.push(skill);
            }
        }
    }

    // Rule 1: skill_link_mode
    if rules.skill_link_mode != SkillLinkMode::Off && !active_skills.is_empty() {
        let allowed_targets = match rules.skill_link_mode {
            SkillLinkMode::Off => HashSet::new(),
            SkillLinkMode::Library => non_excluded_evidence_ids(db)?,
            SkillLinkMode::Selection => active_selection_entity_ids(sel, &hidden),
        };
        let links = db.list_entity_links(None)?;
        for skill in &active_skills {
            let linked = links.iter().any(|l| {
                (l.from_id == skill.id && allowed_targets.contains(&l.to_id))
                    || (l.to_id == skill.id && allowed_targets.contains(&l.from_id))
            });
            if !linked {
                let mode_str = match rules.skill_link_mode {
                    SkillLinkMode::Library => "library",
                    SkillLinkMode::Selection => "selection",
                    SkillLinkMode::Off => "off",
                };
                issues.push(ValidationIssue {
                    code: "unlinked_skill".into(),
                    message: format!(
                        "Skill '{}' has no entity_link to an eligible {} evidence item",
                        skill.name, mode_str
                    ),
                    target: Some(skill.id.clone()),
                });
            }
        }
    }

    // Rule 2: max_skills_per_heading
    if let Some(max) = rules.max_skills_per_heading {
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for skill in &active_skills {
            let heading = resolve_skill_heading(skill, &sel.presentation, &settings.presentation);
            *counts.entry(heading).or_insert(0) += 1;
        }
        for (heading, count) in counts {
            if count > max {
                issues.push(ValidationIssue {
                    code: "max_skills_per_heading".into(),
                    message: format!("Heading '{heading}' has {count} skills (limit is {max})"),
                    target: Some(heading),
                });
            }
        }
    }

    // Rule 3: detect_duplicate_skills
    if rules.detect_duplicate_skills && active_skills.len() > 1 {
        for i in 0..active_skills.len() {
            for j in (i + 1)..active_skills.len() {
                if skills_conflict(
                    &active_skills[i],
                    &active_skills[j],
                    &settings.scoring.aliases,
                ) {
                    issues.push(ValidationIssue {
                        code: "duplicate_skill".into(),
                        message: format!(
                            "Skills '{}' ({}) and '{}' ({}) overlap or duplicate each other",
                            active_skills[i].name,
                            active_skills[i].id,
                            active_skills[j].name,
                            active_skills[j].id
                        ),
                        target: Some(active_skills[j].id.clone()),
                    });
                }
            }
        }
    }

    // Rule 4: min_course_number
    if let Some(min_num) = rules.min_course_number {
        let pinned_entities: HashSet<&str> = sel
            .presentation
            .pinned_entities
            .iter()
            .map(String::as_str)
            .collect();
        for eid in &sel.included.entities {
            if hidden.contains(eid.as_str()) || pinned_entities.contains(eid.as_str()) {
                continue;
            }
            if !(eid.starts_with("classes/") || eid.starts_with("class/")) {
                continue;
            }
            if let Ok(cls) = db.get_class(eid) {
                if let Some(num) = parse_course_number(&cls.code) {
                    if num < min_num {
                        issues.push(ValidationIssue {
                            code: "min_course_number".into(),
                            message: format!(
                                "Class '{}' ({}) has course number {num} below minimum {min_num}",
                                cls.name, cls.code
                            ),
                            target: Some(cls.id),
                        });
                    }
                }
            }
        }
    }

    let enforced = strict || rules.enforce_rules;
    let (errors, warnings) = if enforced {
        (issues, Vec::new())
    } else {
        (Vec::new(), issues)
    };
    let ok = errors.is_empty();

    Ok(ValidateResult {
        ok,
        selection_id: sel.id.clone(),
        enforced,
        errors,
        warnings,
    })
}

pub fn non_excluded_evidence_ids(db: &Db) -> Result<HashSet<String>> {
    let mut ids = HashSet::new();
    for e in db.list_experience()? {
        if !e.exclude {
            ids.insert(e.id);
        }
    }
    for p in db.list_projects()? {
        if !p.exclude {
            ids.insert(p.id);
        }
    }
    for cls in db.list_classes()? {
        if !cls.exclude {
            ids.insert(cls.id);
        }
    }
    for ed in db.list_education()? {
        if !ed.exclude {
            ids.insert(ed.id);
        }
    }
    for pub_row in db.list_publications()? {
        if !pub_row.exclude {
            ids.insert(pub_row.id);
        }
    }
    Ok(ids)
}

fn active_selection_entity_ids(sel: &Selection, hidden: &HashSet<&str>) -> HashSet<String> {
    let mut ids: HashSet<String> = sel
        .included
        .entities
        .iter()
        .filter(|id| !hidden.contains(id.as_str()))
        .cloned()
        .collect();
    for bref in &sel.included.bullets {
        if hidden.contains(bref.as_str()) {
            continue;
        }
        if let Some(eid) = bref.split(':').next() {
            if !hidden.contains(eid) {
                ids.insert(eid.to_string());
            }
        }
    }
    ids
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Class, EntityLink, Experience, Included, Job, PresentationOverrides};

    fn base_skill(id: &str, name: &str, category: Option<&str>) -> Skill {
        Skill {
            id: id.into(),
            name: name.into(),
            category: category.map(str::to_string),
            skill_kind: "skill".into(),
            years: None,
            started: None,
            notes: None,
            keywords: vec![],
            tags: vec![],
            exclude: false,
            exclude_from_portfolio: None,
            sort_hint: 0,
            created_at: String::new(),
            updated_at: String::new(),
        }
    }

    #[test]
    fn duplicate_skill_detection_handles_containment_and_c_variants() {
        let mut aliases = BTreeMap::new();
        aliases.insert("postgres".into(), "postgresql".into());

        let linux = base_skill("skills/linux", "Linux", None);
        let linux_admin = base_skill("skills/linux-admin", "Linux System Administration", None);
        assert!(skills_conflict(&linux, &linux_admin, &aliases));

        let c = base_skill("skills/c", "C", None);
        let cpp = base_skill("skills/cpp", "C++", None);
        let csharp = base_skill("skills/csharp", "C#", None);
        assert!(!skills_conflict(&c, &cpp, &aliases));
        assert!(!skills_conflict(&c, &csharp, &aliases));
        assert!(!skills_conflict(&cpp, &csharp, &aliases));

        let pg = base_skill("skills/pg", "Postgres", None);
        let postgres = base_skill("skills/postgresql", "PostgreSQL", None);
        assert!(skills_conflict(&pg, &postgres, &aliases));
    }

    #[test]
    fn validate_checks_all_rules_and_respects_pinned_classes() {
        let db = Db::open_in_memory().unwrap();
        let mut settings = LibrarySettings::preset("tech-starter").unwrap();
        settings.rules = RulesSettings {
            skill_link_mode: SkillLinkMode::Selection,
            max_skills_per_heading: Some(1),
            detect_duplicate_skills: true,
            min_course_number: Some(3000),
            enforce_rules: true,
        };
        db.upsert_settings(&settings).unwrap();

        db.upsert_experience(Experience {
            id: "experience/work".into(),
            title: "SWE".into(),
            organization: "Acme".into(),
            location: None,
            start_date: None,
            end_date: None,
            employment_type: None,
            notes: None,
            keywords: vec![],
            tags: vec![],
            exclude: false,
            exclude_from_portfolio: None,
            sort_hint: 0,
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_skill(base_skill("skills/linux", "Linux", Some("platforms")))
            .unwrap();
        db.upsert_skill(base_skill(
            "skills/linux-admin",
            "Linux System Administration",
            Some("platforms"),
        ))
        .unwrap();
        db.upsert_entity_link(EntityLink {
            from_id: "experience/work".into(),
            to_id: "skills/linux".into(),
            rel: "skills".into(),
        })
        .unwrap();
        db.upsert_class(Class {
            id: "classes/cs1420".into(),
            code: "CS 1420".into(),
            name: "Intro Programming".into(),
            semester: None,
            institution: None,
            notes: None,
            keywords: vec![],
            tags: vec![],
            exclude: false,
            exclude_from_portfolio: None,
            sort_hint: 0,
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_job(Job {
            id: "job/test".into(),
            title: None,
            company: None,
            source_url: None,
            jd_text: String::new(),
            mode: "job".into(),
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_selection(Selection {
            id: "selection/test".into(),
            job_id: "job/test".into(),
            label: None,
            page_target: 1.0,
            included: Included {
                section_order: vec![],
                entities: vec!["experience/work".into(), "classes/cs1420".into()],
                bullets: vec![],
                skills: vec!["skills/linux".into(), "skills/linux-admin".into()],
            },
            score_snapshot: None,
            presentation: PresentationOverrides::default(),
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();

        let res = validate_selection(&db, "selection/test", false).unwrap();
        assert!(!res.ok);
        let codes: Vec<&str> = res.errors.iter().map(|e| e.code.as_str()).collect();
        assert!(codes.contains(&"unlinked_skill"));
        assert!(codes.contains(&"max_skills_per_heading"));
        assert!(codes.contains(&"duplicate_skill"));
        assert!(codes.contains(&"min_course_number"));

        // Pinning the class exempts it from min_course_number
        let mut sel = db.get_selection("selection/test").unwrap();
        sel.presentation
            .pinned_entities
            .push("classes/cs1420".into());
        db.upsert_selection(sel).unwrap();
        let res2 = validate_selection(&db, "selection/test", false).unwrap();
        assert!(!res2.errors.iter().any(|e| e.code == "min_course_number"));
    }
}
