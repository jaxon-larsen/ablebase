# V1 Config — `skillsbase.toml`

Only keys for implemented (or immediately implementing) features. No placeholders for HiGHS, MCP, or workflow.

## Discovery

1. If `SKILLSBASE_CONFIG` is set → use that file path.
2. Else walk upward from cwd for `skillsbase.toml`.
3. If none found → built-in defaults (no file required for first run).

Missing file is not an error; missing keys use defaults.

## V1 keys

```toml
[database]
# Platform default when omitted (e.g. Windows: %APPDATA%\skillsbase\library.db)
path = "library.db"

[pack]
page_target = 1.0
# block cost table / calibration version set after Typst spike — see packer.md

[render]
template = "default"
```

| Section | Key | Type | Default | Notes |
|---|---|---|---|---|
| `database` | `path` | string | `library.db` (cwd-relative for dogfood) | SQLite SoT; `~` expanded. **Ship installs:** default to platform app-data path when no config file is found. |
| `pack` | `page_target` | float | `1.0` | Soft target pages for greedy pack |
| `render` | `template` | string | `"default"` | Bundled Typst template id |

## Explicitly not in V1 TOML

- Scoring weights / alias tables (code-owned)
- Track recipes
- DB settings overrides mirroring these keys
- Logging, output dirs, network, LLM providers
