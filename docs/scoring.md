# Scoring Spec

Deterministic, no-LLM relevance scoring of library evidence against a job description (JD).

- **Hybrid engine (`hybrid-all-MiniLM-L6-v2-q`):** blends always-on lexical/alias scoring with quantized `all-MiniLM-L6-v2` (INT8 ONNX via `fastembed`) CPU embeddings. Tailored scoring fails closed if the model cannot load (unless `ABLEBASE_LEXICAL_ONLY=1` for tests/CI).
- **Lexical-only (`local-heuristic`):** used when `ABLEBASE_LEXICAL_ONLY=1` (tests/CI) or for general/empty-JD scoring. `embedding_model` is `None` in this mode.
- **Fail-closed embeddings:** for tailored (job) scoring without `ABLEBASE_LEXICAL_ONLY`, a missing ONNX Runtime or model load/download failure is an error (`embeddings required for tailored scoring but unavailable: …`), not a silent lexical fallback. The model downloads on first tailored score/pack.
- **Evidence-grounded:** scores only verified claims in the database; surfaces matched and missing terms as diagnostics without rewriting prose.

## Inputs

| Input | Notes |
|---|---|
| JD text | UTF-8 string; empty or `general` mode ranks non-excluded items deterministically in `(0.1..=1.0]` (skills by `sort_hint`, non-excluded backing links, `years`, and earlier `started`; other items by `sort_hint`, recency, and bullet `position`, skipping non-bullet-rendered entity kinds) |
| Library snapshot | Profile + non-excluded experience, education, projects, skills, awards, certifications, classes, publications, bullets |
| `settings.scoring` | Aliases, `stop_terms`, embedding blend knobs (`embed_weight_pct`, semantic floor/ceiling, sparse fade), and diagnostic `common_missing_terms`. Soft-role / `boost_rules` fields remain in settings for compatibility but are **inert** (not applied). |

### Scoring settings

| Setting | Default | Effect |
|---|---|---|
| `stop_terms` | built-in noise list | Case-insensitive tokens ignored for vocabulary matching and `missing_critical_terms`. An empty list resets to the default. |
| `embed_weight_pct` | `30` | `0..=100`; embedding share of the hybrid blend (`lexical` gets the rest). |
| `semantic_only_floor_pct` | `35` | Minimum cosine ×100 to promote a zero-lexical hit (default → `0.35`). |
| `semantic_only_ceiling_pct` | `18` | Cap ×100 on promoted zero-lexical scores (default → `0.18`). |
| `sparse_blend_pct` | `50` | `0..=100`; when few skills are named in the JD, blends `w = sparse_blend_pct/100 × fade` of the general-mode skill ranking. Direct lexical hits are never modified. |
| `sparse_fade_pcts` | `[100, 60, 30]` | Fade percents at `0 / 1 / 2` direct skill-name hits (`3+` → `0`). |
| `embedding_model` | `all-MiniLM-L6-v2-q` | Allowlisted model id (`all-MiniLM-L6-v2-q`, `all-MiniLM-L6-v2`, `all-MiniLM-L12-v2`). |
| `embedding_checksum` | built-in pin for default model | Expected SHA-256 (hex) of model weights; unset uses the built-in pin for the default model. |
| `downrank_soft_roles` / `downranked_tags` / `soft_markers` / `technical_jd_markers` / `boost_rules` | defaults | **Legacy (inert)** — retained for API/settings compatibility; scoring ignores them. |

### Rules settings (pack / validate gates)

| Setting | Default | Effect |
|---|---|---|
| `max_umbrella_skills` | `3` | Cap on indirect cloud-family skills per family when heading caps apply (`enforce_rules`). |
| `umbrella_clouds` | `aws`, `azure`, `gcp` | Cloud family ids used by the umbrella cap (root skills equal to an id are not capped). |

## Vocabulary & Passage Weighting

1. Collect all entity `keywords`, skill names, skill keywords, and certification names (lowercased), normalized via `settings.scoring.aliases` (e.g. `js` → `javascript`, `k8s` → `kubernetes`).
2. Drop noise stop words; retain 1-character tokens only when allowlisted (`SHORT_ALLOW`: `c`, `go`, `r`, `ai`, `ml`, `ui`, `ux`).
3. Split JD into passages (`\n`, `;`, `. `) and assign passage weight:

| Priority | Weight | Triggers |
|---|---|---|
| `required` | 4 | Short headings containing `requirements`, `required qualifications`, `must-have`, or `minimum qualifications`; or lines that *start with* `requirements` / `required` / `must-have` / `must have` (so `Requirements: Python, …` still counts). Bare mid-sentence `must` / `required` / `minimum` do **not** promote a passage. |
| `preferred` | 2 | Short headings with `preferred qualifications`, `desired qualifications`, `nice to have` / `nice-to-have`; or lines starting with `preferred` / `bonus` / `desired` / `nice to have` |
| `context` | 1 | Short `responsibilities` / `what you` / `about` / `benefits` headings, otherwise default |

Term JD weight = max weight across passages containing a word-boundary/alias match (treating `&` and 1-char separators like `-`/`.`/`'` properly so `R&D` does not match `R`, while normalizing phrases such as `"amazon web services"` → `aws`).

Evidence links (`entity_link`) are a **pack/validate gate** via `rules.require_evidence`, not a scoring boost.

## Lexical Score Formula

For each scorable entity (`experience`, `project`, `education`, `award`, `certification`, `class`, `publication`):

- **Entity text** = title/name (+ `code`/institution/degree/minor/venue/coauthors/semester/issuer/notes where present) + keywords
- **Entity raw** = `Σ(matched JD term weights in entity text)` (no tier bonus, no recency nudge)
- **Bullet raw** = `1.5 × Σ(weights of terms in bullet)` + `min(0.1 × entity_raw, 1.0)` inheritance from the parent entity
- **Skill raw** = direct canonical skill-name match uses the passage weight (`4` / `2` / `1`) + `0.1 × (keyword-weight sum + 0.25 × notes-weight sum)` for auxiliary hits. Direct name matches always outrank pure aux hits before normalization.

Normalize bullet, entity, and skill scores independently to `[0, 1]` by dividing by each group's max raw score, rounded to 3 decimal places. Sparse JDs then blend non-direct skills toward general-mode ranking via `sparse_blend_pct`.

## Hybrid Blend

When the embedder loads (`crates/ablebase-core/src/embed.rs`):

- Non-zero lexical: `score = (1 - w) * lexical + w * cosine(JD, text)` with `w = settings.scoring.embed_weight_pct / 100` (default `0.3`)
- Zero lexical: promote only when `cosine >= semantic_only_floor_pct/100`, capped at `semantic_only_ceiling_pct/100` (defaults `0.35` / `0.18`) — including the first blend pass over zero-lexical entries so they cannot bypass the floor/ceiling
- Note: `0.3` semantic weight keeps exact skill/keyword matches dominant on short resume snippets on CPU-only laptops without inventing text

## Runtime Environment Variables

| Env | Effect |
|---|---|
| `ABLEBASE_LEXICAL_ONLY=1` | Skip embeddings; always use `local-heuristic` |
| `ORT_DYLIB_PATH` | Explicit path to the ONNX Runtime shared library. `crates/ablebase-core/build.rs` caches it on Windows, Linux, and macOS under `<cache>/ablebase/onnxruntime/<ver>/` (`%LOCALAPPDATA%`, `$XDG_CACHE_HOME`, or `~/.cache`), downloading the NuGet `Microsoft.ML.OnnxRuntime` package via `curl` (needs `unzip`, `bsdtar`, or `python3` on Unix) and falling back to common system paths with a `cargo:warning`. Release CLI archives and Desktop installers ship the library beside the binary / in Tauri resources. |
| `ABLEBASE_SKIP_ORT_DOWNLOAD=1` | Build-time only: never download ONNX Runtime in `build.rs` |
| `ABLEBASE_MODEL_CACHE` | Override MiniLM model cache directory (defaults to `%LOCALAPPDATA%\ablebase\models\fastembed`) |

## `ScoreResult`

```text
ScoreResult {
  engine: "hybrid-all-MiniLM-L6-v2-q" | "local-heuristic"
  embedding_model?: string
  embedding_checksum?: string   // SHA-256 hex of model weights when embeddings ran
  schema_version: <api schema>
  bullet_scores: map bullet_ref -> f32   // "entity_id:position"
  entity_scores: map entity_id -> f32
  skill_scores: map skill_id -> f32
  required_skills: sorted unique skill IDs matching required JD passages
  matched_terms: sorted unique
  missing_critical_terms: terms with JD weight >= 3 (excluding generic role filler) absent from library matches
  fit_summary: short deterministic string
}
```

Build reports (`ablebase-build`) also surface `embedding_model`, `embedding_checksum`, and post-fit `omitted_required_skills`.
