# V1 Config — Host Discovery & Database Settings

Library and resume preferences live inside `library.db` (`meta['library_settings']`) so each library is self-contained, portable in `.zip` exports, and editable from Desktop and CLI. There is no `ablebase.toml` config file.

## 1. Host & CLI DB Discovery

Both Desktop (`apps/desktop`) and CLI (`ablebase`) resolve the active SQLite database in this order:

1. Explicit override: `--db <path>` flag (CLI) or **Open…** / **New…** (Desktop)
2. `ABLEBASE_DB` environment variable
3. Host state pointer at `%LOCALAPPDATA%\ablebase\state.json` (`last_db_path`, if that file exists on disk)
4. Platform app-data default (`%APPDATA%\ablebase\library.db`)

Desktop updates `state.json` whenever a database is opened or created via **Open…** / **New…**.

## 2. Presentation & Scoring Layering

Preferences resolve **later wins**:

1. **Neutral built-in defaults** (for fresh DBs when `library_settings` is unset)
2. **Per-library `settings` inside `library.db`** (`settings.get` / `settings.set` / `settings.preset` / Desktop **Settings** tab; bundled in `.zip` exports)
3. **Per-selection `presentation_json`** (one-resume overrides from `resume.edit` / UI) + explicit CLI pack flags (e.g. `--pages`)

## 3. Per-Library Settings (`library.db`)

| Group | Key | Type / Shape | Neutral Default | Notes |
|---|---|---|---|---|
| `pack` | `page_target` | float (`0.5..=10.0`) | `1.0` | Default soft target pages |
| `render` | `template` | `"default"` | `"default"` | Calibrated built-in Typst template |
| `render` | `paper_size` | `"us-letter"` \| `"a4"` | `"us-letter"` | Page dimensions |
| `render` | `density` | `"compact"` \| `"standard"` \| `"spacious"` | `"standard"` | Margin & typography spacing preset |
| `render` | `font_preset` | `"sans"` \| `"serif"` | `"sans"` | Built-in Typst font stack |
| `render` | `accent_color` | hex string (`#RRGGBB`) | `"#0B57D0"` | Link highlight color |
| `presentation` | `section_order` | string[] | education → skills → experience → projects → publications → classes → certifications → awards | Section render order |
| `presentation` | `section_titles` | map<section, string> | `{}` (uses built-in headings) | Custom section heading overrides |
| `presentation` | `skill_headings` | string[] | `["Languages", "Libraries", "Tools", "Platforms", "Other"]` | Allowed resume skill row headings |
| `presentation` | `category_map` | map<category, heading> | `{}` (case-insensitive match to `skill_headings` / `"Other"`) | Maps `skill.category` → row heading |
| `presentation` | `skill_heading_overrides` | map<skill_id, heading> | `{}` | Permanent per-skill row heading overrides |
| `presentation` | `show_project_type` | bool | `false` | Show `project_type` under project title |
| `scoring` | `aliases` | map<string, string> | `{}` | Canonical synonym map |
| `scoring` | `downrank_soft_roles` | bool | `false` | Optional dampening of tagged/soft items on technical JDs |
| `scoring` | `downranked_tags` | string[] | `[]` | Tags dampened when `downrank_soft_roles` is enabled |
| `scoring` | `soft_markers` | string[] | `[]` | Title/name/bullet markers dampened when enabled |
| `scoring` | `technical_jd_markers` | string[] | `[]` | JD cues enabling soft-role dampening |
| `scoring` | `common_missing_terms` | string[] | `[]` | Optional diagnostic watchlist for `missing_critical_terms` |
| `scoring` | `boost_rules` | string[] | `[]` | Optional lexical boost rules (e.g. `"automation"`) |

Starter presets (`"neutral"` and `"tech-starter"`) can be applied in Desktop **Settings** or via `settings.preset` without hardcoding domain heuristics in Rust.
