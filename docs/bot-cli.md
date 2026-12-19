# Editing a résumé from a bot

Use the [standalone CLI](../README.md#install-end-users) or a local debug build. Run `ablebase --version` and point every command at the same library with `--db`. If you use a CI artifact, verify its `COMMIT` against the source revision you intend to run.

The examples assume a saved selection named `selection/job/demo`. Substitute your selection ID throughout. For a new draft, follow [match, confirm and pack](cli.md#match-confirm-pack).

Send one schema 2 request at a time to `ablebase --db library.db json`. Read the response and stop on an error.

```json
{"schema_version":2,"command":"selection.get","params":{"id":"selection/job/demo"}}
```

Read `document_map` for the ordered blocks the PDF will use. Read `printed` for the entity, bullet and skill IDs that print. Original-format `included` lists can still name hidden evidence. Template drafts refresh `included` from visible placements after a visibility edit. Old position keys resolve automatically when the bullet still exists. Review `presentation.hidden` and `unresolved_bullets` if a previous edit is missing. Use `entry.list` to look up the current bullet ID before reapplying a stale edit. To remove a stale text override, send `resume.update` with the old key mapped to an empty string in `text`.

Copy the full ID from the response. Replace the synthetic ID below with a bullet on your draft. Preview the edit with `dry_run: true`, compare `before` and `after`, then send the request again without `dry_run` to save it.

```json
{"schema_version":2,"command":"resume.edit","params":{"selection_id":"selection/job/demo","scope":"once","dry_run":true,"field":"text","target":"experience/northwind:6231d25d-c1ed-4207-9506-b334532eff03","text":"Built a Python pipeline for daily event imports"}}
```

Check the updated text in `selection get`, validate the links, then export the saved edits directly. Stop on a nonzero exit status.

```sh
ablebase --db library.db selection get --id selection/job/demo || exit 1
ablebase --db library.db validate --selection selection/job/demo --check-links --strict || exit 1
ablebase --db library.db render --selection selection/job/demo --no-trim --out output/demo.pdf
```

Plain render stays offline and warns about unchecked links. Use `pack --selection <id>` to check fit, `--refill` to add evidence, and `--fresh` to regenerate automatic choices. Set `--max-projects` when a limit is needed. Preview changes with `selection patch --dry-run` or `edit --dry-run`. See the [CLI reference](cli.md) for history, field overrides and placement warnings.
