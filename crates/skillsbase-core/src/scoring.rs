//! Local-heuristic scoring — docs/scoring.md

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use crate::db::Db;
use crate::error::Result;
use crate::models::ScoreResult;

const NOISE: &[&str] = &[
    "office", "location", "hybrid", "onsite", "equal", "opportunity", "employer", "status",
    "the", "and", "for", "with", "you", "our", "will", "are", "this", "that", "from", "have",
];

const SHORT_ALLOW: &[&str] = &["c", "go", "r", "ai", "ml", "ui", "ux"];

const ALIASES: &[(&str, &str)] = &[
    ("js", "javascript"),
    ("ts", "typescript"),
    ("k8s", "kubernetes"),
    ("postgres", "postgresql"),
    ("golang", "go"),
    ("node", "nodejs"),
    ("react.js", "react"),
    ("next.js", "nextjs"),
];

const COMMON_TECH: &[&str] = &[
    "rust", "go", "python", "java", "typescript", "javascript", "kubernetes", "docker",
    "aws", "azure", "gcp", "kafka", "spark", "terraform", "graphql", "mongodb", "postgresql",
    "redis", "react", "svelte", "pytorch", "tensorflow",
];

const WEIGHT_REQUIRED: i32 = 4;
const WEIGHT_PREFERRED: i32 = 2;
const WEIGHT_CONTEXT: i32 = 1;

fn canonicalize(term: &str) -> String {
    let t = term.to_lowercase();
    for (alias, canon) in ALIASES {
        if t == *alias {
            return (*canon).to_string();
        }
    }
    t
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
    // word-boundary-ish: not alphanumeric on either side
    let bytes = hay.as_bytes();
    let tbytes = term.as_bytes();
    let mut i = 0;
    while i + tbytes.len() <= bytes.len() {
        if hay[i..].starts_with(&term) {
            let before_ok = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
            let after = i + tbytes.len();
            let after_ok = after >= bytes.len() || !bytes[after].is_ascii_alphanumeric();
            if before_ok && after_ok {
                return true;
            }
        }
        i += 1;
    }
    false
}

fn matched_terms(text: &str, terms: &HashSet<String>) -> HashSet<String> {
    let mut out = HashSet::new();
    for t in terms {
        let aliases = ALIASES
            .iter()
            .filter(|(_, c)| *c == t.as_str())
            .map(|(a, _)| *a)
            .chain(std::iter::once(t.as_str()));
        for a in aliases {
            if contains_term(text, a) {
                out.insert(t.clone());
                break;
            }
        }
    }
    out
}

fn build_vocabulary(db: &Db) -> Result<HashSet<String>> {
    let mut terms = HashSet::new();
    for e in db.list_experience()? {
        for k in e.keywords {
            let c = canonicalize(&k);
            if !is_noise(&c) {
                terms.insert(c);
            }
        }
    }
    for e in db.list_education()? {
        for k in e.keywords {
            let c = canonicalize(&k);
            if !is_noise(&c) {
                terms.insert(c);
            }
        }
    }
    for p in db.list_projects()? {
        for k in p.keywords {
            let c = canonicalize(&k);
            if !is_noise(&c) {
                terms.insert(c);
            }
        }
    }
    for s in db.list_skills()? {
        let c = canonicalize(&s.name);
        if !is_noise(&c) {
            terms.insert(c);
        }
        for k in s.keywords {
            let c = canonicalize(&k);
            if !is_noise(&c) {
                terms.insert(c);
            }
        }
    }
    for a in db.list_awards()? {
        for k in a.keywords {
            let c = canonicalize(&k);
            if !is_noise(&c) {
                terms.insert(c);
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

fn wanted_terms(jd: &str, vocab: &HashSet<String>) -> HashMap<String, i32> {
    let mut wanted: HashMap<String, i32> = HashMap::new();
    let mut priority = String::from("context");
    let parts: Vec<&str> = jd
        .split(|c| c == '\n' || c == ';')
        .flat_map(|p| p.split(". "))
        .map(str::trim)
        .filter(|p| p.len() >= 20)
        .collect();

    for part in parts {
        priority = passage_priority(part, &priority);
        let w = match priority.as_str() {
            "required" => WEIGHT_REQUIRED,
            "preferred" => WEIGHT_PREFERRED,
            _ => WEIGHT_CONTEXT,
        };
        for t in matched_terms(part, vocab) {
            let cur = wanted.get(&t).copied().unwrap_or(0);
            if w > cur {
                wanted.insert(t, w);
            }
        }
    }

    for noise in ["office", "location", "hybrid", "onsite", "equal"] {
        wanted.remove(noise);
    }

    if regex_automat(&jd.to_lowercase()) {
        let e = wanted.entry("automation".into()).or_insert(0);
        if *e < 3 {
            *e = 3;
        }
    }

    wanted
}

fn regex_automat(low: &str) -> bool {
    // approximate \bautomat(?:e|es|ed|ing|ion)\b
    for needle in ["automate", "automates", "automated", "automating", "automation"] {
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
        return Ok(score_general(db)?);
    }
    score_text(db, &job.jd_text)
}

fn score_general(db: &Db) -> Result<ScoreResult> {
    let mut bullet_scores = BTreeMap::new();
    for b in db.list_bullets(None)? {
        if b.exclude {
            continue;
        }
        bullet_scores.insert(format!("{}:{}", b.entity_id, b.position), 0.5);
    }
    let mut entity_scores = BTreeMap::new();
    for e in db.list_experience()? {
        if !e.exclude {
            entity_scores.insert(e.id, 0.5);
        }
    }
    for e in db.list_education()? {
        if !e.exclude {
            entity_scores.insert(e.id, 0.5);
        }
    }
    for p in db.list_projects()? {
        if !p.exclude {
            entity_scores.insert(p.id, 0.5);
        }
    }
    let mut skill_scores = BTreeMap::new();
    for s in db.list_skills()? {
        if !s.exclude {
            skill_scores.insert(s.id, 0.5);
        }
    }
    Ok(ScoreResult {
        engine: "local-heuristic".into(),
        schema_version: 0,
        bullet_scores,
        entity_scores,
        skill_scores,
        matched_terms: vec![],
        missing_critical_terms: vec![],
        fit_summary: "general mode: neutral scores".into(),
    })
}

fn score_text(db: &Db, jd: &str) -> Result<ScoreResult> {
    let vocab = build_vocabulary(db)?;
    let wanted = wanted_terms(jd, &vocab);
    let wanted_set: HashSet<String> = wanted.keys().cloned().collect();

    let mut all_matched: BTreeSet<String> = BTreeSet::new();
    let mut entity_raw: HashMap<String, f32> = HashMap::new();
    let mut bullet_raw: HashMap<String, f32> = HashMap::new();
    let mut skill_raw: HashMap<String, f32> = HashMap::new();

    let experiences = db.list_experience()?;
    for e in &experiences {
        if e.exclude {
            continue;
        }
        let text = format!("{} {}", e.title, e.keywords.join(" "));
        let hits = matched_terms(&text, &wanted_set);
        all_matched.extend(hits.iter().cloned());
        let e_score: f32 = hits.iter().map(|t| *wanted.get(t).unwrap_or(&0) as f32).sum();
        entity_raw.insert(e.id.clone(), e_score);

        for b in db.list_bullets(Some(&e.id))? {
            if b.exclude {
                continue;
            }
            let b_hits = matched_terms(&b.text, &wanted_set);
            all_matched.extend(b_hits.iter().cloned());
            let mut b_val: f32 = b_hits
                .iter()
                .map(|t| *wanted.get(t).unwrap_or(&0) as f32 * 1.5)
                .sum();
            if e_score > 0.0 {
                b_val += e_score * 0.25;
            }
            bullet_raw.insert(format!("{}:{}", b.entity_id, b.position), b_val);
        }
    }

    for p in db.list_projects()? {
        if p.exclude {
            continue;
        }
        let text = format!("{} {}", p.name, p.keywords.join(" "));
        let hits = matched_terms(&text, &wanted_set);
        all_matched.extend(hits.iter().cloned());
        let e_score: f32 = hits.iter().map(|t| *wanted.get(t).unwrap_or(&0) as f32).sum();
        entity_raw.insert(p.id.clone(), e_score);
        for b in db.list_bullets(Some(&p.id))? {
            if b.exclude {
                continue;
            }
            let b_hits = matched_terms(&b.text, &wanted_set);
            all_matched.extend(b_hits.iter().cloned());
            let mut b_val: f32 = b_hits
                .iter()
                .map(|t| *wanted.get(t).unwrap_or(&0) as f32 * 1.5)
                .sum();
            if e_score > 0.0 {
                b_val += e_score * 0.25;
            }
            bullet_raw.insert(format!("{}:{}", b.entity_id, b.position), b_val);
        }
    }

    for e in db.list_education()? {
        if e.exclude {
            continue;
        }
        let text = format!(
            "{} {} {}",
            e.institution,
            e.degree.clone().unwrap_or_default(),
            e.keywords.join(" ")
        );
        let hits = matched_terms(&text, &wanted_set);
        all_matched.extend(hits.iter().cloned());
        let e_score: f32 = hits.iter().map(|t| *wanted.get(t).unwrap_or(&0) as f32).sum();
        entity_raw.insert(e.id, e_score);
    }

    for a in db.list_awards()? {
        if a.exclude {
            continue;
        }
        let text = format!("{} {}", a.name, a.keywords.join(" "));
        let hits = matched_terms(&text, &wanted_set);
        all_matched.extend(hits.iter().cloned());
        let e_score: f32 = hits.iter().map(|t| *wanted.get(t).unwrap_or(&0) as f32).sum();
        entity_raw.insert(a.id, e_score);
    }

    for s in db.list_skills()? {
        if s.exclude {
            continue;
        }
        let text = format!("{} {}", s.name, s.keywords.join(" "));
        let hits = matched_terms(&text, &wanted_set);
        all_matched.extend(hits.iter().cloned());
        let score: f32 = hits.iter().map(|t| *wanted.get(t).unwrap_or(&0) as f32).sum();
        skill_raw.insert(s.id, score);
    }

    let mut missing: BTreeSet<String> = wanted
        .iter()
        .filter(|(t, w)| **w >= 3 && !all_matched.contains(*t))
        .map(|(t, _)| t.clone())
        .collect();

    let low = jd.to_lowercase();
    for tech in COMMON_TECH {
        if contains_term(&low, tech) && !all_matched.iter().any(|m| m == tech) {
            missing.insert((*tech).to_string());
        }
    }

    let matched: Vec<String> = all_matched.into_iter().collect();
    let fit_summary = format!(
        "Matched {} vocabulary terms across candidate evidence.",
        matched.len()
    );

    Ok(ScoreResult {
        engine: "local-heuristic".into(),
        schema_version: 0,
        bullet_scores: normalize_map(bullet_raw),
        entity_scores: normalize_map(entity_raw),
        skill_scores: normalize_map(skill_raw),
        matched_terms: matched,
        missing_critical_terms: missing.into_iter().collect(),
        fit_summary,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::*;

    #[test]
    fn scores_python_bullet_higher() {
        let db = Db::open_in_memory().unwrap();
        db.upsert_experience(Experience {
            id: "experience/demo".into(),
            title: "Intern".into(),
            organization: "Acme".into(),
            location: None,
            start_date: None,
            end_date: None,
            employment_type: None,
            keywords: vec!["python".into(), "etl".into()],
            tags: vec![],
            exclude: false,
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
        })
        .unwrap();
        db.upsert_bullet(Bullet {
            id: "experience/demo:1".into(),
            entity_id: "experience/demo".into(),
            entity_kind: "experience".into(),
            position: 1,
            text: "Filed paperwork at the front desk".into(),
            exclude: false,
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
        let a = s.bullet_scores.get("experience/demo:0").copied().unwrap_or(0.0);
        let b = s.bullet_scores.get("experience/demo:1").copied().unwrap_or(0.0);
        assert!(a > b, "python bullet should outrank paperwork ({a} vs {b})");
    }
}
