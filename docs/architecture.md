# System Architecture & Configuration

Ablebase is a **local evidence library** and **tailored resume builder**:

- **Library (`ablebase-core`):** SQLite-backed evidence store (`profile`, `experience`, `education`, `project`, `skill`, `award`, `certification`, `class`, `publication`, `bullet`, `entity_link`), zip interchange (`library.export` / `library.import`), and public portfolio snapshot export (`site.export`).
- **Scoring (`ablebase-core`):** Hybrid lexical + `all-MiniLM-L6-v2` relevance ranking against job descriptions ([scoring.md](scoring.md)).
- **Packer (`ablebase-optimize`):** Calibrated greedy page-budget selection emitting `selection` rows ([packer.md](packer.md)).
- **Render (`ablebase-render`):** Typst compiles PDFs and SVG previews. The Word exporter uses the same selected evidence and presentation overrides to create editable DOCX files. Word determines DOCX pagination.
- **Automation (`ablebase-cli`):** JSON stdin/stdout API plus thin subcommand wrappers ([cli.md](cli.md)).
- **Desktop (`apps/desktop`):** Tauri 2 + SvelteKit shell calling the same engine.

```mermaid
flowchart TB
  Desktop[Tauri + SvelteKit UI]
  CLI[ablebase-cli]
  Core[ablebase-core]
  Opt[ablebase-optimize]
  Rend[ablebase-render]
  DB[(SQLite library.db)]

  Desktop --> Core
  Desktop --> Opt
  Desktop --> Rend
  CLI --> Core
  CLI --> Opt
  CLI --> Rend
  Core --> DB
  Opt --> Core
  Rend --> Core
```

## Resume Data Flow

1. Provide a JD (or `general` mode) via Desktop or CLI.
2. `score` ranks bullets, entities, and skills (hybrid MiniLM when available, otherwise lexical fallback, plus `entity_link` boosts on skills).
3. `pack` fills the calibrated block budget into a `selection` ([packer.md](packer.md)); PDF builds run a bounded closed-loop Typst fit pass.
4. Optional curation updates inclusion (`selection.patch`), wording/headings (`resume.edit` with scope `once` or `library` + `confirm_library`), or rule checks (`validate`).
5. Export to PDF or DOCX. PDF uses Typst geometry to trim overflow (`--no-trim` fails on overflow) and records SHA-256 hashes. DOCX includes the chosen evidence and uses the page target as a packing budget.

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
| `presentation` | `show_gpa` | bool | `true` | Show GPA on education entries |
| `scoring` | `aliases` | map<string, string> | `{}` | Canonical synonym map |
| `scoring` | `downrank_soft_roles` | bool | `false` | Dampen tagged/soft items on technical JDs |
| `scoring` | `downranked_tags` | string[] | `[]` | Tags dampened when enabled |
| `scoring` | `soft_markers` | string[] | `[]` | Title/name/bullet markers dampened when enabled |
| `scoring` | `technical_jd_markers` | string[] | `[]` | JD cues enabling soft-role dampening |
| `scoring` | `common_missing_terms` | string[] | `[]` | Diagnostic watchlist for `missing_critical_terms` |
| `scoring` | `boost_rules` | string[] | `[]` | Optional lexical boosts (e.g. `"automation"`) |
| `rules` | `skill_link_mode` | `"off"` \| `"library"` \| `"selection"` | `"off"` | Require `entity_link` backing for included skills |
| `rules` | `max_skills_per_heading` | integer \| null | `null` | Cap skills per resolved heading in `pack` and `validate` |
| `rules` | `detect_duplicate_skills` | bool | `false` | Flag alias/token-subset overlapping skills in `validate` |
| `rules` | `min_course_number` | integer \| null | `null` | Filter/flag non-pinned classes below course number |
| `rules` | `enforce_rules` | bool | `false` | Fail `pack`/`render`/`validate` on rule violations (else warnings only) |

`settings.preset` supports `"neutral"` and `"tech-starter"` through the JSON API. Desktop **Settings** exposes paper size and full-library `.zip` backup and restore. Full backups include saved jobs, selections, and library settings.
