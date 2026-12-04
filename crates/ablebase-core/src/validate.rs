//! Configurable resume validation rules — Phase 6.3.
//!
//! [`RuleContext`] is the shared seam for validate / pack / fit: load once from
//! library settings + presentation overrides, then ask "can I add this?" or
//! validate a full selection.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::db::Db;
use crate::error::{Error, Result};
use crate::models::{
    EntityKind, LibrarySettings, PresentationOverrides, PresentationSettings, RulesSettings,
    Selection, Skill,
};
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
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub skill_heading_counts: BTreeMap<String, usize>,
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
    let lower = fold_name(name);
    let canonical_whole = aliases.get(&lower).cloned().unwrap_or(lower);
    let mut tokens = Vec::new();
    let mut cur = String::new();
    for ch in canonical_whole.chars() {
        if ch.is_alphanumeric() || ch == '+' || ch == '#' || (ch == '.' && !cur.is_empty()) {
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

/// Common Cyrillic / Greek letters that render like a Latin letter (already lowercased).
fn latin_lookalike(c: char) -> char {
    match c {
        // Cyrillic
        'а' => 'a',
        'е' => 'e',
        'о' => 'o',
        'р' => 'p',
        'с' => 'c',
        'у' => 'y',
        'х' => 'x',
        'і' => 'i',
        'ј' => 'j',
        'ѕ' => 's',
        'һ' => 'h',
        'ԁ' => 'd',
        // Greek
        'α' => 'a',
        'ο' => 'o',
        'ρ' => 'p',
        'ι' => 'i',
        'κ' => 'k',
        'ν' => 'v',
        'τ' => 't',
        'υ' => 'u',
        'χ' => 'x',
        // Latin
        'ı' => 'i',
        other => other,
    }
}

/// Fold a display name for duplicate detection: Unicode compatibility normalization (full-width
/// forms, ligatures, …), case folding, combining-mark removal, and Latin lookalike mapping.
pub fn fold_name(name: &str) -> String {
    use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};
    name.trim()
        .nfkd()
        .filter(|c| !is_combining_mark(*c))
        .flat_map(char::to_lowercase)
        .map(latin_lookalike)
        .collect()
}

/// Which configured cloud family (if any) this skill is an *indirect* member of.
/// Root skills whose name equals a cloud id (e.g. "AWS") are not under the umbrella.
pub fn skill_umbrella<'a>(skill: &Skill, clouds: &'a [String]) -> Option<&'a str> {
    let name = skill.name.trim().to_lowercase();
    let has_kw = |needle: &str| {
        skill
            .keywords
            .iter()
            .any(|k| k.trim().eq_ignore_ascii_case(needle))
    };
    for cloud in clouds {
        let key = cloud.trim();
        if key.is_empty() {
            continue;
        }
        let key_l = key.to_lowercase();
        let matches = match key_l.as_str() {
            "aws" => {
                name != "aws"
                    && (name.starts_with("aws ") || name.starts_with("amazon ") || has_kw("aws"))
            }
            "azure" => {
                name != "azure"
                    && (name.starts_with("azure ")
                        || name.starts_with("microsoft azure ")
                        || has_kw("azure"))
            }
            "gcp" => {
                name != "gcp"
                    && name != "google cloud"
                    && (name.starts_with("gcp ")
                        || name.starts_with("google cloud ")
                        || has_kw("gcp")
                        || has_kw("google cloud"))
            }
            other => {
                name != other && (name.starts_with(&format!("{other} ")) || has_kw(other))
            }
        };
        if matches {
            return Some(cloud.as_str());
        }
    }
    None
}

fn skill_umbrella_if_indirect<'a>(
    skill: &Skill,
    matched_terms: &[String],
    aliases: &BTreeMap<String, String>,
    clouds: &'a [String],
) -> Option<&'a str> {
    let umbrella = skill_umbrella(skill, clouds)?;
    let lower = skill.name.trim().to_lowercase();
    let canonical = aliases.get(&lower).cloned().unwrap_or(lower);
    if matched_terms.iter().any(|t| t == &canonical) {
        return None;
    }
    Some(umbrella)
}

fn skill_matches_group_member(
    skill: &Skill,
    member: &str,
    aliases: &BTreeMap<String, String>,
) -> bool {
    let name_tokens = normalize_skill_tokens(&skill.name, aliases);
    let member_tokens = normalize_skill_tokens(member, aliases);
    !name_tokens.is_empty() && name_tokens == member_tokens
}

pub fn skills_conflict_with_groups(
    a: &Skill,
    b: &Skill,
    aliases: &BTreeMap<String, String>,
    groups: &[Vec<String>],
) -> bool {
    if skills_conflict(a, b, aliases) {
        return true;
    }
    for group in groups {
        let hit_a = group
            .iter()
            .any(|m| skill_matches_group_member(a, m, aliases));
        let hit_b = group
            .iter()
            .any(|m| skill_matches_group_member(b, m, aliases));
        if hit_a && hit_b {
            return true;
        }
    }
    false
}

/// Two skills conflict when their normalized token lists are equal (case, Unicode lookalikes,
/// punctuation, and configured aliases folded away). Token *subsets* do not conflict:
/// "AWS" vs "AWS Amplify" and "React" vs "React Native" are distinct skills. Use
/// `rules.duplicate_skill_groups` for deliberate overlaps (see [`skills_conflict_with_groups`]).
pub fn skills_conflict(a: &Skill, b: &Skill, aliases: &BTreeMap<String, String>) -> bool {
    let ta = normalize_skill_tokens(&a.name, aliases);
    let tb = normalize_skill_tokens(&b.name, aliases);
    !ta.is_empty() && ta == tb
}

pub fn effective_rules(
    settings: &LibrarySettings,
    presentation: &PresentationOverrides,
) -> RulesSettings {
    // Evidence / duplicates / course floor / heading caps (when set) / umbrella cap (when clouds
    // are configured) always gate pack/fit. `presentation.enforce_rules` only decides whether
    // validate issues are errors (`require_ok` fails) or advisory warnings.
    let mut rules = settings.rules.clone();
    if let Some(enforce) = presentation.enforce_rules {
        rules.enforce_rules = enforce;
    }
    rules
}

/// Shared rule evaluation context for pack, fit, and validate.
#[derive(Debug, Clone, Default)]
pub struct RuleContext {
    pub rules: RulesSettings,
    pub aliases: BTreeMap<String, String>,
    pub presentation_prefs: PresentationSettings,
    pub skill_headings: BTreeMap<String, String>,
    pub skill_details: HashMap<String, Skill>,
    pub skill_links: HashMap<String, HashSet<String>>,
    pub library_evidence_ids: HashSet<String>,
    pub course_numbers: BTreeMap<String, u32>,
}

/// Outcome of a prospective skill add during packing / fit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkillGate {
    Allow,
    Reject(&'static str),
}

impl RuleContext {
    /// Library rules for pack/fit gates; `presentation.enforce_rules` toggles heading caps + strictness.
    pub fn load(
        db: &Db,
        settings: &LibrarySettings,
        presentation: &PresentationOverrides,
    ) -> Result<Self> {
        Self::load_with_rules(
            db,
            settings,
            presentation,
            effective_rules(settings, presentation),
        )
    }

    /// Explicit rule set.
    pub fn load_with_rules(
        db: &Db,
        settings: &LibrarySettings,
        presentation: &PresentationOverrides,
        rules: RulesSettings,
    ) -> Result<Self> {
        let mut skill_headings = BTreeMap::new();
        let mut skill_details = HashMap::new();
        for skill in db.list_skills()? {
            let heading = resolve_skill_heading(&skill, presentation, &settings.presentation);
            skill_headings.insert(skill.id.clone(), heading);
            skill_details.insert(skill.id.clone(), skill);
        }
        let mut skill_links: HashMap<String, HashSet<String>> = HashMap::new();
        if rules.evidence_required() {
            for link in db.list_entity_links(None)? {
                if skill_details.contains_key(&link.from_id) {
                    skill_links
                        .entry(link.from_id.clone())
                        .or_default()
                        .insert(link.to_id.clone());
                }
                if skill_details.contains_key(&link.to_id) {
                    skill_links
                        .entry(link.to_id)
                        .or_default()
                        .insert(link.from_id);
                }
            }
        }
        let library_evidence_ids = if rules.evidence_required() {
            non_excluded_evidence_ids(db)?
        } else {
            HashSet::new()
        };
        let mut course_numbers = BTreeMap::new();
        for cls in db.list_classes()? {
            if let Some(num) = parse_course_number(&cls.code) {
                course_numbers.insert(cls.id, num);
            }
        }
        Ok(Self {
            rules,
            aliases: settings.scoring.aliases.clone(),
            presentation_prefs: settings.presentation.clone(),
            skill_headings,
            skill_details,
            skill_links,
            library_evidence_ids,
            course_numbers,
        })
    }

    pub fn skill_is_linked(&self, skill_id: &str, allowed_targets: &HashSet<String>) -> bool {
        self.skill_links
            .get(skill_id)
            .is_some_and(|targets| targets.iter().any(|t| allowed_targets.contains(t)))
    }

    /// Gate a skill add during pack/fit. Pinned skills always allow.
    #[allow(clippy::too_many_arguments)]
    pub fn gate_skill(
        &self,
        skill_id: &str,
        included: &[&Skill],
        heading_count: usize,
        matched_terms: &[String],
        pinned: bool,
    ) -> SkillGate {
        if pinned {
            return SkillGate::Allow;
        }
        if self.rules.evidence_required()
            && !self.skill_is_linked(skill_id, &self.library_evidence_ids)
        {
            return SkillGate::Reject("rule_unlinked_skill");
        }
        if self.rules.detect_duplicate_skills {
            if let Some(cand) = self.skill_details.get(skill_id) {
                if included.iter().any(|existing| {
                    skills_conflict_with_groups(
                        cand,
                        existing,
                        &self.aliases,
                        &self.rules.duplicate_skill_groups,
                    )
                }) {
                    return SkillGate::Reject("rule_duplicate_skill");
                }
            }
        }
        // Evidence, duplicates, course floor, per-heading caps (whenever set), and the umbrella
        // cap (whenever clouds are configured) always gate, including Comprehensive builds.
        // `enforce_rules` only decides whether validate issues are errors.
        if !self.rules.umbrella_clouds.is_empty() {
            if let Some(cand) = self.skill_details.get(skill_id) {
                if let Some(umbrella) = skill_umbrella_if_indirect(
                    cand,
                    matched_terms,
                    &self.aliases,
                    &self.rules.umbrella_clouds,
                ) {
                    let umbrella_count = included
                        .iter()
                        .filter(|existing| {
                            skill_umbrella_if_indirect(
                                existing,
                                matched_terms,
                                &self.aliases,
                                &self.rules.umbrella_clouds,
                            ) == Some(umbrella)
                        })
                        .count();
                    let cap = self.rules.max_umbrella_skills.max(1);
                    if umbrella_count >= cap {
                        return SkillGate::Reject("rule_umbrella_cap");
                    }
                }
            }
        }
        if let Some(max) = self.rules.max_skills_per_heading {
            if heading_count >= max {
                return SkillGate::Reject("rule_max_skills_per_heading");
            }
        }
        SkillGate::Allow
    }

    pub fn is_class_allowed(&self, class_id: &str, pinned: bool) -> bool {
        if pinned {
            return true;
        }
        let Some(min_num) = self.rules.min_course_number else {
            return true;
        };
        match self.course_numbers.get(class_id) {
            Some(&num) => num >= min_num,
            None => true,
        }
    }

    pub fn validate(&self, db: &Db, sel: &Selection, strict: bool) -> Result<ValidateResult> {
        let rules = &self.rules;
        let hidden: HashSet<&str> = sel.presentation.hidden.iter().map(String::as_str).collect();
        let mut issues: Vec<ValidationIssue> = Vec::new();

        let pinned_entities: HashSet<&str> = sel
            .presentation
            .pinned_entities
            .iter()
            .map(String::as_str)
            .collect();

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
        let unpinned_skills: Vec<&Skill> = active_skills
            .iter()
            .filter(|s| !pinned_entities.contains(s.id.as_str()))
            .collect();

        if rules.evidence_required() && !unpinned_skills.is_empty() {
            for skill in &unpinned_skills {
                if !self.skill_is_linked(&skill.id, &self.library_evidence_ids) {
                    issues.push(ValidationIssue {
                        code: "unlinked_skill".into(),
                        message: format!(
                            "Skill '{}' has no entity_link to an eligible library evidence item",
                            skill.name
                        ),
                        target: Some(skill.id.clone()),
                    });
                }
            }
        }

        let mut skill_heading_counts: BTreeMap<String, usize> = BTreeMap::new();
        for skill in &active_skills {
            let heading = resolve_skill_heading(skill, &sel.presentation, &self.presentation_prefs);
            *skill_heading_counts.entry(heading).or_insert(0) += 1;
        }

        // Heading caps always gate pack (whenever set), so validate always reports overflow;
        // enforce_rules / --strict decide whether it is an error or a warning.
        {
            if let Some(max) = rules.max_skills_per_heading {
                let mut counts: BTreeMap<String, usize> = BTreeMap::new();
                for skill in &unpinned_skills {
                    let heading =
                        resolve_skill_heading(skill, &sel.presentation, &self.presentation_prefs);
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
        }

        if rules.detect_duplicate_skills && active_skills.len() > 1 {
            for i in 0..active_skills.len() {
                for j in (i + 1)..active_skills.len() {
                    if pinned_entities.contains(active_skills[i].id.as_str())
                        && pinned_entities.contains(active_skills[j].id.as_str())
                    {
                        continue;
                    }
                    if skills_conflict_with_groups(
                        &active_skills[i],
                        &active_skills[j],
                        &self.aliases,
                        &rules.duplicate_skill_groups,
                    ) {
                        let target_id = if pinned_entities.contains(active_skills[j].id.as_str()) {
                            active_skills[i].id.clone()
                        } else {
                            active_skills[j].id.clone()
                        };
                        issues.push(ValidationIssue {
                            code: "duplicate_skill".into(),
                            message: format!(
                                "Skills '{}' ({}) and '{}' ({}) overlap or duplicate each other",
                                active_skills[i].name,
                                active_skills[i].id,
                                active_skills[j].name,
                                active_skills[j].id
                            ),
                            target: Some(target_id),
                        });
                    }
                }
            }
        }

        if let Some(min_num) = rules.min_course_number {
            for eid in &sel.included.entities {
                if hidden.contains(eid.as_str()) || pinned_entities.contains(eid.as_str()) {
                    continue;
                }
                if !EntityKind::Class.id_matches(eid) {
                    continue;
                }
                if let Some(&num) = self.course_numbers.get(eid) {
                    if num < min_num {
                        let (name, code) = match db.get_class(eid) {
                            Ok(cls) => (cls.name, cls.code),
                            Err(_) => (eid.clone(), String::new()),
                        };
                        issues.push(ValidationIssue {
                            code: "min_course_number".into(),
                            message: format!(
                                "Class '{name}' ({code}) has course number {num} below minimum {min_num}"
                            ),
                            target: Some(eid.clone()),
                        });
                    }
                }
            }
        }

        self.finish_validate(
            sel,
            issues,
            strict || self.rules.enforce_rules,
            skill_heading_counts,
        )
    }

    fn finish_validate(
        &self,
        sel: &Selection,
        issues: Vec<ValidationIssue>,
        enforced: bool,
        skill_heading_counts: BTreeMap<String, usize>,
    ) -> Result<ValidateResult> {
        let (errors, warnings) = if enforced {
            (issues, Vec::new())
        } else {
            (Vec::new(), issues)
        };
        Ok(ValidateResult {
            ok: errors.is_empty(),
            selection_id: sel.id.clone(),
            enforced,
            errors,
            warnings,
            skill_heading_counts,
        })
    }

    /// When `rules.enforce_rules` (strict), fail with a formatted message if any issue exists;
    /// otherwise Ok. Pack/fit gates are applied independently of this check.
    pub fn require_ok(&self, db: &Db, sel: &Selection) -> Result<()> {
        if !self.rules.enforce_rules {
            return Ok(());
        }
        let val = self.validate(db, sel, false)?;
        if val.ok {
            return Ok(());
        }
        let msgs: Vec<&str> = val.errors.iter().map(|e| e.message.as_str()).collect();
        Err(Error::Conflict(format!(
            "resume validation failed: {}",
            msgs.join("; ")
        )))
    }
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
    // Validate always reports library-rule issues; `strict` / enforce_rules only decide whether
    // they are errors (fail) or warnings.
    let ctx = RuleContext::load(db, settings, &sel.presentation)?;
    ctx.validate(db, sel, strict)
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
    for cert in db.list_certifications()? {
        if !cert.exclude {
            ids.insert(cert.id);
        }
    }
    for award in db.list_awards()? {
        if !award.exclude {
            ids.insert(award.id);
        }
    }
    Ok(ids)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{
        Class, EntityLink, Experience, Included, Job, PresentationOverrides, SkillLinkMode,
    };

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
    fn duplicate_skill_detection_ignores_token_subsets_and_handles_c_variants() {
        let mut aliases = BTreeMap::new();
        aliases.insert("postgres".into(), "postgresql".into());

        // Token subsets are distinct skills, not duplicates.
        for (a, b) in [
            ("AWS", "AWS Amplify"),
            ("React", "React Native"),
            ("Linux", "Linux System Administration"),
        ] {
            let sa = base_skill("skills/a", a, None);
            let sb = base_skill("skills/b", b, None);
            assert!(!skills_conflict(&sa, &sb, &aliases), "{a} vs {b}");
            assert!(!skills_conflict(&sb, &sa, &aliases), "{b} vs {a}");
        }
        // ...unless the library says so explicitly.
        let linux = base_skill("skills/linux", "Linux", None);
        let linux_admin = base_skill("skills/linux-admin", "Linux System Administration", None);
        assert!(skills_conflict_with_groups(
            &linux,
            &linux_admin,
            &aliases,
            &[vec!["linux".into(), "linux system administration".into()]]
        ));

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
    fn near_copy_names_conflict_after_normalization() {
        let aliases = BTreeMap::new();
        let rust = base_skill("skills/rust", "Rust", None);
        for copy in [
            "rust",
            "RUST",
            "  Rust  ",
            "\u{FF32}\u{FF55}\u{FF53}\u{FF54}", // full-width Latin
            "R\u{03C5}st",                      // Greek upsilon
            "Ru\u{0455}t",                      // Cyrillic dze
        ] {
            let other = base_skill("skills/copy", copy, None);
            assert!(skills_conflict(&rust, &other, &aliases), "{copy:?}");
        }
        let py = base_skill("skills/py", "Python", None);
        let py_cyr = base_skill("skills/py2", "Pyth\u{043E}n", None); // Cyrillic o
        assert!(skills_conflict(&py, &py_cyr, &aliases));
        let cafe = base_skill("skills/cafe", "Cafe\u{0301}", None);
        let cafe2 = base_skill("skills/cafe2", "Cafe", None);
        assert!(skills_conflict(&cafe, &cafe2, &aliases));
        // Different skills stay distinct.
        assert!(!skills_conflict(&rust, &py, &aliases));
        assert!(!skills_conflict(
            &base_skill("skills/c", "C", None),
            &base_skill("skills/cpp", "C++", None),
            &aliases
        ));
    }

    #[test]
    fn validate_checks_all_rules_and_respects_pinned_classes() {
        let db = Db::open_in_memory().unwrap();
        let mut settings = LibrarySettings::preset("tech-starter").unwrap();
        settings.rules = RulesSettings {
            require_evidence: true,
            max_skills_per_heading: Some(1),
            detect_duplicate_skills: true,
            duplicate_skill_groups: vec![vec![
                "linux".into(),
                "linux system administration".into(),
            ]],
            min_course_number: Some(3000),
            enforce_rules: true,
            ..RulesSettings::default()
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
            confirmed_skills: None,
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

        // Pinning the unlinked skill exempts it from unlinked_skill and max_skills_per_heading;
        // duplicate_skill still flags the remaining unpinned duplicate unless also pinned.
        let mut sel = db.get_selection("selection/test").unwrap();
        sel.presentation
            .pinned_entities
            .push("skills/linux-admin".into());
        db.upsert_selection(sel).unwrap();
        let res3 = validate_selection(&db, "selection/test", false).unwrap();
        assert!(!res3.errors.iter().any(|e| e.code == "unlinked_skill"));
        assert!(!res3
            .errors
            .iter()
            .any(|e| e.code == "max_skills_per_heading"));
        assert_eq!(res3.errors.len(), 1);
        assert_eq!(res3.errors[0].code, "duplicate_skill");
        assert_eq!(res3.errors[0].target.as_deref(), Some("skills/linux"));

        let mut sel = db.get_selection("selection/test").unwrap();
        sel.presentation.pinned_entities.push("skills/linux".into());
        db.upsert_selection(sel).unwrap();
        let res4 = validate_selection(&db, "selection/test", false).unwrap();
        assert!(
            res4.ok,
            "expected all-pinned skills to pass validation: {:?}",
            res4.errors
        );
        assert_eq!(res4.skill_heading_counts.get("Platforms"), Some(&2));
    }

    #[test]
    fn duplicate_groups_and_umbrella_cap_enforce_without_overblocking() {
        let mut aliases = BTreeMap::new();
        aliases.insert("postgres".into(), "postgresql".into());
        let docker = base_skill("tools/docker", "Docker", Some("tools"));
        let container = base_skill("skills/containerization", "Containerization", Some("tools"));
        let pytest = base_skill("tools/pytest", "Pytest", Some("tools"));
        let auto_test = base_skill(
            "skills/automated-testing",
            "Automated Testing",
            Some("tools"),
        );
        // No hardcoded defaults: groups come only from settings (tech-starter seeds these).
        assert!(!skills_conflict_with_groups(
            &docker,
            &container,
            &aliases,
            &[]
        ));
        let seeded = LibrarySettings::preset("tech-starter")
            .unwrap()
            .rules
            .duplicate_skill_groups;
        assert!(skills_conflict_with_groups(
            &docker,
            &container,
            &aliases,
            &seeded
        ));
        assert!(skills_conflict_with_groups(
            &pytest,
            &auto_test,
            &aliases,
            &seeded
        ));

        let mut custom = base_skill("skills/k8s", "Kubernetes", Some("platforms"));
        custom.keywords = vec![];
        let helm = base_skill("tools/helm", "Helm", Some("tools"));
        assert!(skills_conflict_with_groups(
            &custom,
            &helm,
            &aliases,
            &[vec!["kubernetes".into(), "helm".into()]]
        ));

        // Umbrella cap: 3 indirect AWS skills allowed, 4th rejected; direct match bypasses cap.
        // Clouds come from settings/preset (empty in neutral); seed them for this gate test.
        let mut ctx = RuleContext {
            rules: RulesSettings {
                max_skills_per_heading: Some(10),
                enforce_rules: true,
                umbrella_clouds: vec!["aws".into(), "azure".into(), "gcp".into()],
                ..RulesSettings::default()
            },
            ..RuleContext::default()
        };
        let aws_skills: Vec<Skill> = [
            ("tools/s3", "Amazon S3"),
            ("tools/iam", "AWS IAM"),
            ("tools/bedrock", "Amazon Bedrock"),
            ("tools/cognito", "Amazon Cognito"),
        ]
        .into_iter()
        .map(|(id, name)| {
            let mut sk = base_skill(id, name, Some("platforms"));
            sk.keywords = vec!["aws".into()];
            sk
        })
        .collect();
        for sk in &aws_skills {
            ctx.skill_details.insert(sk.id.clone(), sk.clone());
        }
        let matched_only_aws = vec!["aws".to_string()];
        let refs3: Vec<&Skill> = aws_skills[..3].iter().collect();
        assert_eq!(
            ctx.gate_skill(
                "tools/cognito",
                &refs3,
                3,
                &matched_only_aws,
                false
            ),
            SkillGate::Reject("rule_umbrella_cap")
        );
        let matched_direct_cognito = vec!["aws".to_string(), "amazon cognito".to_string()];
        assert_eq!(
            ctx.gate_skill(
                "tools/cognito",
                &refs3,
                3,
                &matched_direct_cognito,
                false
            ),
            SkillGate::Allow
        );

        // The umbrella cap needs only configured clouds: no `max_skills_per_heading`, no
        // `enforce_rules`. Empty clouds (neutral default) disable it.
        ctx.rules.max_skills_per_heading = None;
        ctx.rules.enforce_rules = false;
        assert_eq!(
            ctx.gate_skill("tools/cognito", &refs3, 3, &matched_only_aws, false),
            SkillGate::Reject("rule_umbrella_cap")
        );
        ctx.rules.umbrella_clouds.clear();
        assert_eq!(
            ctx.gate_skill("tools/cognito", &refs3, 3, &matched_only_aws, false),
            SkillGate::Allow
        );
    }

    #[test]
    fn heading_cap_gates_whenever_set_regardless_of_enforce_rules() {
        let mut ctx = RuleContext {
            rules: RulesSettings {
                max_skills_per_heading: Some(2),
                enforce_rules: false,
                ..RulesSettings::default()
            },
            ..RuleContext::default()
        };
        ctx.skill_details
            .insert("tools/a".into(), base_skill("tools/a", "A", Some("tools")));
        assert_eq!(
            ctx.gate_skill("tools/a", &[], 2, &[], false),
            SkillGate::Reject("rule_max_skills_per_heading")
        );
        assert_eq!(ctx.gate_skill("tools/a", &[], 1, &[], false), SkillGate::Allow);
        assert_eq!(ctx.gate_skill("tools/a", &[], 2, &[], true), SkillGate::Allow);
        ctx.rules.max_skills_per_heading = None;
        assert_eq!(ctx.gate_skill("tools/a", &[], 99, &[], false), SkillGate::Allow);
    }

    #[test]
    fn enforce_false_keeps_pack_gates_and_legacy_link_mode_migrates() {
        let mut settings = LibrarySettings::neutral_default();
        settings.rules.require_evidence = true;
        settings.rules.max_skills_per_heading = Some(2);
        settings.rules.enforce_rules = true;
        let loose = PresentationOverrides {
            enforce_rules: Some(false),
            ..PresentationOverrides::default()
        };
        let rules = effective_rules(&settings, &loose);
        assert!(rules.require_evidence);
        assert_eq!(rules.max_skills_per_heading, Some(2));
        assert!(!rules.enforce_rules);
        assert!(effective_rules(&settings, &PresentationOverrides::default()).enforce_rules);

        let mut legacy: LibrarySettings =
            serde_json::from_str(r#"{"rules":{"skill_link_mode":"selection"}}"#).unwrap();
        assert!(legacy.rules.evidence_required());
        legacy.normalize_and_validate().unwrap();
        assert!(legacy.rules.require_evidence);
        assert_eq!(legacy.rules.skill_link_mode, SkillLinkMode::Off);
    }
}