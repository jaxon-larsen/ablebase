# Potential Upgrades

These are candidates for future Ablebase releases. They build on a local evidence library, user-confirmed claims, and deterministic resume selection. See the [architecture](architecture.md) for the current product design.

## Suggested Starting Points

1. **Job coverage in the resume editor.** Explain which requirements are covered by the current draft and point to useful evidence that can still be added.
2. **Reviewed resume import.** Let people start with the resume they already have and confirm what goes into the library.
3. **Evidence links in the desktop library.** Let people connect skills to the work, projects, courses, and credentials that demonstrate them.

## Import and Onboarding

Desktop restore reads Ablebase ZIPs. Scripts can create records using the [JSON API](cli.md).

- **Import existing resumes.** Read local DOCX files and text-based PDFs into proposed profile, experience, education, skill, and bullet records. Let the user correct fields, review duplicates, and accept or skip individual records. Keep a reference to the source document or passage where available. [Teal import guide](https://help.tealhq.com/en/articles/14435724-how-to-build-your-resume-in-teal)
- **Import structured career data.** Support LinkedIn data exports and JSON Resume. Evaluate CSV for bulk skill and credential lists, with a preview of field mapping and duplicates. [Reactive Resume imports](https://rxresu.me/) · [Skills Base inventory](https://www.skills-base.com/skills-inventory-tool)
- **Guide first-time evidence capture.** Prompt for responsibilities, outcomes, tools, and metrics when users have an incomplete resume or start with an empty library. Offer a small set of fields users can fill from their own experience. [Teal onboarding guide](https://help.tealhq.com/en/articles/14435724-how-to-build-your-resume-in-teal)

## Job Coverage and Resume Review

The [scoring engine](scoring.md#scoreresult) ranks evidence and reports matched and missing terms. The desktop editor already supports manual evidence selection and draft-only wording changes.

- **Show coverage per job requirement.** Distinguish requirements covered in the draft, requirements with evidence available in the library, and requirements with no evidence found. Show the job-description excerpt and link to the supporting bullet, skill, or credential. Recompute after edits and inclusion changes. [Teal Job Matcher](https://help.tealhq.com/en/articles/12060992-using-the-job-matcher) · [Huntr keyword matching](https://help.huntr.co/en/articles/11030569-keyword-extraction-matching)
- **Explain what the draft includes.** Surface practical reasons such as a matching term, a linked project, a pinned item, or a page-budget decision. Let users jump to suitable evidence or pin it from the coverage view. Refresh coverage from the rendered document when PDF fitting drops items. [Ablebase packer](packer.md)
- **Add a desktop review panel.** Surface existing [validation](cli.md) findings alongside local checks for repeated bullets, inconsistent dates, missing contact details, and bullets that could use more specific outcomes. Let users jump from a finding to the relevant editor. [Teal Resume Analyzer](https://help.tealhq.com/en/articles/9524748-using-the-resume-analyzer)
- **Read back exported files.** Show text extracted from the PDF or DOCX in reading order. Flag missing expected content, unexpected section order, and extraction failures. Expose the same result in the CLI for export checks. [Reactive Resume ATS checker](https://rxresu.me/) · [Jobscan scanner](https://www.jobscan.co/resume-scanner)
- **Compare and restore draft versions.** Let users duplicate a draft, compare changes in selected evidence and wording, and restore a named version. The existing revision log records library changes. Draft version history would cover changes made for an individual resume. [Ablebase schema](schema.md) · [Reactive Resume](https://rxresu.me/)

## Skills, Proof, and Library Navigation

The [schema](schema.md) already covers skills, projects, courses, publications, certifications, notes, and evidence links. The [link API](cli.md) can read and write relationships today.

- **Edit evidence links in the desktop library.** Link a skill to the relevant project, role, course, or credential and browse the links from either side. Show which skills have linked evidence when reviewing the library or a draft.
- **Attach and trace supporting evidence.** Keep local certificates, work samples, and screenshots alongside records. Store source URLs or document references where appropriate. Define what travels with a backup and preview what is included before sharing. [Europass digital tools](https://europass.europa.eu/en/europass-digital-tools)
- **Show credential provenance.** Distinguish user-entered credentials from issuer-backed credentials and expose their issuer, expiration, verification link, and check status where available. Explore importing digital credentials from supported formats. [Europass digital credentials](https://europass.europa.eu/en/europass-digital-tools) · [Credly credential FAQ](https://info.credly.com/credly-frequently-asked-question)
- **Track proficiency and recency.** Add optional proficiency levels with clear meanings, last-used dates, and supporting evidence. Consider tracking changes over time when people use Ablebase for ongoing skill development. [Skills Base inventory and assessments](https://www.skills-base.com/skills-inventory-tool)
- **Improve library search and cleanup.** Add search across evidence types and filters for tags, skills, dates, and linked evidence. Surface likely duplicate skills and aliases for review. Let users resolve duplicates without losing links or saved draft references.
- **Compare a library to a role.** Offer suggested skill groups for a target role and use the evidence already recorded to highlight areas worth reviewing. Let users accept taxonomy terms as aliases or create a skill when they have evidence for it. [O*NET skills](https://www.onetonline.org/skills/soft/)

## Layout, Export, and Sharing

Ablebase currently provides one calibrated template with layout presets, PDF and editable DOCX exports, and a CLI portfolio snapshot. See [render configuration](architecture.md#librarysettings-reference-metalibrary_settings) and the [CLI](cli.md).

- **Add distinct templates.** Offer layouts for different uses, such as a compact technical resume and an academic CV. Show representative previews and calibrate the page budget for each supported layout. [RenderCV themes](https://docs.rendercv.com/user_guide/yaml_input_structure/design/) · [Reactive Resume templates](https://rxresu.me/)
- **Expose presentation controls in desktop.** Let users adjust section order and titles, density, font, and accent color in the relevant library or draft view. Consider custom sections for evidence such as volunteering or memberships and locale-aware formatting for different application markets. [Europass profiles](https://europass.europa.eu/en/europass-digital-tools) · [Europass CV editor](https://europass.europa.eu/en/about-europass)
- **Add portable output formats.** Explore HTML for browser viewing, plain text or Markdown for application forms, and JSON Resume for structured interchange. [Reactive Resume export options](https://rxresu.me/)
- **Move portfolio export into desktop.** Let users preview which evidence will be published, choose a resume to attach, and optionally use a configured rule to select it. Reuse the existing portfolio snapshot exporter.
- **Explore shareable resume pages.** Publish a selected draft to local HTML or an optional hosted link. Consider access choices such as a password, an expiry date, or revocation when the hosting setup supports them. [Reactive Resume sharing](https://rxresu.me/) · [Europass profile sharing](https://europass.europa.eu/en/faq?page=2)

## Application Workflow

Ablebase saves job descriptions and their related drafts. The following candidates extend that workflow through application and follow-up.

- **Capture job postings faster.** Import a posting from a URL or a browser extension, retain the original URL, and let users review the title, company, description, and deadline before saving. [Huntr browser extension](https://help.huntr.co/en/articles/9859408-the-huntr-chrome-extension)
- **Track applications and follow-ups.** Add stages, deadlines, contacts, notes, and reminders. Record which draft or export was sent so the application record keeps its context. Consider board and list views and basic funnel reporting. [Huntr Job Tracker](https://help.huntr.co/en/collections/10297189-job-tracker)
- **Build application packets.** Keep a resume, cover letter, and follow-up draft together per job. Start with user-authored templates, reusable answers, and references to confirmed evidence. [Huntr Application Packets](https://help.huntr.co/en/articles/14367332-application-hub-and-packets) · [Europass cover letters](https://europass.europa.eu/en/europass-digital-tools)
- **Explore application form autofill.** Offer opt-in filling of reviewed profile fields and reusable answers, with the user reviewing the completed form before submission. [Huntr autofill](https://help.huntr.co/en/articles/9859408-the-huntr-chrome-extension)

## Configuration, Automation, and Distribution

- **Expose advanced rules in desktop.** Start with settings users need while reviewing evidence, such as skill-link requirements, duplicate skill checks, and per-heading limits. Reuse [library settings](architecture.md) and validation.
- **Extend automation where the CLI shows friction.** Add an MCP wrapper if the existing [JSON API](cli.md) proves awkward for agents. A separate application-workflow client could also use the CLI for library and resume actions.
- **Evaluate a stronger packer if measured cases warrant it.** Compare a HiGHS-based approach with the current greedy fitter using cases where page fill or evidence selection repeatedly falls short. Measure layout quality, latency, and handling of pinned evidence. [Current packer](packer.md)
- **Improve installation and release coverage.** Add code signing and evaluate store distribution. Exercise installer startup, native save and restore dialogs, and Microsoft Word rendering as part of desktop release checks.
