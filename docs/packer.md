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
| `budget_units` | `page_target × units_per_page` (from calibration) |
| Calibration | Offline / spike-derived table mapping block kinds → cost; versioned in code |

Block kinds (initial):

- Section header
- Experience/project header line
- Bullet line (approx by wrapped line count using a simple width model, or fixed cost per bullet in v0 calibration)
- Education block
- Skills row / chip line
- Award line
- Vertical gaps between sections

**Spike (2026-11-23):** in-process Typst 0.15 works; demo persona `page_count=1`, dense overflow `page_count=2` — see `prototypes/typst-spike/SPIKE.md`.

### Provisional calibration (default US-letter template, Libertinus, margins 0.6in/0.5in)

Use dimensionless units where **`units_per_page = 100`** and a full demo page ≈ 100:

| Block | Provisional cost |
|---|---|
| Profile header | 8 |
| Section header | 4 |
| Experience/project/education header line | 5 |
| Bullet (typical 1–2 wrap) | 4 |
| Skills block | 6 |
| Award line | 3 |
| Section gap (included in section header) | 0 |

Tune against `prototypes/typst-spike` fixtures when implementing; bump `calibration_version` on change.

## Trait

```rust
// Conceptual — names may match crates later
trait Packer {
    fn pack(&self, input: PackInput) -> Result<PackOutput, PackError>;
}

struct PackInput {
    page_target: f32,
    scores: ScoreResult,
    library: LibraryView,      // exclude flags applied
    fixed: Option<SelectionPatch>, // user pins / force-include
}

struct PackOutput {
    included: Included,        // section_order, entities, bullets, skills
    used_units: f32,
    budget_units: f32,
    dropped: Vec<DroppedItem>, // id + reason (over_budget | zero_score | excluded)
}
```

## Greedy algorithm (V1)

1. Apply `exclude` flags; drop zero-score items unless pinned.
2. Establish required skeleton (profile header always; education section if any education exists — order defaults TBD in template).
3. Sort candidate bullets by score desc, stable tie-break by id.
4. Add next bullet’s entity header if needed + bullet if `used + cost ≤ budget`.
5. Fill skills from scored skills linked to included entities (and high JD matches), under remaining budget.
6. Optional awards if budget remains.
7. Emit `Included` + `dropped`.

Pinned items (`selection.patch` force-include) are added first and may exceed soft budget only if user-forced; pack result still reports `used_units`.

## Calibration workflow

1. Typst spike: compile representative docs; record `page_count` and structure.
2. Fit block costs so greedy pack of demo fixtures → render → `page_count` matches target.
3. Store costs + `units_per_page` + `calibration_version` in `skillsbase-optimize` (not TOML).
4. Regression: demo persona golden pack + render page_count.

## Interaction with CLI

- `pack` → writes `selection` (+ optional score snapshot).
- `render` → PDF + `page_count`; does not mutate pack costs.
- If render `page_count` > target on fixtures, treat as calibration bug or template change → bump calibration, not silent re-pack in render.
