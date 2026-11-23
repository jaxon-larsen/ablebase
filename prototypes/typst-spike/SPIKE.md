# Spike result (2026-11-23)

## Question
Can Skillsbase compile Typst **in-process** and use PDF `page_count` as packer ground truth?

## Answer
**Yes.** Typst 0.15 via `typst-as-lib` + embedded fonts + `typst-pdf` works on this machine.

| Fixture | `page_count` | Notes |
|---|---|---|
| `resume.typ` (Alex Rivera demo) | **1** | Education-first; 2 jobs × 3 bullets; 2 projects; skills; 1 award |
| `resume_dense.typ` | **2** | Extra job/project/bullets → overflows |

Run: `cd prototypes/typst-spike && cargo run`

## Implications for packer
- Keep PDF `page_count` as ground truth (confirmed).
- Default template can target 1 page with the demo density above.
- Provisional: treat demo density as ≈ `1.0` page of budget; dense extras ≈ overflow past 1.0 — refine numeric block costs in `skillsbase-optimize` against these fixtures when implementing.
- Production render crate can follow the same in-process path (wrapper crate OK; spike remains throwaway).
