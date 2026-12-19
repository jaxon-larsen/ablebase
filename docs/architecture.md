# System Architecture & Configuration

The [builder](builder.md) stores an outline in each selection. The editor and CLI share `ablebase-build` commands. `ablebase-core` owns entries, presets and composition rules. `ablebase-render` resolves the visible placements into document blocks shared by PDF and Word.

Ablebase is a **local evidence library** and **tailored resume builder**:

- **Library (`ablebase-core`):** SQLite-backed evidence store (`profile`, `experience`, `education`, `project`, `skill`, `award`, `certification`, `class`, `publication`, `bullet`, `entity_link`), zip interchange (`library.export` / `library.import`), and public portfolio snapshot export (`site.export`).
- **Entity identity (`ablebase-core::entity`):** `EntityKind::from_id` / `id_matches`, `BulletRef` (parent of a stable bullet ID or a numeric position resolved by `Db::resolve_bullet_id` before editing), and `Entity` primary/scoring text — one seam for kind↔prefix ladders used by API, scoring, pack, and render.
- **Persistence:** `Db::record_render` owns the `render` table; `conn()` is crate-private. Job/selection lists live in `library.rs` with shared row mappers.
- **Rules (`RuleContext`):** One load from `LibrarySettings` + selection presentation drives pack gates, fit prune/fill, and `validate` / `require_ok` so the three paths agree.
- **Matching (`ablebase-core::matching`):** One word-boundary matcher; skill `aliases` / `case_sensitive` / `needs_context` flags; the `match` proposal and `resolve_confirmed_skills` that every build goes through ([scoring.md](scoring.md#matching)).
- **Scoring (`ablebase-core`):** Passage-weighted lexical keyword tiers + bounded secondary BM25 overlap over the confirmed skill set, with opt-in host-tiered ML cross-encoder reranking (**Lightweight**: `jina-reranker-v1-turbo-en-q`). Enabled ML ranking falls back to lexical + BM25 scoring with a visible warning if the local model cannot load. Settings own stop terms, boilerplate/intro headings, blend weights, and sparse blend ([scoring.md](scoring.md)).
- **Packer (`ablebase-optimize`):** Calibrated greedy page-budget selection (`pack_greedy`) plus closed-loop selection fitting (`pack_and_fit` / `fit_selection_with_oracle`) over an abstract `PageOracle` seam; eligibility gates always apply ([packer.md](packer.md)).
- **Render (`ablebase-render`):** Builds a format-neutral `ResumeDocument` once (`document`), then sinks to Typst PDF/SVG (`typst`) and OOXML DOCX (`docx`); `fit` provides `TypstPageOracle` page measurement and optional strict overflow checks (`--no-trim`), and `output` owns public render entry points. Word determines DOCX pagination. Does not invent content (e.g. GPA scale).
- **Automation (`ablebase-cli`):** JSON stdin/stdout API plus thin subcommand wrappers ([cli.md](cli.md)).
- **Desktop (`apps/desktop`):** Tauri 2 + SvelteKit shell calling the same engine, with signed self-updates via `tauri-plugin-updater` against `jaxon-larsen/ablebase-releases` (keeping user-installed standalone `ablebase` CLI versions aligned).
- **Distribution:** The [release workflow](#release-checklist) publishes installers with Tauri updater signatures, `latest.json`, CLI archives, and `SHA256SUMS.txt` at matching semver versions; `ablebase update` updates the standalone CLI with SHA-256 verification.
- **Seams:** Content → library vocabulary → job → ranking policy → eligibility rules → selection → presentation → render. Keep concerns on the right seam.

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

- **Build (`ablebase-build`):** Shared `build_resume` orchestration — job resolve/upsert, skill confirmation (`accept_matches` / `confirmed_skills`, see [cli.md](cli.md#match-confirm-pack)), and `pack_and_fit` bridged to `ablebase-render::TypstPageOracle` — used by Desktop and CLI. Also owns unified JSON protocol dispatch (`handle_request` / `dispatch`) for `pack`, `render`, `site.export`, plus core commands. Draft previews use the same dispatch on an in-memory SQLite snapshot. Both sides of the comparison use the resolved document map and PDF page measurement. Preview never writes to draft history or exports a file.
- **Protocol (`ablebase-core::command`):** Typed `Command` + params (`PackParams`, `RenderParams`, …). CLI JSON and Tauri `api` share one dispatch path.
- **Desktop seams:** `entity.kinds` form descriptors; `selection.evidence` / `selection.apply_evidence` (eligibility + pin coupling); `skill.set_heading` (used by `EntityForm`) and `settings.patch` (partial settings updates).

## Resume Data Flow

1. Choose a starter and a page target. Zero gives an unlimited CV.
2. Add an optional job description and confirm the skills to use.
3. Review the proposed outline. Change sections, sources, wording and design.
4. Preview the PDF and review proposed removals before applying a fit.
5. Export PDF or Word. Export preserves the draft. Strict PDF validation rejects overflow, and Word controls pagination.

## Skillsbase Cutover

Ablebase owns the local skills and evidence library, resume tailoring and editing, and local file export. The cutover carries forward the current evidence library and active work. Historical submissions, receipts, and archived PDFs stay in the legacy archive. LinkedIn updates and portfolio deployment remain external workflows.

- **Portfolio handoff.** **Settings → Export library…** saves a local portfolio JSON file. `ablebase export-site --out <site-root>` writes the same data to `src/data/ablebase.json` in the consumer checkout. Evidence records and bullets have independent controls for resume selection and portfolio visibility. The site builds its portfolio index and per-entity pages from the exported profile, entities, and relationships. Preserve the shape and stable entity identifiers that the site uses for links. The consumer owns the static site build, deployment, and the resume PDFs it publishes. [Ablebase exporter](../crates/ablebase-core/src/site_export.rs) · [Reference portfolio](https://jaxon-larsen.github.io/portfolio/)
- **Private application workflow.** A separate companion and its agents own job discovery, queue state, approvals, and submission tracking. They use Ablebase’s CLI and JSON API to read evidence, create or edit drafts, and render resume files. [Automation loop](cli.md#automation-loop)
- **Comprehensive resume.** General scoring uses library priorities and the chosen page target. The Comprehensive starter defaults to unlimited length. The draft uses the usual evidence editor and PDF or DOCX export.

<a id="host-db-discovery"></a>
## Configuration & Host Discovery

Library preferences travel inside the SQLite database (`meta['library_settings']`). Host state (`state.json`) remembers the last active database path and the host ML tier (`ml_tier`: `off` | `lightweight` implemented; `medium` | `heavy` reserved for Phase B in [scoring.md](scoring.md#ml-tiers--phase-b-roadmap), default `off`), so libraries stay portable without bundling local model choices.

### Active DB Resolution Order

Both Desktop and CLI resolve the active database in this order:

1. Explicit override: `--db <path>` (CLI) or **Open…** / **New…** (Desktop)
2. `ABLEBASE_DB` environment variable
3. Host pointer `%LOCALAPPDATA%\ablebase\state.json` (`last_db_path`, if the file exists)
4. Platform app-data default (`%APPDATA%\ablebase\library.db` on Windows)

Opening or creating a library in Desktop updates `state.json`.

### Preference Precedence

Settings resolve **later wins**:

1. **Neutral built-in defaults** (fresh databases without `library_settings`): flat `Skills` heading, slim `stop_terms`, empty `umbrella_clouds`
2. **Per-library `LibrarySettings`** inside `library.db` (`settings.get` / `settings.set` / `settings.preset` / Desktop **Settings**)
3. **Per-selection `presentation_json`** (draft layout chosen in Desktop or `resume.edit` scope `once`) + per-selection page target (Desktop or `--pages`)

### `LibrarySettings` Reference (`meta['library_settings']`)

| Group | Key | Type / Values | Neutral Default | Notes |
|---|---|---|---|---|
| `pack` | `page_target` | float (`0.5..=10.0`) | `1.0` | Soft target pages |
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
| `presentation` | `min_skills` / `max_skills` | usize / Option | `10` / `16` | Skills section pack/fit bounds. Pack **reserves** `min_skills` of budget and then **tops up** to it from the remaining eligible skills in score order (zero scores allowed; rule gates and budget still apply). If it still falls short, `PackOutput.warnings` / `BuildReport.warnings` carry a note. `max_skills` is ignored above 2 pages |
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
| `rules` | `enforce_rules` | bool | `false` | Strict validate / `require_ok` only (issues become errors). It no longer toggles any pack gate |

Removed keys: `scoring.downrank_soft_roles` / `downranked_tags` / `soft_markers` / `technical_jd_markers` / `boost_rules` (never applied), `scoring.embedding_model_path` (custom ONNX paths unsupported), and retired model/threshold keys (`scoring.embedding_model`, `scoring.embedding_checksum`, `scoring.semantic_only_floor_pct`, `scoring.semantic_only_ceiling_pct`) are ignored when stored settings load and rejected by `settings.set` / `settings.patch`. A stored `rules.skill_link_mode` of `library` or `selection` still migrates to `require_evidence: true` on load; the key itself is no longer serialized or accepted on write.

### Settings versions & migration

`settings_version` is `2` (`LIBRARY_SETTINGS_VERSION`). Version `1` libraries implicitly meant the tech defaults whenever `presentation.skill_headings`, `scoring.stop_terms`, or `rules.umbrella_clouds` were omitted from the stored JSON. When a library opens (and when an older backup `.zip` is imported), any stored settings with an older `settings_version`, or with one of those three keys missing, are migrated **before** the neutral defaults apply: the missing keys are materialized as the previous tech defaults (`Languages / Libraries / Tools / Platforms / Other`, the tech-starter stop terms, and `aws` / `azure` / `gcp`), `settings_version` is bumped to `2`, and the upgraded settings are written back once by the open-time migration (`settings.get` and other reads never write). Explicit values (including empty lists) are never overwritten, so existing libraries resolve the same headings, stops, and umbrella caps as before. Only brand-new libraries (no `library_settings` row) get the neutral defaults. Settings with a newer `settings_version` than the binary supports are rejected.

### Per-resume field overrides

`selection.presentation.fields` is a map keyed `{entity_id}/{field}`; renderers resolve the override before formatting and never touch the library row. Currently `education/<id>/graduation` is honored (the value still passes through the month/year and `Expected …` formatting; an empty string hides the date on that resume). Set it with `resume.edit` (`scope: "once"`, `field: "field_override"`, `target: "education/bs/graduation"`, `text: "Dec 2028"`) and clear it with `field: "clear_field_override"`.

### Awards & certifications detail

Awards and certifications render library **bullets** that are in `included.bullets` as a list under the entry (PDF and Word). Library `notes` are private commentary and never print on a resume; add a bullet for any detail that should appear.

### Skill-id migration on open

Opening a library rewrites legacy skill ids (mixed case or non-ASCII) to lowercase ASCII slugs and updates every reference. Before every run that renames anything, a file-backed library is snapshotted to `<db file>.bak-id-migrate-<UTC timestamp>` (for example `library.db.bak-id-migrate-20261203T181500Z`; a `-2`, `-3`, … suffix avoids clobbering). Older snapshots are kept. If the snapshot fails, no ids are renamed and a warning says why. A rename whose target id already exists, or two legacy ids that map to the same slug, is skipped rather than merged: the library still opens, the affected skills keep their legacy ids, and the reason is reported in `Db::migration_warnings()` (printed to stderr by the CLI and returned as `migration_warnings` by the desktop `library_info` command). Desktop shows these warnings in a banner above every page with a **Check again and repair** button. Rename or delete one of the colliding skills, then run `library.repair` (`ablebase library repair`, or the Desktop button) or reopen to finish the migration.

Settings are checked on the same open, but stored values are not rewritten: only the `settings_version` upgrade is saved. Invalid legacy values stay as written, the app uses safe defaults at runtime, and each one adds a `migration_warnings` entry ([cli.md](cli.md)).
`settings.preset` supports `"neutral"` and `"tech-starter"` through the JSON API. Desktop **Settings** exposes layout defaults (`paper_size`, `density`, `font_preset`, `accent_color`, `show_gpa`, `show_project_type`, `section_order`, `section_titles`), ranking & rule controls (host ML tier selector & single-location download control, blend/threshold/skill-count settings, and rule gates), portfolio JSON export, `.zip` backup/restore, and `library_revision` history/revert. The Library view edits `entity_link` relationships (**Supporting evidence** / **Linked skills**), and the Resume editor provides **Review** (rules validation, job coverage, and on-demand web link checks) and **Draft options** (draft name, per-draft `density`, and `education/<id>/graduation` overrides). Vocabulary, alias, and tuning fields (`skill_headings`, `category_map`, `aliases`, `stop_terms`, `boilerplate_headings`, `intro_headings`, `common_missing_terms`, `duplicate_skill_groups`, `sparse_fade_pcts`) stay in `library.db` + CLI/JSON. `embed.status` reads host ML tier readiness and `embed.preflight` prepares the Lightweight model. Desktop backups (`Back up library…`) include saved jobs, selections, and library settings (`library.export` defaults `include_jobs` to `false`).

## Release checklist

Run commands from the repository root. The [desktop release workflow](../.github/workflows/release-desktop.yml) runs in `jaxon-larsen/ablebase`. Installers, CLI archives and updater metadata live in [ablebase-releases](https://github.com/jaxon-larsen/ablebase-releases/releases). Publishing there makes the update available to users.

### Before tagging

- [ ] Pick an unused version. Run `node apps/desktop/scripts/version-check.mjs --set X.Y.Z` once. Run `cargo check -p ablebase-core` to refresh workspace entries in Cargo.lock if needed. Review the manifest and lockfile diff and run `node apps/desktop/scripts/version-check.mjs --tag vX.Y.Z`.
- [ ] Install frontend dependencies once with `npm --prefix apps/desktop ci`. Run `npm --prefix apps/desktop run test:release`, `npm --prefix apps/desktop run check` and `npm --prefix apps/desktop run build`. The release regression tests use a simulated GitHub client without secrets.
- [ ] Run `cargo clippy --locked --workspace --all-features --all-targets -- -D warnings` and then `cargo test --locked --workspace --all-features`. Record any skipped tests. Check `git diff --check` and review new files.
- [ ] Exercise the Windows builder as described below. Export a PDF and DOCX from demo evidence. Check the page target, edited dates, explicit line breaks and working public links. Internal `block:` links belong only in the interactive preview. Check DOCX pagination in Word separately.
- [ ] Confirm CI passed for the exact commit. Check the updater public key and the release repository token and signing secrets are configured. Keep secrets out of logs. With release approval, push an annotated `vX.Y.Z` tag on the tested commit. A tag push starts the workflow, so avoid a second manual dispatch.

**Reuse build results.** Check `Get-PSDrive C` before Cargo work on Windows. Use one checkout and target directory for each round, and run Cargo commands sequentially to avoid waiting on the same lock. Reuse passing checks for unchanged inputs. For CLI-only checks on SpaghettiSteed, prefer the matching CI artifact and verify its `COMMIT`. Build the debug binaries together once for the Windows smoke test. A frontend-only change needs no Rust rebuild.

### Windows desktop smoke test

Use Windows with WebView2, Node 22 and the Tauri build prerequisites. Stop any existing dev server on port 1420 first. After installing dependencies, run each command only after the previous one succeeds.

```powershell
Get-PSDrive C
cargo build --locked -p ablebase-desktop -p ablebase-cli
npm --prefix apps/desktop run smoke:windows
```

The [smoke test](../apps/desktop/scripts/smoke-windows.mjs) starts its own Vite server and debug desktop process. It seeds `fixtures/demo/seed.jsonl` under a fresh `dogfood/desktop-smoke-*` directory and checks the active database before editing. It exercises template selection, skill searches, Library overflow at two sizes, PDF title and date edits, multiline bullets, page overflow recovery, draft isolation, Apply, Discard, export availability and Undo. It closes its processes and removes the temporary profile on success. On failure, inspect the reported directory for the demo database and screenshot. Fix the cause before running the test again.

### Monitor and verify

- [ ] Find the tag run with `gh run list --workflow release-desktop.yml --branch vX.Y.Z`. Check its commit and monitor `gh run watch RUN_ID --exit-status`. A new release builds desktop and CLI packages on three platforms. A fresh run for an already public tag skips both matrices and verifies the live files.
- [ ] Run `node apps/desktop/scripts/release.mjs verify vX.Y.Z` with an authenticated GitHub CLI. This read-only check compares the manifest version, platform URLs and signatures against release assets, and the combined CLI checksums against individual checksum files and GitHub archive digests. It does not perform a cryptographic signature verification.
- [ ] Check `gh release view vX.Y.Z -R jaxon-larsen/ablebase-releases --json isDraft,url,assets` for all expected installers, archives and metadata. For a stable release, confirm `gh api repos/jaxon-larsen/ablebase-releases/releases/latest --jq .tag_name` reports the intended tag. Test a signed update from a previous version on a disposable installation.

### Troubleshoot before retrying

1. Find the failing job with `gh run view RUN_ID --json jobs`. Read `gh run view --job JOB_ID --log` and identify the exact operation, repository, tag and resource ID. For an asset ID, inspect `gh api repos/jaxon-larsen/ablebase-releases/releases/assets/ASSET_ID --jq .name`.
2. Read remote state before another write. A publication request can return HTTP 500 after GitHub makes the release public. If it is public, run the read-only verification above. Report the workflow outcome and the public release state separately. Stop when the files verify. If they differ, identify the specific discrepancy and plan a correction without overwriting live assets or moving a published tag.
3. For a draft, check which uploads succeeded. For an unknown state, resolve the access or API failure first. Record the cause you suspect, the evidence supporting it and why the next operation is safe. Retry only the affected job after the cause is addressed. A repeated failure requires a new hypothesis and a discriminating check.
4. A rerun uses the workflow from the original commit. A fix pushed to the default branch cannot repair the old run. Inspect that version's upload steps before any rerun, especially older jobs using `--clobber`. Keep an already verified public release intact.

## Planned: folder-backed library

Future direction (not yet implemented):

Today a library is one SQLite file. Long term, ablebase opens a **library folder** instead: one stable, deterministically sorted text file per entity (profile, experience, project, skill, bullet, and so on), plus settings. SQLite becomes a local cache rebuilt from those files on open (similar to how Obsidian treats a vault). The embedding cache stays out of the folder.

Why: the person should keep one system. They open the library in Desktop, tweak it, and commit the folder to their own private data repo, and git gives real diffs and merges. Bots can propose library changes as ordinary commits instead of editing a binary file.

Requirements when this lands:
- Writes are deterministic (stable ordering, formatting, and ids) so an unchanged library produces no diff.
- Opening a folder whose files changed outside the app (a git pull) rebuilds the cache; invalid files warn rather than being silently rewritten (principle 7).
- `library.export` / `library.import` and existing single-file libraries keep working, with a one-way migration from file to folder.
- Personal data still never lives in this repo (principle 10); the folder lives in the user's own data repo.
