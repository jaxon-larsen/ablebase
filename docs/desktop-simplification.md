# Desktop simplification after the cutover

Use the [builder guide](builder.md) for current controls. This plan tracks open work after the [0.4 migration](migration-plan.md). The priority is making a résumé easier to create and edit. Additional Library speed work comes later.

## Remaining work

| Priority | Change | How to assess it |
| --- | --- | --- |
| 1 | Check whether the first-save prompt and separate shared-save confirmation make sense to first-time users. | Start on page two, expand a role, edit its second bullet and return to the same place. Repeat with two identical bullets. Check how people interpret Undo before and after saving. |
| 2 | Check whether people can find section rules and distinguish limits from manual selection. | Make two Experience sections with different limits, save a template and reopen it. Preserve zero separately from an empty limit. |
| 3 | Check that people can predict publication and sharing. | Check a private reminder, a public introduction, an excluded bullet and a private field against the JSON, PDF and Word outputs. |
| 4 | Revisit [Library loading](#library-loading) once the editing workflow is settled. | Repeat both fixture sizes under the same conditions and investigate the slower small-library open. |

### First-save boundary

The [reviewed proposal](../crates/ablebase-build/src/generate/assembly.rs) accepts selection, ordering, section, style and page-target edits. Wording changes use a saved document. The current preview offers **Save draft and edit** and focuses the selected occurrence after confirmation. Cancel leaves the draft unsaved. A normal first save preserves expanded sections, zoom and the position within the visible page. Both routes share the [editor](../apps/desktop/src/lib/components/Editor.svelte), [outline](../apps/desktop/src/lib/components/DocumentOutline.svelte) and [picker](../apps/desktop/src/lib/components/SelectionPicker.svelte).

Preserve the explicit first save, stale-preview rejection, independent draft edits and a separate reviewed action for shared Library writes. Test whether people understand the save prompt before extending the Desktop and CLI editing contract.

## Findings from the first pass

The original 1,280 × 760 walkthrough showed 791 pixels of page content clipped inside a 620-pixel sheet. The scroll area could never reveal the last line. Related-entry results also overlapped at 390 and 1,280 pixels, and searching for “Mentored” missed a role containing that word in a bullet.

The [Windows checks](releases.md#windows-desktop-smoke-test) now exercise scrolling through full sheets, zoom, keyboard linking, reordering and the first save. [Change history](builder.md#review-shared-changes) opens independently of Settings. The [Library form](builder.md#choose-what-goes-public) retains both a private note and a public description because an entry can need both at once. A single visibility toggle for one text field would lose that distinction.

## Library loading

A separate Windows debug run measured 20 repetitions per case with one warm-up, reloading the WebView between runs. Open starts at the connecting banner. Return starts at the Library navigation click and save starts at the entry dialog’s save click. All three end after the expected first title appears and the browser has a frame to paint. The medians below compare the original implementation with the first loading changes, before subsequent UI work. The larger fixture improved, though the 150 ms return target remains open. The small fixture opened more slowly.

| Entries | Open, before → after | Return, before → after | Save, before → after |
| ---: | ---: | ---: | ---: |
| 14 | 110.5 → 185.5 ms | 63 → 55 ms | 79.5 → 68.5 ms |
| 1,014 | 2,342 → 706.5 ms | 2,160 → 660.5 ms | 1,403.5 → 650 ms |

### Initial investigation

The original warm navigation measurements below used a different procedure and are not comparable to the reload runs.

Measured in Windows Desktop with the existing debug binaries, Vite and an isolated WebView2 demo library at `38409eb`. Each added project had two bullets and a Python link. Values are medians in milliseconds over five warm runs after one warm-up. Direct command calls include bridge time. The last column measures a separate **Résumés → Library** navigation until two animation frames after the first entry title mounted. It includes its own list request. Do not sum the columns.

| Entries | Bullets | Inspect library | Open and validate | List entries | Return to Library |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 14 | 8 | 6 | 5 | 7 | 46 |
| 314 | 608 | 6 | 15 | 41 | 138 |
| 1,014 | 2,008 | 10 | 30 | 114 | 393 |

With the largest library filtered to seven skills, returning still took 210 ms. This suggests both full-library work and visible row count matter. These measurements cover warm navigation. Cold launch, packaged builds, real user data and the time to respond to the first keystroke remain unmeasured.

### If performance work resumes

Use the [opt-in benchmark](releases.md#windows-desktop-smoke-test) for like-for-like comparisons. The [current implementation](architecture.md#loading-the-library) reuses the initial read and mounts rows in batches. Return visits and saves still request fresh data. Check the last matching project, a linked jump and return, a filtered save and an external CLI change. Preserve freshness across library switches, replacements and reverts.

The earlier warm-return goal of 150 ms for 1,014 entries remains unverified. Measure packaged builds, cold launch and time to first successful search before deciding whether to adopt any release threshold.

## Check the redesign with people

Run the same tasks on the current and proposed screens without naming controls. Record the first wrong turn, time to completion, help needed and any mistaken prediction about saving or publication.

1. Find a job by a word in its bullet, link it to a project and find the resulting change in history.
2. Keep a reminder private, publish a short introduction and leave one accomplishment off the portfolio. Predict the outputs before opening the preview.
3. Make a one-page résumé, put Education first, change one bullet for this application and download a PDF. Reopen it and verify order, text and unchanged Library evidence.
4. Start manually, add a role and two bullets, then cancel before saving. Repeat with a posting, reject an uncertain skill and resolve an overlong preview.

Repeat with keyboard only, light and dark themes, wide and narrow windows, and enlarged text. Treat an unreachable control, accidental disclosure, lost edit or unexpected draft as a release blocker. The observations above come from a focused native walkthrough, synthetic smoke captures and source review. The proposed workflows still need user testing.
