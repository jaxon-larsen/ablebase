//! Greedy packer — docs/packer.md

use serde::{Deserialize, Serialize};
use ablebase_core::models::{Density, Included, PaperSize, ScoreResult};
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
    pub bullet_lengths: std::collections::HashMap<String, usize>,
    pub layout_scale: f32,
    pub section_order: Vec<String>,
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
        .filter(|(id, _)| matches(id) && !out.included.entities.iter().any(|existing| existing == *id))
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
        input.section_order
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
    edu.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal).then_with(|| a.0.cmp(&b.0)));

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
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.0.cmp(&b.0))
    });

    let mut skills_section = false;
    for (sid, score) in skills {
        let pinned = input.pinned.iter().any(|p| p == &sid);
        if score <= 0.0 && !pinned {
            dropped.push(DroppedItem {
                id: sid,
                reason: "zero_score".into(),
            });
            continue;
        }
        let mut cost = COST_SKILL_CHIP;
        if !skills_section {
            cost = COST_SECTION + COST_SKILLS;
        }
        if used + cost <= budget || pinned {
            if !skills_section {
                skills_section = true;
                used += COST_SECTION + COST_SKILLS;
            } else {
                used += COST_SKILL_CHIP;
            }
            included.skills.push(sid);
        } else {
            dropped.push(DroppedItem {
                id: sid,
                reason: "over_budget".into(),
            });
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
    pack_scored_entities(
        &input.scores,
        &input.pinned,
        |id| id.starts_with("classes/") || id.starts_with("class/"),
        COST_CLASS,
        &mut used,
        &mut out,
    );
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
pub fn pack_job(db: &Db, job_id: &str, page_target: f32, selection_id: Option<&str>) -> Result<PackOutput> {
    let settings = db.get_settings()?;
    let scores = ablebase_core::scoring::score_job(db, job_id)?;
    let mut bullet_lengths = std::collections::HashMap::new();
    if let Ok(all_bullets) = db.list_bullets(None) {
        for b in all_bullets {
            bullet_lengths.insert(format!("{}:{}", b.entity_id, b.position), b.text.len());
        }
    }
    let output = pack_greedy(PackInput {
        page_target,
        scores: scores.clone(),
        pinned: vec![],
        bullet_lengths,
        layout_scale: layout_budget_scale(settings.render.density, settings.render.paper_size),
        section_order: settings.presentation.section_order,
    })?;

    let id = selection_id
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("selection/{job_id}"));
    let existing = db.get_selection(&id).ok();
    let presentation = existing
        .as_ref()
        .map(|s| s.presentation.clone())
        .unwrap_or_default();
    let created_at = existing
        .as_ref()
        .map(|s| s.created_at.clone())
        .unwrap_or_default();
    let now = ablebase_core::timeutil::now_iso();
    let sel = ablebase_core::Selection {
        id: id.clone(),
        job_id: job_id.into(),
        label: existing.and_then(|s| s.label),
        page_target,
        included: output.included.clone(),
        score_snapshot: Some(serde_json::to_value(&scores).unwrap_or_default()),
        presentation,
        created_at,
        updated_at: now,
    };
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
        bullet_lengths.insert("experience/x:1".into(), 50);  // <= 85 chars -> 4.0 units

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
        })
        .unwrap();

        // Header: 8, Section: 4, Entity header: 5, Bullets: 10 + 4 = 14 => 31 units
        assert_eq!(out.used_units, COST_HEADER + COST_SECTION + COST_ENTITY_HEADER + 10.0 + 4.0);
    }

    #[test]
    fn layout_scale_adjusts_budget_units() {
        let compact_a4 = layout_budget_scale(Density::Compact, PaperSize::A4);
        let standard_us = layout_budget_scale(Density::Standard, PaperSize::UsLetter);
        let spacious_us = layout_budget_scale(Density::Spacious, PaperSize::UsLetter);
        assert!(compact_a4 > standard_us);
        assert!(standard_us > spacious_us);
    }
}
