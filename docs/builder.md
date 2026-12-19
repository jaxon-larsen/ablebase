# Building a résumé

Browse the template samples on the Library screen or open **Résumés** to see all templates and saved drafts. Selecting a template previews its section order and page target. A résumé draft is created when you build. Optionally paste a job description and confirm skills.

In a template-based résumé, click the name, section heading, summary, entry title, date or bullet in the preview to edit it. Entry fields are saved together for this draft. Bullet edits can also update the library if you select that option. Use **Preview changes** to compare the current and proposed output, **Apply all** to save or **Discard** to return to the saved draft. Use **Undo** to revert a saved draft change. The editor shows the effective order from CLI edits. Moving entries or bullets updates the order that both exporters use.

Use **Draft options** to change the institution, location, degree, minor, GPA, graduation or status just for this résumé. Blank optional values suppress them. Reset follows the library. Apply saves the form as one undoable change.

In the editor, expand a section to add library evidence, create an entry or place a bullet on its own. Use Design to change the look independently of the content. Changes to the design and section structure live in the draft. A saved preset supplies a copy, so deleting it leaves existing drafts intact.

## What happens to a saved draft

| Goal | Action |
| --- | --- |
| Measure the current PDF | Run `pack --selection <id>`. Review `overflow_pages` and `fill_ratio`. The PDF export reports `page_count`. |
| Add eligible evidence in remaining space | Use `--refill`. Retained entries count against the limits. |
| Rebuild automatic choices | Use `--fresh`. For a tailored draft confirm the skills again. Omit the starter to keep the current outline. |
| Start a different version | Use a new selection ID or `resume.duplicate`. |
| Undo a saved change | Use **Undo** or `history undo --selection <id>`. This leaves the shared library intact. |

## Command line

The first example creates an unlimited CV. The second uses the job from the [demo fixture](../fixtures/demo/seed.jsonl) and exports only after a successful build.

```sh
ablebase --db library.db resume build --starter academic --pages 0 --selection selection/cv
ablebase --db library.db resume build --job job/demo-data-engineer --accept-matches --starter technical --pages 1 --format pdf --fit-policy strict &&
  ablebase --db library.db render --selection selection/job/demo-data-engineer --no-trim --out output
```

Without a job the builder uses general ranking. Choose `professional` (default), `student`, `technical`, `career`, `executive`, `academic`, `comprehensive`, `functional`, `blank` or a saved starter ID. A new draft uses the starter's page target unless you set one explicitly. Zero means unlimited.

Switching jobs requires a new selection or an explicit fresh build with the new job's confirmation. In Desktop use **Document options → Refresh automatic picks** after saving the section rules. A starter change that would overwrite manual placements is refused.

Strict fit requires a positive whole-page PDF target. If the technical example cannot fit on one page, the build fails without saving the proposed draft. Stop before export on failure. The default policy reports overflow while preserving content. Word paginates independently, so verify a DOCX in Word.

## JSON commands

Send one JSON request to `ablebase --db library.db json` per call. Read IDs from the response. Treat IDs as opaque.

```json
{"schema_version":2,"command":"resume.get","params":{"selection_id":"selection/cv"}}
```

| Command | Parameters and effect |
| --- | --- |
| `preset.list` | Built-in starters and styles plus user presets. |
| `resume.build` | `job_id` or `general`, `starter`, `page_target`, `selection_id`, `file_kind`, `fit_policy`. For jobs send `accept_matches` or `confirmed_skills`. |
| `resume.list` | List saved drafts. |
| `resume.get`, `review.get` | Supply `selection_id` or `id` to inspect the resolved outline, warnings, history state, `printed` IDs and build report. Hidden placements stay on the outline and are omitted from printed evidence without an unavailable-evidence warning. |
| `section.add`, `section.update`, `section.remove` | Send `selection_id` and a `section` object with a title or a `section_id` for removal. Updates replace the section. |
| `entry.list` | List available records and their bullets. |
| `entry.create`, `entry.update` | Write `preset`, `data`, optional `fields` and `description`. Updates require `id`. For creation, adding `selection_id` and `section_id` places the new entry atomically. |
| `bullet.create` | Supply `entity_id` and `text`. For a draft also supply selection, section and placement IDs. |
| `placement.add`, `placement.remove` | Use `selection_id`, `section_id`, `source` and optional `bullets`. Remove by `placement_id`. |
| `resume.update` | Supply `selection_id` and a replacement `outline`, `page_target`, `label` or a `text` map keyed by source ID. Clear a text override with an empty string. Use a `fields` map for individual values such as `experience/demo/start_date`. A blank field suppresses the value and `null` restores the library value. |
| `resume.refit` | Preview a list of removals for a draft. Pass `apply: true` to apply the proposal. Manual placements stay protected. |
| `resume.duplicate`, `history.undo`, `history.redo`, `history.exports` | Supply `selection_id`. Draft undo leaves shared evidence intact. Exports record the location and hash. The file remains under user control. |
| `preset.save`, `preset.delete` | Supply a name and kind with `style`, `outline` and `pages`, or entry `fields`. Delete by preset ID. |

## Placement and visibility

A normal include selects the available bullets for a new entry. Name individual bullets for a subset, or use `--title-only` for a template heading without bullets. Re-including an excluded entry restores its previous bullet selection.

A template needs one unambiguous destination. A refused include leaves the draft unchanged. If several sections match, inspect `candidate_section_ids` and supply a section to `placement.add`. Check `visible` and `visibility_reason` in the result. Placing a hidden entry leaves it hidden. Unhide it separately when it should print. See [editing a selection](cli.md#editing-a-selection).

## Evidence and privacy

Automatic filling reserves manually placed items, then visits sections by priority. The `functional` starter defaults its bullet section to `rank` order, selecting highest-ranked bullets across eligible entries while still respecting `per_entry`, `max_bullets`, and manual placements. An entry and its individual bullets each count once. You can manually repeat evidence. A project mentioning a technology does not consume a placement for that skill. Standalone bullets count against the receiving section and show parent information unless hidden. Excluding the parent removes its bullets from future output. Unconfirmed skills stay out of automatic placement even with zero matches. General skills require an explicit opt-in for tailored jobs.

Additional fields have independent labels and roles. Use `date` for sorting and `skills` for comma-separated library skill IDs. A renamed label keeps its meaning. Removing the field removes that contribution. Private fields can inform matching. Portfolio export uses the built-in public projection and the separate description. Custom types, extra fields and new notes stay out of the public payload.

## Before sharing

Check `selection.get` for the resolved blocks. Use [strict link validation](cli.md#validation-and-export) before exporting when links must work. Open the exported file and check page breaks. For library moves and upgrades, see [backup and migration](schema.md#backup-import-and-migration).
