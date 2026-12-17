# Potential Upgrades

Candidate directions for future Ablebase releases, grounded in a local evidence library, user-confirmed claims, and deterministic resume selection. The [portfolio and companion boundaries](architecture.md#skillsbase-cutover) remain separate from this backlog.

## Resume builder retrospective · v0.2.1

The goal was a builder that people in any profession could use with minimal setup and customize as needed. Ablebase now supports flexible sections, reusable entries, standalone bullets and several ways to present the same content. The main gap is still the experience of creating a first resume.

The interface carries assumptions from the original software internship workflow. For example, a new library defaults to a minimum of 10 skills and a maximum of 16. Someone writing a nursing resume may need to highlight licenses and clinical rotations without listing ten skills. They should be able to do that without changing a global setting.

Nine starters and five styles offer different section orders, typography and spacing, but most share a similar page layout. Editing also varies by content type. A job title is editable in the preview, while grouped skills require the outline. Splitting related controls across **Design**, **Draft options**, **Document options** and **Section settings** makes users guess where to look.

Keep local storage, reusable evidence, draft-specific wording, optional job tailoring, PDF and Word export, and CLI automation. Reconsider which controls belong in the everyday editing flow. Remove redundant ones and move profession-specific rules into opt-in presets.

### Suggested next step

Prototype one complete [resume creation flow](builder.md) before adding more features. Build it around four concepts users already know — **resume, section, entry and template**. Start with two visually distinct page layouts. Let someone choose a template, type directly on the page or reuse library content, rearrange sections, optionally tailor the draft to a job, and export.

Test the prototype against the current builder with the same fictional applicants. Include a nurse with licenses, a restaurant manager with promotions at one employer, a researcher with a long publication list and a student tailoring a one-page internship resume.

For each case, record where someone needs help, opens settings or encounters an irrelevant warning. Check that they can edit titles, dates and bullets consistently and switch templates without losing content. Use those observations to decide what to keep, combine or remove before changing the underlying data model again.

## Import and Onboarding

Desktop restore reads Ablebase ZIPs. Scripts can create records using the [JSON API](cli.md).

- **Import existing resumes.** Read local DOCX files and text-based PDFs into proposed profile, experience, education, skill, and bullet records. Let the user correct fields, review duplicates, and accept or skip individual records. Keep a reference to the source document or passage where available. [Teal import guide](https://help.tealhq.com/en/articles/14435724-how-to-build-your-resume-in-teal)
- **Import structured career data.** Support LinkedIn data exports and JSON Resume. Evaluate CSV for bulk skill and credential lists, with a preview of field mapping and duplicates. [Reactive Resume imports](https://rxresu.me/) · [Skills Base inventory](https://www.skills-base.com/skills-inventory-tool)
- **Guide first-time evidence capture.** Prompt for responsibilities, outcomes, tools, and metrics when users have an incomplete resume or start with an empty library. Offer a small set of fields users can fill from their own experience. [Teal onboarding guide](https://help.tealhq.com/en/articles/14435724-how-to-build-your-resume-in-teal)

## Job Coverage and Resume Review

The [scoring engine](scoring.md#scoreresult) ranks evidence and reports matched and missing terms, and the desktop **Review** dialog already surfaces `validate` findings, summary job coverage, and `links.check`. Remaining improvements:

- **Map coverage to JD excerpts.** Link each job-description excerpt to the supporting bullet, skill, or credential in the draft (or available in the library), and let users jump to or pin evidence directly from the coverage view. [Teal Job Matcher](https://help.tealhq.com/en/articles/12060992-using-the-job-matcher) · [Huntr keyword matching](https://help.huntr.co/en/articles/11030569-keyword-extraction-matching)
- **Explain draft inclusion decisions.** Surface practical reasons per item—such as a matching term, linked project, pinned status, or page-budget trim—alongside [packer](packer.md) output.
- **Expand review analyzers.** Add checks alongside [validation](cli.md) for repeated bullets, inconsistent dates, missing contact details, and vague phrasing, with links straight to the relevant editor. [Teal Resume Analyzer](https://help.tealhq.com/en/articles/9524748-using-the-resume-analyzer)
- **Read back exported files.** Extract text from exported PDF or DOCX in reading order and flag missing content or unexpected section order. Expose the same check in the CLI. [Reactive Resume ATS checker](https://rxresu.me/) · [Jobscan scanner](https://www.jobscan.co/resume-scanner)
- **Compare and restore draft versions.** Duplicate a draft, compare selected evidence and wording changes, and restore named snapshots (complementing the existing `library_revision` log in [schema](schema.md)). [Reactive Resume](https://rxresu.me/)

## Skills, Proof, and Library Navigation

The [schema](schema.md) and desktop Library already cover skills, projects, courses, publications, certifications, notes, and [evidence links](cli.md). Remaining ideas:

- **Attach and trace supporting evidence.** Keep local certificates, work samples, and screenshots alongside records. Store source URLs or document references where appropriate. Define what travels with a backup and preview what is included before sharing. [Europass digital tools](https://europass.europa.eu/en/europass-digital-tools)
- **Show credential provenance.** Distinguish user-entered credentials from issuer-backed credentials and expose their issuer, expiration, verification link, and check status where available. Explore importing digital credentials from supported formats. [Europass digital credentials](https://europass.europa.eu/en/europass-digital-tools) · [Credly credential FAQ](https://info.credly.com/credly-frequently-asked-question)
- **Track proficiency and recency.** Add optional proficiency levels with clear meanings, last-used dates, and supporting evidence. Consider tracking changes over time when people use Ablebase for ongoing skill development. [Skills Base inventory and assessments](https://www.skills-base.com/skills-inventory-tool)
- **Improve library search and cleanup.** Add search across evidence types and filters for tags, skills, dates, and linked evidence. Surface likely duplicate skills and aliases for review. Let users resolve duplicates without losing links or saved draft references.
- **Compare a library to a role.** Offer suggested skill groups for a target role and use the evidence already recorded to highlight areas worth reviewing. Let users accept taxonomy terms as aliases or create a skill when they have evidence for it. [O*NET skills](https://www.onetonline.org/skills/soft/)

## Layout, Export, and Sharing

Ablebase currently provides one calibrated template with layout presets, PDF and editable DOCX exports, and a CLI portfolio snapshot. See [render configuration](architecture.md#librarysettings-reference-metalibrary_settings) and the [CLI](cli.md).

- **Add distinct templates.** Offer layouts for different uses, such as a compact technical resume and an academic CV. Show representative previews and calibrate the page budget for each supported layout. [RenderCV themes](https://docs.rendercv.com/user_guide/yaml_input_structure/design/) · [Reactive Resume templates](https://rxresu.me/)
- **Add custom sections and per-draft section controls.** Support custom sections (such as volunteering or memberships), per-draft section order/title overrides, and locale-aware formatting for different application markets. [Europass profiles](https://europass.europa.eu/en/europass-digital-tools) · [Europass CV editor](https://europass.europa.eu/en/about-europass)
- **Add portable output formats.** Explore HTML for browser viewing, plain text or Markdown for application forms, and JSON Resume for structured interchange. [Reactive Resume export options](https://rxresu.me/)
- **Preview the portfolio export.** Show the evidence and relationships that will appear in the local JSON file before saving it from Settings.

## Private Companion Candidates

The private companion and its agents own the application workflow. Ablebase supplies evidence, resume drafts, and rendered files through its existing interfaces.

- **Capture job postings faster.** Import a posting from a URL or a browser extension, retain the original URL, and let users review the title, company, description, and deadline before saving. [Huntr browser extension](https://help.huntr.co/en/articles/9859408-the-huntr-chrome-extension)
- **Track applications and follow-ups.** Add stages, deadlines, contacts, notes, and reminders. Record which draft or export was sent so the application record keeps its context. Consider board and list views and basic funnel reporting. [Huntr Job Tracker](https://help.huntr.co/en/collections/10297189-job-tracker)
- **Build application packets.** Keep a resume, cover letter, and follow-up draft together per job. Start with user-authored templates, reusable answers, and references to confirmed evidence. [Huntr Application Packets](https://help.huntr.co/en/articles/14367332-application-hub-and-packets) · [Europass cover letters](https://europass.europa.eu/en/europass-digital-tools)
- **Explore application form autofill.** Offer opt-in filling of reviewed profile fields and reusable answers, with the user reviewing the completed form before submission. [Huntr autofill](https://help.huntr.co/en/articles/9859408-the-huntr-chrome-extension)

## Configuration, Automation, and Distribution

- **Expose vocabulary and duplicate-group editors in desktop.** Surface `skill_headings`, `category_map`, `aliases`, `stop_terms`, `common_missing_terms`, and `duplicate_skill_groups` from [library settings](architecture.md) in Desktop Settings (which already covers layout defaults, ranking, rules, and revision history).
- **Extend automation where the CLI shows friction.** Add an MCP wrapper if the existing [JSON API](cli.md) proves awkward for agents. A separate application-workflow client could also use the CLI for library and resume actions.
- **Evaluate a stronger packer if measured cases warrant it.** Compare a HiGHS-based approach with the current greedy fitter using cases where page fill or evidence selection repeatedly falls short. Measure layout quality, latency, and handling of pinned evidence. [Current packer](packer.md)
- **Improve installation and release coverage.** Add code signing and evaluate store distribution. Exercise installer startup, native save and restore dialogs, and Microsoft Word rendering as part of desktop release checks.
