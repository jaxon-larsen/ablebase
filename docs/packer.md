# Packer & Page Budget (`ablebase-optimize`)

Deterministic greedy page packer using calibrated dimensionless block costs (`units_per_page = 100`). Actual page-count truth comes from Typst PDF output during `render`, avoiding per-candidate Typst recompiles inside the pack loop.

## Budget & Block Calibration

`budget_units = page_target * units_per_page * layout_scale`

- `page_target` defaults to `1.0` (`0.5..=10.0` in DB `settings.pack` or `--pages`).
- `layout_scale` adjusts budget automatically from DB `render.density` (`compact` / `standard` / `spacious`) and `render.paper_size` (`us-letter` / `a4`).

| Block | Cost |
|---|---|
| Profile header | 8 |
| Section header | 4 |
| Experience / project / education header | 5 |
| Bullet (`COST_BULLET`, plus length penalty via `bullet_lengths`) | 4 |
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
}
```

Default `section_order`: `education → skills → experience → projects → publications → classes → certifications → awards`.

## Greedy Algorithm

1. Drop zero-score items unless `pinned`. Under `general` mode, all non-excluded items receive uniform `0.5` and tie-break alphabetically by id (treat `--general` selections as starter drafts for `selection.patch` or `resume.edit`).
2. Account for profile header cost, then add scored education entities under budget.
3. Reserve budget for up to `SKILL_RESERVE_COUNT` scored skills so bullets cannot crowd out the Skills section.
4. Sort candidate bullets by score descending (tie-break by id) and add bullet + section/entity headers while `used + cost <= budget` (`pinned` may exceed).
5. Fill skills by score descending within the full remaining budget.
6. Append scored trailing sections (`publications → classes → certifications → awards`) while budget remains.
7. Emit `PackOutput { included, used_units, budget_units, dropped, calibration_version }`.
