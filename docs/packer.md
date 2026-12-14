# Packer & Page Budget (`ablebase-optimize`)

Deterministic greedy page packer using calibrated dimensionless block costs (`units_per_page = 100`). Actual page-count truth comes from Typst PDF output during `render`, avoiding per-candidate Typst recompiles inside the pack loop.

## Budget & Block Calibration

`budget_units = page_target * units_per_page * layout_scale`

- `page_target` defaults to `1.0` (`0.5..=10.0` in DB `settings.pack` or `--pages`).
- `layout_scale` adjusts budget automatically from selection `presentation.density` (falling back to DB `render.density`: `compact` `1.15`, `standard` `1.0`, `spacious` `0.85`) and DB `render.paper_size` (`us-letter` `1.0`, `a4` `1.03`).

| Block | Cost |
|---|---|
| Profile header | 8 |
| Section header | 4 |
| Experience / project / education header | 5 |
| Bullet (`COST_BULLET`, scaled by `bullet_lengths`: `≤ 85` chars = `4`, `86..=170` = `7`, `> 170` = `10`) | 4 |
| Skills section block open | 6 |
| Extra skill chip | 2 |
| Certification / award / publication line | 3 |
| Class line | 2 |

Implemented with `CALIBRATION_VERSION = "2026-11-24-layout-presets"`. Bump `CALIBRATION_VERSION` whenever template spacing or block costs change, and verify against the fixture render tests (`page_count == 1`).

## Interface

```rust
pub trait Packer {
    fn pack(&self, input: &PackInput) -> Result<PackOutput>;
}

pub struct PackInput {
    pub page_target: f32,
    pub scores: ScoreResult,                    // excluded items already omitted
    pub pinned: Vec<String>,                    // bullet refs / entity ids / skill ids
    pub bullet_lengths: HashMap<String, usize>, // character counts for wrap estimation
    pub layout_scale: f32,                      // from DB render preset
    pub section_order: Vec<String>,             // from DB presentation.section_order
    pub rule_ctx: RuleContext,                  // preloaded rules, links, headings, course numbers
    pub confirmed_skills: Option<HashSet<String>>, // Some = only these (+ pinned) skills; may be empty
}
```

Default `section_order`: `education → skills → experience → projects → publications → classes → certifications → awards`. `section_order` is recorded on `included.section_order` for the renderer, while greedy budget allocation runs in the fixed priority phases below.

## Greedy Algorithm & Closed-Loop Fitting

1. Drop zero-score items unless `pinned`. Under `general` mode, non-excluded items are ranked by `sort_hint`, recency, and bullet `position` (treat `--general` selections as starter drafts for `selection.patch` or `resume.edit`).
2. Account for profile header cost, then add scored education entities under budget.
3. Reserve budget for bounded skills (`skill_section_bounds_from_prefs`) so bullets cannot crowd out the Skills section. The reserve floor is always `settings.presentation.min_skills` (default `10`, clamped to eligible skills). For `page_target <= 2.0`, `settings.presentation.max_skills` is the soft cap on printed skills (default `16`; `None` = no cap). Above 2 pages the max cap is removed so comprehensive resumes can grow. `max_skills` must be `>= min_skills`; non-pinned skills past the cap are dropped as `skill_section_cap`.
4. Sort candidate bullets by score descending (tie-break by id) and add bullet + section/entity headers while `used + cost <= budget` (`pinned` may exceed).
5. Fill skills by score descending within the remaining budget up to the upper bound. Evidence (`require_evidence`), duplicate-skill groups, and `min_course_number` always gate pack/fit. So do `rules.max_skills_per_heading` (whenever it is `Some(n)`, including Comprehensive, `page_target > 2`, and `enforce_rules=false`) and the indirect cloud umbrella cap (`rules.max_umbrella_skills`, active whenever `rules.umbrella_clouds` is non-empty). `enforce_rules` only changes whether `validate` issues are errors; `--no-rules` / `general: true` no longer relax any pack gate.
5a. **`min_skills` top-up:** whenever tailored confirmation is off (general jobs, the low-lexical-fit fallback flagged by `ScoreResult.low_fit_fallback`, or `PackInput.confirmed_skills = None`), if fewer than `presentation.min_skills` skills were printed, run a second pass over the remaining skills in score order (pinned first, then score, then id), allowing zero scores. Rule gates, `max_skills`, and the page budget still apply. Skills added this way are removed from `dropped`. When tailored confirmation (`--accept-matches` / `--skills`) is active, the top-up is skipped and unconfirmed skills are never injected; only confirmed (or pinned) skills are packed. An explicit empty confirmation (`--skills=` without `--accept-matches`, recorded as `ScoreResult.confirmed_none`) is still active, even though it always triggers the low-lexical-fit fallback: only pinned skills print. `--accept-matches` with zero matches keeps the fallback. Packing and PDF fitting share one filter, `ablebase_core::matching::confirmed_skill_filter`. If the count stays below `min_skills`, `PackOutput.warnings` / `BuildReport.warnings` notes why.
6. Append scored trailing sections (`publications → classes → certifications → awards`) while budget remains (honoring `rules.min_course_number` for non-pinned classes).
7. Emit `PackOutput { included, used_units, budget_units, dropped, omitted_required_skills, warnings, calibration_version }` (`warnings` is skipped when empty). `PackOutput.omitted_required_skills` is always empty (skipped when serialized): the canonical list of JD-required skills that missed the page, with reasons (`hidden`, `trimmed`, a drop reason, or `not_selected`), is computed after PDF fitting and appears **only in the build report** (`ablebase-build`, via `collect_omitted_required_skills`).
8. For PDF targets, `build_resume` and CLI/JSON `pack` run `ablebase_optimize::pack_and_fit` bridged to `ablebase_render::TypstPageOracle`: a bounded `O(log N)` Typst measurement loop that binary-search trims overflowing non-pinned tails (pruning orphaned experience/project entities) or fills low-fill headroom (`fill_ratio < 0.84`) while respecting class/skill bounds and reports `{ page_count, overflow_pages, fill_ratio, trimmed }`. During `render`, `--no-trim` / `no_trim: true` fails instead of trimming on overflow.
