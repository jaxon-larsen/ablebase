# Library storage and interchange

A library is a SQLite file. Edit it through the [CLI and JSON API](cli.md). Direct SQL writes can leave identities, evidence links and draft history inconsistent.

## Schema 10 and upgrades

Ablebase creates SQLite schema 10 libraries, accepts [JSON API 3](cli.md#quick-start-api-3) and writes backup format 3 ZIPs. Desktop reports an older database and opens a one-click side-by-side upgrade confirmation while keeping Open and New available. The CLI inspects schemas 5–9 read-only (`library.info`) and copies validated evidence into a new file (`library.upgrade`) after reserving SQLite write exclusion and snapshotting committed WAL data, leaving the original untouched. Old drafts, postings, presets, settings and history stay in the original. Profile and placement links are stored as label-to-target maps. Export receipts identify the saved revision and hash the published bytes.

## Tables

The [new tables](../crates/ablebase-core/migrations/010_documents.sql) store templates, bullet variants, résumés, per-résumé history and export receipts. The library default template starts at `professional`. The [document store](../crates/ablebase-core/src/document.rs) assigns a fresh ID and revision 1. Updates check the expected revision, save up to 100 undo snapshots and clear redo in one transaction. Placements own their text and optional source IDs. Both clients read the same saved document. Schema 10 drops the obsolete selection, job, render and builder state tables in newly created files.

A generated document owns its posting, explicit confirmation, required skills and section limits. Matching and scoring never create a job. Saving a design copies the style, section definitions and whole-page target. Restoring a custom template validates these fields before committing the replacement.

The optional document flag `strict_fit` requires a positive PDF target. False is omitted, so existing drafts stay unrestricted. The flag follows the document through duplication, history and backup. Saving a template carries style, section rules and target without the draft's export requirement. Older readers that reject unknown fields need upgrading before opening a protected draft or its history.

The document may contain `hidden_contact`, an array of field keys and `links.<label>` keys omitted from rendered pages, PDF and Word. Missing or empty means show all. The values remain in saved snapshots and backups. This adds no SQLite columns. Older clients that reject unknown document fields may fail to open a draft or history snapshot containing this property. Keep Desktop and CLI on matching versions.

The optional `presentation` records how Library dates and statuses become draft wording. Absent or 0 keeps the original text and 1 formats it. Additions, refills and Library comparisons follow the draft's own value, so older drafts show no false differences. Older clients reject the field.

The optional `contact_baseline` captures the profile fields and links copied at generation. Earlier drafts without this baseline cannot identify later contact changes. Acknowledgments are scoped to a draft, placement, source, variant, reason, field and compared values. A duplicate starts with independent history and no acknowledgments. A library deletion snapshot includes the affected bullet variants and their original IDs. Reverting a deletion restores them with the parent evidence, including custom entries. Older snapshots without variant data cannot recover those alternatives.

[Undo and redo](../crates/ablebase-core/src/history.rs) move one saved document and label between stacks, advancing the revision even when the restored wording matches a prior revision. A draft undo after a shared save leaves the shared evidence and its library revision intact. Use `resume.exports` to inspect receipts for earlier revisions.

Full backups include the new tables, library revisions and default template ID. The [ZIP writer](../crates/ablebase-core/src/interchange.rs) checks the finished manifest before replacing the destination. Both export and import limit the uncompressed manifest to 64 MiB. The legacy ZIP reader imports evidence and skips old settings, jobs, selections and builder state. `library.restore` previews skipped state and aliases, requires `--preview-id` and `--confirm`, and saves a verified `before.zip` backup beside the destination before replacing it.

In Core, replacing a library from a full v3 archive activates the incoming revision log. The replacement snapshot keeps the destination log separately, including earlier replacements. Reverting restores the destination data and its original revision IDs together, then records the revert. Evidence-only replacements keep the live log in place. See the [replacement regression test](../crates/ablebase-core/src/interchange.rs) for two successive imports with overlapping IDs.

## Versions

SQLite schema 10, the API 3 request envelope and the ZIP 3 manifest have independent version checks. A successful `library.info` inspection of an older file does not activate it.

## Identity and visibility

Use the IDs returned by [entry commands](cli.md#library-evidence-in-api-3). Entries contain typed data, optional extra fields, tags and separate bullet records. Links connect entries. A bullet keeps its own identity across reordering. A résumé may place the same source several times with separate placement IDs. A receipt refers to a specific revision and does not contain the exported file.

The ordered field list supports legacy label/value records and [labeled links and text](cli.md#library-evidence-in-api-3). New fields store content separately from the legacy printable value. Their IDs distinguish repeated labels. An omitted destination keeps new content in the Library. A converted typed link may carry its old key in `origin`. Portfolio links use the profile links or entry web map. Public text uses an ordered `fields` list of label/value pairs. Only the designated content leaves the Library. Legacy `hidden: true` values remain stored and still contribute to scoring, but new résumé snapshots omit them. Saved drafts keep their copied details until review replaces or the user edits a detected private copy.

SQLite 10 and ZIP 3 already store the full JSON array. Use a matching Desktop and CLI pair for new fields. Older clients cannot render their destinations or restore archives containing these fields. Custom entries use the storage preset `custom` and keep their user-defined type inside the data.

`exclude` controls automatic generation. `exclude_from_portfolio` controls portfolio visibility for each entry and bullet. Older records without a portfolio flag fall back to `exclude`. A hidden parent suppresses its bullets and fields while retaining their individual settings. Hiding a placement changes that résumé alone.

The [Library form](builder.md#choose-what-goes-public) keeps private `data.notes` separate from the entry’s public `description`. In [portfolio JSON](../crates/ablebase-core/src/site_export.rs), an entry’s `notes` value comes from its public description. A private ZIP backup retains both values.

Preview zoom, the active sheet and the selected line are temporary Desktop state. The first confirmed assembly creates a résumé at revision 1. Canceling the first-save prompt leaves no draft or undo record.
