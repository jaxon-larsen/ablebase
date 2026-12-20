# Architecture and configuration

Desktop and the CLI use the same local library and [command dispatcher](../crates/ablebase-build/src/dispatch.rs). The [builder](builder.md) stores reusable evidence separately from each résumé's choices, layout and wording.

| Component | Responsibility |
| --- | --- |
| [Core](../crates/ablebase-core/src/) | [SQLite data and archives](schema.md), evidence identity, settings, presets, [matching and scoring](scoring.md), eligibility rules and validation. |
| [Build](../crates/ablebase-build/src/) | Resolve jobs, confirm skills, coordinate packing and PDF measurement, edit drafts, record history and dispatch JSON requests. |
| [Optimize](../crates/ablebase-optimize/src/lib.rs) | [Select eligible evidence](packer.md), estimate costs and use a page measurement provider to fit bounded PDF drafts. |
| [Render](../crates/ablebase-render/src/) | Resolve visible placements into a shared document, produce Typst PDF and SVG previews, and write editable DOCX. |
| [CLI](../crates/ablebase-cli/src/main.rs) | Expose [JSON and subcommands](cli.md), choose a library and report exit status. |
| [Desktop](../apps/desktop/) | Present the same operations in a SvelteKit UI through a Tauri bridge. |

The [release workflow](releases.md) distributes installers, signed Desktop updates and standalone CLI archives. `ablebase update` checks the CLI archive's SHA-256 before installing it, and Desktop updates also sync detected user-installed CLI binaries (canonicalizing symlink targets such as `~/.local/bin/ablebase` → `Ablebase/cli`).

```mermaid
flowchart TB
  Desktop[Tauri + SvelteKit UI]
  CLI[ablebase-cli]
  Build[ablebase-build]
  Core[ablebase-core]
  Opt[ablebase-optimize]
  Rend[ablebase-render]
  DB[(SQLite library.db)]

  Desktop --> Build
  Desktop --> Core
  Desktop --> Rend
  CLI --> Build
  CLI --> Core
  Build --> Core
  Build --> Opt
  Build --> Rend
  Core --> DB
  Opt --> Core
  Rend --> Core
```

## How a draft becomes a document

1. Choose a starter or use the original-format packer. Template drafts store a copy of the outline. Original-format drafts use the included evidence lists directly.
2. Optionally choose a job and [confirm skills](cli.md#match-confirm-pack). The matcher uses the library vocabulary. Optional local ranking applies to evidence after confirmation.
3. The optimizer uses `RuleContext` and the saved presentation to check eligibility and capacity. `TypstPageOracle` measures bounded PDF drafts. A strict build rolls back if it cannot fit.
4. The [editor](../crates/ablebase-build/src/editor.rs) updates draft choices, placements and overrides. A [dry run](../crates/ablebase-build/src/preview.rs) applies the same command to an in-memory SQLite copy and compares resolved blocks and PDF page counts. It writes no file or draft history.
5. Export preserves the saved choices. Both exporters use the resolved document. The PDF renderer removes internal editing links and keeps public links. Word determines DOCX pagination.

## Portfolio and application workflows

Desktop **Settings → Export library…** writes a local portfolio JSON file. `ablebase export-site --out <site-root>` writes the same graph to `src/data/ablebase.json`. The [exporter](../crates/ablebase-core/src/site_export.rs) uses stable identifiers and separate portfolio visibility flags. The consuming site owns publishing and deployment.

Companion tools own job discovery, application strategy, approvals, submission tracking and archives. They can use the [automation loop](cli.md#automation-loop) to select evidence, edit a draft and export files. Keep personal preferences in library data, presets or explicit options.

<a id="host-db-discovery"></a>
## Configuration and host discovery

Library preferences travel in `meta['library_settings']`. Host state (`state.json`) remembers the last active database and the [ranking tier](scoring.md#available-ranking-tiers). The default is `off`. Local model files stay on the host.

### Active DB Resolution Order

Desktop and CLI use the first applicable source.

1. Explicit override: `--db <path>` (CLI) or **Open…** / **New…** (Desktop)
2. `ABLEBASE_DB` environment variable
3. Host pointer `%LOCALAPPDATA%\ablebase\state.json` (`last_db_path`, used only when that database file still exists)
4. Platform app-data default (`%APPDATA%\ablebase\library.db` on Windows)

Opening or creating a library in Desktop updates `state.json`.

### Preference Precedence

More specific settings take precedence in this order, from lowest to highest.

1. **Neutral built-in defaults** (fresh databases without `library_settings`): flat `Skills` heading, slim `stop_terms`, empty `umbrella_clouds`
2. **Per-library `LibrarySettings`** inside `library.db` (`settings.get` / `settings.set` / `settings.preset` / Desktop **Settings**)
3. **Per-selection `presentation_json`** (draft layout chosen in Desktop or `resume.edit` scope `once`) + per-selection page target (Desktop or `--pages`)

### Library settings reference

| Group | Key | Type / Values | Neutral Default | Notes |
|---|---|---|---|---|
| `pack` | `page_target` | float (`0.5..=10.0`) | `1.0` | Library default. Builders can request zero for an unlimited draft. |
| `render` | `template` | `"default"` | `"default"` | Built-in calibrated Typst template |
| `render` | `paper_size` | `"us-letter"` \| `"a4"` | `"us-letter"` | Page dimensions |
| `render` | `density` | `"compact"` \| `"standard"` \| `"spacious"` | `"standard"` | Margin and spacing preset |
| `render` | `font_preset` | `"sans"` \| `"serif"` | `"sans"` | Built-in Typst font stack |
| `render` | `accent_color` | hex `#RRGGBB` | `"#0B57D0"` | Link highlight color |
| `presentation` | `section_order` | string[] | education → skills → experience → projects → publications → classes → certifications → awards | Section order |
| `presentation` | `section_titles` | map<section, string> | `{}` | Custom section heading overrides |
| `presentation` | `skill_headings` | string[] | `["Skills"]` (flat) | Allowed resume skill headings. `tech-starter` seeds `["Languages", "Libraries", "Tools", "Platforms", "Other"]` |
| `presentation` | `category_map` | map<category, heading> | `{}` | Maps `skill.category` → heading (else case-insensitive match, `"Other"` if configured, or the last heading) |
| `presentation` | `skill_heading_overrides` | map<skill_id, heading> | `{}` | Permanent per-skill heading overrides |
| `presentation` | `show_project_type` | bool | `false` | Show `project_type` under project title |
| `presentation` | `show_gpa` | bool | `true` | Show GPA on education entries (stored text; no auto `/ 4.0`) |
| `presentation` | `min_skills` / `max_skills` | usize / Option | `10` / `16` | Skills section pack/fit bounds. Pack **reserves** `min_skills` of budget and then **tops up** to it from the remaining eligible skills in score order (zero scores allowed; rule gates and budget still apply). If it still falls short, `PackOutput.warnings` / `BuildReport.warnings` carry a note. The maximum applies to bounded drafts. An unlimited outline removes this maximum, while per-heading limits still apply. |
| `scoring` | `aliases` | map<string, string> | `{}` | Canonical synonym map |
| `scoring` | `stop_terms` | string[] | slim neutral list (articles + HR boilerplate) | JD/vocab tokens ignored for match + missing reports. `tech-starter` adds role/domain stops (`data`, `software`, …) |
| `scoring` | `boilerplate_headings` | string[] | EEO, compensation, salary, perks, how to apply, who we are, why join, benefits | Short headings marking weight-0 boilerplate passages |
| `scoring` | `intro_headings` | string[] | `["responsibilities", "what you", "about"]` | Short headings resetting priority to `context` (weight 1) |
| `scoring` | `embed_weight_pct` / `sparse_blend_pct` | 0..=100 | `30` / `50` | Hybrid cross-encoder blend weight; sparse→general blend |
| `scoring` | `sparse_fade_pcts` | `[u8; 3]` | `[100, 60, 30]` | Sparse→general fade at 0 / 1 / 2 direct skill hits (non-increasing) |
| `scoring` | `lexical_fit_threshold` | 0..=40 | `1` | Min direct skill-name weight sum; below → general-mode ranking (`0` disables) |
| `scoring` | `common_missing_terms` | string[] | `[]` | Diagnostic watchlist for `missing_critical_terms` |
| `rules` | `require_evidence` | bool | `false` | Skills need library `entity_link` evidence (pack always gates) |
| `rules` | `max_skills_per_heading` | integer \| null | `null` | Cap skills per resolved heading. Applies in `pack`/`fit` **whenever set** (including `enforce_rules=false`, Comprehensive, and `page_target > 2`); `validate` always reports overflow |
| `rules` | `max_umbrella_skills` / `umbrella_clouds` | usize / string[] | `3` / `[]` (tech-starter: aws,azure,gcp) | Cap indirect cloud-family skills per family. Active whenever `umbrella_clouds` is non-empty (independent of heading caps and `enforce_rules`) |
| `rules` | `detect_duplicate_skills` | bool | `false` | Flag overlapping skills using `duplicate_skill_groups` + aliases |
| `rules` | `min_course_number` | integer \| null | `null` | Drop/flag non-pinned classes below course number |
| `rules` | `duplicate_skill_groups` | string[][] | `[]` | Editable groups of equivalent skill names |
| `rules` | `enforce_rules` | bool | `false` | Controls strict validation. Automatic selection still applies eligibility rules. |

See [settings commands](cli.md#library-settings-and-site-export) for write validation. A stored `rules.skill_link_mode` of `library` or `selection` migrates to `require_evidence: true` on load.

### Settings versions & migration

A new library starts with neutral defaults. The settings version is 2. When opening or importing older settings, the migration materializes any missing `presentation.skill_headings`, `scoring.stop_terms` and `rules.umbrella_clouds` using the previous technical defaults. Explicit values, including empty lists, survive the migration. The version upgrade is saved once.

`settings.get` never writes. Opening a library records `migration_warnings` for invalid stored values and uses safe runtime defaults until corrected. A newer settings version than the binary supports is rejected.

### Per-resume field overrides

`selection.presentation.fields` stores display overrides keyed by `{entity_id}/{field}`. In **Draft options** or `resume.edit` with `scope: "once"`, override education `institution`, `location`, `degree`, `minor`, `gpa`, `graduation` or `status`. Empty text suppresses an optional field. Institution is required. Graduation still uses date formatting and status controls the expected prefix. Use `clear_field_override` to follow the library again. See [draft editing](builder.md) for batch changes.

### Awards & certifications detail

Awards and certifications render library **bullets** that are in `included.bullets` as a list under the entry (PDF and Word). Library `notes` are private commentary and never print on a resume; add a bullet for any detail that should appear.

### Skill ID migration on open

Opening a library normalizes eligible mixed-case and non-ASCII skill IDs to lowercase ASCII slugs and updates references. Before a rename, a file-backed library gets a sibling `<database>.bak-id-migrate-<UTC timestamp>` snapshot. A suffix prevents overwriting existing copies.

If a snapshot fails, the IDs stay unchanged. A collision leaves the affected IDs in place and reports a warning. The CLI prints migration warnings to stderr. Desktop shows a banner. Resolve the conflicting names, then use `ablebase library repair` or **Check again and repair**. See [library repair](cli.md#library-settings-and-site-export).

### Desktop and API settings

- **Settings** covers layout, ranking, skill counts, rules, portfolio export, backups, restore and library revision history. [Backup scope](schema.md#backup-import-and-migration) differs between Desktop and the default JSON request.
- **Library** edits relationships through **Supporting evidence** and **Linked skills**.
- After each saved reload, the résumé page shows build warnings, omitted required skills and `validate` findings. **Review** shows the same rule findings, coverage against the draft's confirmed skills, and on-demand link checks. **Draft options** sets the draft name, density and education display fields.
- **JSON API** provides `settings.preset` for `neutral` and `tech-starter`. Use `settings.patch` for vocabulary, skill headings, aliases, stop terms, passage headings, watchlists, duplicate groups and sparse ranking weights. [Host ranking commands](cli.md#host-ml-ranking-tiers) manage model preparation.

## Development notes

Use the commands in [AGENTS.md](../AGENTS.md). Builds cache ONNX Runtime 1.24.4; set `ORT_DYLIB_PATH` to override the library path. Desktop `beforeBuildCommand` stages that runtime, then builds the frontend. On Windows, check free space before a Cargo build. Prefer one shared `target/` directory per test round.
