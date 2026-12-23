# Builder assessment and next steps

This is a design assessment and proposal. See the [builder guide](builder.md) for current controls.

## How far the cutover got

**Architecture largely meets the goal.** [Desktop and CLI](architecture.md) use the same dispatcher and draft operations. Generated and hand-written items live in one document. Changing one occurrence leaves the original evidence and other copies alone. The [resolver](../crates/ablebase-render/src/resolved.rs) supplies the same ordered content to preview, measurement, PDF and Word. The preview can target an occurrence by ID even if two bullets have identical wording. Template samples exercise the same renderer.

There is still coordination cost. A new section option like `linked_only` needs a Rust definition, edit handling, a TypeScript declaration and form wiring. [Editor.svelte](../apps/desktop/src/lib/components/Editor.svelte) still coordinates forms, revisions, review, preview and exports. Count the clients that have to know about a new option when judging future changes.

**The builder covers common paths and part of the flexibility goal.** The [nine starters](../crates/ablebase-core/src/builder.rs) include Blank and use five style presets. A user can pick a sample, set a page goal and start. They can reorder or repeat sections, mix manual and generated content, edit directly from a page and save a reusable template. Filters and limits stay collapsed. An optional link filter and advisory duplicate checks preserve manual control.

The presets all flow down one column. A starter couples a section order with a design. Applying just the appearance of another starter to a populated draft still requires adjusting individual controls. Advanced source kinds require typing internal names. Specialized records often share a generic entry form. Those limitations matter more than the number of starter names.

## What the example review tested

This comparison covers over 30 example contexts. It is a desk review of layouts and workflows. It does not establish usability with real applicants or verify that every example can be reproduced exactly.

| Example contexts | What the builder should make easy | Current fit |
| --- | --- | --- |
| [Berkeley student samples](https://www.career.berkeley.edu/prepare-for-success/resumes/sample-resumes/) including first year, campus work, leadership, projects, research, technical and master's applications | Lead with education or projects even with little paid work | Student provides a starting order. Empty sections do not print. |
| [Penn PhD and postdoc samples](https://careerservices.upenn.edu/phd-postdoc-sample-resumes/) covering consulting, social science, public health, higher education, life sciences and engineering | Reuse research selectively for industry and retain fuller academic lists | Separate drafts and Academic CV support both lengths. Structured citations and control of page boundaries need further testing. |
| [Education examples](https://resumegenius.com/resume-examples) including general, substitute, art, dance, elementary, ESL, math, preschool, special education and Islamic studies teaching | Put licenses, teaching placements and classroom outcomes where a reviewer expects them | Sections and bullets work. Credential details can require custom wording. |
| [Occupational examples](https://resumegenius.com/resume-examples) including babysitting, caregiving, electrical work, welding, customer service, software and civil engineering, policing, law and paralegal work | Prioritize certifications, tools, outcomes or experience for different jobs | Technical and Professional cover common orders. A one-page build needs to retain relevant skills alongside bullets. |

[Europass](https://europass.europa.eu/en/create-europass-cv) lets someone select profile information and a design. [Teal](https://help.tealhq.com/en/articles/14435726-how-to-tailor-your-resume-for-a-specific-job) supports selecting relevant evidence from a master résumé. These patterns support keeping library facts reusable while making each draft independent. [Reactive Resume](https://docs.rxresu.me/guides/arranging-the-layout) also exposes page and sidebar placement. That is a useful benchmark for advanced layout work.

## Recommended order

1. **Separate appearance from content.** Show the five existing designs as samples in the design editor. Preview one on the current draft, preserve section IDs, content, visibility and page target, then allow Save or Discard. Verify Undo and both exports. Keep the starter selection as the single choice needed to begin.
2. **Make advanced edits discoverable.** Use the shared section catalog for named source choices and retain a path for custom kinds. Move edit payload construction out of the editor into typed, independently tested functions. Check that a mixed manual and generated draft survives a section change and template round trip.
3. **Test the common tasks before adding layout controls.** Observe a first-time applicant, career changer and researcher choosing a design, correcting a bullet and exporting. Record whether they need advanced controls, lose content or misunderstand PDF versus Word page breaks. Repeat with keyboard navigation and a narrow window.
4. **Prototype a second layout only if a task needs it.** Start with a sidebar and a defined reading order. Require the same text, predictable PDF extraction, correct click targets, stable fitting and an understandable Word rendering before offering it as a preset.
