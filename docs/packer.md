# Packing and page budgets

## Generation

[API 3 generation](cli.md#generation-in-api-3) ranks eligible candidates with the shared greedy packer. [Optimize](../crates/ablebase-optimize/src/generation.rs) applies section rules before measuring. An item goes to the first eligible section with room. Hidden and manual-only sections receive no automatic content. A grouped skill counts as one entry. Unnumbered courses remain eligible when a course floor is set.

Built-ins have no count limits. Omitted or null limits are unset. Zero is an explicit cap. A skill target reserves space only for eligible positively scored skills, up to the section cap. Shortfalls appear in the report. A zero page budget removes the page constraint and keeps all section constraints.

For a bounded PDF, the oracle measures the same saved wording, margins and layout used by preview. When the full draft overflows, the fitter searches ranked prefixes and tries up to twelve additional candidates below the cut. Retained bullets keep their headings. Exports never rerun selection.

[Refill and refit](../crates/ablebase-build/src/adjust.rs) preview changes by default. Refill counts current visible choices toward section limits, reserves existing source identities and protects all retained placements during fitting. Refit charges manual choices first, applies explicit section limits even on unlimited drafts and measures the remaining automatic content. Hidden sections and placements are preserved. Editing a cap alone never runs either operation.

## Inputs and order

The [greedy ranker](../crates/ablebase-optimize/src/lib.rs) scores bullet utility as `score × (0.70 + 0.30 × uncovered term fraction) − 0.15 × maximum token Jaccard similarity`. After each pick it updates covered terms and selected tokens. Ties use score, parent ID and bullet position. Section order and per-section display rules determine the printed order.

## Reading a build report

Use `report` on [resume.build](cli.md#generation-in-api-3) to inspect warnings, omitted required skills, selected evidence and page measurements. A strict PDF overflow fails before saving. Word pagination depends on the reader. Use `resume.preview` for a PDF measurement of a saved draft and `resume.review` for current differences.
