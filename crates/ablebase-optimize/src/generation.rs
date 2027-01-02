//! Automatic selection and measured fitting over explicit, immutable evidence.
use super::{build_bullet_inputs, rank, PageMetrics, PageOracle};
use ablebase_core::{
    builder::{Outline, Record},
    document::Document,
    models::{Included, ScoreResult},
    validate::RuleContext,
    EntityKind, Result,
};
use std::collections::HashSet;

pub fn select_document(
    records: &[Record],
    outline: &mut Outline,
    mut scores: ScoreResult,
    confirmed: Option<&[String]>,
    rules: &RuleContext,
    retained: Option<&Document>,
) -> Result<Included> {
    // Exclude ineligible evidence before measuring the novelty of each bullet.
    let mut eligible = HashSet::new();
    for record in records {
        let mut sections = outline
            .sections
            .iter()
            .filter(|s| {
                !s.manual_only
                    && s.accepts(record)
                    && s.max_entries != Some(0)
                    && s.allowed(record, rules)
            })
            .peekable();
        if sections.peek().is_some() {
            eligible.insert(&record.id);
        }
        if sections.any(|s| s.max_bullets != Some(0) && s.per_entry != Some(0)) {
            eligible.extend(record.bullets.iter().filter(|b| !b.exclude).map(|b| &b.id));
        }
    }
    scores.bullet_scores.retain(|k, _| eligible.contains(k));
    scores.entity_scores.retain(|k, _| eligible.contains(k));
    scores.skill_scores.retain(|k, _| eligible.contains(k));
    let bullet_meta = build_bullet_inputs(
        records
            .iter()
            .flat_map(|r| &r.bullets)
            .filter(|b| eligible.contains(&b.id)),
        &scores,
    );
    // The shared greedy pass establishes rank. Only explicit section rules and
    // actual layout measurements constrain the size of a generated document.
    let ranked = rank(scores, &bullet_meta, confirmed);
    outline.fill_records(records, &ranked, rules, retained)?;
    Ok(ranked)
}

// Preserve group and entry headings whenever any child survives the cut.
fn project(doc: &Document, keep: &HashSet<&str>) -> Document {
    let mut candidate = doc.clone();
    for section in &mut candidate.sections {
        if section.hidden {
            continue;
        }
        section.placements.retain_mut(|p| {
            if p.hidden {
                return true;
            }
            p.children.retain(|child| {
                child.manual
                    || child.hidden
                    || child
                        .source_id
                        .as_deref()
                        .is_some_and(|id| keep.contains(id))
            });
            p.manual
                || !p.children.is_empty()
                || p.source_id.as_deref().is_some_and(|id| keep.contains(id))
        });
    }
    candidate
}

fn sources(doc: &Document) -> HashSet<&str> {
    doc.sections
        .iter()
        .flat_map(|s| &s.placements)
        .flat_map(|p| std::iter::once(p).chain(&p.children))
        .filter_map(|p| p.source_id.as_deref())
        .collect()
}

pub fn fit_document(
    doc: Document,
    ranked: &Included,
    oracle: &dyn PageOracle<Document>,
) -> Result<(Document, PageMetrics, Vec<String>)> {
    let target = doc.page_target as usize;
    let full = oracle.measure(&doc)?;
    if target == 0 || full.page_count <= target {
        return Ok((doc, full, vec![]));
    }

    let mut reserved = HashSet::new();
    let mut balanced = HashSet::new();
    for section in &doc.sections {
        let skills: HashSet<_> = section
            .placements
            .iter()
            .filter(|p| p.kind == "skill_group")
            .flat_map(|p| &p.children)
            .filter_map(|p| p.source_id.as_ref())
            .collect();
        let Some(count) = section.skill_target else {
            balanced.extend(skills);
            continue;
        };
        reserved.extend(
            ranked
                .skills
                .iter()
                .filter(|id| skills.contains(id))
                .take(count),
        );
    }
    let visible = sources(&doc);
    let education = EntityKind::Education;
    let mut order: Vec<&str> = std::iter::once("profile")
        .chain(
            ranked
                .skills
                .iter()
                .filter(|id| reserved.contains(*id))
                .map(String::as_str),
        )
        .chain(
            ranked
                .entities
                .iter()
                .filter(|id| education.id_matches(id))
                .map(String::as_str),
        )
        .collect();

    // Give supporting evidence more turns than compact skill labels. An
    // unset target competes throughout fitting, with no minimum or cap.
    let mut skills = ranked.skills.iter().filter(|id| balanced.contains(*id));
    let mut bullets = ranked
        .bullets
        .iter()
        .filter(|id| visible.contains(id.as_str()));
    while let Some(bullet) = bullets.next() {
        if let Some(skill) = skills.next() {
            order.push(skill);
        }
        order.push(bullet);
        if let Some(second) = bullets.next() {
            order.push(second);
        }
    }
    order.extend(skills.map(String::as_str));
    order.extend(
        ranked
            .skills
            .iter()
            .filter(|id| !reserved.contains(*id) && !balanced.contains(*id))
            .chain(
                ranked
                    .entities
                    .iter()
                    .filter(|id| !education.id_matches(id)),
            )
            .map(String::as_str),
    );
    order.retain(|id| visible.contains(id));

    // Find the longest ranked prefix, then try smaller items below the cut.
    let mut lo = 0;
    let mut hi = order.len();
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let candidate = project(&doc, &order[..mid].iter().copied().collect());
        if oracle.measure(&candidate)?.page_count <= target {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    let mut keep: HashSet<_> = order[..lo].iter().copied().collect();
    let mut saved = project(&doc, &keep);
    let mut metrics = oracle.measure(&saved)?;
    // Bound extra compilations for large libraries.
    for &id in order.iter().skip(lo + 1).take(12) {
        if sources(&saved).contains(id) {
            continue;
        }
        keep.insert(id);
        let candidate = project(&doc, &keep);
        let trial = oracle.measure(&candidate)?;
        if trial.page_count <= target {
            saved = candidate;
            metrics = trial;
        } else {
            keep.remove(id);
        }
    }
    let printed = sources(&saved);
    let trimmed = order
        .into_iter()
        .filter(|id| !printed.contains(id))
        .map(str::to_owned)
        .collect();
    Ok((saved, metrics, trimmed))
}

// Refit is the only operation allowed to drop existing automatic choices.
// Charge protected items first, regardless of their display positions.
pub fn apply_section_limits(doc: &mut Document, rules: &RuleContext) {
    use std::collections::HashMap;
    for section in doc.sections.iter_mut().filter(|s| !s.hidden) {
        let mut entries = section.max_entries.unwrap_or(usize::MAX);
        let mut bullets = section.max_bullets.unwrap_or(usize::MAX);
        let per_entry = section.per_entry.unwrap_or(usize::MAX);
        let per_heading = section.max_skills_per_heading.unwrap_or(usize::MAX);
        let mut headings = HashMap::new();
        let mut parents = HashMap::new();
        let mut keep = HashSet::new();
        for protected in [true, false] {
            for p in section.placements.iter().filter(|p| !p.hidden) {
                if p.kind == "skill_group" {
                    let room = headings.entry(&p.fields["title"]).or_insert(per_heading);
                    for c in p
                        .children
                        .iter()
                        .filter(|c| !c.hidden && c.manual == protected)
                    {
                        let eligible = !section.linked_only
                            || c.source_id
                                .as_ref()
                                .is_some_and(|id| rules.linked_skills.contains(id));
                        if protected || (eligible && *room > 0 && entries > 0) {
                            keep.insert(c.id.clone());
                            *room = room.saturating_sub(1);
                            entries = entries.saturating_sub(1);
                        }
                    }
                    continue;
                }
                let pinned = p.manual || p.children.iter().any(|c| c.manual || c.hidden);
                if p.kind == "bullet" {
                    if pinned != protected {
                        continue;
                    }
                    let key = p
                        .source_id
                        .as_deref()
                        .and_then(ablebase_core::BulletRef::entity_id_of)
                        .unwrap_or(&p.id);
                    let room = parents.entry(key).or_insert(per_entry);
                    if !protected && (entries == 0 || bullets == 0 || *room == 0) {
                        continue;
                    }
                    *room = room.saturating_sub(1);
                    bullets = bullets.saturating_sub(1);
                }
                if pinned == protected && (protected || entries > 0) {
                    keep.insert(p.id.clone());
                    entries = entries.saturating_sub(1);
                }
                if !keep.contains(&p.id) {
                    continue;
                }
                let room = parents.entry(&p.id).or_insert(per_entry);
                for c in p
                    .children
                    .iter()
                    .filter(|c| !c.hidden && c.manual == protected)
                {
                    if protected || (*room > 0 && bullets > 0) {
                        keep.insert(c.id.clone());
                        *room = room.saturating_sub(1);
                        bullets = bullets.saturating_sub(1);
                    }
                }
            }
        }
        section.placements.retain_mut(|p| {
            if p.hidden {
                return true;
            }
            p.children.retain(|c| c.hidden || keep.contains(&c.id));
            keep.contains(&p.id)
                || (p.kind == "skill_group" && (p.manual || !p.children.is_empty()))
        });
    }
}
