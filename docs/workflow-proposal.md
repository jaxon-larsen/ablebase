# Ablebase Desktop design specification

This specification records the 0.4 cutover and subsequent UI decisions. Use the [builder guide](builder.md) for the controls in the current checkout. The [simplification plan](desktop-simplification.md) separates remaining design work from implemented changes. The [0.3.2 inventory](functionality-inventory.md), [migration plan](migration-plan.md) and [principles](principles.md) explain the earlier constraints.

[Saving](#ownership-and-saving) · [Visual system](#visual-system-and-shell) · [Library](#library) · [Creation](#résumés-and-creation) · [Editor](#résumé-editor) · [Settings](#settings-recovery-and-maintenance)

## Decisions at a glance

| Disposition | Product decision |
| --- | --- |
| Keep | A local Library, independent saved résumés, general and tailored builds, manual composition, explicit skill confirmation, source attribution, reversible draft edits, offline PDF and Word, automation and recovery. |
| Change | The Library reads as a compact career history. Résumés opens on saved work. The rendered page is the primary editor. Appearance, section selection and page target are independent. |
| Simplify | One entry form, one field creator for links and text, three résumé preferences, one style chooser, two ways to start, one Library picker per context and one Download control per open résumé. |
| Remove from the everyday UI | The duplicate Details view, numeric priority input, duplicated link inputs, competing selection checkboxes, standalone “Write your own” form, duplicate download and template controls, item logos and redundant instructions. Keep the operations and stored values identified below. |
| Add | Inline creation **with optional Library saving**, explicit scope for edits, searchable selection with measured page impact, formatting suggestions, richer page layouts, and reliable recovery for existing hidden content. |
| Defer | Favorites until after the redesign. A future favorite would help retrieval only. Keep import experiments, application tracking, attachments and additional ranking models outside this release. No generated claims, automatic submissions or in-app writing model. |

**Inline creation supersedes the Library-only rule.** A person can type a new item directly into a résumé and leave it there. They can also save it to the Library. Both creation paths support this in the editor. Standalone content remains supported in the document model and CLI.

**Decision status.** The agreed direction covers the editorial design, simplified controls, optional sharing for new items, explicit scope for bullet edits, independent section selection, greater layout variety and deferred favorites. Detailed interaction labels, responsive behavior and recovery flows below are implementation recommendations where the studies did not settle them. The [shared contracts](migration-plan.md#shared-contracts-and-migration-decisions) describe proposed technical choices.

Use the Library study (`dogfood/prototypes/library/editorial/index.html`) and Résumés study (`dogfood/prototypes/resumes/index.html`) as visual references. Append `#editor` to the latter to open the populated editor. The final design differs from the studies on inline creation, removal, hidden content and layout variety. Their mock state, matching, page estimates, export code and demo copy stay out of production.

## Ownership and saving

A Library **source** is a reusable fact. A **placement** is one occurrence on one résumé, with its own ID and wording. It may reference a source. A **section** groups placements. A saved résumé also owns contact data, posting, confirmed skills, selection rules, layout and revision. A downloaded file represents one revision.

| User action | Result | Recovery |
| --- | --- | --- |
| Edit in Library | Changes reusable evidence for future use. Existing documents retain their copies. | Supported Library history revert. |
| Choose from Library | Copies selected facts with source identity into the chosen section or parent. | Before first save, change the selection or cancel. After saving, use draft Undo for subsequent edits. |
| Save draft or confirm Save draft and edit | Saves the reviewed proposal as a new document at revision 1. | Canceling the prompt for a selected line leaves the proposal unsaved. After saving, delete the draft from Résumés if it is no longer needed. |
| Create inline, **Just this résumé** | Saves an independent placement. Creates no Library record or link. | Draft Undo. It can be shared later. |
| Create inline, **Add to Library** | Shows the proposed new or reused records. Confirmation saves the placement and its source association. | Undo affects the résumé only. Shared changes have separate history. |
| Edit a sourced bullet, **Just this résumé** | Changes that occurrence. Other occurrences, documents and the Library keep their wording. | Draft Undo or compare and use the Library wording. |
| Edit a sourced bullet, **Apply to Library** | Preview original and replacement. Confirmation updates the selected occurrence and its shared source. Other copies retain their text. | Draft Undo leaves the Library update intact. |
| Remove from résumé | Removes only the selected placement and its children after the user sees the scope. | Undo restores exact text, children, order and attribution. Re-adding from the Library uses current source wording. |
| Download | Writes the saved revision and records a receipt. | Re-export from a draft. Keep the original file for exact bytes. |

Never silently save to the Library. A missing source is different from an intentionally local item. Preserve the reference and saved text, show the problem in review and allow local edits. Creating a replacement source requires an explicit action.

## Visual system and shell

Use direction B throughout, with a narrow, useful index and a continuous reading surface. The primary destinations are **Library** and **Résumés**. Keep the active library name visible. Its menu reaches Open, New, Settings, backup, restore and shared history. Place **New résumé** beside **New entry** in the Library toolbar. Keep **Change history** directly accessible from the Library, the library menu and Settings. In a draft, Résumés returns to the saved list. Keep previous query, scroll and selection scoped to that library.

### Visual reference

Use the study styles (`dogfood/prototypes/library/editorial/study.css`) as starting values. Implement semantic tokens in the app. Verify contrast independently in each theme, particularly input outlines, focus and muted text. Adjust failing values before release.

| Role | Light | Dark |
| --- | --- | --- |
| Canvas / raised surface | `#FCFAF5` / `#FFFEFA` | `#201F1C` / `#282723` |
| Main / secondary text | `#262520` / `#66645D` | `#F4EFE5` / `#C2BCAF` |
| Action text / primary fill | `#9C371D` / `#A03920` | `#F29B7F` / `#A64124` |
| Separator / selection | `#DED9CD` / `#F5EBE1` | `#46423A` / `#432E25` |
| Logo from bottom to top | Rust, gold, teal, navy | Coral, gold, teal, blue |

- Use the supplied [light](../apps/desktop/static/ablebase-light.svg) and [dark](../apps/desktop/static/ablebase-dark.svg) marks with the Ablebase wordmark. Color the A and bottom row together, then the third row, second row, and top row with its cap. No per-entry logos or uploads.
- Start with Georgia or a system serif for titles and reading, Segoe UI or system sans for controls and metadata. Use a 15px equivalent base, 1.45 line height, 1.3rem record headings and 1.67rem dialog headings. Allow scaling. Use one weight and marker treatment for bullets at a given level. The résumé has its own typography and stays on white paper in either theme.
- Center a roughly 1160px work area, with a 185–240px index on wide screens. Separate groups with spacing and fine rules. Keep search, filter, sort and the main action near the title. At narrow widths collapse the index into accessible controls, let toolbars wrap and offer a reading view while keeping an accurate page preview available.
- Reserve the filled accent for the main action in each context. Prefer short verbs and visible labels. Use icons sparingly, with names and consistent sizing. Avoid decorative arrows, em dashes, unexplained terminology, demo hints, repetitive helper text and generic “Advanced” groups. Explain consequences and ways to fix problems.
- Provide keyboard access, a visible unobscured focus ring, focus return, Escape to cancel, proper labels and error associations, and Up/Down alternatives to dragging. Announce changes to results, save state, page count and errors without moving focus unexpectedly. Respect reduced motion. Long titles, addresses and labels must wrap or disclose in full.

### Opening, navigation and failure

With no open file offer Open and New. With an empty library offer **New entry**, restore and access to manual résumé creation. A profile is optional. Inspect before switching, preserve the current library on failure and show the destination and scope before conversion. Keep the native file dialogs and [path precedence](architecture.md#active-db-resolution-order).

Every form tracks pending changes, including skills, links, filters that replace a form, selection and layout. Preserve edits through previews and recoverable errors. Before an action would discard them, offer save where valid, discard or stay. Cover route changes, switching libraries, reload and close using native guards where needed. Disable affected actions during work. Ignore late results for another library, revision or search. On a revision conflict retain the proposed text, explain what changed and offer reload with a discard decision. Never silently overwrite another writer.

## Library

### Find and edit evidence

- **Browse.** Group by type in a continuous list. Show title, organization, dates, bullets and linked skills. Compact skill rows expand to show connections. Type filters with counts include custom types. Label any jump links separately. Keep exclusions, unlinked entries and tags available as filters. Distinguish an empty library from zero results and offer Clear filters.
- **Search.** Preserve title, organization, alias, keyword and bullet search. Extend it to linked skills and tags. Reveal the relevant match even in a collapsed group. Sort beside search by type, name, date or résumé preference. Browsing never changes the data used to rank evidence.
- **Edit.** One visible Edit opens the typed form. Preserve save, cancel/reset and confirmed deletion. Clicking a bullet edits it directly. Put **Add bullet** immediately after the bullet list, before tags. Allow pasting multiple lines and reviewing them as separate bullets. Keep the saved parent fixed. Show what deletion affects, including links, children and wording alternatives. Saved drafts keep their snapshots.
- **Connect.** Show **Skills** and **Related entries** in the form. On skills, use **Used in** for supporting evidence. Search the Library index, including bullet text. Results wrap into separate rows. Support arrow keys, Enter and Escape. Only an explicit selection changes links. Keep skill creation separate from linking existing evidence.

### Fields and publication

Carry forward [every typed field](functionality-inventory.md#what-a-person-can-store), including the 63 descriptors, case flag, child bullets and custom values. Keep existing required-field validation and fixed entry types. Group less common controls by purpose.

| Entry | Specific handling |
| --- | --- |
| Profile | One per library. Contact, headline, summary and labeled links. No child bullets. |
| Experience | Role, employer, employment type, location, date range including Present and notes. |
| Education | Institution, degree, minor, GPA as supplied, graduation, status, location and notes. GPA visibility belongs to the draft. |
| Project | Name, type, status, date, links and notes. Project type visibility belongs to the draft. |
| Skill | Name, category, résumé heading, kind, experience, start, aliases, case, context words, notes and supporting evidence. No child bullets. |
| Award / Certification | Keep distinct forms for issuer, dates, expiry, credential ID, links and notes as applicable. Use bullets for printable accomplishments. |
| Class / Publication | Preserve course code, semester and institution, or publication type, venue, date, URL and coauthor list. Keep names and notes. |
| Custom / child bullet | Keep the custom type, title and fields. Bullets have independent identity, wording and visibility under an eligible parent. |

**Add field** offers **Link** (label and web address) or **Text** (label and value). Show GitHub, website, LinkedIn and existing URLs here once. Retain typed dates, credentials and other structured facts. Preserve visible labels, stable identity and legacy data even when labels repeat. New fields default to **Library only**. Offer résumé, portfolio or both where the output supports them. Validate addresses and identify unsupported destinations. Never publish private notes or infer consent from an empty setting.

New entries and bullets keep the existing portfolio default of inclusion. New fields still require a destination choice before publication. For new text fields selected for a résumé, print the label and value together, for example “Team size: 6”. Preserve the formatting of older text fields.

**Résumé preferences** separates automatic eligibility and general ranking from publication. **Automatic** means no preference. **Prefer** and **Deprioritize** keep entries eligible. Preserve existing numeric preferences until deliberately changed. **Preview résumé content** shows the printable subset. **Job matching** groups skill aliases, nearby words and case sensitivity. Use the [field mapping](scoring.md#skill-matching-controls) when reviewing labels.

**Show this entry in portfolio** controls the entry, description, fields and bullets. **Show this bullet in portfolio** applies to one bullet. Parent exclusion overrides child choices without erasing them. Keep **Private notes** and **Portfolio description** independent and preserve the [legacy defaults](schema.md#identity-and-visibility).

## Résumés and creation

### Saved work

Open on a searchable list, most recently edited first. Offer name and creation-date sorting. Keep revisions and build details available on demand. One **New résumé** action opens setup. A row opens the saved document. Its menu supports Download, Rename, Duplicate and Delete. A duplicate copies the snapshot with independent history and cleared acknowledgments. Deleting a draft requires confirmation covering history and receipts. Library facts and exported files survive. In the empty state show the same creation action.

### Two ways to start

Keep the name, style chooser, page target and **Require PDF to fit** in the same relative positions for both paths. Offer positive whole-page targets and Unlimited. Disable strict fit for Unlimited. Changing style never resets the page target, selections or ordering.

1. **Build for me.** Without a posting, propose a general draft. With a posting, paste text, review skills and then propose content. Derive sections from available evidence, confirmed skills, eligibility rules and available space. Put eligible experience before education. Open the editor with the proposed sections in reading order. Open the picker on request. If nothing qualifies, explain the cause where known and offer Library entry or manual composition.
2. **Choose entries myself.** **Start draft** opens the editor with available contact details. **Add from Library** opens the picker grouped by type. Create sections as items are chosen. Allow starting empty to add the first item inline, including from an empty library. Use the empty outline and section tools in this path. Keep one editor for both starting points.

In either path, preview selected entries and bullets, resulting sections, order and measured page count. Preserve choices through Back, style preview and retries. A change that would replace explicit choices requires review. Use **Fit page** or **Fit width** with a scrollable stack of full sheets. **Save draft** creates the named document. Selecting a line first offers **Save draft and edit**. On confirmation focus the selected occurrence. Carry expanded sections, the current page position and zoom across the first save. Before saving, Undo and Redo operate on in-memory edit groups. Start the saved document at revision 1. Cancellation, invalid input or strict build overflow creates no draft. Save a separate document for each build. Reopening, duplicating and downloading never rebuild.

### Matching and selection

- **Review skills.** Show proposed and uncertain matches, actual matching terms, reason, required/preferred/mentioned status, support gaps, possible duplicates and unmatched terms. Search by name, category or alias. Keep name/relevance sorting, manual additions, individual toggles and **Clear selection**. A possible duplicate remains distinct. Resolve ambiguity explicitly.
- **Confirm.** Review alone persists nothing. Editing the posting invalidates confirmation. Distinguish no posting, unreviewed posting and a deliberately empty confirmed set. Never expand confirmation in order to fill space. Keep lexical fallback and visible warnings if optional reranking fails. Preserve [ranking behavior](scoring.md) and [packing rules](packer.md).
- **Explain omissions.** Distinguish automatic exclusion, missing support, unconfirmed skill, section incompatibility, a limit and page fit when the engine knows the reason. Show corrective actions and the saved posting, build notes and warnings. Keep detailed scores and reports accessible to automation. Never infer why something was cut from absence alone.

### Styles, sections and reusable templates

| Choice | Owns | Must leave untouched |
| --- | --- | --- |
| Style and page layout | Typography, colors, hierarchy, spacing and spatial arrangement | Facts, selected bullets, wording, section identities and order, target and confirmation |
| Section rules | Headings, accepted sources, order, limits and automatic eligibility | Appearance, other sections and existing placements until an explicit action |
| Page target | The desired whole-page PDF budget or Unlimited | Text, appearance and selection |
| Saved template | A reusable design and optional section and target recommendations | Draft content, job posting, history and receipts |

Use one keyboard-accessible style gallery. Show fictional samples before there is content and the actual selection when previewing an edit. Handle loading, unavailable and blank states. Preserve the nine [existing starters and their definitions](functionality-inventory.md#templates-and-sections), five appearances, custom templates, IDs, library default and deletion fallback. In **Start from a template**, show the proposed headings and page count. **Use this section order** and **Use this page target** act independently. **Customize sections** exposes order, names and selection rules.

Allow adding, repeating, renaming, moving and removing sections. Preview populated removals and require confirmation. Separate headings from sources, including custom types, Other, profile summary and cross-parent achievements. Retain manual-only and hidden sections. Keep all 19 section choices, include-all and exclude-any tag rules, linked-only skills, course floor with unnumbered courses allowed, and automatic order by default, name, relevance or date. Keep caps for entries, bullets, bullets per entry and skills per heading, plus the skill target. An unset cap differs from zero. Changes to rules alone never trim an existing draft.

**Layout follow-up.** This release keeps all five single-column appearances. The aligned date column and two-column skills layout are [next steps](migration-plan.md#future-layouts). Validate saved reading order, page breaks, extraction, hit targets and editable Word structure before offering them.

## Résumé editor

### Work on the document

The header contains the résumé name, Undo, Redo, one **Download** menu and a secondary actions menu. Keep the outline narrow. Show handles whenever two or more sections are visible. Support dragging, arrow keys and the section’s **More** menu. Return focus to the moved section and announce its position. Place **Add section** below the list. Keep Style, Layout, the posting if present and **Compare with Library** in the outline. Put less frequent actions such as saving a template, review details and receipt history in context. Show page count and actionable warnings without covering the page.

| Select | What opens |
| --- | --- |
| Name or contact line | Name, headline, email, phone, location, labeled links, inclusion and display. Allow manual contact data. |
| Section heading | Heading, ordered included entries, move and remove actions, adding items and access to section rules. |
| Role or entry | Editable facts, dates, printable fields, links and ordered included bullets. Add, move, duplicate or remove within the correct parent. |
| Bullet or paragraph | Inline wording with source context, saved alternatives where available, scope-specific actions and Cancel. Preserve surrounding lines and caret position. |
| Skill or group | Edit this occurrence, organize members or choose skills. Support standalone skills and named groups. |
| Outline | Jump to the occurrence, reorder by drag or keyboard and access the same controls when page interaction is unavailable. |

Wrapped lines and repeated wording target a specific placement. Preserve editing previews and discard. Further changes invalidate stale previews. Keep compatible cross-section moves and independent copies with fresh IDs. A sourced bullet never changes employer by dragging. Preserve up to 100 undo snapshots per draft. Undo and redo advance the revision. A new edit clears redo.

### One selection model

**Included lists show what is on the résumé.** The normal section and entry editors have no inclusion checkboxes. Use **Remove** on a row. After save and reopen the row is gone. A parent removal shows the affected children. Cancel preserves them. Never present removal as Library deletion.

**Choose from Library** is the only selection checklist for existing evidence. A top-level **Add from Library** action opens this same picker. Scope it to the current section, role or group when invoked there. Search and filtering only change visibility. Keep pending selections across queries. Mark included sources, identify repeats and let the user choose the specific copy to remove. Local-only content never appears as a Library choice. Preserve unrelated local, hidden and repeated content, wording, order and manual protection. Apply only the deliberate changes, preview removals and page impact, and support Cancel. An unchanged selection is a no-op.

Existing hidden content remains recoverable through a separate **Hidden items** view when present. Keep intentional section or display visibility controls separate from membership. An explicit Restore brings back the original occurrence. Never promote a hidden copy or discard it while applying unrelated choices. Use Undo to recover a removed occurrence.

### Create and edit inline

Use context-specific **Add entry**, **Add bullet** or **Add skill** beside the relevant content. Offer **Choose from Library** and **Create here**. Start writing without a trip to the Library. Preserve multiple bullet lines for new roles and entries. Support standalone bullets, paragraphs, skills and groups.

- For a new item offer **Just this résumé** and **Add to Library**. No preselected shared write. Keep the local path available without a complete profile or existing Library record. A local item remains editable, duplicable, printable and eligible for later sharing.
- For an existing sourced bullet require **Just this résumé** or **Apply to Library**. Show the source, old and proposed text before a shared write. Keep **Save as alternative** available within the shared flow. Using a saved variant on this résumé leaves primary wording intact. Automatic ranking uses primary text.
- To share a new generic entry, choose its Library kind. For a new bullet use its existing source parent, explicitly save the local parent too or choose an appropriate saved parent. Preview exactly which children, fields, URLs and skill links will be added, updated or reused. Resolve ambiguous skills and conflicts before writing. Never infer a parent from matching text.
- A heading or group organizes content. Share eligible members individually. A free paragraph, formatted date or unmapped display label has no automatic reverse mapping. Let the person choose an appropriate typed destination or keep it local. Support profile summary updates only with an explicit, validated profile mapping. Keep the local edit available if the Library is missing.
- If a preview becomes stale or a write fails, retain input and show what was saved. No silent fallback to a local save after choosing a shared update. Reconfirm changed values before retrying.

### Fit, review and download

| Action | Behavior |
| --- | --- |
| Layout | Preview actual pages. Keep design name, page target, Letter/A4, GPA and project type visibility, body and name size, face, margins, heading gap, line spacing, bullet indent and marker, accent, contact alignment, uppercase headings and rules. Cancel restores the prior layout. |
| Fit to target | Preview narrower margins, tighter spacing and then smaller type within supported bounds. Preserve every placement. If no readable combination fits, offer a larger target or explicit content review. |
| Suggest additions / Suggest cuts | Keep refill and refit distinct from formatting. Show before/after pages, actual additions or removals, warnings, Apply and Cancel. Protect retained choices during refill and manual choices during refit. Respect section limits even with unlimited pages. |
| Compare with Library | Show field-level differences and missing sources. Offer Keep résumé, Use Library or Remove where valid. Show IDs in details. Keep intentional differences out of the warning count. Support eligible acknowledgments individually or in a batch. Changed values reopen comparisons. |
| Review issues | Cover changed contacts, missing or excluded sources, unavailable Library, overflow, omitted required skills and failed links. Handle old drafts lacking a contact baseline honestly. Never dismiss overflow, missing required skills or link failures as acknowledged. Check links only on explicit request because it contacts external sites. |
| Download | Resolve pending edits first. Offer **PDF** and **Word** together with no redundant captions. Choose destination, export saved text offline, report a real error or a successful file location. Retain receipt path, revision and SHA-256 in details. Keep verified opening of the newly exported Word file. Word may place page breaks differently. |

**PDF requirement.** Remember the creation choice on the draft. An over-target protected PDF returns to Layout from either download menu. Allow editing and Word export. Older drafts and drafts with the requirement off retain their current export behavior.

## Settings, recovery and maintenance

- Keep default templates, save-from-draft, deletion confirmation and fallback per library. Theme and local ranking preferences are separate from résumé styling. Preserve explicit model enable, disable, readiness, override and cache path display, preparation, repair and confirmed managed-cache deletion. Lexical ranking works offline by default.
- Keep private ZIP backup, previewed merge and replacement, older-library conversion, recovery and a dedicated **Change history** page for the most recent 50 shared changes. Offer **Review revert** only for supported changes with a prior value. Show what will be restored. Reverting an entry or bullet leaves draft text alone. Reverting a whole-library replacement restores drafts and history too.
- Keep **Portfolio preview** and JSON export separate from backup and résumé download. Preview the exporter's actual supported public graph, descriptions, contacts, bullets and links. Explain omitted custom types and effective visibility. Private notes and alternate bullet wording stay out. No hosting or publishing.
- Keep version display, startup and manual update checks, unavailable/error/progress states, dismissal, download, install and restart. Preserve compatible CLI synchronization and independent CLI update options. Keep maintenance available without a working active library where supported.

## Decisions still requiring validation

The [migration plan](migration-plan.md) records the editor and PDF decisions. Test future layouts with synthetic fixtures and keep private reviews local. Treat silent loss, private data disclosure and unrequested shared writes as release failures.
