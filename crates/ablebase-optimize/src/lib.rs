//! Greedy packer — docs/packer.md

mod generation;
pub use generation::{apply_section_limits, fit_document, select_document};
use std::collections::{HashMap, HashSet};

use ablebase_core::{
    models::{Included, ScoreResult},
    EntityKind, Result,
};

#[derive(Default)]
struct BulletMeta {
    pub positions: HashMap<String, i64>,
    pub tokens: HashMap<String, HashSet<String>>,
    pub jd_terms: HashMap<String, HashSet<String>>,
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

fn build_bullet_inputs<'a>(
    bullets: impl Iterator<Item = &'a ablebase_core::Bullet>,
    scores: &ScoreResult,
) -> BulletMeta {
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
    for b in bullets {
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
                meta.jd_terms.insert(b.id.clone(), covered);
            }
        }
    }
    meta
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

// Rank once, without a second page budget. Section constraints and the
// measured document determine which of these candidates can be printed.
fn rank(scores: ScoreResult, meta: &BulletMeta, confirmed: Option<&[String]>) -> Included {
    let mut ranked = Included::default();
    let mut entities: Vec<_> = scores.entity_scores.into_iter().collect();
    entities.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let mut seen = HashSet::new();
    for (id, _) in &entities {
        if EntityKind::Education.id_matches(id) {
            seen.insert(id.clone());
            ranked.entities.push(id.clone());
        }
    }
    let mut pool: Vec<_> = scores
        .bullet_scores
        .into_iter()
        .filter(|(_, s)| *s > 0.)
        .collect();
    let mut covered = HashSet::new();
    let mut tokens = Vec::new();
    while !pool.is_empty() {
        let index = best_utility_idx(&pool, &covered, &tokens, meta);
        let (id, _) = pool.swap_remove(index);
        if let Some(parent) = ablebase_core::BulletRef::entity_id_of(&id) {
            if seen.insert(parent.to_owned()) {
                ranked.entities.push(parent.to_owned());
            }
        }
        record_diversity_pick(&id, &mut covered, &mut tokens, meta);
        ranked.bullets.push(id);
    }
    // Keep the original tie order across kinds for sections with mixed sources.
    entities.sort_by_key(|(id, _)| match EntityKind::from_id(id) {
        Some(EntityKind::Publication) => 0,
        Some(EntityKind::Class) => 1,
        Some(EntityKind::Certification) => 2,
        Some(EntityKind::Award) => 3,
        _ => 4,
    });
    ranked.entities.extend(
        entities
            .into_iter()
            .filter(|(id, s)| *s > 0. && !seen.contains(id))
            .map(|(id, _)| id),
    );
    let confirmed = confirmed.map(|ids| ids.iter().collect::<HashSet<_>>());
    let mut skills: Vec<_> = scores
        .skill_scores
        .into_iter()
        .filter(|(id, s)| *s > 0. && confirmed.as_ref().is_none_or(|set| set.contains(id)))
        .collect();
    skills.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    ranked.skills = skills.into_iter().map(|(id, _)| id).collect();
    ranked
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageMetrics {
    pub page_count: usize,
    pub fill_ratio: Option<f32>,
}

/// Layout measurement seam implemented by the renderer (`ablebase-render`) and bridged by
/// `ablebase-build` (or mocked in `ablebase-optimize` tests).
pub trait PageOracle<T = Included> {
    fn measure(&self, included: &T) -> Result<PageMetrics>;
}

#[cfg(test)]
mod tests {
    use super::*;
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
    fn novelty_breaks_score_ties_without_discarding_repeated_evidence() {
        let mut meta = BulletMeta::default();
        meta.tokens
            .insert("a".into(), HashSet::from(["sql".into()]));
        meta.tokens
            .insert("b".into(), HashSet::from(["sql".into()]));
        meta.tokens
            .insert("c".into(), HashSet::from(["rust".into()]));
        let pool = vec![("b".into(), 1.), ("c".into(), 1.)];
        let mut covered = HashSet::new();
        let mut tokens = Vec::new();
        record_diversity_pick("a", &mut covered, &mut tokens, &meta);
        assert_eq!(best_utility_idx(&pool, &covered, &tokens, &meta), 1);
    }
}
