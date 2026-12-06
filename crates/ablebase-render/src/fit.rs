//! Closed-loop Typst PDF fitting.

use std::collections::{HashMap, HashSet};

use ablebase_core::error::{Error, Result};
use ablebase_core::models::{
    Density, Included, LibrarySettings, PresentationOverrides, Profile, ScoreResult, Skill,
};
use ablebase_core::presentation::resolve_skill_heading;
use ablebase_core::Db;
use serde::Serialize;

use crate::document::{build_document, load_profile};
use crate::typst::{compile_doc, emit_typst, CompiledDoc};

#[derive(Debug, Clone, Serialize)]
pub struct FitReport {
    pub page_count: usize,
    pub overflow_pages: usize,
    pub fill_ratio: Option<f32>,
    pub trimmed: Vec<String>,
    pub added: Vec<String>,
}

pub(crate) fn effective_margin_y_pt(density: Density) -> f64 {
    match density {
        Density::Compact => 0.42 * 72.0,
        Density::Standard => 0.50 * 72.0,
        Density::Spacious => 0.65 * 72.0,
    }
}

fn prune_orphaned_entities(included: &mut Included) {
    let active_parents: HashSet<&str> = included
        .bullets
        .iter()
        .filter_map(|b| ablebase_core::BulletRef::entity_id_of(b))
        .collect();
    included.entities.retain(|id| {
        let needs_bullets =
            ablebase_core::EntityKind::from_id(id).is_some_and(|k| k.requires_included_bullets());
        !needs_bullets || active_parents.contains(id.as_str())
    });
}

pub(crate) struct FitContext<'a> {
    pub db: &'a Db,
    pub profile: &'a Profile,
    pub presentation: &'a PresentationOverrides,
    pub settings: &'a LibrarySettings,
    pub target_pages: usize,
    pub margin_y_pt: f64,
}

pub(crate) fn compile_included_metrics(
    ctx: &FitContext<'_>,
    included: &Included,
    emit_outputs: bool,
) -> Result<(CompiledDoc, Vec<ablebase_core::models::DocumentBlock>)> {
    let doc_model = build_document(
        ctx.db,
        ctx.profile,
        included,
        ctx.presentation,
        ctx.settings,
    )?;
    let source = emit_typst(&doc_model);
    let compiled = compile_doc(&source, ctx.target_pages, ctx.margin_y_pt, emit_outputs)?;
    Ok((compiled, doc_model.document_map))
}

pub(crate) fn binary_search_fit_bullets(
    ctx: &FitContext<'_>,
    base_included: &Included,
    pinned_bullets: &[String],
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
        prune_orphaned_entities(&mut inc);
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
        let fits = compile_included_metrics(ctx, &candidate, false)
            .is_ok_and(|(doc, _)| doc.page_count <= ctx.target_pages);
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

pub(crate) fn map_validation_render(err: Error) -> Error {
    match err {
        Error::Conflict(msg) => Error::Render(msg),
        other => other,
    }
}

/// Bounded closed-loop PDF fitting step used by `build_resume` and CLI/JSON `pack`.
/// Trims overflow via O(log N) Typst passes (pruning orphaned entities) or fills headroom
/// from ranked remaining eligible candidates while respecting `LibrarySettings.rules`.
pub fn fit_selection_pdf(db: &Db, selection_id: &str, scores: &ScoreResult) -> Result<FitReport> {
    let settings = db.get_settings()?;
    let mut sel = db.get_selection(selection_id)?;
    let rule_ctx = ablebase_core::validate::RuleContext::load(db, &settings, &sel.presentation)?;
    let profile = load_profile(db);
    let target_pages = sel.page_target.ceil().max(1.0) as usize;
    let density = sel.presentation.density.unwrap_or(settings.render.density);
    let margin_y_pt = effective_margin_y_pt(density);
    let ctx = FitContext {
        db,
        profile: &profile,
        presentation: &sel.presentation,
        settings: &settings,
        target_pages,
        margin_y_pt,
    };

    let (mut doc, _) = compile_included_metrics(&ctx, &sel.included, false)?;

    let mut trimmed = Vec::new();
    let mut added = Vec::new();
    let mut changed = false;

    if doc.page_count > target_pages {
        // Order bullets by score descending so binary search keeps the highest-scoring prefix.
        let mut scored_bullets = sel.included.bullets.clone();
        scored_bullets.sort_by(|a, b| {
            let sa = scores.bullet_scores.get(a).copied().unwrap_or(0.0);
            let sb = scores.bullet_scores.get(b).copied().unwrap_or(0.0);
            sb.partial_cmp(&sa)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.cmp(b))
        });
        let mut ordered = sel.included.clone();
        ordered.bullets = scored_bullets;

        let (mut fitted, dropped) =
            binary_search_fit_bullets(&ctx, &ordered, &sel.presentation.pinned_bullets, 10);
        trimmed.extend(dropped);
        let (next_doc, _) = compile_included_metrics(&ctx, &fitted, false)?;
        doc = next_doc;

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
                if let Ok((next_doc, _)) = compile_included_metrics(&ctx, &fitted, false) {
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

        let mut extra_bullets: Vec<(String, f32)> = scores
            .bullet_scores
            .iter()
            .filter(|(id, s)| {
                let eid = ablebase_core::BulletRef::entity_id_of(id);
                let parent_ok = eid.is_some_and(|e| {
                    let kind_ok = ablebase_core::EntityKind::from_id(e).is_some_and(|k| {
                        matches!(
                            k,
                            ablebase_core::EntityKind::Experience
                                | ablebase_core::EntityKind::Project
                                | ablebase_core::EntityKind::Publication
                        )
                    });
                    let pinned = sel.presentation.pinned_entities.iter().any(|p| p == e);
                    kind_ok && !hidden.contains(e) && rule_ctx.is_class_allowed(e, pinned)
                });
                **s > 0.0
                    && !existing_bullets.contains(*id)
                    && !hidden.contains(id.as_str())
                    && parent_ok
            })
            .map(|(id, s)| (id.clone(), *s))
            .collect();
        extra_bullets.sort_by(|a, b| {
            b.1.partial_cmp(&a.1)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.0.cmp(&b.0))
        });
        let candidate_bullets: Vec<String> = extra_bullets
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
            let mut best_doc: Option<CompiledDoc> = None;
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
                if let Ok((d, _)) = compile_included_metrics(&ctx, &cand, false) {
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
                if let Ok((next_doc, _)) = compile_included_metrics(&ctx, &cand, false) {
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

        // A selection whose job was deleted keeps its stored confirmation.
        let general_job = match db.get_job(&sel.job_id) {
            Ok(job) => ablebase_core::matching::is_general_job(&job),
            Err(Error::NotFound(_)) => false,
            Err(error) => return Err(error),
        };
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
            let mut best_doc: Option<CompiledDoc> = None;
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
                if let Ok((d, _)) = compile_included_metrics(&ctx, &cand, false) {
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

    rule_ctx
        .require_ok(db, &sel)
        .map_err(map_validation_render)?;

    if changed {
        db.upsert_selection(sel)?;
    }

    let overflow_pages = doc.page_count.saturating_sub(target_pages);
    Ok(FitReport {
        page_count: doc.page_count,
        overflow_pages,
        fill_ratio: doc.fill_ratio,
        trimmed,
        added,
    })
}
