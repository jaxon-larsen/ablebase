# Building a résumé

Browse the template samples on the Library screen or open **Résumés** to see all templates and saved drafts. Selecting a template previews its section order and page target. A résumé draft is created when you build. Optionally paste a job description and confirm skills.

In a template-based résumé, click the name, section heading, summary, entry title, date or bullet in the preview to edit it. Entry fields are saved together for this draft. Bullet edits can also update the library if you select that option. Use **Preview changes** to compare the current and proposed output, **Apply all** to save or **Discard** to return to the saved draft. Use **Undo** to revert a saved draft change. The editor shows the effective order from CLI edits. Moving entries or bullets updates the order that both exporters use.

Use **Draft options** to change the institution, location, degree, minor, GPA, graduation or status just for this résumé. Blank optional values suppress them. Reset follows the library. Apply saves the form as one undoable change.

In the editor, expand a section to add library evidence, create an entry or place a bullet on its own. Use Design to change the look independently of the content. Changes to the design and section structure live in the draft. A saved preset supplies a copy, so deleting it leaves existing drafts intact.

## Command line

```sh
ablebase --db library.db resume build --starter academic --pages 0 --selection selection/cv
ablebase --db library.db resume build --job job/demo-data-engineer --accept-matches --starter technical --pages 1 --format pdf --fit-policy strict
ablebase --db library.db render --selection selection/job/demo-data-engineer --no-trim --out output
```

Without a job the builder uses general ranking. Use `professional`, `student`, `technical`, `career`, `executive`, `academic`, `comprehensive`, `functional`, `blank` or a saved starter ID. Specify a unique selection ID to keep separate versions of a job. A named draft keeps its current choices. Supply `--refill` for additions or `--fresh` to rebuild automatic picks with the current sections and style. Omit the starter and repeat skill confirmation for a fresh tailored build. Switching jobs requires a new selection or an explicit fresh build. In Desktop use **Document options → Refresh automatic picks** after saving the section rules.

The technical example fails before committing a draft that exceeds one page. On failure, stop before exporting. The default policy preserves content and reports overflow. Zero means unlimited. Word paginates independently, so verify the final DOCX in Word.

Send one JSON request to `ablebase --db library.db json` per call. Read IDs from the response. Treat IDs as opaque.

```json
{"schema_version":2,"command":"resume.get","params":{"selection_id":"selection/cv"}}
```

| Command | Parameters and effect |
| --- | --- |
| `preset.list` | Built-in starters and styles plus user presets. |
| `resume.build` | `job_id` or `general`, `starter`, `page_target`, `selection_id`, `file_kind`, `fit_policy`. For jobs send `accept_matches` or `confirmed_skills`. |
| `resume.list`, `resume.get`, `review.get` | List drafts or inspect a selection by ID, including its outline, warnings and build report. |
| `section.add`, `section.update`, `section.remove` | Send `selection_id` and a `section` object with a title or a `section_id` for removal. Updates replace the section. |
| `entry.list`, `entry.create`, `entry.update` | Write `preset`, `data`, optional `fields` and `description`. Updates require `id`. For creation, adding `selection_id` and `section_id` places the new entry atomically. |
| `bullet.create` | Supply `entity_id` and `text`. For a draft also supply selection, section and placement IDs. |
| `placement.add`, `placement.remove` | Use `selection_id`, `section_id`, `source` and optional `bullets`. Remove by `placement_id`. |
| `resume.update` | Supply `selection_id` and a replacement `outline`, `page_target`, `label` or a `text` map keyed by source ID. Clear a text override with an empty string. Use a `fields` map for individual values such as `experience/demo/start_date`. A blank field suppresses the value and `null` restores the library value. |
| `resume.refit` | Preview a list of removals for a draft. Pass `apply: true` to apply the proposal. Manual placements stay protected. |
| `resume.duplicate`, `history.undo`, `history.redo`, `history.exports` | Supply `selection_id`. Draft undo leaves shared evidence intact. Exports record the location and hash. The file remains under user control. |
| `preset.save`, `preset.delete` | Supply a name and kind with `style`, `outline` and `pages`, or entry `fields`. Delete by preset ID. |

## Evidence and privacy

Automatic filling reserves manually placed items, then visits sections by priority. The `functional` starter defaults its bullet section to `rank` order, selecting highest-ranked bullets across eligible entries while still respecting `per_entry`, `max_bullets`, and manual placements. An entry and its individual bullets each count once. You can manually repeat evidence. A project mentioning a technology does not consume a placement for that skill. Standalone bullets count against the receiving section and show parent information unless hidden. Excluding the parent removes its bullets from future output. Unconfirmed skills stay out of automatic placement even with zero matches. General skills require an explicit opt-in for tailored jobs.

Additional fields have independent labels and roles. Use `date` for sorting and `skills` for comma-separated library skill IDs. A renamed label keeps its meaning. Removing the field removes that contribution. Private fields can inform matching. Portfolio export uses the built-in public projection and the separate description. Custom types, extra fields and new notes stay out of the public payload.

## Upgrade and verification

1. Run against a consistent copy of the library first. Opening an older library creates a sibling backup before migration. Keep that backup and the original CLI for rollback. Close writers before replacing any database file.
2. Compare saved documents, links, exclusions and overrides. A missing confirmation on a saved draft leaves its chosen skills intact. Rebuilding a tailored draft requires a new confirmation.
3. Compare the candidate portfolio JSON with the published snapshot, ignoring the generation timestamp. The portfolio manages its PDFs separately. The data sync only refreshes the public graph. On database migration existing public notes initialize the public description once.
4. Update CLI consumers to schema 2 together. Use strict PDF builds for automated applications, validate and check the final PDF. Compare relevant skills and bullets on representative jobs. Review losses for relevance before releasing a ranking change.
