# Scoring Spec

Deterministic, no-LLM relevance scoring of library evidence against a job description (JD).

- **Hybrid engine (`hybrid-all-MiniLM-L6-v2`):** blends always-on lexical/alias scoring with quantized `all-MiniLM-L6-v2` (INT8 ONNX via `fastembed`) CPU embeddings.
- **Fallback (`local-heuristic`):** runs lexical-only if `ABLEBASE_LEXICAL_ONLY=1` or if ONNX Runtime / model weights fail to load.
- **Evidence-grounded:** scores only verified claims in the database; surfaces matched and missing terms as diagnostics without rewriting prose.

## Inputs

| Input | Notes |
|---|---|
| JD text | UTF-8 string; empty or `general` mode ranks non-excluded items deterministically in `(0.1..=1.0]` by `sort_hint`, recency, and bullet `position` (skipping bullets whose parent entity is excluded) |
| Library snapshot | Profile + non-excluded experience, education, projects, skills, awards, certifications, classes, publications, bullets |
| `settings.scoring` | Optional aliases, boost rules, missing-term watchlist, and soft-role priors from `library.db` |

## Vocabulary & Passage Weighting

1. Collect all entity `keywords`, skill names, skill keywords, and certification names (lowercased), normalized via `settings.scoring.aliases` (e.g. `js` → `javascript`, `k8s` → `kubernetes`).
2. Drop noise stop words; retain 1-character tokens only when allowlisted (`SHORT_ALLOW`: `c`, `go`, `r`, `ai`, `ml`, `ui`, `ux`).
3. Split JD into passages (`\n`, `;`, `. `) and assign passage weight:

| Priority | Weight | Triggers |
|---|---|---|
| `required` | 4 | Headers/phrases such as `requirements`, `must-have`, `must`, `required`, `minimum` |
| `preferred` | 2 | `preferred`, `nice to have`, `bonus` |
| `context` | 1 | Responsibilities, about, benefits, default |

Term JD weight = max weight across passages containing a word-boundary/alias match.

When `"automation"` is enabled in `settings.scoring.boost_rules` and the JD matches `\bautomat(?:e|es|ed|ing|ion)\b`, canonical term `automation` gets at least weight `3`.

> **Entity links:** `entity_link` rows apply a diminishing headroom boost (`base + boost × (1 - base)`, `boost <= 0.12`) to skills connected to active/high-scoring entities (`>= 0.25`) in `score_job`, preserving rank order among direct matches.

## Lexical Score Formula

For each scorable entity (`experience`, `project`, `education`, `award`, `certification`, `class`, `publication`):

- **Entity text** = title/name (+ `code`/institution/degree/minor/venue/coauthors/semester/issuer/notes where present) + keywords
- **Tier bonus** = `15 + 3 × req_hits` if at least one required-weight (`≥ 4`) term matches, `4` if any term matches, else `0`
- **Entity raw** = `tier_bonus + Σ(matched JD term weights in entity text)` (+ `2.0` recency nudge for active `present`/`current` unpenalized experience matches)
- **Bullet raw** = `tier_bonus + 1.5 × Σ(weights of terms in bullet)` + `min(0.15 × entity_raw, 3.0)` if `entity_raw > 0` (+ `2.5` recency nudge on matching unpenalized bullets of active `present`/`current` roles)
- **Skill raw** = direct canonical skill-name match tier (`60` required / `20` preferred / `14` context) + `min(0.5 × aux_weight_sum, 3.0)` across `notes` + `keywords`; skills not directly named in the JD are capped at `min((tier_bonus + aux_weight_sum) × 0.25, 7.0)` so required skills strictly outrank preferred/bonus skills and incidental note/keyword hits never displace named JD skills

Normalize bullet, entity, and skill scores independently to `[0, 1]` by dividing by each group's max raw score, rounded to 3 decimal places.

## Hybrid Blend & Priors

When `Embedder` (`all-MiniLM-L6-v2`) initializes (`crates/ablebase-core/src/embed.rs`):

- `score = 0.7 * lexical + 0.3 * cosine(JD, text)` (both sides normalized `[0, 1]`)
- Strong semantic-only bullet/skill matches (`emb >= 0.35`) can enter the scored map even with `0` lexical score, capped at `0.18` (`SEMANTIC_ONLY_CEILING`)
- Note: `0.3` semantic weight is chosen over heavy neural weighting (or local/cloud LLMs) to prioritize exact skill/keyword matches on short resume snippets on any CPU-only laptop without inventing text.

When `settings.scoring.downrank_soft_roles` is enabled and the JD hits `settings.scoring.technical_jd_markers` (at least 2 word-boundary matches), items matching `downranked_tags` or `soft_markers` are dampened (and soft-role bullets below `0.08` after blending are dropped) so non-technical paraphrase hits do not displace primary engineering evidence.

## Runtime Environment Variables

| Env | Effect |
|---|---|
| `ABLEBASE_LEXICAL_ONLY=1` | Skip embeddings; always use `local-heuristic` |
| `ORT_DYLIB_PATH` | Explicit path to `onnxruntime.dll` / shared library (Windows builds auto-cache ONNX Runtime via `crates/ablebase-core/build.rs`) |
| `ABLEBASE_MODEL_CACHE` | Override MiniLM model cache directory (defaults to `%LOCALAPPDATA%\ablebase\models\fastembed`) |

## `ScoreResult`

```text
ScoreResult {
  engine: "hybrid-all-MiniLM-L6-v2" | "local-heuristic"
  schema_version: <api schema>
  bullet_scores: map bullet_ref -> f32   // "entity_id:position"
  entity_scores: map entity_id -> f32
  skill_scores: map skill_id -> f32
  matched_terms: sorted unique
  missing_critical_terms: terms with JD weight >= 3 (plus configured common_missing_terms hits) absent from library matches
  fit_summary: short deterministic string
}
```
