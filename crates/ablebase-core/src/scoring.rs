//! Local-heuristic scoring — docs/scoring.md

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use crate::db::Db;
use crate::entity::Entity;
use crate::error::Result;
use crate::models::{ScoreResult, ScoringSettings};

const SHORT_ALLOW: &[&str] = &["c", "go", "r", "ai", "ml", "ui", "ux"];
/// Ambiguous short tokens that must not match common English / compound forms.
const AMBIGUOUS_SHORT: &[&str] = &["go", "ai"];

const WEIGHT_REQUIRED: i32 = 4;
const WEIGHT_PREFERRED: i32 = 2;
const WEIGHT_CONTEXT: i32 = 1;
/// Reference raw weight so a lone weak hit cannot rescale to 1.0.
const SCORE_REFERENCE: f32 = WEIGHT_REQUIRED as f32;

fn canonicalize(term: &str, aliases: &BTreeMap<String, String>) -> String {
    let t = term.to_lowercase();
    aliases.get(&t).cloned().unwrap_or(t)
}

/// Case-insensitive stop-term set from settings.
fn stop_set(scoring: &ScoringSettings) -> HashSet<String> {
    scoring
        .stop_terms
        .iter()
        .map(|t| t.trim().to_lowercase())
        .filter(|t| !t.is_empty())
        .collect()
}

fn is_noise(t: &str, stop: &HashSet<String>) -> bool {
    let low = t.to_lowercase();
    stop.contains(&low) || (low.len() <= 1 && !SHORT_ALLOW.contains(&low.as_str()))
}

fn contains_term(hay: &str, term: &str) -> bool {
    if term.is_empty() {
        return false;
    }
    let hay_orig = hay;
    let hay = hay.to_lowercase();
    let term = term.to_lowercase();
    // word-boundary-ish: not alphanumeric on either side. Advance by char
    // boundaries so multi-byte punctuation (e.g. en-dash) never panics.
    let bytes = hay.as_bytes();
    let term_ends_alnum = term
        .as_bytes()
        .last()
        .is_some_and(u8::is_ascii_alphanumeric);
    // 1-char and other SHORT_ALLOW tokens reject hyphen/compound neighbors (AI-FOO, go-to).
    let short_guard = term.len() == 1 || SHORT_ALLOW.contains(&term.as_str());
    let ambiguous = AMBIGUOUS_SHORT.contains(&term.as_str());
    for (i, _) in hay.char_indices() {
        if !hay[i..].starts_with(term.as_str()) {
            continue;
        }
        let before_ok = i == 0 || {
            let prev = bytes[i - 1];
            !prev.is_ascii_alphanumeric()
                && !(prev == b'&' && i >= 2 && bytes[i - 2].is_ascii_alphanumeric())
                && !(short_guard
                    && matches!(prev, b'-' | b'.' | b'\'')
                    && i >= 2
                    && bytes[i - 2].is_ascii_alphanumeric())
        };
        let after = i + term.len();
        let after_ok = after >= bytes.len() || {
            let next = bytes[after];
            !next.is_ascii_alphanumeric()
                && !(term_ends_alnum && matches!(next, b'+' | b'#'))
                && !(next == b'&'
                    && bytes.get(after + 1).is_some_and(u8::is_ascii_alphanumeric))
                && !(short_guard
                    && matches!(next, b'-' | b'.')
                    && bytes.get(after + 1).is_some_and(u8::is_ascii_alphanumeric))
        };
        if !(before_ok && after_ok) {
            continue;
        }
        if ambiguous {
            // "go" / "ai" need tech-looking case so "ready to go" and soft prose stay out.
            let Some(orig) = hay_orig.get(i..after) else {
                continue;
            };
            let ok = match term.as_str() {
                "go" => orig == "Go",
                "ai" => orig.eq_ignore_ascii_case("AI") && orig.chars().all(|c| c.is_ascii_uppercase()),
                _ => true,
            };
            if !ok {
                continue;
            }
        }
        return true;
    }
    false
}

fn matched_terms(
    text: &str,
    terms: &HashSet<String>,
    aliases: &BTreeMap<String, String>,
) -> HashSet<String> {
    let mut out = HashSet::new();
    for t in terms {
        let alias_hits = aliases
            .iter()
            .filter(|(_, c)| *c == t)
            .map(|(a, _)| a.as_str())
            .chain(std::iter::once(t.as_str()));
        for a in alias_hits {
            if contains_term(text, a) {
                out.insert(t.clone());
                break;
            }
        }
    }
    out
}

fn build_vocabulary(
    db: &Db,
    aliases: &BTreeMap<String, String>,
    stop: &HashSet<String>,
) -> Result<HashSet<String>> {
    let mut terms = HashSet::new();
    let mut add = |t: &str| {
        let c = canonicalize(t, aliases);
        if !is_noise(&c, stop) {
            terms.insert(c);
        }
    };
    for e in db.list_experience()? {
        e.keywords.iter().for_each(|k| add(k));
    }
    for e in db.list_education()? {
        e.keywords.iter().for_each(|k| add(k));
    }
    for p in db.list_projects()? {
        p.keywords.iter().for_each(|k| add(k));
    }
    for s in db.list_skills()? {
        add(&s.name);
        s.keywords.iter().for_each(|k| add(k));
    }
    for a in db.list_awards()? {
        a.keywords.iter().for_each(|k| add(k));
    }
    for c in db.list_certifications()? {
        add(&c.name);
        c.keywords.iter().for_each(|k| add(k));
    }
    for c in db.list_classes()? {
        c.keywords.iter().for_each(|k| add(k));
    }
    for p in db.list_publications()? {
        p.keywords.iter().for_each(|k| add(k));
    }
    Ok(terms)
}

fn passage_priority(part: &str, current: &str) -> String {
    let low = part.trim().to_lowercase();
    let short = low.len() < 90;
    if short
        && (low.contains("preferred qualifications")
            || low.contains("desired qualifications")
            || low.contains("nice to have")
            || low.contains("nice-to-have"))
    {
        return "preferred".into();
    }
    if short
        && (low.contains("requirements")
            || low.contains("required qualifications")
            || low.contains("must-have")
            || low.contains("minimum qualifications"))
    {
        return "required".into();
    }
    if low.len() < 60
        && (low.contains("responsibilities")
            || low.contains("what you")
            || low.contains("about")
            || low.contains("benefits"))
    {
        return "context".into();
    }
    // Prefix labels count even on long lines ("Requirements: Python, …").
    // Do not use body substring scans like contains("must"|"required").
    if low.starts_with("preferred")
        || low.starts_with("bonus")
        || low.starts_with("nice to have")
        || low.starts_with("nice-to-have")
        || low.starts_with("desired")
    {
        return "preferred".into();
    }
    if low.starts_with("requirements")
        || low.starts_with("required")
        || low.starts_with("must-have")
        || low.starts_with("must have")
    {
        return "required".into();
    }
    current.to_string()
}

/// JD vocabulary terms with their strongest passage weight (required / preferred / other).
fn wanted_terms(
    jd: &str,
    vocab: &HashSet<String>,
    scoring: &ScoringSettings,
) -> HashMap<String, i32> {
    let mut wanted: HashMap<String, i32> = HashMap::new();
    let mut priority = String::from("context");
    let parts = jd
        .split(['\n', ';'])
        .flat_map(|p| p.split(". "))
        .map(str::trim)
        .filter(|p| !p.is_empty());

    for part in parts {
        priority = passage_priority(part, &priority);
        let w = match priority.as_str() {
            "required" => WEIGHT_REQUIRED,
            "preferred" => WEIGHT_PREFERRED,
            _ => WEIGHT_CONTEXT,
        };
        for t in matched_terms(part, vocab, &scoring.aliases) {
            let cur = wanted.entry(t).or_insert(0);
            *cur = (*cur).max(w);
        }
    }

    let stop = stop_set(scoring);
    wanted.retain(|t, _| !stop.contains(t));
    wanted
}

fn normalize_map(raw: HashMap<String, f32>) -> BTreeMap<String, f32> {
    normalize_map_with_reference(raw, SCORE_REFERENCE)
}

/// Divide by `max(observed_max, reference)` so weak absolute evidence cannot become 1.0.
fn normalize_map_with_reference(raw: HashMap<String, f32>, reference: f32) -> BTreeMap<String, f32> {
    let max = raw.values().cloned().fold(0.0_f32, f32::max);
    let denom = max.max(reference).max(1e-6);
    raw.into_iter()
        .map(|(k, v)| {
            let n = ((v / denom) * 1000.0).round() / 1000.0;
            (k, if n == -0.0 { 0.0 } else { n })
        })
        .collect()
}

fn raw_similarity_map(raw: HashMap<String, f32>) -> BTreeMap<String, f32> {
    raw.into_iter()
        .map(|(k, v)| {
            let n = ((v.clamp(0.0, 1.0)) * 1000.0).round() / 1000.0;
            (k, if n == -0.0 { 0.0 } else { n })
        })
        .collect()
}

/// Score library against a job description.
pub fn score_job(db: &Db, job_id: &str) -> Result<ScoreResult> {
    let job = db.get_job(job_id)?;
    if job.mode == "general" || job.jd_text.trim().is_empty() {
        return score_general(db);
    }
    score_text(db, &job.jd_text)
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
    let mut bullet_owner_ids: HashSet<String> = HashSet::new();

    let mut push_entity =
        |id: String, sort_hint: i64, recency: (u8, String, String), renders_bullets: bool| {
            entity_meta.insert(id.clone(), (sort_hint, recency.clone()));
            if renders_bullets {
                bullet_owner_ids.insert(id.clone());
            }
            entities.push((id, (sort_hint, recency)));
        };

    for e in db.list_experience()? {
        if !e.exclude {
            let rec = recency_rank_key(e.end_date.as_deref(), e.start_date.as_deref());
            push_entity(e.id, e.sort_hint, rec, true);
        }
    }
    for e in db.list_education()? {
        if !e.exclude {
            let rec = recency_rank_key(e.graduation.as_deref(), None);
            push_entity(e.id, e.sort_hint, rec, false);
        }
    }
    for p in db.list_projects()? {
        if !p.exclude {
            let rec = recency_rank_key(p.date.as_deref(), None);
            push_entity(p.id, p.sort_hint, rec, true);
        }
    }
    for a in db.list_awards()? {
        if !a.exclude {
            let rec = recency_rank_key(a.date.as_deref(), None);
            push_entity(a.id, a.sort_hint, rec, false);
        }
    }
    for c in db.list_certifications()? {
        if !c.exclude {
            let rec = recency_rank_key(c.date.as_deref(), None);
            push_entity(c.id, c.sort_hint, rec, false);
        }
    }
    for cls in db.list_classes()? {
        if !cls.exclude {
            let rec = recency_rank_key(cls.semester.as_deref(), None);
            push_entity(cls.id, cls.sort_hint, rec, false);
        }
    }
    for p in db.list_publications()? {
        if !p.exclude {
            let rec = recency_rank_key(p.date.as_deref(), None);
            push_entity(p.id, p.sort_hint, rec, true);
        }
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
        if b.exclude || !bullet_owner_ids.contains(&b.entity_id) {
            continue;
        }
        let Some((hint, rec)) = entity_meta.get(&b.entity_id) else {
            continue;
        };
        let entry = (
            format!("{}:{}", b.entity_id, b.position),
            (*hint, rec.clone(), b.position),
        );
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
    let bullet_scores =
        assign_interleaved_ranked_scores(&[exp_bullets, project_bullets, other_bullets], cmp_bullet);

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
        embedding_model: None,
        embedding_checksum: None,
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
    Ok(out)
}

/// Weight of auxiliary (keyword / notes) hits relative to a direct name match.
const AUX_SCALE: f32 = 0.1;
/// Bullets inherit a small share of their parent entity's lexical score (capped below one hit).
const BULLET_INHERIT: f32 = 0.1;

struct ScoreCtx<'a> {
    wanted: &'a HashMap<String, i32>,
    wanted_set: &'a HashSet<String>,
    aliases: &'a BTreeMap<String, String>,
    all_matched: &'a mut BTreeSet<String>,
}

impl ScoreCtx<'_> {
    fn weight(&self, term: &str) -> f32 {
        *self.wanted.get(term).unwrap_or(&0) as f32
    }
}

/// Sum of tier weights for wanted terms found in `text`.
fn score_text_fields(ctx: &mut ScoreCtx<'_>, text: &str, scale: f32) -> f32 {
    let hits = matched_terms(text, ctx.wanted_set, ctx.aliases);
    let sum = hits.iter().map(|t| ctx.weight(t) * scale).sum();
    ctx.all_matched.extend(hits);
    sum
}

fn score_entity_bullets(
    db: &Db,
    ctx: &mut ScoreCtx<'_>,
    entity_id: &str,
    entity_score: f32,
    bullet_raw: &mut HashMap<String, f32>,
    bullet_own: &mut HashMap<String, f32>,
) -> Result<()> {
    let inherited = (entity_score * BULLET_INHERIT).min(1.0);
    for b in db.list_bullets(Some(entity_id))? {
        if !b.exclude {
            let key = format!("{}:{}", b.entity_id, b.position);
            let own = score_text_fields(ctx, &b.text, 1.5);
            bullet_own.insert(key.clone(), own);
            bullet_raw.insert(key, own + inherited);
        }
    }
    Ok(())
}

fn score_text(db: &Db, jd: &str) -> Result<ScoreResult> {
    let settings = db.get_settings()?;
    let scoring = &settings.scoring;
    let aliases = &scoring.aliases;
    let stop = stop_set(scoring);
    let vocab = build_vocabulary(db, aliases, &stop)?;
    let wanted = wanted_terms(jd, &vocab, scoring);
    let wanted_set: HashSet<String> = wanted.keys().cloned().collect();

    let mut all_matched: BTreeSet<String> = BTreeSet::new();
    let mut entity_raw: HashMap<String, f32> = HashMap::new();
    let mut bullet_raw: HashMap<String, f32> = HashMap::new();
    let mut bullet_own: HashMap<String, f32> = HashMap::new();
    let mut skill_raw: HashMap<String, f32> = HashMap::new();

    let mut ctx = ScoreCtx {
        wanted: &wanted,
        wanted_set: &wanted_set,
        aliases,
        all_matched: &mut all_matched,
    };

    for ent in active_entities(db)? {
        let e_score = score_text_fields(&mut ctx, &ent.text, 1.0);
        entity_raw.insert(ent.id.clone(), e_score);
        if ent.bullet_prefix.is_some() {
            score_entity_bullets(
                db,
                &mut ctx,
                &ent.id,
                e_score,
                &mut bullet_raw,
                &mut bullet_own,
            )?;
        }
    }

    // Skills: a direct name match scores its tier weight; keyword / notes hits add a
    // small fraction of their own weights (and are the only signal for unnamed skills).
    // Aliases are already applied via `wanted` / `canonicalize`, so bare product names
    // (e.g. IAM → aws iam) count before the lexical-fit gate below.
    let mut direct_skill_ids: HashSet<String> = HashSet::new();
    let mut required_skills: Vec<String> = Vec::new();
    let mut lexical_fit: i32 = 0;
    for s in db.list_skills()? {
        if s.exclude {
            continue;
        }
        let canon_name = canonicalize(&s.name, aliases);
        let name_weight = wanted.get(&canon_name).copied().unwrap_or(0);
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
        skill_raw.insert(s.id, name_weight as f32 + AUX_SCALE * (kw_sum + 0.25 * note_sum));
    }

    let fit_threshold = i32::from(scoring.lexical_fit_threshold);
    if fit_threshold > 0 && lexical_fit < fit_threshold {
        let matched: Vec<String> = all_matched.iter().cloned().collect();
        let mut missing: BTreeSet<String> = wanted
            .iter()
            .filter(|(t, w)| **w >= 3 && !all_matched.contains(*t) && !stop.contains(t.as_str()))
            .map(|(t, _)| t.clone())
            .collect();
        let low = jd.to_lowercase();
        for term in &scoring.common_missing_terms {
            let term_low = term.trim().to_lowercase();
            if !term_low.is_empty()
                && !stop.contains(&term_low)
                && contains_term(&low, &term_low)
                && !all_matched.contains(&term_low)
            {
                missing.insert(term_low);
            }
        }
        let mut general = score_general(db)?;
        general.matched_terms = matched;
        general.missing_critical_terms = missing.into_iter().collect();
        general.fit_summary = format!(
            "Low lexical fit ({lexical_fit} < {fit_threshold}); using general-mode ranking."
        );
        return Ok(general);
    }

    let mut missing: BTreeSet<String> = wanted
        .iter()
        .filter(|(t, w)| **w >= 3 && !all_matched.contains(*t) && !stop.contains(t.as_str()))
        .map(|(t, _)| t.clone())
        .collect();

    let low = jd.to_lowercase();
    for term in &scoring.common_missing_terms {
        let term_low = term.trim().to_lowercase();
        if !term_low.is_empty()
            && !stop.contains(&term_low)
            && contains_term(&low, &term_low)
            && !all_matched.contains(&term_low)
        {
            missing.insert(term_low);
        }
    }

    let matched: Vec<String> = all_matched.into_iter().collect();

    let mut bullet_scores = normalize_map(bullet_raw);
    let bullet_own_scores = normalize_map(bullet_own);
    let mut entity_scores = normalize_map(entity_raw);
    let mut skill_scores = normalize_map(skill_raw);

    let (engine, embedding_model, embedding_checksum, fit_extra) = if crate::embed::lexical_only()
    {
        (
            "local-heuristic".to_string(),
            None,
            None,
            " Lexical-only (ABLEBASE_LEXICAL_ONLY).".to_string(),
        )
    } else {
        let opts = crate::embed::load_opts_from_scoring(scoring);
        let (id, checksum) = crate::embed::with_global(&opts, |embedder| {
            blend_with_embeddings(
                embedder,
                db,
                jd,
                scoring,
                &mut bullet_scores,
                &bullet_own_scores,
                &mut entity_scores,
                &mut skill_scores,
            )?;
            Ok((
                embedder.model_id().to_string(),
                embedder.checksum().to_string(),
            ))
        })
        .map_err(|reason| {
            crate::Error::InvalidParams(format!(
                "embeddings required for tailored scoring but unavailable: {reason}"
            ))
        })?;
        let fit_extra = format!(" Hybrid embedding ranking active ({id}).");
        (format!("hybrid-{id}"), Some(id), Some(checksum), fit_extra)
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
        matched_terms: matched,
        missing_critical_terms: missing.into_iter().collect(),
        embedding_model,
        embedding_checksum,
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

fn semantic_only_floor(scoring: &ScoringSettings) -> f32 {
    f32::from(scoring.semantic_only_floor_pct.min(100)) / 100.0
}

fn semantic_only_ceiling(scoring: &ScoringSettings) -> f32 {
    f32::from(scoring.semantic_only_ceiling_pct.min(100)) / 100.0
}

/// Blend one lexical score with embedding similarity.
/// Zero-lexical entries must pass the semantic floor and are capped at the semantic ceiling.
fn blend_lex_emb(
    lex: f32,
    emb: f32,
    lex_w: f32,
    embed_w: f32,
    floor: f32,
    ceiling: f32,
) -> Option<f32> {
    let blended = if lex <= 0.0 {
        if emb < floor {
            return None;
        }
        (embed_w * emb).min(ceiling)
    } else {
        lex_w * lex + embed_w * emb
    };
    (blended > 0.0).then(|| (blended * 1000.0).round() / 1000.0)
}

/// Blend every lexical score with its embedding similarity, dropping entries that fall out
/// and promoting strong semantic-only entries not already present.
///
/// `own_lex` (when set) gates the zero-lexical floor/cap so inherited-only bullet scores
/// cannot bypass the semantic ceiling.
fn blend_ranked(
    scores: &mut BTreeMap<String, f32>,
    emb: &BTreeMap<String, f32>,
    own_lex: Option<&BTreeMap<String, f32>>,
    lex_w: f32,
    embed_w: f32,
    floor: f32,
    ceiling: f32,
) {
    for (k, lex_full) in scores.clone() {
        let e = emb.get(&k).copied().unwrap_or(0.0);
        let lex_for_blend = match own_lex {
            Some(own) if own.get(&k).copied().unwrap_or(0.0) <= 0.0 => 0.0,
            _ => lex_full,
        };
        match blend_lex_emb(lex_for_blend, e, lex_w, embed_w, floor, ceiling) {
            Some(v) => scores.insert(k, v),
            None => scores.remove(&k),
        };
    }
    for (k, e) in emb {
        if !scores.contains_key(k) {
            if let Some(v) = blend_lex_emb(0.0, *e, lex_w, embed_w, floor, ceiling) {
                scores.insert(k.clone(), v);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn blend_with_embeddings(
    embedder: &crate::embed::Embedder,
    db: &Db,
    jd: &str,
    scoring: &ScoringSettings,
    bullet_scores: &mut BTreeMap<String, f32>,
    bullet_own_scores: &BTreeMap<String, f32>,
    entity_scores: &mut BTreeMap<String, f32>,
    skill_scores: &mut BTreeMap<String, f32>,
) -> std::result::Result<(), String> {
    let db_err = |e: crate::Error| e.to_string();
    let embed_w = f32::from(scoring.embed_weight_pct.min(100)) / 100.0;
    let lex_w = 1.0 - embed_w;

    // (score key, text) per scored item. Every non-excluded bullet / skill is embedded,
    // so semantically relevant items with zero lexical score can still be promoted.
    let mut bullet_items: Vec<(String, String)> = Vec::new();
    let mut entity_items: Vec<(String, String)> = Vec::new();
    for ent in active_entities(db).map_err(db_err)? {
        if let Some(prefix) = &ent.bullet_prefix {
            for b in db.list_bullets(Some(&ent.id)).map_err(db_err)? {
                if !b.exclude {
                    let key = format!("{}:{}", ent.id, b.position);
                    bullet_scores.entry(key.clone()).or_insert(0.0);
                    bullet_items.push((key, format!("{prefix} | {}", b.text)));
                }
            }
        }
        entity_items.push((ent.id, ent.text));
    }
    let mut skill_items: Vec<(String, String)> = Vec::new();
    for s in db.list_skills().map_err(db_err)? {
        if !s.exclude {
            skill_scores.entry(s.id.clone()).or_insert(0.0);
            let id = s.id.clone();
            skill_items.push((id, Entity::Skill(s).scoring_text()));
        }
    }

    let texts: Vec<String> = std::iter::once(jd.to_string())
        .chain(
            [&bullet_items, &entity_items, &skill_items]
                .into_iter()
                .flatten()
                .map(|(_, t)| t.clone()),
        )
        .collect();
    let vectors = embedder.embed(&texts)?;
    if vectors.len() != texts.len() {
        return Err(format!(
            "embed count mismatch {} vs {}",
            vectors.len(),
            texts.len()
        ));
    }
    let mut sims = vectors[1..]
        .iter()
        .map(|v| crate::embed::cosine(&vectors[0], v));
    let mut similarities = |items: &[(String, String)]| -> HashMap<String, f32> {
        items
            .iter()
            .map(|(k, _)| (k.clone(), sims.next().unwrap_or(0.0)))
            .collect()
    };
    // Absolute cosine (not max-normalized) so the semantic floor/ceiling are real.
    let emb_bullet = raw_similarity_map(similarities(&bullet_items));
    let emb_entity = raw_similarity_map(similarities(&entity_items));
    let emb_skill = raw_similarity_map(similarities(&skill_items));

    let floor = semantic_only_floor(scoring);
    let ceiling = semantic_only_ceiling(scoring);
    blend_ranked(
        bullet_scores,
        &emb_bullet,
        Some(bullet_own_scores),
        lex_w,
        embed_w,
        floor,
        ceiling,
    );
    blend_ranked(skill_scores, &emb_skill, None, lex_w, embed_w, floor, ceiling);
    blend_ranked(entity_scores, &emb_entity, None, lex_w, embed_w, floor, ceiling);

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

    #[test]
    fn ambiguous_short_terms_need_tech_case_and_reject_hyphen_compounds() {
        assert!(!contains_term("ready to go tomorrow", "go"));
        assert!(contains_term("Experience with Go and Rust", "go"));
        assert!(!contains_term("Built AI-FOO tooling", "ai"));
        assert!(contains_term("Requirements: AI and ML", "ai"));
        assert!(!contains_term("R&D lab", "r"));
        assert!(contains_term("knows R and Python", "r"));
        assert!(!contains_term("go-to-market", "go"));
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
            s.skill_scores["skills/aws-iam"] >= 0.75,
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
        for (id, name) in [
            ("projects/alpha", "Alpha"),
            ("projects/beta", "Beta"),
        ] {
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
                    panic!("direct skill {id} missing from scores: {:?}", s.skill_scores)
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
                && s.skill_scores["skills/aws"] >= 0.25,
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
    fn general_mode_prioritizes_well_backed_core_skills_and_skips_class_bullets() {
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
            !s.bullet_scores.contains_key("classes/cs2600:0"),
            "general scoring must omit non-rendered class bullets: {:?}",
            s.bullet_scores
        );
    }

    #[test]
    fn passage_priority_ignores_long_body_text_and_labels_short_headings() {
        let long_body = "Candidates must hold a required degree and meet the minimum bar for \
                         collaboration across multiple teams and time zones daily";
        assert!(long_body.len() >= 90);
        assert_eq!(passage_priority(long_body, "context"), "context");
        assert_eq!(passage_priority(long_body, "preferred"), "preferred");
        assert_eq!(passage_priority("Requirements:", "context"), "required");
        assert_eq!(
            passage_priority(
                "Requirements: Python, SQL, Bash, Go, Pytest, FastAPI, Pydantic, Docker, Linux, Git, Kubernetes",
                "context"
            ),
            "required"
        );
        assert_eq!(passage_priority("Bonus: Rust", "required"), "preferred");
        assert_eq!(passage_priority("Responsibilities:", "required"), "context");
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
    fn zero_lexical_blend_respects_semantic_floor_and_ceiling() {
        let embed_w = 0.3;
        let lex_w = 0.7;
        let scoring = ScoringSettings::default();
        let floor = semantic_only_floor(&scoring);
        let ceiling = semantic_only_ceiling(&scoring);
        // Weak semantic-only must not enter via uncapped blend.
        assert_eq!(blend_lex_emb(0.0, 0.34, lex_w, embed_w, floor, ceiling), None);
        // Strong semantic-only is capped.
        let promoted = blend_lex_emb(0.0, 0.9, lex_w, embed_w, floor, ceiling).unwrap();
        assert!(promoted <= ceiling + 1e-6);
        assert!((promoted - (embed_w * 0.9).min(ceiling)).abs() < 1e-6);
        // Lexical hit blends normally and can exceed the semantic-only ceiling.
        let mixed = blend_lex_emb(0.8, 0.9, lex_w, embed_w, floor, ceiling).unwrap();
        assert!(mixed > ceiling);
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
        assert_eq!(one.skill_scores["skills/ruby"], 1.0, "direct hit preserved");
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
}
