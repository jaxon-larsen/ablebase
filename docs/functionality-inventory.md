# Ablebase functionality inventory

Baseline for the Desktop redesign at commit `a5f2fe8` (0.3.2, API 3, SQLite 10, ZIP 3). The tables describe that historical build, including issues subsequently fixed. Use the [current Desktop guide](builder.md) and [current CLI reference](cli.md) for today’s workflows. See the [design specification](workflow-proposal.md) for the target behavior and the [migration plan](migration-plan.md) for compatibility work and verification.

A **library** holds reusable facts. A **draft** owns its wording, selection and design. A **file** captures one exported revision. The same source can appear more than once in a draft. Editing one occurrence, changing what gets selected in the future and changing the shared fact are different operations.

## Scope and evidence

Reviewed all 15 Svelte files, the Desktop bridge and state helpers, the CLI, the Rust command and edit parsers, and the matching, fitting, storage and export paths. The command index below covers 48 API commands and all 18 operations inside `resume.edit`. Native dialogs, app updates and CLI self-update sit outside those counts. Developer build and release tasks are outside this product inventory.

The [verification notes](#verification-notes) distinguish behavior checked with fictional libraries from source inspection. The earlier Library studies are disposable comparisons. Their stars, list sorting menu, theme switch, sample identities and logos are not evidence of shipped features.

## Opening and moving through the app

| Task | Current Desktop behavior and boundaries |
| --- | --- |
| Start or switch libraries | The header shows the active filename, Open and New. Inspect a library before opening it. Use native dialogs to choose an existing database or create an empty one. With no open library, show a start screen. A failed switch keeps the active library available. |
| Find the right library | An explicit selection takes precedence, then `ABLEBASE_DB`, an existing remembered file and the app-data default. Desktop remembers successful explicit selections. CLI `--db` applies to that invocation. Each call captures its own path. |
| Convert an older database | Inspect schemas 5–9, preview the new destination and counts, change destination, retry, cancel or confirm. Report transferred, duplicate, unmatched and conflicting aliases, warnings and environment overrides. Copy validated evidence, bullets and links. Old drafts, postings, presets and history stay in the original. Already converted files can point to the upgraded copy. |
| Navigate | Library opens at the root. Résumés combines saved drafts and creation. Each saved draft has its own editor route. Settings manages library and machine preferences. The Library also links directly to creation. |
| Protect work | Busy operations disable affected controls. Tracked unsaved changes trigger discard prompts on navigation and library changes, plus a before-unload guard. Some immediate actions have their own confirmation. These checks do not cover every form mutation. Errors, notices, connection progress, upgrade state and update banners are separate states. |

Sources include the [shell](../apps/desktop/src/routes/+layout.svelte), [navigation guard](../apps/desktop/src/lib/changes.svelte.ts), [upgrade screen](../apps/desktop/src/lib/Upgrade.svelte), [bridge](../apps/desktop/src-tauri/src/lib.rs) and [path rules](architecture.md).

## Library

### What a person can store

Desktop gets nine built-in entry forms from Core. The table lists all 63 descriptor fields, plus the separate case checkbox and the custom form. Text in the final column describes ownership and use, not required-field validation.

| Kind | Fields offered by Desktop | Special behavior |
| --- | --- | --- |
| Profile | Full name, email, phone, location, GitHub, LinkedIn, website, headline, summary | One per library. Contact details and summary can feed generated drafts. No child bullets. |
| Experience | Title, organization, location, start, end, employment type, notes | Year-month dates or present for end. Generates a role. |
| Education | Institution, degree, minor, GPA, graduation, status, location, notes | GPA remains text. A draft can hide it. |
| Project | Name, type, status, date, URL, GitHub, notes | A draft can hide project type. |
| Skill | Name, category, résumé heading, kind, years, started, aliases, nearby context words, notes | Also Match exact case, evidence link count and linked records. No child bullets. |
| Award | Name, issuer, date, notes | Printable accomplishments can be child bullets. |
| Certification | Name, issuer, date, expiration, credential ID, URL, notes | Credential metadata and printable details are distinct. |
| Class | Course code, name, semester, institution, notes | Section rules can filter numbered courses. |
| Publication | Title, publication type, venue, date, URL, coauthors, notes | Coauthors are a list. A bibliographic citation editor is not present. |
| Custom | User-supplied type, title, additional fields | Fixed type after creation. Can have bullets. Can target a matching source name or the Other section. |
| Child bullet | Text, generation and portfolio exclusions | Separate identity below a saved parent. Desktop exposes its visibility flags on edit. A source bullet cannot be reassigned to a different parent. |

Sources include the [form descriptors](../crates/ablebase-core/src/form_schema.rs), [bullet eligibility](../crates/ablebase-core/src/entity.rs), [Library screen](../apps/desktop/src/routes/+page.svelte) and [evidence writes](../crates/ablebase-build/src/evidence.rs).

### Actions, relationships and destinations

| Task | Current behavior | Detail the prototypes missed |
| --- | --- | --- |
| Browse and find | Scroll the entry list, select a record, search by primary display value, organization, aliases, keywords and bullet text. Combine with one built-in type filter. Empty library and no matches have separate messages. | Display falls back through title, name, full name, institution and ID. A custom type has no dedicated filter option. Dates, links, tags and private notes are not general full-text search. |
| Maintain records | New entry, choose type, edit, save, reset, confirm deletion. The selected entry opens as a form. Creation and editing are separate from adding bullets. | The type is fixed on an existing record. A profile has a unique identity. Core exposes field detail hints that Desktop largely presents together. |
| Maintain bullets | On eligible saved records, add one, edit, cancel, save or delete with confirmation. Parent and bullet editing constrain one another. | The draft form also accepts multiple lines when creating a role or entry. That convenience is absent from the Library form. Alternative wording is handled through drafts. |
| Associate skills | Look up a skill, queue or remove names before save, or type a new name. A unique name or alias reuses the skill. An unmatched name creates one. Ambiguity needs an explicit ID via the API. Parent, new skills and links commit together. | Existing associations appear under Linked evidence. An empty list of newly entered skills does not clear them. Skills attach to the parent, not an individual bullet. |
| Connect records | Inspect links in both directions, choose another entry, link or unlink. Desktop creates a related link here. Inline skill associations use a skills relationship. | These are saved relationships, separate from URLs printed on a résumé. Changes here are immediate. |
| Set optional metadata | On non-profile records, edit keywords, tags, numeric sort order, public description, arbitrary label/value fields and two exclusion flags. Add or remove fields. | Keywords help matching. Tags drive section filters. The stored sort order affects both the [default list order](../crates/ablebase-core/src/builder.rs) and [general ranking](../crates/ablebase-core/src/scoring.rs). Additional field values can become printable details. |
| Control disclosure | Private notes stay separate from public descriptions. Generation and portfolio exclusions are separate on records and bullets. A hidden draft occurrence is a third choice. | A saved draft keeps copied content after exclusion or deletion. Review can flag the source. On older data with an absent portfolio flag the exporter falls back to generation exclusion. |
| Recover a change | Inspect recent shared changes and attempt a revert in Settings. Saved drafts retain their text. | This log is independent of draft undo. Some records lack a prior value or a supported reversal. |

**What is copied into a generated draft matters.** [Snapshot construction](../crates/ablebase-build/src/generate/snapshot.rs) takes the primary label, applicable organization, location, degree, GPA, project type, minor, graduation, issuer, course code, semester, venue and status, combined dates, additional printable details and supported web links. It also handles contact data, summary, grouped skills and selected bullet text. Do not assume every library field prints. For example, a publication's coauthor list and a certification's credential ID are not automatically copied as named placement fields.

## Creating and tailoring a résumé

| Task | Current behavior |
| --- | --- |
| Find a saved draft | Saved résumés lists names and revisions alongside the new résumé form. Open a draft, or see the empty state. Copy, rename and delete live in the editor. |
| Start manually | Name a draft, choose a starter and whole-page target, optionally revise sections, create an independent draft without library evidence. Blank starts with no sections. |
| Generate a general draft | Generate from library without a posting. Use eligible records, saved priorities, recency and evidence links. Skill experience and start dates also matter. Generation selects existing claims. |
| Tailor for a posting | Paste text, review matches, confirm checked skills and build. A change to the posting invalidates the previous review. Matching by itself saves no job or draft. Each build creates a separate draft with its own posting and choices. |
| Review skills | Inspect proposed matches and items needing a decision, matched term, reason, required/preferred/mentioned priority, absent supporting evidence, possible duplicates and unmatched terms. Clear all or toggle individually. Search additional skills by name, category or alias. Sort suggestions by name or general relevance. See manual additions separately. |
| Handle uncertainty | Matching uses name, alias, case and context. Zero confirmed skills is meaningful. Weak lexical fit falls back to general priorities while retaining confirmation constraints. Duplicate signals do not merge skills. Optional local reranking follows confirmation. There is no in-app writing model. |
| Select and fit | Automatic selection uses the first eligible section with capacity, relevance, coverage, redundancy and measured PDF space. A whole-page target of zero is unlimited. Strict fit requires a positive PDF target and fails without saving on overflow. A normal build can return warnings. |
| Review the result | Desktop opens the editor with build warnings. The API report also exposes scores, selected and trimmed evidence, missing required skills and PDF measurements when applicable. Reopening or exporting does not silently rebuild the draft. |

See [creation](../apps/desktop/src/routes/build/+page.svelte), [skill review](../apps/desktop/src/lib/components/SkillReview.svelte), [matching and ranking](scoring.md), [fitting](packer.md) and [generation](../crates/ablebase-build/src/generate.rs).

### Templates and sections

The [starter catalog](../crates/ablebase-core/src/builder.rs) couples section order, appearance and page target. Desktop offers both a dropdown and a horizontally scrolling [sample gallery](../apps/desktop/src/lib/components/TemplateGallery.svelte). Samples load on demand with fictional content and have loading, unavailable and blank states.

| Starter | Design | PDF target | Starting sections in order |
| --- | --- | --- | --- |
| Professional | Modern | 1 | Summary, Experience, Skills, Education |
| Student | Classic | 1 | Education, Projects, Experience, Activities, Skills |
| Technical | Compact | 1 | Skills, Experience, Projects, Education |
| Career change | Minimal | 2 | Summary, Achievements, Experience, Education |
| Executive | Editorial | 2 | Summary, Achievements, Experience, Education |
| Academic CV | Classic | Unlimited | Education, Research, Experience, Publications, Presentations, Grants, Teaching, Awards, Service |
| Comprehensive | Modern | Unlimited | Summary, Education, Skills, Experience, Projects, Publications, Coursework, Certifications, Awards, Other |
| Functional | Modern | 2 | Summary, Selected achievements, Skills, Experience, Education |
| Blank | Modern | Unlimited | None |

- **Structure.** The 19 section choices include the 18 distinct headings above and Custom section. Add, repeat, rename, hide, reorder and remove sections before building or in a draft. A heading and its sources are independent. A named section such as Research does not create a built-in Research entry form.
- **Eligibility.** Set source kinds, require all included tags, reject any excluded tag, optionally require supporting links for skills and set a course number floor. Unnumbered courses remain eligible. Hidden or manual-only sections skip automatic additions. Summary can use profile text, Selected achievements can use bullets across parents and Other can use custom entries.
- **Limits.** Set entry count, total bullets, bullets per entry, skill target, skills per heading and minimum course number as applicable. Unset and zero differ. A zero cap blocks that automatic addition. An eligible skill target reserves space subject to the cap. Order by default, name, relevance or date.
- **Reuse.** Save a named template from a draft. It carries design, page target and section definitions without the draft content or posting. Settings changes the default and deletes custom templates. Deleting the current custom default restores Professional. Existing drafts keep their copies.

See the [section form](../apps/desktop/src/lib/components/SectionForm.svelte) and [template storage](../crates/ablebase-core/src/template.rs).

## Editing, review and export

| Task | Current behavior |
| --- | --- |
| Navigate a draft | Open the saved revision, outline, page count, warnings, PDF preview and receipt history. Select a contact block, heading or rendered text region, or open an item in the outline, including hidden content. Wrapped lines and repeated wording map to occurrence IDs. |
| Write locally | Edit contact name, headline, email, phone, location and links. Add a role, generic entry, paragraph, standalone bullet, skill or skill group. Add bullet children under roles or entries and skill children under groups. New roles and entries accept one bullet per line. Edit existing fields, add printable fields and add or remove labeled URLs. |
| Preview and commit | An item edit can be previewed temporarily, saved to the draft or discarded. Further input invalidates the temporary preview. The saved revision is checked on mutations. On errors reload the saved version with a discard prompt for tracked edits. There is no automatic merge of concurrent edits. |
| Organize content | Move siblings up or down, show or hide, duplicate or remove individual occurrences. Inspect source IDs. Add or edit sections. Removing a populated section previews the result and requires explicit removal with its contents. |
| Choose evidence | Search candidates by title or text per section, see reasons including exclusion, no matching section, course floor, unlinked or unconfirmed skill. Apply the checked sources as a replacement selection. Automatic eligibility and manual choices differ. Retained sourced choices become manual. Clearing can remove sourced content. See the hidden-item risk below. |
| Choose wording | For a sourced bullet, switch between primary and saved alternatives. Automatic ranking uses primary wording. Editing one occurrence does not automatically change other copies. |
| Manage space | Refill proposes additions while retaining existing choices. Refit reconsiders automatic content after protecting manual choices. Both preview additions, removals and fit warnings before apply or cancel. Limits still matter without a page cap. Changing a limit alone does not perform either operation. |
| Change design | Rename draft or design, change page target, Letter/A4, GPA and project type visibility. Set body and name size, margins, heading gap, line spacing, bullet indent and marker, accent, serif, centered contact block, uppercase headings and rules. Current presets use a single column. |
| Compare versions | Warnings appear separately from library differences. Compare draft and source values, keep the résumé version, use the library value or remove a placement where offered. Acknowledge eligible issues individually or in a batch. Changed comparisons reopen. Older drafts without a contact baseline cannot detect all changes. |
| Resolve warnings | Check changed contact information, missing or excluded sources, unavailable library, overflow, omitted required skills and optional link failures. Some allow acknowledgment. Overflow, missing required skills and link failures need a correction or recheck. Link checks are explicit and can contact external sites. Warnings are not a universal export block. |
| Share back to the library | From an individual role, entry, skill or bullet, create new evidence or update a source. A sourced bullet can save an alternative. Choose supported fields, URL/GitHub links and applicable skill names. A new generic entry needs a kind and a new bullet needs a saved parent. Preview changes, including reuse, then confirm or cancel. A stale preview fails. Draft undo cannot reverse this shared write. |
| Manage copies and history | Undo or redo within one draft. Up to 100 undo snapshots are saved. Revisions advance even on undo. Duplicate under a new name with independent history and cleared acknowledgments. Inspect the saved posting and build notes when present. Confirm deletion of draft, history and receipts. |
| Export | Save pending work first. Choose PDF or editable Word and a destination. Both use the saved wording and shared reading order. PDF pagination is measured. Word may reflow. Desktop offers to open the just-exported Word file in the default application after verifying it. A changed file must be opened directly. |
| Identify the file | Inspect export receipts with path, revision and SHA-256. Files live outside the database. A receipt cannot reproduce the bytes by itself. Exporting does not submit an application. |

Sources include the [editor](../apps/desktop/src/lib/components/Editor.svelte), [page hit targets](../apps/desktop/src/lib/components/ProofPages.svelte), [item form](../apps/desktop/src/lib/components/ItemForm.svelte), [design fields](../apps/desktop/src/lib/components/DesignFields.svelte), [review controls](../apps/desktop/src/lib/components/Review.svelte), [review rules](../crates/ablebase-build/src/review.rs), [sharing](../apps/desktop/src/lib/components/Share.svelte), [shared writes](../crates/ablebase-build/src/evidence/save.rs) and [Word handoff](../apps/desktop/src-tauri/src/word.rs).

## Settings, recovery and maintenance

| Task | Current behavior and scope |
| --- | --- |
| Library preferences | The default template is per library. Reusable formatting and selection rules live in templates. Vocabulary and matching preferences live on evidence. |
| Back up | Write a private ZIP with evidence, relationships, alternatives, templates, default, drafts, histories and receipts. Exported documents remain separate. |
| Restore | Browse or enter a ZIP path, preview contents and skipped data, then confirm. Merge imports evidence while retaining current drafts and skipping archived résumés, templates and history. Replace first saves a verified backup and can restore full version 3 state. Legacy archives contribute evidence and omit old draft and settings state. |
| Inspect shared history | Settings requests the most recent 50 changes and shows action, target ID and time. Confirm a revert for a supported revision. A revert is itself recorded. Some deletion snapshots can restore alternatives. Reverting an entry change does not rewrite the wording of an existing independent draft. |
| Export a portfolio | Save a local JSON graph with profile, supported built-in collections, public descriptions, visible bullets and relationships. Profile can include email, location and links. Private notes are distinct from the public text written to the JSON `notes` field. This is neither a full backup nor a hosted site. |
| Manage ranking | Machine-level lexical ranking is the default. Inspect enabled state, overrides, readiness and cache path. Enable or disable Lightweight, explicitly prepare or repair the model, or confirm cache deletion. A missing or failed model leaves lexical results with a warning. |
| Maintain the app | Configured release builds check at startup. Check manually, see version, availability, progress, unavailable or error states, dismiss or download, install and restart. Desktop attempts to synchronize a compatible installed CLI during an update. The CLI can also check or install independently. |

See [Settings](../apps/desktop/src/routes/settings/+page.svelte), [shared history](../crates/ablebase-core/src/revision.rs), [backup semantics](schema.md), [portfolio writer](../crates/ablebase-core/src/site_export.rs) and [updater](../apps/desktop/src/lib/updater.svelte.ts).

## Automation coverage

The [dispatcher](../crates/ablebase-build/src/dispatch.rs) accepts these 48 commands. The [CLI](../crates/ablebase-cli/src/main.rs) supports flags, nested parameter objects or files and one API 3 JSON request per invocation. See [CLI syntax and exit codes](cli.md) and the [automation walkthrough](bot-cli.md).

| Area | Commands |
| --- | --- |
| Library files | `library.info`, `library.open`, `library.create`, `library.upgrade`, `library.backup`, `library.restore` |
| Preferences and recovery | `library.settings`, `library.revisions`, `library.revert` |
| Evidence | `entry.list`, `entry.get`, `entry.create`, `entry.update`, `entry.delete`, `entry.link`, `entry.unlink` |
| Templates | `template.list`, `template.get`, `template.sections`, `template.preview`, `template.save`, `template.delete` |
| Draft lifecycle | `resume.list`, `resume.get`, `resume.create`, `resume.duplicate`, `resume.delete` |
| Generation | `resume.match`, `resume.score`, `resume.build` |
| Selection and editing | `resume.evidence`, `resume.edit`, `resume.refill`, `resume.refit`, `resume.undo`, `resume.redo`, `resume.save_evidence` |
| Review and delivery | `resume.preview`, `resume.review`, `resume.acknowledge`, `resume.export`, `resume.exports` |
| Portfolio | `portfolio.export` |
| Local model | `embed.status`, `embed.enable`, `embed.disable`, `embed.preflight`, `embed.delete` |

[Edit batches](../crates/ablebase-build/src/manual.rs) check the expected revision, allow a dry run and commit atomically. The 18 operations are grouped by what they change.

| Target | Operations |
| --- | --- |
| Document | `rename`, `set_profile`, `set_style`, `set_page_target` |
| Sections | `add_section`, `update_section`, `move_section`, `remove_section` |
| Content | `add_placement`, `add_child`, `update_placement`, `move_placement`, `duplicate_placement`, `remove_placement` |
| Sources | `add_evidence`, `set_selection`, `select_variant`, `use_library` |

### Where the interfaces differ

- Desktop calls 44 commands through its components or native bridge. It reads lists and previews instead of making separate `entry.get`, `template.get` and `resume.get` calls. The fourth, `resume.score`, provides a meaningful standalone analysis capability with no dedicated Desktop action.
- The API can inspect bullets and alternatives directly, filter revisions by target or limit, identify ambiguous skills by ID, send explicit relationships, provide custom field roles and patch selected entry fields. Some metadata is carried through without a corresponding Desktop control.
- Automation can load a posting from text or a text/JSON file, accept all clear matches explicitly or send a chosen ID set, inspect full reports, build for Word without PDF fitting and request link checks during preview or export. Desktop pastes text, uses a checked list, builds against PDF and offers a separate Check links action.
- Desktop uses 17 edit operation names. It applies a section selection rather than calling `add_evidence` for a single source. The API can target a particular repeated parent, move across sections or compatible parents, and combine many edits in one transaction. Sourced bullets retain their original attribution. Refill and refit also accept a page-target override through the API.
- Per-section data can carry `manual_only` for automatic selection. Stored fields such as `priority`, `hide_source` and `arrangement` do not establish an end-user layout feature. Do not infer a control just because a field exists.
- Sharing is intentionally selective. The shared-write API can map education GPA and project type, but the Desktop share checklist omits those keys. Combined display dates and arbitrary printable labels do not have a general reverse mapping. The API can supply a library parent ID explicitly.
- Desktop handles file dialogs, the remembered path, verified Word opening and update banners. CLI `update` supports a check, a version choice and JSON output outside the 48-command dispatcher. The shared contract also provides structured errors, request IDs, revision conflicts and exit status.

## Verification notes

The baseline was cross-checked against the command and edit enums, Desktop callers and the local 0.3.2 CLI using disposable synthetic libraries. No personal library was used.

| Check | Result |
| --- | --- |
| Seed the demo and inspect catalogs | 14 entries and six links in the fixture. Nine forms, nine starters, five designs and 19 section choices. |
| Match, score, build and deliver | Four clear matches for the fixture posting. Scoring also accepted an explicitly empty confirmation. A tailored build previewed at one PDF page. PDF and DOCX exports produced two receipts. |
| Back up and restore | Wrote a ZIP and obtained previews for both merge and replace. Neither restore was applied. |
| Edit a sourced bullet, save an alternative, undo the draft | The edit produced a library difference. The primary text stayed intact and the alternative survived draft undo. |
| Update with no new skills | The existing link remained. Removing the relationship requires a separate unlink. |
| Change one of two roles from sort order 4 to 0, leaving the other at 1 | The edited role moved from second to first in both the returned Library list and general scores. |
| Export synthetic portfolio data | The public description and primary bullet were present. The private memo, alternative and a custom research entry were absent. |
| Hide a sourced bullet, then apply the picker’s unchanged IDs | The hidden occurrence disappeared from the draft. The original library bullet remained. The [picker and replacement logic](../crates/ablebase-build/src/adjust.rs) use different sets of IDs. |
| Attempt to revert a creation | The API returned `invalid_params` because there was no earlier value. Settings renders Revert for every listed revision. |

This is a capability audit, not a usability study or an end-to-end release test. Native dialogs, older-database conversion, applied restores, network checks, model downloads, updates, accessibility and rendered file fidelity were not exercised in this pass. Recommendations need validation with actual users.
