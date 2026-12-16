//! Greedy packer — docs/packer.md

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

use ablebase_core::models::{
    Density, Included, LibrarySettings, PaperSize, ResumeFileKind, ScoreResult, Selection, Skill,
};
use ablebase_core::presentation::resolve_skill_heading;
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

#[derive(Debug, Clone, Default)]
pub struct BulletMeta {
    pub positions: HashMap<String, i64>,
    pub tokens: HashMap<String, HashSet<String>>,
    pub jd_terms: HashMap<String, HashSet<String>>,
}

#[derive(Debug, Clone)]
pub struct PackInput {
    pub page_target: f32,
    pub scores: ScoreResult,
    /// Force-include bullet refs / entity ids / skill ids
    pub pinned: Vec<String>,
    pub bullet_lengths: HashMap<String, usize>,
    pub bullet_meta: BulletMeta,
    pub layout_scale: f32,
    pub section_order: Vec<String>,
    pub rule_ctx: ablebase_core::validate::RuleContext,
    /// When set (tailored confirmation active), only these skills (plus `pinned`) may be packed,
    /// and the `min_skills` zero-score top-up does not inject unconfirmed skills.
    pub confirmed_skills: Option<HashSet<String>>,
}

pub fn layout_budget_scale(density: Density, paper_size: PaperSize) -> f32 {
    ablebase_core::presentation::layout_budget_scale(density, paper_size)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DroppedItem {
    pub id: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OmittedSkill {
    pub id: String,
    pub name: String,
    pub heading: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackOutput {
    pub included: Included,
    pub used_units: f32,
    pub budget_units: f32,
    pub dropped: Vec<DroppedItem>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub omitted_required_skills: Vec<OmittedSkill>,
    /// Non-fatal pack notes (e.g. fewer printed skills than `presentation.min_skills`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    pub calibration_version: String,
}

pub fn collect_omitted_required_skills(
    required_skills: &[String],
    included_skills: &[String],
    hidden: &[String],
    dropped: &[DroppedItem],
    trimmed: &[String],
    rule_ctx: &ablebase_core::validate::RuleContext,
) -> Vec<OmittedSkill> {
    let included_set: HashSet<&str> = included_skills.iter().map(String::as_str).collect();
    let hidden_set: HashSet<&str> = hidden.iter().map(String::as_str).collect();
    let trimmed_set: HashSet<&str> = trimmed.iter().map(String::as_str).collect();
    let mut out = Vec::new();
    for sid in required_skills {
        if included_set.contains(sid.as_str()) {
            continue;
        }
        let name = rule_ctx
            .skill_details
            .get(sid)
            .map(|s| s.name.clone())
            .unwrap_or_else(|| sid.clone());
        let heading = rule_ctx
            .skill_headings
            .get(sid)
            .cloned()
            .unwrap_or_else(|| "Other".into());
        let reason = if hidden_set.contains(sid.as_str()) {
            "hidden".to_string()
        } else if trimmed_set.contains(sid.as_str()) {
            "trimmed".to_string()
        } else if let Some(d) = dropped.iter().find(|d| d.id == *sid) {
            d.reason.clone()
        } else {
            "not_selected".to_string()
        };
        out.push(OmittedSkill {
            id: sid.clone(),
            name,
            heading,
            reason,
        });
    }
    out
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

/// Tie-break bullet refs by entity id, explicit position, then numeric suffix (`x:2` before `x:10`).
fn compare_bullet_refs(a: &str, b: &str, positions: &HashMap<String, i64>) -> std::cmp::Ordering {
    match (
        ablebase_core::BulletRef::entity_id_of(a),
        ablebase_core::BulletRef::entity_id_of(b),
    ) {
        (Some(ea), Some(eb)) => ea
            .cmp(eb)
            .then_with(|| match (positions.get(a), positions.get(b)) {
                (Some(pa), Some(pb)) => pa.cmp(pb),
                _ => std::cmp::Ordering::Equal,
            })
            .then_with(|| {
                match (
                    ablebase_core::BulletRef::parse(a),
                    ablebase_core::BulletRef::parse(b),
                ) {
                    (Some(ra), Some(rb)) => ra.position.cmp(&rb.position),
                    _ => std::cmp::Ordering::Equal,
                }
            })
            .then_with(|| a.cmp(b)),
        _ => a.cmp(b),
    }
}

fn build_bullet_inputs(db: &Db, scores: &ScoreResult) -> (HashMap<String, usize>, BulletMeta) {
    let mut lengths = HashMap::new();
    let mut meta = BulletMeta::default();
    let jd_terms: Vec<String> = scores
        .matched_terms
        .iter()
        .chain(&scores.required_skills)
        .map(|t| t.trim().to_ascii_lowercase())
        .filter(|t| !t.is_empty())
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    if let Ok(all_bullets) = db.list_bullets(None) {
        for b in all_bullets {
            lengths.insert(b.id.clone(), b.text.len());
            meta.positions.insert(b.id.clone(), b.position);
            meta.tokens.insert(
                b.id.clone(),
                ablebase_core::matching::content_tokens(&b.text),
            );
            if !jd_terms.is_empty() {
                let covered: HashSet<String> = jd_terms
                    .iter()
                    .filter(|term| ablebase_core::matching::contains_term(&b.text, term))
                    .cloned()
                    .collect();
                if !covered.is_empty() {
                    meta.jd_terms.insert(b.id, covered);
                }
            }
        }
    }
    (lengths, meta)
}

fn marginal_utility(
    bref: &str,
    score: f32,
    covered_terms: &HashSet<String>,
    selected_tokens: &[&HashSet<String>],
    meta: &BulletMeta,
) -> f32 {
    let novelty_ratio = match meta.jd_terms.get(bref) {
        Some(terms) if !terms.is_empty() => {
            let uncovered = terms.iter().filter(|t| !covered_terms.contains(*t)).count();
            uncovered as f32 / terms.len() as f32
        }
        _ => 0.0,
    };
    let max_jaccard = match meta.tokens.get(bref) {
        Some(toks) if !toks.is_empty() && !selected_tokens.is_empty() => selected_tokens
            .iter()
            .filter(|prev| !prev.is_empty())
            .map(|prev| {
                let inter = toks.iter().filter(|t| prev.contains(*t)).count();
                let union = toks.len() + prev.len() - inter;
                if union == 0 {
                    0.0
                } else {
                    inter as f32 / union as f32
                }
            })
            .fold(0.0f32, f32::max),
        _ => 0.0,
    };
    score * (0.70 + 0.30 * novelty_ratio) - 0.15 * max_jaccard
}

fn record_diversity_pick<'a>(
    bref: &str,
    covered_terms: &mut HashSet<String>,
    selected_tokens: &mut Vec<&'a HashSet<String>>,
    meta: &'a BulletMeta,
) {
    if let Some(terms) = meta.jd_terms.get(bref) {
        covered_terms.extend(terms.iter().cloned());
    }
    if let Some(toks) = meta.tokens.get(bref) {
        selected_tokens.push(toks);
    }
}

fn best_utility_idx(
    pool: &[(String, f32)],
    covered_terms: &HashSet<String>,
    selected_tokens: &[&HashSet<String>],
    meta: &BulletMeta,
) -> usize {
    pool.iter()
        .enumerate()
        .max_by(|(_, a), (_, b)| {
            let ua = marginal_utility(&a.0, a.1, covered_terms, selected_tokens, meta);
            let ub = marginal_utility(&b.0, b.1, covered_terms, selected_tokens, meta);
            ua.partial_cmp(&ub)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
                .then_with(|| compare_bullet_refs(&b.0, &a.0, &meta.positions))
        })
        .map(|(idx, _)| idx)
        .unwrap_or(0)
}

fn order_bullets_by_utility(
    candidates: Vec<(String, f32)>,
    pinned_ids: &[String],
    seed_bullets: &[String],
    meta: &BulletMeta,
) -> Vec<(String, f32)> {
    let pinned_set: HashSet<&str> = pinned_ids.iter().map(String::as_str).collect();
    let mut covered_terms = HashSet::new();
    let mut selected_tokens: Vec<&HashSet<String>> = Vec::new();
    for bref in seed_bullets {
        record_diversity_pick(bref, &mut covered_terms, &mut selected_tokens, meta);
    }

    let mut pinned: Vec<(String, f32)> = Vec::new();
    let mut pool: Vec<(String, f32)> = Vec::new();
    for item in candidates {
        if pinned_set.contains(item.0.as_str()) {
            pinned.push(item);
        } else {
            pool.push(item);
        }
    }
    pinned.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| compare_bullet_refs(&a.0, &b.0, &meta.positions))
    });
    for (bref, _) in &pinned {
        record_diversity_pick(bref, &mut covered_terms, &mut selected_tokens, meta);
    }

    let mut ordered = pinned;
    while !pool.is_empty() {
        let best_idx = best_utility_idx(&pool, &covered_terms, &selected_tokens, meta);
        let next = pool.swap_remove(best_idx);
        record_diversity_pick(&next.0, &mut covered_terms, &mut selected_tokens, meta);
        ordered.push(next);
    }
    ordered
}

pub fn pack_greedy(mut input: PackInput) -> Result<PackOutput> {
    // Ensure explicitly pinned items remain packable even if zero-lexical ML filtering removed them from ScoreResult maps.
    for id in &input.pinned {
        if ablebase_core::BulletRef::entity_id_of(id).is_some() {
            input.scores.bullet_scores.entry(id.clone()).or_insert(0.0);
        } else if ablebase_core::EntityKind::Skill.id_matches(id) {
            input.scores.skill_scores.entry(id.clone()).or_insert(0.0);
        } else {
            input.scores.entity_scores.entry(id.clone()).or_insert(0.0);
        }
    }
    let pinned_set: HashSet<String> = input.pinned.iter().cloned().collect();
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
        .filter(|(id, _)| ablebase_core::EntityKind::Education.id_matches(id))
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
    let (min_skill_reserve, max_skills) =
        ablebase_core::presentation::skill_section_bounds_from_prefs(
            &input.rule_ctx.presentation_prefs,
            input.page_target,
        );
    let scored_skills = input
        .scores
        .skill_scores
        .iter()
        .filter(|(id, s)| {
            let pinned = input.pinned.iter().any(|p| p == *id);
            let allowed = pinned
                || input
                    .confirmed_skills
                    .as_ref()
                    .is_none_or(|set| set.contains(id.as_str()));
            allowed && (**s > 0.0 || pinned)
        })
        .count();
    let skill_reserve = if scored_skills == 0 {
        0.0
    } else {
        let chips = scored_skills.min(min_skill_reserve);
        // First skill pays section + skills block; extras are chips.
        COST_SECTION + COST_SKILLS + COST_SKILL_CHIP * chips.saturating_sub(1) as f32
    };
    let bullet_budget = (budget - skill_reserve).max(used);

    // Bullets: pack pinned first, then greedily select unpinned bullets by JD-term novelty
    // and token-Jaccard diversity, keeping diversity state updated only for packed bullets.
    let mut pinned_bullets: Vec<(String, f32)> = Vec::new();
    let mut unpinned_pool: Vec<(String, f32)> = Vec::new();
    for (bref, score) in &input.scores.bullet_scores {
        if pinned_set.contains(bref.as_str()) {
            pinned_bullets.push((bref.clone(), *score));
        } else if *score <= 0.0 {
            dropped.push(DroppedItem {
                id: bref.clone(),
                reason: "zero_score".into(),
            });
        } else {
            unpinned_pool.push((bref.clone(), *score));
        }
    }
    pinned_bullets.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| compare_bullet_refs(&a.0, &b.0, &input.bullet_meta.positions))
    });

    let mut sections_opened: std::collections::HashSet<String> = std::collections::HashSet::new();
    if !included.entities.is_empty() {
        sections_opened.insert("education".into());
    }

    let mut covered_terms = std::collections::HashSet::new();
    let mut selected_tokens: Vec<&std::collections::HashSet<String>> = Vec::new();
    let mut remaining_pins = pinned_bullets.len();
    pinned_bullets.reverse(); // pop() yields highest-ranked pin first cleanly in O(1)

    while remaining_pins > 0 || !unpinned_pool.is_empty() {
        let (bref, pinned) = if remaining_pins > 0 {
            remaining_pins -= 1;
            (pinned_bullets.pop().unwrap().0, true)
        } else {
            let pick_idx = best_utility_idx(
                &unpinned_pool,
                &covered_terms,
                &selected_tokens,
                &input.bullet_meta,
            );
            (unpinned_pool.swap_remove(pick_idx).0, false)
        };
        let entity_id = ablebase_core::BulletRef::entity_id_of(&bref)
            .unwrap_or("")
            .to_string();
        let section = ablebase_core::EntityKind::from_id(&entity_id)
            .and_then(|k| k.section())
            .unwrap_or_else(|| {
                if entity_id.starts_with("custom/") {
                    "custom"
                } else {
                    "experience"
                }
            });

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
            record_diversity_pick(
                &bref,
                &mut covered_terms,
                &mut selected_tokens,
                &input.bullet_meta,
            );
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
        .filter(|(id, _)| {
            input.pinned.iter().any(|p| p == *id)
                || input
                    .confirmed_skills
                    .as_ref()
                    .is_none_or(|set| set.contains(id.as_str()))
        })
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
        max_skills: Option<usize>,
        used: &'b mut f32,
        skills_section: &'b mut bool,
        heading_counts: &'b mut HashMap<String, usize>,
        included_skills: &'b mut Vec<String>,
        included_skill_objs: &'b mut Vec<&'a Skill>,
        dropped: &'b mut Vec<DroppedItem>,
    }

    /// Try to add one skill. In `fill` mode (the `min_skills` top-up pass) zero scores are
    /// allowed, failures leave no `dropped` entry, and success clears any earlier drop.
    /// Returns whether the skill was added.
    fn try_pack_skill<'a>(
        state: &mut SkillPackState<'a, '_>,
        sid: String,
        score: f32,
        fill: bool,
    ) -> bool {
        let pinned = state.input.pinned.iter().any(|p| p == &sid);
        if score <= 0.0 && !pinned && !fill {
            state.dropped.push(DroppedItem {
                id: sid,
                reason: "zero_score".into(),
            });
            return false;
        }
        let heading = state
            .input
            .rule_ctx
            .skill_headings
            .get(&sid)
            .cloned()
            .unwrap_or_else(|| "Other".into());
        let heading_count = state.heading_counts.get(&heading).copied().unwrap_or(0);
        if !pinned
            && state
                .max_skills
                .is_some_and(|cap| state.included_skills.len() >= cap)
        {
            if !fill {
                state.dropped.push(DroppedItem {
                    id: sid,
                    reason: "skill_section_cap".into(),
                });
            }
            return false;
        }
        match state.input.rule_ctx.gate_skill(
            &sid,
            state.included_skill_objs,
            heading_count,
            &state.input.scores.matched_terms,
            pinned,
        ) {
            ablebase_core::validate::SkillGate::Allow => {}
            ablebase_core::validate::SkillGate::Reject(reason) => {
                if !fill {
                    state.dropped.push(DroppedItem {
                        id: sid,
                        reason: reason.into(),
                    });
                }
                return false;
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
            if let Some(obj) = state.input.rule_ctx.skill_details.get(&sid) {
                state.included_skill_objs.push(obj);
            }
            if fill {
                state.dropped.retain(|d| d.id != sid);
            }
            state.included_skills.push(sid);
            true
        } else {
            if !fill {
                state.dropped.push(DroppedItem {
                    id: sid,
                    reason: "over_budget".into(),
                });
            }
            false
        }
    }

    let mut skills_section = false;
    let mut heading_counts: HashMap<String, usize> = HashMap::new();
    let mut included_skill_objs: Vec<&Skill> = Vec::new();
    {
        let mut skill_state = SkillPackState {
            input: &input,
            budget,
            max_skills,
            used: &mut used,
            skills_section: &mut skills_section,
            heading_counts: &mut heading_counts,
            included_skills: &mut included.skills,
            included_skill_objs: &mut included_skill_objs,
            dropped: &mut dropped,
        };
        for (sid, score) in &skills {
            try_pack_skill(&mut skill_state, sid.clone(), *score, false);
        }
        // `min_skills` top-up: if fewer than the minimum printed, fill from the remaining
        // eligible skills in score order (zero scores allowed) — skipped when tailored
        // confirmation is active so unconfirmed skills are never injected.
        if input.confirmed_skills.is_none() && skill_state.included_skills.len() < min_skill_reserve
        {
            for (sid, score) in &skills {
                if skill_state.included_skills.len() >= min_skill_reserve {
                    break;
                }
                if skill_state.included_skills.iter().any(|s| s == sid) {
                    continue;
                }
                try_pack_skill(&mut skill_state, sid.clone(), *score, true);
            }
        }
    }
    let mut warnings = Vec::new();
    if included.skills.len() < min_skill_reserve {
        if input.confirmed_skills.is_some() {
            warnings.push(format!(
                "skills: printed {} of the {} minimum (presentation.min_skills); \
                 only confirmed or pinned skills are included for tailored builds",
                included.skills.len(),
                min_skill_reserve
            ));
        } else {
            warnings.push(format!(
                "skills: printed {} of the {} minimum (presentation.min_skills); \
                 no more eligible skills fit the rules and page budget",
                included.skills.len(),
                min_skill_reserve
            ));
        }
    }

    // Publications, classes, certifications, then awards, with leftover budget (docs/packer.md)
    let mut out = PackOutput {
        included,
        used_units: used,
        budget_units: budget,
        dropped,
        omitted_required_skills: Vec::new(),
        warnings,
        calibration_version: CALIBRATION_VERSION.into(),
    };
    pack_scored_entities(
        &input.scores,
        &input.pinned,
        |id| ablebase_core::EntityKind::Publication.id_matches(id),
        COST_PUBLICATION,
        &mut used,
        &mut out,
    );
    let class_filter = |id: &str| {
        if !ablebase_core::EntityKind::Class.id_matches(id) {
            return false;
        }
        let pinned = input.pinned.iter().any(|p| p == id);
        input.rule_ctx.is_class_allowed(id, pinned)
    };
    if input.rule_ctx.rules.min_course_number.is_some() {
        for id in input.scores.entity_scores.keys() {
            if ablebase_core::EntityKind::Class.id_matches(id)
                && !input
                    .rule_ctx
                    .is_class_allowed(id, input.pinned.iter().any(|p| p == id))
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
    pack_scored_entities(
        &input.scores,
        &input.pinned,
        |id| ablebase_core::EntityKind::Certification.id_matches(id),
        COST_CERTIFICATION,
        &mut used,
        &mut out,
    );
    pack_scored_entities(
        &input.scores,
        &input.pinned,
        |id| ablebase_core::EntityKind::Award.id_matches(id),
        COST_AWARD,
        &mut used,
        &mut out,
    );
    pack_scored_entities(
        &input.scores,
        &input.pinned,
        |id| {
            id.starts_with("custom/")
                || ablebase_core::EntityKind::Experience.id_matches(id)
                || ablebase_core::EntityKind::Project.id_matches(id)
        },
        COST_ENTITY_HEADER,
        &mut used,
        &mut out,
    );
    // omitted_required_skills is computed post-fit in ablebase-build (canonical).
    out.omitted_required_skills = Vec::new();
    out.used_units = used;
    Ok(out)
}

/// Convenience: score + pack + persist selection for a job with Accept-all confirmation
/// (`accept_matches: true`). Preserves existing `presentation` overrides when overwriting the
/// same selection id.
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
        PackOptions {
            accept_matches: true,
            ..PackOptions::default()
        },
    )
}

#[derive(Debug, Clone, Default)]
pub struct PackOptions {
    pub starter: Option<String>,
    pub strict_fit: bool,
    pub general_skills: bool,
    pub density: Option<Density>,
    pub label: Option<String>,
    pub file_kind: Option<ResumeFileKind>,
    pub enforce_rules: Option<bool>,
    /// See [`ablebase_core::matching::resolve_confirmed_skills`].
    pub accept_matches: bool,
    pub confirmed_skills: Option<Vec<String>>,
}

pub fn pack_job_with_options(
    db: &Db,
    job_id: &str,
    page_target: f32,
    selection_id: Option<&str>,
    options: PackOptions,
) -> Result<PackOutput> {
    Ok(pack_and_fit(
        db,
        job_id,
        page_target,
        selection_id,
        options,
        None::<fn(&LibrarySettings, &Selection) -> Result<NoopOracle>>,
    )?
    .pack)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageMetrics {
    pub page_count: usize,
    pub fill_ratio: Option<f32>,
}

/// Layout measurement seam implemented by the renderer (`ablebase-render`) and bridged by
/// `ablebase-build` (or mocked in `ablebase-optimize` tests).
pub trait PageOracle {
    fn measure(&self, included: &Included) -> Result<PageMetrics>;
}

struct NoopOracle;
impl PageOracle for NoopOracle {
    fn measure(&self, _included: &Included) -> Result<PageMetrics> {
        Ok(PageMetrics {
            page_count: 1,
            fill_ratio: None,
        })
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct FitReport {
    pub page_count: usize,
    pub overflow_pages: usize,
    pub fill_ratio: Option<f32>,
    pub trimmed: Vec<String>,
    pub added: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct PackAndFitOutput {
    pub pack: PackOutput,
    pub fit: Option<FitReport>,
    pub selection: Selection,
    pub scores: ScoreResult,
    pub rule_ctx: ablebase_core::validate::RuleContext,
}

/// Pack a job into a selection and, when `make_oracle` is provided and the draft is not
/// Word-only, run closed-loop PDF fitting and merge `added` / `trimmed` into `pack.dropped`.
pub fn pack_and_fit<O, F>(
    db: &Db,
    job_id: &str,
    page_target: f32,
    selection_id: Option<&str>,
    options: PackOptions,
    make_oracle: Option<F>,
) -> Result<PackAndFitOutput>
where
    O: PageOracle,
    F: FnOnce(&LibrarySettings, &Selection) -> Result<O>,
{
    let mut settings = db.get_settings()?;
    let job = db.get_job(job_id)?;
    let confirmed_skills = ablebase_core::matching::resolve_confirmed_skills(
        db,
        job_id,
        options.accept_matches,
        options.confirmed_skills.as_deref(),
    )?;
    let mut scores =
        ablebase_core::scoring::score_job_confirmed(db, job_id, confirmed_skills.as_deref())?;
    scores.confirmed_none = confirmed_skills.as_ref().is_some_and(Vec::is_empty);
    let (bullet_lengths, bullet_meta) = build_bullet_inputs(db, &scores);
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
    if let Some(enforce_rules) = options.enforce_rules {
        presentation.enforce_rules = Some(enforce_rules);
    } else if job.mode == "general" && presentation.enforce_rules.is_none() {
        // Comprehensive/general builds are non-strict by default: library rule gates still
        // apply during packing, but remaining violations don't fail `pack`.
        presentation.enforce_rules = Some(false);
    }
    if let Some(name) = &options.starter {
        let (outline, _) = ablebase_core::builder::resolve_starter(db, name)?;
        presentation.outline = Some(outline);
    }
    if let Some(o) = &mut presentation.outline {
        o.filling = true;
        o.general_skills = options.general_skills;
        o.unlimited = page_target == 0.0;
        if o.unlimited {
            settings.presentation.max_skills = None;
        }
    }
    let rule_ctx = ablebase_core::validate::RuleContext::load(db, &settings, &presentation)?;
    // Filter before both packing and measured headroom fill. Rules on an
    // entry apply equally to its children, including standalone bullets.
    let records = db.records()?;
    let eligible: HashSet<_> = records
        .iter()
        .filter(|r| {
            let pinned = presentation.pinned_entities.contains(&r.id);
            let has_pinned_bullet = r
                .bullets
                .iter()
                .any(|b| !b.exclude && presentation.pinned_bullets.contains(&b.id));
            !r.excluded()
                && !presentation.hidden.contains(&r.id)
                && rule_ctx.is_class_allowed(&r.id, pinned)
                && (pinned
                    || has_pinned_bullet
                    || presentation
                        .outline
                        .as_ref()
                        .is_none_or(|o| o.sections.iter().any(|s| s.accepts(r, &presentation))))
        })
        .map(|r| r.id.as_str())
        .collect();
    scores
        .entity_scores
        .retain(|id, _| eligible.contains(id.as_str()));
    scores
        .skill_scores
        .retain(|id, _| eligible.contains(id.as_str()));
    scores.bullet_scores.retain(|id, _| {
        !presentation.hidden.contains(id)
            && ablebase_core::BulletRef::entity_id_of(id).is_some_and(|parent| {
                eligible.contains(parent)
                    && (presentation.outline.is_some()
                        || ablebase_core::EntityKind::from_id(parent)
                            .is_some_and(|k| k.has_bullets()))
            })
    });
    for id in &presentation.pinned_entities {
        if eligible.contains(id.as_str()) {
            scores.entity_scores.entry(id.clone()).or_insert(0.0);
        }
    }
    for id in &presentation.pinned_bullets {
        if !presentation.hidden.contains(id)
            && ablebase_core::BulletRef::entity_id_of(id).is_some_and(|parent| {
                eligible.contains(parent)
                    && (presentation.outline.is_some()
                        || ablebase_core::EntityKind::from_id(parent)
                            .is_some_and(|k| k.has_bullets()))
            })
        {
            scores.bullet_scores.entry(id.clone()).or_insert(0.0);
        }
    }
    let mut pinned = presentation.pinned_bullets.clone();
    pinned.extend(presentation.pinned_entities.clone());

    let tailored_confirmed_only = ablebase_core::matching::confirmed_skill_filter(
        options.general_skills || ablebase_core::matching::is_general_job(&job),
        &scores,
        confirmed_skills.as_deref(),
    );

    let mut output = pack_greedy(PackInput {
        page_target: if page_target == 0.0 {
            10000.0
        } else {
            page_target
        },
        scores: scores.clone(),
        pinned,
        bullet_lengths,
        bullet_meta: bullet_meta.clone(),
        layout_scale: layout_budget_scale(
            presentation.density.unwrap_or(settings.render.density),
            settings.render.paper_size,
        ),
        section_order: settings.presentation.section_order.clone(),
        rule_ctx: rule_ctx.clone(),
        confirmed_skills: tailored_confirmed_only,
    })?;
    output
        .warnings
        .splice(0..0, scores.warnings.iter().cloned());

    let created_at = existing
        .as_ref()
        .map(|s| s.created_at.clone())
        .unwrap_or_default();
    let now = ablebase_core::timeutil::now_iso();
    let mut sel = Selection {
        id,
        job_id: job_id.into(),
        label: options.label.or_else(|| {
            existing
                .as_ref()
                .and_then(|selection| selection.label.clone())
        }),
        page_target,
        included: output.included.clone(),
        score_snapshot: Some(serde_json::to_value(&scores).unwrap_or_default()),
        presentation,
        confirmed_skills,
        created_at,
        updated_at: now,
    };
    rule_ctx.require_ok(db, &sel).map_err(|e| match e {
        Error::Conflict(msg) => Error::Pack(msg),
        other => other,
    })?;

    let fit = if let Some(build_oracle) = make_oracle {
        if page_target == 0.0 || sel.presentation.file_kind == Some(ResumeFileKind::Docx) {
            None
        } else {
            let oracle = build_oracle(&settings, &sel)?;
            let general_job =
                options.general_skills || ablebase_core::matching::is_general_job(&job);
            let (report, _) = fit_selection_inner(
                db,
                &mut sel,
                &scores,
                &settings,
                &rule_ctx,
                general_job,
                &bullet_meta,
                &oracle,
            )?;
            if !report.added.is_empty() {
                let added_set: HashSet<&str> = report.added.iter().map(String::as_str).collect();
                output
                    .dropped
                    .retain(|d| !added_set.contains(d.id.as_str()));
            }
            for trimmed_id in &report.trimmed {
                if !output.dropped.iter().any(|d| d.id == *trimmed_id) {
                    output.dropped.push(DroppedItem {
                        id: trimmed_id.clone(),
                        reason: "over_budget".into(),
                    });
                }
            }
            output.included = sel.included.clone();
            Some(report)
        }
    } else {
        None
    };

    if let Some(mut outline) = sel.presentation.outline.take() {
        outline.fill(db, &sel.included, &sel.presentation)?;
        outline.filling = false;
        output
            .warnings
            .extend(ablebase_core::builder::sync(db, &mut sel, &outline)?);
        output.included = sel.included.clone();
        sel.presentation.outline = Some(outline);
        rule_ctx.require_ok(db, &sel)?;
    }
    ablebase_core::builder::save_draft(db, &mut sel, existing.as_ref())?;

    Ok(PackAndFitOutput {
        pack: output,
        fit,
        selection: sel,
        scores,
        rule_ctx,
    })
}

/// Binary-search trim non-pinned bullets using `oracle` while pruning orphaned entities.
pub fn binary_search_trim_bullets(
    base_included: &Included,
    pinned_bullets: &[String],
    target_pages: usize,
    oracle: &dyn PageOracle,
    max_compiles: usize,
) -> (Included, Vec<String>) {
    let pinned_set: HashSet<&str> = pinned_bullets.iter().map(String::as_str).collect();
    let mut kept_pinned = Vec::new();
    let mut trimmable = Vec::new();
    for b in &base_included.bullets {
        if pinned_set.contains(b.as_str()) {
            kept_pinned.push(b.clone());
        } else {
            trimmable.push(b.clone());
        }
    }
    if trimmable.is_empty() {
        return (base_included.clone(), Vec::new());
    }

    let make_candidate = |keep_count: usize| -> Included {
        let keep_set: HashSet<&str> = trimmable
            .iter()
            .take(keep_count)
            .map(String::as_str)
            .chain(kept_pinned.iter().map(String::as_str))
            .collect();
        let mut inc = base_included.clone();
        inc.bullets.retain(|b| keep_set.contains(b.as_str()));
        inc.prune_orphaned_parents();
        inc
    };

    let mut lo = 0usize;
    let mut hi = trimmable.len();
    let mut best = 0usize;
    let mut compiles = 0usize;

    while lo <= hi && compiles < max_compiles {
        let mid = lo + (hi - lo) / 2;
        if mid == trimmable.len() {
            if hi == 0 {
                break;
            }
            hi = mid.saturating_sub(1);
            continue;
        }
        let candidate = make_candidate(mid);
        compiles += 1;
        let fits = oracle
            .measure(&candidate)
            .is_ok_and(|m| m.page_count <= target_pages);
        if fits {
            best = mid;
            lo = mid + 1;
        } else {
            if mid == 0 {
                break;
            }
            hi = mid - 1;
        }
    }

    let trimmed = trimmable[best..].to_vec();
    (make_candidate(best), trimmed)
}

/// Fit an existing saved selection against `oracle` (overflow trim or headroom fill), persisting
/// any `included` changes back to `db`.
pub fn fit_selection_with_oracle(
    db: &Db,
    selection_id: &str,
    scores: &ScoreResult,
    oracle: &dyn PageOracle,
) -> Result<FitReport> {
    let settings = db.get_settings()?;
    let mut sel = db.get_selection(selection_id)?;
    let rule_ctx = ablebase_core::validate::RuleContext::load(db, &settings, &sel.presentation)?;
    // A selection whose job was deleted keeps its stored confirmation.
    let general_job = match db.get_job(&sel.job_id) {
        Ok(job) => ablebase_core::matching::is_general_job(&job),
        Err(Error::NotFound(_)) => false,
        Err(error) => return Err(error),
    };
    let (_, bullet_meta) = build_bullet_inputs(db, scores);
    let (report, changed) = fit_selection_inner(
        db,
        &mut sel,
        scores,
        &settings,
        &rule_ctx,
        general_job,
        &bullet_meta,
        oracle,
    )?;
    if changed {
        db.upsert_selection(sel)?;
    }
    Ok(report)
}

#[allow(clippy::too_many_arguments)]
fn fit_selection_inner(
    db: &Db,
    sel: &mut Selection,
    scores: &ScoreResult,
    settings: &LibrarySettings,
    rule_ctx: &ablebase_core::validate::RuleContext,
    general_job: bool,
    bullet_meta: &BulletMeta,
    oracle: &dyn PageOracle,
) -> Result<(FitReport, bool)> {
    let target_pages = sel.page_target.ceil().max(1.0) as usize;
    let mut doc = oracle.measure(&sel.included)?;

    let mut trimmed = Vec::new();
    let mut added = Vec::new();
    let mut changed = false;

    if doc.page_count > target_pages {
        // Order bullets by marginal utility descending (keeping pinned first) so binary search trims only the weakest tail.
        let scored_input: Vec<(String, f32)> = sel
            .included
            .bullets
            .iter()
            .map(|id| {
                (
                    id.clone(),
                    scores.bullet_scores.get(id).copied().unwrap_or(0.0),
                )
            })
            .collect();
        let scored_bullets: Vec<String> = order_bullets_by_utility(
            scored_input,
            &sel.presentation.pinned_bullets,
            &[],
            bullet_meta,
        )
        .into_iter()
        .map(|(id, _)| id)
        .collect();
        let mut ordered = sel.included.clone();
        ordered.bullets = scored_bullets;

        let (mut fitted, dropped) = binary_search_trim_bullets(
            &ordered,
            &sel.presentation.pinned_bullets,
            target_pages,
            oracle,
            10,
        );
        trimmed.extend(dropped);
        doc = oracle.measure(&fitted)?;

        // If still overflowing, trim trailing non-pinned entities (awards/certs/classes/pubs).
        if doc.page_count > target_pages {
            let pinned_ent: HashSet<&str> = sel
                .presentation
                .pinned_entities
                .iter()
                .map(String::as_str)
                .collect();
            let mut trailing: Vec<(String, f32)> = fitted
                .entities
                .iter()
                .filter(|id| {
                    !pinned_ent.contains(id.as_str())
                        && ablebase_core::EntityKind::from_id(id)
                            .is_some_and(|k| k.is_fit_trailing())
                })
                .map(|id| {
                    (
                        id.clone(),
                        scores.entity_scores.get(id).copied().unwrap_or(0.0),
                    )
                })
                .collect();
            trailing.sort_by(|a, b| {
                a.1.partial_cmp(&b.1)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| b.0.cmp(&a.0))
            });
            for (eid, _) in trailing.into_iter().take(6) {
                if doc.page_count <= target_pages {
                    break;
                }
                fitted.entities.retain(|x| x != &eid);
                trimmed.push(eid);
                if let Ok(next_doc) = oracle.measure(&fitted) {
                    doc = next_doc;
                }
            }
        }
        sel.included = fitted;
        changed = !trimmed.is_empty();
    } else if doc.page_count <= target_pages && doc.fill_ratio.is_some_and(|r| r < 0.84) {
        // Headroom fill: add ranked remaining eligible bullets, then eligible rule-compliant skills.
        let existing_bullets: HashSet<String> = sel.included.bullets.iter().cloned().collect();
        let existing_skills: HashSet<String> = sel.included.skills.iter().cloned().collect();
        let hidden: HashSet<&str> = sel.presentation.hidden.iter().map(String::as_str).collect();

        let extra_bullets: Vec<(String, f32)> = scores
            .bullet_scores
            .iter()
            .filter(|(id, s)| {
                let eid = ablebase_core::BulletRef::entity_id_of(id);
                let parent_ok = eid.is_some_and(|e| {
                    let kind_ok = e.starts_with("custom/")
                        || ablebase_core::EntityKind::from_id(e).is_some_and(|k| {
                            matches!(
                                k,
                                ablebase_core::EntityKind::Experience
                                    | ablebase_core::EntityKind::Project
                                    | ablebase_core::EntityKind::Publication
                            )
                        });
                    let pinned = sel.presentation.pinned_entities.iter().any(|p| p == e);
                    (kind_ok || sel.presentation.outline.is_some())
                        && !hidden.contains(e)
                        && rule_ctx.is_class_allowed(e, pinned)
                });
                **s > 0.0
                    && !existing_bullets.contains(*id)
                    && !hidden.contains(id.as_str())
                    && parent_ok
            })
            .map(|(id, s)| (id.clone(), *s))
            .collect();
        let candidate_bullets: Vec<String> = order_bullets_by_utility(
            extra_bullets,
            &sel.presentation.pinned_bullets,
            &sel.included.bullets,
            bullet_meta,
        )
        .into_iter()
        .take(12)
        .map(|(id, _)| id)
        .collect();

        let push_bullet = |base: &Included, bref: &str| -> Included {
            let mut next = base.clone();
            if let Some(eid) = ablebase_core::BulletRef::entity_id_of(bref) {
                if !next.entities.iter().any(|e| e == eid) {
                    next.entities.push(eid.to_string());
                }
            }
            next.bullets.push(bref.to_string());
            next
        };

        if !candidate_bullets.is_empty() {
            let mut lo = 0usize;
            let mut hi = candidate_bullets.len();
            let mut best = 0usize;
            let mut best_doc: Option<PageMetrics> = None;
            let mut compiles = 0usize;
            while lo <= hi && compiles < 4 {
                let mid = lo + (hi - lo) / 2;
                if mid == 0 {
                    lo = 1;
                    continue;
                }
                let mut cand = sel.included.clone();
                for bref in candidate_bullets.iter().take(mid) {
                    cand = push_bullet(&cand, bref);
                }
                compiles += 1;
                if let Ok(d) = oracle.measure(&cand) {
                    if d.page_count <= target_pages {
                        best = mid;
                        best_doc = Some(d);
                        lo = mid + 1;
                        continue;
                    }
                }
                hi = mid - 1;
            }
            if let Some(next_doc) = best_doc {
                for bref in candidate_bullets.iter().take(best) {
                    sel.included = push_bullet(&sel.included, bref);
                    added.push(bref.clone());
                }
                doc = next_doc;
                changed = true;
            }
            let skip_to = if lo > hi && best < candidate_bullets.len() {
                best + 1
            } else {
                best
            };
            for bref in candidate_bullets.iter().skip(skip_to) {
                if compiles >= 8 {
                    break;
                }
                let cand = push_bullet(&sel.included, bref);
                compiles += 1;
                if let Ok(next_doc) = oracle.measure(&cand) {
                    if next_doc.page_count <= target_pages {
                        doc = next_doc;
                        sel.included = cand;
                        added.push(bref.clone());
                        changed = true;
                    }
                }
            }
        }

        // Fill remaining space with skill chips independently of bullet overflows, obeying all rules.
        let mut skill_heading_counts: HashMap<String, usize> = HashMap::new();
        let mut existing_skill_objs = Vec::new();
        for sid in &sel.included.skills {
            if let Ok(sk) = db.get_skill(sid) {
                let h = resolve_skill_heading(&sk, &sel.presentation, &settings.presentation);
                *skill_heading_counts.entry(h).or_insert(0) += 1;
                existing_skill_objs.push(sk);
            }
        }

        let tailored_confirmed_set = ablebase_core::matching::confirmed_skill_filter(
            general_job,
            scores,
            sel.confirmed_skills.as_deref(),
        );

        let mut extra_skills: Vec<(String, f32)> = scores
            .skill_scores
            .iter()
            .filter(|(id, s)| {
                **s > 0.0
                    && !existing_skills.contains(*id)
                    && !hidden.contains(id.as_str())
                    && tailored_confirmed_set
                        .as_ref()
                        .is_none_or(|allowed| allowed.contains(id.as_str()))
            })
            .map(|(id, s)| (id.clone(), *s))
            .collect();
        extra_skills.sort_by(|a, b| {
            b.1.partial_cmp(&a.1)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.0.cmp(&b.0))
        });

        let (_, max_skills) = ablebase_core::presentation::skill_section_bounds_from_prefs(
            &settings.presentation,
            sel.page_target,
        );
        let mut eligible_skills = Vec::new();
        for (sid, _) in extra_skills {
            if max_skills
                .is_some_and(|cap| sel.included.skills.len() + eligible_skills.len() >= cap)
            {
                break;
            }
            let Ok(sk) = db.get_skill(&sid) else {
                continue;
            };
            if sk.exclude {
                continue;
            }
            let h = resolve_skill_heading(&sk, &sel.presentation, &settings.presentation);
            let heading_count = skill_heading_counts.get(&h).copied().unwrap_or(0);
            let refs: Vec<&Skill> = existing_skill_objs.iter().collect();
            match rule_ctx.gate_skill(&sid, &refs, heading_count, &scores.matched_terms, false) {
                ablebase_core::validate::SkillGate::Allow => {}
                _ => continue,
            }
            *skill_heading_counts.entry(h).or_insert(0) += 1;
            existing_skill_objs.push(sk);
            eligible_skills.push(sid);
        }

        if !eligible_skills.is_empty() && doc.page_count <= target_pages {
            let mut lo = 0usize;
            let mut hi = eligible_skills.len();
            let mut best = 0usize;
            let mut best_doc: Option<PageMetrics> = None;
            let mut compiles = 0usize;
            while lo <= hi && compiles < 6 {
                let mid = lo + (hi - lo) / 2;
                if mid == 0 {
                    lo = 1;
                    continue;
                }
                let mut cand = sel.included.clone();
                cand.skills
                    .extend(eligible_skills.iter().take(mid).cloned());
                compiles += 1;
                if let Ok(d) = oracle.measure(&cand) {
                    if d.page_count <= target_pages {
                        best = mid;
                        best_doc = Some(d);
                        lo = mid + 1;
                        continue;
                    }
                }
                hi = mid - 1;
            }
            if let Some(next_doc) = best_doc {
                for sid in eligible_skills.into_iter().take(best) {
                    sel.included.skills.push(sid.clone());
                    added.push(sid);
                }
                doc = next_doc;
                changed = true;
            }
        }
    }

    rule_ctx.require_ok(db, sel).map_err(|e| match e {
        Error::Conflict(msg) => Error::Pack(msg),
        other => other,
    })?;

    let overflow_pages = doc.page_count.saturating_sub(target_pages);
    Ok((
        FitReport {
            page_count: doc.page_count,
            overflow_pages,
            fill_ratio: doc.fill_ratio,
            trimmed,
            added,
        },
        changed,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ablebase_core::models::{RulesSettings, ScoreResult};
    use std::collections::BTreeMap;

    #[test]
    fn bullet_ref_tie_break_uses_numeric_position() {
        let empty = HashMap::new();
        assert_eq!(
            compare_bullet_refs("experience/x:2", "experience/x:10", &empty),
            std::cmp::Ordering::Less
        );
        assert_eq!(
            compare_bullet_refs("experience/a:1", "experience/b:0", &empty),
            std::cmp::Ordering::Less
        );
    }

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
                required_skills: vec![],
                matched_terms: vec![],
                missing_critical_terms: vec![],
                fit_summary: String::new(),
                low_fit_fallback: false,
                confirmed_none: false,
                embedding_model: None,
                embedding_checksum: None,
                warnings: vec![],
            },
            pinned: vec![],
            bullet_lengths: std::collections::HashMap::new(),
            bullet_meta: BulletMeta::default(),
            layout_scale: 1.0,
            section_order: vec![],
            rule_ctx: ablebase_core::validate::RuleContext::default(),
            confirmed_skills: None,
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
                required_skills: vec![],
                matched_terms: vec![],
                missing_critical_terms: vec![],
                fit_summary: String::new(),
                low_fit_fallback: false,
                confirmed_none: false,
                embedding_model: None,
                embedding_checksum: None,
                warnings: vec![],
            },
            pinned: vec![],
            bullet_lengths: std::collections::HashMap::new(),
            bullet_meta: BulletMeta::default(),
            layout_scale: 1.0,
            section_order: vec![],
            rule_ctx: ablebase_core::validate::RuleContext::default(),
            confirmed_skills: None,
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
                required_skills: vec![],
                matched_terms: vec![],
                missing_critical_terms: vec![],
                fit_summary: String::new(),
                low_fit_fallback: false,
                confirmed_none: false,
                embedding_model: None,
                embedding_checksum: None,
                warnings: vec![],
            },
            pinned: vec![],
            bullet_lengths,
            bullet_meta: BulletMeta::default(),
            layout_scale: 1.0,
            section_order: vec![],
            rule_ctx: ablebase_core::validate::RuleContext::default(),
            confirmed_skills: None,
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

        let mut rule_ctx = ablebase_core::validate::RuleContext {
            rules: RulesSettings {
                max_skills_per_heading: Some(1),
                min_course_number: Some(3000),
                enforce_rules: false, // heading caps apply whenever max_skills_per_heading is set
                ..RulesSettings::default()
            },
            ..Default::default()
        };
        rule_ctx
            .skill_headings
            .insert("skills/lang/python".into(), "Languages".into());
        rule_ctx
            .skill_headings
            .insert("skills/lang/rust".into(), "Languages".into());
        rule_ctx
            .skill_headings
            .insert("skills/tools/docker".into(), "Tools".into());
        rule_ctx
            .course_numbers
            .insert("classes/cs1420".into(), 1420);
        rule_ctx
            .course_numbers
            .insert("classes/cs3520".into(), 3520);

        let out = pack_greedy(PackInput {
            page_target: 1.0,
            scores: ScoreResult {
                engine: "test".into(),
                schema_version: 1,
                bullet_scores: BTreeMap::new(),
                entity_scores,
                skill_scores,
                required_skills: vec![],
                matched_terms: vec![],
                missing_critical_terms: vec![],
                fit_summary: String::new(),
                low_fit_fallback: false,
                confirmed_none: false,
                embedding_model: None,
                embedding_checksum: None,
                warnings: vec![],
            },
            pinned: vec![],
            bullet_lengths: HashMap::new(),
            bullet_meta: BulletMeta::default(),
            layout_scale: 1.0,
            section_order: vec![],
            rule_ctx,
            confirmed_skills: None,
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

    fn skills_input(
        skill_scores: BTreeMap<String, f32>,
        page_target: f32,
        rule_ctx: ablebase_core::validate::RuleContext,
    ) -> PackInput {
        PackInput {
            page_target,
            scores: ScoreResult {
                engine: "test".into(),
                schema_version: 1,
                bullet_scores: BTreeMap::new(),
                entity_scores: BTreeMap::new(),
                skill_scores,
                required_skills: vec![],
                matched_terms: vec![],
                missing_critical_terms: vec![],
                fit_summary: String::new(),
                low_fit_fallback: false,
                confirmed_none: false,
                embedding_model: None,
                embedding_checksum: None,
                warnings: vec![],
            },
            pinned: vec![],
            bullet_lengths: HashMap::new(),
            bullet_meta: BulletMeta::default(),
            layout_scale: 1.0,
            section_order: vec![],
            rule_ctx,
            confirmed_skills: None,
        }
    }

    #[test]
    fn heading_caps_apply_when_set_even_for_comprehensive_page_targets() {
        let mut scores = BTreeMap::new();
        let mut rule_ctx = ablebase_core::validate::RuleContext {
            rules: RulesSettings {
                max_skills_per_heading: Some(2),
                enforce_rules: false,
                ..RulesSettings::default()
            },
            ..Default::default()
        };
        for i in 0..6 {
            let id = format!("skills/lang/{i}");
            scores.insert(id.clone(), 1.0 - i as f32 * 0.1);
            rule_ctx.skill_headings.insert(id, "Languages".into());
        }
        for page_target in [1.0, 4.0] {
            let out =
                pack_greedy(skills_input(scores.clone(), page_target, rule_ctx.clone())).unwrap();
            assert_eq!(out.included.skills.len(), 2, "page_target {page_target}");
            assert!(out
                .dropped
                .iter()
                .any(|d| d.reason == "rule_max_skills_per_heading"));
        }

        // No cap configured: nothing gates (comprehensive builds can list everything).
        rule_ctx.rules.max_skills_per_heading = None;
        rule_ctx.presentation_prefs.min_skills = 1;
        let out = pack_greedy(skills_input(scores, 4.0, rule_ctx)).unwrap();
        assert_eq!(out.included.skills.len(), 6);
    }

    #[test]
    fn min_skills_fills_from_remaining_score_order_then_warns() {
        let mut rule_ctx = ablebase_core::validate::RuleContext::default();
        rule_ctx.presentation_prefs.min_skills = 5;
        rule_ctx.presentation_prefs.max_skills = Some(8);

        // 2 positive + 4 zero-score skills: top-up reaches the minimum in score/id order.
        let mut scores = BTreeMap::new();
        scores.insert("skills/a".to_string(), 0.9);
        scores.insert("skills/b".to_string(), 0.4);
        for id in ["skills/c", "skills/d", "skills/e", "skills/f"] {
            scores.insert(id.to_string(), 0.0);
        }
        let out = pack_greedy(skills_input(scores, 1.0, rule_ctx.clone())).unwrap();
        assert_eq!(
            out.included.skills,
            vec!["skills/a", "skills/b", "skills/c", "skills/d", "skills/e"]
        );
        assert!(out.warnings.is_empty(), "{:?}", out.warnings);
        // Filled skills are no longer reported as zero_score drops; the rest still are.
        assert!(!out.dropped.iter().any(|d| d.id == "skills/c"));
        assert!(out
            .dropped
            .iter()
            .any(|d| d.id == "skills/f" && d.reason == "zero_score"));

        // Fewer eligible skills than the minimum: print what exists and warn.
        let mut few = BTreeMap::new();
        few.insert("skills/a".to_string(), 0.9);
        few.insert("skills/b".to_string(), 0.0);
        let out = pack_greedy(skills_input(few, 1.0, rule_ctx.clone())).unwrap();
        assert_eq!(out.included.skills.len(), 2);
        assert_eq!(out.warnings.len(), 1);
        assert!(out.warnings[0].contains("min_skills"), "{:?}", out.warnings);

        // Rule gates still apply during the top-up (heading cap of 1 leaves 1 printed).
        let mut capped = rule_ctx;
        capped.rules.max_skills_per_heading = Some(1);
        let mut scores = BTreeMap::new();
        for id in ["skills/a", "skills/b", "skills/c"] {
            scores.insert(id.to_string(), 0.0);
            capped
                .skill_headings
                .insert(id.to_string(), "Skills".into());
        }
        scores.insert("skills/a".to_string(), 0.5);
        let out = pack_greedy(skills_input(scores, 1.0, capped)).unwrap();
        assert_eq!(out.included.skills, vec!["skills/a"]);
        assert!(!out.warnings.is_empty());
    }

    #[test]
    fn pack_filters_duplicate_and_unlinked_skills_when_enforcing_rules() {
        let db = Db::open_in_memory().unwrap();
        let mut settings = ablebase_core::models::LibrarySettings::preset("tech-starter").unwrap();
        settings.rules = RulesSettings {
            require_evidence: true,
            max_skills_per_heading: Some(10),
            detect_duplicate_skills: true,
            // Token subsets no longer count as duplicates; overlaps are declared explicitly.
            duplicate_skill_groups: vec![vec![
                "linux".into(),
                "linux administration and shell scripting".into(),
            ]],
            min_course_number: Some(3000),
            enforce_rules: true,
            ..RulesSettings::default()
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
                aliases: vec![],
                case_sensitive: false,
                needs_context: vec![],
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

        // enforce_rules=false drops heading caps; evidence/duplicates/course still gate.
        let relaxed = pack_job_with_options(
            &db,
            "job/ops",
            1.0,
            Some("selection/job/ops-relaxed"),
            PackOptions {
                enforce_rules: Some(false),
                accept_matches: true,
                ..PackOptions::default()
            },
        )
        .unwrap();
        assert!(!relaxed
            .included
            .skills
            .contains(&"skills/languages/unlinked".to_string()));
        assert!(relaxed
            .dropped
            .iter()
            .any(|d| d.id == "tools/platforms/linux" && d.reason == "rule_duplicate_skill"));
    }

    struct MockOracle {
        heavy_bullets: HashSet<String>,
        max_bullets: usize,
        base_fill: Option<f32>,
    }

    impl PageOracle for MockOracle {
        fn measure(&self, included: &Included) -> Result<PageMetrics> {
            let has_heavy = included
                .bullets
                .iter()
                .any(|b| self.heavy_bullets.contains(b));
            let over = has_heavy || included.bullets.len() > self.max_bullets;
            let page_count = if over { 2 } else { 1 };
            let fill_ratio = self.base_fill.map(|base| {
                let extra =
                    included.bullets.len() as f32 * 0.05 + included.skills.len() as f32 * 0.02;
                (base + extra).min(0.98)
            });
            Ok(PageMetrics {
                page_count,
                fill_ratio,
            })
        }
    }

    #[test]
    fn mock_oracle_trims_overflow_and_prunes_orphan_parents() {
        let db = Db::open_in_memory().unwrap();
        db.upsert_job(ablebase_core::models::Job {
            id: "job/m".into(),
            title: Some("Dev".into()),
            company: None,
            source_url: None,
            jd_text: "rust".into(),
            mode: "job".into(),
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_selection(Selection {
            id: "selection/m".into(),
            job_id: "job/m".into(),
            label: None,
            page_target: 1.0,
            included: Included {
                section_order: vec!["experience".into(), "projects".into()],
                entities: vec!["experience/a".into(), "projects/b".into()],
                bullets: vec![
                    "experience/a:0".into(),
                    "projects/b:0".into(),
                    "projects/b:1".into(),
                ],
                skills: vec![],
            },
            score_snapshot: None,
            presentation: ablebase_core::models::PresentationOverrides {
                pinned_bullets: vec!["experience/a:0".into()],
                ..Default::default()
            },
            confirmed_skills: None,
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();

        let mut bullet_scores = BTreeMap::new();
        bullet_scores.insert("experience/a:0".into(), 0.9);
        bullet_scores.insert("projects/b:0".into(), 0.5);
        bullet_scores.insert("projects/b:1".into(), 0.4);
        let scores = ScoreResult {
            engine: "test".into(),
            schema_version: 1,
            bullet_scores,
            entity_scores: BTreeMap::new(),
            skill_scores: BTreeMap::new(),
            required_skills: vec![],
            matched_terms: vec![],
            missing_critical_terms: vec![],
            fit_summary: String::new(),
            low_fit_fallback: false,
            confirmed_none: false,
            embedding_model: None,
            embedding_checksum: None,
            warnings: vec![],
        };

        let oracle = MockOracle {
            heavy_bullets: HashSet::new(),
            max_bullets: 1,
            base_fill: Some(0.9),
        };
        let report = fit_selection_with_oracle(&db, "selection/m", &scores, &oracle).unwrap();
        assert_eq!(report.page_count, 1);
        assert_eq!(report.trimmed, vec!["projects/b:0", "projects/b:1"]);
        let saved = db.get_selection("selection/m").unwrap();
        assert_eq!(saved.included.bullets, vec!["experience/a:0"]);
        // Orphaned `projects/b` was pruned when both of its bullets were trimmed.
        assert_eq!(saved.included.entities, vec!["experience/a"]);
    }

    #[test]
    fn mock_oracle_headroom_fill_respects_confirmed_skills_and_updates_dropped() {
        let db = Db::open_in_memory().unwrap();
        db.upsert_experience(ablebase_core::models::Experience {
            id: "experience/eng".into(),
            title: "Engineer".into(),
            organization: "Acme".into(),
            location: None,
            start_date: None,
            end_date: None,
            employment_type: None,
            notes: None,
            keywords: vec!["rust".into()],
            tags: vec![],
            exclude: false,
            exclude_from_portfolio: None,
            sort_hint: 0,
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_bullet(ablebase_core::models::Bullet {
            id: "experience/eng:0".into(),
            entity_id: "experience/eng".into(),
            entity_kind: "experience".into(),
            position: 0,
            text: "Built Rust APIs".into(),
            exclude: false,
            exclude_from_portfolio: None,
        })
        .unwrap();
        db.upsert_bullet(ablebase_core::models::Bullet {
            id: "experience/eng:1".into(),
            entity_id: "experience/eng".into(),
            entity_kind: "experience".into(),
            position: 1,
            text: "Added Rust CLI tests".into(),
            exclude: false,
            exclude_from_portfolio: None,
        })
        .unwrap();
        for (id, name) in [("skills/rust", "Rust"), ("skills/python", "Python")] {
            db.upsert_skill(Skill {
                id: id.into(),
                name: name.into(),
                category: None,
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
            })
            .unwrap();
        }
        db.upsert_job(ablebase_core::models::Job {
            id: "job/r".into(),
            title: Some("Dev".into()),
            company: None,
            source_url: None,
            jd_text: "Requirements: Rust.".into(),
            mode: "job".into(),
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();

        let out = pack_and_fit(
            &db,
            "job/r",
            1.0,
            None,
            PackOptions {
                accept_matches: true,
                ..Default::default()
            },
            Some(|_: &LibrarySettings, _: &Selection| {
                Ok(MockOracle {
                    heavy_bullets: HashSet::new(),
                    max_bullets: 5,
                    base_fill: Some(0.5),
                })
            }),
        )
        .unwrap();
        // Python was not confirmed for this tailored job, so headroom fill must not inject it.
        assert_eq!(out.selection.included.skills, vec!["skills/rust"]);
        assert!(out
            .selection
            .included
            .bullets
            .contains(&"experience/eng:0".to_string()));
        assert!(out.fit.is_some());
    }

    struct FailingOracle;

    impl PageOracle for FailingOracle {
        fn measure(&self, _included: &Included) -> Result<PageMetrics> {
            Err(Error::Pack("oracle failed".into()))
        }
    }

    #[test]
    fn pack_and_fit_does_not_persist_selection_when_oracle_errors() {
        let db = Db::open_in_memory().unwrap();
        db.upsert_job(ablebase_core::models::Job {
            id: "job/fail".into(),
            title: None,
            company: None,
            source_url: None,
            jd_text: String::new(),
            mode: "general".into(),
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();

        let err = pack_and_fit(
            &db,
            "job/fail",
            1.0,
            None,
            PackOptions::default(),
            Some(|_: &LibrarySettings, _: &Selection| Ok(FailingOracle)),
        )
        .unwrap_err();
        assert!(err.to_string().contains("oracle failed"), "{err}");
        assert!(db.get_selection("selection/job/fail").is_err());
    }

    #[test]
    fn overflow_and_headroom_preserve_diverse_selection_and_pins() {
        let db = Db::open_in_memory().unwrap();
        db.upsert_experience(ablebase_core::models::Experience {
            id: "experience/role".into(),
            title: "Engineer".into(),
            organization: "Acme".into(),
            location: None,
            start_date: Some("2024-01".into()),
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
        let specs = [
            (
                "experience/role:0",
                0,
                "Built Rust backend payment API services",
            ),
            (
                "experience/role:1",
                1,
                "Built Rust backend payment API endpoints",
            ),
            (
                "experience/role:2",
                2,
                "Deployed Kubernetes container clusters on AWS",
            ),
            ("experience/role:3", 3, "Supported weekly release triage"),
        ];
        for (id, pos, text) in specs {
            db.upsert_bullet(ablebase_core::models::Bullet {
                id: id.into(),
                entity_id: "experience/role".into(),
                entity_kind: "experience".into(),
                position: pos,
                text: text.into(),
                exclude: false,
                exclude_from_portfolio: None,
            })
            .unwrap();
        }
        db.upsert_job(ablebase_core::models::Job {
            id: "job/div".into(),
            title: Some("Platform".into()),
            company: None,
            source_url: None,
            jd_text: "Requirements: Rust payment Kubernetes".into(),
            mode: "job".into(),
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();

        let scores = ScoreResult {
            engine: "test".into(),
            schema_version: 1,
            bullet_scores: [
                ("experience/role:0".into(), 0.90),
                ("experience/role:1".into(), 0.88),
                ("experience/role:2".into(), 0.82),
                ("experience/role:3".into(), 0.10),
            ]
            .into_iter()
            .collect(),
            entity_scores: [("experience/role".into(), 0.90)].into_iter().collect(),
            skill_scores: BTreeMap::new(),
            required_skills: vec!["Rust".into(), "Kubernetes".into()],
            matched_terms: vec!["Rust".into(), "Kubernetes".into()],
            missing_critical_terms: vec![],
            fit_summary: String::new(),
            low_fit_fallback: false,
            confirmed_none: false,
            embedding_model: None,
            embedding_checksum: None,
            warnings: vec![],
        };

        // 1. Overflow trimming: 3 packed bullets overflow target=1 (oracle allows max 2 bullets).
        // Pinned bullet :3 (lowest score) and :0 + :2 must survive over near-duplicate :1.
        db.upsert_selection(Selection {
            id: "selection/overflow".into(),
            job_id: "job/div".into(),
            label: None,
            page_target: 1.0,
            included: Included {
                entities: vec!["experience/role".into()],
                bullets: vec![
                    "experience/role:0".into(),
                    "experience/role:1".into(),
                    "experience/role:2".into(),
                    "experience/role:3".into(),
                ],
                ..Default::default()
            },
            score_snapshot: None,
            presentation: ablebase_core::models::PresentationOverrides {
                pinned_bullets: vec!["experience/role:3".into()],
                ..Default::default()
            },
            confirmed_skills: None,
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        let overflow_oracle = MockOracle {
            heavy_bullets: HashSet::new(),
            max_bullets: 3, // keeps pinned :3 + top 2 diverse unpinned (:0 and :2)
            base_fill: Some(0.9),
        };
        let overflow_report =
            fit_selection_with_oracle(&db, "selection/overflow", &scores, &overflow_oracle)
                .unwrap();
        let after_overflow = db.get_selection("selection/overflow").unwrap();
        assert!(after_overflow
            .included
            .bullets
            .contains(&"experience/role:3".to_string()));
        assert!(after_overflow
            .included
            .bullets
            .contains(&"experience/role:0".to_string()));
        assert!(after_overflow
            .included
            .bullets
            .contains(&"experience/role:2".to_string()));
        assert!(
            overflow_report
                .trimmed
                .contains(&"experience/role:1".to_string()),
            "near-duplicate bullet :1 should be trimmed before novel :2: {overflow_report:?}"
        );

        // 2. Headroom fill: start with :0 and headroom (fill_ratio 0.5, max 2 bullets).
        // Headroom must add novel Kubernetes bullet :2 over near-duplicate :1.
        db.upsert_selection(Selection {
            id: "selection/headroom".into(),
            job_id: "job/div".into(),
            label: None,
            page_target: 1.0,
            included: Included {
                entities: vec!["experience/role".into()],
                bullets: vec!["experience/role:0".into()],
                ..Default::default()
            },
            score_snapshot: None,
            presentation: ablebase_core::models::PresentationOverrides::default(),
            confirmed_skills: None,
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        let headroom_oracle = MockOracle {
            heavy_bullets: HashSet::new(),
            max_bullets: 2,
            base_fill: Some(0.5),
        };
        let headroom_report =
            fit_selection_with_oracle(&db, "selection/headroom", &scores, &headroom_oracle)
                .unwrap();
        assert_eq!(headroom_report.added, vec!["experience/role:2".to_string()]);
    }

    #[test]
    fn custom_bullets_do_not_charge_experience_and_uuid_positions_break_ties() {
        let mut positions = HashMap::new();
        positions.insert("custom/a:uuid-z".to_string(), 0);
        positions.insert("custom/a:uuid-a".to_string(), 1);
        let mut bullet_scores = BTreeMap::new();
        bullet_scores.insert("custom/a:uuid-z".into(), 0.8);
        bullet_scores.insert("custom/a:uuid-a".into(), 0.8);

        let out = pack_greedy(PackInput {
            page_target: 1.0,
            scores: ScoreResult {
                engine: "test".into(),
                schema_version: 1,
                bullet_scores,
                entity_scores: [("custom/a".into(), 0.8)].into_iter().collect(),
                skill_scores: BTreeMap::new(),
                required_skills: vec![],
                matched_terms: vec![],
                missing_critical_terms: vec![],
                fit_summary: String::new(),
                low_fit_fallback: false,
                confirmed_none: false,
                embedding_model: None,
                embedding_checksum: None,
                warnings: vec![],
            },
            pinned: vec![],
            bullet_lengths: HashMap::new(),
            bullet_meta: BulletMeta {
                positions,
                ..Default::default()
            },
            layout_scale: 1.0,
            section_order: vec![],
            rule_ctx: ablebase_core::validate::RuleContext::default(),
            confirmed_skills: None,
        })
        .unwrap();
        assert_eq!(
            out.included.bullets,
            vec!["custom/a:uuid-z".to_string(), "custom/a:uuid-a".to_string()]
        );
    }

    #[test]
    fn pinned_zero_lexical_items_omitted_from_scores_still_pack() {
        let out = pack_greedy(PackInput {
            page_target: 1.0,
            scores: ScoreResult {
                engine: "hybrid-jina-reranker-v1-turbo-en-q".into(),
                schema_version: 2,
                bullet_scores: [("experience/a:0".into(), 0.9)].into_iter().collect(),
                entity_scores: BTreeMap::new(),
                skill_scores: BTreeMap::new(),
                required_skills: vec![],
                matched_terms: vec![],
                missing_critical_terms: vec![],
                fit_summary: String::new(),
                low_fit_fallback: false,
                confirmed_none: false,
                embedding_model: Some("jina-reranker-v1-turbo-en-q".into()),
                embedding_checksum: None,
                warnings: vec![],
            },
            pinned: vec![
                "experience/b:3".into(),
                "awards/top".into(),
                "education/bs".into(),
            ],
            bullet_lengths: HashMap::new(),
            bullet_meta: BulletMeta::default(),
            layout_scale: 1.0,
            section_order: vec![],
            rule_ctx: ablebase_core::validate::RuleContext::default(),
            confirmed_skills: None,
        })
        .unwrap();
        assert!(out.included.bullets.contains(&"experience/b:3".to_string()));
        assert!(out.included.entities.contains(&"experience/b".to_string()));
        assert!(out.included.entities.contains(&"awards/top".to_string()));
        assert!(out.included.entities.contains(&"education/bs".to_string()));
    }
}
