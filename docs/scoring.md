# Scoring Spec

A low-fit job may use general ranking. Automatic skills still stay inside the confirmed set, including an empty set, unless the user explicitly enables general skills. Scoring uses linked library text and visible output uses draft overrides.

Deterministic, no-LLM relevance scoring of library evidence against a job description (JD).

- **Hybrid engine (`hybrid-all-MiniLM-L6-v2-q`):** blends always-on lexical/alias scoring with quantized `all-MiniLM-L6-v2` (INT8 ONNX via `fastembed`) CPU embeddings. Embeddings only rank evidence after confirm; matching stays lexical.
- **Lexical-only (`local-heuristic`):** the default for fresh installs and upgrades, also used for general/empty-JD scoring and when `ABLEBASE_LEXICAL_ONLY=1`. `embedding_model` is `None`.
- **Lexical fallback:** when semantic ranking is enabled for tailored scoring, a missing runtime, an incomplete or invalid cache, or a blend error leaves the lexical scores in place. Scoring reports `engine: "local-heuristic"` and adds `Lexical-only fallback: embeddings unavailable (<reason>); evidence ranked by keyword matches only.` to `fit_summary` and `ScoreResult.warnings`. The CLI prints this warning and Desktop shows it on the resume page.
- **Model downloads:** Desktop downloads can start from **Enable**, **Download model**, or **Retry** in Settings. The CLI exposes the same preparation through `embed.preflight`. Retry can repair an invalid model in the default cache by verifying a fresh download before replacing it. Builds read complete local snapshots without taking the download lock and verify the weights against the configured or built-in checksum when applicable.
- **Evidence-grounded:** scores only verified claims in the database; surfaces matched and missing terms as diagnostics without rewriting prose.

## Inputs

| Input | Notes |
|---|---|
| JD text | UTF-8 string; empty or `general` mode ranks non-excluded items deterministically in `(0.1..=1.0]` (skills by `sort_hint`, non-excluded backing links, `years`, and earlier `started`; entities by `sort_hint` and recency; bullets by the same keys **within** experience / projects / other sections, then **round-robin interleaved** so a present-tense job cannot monopolize a 1-page pack ahead of every project; skipping non-bullet-rendered entity kinds) |
| Library snapshot | Profile + non-excluded experience, education, projects, skills, awards, certifications, classes, publications, bullets |
| `settings.scoring` | Aliases, `stop_terms`, embedding blend knobs (`embed_weight_pct`, semantic floor/ceiling, sparse fade), and diagnostic `common_missing_terms`. |

### Scoring settings

| Setting | Default | Effect |
|---|---|---|
| `stop_terms` | slim neutral list (articles + HR boilerplate) | Case-insensitive tokens ignored for vocabulary matching and `missing_critical_terms`. Empty list stays empty. Tech-starter adds role/domain stops (`data`, `software`, …). Libraries created before `settings_version` 2 keep the tech stops via migration (see architecture.md). |
| `embed_weight_pct` | `30` | `0..=100`; embedding share of the hybrid blend (`lexical` gets the rest). |
| `semantic_only_floor_pct` | `35` | Minimum cosine ×100 to promote a zero-lexical hit (default → `0.35`). |
| `semantic_only_ceiling_pct` | `18` | Cap ×100 on promoted zero-lexical scores (default → `0.18`). |
| `sparse_blend_pct` | `50` | `0..=100`; when few skills are named in the JD, blends `w = sparse_blend_pct/100 × fade` of the general-mode skill ranking. Direct lexical hits are never modified. |
| `sparse_fade_pcts` | `[100, 60, 30]` | Fade percents at `0 / 1 / 2` direct skill-name hits (`3+` → `0`). |
| `lexical_fit_threshold` | `1` | Minimum sum of confirmed direct-skill passage weights to keep tailored ranking. Below this (after aliases and confirmation), scoring falls back to general-mode order. `0` disables the gate. |
| `embedding_model` | `all-MiniLM-L6-v2-q` | Allowlisted model id (`all-MiniLM-L6-v2-q`, `all-MiniLM-L6-v2`, `all-MiniLM-L12-v2`). |
| `embedding_checksum` | built-in pin for default model | Expected SHA-256 (hex) of model weights; unset uses the built-in pin for the default model. |
### Rules settings (pack / validate gates)

| Setting | Default | Effect |
|---|---|---|
| `max_skills_per_heading` | `null` | Per-heading skill cap; gates pack/fit whenever set (not only under `enforce_rules`, and also for Comprehensive / `page_target > 2`). |
| `max_umbrella_skills` | `3` | Cap on indirect cloud-family skills per family; active whenever `umbrella_clouds` is non-empty. |
| `umbrella_clouds` | `[]` neutral; tech-starter seeds `aws`/`azure`/`gcp` | Cloud family ids used by the umbrella cap (root skills equal to an id are not capped). |

## Vocabulary & Passage Weighting

1. Collect all entity `keywords`, skill names, skill keywords, and certification names (lowercased), normalized via `settings.scoring.aliases` plus each skill's own `aliases` (e.g. `js` → `javascript`, `k8s` → `kubernetes`). Library `scoring.aliases` win when both define the same alias.
2. Drop `stop_terms` and 1-character keywords. Skill names are explicit vocabulary and skip the length rule, so a skill named `R` or `C` still matches (subject to its flags, below).
3. Split JD into passages (`\n`, `;`, `. `) and assign passage weight:

| Priority | Weight | Triggers |
|---|---|---|
| `required` | 4 | Short headings containing `requirements`, `required qualifications`, `must-have`, or `minimum qualifications`; or lines that *start with* `requirements` / `required` / `must-have` / `must have` (so `Requirements: Python, …` still counts). Bare mid-sentence `must` / `required` / `minimum` do **not** promote a passage. |
| `preferred` | 2 | Short headings with `preferred qualifications`, `desired qualifications`, `nice to have` / `nice-to-have`; or lines starting with `preferred` / `bonus` / `desired` / `nice to have` |
| `context` | 1 | Short `responsibilities` / `what you` / `about` / `benefits` headings, otherwise default |

Term JD weight = max weight across passages containing a word-boundary/alias match (normalizing phrases such as `"amazon web services"` → `aws`). Skill names go through the flag-aware skill matcher below; other vocabulary terms use the plain word-boundary matcher.

<a id="matching"></a>
## Matching

`crates/ablebase-core/src/matching.rs` owns JD ↔ vocabulary matching. There is one matcher for every term and no per-term engine rules: ambiguity for short words such as `Go`, `AI`, `R`, or `C` lives in skill data plus user confirmation.

**Word boundaries (all terms).** A hit needs a non-alphanumeric neighbor on both sides. `&` between letters joins a word (`R&D` does not name `R`). A term ending in a letter or digit rejects a following `+` / `#` (`C` does not match `C++` or `C#`). Terms of 1–2 characters also reject hyphen / dot / apostrophe compounds (`go-to`, `AI-FOO`, `x.r`). Matching is case-insensitive unless a skill sets `case_sensitive`.

**Skill flags** (on each skill entry; see [schema.md](schema.md)):

| Flag | Effect |
|---|---|
| `aliases` | Extra JD spellings for this skill (e.g. `K8s`, `Golang`). Merged with `scoring.aliases`. |
| `case_sensitive` | The name and the skill's own `aliases` match only with the exact case written (`Go` matches `Go`, not `go`). Library `scoring.aliases` stay case-insensitive. |
| `needs_context` | Neighbor words; a hit counts only when one appears within 40 characters of it (e.g. `R` with `statistics`, `statistical`). |
| `exclude` | Never proposed and never scored. |

A skill whose spelling appears in the JD but whose flags reject every occurrence is **unresolved**: it is reported in the match proposal with the reason, and it does not count unless confirmed. Wrong matches cost a click (uncheck) or a flag edit, never a code change. Embeddings never decide whether a word names a skill.

<a id="confirmation"></a>
### Confirmation and fit

Build is match → confirm → pack ([cli.md](cli.md#match-confirm-pack)). The confirmed skill ids replace the matcher's own verdicts for scoring:

- Each confirmed skill is a **direct hit** at its strongest passage weight. A confirmed unresolved skill uses the weight of its rejected occurrence. A hand-added skill absent from the JD counts as `required` (weight 4) and is listed in `required_skills`.
- A matched skill left unconfirmed stops counting as a JD term, so it no longer lifts entities or bullets through `wanted` terms (unless another confirmed skill shares its canonical name).
- `lexical_fit_threshold` runs on the confirmed direct-hit weights. Confirming nothing on a tailored job therefore falls back to general-mode ranking; hand-adding skills can lift a weak posting back above the gate. Fit is still lexical: confirmation never lets embeddings decide general vs tailored.
- Tailored `score` and `pack` require an explicit confirmation: `accept_matches: true` (Accept all) and/or `confirmed_skills` (an empty list confirms none). A request with neither fails with `invalid_params`.
- `lexical_fit_threshold` is inclusive: fit equal to the threshold keeps tailored ranking; fit one below falls back.

The stored `selection.confirmed_skills` records what was confirmed for that build.

Evidence links (`entity_link`) are a **pack/validate gate** via `rules.require_evidence`, not a scoring boost.

## Lexical Score Formula

For each scorable entity (`experience`, `project`, `education`, `award`, `certification`, `class`, `publication`):

- **Entity text** = title/name (+ `organization`/`code`/institution/degree/minor/venue/coauthors/semester/issuer/notes where present) + keywords
- **Entity raw** = `Σ(matched JD term weights in entity text)` (no tier bonus, no recency nudge)
- **Bullet raw** uses the same term weights as entries. The strongest child receives the greater of its own and the parent score once.
- **Skill raw** = a confirmed (direct) skill uses its passage weight (`4` / `2` / `1`; see [Confirmation and fit](#confirmation)) + `0.1 × (keyword-weight sum + 0.25 × notes-weight sum)` for auxiliary hits. Direct hits always outrank pure aux hits before normalization.

Apply the same scale to each lexical score, `raw / (raw + 4)`, rounded to three decimals. A score of 0.5 represents four points regardless of the other candidates in the library.

## Hybrid Blend

When the embedder loads (`crates/ablebase-core/src/embed.rs`):

- Non-zero **own** lexical (bullet inheritance alone does not count): `score = (1 - w) * lexical + w * cosine(JD, text)` with `w = settings.scoring.embed_weight_pct / 100` (default `0.3`)
- Zero own lexical: promote only when **raw** `cosine >= semantic_only_floor_pct/100`, capped at `semantic_only_ceiling_pct/100` (defaults `0.35` / `0.18`) — applied to bullets, entities, and skills alike (cosine is not max-normalized before the floor)
- Note: `0.3` semantic weight keeps exact skill/keyword matches dominant on short resume snippets on CPU-only laptops without inventing text

## Runtime Environment Variables

| Env | Effect |
|---|---|
| `ABLEBASE_LEXICAL_ONLY=1` | Force lexical ranking even when the host preference or `ABLEBASE_SEMANTIC` enables embeddings |
| `ABLEBASE_SEMANTIC=1` | Opt this process into semantic ranking without saving a host preference |
| `ORT_DYLIB_PATH` | Explicit path to the ONNX Runtime shared library. The build script caches the NuGet runtime under `%LOCALAPPDATA%\ablebase-build-cache\onnxruntime\<ver>\` on Windows and `<cache>/ablebase/onnxruntime/<ver>/` on Linux and macOS. Release CLI archives ship the runtime beside the binary. Desktop installers ship it in Tauri resources. |
| `ABLEBASE_SKIP_ORT_DOWNLOAD=1` | Build-time only: never download ONNX Runtime in `build.rs` |
| `HF_HOME`, `ABLEBASE_MODEL_CACHE`, `FASTEMBED_CACHE_DIR` | Override the MiniLM cache in this lookup order. The Windows default is `%LOCALAPPDATA%\ablebase\models\fastembed`. Ablebase only deletes managed model files from its default cache. |

## `ScoreResult`

```text
ScoreResult {
  engine: "hybrid-all-MiniLM-L6-v2-q" | "local-heuristic"
  embedding_model?: string
  embedding_checksum?: string   // SHA-256 hex of model weights when embeddings ran
  schema_version: <api schema>
  bullet_scores: map bullet_ref -> f32   // "parent:uuid"
  entity_scores: map entity_id -> f32
  skill_scores: map skill_id -> f32
  required_skills: sorted unique confirmed skill IDs at required weight (incl. hand-added)
  matched_terms: sorted unique
  missing_critical_terms: terms with JD weight >= 3 (excluding generic role filler) absent from library matches
  fit_summary: short deterministic string (ends with the lexical-fallback note when embeddings failed)
  warnings?: string[]   // omitted when empty; e.g. the lexical-only fallback note
}
```

Build reports (`ablebase-build`) also surface `embedding_model`, `embedding_checksum`, and post-fit `omitted_required_skills`.
