# Scoring Spec (V1)

Deterministic, no-LLM relevance scoring of library evidence against a job description (JD).

## Goals

- Rank bullets, entities, and skills so the packer can fill a page budget with JD-relevant verified evidence.
- Same inputs → same scores (reproducible).
- Never invent claims; only score what exists in the library.
- Surface **matched** and **missing** high-value terms for UI/CLI diagnostics (not for inventing text).

## Non-goals (V1)

- Generative LLM rewriting / inventing claims
- Hard eligibility knockouts that block render
- Cloud-required scoring

Semantic ranking via a **small local embedding model** is implemented as a hybrid layer — see [selection-model.md](selection-model.md). Lexical + priors remain the always-available baseline and fallback.

## Inputs

| Input | Notes |
|---|---|
| JD text | UTF-8 string; may be empty for portfolio/general mode |
| Library snapshot | Profile + experience/education/projects/skills/awards/certifications/classes/publications with keywords, bullets, links |
| Mode | `job` (default) or `general` |

### General / portfolio mode

When mode is `general` or JD is empty: assign uniform neutral scores (`0.5` for bullets, entities, and skills) so packer still runs. No “missing terms” list.

## Vocabulary

Build the term set from the library and configured DB `settings.scoring.aliases`:

1. All entity `keywords` (lowercased)
2. Skill names and skill keywords (and configured aliases)
3. Drop noise terms (`office`, `location`, `hybrid`, `onsite`, `equal`, and a shared stop list)
4. Keep short tokens only when allowlisted (e.g. `c`, `go`, `r`)

Aliases map synonyms to a canonical term (e.g. `js` → `javascript`, `k8s` → `kubernetes`). Fresh databases start with neutral scoring settings and can enable optional starter alias/soft-role presets (`"tech-starter"`) or customize them in `library.db` (`settings.scoring`) without recompiling.

**V1 note:** `entity_link` rows exist in the schema but are **not** read by scoring yet. Vocabulary and entity text use keywords / names only until links are wired.

## JD passage weighting

Split JD into passages (newlines / sentence breaks). Assign priority:

| Priority | Weight | Triggers |
|---|---|---|
| `required` | 4 | Section headers like “requirements”, “must-have”, or words `must` / `required` / `minimum` |
| `preferred` | 2 | “preferred”, “nice to have”, `bonus` |
| `context` | 1 | Responsibilities, about, benefits, default |

For each passage, collect vocabulary terms that match (word-boundary / alias-aware). Term weight in the JD = max priority weight across passages that mention it.

Extra heuristic: when `"automation"` is enabled in `settings.scoring.boost_rules` (included in `"tech-starter"`) and the JD matches `\bautomat(?:e|es|ed|ing|ion)\b`, boost canonical term `automation` to at least weight 3.

## Entity and bullet scores (raw)

For each scorable entity (experience, project, education, award, certification, class, publication):

- **Entity text** = title/name (+ institution/degree/venue/coauthors/term/notes where present) + keywords
- **Entity raw** = sum of JD weights for matched terms in entity text
- **Bullet raw** = `1.5 × Σ(weights of terms in bullet)` + `0.25 × entity_raw` if entity_raw > 0  
  (bullets are scored for experience, project, and publication)

Skills (leaf): score by name/keywords against JD wanted terms (same weight sum); no bullet formula.

## Normalization

- Normalize bullet scores to `[0, 1]` by dividing by max bullet raw (or leave empty → no bullets).
- Normalize entity scores to `[0, 1]` by max entity raw.
- Round to 3 decimal places for CLI stability.

## Outputs

```text
ScoreResult {
  engine: "hybrid-all-MiniLM-L6-v2" | "local-heuristic"
  schema_version: <api schema>
  bullet_scores: map bullet_ref → f32   // "entity_id:bullet_index"
  entity_scores: map entity_id → f32
  skill_scores: map skill_id → f32
  matched_terms: sorted unique
  missing_critical_terms: terms with JD weight ≥ 3 not matched anywhere
  fit_summary: short deterministic string
}
```

`missing_critical_terms` may also include hits from configured `settings.scoring.common_missing_terms` present in the JD but absent from library matches (diagnostic only; empty under neutral defaults).

## Hybrid blend

When the MiniLM embedder loads (`engine: hybrid-all-MiniLM-L6-v2`):

- `score = 0.7 * lexical + 0.3 * cosine(JD, text)` after each side is normalized to `[0, 1]`
- Strong semantic-only hits (`emb ≥ 0.35`) can enter the map even with zero lexical score
- Env `ABLEBASE_LEXICAL_ONLY=1` forces lexical-only (CI / offline tests)
- On load failure, engine falls back to `local-heuristic` and the app still packs

Windows: ONNX Runtime is loaded dynamically (`ort-load-dynamic`); `build.rs` caches a matching `onnxruntime.dll` under `%LOCALAPPDATA%\ablebase\onnxruntime\<ver>\`. Override with `ORT_DYLIB_PATH`. Model weights cache under `%LOCALAPPDATA%\ablebase\models\fastembed` (or `ABLEBASE_MODEL_CACHE`).

## Priors (lexical + hybrid)

When `settings.scoring.downrank_soft_roles` is enabled (as in `"tech-starter"`) and the JD matches `settings.scoring.technical_jd_markers`:

- Down-rank roles tagged in `downranked_tags` or matching `soft_markers`
- Down-rank skills tagged in `downranked_tags` or matching `soft_markers` so MiniLM paraphrase matches don’t crowd out primary skills

## Packer handoff

Packer consumes `bullet_scores` / `entity_scores` / `skill_scores` as relevance; it does not re-parse the JD. Higher score = prefer include earlier under page budget. Ties broken by stable entity id / bullet index order.

## Quality bar

Private evaluation (not CI): evaluate top-N bullet/skill overlap on benchmark JDs. CI uses fictional demo fixtures only.

## Test seams

- Unit: vocabulary build, passage priority, alias match, normalization, empty JD / general mode
- Golden: fixed demo library + fixed JD → fixed `ScoreResult` JSON
