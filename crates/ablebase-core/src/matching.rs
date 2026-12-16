//! Job-description ↔ library vocabulary matching — docs/scoring.md#matching
//!
//! One word-boundary matcher for every term. Ambiguity (short words like `Go`, `AI`, `R`)
//! lives in skill data (`aliases`, `case_sensitive`, `needs_context`) plus user
//! confirmation, never in per-term engine rules.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::db::Db;
use crate::error::{Error, Result};
use crate::models::{Job, ScoreResult, ScoringSettings, Skill};

pub(crate) const WEIGHT_REQUIRED: i32 = 4;
pub(crate) const WEIGHT_PREFERRED: i32 = 2;
pub(crate) const WEIGHT_CONTEXT: i32 = 1;
pub(crate) const WEIGHT_BOILERPLATE: i32 = 0;

/// A `needs_context` neighbor must start or end within this many characters of the hit.
pub const CONTEXT_WINDOW_CHARS: usize = 40;

/// Terms this short (in characters) also reject hyphen / dot / apostrophe compounds
/// (`go-to`, `AI-FOO`, `x.r`), so they only match as standalone words.
const SHORT_TERM_CHARS: usize = 2;

/// Lowercase without changing byte offsets, so hits found in the folded text index the
/// original text too. Characters whose lowercase form has a different UTF-8 length stay as-is.
pub(crate) fn fold_case(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        let mut lower = c.to_lowercase();
        match (lower.next(), lower.next()) {
            (Some(l), None) if l.len_utf8() == c.len_utf8() => out.push(l),
            _ => out.push(c),
        }
    }
    out
}

/// Word-boundary hits of `term` in `hay` (both already case-folded), as byte ranges.
fn hits(hay: &str, term: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    if term.is_empty() {
        return out;
    }
    let bytes = hay.as_bytes();
    let term_ends_alnum = term
        .as_bytes()
        .last()
        .is_some_and(u8::is_ascii_alphanumeric);
    let short_guard = term.chars().count() <= SHORT_TERM_CHARS;
    let mut from = 0;
    while let Some(pos) = hay[from..].find(term) {
        let i = from + pos;
        from = i + hay[i..].chars().next().map_or(1, char::len_utf8);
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
                && !(next == b'&' && bytes.get(after + 1).is_some_and(u8::is_ascii_alphanumeric))
                && !(short_guard
                    && matches!(next, b'-' | b'.')
                    && bytes.get(after + 1).is_some_and(u8::is_ascii_alphanumeric))
        };
        if before_ok && after_ok {
            out.push((i, after));
        }
    }
    out
}

/// Case-insensitive word-boundary containment.
pub fn contains_term(hay: &str, term: &str) -> bool {
    !hits(&fold_case(hay), &fold_case(term)).is_empty()
}

// ---------------------------------------------------------------------------
// Vocabulary
// ---------------------------------------------------------------------------

pub(crate) fn canonicalize(term: &str, aliases: &BTreeMap<String, String>) -> String {
    let t = term.trim().to_lowercase();
    aliases.get(&t).cloned().unwrap_or(t)
}

/// Case-insensitive stop-term set from settings.
pub(crate) fn stop_set(scoring: &ScoringSettings) -> HashSet<String> {
    scoring
        .stop_terms
        .iter()
        .map(|t| t.trim().to_lowercase())
        .filter(|t| !t.is_empty())
        .collect()
}

/// Stop terms and single characters from keywords. Skill names and aliases are explicit
/// vocabulary and skip the length rule (a skill named `R` or `C` still matches).
pub(crate) fn is_noise(t: &str, stop: &HashSet<String>) -> bool {
    let low = t.to_lowercase();
    stop.contains(&low) || low.chars().count() <= 1
}

/// `scoring.aliases` plus every skill's own `aliases` (alias → canonical skill name).
/// Library settings win when both define the same alias.
pub(crate) fn merged_aliases(
    scoring: &ScoringSettings,
    skills: &[Skill],
) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for s in skills {
        let canon = canonicalize(&s.name, &scoring.aliases);
        for a in &s.aliases {
            let key = a.trim().to_lowercase();
            if !key.is_empty() && key != canon {
                out.entry(key).or_insert_with(|| canon.clone());
            }
        }
    }
    for (k, v) in &scoring.aliases {
        out.insert(k.clone(), v.clone());
    }
    out
}

pub(crate) fn build_vocabulary(
    db: &Db,
    skills: &[Skill],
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
    for s in skills {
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
    for r in db.records()? {
        if r.excluded() {
            continue;
        }
        if r.id.starts_with("custom/") {
            if let Some(arr) = r.data["keywords"].as_array() {
                for k in arr.iter().filter_map(|v| v.as_str()) {
                    add(k);
                }
            }
            add(&r.primary());
        }
        for f in r.fields.as_array().into_iter().flatten() {
            if f["role"] == "keywords" {
                if let Some(arr) = f["value"].as_array() {
                    for k in arr.iter().filter_map(|v| v.as_str()) {
                        add(k);
                    }
                } else if let Some(s) = f["value"].as_str() {
                    for k in s.split([',', ';']) {
                        add(k);
                    }
                }
            }
        }
    }
    for s in skills {
        let c = canonicalize(&s.name, aliases);
        if !c.is_empty() && !stop.contains(&c) {
            terms.insert(c);
        }
    }
    Ok(terms)
}

/// Terms in `terms` that appear in `text` (directly or via an alias).
pub(crate) fn matched_terms(
    text: &str,
    terms: &HashSet<String>,
    aliases: &BTreeMap<String, String>,
) -> HashSet<String> {
    let folded = fold_case(text);
    let mut out = HashSet::new();
    for t in terms {
        let alias_hits = aliases
            .iter()
            .filter(|(_, c)| *c == t)
            .map(|(a, _)| a.as_str())
            .chain(std::iter::once(t.as_str()));
        for a in alias_hits {
            if !hits(&folded, &fold_case(a)).is_empty() {
                out.insert(t.clone());
                break;
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Job-description passages
// ---------------------------------------------------------------------------

pub(crate) fn passage_priority(part: &str, current: &str, scoring: &ScoringSettings) -> String {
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
    if low.len() < 60 {
        if scoring
            .boilerplate_headings
            .iter()
            .any(|h| !h.is_empty() && low.contains(h.as_str()))
        {
            return "boilerplate".into();
        }
        if scoring
            .intro_headings
            .iter()
            .any(|h| !h.is_empty() && low.contains(h.as_str()))
        {
            return "context".into();
        }
    }
    current.to_string()
}

fn priority_weight(priority: &str) -> i32 {
    match priority {
        "required" => WEIGHT_REQUIRED,
        "preferred" => WEIGHT_PREFERRED,
        "boilerplate" => WEIGHT_BOILERPLATE,
        _ => WEIGHT_CONTEXT,
    }
}

pub(crate) fn weight_label(weight: i32) -> &'static str {
    if weight >= WEIGHT_REQUIRED {
        "required"
    } else if weight >= WEIGHT_PREFERRED {
        "preferred"
    } else {
        "context"
    }
}

pub(crate) fn stem_bm25_token(token: &str) -> String {
    let t = token.trim_matches('.').to_ascii_lowercase();
    if t.len() < 5 || !t.chars().all(|c| c.is_ascii_alphanumeric()) {
        return t;
    }
    if let Some(stem) = t.strip_suffix("ies") {
        if stem.len() >= 3 {
            return format!("{stem}y");
        }
    }
    if let Some(stem) = t.strip_suffix("ing") {
        if stem.len() >= 4 {
            return stem.to_string();
        }
    }
    if let Some(stem) = t.strip_suffix("ed") {
        if stem.len() >= 4 {
            return stem.to_string();
        }
    }
    if let Some(stem) = t.strip_suffix("es") {
        if stem.len() >= 4
            && (stem.ends_with('s')
                || stem.ends_with('x')
                || stem.ends_with('z')
                || stem.ends_with("ch")
                || stem.ends_with("sh"))
        {
            return stem.to_string();
        }
    }
    if let Some(stem) = t.strip_suffix('s') {
        if stem.len() >= 4 && !stem.ends_with('s') {
            return stem.to_string();
        }
    }
    t
}

fn raw_bm25_tokens(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '+' | '#' | '.')))
        .map(|raw| raw.trim_matches('.').to_ascii_lowercase())
        .filter(|raw| raw.len() >= 2)
}

pub(crate) fn tokenize_bm25(text: &str) -> Vec<String> {
    raw_bm25_tokens(text)
        .map(|raw| stem_bm25_token(&raw))
        .collect()
}

const EXTRA_STOP: &[&str] = &[
    "the",
    "and",
    "for",
    "with",
    "from",
    "into",
    "that",
    "this",
    "are",
    "was",
    "were",
    "you",
    "your",
    "our",
    "will",
    "have",
    "has",
    "can",
    "all",
    "who",
    "how",
    "per",
    "about",
    "which",
    "their",
    "there",
    "these",
    "those",
    "other",
    "would",
    "could",
    "should",
    "being",
    "than",
    "requirements",
    "required",
    "preferred",
    "qualifications",
    "responsibilities",
];

pub fn content_tokens(text: &str) -> HashSet<String> {
    raw_bm25_tokens(text)
        .filter(|raw| !EXTRA_STOP.contains(&raw.as_str()))
        .collect()
}

fn is_bm25_stop(raw: &str, stemmed: &str, stop: &HashSet<String>) -> bool {
    stop.contains(raw)
        || stop.contains(stemmed)
        || EXTRA_STOP.contains(&raw)
        || EXTRA_STOP.contains(&stemmed)
}

/// Job description prepared once for matching: case-folded text plus passage weights.
pub(crate) struct JdText<'a> {
    raw: &'a str,
    folded: String,
    /// `(start, end, weight)` byte spans of each non-empty passage, in order.
    spans: Vec<(usize, usize, i32)>,
}

impl<'a> JdText<'a> {
    pub(crate) fn with_settings(raw: &'a str, scoring: &ScoringSettings) -> Self {
        let mut spans = Vec::new();
        let mut priority = String::from("context");
        let mut line_start = 0;
        for line in raw.split(['\n', ';']) {
            let mut seg_start = line_start;
            for seg in line.split(". ") {
                let trimmed = seg.trim();
                if !trimmed.is_empty() {
                    priority = passage_priority(trimmed, &priority, scoring);
                    let start = seg_start + (seg.len() - seg.trim_start().len());
                    spans.push((start, start + trimmed.len(), priority_weight(&priority)));
                }
                seg_start += seg.len() + 2;
            }
            line_start += line.len() + 1;
        }
        Self {
            raw,
            folded: fold_case(raw),
            spans,
        }
    }

    #[cfg(test)]
    pub(crate) fn new(raw: &'a str) -> Self {
        Self::with_settings(raw, &ScoringSettings::default())
    }

    fn bm25_query(&self, stop: &HashSet<String>) -> HashMap<String, f32> {
        let mut out: HashMap<String, f32> = HashMap::new();
        for &(start, end, weight) in &self.spans {
            if weight <= WEIGHT_BOILERPLATE {
                continue;
            }
            let tier_scale = (weight as f32) / (WEIGHT_REQUIRED as f32);
            for raw in raw_bm25_tokens(&self.raw[start..end]) {
                let stemmed = stem_bm25_token(&raw);
                if is_bm25_stop(&raw, &stemmed, stop) {
                    continue;
                }
                let cur = out.entry(stemmed).or_insert(0.0);
                if tier_scale > *cur {
                    *cur = tier_scale;
                }
            }
        }
        out
    }

    fn non_boilerplate_text(&self) -> String {
        let parts: Vec<&str> = self
            .spans
            .iter()
            .filter(|(_, _, w)| *w > WEIGHT_BOILERPLATE)
            .map(|&(s, e, _)| self.raw[s..e].trim())
            .filter(|s| !s.is_empty())
            .collect();
        if parts.is_empty() {
            self.raw.trim().to_string()
        } else {
            parts.join("\n")
        }
    }

    fn weight_at(&self, pos: usize) -> i32 {
        self.spans
            .iter()
            .find(|(s, e, _)| pos >= *s && pos < *e)
            .map_or(WEIGHT_CONTEXT, |(_, _, w)| *w)
    }

    /// Strongest passage weight among hits of any of `surfaces` (excluding weight-0 boilerplate), or `None`.
    fn best_weight<'s>(&self, surfaces: impl IntoIterator<Item = &'s str>) -> Option<i32> {
        surfaces
            .into_iter()
            .flat_map(|s| hits(&self.folded, &fold_case(s)))
            .map(|(start, _)| self.weight_at(start))
            .filter(|w| *w > WEIGHT_BOILERPLATE)
            .max()
    }
}

// ---------------------------------------------------------------------------
// Skill matching with per-skill flags
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SurfaceSource {
    Name,
    SkillAlias,
    LibraryAlias,
}

#[derive(Debug, Clone)]
struct Surface {
    text: String,
    folded: String,
    exact_case: bool,
    source: SurfaceSource,
}

/// One skill's JD spellings and flags.
#[derive(Debug, Clone)]
pub(crate) struct SkillMatcher {
    pub id: String,
    pub name: String,
    pub exclude: bool,
    pub canonical: String,
    surfaces: Vec<Surface>,
    context: Vec<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct SkillHit {
    /// Text as it appears in the job description.
    pub term: String,
    pub weight: i32,
    pub reason: String,
}

#[derive(Debug, Clone)]
pub(crate) enum SkillOutcome {
    Matched(SkillHit),
    /// The JD contains a spelling, but the skill's flags rejected every occurrence.
    Unresolved(SkillHit),
    Absent,
}

impl SkillMatcher {
    pub(crate) fn new(skill: &Skill, aliases: &BTreeMap<String, String>) -> Self {
        let canonical = canonicalize(&skill.name, aliases);
        let mut surfaces: Vec<Surface> = Vec::new();
        let mut push = |text: &str, exact_case: bool, source: SurfaceSource| {
            let text = text.trim();
            let folded = fold_case(text);
            if !folded.is_empty() && !surfaces.iter().any(|s| s.folded == folded) {
                surfaces.push(Surface {
                    text: text.to_string(),
                    folded,
                    exact_case,
                    source,
                });
            }
        };
        push(&skill.name, skill.case_sensitive, SurfaceSource::Name);
        for a in &skill.aliases {
            push(a, skill.case_sensitive, SurfaceSource::SkillAlias);
        }
        push(&canonical, false, SurfaceSource::LibraryAlias);
        for (alias, canon) in aliases {
            if *canon == canonical {
                push(alias, false, SurfaceSource::LibraryAlias);
            }
        }
        Self {
            id: skill.id.clone(),
            name: skill.name.clone(),
            exclude: skill.exclude,
            canonical,
            surfaces,
            context: skill
                .needs_context
                .iter()
                .map(|c| fold_case(c.trim()))
                .filter(|c| !c.is_empty())
                .collect(),
        }
    }

    fn context_near(&self, jd: &JdText<'_>, start: usize, end: usize) -> bool {
        let lo = jd.folded[..start]
            .char_indices()
            .rev()
            .nth(CONTEXT_WINDOW_CHARS.saturating_sub(1))
            .map_or(0, |(i, _)| i);
        let hi = jd.folded[end..]
            .char_indices()
            .nth(CONTEXT_WINDOW_CHARS)
            .map_or(jd.folded.len(), |(i, _)| end + i);
        self.context.iter().any(|c| {
            hits(&jd.folded, c)
                .into_iter()
                .any(|(cs, ce)| ce > lo && cs < hi && (cs, ce) != (start, end))
        })
    }

    pub(crate) fn evaluate(&self, jd: &JdText<'_>) -> SkillOutcome {
        let mut best: Option<SkillHit> = None;
        let mut rejected: Option<SkillHit> = None;
        for surface in &self.surfaces {
            for (start, end) in hits(&jd.folded, &surface.folded) {
                let weight = jd.weight_at(start);
                if weight <= WEIGHT_BOILERPLATE {
                    continue;
                }
                let found = &jd.raw[start..end];
                let failure = if surface.exact_case && found != surface.text {
                    Some(format!(
                        "case_sensitive: job text has '{found}', skill expects '{}'",
                        surface.text
                    ))
                } else if !self.context.is_empty() && !self.context_near(jd, start, end) {
                    Some(format!(
                        "needs_context: none of [{}] within {CONTEXT_WINDOW_CHARS} characters",
                        self.context.join(", ")
                    ))
                } else {
                    None
                };
                let hit = |reason: String| SkillHit {
                    term: found.to_string(),
                    weight,
                    reason,
                };
                match failure {
                    None => {
                        if best.as_ref().is_none_or(|b| weight > b.weight) {
                            best = Some(hit(match surface.source {
                                SurfaceSource::Name => "name".into(),
                                SurfaceSource::SkillAlias => {
                                    format!("skill alias '{}'", surface.text)
                                }
                                SurfaceSource::LibraryAlias => {
                                    format!("library alias '{}'", surface.text)
                                }
                            }));
                        }
                    }
                    Some(reason) => {
                        if rejected.as_ref().is_none_or(|r| weight > r.weight) {
                            rejected = Some(hit(reason));
                        }
                    }
                }
            }
        }
        match (best, rejected) {
            (Some(hit), _) => SkillOutcome::Matched(hit),
            (None, Some(hit)) => SkillOutcome::Unresolved(hit),
            (None, None) => SkillOutcome::Absent,
        }
    }
}

/// Everything scoring and the match proposal share for one job description.
pub(crate) struct JdMatch {
    pub aliases: BTreeMap<String, String>,
    pub stop: HashSet<String>,
    pub matchers: Vec<SkillMatcher>,
    pub outcomes: Vec<SkillOutcome>,
    /// Vocabulary terms the JD asks for, with their strongest passage weight.
    pub wanted: HashMap<String, i32>,
    /// Non-boilerplate BM25 query term weights (normalized by `WEIGHT_REQUIRED`).
    pub bm25_query: HashMap<String, f32>,
    /// Joined non-boilerplate JD text for cross-encoder reranking.
    pub non_boilerplate_jd: String,
    /// Watchlist `common_missing_terms` appearing outside weight-0 boilerplate spans.
    pub common_missing_hits: BTreeSet<String>,
}

impl JdMatch {
    pub(crate) fn compute(db: &Db, scoring: &ScoringSettings, jd: &str) -> Result<Self> {
        let skills = db.list_skills()?;
        let aliases = merged_aliases(scoring, &skills);
        let stop = stop_set(scoring);
        let vocab = build_vocabulary(db, &skills, &aliases, &stop)?;
        let jd = JdText::with_settings(jd, scoring);
        let matchers: Vec<SkillMatcher> = skills
            .iter()
            .map(|s| SkillMatcher::new(s, &aliases))
            .collect();
        let outcomes: Vec<SkillOutcome> = matchers.iter().map(|m| m.evaluate(&jd)).collect();

        // Skill canonicals go through the flag-aware matcher; other vocabulary terms use the
        // plain word-boundary matcher over the term and its aliases.
        let mut skill_canon_weight: HashMap<&str, Option<i32>> = HashMap::new();
        for (m, o) in matchers.iter().zip(&outcomes) {
            let w = match o {
                SkillOutcome::Matched(h) => Some(h.weight),
                _ => None,
            };
            let cur = skill_canon_weight
                .entry(m.canonical.as_str())
                .or_insert(None);
            *cur = (*cur).max(w);
        }
        let mut by_canon: HashMap<&str, Vec<&str>> = HashMap::new();
        for (alias, canon) in &aliases {
            by_canon
                .entry(canon.as_str())
                .or_default()
                .push(alias.as_str());
        }
        let mut wanted = HashMap::new();
        for term in &vocab {
            let weight = match skill_canon_weight.get(term.as_str()) {
                Some(w) => *w,
                None => jd.best_weight(
                    std::iter::once(term.as_str())
                        .chain(by_canon.get(term.as_str()).into_iter().flatten().copied()),
                ),
            };
            if let Some(w) = weight {
                wanted.insert(term.clone(), w);
            }
        }
        wanted.retain(|t, _| !stop.contains(t));
        let bm25_query = jd.bm25_query(&stop);
        let non_boilerplate_jd = jd.non_boilerplate_text();
        let common_missing_hits: BTreeSet<String> = scoring
            .common_missing_terms
            .iter()
            .map(|t| t.trim().to_lowercase())
            .filter(|low| !low.is_empty() && !stop.contains(low))
            .filter(|low| {
                let canon = canonicalize(low, &aliases);
                !skill_canon_weight.contains_key(canon.as_str())
                    && jd.best_weight([low.as_str()]).is_some()
            })
            .collect();

        Ok(Self {
            aliases,
            stop,
            matchers,
            outcomes,
            wanted,
            bm25_query,
            non_boilerplate_jd,
            common_missing_hits,
        })
    }

    /// Direct skill weights for scoring: confirmed ids (or, when `confirmed` is `None`, every
    /// matched skill). Confirmed skills absent from the JD count as required-tier.
    pub(crate) fn skill_weights(
        &self,
        confirmed: Option<&HashSet<String>>,
    ) -> HashMap<String, i32> {
        let mut out = HashMap::new();
        for (m, o) in self.matchers.iter().zip(&self.outcomes) {
            if m.exclude {
                continue;
            }
            let w = match (confirmed, o) {
                (None, SkillOutcome::Matched(h)) => h.weight,
                (None, _) => continue,
                (Some(set), _) if !set.contains(&m.id) => continue,
                (Some(_), SkillOutcome::Matched(h) | SkillOutcome::Unresolved(h)) => h.weight,
                (Some(_), SkillOutcome::Absent) => WEIGHT_REQUIRED,
            };
            if !self.stop.contains(&m.canonical) {
                out.insert(m.id.clone(), w);
            }
        }
        out
    }

    /// Apply a confirmed set to `wanted`: rejected matches stop counting as JD terms and
    /// confirmed skills count even when the matcher did not accept them.
    pub(crate) fn apply_confirmation(
        &mut self,
        confirmed: &HashSet<String>,
        weights: &HashMap<String, i32>,
    ) {
        let confirmed_canons: HashSet<&str> = self
            .matchers
            .iter()
            .filter(|m| confirmed.contains(&m.id))
            .map(|m| m.canonical.as_str())
            .collect();
        for (m, o) in self.matchers.iter().zip(&self.outcomes) {
            if !m.exclude
                && matches!(o, SkillOutcome::Matched(_))
                && !confirmed.contains(&m.id)
                && !confirmed_canons.contains(m.canonical.as_str())
            {
                self.wanted.remove(&m.canonical);
            }
        }
        for m in &self.matchers {
            if let Some(w) = weights.get(&m.id) {
                let cur = self.wanted.entry(m.canonical.clone()).or_insert(0);
                *cur = (*cur).max(*w);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Match proposal (match → confirm → pack)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MatchItem {
    pub skill_id: String,
    pub name: String,
    /// Text found in the job description.
    pub term: String,
    /// Passage tier of the strongest hit: `required` | `preferred` | `context`.
    pub priority: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MatchProposal {
    pub job_id: String,
    /// `job` (tailored) or `general` (no JD; nothing to confirm).
    pub mode: String,
    /// Skills the matcher accepts. Accept-all confirms exactly these.
    pub matched: Vec<MatchItem>,
    /// Skills whose spelling appears but whose flags rejected every occurrence.
    /// Never silently dropped; confirm them explicitly to count them.
    pub unresolved: Vec<MatchItem>,
    /// Best-effort: JD terms from library vocabulary or the missing-terms watchlist that no
    /// skill claims (candidates to hand-add or to create as skills).
    pub unmatched_jd_terms: Vec<String>,
}

impl MatchProposal {
    pub fn matched_ids(&self) -> Vec<String> {
        self.matched.iter().map(|m| m.skill_id.clone()).collect()
    }
}

fn item(m: &SkillMatcher, h: &SkillHit) -> MatchItem {
    MatchItem {
        skill_id: m.id.clone(),
        name: m.name.clone(),
        term: h.term.clone(),
        priority: weight_label(h.weight).into(),
        reason: h.reason.clone(),
    }
}

pub fn match_job(db: &Db, job_id: &str) -> Result<MatchProposal> {
    let job = db.get_job(job_id)?;
    if job.mode == "general" || job.jd_text.trim().is_empty() {
        return Ok(MatchProposal {
            job_id: job.id,
            mode: "general".into(),
            matched: vec![],
            unresolved: vec![],
            unmatched_jd_terms: vec![],
        });
    }
    let settings = db.get_settings()?;
    let m = JdMatch::compute(db, &settings.scoring, &job.jd_text)?;
    let mut matched = Vec::new();
    let mut unresolved = Vec::new();
    for (matcher, outcome) in m.matchers.iter().zip(&m.outcomes) {
        if matcher.exclude || m.stop.contains(&matcher.canonical) {
            continue;
        }
        match outcome {
            SkillOutcome::Matched(h) => matched.push((h.weight, item(matcher, h))),
            SkillOutcome::Unresolved(h) => unresolved.push((h.weight, item(matcher, h))),
            SkillOutcome::Absent => {}
        }
    }
    let by_weight = |a: &(i32, MatchItem), b: &(i32, MatchItem)| {
        b.0.cmp(&a.0)
            .then_with(|| a.1.name.to_lowercase().cmp(&b.1.name.to_lowercase()))
            .then_with(|| a.1.skill_id.cmp(&b.1.skill_id))
    };
    matched.sort_by(by_weight);
    unresolved.sort_by(by_weight);

    let skill_canons: HashSet<&str> = m.matchers.iter().map(|s| s.canonical.as_str()).collect();
    let mut unmatched: BTreeSet<String> = m
        .wanted
        .keys()
        .filter(|t| !skill_canons.contains(t.as_str()))
        .cloned()
        .collect();
    unmatched.extend(m.common_missing_hits.iter().cloned());

    Ok(MatchProposal {
        job_id: job.id,
        mode: "job".into(),
        matched: matched.into_iter().map(|(_, i)| i).collect(),
        unresolved: unresolved.into_iter().map(|(_, i)| i).collect(),
        unmatched_jd_terms: unmatched.into_iter().collect(),
    })
}

/// A job with nothing to confirm: `general` mode, or tailored with an empty job description.
pub fn is_general_job(job: &Job) -> bool {
    job.mode == "general" || job.jd_text.trim().is_empty()
}

/// Ranking fallback changes scores, never the set of approved skills.
pub fn confirmed_skill_filter(
    general_job: bool,
    scores: &ScoreResult,
    confirmed: Option<&[String]>,
) -> Option<HashSet<String>> {
    if general_job {
        return None;
    }
    let confirmed = confirmed?;
    if scores.confirmed_none {
        return Some(HashSet::new());
    }
    Some(confirmed.iter().cloned().collect())
}

/// Resolve the skill set a pack/score should use.
///
/// * `accept_matches` → every `matched` id from [`match_job`] (plus `confirmed`, if given).
/// * `confirmed` alone → exactly that list (may include unresolved or hand-added skills);
///   an empty list confirms nothing.
/// * neither → `invalid_params`: tailored builds need an explicit confirmation.
///
/// Returns `None` for general jobs (nothing to confirm). Unknown or excluded ids fail.
pub fn resolve_confirmed_skills(
    db: &Db,
    job_id: &str,
    accept_matches: bool,
    confirmed: Option<&[String]>,
) -> Result<Option<Vec<String>>> {
    let job = db.get_job(job_id)?;
    if is_general_job(&job) {
        if confirmed.is_some_and(|c| !c.is_empty()) {
            return Err(Error::InvalidParams(
                "confirmed_skills applies to tailored jobs; this job has no job description".into(),
            ));
        }
        return Ok(None);
    }
    if !accept_matches && confirmed.is_none() {
        return Err(Error::InvalidParams(format!(
            "{job_id} is a tailored job: confirm skills explicitly with accept_matches: true \
             (--accept-matches) or confirmed_skills (--skills a,b; --skills= confirms none). \
             Run `match` to see the proposal."
        )));
    }
    for id in confirmed.unwrap_or_default() {
        let skill = db.get_skill(id).map_err(|e| match e {
            Error::NotFound(_) => Error::InvalidParams(format!("confirmed skill not found: {id}")),
            other => other,
        })?;
        if skill.exclude {
            return Err(Error::InvalidParams(format!(
                "confirmed skill is excluded from resumes: {id}"
            )));
        }
    }
    let mut out: Vec<String> = Vec::new();
    if accept_matches {
        out.extend(match_job(db, job_id)?.matched_ids());
    }
    for id in confirmed.unwrap_or_default() {
        if !out.contains(id) {
            out.push(id.clone());
        }
    }
    Ok(Some(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scores_for_filter(low_fit_fallback: bool, fit_summary: &str) -> ScoreResult {
        ScoreResult {
            engine: "test".into(),
            schema_version: 1,
            bullet_scores: BTreeMap::new(),
            entity_scores: BTreeMap::new(),
            skill_scores: BTreeMap::new(),
            required_skills: vec![],
            matched_terms: vec![],
            missing_critical_terms: vec![],
            fit_summary: fit_summary.into(),
            low_fit_fallback,
            confirmed_none: false,
            embedding_model: None,
            embedding_checksum: None,
            warnings: vec![],
        }
    }

    #[test]
    fn confirmed_skill_filter_keeps_empty_confirmation_as_empty_set() {
        let tailored = scores_for_filter(false, "");
        let empty: Vec<String> = vec![];
        assert_eq!(
            confirmed_skill_filter(false, &tailored, Some(&empty)),
            Some(HashSet::new())
        );
        let one = vec!["skills/languages/rust".to_string()];
        assert_eq!(
            confirmed_skill_filter(false, &tailored, Some(&one)),
            Some(HashSet::from(["skills/languages/rust".to_string()]))
        );
        assert_eq!(confirmed_skill_filter(false, &tailored, None), None);
    }

    #[test]
    fn low_fit_does_not_expand_confirmation() {
        let one = vec!["skills/languages/rust".to_string()];
        let tailored = scores_for_filter(false, "");
        assert_eq!(confirmed_skill_filter(true, &tailored, Some(&one)), None);
        let fallback = scores_for_filter(true, "anything");
        assert_eq!(
            confirmed_skill_filter(false, &fallback, Some(&one)),
            Some(one.iter().cloned().collect())
        );
        // Older snapshots: no flag, only the summary text.
        let legacy = scores_for_filter(
            false,
            "Low lexical fit (1 < 3); using general-mode ranking.",
        );
        assert_eq!(
            confirmed_skill_filter(false, &legacy, Some(&one)),
            Some(one.iter().cloned().collect())
        );
        // Accept-matches with zero matches: empty list, low fit, no automatic additions.
        let empty: Vec<String> = vec![];
        assert_eq!(
            confirmed_skill_filter(false, &fallback, Some(&empty)),
            Some(HashSet::new())
        );
        // Explicit `--skills=`: still nothing, even though it always scores as low fit.
        let mut explicit_none = scores_for_filter(true, "anything");
        explicit_none.confirmed_none = true;
        assert_eq!(
            confirmed_skill_filter(false, &explicit_none, Some(&empty)),
            Some(HashSet::new())
        );
        assert_eq!(
            confirmed_skill_filter(true, &explicit_none, Some(&empty)),
            None
        );
    }

    fn skill(name: &str) -> Skill {
        Skill {
            id: format!("skills/{}", name.to_lowercase()),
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
        }
    }

    fn outcome(s: &Skill, jd: &str) -> SkillOutcome {
        SkillMatcher::new(s, &BTreeMap::new()).evaluate(&JdText::new(jd))
    }

    #[test]
    fn word_boundaries_and_generic_short_guard() {
        assert!(contains_term("Python – ETL pipelines", "python"));
        assert!(!contains_term("javascript", "java"));
        assert!(!contains_term("Built AI-FOO tooling", "ai"));
        assert!(!contains_term("go-to-market", "go"));
        assert!(!contains_term("R&D lab", "r"));
        assert!(contains_term("knows R and Python", "r"));
        assert!(contains_term("C++ and C#", "c++"));
        assert!(!contains_term("C++ and C#", "c"));
        // No per-term rules: plain "go" is just a word.
        assert!(contains_term("ready to go tomorrow", "go"));
    }

    #[test]
    fn fold_case_keeps_offsets_for_non_ascii() {
        let s = "İstanbul Café";
        assert_eq!(fold_case(s).len(), s.len());
        assert!(contains_term(s, "café"));
    }

    #[test]
    fn case_sensitive_skill_is_unresolved_on_wrong_case() {
        let mut go = skill("Go");
        go.case_sensitive = true;
        assert!(matches!(
            outcome(&go, "Experience with Go and Rust"),
            SkillOutcome::Matched(_)
        ));
        match outcome(&go, "Ready to go tomorrow") {
            SkillOutcome::Unresolved(h) => {
                assert_eq!(h.term, "go");
                assert!(h.reason.starts_with("case_sensitive"), "{}", h.reason);
            }
            other => panic!("expected unresolved, got {other:?}"),
        }
        let mut ai = skill("AI");
        ai.case_sensitive = true;
        assert!(matches!(
            outcome(&ai, "Requirements: AI and ML"),
            SkillOutcome::Matched(_)
        ));
        assert!(matches!(
            outcome(&ai, "said ai casually"),
            SkillOutcome::Unresolved(_)
        ));
    }

    #[test]
    fn needs_context_requires_a_nearby_neighbor() {
        let mut go = skill("Go");
        go.needs_context = vec!["backend".into(), "golang".into(), "microservices".into()];
        assert!(matches!(
            outcome(&go, "Build backend services in Go."),
            SkillOutcome::Matched(_)
        ));
        let far = format!("We go fast. {} Our backend is big.", "x ".repeat(40));
        match outcome(&go, &far) {
            SkillOutcome::Unresolved(h) => assert!(h.reason.starts_with("needs_context")),
            other => panic!("expected unresolved, got {other:?}"),
        }
        assert!(matches!(outcome(&go, "Python only"), SkillOutcome::Absent));
    }

    #[test]
    fn skill_aliases_match_and_report_their_source() {
        let mut k8s = skill("Kubernetes");
        k8s.aliases = vec!["K8s".into()];
        match outcome(&k8s, "Requirements: k8s clusters") {
            SkillOutcome::Matched(h) => {
                assert_eq!(h.weight, WEIGHT_REQUIRED);
                assert_eq!(h.reason, "skill alias 'K8s'");
            }
            other => panic!("expected matched, got {other:?}"),
        }
    }

    #[test]
    fn passage_spans_track_priority_and_offsets() {
        let jd = JdText::new("About us.\nRequirements: Rust\nBonus: Go");
        let req = jd.folded.find("rust").unwrap();
        let bonus = jd.folded.find("go").unwrap();
        assert_eq!(jd.weight_at(req), WEIGHT_REQUIRED);
        assert_eq!(jd.weight_at(bonus), WEIGHT_PREFERRED);
        assert_eq!(jd.weight_at(0), WEIGHT_CONTEXT);
    }
}
