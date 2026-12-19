# Review and draft-check fixes

These are evidenced problems in the current draft-check path, not new product proposals. Reproductions used the demo fixture in `fixtures/demo/seed.jsonl`. Proposals that add coverage mapping or extra analyzers stay in [upgrades.md](upgrades.md).

## What was wrong

1. **Hidden template placements were reported as unavailable evidence.** After `resume.edit` hid `skills/languages/python` on a technical demo draft, `review.get` returned `Skills contains unavailable evidence: skills/languages/python`. Hiding `experience/cascade-ta:0` returned `Unavailable bullet: experience/cascade-ta:0`. Hidden placements stay on the outline for undo. They are intentional, not missing.

2. **Original-format `selection.get` still listed a hidden required skill in `included.skills`.** After packing `selection/orig` and hiding Python, `included.skills` still contained `skills/languages/python` while `document_map` did not print it. That is the original-format contract: visibility lives in `presentation.hidden`. Desktop Review used `selection.get` and treated that hidden skill as on the draft, so omitted Python was filtered out of the dialog.

3. **Review coverage counted the current library match, not the saved confirmation.** A draft built with `--skills skills/languages/python` confirmed only Python. Current `match` still proposed Python, Docker, PostgreSQL and pytest. Review said `1 of 4 matched`. The saved draft is bound to the confirmed set.

4. **Required-skill omissions used a stale reason after a later hide.** `review.get` recomputed that Python was absent, then reused the stored build-report reason or fell back to `not_placed`. After a hide, the accurate reason is `hidden`. Pack reporting also skipped a required skill that remained in an original-format `included.skills` list even when that skill was hidden.

5. **The résumé page already reloaded local checks after each save, then hid some of them.** `review.get` omitted required skills were loaded into the editor and shown only after opening **Review**. Rule findings from `validate` were also dialog-only. Build warnings already appeared on the page.

6. **Docs omitted the `id` alias and mixed the two included-list behaviors.** `resume.get` and `review.get` accept `selection_id` or `id`. The [builder guide](builder.md) named only `selection_id`. The [bot walkthrough](bot-cli.md) said saved `included` lists can contain hidden evidence, which is true for original-format drafts and false for template drafts after a visibility edit.

## What changed

- Outline sync keeps hidden placements and no longer warns that they are unavailable.
- Omitted required skills treat a hidden skill as omitted even if an original-format `included` list still names it. `review.get` reports `hidden` when that is the current reason.
- Desktop Review reads `printed.skills` from `review.get` and measures coverage against the draft's confirmed or required skills.
- After each saved reload, the résumé page shows omitted required skills and `validate` findings next to the existing build warnings. Link checks stay on demand.

## Remaining work

- The Windows smoke path still exercises **Review skills** on the build page, not the saved-résumé check dialog.
- `validate` still checks printed rule constraints. It does not replace `omitted_required_skills`.
- Mapping job-description excerpts remains a proposal in [upgrades.md](upgrades.md).
