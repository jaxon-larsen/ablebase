//! Local-heuristic scoring — docs/scoring.md

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use crate::db::Db;
use crate::entity::Entity;
use crate::error::Result;
#[cfg(test)]
use crate::matching::{contains_term, is_noise, passage_priority, stop_set};
use crate::matching::{matched_terms, tokenize_bm25, JdMatch, WEIGHT_REQUIRED};
use crate::models::{ScoreResult, ScoringSettings};

/// Reference raw weight so a lone weak hit cannot rescale to 1.0.
const SCORE_REFERENCE: f32 = WEIGHT_REQUIRED as f32;

/// Fixed half-saturation (`raw / (raw + SCORE_REFERENCE)`) keeps scores comparable across candidate types.
fn normalize_map(raw: HashMap<String, f32>) -> BTreeMap<String, f32> {
    raw.into_iter()
        .map(|(k, v)| {
            let n = ((v / (v + SCORE_REFERENCE)) * 1000.0).round() / 1000.0;
            (k, if n == -0.0 { 0.0 } else { n })
        })
        .collect()
}

fn sigmoid(logit: f32) -> f32 {
    1.0 / (1.0 + (-logit).exp())
}

fn rounded_prob(logit: f32) -> f32 {
    let p = ((sigmoid(logit).clamp(0.0, 1.0)) * 1000.0).round() / 1000.0;
    if p == -0.0 {
        0.0
    } else {
        p
    }
}

/// Score library against a job description, treating every matched skill as confirmed.
pub fn score_job(db: &Db, job_id: &str) -> Result<ScoreResult> {
    score_job_confirmed(db, job_id, None)
}

/// Score with an explicit confirmed skill set (see [`crate::matching::resolve_confirmed_skills`]).
/// `None` confirms exactly the matcher's `matched` skills.
pub fn score_job_confirmed(
    db: &Db,
    job_id: &str,
    confirmed: Option<&[String]>,
) -> Result<ScoreResult> {
    let job = db.get_job(job_id)?;
    if job.mode == "general" || job.jd_text.trim().is_empty() {
        return score_general(db);
    }
    let confirmed: Option<HashSet<String>> = confirmed.map(|c| c.iter().cloned().collect());
    score_text(db, &job.jd_text, confirmed.as_ref())
}

fn recency_rank_key(primary: Option<&str>, secondary: Option<&str>) -> (u8, String, String) {
    let norm = |s: Option<&str>| s.map(str::trim).unwrap_or("").to_lowercase();
    let p = norm(primary);
    let s = norm(secondary);
    let tier = if p == "present" || p == "current" {
        0
    } else if !p.is_empty() {
        1
    } else if !s.is_empty() {
        2
    } else {
        3
    };
    (tier, p, s)
}

fn compare_recency_desc(a: &(u8, String, String), b: &(u8, String, String)) -> std::cmp::Ordering {
    a.0.cmp(&b.0)
        .then_with(|| b.1.cmp(&a.1))
        .then_with(|| b.2.cmp(&a.2))
}

fn assign_ranked_scores<T>(
    items: &[(String, T)],
    cmp: impl Fn(&T, &T) -> std::cmp::Ordering,
) -> BTreeMap<String, f32> {
    let mut order: Vec<usize> = (0..items.len()).collect();
    order.sort_by(|&ia, &ib| {
        cmp(&items[ia].1, &items[ib].1).then_with(|| items[ia].0.cmp(&items[ib].0))
    });
    scores_from_rank_order(order.iter().map(|&idx| items[idx].0.clone()).collect())
}

/// Rank each group with `cmp`, then round-robin merge so no single section owns every top slot.
fn assign_interleaved_ranked_scores<T>(
    groups: &[Vec<(String, T)>],
    cmp: impl Fn(&T, &T) -> std::cmp::Ordering,
) -> BTreeMap<String, f32> {
    let mut sorted_groups: Vec<Vec<String>> = groups
        .iter()
        .map(|group| {
            let mut order: Vec<usize> = (0..group.len()).collect();
            order.sort_by(|&ia, &ib| {
                cmp(&group[ia].1, &group[ib].1).then_with(|| group[ia].0.cmp(&group[ib].0))
            });
            order.into_iter().map(|idx| group[idx].0.clone()).collect()
        })
        .collect();
    let mut interleaved: Vec<String> = Vec::new();
    loop {
        let mut progressed = false;
        for group in &mut sorted_groups {
            if group.is_empty() {
                continue;
            }
            interleaved.push(group.remove(0));
            progressed = true;
        }
        if !progressed {
            break;
        }
    }
    scores_from_rank_order(interleaved)
}

fn scores_from_rank_order(order: Vec<String>) -> BTreeMap<String, f32> {
    let total = order.len().max(1) as f32;
    let mut out = BTreeMap::new();
    for (rank, id) in order.into_iter().enumerate() {
        let score = 1.0 - (0.85 * (rank as f32) / total);
        let rounded = ((score * 1000.0).round() / 1000.0).clamp(0.101, 1.0);
        out.insert(id, rounded);
    }
    out
}

type RecencyKey = (u8, String, String);
type EntityMeta = (i64, RecencyKey);
type BulletMeta = (i64, RecencyKey, i64);
/// (sort_hint, backing_links desc, years_tenths desc, started_tier asc, started asc)
type GeneralSkillMeta = (i64, usize, i64, u8, String);

fn score_general(db: &Db) -> Result<ScoreResult> {
    let mut entities: Vec<(String, EntityMeta)> = Vec::new();
    let mut entity_meta: HashMap<String, EntityMeta> = HashMap::new();

    let mut push_entity = |id: String, sort_hint: i64, recency: (u8, String, String)| {
        entity_meta.insert(id.clone(), (sort_hint, recency.clone()));
        entities.push((id, (sort_hint, recency)));
    };

    for e in db.list_experience()? {
        if !e.exclude {
            let rec = recency_rank_key(e.end_date.as_deref(), e.start_date.as_deref());
            push_entity(e.id, e.sort_hint, rec);
        }
    }
    for e in db.list_education()? {
        if !e.exclude {
            let rec = recency_rank_key(e.graduation.as_deref(), None);
            push_entity(e.id, e.sort_hint, rec);
        }
    }
    for p in db.list_projects()? {
        if !p.exclude {
            let rec = recency_rank_key(p.date.as_deref(), None);
            push_entity(p.id, p.sort_hint, rec);
        }
    }
    for a in db.list_awards()? {
        if !a.exclude {
            let rec = recency_rank_key(a.date.as_deref(), None);
            push_entity(a.id, a.sort_hint, rec);
        }
    }
    for c in db.list_certifications()? {
        if !c.exclude {
            let rec = recency_rank_key(c.date.as_deref(), None);
            push_entity(c.id, c.sort_hint, rec);
        }
    }
    for cls in db.list_classes()? {
        if !cls.exclude {
            let rec = recency_rank_key(cls.semester.as_deref(), None);
            push_entity(cls.id, cls.sort_hint, rec);
        }
    }
    for p in db.list_publications()? {
        if !p.exclude {
            let rec = recency_rank_key(p.date.as_deref(), None);
            push_entity(p.id, p.sort_hint, rec);
        }
    }

    for e in db
        .records()?
        .into_iter()
        .filter(|r| r.id.starts_with("custom/") && !r.excluded())
    {
        let rec = recency_rank_key(Some(e.date()), None);
        push_entity(e.id, e.data["sort_hint"].as_i64().unwrap_or(0), rec);
    }
    let active_evidence: HashSet<String> = entity_meta.keys().cloned().collect();
    let mut skill_link_counts: HashMap<String, usize> = HashMap::new();
    for link in db.list_entity_links(None)? {
        if active_evidence.contains(&link.to_id) {
            *skill_link_counts.entry(link.from_id.clone()).or_insert(0) += 1;
        }
        if active_evidence.contains(&link.from_id) {
            *skill_link_counts.entry(link.to_id).or_insert(0) += 1;
        }
    }

    let mut skills: Vec<(String, GeneralSkillMeta)> = Vec::new();
    for s in db.list_skills()? {
        if !s.exclude {
            let links = skill_link_counts.get(&s.id).copied().unwrap_or(0);
            let years_tenths = (s.years.unwrap_or(0.0) * 10.0).round() as i64;
            let started = s
                .started
                .as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_lowercase);
            let (started_tier, started_val) = match started {
                Some(v) => (0u8, v),
                None => (1u8, String::new()),
            };
            skills.push((
                s.id,
                (s.sort_hint, links, years_tenths, started_tier, started_val),
            ));
        }
    }

    // Group bullets by resume section so one present-tense job cannot monopolize
    // the top ranks (and the 1-page pack) ahead of every project.
    let mut exp_bullets: Vec<(String, BulletMeta)> = Vec::new();
    let mut project_bullets: Vec<(String, BulletMeta)> = Vec::new();
    let mut other_bullets: Vec<(String, BulletMeta)> = Vec::new();
    for b in db.list_bullets(None)? {
        if b.exclude {
            continue;
        }
        let Some((hint, rec)) = entity_meta.get(&b.entity_id) else {
            continue;
        };
        let entry = (b.id.clone(), (*hint, rec.clone(), b.position));
        match crate::EntityKind::from_id(&b.entity_id).and_then(|k| k.section()) {
            Some("experience") => exp_bullets.push(entry),
            Some("projects") => project_bullets.push(entry),
            _ => other_bullets.push(entry),
        }
    }

    let cmp_entity = |a: &EntityMeta, b: &EntityMeta| {
        a.0.cmp(&b.0).then_with(|| compare_recency_desc(&a.1, &b.1))
    };
    let cmp_skill = |a: &GeneralSkillMeta, b: &GeneralSkillMeta| {
        a.0.cmp(&b.0)
            .then_with(|| b.1.cmp(&a.1))
            .then_with(|| b.2.cmp(&a.2))
            .then_with(|| a.3.cmp(&b.3))
            .then_with(|| a.4.cmp(&b.4))
    };
    let cmp_bullet = |a: &BulletMeta, b: &BulletMeta| {
        a.0.cmp(&b.0)
            .then_with(|| compare_recency_desc(&a.1, &b.1))
            .then_with(|| a.2.cmp(&b.2))
    };
    let entity_scores = assign_ranked_scores(&entities, cmp_entity);
    let skill_scores = assign_ranked_scores(&skills, cmp_skill);
    let bullet_scores = assign_interleaved_ranked_scores(
        &[exp_bullets, project_bullets, other_bullets],
        cmp_bullet,
    );

    Ok(ScoreResult {
        engine: "local-heuristic".into(),
        schema_version: crate::api::SCHEMA_VERSION,
        bullet_scores,
        entity_scores,
        skill_scores,
        required_skills: vec![],
        matched_terms: vec![],
        missing_critical_terms: vec![],
        fit_summary: "general mode: prioritized by sort_hint, evidence links, and recency".into(),
        low_fit_fallback: false,
        confirmed_none: false,
        embedding_model: None,
        embedding_checksum: None,
        warnings: vec![],
    })
}

/// Non-excluded library entity as seen by tailored scoring.
struct ActiveEntity {
    id: String,
    /// Same text blob used for lexical and embedding scoring.
    text: String,
    /// `Some(prefix)` when the entity renders bullets; prefix is prepended for embedding.
    bullet_prefix: Option<String>,
}

fn active_entities(db: &Db) -> Result<Vec<ActiveEntity>> {
    let mut out = Vec::new();
    let mut add = |entity: Entity, exclude: bool, bullet_prefix: Option<String>| {
        if !exclude {
            out.push(ActiveEntity {
                id: entity.id().to_string(),
                text: entity.scoring_text(),
                bullet_prefix,
            });
        }
    };
    for e in db.list_experience()? {
        let (exclude, prefix) = (e.exclude, format!("{} {}", e.title, e.organization));
        add(Entity::Experience(e), exclude, Some(prefix));
    }
    for p in db.list_projects()? {
        let (exclude, prefix) = (p.exclude, p.name.clone());
        add(Entity::Project(p), exclude, Some(prefix));
    }
    for p in db.list_publications()? {
        let (exclude, prefix) = (p.exclude, p.title.clone());
        add(Entity::Publication(p), exclude, Some(prefix));
    }
    for e in db.list_education()? {
        let exclude = e.exclude;
        add(Entity::Education(e), exclude, None);
    }
    for a in db.list_awards()? {
        let exclude = a.exclude;
        add(Entity::Award(a), exclude, None);
    }
    for c in db.list_certifications()? {
        let exclude = c.exclude;
        add(Entity::Certification(c), exclude, None);
    }
    for c in db.list_classes()? {
        let exclude = c.exclude;
        add(Entity::Class(c), exclude, None);
    }
    let records = db.records()?;
    let skills = records
        .iter()
        .filter(|e| e.preset == "skill" && !e.excluded())
        .map(|e| (e.id.clone(), e.primary()))
        .collect();
    for e in records.iter().filter(|r| !r.excluded()) {
        let extra = e.field_text(&skills);
        if e.id.starts_with("custom/") {
            let kw_text = e.data["keywords"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            out.push(ActiveEntity {
                id: e.id.clone(),
                text: format!(
                    "{} {} {} {} {}",
                    e.primary(),
                    e.data["organization"].as_str().unwrap_or(""),
                    e.data["summary"].as_str().unwrap_or(""),
                    kw_text,
                    extra
                ),
                bullet_prefix: Some(e.primary()),
            });
        } else if let Some(ent) = out.iter_mut().find(|a| a.id == e.id) {
            if !extra.is_empty() {
                ent.text.push(' ');
                ent.text.push_str(&extra);
            }
            if !e.bullets.is_empty() && ent.bullet_prefix.is_none() {
                ent.bullet_prefix = Some(e.primary());
            }
        }
    }
    Ok(out)
}

/// Weight of auxiliary (keyword / notes) hits relative to a direct name match.
const AUX_SCALE: f32 = 0.1;

struct Bm25Index<'a> {
    query: &'a HashMap<String, f32>,
    idf: HashMap<String, f32>,
    avgdl: f32,
}

impl<'a> Bm25Index<'a> {
    fn build(query: &'a HashMap<String, f32>, docs: &[&str]) -> Self {
        if query.is_empty() || docs.is_empty() {
            return Self {
                query,
                idf: HashMap::new(),
                avgdl: 1.0,
            };
        }
        let mut df: HashMap<String, usize> = HashMap::new();
        let mut total_len = 0usize;
        for doc in docs {
            let tokens = tokenize_bm25(doc);
            total_len += tokens.len();
            let unique: HashSet<String> = tokens.into_iter().collect();
            for tok in unique {
                if query.contains_key(&tok) {
                    *df.entry(tok).or_insert(0) += 1;
                }
            }
        }
        let n = docs.len() as f32;
        let idf = query
            .keys()
            .map(|term| {
                let d = df.get(term).copied().unwrap_or(0) as f32;
                let score = (((n - d + 0.5) / (d + 0.5)) + 1.0).ln().max(0.0);
                (term.clone(), score)
            })
            .collect();
        let avgdl = (total_len as f32 / n).max(1.0);
        Self { query, idf, avgdl }
    }

    fn score(&self, text: &str) -> f32 {
        const K1: f32 = 1.2;
        const B: f32 = 0.75;
        const RAW_CAP: f32 = 0.8;
        if self.query.is_empty() {
            return 0.0;
        }
        let tokens = tokenize_bm25(text);
        if tokens.is_empty() {
            return 0.0;
        }
        let dl = tokens.len() as f32;
        let mut tf: HashMap<&str, usize> = HashMap::new();
        for tok in &tokens {
            if self.query.contains_key(tok) {
                *tf.entry(tok.as_str()).or_insert(0) += 1;
            }
        }
        let mut raw = 0.0f32;
        for (term, &count) in &tf {
            let idf = self.idf.get(*term).copied().unwrap_or(0.0);
            let tier_scale = self.query.get(*term).copied().unwrap_or(0.0);
            let f = count as f32;
            let tf_norm = (f * (K1 + 1.0)) / (f + K1 * (1.0 - B + B * (dl / self.avgdl)));
            raw += idf * tf_norm * tier_scale;
        }
        if raw > 0.0 {
            (RAW_CAP * (raw / (raw + 2.0))).min(RAW_CAP)
        } else {
            0.0
        }
    }
}

struct ScoreCtx<'a> {
    wanted: &'a HashMap<String, i32>,
    wanted_set: &'a HashSet<String>,
    aliases: &'a BTreeMap<String, String>,
    bm25: &'a Bm25Index<'a>,
    all_matched: &'a mut BTreeSet<String>,
}

impl ScoreCtx<'_> {
    fn weight(&self, term: &str) -> f32 {
        *self.wanted.get(term).unwrap_or(&0) as f32
    }
}

/// Sum of tier weights for wanted terms found in `text`, plus bounded secondary BM25 overlap.
fn score_text_fields(ctx: &mut ScoreCtx<'_>, text: &str, scale: f32) -> f32 {
    let hits = matched_terms(text, ctx.wanted_set, ctx.aliases);
    let direct: f32 = hits.iter().map(|t| ctx.weight(t) * scale).sum();
    ctx.all_matched.extend(hits);
    direct + ctx.bm25.score(text) * scale
}

fn score_entity_bullets(
    bullets: &[&crate::models::Bullet],
    ctx: &mut ScoreCtx<'_>,
    entity_score: f32,
    bullet_raw: &mut HashMap<String, f32>,
    bullet_own: &mut HashMap<String, f32>,
) {
    let mut best: Option<(String, f32)> = None;
    for b in bullets {
        let own = score_text_fields(ctx, &b.text, 1.0);
        if best.as_ref().is_none_or(|(_, weight)| own > *weight) {
            best = Some((b.id.clone(), own))
        }
        bullet_own.insert(b.id.clone(), own);
        bullet_raw.insert(b.id.clone(), own);
    }
    // An entry header is printed once. Credit only the strongest child for opening
    // the entry, without summing the same term in the header and bullet.
    if let Some((id, own)) = best {
        bullet_raw.insert(id, own.max(entity_score));
    }
}

fn score_text(db: &Db, jd: &str, confirmed: Option<&HashSet<String>>) -> Result<ScoreResult> {
    let settings = db.get_settings()?;
    let scoring = &settings.scoring;
    let mut jd_match = JdMatch::compute(db, scoring, jd)?;
    // Direct skill hits = the confirmed set; lexical fit is computed on it below.
    let skill_weights = jd_match.skill_weights(confirmed);
    if let Some(set) = confirmed {
        jd_match.apply_confirmation(set, &skill_weights);
    }
    let JdMatch {
        aliases,
        stop,
        wanted,
        bm25_query,
        non_boilerplate_jd,
        common_missing_hits,
        ..
    } = jd_match;
    let aliases = &aliases;
    let wanted_set: HashSet<String> = wanted.keys().cloned().collect();

    let entities = active_entities(db)?;
    let active_ids: HashSet<&str> = entities.iter().map(|e| e.id.as_str()).collect();
    let all_bullets = db.list_bullets(None)?;
    let mut bullets_by_entity: HashMap<&str, Vec<&crate::models::Bullet>> = HashMap::new();
    let mut corpus_texts: Vec<&str> = entities.iter().map(|e| e.text.as_str()).collect();
    for b in &all_bullets {
        if !b.exclude && active_ids.contains(b.entity_id.as_str()) {
            corpus_texts.push(b.text.as_str());
            bullets_by_entity
                .entry(b.entity_id.as_str())
                .or_default()
                .push(b);
        }
    }
    let bm25 = Bm25Index::build(&bm25_query, &corpus_texts);

    let mut all_matched: BTreeSet<String> = BTreeSet::new();
    let mut entity_raw: HashMap<String, f32> = HashMap::new();
    let mut bullet_raw: HashMap<String, f32> = HashMap::new();
    let mut bullet_own: HashMap<String, f32> = HashMap::new();
    let mut skill_raw: HashMap<String, f32> = HashMap::new();

    let mut ctx = ScoreCtx {
        wanted: &wanted,
        wanted_set: &wanted_set,
        aliases,
        bm25: &bm25,
        all_matched: &mut all_matched,
    };

    for ent in &entities {
        let e_score = score_text_fields(&mut ctx, &ent.text, 1.0);
        entity_raw.insert(ent.id.clone(), e_score);
        if ent.bullet_prefix.is_some() {
            let ent_bullets = bullets_by_entity
                .get(ent.id.as_str())
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            score_entity_bullets(
                ent_bullets,
                &mut ctx,
                e_score,
                &mut bullet_raw,
                &mut bullet_own,
            );
        }
    }

    // Skills: a confirmed (direct) skill scores its tier weight; keyword / notes hits add a
    // small fraction of their own weights (and are the only signal for unconfirmed skills).
    // Aliases are already applied via the matcher, so bare product names (e.g. IAM → aws iam)
    // count before the lexical-fit gate below.
    let mut direct_skill_ids: HashSet<String> = HashSet::new();
    let mut required_skills: Vec<String> = Vec::new();
    let mut lexical_fit: i32 = 0;
    for s in db.list_skills()? {
        if s.exclude {
            continue;
        }
        let canon_name = crate::matching::canonicalize(&s.name, aliases);
        let name_weight = skill_weights.get(&s.id).copied().unwrap_or(0);
        let mut kw_hits = matched_terms(&s.keywords.join(" "), &wanted_set, aliases);
        let mut note_hits = matched_terms(s.notes.as_deref().unwrap_or(""), &wanted_set, aliases);
        kw_hits.remove(&canon_name);
        note_hits.remove(&canon_name);
        note_hits.retain(|t| !kw_hits.contains(t));

        let kw_sum: f32 = kw_hits.iter().map(|t| ctx.weight(t)).sum();
        let note_sum: f32 = note_hits.iter().map(|t| ctx.weight(t)).sum();
        if name_weight > 0 {
            direct_skill_ids.insert(s.id.clone());
            lexical_fit += name_weight;
            if name_weight >= WEIGHT_REQUIRED {
                required_skills.push(s.id.clone());
            }
            ctx.all_matched.insert(canon_name);
        }
        ctx.all_matched.extend(kw_hits);
        ctx.all_matched.extend(note_hits);
        skill_raw.insert(
            s.id,
            name_weight as f32 + AUX_SCALE * (kw_sum + 0.25 * note_sum),
        );
    }

    let mut missing: BTreeSet<String> = wanted
        .iter()
        .filter(|(t, w)| **w >= 3 && !all_matched.contains(*t) && !stop.contains(t.as_str()))
        .map(|(t, _)| t.clone())
        .collect();
    for term_low in common_missing_hits {
        if !all_matched.contains(&term_low) {
            missing.insert(term_low);
        }
    }

    let fit_threshold = i32::from(scoring.lexical_fit_threshold);
    if fit_threshold > 0 && lexical_fit < fit_threshold {
        let mut general = score_general(db)?;
        general.matched_terms = all_matched.into_iter().collect();
        general.missing_critical_terms = missing.into_iter().collect();
        general.fit_summary = format!(
            "Low lexical fit ({lexical_fit} < {fit_threshold}); using general-mode ranking."
        );
        general.low_fit_fallback = true;
        return Ok(general);
    }

    let matched: Vec<String> = all_matched.into_iter().collect();

    let mut bullet_scores = normalize_map(bullet_raw);
    let bullet_own_scores = normalize_map(bullet_own);
    let mut entity_scores = normalize_map(entity_raw);
    let mut skill_scores = normalize_map(skill_raw);

    let mut warnings: Vec<String> = Vec::new();
    let semantic_enabled = crate::embed::embeddings_allowed();
    let (engine, embedding_model, embedding_checksum, fit_extra) = if !semantic_enabled {
        (
            "local-heuristic".to_string(),
            None,
            None,
            " Lexical ranking active.".to_string(),
        )
    } else {
        // Blend into copies so a mid-run failure cannot leave half-blended scores behind.
        let mut blended = (bullet_scores.clone(), entity_scores.clone());
        match embed_and_blend(
            db,
            &non_boilerplate_jd,
            scoring,
            &entities,
            &bullets_by_entity,
            &direct_skill_ids,
            &mut blended.0,
            &bullet_own_scores,
            &mut blended.1,
        ) {
            Ok((id, checksum)) => {
                (bullet_scores, entity_scores) = blended;
                let fit_extra = format!(" Hybrid reranking active ({id}).");
                (format!("hybrid-{id}"), Some(id), Some(checksum), fit_extra)
            }
            Err(reason) => {
                let note = lexical_fallback_note(&reason);
                warnings.push(note.clone());
                (
                    "local-heuristic".to_string(),
                    None,
                    None,
                    format!(" {note}"),
                )
            }
        }
    };

    blend_sparse_skills_with_general(db, scoring, &direct_skill_ids, &mut skill_scores)?;

    Ok(ScoreResult {
        engine,
        schema_version: crate::api::SCHEMA_VERSION,
        bullet_scores,
        entity_scores,
        skill_scores,
        required_skills,
        fit_summary: format!(
            "Matched {} vocabulary terms across candidate evidence.{fit_extra}",
            matched.len()
        ),
        low_fit_fallback: false,
        confirmed_none: false,
        matched_terms: matched,
        missing_critical_terms: missing.into_iter().collect(),
        embedding_model,
        embedding_checksum,
        warnings,
    })
}

fn lexical_fallback_note(reason: &str) -> String {
    format!("Lexical-only fallback: embeddings unavailable ({reason}); evidence ranked by keyword matches only.")
}

/// Load the configured ML reranker and blend sigmoid relevance scores into bullets & entities.
/// Returns `(model_id, checksum)`; the error is the human-readable load/rerank failure.
#[allow(clippy::too_many_arguments)]
fn embed_and_blend(
    db: &Db,
    jd_query: &str,
    scoring: &ScoringSettings,
    entities: &[ActiveEntity],
    bullets_by_entity: &HashMap<&str, Vec<&crate::models::Bullet>>,
    confirmed_or_matched_skills: &HashSet<String>,
    bullet_scores: &mut BTreeMap<String, f32>,
    bullet_own_scores: &BTreeMap<String, f32>,
    entity_scores: &mut BTreeMap<String, f32>,
) -> std::result::Result<(String, String), String> {
    // Test hook (`test_env::fail_embeddings_guard`); always `None` outside tests.
    if let Some(reason) = crate::test_env::forced_embedding_failure() {
        return Err(reason.to_string());
    }
    let tier = crate::embed::active_tier();
    crate::embed::with_global(tier, |reranker| {
        blend_with_reranker(
            reranker,
            db,
            jd_query,
            scoring,
            entities,
            bullets_by_entity,
            confirmed_or_matched_skills,
            bullet_scores,
            bullet_own_scores,
            entity_scores,
        )?;
        Ok((
            reranker.model_id().to_string(),
            reranker.checksum().to_string(),
        ))
    })
}

/// Fade for the general-mode blend: strongest with zero direct skill-name hits.
/// Knots at 0 / 1 / 2 hits come from settings; 3+ → 0. Low-fit JDs use the
/// lexical_fit general fallback instead of inventing ranks at zero direct hits.
fn sparse_fade(direct_hits: usize, fade_pcts: [u8; 3]) -> f32 {
    let pct = match direct_hits {
        0 => fade_pcts[0],
        1 => fade_pcts[1],
        2 => fade_pcts[2],
        _ => 0,
    };
    f32::from(pct.min(100)) / 100.0
}

/// When few skills are named in the JD, blend toward the general-mode skill ranking:
/// `final = (1-w)*job + w*general`, `w = sparse_blend_pct/100 * fade(direct_hits)`.
/// Direct lexical hits are never modified.
fn blend_sparse_skills_with_general(
    db: &Db,
    scoring: &ScoringSettings,
    direct_skill_ids: &HashSet<String>,
    skill_scores: &mut BTreeMap<String, f32>,
) -> Result<()> {
    let w = (scoring.sparse_blend_pct.min(100) as f32 / 100.0)
        * sparse_fade(direct_skill_ids.len(), scoring.sparse_fade_pcts);
    if w <= 0.0 {
        return Ok(());
    }
    for (id, gen_score) in score_general(db)?.skill_scores {
        if direct_skill_ids.contains(&id) {
            continue;
        }
        let job = skill_scores.get(&id).copied().unwrap_or(0.0);
        let blended = (((1.0 - w) * job + w * gen_score) * 1000.0).round() / 1000.0;
        if blended > 0.0 {
            skill_scores.insert(id, blended);
        }
    }
    Ok(())
}

const CROSS_ENCODER_PROMOTE_FLOOR: f32 = 0.65;
const CROSS_ENCODER_PROMOTE_CAP: f32 = 0.18;
const RERANK_FULL_LIMIT: usize = 80;
const RERANK_SHORTLIST_TOP: usize = 60;

/// Blend one lexical score with cross-encoder probability `p = sigmoid(logit)`.
/// Zero-lexical entries promote only when `p >= 0.65` and are capped at `0.18`.
fn blend_lex_rerank(lex: f32, p: f32, lex_w: f32, rerank_w: f32) -> Option<f32> {
    let blended = if lex <= 0.0 {
        if p < CROSS_ENCODER_PROMOTE_FLOOR {
            return None;
        }
        (rerank_w * p).min(CROSS_ENCODER_PROMOTE_CAP)
    } else {
        lex_w * lex + rerank_w * p
    };
    (blended > 0.0).then(|| (blended * 1000.0).round() / 1000.0)
}

/// Blend every lexical score with its reranker probability, dropping entries that fall out
/// and promoting strong semantic-only entries not already present.
///
/// `own_lex` (when set) gates the zero-lexical threshold/cap so inherited-only bullet scores
/// cannot bypass the promotion ceiling.
fn blend_reranked(
    scores: &mut BTreeMap<String, f32>,
    probs: &BTreeMap<String, f32>,
    own_lex: Option<&BTreeMap<String, f32>>,
    lex_w: f32,
    rerank_w: f32,
) {
    for (k, lex_full) in scores.clone() {
        let p = probs.get(&k).copied().unwrap_or(0.0);
        let lex_for_blend = match own_lex {
            Some(own) if own.get(&k).copied().unwrap_or(0.0) <= 0.0 => 0.0,
            _ => lex_full,
        };
        match blend_lex_rerank(lex_for_blend, p, lex_w, rerank_w) {
            Some(v) => scores.insert(k, v),
            None => scores.remove(&k),
        };
    }
    for (k, p) in probs {
        if !scores.contains_key(k) {
            if let Some(v) = blend_lex_rerank(0.0, *p, lex_w, rerank_w) {
                scores.insert(k.clone(), v);
            }
        }
    }
}

fn shortlist_bullets(
    all_bullets: &[(String, String, String)], // (bullet_id, entity_id, text)
    bullet_scores: &BTreeMap<String, f32>,
    linked_entities: &HashSet<String>,
) -> Vec<(String, String)> {
    if all_bullets.len() <= RERANK_FULL_LIMIT {
        return all_bullets
            .iter()
            .map(|(id, _, text)| (id.clone(), text.clone()))
            .collect();
    }
    let mut ranked: Vec<(&str, &str, &str, f32)> = all_bullets
        .iter()
        .map(|(id, eid, text)| {
            (
                id.as_str(),
                eid.as_str(),
                text.as_str(),
                bullet_scores.get(id).copied().unwrap_or(0.0),
            )
        })
        .collect();
    ranked.sort_by(|a, b| {
        b.3.partial_cmp(&a.3)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.0.cmp(b.0))
    });
    let mut kept: HashSet<&str> = HashSet::new();
    let mut out = Vec::new();
    for &(id, _, text, _) in ranked.iter().take(RERANK_SHORTLIST_TOP) {
        if kept.insert(id) {
            out.push((id.to_string(), text.to_string()));
        }
    }
    for &(id, eid, text, _) in &ranked {
        if linked_entities.contains(eid) && kept.insert(id) {
            out.push((id.to_string(), text.to_string()));
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn blend_with_reranker(
    reranker: &crate::embed::Reranker,
    db: &Db,
    jd_query: &str,
    scoring: &ScoringSettings,
    entities: &[ActiveEntity],
    bullets_by_entity: &HashMap<&str, Vec<&crate::models::Bullet>>,
    confirmed_or_matched_skills: &HashSet<String>,
    bullet_scores: &mut BTreeMap<String, f32>,
    bullet_own_scores: &BTreeMap<String, f32>,
    entity_scores: &mut BTreeMap<String, f32>,
) -> std::result::Result<(), String> {
    let db_err = |e: crate::Error| e.to_string();
    let rerank_w = f32::from(scoring.embed_weight_pct.min(100)) / 100.0;
    let lex_w = 1.0 - rerank_w;

    let mut all_bullet_items: Vec<(String, String, String)> = Vec::new();
    let mut entity_items: Vec<(String, String)> = Vec::new();
    for ent in entities {
        if let Some(prefix) = &ent.bullet_prefix {
            if let Some(bullets) = bullets_by_entity.get(ent.id.as_str()) {
                for b in bullets {
                    let key = b.id.clone();
                    bullet_scores.entry(key.clone()).or_insert(0.0);
                    all_bullet_items.push((key, ent.id.clone(), format!("{prefix} | {}", b.text)));
                }
            }
        }
        entity_items.push((ent.id.clone(), ent.text.clone()));
    }

    let linked_entities: HashSet<String> = db
        .list_entity_links(None)
        .map_err(db_err)?
        .into_iter()
        .filter_map(|link| {
            if confirmed_or_matched_skills.contains(&link.from_id) {
                Some(link.to_id)
            } else if confirmed_or_matched_skills.contains(&link.to_id) {
                Some(link.from_id)
            } else {
                None
            }
        })
        .collect();
    let bullet_items = shortlist_bullets(&all_bullet_items, bullet_scores, &linked_entities);

    let docs: Vec<String> = bullet_items
        .iter()
        .chain(entity_items.iter())
        .map(|(_, text)| text.clone())
        .collect();
    let logits = reranker.rerank(jd_query, &docs)?;
    if logits.len() != docs.len() {
        return Err(format!(
            "rerank count mismatch {} vs {}",
            logits.len(),
            docs.len()
        ));
    }
    let mut logit_iter = logits.into_iter();
    let prob_bullet: BTreeMap<String, f32> = bullet_items
        .iter()
        .map(|(k, _)| (k.clone(), rounded_prob(logit_iter.next().unwrap_or(-20.0))))
        .collect();
    let prob_entity: BTreeMap<String, f32> = entity_items
        .iter()
        .map(|(k, _)| (k.clone(), rounded_prob(logit_iter.next().unwrap_or(-20.0))))
        .collect();

    blend_reranked(
        bullet_scores,
        &prob_bullet,
        Some(bullet_own_scores),
        lex_w,
        rerank_w,
    );
    blend_reranked(entity_scores, &prob_entity, None, lex_w, rerank_w);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::*;

    #[test]
    fn scores_python_bullet_higher() {
        let _env = crate::test_env::lexical_only_guard();
        let db = Db::open_in_memory().unwrap();
        db.upsert_experience(Experience {
            id: "experience/demo".into(),
            title: "Intern".into(),
            organization: "Acme".into(),
            location: None,
            start_date: None,
            end_date: None,
            employment_type: None,
            notes: None,
            keywords: vec!["python".into(), "etl".into()],
            tags: vec![],
            exclude: false,
            exclude_from_portfolio: None,
            sort_hint: 0,
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_bullet(Bullet {
            id: "experience/demo:0".into(),
            entity_id: "experience/demo".into(),
            entity_kind: "experience".into(),
            position: 0,
            text: "Built Python ETL pipelines".into(),
            exclude: false,
            exclude_from_portfolio: None,
        })
        .unwrap();
        db.upsert_bullet(Bullet {
            id: "experience/demo:1".into(),
            entity_id: "experience/demo".into(),
            entity_kind: "experience".into(),
            position: 1,
            text: "Filed paperwork at the front desk".into(),
            exclude: false,
            exclude_from_portfolio: None,
        })
        .unwrap();
        db.upsert_job(Job {
            id: "job/demo".into(),
            title: Some("DE".into()),
            company: None,
            source_url: None,
            jd_text: "Requirements: must have Python and ETL experience.".into(),
            mode: "job".into(),
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();

        let s = score_job(&db, "job/demo").unwrap();
        let a = s
            .bullet_scores
            .get("experience/demo:0")
            .copied()
            .unwrap_or(0.0);
        let b = s
            .bullet_scores
            .get("experience/demo:1")
            .copied()
            .unwrap_or(0.0);
        assert!(a > b, "python bullet should outrank paperwork ({a} vs {b})");
    }

    #[test]
    fn contains_term_handles_multibyte_punctuation() {
        // en-dash and non-ASCII must not panic on byte-index search
        assert!(contains_term("Python – ETL pipelines", "python"));
        assert!(contains_term("built with PostgreSQL", "postgresql"));
        assert!(!contains_term("javascript", "java")); // boundary check
    }

    #[test]
    fn neutral_defaults_do_not_penalize_non_tech_or_inject_tech_missing() {
        let _env = crate::test_env::lexical_only_guard();
        let db = Db::open_in_memory().unwrap();
        let mut settings = LibrarySettings::default();
        // Keep tailored path so we assert absolute scale (not general fallback ranks).
        settings.scoring.lexical_fit_threshold = 0;
        settings.scoring.sparse_blend_pct = 0;
        db.upsert_settings(&settings).unwrap();
        db.upsert_experience(Experience {
            id: "experience/community".into(),
            title: "Community Coordinator".into(),
            organization: "Local Group".into(),
            location: None,
            start_date: None,
            end_date: None,
            employment_type: None,
            notes: None,
            keywords: vec!["python".into(), "outreach".into()],
            tags: vec!["volunteer".into()],
            exclude: false,
            exclude_from_portfolio: None,
            sort_hint: 0,
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_bullet(Bullet {
            id: "experience/community:0".into(),
            entity_id: "experience/community".into(),
            entity_kind: "experience".into(),
            position: 0,
            text: "Managed volunteer outreach and data tracking".into(),
            exclude: false,
            exclude_from_portfolio: None,
        })
        .unwrap();
        db.upsert_job(Job {
            id: "job/nonprofit".into(),
            title: Some("Program Manager".into()),
            company: None,
            source_url: None,
            jd_text: "Software engineer data AI outreach coordination required.".into(),
            mode: "job".into(),
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();

        let s = score_job(&db, "job/nonprofit").unwrap();
        let score = s
            .bullet_scores
            .get("experience/community:0")
            .copied()
            .unwrap_or(0.0);
        assert!(
            score > 0.0 && score < 1.0,
            "keyword-only evidence must stay below absolute 1.0, got {score}"
        );
        assert!(
            !s.missing_critical_terms.contains(&"ai".to_string()),
            "neutral defaults must not inject hardcoded COMMON_TECH terms: {:?}",
            s.missing_critical_terms
        );
    }

    #[test]
    fn absolute_scale_keeps_aux_only_skills_below_direct_name_hits() {
        let _env = crate::test_env::lexical_only_guard();
        let db = Db::open_in_memory().unwrap();
        let mut settings = LibrarySettings::default();
        settings.scoring.sparse_blend_pct = 0;
        settings.scoring.lexical_fit_threshold = 0;
        db.upsert_settings(&settings).unwrap();
        db.upsert_skill(Skill {
            id: "skills/python".into(),
            name: "Python".into(),
            category: Some("languages".into()),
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
        db.upsert_skill(Skill {
            id: "skills/speaking".into(),
            name: "Public Speaking".into(),
            category: Some("other".into()),
            skill_kind: "skill".into(),
            years: None,
            started: None,
            notes: None,
            keywords: vec!["communication".into()],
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
        db.upsert_job(Job {
            id: "job/weak".into(),
            title: None,
            company: None,
            source_url: None,
            jd_text: "Requirements: excellent communication skills.".into(),
            mode: "job".into(),
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        let s = score_job(&db, "job/weak").unwrap();
        let speaking = s.skill_scores["skills/speaking"];
        assert!(
            speaking <= 0.15,
            "aux-only skill must not inflate near 1.0, got {speaking}"
        );
        assert!(
            s.skill_scores.get("skills/python").copied().unwrap_or(0.0) == 0.0,
            "unnamed Python must stay at 0 without sparse blend"
        );
    }

    fn flagged_skill(id: &str, name: &str, case_sensitive: bool, needs_context: &[&str]) -> Skill {
        Skill {
            id: id.into(),
            name: name.into(),
            category: Some("languages".into()),
            skill_kind: "skill".into(),
            years: None,
            started: None,
            notes: None,
            keywords: vec![],
            tags: vec![],
            aliases: vec![],
            case_sensitive,
            needs_context: needs_context.iter().map(|s| (*s).to_string()).collect(),
            exclude: false,
            exclude_from_portfolio: None,
            sort_hint: 0,
            created_at: String::new(),
            updated_at: String::new(),
        }
    }

    fn job(db: &Db, id: &str, jd: &str) {
        db.upsert_job(Job {
            id: id.into(),
            title: None,
            company: None,
            source_url: None,
            jd_text: jd.into(),
            mode: "job".into(),
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
    }

    #[test]
    fn ambiguous_short_skills_use_skill_flags_not_engine_rules() {
        let _env = crate::test_env::lexical_only_guard();
        let db = Db::open_in_memory().unwrap();
        let mut settings = LibrarySettings::default();
        settings.scoring.sparse_blend_pct = 0;
        settings.scoring.lexical_fit_threshold = 0;
        db.upsert_settings(&settings).unwrap();
        db.upsert_skill(flagged_skill("skills/go", "Go", true, &[]))
            .unwrap();
        db.upsert_skill(flagged_skill("skills/ai", "AI", true, &[]))
            .unwrap();
        db.upsert_skill(flagged_skill(
            "skills/r",
            "R",
            true,
            &["statistics", "statistical"],
        ))
        .unwrap();

        job(
            &db,
            "job/prose",
            "Requirements: ready to go tomorrow; ai-ish vibes; R&D team; r stats.",
        );
        let s = score_job(&db, "job/prose").unwrap();
        for id in ["skills/go", "skills/ai", "skills/r"] {
            assert_eq!(
                s.skill_scores.get(id).copied().unwrap_or(0.0),
                0.0,
                "{id}: {s:?}"
            );
        }
        let proposal = crate::matching::match_job(&db, "job/prose").unwrap();
        assert!(proposal.matched.is_empty(), "{proposal:?}");
        let unresolved: Vec<&str> = proposal
            .unresolved
            .iter()
            .map(|i| i.skill_id.as_str())
            .collect();
        assert!(
            unresolved.contains(&"skills/go") && unresolved.contains(&"skills/r"),
            "{proposal:?}"
        );

        job(
            &db,
            "job/tech",
            "Requirements: Go services, AI tooling, and R for statistical modeling.",
        );
        let s = score_job(&db, "job/tech").unwrap();
        for id in ["skills/go", "skills/ai", "skills/r"] {
            assert!(
                s.skill_scores[id] == 0.5,
                "{id} should be a required hit: {s:?}"
            );
        }
    }

    #[test]
    fn confirmed_set_drives_direct_hits_and_lexical_fit() {
        let _env = crate::test_env::lexical_only_guard();
        let db = Db::open_in_memory().unwrap();
        let mut settings = LibrarySettings::default();
        settings.scoring.sparse_blend_pct = 0;
        settings.scoring.lexical_fit_threshold = 2;
        db.upsert_settings(&settings).unwrap();
        db.upsert_skill(flagged_skill("skills/go", "Go", true, &[]))
            .unwrap();
        db.upsert_skill(flagged_skill("skills/python", "Python", false, &[]))
            .unwrap();
        db.upsert_skill(flagged_skill("skills/rust", "Rust", false, &[]))
            .unwrap();
        job(&db, "job/x", "Requirements: Python. You will go far.");

        // Accept-all: Python matched, Go unresolved (lowercase prose).
        let auto = score_job(&db, "job/x").unwrap();
        assert!(
            !auto.fit_summary.contains("Low lexical fit"),
            "{}",
            auto.fit_summary
        );
        assert_eq!(
            auto.skill_scores.get("skills/go").copied().unwrap_or(0.0),
            0.0
        );

        // Rejecting Python leaves no direct hits: general fallback.
        let none = score_job_confirmed(&db, "job/x", Some(&[])).unwrap();
        assert!(
            none.fit_summary.contains("Low lexical fit"),
            "{}",
            none.fit_summary
        );

        // A hand-added skill absent from the JD counts as required and flips back to tailored.
        let rust: Vec<String> = vec!["skills/rust".into()];
        let added = score_job_confirmed(&db, "job/x", Some(&rust)).unwrap();
        assert!(
            !added.fit_summary.contains("Low lexical fit"),
            "{}",
            added.fit_summary
        );
        assert!(added.skill_scores["skills/rust"] == 0.5, "{added:?}");
        assert_eq!(added.required_skills, rust);

        // Explicitly confirming the unresolved Go counts it at its passage weight.
        let go: Vec<String> = vec!["skills/go".into(), "skills/python".into()];
        let both = score_job_confirmed(&db, "job/x", Some(&go)).unwrap();
        assert!(both.skill_scores["skills/go"] > 0.0, "{both:?}");
    }

    /// The fit gate in `score_text` runs on lexical direct-hit weights and returns before any
    /// embedding work, so the fallback decision cannot depend on whether a model loads. Only
    /// the lexical-only path is exercised here: clearing the env flag would race parallel tests.
    #[test]
    fn low_lexical_fit_falls_back_to_general_mode() {
        let _env = crate::test_env::lexical_only_guard();
        let db = Db::open_in_memory().unwrap();
        let mut settings = LibrarySettings::default();
        settings.scoring.lexical_fit_threshold = 1;
        settings.scoring.sparse_blend_pct = 0;
        db.upsert_settings(&settings).unwrap();
        db.upsert_skill(Skill {
            id: "skills/python".into(),
            name: "Python".into(),
            category: Some("languages".into()),
            skill_kind: "skill".into(),
            years: Some(3.0),
            started: Some("2020".into()),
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
        db.upsert_skill(Skill {
            id: "skills/speaking".into(),
            name: "Public Speaking".into(),
            category: Some("other".into()),
            skill_kind: "skill".into(),
            years: Some(1.0),
            started: Some("2024".into()),
            notes: None,
            keywords: vec!["communication".into()],
            tags: vec![],
            aliases: vec![],
            case_sensitive: false,
            needs_context: vec![],
            exclude: false,
            exclude_from_portfolio: None,
            sort_hint: 5,
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_job(Job {
            id: "job/weak".into(),
            title: None,
            company: None,
            source_url: None,
            jd_text: "We need a great communicator for community outreach.".into(),
            mode: "job".into(),
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();

        let lex = score_job(&db, "job/weak").unwrap();
        assert!(
            lex.fit_summary.contains("Low lexical fit"),
            "expected general fallback summary: {}",
            lex.fit_summary
        );
        assert_eq!(lex.engine, "local-heuristic");
        assert!(lex.embedding_model.is_none());
        assert!(
            lex.skill_scores["skills/python"] > lex.skill_scores["skills/speaking"],
            "general order should prefer backed Python over Speaking: {:?}",
            lex.skill_scores
        );
    }

    #[test]
    fn bare_cloud_product_aliases_count_toward_lexical_fit() {
        let _env = crate::test_env::lexical_only_guard();
        let db = Db::open_in_memory().unwrap();
        let settings = LibrarySettings::preset("tech-starter").unwrap();
        db.upsert_settings(&settings).unwrap();
        db.upsert_skill(Skill {
            id: "skills/aws-iam".into(),
            name: "AWS IAM".into(),
            category: Some("platforms".into()),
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
        db.upsert_job(Job {
            id: "job/aws".into(),
            title: None,
            company: None,
            source_url: None,
            jd_text: "Requirements: IAM, S3, and Cognito experience.".into(),
            mode: "job".into(),
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        let s = score_job(&db, "job/aws").unwrap();
        assert!(
            !s.fit_summary.contains("Low lexical fit"),
            "IAM alias should prevent false general fallback: {}",
            s.fit_summary
        );
        assert!(
            s.skill_scores["skills/aws-iam"] == 0.5,
            "direct IAM→AWS IAM hit should score high: {:?}",
            s.skill_scores
        );
    }

    #[test]
    fn general_mode_interleaves_project_bullets_with_current_experience() {
        let db = Db::open_in_memory().unwrap();
        db.upsert_experience(Experience {
            id: "experience/current".into(),
            title: "Current Role".into(),
            organization: "NowCo".into(),
            location: None,
            start_date: Some("2025-01".into()),
            end_date: Some("present".into()),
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
        for position in 0..4 {
            db.upsert_bullet(Bullet {
                id: format!("experience/current:{position}"),
                entity_id: "experience/current".into(),
                entity_kind: "experience".into(),
                position,
                text: format!("Experience bullet {position}"),
                exclude: false,
                exclude_from_portfolio: None,
            })
            .unwrap();
        }
        for (id, name) in [("projects/alpha", "Alpha"), ("projects/beta", "Beta")] {
            db.upsert_project(crate::models::Project {
                id: id.into(),
                name: name.into(),
                project_type: None,
                status: None,
                date: Some("2024-06".into()),
                url: None,
                github: None,
                notes: None,
                keywords: vec![],
                tags: vec![],
                exclude: false,
                exclude_from_portfolio: None,
                sort_hint: 5,
                created_at: String::new(),
                updated_at: String::new(),
            })
            .unwrap();
            db.upsert_bullet(Bullet {
                id: format!("{id}:0"),
                entity_id: id.into(),
                entity_kind: "project".into(),
                position: 0,
                text: format!("{name} bullet"),
                exclude: false,
                exclude_from_portfolio: None,
            })
            .unwrap();
        }
        db.upsert_job(Job {
            id: "job/general".into(),
            title: Some("General".into()),
            company: None,
            source_url: None,
            jd_text: String::new(),
            mode: "general".into(),
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();

        let s = score_job(&db, "job/general").unwrap();
        let exp0 = s.bullet_scores["experience/current:0"];
        let proj_a = s.bullet_scores["projects/alpha:0"];
        let proj_b = s.bullet_scores["projects/beta:0"];
        let exp3 = s.bullet_scores["experience/current:3"];
        assert!(
            proj_a > exp3 && proj_b > exp3,
            "project bullets must outrank later experience bullets after interleave: {:?}",
            s.bullet_scores
        );
        assert!(
            exp0 >= proj_a && proj_a >= proj_b,
            "round-robin keeps first experience bullet at or above first projects: {:?}",
            s.bullet_scores
        );
    }

    #[test]
    fn general_mode_prioritizes_sort_hint_recency_and_skips_excluded_parent_bullets() {
        let db = Db::open_in_memory().unwrap();
        db.upsert_experience(Experience {
            id: "experience/older".into(),
            title: "Older Role".into(),
            organization: "OldCo".into(),
            location: None,
            start_date: Some("2022-01".into()),
            end_date: Some("2023-01".into()),
            employment_type: None,
            notes: None,
            keywords: vec![],
            tags: vec![],
            exclude: false,
            exclude_from_portfolio: None,
            sort_hint: 2,
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_experience(Experience {
            id: "experience/primary".into(),
            title: "Primary Role".into(),
            organization: "NewCo".into(),
            location: None,
            start_date: Some("2025-01".into()),
            end_date: Some("present".into()),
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
        db.upsert_experience(Experience {
            id: "experience/hidden".into(),
            title: "Hidden Role".into(),
            organization: "SecretCo".into(),
            location: None,
            start_date: None,
            end_date: None,
            employment_type: None,
            notes: None,
            keywords: vec![],
            tags: vec![],
            exclude: true,
            exclude_from_portfolio: None,
            sort_hint: 0,
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_bullet(Bullet {
            id: "experience/primary:0".into(),
            entity_id: "experience/primary".into(),
            entity_kind: "experience".into(),
            position: 0,
            text: "First bullet".into(),
            exclude: false,
            exclude_from_portfolio: None,
        })
        .unwrap();
        db.upsert_bullet(Bullet {
            id: "experience/hidden:0".into(),
            entity_id: "experience/hidden".into(),
            entity_kind: "experience".into(),
            position: 0,
            text: "Should be skipped".into(),
            exclude: false,
            exclude_from_portfolio: None,
        })
        .unwrap();
        db.upsert_job(Job {
            id: "job/general".into(),
            title: Some("General".into()),
            company: None,
            source_url: None,
            jd_text: String::new(),
            mode: "general".into(),
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();

        let s = score_job(&db, "job/general").unwrap();
        let primary = s.entity_scores["experience/primary"];
        let older = s.entity_scores["experience/older"];
        assert!(primary > older && older > 0.1);
        assert!(s.bullet_scores.contains_key("experience/primary:0"));
        assert!(!s.bullet_scores.contains_key("experience/hidden:0"));
    }

    #[test]
    fn direct_skill_name_matches_beat_unmentioned_notes_and_keyword_hits() {
        let _env = crate::test_env::lexical_only_guard();
        let db = Db::open_in_memory().unwrap();
        let settings = LibrarySettings::preset("tech-starter").unwrap();
        db.upsert_settings(&settings).unwrap();

        db.upsert_experience(Experience {
            id: "experience/backend".into(),
            title: "Backend Intern".into(),
            organization: "Acme".into(),
            location: None,
            start_date: Some("2025-05".into()),
            end_date: Some("present".into()),
            employment_type: None,
            notes: None,
            keywords: vec![
                "python".into(),
                "go".into(),
                "sql".into(),
                "postgresql".into(),
                "docker".into(),
                "git".into(),
                "linux".into(),
                "pytest".into(),
                "aws".into(),
            ],
            tags: vec![],
            exclude: false,
            exclude_from_portfolio: None,
            sort_hint: 0,
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();

        let direct_skills = [
            ("skills/languages/python", "Python", "languages"),
            ("skills/languages/go", "Go", "languages"),
            ("skills/languages/sql", "SQL", "languages"),
            ("tools/databases/postgresql", "PostgreSQL", "databases"),
            ("tools/developer-tools/docker", "Docker", "developer-tools"),
            ("tools/developer-tools/git", "Git", "developer-tools"),
            ("tools/platforms/linux", "Linux", "platforms"),
            ("tools/developer-tools/pytest", "Pytest", "developer-tools"),
            ("tools/platforms/aws", "AWS", "platforms"),
        ];
        for (id, name, cat) in direct_skills {
            db.upsert_skill(Skill {
                id: id.into(),
                name: name.into(),
                category: Some(cat.into()),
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
            db.upsert_entity_link(EntityLink {
                from_id: id.into(),
                to_id: "experience/backend".into(),
                rel: "skills".into(),
            })
            .unwrap();
        }

        let incidental_skills = [
            (
                "tools/editors-agents/neovim",
                "Neovim",
                "tools",
                Some("Editor with automated keybindings"),
                vec!["automation", "linux", "git"],
            ),
            (
                "tools/developer-tools/cmake",
                "CMake",
                "developer-tools",
                Some("Build system generator"),
                vec!["build automation", "automation"],
            ),
            (
                "tools/analytics/matplotlib",
                "Matplotlib",
                "analytics",
                Some("Python plotting library"),
                vec!["python", "data visualization"],
            ),
            (
                "tools/analytics/pandas",
                "Pandas",
                "analytics",
                Some("Python tabular data library"),
                vec!["python", "sql"],
            ),
            (
                "skills/languages/powershell",
                "PowerShell",
                "languages",
                Some("Scripting and automation shell"),
                vec!["automation", "linux"],
            ),
        ];
        for (id, name, cat, notes, kws) in &incidental_skills {
            db.upsert_skill(Skill {
                id: (*id).into(),
                name: (*name).into(),
                category: Some((*cat).into()),
                skill_kind: "tool".into(),
                years: None,
                started: None,
                notes: notes.map(str::to_string),
                keywords: kws.iter().map(|s| (*s).to_string()).collect(),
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
            db.upsert_entity_link(EntityLink {
                from_id: (*id).into(),
                to_id: "experience/backend".into(),
                rel: "skills".into(),
            })
            .unwrap();
        }

        db.upsert_job(Job {
            id: "job/backend".into(),
            title: Some("Software Engineer Intern".into()),
            company: None,
            source_url: None,
            jd_text: "Responsibilities:\n- Build automated backend services with Go, Docker, Git, Linux.\nRequirements:\n- Experience with Python, SQL, PostgreSQL, Pytest, and AWS.".into(),
            mode: "job".into(),
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();

        let s = score_job(&db, "job/backend").unwrap();
        let min_direct = direct_skills
            .iter()
            .map(|(id, _, _)| {
                *s.skill_scores.get(*id).unwrap_or_else(|| {
                    panic!(
                        "direct skill {id} missing from scores: {:?}",
                        s.skill_scores
                    )
                })
            })
            .fold(f32::INFINITY, f32::min);
        let max_incidental = incidental_skills
            .iter()
            .map(|(id, _, _, _, _)| s.skill_scores.get(*id).copied().unwrap_or(0.0))
            .fold(0.0_f32, f32::max);
        assert!(
            min_direct > max_incidental,
            "every direct JD skill ({min_direct}) must outscore every unmentioned skill ({max_incidental}): {:?}",
            s.skill_scores
        );
    }

    #[test]
    fn required_skills_outscore_preferred_and_current_role_gets_no_recency_nudge() {
        let _env = crate::test_env::lexical_only_guard();
        let db = Db::open_in_memory().unwrap();
        let settings = LibrarySettings::preset("tech-starter").unwrap();
        db.upsert_settings(&settings).unwrap();

        for (id, end_date) in [
            ("experience/current", Some("present")),
            ("experience/past", Some("2024-05")),
        ] {
            db.upsert_experience(Experience {
                id: id.into(),
                title: "Engineer".into(),
                organization: "Acme".into(),
                location: None,
                start_date: Some("2024-01".into()),
                end_date: end_date.map(str::to_string),
                employment_type: None,
                notes: None,
                keywords: vec!["python".into()],
                tags: vec![],
                exclude: false,
                exclude_from_portfolio: None,
                sort_hint: 0,
                created_at: String::new(),
                updated_at: String::new(),
            })
            .unwrap();
            db.upsert_bullet(Bullet {
                id: format!("{id}:0"),
                entity_id: id.into(),
                entity_kind: "experience".into(),
                position: 0,
                text: "Built Python automation services".into(),
                exclude: false,
                exclude_from_portfolio: None,
            })
            .unwrap();
        }
        for (id, name, cat, linked_to) in [
            ("skills/languages/go", "Go", "languages", None),
            (
                "skills/ai-ml/machine-learning",
                "Machine Learning",
                "ai-ml",
                Some("experience/current"),
            ),
        ] {
            db.upsert_skill(Skill {
                id: id.into(),
                name: name.into(),
                category: Some(cat.into()),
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
            if let Some(eid) = linked_to {
                db.upsert_entity_link(EntityLink {
                    from_id: id.into(),
                    to_id: eid.into(),
                    rel: "skills".into(),
                })
                .unwrap();
            }
        }
        db.upsert_job(Job {
            id: "job/bonus".into(),
            title: Some("Backend".into()),
            company: None,
            source_url: None,
            jd_text: "Requirements: Python, Go.\nBonus: Machine Learning.".into(),
            mode: "job".into(),
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();

        let s = score_job(&db, "job/bonus").unwrap();
        assert!(
            s.skill_scores["skills/languages/go"] > s.skill_scores["skills/ai-ml/machine-learning"],
            "required Go must beat bonus Machine Learning: {:?}",
            s.skill_scores
        );
        assert_eq!(s.required_skills, vec!["skills/languages/go".to_string()]);
        assert_eq!(
            s.bullet_scores["experience/current:0"], s.bullet_scores["experience/past:0"],
            "tailored scoring has no recency nudge: {:?}",
            s.bullet_scores
        );
    }

    #[test]
    fn rd_not_r_sparse_jd_no_inflation_filler_stripped_and_aws_alias_matches() {
        let _env = crate::test_env::lexical_only_guard();
        let db = Db::open_in_memory().unwrap();
        let mut settings = LibrarySettings::preset("tech-starter").unwrap();
        // Isolate lexical behavior (R&D vs "R"); sparse blend is covered separately.
        settings.scoring.sparse_blend_pct = 0;
        db.upsert_settings(&settings).unwrap();

        for (id, name, keywords, notes) in [
            ("skills/r", "R", vec!["statistical computing"], None),
            ("skills/python", "Python", vec!["scripting"], None),
            (
                "skills/aws-iam",
                "AWS IAM",
                vec!["security", "access"],
                Some("Configured policies and test training accounts in lab environments"),
            ),
            ("skills/aws", "AWS", vec!["cloud"], None),
        ] {
            db.upsert_skill(Skill {
                id: id.into(),
                name: name.into(),
                category: Some("tools".into()),
                skill_kind: "skill".into(),
                years: Some(1.0),
                started: Some("2024".into()),
                notes: notes.map(str::to_string),
                keywords: keywords.into_iter().map(str::to_string).collect(),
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

        // Sparse JD with "R&D", "Amazon Web Services", and filler words ("data", "intern", "software").
        db.upsert_job(Job {
            id: "job/sparse".into(),
            title: Some("Software Test Intern".into()),
            company: Some("Defense Lab".into()),
            source_url: None,
            jd_text: "Seeking a software engineering intern for our R&D team. \
                      Work on test environments, security sets, data verification, \
                      and Amazon Web Services deployments. Preferred: Kubernetes."
                .into(),
            mode: "job".into(),
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();

        let s = score_job(&db, "job/sparse").unwrap();
        assert_eq!(
            s.skill_scores.get("skills/r").copied().unwrap_or(0.0),
            0.0,
            "R&D must not match skill 'R': {:?}",
            s.skill_scores
        );
        assert!(
            s.skill_scores["skills/aws"] > s.skill_scores["skills/aws-iam"]
                && s.skill_scores["skills/aws"] >= 0.2,
            "'Amazon Web Services' should match 'AWS' as a direct name hit: {:?}",
            s.skill_scores
        );
        assert!(
            s.skill_scores["skills/aws-iam"] < 0.2,
            "incidental note/keyword hit in sparse JD must stay below direct skill scores: {:?}",
            s.skill_scores
        );
        for filler in ["data", "intern", "software"] {
            assert!(
                !s.missing_critical_terms.iter().any(|t| t == filler),
                "filler term '{filler}' should not appear in missing_critical_terms: {:?}",
                s.missing_critical_terms
            );
        }
    }

    #[test]
    fn general_mode_prioritizes_well_backed_core_skills_and_scores_coursework() {
        let _env = crate::test_env::lexical_only_guard();
        let db = Db::open_in_memory().unwrap();
        let settings = LibrarySettings::preset("tech-starter").unwrap();
        db.upsert_settings(&settings).unwrap();

        db.upsert_project(Project {
            id: "projects/alpha".into(),
            name: "Alpha".into(),
            project_type: None,
            status: None,
            date: Some("2024".into()),
            url: None,
            github: None,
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
        db.upsert_project(Project {
            id: "projects/beta".into(),
            name: "Beta".into(),
            project_type: None,
            status: None,
            date: Some("2025".into()),
            url: None,
            github: None,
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

        db.upsert_skill(Skill {
            id: "skills/python".into(),
            name: "Python".into(),
            category: Some("languages".into()),
            skill_kind: "skill".into(),
            years: Some(3.0),
            started: Some("2023".into()),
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
        for p in ["projects/alpha", "projects/beta"] {
            db.upsert_entity_link(EntityLink {
                from_id: "skills/python".into(),
                to_id: p.into(),
                rel: "skills".into(),
            })
            .unwrap();
        }

        db.upsert_skill(Skill {
            id: "skills/niche-2026".into(),
            name: "Quantum Computing".into(),
            category: Some("other".into()),
            skill_kind: "skill".into(),
            years: Some(0.5),
            started: Some("2026".into()),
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
        db.upsert_entity_link(EntityLink {
            from_id: "skills/niche-2026".into(),
            to_id: "projects/beta".into(),
            rel: "skills".into(),
        })
        .unwrap();

        db.upsert_class(Class {
            id: "classes/cs2600".into(),
            code: "CS 2600".into(),
            name: "Discrete Structures".into(),
            semester: None,
            institution: Some("UVU".into()),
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
        db.upsert_bullet(Bullet {
            id: "classes/cs2600:0".into(),
            entity_id: "classes/cs2600".into(),
            entity_kind: "class".into(),
            position: 0,
            text: "Proved graph invariants".into(),
            exclude: false,
            exclude_from_portfolio: None,
        })
        .unwrap();

        let s = score_general(&db).unwrap();
        assert!(
            s.skill_scores["skills/python"] > s.skill_scores["skills/niche-2026"],
            "multi-year/multi-link Python should outrank newer 1-link skill in general mode: {:?}",
            s.skill_scores
        );
        assert!(
            s.bullet_scores["classes/cs2600:0"] > 0.,
            "coursework is available to starters that opt in: {:?}",
            s.bullet_scores
        );
    }

    #[test]
    fn passage_priority_ignores_long_body_text_and_labels_short_headings() {
        let scoring = ScoringSettings::default();
        let long_body = "Candidates must hold a required degree and meet the minimum bar for \
                         collaboration across multiple teams and time zones daily";
        assert!(long_body.len() >= 90);
        assert_eq!(passage_priority(long_body, "context", &scoring), "context");
        assert_eq!(
            passage_priority(long_body, "preferred", &scoring),
            "preferred"
        );
        assert_eq!(
            passage_priority("Requirements:", "context", &scoring),
            "required"
        );
        assert_eq!(
            passage_priority(
                "Requirements: Python, SQL, Bash, Go, Pytest, FastAPI, Pydantic, Docker, Linux, Git, Kubernetes",
                "context",
                &scoring
            ),
            "required"
        );
        assert_eq!(
            passage_priority("Bonus: Rust", "required", &scoring),
            "preferred"
        );
        assert_eq!(
            passage_priority("Responsibilities:", "required", &scoring),
            "context"
        );
        assert_eq!(
            passage_priority("About Us", "required", &scoring),
            "context"
        );
        for heading in [
            "Equal Opportunity Employer",
            "EEO Statement",
            "Compensation",
            "Salary Range",
            "Perks",
            "How to Apply",
            "Who We Are",
            "Why Join Us",
            "Benefits",
        ] {
            assert_eq!(
                passage_priority(heading, "required", &scoring),
                "boilerplate",
                "{heading}"
            );
        }
        assert_eq!(
            passage_priority(
                "Benefits of using Rust in safety-critical distributed telemetry infrastructure",
                "required",
                &scoring
            ),
            "required"
        );
        assert_eq!(
            passage_priority(
                "Requirements: Rust, telemetry, and competitive salary knowledge",
                "context",
                &scoring
            ),
            "required"
        );
    }

    #[test]
    fn stop_terms_are_case_insensitive_and_drive_noise() {
        let scoring = ScoringSettings {
            stop_terms: vec!["Kubernetes".into()],
            ..ScoringSettings::default()
        };
        let stop = stop_set(&scoring);
        assert!(is_noise("kubernetes", &stop));
        assert!(!is_noise("python", &stop));
        assert!(!is_noise("go", &stop));
        assert!(is_noise("x", &stop));
    }

    #[test]
    fn sparse_fade_steps_down_with_direct_hits() {
        let fade = ScoringSettings::default().sparse_fade_pcts;
        assert!((sparse_fade(0, fade) - 1.0).abs() < 1e-6);
        assert!((sparse_fade(1, fade) - 0.6).abs() < 1e-6);
        assert!((sparse_fade(2, fade) - 0.3).abs() < 1e-6);
        assert_eq!(sparse_fade(3, fade), 0.0);
        assert_eq!(sparse_fade(10, fade), 0.0);
    }

    #[test]
    fn zero_lexical_blend_respects_cross_encoder_floor_and_ceiling() {
        let rerank_w = 0.3;
        let lex_w = 0.7;
        // Weak cross-encoder probability (< 0.65) must not enter via uncapped blend.
        assert_eq!(blend_lex_rerank(0.0, 0.64, lex_w, rerank_w), None);
        // Strong cross-encoder probability (>= 0.65) is capped at 0.18.
        let promoted = blend_lex_rerank(0.0, 0.9, lex_w, rerank_w).unwrap();
        assert!(promoted <= CROSS_ENCODER_PROMOTE_CAP + 1e-6);
        assert!((promoted - (rerank_w * 0.9).min(CROSS_ENCODER_PROMOTE_CAP)).abs() < 1e-6);
        // Lexical hit blends normally and can exceed the zero-lexical cap.
        let mixed = blend_lex_rerank(0.8, 0.9, lex_w, rerank_w).unwrap();
        assert!(mixed > CROSS_ENCODER_PROMOTE_CAP);
    }

    #[test]
    fn bullet_shortlist_keeps_top_60_and_confirmed_linked_entities() {
        let all: Vec<(String, String, String)> = (0..90)
            .map(|i| {
                let eid = if i == 89 {
                    "experience/linked"
                } else {
                    "experience/other"
                };
                (
                    format!("experience/b:{i}"),
                    eid.into(),
                    format!("Bullet {i}"),
                )
            })
            .collect();
        let mut scores = BTreeMap::new();
        for i in 0..90 {
            scores.insert(format!("experience/b:{i}"), (90 - i) as f32 * 0.01);
        }
        let linked = HashSet::from(["experience/linked".to_string()]);
        let picked = shortlist_bullets(&all, &scores, &linked);
        assert_eq!(picked.len(), 61);
        assert!(picked.iter().any(|(id, _)| id == "experience/b:89"));
    }

    #[test]
    fn sparse_jd_blends_general_order_without_overwriting_direct_hit() {
        let _env = crate::test_env::lexical_only_guard();
        let db = Db::open_in_memory().unwrap();
        for (id, name, years) in [
            ("skills/python", "Python", 5.0),
            ("skills/go", "Go", 1.0),
            ("skills/ruby", "Ruby", 0.5),
        ] {
            db.upsert_skill(Skill {
                id: id.into(),
                name: name.into(),
                category: Some("languages".into()),
                skill_kind: "skill".into(),
                years: Some(years),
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
        db.upsert_job(Job {
            id: "job/one".into(),
            title: None,
            company: None,
            source_url: None,
            jd_text: "Requirements: Ruby.".into(),
            mode: "job".into(),
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_job(Job {
            id: "job/none".into(),
            title: None,
            company: None,
            source_url: None,
            jd_text: "Requirements: Haskell.".into(),
            mode: "job".into(),
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();

        let one = score_job(&db, "job/one").unwrap();
        assert_eq!(one.skill_scores["skills/ruby"], 0.5, "direct hit preserved");
        assert!(one.skill_scores["skills/python"] > 0.0);
        assert!(one.skill_scores["skills/python"] < one.skill_scores["skills/ruby"]);
        assert_eq!(one.engine, "local-heuristic");
        assert!(one.embedding_model.is_none());

        let none = score_job(&db, "job/none").unwrap();
        assert!(
            none.skill_scores["skills/python"] > none.skill_scores["skills/ruby"],
            "no direct hits: general ranking drives order: {:?}",
            none.skill_scores
        );
    }

    /// Two required-tier direct hits give lexical fit 2 × WEIGHT_REQUIRED. A threshold one above
    /// that falls back to general ranking; a threshold at or below it keeps the tailored path.
    #[test]
    fn lexical_fit_threshold_boundary_is_inclusive() {
        let _env = crate::test_env::lexical_only_guard();
        let db = Db::open_in_memory().unwrap();
        db.upsert_skill(flagged_skill("skills/python", "Python", false, &[]))
            .unwrap();
        db.upsert_skill(flagged_skill("skills/sql", "SQL", false, &[]))
            .unwrap();
        job(&db, "job/fit", "Requirements: Python and SQL.");
        let fit = 2 * WEIGHT_REQUIRED;
        let tailored = |s: &ScoreResult| !s.fit_summary.contains("Low lexical fit");

        for (threshold, want_tailored) in [(fit + 1, false), (fit, true), (fit - 1, true)] {
            let mut settings = LibrarySettings::default();
            settings.scoring.lexical_fit_threshold = u8::try_from(threshold).unwrap();
            db.upsert_settings(&settings).unwrap();
            let s = score_job(&db, "job/fit").unwrap();
            assert_eq!(
                tailored(&s),
                want_tailored,
                "threshold {threshold}: {}",
                s.fit_summary
            );
            if !want_tailored {
                assert!(
                    s.fit_summary.contains(&format!("({fit} < {threshold})")),
                    "{}",
                    s.fit_summary
                );
            }
        }
    }

    /// When embeddings cannot load, tailored scoring continues on lexical scores and says so
    /// in both `fit_summary` and `warnings` instead of failing.
    #[test]
    fn embedding_failure_falls_back_to_lexical_with_warning() {
        let _env = crate::test_env::hybrid_embeddings_guard();
        let _fail = crate::test_env::fail_embeddings_guard("onnxruntime not found");
        let db = Db::open_in_memory().unwrap();
        db.upsert_skill(flagged_skill("skills/python", "Python", false, &[]))
            .unwrap();
        job(&db, "job/py", "Requirements: Python.");
        let s =
            score_job(&db, "job/py").expect("missing embeddings must not fail tailored scoring");

        assert_eq!(s.engine, "local-heuristic");
        assert!(s.embedding_model.is_none() && s.embedding_checksum.is_none());
        assert!(
            s.fit_summary.contains("Lexical-only fallback"),
            "{}",
            s.fit_summary
        );
        assert!(
            s.fit_summary.contains("onnxruntime not found"),
            "{}",
            s.fit_summary
        );
        assert_eq!(s.warnings.len(), 1, "{:?}", s.warnings);
        assert!(s.warnings[0].contains("onnxruntime not found"));
        assert!(s.skill_scores["skills/python"] == 0.5, "{s:?}");
    }

    #[test]
    fn boilerplate_sections_have_zero_weight_and_do_not_trigger_lexical_fit() {
        let db = Db::open_in_memory().unwrap();
        db.upsert_skill(flagged_skill("skills/ruby", "Ruby", false, &[]))
            .unwrap();
        job(
            &db,
            "job/eeo",
            "About Us\nGreat team.\nEqual Opportunity\nWe welcome Rubyists and Ruby.\nCompensation\nStock.",
        );
        let match_res = crate::matching::match_job(&db, "job/eeo").unwrap();
        assert!(
            match_res.matched.is_empty(),
            "skills only in weight-0 boilerplate must not match: {match_res:?}"
        );
        let score_res = score_job(&db, "job/eeo").unwrap();
        assert!(score_res.low_fit_fallback);
    }

    #[test]
    fn secondary_bm25_and_custom_vocab_rank_overlap_without_touching_fit() {
        let db = Db::open_in_memory().unwrap();
        db.upsert_experience(crate::models::Experience {
            id: "experience/eng".into(),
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
        db.upsert_bullet(crate::models::Bullet {
            id: "experience/eng:0".into(),
            entity_id: "experience/eng".into(),
            entity_kind: "experience".into(),
            position: 0,
            text: "Deploying low-latency telemetry pipelines".into(),
            exclude: false,
            exclude_from_portfolio: None,
        })
        .unwrap();
        db.upsert_bullet(crate::models::Bullet {
            id: "experience/eng:1".into(),
            entity_id: "experience/eng".into(),
            entity_kind: "experience".into(),
            position: 1,
            text: "Managed office supply inventory".into(),
            exclude: false,
            exclude_from_portfolio: None,
        })
        .unwrap();
        // Custom entry keyword not in typed accessors still joins vocabulary.
        db.entry_write(
            &serde_json::json!({"preset":"talk","data":{"title":"Talk","keywords":["ebpf"]}}),
            true,
        )
        .unwrap();
        // Tailored JD with 0 confirmed skill hits (low_fit_fallback stays true despite BM25 terms).
        job(
            &db,
            "job/bm25",
            "Requirements: Deploy distributed telemetry pipelines with eBPF tracing.",
        );
        // First confirm eBPF isn't a skill entity, so lexical_fit == 0 -> low_fit_fallback is preserved!
        let fallback_scores = score_job(&db, "job/bm25").unwrap();
        assert!(fallback_scores.low_fit_fallback);

        // Now add one real matched skill so tailored ranking runs and compare BM25 vs direct hit.
        db.upsert_skill(flagged_skill("skills/rust", "Rust", false, &[]))
            .unwrap();
        job(
            &db,
            "job/bm25-tailored",
            "Requirements: Rust developer deploying distributed telemetry pipelines with eBPF.",
        );
        let tailored = score_job(&db, "job/bm25-tailored").unwrap();
        assert!(!tailored.low_fit_fallback);
        assert!(
            tailored.bullet_scores["experience/eng:0"] > tailored.bullet_scores["experience/eng:1"],
            "inflected BM25 overlap (`Deploying` <-> `Deploy`, `telemetry`) must rank :0 above :1: {:?}",
            tailored.bullet_scores
        );
        // Secondary BM25 cap < 0.8 => normalized bullet score without direct skill hit < 0.8/(0.8+4) = 0.167 < direct context(0.20) < required(0.50).
        assert!(
            tailored.bullet_scores["experience/eng:0"] < 0.168,
            "secondary BM25 must stay capped below context/required hits: {}",
            tailored.bullet_scores["experience/eng:0"]
        );
        assert!(
            tailored.matched_terms.contains(&"ebpf".to_string()),
            "custom/ keywords must enter vocabulary and matched_terms: {:?}",
            tailored.matched_terms
        );
        // Short tokens (<5 chars) like `us` vs `use` stay untouched by suffix stripping.
        assert_eq!(crate::matching::stem_bm25_token("us"), "us");
        assert_eq!(crate::matching::stem_bm25_token("use"), "use");
        assert_eq!(crate::matching::stem_bm25_token("deploying"), "deploy");
    }
}
