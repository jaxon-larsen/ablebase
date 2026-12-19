# Packing and page budgets

[The optimizer](../crates/ablebase-optimize/src/lib.rs) estimates costs, chooses eligible evidence and measures bounded PDF drafts with Typst. [The builder](builder.md) uses the same rules for Desktop and CLI.

| Request | Selection behavior |
| --- | --- |
| New draft or `--fresh` | Rank automatic choices. Keep explicit exclusions, manual placements, pins and draft overrides. |
| Saved draft | Preserve picks and order. Report overflow without trimming. |
| Saved draft with `--refill` | Try eligible additions while protecting existing choices. |
| `resume.refit` | Preview removals. Apply only with `apply: true`. |
| `render` | Export the saved draft. `--no-trim` rejects PDF overflow. |

There is no default project count limit. Set `--max-projects` or a template section limit to constrain automatic selection. Protected projects count toward an explicit cap. Use `--exclude-tags` to filter candidates and `--fill-strategy` to choose ranked fill, preference for existing entries, or no extra fill. See [packing options](cli.md#packing-and-confirmation).

Automatic choices account for retained evidence. Hidden and unavailable placements keep their identities and consume no section capacity. `max_entries`, `max_bullets` and `per_entry` apply to their section, including standalone bullets where relevant.

## Budget & Block Calibration

`budget_units = page_target * units_per_page * layout_scale`

Build reports estimate `used_units` from the final visible entries, bullets and skills. This applies to new builds, remeasurement and refill. For an unlimited draft, `budget_units` is zero and `used_units` still reports the estimated content cost. Use the measured page count and overflow for PDF fit.

- `units_per_page` is 100. The library default `pack.page_target` is 1.0 and accepts 0.5 through 10. A starter can supply its own page target. An explicit draft target of zero means unlimited. Strict fitting requires a positive integer PDF target.
- `layout_scale` adjusts budget automatically from selection `presentation.density` (falling back to DB `render.density`: `compact` `1.15`, `standard` `1.0`, `spacious` `0.85`) and DB `render.paper_size` (`us-letter` `1.0`, `a4` `1.03`).

| Block | Cost |
|---|---|
| Profile header | 8 |
| Section header | 4 |
| Experience / project / education header | 5 |
| Bullet up to 85 characters | 4 |
| Bullet from 86 to 170 characters | 7 |
| Bullet over 170 characters | 10 |
| Skills section block open | 6 |
| Extra skill chip | 2 |
| Certification / award / publication line | 3 |
| Class line | 2 |

Implemented with `CALIBRATION_VERSION = "2026-11-24-layout-presets"`. Bump `CALIBRATION_VERSION` whenever template spacing or block costs change, and verify against the fixture render tests (`page_count == 1`).

## Inputs and order

`PackInput` carries scores, page target, pins, bullet lengths and metadata, layout scale, section order, the shared rule context and the confirmed skill set. An explicitly empty set blocks automatic selection of unconfirmed skills unless general skills are requested.

Original-format drafts use the configured section order. Template outlines use section priority for automatic filling and placement order for display. The [editor](builder.md) shows the effective order after applying draft overrides.

## Greedy Algorithm & Closed-Loop Fitting

1. Drop zero-score items unless `pinned`. Under `general` mode, non-excluded items are ranked by `sort_hint`, recency, and bullet `position` (treat `--general` selections as starter drafts for `selection.patch` or `resume.edit`).
2. Account for profile header cost, then add scored education entities under budget.
3. Reserve space for eligible skills. The configured skill maximum applies at every bounded page target. Unlimited template outlines remove that maximum.
4. Pack `pinned` bullets first, then iteratively select unpinned bullets maximizing coverage- and diversity-aware marginal utility `score * (0.70 + 0.30 * novelty_ratio) - 0.15 * max_jaccard` (breaking ties by parent entity, `bullet_meta.positions`, numeric suffix, and bullet id), updating covered JD terms and selected tokens only for bullets that fit under budget (`used + cost <= budget`; `custom/` entries charge the `custom` section instead of `experience`).
5. Fill skills by score descending within the remaining budget up to the upper bound. Evidence (`require_evidence`), duplicate-skill groups, and `min_course_number` always gate pack/fit. So do `rules.max_skills_per_heading` (whenever it is `Some(n)`, including Comprehensive, `page_target > 2`, and `enforce_rules=false`) and the indirect cloud umbrella cap (`rules.max_umbrella_skills`, active whenever `rules.umbrella_clouds` is non-empty). `enforce_rules` controls validation severity. Advisory validation still enforces eligibility during automatic packing.

   General skills may fill the minimum. A tailored build stays within the confirmed set even when lexical fit is low, unless general skills were explicitly requested.
6. Append scored trailing sections (`publications → classes → certifications → awards`) while budget remains (honoring `rules.min_course_number` for non-pinned classes).
7. For bounded PDFs, measure the draft against the target. During generation the fitter can trim unprotected tails and prune orphan entries. It can also try more evidence when the fill ratio is below 0.84. Refill and remeasurement preserve existing picks. A strict fit failure rolls back the proposed build. Word determines DOCX pagination.

## Reading a build report

Use `overflow_pages`, `fill_ratio` and `trimmed` to evaluate measured fit. PDF export reports `page_count`. The final `used_units` estimate can differ from the rendered result. Check `warnings` for skill shortfalls or fallback ranking. `omitted_required_skills` explains required skills absent after fitting, including hidden and trimmed choices. A hidden required skill is omitted even if an original-format `included.skills` list still names it. See the [shared build report](../crates/ablebase-build/src/lib.rs) and [scoring guide](scoring.md).
