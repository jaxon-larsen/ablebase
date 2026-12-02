//! Greedy packer — docs/packer.md

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

use ablebase_core::models::{
    Density, Included, PaperSize, ResumeFileKind, RulesSettings, ScoreResult, Skill, SkillLinkMode,
};
use ablebase_core::{Db, Error, Result};
use thiserror::Error;

pub const CALIBRATION_VERSION: &str = "2026-11-24-layout-presets";
pub const UNITS_PER_PAGE: f32 = 100.0;

pub const COST_HEADER: f32 = 8.0;
pub const COST_SECTION: f32 = 4.0;
pub const COST_ENTITY_HEADER: f32 = 5.0;
pub const COST_BULLET: f32 = 4.0;
pub const COST_SKILLS: f32 = 6.0;
pub const COST_SKILL_CHIP: f32 = 2.0;
pub const COST_CERTIFICATION: f32 = 3.0;
pub const COST_AWARD: f32 = 3.0;
pub const COST_PUBLICATION: f32 = 3.0;
pub const COST_CLASS: f32 = 2.0;

/// How many skill chips to reserve room for (section + block + chips).
pub const SKILL_RESERVE_COUNT: usize = 6;

#[derive(Debug, Error)]
pub enum PackError {
    #[error("{0}")]
    Msg(String),
}

impl From<PackError> for Error {
    fn from(e: PackError) -> Self {
        Error::Pack(e.to_string())
    }
}

pub trait Packer {
    fn pack(&self, input: PackInput) -> Result<PackOutput>;
}

#[derive(Debug, Clone)]
pub struct PackInput {
    pub page_target: f32,
    pub scores: ScoreResult,
    /// Force-include bullet refs / entity ids / skill ids
    pub pinned: Vec<String>,
    pub bullet_lengths: HashMap<String, usize>,
    pub layout_scale: f32,
    pub section_order: Vec<String>,
    pub rules: RulesSettings,
    pub skill_headings: BTreeMap<String, String>,
    pub skill_details: HashMap<String, Skill>,
    pub skill_aliases: BTreeMap<String, String>,
    pub skill_links: HashMap<String, HashSet<String>>,
    pub library_evidence_ids: HashSet<String>,
    pub course_numbers: BTreeMap<String, u32>,
}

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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DroppedItem {
    pub id: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackOutput {
    pub included: Included,
    pub used_units: f32,
    pub budget_units: f32,
    pub dropped: Vec<DroppedItem>,
    pub calibration_version: String,
}

pub struct GreedyPacker;

impl Packer for GreedyPacker {
    fn pack(&self, input: PackInput) -> Result<PackOutput> {
        pack_greedy(input)
    }
}

fn pack_scored_entities(
    scores: &ScoreResult,
    pinned: &[String],
    matches: impl Fn(&str) -> bool,
    line_cost: f32,
    used: &mut f32,
    out: &mut PackOutput,
) {
    let mut items: Vec<(String, f32)> = scores
        .entity_scores
        .iter()
        .filter(|(id, _)| {
            matches(id) && !out.included.entities.iter().any(|existing| existing == *id)
        })
        .map(|(id, s)| (id.clone(), *s))
        .collect();
    items.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.0.cmp(&b.0))
    });

    let mut section_opened = false;
    for (id, score) in items {
        let is_pinned = pinned.iter().any(|p| p == &id);
        if score <= 0.0 && !is_pinned {
            out.dropped.push(DroppedItem {
                id,
                reason: "zero_score".into(),
            });
            continue;
        }
        let mut cost = line_cost;
        if !section_opened {
            cost += COST_SECTION;
        }
        if *used + cost <= out.budget_units || is_pinned {
            if !section_opened {
                section_opened = true;
                *used += COST_SECTION;
            }
            *used += line_cost;
            out.included.entities.push(id);
        } else {
            out.dropped.push(DroppedItem {
                id,
                reason: "over_budget".into(),
            });
        }
    }
}

pub fn pack_greedy(input: PackInput) -> Result<PackOutput> {
    let scale = if input.layout_scale > 0.0 && input.layout_scale.is_finite() {
        input.layout_scale
    } else {
        1.0
    };
    let budget = input.page_target * UNITS_PER_PAGE * scale;
    let mut used = COST_HEADER;
    let section_order = if input.section_order.is_empty() {
        ablebase_core::presentation::default_section_order()
    } else {
        input.section_order.clone()
    };
    let mut included = Included {
        section_order,
        entities: vec![],
        bullets: vec![],
        skills: vec![],
    };
    let mut dropped = vec![];
    let mut entity_headers: std::collections::HashSet<String> = std::collections::HashSet::new();

    // Always try to include education entities (skeleton) if scored or any exist in scores
    let mut edu: Vec<(String, f32)> = input
        .scores
        .entity_scores
        .iter()
        .filter(|(id, _)| id.starts_with("education/"))
        .map(|(id, s)| (id.clone(), *s))
        .collect();
    edu.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.0.cmp(&b.0))
    });

    if !edu.is_empty() {
        used += COST_SECTION;
    }
    for (id, _) in edu {
        let cost = COST_ENTITY_HEADER;
        if used + cost <= budget || input.pinned.iter().any(|p| p == &id) {
            used += cost;
            included.entities.push(id.clone());
            entity_headers.insert(id);
        } else {
            dropped.push(DroppedItem {
                id,
                reason: "over_budget".into(),
            });
        }
    }

    // Reserve room for a skills block so bullets cannot consume the whole page.
    let scored_skills = input
        .scores
        .skill_scores
        .iter()
        .filter(|(id, s)| **s > 0.0 || input.pinned.iter().any(|p| p == *id))
        .count();
    let skill_reserve = if scored_skills == 0 {
        0.0
    } else {
        let chips = scored_skills.min(SKILL_RESERVE_COUNT);
        // First skill pays section + skills block; extras are chips.
        COST_SECTION + COST_SKILLS + COST_SKILL_CHIP * chips.saturating_sub(1) as f32
    };
    let bullet_budget = (budget - skill_reserve).max(used);

    // Bullets by score
    let mut bullets: Vec<(String, f32)> = input
        .scores
        .bullet_scores
        .iter()
        .map(|(k, v)| (k.clone(), *v))
        .collect();
    bullets.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.0.cmp(&b.0))
    });

    let mut sections_opened: std::collections::HashSet<String> = std::collections::HashSet::new();
    if !included.entities.is_empty() {
        sections_opened.insert("education".into());
    }

    for (bref, score) in bullets {
        let pinned = input.pinned.iter().any(|p| p == &bref);
        if score <= 0.0 && !pinned {
            dropped.push(DroppedItem {
                id: bref,
                reason: "zero_score".into(),
            });
            continue;
        }
        let entity_id = bref.split(':').next().unwrap_or("").to_string();
        let section = if entity_id.starts_with("experience/") {
            "experience"
        } else if entity_id.starts_with("projects/") || entity_id.starts_with("project/") {
            "projects"
        } else if entity_id.starts_with("publications/") || entity_id.starts_with("publication/") {
            "publications"
        } else if entity_id.starts_with("education/") {
            "education"
        } else {
            "experience"
        };

        let b_len = input.bullet_lengths.get(&bref).copied();
        let b_cost = match b_len {
            Some(l) if l > 170 => 10.0,
            Some(l) if l > 85 => 7.0,
            _ => COST_BULLET,
        };
        let mut cost = b_cost;
        if !sections_opened.contains(section) {
            cost += COST_SECTION;
        }
        if !entity_headers.contains(&entity_id) {
            cost += COST_ENTITY_HEADER;
        }

        if used + cost <= bullet_budget || pinned {
            if !sections_opened.contains(section) {
                sections_opened.insert(section.into());
                used += COST_SECTION;
            }
            if !entity_headers.contains(&entity_id) {
                entity_headers.insert(entity_id.clone());
                included.entities.push(entity_id.clone());
                used += COST_ENTITY_HEADER;
            }
            used += b_cost;
            included.bullets.push(bref);
        } else {
            dropped.push(DroppedItem {
                id: bref,
                reason: "over_budget".into(),
            });
        }
    }

    // Skills (use remaining full page budget after reserved bullets)
    let mut skills: Vec<(String, f32)> = input
        .scores
        .skill_scores
        .iter()
        .map(|(k, v)| (k.clone(), *v))
        .collect();
    skills.sort_by(|a, b| {
        let ap = input.pinned.iter().any(|p| p == &a.0);
        let bp = input.pinned.iter().any(|p| p == &b.0);
        bp.cmp(&ap)
            .then_with(|| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal))
            .then_with(|| a.0.cmp(&b.0))
    });

    struct SkillPackState<'a, 'b> {
        input: &'a PackInput,
        budget: f32,
        used: &'b mut f32,
        skills_section: &'b mut bool,
        heading_counts: &'b mut HashMap<String, usize>,
        included_skills: &'b mut Vec<String>,
        included_skill_objs: &'b mut Vec<&'a Skill>,
        dropped: &'b mut Vec<DroppedItem>,
    }

    enum SkillAttemptOutcome {
        Added,
        Deferred,
        Dropped,
    }

    fn try_pack_skill<'a>(
        state: &mut SkillPackState<'a, '_>,
        sid: String,
        score: f32,
        active_entities: &HashSet<String>,
        defer_selection: bool,
    ) -> SkillAttemptOutcome {
        let pinned = state.input.pinned.iter().any(|p| p == &sid);
        if score <= 0.0 && !pinned {
            state.dropped.push(DroppedItem {
                id: sid,
                reason: "zero_score".into(),
            });
            return SkillAttemptOutcome::Dropped;
        }
        if !pinned {
            match state.input.rules.skill_link_mode {
                SkillLinkMode::Off => {}
                SkillLinkMode::Library => {
                    let linked = state.input.skill_links.get(&sid).is_some_and(|targets| {
                        targets
                            .iter()
                            .any(|t| state.input.library_evidence_ids.contains(t))
                    });
                    if !linked {
                        state.dropped.push(DroppedItem {
                            id: sid,
                            reason: "rule_unlinked_skill".into(),
                        });
                        return SkillAttemptOutcome::Dropped;
                    }
                }
                SkillLinkMode::Selection => {
                    let linked =
                        state.input.skill_links.get(&sid).is_some_and(|targets| {
                            targets.iter().any(|t| active_entities.contains(t))
                        });
                    if !linked {
                        if defer_selection {
                            return SkillAttemptOutcome::Deferred;
                        }
                        state.dropped.push(DroppedItem {
                            id: sid,
                            reason: "rule_unlinked_skill".into(),
                        });
                        return SkillAttemptOutcome::Dropped;
                    }
                }
            }
            if state.input.rules.detect_duplicate_skills {
                if let Some(cand) = state.input.skill_details.get(&sid) {
                    if state.included_skill_objs.iter().any(|existing| {
                        ablebase_core::validate::skills_conflict(
                            cand,
                            existing,
                            &state.input.skill_aliases,
                        )
                    }) {
                        state.dropped.push(DroppedItem {
                            id: sid,
                            reason: "rule_duplicate_skill".into(),
                        });
                        return SkillAttemptOutcome::Dropped;
                    }
                }
            }
        }
        let heading = state
            .input
            .skill_headings
            .get(&sid)
            .cloned()
            .unwrap_or_else(|| "Other".into());
        if let Some(max) = state.input.rules.max_skills_per_heading {
            if !pinned && state.heading_counts.get(&heading).copied().unwrap_or(0) >= max {
                state.dropped.push(DroppedItem {
                    id: sid,
                    reason: "rule_max_skills_per_heading".into(),
                });
                return SkillAttemptOutcome::Dropped;
            }
        }
        let mut cost = COST_SKILL_CHIP;
        if !*state.skills_section {
            cost = COST_SECTION + COST_SKILLS;
        }
        if *state.used + cost <= state.budget || pinned {
            if !*state.skills_section {
                *state.skills_section = true;
                *state.used += COST_SECTION + COST_SKILLS;
            } else {
                *state.used += COST_SKILL_CHIP;
            }
            *state.heading_counts.entry(heading).or_insert(0) += 1;
            if let Some(obj) = state.input.skill_details.get(&sid) {
                state.included_skill_objs.push(obj);
            }
            state.included_skills.push(sid);
            SkillAttemptOutcome::Added
        } else {
            state.dropped.push(DroppedItem {
                id: sid,
                reason: "over_budget".into(),
            });
            SkillAttemptOutcome::Dropped
        }
    }

    let mut skills_section = false;
    let mut heading_counts: HashMap<String, usize> = HashMap::new();
    let mut included_skill_objs: Vec<&Skill> = Vec::new();
    let mut deferred_selection_skills: Vec<(String, f32)> = Vec::new();
    let active_before_trailing: HashSet<String> = included.entities.iter().cloned().collect();
    {
        let mut skill_state = SkillPackState {
            input: &input,
            budget,
            used: &mut used,
            skills_section: &mut skills_section,
            heading_counts: &mut heading_counts,
            included_skills: &mut included.skills,
            included_skill_objs: &mut included_skill_objs,
            dropped: &mut dropped,
        };
        for (sid, score) in skills {
            if let SkillAttemptOutcome::Deferred = try_pack_skill(
                &mut skill_state,
                sid.clone(),
                score,
                &active_before_trailing,
                true,
            ) {
                deferred_selection_skills.push((sid, score));
            }
        }
    }

    // Publications, classes, certifications, then awards, with leftover budget (docs/packer.md)
    let mut out = PackOutput {
        included,
        used_units: used,
        budget_units: budget,
        dropped,
        calibration_version: CALIBRATION_VERSION.into(),
    };
    pack_scored_entities(
        &input.scores,
        &input.pinned,
        |id| id.starts_with("publications/") || id.starts_with("publication/"),
        COST_PUBLICATION,
        &mut used,
        &mut out,
    );
    let class_filter = |id: &str| {
        if !(id.starts_with("classes/") || id.starts_with("class/")) {
            return false;
        }
        if let Some(min_num) = input.rules.min_course_number {
            let pinned = input.pinned.iter().any(|p| p == id);
            if !pinned
                && input
                    .course_numbers
                    .get(id)
                    .is_some_and(|&num| num < min_num)
            {
                return false;
            }
        }
        true
    };
    if let Some(min_num) = input.rules.min_course_number {
        for id in input.scores.entity_scores.keys() {
            if (id.starts_with("classes/") || id.starts_with("class/"))
                && !input.pinned.iter().any(|p| p == id)
                && input
                    .course_numbers
                    .get(id)
                    .is_some_and(|&num| num < min_num)
            {
                out.dropped.push(DroppedItem {
                    id: id.clone(),
                    reason: "rule_min_course_number".into(),
                });
            }
        }
    }
    pack_scored_entities(
        &input.scores,
        &input.pinned,
        class_filter,
        COST_CLASS,
        &mut used,
        &mut out,
    );
    if !deferred_selection_skills.is_empty() {
        let active_with_trailing: HashSet<String> = out.included.entities.iter().cloned().collect();
        let mut skill_state = SkillPackState {
            input: &input,
            budget,
            used: &mut used,
            skills_section: &mut skills_section,
            heading_counts: &mut heading_counts,
            included_skills: &mut out.included.skills,
            included_skill_objs: &mut included_skill_objs,
            dropped: &mut out.dropped,
        };
        for (sid, score) in deferred_selection_skills {
            try_pack_skill(&mut skill_state, sid, score, &active_with_trailing, false);
        }
    }
    pack_scored_entities(
        &input.scores,
        &input.pinned,
        |id| id.starts_with("certifications/") || id.starts_with("certification/"),
        COST_CERTIFICATION,
        &mut used,
        &mut out,
    );
    pack_scored_entities(
        &input.scores,
        &input.pinned,
        |id| id.starts_with("awards/") || id.starts_with("award/"),
        COST_AWARD,
        &mut used,
        &mut out,
    );
    out.used_units = used;
    Ok(out)
}

/// Convenience: score + pack + persist selection for a job.
/// Preserves existing `presentation` overrides when overwriting the same selection id.
pub fn pack_job(
    db: &Db,
    job_id: &str,
    page_target: f32,
    selection_id: Option<&str>,
) -> Result<PackOutput> {
    pack_job_with_options(
        db,
        job_id,
        page_target,
        selection_id,
        PackOptions::default(),
    )
}

#[derive(Default)]
pub struct PackOptions {
    pub density: Option<Density>,
    pub label: Option<String>,
    pub file_kind: Option<ResumeFileKind>,
}

pub fn pack_job_with_options(
    db: &Db,
    job_id: &str,
    page_target: f32,
    selection_id: Option<&str>,
    options: PackOptions,
) -> Result<PackOutput> {
    let settings = db.get_settings()?;
    let scores = ablebase_core::scoring::score_job(db, job_id)?;
    let mut bullet_lengths = std::collections::HashMap::new();
    if let Ok(all_bullets) = db.list_bullets(None) {
        for b in all_bullets {
            bullet_lengths.insert(format!("{}:{}", b.entity_id, b.position), b.text.len());
        }
    }
    let id = selection_id
        .map(str::to_owned)
        .unwrap_or_else(|| format!("selection/{job_id}"));
    let existing = match db.get_selection(&id) {
        Ok(selection) => Some(selection),
        Err(Error::NotFound(_)) => None,
        Err(error) => return Err(error),
    };
    let mut presentation = existing
        .as_ref()
        .map(|selection| selection.presentation.clone())
        .unwrap_or_default();
    if let Some(density) = options.density {
        presentation.density = Some(density);
    }
    if let Some(file_kind) = options.file_kind {
        presentation.file_kind = Some(file_kind);
    }
    let mut skill_headings = BTreeMap::new();
    let mut skill_details = HashMap::new();
    if let Ok(skills) = db.list_skills() {
        for skill in skills {
            let heading = ablebase_core::presentation::resolve_skill_heading(
                &skill,
                &presentation,
                &settings.presentation,
            );
            skill_headings.insert(skill.id.clone(), heading);
            skill_details.insert(skill.id.clone(), skill);
        }
    }
    let mut skill_links: HashMap<String, HashSet<String>> = HashMap::new();
    if settings.rules.skill_link_mode != SkillLinkMode::Off {
        if let Ok(links) = db.list_entity_links(None) {
            for link in links {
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
    }
    let library_evidence_ids = if settings.rules.skill_link_mode == SkillLinkMode::Library {
        ablebase_core::validate::non_excluded_evidence_ids(db)?
    } else {
        HashSet::new()
    };
    let mut course_numbers = BTreeMap::new();
    if let Ok(classes) = db.list_classes() {
        for cls in classes {
            if let Some(num) = ablebase_core::validate::parse_course_number(&cls.code) {
                course_numbers.insert(cls.id, num);
            }
        }
    }
    let mut pinned = presentation.pinned_bullets.clone();
    pinned.extend(presentation.pinned_entities.clone());

    let output = pack_greedy(PackInput {
        page_target,
        scores: scores.clone(),
        pinned,
        bullet_lengths,
        layout_scale: layout_budget_scale(
            presentation.density.unwrap_or(settings.render.density),
            settings.render.paper_size,
        ),
        section_order: settings.presentation.section_order.clone(),
        rules: settings.rules.clone(),
        skill_headings,
        skill_details,
        skill_aliases: settings.scoring.aliases.clone(),
        skill_links,
        library_evidence_ids,
        course_numbers,
    })?;

    let created_at = existing
        .as_ref()
        .map(|s| s.created_at.clone())
        .unwrap_or_default();
    let now = ablebase_core::timeutil::now_iso();
    let sel = ablebase_core::Selection {
        id,
        job_id: job_id.into(),
        label: options
            .label
            .or_else(|| existing.and_then(|selection| selection.label)),
        page_target,
        included: output.included.clone(),
        score_snapshot: Some(serde_json::to_value(&scores).unwrap_or_default()),
        presentation,
        created_at,
        updated_at: now,
    };
    if settings.rules.enforce_rules {
        let val = ablebase_core::validate::validate_selection_record(db, &sel, &settings, false)?;
        if !val.ok {
            let msgs: Vec<&str> = val.errors.iter().map(|e| e.message.as_str()).collect();
            return Err(Error::Pack(format!(
                "resume validation failed: {}",
                msgs.join("; ")
            )));
        }
    }
    db.upsert_selection(sel)?;
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ablebase_core::models::ScoreResult;
    use std::collections::BTreeMap;

    #[test]
    fn greedy_respects_budget() {
        let mut bullet_scores = BTreeMap::new();
        for i in 0..30 {
            bullet_scores.insert(format!("experience/x:{i}"), 1.0 - (i as f32) * 0.01);
        }
        let input = PackInput {
            page_target: 1.0,
            scores: ScoreResult {
                engine: "test".into(),
                schema_version: 1,
                bullet_scores,
                entity_scores: BTreeMap::new(),
                skill_scores: BTreeMap::new(),
                matched_terms: vec![],
                missing_critical_terms: vec![],
                fit_summary: String::new(),
            },
            pinned: vec![],
            bullet_lengths: std::collections::HashMap::new(),
            layout_scale: 1.0,
            section_order: vec![],
            rules: RulesSettings::default(),
            skill_headings: BTreeMap::new(),
            skill_details: HashMap::new(),
            skill_aliases: BTreeMap::new(),
            skill_links: HashMap::new(),
            library_evidence_ids: HashSet::new(),
            course_numbers: BTreeMap::new(),
        };
        let out = pack_greedy(input).unwrap();
        assert!(out.used_units <= out.budget_units + 0.01);
        assert!(!out.included.bullets.is_empty());
        assert!(out.dropped.iter().any(|d| d.reason == "over_budget"));
    }

    #[test]
    fn reserves_room_for_skills() {
        let mut bullet_scores = BTreeMap::new();
        for i in 0..40 {
            bullet_scores.insert(format!("experience/x:{i}"), 1.0);
        }
        let mut skill_scores = BTreeMap::new();
        for i in 0..8 {
            skill_scores.insert(format!("skills/lang/{i}"), 1.0 - (i as f32) * 0.05);
        }
        let out = pack_greedy(PackInput {
            page_target: 1.0,
            scores: ScoreResult {
                engine: "test".into(),
                schema_version: 1,
                bullet_scores,
                entity_scores: BTreeMap::new(),
                skill_scores,
                matched_terms: vec![],
                missing_critical_terms: vec![],
                fit_summary: String::new(),
            },
            pinned: vec![],
            bullet_lengths: std::collections::HashMap::new(),
            layout_scale: 1.0,
            section_order: vec![],
            rules: RulesSettings::default(),
            skill_headings: BTreeMap::new(),
            skill_details: HashMap::new(),
            skill_aliases: BTreeMap::new(),
            skill_links: HashMap::new(),
            library_evidence_ids: HashSet::new(),
            course_numbers: BTreeMap::new(),
        })
        .unwrap();
        assert!(
            !out.included.skills.is_empty(),
            "skills must not be crowded out by bullets"
        );
        assert!(out.used_units <= out.budget_units + 0.01);
    }

    #[test]
    fn long_bullets_incur_wrap_cost() {
        let mut bullet_scores = BTreeMap::new();
        bullet_scores.insert("experience/x:0".into(), 1.0);
        bullet_scores.insert("experience/x:1".into(), 0.9);

        let mut bullet_lengths = std::collections::HashMap::new();
        bullet_lengths.insert("experience/x:0".into(), 200); // > 170 chars -> 10.0 units
        bullet_lengths.insert("experience/x:1".into(), 50); // <= 85 chars -> 4.0 units

        let out = pack_greedy(PackInput {
            page_target: 1.0,
            scores: ScoreResult {
                engine: "test".into(),
                schema_version: 1,
                bullet_scores,
                entity_scores: BTreeMap::new(),
                skill_scores: BTreeMap::new(),
                matched_terms: vec![],
                missing_critical_terms: vec![],
                fit_summary: String::new(),
            },
            pinned: vec![],
            bullet_lengths,
            layout_scale: 1.0,
            section_order: vec![],
            rules: RulesSettings::default(),
            skill_headings: BTreeMap::new(),
            skill_details: HashMap::new(),
            skill_aliases: BTreeMap::new(),
            skill_links: HashMap::new(),
            library_evidence_ids: HashSet::new(),
            course_numbers: BTreeMap::new(),
        })
        .unwrap();

        // Header: 8, Section: 4, Entity header: 5, Bullets: 10 + 4 = 14 => 31 units
        assert_eq!(
            out.used_units,
            COST_HEADER + COST_SECTION + COST_ENTITY_HEADER + 10.0 + 4.0
        );
    }

    #[test]
    fn layout_scale_adjusts_budget_units() {
        let compact_a4 = layout_budget_scale(Density::Compact, PaperSize::A4);
        let standard_us = layout_budget_scale(Density::Standard, PaperSize::UsLetter);
        let spacious_us = layout_budget_scale(Density::Spacious, PaperSize::UsLetter);
        assert!(compact_a4 > standard_us);
        assert!(standard_us > spacious_us);
    }

    #[test]
    fn pack_honors_max_skills_per_heading_and_min_course_number() {
        let mut entity_scores = BTreeMap::new();
        entity_scores.insert("classes/cs1420".into(), 0.9);
        entity_scores.insert("classes/cs3520".into(), 0.8);

        let mut skill_scores = BTreeMap::new();
        skill_scores.insert("skills/lang/python".into(), 1.0);
        skill_scores.insert("skills/lang/rust".into(), 0.9);
        skill_scores.insert("skills/tools/docker".into(), 0.8);

        let mut skill_headings = BTreeMap::new();
        skill_headings.insert("skills/lang/python".into(), "Languages".into());
        skill_headings.insert("skills/lang/rust".into(), "Languages".into());
        skill_headings.insert("skills/tools/docker".into(), "Tools".into());

        let mut course_numbers = BTreeMap::new();
        course_numbers.insert("classes/cs1420".into(), 1420);
        course_numbers.insert("classes/cs3520".into(), 3520);

        let out = pack_greedy(PackInput {
            page_target: 1.0,
            scores: ScoreResult {
                engine: "test".into(),
                schema_version: 1,
                bullet_scores: BTreeMap::new(),
                entity_scores,
                skill_scores,
                matched_terms: vec![],
                missing_critical_terms: vec![],
                fit_summary: String::new(),
            },
            pinned: vec![],
            bullet_lengths: HashMap::new(),
            layout_scale: 1.0,
            section_order: vec![],
            rules: RulesSettings {
                max_skills_per_heading: Some(1),
                min_course_number: Some(3000),
                ..RulesSettings::default()
            },
            skill_headings,
            skill_details: HashMap::new(),
            skill_aliases: BTreeMap::new(),
            skill_links: HashMap::new(),
            library_evidence_ids: HashSet::new(),
            course_numbers,
        })
        .unwrap();

        assert!(out
            .included
            .skills
            .contains(&"skills/lang/python".to_string()));
        assert!(!out
            .included
            .skills
            .contains(&"skills/lang/rust".to_string()));
        assert!(out
            .included
            .skills
            .contains(&"skills/tools/docker".to_string()));
        assert!(out
            .included
            .entities
            .contains(&"classes/cs3520".to_string()));
        assert!(!out
            .included
            .entities
            .contains(&"classes/cs1420".to_string()));
    }

    #[test]
    fn pack_filters_duplicate_and_unlinked_skills_when_enforcing_rules() {
        let db = Db::open_in_memory().unwrap();
        let mut settings = ablebase_core::models::LibrarySettings::preset("tech-starter").unwrap();
        settings.rules = RulesSettings {
            skill_link_mode: SkillLinkMode::Library,
            max_skills_per_heading: Some(10),
            detect_duplicate_skills: true,
            min_course_number: Some(3000),
            enforce_rules: true,
        };
        db.upsert_settings(&settings).unwrap();
        db.upsert_experience(ablebase_core::models::Experience {
            id: "experience/sys".into(),
            title: "SysAdmin".into(),
            organization: "Ops".into(),
            location: None,
            start_date: Some("2024-01".into()),
            end_date: None,
            employment_type: None,
            notes: None,
            keywords: vec!["linux".into()],
            tags: vec![],
            exclude: false,
            exclude_from_portfolio: None,
            sort_hint: 0,
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_bullet(ablebase_core::models::Bullet {
            id: "experience/sys:0".into(),
            entity_id: "experience/sys".into(),
            entity_kind: "experience".into(),
            position: 0,
            text: "Managed Linux systems and shell automation".into(),
            exclude: false,
            exclude_from_portfolio: None,
        })
        .unwrap();
        for (id, name, cat) in [
            (
                "skills/devops/linux-sysadmin",
                "Linux Administration and Shell Scripting",
                "devops",
            ),
            ("tools/platforms/linux", "Linux", "platforms"),
            ("skills/languages/unlinked", "Elixir", "languages"),
        ] {
            db.upsert_skill(Skill {
                id: id.into(),
                name: name.into(),
                category: Some(cat.into()),
                skill_kind: "skill".into(),
                years: None,
                started: None,
                notes: None,
                keywords: vec![name.to_lowercase()],
                tags: vec![],
                exclude: false,
                exclude_from_portfolio: None,
                sort_hint: 0,
                created_at: String::new(),
                updated_at: String::new(),
            })
            .unwrap();
        }
        for sid in ["skills/devops/linux-sysadmin", "tools/platforms/linux"] {
            db.upsert_entity_link(ablebase_core::models::EntityLink {
                from_id: sid.into(),
                to_id: "experience/sys".into(),
                rel: "related".into(),
            })
            .unwrap();
        }
        db.upsert_job(ablebase_core::models::Job {
            id: "job/ops".into(),
            title: Some("Systems".into()),
            company: None,
            source_url: None,
            jd_text: "Linux Administration and Shell Scripting Elixir".into(),
            mode: "job".into(),
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();

        let out = pack_job(&db, "job/ops", 1.0, Some("selection/job/ops")).unwrap();
        assert!(out
            .included
            .skills
            .contains(&"skills/devops/linux-sysadmin".to_string()));
        assert!(!out
            .included
            .skills
            .contains(&"tools/platforms/linux".to_string()));
        assert!(!out
            .included
            .skills
            .contains(&"skills/languages/unlinked".to_string()));
        assert!(out
            .dropped
            .iter()
            .any(|d| d.id == "tools/platforms/linux" && d.reason == "rule_duplicate_skill"));
        assert!(out
            .dropped
            .iter()
            .any(|d| d.id == "skills/languages/unlinked" && d.reason == "rule_unlinked_skill"));
    }
}
