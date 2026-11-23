//! Greedy packer — docs/packer.md

use serde::{Deserialize, Serialize};
use skillsbase_core::models::{Included, ScoreResult};
use skillsbase_core::{Db, Error, Result};
use thiserror::Error;

pub const CALIBRATION_VERSION: &str = "2026-11-23-provisional";
pub const UNITS_PER_PAGE: f32 = 100.0;

pub const COST_HEADER: f32 = 8.0;
pub const COST_SECTION: f32 = 4.0;
pub const COST_ENTITY_HEADER: f32 = 5.0;
pub const COST_BULLET: f32 = 4.0;
pub const COST_SKILLS: f32 = 6.0;
pub const COST_AWARD: f32 = 3.0;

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

pub fn pack_greedy(input: PackInput) -> Result<PackOutput> {
    let budget = input.page_target * UNITS_PER_PAGE;
    let mut used = COST_HEADER;
    let mut included = Included {
        section_order: vec![
            "education".into(),
            "experience".into(),
            "projects".into(),
            "skills".into(),
            "awards".into(),
        ],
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
        } else if entity_id.starts_with("education/") {
            "education"
        } else {
            "experience"
        };

        let mut cost = COST_BULLET;
        if !sections_opened.contains(section) {
            cost += COST_SECTION;
        }
        if !entity_headers.contains(&entity_id) {
            cost += COST_ENTITY_HEADER;
        }

        if used + cost <= budget || pinned {
            if !sections_opened.contains(section) {
                sections_opened.insert(section.into());
                used += COST_SECTION;
            }
            if !entity_headers.contains(&entity_id) {
                entity_headers.insert(entity_id.clone());
                included.entities.push(entity_id.clone());
                used += COST_ENTITY_HEADER;
            }
            used += COST_BULLET;
            included.bullets.push(bref);
        } else {
            dropped.push(DroppedItem {
                id: bref,
                reason: "over_budget".into(),
            });
        }
    }

    // Skills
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
        let mut cost = 2.0; // per skill chip approx
        if !skills_section {
            cost += COST_SECTION + COST_SKILLS;
        }
        if used + cost <= budget || pinned {
            if !skills_section {
                skills_section = true;
                used += COST_SECTION + COST_SKILLS;
            } else {
                used += 2.0;
            }
            included.skills.push(sid);
        } else {
            dropped.push(DroppedItem {
                id: sid,
                reason: "over_budget".into(),
            });
        }
    }

    // Awards with leftover budget
    let mut awards: Vec<(String, f32)> = input
        .scores
        .entity_scores
        .iter()
        .filter(|(id, _)| id.starts_with("awards/") || id.starts_with("award/"))
        .map(|(id, s)| (id.clone(), *s))
        .collect();
    awards.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal).then_with(|| a.0.cmp(&b.0)));

    let mut awards_section = false;
    for (id, score) in awards {
        if score <= 0.0 {
            continue;
        }
        let mut cost = COST_AWARD;
        if !awards_section {
            cost += COST_SECTION;
        }
        if used + cost <= budget {
            if !awards_section {
                awards_section = true;
                used += COST_SECTION;
            }
            used += COST_AWARD;
            included.entities.push(id);
        } else {
            dropped.push(DroppedItem {
                id,
                reason: "over_budget".into(),
            });
        }
    }

    Ok(PackOutput {
        included,
        used_units: used,
        budget_units: budget,
        dropped,
        calibration_version: CALIBRATION_VERSION.into(),
    })
}

/// Convenience: score + pack + persist selection for a job.
pub fn pack_job(db: &Db, job_id: &str, page_target: f32, selection_id: Option<&str>) -> Result<PackOutput> {
    let scores = skillsbase_core::scoring::score_job(db, job_id)?;
    let output = pack_greedy(PackInput {
        page_target,
        scores: scores.clone(),
        pinned: vec![],
    })?;

    let id = selection_id
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("selection/{job_id}"));
    let now = skillsbase_core::timeutil::now_iso();
    let sel = skillsbase_core::Selection {
        id: id.clone(),
        job_id: job_id.into(),
        label: None,
        page_target,
        included: output.included.clone(),
        score_snapshot: Some(serde_json::to_value(&scores).unwrap_or_default()),
        created_at: now.clone(),
        updated_at: now,
    };
    db.upsert_selection(sel)?;
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use skillsbase_core::models::ScoreResult;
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
                schema_version: 0,
                bullet_scores,
                entity_scores: BTreeMap::new(),
                skill_scores: BTreeMap::new(),
                matched_terms: vec![],
                missing_critical_terms: vec![],
                fit_summary: String::new(),
            },
            pinned: vec![],
        };
        let out = pack_greedy(input).unwrap();
        assert!(out.used_units <= out.budget_units + 0.01);
        assert!(!out.included.bullets.is_empty());
        assert!(out.dropped.iter().any(|d| d.reason == "over_budget"));
    }
}
