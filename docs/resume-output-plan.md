# Résumé output investigation and fix plan

**Based on v0.4.1. Phases 1, 2 and 4–6 are implemented but not released. Phase 3 was dropped.** Fix hidden field disclosure first. Check existing drafts separately because they own copies of the text. Preserve [explicit skill confirmation and saved wording](principles.md). No ranking overhaul, library cleanup or release is required for these fixes.

**Recommended order.** Treat phase 1 as an urgent privacy fix. Follow with the missing-skills diagnostic in phase 2, then the display work in phase 4. The PDF structure fix in phase 5 can proceed independently. Measure Word layout in phase 6 after printable content stabilizes. Keep conformance claims and optional CLI work outside the privacy fix.

## Progress

As of 2027-01-01. Phase 1 builds on `debb7e7`.

| Phase | Status |
| --- | --- |
| 1. Hidden field disclosure | Implemented. Release outstanding. |
| 2. Explain selection | Implemented. Release outstanding. |
| 3. Recover conversion preferences | Dropped under [principle 13](principles.md#13-remove-obsolete-behavior). Old upgrade settings are not rebuilt. |
| 4. Dates and statuses | Implemented. Release outstanding. |
| 5. PDF structure and accessibility | Implemented. Linux CI run, screen reader check and release outstanding. |
| 6. Word pagination | Implemented. Release outstanding. |

**Implemented in phase 1**

- New résumés omit legacy fields marked hidden. The fields stay in the Library and still count for scoring.
- Desktop shows those fields as private. Saving other details leaves them unchanged.
- Review warns about a saved draft that still holds private text, and PDF and Word export are blocked. An exact old copy can be replaced with **Use Library**. An edited copy must be edited by hand.
- The block also applies when the source entry is excluded from automatic drafts. The first implementation missed this case.
- The [builder](builder.md#before-sharing), [CLI](cli.md#editing-and-review-in-api-3) and [storage](schema.md#identity-and-visibility) guides describe the new behavior.

**Automatically verified on Windows.** Workspace clippy and tests passed after the last code change, including new cases in the [export tests](../crates/ablebase-cli/tests/export_inspection.rs). Desktop `check`, `build` and `test:release` passed. No Desktop files changed after those three runs.

**Manually verified.** The reproduction below now saves only `Visible control`, and the hidden URL is absent from the preview, PDF and DOCX. A scripted run in the native window confirmed the private field label, an unrelated title save and **Use Library** on a leaked draft. That run came before the excluded-entry fix.

**Outstanding**

- Release. Installed v0.4.1 copies still print hidden fields.
- Run Linux CI and the full Windows smoke suite.
- In Desktop, try publishing a hidden field by changing **Show in**.
- After updating, compare older drafts with the Library and replace any exported files that contain private text.

**Known limits of the saved-draft check**

- A draft whose source entry was deleted is not checked and can still be exported. Inspect it by hand.
- Only the entry's details line is checked. Private text copied elsewhere in a draft is not detected.
- A partly trimmed private value can go undetected.
- A very short private value, such as a single word, can raise a false warning on an edited draft.

**Implemented in phase 2**

- Build and assembly reports explain a missing Skills section with one warning: none confirmed, none met the section rules, or all removed by page fitting. Desktop shows it under **Build notes**.
- Hidden, manual-only and zero-cap sections stay quiet, as do skills removed by hand and a Library with no skills when nothing awaits confirmation.
- Assembly recomputes omission, skill target, duplicate and page target warnings after edits. Previously these described the selection before edits.
- Desktop no longer mentions confirmed skills in the low-match notice when none were confirmed.
- Link probing needed no change. Unit tests already covered a 404 and a 405 followed by GET. A new test confirms default review and export make no connection.

**Implemented in phase 4**

- New drafts format recognized dates and expected graduations, and leave out project status. A document field, `presentation`, keeps older drafts on their original wording and comparison baseline.
- **Apply to Library** would have replaced a stored `2027-05` with “Expected May 2027”. Unedited wording now keeps the stored fact, and edited or newly saved graduations are stored as dates so ranking can sort them.
- A short date moves to the next line whole when the header leaves no room. Long custom text still wraps.

**Implemented in phase 5**

- Edit links exist only in the preview. Each remaining link tag has its annotation, and page count, fill and text positions match the previous PDF.
- The name is tagged as the title and sections as headings. PDF and Word metadata use the printed name only.
- Exports meet PDF/A-2a and PDF/UA-1 in veraPDF 1.30.4 for linked, unlinked, multilingual, A4 and multi-page samples. Unsupported characters fall back to an ordinary tagged PDF and the result says why. CI runs both profiles on three samples.
- Older Poppler still prints “Suspects object is wrong type” for these files.

**Implemented in phase 6**

Spacing was the cause. Word keeps the larger of two adjoining paragraph gaps and LibreOffice adds them. All spacing now sits above each paragraph and follows the PDF's gaps. Counts are PDF / Word 16.0.17932 / LibreOffice.

| Synthetic draft | Before | After |
| --- | ---: | ---: |
| 11 projects | 1 / 1 / 1 | 1 / 1 / 1 |
| 12 projects | 1 / 1 / 2 | 1 / 1 / 1 |
| 14 projects | 1 / 2 / 2 | 1 / 1 / 1 |
| 30 long entries, Letter | 2 / 2 / 3 | 2 / 2 / 2 |
| 30 long entries, A4 | 2 / 2 / 2 | 2 / 2 / 2 |

- Changing list indents or removing keep rules had no effect on these counts, so both stay.
- Requesting the PDF's serif font made the drafts longer because neither reader had it installed. Georgia and Arial stay. The matched font was not tested installed, and embedding was not tried.
- Word ran a header that was too long for its date off the page. The file now declares Word's current layout mode, which wraps it. The original investigation missed this.
- Desktop reminds you to check page breaks after a Word download.

## Evidence and scope

I used the Windows CLI from [CI run 52788244833](https://github.com/jaxon-larsen/ablebase/actions/runs/52788244833), verified its COMMIT against v0.4.1 (`0bb3677`), and compared the Rust paths with `debb7e7`. The intervening Library read changes leave the relevant generation, conversion and export logic intact. Desktop observations below come from source inspection.

I ran the [demo](../README.md#build-a-demo-pdf-in-powershell), synthetic API 3 cases and a side-by-side upgrade of a **different** schema 9 sample under an isolated Windows host profile. The source copy's hash stayed unchanged. The personal posting, exact reported document, Linux font substitution and external URL were not retested. Use fictional data for all regression tests.

| Report | Result | Decision |
| --- | --- | --- |
| 1. Hidden URLs | Reproduced seven hidden values in one role in the preview map, extracted PDF text and Word XML. A visible legacy value and published text survived alongside them. Portfolio-only text stayed out. | **P0** Fix the source-to-draft copy and review earlier drafts. |
| 2. Changed default | Schema 9 open returned a conflict. Upgrade reported the listed resets, wrote `professional` and produced zero custom templates. | Documented [upgrade behavior](schema.md#schema-10-and-upgrades). No change. |
| 3. Flat Skills | The older sample had configured headings, a nonempty category map and per-skill overrides. No skill in the converted copy had a heading. | No change. Set headings in each skill's **Résumé heading** field. |
| 4. Missing Skills | A no-match posting with either accept-all or an explicit empty list gave low fit, zero printed skills and no build warnings. Automatic assembly with an empty list also dropped Skills. Confirming one eligible ID printed one. | Keep the constraint and explain the omission. |
| 5. Dates and statuses | Both writers printed raw year-month ranges, lowercase `present`, a bare graduation year with “In progress” and “Complete” beside a project name. | Restore conservative display formatting for new drafts. |
| 6. Word reflow | Reproduced in LibreOffice with Georgia installed. Word kept the same files on one page. | Measure reader differences after P0. Keep the page guarantee PDF-only. |
| 7. Weak and overlapping entries | An interests record classified as experience printed. A combined skill and both components printed together. A separate exact alias collision produced a warning and retained both IDs. | Keep curation explicit. Improve review visibility. |
| 8. Backticks | A synthetic bullet retained both markers in PDF and Word. | Keep plain text literal. Offer an explicit draft edit if useful. |
| 9. Broken link | A loopback server returning HTTP 404 produced `link_check_failed` in review. | Treat the reported independently confirmed 404 as stale evidence. |
| PDF structure | The demo had 17 link tags without annotation references, one genuine linked tag and one annotation. Both proposed validator profiles failed. | Fix structure separately from conformance claims. |

## 1. Prevent hidden field disclosure

Implemented; see [progress](#progress). The analysis below describes v0.4.1.

The [converter](../crates/ablebase-core/src/upgrade.rs) preserves the ordered fields. [Record::field_text](../crates/ablebase-core/src/builder.rs) reads legacy `value` without testing `hidden`. [snapshot::entry](../crates/ablebase-build/src/generate/snapshot.rs) concatenates those values into `fields.details`. [placement_block](../crates/ablebase-render/src/resolved.rs) joins details into the bold entry text before the date tab. Raw URLs here are plain text, outside `display_links` and link checks. v0.2.2 filtered hidden fields in [composition](https://github.com/jaxon-larsen/ablebase/blob/v0.2.2/crates/ablebase-render/src/compose.rs), even though its scoring helper also read every value.

**Minimal reproduction.** Send each line separately to `ablebase --db <unused-scratch-path> json` using the same path. Conversion is unnecessary to reproduce this defect.

```jsonl
{"schema_version":3,"command":"library.create","params":{}}
{"schema_version":3,"command":"entry.create","params":{"kind":"experience","title":"Analyst","organization":"City Works","fields":[{"label":"Internal","role":"","hidden":true,"value":"https://secret.invalid/demo"},{"label":"Visible","role":"","value":"Visible control"}]}}
{"schema_version":3,"command":"resume.build","params":{}}
```

Use the returned résumé ID with [get, preview and export](cli.md#manual-draft-in-api-3). I confirmed that the saved role details, preview, PDF and DOCX all contain both strings. After the fix, details should equal `Visible control`.

**Implementation**

1. Start with a failing [export integration test](../crates/ablebase-cli/tests/export_inspection.rs). Mix hidden text, URLs and a hidden skill reference with visible legacy values, a typed link and the four modern destinations. Test direct writes and schema 9 conversion.
2. Give [snapshot construction](../crates/ablebase-build/src/generate/snapshot.rs) a résumé-specific field iterator. Skip every legacy `hidden: true` before expanding values or skill IDs. Preserve missing/false flags and [modern destination rules](../crates/ablebase-core/src/publication.rs). Keep [scoring](../crates/ablebase-core/src/scoring.rs), keyword matching, date sorting and portfolio policy independent. Do not silently change ranking by filtering their shared helper.
3. Update Desktop's [field type](../apps/desktop/src/lib/api.ts), [form round trip](../apps/desktop/src/lib/entryForm.ts) and [publication preview](../apps/desktop/src/lib/components/EntryPublication.svelte). Today ordinary legacy rows default to résumé visibility. Show hidden rows as private and preserve their original objects and roles on unrelated saves. Require an explicit change to publish.
4. Cover already-saved drafts in [review](../crates/ablebase-build/src/review.rs) and [export](../crates/ablebase-build/src/manual.rs). Compare sourced details with the old and filtered projections. Flag exact stale copies before publishing and offer a previewed, revision-checked replacement. Require review before exporting a known leak. Flag ambiguous edits for manual inspection without replacing text or echoing hidden values in diagnostics. Never rewrite snapshots on load. Deleted sources and independently copied text cannot be reliably classified. Advise reviewing older files and replacing affected exports.

**Pass when** new build, assembly, manual addition, refill, source comparison, preview, PDF and DOCX contain no hidden sentinel in printable text or link targets. Visible controls still print. Scores and underlying fields remain unchanged. Test exact, edited and missing-source snapshots, undo and no file or receipt on blocked export.

## 2. Explain selection before changing it

Implemented; see [progress](#progress). The analysis below describes v0.4.1.

[Confirmation](../crates/ablebase-build/src/generate.rs) distinguishes a general build from a tailored empty set. [Ranking](../crates/ablebase-optimize/src/lib.rs) intersects eligible skill IDs with that set even under fallback. [Snapshot grouping](../crates/ablebase-build/src/generate/snapshot.rs) creates groups only for selected skills. Empty sections disappear during resolution. A specified skill target can already warn. Desktop's generic low-fit notice does not explain the missing section.

- Add a shared diagnostic to direct build and [assembly](../crates/ablebase-build/src/generate/assembly.rs). Capture whether automatic skills were requested before inferred empty sections disappear. Evaluate against final visible placements after edits. For an empty confirmation say “No skills were confirmed. Review matches or add skills to include them.” Distinguish zero eligible candidates and all candidates trimmed by fitting. Suppress redundant target warnings and intentional omissions such as a hidden, manual-only or zero-cap section. Surface the reason in Desktop and the CLI report.
- Keep [duplicate detection](../crates/ablebase-core/src/validate.rs) advisory. It compares whole folded names and aliases. A compound label alone need not collide. Show both selected names when a pair overlaps and refresh warnings after assembly edits. Avoid splitting on punctuation, merging IDs or guessing quality from a title. Review the kind, exclusion, tags, caps and manual choices. Selection already checks section eligibility and rank. A project's perceived value needs user judgment.
- Keep [literal text escaping](../crates/ablebase-render/src/typst.rs). Use existing draft wording edits to remove unwanted markers without changing evidence. Defer Markdown parsing. Keep [link checks](../crates/ablebase-core/src/links.rs) opt-in. HEAD 404/410 is classified as broken without a GET retry. Cover a local 404, a 405 followed by GET success and offline default export. Never remove a URL automatically.

**Pass when** [generation tests](../crates/ablebase-cli/tests/generation.rs) cover general, no-match, deliberate empty, hand-added, filtered and trimmed cases. Refill never expands confirmation. An assembly edit that restores a skill clears the stale omission warning. Exact alias pairs warn once and a compound label alone stays selectable.

## 4. Format dates and statuses once

[Snapshot creation](../crates/ablebase-build/src/generate/snapshot.rs) joins raw dates with a hyphen. The [renderer test](../crates/ablebase-render/src/resolved.rs) supplies “Expected” in its input. [v0.2.2](https://github.com/jaxon-larsen/ablebase/blob/v0.2.2/crates/ablebase-render/src/document.rs) formatted months and Present and derived Expected. Its default composition omitted standalone project status.

Add a shared display formatter with the entry kind available during snapshot creation and source review. For new drafts format recognized dates as “Aug 2026 – Present”. Use “Expected 2027” for an in-progress degree with a known graduation date, avoid repeating Expected or status, and retain meaningful standalone status when graduation is absent. Omit routine project status by default and let users add it explicitly. Preserve raw facts, unknown text and manual wording. Version the presentation choice so older drafts keep their display and source comparison baseline.

**Pass when** both writers, preview and measurement agree on years, valid months, current/present, missing endpoints, invalid dates, preformatted text and custom statuses. Keep short ranges together or move the whole range below a long header. Check narrow layouts, GPA visibility and no clipping.

## 5. Repair PDF structure and verify accessibility

[Typst emission](../crates/ablebase-render/src/typst.rs) wraps editable runs in links before compilation. Removing frame links afterward leaves link structure behind. The demo already had language `en`, no title and no semantic heading tags. Poppler 26.11.0 reported “Suspects: no” without the reported syntax warning. The catalog contains boolean false. Track older [pdfinfo diagnostics](https://forum.typst.app/t/syntax-error-suspects-object-is-wrong-type-boolean-when-checking-pdf-significant-fixable/8029) separately.

- Pass output mode into emission and create editing links only for interactive preview. Preserve genuine URLs. Test the parsed structure tree and annotation references, including a document with no external links. Compare page count, text order, fill and edit rectangles across modes. A tag count alone is insufficient for wrapped links.
- Use styled semantic headings, decorative rules and a safe document title. Set author only from explicitly printable information. Keep private labels, filenames and hidden contacts out of metadata. Add [DOCX](../crates/ablebase-render/src/docx.rs) core properties with content type and package relationship. The demo lacked that part.
- veraPDF 1.30.4 failed the demo on PDF/A-2a identification and on PDF/UA-1 identification, title and DisplayDocTitle. It did not flag the 17 extra tags. Prototype [Typst's combined profiles](https://typst.app/docs/reference/pdf/) with `PdfStandards::new(&[PdfStandard::A_2a, PdfStandard::Ua_1])`. Handle unsupported input explicitly before requiring this for every export.

**Pass when** Linux CI runs pinned [veraPDF profiles](https://docs.verapdf.org/cli/validation/) separately with `-f 2a` and `-f ua1`, verifies each report's compliance result, and runs structural checks and Poppler extraction. Include multilingual text, custom markers, long links and multiple pages. Check reading order, headings and link meaning with assistive technology. [veraPDF automates only machine-verifiable UA checks](https://docs.verapdf.org/validation/). Limit public claims to tested outputs and profiles.

## 6. Measure Word pagination after content fixes

Each row below exports the same saved draft twice. Synthetic Student drafts had one bullet per project, education, two experience entries and four skills. DOCX requested Georgia, LibreOffice's PDF contained Georgia, and there were no manual page breaks.

| Test | Ablebase PDF | Word 16.0.17932 | LibreOffice 26.8.1.1 |
| --- | ---: | ---: | ---: |
| Demo | 1 | 1 | 1 |
| 11 projects with seven hidden URLs | 1 | 1 | 2 |
| 11 projects without those fields | 1 | 1 | 1 |
| 12 projects without those fields | 1 | 1 | 2 |

The second page included Skills. Font substitution is unnecessary to reproduce reflow. [PDF](../crates/ablebase-render/src/typst.rs) uses Libertinus Serif or Liberation Sans. [Word](../crates/ablebase-render/src/docx.rs) requests Georgia or Arial and uses its own line spacing, tabs and keep rules.

Compare paragraph spacing, list indents and keep rules first. Then test matched fonts installed and missing, changing one variable at a time. Consider embedding only after checking redistribution rights, reader support, editability, size and measured benefit. Keep [PDF-only fit](packer.md), show a Word reflow reminder and avoid automatic content cuts. Require text and link parity, editable paragraphs and no unexpected blank pages across Letter and A4.

## Optional work before maintenance

1. **CLI output size.** The demo general preview result was about 237k JSON characters, about 21k without SVG when reserialized the same way. Start with CLI-only `--no-svg` and `--compact` after dispatch. Preserve default output, errors, review tokens, geometry and Desktop responses. Assert parsed equality apart from SVG.
2. **Command discovery.** The [dispatcher](../crates/ablebase-build/src/dispatch.rs) has 49 named API variants. Prototype `ablebase schema [command]` before DB discovery. Evaluate schemars against custom deserializers and conditional operations such as settings reads/writes and preview/confirm. Check coverage against dispatch and prove a nonexistent DB stays absent. Extend the [automation walkthrough](bot-cli.md) with assembly, stale previews, PowerShell UTF-8 stdin and quoting tests before adding a skill.
3. **Portability and documentation.** Defer another exporter unless there is demand. Prefer plain text from resolved paragraphs if needed. Keep the six-crate diagram, shared API, SQLite and ranking decisions, synthetic transcript and Desktop screenshot together. Publish reproducible file sizes, latency methodology and validation results only when measured. Tagging and maintenance mode are separate decisions.

For each implementation phase, start with its failing regression, then run the affected CLI suites and Desktop checks. Finish with the [workspace checks](../AGENTS.md#commands) and update shipped behavior in the linked guides.
