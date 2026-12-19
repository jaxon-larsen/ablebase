# Packer & Page Budget (`ablebase-optimize`)

These generation rules apply to new drafts and explicit `--fresh` builds. A saved selection keeps its picks and reports overflow. `--refill` measures additions without trimming existing picks. The optional project limit and tag exclusions constrain automatic choices. Skill eligibility and capacity checks include the retained skills. Hidden or unavailable placements keep their identities for restoration and consume no section capacity. See [CLI options](cli.md) for fill strategies.

The builder uses zero pages for unlimited length. The greedy pass estimates cost. PDF fitting measures the actual style and outline. A strict build rejects excess pages inside the transaction. Export never trims a saved draft. See [builder operations](builder.md).

Deterministic greedy page packer using calibrated dimensionless block costs (`units_per_page = 100`). Actual page-count truth comes from Typst PDF output during `render`, avoiding per-candidate Typst recompiles inside the pack loop.

## Budget & Block Calibration

`budget_units = page_target * units_per_page * layout_scale`

Build reports estimate `used_units` from the final visible entries, bullets and skills. This applies to new builds, remeasurement and refill. For an unlimited draft, `budget_units` is zero and `used_units` still reports the estimated content cost. Use the measured page count and overflow for PDF fit.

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
    pub bullet_meta: BulletMeta,                // explicit position tie-breaks + diversity token/term sets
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
3. Reserve space for eligible skills. The configured maximum applies at every bounded page target. Unlimited outlines remove that maximum.
4. Pack `pinned` bullets first, then iteratively select unpinned bullets maximizing coverage- and diversity-aware marginal utility `score * (0.70 + 0.30 * novelty_ratio) - 0.15 * max_jaccard` (breaking ties by parent entity, `bullet_meta.positions`, numeric suffix, and bullet id), updating covered JD terms and selected tokens only for bullets that fit under budget (`used + cost <= budget`; `custom/` entries charge the `custom` section instead of `experience`).
5. Fill skills by score descending within the remaining budget up to the upper bound. Evidence (`require_evidence`), duplicate-skill groups, and `min_course_number` always gate pack/fit. So do `rules.max_skills_per_heading` (whenever it is `Some(n)`, including Comprehensive, `page_target > 2`, and `enforce_rules=false`) and the indirect cloud umbrella cap (`rules.max_umbrella_skills`, active whenever `rules.umbrella_clouds` is non-empty). `enforce_rules` only changes whether `validate` issues are errors; `--no-rules` / `general: true` no longer relax any pack gate.
5a. General skills may fill the minimum. Automatic placement on tailored builds stays within the confirmed set, even when lexical fit is low.
6. Append scored trailing sections (`publications → classes → certifications → awards`) while budget remains (honoring `rules.min_course_number` for non-pinned classes).
7. Emit `PackOutput { included, used_units, budget_units, dropped, omitted_required_skills, warnings, calibration_version }` (`warnings` is skipped when empty). `PackOutput.omitted_required_skills` is always empty (skipped when serialized): the canonical list of JD-required skills that missed the page, with reasons (`hidden`, `trimmed`, a drop reason, or `not_selected`), is computed after PDF fitting and appears **only in the build report** (`ablebase-build`, via `collect_omitted_required_skills`).
8. For PDF targets, `build_resume` and CLI/JSON `pack` run `ablebase_optimize::pack_and_fit` bridged to `ablebase_render::TypstPageOracle`: a bounded `O(log N)` Typst measurement loop that binary-search trims overflowing non-pinned tails (preserving descending marginal-utility order so `pinned` bullets stay first and diversity survives trimming, then pruning orphaned entities) or fills low-fill headroom (`fill_ratio < 0.84`) using marginal utility seeded with already-included bullets while respecting class/skill bounds and reports `{ page_count, overflow_pages, fill_ratio, trimmed }`. During `render`, `--no-trim` / `no_trim: true` rejects overflow. The default reports overflow and preserves every saved placement.
