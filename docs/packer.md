# Packer / Budget Interface (V1)

Greedy packer only. Trait reserved for a future HiGHS backend. Page truth comes from **Typst PDF `page_count`**; the packer itself uses **calibrated block costs** so it does not recompile on every candidate.

## Goals

- Fill a page budget with highest-scoring verified evidence first.
- Honor `page_target` (default `1.0`) so a subsequent `render` yields `page_count ≤ ceil(page_target)` on calibrated fixtures (and aims for `≤ page_target` when target is integer).
- Deterministic: same scores + library + config → same selection.

## Non-goals (V1)

- MILP / HiGHS
- Recompile-Typst-inside-pack-loop
- Estimate-only packing with no PDF calibration
- Free-text `bounds.strict`

## Budget model

| Concept | Definition |
|---|---|
| Ground truth | `page_count` from Typst PDF after `render` |
| Pack units | **Block costs** (dimensionless); sum must stay ≤ `budget_units` |
| `budget_units` | `page_target × units_per_page × layout_scale` (from calibration & DB layout preset) |
| Calibration | Offline / spike-derived table mapping block kinds → cost; versioned in code |

Block kinds (initial):

- Section header
- Experience/project header line
- Bullet line (fixed `COST_BULLET = 4`, plus long-bullet length penalty via `bullet_lengths`)
- Education block
- Skills row / chip line
- Award line
- Vertical gaps between sections

Typst 0.15 compiles in-process via `ablebase-render`; calibrated demo fixtures render with `page_count=1`.

### Provisional calibration (default US-letter template, Liberation Sans, margins 0.6in/0.5in)

Use dimensionless units where **`units_per_page = 100`** and a full demo page ≈ 100:

| Block | Provisional cost |
|---|---|
| Profile header | 8 |
| Section header | 4 |
| Experience/project/education header line | 5 |
| Bullet (typical 1–2 wrap) | 4 |
| Skills block (first skills section open) | 6 |
| Extra skill chip (after block opened) | 2 |
| Certification line | 3 |
| Award line | 3 |
| Publication header line | 3 |
| Class line | 2 |
| Section gap (included in section header) | 0 |

Implemented as `CALIBRATION_VERSION = "2026-11-24-layout-presets"` in `ablebase-optimize`. Bump on change; tighten against demo render `page_count`.

## Trait

```rust
// ablebase-optimize
trait Packer {
    fn pack(&self, input: PackInput) -> Result<PackOutput>;
}

struct PackInput {
    page_target: f32,
    scores: ScoreResult,                    // exclude already applied at score time
    pinned: Vec<String>,                    // bullet refs / entity ids / skill ids
    bullet_lengths: HashMap<String, usize>, // character counts for wrap cost estimation
    layout_scale: f32,                      // density * paper_size multiplier (1.0 default)
    section_order: Vec<String>,             // from DB presentation.section_order
}

struct PackOutput {
    included: Included,        // section_order, entities, bullets, skills
    used_units: f32,
    budget_units: f32,
    dropped: Vec<DroppedItem>, // id + reason (over_budget | zero_score)
    calibration_version: String,
}
```

Default `section_order`: education → skills → experience → projects → publications → classes → certifications → awards.

## Greedy algorithm (V1)

1. Drop zero-score items unless pinned (excluded entities/bullets are omitted from `ScoreResult`). Under `general` mode, all non-excluded items receive uniform `0.5` scores and tie-break alphabetically by id — treat `--general` output as a starter draft for `selection.patch` / `resume.edit`.
2. Skeleton: profile header cost always; include scored education entities under budget.
3. Sort candidate bullets by score desc, stable tie-break by id.
4. Add next bullet’s section header + entity header if needed + bullet if `used + cost ≤ budget` (pinned may exceed).
5. Before packing bullets, **reserve** budget for up to `SKILL_RESERVE_COUNT` scored skills (section + skills block + chips) so bullets cannot empty the skills section.
6. Fill skills by skill score under the remaining full-page budget (not filtered by `entity_link` yet).
7. Optional publications, classes, certifications, then awards, if budget remains.
8. Emit `Included` + `dropped`.

`selection.patch` mutates a stored selection after pack; force-include via pack `pinned` is supported in the trait but not yet exposed on the CLI pack path (CLI pack passes an empty pin list).

## Calibration workflow

1. Typst spike: compile representative docs; record `page_count` and structure.
2. Fit block costs so greedy pack of demo fixtures → render → `page_count` matches target.
3. Store costs + `units_per_page` + `calibration_version` in `ablebase-optimize` (not TOML).
4. Regression: demo persona golden pack + render page_count.

## Interaction with CLI

- `pack` → writes `selection` (+ optional score snapshot).
- `render` → PDF + `page_count`; does not mutate pack costs.
- If render `page_count` > target on fixtures, treat as calibration bug or template change → bump calibration, not silent re-pack in render.
