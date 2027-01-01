# Ablebase

Ablebase stores your skills, projects, credentials and experience in a local library. Build a general résumé or tailor one to a job, then export it to PDF or Word.

Desktop and the CLI share a SQLite library, a ranking and packing engine, and the same exporters. [Browse the documentation](docs/README.md).

## Install (end users)

Download the installer for your platform from [GitHub Releases](https://github.com/jaxon-larsen/ablebase-releases/releases/latest). The installers are unsigned at the operating system level, so Windows SmartScreen or macOS Gatekeeper may warn. Ablebase verifies signed Desktop updates.

| Platform | Artifact |
|---|---|
| Windows | `.exe` (NSIS) or `.msi` |
| macOS | `.dmg` |
| Linux | `.AppImage` or `.deb` |

Ablebase uses SQLite schema 10, API 3 and backup format 3. Opening an older library copies your evidence into a new file and leaves the original untouched. See the [release notes](.github/release-notes.md) for upgrade details.

Choose **New résumé** in **Library** or **Résumés**. Use **Build for me** for a general draft or paste a job posting and review skills. **Choose entries myself** lets you pick individual entries or start empty. Both paths open the same editor. Arrange sections, add evidence and choose **Save draft**. The [builder guide](docs/builder.md#start-a-draft) covers section order, wording changes and PDF or Word downloads.

Open [Change history](docs/builder.md#review-shared-changes) for shared Library edits. [Portfolio preview](docs/builder.md#preview-a-portfolio) shows what a public JSON export would contain. Settings includes template defaults, local ranking, private backup and restore.

For command-line use, extract the `ablebase-cli-*` archive for your platform. Keep the executable and ONNX Runtime library together. Use `ablebase --version` and `ablebase update --check` to inspect the installation. See the [CLI reference](docs/cli.md).

## Develop

Use the [version 3 commands for evidence, drafting, generation and review](docs/cli.md#quick-start-api-3). Use `--db <path>` or `ABLEBASE_DB` to select a library.

Use a Rust toolchain compatible with [the workspace](Cargo.toml), Node.js 22, and the native Tauri build dependencies for your platform. Run these commands from the repository root.

```sh
cargo build --locked -p ablebase-cli
npm --prefix apps/desktop ci
npm --prefix apps/desktop start
```

`npm start` opens the Tauri window. The Vite dev server alone has no native bridge. Use `--db <path>` for the CLI or `ABLEBASE_DB` for either client.

### Build a demo PDF in PowerShell

Use the development CLI and the fictional [demo fixture](fixtures/demo/seed.jsonl). The seed script creates the library and substitutes returned parent IDs for `$parent`.

```powershell
$cli = (Resolve-Path target/debug/ablebase.exe).Path
$dir = New-Item -ItemType Directory -Path ("dogfood/demo-" + [guid]::NewGuid())
$db = Join-Path $dir.FullName "demo.db"
node scripts/demo.mjs $cli $db
$draft = & $cli --db $db resume build --posting-file fixtures/demo/posting.txt --accept-matches | ConvertFrom-Json
if (-not $draft.ok) { throw $draft.error.message }
& $cli --db $db resume export --resume-id $draft.result.resume_id --format pdf --path (Join-Path $dir.FullName "demo.pdf")
```

### Tests and checks

```sh
cargo clippy --locked --workspace --all-features --all-targets -- -D warnings
cargo test --locked --workspace --all-features
npm --prefix apps/desktop run test:release
npm --prefix apps/desktop run check
npm --prefix apps/desktop run build
```

Linux CI requires Poppler `pdftotext` for PDF text checks. Local tests skip those checks only when the binary is absent.

Ranking starts in `off` (lexical + BM25) mode. Select **Lightweight** under **Settings → Local ranking** to download and prepare the local cross-encoder reranker (~40 MB). Builds use the local cache. See [CLI ML tier preparation](docs/cli.md#host-ml-ranking-tiers) for automation. On Windows, builds cache `onnxruntime.dll` under `%LOCALAPPDATA%\ablebase-build-cache\onnxruntime\<ver>\`. Use `ORT_DYLIB_PATH` to supply an existing runtime.

## Documentation and plans

[All guides](docs/README.md) · [Design principles](docs/principles.md) · [Release checklist](docs/releases.md) · [Release and CI plan](docs/release-ci-plan.md) · [Product proposals](docs/upgrades.md)
