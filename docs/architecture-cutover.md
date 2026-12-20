# Ablebase architecture cutover

Start with an empty résumé or generate one from a local library. Edit it freely, save useful improvements back to the library and export the same content to PDF or Word. A saved résumé keeps its own wording when library facts change.

**Upgrade impact.** Convert evidence into a new database. Keep the original intact and preserve one working previous CLI with its runtime. The new library starts without old drafts, postings, confirmations, presets, configuration or histories. Existing scripts must adopt the new API and update explicit database paths.

[Scope](#in-scope) · [Architecture](#implementation-design) · [API](#cli-and-json-contract) · [Client migration](#client-migration) · [Upgrade](#upgrade-and-recovery) · [Implementation order](#implementation-order) · [Deletion checklist](#deletion-checklist) · [Release checks](#release-decision)

## In scope

- **Replace the separate rendering paths in one release.** Remove the superseded code and update its callers in the same change.
- **Fix essential reliability problems during the cutover.** Prioritize data safety, accurate documents and a dependable Desktop and CLI workflow. Use the [quality audit](quality-audit.md) to find failure cases and group them by cause.
- **Take small improvements as opportunities arise.** Include a fix when the same code is already changing, its behavior is clear and the same checks can verify it. A corrected field label or a missing validation message qualifies. A new ranking model, a new settings editor or a packing experiment needs separate justification.
- **Replace the CLI and JSON API together.** Ship one new versioned contract with no compatibility aliases or translation layer. Update Desktop, tests, demo data, documentation and automation examples in the same release.
- **Keep automation open to any caller.** People, scripts and agents use the same documented commands, inputs, validation and results. Never hardcode a caller’s identity, count, directory layout, file conventions or workflow in Ablebase. Client-specific adapters, logs and rollout checks belong with the client.

### First résumé

Offer three starting points in Desktop and automation. All lead to the same document editor.

| Start | User experience | Public operation |
| --- | --- | --- |
| Create a résumé | Pick a template, type contact details, add a role and bullets, and export without first populating the library. | `resume.create` followed by `resume.edit` |
| Build a library | Enter a role or project. Select an existing skill or create one inline. Save the evidence and links together. | `entry.create` or `entry.update` with skill references or new skills |
| Generate from the library | Choose a template and optionally review a posting. Preview, edit and export the selected evidence. | `resume.match` when tailored, then `resume.build` |

Let people move between these paths without retyping content. An empty library, a small skill set or an unavailable model must never prevent manual editing. Keep advanced controls out of the first required steps.

### Library and templates

- **Preserve library evidence.** Keep the profile, entries, bullets, links, identities, additional fields, public descriptions and library exclusions.
- **Store aliases on skills.** Keep skills and their links to evidence. Store alternate names such as “K8s” on the Kubernetes skill. Derive matching terms from library content and remove the separate library-wide alias dictionary.
- **Use one template format.** Each template combines section structure, visual style, page target and automatic selection preferences. Users can customize any draft and save its design as a new template. Keep application preferences such as library location and local ranking separate.
- **Use neutral defaults.** No universal skill count, technical vocabulary, course threshold, required evidence link or model download. Let users store and select unlinked skills. Show whether a skill has supporting evidence without inventing links.
- **Use whole pages.** Offer one, two, three, another whole number or unlimited. Keep fractional measurements internal.
- **Reset custom presets and library configuration.** Preserve custom evidence and its fields. The [settings policy](#settings-and-aliases) defines built-in template bounds and host preferences.

### Drafts and exports

- **Store the target posting in the draft.** A general résumé has no posting. A tailored résumé owns a copy of the job description. Duplicating a draft copies its posting. Remove the separate job library, its commands and the draft’s dependency on a job ID. Keep file and JSON input for automation.
- **Keep saved résumés independent.** Copy selected content into the draft and retain source IDs. Library edits, exclusions and deletions must never silently change the saved résumé.
- **Separate Warnings from Library differences.** Ordinary tailoring and later changes to source wording stay out of the warning count. Reserve warnings for issues requiring attention, such as missing evidence, changed contact details in the library, required skills omitted from the draft or an overflowing PDF.
- **Acknowledge reviewed differences individually or together.** “Keep résumé version” dismisses only that comparison for this draft. “Use library version” copies the current value into the draft. “Update library” requires a separate explicit action and leaves other saved résumés unchanged.
- **Warn and allow résumé export.** Missing or excluded evidence produces an advisory warning until acknowledged. PDF and Word retain the saved content. Export requires no acknowledgment and never removes or replaces content to satisfy a library rule.
- **Separate portfolio and résumé export.** Portfolio export writes filtered library data only. Remove résumé attachments from the [portfolio command](cli.md#library-settings-and-site-export). Use the résumé exporter separately for each PDF or Word file.

### What starts fresh

Convert the current evidence, including past employment and retired identities. Leave old drafts of both formats, target postings, confirmations, draft wording, pins, reports, export receipts, presets and histories in the original database. Exported files remain in place. New drafts and new revisions start fresh. This is a one-time exception to the [saved draft principle](principles.md).

Do not carry over old undo stacks or [whole-library reverts](../crates/ablebase-core/src/revision.rs#L422) that could recreate retired data. Retain the original and the recovery snapshot until their owner removes them.

## Implementation design

The scope above records the product decisions. The design and sequence below are proposed for approval. They replace the old workflow in one release. The steps are an order for building and testing the change, with no intermediate release or runtime switch.

### Ownership and dependencies

Keep the [existing crates](architecture.md#architecture-and-configuration), SQLite, Tauri, Svelte, Typst and Word writer. Use one Rust application API for Desktop and the CLI. The existing dependency direction already supports this.

| Owner | Responsibility | Boundary to enforce |
| --- | --- | --- |
| Desktop and CLI | Collect input, choose paths, present results. Keep native dialogs, model setup and updater integration in the host. | Both clients call the same typed operations. Remove [direct Desktop render and save paths](../apps/desktop/src-tauri/src/lib.rs#L103). |
| [Build](../crates/ablebase-build/src/) | Own requests, orchestration, transactions, editing, comparison, undo and export receipts. | One exhaustive command dispatcher. Each operation returns a typed result or error. |
| [Core](../crates/ablebase-core/src/) | Own domain types, SQLite access, validation, archives, matching and scoring. | Read reusable facts here. Keep document types independent of storage and UI. |
| [Optimize](../crates/ablebase-optimize/src/lib.rs) | Choose eligible evidence and fit candidates within a budget. | Receive candidates, choices and a measurement callback. Remove job lookup, draft identity and persistence from the optimizer. |
| [Render](../crates/ablebase-render/src/) | Resolve a saved draft into ordered content and measure or write that content. | No library lookups, model calls, live settings or database writes. Keep format-specific layout in the writers. |

**One example through the system.** A posting mentions “K8s”. The matcher proposes the existing Kubernetes skill. After confirmation, Build asks Optimize to select linked evidence. Build copies the chosen content and template into a new draft. Render measures that draft and produces the document used for preview and export.

| Later action | What reads the library | What the user sees |
| --- | --- | --- |
| Rename Kubernetes in the library | Review compares the saved skill with its source. | The résumé keeps “Kubernetes”. Both names appear under Library differences without raising the warning count. |
| Choose “Keep résumé version” | Build checks that the compared values are still current. | Only this difference disappears. The same choice survives reopening. |
| Delete the source | Review identifies the missing source. | A new warning appears. PDF and Word still contain “Kubernetes”. |
| Generate another résumé | Build reads current eligible evidence. | The deleted skill is unavailable. The first résumé stays intact. |

### Storage and document model

Use the [current schema](schema.md#tables) as the baseline. Proposed versions are SQLite 10, JSON API 3 and backup format 3. Version them independently. Keep relational library facts and save each editable résumé as one validated, versioned JSON document in SQLite. Typical edits and exports already work on a whole résumé.

| Stored data | Contents and rules |
| --- | --- |
| Library | Keep `entry`, `bullet`, `entity_link` and `identity_registry`. Preserve IDs, parentage, order, custom fields, tags, exclusions, notes, public descriptions and skill aliases. Keep deleted IDs retired. Store alternate wording under the same evidence identity. |
| Template | ID, name, revision and definition. Store section rules, order, headings, layout, font, margins, page budget and selection preferences. Built-ins and user templates share a type. |
| Résumé | Generated ID, label, revision, timestamps and a document payload. The payload owns the optional posting, reviewed skills, layout, ordered sections, placements and acknowledgments. |
| History | Keep bounded undo and redo snapshots for each résumé. Keep export receipts by résumé ID and revision. Library revisions remain separate. Undo never writes shared facts. |
| Settings | Store the active path and supported ranking tier on the host. Templates own selection and design. See [settings and aliases](#settings-and-aliases). |

**Copy only what a résumé needs.** Store printable profile fields, link targets, heading labels, entry fields, ordered bullets, selected skill names and the layout needed to reproduce them. Keep the private posting and confirmation metadata outside printable blocks. A reusable template copies design and rules only. Saving a template must strip postings, placements, contact details, warnings and draft wording.

**Give each placement its own ID.** A placement has a stable draft identity and an optional library source ID. A manually entered item can exist without a source and never produces a missing-source warning. Keep source IDs on individual grouped skills and bullets. Repeated placements may differ. Removing a library source cannot cascade into a saved document. Hide and unhide preserve order.

**Derive what prints.** Resolve the draft into an in-memory document with ordered blocks, parent associations, placement IDs and source IDs. Derive `printed`, the document map, link checks and required-skill omissions from those blocks. A build report describes the original selection and fit decisions only. Never store another editable inclusion list or use a report as current membership.

A visible role can have a heading without bullets. Hiding its parent hides all its children. Reject an invalid placement or an empty required heading before emitting its bullets. Standalone bullets must be explicitly placed. A broken draft returns a field-specific error and remains unchanged.

### Editing and reusing evidence

Every visible field is editable, including contact information, grouped skills, dates, links, custom fields and headings. Both clients expose the same actions.

| Action | Write behavior |
| --- | --- |
| Save | Change only the draft. Keep local wording and any source reference. |
| Save to library | For a draft-only item, preview the facts and links to create. On explicit confirmation, create the entry or bullet and attach its ID to this placement. |
| Update library | Compare the selected fields against the source. Apply only the confirmed patch if the source still matches the preview. Keep other drafts unchanged. They see a quiet difference for changed wording. |
| Save as new evidence | Offer a new fact or alternate wording for the same fact. A distinct accomplishment gets its own ID and explicit skill links. Alternate wording stays attached to the original evidence. |

**Keep alternatives simple.** Start with alternate bullet text. Store a stable variant ID, original bullet ID and wording. Variants inherit the original’s parent and skill links. Score the original once, use its primary text for automatic generation and let the editor choose a variant. Save the chosen text and variant ID in the draft. Compare it with that variant during review. Variants cannot add ranking weight, fill multiple automatic slots or appear as separate portfolio accomplishments.

**Inline skills.** In a library entry, selecting a skill creates a link on save. Creating a skill inline uses the same validation as the skill form. Offer existing names and aliases before creating duplicates. In a résumé, typing a skill stays local until the user explicitly saves it to the library. Preview the links to create and ask which existing skill to use when a name is ambiguous.

**Consistency.** Validate the expected draft revision and current source values before shared writes. Commit new records, links, library revision and any draft reference changes together. A failure leaves both sides unchanged. Draft undo affects only the document. Reversing a library edit uses library history.

### Building and fit

1. **Match without writing.** Accept a posting as text, a file or JSON. Omission means general. Reject a supplied blank posting. A changed posting invalidates its previous review. Tailored builds require explicit acceptance or confirmed skill IDs, including an empty set. Preserve confirmed and required IDs when low fit falls back to general ranking.
2. **Build a new draft.** Read eligible facts and the template together. Retain the existing ranking and packing algorithms. Replace the [job-based optimizer entry point](../crates/ablebase-optimize/src/lib.rs#L1056) with explicit inputs. Measure candidates through the existing `PageOracle` interface adapted to the same document resolver used for final output. Save only after successful validation and fitting. Return a fresh ID even for repeated builds of the same posting.
3. **Edit directly.** Apply typed edits in order to a draft copy. Preview returns differences, warnings and page counts with no writes. Apply uses the same function, checks the expected revision, then saves the draft and history in one transaction. Reject a stale revision or invalid operation without partial writes. Undo and redo advance the revision. Shared library edits remain explicit and separate.
4. **Keep changes deliberate.** Remeasure without changing content. Refill can add eligible evidence without replacing existing wording. Refit previews removals and protects manual choices. Apply only on request. Regenerate into a new draft using current evidence and fresh confirmation for tailored builds. Duplicating copies the saved content and posting under a new ID with independent history.
5. **Use one page policy.** Accept positive whole page counts and zero for unlimited. Accept equivalent numeric inputs such as `2` and `2.0`. Reject fractional, negative and nonfinite targets before saving. Apply the same parser to templates, builds, edits and refit. Strict fitting requires a positive PDF target. Keep continuous internal layout measurements and use the actual template margins. Word controls DOCX pagination. Export never trims saved content.

### Review, warnings and differences

Compare printable fields and link targets by source ID even before the first export. Replace the [whole-record comparison](../crates/ablebase-render/src/output.rs#L354). Ignore notes, tags and unrelated matching settings. Compare saved contact values with the source values captured when copied so a deliberate draft edit alone stays quiet. Review the saved confirmation without rematching.

| Review section | Examples | Behavior |
| --- | --- | --- |
| Warnings | Missing or excluded sources, later library contact changes, omitted required skill, PDF overflow, failed requested link check | Show the consequence and available actions. Derive the count from outstanding warnings only. |
| Library differences | Shorter bullet, alternate skill spelling, renamed role, updated source wording | Show both values in a separate, collapsible list. No warning badge for intentional edits. |
| Blocking errors | Unreadable draft, invalid structure, failed file write | Identify the problem. Never substitute default content or report a successful export. |

Return `warnings` and `differences` separately. Each comparison has an ID, code, placement, source, field, compared values and allowed actions. Show a missing or excluded source once rather than once per field. Offer keep or remove when the source is gone.

**Bulk acknowledgment.** `resume.acknowledge` takes `resume_id`, `expected_revision` and a nonempty `issue_ids` array from either section. Check every selected comparison again. Reject a stale batch without partial writes. Store each decision for that exact difference. A later change to the compared values or reason reopens it. Never dismiss unselected issues or hide objective checks such as page overflow.

**Export** keeps the saved content and returns outstanding warnings. A library lookup failure produces a diagnostic and does not erase draft content. Keep link checks opt-in and independent of other review results. Allow HTTP, HTTPS and mailto hyperlinks. Keep internal preview navigation separate.

### CLI and JSON contract

Define one Serde command enum with typed payloads in Build. CLI flags construct the same requests as JSON and Tauri. Keep the response envelope, request IDs and meaningful exit codes. Validate syntax, version, command and parameter shape before opening a writable database. Reject unknown fields. Return JSON errors on stdout even for invalid input, using a null request ID when unavailable.

| Command group | Operations | Contract |
| --- | --- | --- |
| `library` | `info`, `create`, `open`, `upgrade`, `backup`, `restore`, `settings`, `revisions`, `revert`, `repair` | Inspect, convert, select and protect a library. Keep host model status and preparation explicit. |
| `entry` | `list`, `get`, `create`, `update`, `delete`, `link`, `unlink` | One typed record API for skills, roles, bullets and other evidence. Patch only supplied fields. Inline skills and links can be saved with a parent. |
| `template` | `list`, `get`, `save`, `delete` | Built-in and custom templates use the same format. |
| `resume` | `create`, `match`, `score`, `build`, `list`, `get`, `duplicate`, `delete` | Create a manual draft or generate one. Matching and scoring are read-only. |
| `resume` | `evidence`, `edit`, `save_evidence`, `undo`, `redo`, `refill`, `refit` | Choose evidence, edit draft content, explicitly save to the library, manage history, add choices or fit a draft. |
| `resume` | `review`, `acknowledge`, `preview`, `export`, `exports` | Get warnings and differences, acknowledge comparisons, preview content, export and read receipts. |
| `portfolio` | `export` | Export filtered public data without private notes or résumé attachments. |

JSON uses `group.operation`. The CLI uses `ablebase group operation` with hyphens inside multiword names. Keep host maintenance such as self-update independent of opening a library.

**Skill fields.** `entry.create` and `entry.update` accept `kind: "skill"`, name, aliases, category, heading preference, keywords, case sensitivity and context terms. Templates control how headings appear. Use existing entry links in either direction. Do not add a second `skill.*` interface.

**Manual authoring.** `resume.create` accepts a template and label with no required library entries. `resume.edit` can add local entries, skills and bullets. `resume.save_evidence` accepts a placement, intended action (`create`, `update` or `alternative`), selected fields, links and expected revision. Preview before applying. Require explicit confirmation for a shared write and return the resulting source IDs and revision. Never turn an ordinary draft save into a library edit.

**Confirmation.** `resume.match` returns `matched`, `unresolved` and `unmatched_jd_terms`. Each skill proposal includes `skill_id`, name, matched term, priority and reason. Do not create jobs or drafts during matching. Apply the following rules to `resume.score` and `resume.build` before writing.

| Posting and input | Result |
| --- | --- |
| Posting omitted, no confirmation | General ranking. A supplied blank posting is invalid. |
| Posting present, neither confirmation method | Reject with `invalid_params`. Omission is not consent. |
| `accept_matches: true` or `--accept-matches` | Confirm only unambiguous matches. |
| `confirmed_skills: []` or `--skills=` | Explicitly confirm none. Preserve the empty set even during low-fit fallback. |
| `confirmed_skills: ["skills/kubernetes"]` or `--skills skills/kubernetes` | Confirm exactly the supplied valid IDs. Reject unknown IDs. |
| Both methods, a null list or confirmation without a posting | Reject with `invalid_params`. Do not merge the two methods. |

**Evidence picker.** `resume.evidence` reads a saved `resume_id` and returns candidates with eligibility and reasons, plus the selected source IDs. A draft with nothing selected returns `selected_ids: []`. Apply an explicit empty selection through `resume.edit` with a scoped `set_selection` operation and `source_ids: []`. Clear that scope only. Omitted edits leave it unchanged. A read never clears or refills a draft.

**Example request** for a tailored draft after reviewing matches, using synthetic IDs.

```json
{
  "schema_version": 3,
  "id": "build-1",
  "command": "resume.build",
  "params": {
    "template_id": "technical",
    "posting": { "text": "Required experience with K8s" },
    "confirmed_skills": ["skills/kubernetes"],
    "page_target": 1
  }
}
```

### Client migration

**Document identity.** Each successful build returns `resume_id`, `revision` and the build report. An export receipt identifies the exact résumé, revision, format and `sha256` of the exported file. Repeated builds of the same posting produce different IDs. Callers should store the returned ID rather than derive it from the posting or label.

**External records.** [Clients own their records and archives](architecture.md#portfolio-and-application-workflows). Show which IDs and receipts stay behind. Before switching a shared library, its owner must reconcile existing external references, preserve a private mapping and mark missing or ambiguous associations. A naming convention can suggest a match. It cannot establish which file was submitted. Ablebase never reads external logs, infers submissions or requires a client inventory.

**Command migration.** The Ablebase implementer owns the final table in the [CLI guide](cli.md#automation-loop), including flags, response fields and exit codes. Verify the published examples against the packaged CLI before release.

| Previous operation or capability | Proposed v3 replacement |
| --- | --- |
| `job.load`, `job.upsert`, `job.list`, `job.get` | Supply posting text, file or JSON directly. Read the saved posting with `resume.get`. |
| Skill forms, `entity.*`, `link.*` | `entry.*` with a typed kind, including `skill`, plus `entry.link` and `entry.unlink`. |
| `preset.*`, `settings.*` | `template.*` for layout and selection preferences, `library.settings` for remaining library defaults. |
| `match`, `job.match`, `score` | `resume.match` and `resume.score` with direct input. |
| `pack`, `resume.build` with a job or selection ID | `resume.build` returns a new ID. Use `resume.create` for manual entry. |
| `selection.get`, `selection.evidence`, `selection.patch`, `selection.apply_evidence` | `resume.get`, `resume.evidence` and typed `resume.edit` operations. |
| Draft overrides, shared edits, section and placement commands | `resume.edit` for the draft. `resume.save_evidence` for an explicit library write. |
| Remeasure, `--refill`, `resume.refit`, `--fresh` | `resume.preview`, `resume.refill`, `resume.refit`, or `resume.build` into a new draft. |
| `review.get`, `validate`, link checks | `resume.review` with optional link checks. `resume.acknowledge` records selected decisions. |
| `history.undo`, `history.redo`, `history.exports`, `render` | `resume.undo`, `resume.redo`, `resume.exports`, `resume.export`. |
| `site.export` with résumé attachments | `portfolio.export` and separate `resume.export` calls. |

### Settings and aliases

| Data | Conversion policy |
| --- | --- |
| [Host ranking tier](../crates/ablebase-core/src/config.rs#L48) and [downloaded models](../crates/ablebase-core/src/embed.rs#L161) | Keep the supported tier and cached files. Warn and fall back to lexical ranking when needed. Never download models during conversion. |
| Skill aliases, context flags, keywords and links | Preserve and derive matching vocabulary from these facts. |
| Global aliases | Transfer only unambiguous mappings to existing skills. Preview conflicts, duplicates and unmatched terms. Never create a skill from an alias. |
| Library weights, thresholds, headings and course rules | Show prior custom values and start with new defaults. Preserve the ranking algorithms. |
| Technical template | Retain a suggested minimum of 10 and an automatic maximum of 16 skills. Never pad the list or block saving. Manual additions remain possible. |
| Other built-ins | Professional is the neutral default. Professional, Student, Career Change, Executive, Academic, Comprehensive, Functional and Blank have no skill-count bounds. Custom templates can opt in. |
| Old fractional page targets | Old settings, presets and drafts stay behind, so their targets never enter the new file. List fractional values in the conversion report where readable. Reject fractional targets in new writes and current-format restores. Never silently round. |

### Upgrade and recovery

**Choose a new file.** For `library.db`, propose `library-v10.db` beside it. Show both absolute paths and allow a different unused destination. Never rename, overwrite, delete or migrate the original in place. Never reuse an existing destination implicitly. The new app opens the old file only for read-only inspection and conversion.

1. **Inspect and preview.** Validate requests before opening SQLite. Bypass the [current open-time migrations](../crates/ablebase-core/src/db.rs#L68) for older schemas. Reject unknown newer schemas. Report draft, posting, preset and revision counts, reset scope, settings changes and the alias report. Require explicit acceptance. If inputs change, repeat the preview.
2. **Keep one working reader.** Before [updater replacement](../apps/desktop/src/lib/updater.svelte.ts#L152) or CLI self-update, preserve the previous CLI and its required runtime files outside updater cleanup. Already installed updaters cannot acquire this behavior retroactively. For those installs and Desktop-only users, supply the verified prior platform bundle with the cutover release. Check its version and run it on a disposable snapshot copy before activation. Do not rely on a later download. If recovery cannot be verified, leave the old path active.
3. **Freeze the source.** Close other clients and pause writers. Obtain exclusive access that prevents old clients writing through activation. Never rely on an application-only lock that older versions ignore. Fail safely if writer exclusion cannot be established. Recheck the accepted preview under that protection. Use SQLite’s online backup facility on the source to capture committed data including the write-ahead log. Never copy only the live main file.
4. **Verify recovery.** Keep the verified SQLite snapshot, previous reader or its verified location, version manifest, checksums and recovery instructions in a private recovery directory. Never run the old CLI against the only snapshot. Leave the bundle until the owner removes it. For a readable archive of individual drafts, document how to run the previous CLI on a disposable copy before switching. Do not add a legacy renderer to the new app.
5. **Convert into staging.** Read only from the snapshot. Create the new schema in a unique temporary database beside the destination. Reuse evidence conversions for schemas 5–8 and direct evidence reads for 9. Skip the [obsolete draft decoding loop](../crates/ablebase-core/src/store.rs#L76). Preserve stable IDs and record mappings for former positional bullet IDs. Validate values, order, links, exclusions, identity retirement, aliases, counts, integrity and foreign keys. Malformed evidence stops conversion. Unreadable discarded draft JSON does not.
6. **Publish then activate.** Commit and close the staged database with all SQLite side files accounted for. Publish the complete database without replacing any existing file. Reopen and verify it before atomically replacing the [host’s active path](../crates/ablebase-core/src/config.rs#L127). Preserve unrelated host preferences. Hold writer exclusion until activation completes. Report both paths and any explicit path override that still selects the old file.
7. **Respect explicit paths.** Desktop and CLI using stored discovery follow the new pointer. `--db` and `ABLEBASE_DB` keep precedence. An explicit old path returns a read-only conversion notice with the new location when known. Never silently redirect a request or fall back to a different library. Owners must repoint external clients and stop writing to the old file.

| Interruption | Recovery behavior |
| --- | --- |
| Before publication | Keep the old pointer. Discard only verified temporary output. The source remains intact. |
| After publication, before pointer switch | Leave both files intact. Offer to finish activation after checking the source has not changed and verifying the destination. Otherwise require a fresh conversion to an unused path. |
| After pointer switch | Reopen the verified destination. Never rerun conversion or reset a new draft. If the pointer or destination is unreadable, surface the error and offer explicit recovery. |

**Rollback.** Stop clients, preserve the new file and any subsequent work, and use the retained previous CLI on a fresh copy of the recovery snapshot. The two libraries do not synchronize.

**Backups.** Import only evidence from ZIP v1 and v2 using the same identity and alias rules. Preview skipped data. Merge keeps current drafts. Replacement requires a verified destination backup. New full backups include templates, settings, evidence, alternatives, résumés, acknowledgments, receipts and new histories. Exported files remain separate. Bound decompressed reads, validate records, finish and verify a temporary archive beside the destination, then replace atomically.

## Implementation order

Ship one cutover with no compatibility layer. Test each change at its public boundary. Keep the workspace compiling where practical, document any blocked integration tests and restore them as their callers move. Require the full suite at step 6 and on the final candidate.

| Step | Work | Minimum checks before moving on |
| --- | --- | --- |
| 1. Protect files and define storage | Limit [updater cleanup](../crates/ablebase-core/src/self_update.rs#L398) to owned files. Protect exports and [backups](../crates/ablebase-core/src/interchange.rs). Settle schema 10, API 3, backup 3, draft and alternative identities, revisions, conversion mappings and read-only version guards now. Capture old synthetic fixtures. | Test directory containment, case collisions, interruption and an unrelated `.old` file. Round-trip a new draft and prove old requests cannot mutate the library. Check each supported old schema has a mapping. |
| 2. Prove one document | Start with an empty library. Create a manual draft, edit two roles, grouped skills and links, save and reopen. Replace [composition](../crates/ablebase-render/src/compose.rs), [document construction](../crates/ablebase-render/src/document.rs) and [output](../crates/ablebase-render/src/output.rs) with a single path. | Verify preview, printed IDs, attribution, PDF extraction and Word XML. Draft-only content needs no library lookup. Missing headings cannot orphan bullets. |
| 3. Connect generation | Adapt [matching](../crates/ablebase-core/src/matching.rs), [scoring](../crates/ablebase-core/src/scoring.rs), templates, selection and measurement. Keep the algorithms. Correct Unicode boundaries, short compounds, heading lengths and low-fit required IDs. | Test neutral and Technical defaults, general and tailored builds, empty confirmation, independent IDs, whole-page limits, strict failures, aliases and model fallback. Verify variants cannot inflate ranking or automatic selection. |
| 4. Finish editing and review | Replace [editor routing](../crates/ablebase-build/src/editor.rs) and [preview](../crates/ablebase-build/src/preview.rs). Add inline skills, explicit library writes, alternatives, undo and redo, comparisons, acknowledgment, refill and refit. | Preview writes nothing. Test atomic library changes, duplicate placements, stale edits and draft isolation. Run the review scenario below. |
| 5. Switch both clients | Use the [shared dispatcher](../crates/ablebase-build/src/dispatch.rs) from [CLI](../crates/ablebase-cli/src/main.rs), [Tauri](../apps/desktop/src-tauri/src/lib.rs) and [TypeScript](../apps/desktop/src/lib/api.ts). Update the demo, portfolio and automation tests. | Run all three starting paths through Desktop and CLI. Create and reuse evidence in each. Verify unsaved navigation, rapid switches, failed opens, changed postings and receipts. |
| 6. Convert old libraries | Implement the side-by-side conversion and recovery procedures above using [Core](../crates/ablebase-core/src/db.rs). Test the updater and manual install paths. | Run every conversion case below, the full suite and native smoke checks. Compare private matching results before switching any live library. |
| 7. Remove old interfaces and release | Complete the deletion checklist. Update [guides](README.md), release notes and [CI](../.github/workflows/ci.yml). Keep packaged artifact names and commit metadata. | Repeat full checks on the candidate. Verify documented commands against the packaged CLI and record the tested commit. |

### Required scenarios

**Review stress test.** Tailor 15 bullets. Expect 15 quiet differences and no new warnings. Acknowledge some, reopen, then acknowledge the remainder together. Update one library bullet and check that only its difference reappears. Delete a different source and verify a warning, with unchanged PDF and Word content. Include stale and cross-draft batches.

**Automation contract.** Rewrite [automation_loop.rs](../crates/ablebase-cli/tests/automation_loop.rs) for v3. Use a clean directory, synthetic postings and explicit paths. Run match, confirm, build, store the returned ID, reopen, edit, review, acknowledge, refill and export. Verify the receipt revision and hash against the file. Test general and manual drafts, including creating a skill inline, saving a new entry from the draft, editing the library and generating again.

### Upgrade and rollback test cases

Use synthetic fixtures in the normal suite. Exercise the retained platform binary in a release job.

- `convert_evidence_v5_through_v9` — Compare facts and links through the ID map for every supported source version. Verify alias preview, fractional values left behind, empty histories and an intact original with drafts and jobs.
- `obsolete_draft_corruption_is_isolated` — Unreadable old draft JSON does not block evidence. Invalid evidence, insufficient space, lock failure or a failed snapshot leaves the old path active.
- `conversion_switch_is_recoverable` — Include committed WAL data, an attempted concurrent write, changed source, destination collision and interruption at each publication boundary. Check pointer recovery, explicit overrides and a second open after saving a new draft.
- `recovery_opens_with_previous_cli` — Read a known draft with the isolated previous CLI on a disposable copy. Verify the protected snapshot remains intact. Simulate a missing reader, failed update and mixed client versions.
- `old_request_never_writes` — Reject malformed or old API requests before creating a database, opening one for writes or running updater cleanup. Prove the new app never migrates an old path in place.
- `backup_v3_round_trip` — Restore new drafts, templates, variants, acknowledgments, export receipts and both histories. Import old ZIP fixtures separately. Check that old draft state never reappears.
- **Private matching rehearsal.** On copies, compare the same representative postings before and after conversion with both neutral and Technical templates. Record proposed and confirmed skills, selected evidence, omitted requirements and skill counts. Explain changes from aliases, default bounds or reset rules. Investigate unexplained losses. Keep private material under ignored `dogfood/`.

## Deletion checklist

Accept references to old formats only in migration readers, historical fixtures, rejection tests and migration documentation.

- [ ] Remove the original renderer, restore-original switch, selection-to-outline conversion and alternate calculations of visible content. Keep one outline and one derived document.
- [ ] Remove the old `job`, `selection`, `render` and generic `builder_state` runtime paths after moving required data to their new owners. Remove hidden fallbacks for invalid persisted JSON.
- [ ] Delete job CRUD and queue ingestion, default job-derived IDs, public `pack`, `selection.*`, standalone `review.get`, and duplicate editor commands. Keep automatic packing as an internal capability.
- [ ] Remove separate skill CRUD, style, starter and entry preset management, the global alias dictionary and obsolete settings. Keep typed skill fields, built-in templates and custom evidence.
- [ ] Remove direct exporter calls from clients, repeated string-based request routing, whole-database copies for draft previews and the last-export evidence digest as a warning mechanism.
- [ ] Remove portfolio résumé attachment options, unsupported ranking tiers and obsolete examples. Replace tests asserting retired behavior with tests for the replacement guarantees.
- [ ] Keep examples, tests and CI independent of named consumers. Describe the packaged CLI by its purpose and platform. Run the documented workflow in a clean directory using only the packaged CLI, synthetic inputs and explicit paths.

## Release decision

Use the [quality audit](quality-audit.md) as evidence. Track fixes by failure and test. Closing every numbered observation is unnecessary.

| Risk and audit examples | Required verification |
| --- | --- |
| File damage and data loss (15, 47, 74, 81–83, 89) | Test interrupted writes, bounded imports, directory containment, case collisions, alternate streams and an unrelated `.old` file. |
| Incorrect evidence (13, 32, 73, 76–77, 84–87, 93, 102) | Malformed input must never become empty defaults or reassign a bullet. Verify the two-employer fixture, draft isolation and review after hide, deletion and exclusion. |
| Matching and page fit (1, 16–19, 22–23, 39–40, 95) | Verify confirmed constraints, fallback, whole-page and unlimited targets, strict failures and actual margins. Accept `2.0`, reject `1.5` consistently and skip legacy fractional settings with a report. Never silently refill on reopen. |
| Client and export consistency (28, 30, 34, 36, 51, 56, 62, 70–71, 79, 110–116) | Check unsaved input, rapid navigation, edited fields and links, passing and failing exports, useful warning messages and real skill links in the demo. Inspect PDF text and Word XML. Check visual reading order separately from extraction order. |

Run the [release checklist](releases.md) from the repository root. Check free space before Cargo builds, reuse one build per round and prefer matching CI CLI artifacts on SpaghettiSteed. Use synthetic fixtures and keep local output under ignored `dogfood/`. Run each command only after the prior check passes.

```powershell
Get-PSDrive C
npm --prefix apps/desktop ci
cargo clippy --locked --workspace --all-features --all-targets -- -D warnings
cargo test --locked --workspace --all-features
npm --prefix apps/desktop run test:release
npm --prefix apps/desktop run check
npm --prefix apps/desktop run build
Get-PSDrive C
cargo build --locked -p ablebase-desktop -p ablebase-cli
npm --prefix apps/desktop run smoke:windows
git diff --check
```

Follow the native smoke prerequisites. Run Linux PDF checks with Poppler. Locally record any extraction skipped because `pdftotext` is absent. Include [builder flow](../crates/ablebase-build/tests/builder_flow.rs), [automation](../crates/ablebase-cli/tests/automation_loop.rs), [export inspection](../crates/ablebase-cli/tests/export_inspection.rs) and [packing](../crates/ablebase-optimize/tests/pack_snapshots.rs) coverage.

**Release gate.** Ship when the full checks pass, the command migration table matches the packaged CLI and Desktop and automation agree. Verify the first résumé from an empty installation, inline skills, explicit library updates, independent drafts, quiet differences, recovery, both exports and a full restore. Test with synthetic fixtures in this repository. External clients own their rollout and must verify their own integrations before switching a shared library.

Leave speculative ranking, packing and design experiments for evidence from real applications.

