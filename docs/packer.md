# Packing and page budgets

**Fit page** and **Fit width** only change the scale of the Desktop preview. [Fit to target](builder.md#design-and-page-size) tries formatting changes on the saved selection. **Suggest cuts** previews removing eligible automatic choices. The page target applies to PDF. Word can paginate differently.

## Generation

[API 3 generation](cli.md#generation-in-api-3) ranks eligible candidates with the shared greedy packer. [Optimize](../crates/ablebase-optimize/src/generation.rs) applies section rules before measuring. An item goes to the first eligible section with room. Hidden and manual-only sections receive no automatic content. A grouped skill counts as one entry. Unnumbered courses remain eligible when a course floor is set.

A section with `linked_only` enabled skips skills with no link to a non-skill record in either direction. This applies during automatic selection, refill and refit. Manual choices remain available. Duplicate warnings never merge skills or suppress a selection.

Built-ins have no count limits. Omitted or null limits are unset. Zero is an explicit cap. A skill target reserves space only for eligible positively scored skills, up to the section cap. Shortfalls appear in the report. A zero page budget removes the page constraint and keeps all section constraints.

For a bounded PDF, the oracle measures the same saved wording, margins and layout used by preview. When the full draft overflows, explicit skill reservations and eligible education take priority. For sections with no skill target, the fitter considers one ranked skill followed by two ranked bullets while both lists have candidates. It then continues with the remaining candidates. Explicit targets keep their additional skills after the bullet list. This order determines which content competes for space. Section order still controls where it prints.

The fitter searches ranked prefixes and tries up to twelve additional candidates below the cut. Retained bullets keep their headings. Exports never rerun selection.

[Refill and refit](../crates/ablebase-build/src/adjust.rs) preview changes by default. Refill counts current visible choices toward section limits, reserves existing source identities and protects all retained placements during fitting. Refit charges manual choices first, applies explicit section limits even on unlimited drafts and measures the remaining automatic content. Hidden sections and placements are preserved. Editing a cap alone never runs either operation.

## Formatting an existing résumé

[Fit to target](../crates/ablebase-build/src/manual/fit.rs) measures the selected draft with the same PDF renderer as export. It tries progressively narrower margins down to 24 pt, then line spacing and heading gaps down to 2 and 4 pt, then body text in half-point steps down to 9 pt. It leaves smaller manual settings alone. The first fit becomes a preview. An unsuccessful search restores the starting style. No ranking, selection or Library write runs during fitting.

The [PDF requirement](cli.md#layout-and-pdf-limits) is independent of these formatting suggestions.

## Inputs and order

The [greedy ranker](../crates/ablebase-optimize/src/lib.rs) scores bullet utility as `score × (0.70 + 0.30 × uncovered term fraction) − 0.15 × maximum token Jaccard similarity`. After each pick it updates covered terms and selected tokens. Ties use score, parent ID and bullet position. Section order and per-section display rules determine the printed order.

## Reading a build report

Use `report` on [resume.build](cli.md#generation-in-api-3) to inspect warnings, omitted required skills, selected evidence and page measurements. When automatic selection leaves out every skill, one warning says whether none were confirmed, none met the section rules or page fitting removed them. Hidden, manual-only and zero-cap Skills sections stay quiet. A strict PDF overflow fails before saving. Word pagination depends on the reader. Use `resume.preview` for a PDF measurement of a saved draft and `resume.review` for current differences.
