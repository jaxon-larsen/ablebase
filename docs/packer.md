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
}
```

Default `section_order`: `education → skills → experience → projects → publications → classes → certifications → awards`. `section_order` is recorded on `included.section_order` for the renderer, while greedy budget allocation runs in the fixed priority phases below.

## Greedy Algorithm & Closed-Loop Fitting

1. Drop zero-score items unless `pinned`. Under `general` mode, non-excluded items are ranked by `sort_hint`, recency, and bullet `position` (treat `--general` selections as starter drafts for `selection.patch` or `resume.edit`).
2. Account for profile header cost, then add scored education entities under budget.
3. Reserve budget for up to `SKILL_RESERVE_COUNT` (`6`) scored skills so bullets cannot crowd out the Skills section.
4. Sort candidate bullets by score descending (tie-break by id) and add bullet + section/entity headers while `used + cost <= budget` (`pinned` may exceed).
5. Fill skills by score descending within the full remaining budget (honoring `rules.max_skills_per_heading`, duplicate-skill groups, and the `3`-skill indirect cloud umbrella cap for `aws`/`azure`/`gcp` unless rules are overridden off for the build, such as `general` / `--no-rules`).
6. Append scored trailing sections (`publications → classes → certifications → awards`) while budget remains (honoring `rules.min_course_number` for non-pinned classes unless rules are overridden off).
7. Emit `PackOutput { included, used_units, budget_units, dropped, calibration_version }`.
8. For PDF targets, `build_resume` and CLI/JSON `pack` follow up with `ablebase_render::fit_selection_pdf`: a bounded `O(log N)` Typst compile loop that binary-search trims overflowing non-pinned tails (pruning orphaned experience/project entities) or fills low-fill headroom (`fill_ratio < 0.84`) and reports `{ page_count, overflow_pages, fill_ratio, trimmed }`. During `render`, `--no-trim` / `no_trim: true` fails instead of trimming on overflow.
