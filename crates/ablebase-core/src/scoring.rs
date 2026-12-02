//! Local-heuristic scoring — docs/scoring.md

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use crate::db::Db;
use crate::entity::join_entity_text;
use crate::error::Result;
use crate::models::{EntityKind, ScoreResult, ScoringSettings};

const NOISE: &[&str] = &[
    "office",
    "location",
    "hybrid",
    "onsite",
    "equal",
    "opportunity",
    "employer",
    "status",
    "the",
    "and",
    "for",
    "with",
    "you",
    "our",
    "will",
    "are",
    "this",
    "that",
    "from",
    "have",
];

const SHORT_ALLOW: &[&str] = &["c", "go", "r", "ai", "ml", "ui", "ux"];

const WEIGHT_REQUIRED: i32 = 4;
const WEIGHT_PREFERRED: i32 = 2;
const WEIGHT_CONTEXT: i32 = 1;

fn canonicalize(term: &str, aliases: &BTreeMap<String, String>) -> String {
    let t = term.to_lowercase();
    aliases.get(&t).cloned().unwrap_or(t)
}

fn is_noise(t: &str) -> bool {
    NOISE.contains(&t) || (t.len() <= 1 && !SHORT_ALLOW.contains(&t))
}

fn contains_term(hay: &str, term: &str) -> bool {
    if term.is_empty() {
        return false;
    }
    let hay = hay.to_lowercase();
    let term = term.to_lowercase();
    // word-boundary-ish: not alphanumeric on either side. Advance by char
    // boundaries so multi-byte punctuation (e.g. en-dash) never panics.
    let bytes = hay.as_bytes();
    let term_ends_alnum = term
        .as_bytes()
        .last()
        .is_some_and(u8::is_ascii_alphanumeric);
    for (i, _) in hay.char_indices() {
        if !hay[i..].starts_with(term.as_str()) {
            continue;
        }
        let before_ok = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
        let after = i + term.len();
        let after_ok = after >= bytes.len()
            || (!bytes[after].is_ascii_alphanumeric()
                && !(term_ends_alnum && matches!(bytes[after], b'+' | b'#')));
        if before_ok && after_ok {
            return true;
        }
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

fn build_vocabulary(db: &Db, aliases: &BTreeMap<String, String>) -> Result<HashSet<String>> {
    let mut terms = HashSet::new();
    for e in db.list_experience()? {
        for k in e.keywords {
            let c = canonicalize(&k, aliases);
            if !is_noise(&c) {
                terms.insert(c);
            }
        }
    }
    for e in db.list_education()? {
        for k in e.keywords {
            let c = canonicalize(&k, aliases);
            if !is_noise(&c) {
                terms.insert(c);
            }
        }
    }
    for p in db.list_projects()? {
        for k in p.keywords {
            let c = canonicalize(&k, aliases);
            if !is_noise(&c) {
                terms.insert(c);
            }
        }
    }
    for s in db.list_skills()? {
        let c = canonicalize(&s.name, aliases);
        if !is_noise(&c) {
            terms.insert(c);
        }
        for k in s.keywords {
            let c = canonicalize(&k, aliases);
            if !is_noise(&c) {
                terms.insert(c);
            }
        }
    }
    for a in db.list_awards()? {
        for k in a.keywords {
            let c = canonicalize(&k, aliases);
            if !is_noise(&c) {
                terms.insert(c);
            }
        }
    }
    for c in db.list_certifications()? {
        let name = canonicalize(&c.name, aliases);
        if !is_noise(&name) {
            terms.insert(name);
        }
        for k in c.keywords {
            let t = canonicalize(&k, aliases);
            if !is_noise(&t) {
                terms.insert(t);
            }
        }
    }
    for cls in db.list_classes()? {
        for k in cls.keywords {
            let t = canonicalize(&k, aliases);
            if !is_noise(&t) {
                terms.insert(t);
            }
        }
    }
    for pub_row in db.list_publications()? {
        for k in pub_row.keywords {
            let t = canonicalize(&k, aliases);
            if !is_noise(&t) {
                terms.insert(t);
            }
        }
    }
    Ok(terms)
}

fn passage_priority(part: &str, current: &str) -> String {
    let low = part.to_lowercase();
    let short = part.len() < 90;
    if short
        && (low.contains("preferred qualifications")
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
    if part.len() < 60
        && (low.contains("responsibilities")
            || low.contains("what you")
            || low.contains("about")
            || low.contains("benefits"))
    {
        return "context".into();
    }
    if low.contains("must") || low.contains("required") || low.contains("minimum") {
        return "required".into();
    }
    if low.contains("preferred") || low.contains("bonus") || low.contains("nice to have") {
        return "preferred".into();
    }
    current.to_string()
}

fn wanted_terms(
    jd: &str,
    vocab: &HashSet<String>,
    scoring: &ScoringSettings,
) -> HashMap<String, i32> {
    let mut wanted: HashMap<String, i32> = HashMap::new();
    let mut priority = String::from("context");
    let parts: Vec<&str> = jd
        .split(['\n', ';'])
        .flat_map(|p| p.split(". "))
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();

    for part in parts {
        priority = passage_priority(part, &priority);
        let w = match priority.as_str() {
            "required" => WEIGHT_REQUIRED,
            "preferred" => WEIGHT_PREFERRED,
            _ => WEIGHT_CONTEXT,
        };
        for t in matched_terms(part, vocab, &scoring.aliases) {
            let cur = wanted.get(&t).copied().unwrap_or(0);
            if w > cur {
                wanted.insert(t, w);
            }
        }
    }

    for noise in ["office", "location", "hybrid", "onsite", "equal"] {
        wanted.remove(noise);
    }

    if scoring.boost_rules.iter().any(|r| r == "automation") && regex_automat(&jd.to_lowercase()) {
        let e = wanted.entry("automation".into()).or_insert(0);
        if *e < 3 {
            *e = 3;
        }
    }

    wanted
}

fn regex_automat(low: &str) -> bool {
    // approximate \bautomat(?:e|es|ed|ing|ion)\b
    for needle in [
        "automate",
        "automates",
        "automated",
        "automating",
        "automation",
    ] {
        if contains_term(low, needle) {
            return true;
        }
    }
    false
}

fn normalize_map(raw: HashMap<String, f32>) -> BTreeMap<String, f32> {
    let max = raw.values().cloned().fold(0.0_f32, f32::max);
    let denom = if max > 0.0 { max } else { 1.0 };
    raw.into_iter()
        .map(|(k, v)| {
            let n = ((v / denom) * 1000.0).round() / 1000.0;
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
    let total = order.len().max(1) as f32;
    let mut out = BTreeMap::new();
    for (rank, idx) in order.into_iter().enumerate() {
        let score = 1.0 - (0.85 * (rank as f32) / total);
        let rounded = ((score * 1000.0).round() / 1000.0).clamp(0.101, 1.0);
        out.insert(items[idx].0.clone(), rounded);
    }
    out
}

type RecencyKey = (u8, String, String);
type EntityMeta = (i64, RecencyKey);
type BulletMeta = (i64, RecencyKey, i64);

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

    let mut skills: Vec<(String, EntityMeta)> = Vec::new();
    for s in db.list_skills()? {
        if !s.exclude {
            let rec = recency_rank_key(s.started.as_deref(), None);
            skills.push((s.id, (s.sort_hint, rec)));
        }
    }

    let mut bullets: Vec<(String, BulletMeta)> = Vec::new();
    for b in db.list_bullets(None)? {
        if b.exclude {
            continue;
        }
        let Some((hint, rec)) = entity_meta.get(&b.entity_id) else {
            // Skip bullets whose parent entity is excluded or missing.
            continue;
        };
        bullets.push((
            format!("{}:{}", b.entity_id, b.position),
            (*hint, rec.clone(), b.position),
        ));
    }

    let cmp_entity = |a: &EntityMeta, b: &EntityMeta| {
        a.0.cmp(&b.0).then_with(|| compare_recency_desc(&a.1, &b.1))
    };
    let entity_scores = assign_ranked_scores(&entities, cmp_entity);
    let skill_scores = assign_ranked_scores(&skills, cmp_entity);
    let bullet_scores = assign_ranked_scores(&bullets, |a, b| {
        a.0.cmp(&b.0)
            .then_with(|| compare_recency_desc(&a.1, &b.1))
            .then_with(|| a.2.cmp(&b.2))
    });

    Ok(ScoreResult {
        engine: "local-heuristic".into(),
        schema_version: crate::api::SCHEMA_VERSION,
        bullet_scores,
        entity_scores,
        skill_scores,
        matched_terms: vec![],
        missing_critical_terms: vec![],
        fit_summary: "general mode: prioritized by sort_hint and recency".into(),
    })
}

fn jd_looks_technical(jd: &str, markers: &[String]) -> bool {
    if markers.is_empty() {
        return false;
    }
    let low = jd.to_lowercase();
    markers
        .iter()
        .filter(|m| contains_term(&low, m.trim()))
        .count()
        >= 2
}

fn soft_role_penalty(
    title: &str,
    org: &str,
    bullet: &str,
    tags: &[String],
    scoring: &ScoringSettings,
) -> f32 {
    if !scoring.downrank_soft_roles {
        return 1.0;
    }
    if tags
        .iter()
        .any(|t| scoring.downranked_tags.contains(&t.to_lowercase()))
    {
        return 0.15;
    }
    let blob = format!("{title} {org} {bullet}").to_lowercase();
    if scoring
        .soft_markers
        .iter()
        .any(|m| blob.contains(m.as_str()))
    {
        0.20
    } else {
        1.0
    }
}

fn soft_skill_penalty(
    category: &str,
    name: &str,
    tags: &[String],
    scoring: &ScoringSettings,
) -> f32 {
    if !scoring.downrank_soft_roles {
        return 1.0;
    }
    if tags
        .iter()
        .any(|t| scoring.downranked_tags.contains(&t.to_lowercase()))
    {
        return 0.20;
    }
    let cat = category.to_lowercase();
    if !cat.is_empty()
        && (scoring.downranked_tags.contains(&cat) || scoring.soft_markers.contains(&cat))
    {
        return 0.25;
    }
    let name_l = name.to_lowercase();
    if scoring
        .soft_markers
        .iter()
        .any(|m| name_l.contains(m.as_str()))
    {
        return 0.35;
    }
    1.0
}

fn tier_bonus(req_hits: usize, total_hits: usize) -> f32 {
    if req_hits > 0 {
        15.0 + (req_hits as f32 * 3.0)
    } else if total_hits > 0 {
        4.0
    } else {
        0.0
    }
}

struct ScoreCtx<'a> {
    wanted: &'a HashMap<String, i32>,
    wanted_set: &'a HashSet<String>,
    aliases: &'a BTreeMap<String, String>,
    all_matched: &'a mut BTreeSet<String>,
}

fn score_text_fields(ctx: &mut ScoreCtx<'_>, text: &str, term_scale: f32) -> (f32, usize) {
    let hits = matched_terms(text, ctx.wanted_set, ctx.aliases);
    ctx.all_matched.extend(hits.iter().cloned());
    let req_hits = hits
        .iter()
        .filter(|t| *ctx.wanted.get(*t).unwrap_or(&0) >= WEIGHT_REQUIRED)
        .count();
    let sum: f32 = hits
        .iter()
        .map(|t| *ctx.wanted.get(t).unwrap_or(&0) as f32 * term_scale)
        .sum();
    (tier_bonus(req_hits, hits.len()) + sum, hits.len())
}

#[derive(Clone, Copy)]
struct ExpBulletContext<'a> {
    title: &'a str,
    org: &'a str,
    tags: &'a [String],
    tech_jd: bool,
    is_current: bool,
    scoring: &'a ScoringSettings,
}

fn score_entity_bullets(
    db: &Db,
    ctx: &mut ScoreCtx<'_>,
    entity_id: &str,
    entity_score: f32,
    bullet_raw: &mut HashMap<String, f32>,
    exp_context: Option<ExpBulletContext<'_>>,
) -> Result<()> {
    for b in db.list_bullets(Some(entity_id))? {
        if b.exclude {
            continue;
        }
        let (mut b_val, hit_count) = score_text_fields(ctx, &b.text, 1.5);
        if entity_score > 0.0 {
            b_val += (entity_score * 0.15).min(3.0);
        }
        if let Some(exp) = exp_context {
            let penalty = if exp.tech_jd {
                soft_role_penalty(exp.title, exp.org, &b.text, exp.tags, exp.scoring)
            } else {
                1.0
            };
            b_val *= penalty;
            if b_val > 0.0 && hit_count == 0 && penalty < 1.0 {
                b_val = 0.0;
            }
            if exp.is_current && b_val > 0.0 && hit_count > 0 && penalty >= 1.0 {
                b_val += 2.5;
            }
        }
        bullet_raw.insert(format!("{}:{}", b.entity_id, b.position), b_val);
    }
    Ok(())
}

fn score_text(db: &Db, jd: &str) -> Result<ScoreResult> {
    let settings = db.get_settings()?;
    let scoring = &settings.scoring;
    let vocab = build_vocabulary(db, &scoring.aliases)?;
    let wanted = wanted_terms(jd, &vocab, scoring);
    let wanted_set: HashSet<String> = wanted.keys().cloned().collect();
    let tech_jd =
        scoring.downrank_soft_roles && jd_looks_technical(jd, &scoring.technical_jd_markers);

    let mut all_matched: BTreeSet<String> = BTreeSet::new();
    let mut entity_raw: HashMap<String, f32> = HashMap::new();
    let mut bullet_raw: HashMap<String, f32> = HashMap::new();
    let mut skill_raw: HashMap<String, f32> = HashMap::new();

    let mut ctx = ScoreCtx {
        wanted: &wanted,
        wanted_set: &wanted_set,
        aliases: &scoring.aliases,
        all_matched: &mut all_matched,
    };

    for e in &db.list_experience()? {
        if e.exclude {
            continue;
        }
        let is_current = e.end_date.as_deref().map(str::trim).is_some_and(|d| {
            d.eq_ignore_ascii_case("present") || d.eq_ignore_ascii_case("current")
        });
        let text = join_entity_text(
            &[&e.title, &e.organization, e.notes.as_deref().unwrap_or("")],
            &e.keywords,
        );
        let (mut e_score, _) = score_text_fields(&mut ctx, &text, 1.0);
        let penalty = if tech_jd {
            soft_role_penalty(&e.title, &e.organization, "", &e.tags, scoring)
        } else {
            1.0
        };
        e_score *= penalty;
        if is_current && e_score > 0.0 && penalty >= 1.0 {
            e_score += 2.0;
        }
        entity_raw.insert(e.id.clone(), e_score);
        score_entity_bullets(
            db,
            &mut ctx,
            &e.id,
            e_score,
            &mut bullet_raw,
            Some(ExpBulletContext {
                title: &e.title,
                org: &e.organization,
                tags: &e.tags,
                tech_jd,
                is_current,
                scoring,
            }),
        )?;
    }

    for p in db.list_projects()? {
        if p.exclude {
            continue;
        }
        let text = join_entity_text(&[&p.name, p.notes.as_deref().unwrap_or("")], &p.keywords);
        let (e_score, _) = score_text_fields(&mut ctx, &text, 1.0);
        entity_raw.insert(p.id.clone(), e_score);
        score_entity_bullets(db, &mut ctx, &p.id, e_score, &mut bullet_raw, None)?;
    }

    for e in db.list_education()? {
        if e.exclude {
            continue;
        }
        let text = join_entity_text(
            &[
                &e.institution,
                e.degree.as_deref().unwrap_or(""),
                e.minor.as_deref().unwrap_or(""),
                e.notes.as_deref().unwrap_or(""),
            ],
            &e.keywords,
        );
        let (e_score, _) = score_text_fields(&mut ctx, &text, 1.0);
        entity_raw.insert(e.id, e_score);
    }

    for a in db.list_awards()? {
        if a.exclude {
            continue;
        }
        let text = join_entity_text(
            &[
                &a.name,
                a.issuer.as_deref().unwrap_or(""),
                a.notes.as_deref().unwrap_or(""),
            ],
            &a.keywords,
        );
        let (e_score, _) = score_text_fields(&mut ctx, &text, 1.0);
        entity_raw.insert(a.id, e_score);
    }

    for c in db.list_certifications()? {
        if c.exclude {
            continue;
        }
        let text = join_entity_text(
            &[
                &c.name,
                c.issuer.as_deref().unwrap_or(""),
                c.notes.as_deref().unwrap_or(""),
            ],
            &c.keywords,
        );
        let (e_score, _) = score_text_fields(&mut ctx, &text, 1.0);
        entity_raw.insert(c.id, e_score);
    }

    for cls in db.list_classes()? {
        if cls.exclude {
            continue;
        }
        let text = join_entity_text(
            &[
                &cls.code,
                &cls.name,
                cls.semester.as_deref().unwrap_or(""),
                cls.institution.as_deref().unwrap_or(""),
                cls.notes.as_deref().unwrap_or(""),
            ],
            &cls.keywords,
        );
        let (e_score, _) = score_text_fields(&mut ctx, &text, 1.0);
        entity_raw.insert(cls.id, e_score);
    }

    for p in db.list_publications()? {
        if p.exclude {
            continue;
        }
        let coauthors = p.coauthors.join(" ");
        let text = join_entity_text(
            &[
                &p.title,
                p.venue.as_deref().unwrap_or(""),
                &coauthors,
                p.notes.as_deref().unwrap_or(""),
            ],
            &p.keywords,
        );
        let (e_score, _) = score_text_fields(&mut ctx, &text, 1.0);
        entity_raw.insert(p.id.clone(), e_score);
        score_entity_bullets(db, &mut ctx, &p.id, e_score, &mut bullet_raw, None)?;
    }

    const SKILL_DIRECT_REQUIRED: f32 = 60.0;
    const SKILL_DIRECT_PREFERRED: f32 = 20.0;
    const SKILL_DIRECT_CONTEXT: f32 = 14.0;
    const SKILL_AUX_DIRECT_CAP: f32 = 3.0;
    const SKILL_INDIRECT_CAP: f32 = 7.0;

    for s in db.list_skills()? {
        if s.exclude {
            continue;
        }
        let canon_name = canonicalize(&s.name, &scoring.aliases);
        let name_weight = wanted.get(&canon_name).copied().unwrap_or(0);
        let aux_text = join_entity_text(&[s.notes.as_deref().unwrap_or("")], &s.keywords);
        let mut aux_hits = matched_terms(&aux_text, ctx.wanted_set, ctx.aliases);
        aux_hits.remove(&canon_name);

        let aux_sum: f32 = aux_hits
            .iter()
            .map(|t| *ctx.wanted.get(t).unwrap_or(&0) as f32)
            .sum();

        let mut score = if name_weight > 0 {
            ctx.all_matched.insert(canon_name);
            ctx.all_matched.extend(aux_hits.iter().cloned());
            let direct_base = if name_weight >= WEIGHT_REQUIRED {
                SKILL_DIRECT_REQUIRED
            } else if name_weight >= WEIGHT_PREFERRED {
                SKILL_DIRECT_PREFERRED
            } else {
                SKILL_DIRECT_CONTEXT
            };
            direct_base + (aux_sum * 0.5).min(SKILL_AUX_DIRECT_CAP)
        } else if !aux_hits.is_empty() {
            ctx.all_matched.extend(aux_hits.iter().cloned());
            let aux_req_hits = aux_hits
                .iter()
                .filter(|t| *ctx.wanted.get(*t).unwrap_or(&0) >= WEIGHT_REQUIRED)
                .count();
            ((tier_bonus(aux_req_hits, aux_hits.len()) + aux_sum) * 0.25).min(SKILL_INDIRECT_CAP)
        } else {
            0.0
        };

        if tech_jd {
            score *= soft_skill_penalty(
                s.category.as_deref().unwrap_or(""),
                &s.name,
                &s.tags,
                scoring,
            );
        }
        skill_raw.insert(s.id, score);
    }

    let mut missing: BTreeSet<String> = wanted
        .iter()
        .filter(|(t, w)| **w >= 3 && !all_matched.contains(*t))
        .map(|(t, _)| t.clone())
        .collect();

    let low = jd.to_lowercase();
    for term in &scoring.common_missing_terms {
        if contains_term(&low, term) && !all_matched.iter().any(|m| m == term) {
            missing.insert(term.clone());
        }
    }

    let matched: Vec<String> = all_matched.into_iter().collect();

    let mut bullet_scores = normalize_map(bullet_raw);
    let mut entity_scores = normalize_map(entity_raw);
    let mut skill_scores = normalize_map(skill_raw);

    let (engine, fit_extra) = match blend_with_embeddings(
        db,
        jd,
        tech_jd,
        scoring,
        &mut bullet_scores,
        &mut entity_scores,
        &mut skill_scores,
    ) {
        Ok(id) => (
            format!("hybrid-{id}"),
            format!(" Hybrid MiniLM ranking active ({id})."),
        ),
        Err(reason) => (
            "local-heuristic".into(),
            format!(" Lexical-only ({reason})."),
        ),
    };

    apply_entity_link_skill_boost(
        db,
        tech_jd,
        scoring,
        &entity_scores,
        &bullet_scores,
        &mut skill_scores,
    )?;

    let fit_summary = format!(
        "Matched {} vocabulary terms across candidate evidence.{}",
        matched.len(),
        fit_extra
    );

    Ok(ScoreResult {
        engine,
        schema_version: crate::api::SCHEMA_VERSION,
        bullet_scores,
        entity_scores,
        skill_scores,
        matched_terms: matched,
        missing_critical_terms: missing.into_iter().collect(),
        fit_summary,
    })
}

fn apply_entity_link_skill_boost(
    db: &Db,
    tech_jd: bool,
    scoring: &ScoringSettings,
    entity_scores: &BTreeMap<String, f32>,
    bullet_scores: &BTreeMap<String, f32>,
    skill_scores: &mut BTreeMap<String, f32>,
) -> Result<()> {
    let links = db.list_entity_links(None)?;
    if links.is_empty() {
        return Ok(());
    }

    let mut entity_strength: HashMap<String, f32> = HashMap::new();
    for (id, score) in entity_scores {
        if *score > 0.0 {
            entity_strength.insert(id.clone(), *score);
        }
    }
    for (bref, score) in bullet_scores {
        if *score > 0.0 {
            if let Some(eid) = crate::BulletRef::entity_id_of(bref) {
                let entry = entity_strength.entry(eid.to_string()).or_insert(0.0);
                if *score > *entry {
                    *entry = *score;
                }
            }
        }
    }

    let mut best_link_by_skill: HashMap<String, f32> = HashMap::new();
    for link in links {
        for (maybe_skill, maybe_entity) in
            [(&link.from_id, &link.to_id), (&link.to_id, &link.from_id)]
        {
            if let Some(&strength) = entity_strength.get(maybe_entity) {
                let entry = best_link_by_skill.entry(maybe_skill.clone()).or_insert(0.0);
                if strength > *entry {
                    *entry = strength;
                }
            }
        }
    }

    for s in db.list_skills()? {
        if s.exclude {
            continue;
        }
        let Some(&strength) = best_link_by_skill.get(&s.id) else {
            continue;
        };
        if strength < 0.25 {
            continue;
        }
        let mut boost = (0.12 * strength).min(0.12);
        if tech_jd {
            boost *= soft_skill_penalty(
                s.category.as_deref().unwrap_or(""),
                &s.name,
                &s.tags,
                scoring,
            );
        }
        if boost > 0.0 {
            let base = skill_scores.get(&s.id).copied().unwrap_or(0.0);
            let next = ((base + boost * (1.0 - base)).min(1.0) * 1000.0).round() / 1000.0;
            skill_scores.insert(s.id, next);
        }
    }
    Ok(())
}

const LEXICAL_WEIGHT: f32 = 0.7;
const EMBED_WEIGHT: f32 = 0.3;
const SEMANTIC_ONLY_CEILING: f32 = 0.18;

fn blend_with_embeddings(
    db: &Db,
    jd: &str,
    tech_jd: bool,
    scoring: &ScoringSettings,
    bullet_scores: &mut BTreeMap<String, f32>,
    entity_scores: &mut BTreeMap<String, f32>,
    skill_scores: &mut BTreeMap<String, f32>,
) -> std::result::Result<&'static str, String> {
    let embedder = crate::embed::try_global().ok_or_else(|| "model not loaded".to_string())?;

    // Collect texts to embed: JD + every scored bullet/entity/skill text.
    let mut keys: Vec<String> = Vec::new();
    let mut texts: Vec<String> = Vec::new();
    keys.push("__jd__".into());
    texts.push(jd.to_string());

    for e in db.list_experience().unwrap_or_default() {
        if e.exclude {
            continue;
        }
        for b in db.list_bullets(Some(&e.id)).unwrap_or_default() {
            if b.exclude {
                continue;
            }
            let bref = format!("{}:{}", e.id, b.position);
            if bullet_scores.contains_key(&bref) {
                keys.push(bref);
                texts.push(format!("{} {} | {}", e.title, e.organization, b.text));
            }
        }
    }
    for p in db.list_projects().unwrap_or_default() {
        if p.exclude {
            continue;
        }
        for b in db.list_bullets(Some(&p.id)).unwrap_or_default() {
            if b.exclude {
                continue;
            }
            let bref = format!("{}:{}", p.id, b.position);
            if bullet_scores.contains_key(&bref) {
                keys.push(bref);
                texts.push(format!("{} | {}", p.name, b.text));
            }
        }
    }
    for p in db.list_publications().unwrap_or_default() {
        if p.exclude {
            continue;
        }
        for b in db.list_bullets(Some(&p.id)).unwrap_or_default() {
            if b.exclude {
                continue;
            }
            let bref = format!("{}:{}", p.id, b.position);
            if bullet_scores.contains_key(&bref) {
                keys.push(bref);
                texts.push(format!("{} | {}", p.title, b.text));
            }
        }
    }
    for (id, _) in entity_scores.clone() {
        if let Some(kind) = EntityKind::from_id(&id) {
            if let Ok(entity) = db.get_entity(kind, &id) {
                keys.push(format!("entity:{id}"));
                texts.push(entity.scoring_text());
            }
        }
    }
    for (id, _) in skill_scores.clone() {
        if let Ok(entity) = db.get_entity(EntityKind::Skill, &id) {
            keys.push(format!("skill:{id}"));
            texts.push(entity.scoring_text());
        }
    }

    // Also embed zero-score bullets that exist so MiniLM can resurrect relevant ones.
    for e in db.list_experience().unwrap_or_default() {
        if e.exclude {
            continue;
        }
        for b in db.list_bullets(Some(&e.id)).unwrap_or_default() {
            if b.exclude {
                continue;
            }
            let bref = format!("{}:{}", e.id, b.position);
            if !keys.iter().any(|k| k == &bref) {
                keys.push(bref.clone());
                texts.push(format!("{} {} | {}", e.title, e.organization, b.text));
                bullet_scores.entry(bref).or_insert(0.0);
            }
        }
    }
    for p in db.list_projects().unwrap_or_default() {
        if p.exclude {
            continue;
        }
        for b in db.list_bullets(Some(&p.id)).unwrap_or_default() {
            if b.exclude {
                continue;
            }
            let bref = format!("{}:{}", p.id, b.position);
            if !keys.iter().any(|k| k == &bref) {
                keys.push(bref.clone());
                texts.push(format!("{} | {}", p.name, b.text));
                bullet_scores.entry(bref).or_insert(0.0);
            }
        }
    }
    for p in db.list_publications().unwrap_or_default() {
        if p.exclude {
            continue;
        }
        for b in db.list_bullets(Some(&p.id)).unwrap_or_default() {
            if b.exclude {
                continue;
            }
            let bref = format!("{}:{}", p.id, b.position);
            if !keys.iter().any(|k| k == &bref) {
                keys.push(bref.clone());
                texts.push(format!("{} | {}", p.title, b.text));
                bullet_scores.entry(bref).or_insert(0.0);
            }
        }
    }
    for s in db.list_skills().unwrap_or_default() {
        if s.exclude {
            continue;
        }
        let key = format!("skill:{}", s.id);
        if !keys.iter().any(|k| k == &key) {
            keys.push(key);
            texts.push(join_entity_text(
                &[&s.name, s.notes.as_deref().unwrap_or("")],
                &s.keywords,
            ));
            skill_scores.entry(s.id.clone()).or_insert(0.0);
        }
    }

    let vectors = embedder.embed(&texts)?;
    if vectors.len() != keys.len() {
        return Err(format!(
            "embed count mismatch {} vs {}",
            vectors.len(),
            keys.len()
        ));
    }
    let jd_vec = &vectors[0];

    let mut emb_bullet: HashMap<String, f32> = HashMap::new();
    let mut emb_entity: HashMap<String, f32> = HashMap::new();
    let mut emb_skill: HashMap<String, f32> = HashMap::new();

    for (i, key) in keys.iter().enumerate().skip(1) {
        let sim = crate::embed::cosine(jd_vec, &vectors[i]);
        if let Some(rest) = key.strip_prefix("entity:") {
            emb_entity.insert(rest.to_string(), sim);
        } else if let Some(rest) = key.strip_prefix("skill:") {
            let mut s = sim;
            if tech_jd {
                if let Ok(sk) = db.get_skill(rest) {
                    s *= soft_skill_penalty(
                        sk.category.as_deref().unwrap_or(""),
                        &sk.name,
                        &sk.tags,
                        scoring,
                    );
                }
            }
            emb_skill.insert(rest.to_string(), s);
        } else {
            // Apply soft-role penalty on tech JDs after semantic score too.
            let mut s = sim;
            if tech_jd {
                if let Some(eid) = crate::BulletRef::entity_id_of(key) {
                    if let Ok(e) = db.get_experience(eid) {
                        s *= soft_role_penalty(&e.title, &e.organization, "", &e.tags, scoring);
                    }
                }
            }
            emb_bullet.insert(key.clone(), s);
        }
    }

    let emb_bullet_n = normalize_map(emb_bullet);
    let emb_entity_n = normalize_map(emb_entity);
    let emb_skill_n = normalize_map(emb_skill);

    for (k, lex) in bullet_scores.clone() {
        let emb = emb_bullet_n.get(&k).copied().unwrap_or(0.0);
        let blended = LEXICAL_WEIGHT * lex + EMBED_WEIGHT * emb;
        if blended > 0.0 {
            bullet_scores.insert(k, ((blended * 1000.0).round()) / 1000.0);
        } else {
            bullet_scores.remove(&k);
        }
    }
    // Promote strong semantic-only bullets, capped strictly below lexical requirement tier
    for (k, emb) in &emb_bullet_n {
        if !bullet_scores.contains_key(k) && *emb >= 0.35 {
            let blended = (EMBED_WEIGHT * *emb).min(SEMANTIC_ONLY_CEILING);
            bullet_scores.insert(k.clone(), ((blended * 1000.0).round()) / 1000.0);
        }
    }

    for (k, lex) in entity_scores.clone() {
        let emb = emb_entity_n.get(&k).copied().unwrap_or(0.0);
        let blended = LEXICAL_WEIGHT * lex + EMBED_WEIGHT * emb;
        entity_scores.insert(k, ((blended * 1000.0).round()) / 1000.0);
    }
    for (k, lex) in skill_scores.clone() {
        let emb = emb_skill_n.get(&k).copied().unwrap_or(0.0);
        let blended = LEXICAL_WEIGHT * lex + EMBED_WEIGHT * emb;
        if blended > 0.0 {
            skill_scores.insert(k, ((blended * 1000.0).round()) / 1000.0);
        } else {
            skill_scores.remove(&k);
        }
    }
    for (k, emb) in &emb_skill_n {
        if !skill_scores.contains_key(k) && *emb >= 0.35 {
            let blended = (EMBED_WEIGHT * *emb).min(SEMANTIC_ONLY_CEILING);
            skill_scores.insert(k.clone(), ((blended * 1000.0).round()) / 1000.0);
        }
    }

    // Drop soft-role bullets that remain near-zero after blend on tech JDs.
    if tech_jd {
        bullet_scores.retain(|k, v| {
            if *v >= 0.08 {
                return true;
            }
            if let Some(eid) = crate::BulletRef::entity_id_of(k) {
                if let Ok(e) = db.get_experience(eid) {
                    return soft_role_penalty(&e.title, &e.organization, "", &e.tags, scoring)
                        >= 1.0;
                }
            }
            true
        });
    }

    Ok(embedder.model_id())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::*;

    #[test]
    fn scores_python_bullet_higher() {
        std::env::set_var("ABLEBASE_LEXICAL_ONLY", "1");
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
    fn tag_penalty_dampens_volunteer_role_on_tech_jd() {
        std::env::set_var("ABLEBASE_LEXICAL_ONLY", "1");
        let db = Db::open_in_memory().unwrap();
        db.upsert_settings(&LibrarySettings::preset("tech-starter").unwrap())
            .unwrap();
        db.upsert_experience(Experience {
            id: "experience/work".into(),
            title: "Software Engineer".into(),
            organization: "TechCorp".into(),
            location: None,
            start_date: None,
            end_date: None,
            employment_type: None,
            notes: None,
            keywords: vec!["python".into()],
            tags: vec!["work".into(), "tech".into()],
            exclude: false,
            exclude_from_portfolio: None,
            sort_hint: 0,
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_bullet(Bullet {
            id: "experience/work:0".into(),
            entity_id: "experience/work".into(),
            entity_kind: "experience".into(),
            position: 0,
            text: "Maintained Python backend services".into(),
            exclude: false,
            exclude_from_portfolio: None,
        })
        .unwrap();

        db.upsert_experience(Experience {
            id: "experience/volunteer".into(),
            title: "Community Coordinator".into(),
            organization: "Local Group".into(),
            location: None,
            start_date: None,
            end_date: None,
            employment_type: None,
            notes: None,
            keywords: vec!["python".into()],
            tags: vec!["volunteer".into()],
            exclude: false,
            exclude_from_portfolio: None,
            sort_hint: 0,
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_bullet(Bullet {
            id: "experience/volunteer:0".into(),
            entity_id: "experience/volunteer".into(),
            entity_kind: "experience".into(),
            position: 0,
            text: "Wrote Python helper scripts for volunteers".into(),
            exclude: false,
            exclude_from_portfolio: None,
        })
        .unwrap();

        db.upsert_job(Job {
            id: "job/tech".into(),
            title: Some("Backend Engineer".into()),
            company: None,
            source_url: None,
            jd_text: "Software engineer role. Must have Python backend development experience."
                .into(),
            mode: "job".into(),
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();

        let s = score_job(&db, "job/tech").unwrap();
        let work = s
            .bullet_scores
            .get("experience/work:0")
            .copied()
            .unwrap_or(0.0);
        let vol = s
            .bullet_scores
            .get("experience/volunteer:0")
            .copied()
            .unwrap_or(0.0);
        assert!(
            work > vol,
            "work role should outrank volunteer role ({work} vs {vol})"
        );
    }

    #[test]
    fn neutral_defaults_do_not_penalize_non_tech_or_inject_tech_missing() {
        std::env::set_var("ABLEBASE_LEXICAL_ONLY", "1");
        let db = Db::open_in_memory().unwrap();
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
        assert_eq!(
            s.bullet_scores.get("experience/community:0").copied(),
            Some(1.0)
        );
        assert!(
            !s.missing_critical_terms.contains(&"ai".to_string()),
            "neutral defaults must not inject hardcoded COMMON_TECH terms: {:?}",
            s.missing_critical_terms
        );
    }

    #[test]
    fn jd_looks_technical_requires_word_boundaries() {
        let tech = crate::models::LibrarySettings::preset("tech-starter").unwrap();
        let markers = &tech.scoring.technical_jd_markers;
        // Trimmed "ml" and "ai" must not match "html" or "email"/"detail"
        assert!(!jd_looks_technical(
            "HTML email detail writing role",
            markers
        ));
        assert!(jd_looks_technical("Python ML and AI engineer", markers));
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
    fn entity_link_boosts_skill_connected_to_high_scoring_experience() {
        std::env::set_var("ABLEBASE_LEXICAL_ONLY", "1");
        let db = Db::open_in_memory().unwrap();
        db.upsert_experience(Experience {
            id: "experience/ml".into(),
            title: "ML Intern".into(),
            organization: "Acme".into(),
            location: None,
            start_date: None,
            end_date: None,
            employment_type: None,
            notes: None,
            keywords: vec!["python".into(), "pytorch".into()],
            tags: vec![],
            exclude: false,
            exclude_from_portfolio: None,
            sort_hint: 0,
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_skill(Skill {
            id: "skills/languages/rust".into(),
            name: "Rust".into(),
            category: Some("languages".into()),
            skill_kind: "skill".into(),
            years: None,
            started: None,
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
        db.upsert_skill(Skill {
            id: "skills/tools/docker".into(),
            name: "Docker".into(),
            category: Some("tools".into()),
            skill_kind: "tool".into(),
            years: None,
            started: None,
            notes: None,
            keywords: vec!["docker".into()],
            tags: vec![],
            exclude: false,
            exclude_from_portfolio: None,
            sort_hint: 0,
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_entity_link(EntityLink {
            from_id: "experience/ml".into(),
            to_id: "skills/languages/rust".into(),
            rel: "skills".into(),
        })
        .unwrap();
        db.upsert_job(Job {
            id: "job/ml".into(),
            title: Some("ML".into()),
            company: None,
            source_url: None,
            jd_text: "Requirements: Python and PyTorch required.".into(),
            mode: "job".into(),
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();

        let s = score_job(&db, "job/ml").unwrap();
        assert!(
            s.skill_scores
                .get("skills/languages/rust")
                .copied()
                .unwrap_or(0.0)
                > 0.0
        );
        assert_eq!(
            s.skill_scores
                .get("skills/tools/docker")
                .copied()
                .unwrap_or(0.0),
            0.0
        );
    }

    #[test]
    fn direct_skill_name_matches_beat_unmentioned_notes_and_keyword_hits() {
        std::env::set_var("ABLEBASE_LEXICAL_ONLY", "1");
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
            .map(|(id, _, _)| s.skill_scores[*id])
            .fold(f32::INFINITY, f32::min);
        let max_incidental = incidental_skills
            .iter()
            .map(|(id, _, _, _, _)| s.skill_scores[*id])
            .fold(0.0_f32, f32::max);
        assert!(
            min_direct > max_incidental,
            "every direct JD skill ({min_direct}) must outscore every unmentioned skill ({max_incidental}): {:?}",
            s.skill_scores
        );
    }

    #[test]
    fn required_skills_strictly_outscore_bonus_and_present_role_gets_recency_nudge() {
        std::env::set_var("ABLEBASE_LEXICAL_ONLY", "1");
        let db = Db::open_in_memory().unwrap();
        let settings = LibrarySettings::preset("tech-starter").unwrap();
        db.upsert_settings(&settings).unwrap();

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
            "required Go must beat bonus Machine Learning even with link boost: {:?}",
            s.skill_scores
        );
        assert!(
            s.bullet_scores["experience/current:0"] > s.bullet_scores["experience/past:0"],
            "present role matching bullet must outscore identical past role bullet: {:?}",
            s.bullet_scores
        );
    }
}
