# Product proposals

These ideas need evaluation. For current capabilities, use the [builder guide](builder.md) and [CLI reference](cli.md). Build and release timing work is recorded in the [release and CI plan](release-ci-plan.md).

The ignored finish-plan notes about CLI match confirmation, bullet order, and education overrides described shipped builder behavior. Companion queue switch-over stays outside this repository. Remaining product questions stay below.

## First résumé experience

Prototype a complete flow around the résumé, section, entry and template. Let someone choose a layout, type on the page or reuse evidence, rearrange sections, optionally tailor the draft to a job and export it. Keep the same actions available to automation.

- Compare two visually distinct page layouts. The current starters and styles vary section order, typography and spacing. Check whether larger layout differences help.
- Test whether skill-count defaults make sense across professions. Let a user prioritize licenses or rotations without changing another résumé's settings.
- Make editing consistent for grouped skills, contact details and custom fields. Check whether people can find a setting across **Design**, **Draft options**, **Document options** and **Section settings**.
- Measure catalog loading on large libraries. If repeated reads are expensive, share the parent draft response and invalidate cached evidence when library data changes.

Use fictional examples of a nurse, a restaurant manager with promotions, a researcher with many publications and a student tailoring a one-page application. Compare each flow with the current builder. Record requests for help, irrelevant warnings, and whether edits survive a template change.

## Import and Onboarding

Desktop restore reads Ablebase ZIPs. Scripts can create records using the [JSON API](cli.md).

- **Import existing resumes.** Read local DOCX files and text-based PDFs into proposed profile, experience, education, skill, and bullet records. Let the user correct fields, review duplicates, and accept or skip individual records. Keep a reference to the source document or passage where available. [Teal import guide](https://help.tealhq.com/en/articles/14435724-how-to-build-your-resume-in-teal)
- **Import structured career data.** Support LinkedIn data exports and JSON Resume. Evaluate CSV for bulk skill and credential lists, with a preview of field mapping and duplicates. [Reactive Resume imports](https://rxresu.me/) · [Skills Base inventory](https://www.skills-base.com/skills-inventory-tool)
- **Guide first-time evidence capture.** Prompt for responsibilities, outcomes, tools, and metrics when users have an incomplete resume or start with an empty library. Offer a small set of fields users can fill from their own experience. [Teal onboarding guide](https://help.tealhq.com/en/articles/14435724-how-to-build-your-resume-in-teal)

## Job Coverage and Resume Review

The [scoring engine](scoring.md#scoreresult) ranks evidence and reports matched and missing terms. After each saved reload the résumé page shows `validate` findings and omitted required skills. **Review** shows those rule findings, coverage against the draft's confirmed skills, and `links.check`. Evidenced check bugs and the small corrections are in [review and draft-check fixes](review-check-fixes.md). Consider these additions.

- **Map coverage to JD excerpts.** Link each job-description excerpt to the supporting bullet, skill, or credential in the draft (or available in the library), and let users jump to or pin evidence directly from the coverage view. [Teal Job Matcher](https://help.tealhq.com/en/articles/12060992-using-the-job-matcher) · [Huntr keyword matching](https://help.huntr.co/en/articles/11030569-keyword-extraction-matching)
- **Explain draft inclusion decisions.** Surface practical reasons per item—such as a matching term, linked project, pinned status, or page-budget trim—alongside [packer](packer.md) output.
- **Expand review analyzers.** Add checks alongside [validation](cli.md) for repeated bullets, inconsistent dates, missing contact details, and vague phrasing, with links straight to the relevant editor. [Teal Resume Analyzer](https://help.tealhq.com/en/articles/9524748-using-the-resume-analyzer)
- **Read back exported files.** Extract text from exported PDF or DOCX in reading order and flag missing content or unexpected section order. Expose the same check in the CLI. [Reactive Resume ATS checker](https://rxresu.me/) · [Jobscan scanner](https://www.jobscan.co/resume-scanner)
- **Save named snapshots.** Extend draft duplication, preview and undo with comparison and restoration across named versions. Keep shared library revisions separate.

## Skills, Proof, and Library Navigation

The [schema](schema.md) and desktop Library already cover skills, projects, courses, publications, certifications, notes, and [evidence links](cli.md). Consider these additions.

- **Attach and trace supporting evidence.** Keep local certificates, work samples, and screenshots alongside records. Store source URLs or document references where appropriate. Define what travels with a backup and preview what is included before sharing. [Europass digital tools](https://europass.europa.eu/en/europass-digital-tools)
- **Show credential provenance.** Distinguish user-entered credentials from issuer-backed credentials and expose their issuer, expiration, verification link, and check status where available. Explore importing digital credentials from supported formats. [Europass digital credentials](https://europass.europa.eu/en/europass-digital-tools) · [Credly credential FAQ](https://info.credly.com/credly-frequently-asked-question)
- **Track proficiency and recency.** Add optional proficiency levels with clear meanings, last-used dates, and supporting evidence. Consider tracking changes over time when people use Ablebase for ongoing skill development. [Skills Base inventory and assessments](https://www.skills-base.com/skills-inventory-tool)
- **Improve library search and cleanup.** Extend search with combined filters for tags, skills, dates and linked evidence. Surface likely duplicate skills and aliases for review. Let users resolve duplicates without losing links or saved draft references.
- **Compare a library to a role.** Offer suggested skill groups for a target role and use the evidence already recorded to highlight areas worth reviewing. Let users accept taxonomy terms as aliases or create a skill when they have evidence for it. [O*NET skills](https://www.onetonline.org/skills/soft/)

## Layout, Export, and Sharing

The [builder](builder.md) already supports starter layouts, custom sections, section order and title changes, and PDF and editable Word exports.

- **Evaluate locale-aware formatting.** Test date conventions, page sizes and section labels for different application markets. Preserve the original library values when formatting them for a draft.

- **Add portable output formats.** Explore HTML for browser viewing, plain text or Markdown for application forms, and JSON Resume for structured interchange. [Reactive Resume export options](https://rxresu.me/)
- **Preview the portfolio export.** Show the evidence and relationships that will appear in the local JSON file before saving it from Settings.

## Ideas for external companion tools

Keep these ideas outside Ablebase. Companion tools can use the [application workflow boundary](architecture.md#portfolio-and-application-workflows) and [JSON API](cli.md).

- **Capture job postings faster.** Import a posting from a URL or a browser extension, retain the original URL, and let users review the title, company, description, and deadline before saving. [Huntr browser extension](https://help.huntr.co/en/articles/9859408-the-huntr-chrome-extension)
- **Track applications and follow-ups.** Add stages, deadlines, contacts, notes, and reminders. Record which draft or export was sent so the application record keeps its context. Consider board and list views and basic funnel reporting. [Huntr Job Tracker](https://help.huntr.co/en/collections/10297189-job-tracker)
- **Build application packets.** Keep a resume, cover letter, and follow-up draft together per job. Start with user-authored templates, reusable answers, and references to confirmed evidence. [Huntr Application Packets](https://help.huntr.co/en/articles/14367332-application-hub-and-packets) · [Europass cover letters](https://europass.europa.eu/en/europass-digital-tools)
- **Explore application form autofill.** Offer opt-in filling of reviewed profile fields and reusable answers, with the user reviewing the completed form before submission. [Huntr autofill](https://help.huntr.co/en/articles/9859408-the-huntr-chrome-extension)

## Configuration, automation and distribution

- **Expose vocabulary and duplicate-group editors in desktop.** Surface `skill_headings`, `category_map`, `aliases`, `stop_terms`, `common_missing_terms`, and `duplicate_skill_groups` from [library settings](architecture.md) in Desktop Settings (which already covers layout defaults, ranking, rules, and revision history).
- **Extend automation where the CLI shows friction.** Add an MCP wrapper if the existing [JSON API](cli.md) proves awkward for agents. A separate application-workflow client could also use the CLI for library and resume actions.
- **Evaluate a stronger packer if measured cases warrant it.** Compare a HiGHS-based approach with the current greedy fitter using cases where page fill or evidence selection repeatedly falls short. Measure layout quality, latency, and handling of pinned evidence. [Current packer](packer.md)
- **Improve installation and release coverage.** Add code signing and evaluate store distribution. Exercise installer startup, native save and restore dialogs, and Microsoft Word rendering as part of desktop release checks.

## Folder-backed libraries

Evaluate an optional library folder with one deterministic text file per record, stable IDs, sorted keys and separate settings. Rebuild a local SQLite cache when files change outside the application. Keep model caches outside the folder. This could let people review their own library changes in a private repository.

Before changing the [current storage model](schema.md), demonstrate a round trip without spurious diffs, clear diagnostics for invalid external edits, a migration that preserves saved drafts and evidence, and tested ZIP backup and restore. Document conflict handling before enabling concurrent edits.

## Ranking experiments

Compare `off` and `lightweight` on the same jobs and library before adding models. Measure relevance, coverage of requirements, misses in libraries with more than 80 bullets, fit and CPU latency. Check whether a wider retrieval pass or a larger reranker addresses observed misses. Keep skill identity and the lexical fit gate independent of reranking. See [scoring](scoring.md) and the [design principles](principles.md).
