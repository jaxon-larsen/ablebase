# System Architecture & Configuration

Ablebase is a **local evidence library** and **tailored resume builder**:

- **Library (`ablebase-core`):** SQLite-backed evidence store (`profile`, `experience`, `education`, `project`, `skill`, `award`, `certification`, `class`, `publication`, `bullet`, `entity_link`), zip interchange (`library.export` / `library.import`), and public portfolio snapshot export (`site.export`).
- **Entity identity (`ablebase-core::entity`):** `EntityKind::from_id` / `id_matches`, `BulletRef` (`entity:position`), and `Entity` primary/scoring text — one seam for kind↔prefix ladders used by API, scoring, pack, and render.
- **Persistence:** `Db::record_render` owns the `render` table; `conn()` is crate-private. Job/selection lists live in `library.rs` with shared row mappers.
- **Rules (`RuleContext`):** One load from `LibrarySettings` + selection presentation drives pack gates, fit prune/fill, and `validate` / `require_ok` so the three paths agree.
- **Scoring (`ablebase-core`):** Keyword tiers + low-weight local MiniLM (fail-closed for tailored runs; lazy download). Settings own stop terms, model choice, and sparse blend ([scoring.md](scoring.md)).
- **Packer (`ablebase-optimize`):** Calibrated greedy page-budget selection emitting `selection` rows; eligibility gates always apply ([packer.md](packer.md)).
- **Render (`ablebase-render`):** Builds a format-neutral `ResumeDocument` once (`document`), then sinks to Typst PDF/SVG (`typst`) and OOXML DOCX (`docx`); `fit` owns closed-loop page fitting and `output` owns public render entry points. Word determines DOCX pagination. Does not invent content (e.g. GPA scale).
- **Automation (`ablebase-cli`):** JSON stdin/stdout API plus thin subcommand wrappers ([cli.md](cli.md)).
- **Desktop (`apps/desktop`):** Tauri 2 + SvelteKit shell calling the same engine.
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
  Desktop --> Opt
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

- **Build (`ablebase-build`):** Shared `build_resume` orchestration — job resolve/upsert, pack, optional PDF fit, dropped/trimmed merge — used by Desktop and CLI. Also owns unified JSON protocol dispatch (`handle_request` / `dispatch`) for `pack`, `render`, `site.export`, plus core commands.
- **Protocol (`ablebase-core::command`):** Typed `Command` + params (`PackParams`, `RenderParams`, …). CLI JSON and Tauri `api` share one dispatch path.
- **Desktop seams:** `entity.kinds` form descriptors; `selection.evidence` / `selection.apply_evidence` (eligibility + pin coupling); `skill.set_heading` (used by `EntityForm`) and `settings.patch` (partial settings updates).

## Resume Data Flow

1. Provide a job description for a tailored resume or use general mode without one. In Desktop, choose **Comprehensive** for a general resume with a target of two to ten pages. In the CLI, use `pack --general`.
2. `score` ranks bullets, entities, and skills (hybrid MiniLM when available, otherwise lexical fallback, plus `entity_link` boosts on skills).
3. `pack` fills the calibrated block budget into a `selection` ([packer.md](packer.md)); PDF builds run a bounded closed-loop Typst fit pass.
4. Optional curation updates inclusion (`selection.patch`), wording/headings (`resume.edit` with scope `once` or `library` + `confirm_library`), or rule checks (`validate`).
5. Export to PDF or DOCX. PDF uses Typst geometry to trim overflow (`--no-trim` fails on overflow) and records SHA-256 hashes. DOCX includes the chosen evidence and uses the page target as a packing budget.

## Skillsbase Cutover

Ablebase owns the local skills and evidence library, resume tailoring and editing, and local file export. The cutover carries forward the current evidence library and active work. Historical submissions, receipts, and archived PDFs stay in the legacy archive. LinkedIn updates and portfolio deployment remain external workflows.

- **Portfolio handoff.** **Settings → Export library…** saves a local portfolio JSON file. `ablebase export-site --out <site-root>` writes the same data to `src/data/ablebase.json` in the consumer checkout. Evidence records and bullets have independent controls for resume selection and portfolio visibility. The site builds its portfolio index and per-entity pages from the exported profile, entities, and relationships. Preserve the shape and stable entity identifiers that the site uses for links. The consumer owns the static site build, deployment, and the resume PDFs it publishes. [Ablebase exporter](../crates/ablebase-core/src/site_export.rs) · [Reference portfolio](https://jaxon-larsen.github.io/portfolio/)
- **Private application workflow.** A separate companion and its agents own job discovery, queue state, approvals, and submission tracking. They use Ablebase’s CLI and JSON API to read evidence, create or edit drafts, and render resume files. [Automation loop](cli.md#automation-loop)
- **Comprehensive resume.** General scoring uses library priorities and the chosen page target. The desktop target defaults to four pages. The draft uses the usual evidence editor and PDF or DOCX export.

<a id="host-db-discovery"></a>
## Configuration & Host Discovery

There is no `ablebase.toml` file. Library preferences travel inside the SQLite database (`meta['library_settings']`), while the host remembers the last active database path.

### Active DB Resolution Order

Both Desktop and CLI resolve the active database in this order:

1. Explicit override: `--db <path>` (CLI) or **Open…** / **New…** (Desktop)
2. `ABLEBASE_DB` environment variable
3. Host pointer `%LOCALAPPDATA%\ablebase\state.json` (`last_db_path`, if the file exists)
4. Platform app-data default (`%APPDATA%\ablebase\library.db` on Windows)

Opening or creating a library in Desktop updates `state.json`.

### Preference Precedence

Settings resolve **later wins**:

1. **Neutral built-in defaults** (fresh databases without `library_settings`)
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
| `presentation` | `skill_headings` | string[] | `["Languages", "Libraries", "Tools", "Platforms", "Other"]` | Allowed resume skill headings |
| `presentation` | `category_map` | map<category, heading> | `{}` | Maps `skill.category` → heading (else case-insensitive match or `"Other"`) |
| `presentation` | `skill_heading_overrides` | map<skill_id, heading> | `{}` | Permanent per-skill heading overrides |
| `presentation` | `show_project_type` | bool | `false` | Show `project_type` under project title |
| `presentation` | `show_gpa` | bool | `true` | Show GPA on education entries (stored text; no auto `/ 4.0`) |
| `presentation` | `min_skills` / `max_skills` | usize / Option | `10` / `16` | Skills section pack/fit bounds |
| `scoring` | `aliases` | map<string, string> | `{}` | Canonical synonym map |
| `scoring` | `stop_terms` | string[] | built-in defaults | JD/vocab tokens ignored for match + missing reports |
| `scoring` | `embedding_model` | string | `all-MiniLM-L6-v2-q` | Allowlisted MiniLM id (lazy download) |
| `scoring` | `embed_weight_pct` / `sparse_blend_pct` | 0..=100 | `30` / `50` | Hybrid embed weight; sparse→general blend |
| `scoring` | `semantic_only_floor_pct` / `semantic_only_ceiling_pct` | 0..=100 | `35` / `18` | Zero-lexical promote floor / score ceiling |
| `scoring` | `sparse_fade_pcts` | `[u8; 3]` | `[100, 60, 30]` | Sparse→general fade at 0 / 1 / 2 direct skill hits |
| `scoring` | `embedding_checksum` | hex \| null | built-in pin | Expected SHA-256 of model weights |
| `scoring` | `downrank_soft_roles` / `downranked_tags` / `soft_markers` / `technical_jd_markers` / `boost_rules` | legacy | inert | Retained for settings/API compatibility; scoring ignores them |
| `scoring` | `common_missing_terms` | string[] | `[]` | Diagnostic watchlist for `missing_critical_terms` |
| `rules` | `require_evidence` | bool | `false` | Skills need library `entity_link` evidence (pack always gates) |
| `rules` | `skill_link_mode` | deprecated | `"off"` | Migrates to `require_evidence` on normalize |
| `rules` | `max_skills_per_heading` | integer \| null | `null` | Cap skills per resolved heading in `pack`/`validate` when `enforce_rules` is on |
| `rules` | `max_umbrella_skills` / `umbrella_clouds` | usize / string[] | `3` / `aws,azure,gcp` | Cap indirect cloud-family skills when heading caps apply |
| `rules` | `detect_duplicate_skills` | bool | `false` | Flag overlapping skills using `duplicate_skill_groups` + aliases |
| `rules` | `min_course_number` | integer \| null | `null` | Drop/flag non-pinned classes below course number |
| `rules` | `duplicate_skill_groups` | string[][] | `[]` | Editable groups of equivalent skill names |
| `rules` | `enforce_rules` | bool | `false` | Strict validate / `require_ok`; also enables pack heading caps / umbrella |

`settings.preset` supports `"neutral"` and `"tech-starter"` through the JSON API. Desktop **Settings** exposes paper size, ranking/embedding controls, and full-library `.zip` backup and restore. Use `embed.preflight` / `embed.status` to check the pinned MiniLM model. Full backups include saved jobs, selections, and library settings.
