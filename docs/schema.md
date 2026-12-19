# Library storage and interchange

A library is a SQLite file. Edit it through the [CLI and JSON API](cli.md). Direct SQL writes can leave identities, evidence links and draft history inconsistent.

## Versions

The release number and these four formats are independent.

| Format | Version | Source |
| --- | --- | --- |
| SQLite | 9 | The `schema_version` key in `meta`. See [database initialization](../crates/ablebase-core/src/db.rs) and the [entry migration](../crates/ablebase-core/migrations/009_entries.sql). |
| JSON API | 2 | Send `schema_version: 2` in the [request envelope](cli.md#request-and-response). |
| Library ZIP | 2 | `format_version` in `ablebase-library.json`. See the [interchange code](../crates/ablebase-core/src/interchange.rs). |
| Library settings | 2 | `settings_version` in the stored settings. See [settings migration](architecture.md#settings-versions--migration). |

## Tables

| Table | Contents |
| --- | --- |
| `meta` | Key/value rows, including `schema_version` and optional `library_settings`. |
| `entry` | One record per ID, including the profile. `preset` identifies the record type. `data` contains its JSON object with a matching `id`, `fields` holds additional fields, and `portfolio_description` stores separate public text. |
| `bullet` | Stable `id`, parent `entity_id` and `entity_kind`, zero-based `position`, `text` and independent résumé and portfolio exclusions. A position is unique within a parent. |
| `entity_link` | One undirected relationship per pair. A skill or tool comes first when linked to another kind. Otherwise the smaller ID comes first. |
| `identity_registry` | Identity kind, retirement flag and optional migrated alias. Deleting an entry or bullet retires its identity. |
| `job` | Job text and metadata, including mode, company, title and source URL. |
| `selection` | A draft with job ID, label, page target, included evidence, score snapshot, presentation, confirmed skill IDs and timestamps. |
| `builder_state` | JSON values indexed by collection and key. Includes presets, reports, draft history and export records. |
| `render` | Render metadata per selection and format. Word determines final DOCX pagination. |
| `library_revision` | Change log for shared library operations. Use `revision.list` and `revision.revert` for library changes, and `history.undo` or `history.redo` for a draft. |

The API projects built-in types from `entry`. See the [typed models](../crates/ablebase-core/src/models.rs) for field names and the [builder types](../crates/ablebase-core/src/builder.rs) for sections, placements and custom fields.

## Identity and visibility

Read IDs from responses and keep them unchanged. `bullet.create` assigns a stable ID such as `experience/northwind:6231d25d-c1ed-4207-9506-b334532eff03`. Library position and print order can change independently. Use [selection commands](cli.md#editing-a-selection) to resolve position references and inspect missing bullets.

- `exclude` controls résumé eligibility. `exclude_from_portfolio` controls normal portfolio export. When an upsert omits the portfolio flag, existing records keep their setting and new records inherit `exclude`.
- Draft visibility belongs to the selection. A hidden parent suppresses its bullets. Hiding a source leaves its library record intact.
- Private notes stay out of résumé text. Review the separate public description and exported graph before sharing.

## Saved drafts

The JSON API exposes `included_json` as `included` and `presentation_json` as `presentation`. Original-format drafts use the included lists. Template drafts also store an `outline` with a style, ordered sections and placements. Each placement refers to a source and can select specific bullets. Manual placements are protected during automatic fitting.

`presentation` can contain density, format, ordering, skill headings, text, field overrides, hidden IDs, saved child selections and pins. This example shows a subset of the keys on one draft.

```json
{
  "file_kind": "pdf",
  "bullet_order": ["experience/northwind:6231d25d-c1ed-4207-9506-b334532eff03"],
  "text": {
    "experience/northwind:6231d25d-c1ed-4207-9506-b334532eff03": "Built an event pipeline"
  },
  "fields": {
    "education/cascade-bs/minor": ""
  }
}
```

Use `selection.get` for saved choices, `printed` IDs, and the resolved `document_map`. Use `resume.get` for the editable outline and history state. A saved skill confirmation of `[]` means the caller explicitly confirmed no skills. An absent confirmation carries no such decision.

## Backup, import and migration

- **Backup.** Desktop backups include jobs and selections. For the same scope over JSON, use `library.export` with `include_jobs: true`. By default the API exports profile, evidence, bullets, links, settings and presets without jobs or drafts. Archive extensions preserve identities, custom records, additional fields, public descriptions and the applicable builder state. Save exported documents separately.
- **Import.** `library.import` reads the manifest and applies changes in a transaction. `merge` upserts by ID and keeps existing settings by default. Use `include_settings` to control a merge. `replace` clears and repopulates the library. Back up the destination before replacing it. The importer migrates version 1 archives when restoring user data.
- **Database migration.** The [open path](../crates/ablebase-core/src/db.rs) enables foreign keys, sets a five-second busy timeout and requests WAL mode. Before migrating an on-disk schema 5–8 library to entries it creates a sibling `<database>.before-entries-<id>.db` snapshot. Keep that copy until you have checked saved drafts, links and portfolio visibility. See [skill ID repair](architecture.md#skill-id-migration-on-open) for separate ID snapshots.
- **Portfolio.** `site.export` creates a public projection. Use a library ZIP for restoration. See [portfolio and application workflows](architecture.md#portfolio-and-application-workflows).
