# Building a résumé

Choose the library name beside Ablebase to open or create a library, access Settings, back up, restore or review shared changes. With no library open, choose **Create library** or **Open library**. Opening a pre-0.3.0 library launches the side-by-side upgrade flow, leaving the original intact. An unsuccessful open leaves your current library available.

[Library entries](#edit-library-entries) · [Change history](#review-shared-changes) · [Portfolio](#preview-a-portfolio) · [New résumé](#start-a-draft) · [Editing](#what-happens-to-a-saved-draft) · [Downloads](#before-sharing)

## Browse the Library

Choose a type to filter the list, or select a section heading to collapse it. Press `/` to search titles, organizations, aliases, keywords, tags, linked skills and bullet text. **More filters** includes tag, exclusion and unlinked-entry filters. Search and counts include entries farther down the list. Scrolling loads more rows. You can also choose **Show more entries**. The sort menu changes only the view. Sorting by résumé preference uses previously saved sort values without changing future drafts.

Choose **New entry** or select an entry title to open its form. Select a bullet to edit its wording or **Add bullet** to create one under that entry. Follow a linked skill to see its connections. Use **Back to** to return to the previous entry and filters.

## Edit Library entries

Choose **New entry**. When you filter by an entry type, the form starts with that type. You can change it before filling in details. A profile is unique, so the Profile filter starts a new Experience entry. A saved entry keeps its type, and a saved bullet keeps its parent. **Start date** and **End date** describe a period of employment. Use **First used** on a skill for when you began using it and **Years of experience** for how long you used it. A single event uses a specific label such as **Issue date** or **Graduation date**.

Paste several lines into a new bullet to review them separately. **Save entry** saves the entry, bullets and connections together. If a link fails, correct it and retry in the same form. **Reset** discards pending edits.

### Connect evidence and skills

- **Skills** finds a skill by name or alias. Select the intended record if more than one matches. **Create** queues a new skill for the next save.
- **Related entries** searches existing evidence by title, organization, bullet text and other Library terms. On a skill this field is called **Used in**. Use the arrow keys and Enter to select a result. Escape clears the search. Typing alone leaves connections unchanged.
- Use the × beside a connection to remove it. Following a link in the Library browser takes you to the related entry.

### Control job matching

On a skill, open **Job matching**. These choices affect how Ablebase recognizes the skill in a posting.

| Control | Example |
| --- | --- |
| **Other names for this skill** | Add K8s to Kubernetes so either spelling can match. |
| **Require a nearby word** | For R, enter “statistics, statistical”. At least one of those words must occur within 40 characters of the match. Leave this blank to remove the restriction. |
| **Match exact case** | Match Go with a capital G. The same rule applies to other names you entered. |

**Tags** help organize entries and filter sections. **Job keywords** help with [matching and scoring](scoring.md#matching). In **Résumé preferences**, choose **Automatic**, **Prefer** or **Deprioritize** for general ranking. **Exclude from automatic drafts** keeps the entry out of automatic selection. Saved drafts keep their wording.

### Choose what goes public

| Content | Where it goes |
| --- | --- |
| **Private notes** | A reminder for you, such as “Verify the final count.” These stay in the Library and its private backups. |
| **Portfolio description** | An optional public introduction for the entry. It can appear in portfolio JSON when the entry is visible. |
| Bullets | Individual accomplishments you can choose for a résumé. Open the bullet’s options to change **Show this bullet in portfolio** independently of automatic selection. |
| **Add field** | A labeled link or text value starts in **Library only**. Choose **Résumé**, **Portfolio** or **Both** where available. New résumé text includes its label, for example “Team size: 6”. Use distinct link labels for each destination. |

New entries and bullets default to portfolio inclusion. Clear **Show this entry in portfolio** to hide the entire entry, including its description, fields and bullets. Turning it back on restores the individual choices. The portfolio JSON key `notes` contains the public description. Your private notes stay out of this export. You can keep a private note and a public description on the same entry.

Portfolio export skips custom types. The profile includes email and omits phone. Skill fields and extra profile text cannot be placed on résumés. Profile links can. Older structured fields stay in the Library. A legacy field marked hidden is private: it stays out of new résumés until you change **Show in**. Saving other entry details leaves that private field unchanged.

## Review shared changes

Choose **Change history** from the Library, the library name menu or Settings. The page shows up to 50 recent changes. Open **Details** for the stored ID and source. For a saved résumé edit, use **Undo** in that résumé.

1. Choose **Review revert** on an eligible change. Adding an entry has no previous value to restore.
2. Compare each current value with its proposed replacement, especially privacy settings. If the same fields changed again, review the newer values before choosing **Overwrite newer changes**.
3. Choose **Apply revert**. If the preview is stale, choose **Refresh preview** and check again.

Entry edits, bullet edits and deletions have separate records. Reverting one leaves saved drafts alone. An entry or bullet that already exists cannot be restored a second time.

**Reverting a library replacement also replaces saved résumés and their history.** Compare the current and restored drafts first. Ablebase saves a verified ZIP beside your library and shows its path after the revert.

## Preview a portfolio

Choose **Portfolio preview** in the Library or Settings. The preview covers the entire Library, even when search or filters are active. Review the profile, including email, public descriptions, bullets, fields and relationships. **What’s left out** explains omissions. **View JSON** shows the exact data, including identifiers.

Choose **Export JSON** to save a local file. If the public data or generation date changes, **Refresh preview** and review it again. To change visibility, close the preview and edit the Library entry. Use **Back up library** for a private ZIP.

## Manage saved résumés

Open **Résumés** to see the most recently edited drafts first. Press **/** to search by name. Choose **Name A–Z** or **Date created** to change the order. Ablebase remembers the search and order for each open library during the session.

Select a name to open the saved version. The editor shows its revision, **Build details** and **Export receipts**. To download directly from the list, open the row menu and choose **PDF** or **Word**.

The same menu offers **Rename**, **Duplicate** and **Delete**. Duplicating opens a copy with its own history and no prior acknowledgments. Confirming deletion removes the draft, its history and its receipts. Library entries and exported files stay intact.

## Start a draft

Choose **New résumé** beside **New entry** in the Library toolbar or open it from **Résumés**. Name your draft and choose how to start.

| Goal | Steps |
| --- | --- |
| General résumé | Choose **Build for me**, leave the posting empty and select **Start draft**. Eligible work experience comes before education. Empty suggested sections drop out. |
| Tailor to a posting | Under **Build for me**, paste the posting and choose **Review skills**. Check **Needs your call** and **Add skills from your library**. **Start draft** uses exactly the skills you checked, even if you cleared them all. Editing the posting requires another review. |
| Pick entries or start empty | Select **Choose entries myself**, then **Start draft**. Your contact details carry over. Use **Add from Library**, add an empty section or save a blank draft. |

### Choose style, sections and length

The style gallery changes appearance. To reuse more of the selected template, open **Start from a template**. Review its headings and page count. **Use this section order** copies the section definitions, including their rules. **Use this page target** applies the length separately.

Open **Customize sections** to add, remove, repeat or move sections. Expand a heading to rename it. **Order within section** controls how entries are sorted inside it. **Choose content manually** prevents automatic additions there.

Under **Selection rules**, open **Entry types** to choose what belongs in the section. Select **All custom types** or enter individual names in **Specific custom types**. Removing **Coursework** clears the minimum course number. Removing **Skills** clears the skill limits and linked-skill filter.

Use tags and limits to narrow the selection. An empty limit leaves the count open. Zero blocks automatic additions of that kind. A skill target reserves room for eligible skills. **Only skills linked to evidence** narrows the eligible pool. The [packing guide](packer.md) explains shortages.

Set a PDF page target or choose **Unlimited**. **Require PDF to fit** lets you review an overlong preview but blocks saving until it fits. The requirement carries over to PDF downloads. **Unlimited** turns it off.

### Review and save the first draft

Both paths open the same editor. **Unsaved draft** means the résumé exists only in this session. The outline lists sections in page order. On narrow windows switch between **Outline** and **Page preview**.

1. Expand a section to see its entries and bullets. Use **Add section** to insert a heading. Drag a handle or focus it and use the up and down arrow keys to reorder sections and entries.
2. **Add from Library** opens the picker for the whole résumé. Inside a section or entry, **Choose from Library** limits the choices to that destination. Selecting a bullet includes its parent when needed. Search and filter without losing choices.
3. Check the added and removed counts, choose **Preview changes** and review the pages. **Apply selection** returns to the outline. **Cancel** discards pending choices after confirmation. With no changes, **Done** closes the picker.
4. Use **Fit page** for a whole sheet or **Fit width** for larger text. Scroll inside the preview to read later pages. Zoom changes only the view.

**Undo** and **Redo** work before the first save. Applying several picker changes counts as one step. **Back to setup** lets you change the style or page target while keeping the selection. A return from setup starts a new undo history. Changing the starting method, posting, confirmed skills or section rules can require a new proposal. Review the replacement prompt before proceeding.

**Save draft** creates revision 1. Your expanded sections, page position and zoom carry over. Saved drafts gain **Download**, **Style**, **Layout** and Library comparison tools. Undo after saving applies to subsequent changes.

To write before you have saved, select a line on the page or in the outline, choose **Contact details**, or open **Create here** inside a section. Confirm **Save draft and edit** to save and open that item. Canceling the prompt leaves the proposal unsaved. Editing shared evidence always requires a separate confirmation.

## What happens to a saved draft

Select a line on the page or open the same occurrence in the outline. On a wide screen, a bullet or paragraph that fits on one page opens in place. **Edit in panel** gives you more room. Narrow screens and text split across pages use the panel. **Preview changes** renders the proposed résumé. Editing again clears that preview. **Discard** leaves the saved version intact.

Use **Create here** to write an entry or **Add bullet** under a role to add evidence. Choose **Just this résumé** to keep it local. You can paste several bullets on separate lines when creating an entry. **Contact details** lets you hide individual values and links without deleting them. Hidden contact values remain in the draft and backup.

**Add from Library** opens the full picker. **Choose from Library** narrows it to a section, entry or skill group. Searches preserve your choices. Preview the removals and page count before applying them. Unchecking a copy removes that occurrence and its children from the résumé. Other copies keep their wording. Use **Hidden items** to restore hidden content.

When at least two sections are visible, handles appear beside them in the outline. Choose **Add section** below the list to add another. Drag a handle or focus it and use the up and down arrow keys. You can also expand a section and use **More** to move it up or down. An item’s menu offers moving, duplicating, hiding and removing it. Review affected children before removing a parent. **Undo** and **Redo** apply to this résumé. Each operation advances its revision. The résumé actions menu contains **Build details**, duplication, template saving and deletion.

Under **Content suggestions**, **Suggest additions** looks for evidence that fits. **Suggest cuts** proposes removing automatic selections. Check the proposed items and rendered pages before applying either.

## Design and page size

Open **Style** to compare designs on your draft. **Apply style** keeps your content, section order, page target, paper size and display choices. **Cancel** restores the saved preview. A saved template's sections and target are available separately during creation.

Open **Layout** to change the target or **Require PDF to fit**. Expand **Paper, type and spacing** for US Letter or A4, design name, text sizes, margins, spacing, marker, alignment and heading styles. **Show GPA** and **Show project type** control display across the draft. **Preview changes** renders the result. **Save layout** keeps it. On narrow windows, switch between **Layout** and **Page preview** to inspect changes before saving.

For a fixed page target, choose **Fit to target**. Ablebase tries narrower margins, tighter spacing and then smaller body text. Review the page count and changed measurements before choosing **Apply fit**. Every entry and bullet stays in place. You can cancel or undo the adjustment. If it still needs more pages, increase the target or review suggested cuts.

A saved draft can grow beyond its target while you edit. When **Require PDF to fit** is on, choosing PDF from either download menu returns you to Layout if the draft is too long. Fit it, increase the target or turn off the requirement and save before downloading. Word remains available. Older drafts keep their original download behavior.

New drafts print recognized Library dates as “Aug 2026 – Present” and an unfinished degree as “Expected May 2027”. Other date text prints as written. A finished degree and a project print without a status. To show a project status, edit the item on the résumé, choose **Add field** and name it `status`. Library facts stay as you entered them, and drafts made before this change keep their wording.

Newly generated drafts copy GPA and project type from the library when supplied. Existing drafts keep their saved fields. If an older draft lacks a value, review the library difference before copying it in. Preview the page breaks after changing the design. Use **Suggest cuts** if you want to change which automatic items fit.

## App updates

Open **Settings** and find **App updates** to see the installed version. **Check for updates** shows the result, including any error, and brings back the update banner if a newer version is available. Installation is a separate action.

## Evidence and privacy

Choose **Add to Library** for new evidence or **Apply to Library** to change an existing source. You can also choose **Save to library** from a saved item's menu. Choose a Library type for a generic entry. To create independent evidence from a sourced item, choose **Save as new evidence** or **Save as new bullet**. An entry with sourced children cannot be reassigned this way. A new bullet needs a parent. Use its existing source, select a compatible Library entry or save its local parent with it. Review the fields, selected bullets, links and skills before confirming. New entries and bullets follow the Library default of inclusion in portfolio exports. New labeled links shared this way start with résumé visibility.

For a sourced bullet, **Save as alternative** adds another wording and uses it here. **Library wording** lets you switch versions. Select the primary wording before editing the original. Automatic drafts use the primary text.

For contacts, **Update profile** starts with no fields selected. Choose exactly which values or links to share. Other changes stay on the résumé. A paragraph can replace an existing profile summary only when you explicitly select that mapping.

A confirmed shared edit saves the résumé and Library together. Other drafts keep their copies. If the source changed, review the updated preview before retrying. **Back to edit** preserves your text. If another client changed the draft itself, copy pending wording before reloading. Résumé Undo leaves Library changes in place. Find Library revisions in [Change history](#review-shared-changes).

## Before sharing

Open **Compare with Library** to see warnings and differences separately. Choose **Use Library**, **Keep résumé** or removal where available. You can keep eligible values in a batch. Changed values reopen comparisons. **Check links** contacts external sites only on request. Resolve overflow, missing required skills and failing links directly. If a saved draft still contains private Library fields, review replaces or asks you to edit that wording and blocks PDF and Word export until the private text is gone. Opening a draft does not rewrite it. If the Library source is gone, check the saved wording yourself. Previously exported files stay on disk; replace any that still contain private fields. Save or discard pending edits before choosing **Download** and selecting **PDF** or **Word**. After exporting Word, choose **Open in default app** to inspect the saved DOCX in your word processor. The on-screen page breaks are for PDF. Word, LibreOffice and missing fonts can move them, so check the page count there before sharing. If you have since edited the DOCX, open it directly. Export receipts identify the saved revision, path and file hash.

For programmatic use, see [CLI and JSON API](cli.md) and the [automation walkthrough](bot-cli.md).
