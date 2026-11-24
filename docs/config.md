# V1 Config — `skillsbase.toml`

Only keys for implemented (or immediately implementing) features. No placeholders for HiGHS, MCP, or workflow.

## Discovery

1. If `SKILLSBASE_CONFIG` is set → use that file path.
2. Else walk upward from cwd for `skillsbase.toml`.
3. If none found → built-in defaults (no file required for first run).

Missing file is not an error; missing keys use defaults.

## Presentation layering

Resume presentation resolves **later wins**:

1. Built-in defaults (code)
2. `[render.presentation]` in this file (user prefs for every resume)
3. Per-selection `presentation_json` (one-resume overrides from `resume.edit` / UI)

Scoring weights stay code-owned — not in TOML.

## V1 keys

```toml
[database]
# Relative paths resolve against this file's directory.
# When no skillsbase.toml is found: platform app-data (e.g. %APPDATA%\skillsbase\library.db).
path = "dogfood.db"

[pack]
page_target = 1.0

[render]
template = "default"

[render.presentation]
section_order = ["education", "skills", "experience", "projects", "certifications", "awards"]
skill_headings = ["Languages", "Libraries", "Tools", "Platforms", "Other"]
show_project_type = false
```

| Section | Key | Type | Default | Notes |
|---|---|---|---|---|
| `database` | `path` | string | platform app-data `…/skillsbase/library.db` when no config file | SQLite SoT; `~` expanded. Relative paths resolve against the config file’s directory. Override with `SKILLSBASE_DB`. |
| `pack` | `page_target` | float | `1.0` | Soft target pages for greedy pack |
| `render` | `template` | string | `"default"` | Bundled Typst template id |
| `render.presentation` | `section_order` | string[] | education → skills → experience → projects → certifications → awards | Section render order |
| `render.presentation` | `skill_headings` | string[] | Languages, Libraries, Tools, Platforms, Other | Allowed resume skill row labels (legacy v2) |
| `render.presentation` | `show_project_type` | bool | `false` | When false, hide project_type (e.g. `personal`) under project titles |

## Explicitly not in V1 TOML

- Scoring weights / alias tables / MiniLM blend (code-owned)
- Track recipes
- DB settings overrides mirroring these keys
- Logging, output dirs, network, LLM providers
